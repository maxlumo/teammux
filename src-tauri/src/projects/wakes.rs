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
//! - **Repeating** (board #297): `--every <span>` keeps the row pending; each
//!   occurrence is posted, or skipped with one closed word, and moves the row
//!   to the next time on its grid (`store::next_on_grid`), so nothing stacks.

use super::store::wakes::{Occurred, Occurrence};
use super::store::Wake;

/// The smallest interval of a repeating wake (ruling 297-1): a schedule nobody watches must not fill a room or a
/// pane; 10 minutes is the shortest loop agents keep by hand today.
pub const MIN_EVERY_SECS: i64 = 600;
/// The largest interval: the furthest ahead any wake may be set.
pub const MAX_EVERY_SECS: i64 = MAX_AHEAD_SECS;
/// Repeating wakes per project (ruling 297-1), inside `MAX_PENDING`.
pub const MAX_REPEATING: usize = 10;

/// The skip words of a repeating wake's occurrence, in the ONE order its reads are made (ruling 297-2, the words'
/// precedence): the first that stops the occurrence is its word, never replaced by a later one.
pub const SKIP_UP_UNREAD: &str = "skipped: whether its project is up could not be read";
pub const SKIP_NOT_UP: &str = "skipped: its project is not up";
pub const SKIP_WHO_UNREAD: &str = "skipped: who can receive it could not be read";
pub const SKIP_NO_ONE: &str = "skipped: no recipient can receive it";
pub const SKIP_HELD_UNREAD: &str = "skipped: whether the previous one was delivered could not be read";
pub const SKIP_HELD: &str = "skipped: the previous one is not yet delivered";

/// A repeating COMMAND's words before its claim (board #297b, ruling 297-5 (3)), after the two up words above, in
/// this order.
pub const SKIP_TASKS_UNREAD: &str = "skipped: whether the previous run is still going could not be read";
pub const SKIP_START_UNCONFIRMED: &str = "skipped: its previous start was not confirmed (stopping its task clears it)";
pub const SKIP_STILL_GOING: &str = "skipped: the previous run is still going";
/// A command's results (ruling 297-4 (4)); 'not started: <reason>' is the third.
pub const STARTED: &str = "started";
pub const UNCONFIRMED: &str = "unconfirmed: the start was issued and its result could not be read";
const NOT_STARTED: &str = "not started: ";
/// The fire's own reason: a stored argument list or pair list that no longer parses (ruling 297-6 (5)).
pub const STORED_UNREAD: &str = "its stored command could not be read";
/// THE closed list of 'not started' reasons (ruling 297-6 (3)): every reason the launcher (`tasks`) and the fire can
/// produce, in one place. `not_started` makes the word, and `is_skip` asks membership of the WHOLE word.
pub const NOT_STARTED_REASONS: [&str; 7] = [
    crate::tasks::NOT_UP,
    crate::tasks::DIR_GONE,
    crate::tasks::ELSEWHERE,
    crate::tasks::STILL_GOING,
    crate::tasks::TASKS_UNREAD,
    STORED_UNREAD,
    crate::tasks::REFUSED,
];

/// Is `word` in a RUN OF SKIPS? The ONE reading, a POSITIVE closed list (rulings 297-5 (3), 297-6 (3)): every skip
/// word of both kinds, a command's 'not started: <reason>' for each reason of `NOT_STARTED_REASONS` (the whole word,
/// never a prefix), and 'unconfirmed'. 'posted', 'started' and 'starting' are not in it, so a claim's 'starting'
/// never breaks or starts a run. A run's first is said once in the room.
pub fn is_skip(word: Option<&str>) -> bool {
    const RUN: [&str; 10] = [SKIP_UP_UNREAD, SKIP_NOT_UP, SKIP_WHO_UNREAD, SKIP_NO_ONE, SKIP_HELD_UNREAD, SKIP_HELD, SKIP_TASKS_UNREAD, SKIP_START_UNCONFIRMED, SKIP_STILL_GOING, UNCONFIRMED];
    word.is_some_and(|w| RUN.contains(&w) || w.strip_prefix(NOT_STARTED).is_some_and(|r| NOT_STARTED_REASONS.contains(&r)))
}

