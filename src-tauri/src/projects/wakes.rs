//! Waking an agent later (board #275): a room message scheduled for a time.
//!
//! Owner, 2026-09-29 08:04: agents sit in `sleep` waiting for long jobs. A
//! sleep blocks the turn and burns context; a wake lets the agent end its
//! turn and be typed into again when the time comes — itself, a teammate or
//! the human's addressee. `tmm send "@name text" --in 10m | --at 14:30`.
//!
//! - **A declaration** (`store::Wake`, state.db v29): survives a server
//!   restart; the one sleeper below is its disposable projection.
//! - **One fire path**: at `due_at` the server posts `[wake] text` as the
//!   scheduler and delivers it through `deliver_mentions`, so busy / queue /
//!   steer and team context apply exactly as for a line sent now. Recipients
//!   are resolved at fire time.
//! - **At most once**: a fire CLAIMS the row before posting; a restart fires
//!   every past-due row once, marked late (orchestrator 08:20: no drop window,
//!   the 7-day bound caps it).
//! - **Cancel**: the scheduler or the human; a teammate cannot cancel your
//!   reminder (orchestrator 08:20 A).

use super::store::Wake;

/// The furthest ahead a wake may be set (orchestrator 08:20: this bound is
/// also what caps a late fire after downtime).
pub const MAX_AHEAD_SECS: i64 = 7 * 24 * 3600;
/// How far in the past `due` may already be when scheduled: a task-end wake
/// is due NOW, and clocks between `tmm` and the server may differ a little.
const SLACK_SECS: i64 = 60;
/// Pending wakes per project: a runaway loop must not fill state.db.
pub const MAX_PENDING: usize = 50;
/// Past due by more than this when fired = said to be late.
pub const LATE_SECS: i64 = 60;

fn now() -> i64 {
    super::now() as i64
}

/// Schedule `body` from `sender` in `session` at `due` (unix seconds).
/// The body must address someone and must not be a `/command` (orchestrator
/// 08:20: a scheduled command is not supported yet).
pub fn schedule(session: &str, sender: &str, body: &str, due: i64) -> Result<Wake, String> {
    let body = body.trim();
    if crate::address::mention_names(body).is_empty() {
        return Err("a wake needs a recipient such as @name, @all or @human".into());
    }
    if crate::address::slash_command(body).is_some_and(|(to, _)| !to.is_empty()) {
        return Err("a scheduled /command is not supported; schedule a message".into());
    }
    let now = now();
    if due < now - SLACK_SECS {
        return Err("that time has already passed".into());
    }
    if due > now + MAX_AHEAD_SECS {
        return Err("a wake can be at most 7 days ahead".into());
    }
    let wake = super::with_store(|s| {
        if s.pending_wakes(Some(session))?.len() >= MAX_PENDING {
            return Err(format!("{MAX_PENDING} wakes are already pending in this project; cancel one first"));
        }
        let id = s.insert_wake(session, sender, body, due, now)?;
        s.wake(id)?.ok_or_else(|| "the wake vanished".to_string())
    })?;
    kick();
    Ok(wake)
}

/// Cancel wake `id` of `session`, asked by `by`.
pub fn cancel(session: &str, id: i64, by: &str) -> Result<(), String> {
    super::with_store(|s| {
        let Some(w) = s.wake(id)?.filter(|w| w.session == session) else {
            return Err(format!("no pending wake #{id} in this project"));
        };
        if by != w.sender && by != "human" {
            return Err(format!("wake #{id} was set by {}; only they or the human can cancel it", w.sender));
        }
        if !s.cancel_wake(id, now())? {
            return Err(format!("wake #{id} has just fired"));
        }
        Ok(())
    })?;
    kick();
    Ok(())
}

/// Pending wakes, soonest first: one project's, or every project's. A store
/// that cannot be read reads as none — right for a list a person looks at; a
/// caller that ACTS on "there is none" asks `try_pending`.
pub fn pending(session: Option<&str>) -> Vec<Wake> {
    try_pending(session).unwrap_or_default()
}