/// The FIVE words before a repeating command's claim (ruling 297-5 (3)), in their order, the first that applies
/// being the word: `up` is the project's up read; `previous` reads the task of the schedule's name, asked only when
/// the project is up. None: claim it. A failed read is never clearance.
pub fn task_before_claim(up: Result<bool, String>, previous: impl FnOnce() -> Result<Option<crate::tasks::Task>, String>) -> Option<&'static str> {
    match up {
        Err(_) => Some(SKIP_UP_UNREAD),
        Ok(false) => Some(SKIP_NOT_UP),
        Ok(true) => match previous() {
            Err(_) => Some(SKIP_TASKS_UNREAD),
            Ok(Some(t)) if t.is_starting() => Some(SKIP_START_UNCONFIRMED),
            Ok(Some(t)) if t.is_running() => Some(SKIP_STILL_GOING),
            Ok(_) => None,
        },
    }
}

/// A command's 'not started' word with its closed reason, one of `NOT_STARTED_REASONS`.
pub fn not_started(reason: &'static str) -> String {
    format!("{NOT_STARTED}{reason}")
}

/// An interval as `tmm` writes it: `30m`, `2h`, `1h30m`, `7d`.
pub fn span_text(secs: i64) -> String {
    let mut out = String::new();
    let mut rest = secs.max(0);
    for (unit, size) in [("d", 86_400), ("h", 3_600), ("m", 60), ("s", 1)] {
        if rest >= size {
            out += &format!("{}{unit}", rest / size);
            rest %= size;
        }
    }
    if out.is_empty() { "0s".into() } else { out }
}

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
    let now = now();
    refused(body, due, now)?;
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

/// What every wake refuses (board #275): no recipient, a `/command`, a time already passed or over 7 days ahead.
fn refused(body: &str, due: i64, now: i64) -> Result<(), String> {
    if crate::address::mention_names(body).is_empty() {
        return Err("a wake needs a recipient such as @name, @all or @human".into());
    }
    if crate::address::slash_command(body).is_some_and(|(to, _)| !to.is_empty()) {
        return Err("a scheduled /command is not supported; schedule a message".into());
    }
    if due < now - SLACK_SECS {
        return Err("that time has already passed".into());
    }
    if due > now + MAX_AHEAD_SECS {
        return Err("a wake can be at most 7 days ahead".into());
    }
    Ok(())
}

/// Schedule a REPEATING wake (board #297): `body` from `sender` in `session` every `every` seconds of elapsed time,
/// first at `due` (unix seconds), or one interval from now. Refused by name: an interval under 10 minutes or over 7
/// days, an 11th repeating wake in the project, and everything a one-shot refuses.
pub fn schedule_every(session: &str, sender: &str, body: &str, every: i64, due: Option<i64>) -> Result<Wake, String> {
    if every < MIN_EVERY_SECS {
        return Err("a repeating wake can be at most once every 10 minutes (--every 10m or longer)".into());
    }
    if every > MAX_EVERY_SECS {
        return Err("a repeating wake must come at least once every 7 days (--every 7d or shorter)".into());
    }
    let body = body.trim();
    let now = now();
    let due = due.unwrap_or(now + every);
    refused(body, due, now)?;
    let wake = super::with_store(|s| {
        if s.pending_wakes(Some(session))?.len() >= MAX_PENDING {
            return Err(format!("{MAX_PENDING} wakes are already pending in this project; cancel one first"));
        }
        if s.repeating_wakes(session)? >= MAX_REPEATING {
            return Err(format!("{MAX_REPEATING} repeating wakes are already set in this project; cancel one first"));
        }
        let id = s.insert_wake_every(session, sender, body, due, every, now)?;
        s.wake(id)?.ok_or_else(|| "the wake vanished".to_string())
    })?;
    kick();
    Ok(wake)
}

/// The identity pairs a repeating command may store (board #297b, ruling 297-4 (6)): `tasks::starter_env`'s names.
pub const PAIR_NAMES: [&str; 5] = ["TMM_PROJECT", "TMM_AGENT", "XDG_CONFIG_HOME", "TMM_SERVER", "TMM_SOCKET"];

/// A repeating COMMAND as its door gives it (board #297b; one structure, code-quality.md).
#[derive(Clone, Copy)]
pub struct TaskSchedule<'a> {
    /// Its own project's session.
    pub session: &'a str,
    pub sender: &'a str,
    pub argv: &'a [String],
    pub cwd: &'a str,
    pub pairs: &'a [(String, String)],
    /// Seconds.
    pub every: i64,
    /// Its first time; None = one interval from now.
    pub due: Option<i64>,
}

/// Schedule a REPEATING COMMAND (board #297b): `argv` in `cwd` with `pairs`, every `every` seconds, first at `due` or
/// one interval from now, as `sender` in `session`. `taken`: the task names that exist, read SUCCESSFULLY by the
/// caller before this (no tmux under the store's lock). Refused by name: the bounds, an empty argument list, a
/// directory that is not an absolute existing one, a pair name outside the five or given twice, and a task of the
/// derived name that exists. An absent pair is stored empty, except XDG_CONFIG_HOME.
pub fn schedule_task(t: &TaskSchedule<'_>, taken: &[String]) -> Result<Wake, String> {
    let TaskSchedule { session, sender, argv, cwd, pairs, every, due } = *t;
    if every < MIN_EVERY_SECS {
        return Err("a repeating command can be at most once every 10 minutes (--every 10m or longer)".into());
    }
    if every > MAX_EVERY_SECS {
        return Err("a repeating command must come at least once every 7 days (--every 7d or shorter)".into());
    }
    if argv.is_empty() || argv[0].is_empty() {
        return Err("a repeating command needs a command: tmm task start --every 1d -- <cmd…>".into());
    }
    let dir = std::path::Path::new(cwd);
    let canon = match (dir.is_absolute(), std::fs::canonicalize(dir)) {
        (true, Ok(c)) if c.is_dir() => c.to_string_lossy().to_string(),
        _ => return Err("its working directory must be an existing absolute directory".into()),
    };
    let mut stored: Vec<(String, String)> = Vec::new();
    for (k, v) in pairs {
        if !PAIR_NAMES.contains(&k.as_str()) {
            return Err(format!("{k} is not an identity a repeating command may carry ({})", PAIR_NAMES.join(", ")));
        }
        if stored.iter().any(|(s, _)| s == k) {
            return Err(format!("{k} is given twice"));
        }
        stored.push((k.clone(), v.clone()));
    }
    let pairs = tasked_pairs(&stored);
    let now = now();
    let due = due.unwrap_or(now + every);
    if due < now - SLACK_SECS {
        return Err("that time has already passed".into());
    }
    if due > now + MAX_AHEAD_SECS {
        return Err("a wake can be at most 7 days ahead".into());
    }
    let argv_json = serde_json::to_string(argv).map_err(|e| e.to_string())?;
    let pairs_json = serde_json::to_string(&pairs).map_err(|e| e.to_string())?;
    let wake = super::with_store(|s| {
        if s.pending_wakes(Some(session))?.len() >= MAX_PENDING {
            return Err(format!("{MAX_PENDING} wakes are already pending in this project; cancel one first"));
        }
        if s.repeating_wakes(session)? >= MAX_REPEATING {
            return Err(format!("{MAX_REPEATING} repeating wakes are already set in this project; cancel one first"));
        }
        let row = super::store::wakes::NewTask { session, sender, argv_json: &argv_json, cwd: &canon, pairs_json: &pairs_json, due_at: due, every_secs: every };
        let id = s.insert_wake_task(&row, now, crate::tasks::scheduled_name, |n| taken.iter().any(|t| t == n))?;
        s.wake(id)?.ok_or_else(|| "the wake vanished".to_string())
    })?;
    kick();
    Ok(wake)
}

/// The pairs as the launcher writes them (`tasks::starter_env`'s clearing): TMM_PROJECT, TMM_AGENT, TMM_SERVER and
/// TMM_SOCKET always present, empty when absent; XDG_CONFIG_HOME only when given.
fn tasked_pairs(given: &[(String, String)]) -> Vec<(String, String)> {
    let get = |k: &str| given.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str()).filter(|v| !v.is_empty());
    crate::tasks::starter_env(get("TMM_PROJECT"), get("TMM_AGENT"), get("XDG_CONFIG_HOME"), get("TMM_SERVER"), get("TMM_SOCKET"))
}

/// A repeating command's skip before its claim (board #297b): `word`, through the one occurrence step, with the run's
/// first said once in the room; a command addresses nobody, so the line is to its setter, and `notice` is true when
/// the setter is an agent. `Some((line, notice))` when written; None when another firing or a cancel won it.
pub fn task_skip(id: i64, read_due: i64, word: &'static str) -> Result<Option<(Option<super::store::HubMsg>, bool)>, String> {
    super::with_store(|s| {
        let occurred = s.wake_occur(id, read_due, now(), super::rooms::now_ms(), |s, w| {
            if is_skip(w.last_word.as_deref()) {
                return Ok((false, Occurrence::Skipped { word: word.into(), line: None }));
            }
            let room = super::Resolved::of(&w.session, super::projects::project_for_session_in(s, &w.session)?).room;
            let to = serde_json::to_string(&[&w.sender]).unwrap_or_else(|_| "[]".into());
            Ok((w.sender != crate::address::HUMAN, Occurrence::Skipped { word: word.into(), line: Some((room, to, format!("[tmm] wake {} {word}", named(w)))) }))
        }, |_, _| Vec::new())?;
        Ok(occurred.map(|o| (o.msg, o.extra)))
    })
}