/// `pending`, but "could not read the store" is an error and not "no wakes".
pub fn try_pending(session: Option<&str>) -> Result<Vec<Wake>, String> {
    super::with_store(|s| s.pending_wakes(session))
}

/// `hub_wake_list`'s answer (board #296), the ONE read `tmm wake list [--all]` and the Dashboard's
/// Scheduled section share: the pending wakes soonest first (the store's order, by time then id), each
/// with its project's NAME (`project`, null when the session is no project's). A store that could not
/// be read is an error, never an empty list: the person's list and the CLI both say so.
pub fn list_answer(session: Option<&str>) -> Result<serde_json::Value, String> {
    listed(try_pending(session), |s| super::project_for_session(s).ok().flatten().map(|p| p.name))
}

fn listed(rows: Result<Vec<Wake>, String>, name_of: impl Fn(&str) -> Option<String>) -> Result<serde_json::Value, String> {
    let rows = rows.map_err(|e| format!("the scheduled wakes could not be read: {e}"))?;
    let mut names: std::collections::HashMap<String, Option<String>> = std::collections::HashMap::new();
    let wakes: Vec<serde_json::Value> = rows
        .iter()
        .map(|w| {
            let mut v = serde_json::to_value(w).unwrap_or_default();
            v["project"] = serde_json::json!(names.entry(w.session.clone()).or_insert_with(|| name_of(&w.session)).clone());
            v
        })
        .collect();
    Ok(serde_json::json!({ "wakes": wakes }))
}

/// Does wake `w` address `name`? The ONE reading of a wake's recipients: a
/// `@name` that names it, or `@all` (`schedule` accepts `@all`, and a fired
/// wake reaches every managed agent). The card's "next wake" and the stall
/// nudge both ask this, so neither keeps a narrower second definition.
pub fn addressed_to(w: &Wake, name: &str) -> bool {
    // Its addresses through the one resolution (board #20): a wake for a
    // label or previous label is a wake for the physical agent.
    let names = super::names::names(&w.session);
    crate::address::mention_names(&w.body).iter().any(|m| m == "all" || names.resolve(m) == names.resolve(name))
}

/// The body a fired wake posts: the `[wake]` marker in the `[reply]` shape
/// (orchestrator 08:20), and when a restart fires it late, when it was due.
pub fn fired_body(w: &Wake, now: i64) -> String {
    if now - w.due_at > LATE_SECS {
        let due = chrono::DateTime::from_timestamp(w.due_at, 0)
            .map(|t| t.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_default();
        format!("[wake] {} (late: was due {due})", w.body)
    } else {
        format!("[wake] {}", w.body)
    }
}

/// Claim wake `id` for firing and return its row AS IT IS NOW — for exactly
/// one caller. The claim and the read are one store transaction-free step
/// under the store lock, so a rename (which moves the row's session in its
/// own transaction) lands wholly before or after; the fire uses what this
/// returns, never the sleeper's earlier snapshot (validator 09:54).
pub fn claim(id: i64) -> Option<Wake> {
    super::with_store(|s| if s.claim_wake(id, now())? { s.wake_row(id) } else { Ok(None) }).ok().flatten()
}

/// FIRE wake `id` (board #122): its claim and its room line in ONE store transaction
/// (`Store::wake_fire`), the room from the wake's project read in that same step (#118: a
/// failed read is `Err`; a positively absent project is `proj:<session>`), its recipients by
/// the project's names. A failure anywhere rolls the claim back: the wake stays due and the
/// sleeper retries it after its back-off, never silently consumed. Delivery is the caller's,
/// AFTER this returns, outside the store lock. None when it is no longer pending.
///
/// Board #267: the recipients were resolved BEFORE this call for the session `prepared` (tmux and lifetimes are never
/// asked under the store's lock), and `lines` holds their rows in the same transaction. What the line stores as its
/// recipients must be what its rows were prepared for (ruling 267-2): a claimed row whose session is no longer
/// `prepared` (a rename), or whose recipients read now by the project's names (physical names) are not `recipients`
/// (a label given or gone in between), is a failure: rolled back, the wake stays due, and the sleeper's next try
/// (`run`'s back-off, 5 s after a fire that left it pending) prepares it afresh.
pub fn fire_stored(
    id: i64,
    prepared: &str,
    recipients: &[String],
    lines: impl FnOnce(&super::store::Store, &super::store::HubMsg) -> Vec<super::store::post_requests::HeldLine>,
) -> Result<Option<(Wake, super::Resolved, super::store::HubMsg)>, String> {
    super::with_store(|s| {
        s.wake_fire(id, now(), super::rooms::now_ms(), |s, w| {
            if w.session != prepared {
                return Err(format!("its session moved to {} while it fired; kept due", w.session));
            }
            let project = super::projects::project_for_session_in(s, &w.session)?;
            // The labels are display metadata: unreadable, every name is its own (names::names).
            let names = match &project {
                Some(p) => s.agent_names(&p.id).map(super::names::Names::new).unwrap_or_else(|e| {
                    eprintln!("[wake] {}: agent labels unreadable, names as they are: {e}", w.id);
                    super::names::Names::default()
                }),
                None => super::names::Names::default(),
            };
            let resolved = super::Resolved::of(&w.session, project);
            let body = fired_body(w, now());
            let to = names.addressed(&body);
            if to != recipients {
                return Err(format!("its recipients changed while it fired ({recipients:?} prepared, {to:?} now); kept due"));
            }
            let to_json = serde_json::to_string(&to).unwrap_or_else(|_| "[]".into());
            let room = resolved.room.clone();
            Ok((resolved, room, to_json, body))
        }, lines)
    })
}

/// The pending wake `id` as it is now, read before its fire resolves its recipients (board #267); None when it is no
/// longer pending.
pub fn due(id: i64) -> Result<Option<Wake>, String> {
    super::with_store(|s| s.wake(id))
}

/// Who a fired wake reaches: the addresses of the body it posts, by its session's names (the one reading
/// `fire_stored` stores as the line's recipients).
pub fn fired_recipients(w: &Wake) -> Vec<String> {
    super::names::names(&w.session).addressed(&fired_body(w, now()))
}

fn notify() -> &'static tokio::sync::Notify {
    static N: std::sync::OnceLock<tokio::sync::Notify> = std::sync::OnceLock::new();
    N.get_or_init(tokio::sync::Notify::new)
}

/// Wake the sleeper: the earliest due time may have changed.
fn kick() {
    notify().notify_one();
}