/// A repeating command's claim (`Store::task_claim`, step a).
pub fn task_claim(id: i64, read_due: i64) -> Result<Option<(Wake, Option<String>)>, String> {
    super::with_store(|s| s.task_claim(id, read_due, now()))
}

/// A repeating command's result (step c): `word`, and the run's first line decided from `prior`, the word the claim
/// replaced. `Some((line, notice))` when the guard held.
pub fn task_result(w: &Wake, read_due: i64, word: &str, prior: Option<&str>) -> Result<Option<(Option<super::store::HubMsg>, bool)>, String> {
    let first = is_skip(Some(word)) && !is_skip(prior);
    super::with_store(|s| {
        let line = if first {
            let room = super::Resolved::of(&w.session, super::projects::project_for_session_in(s, &w.session)?).room;
            Some((room, serde_json::to_string(&[&w.sender]).unwrap_or_else(|_| "[]".into()), format!("[tmm] wake {} {word}", named(w))))
        } else {
            None
        };
        let written = s.task_result(w.id, read_due, word, line.as_ref().map(|(r, t, b)| (r.as_str(), t.as_str(), b.as_str())), super::rooms::now_ms())?;
        Ok(written.map(|msg| (msg, first && w.sender != crate::address::HUMAN)))
    })
}

/// Cancel wake `id` of `session`, asked by `by`. When the person cancels an AGENT's repeating wake (board #297,
/// ruling 297-1 (7)) the cancel and its one room line are one transaction, and the wake is returned so the caller
/// types its setter the notice; otherwise None.
pub fn cancel(session: &str, id: i64, by: &str) -> Result<Option<Wake>, String> {
    // Who set it and who asks are compared as PHYSICAL names on both sides (ruling 297-3 (5)): a label or an old label
    // is its agent, and a one-shot stored under a raw label still matches the name that set it. The names are read
    // before the store's lock, as every name resolution is; "human" is untouched.
    let names = super::names::names(session);
    let told = super::with_store(|s| {
        let Some(w) = s.wake(id)?.filter(|w| w.session == session) else {
            return Err(format!("no pending wake #{id} in this project"));
        };
        if names.resolve(by) != names.resolve(&w.sender) && by != crate::address::HUMAN {
            return Err(format!("wake #{id} was set by {}; only they or the human can cancel it", w.sender));
        }
        if w.every_secs.is_none() || by != crate::address::HUMAN || w.sender == crate::address::HUMAN {
            if !s.cancel_wake(id, now())? {
                return Err(format!("wake #{id} has just fired"));
            }
            return Ok(None);
        }
        let room = super::Resolved::of(&w.session, super::projects::project_for_session_in(s, &w.session)?).room;
        let to = serde_json::to_string(&[&w.sender]).unwrap_or_else(|_| "[]".into());
        let body = format!("[tmm] wake {} of {} was cancelled by the person", named(&w), w.sender);
        match s.cancel_wake_saying(id, now(), super::rooms::now_ms(), (&room, &to, &body))? {
            Some(msg) => Ok(Some((w, msg))),
            None => Err(format!("wake #{id} has just fired")),
        }
    })?;
    kick();
    Ok(told.map(|(w, msg)| {
        super::rooms::push_stored(std::slice::from_ref(&msg));
        w
    }))
}

/// A repeating wake as its room lines and notices name it: `#N (every 30m: its first line)`.
pub fn named(w: &Wake) -> String {
    format!("#{} (every {}: {})", w.id, span_text(w.every_secs.unwrap_or(0)), w.body.lines().next().unwrap_or(""))
}

/// Board #297 (ruling 297-1 (4)): `agent`'s repeating wakes in `session` end with its removal, each said by one room
/// line typed to nobody.
pub fn end_with_setter(session: &str, agent: &str) -> Result<(), String> {
    let room = super::rooms::session_room(session)?;
    let lines = super::with_store(|s| s.end_repeating_of(session, agent, &room, now(), super::rooms::now_ms()))?;
    super::rooms::push_stored(&lines);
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
            // Board #297: a repeating wake's interval as tmm writes it, so no reader keeps a second formatter.
            v["every"] = serde_json::json!(w.every_secs.map(span_text));
            // Board #297b: a command's argument list, which both lists print; its pairs and directory are never shown.
            v["argv"] = w.argv_json.as_deref().and_then(|a| serde_json::from_str(a).ok()).unwrap_or(serde_json::Value::Null);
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
    // A command row addresses nobody (board #297b): no reader takes a recipient from it.
    w.argv_json.is_none() && addressed_by(&super::names::names(&w.session), w, name)
}

/// `addressed_to` by names already read (board #297: the fire reads them inside the store's transaction).
fn addressed_by(names: &crate::address::Names, w: &Wake, name: &str) -> bool {
    // Its addresses through the one resolution (board #20): a wake for a
    // label or previous label is a wake for the physical agent.
    crate::address::mention_names(&w.body).iter().any(|m| m == "all" || names.resolve(m) == names.resolve(name))
}

/// The body a fired wake posts: the `[wake]` marker in the `[reply]` shape
/// (orchestrator 08:20), and when a restart fires it late, when it was due.
pub fn fired_body(w: &Wake, now: i64) -> String {
    if now - w.due_at > LATE_SECS {
        let due = chrono::DateTime::from_timestamp(w.due_at, 0)
            .map(|t| t.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_default();
        // A repeating wake also says how many of its later times passed meanwhile (board #297).
        let missed = w.every_secs.map_or(0, |e| (now - w.due_at) / e.max(1));
        let missed = if missed > 0 { format!(", {missed} missed") } else { String::new() };
        format!("[wake] {} (late: was due {due}{missed})", w.body)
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

/// ONE occurrence of repeating wake `id` (board #297), read at `read_due` for the session `prepared` with its
/// `recipients` (as `fire_stored`'s). `before` is the first word the reads made before the store gave (the project's
/// up read, then who can receive it); otherwise the previous posted line's held read is made here, in the
/// transaction, and the occurrence is posted, or skipped with its word. The first skip of a run records ONE room line,
/// to its setter when the setter is not a recipient (by the one reading of a wake's recipients), else to nobody.
/// `Some((occurred, room, notice))`: `notice` is true when the setter is to be typed that line. None when another
/// firing or a cancel won this occurrence. A failure rolls it back and the occurrence stays due.
pub fn occur_stored(
    id: i64,
    read_due: i64,
    prepared: &str,
    recipients: &[String],
    before: Option<&'static str>,
    lines: impl FnOnce(&super::store::Store, &super::store::HubMsg) -> Vec<super::store::post_requests::HeldLine>,
) -> Result<Option<(Occurred<bool>, String)>, String> {
    super::with_store(|s| {
        let mut room = String::new();
        let occurred = s.wake_occur(id, read_due, now(), super::rooms::now_ms(), |s, w| {
            if w.session != prepared {
                return Err(format!("its session moved to {} while it fired; kept due", w.session));
            }
            let project = super::projects::project_for_session_in(s, &w.session)?;
            let names = match &project {
                Some(p) => s.agent_names(&p.id).map(super::names::Names::new).unwrap_or_else(|e| {
                    eprintln!("[wake] {}: agent labels unreadable, names as they are: {e}", w.id);
                    super::names::Names::default()
                }),
                None => super::names::Names::default(),
            };
            room = super::Resolved::of(&w.session, project).room;
            let word = before.or_else(|| match w.last_msg.as_deref().map(|m| s.msg_held(m)) {
                Some(Err(_)) => Some(SKIP_HELD_UNREAD),
                Some(Ok(true)) => Some(SKIP_HELD),
                _ => None,
            });
            let Some(word) = word else {
                let body = fired_body(w, now());
                let to = names.addressed(&body);
                if to != recipients {
                    return Err(format!("its recipients changed while it fired ({recipients:?} prepared, {to:?} now); kept due"));
                }
                let to_json = serde_json::to_string(&to).unwrap_or_else(|_| "[]".into());
                return Ok((false, Occurrence::Posted { room: room.clone(), to_json, body }));
            };
            if is_skip(w.last_word.as_deref()) {
                return Ok((false, Occurrence::Skipped { word: word.into(), line: None }));
            }
            let notice = !addressed_by(&names, w, &w.sender);
            let to_json = if notice { serde_json::to_string(&[&w.sender]).unwrap_or_else(|_| "[]".into()) } else { "[]".into() };
            let body = format!("[tmm] wake {} {word}", named(w));
            Ok((notice, Occurrence::Skipped { word: word.into(), line: Some((room.clone(), to_json, body)) }))
        }, lines)?;
        Ok(occurred.map(|o| (o, room)))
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

/// Did the fire of wake `id`, read due at `due_at`, leave it where it was? Only then does the sleeper back off: a
/// repeating wake stays first and pending after a GOOD occurrence, at a later due time (validator-2, #297).
fn stuck(id: i64, due_at: i64, first: Option<&Wake>) -> bool {
    first.is_some_and(|n| n.id == id && n.due_at == due_at)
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
                    let stuck = tokio::task::spawn_blocking(move || stuck(id, due_at, pending(None).first())).await.unwrap_or(false);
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

/// Board #297b: a repeating command's rows, in a file of their own.
#[cfg(test)]
#[path = "wakes_task_tests.rs"]
mod task_tests;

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
        let w = |id: i64, session: &str, due_at: i64| Wake { id, session: session.into(), sender: "lead".into(), body: format!("@dev {id}"), due_at, created_at: 1, ..Default::default() };
        let name_of = |s: &str| (s == "s-web").then(|| "web".to_string());
        let a = listed(Ok(vec![w(3, "s-web", 100), w(1, "s-loose", 200), w(2, "s-web", 200)]), name_of).unwrap();
        let got: Vec<(i64, Option<&str>)> = a["wakes"].as_array().unwrap().iter().map(|v| (v["id"].as_i64().unwrap(), v["project"].as_str())).collect();
        assert_eq!(got, vec![(3, Some("web")), (1, None), (2, Some("web"))], "the store's order kept, each named");
        assert_eq!(a["wakes"][0]["body"], "@dev 3");
        // Board #297: a repeating row carries its interval and its last occurrence; its last line's id stays the store's.
        let every = Wake { every_secs: Some(1800), last_due: Some(90), last_word: Some("posted".into()), last_msg: Some("m-id".into()), ..w(4, "s-web", 300) };
        let r = &listed(Ok(vec![every]), name_of).unwrap()["wakes"][0];
        assert_eq!((r["every_secs"].as_i64(), r["every"].as_str(), r["last_due"].as_i64(), r["last_word"].as_str()), (Some(1800), Some("30m"), Some(90), Some("posted")));
        assert!(r.get("last_msg").is_none(), "not listed");
        assert!(a["wakes"][0]["every_secs"].is_null(), "a one-shot has none");
        let e = listed(Err("disk I/O error".into()), name_of).unwrap_err();
        assert_eq!(e, "the scheduled wakes could not be read: disk I/O error");
    }

    /// Board #297 (ruling 297-1 (6)): each bound refused in its words: an interval under 10 minutes or over 7 days,
    /// an 11th repeating wake in a project (a one-shot still fits), and what a one-shot refuses. Without a first time
    /// a repeating wake first comes one interval from now.
    #[test]
    fn a_repeating_wake_is_refused_beyond_its_bounds_by_name() {
        let s = session();
        let now = now();
        assert_eq!(schedule_every(&s, "lead", "@dev x", 599, None).unwrap_err(), "a repeating wake can be at most once every 10 minutes (--every 10m or longer)");
        assert_eq!(schedule_every(&s, "lead", "@dev x", 7 * 86_400 + 1, None).unwrap_err(), "a repeating wake must come at least once every 7 days (--every 7d or shorter)");
        assert!(schedule_every(&s, "lead", "no address", 600, None).unwrap_err().contains("recipient"));
        assert!(schedule_every(&s, "lead", "@dev /compact", 600, None).unwrap_err().contains("/command"));
        assert!(schedule_every(&s, "lead", "@dev x", 600, Some(now - 3600)).unwrap_err().contains("passed"));
        let w = schedule_every(&s, "lead", "  @dev every ten  ", 600, None).unwrap();
        assert_eq!((w.body.as_str(), w.every_secs, w.due_at - w.created_at), ("@dev every ten", Some(600), 600));
        assert_eq!(schedule_every(&s, "lead", "@dev a week", 7 * 86_400, Some(now + 60)).unwrap().due_at, now + 60);
        for i in 2..MAX_REPEATING {
            schedule_every(&s, "lead", &format!("@dev {i}"), 3600, None).unwrap();
        }
        assert_eq!(schedule_every(&s, "lead", "@dev eleventh", 3600, None).unwrap_err(), "10 repeating wakes are already set in this project; cancel one first");
        assert!(schedule(&s, "lead", "@dev a one-shot still fits", now + 60).is_ok());
    }

    /// The sleeper backs off only for a fire that left its wake where it was (validator-2, #297): a repeating wake
    /// moved by a good occurrence is first again at a LATER time, and is not stuck.
    #[test]
    fn the_sleeper_backs_off_only_for_a_wake_its_fire_left_due() {
        let at = |id: i64, due_at: i64| Wake { id, due_at, ..Default::default() };
        assert!(stuck(7, 100, Some(&at(7, 100))), "the same row, the same time: its fire failed");
        assert!(!stuck(7, 100, Some(&at(7, 700))), "moved to its next time by a good occurrence");
        assert!(!stuck(7, 100, Some(&at(8, 100))), "another wake is first");
        assert!(!stuck(7, 100, None));
        // Over the store's clock: a good occurrence of a repeating wake leaves it at its next time, not stuck; a fire
        // that wrote nothing (another won it) leaves it where it was.
        let s = session();
        let w = due_every(&s, "lead", "@human SLEEPER-297");
        let (o, _) = occur_stored(w.id, w.due_at, &w.session, &fired_recipients(&w), Some(SKIP_NOT_UP), |_, _| Vec::new()).unwrap().unwrap();
        assert_eq!(o.word, SKIP_NOT_UP);
        assert!(!stuck(w.id, w.due_at, due(w.id).unwrap().as_ref()), "moved: the next decision is its next time");
        let later = due(w.id).unwrap().unwrap();
        assert!(occur_stored(w.id, later.due_at, &w.session, &[], None, |_, _| Vec::new()).unwrap().is_none(), "not come yet: nothing written");
        assert!(stuck(w.id, later.due_at, due(w.id).unwrap().as_ref()), "left where it was");
    }

    #[test]
    fn an_interval_is_written_as_tmm_reads_it() {
        for (secs, text) in [(600, "10m"), (1800, "30m"), (5400, "1h30m"), (86_400, "1d"), (604_800, "7d"), (601, "10m1s")] {
            assert_eq!(span_text(secs), text);
        }
    }

    /// A repeating wake due now in `s`, from `sender`, with `body`.
    fn due_every(s: &str, sender: &str, body: &str) -> Wake {
        let now = now();
        let id = super::super::with_store(|st| st.insert_wake_every(s, sender, body, now, 600, now - 600)).unwrap();
        due(id).unwrap().unwrap()
    }

    fn occur(w: &Wake, before: Option<&'static str>) -> (String, Option<String>, Option<String>, bool) {
        let to = fired_recipients(w);
        let (o, _) = occur_stored(w.id, w.due_at, &w.session, &to, before, |_, _| Vec::new()).unwrap().expect("this occurrence");
        (o.word, o.msg.as_ref().map(|m| m.body.clone()), o.msg.map(|m| m.to_json), o.extra)
    }

    fn redue(w: &Wake) -> Wake {
        super::super::with_store(|st| st.exec_test_sql(&format!("UPDATE wakes SET due_at = {} WHERE id = {}", now(), w.id))).unwrap();
        due(w.id).unwrap().unwrap()
    }

    /// Board #297 (ruling 297-2): the words. A word the reads before the store gave is stored as it is, even when a
    /// later one applies too (the previous line still held). The first skip of a run records ONE line, to its setter
    /// only when the setter is not a recipient; a later skip records none; a posted occurrence ends the run. The held
    /// read is the store's: a held line of the last posted message skips, and a failed read is its own word.
    #[test]
    fn each_occurrence_takes_the_first_word_that_stops_it_and_a_run_of_skips_is_said_once() {
        let s = session();
        let w = due_every(&s, "lead", "@dev EVERY-297 check");
        let (word, body, _, _) = occur(&w, None);
        assert_eq!((word.as_str(), body.as_deref()), ("posted", Some("[wake] @dev EVERY-297 check")));
        let w = redue(&w);
        let last = w.last_msg.clone().expect("the posted line's id");
        super::super::with_store(|st| st.insert_held_delivery(&s, "dev", "[wake] @dev EVERY-297 check", 0, 1, &last)).unwrap();
        // Two apply (the project not up, and the previous one still held): the earlier word is stored.
        let (word, body, to, notice) = occur(&w, Some(SKIP_NOT_UP));
        assert_eq!(word, SKIP_NOT_UP);
        assert_eq!((body, to.as_deref(), notice), (Some(format!("[tmm] wake #{} (every 10m: @dev EVERY-297 check) skipped: its project is not up", w.id)), Some("[\"lead\"]"), true), "the setter is not a recipient: to it");
        let w = redue(&w);
        let (word, body, _, notice) = occur(&w, None);
        assert_eq!((word.as_str(), body, notice), (SKIP_HELD, None, false), "a later skip of the run says nothing");
        assert_eq!(due(w.id).unwrap().unwrap().last_msg.as_deref(), Some(last.as_str()), "kept across skips");
        super::super::with_store(|st| st.exec_test_sql("ALTER TABLE deliveries RENAME TO deliveries_297")).unwrap();
        let w = redue(&w);
        let unread = std::panic::catch_unwind(|| occur(&w, None));
        super::super::with_store(|st| st.exec_test_sql("ALTER TABLE deliveries_297 RENAME TO deliveries")).unwrap();
        assert_eq!(unread.unwrap().0, SKIP_HELD_UNREAD, "a failed held read is never clearance");
        super::super::with_store(|st| st.exec_test_sql(&format!("DELETE FROM deliveries WHERE msg_id = '{last}'"))).unwrap();
        let w = redue(&w);
        assert_eq!(occur(&w, None).0, "posted", "delivered: posted again, which ends the run");
        let w = redue(&w);
        assert!(occur(&w, Some(SKIP_NO_ONE)).1.is_some(), "a new run's first skip is said again");
    }

    /// Board #297 (ruling 297-1 (6) form (a), validator-2's precision (2)): the first-skip line is typed to the setter
    /// only when the setter is NOT a recipient, by the one reading of a wake's recipients: itself by name, `@all`, and
    /// an old label of its own resolved to it are each a recipient (recorded, typed to nobody).
    #[test]
    fn the_first_skip_line_goes_to_its_setter_only_when_the_setter_is_not_a_recipient() {
        let s = session();
        let pid = super::super::project_for_session(&s).ok().flatten().map(|p| p.id);
        assert!(pid.is_none(), "a session that is no project: the names are the physical ones");
        for (body, typed) in [("@lead self", false), ("@all stand-up", false), ("@dev @lead both", false), ("@dev only", true)] {
            let w = due_every(&s, "lead", body);
            let (word, line, to, notice) = occur(&w, Some(SKIP_NOT_UP));
            assert_eq!(word, SKIP_NOT_UP);
            assert!(line.is_some(), "{body}: recorded");
            assert_eq!((notice, to.as_deref()), (typed, Some(if typed { "[\"lead\"]" } else { "[]" })), "{body}");
            cancel(&s, w.id, "lead").unwrap();
        }
    }

    /// Board #297 (ruling 297-1 (7)): the person's cancel of an agent's repeating wake records one line to the setter
    /// and returns the wake for its notice; the setter's own cancel, a one-shot's and the person's own say nothing.
    #[test]
    fn the_persons_cancel_of_an_agents_repeating_wake_says_so_once() {
        let s = session();
        let room = format!("proj:{s}");
        let lines = || super::super::rooms::history_page(&room, None, 50)["messages"].as_array().unwrap().iter().map(|m| (m["body"].as_str().unwrap().to_string(), m["to"].clone())).collect::<Vec<_>>();
        let by_person = schedule_every(&s, "lead", "@dev standup", 3600, None).unwrap();
        let told = cancel(&s, by_person.id, "human").unwrap().expect("its setter is told");
        assert_eq!(told.id, by_person.id);
        assert_eq!(lines().len(), 1);
        assert_eq!(lines()[0].0, format!("[tmm] wake #{} (every 1h: @dev standup) of lead was cancelled by the person", by_person.id));
        for (sender, by, every) in [("lead", "lead", true), ("lead", "human", false), ("human", "human", true)] {
            let w = if every { schedule_every(&s, sender, "@dev x", 3600, None).unwrap() } else { schedule(&s, sender, "@dev x", now() + 60).unwrap() };
            assert!(cancel(&s, w.id, by).unwrap().is_none(), "{sender} cancelled by {by}");
        }
        assert_eq!(lines().len(), 1, "no other line");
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
        let wake = |body: &str| Wake { id: 1, session: "s".into(), sender: "lead".into(), body: body.into(), due_at: 0, created_at: 0, ..Default::default() };
        assert!(addressed_to(&wake("@dev check the build"), "dev"));
        assert!(!addressed_to(&wake("@dev check the build"), "qa"));
        assert!(addressed_to(&wake("@all stand-up"), "qa"), "@all reaches every agent");
        assert!(addressed_to(&wake("@qa @dev both"), "dev"));
        assert!(!addressed_to(&wake("mail dev@qa.example"), "qa"), "an address is not a mention");
    }

    #[test]
    fn a_late_fire_says_when_it_was_due() {
        let w = Wake { id: 1, session: "s".into(), sender: "lead".into(), body: "@dev go".into(), due_at: 1_000_000, created_at: 0, ..Default::default() };
        assert_eq!(fired_body(&w, 1_000_030), "[wake] @dev go");
        let late = fired_body(&w, 1_000_000 + 3600);
        assert!(late.starts_with("[wake] @dev go (late: was due "), "{late}");
        assert!(!late.contains("missed"), "a one-shot misses nothing: {late}");
        // Board #297: a repeating wake read 3600 s late on a 600 s interval: six later times passed meanwhile.
        let every = Wake { every_secs: Some(600), ..w.clone() };
        let late = fired_body(&every, 1_000_000 + 3600);
        assert!(late.starts_with("[wake] @dev go (late: was due ") && late.ends_with(", 6 missed)"), "{late}");
    }
}