/// The one sleeper: waits until the earliest pending wake is due (or a
/// schedule / cancel changes that), then hands its ID to `fire` on a
/// blocking thread. It holds only the id and the due time; `fire` claims the
/// row and reads it (`claim`). No tick. At start the earliest rows are
/// already due, so a restart fires every missed wake once, in due order.
pub async fn run(fire: fn(i64)) {
    loop {
        let changed = notify().notified();
        tokio::pin!(changed);
        changed.as_mut().enable();
        let next = tokio::task::spawn_blocking(|| pending(None).into_iter().next()).await.ok().flatten();
        match next.map(|w| (w.id, w.due_at)) {
            None => changed.await,
            Some((id, due_at)) => {
                let wait = due_at - now();
                if wait <= 0 {
                    let _ = tokio::task::spawn_blocking(move || fire(id)).await;
                    // A fire that could not claim (a store error) leaves the
                    // row pending: back off instead of spinning on it.
                    let stuck = tokio::task::spawn_blocking(move || pending(None).first().is_some_and(|n| n.id == id)).await.unwrap_or(false);
                    if stuck {
                        tokio::time::sleep(std::time::Duration::from_secs(5)).await;  // grace: a wake whose claim failed must not be fired again in a busy loop; 5 s back-off
                    }
                } else {
                    tokio::select! {
                        _ = tokio::time::sleep(std::time::Duration::from_secs(wait as u64)) => {}  // wait: the next wake comes due, or the wake table changes (the select below)
                        _ = &mut changed => {}
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> String {
        super::super::tests::use_test_store();
        format!("wake-{}", uuid::Uuid::new_v4())
    }

    #[test]
    fn scheduling_checks_the_body_the_time_and_the_cap() {
        let s = session();
        let now = now();
        assert!(schedule(&s, "lead", "no address", now + 60).unwrap_err().contains("recipient"));
        assert!(schedule(&s, "lead", "@dev /compact", now + 60).unwrap_err().contains("/command"));
        assert!(schedule(&s, "lead", "@dev x", now - 3600).unwrap_err().contains("passed"));
        assert!(schedule(&s, "lead", "@dev x", now + MAX_AHEAD_SECS + 60).unwrap_err().contains("7 days"));
        let w = schedule(&s, "lead", "  @dev check the build  ", now + 600).unwrap();
        assert_eq!((w.sender.as_str(), w.body.as_str(), w.due_at), ("lead", "@dev check the build", now + 600));
        assert!(schedule(&s, "lead", "@dev due now (a task end)", now).is_ok());
        for i in 2..MAX_PENDING {
            schedule(&s, "lead", &format!("@dev {i}"), now + 60).unwrap();
        }
        assert!(schedule(&s, "lead", "@dev one too many", now + 60).unwrap_err().contains("already pending"));
    }

    /// Orchestrator 08:20 (A): the scheduler or the human cancels, a
    /// teammate cannot; another project's wake is not found.
    #[test]
    fn only_the_scheduler_or_the_human_cancels() {
        let s = session();
        let w = schedule(&s, "lead", "@dev a", now() + 600).unwrap();
        assert!(cancel(&s, w.id, "dev").unwrap_err().contains("only they or the human"));
        assert!(cancel("other-project", w.id, "lead").unwrap_err().contains("no pending wake"));
        cancel(&s, w.id, "lead").unwrap();
        assert!(cancel(&s, w.id, "lead").unwrap_err().contains("no pending wake"), "gone once cancelled");
        let h = schedule(&s, "lead", "@dev b", now() + 600).unwrap();
        cancel(&s, h.id, "human").unwrap();
        assert!(pending(Some(&s)).is_empty());
    }

    /// Board #296: the list's answer names each wake's project (null for a session that is none), in the
    /// store's order; a store that could not be read is an ERROR said by name, never an empty list.
    #[test]
    fn the_list_answer_names_each_project_and_an_unread_store_is_an_error() {
        let w = |id: i64, session: &str, due_at: i64| Wake { id, session: session.into(), sender: "lead".into(), body: format!("@dev {id}"), due_at, created_at: 1 };
        let name_of = |s: &str| (s == "s-web").then(|| "web".to_string());
        let a = listed(Ok(vec![w(3, "s-web", 100), w(1, "s-loose", 200), w(2, "s-web", 200)]), name_of).unwrap();
        let got: Vec<(i64, Option<&str>)> = a["wakes"].as_array().unwrap().iter().map(|v| (v["id"].as_i64().unwrap(), v["project"].as_str())).collect();
        assert_eq!(got, vec![(3, Some("web")), (1, None), (2, Some("web"))], "the store's order kept, each named");
        assert_eq!(a["wakes"][0]["body"], "@dev 3");
        let e = listed(Err("disk I/O error".into()), name_of).unwrap_err();
        assert_eq!(e, "the scheduled wakes could not be read: disk I/O error");
    }

    static FIRED: std::sync::Mutex<Vec<i64>> = std::sync::Mutex::new(Vec::new());
    fn record(id: i64) {
        if let Some(w) = claim(id) {
            FIRED.lock().unwrap().push(w.id);
        }
    }

    /// The sleeper: at start every past-due wake fires once, in due order
    /// (a restart); a wake scheduled while it sleeps is picked up without a
    /// tick; a cancelled one never fires.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_sleeper_fires_missed_wakes_once_then_new_ones_on_time() {
        let s = session();
        let now = now();
        let (late_b, late_a) = super::super::with_store(|st| {
            Ok((st.insert_wake(&s, "lead", "@dev b", now - 3000, now - 4000)?, st.insert_wake(&s, "lead", "@dev a", now - 5000, now - 6000)?))
        })
        .unwrap();
        let task = tokio::spawn(run(record));
        // An async poll, not test_wait::until: a blocking wait would hold a runtime worker (#159 B5c).
        let fired = |ids: &[i64]| ids.iter().all(|id| FIRED.lock().unwrap().contains(id));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while !fired(&[late_a, late_b]) {
            assert!(std::time::Instant::now() < deadline, "the missed wakes never fired: {:?}", FIRED.lock().unwrap());
            tokio::time::sleep(std::time::Duration::from_millis(20)).await; // wait: the sleeper fired both missed wakes at its start, polled every 20 ms until the deadline
        }
        let now = super::now();
        let soon = tokio::task::spawn_blocking({
            let s = s.clone();
            move || schedule(&s, "lead", "@dev soon", now + 3).unwrap()
        })
        .await
        .unwrap();
        // Due BEFORE `soon` and at least 1 s after its cancel: the sleeper fires in due order, so
        // once `soon` has fired, a `never` that was not cancelled has fired too; its absence is read then.
        let gone = tokio::task::spawn_blocking({
            let s = s.clone();
            move || {
                let w = schedule(&s, "lead", "@dev never", now + 2).unwrap();
                cancel(&s, w.id, "lead").unwrap();
                w
            }
        })
        .await
        .unwrap();
        // ON TIME (ruling B5c-4 amended, note 214): main's sleeps also bounded lateness. Its `now` was
        // floored at the start, so due = floor(T0) + 2 lay in (T0 + 1, T0 + 2], and it read FIRED at
        // T0 + 0.5 + 3.5: its least tolerance was (0.5 + 3.5) - 2 = 2.0 s after due (inferred from
        // 9d905e10, 2026-09-29, unmeasured); plus this poll's 20 ms step. `deadline` (30 s) is only
        // the hang guard.
        const LATE_BOUND: std::time::Duration = std::time::Duration::from_millis(2000 + 20);
        let due = std::time::UNIX_EPOCH + std::time::Duration::from_secs(soon.due_at as u64);
        while !fired(&[soon.id]) {
            assert!(std::time::Instant::now() < deadline, "hang guard: the new wake never fired: {:?}", FIRED.lock().unwrap());
            tokio::time::sleep(std::time::Duration::from_millis(20)).await; // wait: the sleeper fired the new wake, polled every 20 ms; its lateness is asserted below
        }
        let late = std::time::SystemTime::now().duration_since(due).unwrap_or_default();
        assert!(late <= LATE_BOUND, "the new wake fired {late:?} after its due {} (allowed {LATE_BOUND:?})", soon.due_at);
        task.abort();
        let mine: Vec<i64> = FIRED.lock().unwrap().iter().copied().filter(|id| [late_a, late_b, soon.id, gone.id].contains(id)).collect();
        assert_eq!(mine, vec![late_a, late_b, soon.id], "missed ones once in due order, then the new one; never the cancelled one");
        assert!(pending(Some(&s)).is_empty());
    }

    #[test]
    fn a_wake_addresses_its_names_and_everyone_for_all() {
        let wake = |body: &str| Wake { id: 1, session: "s".into(), sender: "lead".into(), body: body.into(), due_at: 0, created_at: 0 };
        assert!(addressed_to(&wake("@dev check the build"), "dev"));
        assert!(!addressed_to(&wake("@dev check the build"), "qa"));
        assert!(addressed_to(&wake("@all stand-up"), "qa"), "@all reaches every agent");
        assert!(addressed_to(&wake("@qa @dev both"), "dev"));
        assert!(!addressed_to(&wake("mail dev@qa.example"), "qa"), "an address is not a mention");
    }

    #[test]
    fn a_late_fire_says_when_it_was_due() {
        let w = Wake { id: 1, session: "s".into(), sender: "lead".into(), body: "@dev go".into(), due_at: 1_000_000, created_at: 0 };
        assert_eq!(fired_body(&w, 1_000_030), "[wake] @dev go");
        let late = fired_body(&w, 1_000_000 + 3600);
        assert!(late.starts_with("[wake] @dev go (late: was due "), "{late}");
    }
}
