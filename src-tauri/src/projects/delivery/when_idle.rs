//! A `/command` held for its agent's next idle edge (`tmm send "@x /clear"
//! --when-idle`, board #45): the decision, the typing, the wait for a reset's
//! effect, and what a stop or restart does to one. It lives in the ONE
//! deliveries queue (`super`): `flush_locked` hands it a waiting command first
//! in line, and `stop_cli` / `replace_cli` hand it the window's ending. The
//! rules and their reasons are in hub-composer.md § `--when-idle`.

use super::*;

/// May a held `/command` be typed into `window` now (board #45)? Only at its
/// idle edge, by turn facts and #38's readiness, never by the pane and never
/// by `HOLD_MAX_SECS` (a reset typed into a running turn is the 07:38
/// incident): the turn is KNOWN and not busy, no line typed into it still
/// owes its echo (#281: a delivery just typed has started a turn the hooks
/// have not reported yet, the 06:25 incident), the window is not starting
/// (#38) or held by a restore (#422), and a CLI that loses typed text is
/// ready (#404). Asked under the window lock.
fn command_idle(session: &str, window: &str) -> bool {
    !reply_owed(session, window)
        && telemetry::turn_known(session, window)
        && strict_occupied(session, window) != Some(true)
        && !telemetry::turn_busy(session, window)
        && telemetry::in_flight_row(session, window).is_none()
        && !super::super::restore_hold::held(session, window)
        && !starting(session, window)
}

/// Does the window's latest end still owe its final reply to the room (board #67, rulings 67-2 to 67-6)? The
/// end hook writes the end fact, posts the reply, then flushes; a competing flush (the feed read's `flush_idle`,
/// the capture tick, the start flush) between the two typed a held command before the reply was recorded.
/// DERIVED from one durable fact, keyed by the end: the end's own row carries the OBLIGATION
/// (`telemetry::record_owing_end`, `via` = `OWES_REPLY`, the end fact's one INSERT), and the post made for THAT
/// end discharges it in the room row's transaction (`via` → `REPLIED`, `rooms::post_routed_discharging`). No
/// other post (a provider notice, any `None`) writes a discharge, and the transcript row is never read, so a
/// purge or archive changes nothing. An owing end whose row could not be written publishes nothing (the turn
/// stays as it was); a store that cannot be read counts as owed; with no durable log at all (a unit test that
/// did not opt in) nothing is owed.
fn reply_owed(session: &str, window: &str) -> bool {
    telemetry::latest_end_owing(session, window).map_or(true, |owing| owing.is_some())
}

/// The room id of the final reply of the end written as activity row `row` (board #67).
pub fn reply_id(row: i64) -> String {
    format!("reply-{row}")
}

/// Is `id` one `reply_id` makes (board #270)? Read by its maker, as a round trip: the text after the prefix is an
/// `i64` and `reply_id` of it is `id` again. A client's id is never one: it would take the row a final reply needs.
pub fn is_reply_id(id: &str) -> bool {
    id.strip_prefix("reply-").and_then(|n| n.parse::<i64>().ok()).is_some_and(|n| reply_id(n) == id)
}

/// The room id of a provider's notice a final reply's road posts (board #271, the arm with no end): server-made and
/// random, with a ':' that a client's id cannot carry (#270's rule).
pub fn notice_id() -> String {
    format!("notice:{}", uuid::Uuid::new_v4())
}

/// Is `id` one `notice_id` makes? Read by its maker, as a round trip: the text after the prefix is a uuid, written as
/// `notice_id` writes it.
pub fn is_notice_id(id: &str) -> bool {
    id.strip_prefix("notice:").and_then(|u| uuid::Uuid::parse_str(u).ok()).is_some_and(|u| format!("notice:{u}") == id)
}

/// Is `msg` a final reply's RETURN (board #271): an end's reply or a provider's notice, known POSITIVELY by the ids
/// only the server makes for them, never by a line's text.
pub fn is_return(msg: &crate::projects::store::HubMsg) -> bool {
    is_reply_id(&msg.id) || is_notice_id(&msg.id)
}

/// May `from` send the `/command` `name` to ITSELF (board #67)? Only a context command its backend
/// declares (`Backend::context_commands`), and only with `--when-idle`: typed now it would land in the
/// very turn that sent it. Held, it is typed at the window's idle edge after that turn has ended and its
/// reply is recorded (`command_idle`); if the window is already idle (a detached script that inherited
/// `TMM_AGENT`), that is now. The guard's words live here, for `hub_command` and `tmm send` alike.
pub fn self_command(from: &str, backend: Option<crate::backends::Backend>, name: &str, when_idle: bool) -> Result<(), String> {
    let declared = backend.map(|b| b.context_commands()).unwrap_or(&[]);
    if !when_idle {
        return Err(self_refusal(from));
    }
    if declared.contains(&name) {
        return Ok(());
    }
    let cli = backend.map(|b| b.name()).unwrap_or("its CLI");
    Err(if declared.is_empty() {
        format!("'{from}' cannot send {name} to itself: {cli} declares no context command an agent can schedule for itself")
    } else {
        format!("'{from}' cannot send {name} to itself: only its context commands ({}) can wait for its own idle edge", declared.join(", "))
    })
}

/// The refusal of a command an agent sends to itself without `--when-idle`, naming the form that works.
pub fn self_refusal(from: &str) -> String {
    format!("'{from}' cannot send a command to itself now: it would be typed into this turn; a context command waits for the turn's end: tmm send \"@{from} /compact\" --when-idle")
}

/// What `command_when_idle` did with one window's command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhenIdle {
    /// The window was at its idle edge: typed now.
    Typed,
    /// Held for the idle edge: the row id, what `tmm send --cancel` names.
    Waiting(i64),
}

/// `tmm send "@x /cmd" --when-idle` for one window (board #45): the command
/// becomes a held row in the ONE deliveries queue, behind every line already
/// held and ahead of every line sent later, and is typed alone and verbatim
/// at the window's idle edge (`release_command`). The decision is made under
/// the window lock and the turn-fact lock, in the same step as the typing, so
/// no delivery can start a turn between "is it idle?" and the keys. `msg_id`
/// is its room line's id: its sender is read from that line; `from` is that sender, for the answer when the
/// write began and failed (board #288). `Err`: the row
/// could not be written (`not held: …`), or the door refused it for good when
/// it was released at once (its reason, board #286: too long for one tmux
/// command, retired and said undelivered), both before any key; or, released
/// at once, its write began and failed (the unconfirmed sentence: its text may
/// be in the composer; it is never typed again).
pub fn command_when_idle(session: &str, window: &str, target: &str, command: &str, msg_id: &str, from: &str) -> Result<WhenIdle, String> {
    let lock = window_lock(session, window);
    let _guard = lock.lock().unwrap();
    let _order = telemetry::delivery_decision();
    let first = telemetry::held_rows(session, window).is_empty();
    // Held for the window's lifetime now (board #116), so its idle edge never
    // types it into a same-name agent created after it; unreadable: nothing
    // is held (F1), and the caller says why.
    let home = super::bind_lifetime(session, window, None).map_err(|why| format!("not held: {}", why.reason()))?;
    let id = telemetry::record_held_command(session, window, command, msg_id, home.as_deref()).map_err(|e| format!("not held: {e}"))?;
    let row = first.then(|| telemetry::held_rows(session, window).into_iter().find(|r| r.id == id)).flatten();
    // Typed now, it is said by the caller's own line (`hub_command`); the answer is what the release did.
    match row.map(|row| release_command(session, window, target, &row, false, Some(&_order), home.as_deref())) {
        Some(Released::Typed) => Ok(WhenIdle::Typed),
        Some(Released::Refused(why)) => Err(why),
        // Its write began and failed (board #288, ruling 288-2 (1)): the unconfirmed line's own sentence, of THIS
        // command, sent by `from` now.
        Some(Released::Unconfirmed) => Err(super::unconfirmed_line(window, from, &super::short_when(chrono::Local::now().timestamp_millis(), chrono::Local::now()), &[])),
        Some(Released::Kept) | None => Ok(WhenIdle::Waiting(id)),
    }
}

/// When each typed command was typed, in nanoseconds since the epoch, by row
/// id (board #45 round 2): a `SessionStart` is its effect only if PRODUCED
/// strictly after this (reviewer 16:16: whole seconds let an earlier
/// same-source hook of that second count for a later command). Taken just
/// before the keys go in. In memory: after a gateway restart a typed command
/// has none, so no event can be ordered after it, and its lines wait for the
/// notice and a cancel.
fn typed_at() -> &'static Mutex<HashMap<i64, u128>> {
    static AT: OnceLock<Mutex<HashMap<i64, u128>>> = OnceLock::new();
    AT.get_or_init(Default::default)
}

/// Now, in nanoseconds since the epoch: the clock the notify helper's
/// `date +%s.%N` reads on the same host.
fn now_ns() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)
}

/// Test seam: record a typed command's typing time, for a test that marks a
/// row typed without `release_command` (the real-inbox test).
#[cfg(test)]
pub(crate) fn note_typed_at(id: i64, ns: u128) {
    typed_at().lock().unwrap().insert(id, ns);
}

/// Test seam: a typed command's recorded typing time.
#[cfg(test)]
pub(crate) fn typed_at_ns(id: i64) -> Option<u128> {
    typed_at().lock().unwrap().get(&id).copied()
}

/// The thread a window ran before its `NewThread` command was typed (board
/// #45), by row id: only a KNOWN one (reviewer 16:05: `pane_thread` answers
/// `None` for unreadable as for absent, and an unknown baseline would let any
/// thread readable later pass for a reset). In memory: after a gateway restart
/// a typed command has none either. With none, its effect cannot be proven,
/// and its lines wait for the notice and a cancel.
fn threads_before() -> &'static Mutex<HashMap<i64, String>> {
    static BEFORE: OnceLock<Mutex<HashMap<i64, String>>> = OnceLock::new();
    BEFORE.get_or_init(Default::default)
}

/// Type a waiting `/command` that is first in line, if the window is at its
/// idle edge (board #45): ALONE, verbatim (no stamp, no `＠`), through the one
/// send door, never in the same flush as a line behind it. Its row is marked
/// typed BEFORE the keys go in (an effect racing the Enter finds it) and put
/// back to waiting if the pane refuses them. A command whose backend declares
/// an effect (`Backend::command_effect`) keeps its row until that effect is
/// seen, holding every line behind it; one with none is retired once typed,
/// and the lines behind it go at the next trigger. The receipt rides the
/// command's own room line, as `hub_command`'s does. `later`: it waited, so
/// its typing is said in the room under its sender. It answers what it did
/// (`Released`), so a caller's answer is decided positively, never from the
/// row being gone (board #286, ruling 286-2 (1)).
///
/// The idle decision and the keys are ONE step under the window lock AND the
/// turn-fact lock (validator-2's 15:27 finding: a flush trigger released it
/// under the window lock alone, so a prompt edge could land between "idle"
/// and the keys). A caller that holds the turn-fact lock passes it (`order`,
/// the delivery decision); otherwise it is taken here. It is not reentrant,
/// so the receipt is recorded under the same guard (15:25: a second take of
/// it deadlocked claude's `/goal`).
pub(super) fn release_command(session: &str, window: &str, target: &str, row: &super::super::store::DeliveryRow, later: bool, order: Option<&std::sync::MutexGuard<'static, ()>>, expect: Option<&str>) -> Released {
    let own;
    let order = match order {
        Some(order) => order,
        None => {
            own = telemetry::delivery_decision();
            &own
        }
    };
    if !command_idle(session, window) {
        return Released::Kept;
    }
    let backend = recipe_backend(session, window);
    let (name, args) = row.line.split_once(char::is_whitespace).map_or((row.line.as_str(), ""), |(n, a)| (n, a.trim()));
    let effect = backend.and_then(|b| b.command_effect(name));
    let before = (effect == Some(crate::backends::CommandEffect::NewThread))
        .then(|| backend.zip(super::super::managed_home(session, window)).and_then(|(b, home)| b.current_thread(&home)));
    typed_at().lock().unwrap().insert(row.id, now_ns());
    if !matches!(telemetry::set_command_typed(row.id, true), Ok(true)) {
        typed_at().lock().unwrap().remove(&row.id);
        return Released::Kept;
    }
    let receipt = backend.and_then(|b| b.command_echo(name, args)).and_then(|echo| telemetry::record_command_delivery_held(order, session, window, &echo, &row.msg_id));
    super::super::vitals::forget_context(session, window);
    let written = type_verbatim(session, window, target, &row.line, expect);
    // Board #304: once the write BEGAN (typed, or began and failed) the row never waits again, so the held warn's
    // once-mark is spent: cleared here, before the arms, the effect road's notice gets its own once.
    if matches!(written, Ok(()) | Err(crate::tmux::WriteFailed::Invoked(_))) {
        if let Err(e) = super::super::with_store(|s| s.clear_command_mark(row.id)) {
            eprintln!("⚠️  {session}:{window}: a held command's once-mark was not cleared ({e}); its 'has not taken effect' line may not be said");
        }
    }
    match written {
        Ok(()) => {
            match effect {
                None => {
                    telemetry::forget_delivery(row.id);
                    typed_at().lock().unwrap().remove(&row.id);
                }
                Some(_) => {
                    if let Some(before) = before.flatten() {
                        threads_before().lock().unwrap().insert(row.id, before);
                    }
                }
            }
            if later {
                say_command(session, row, &format!("[tmm] {} → {window} (its turn ended)", row.line));
            }
            super::super::vitals::sniff_window_soon(session, window);
            Released::Typed
        }
        // Board #288 (ruling 288-1): the write BEGAN and failed, so its text may be in the composer: decided by the
        // variant BEFORE any store write, the command is never set back to waiting and never typed again (261-4, as
        // for lines). Nothing ever says that no key landed.
        Err(crate::tmux::WriteFailed::Invoked(e)) => {
            eprintln!("⚠️  a held command's write to {session}:{window} failed after it began ({}); not typed again", e.trim());
            if effect.is_some() {
                // An EFFECT is the one thing that can still show it landed: the row stays typed for the existing
                // road (retired when the effect is seen; 'has not taken effect' once, the tail held, as #45 requires).
                if let Some(before) = before.flatten() {
                    threads_before().lock().unwrap().insert(row.id, before);
                }
                return Released::Unconfirmed;
            }
            // No effect: nothing can confirm it later, so its held row leaves now. An ECHO receipt (a /goal) is KEPT,
            // so a late echo can still settle it. Later: the one retire, in the unconfirmed line's own forms. Inside
            // the request: the answer is the sentence, the row forgotten and the warn written (two writes: a named
            // limit, agent-status.md).
            typed_at().lock().unwrap().remove(&row.id);
            if later {
                super::undelivered::retire_as(session, window, std::slice::from_ref(row), super::undelivered::Retired::Unconfirmed);
            } else {
                telemetry::forget_delivery(row.id);
                telemetry::record_warn(session, window, &super::undelivered::unconfirmed_warn(&row.line));
            }
            Released::Unconfirmed
        }
        Err(failed) => {
            // Nothing was typed (Before, TooLong, Replaced; ruling 288-2 (5)): one reset, then the variant decides.
            if let Some(id) = receipt {
                telemetry::forget_delivery(id);
            }
            let _ = telemetry::set_command_typed(row.id, false);
            typed_at().lock().unwrap().remove(&row.id);
            // Too long for one tmux command (board #286: never typeable by keys), or another lifetime (board #116;
            // its typed variant since #288): never typed, not kept. ONE form per refusal, by whether its caller is
            // still there (ruling 286-2 (1), note 34; 286-3 for the lifetime): released later, the one retire (room
            // line, sender told); inside the request, the plain road's form: the row deleted (the door a typed
            // command with no effect leaves by), the feed's warn, the answer.
            let refused = match &failed {
                crate::tmux::WriteFailed::TooLong { .. } => Some(failed.clone().text()),
                crate::tmux::WriteFailed::Replaced => Some(super::REPLACED_REASON.to_string()),
                _ => None,
            };
            let e = failed.text();
            if let Some(why) = refused {
                if later {
                    super::retire_undelivered(session, window, std::slice::from_ref(row), &why);
                } else {
                    telemetry::forget_delivery(row.id);
                    telemetry::record_undelivered(session, window, &row.line, why.trim());
                }
                return Released::Refused(why);
            } else if !kept_at_write(&e) {
                telemetry::record_held_blocked(session, window, std::slice::from_ref(row), e.trim());
            }
            Released::Kept
        }
    }
}

/// What `release_command` did with a waiting command (board #286, ruling 286-2 (1)).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Released {
    /// Its keys went in.
    Typed,
    /// Still waiting: the window is not at its idle edge, or the pane refused it for now.
    Kept,
    /// Retired undelivered, never to be typed (too long for one tmux command; another lifetime): the reason said.
    Refused(String),
    /// Its write began and failed (board #288): never typed again; the caller says it in the unconfirmed sentence.
    Unconfirmed,
}

/// A room line about a held command, under the sender of the line it was
/// accepted under (its `msg_id`), `tmm` when that line cannot be found.
fn say_command(session: &str, row: &super::super::store::DeliveryRow, body: &str) {
    // One-shot (board #121): a failed project read drops the line, said here; the
    // held row's own state is the outcome.
    let room = match super::super::rooms::session_room(session) {
        Ok(room) => room,
        Err(e) => {
            eprintln!("delivery: '{body}' was not written to the room: its project could not be read: {e}");
            return;
        }
    };
    let from = super::super::rooms::message_by_ref(&room, &row.msg_id).and_then(|m| m["from"].as_str().map(str::to_string)).unwrap_or_else(|| NOTICE_SENDER.to_string());
    if let Err(e) = super::super::rooms::post(&room, &from, body) {
        eprintln!("delivery: '{body}' was not written to the room: {e}");
    }
}

/// What the locked step found for the typed command first in `window`'s line (board #304).
enum Effect {
    /// None first, its effect not seen, or (the tick) not yet late, or its notice already claimed.
    Waiting,
    /// Its effect was seen: its row retired, the lines behind it to be offered at once.
    Took,
    /// The tick alone: past its timeout and its one notice CLAIMED under the lock, to be said after it.
    Late(super::super::store::DeliveryRow, std::time::Duration),
}

/// The typed command first in `window`'s line has taken effect: its row is
/// retired and the lines behind it are offered at once (board #45). Under
/// the window lock, on the row read under it. `late`: the tick's timeout; the age and the claim are made on THAT row in
/// the same locked step (board #304, ruling 304-2): under the lock a typed row is a row LEFT typed, never an attempt in
/// progress, because release holds the lock from the flip to the write's result. The hook passes none.
fn command_took_effect(session: &str, window: &str, seen: impl Fn(crate::backends::CommandEffect, &super::super::store::DeliveryRow) -> bool, late: Option<std::time::Duration>) -> Effect {
    let lock = window_lock(session, window);
    let _guard = lock.lock().unwrap();
    let Some(row) = telemetry::held_rows(session, window).into_iter().next() else { return Effect::Waiting };
    if row.verbatim != Some(super::super::store::CommandHold::Typed) {
        return Effect::Waiting;
    }
    let name = row.line.split_whitespace().next().unwrap_or_default();
    if !recipe_backend(session, window).and_then(|b| b.command_effect(name)).is_some_and(|effect| seen(effect, &row)) {
        return match late {
            Some(wait) if super::super::now().saturating_sub(row.ts) >= wait.as_secs() && telemetry::warn_command_once(row.id) => Effect::Late(row, wait),
            _ => Effect::Waiting,
        };
    }
    telemetry::forget_delivery(row.id);
    threads_before().lock().unwrap().remove(&row.id);
    typed_at().lock().unwrap().remove(&row.id);
    Effect::Took
}

/// The CLI in `window` reported a `SessionStart` (board #45): the effect of a
/// typed `/clear` or `/compact` that declares it (claude; codex `/compact`).
/// Called by the hook path for every `SessionStart`; a window with no typed
/// command first in line changes nothing.
///
/// Only THIS command's effect counts (reviewer 16:04, orchestrator's round 2
/// rule): the source the reset produces (`startup`, `resume`, the other
/// reset's source or none leave the gate intact), PRODUCED strictly after the
/// command was typed, both to the nanosecond (`produced`, the helper's publish
/// time from the inbox file name, never the time it was consumed: a new CLI's
/// event consumed late is still old; `typed_at`). Reviewer 16:16: whole
/// seconds let an earlier same-source hook of the same second count. An
/// unknown time on either side (an old-format name, a gateway restarted since
/// the typing) never counts.
pub fn command_session_started(session: &str, window: &str, source: Option<&str>, produced: Option<u128>) {
    // Every SessionStart hook passes here (board #258): a conversation that started again has another context.
    super::super::vitals::forget_context(session, window);
    let ours = |effect, row: &super::super::store::DeliveryRow| {
        let after = produced.zip(typed_at().lock().unwrap().get(&row.id).copied()).is_some_and(|(p, t)| p > t);
        matches!(effect, crate::backends::CommandEffect::SessionStart(want) if source == Some(want)) && after
    };
    if matches!(command_took_effect(session, window, ours, None), Effect::Took) {
        flush(session, window);
    }
}

/// The capture tick's pass over typed commands (board #45): a `NewThread`
/// effect (codex `/clear`, `/new`) is seen when the pane's thread is no
/// longer the one it ran before the command; a command whose effect has not
/// come within its backend's start timeout (#38's) is said ONCE, and its
/// lines stay held (never typed on a timeout); `tmm send --cancel <id>`
/// releases them.
pub fn check_command_effects() {
    for session in telemetry::held_sessions() {
        // No read of the head row here: it is read once, under the window lock (command_took_effect). So a pass takes
        // the lock of every window holding a line (board #304): an unlocked skip would be the stale read again.
        for window in telemetry::held_windows(&session) {
            let backend = recipe_backend(&session, &window);
            // A KNOWN thread before and a different KNOWN thread now; anything
            // unknown proves nothing (reviewer 16:05).
            let changed = |effect, row: &super::super::store::DeliveryRow| {
                if effect != crate::backends::CommandEffect::NewThread {
                    return false;
                }
                let Some(before) = threads_before().lock().unwrap().get(&row.id).cloned() else { return false };
                let now = backend.zip(super::super::managed_home(&session, &window)).and_then(|(b, home)| b.current_thread(&home));
                now.is_some_and(|now| now != before)
            };
            match command_took_effect(&session, &window, changed, Some(command_effect_timeout(backend))) {
                Effect::Took => flush(&session, &window),
                // Said after the lock is released (nothing is posted under a window lock).
                Effect::Late(row, wait) => say_command(&session, &row, &format!(
                    "[tmm] {} → {window} has not taken effect after {} s; the lines behind it stay held — cancel: tmm send --cancel {}",
                    row.line, wait.as_secs(), row.id
                )),
                Effect::Waiting => {}
            }
        }
    }
}

/// How long a typed command may wait for its effect before it is said: the
/// backend's own start timeout (#38), else `HOLD_MAX_SECS`.
fn command_effect_timeout(backend: Option<crate::backends::Backend>) -> std::time::Duration {
    #[cfg(test)]
    if let Some(t) = *START_TIMEOUT_IN_TEST.lock().unwrap() {
        return t;
    }
    backend.and_then(|b| b.startup_confirmation()).map_or(std::time::Duration::from_secs(HOLD_MAX_SECS), |c| c.timeout)
}

/// What ended a window's CLI, for its held `/command`s (board #45).
#[derive(Clone, Copy)]
pub(super) enum Ending {
    Stop,
    Restart,
}

/// The held `/command`s a stop or a restart ends (board #45), under the
/// window lock, each said once in the room under its sender. A STOP ends
/// every one: a reset left waiting must never fire into whatever the agent
/// is next given (reviewer's retro on #45). A RESTART ends only a typed one
/// whose effect has not come: the CLI it was typed into is gone, so its effect
/// never will, and it is not typed again; one still waiting stays and is
/// typed at the new CLI's idle edge (#38's ready edge comes first). The lines
/// behind an ended one are no longer held by it.
pub(super) fn end_held_commands(session: &str, window: &str, ending: Ending) {
    use super::super::store::CommandHold::{Typed, Waiting};
    for row in telemetry::held_rows(session, window) {
        let said = match (ending, row.verbatim) {
            (Ending::Stop, Some(Waiting)) => format!("[tmm] {} → {window} was not typed: {window} was stopped", row.line),
            (Ending::Stop, Some(Typed)) => format!("[tmm] {} → {window}: {window} was stopped before it took effect", row.line),
            (Ending::Restart, Some(Typed)) => format!("[tmm] {} → {window}: {window} was restarted before it took effect; it is not typed again", row.line),
            _ => continue,
        };
        if telemetry::cancel_held_command(session, row.id, |_| Ok(())).is_ok() {
            threads_before().lock().unwrap().remove(&row.id);
    typed_at().lock().unwrap().remove(&row.id);
            say_command(session, &row, &said);
        }
    }
}

/// Cancel a held `/command` by its id (board #45, `tmm send --cancel <id>`,
/// `hub_command_cancel`), waiting or typed. Only its sender or the human may:
/// the wakes' courtesy rule against a teammate's mistake, not a security
/// boundary (tmm-cli.md § wakes); its sender is the room line it was accepted
/// under, whose id the row carries. Said in the room under `from`; the lines
/// held behind it are offered to the window again at once (typed now if its
/// turn is over, else at its end). `Err` names why not.
pub fn cancel_command(session: &str, id: i64, from: &str) -> Result<serde_json::Value, String> {
    // The sender check reads the room (board #121): a failed project read refuses the
    // cancel, never a lookup in a defaulted room that finds no sender and allows it.
    let room = super::super::rooms::session_room(session).map_err(|e| format!("project lookup failed: {e}"))?;
    let row = telemetry::cancel_held_command(session, id, |row| {
        let sender = super::super::rooms::message_by_ref(&room, &row.msg_id).and_then(|m| m["from"].as_str().map(str::to_string));
        match sender {
            Some(by) if by != from && from != "human" => Err(format!("command #{id} was sent by {by}; only they or the human can cancel it")),
            _ => Ok(()),
        }
    })?;
    threads_before().lock().unwrap().remove(&row.id);
    typed_at().lock().unwrap().remove(&row.id);
    let said = match row.verbatim {
        // Typed, its effect not seen yet: the lines behind it stop waiting.
        Some(super::super::store::CommandHold::Typed) => format!("[tmm] {} → {}: no longer waiting for it to take effect", row.line, row.window),
        _ => format!("[tmm] {} → {} cancelled before its turn ended", row.line, row.window),
    };
    if let Err(e) = super::super::rooms::post(&room, from, &said) {
        eprintln!("delivery: '{said}' was not written to the room: {e}");
    }
    flush(session, &row.window);
    Ok(serde_json::json!({ "id": id, "agent": row.window, "command": row.line, "cancelled": true }))
}

/// The one room line `hub_command` writes when it accepts a command (board
/// #45), under its sender: the windows it typed into now, then those that
/// hold it for their turn's end (`a, b wait for their turns to end`).
/// `tail` is `hub_command`'s own note (an app-run command's other windows).
pub fn accepted_line(text: &str, sent: &[String], waiting: &[(String, i64)], tail: &str) -> String {
    let names: Vec<&str> = waiting.iter().map(|(w, _)| w.as_str()).collect();
    let held = match names.len() {
        0 => String::new(),
        1 => format!("{} waits for its turn to end", names[0]),
        _ => format!("{} wait for their turns to end", names.join(", ")),
    };
    let to = [sent.join(", "), held].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("; ");
    format!("[tmm] {text} → {to}{tail}")
}

#[cfg(test)]
mod tests {
    use super::super::tests::{agent_with_recipe, busy, end, fake, setup, typed};
    use super::*;
    use crate::projects::telemetry::record_prompt;

    fn waiting(r: Result<WhenIdle, String>) -> i64 {
        match r {
            Ok(WhenIdle::Waiting(id)) => id,
            other => panic!("expected Waiting, got {other:?}"),
        }
    }
    fn held_lines(session: &str, window: &str) -> Vec<(String, Option<crate::projects::store::CommandHold>)> {
        telemetry::held_rows(session, window).into_iter().map(|r| (r.line, r.verbatim)).collect()
    }
    fn age_rows(session: &str, secs: u64) {
        crate::projects::with_store(|s| s.conn_for_test().execute("UPDATE deliveries SET ts = ts - ?2 WHERE session = ?1", rusqlite::params![session, secs as i64]).map_err(|e| e.to_string())).unwrap();
    }

    /// Board #45, the 07:38 incident (2026-11-05): a `/clear` for a BUSY agent
    /// landed queued in its composer and an assignment started work before it.
    /// Held instead: nothing typed into the running turn, not by the overdue
    /// rule either; the assignment sent later waits behind it; at the turn's
    /// end the command is typed ALONE, and the assignment only at the next
    /// trigger (no effect is declared for this window).
    #[test]
    fn a_command_for_a_busy_agent_waits_for_its_turn_end_and_goes_alone_before_later_lines() {
        let s = setup("idle-0738");
        busy(&s, "dev");
        waiting(command_when_idle(&s, "dev", "t", "/clear", "m1", "human"));
        assert!(deliver_as(&s, "dev", "t", "[tmm chat 2026-11-05 07:38] orchestrator: @dev the #47 brief", "m2", false));
        assert!(typed().is_empty(), "nothing enters the running turn: {:?}", typed());
        age_rows(&s, HOLD_MAX_SECS + 60);
        flush_at(&s, "dev", "t");
        assert!(typed().is_empty(), "never by the overdue rule: {:?}", typed());
        end(&s, "dev");
        flush_at(&s, "dev", "t");
        assert_eq!(typed(), ["/clear"], "alone, verbatim, at the turn's end");
        // validator-2's 15:27 finding: a flush trigger holds no turn-fact lock,
        // so the release takes it, and the keys go in under it.
        assert_eq!(VERBATIM_UNDER_TURN_LOCK.with(|v| v.borrow().clone()), [true], "typed under the turn-fact lock");
        assert_eq!(held_lines(&s, "dev").len(), 1, "the brief waits for the next trigger");
        flush_at(&s, "dev", "t");
        assert_eq!(typed(), ["/clear", "[tmm chat 2026-11-05 07:38] orchestrator: @dev the #47 brief"]);
    }

    /// Board #45, the 06:25 incident (2026-11-06): the agent read idle, but an
    /// automatic delivery had just been typed and started a turn the hooks had
    /// not reported yet; the `/clear` then queued behind the next brief. The
    /// typed line owes its echo (#281), so the command waits for THAT turn's
    /// end, and the brief sent after it waits behind it: it never enters the
    /// conversation the reset discards.
    #[test]
    fn a_command_waits_out_a_turn_a_delivery_just_started_and_the_next_brief_waits_behind_it() {
        let s = setup("idle-0625");
        let reply = "[tmm chat 2026-11-06 06:25] tmm: [board #47 reply] @dev CLEAR";
        assert!(deliver_as(&s, "dev", "t", reply, "m0", false));
        assert_eq!(typed(), [reply], "typed at once: the window was idle");
        waiting(command_when_idle(&s, "dev", "t", "/clear", "m1", "human"));
        assert!(deliver_as(&s, "dev", "t", "[tmm chat 2026-11-06 06:26] orchestrator: @dev the next brief", "m2", false));
        assert_eq!(typed(), [reply], "neither the command nor the brief: the reply's turn is under way");
        record_prompt(&s, "dev", reply);
        flush_at(&s, "dev", "t");
        assert_eq!(typed(), [reply], "its turn runs");
        end(&s, "dev");
        flush_at(&s, "dev", "t");
        assert_eq!(typed(), [reply, "/clear"]);
        flush_at(&s, "dev", "t");
        assert_eq!(typed().last().map(String::as_str), Some("[tmm chat 2026-11-06 06:26] orchestrator: @dev the next brief"));
    }

    /// Board #45: an idle agent with nothing in flight gets the command at
    /// once, in the same locked step as the decision; nothing stays held.
    #[test]
    fn a_command_for_an_idle_agent_is_typed_at_once() {
        let s = setup("idle-now");
        assert_eq!(command_when_idle(&s, "dev", "t", "/compact", "m1", "human"), Ok(WhenIdle::Typed));
        assert_eq!(typed(), ["/compact"]);
        assert!(held_lines(&s, "dev").is_empty());
    }

    /// Board #45: in a queue-mode agent the command takes its place among the
    /// held lines: the lines before it are one combined prompt WITHOUT it,
    /// typed at the turn's end; it is typed alone at the end of the turn they
    /// open; the lines after it come last.
    #[test]
    fn a_command_keeps_its_place_among_held_lines_and_is_never_combined() {
        let s = setup("idle-queue");
        busy(&s, "dev");
        let a = "[tmm chat 2026-11-06 08:00] lead: @dev before";
        let b = "[tmm chat 2026-11-06 08:02] lead: @dev after";
        assert!(deliver_as(&s, "dev", "t", a, "m1", true));
        waiting(command_when_idle(&s, "dev", "t", "/clear", "m2", "human"));
        assert!(deliver_as(&s, "dev", "t", b, "m3", true));
        end(&s, "dev");
        flush_at(&s, "dev", "t");
        assert_eq!(typed(), [a], "the lines before it, without it");
        record_prompt(&s, "dev", a);
        flush_at(&s, "dev", "t");
        assert_eq!(typed(), [a], "their turn runs");
        end(&s, "dev");
        flush_at(&s, "dev", "t");
        assert_eq!(typed(), [a, "/clear"]);
        flush_at(&s, "dev", "t");
        assert_eq!(typed(), [a, "/clear", b]);
    }

    /// Board #45 (orchestrator's ruling on Q1): the lines behind a reset wait
    /// for its EFFECT, never a timer. claude's `/clear` is seen by its
    /// SessionStart; until then a typed command holds them, and past the start
    /// timeout it is said ONCE in the room, the lines still held.
    #[test]
    fn the_lines_behind_a_reset_wait_for_its_effect_and_a_missing_one_is_said_once() {
        let mut scratch = crate::tmux::Scratch::new("when-idle-effect");
        let s = scratch.session("s");
        agent_with_recipe(&scratch, &s, "cl", "claude", "");
        fake();
        let brief = "[tmm chat 2026-11-06 09:00] lead: @cl the brief";
        busy(&s, "cl");
        let id = waiting(command_when_idle(&s, "cl", "t", "/clear", "m1", "human"));
        assert!(deliver_as(&s, "cl", "t", brief, "m2", false));
        end(&s, "cl");
        flush_at(&s, "cl", "t");
        assert_eq!(typed(), ["/clear"]);
        flush_at(&s, "cl", "t");
        assert_eq!(typed(), ["/clear"], "the brief waits for the reset to take effect");
        assert_eq!(held_lines(&s, "cl")[0], ("/clear".to_string(), Some(crate::projects::store::CommandHold::Typed)));
        // No effect within the timeout: said once, nothing typed.
        let room = crate::projects::rooms::session_room(&s).unwrap();
        let said = || crate::projects::rooms::history_page(&room, None, 100)["messages"].as_array().unwrap().iter()
            .filter(|m| m["body"].as_str().is_some_and(|b| b.contains("has not taken effect"))).count();
        *START_TIMEOUT_IN_TEST.lock().unwrap() = Some(std::time::Duration::ZERO);
        check_command_effects();
        check_command_effects();
        *START_TIMEOUT_IN_TEST.lock().unwrap() = None;
        assert_eq!(said(), 1, "said once");
        assert!(crate::projects::rooms::history_page(&room, None, 100)["messages"].as_array().unwrap().iter()
            .any(|m| m["body"].as_str().is_some_and(|b| b.contains(&format!("cancel: tmm send --cancel {id}")))));
        assert_eq!(typed(), ["/clear"], "never typed on a timeout");
        // reviewer 16:04: a SessionStart of another source (a new CLI's
        // startup consumed late, the other reset's) is no evidence of THIS
        // reset: the gate stays.
        let t = typed_at_ns(telemetry::held_rows(&s, "cl")[0].id).expect("its typing time is recorded");
        command_session_started(&s, "cl", Some("startup"), Some(t + 1));
        command_session_started(&s, "cl", Some("compact"), Some(t + 1));
        command_session_started(&s, "cl", None, Some(t + 1));
        assert_eq!(held_lines(&s, "cl").len(), 2, "only /clear's own source releases it");
        // Its own source, but produced before or AT the typing (consumed late),
        // or at an unknown time: not this command's effect. reviewer 16:16: a
        // prior /clear's hook at S+0.1, this one typed at S+0.5, the same second.
        command_session_started(&s, "cl", Some("clear"), Some(t - 400_000_000));
        command_session_started(&s, "cl", Some("clear"), Some(t));
        command_session_started(&s, "cl", Some("clear"), None);
        assert_eq!(held_lines(&s, "cl").len(), 2, "an earlier, simultaneous or undated clear is not this one's");
        // Its SessionStart{clear}, produced after the typing: the reset took
        // effect; the brief is next.
        command_session_started(&s, "cl", Some("clear"), Some(t + 300_000_000));
        assert_eq!(held_lines(&s, "cl"), [(brief.to_string(), None)]);
        flush_at(&s, "cl", "t");
        assert_eq!(typed(), ["/clear", brief]);
    }

    /// Board #45: codex reports no hook on `/clear`; its effect is a new
    /// newest thread lock, unlike the one before the command (measured on
    /// 0.166.0). The capture tick compares; an unchanged thread holds the lines.
    #[test]
    fn a_codex_reset_takes_effect_when_its_thread_changes() {
        let mut scratch = crate::tmux::Scratch::new("when-idle-codex");
        let s = scratch.session("s");
        agent_with_recipe(&scratch, &s, "cx", "codex", "queue");
        fake();
        let home = std::path::Path::new(&scratch.path()).join(".tmm/agents/cx");
        let locks = home.join("codex/thread-writer-locks");
        std::fs::create_dir_all(&locks).unwrap();
        std::fs::create_dir_all(home.join("codex/sessions")).unwrap();
        std::fs::write(locks.join("01a1b0c7-0000-7000-8000-00000000000a.lock"), "").unwrap();
        assert!(crate::backends::Backend::Codex.current_thread(&home).is_some(), "the fixture names a thread");
        let brief = "[tmm chat 2026-11-06 09:10] lead: @cx the brief";
        assert_eq!(command_when_idle(&s, "cx", "t", "/clear", "m1", "human"), Ok(WhenIdle::Typed), "idle: typed at once");
        assert!(deliver_as(&s, "cx", "t", brief, "m2", true));
        check_command_effects();
        assert_eq!(held_lines(&s, "cx").len(), 2, "the same thread: no effect yet");
        // An equal mtime still names the new thread: codex::pane_thread picks by (mtime, id) (#159 B5c).
        std::fs::write(locks.join("01a1b0cc-0000-7000-8000-00000000000b.lock"), "").unwrap();
        check_command_effects();
        assert_eq!(held_lines(&s, "cx"), [(brief.to_string(), None)], "a new thread: the reset took effect");
    }

    /// Board #66 (orchestrator at integration): a codex reset is gated by the
    /// one picker hold too. With the harness's composer stub off, the fake
    /// typing's screen cannot be read, which holds a codex line exactly as an
    /// open menu does: the reset waits and nothing reaches the pane.
    #[test]
    fn a_codex_reset_waits_while_its_screen_is_not_the_composer() {
        let mut scratch = crate::tmux::Scratch::new("when-idle-codex-menu");
        let s = scratch.session("s");
        agent_with_recipe(&scratch, &s, "cx", "codex", "queue");
        fake();
        crate::projects::delivery::picker_hold::COMPOSER_IN_TEST.with(|c| c.set(false));
        assert!(matches!(command_when_idle(&s, "cx", "t", "/clear", "m1", "human"), Ok(WhenIdle::Waiting(_))), "a screen that is not the composer: the reset waits");
        assert!(typed().is_empty(), "nothing is typed while it waits");
    }

    /// Board #45 AC2: what a restart, a stop and an interrupt do to a held
    /// command. A RESTART keeps a waiting one (typed at the new CLI's idle
    /// edge) and ends a typed one whose effect has not come (its CLI is gone;
    /// never typed again); a STOP ends every one, so no reset left waiting can
    /// erase what the agent is given next; an INTERRUPT drops it with the held
    /// lines (#257 decision 1). Each end is said once in the room; the lines
    /// behind are kept.
    #[test]
    fn a_restart_keeps_a_waiting_command_and_a_stop_or_interrupt_ends_it() {
        let mut scratch = crate::tmux::Scratch::new("when-idle-life");
        let s = scratch.session("s");
        agent_with_recipe(&scratch, &s, "cl", "claude", "");
        fake();
        use crate::projects::store::CommandHold::{Typed, Waiting};
        let brief = "[tmm chat 2026-11-06 10:00] lead: @cl the brief";
        let room = crate::projects::rooms::session_room(&s).unwrap();
        let said = || -> Vec<String> {
            crate::projects::rooms::history_page(&room, None, 100)["messages"].as_array().unwrap().iter()
                .filter_map(|m| m["body"].as_str().map(str::to_string)).filter(|b| b.starts_with("[tmm] /")).collect()
        };
        busy(&s, "cl");
        waiting(command_when_idle(&s, "cl", "t", "/clear", "m1", "human"));
        assert!(deliver_as(&s, "cl", "t", brief, "m2", false));
        replace_cli(&s, "cl", None, || Ok(())).unwrap();
        assert_eq!(held_lines(&s, "cl"), [("/clear".to_string(), Some(Waiting)), (brief.to_string(), None)], "a restart keeps a waiting command");
        end(&s, "cl");
        flush_at(&s, "cl", "t");
        assert_eq!(typed(), ["/clear"]);
        assert_eq!(held_lines(&s, "cl")[0].1, Some(Typed));
        replace_cli(&s, "cl", None, || Ok(())).unwrap();
        assert_eq!(held_lines(&s, "cl"), [(brief.to_string(), None)], "a typed one ends: its CLI is gone");
        assert_eq!(said(), ["[tmm] /clear → cl (its turn ended)", "[tmm] /clear → cl: cl was restarted before it took effect; it is not typed again"]);
        busy(&s, "cl");
        waiting(command_when_idle(&s, "cl", "t", "/compact", "m3", "human"));
        stop_cli(&s, "cl", || Ok(())).unwrap();
        assert_eq!(held_lines(&s, "cl"), [(brief.to_string(), None)], "a stop ends a waiting one; the line stays");
        assert_eq!(said().last().map(String::as_str), Some("[tmm] /compact → cl was not typed: cl was stopped"));
        waiting(command_when_idle(&s, "cl", "t", "/clear", "m4", "human"));
        interrupt(&s, "cl", || telemetry::record_interrupt(&s, "cl"));
        assert!(held_lines(&s, "cl").is_empty(), "an interrupt drops it with the held lines");
        assert_eq!(typed(), ["/clear"], "none of them was typed");
    }

    /// Board #45, validator-2's 15:25 finding (measured by it at 15:29 on
    /// claude, kiro, kimi and omp): `/goal <args>` has a declared echo, so
    /// typing it records a receipt, and that took the turn-fact lock
    /// `command_when_idle` already held: a deadlock of the window and every
    /// hook. Each backend on a thread with a deadline, so a hang is a failure;
    /// typed once, its receipt owed, nothing left held.
    #[test]
    fn an_idle_goal_with_a_receipt_is_typed_without_a_deadlock() {
        let mut scratch = crate::tmux::Scratch::new("when-idle-goal");
        let s = scratch.session("s");
        for backend in ["claude", "kiro", "kimi", "omp"] {
            agent_with_recipe(&scratch, &s, backend, backend, "");
            assert!(crate::backends::Backend::parse(backend).unwrap().command_echo("/goal", "ship it").is_some(), "{backend} echoes /goal");
            let (tx, rx) = std::sync::mpsc::channel();
            let (s2, w) = (s.clone(), backend.to_string());
            std::thread::spawn(move || {
                fake();
                let got = command_when_idle(&s2, &w, "t", "/goal ship it", "m1", "human");
                let _ = tx.send((got, typed()));
            });
            let (got, typed) = rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap_or_else(|_| panic!("{backend}: command_when_idle hung"));
            assert_eq!(got, Ok(WhenIdle::Typed), "{backend}");
            assert_eq!(typed, ["/goal ship it"], "{backend}");
            assert!(held_lines(&s, backend).is_empty(), "{backend}");
            let owed = crate::projects::with_store(|st| st.pending_deliveries(&s, Some(backend))).unwrap().into_iter().filter(|r| r.command.is_some()).count();
            assert_eq!(owed, 1, "{backend}: its receipt is owed, as hub_command's is");
        }
    }

    /// Board #121: cancel_command reads the room to find the command's sender (the
    /// permission check); a FAILED project read refuses the cancel and cancels
    /// nothing. say_command's room line is one-shot: dropped (logged), never posted
    /// into proj:<current session>.
    #[test]
    fn a_failed_project_read_refuses_a_cancel_and_drops_a_command_line() {
        let (session, room, pid) = crate::projects::tests::renamed_project("r121-cancel");
        let bodies = |r: &str| -> Vec<String> { crate::projects::rooms::history_page(r, None, 50)["messages"].as_array().unwrap().iter().map(|m| m["body"].as_str().unwrap_or("").to_string()).collect() };
        let mid = format!("m121-{pid}");
        let id = crate::projects::telemetry::record_held_command(&session, "dev", "/clear", &mid, None).unwrap();
        crate::projects::rooms::post_routed_as(&room, &mid, "lead", "[tmm] /clear → dev waits for its turn to end", &[]).unwrap();
        let row = crate::projects::telemetry::held_rows(&session, "dev").into_iter().next().unwrap();
        let cancelled = {
            let _away = crate::projects::tests::ProjectsUnreadable::now();
            say_command(&session, &row, "[tmm] said while the store could not be asked");
            cancel_command(&session, id, "reviewer")
        };
        assert!(cancelled.as_ref().is_err_and(|e| e.contains("project lookup failed")), "refused, not guessed: {cancelled:?}");
        assert_eq!(crate::projects::telemetry::held_rows(&session, "dev").len(), 1, "nothing cancelled");
        assert!(bodies(&format!("proj:{session}")).is_empty(), "nothing in the defaulted room");
        assert_eq!(bodies(&room), vec!["[tmm] /clear → dev waits for its turn to end"], "the command line was dropped");
        assert!(cancel_command(&session, id, "reviewer").is_err_and(|e| e.contains("was sent by lead")), "with a read, the sender check runs");
        crate::projects::restore_hold::with_store_for_test(|s| s.delete_project(&pid)).ok();
    }

    /// Board #45: a held command is cancelled
    /// by its id, by its sender (a teammate is refused, as for a wake). The
    /// row goes, the room says so under the canceller, the
    /// lines held behind it stay held for the next trigger, and a second
    /// cancel (or a chat line's id, or another project's) is refused.
    #[test]
    fn a_held_command_is_cancelled_once_and_said() {
        crate::projects::tests::use_test_store();
        let session = format!("tmm-cancel-{}", uuid::Uuid::new_v4());
        let tm = crate::projects::telemetry::record_held_command;
        let id = tm(&session, "dev", "/clear", "m1", None).unwrap();
        crate::projects::rooms::post_routed_as(&crate::projects::rooms::session_room(&session).unwrap(), "m1", "lead", "[tmm] /clear → dev waits for its turn to end", &[]).unwrap();
        crate::projects::telemetry::record_held(&session, "dev", "[tmm chat] the brief", 0, "m2").unwrap();
        let line = crate::projects::telemetry::held_rows(&session, "dev")[1].id;
        let other = cancel_command("elsewhere", id, "lead");
        assert!(other.is_err(), "another project's id cancels nothing");
        let chat = cancel_command(&session, line, "lead");
        assert!(chat.is_err(), "a chat line is not a waiting command");
        let mate = cancel_command(&session, id, "reviewer");
        assert!(mate.as_ref().is_err_and(|e| e.contains("was sent by lead; only they or the human")), "{mate:?}");
        let r = cancel_command(&session, id, "lead");
        assert_eq!(r, Ok(serde_json::json!({ "id": id, "agent": "dev", "command": "/clear", "cancelled": true })));
        let again = cancel_command(&session, id, "lead");
        assert!(again.as_ref().is_err_and(|e| e.contains(&format!("no command #{id} is waiting"))), "{again:?}");
        let held: Vec<String> = crate::projects::telemetry::held_rows(&session, "dev").into_iter().map(|r| r.line).collect();
        assert_eq!(held, ["[tmm chat] the brief"], "the line behind it is kept");
        // A TYPED command still waiting for its effect is cancelled too: the
        // lines behind it stop waiting for it.
        let typed = tm(&session, "dev", "/compact", "m1", None).unwrap();
        assert!(crate::projects::telemetry::set_command_typed(typed, true).unwrap());
        assert!(cancel_command(&session, typed, "human").is_ok(), "the human may cancel any");
        let room: Vec<(String, String)> = crate::projects::rooms::history_page(&crate::projects::rooms::session_room(&session).unwrap(), None, 100)["messages"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .filter_map(|m| Some((m.get("from")?.as_str()?.to_string(), m.get("body")?.as_str()?.to_string())))
            .collect();
        assert_eq!(room, vec![
            ("lead".to_string(), "[tmm] /clear → dev waits for its turn to end".to_string()),
            ("lead".to_string(), "[tmm] /clear → dev cancelled before its turn ended".to_string()),
            ("human".to_string(), "[tmm] /compact → dev: no longer waiting for it to take effect".to_string()),
        ]);
    }

    /// reviewer 16:05: an UNKNOWN baseline never proves a reset. A codex
    /// pane whose thread cannot be read when `/new` is typed (`pane_thread`
    /// answers `None` for unreadable as for absent) keeps its gate when a
    /// thread later becomes readable; only the notice and a cancel end it.
    #[test]
    fn a_codex_reset_with_no_known_thread_before_never_takes_effect() {
        let mut scratch = crate::tmux::Scratch::new("when-idle-codex-unknown");
        let s = scratch.session("s");
        agent_with_recipe(&scratch, &s, "cx", "codex", "queue");
        fake();
        let home = std::path::Path::new(&scratch.path()).join(".tmm/agents/cx");
        assert!(crate::backends::Backend::Codex.current_thread(&home).is_none(), "no thread can be read yet");
        let brief = "[tmm chat 2026-11-06 16:05] lead: @cx the brief";
        assert_eq!(command_when_idle(&s, "cx", "t", "/new", "m1", "human"), Ok(WhenIdle::Typed));
        assert!(deliver_as(&s, "cx", "t", brief, "m2", true));
        let locks = home.join("codex/thread-writer-locks");
        std::fs::create_dir_all(&locks).unwrap();
        std::fs::create_dir_all(home.join("codex/sessions")).unwrap();
        std::fs::write(locks.join("01a1b0c7-0000-7000-8000-00000000000a.lock"), "").unwrap();
        assert!(crate::backends::Backend::Codex.current_thread(&home).is_some(), "a thread is readable now");
        check_command_effects();
        assert_eq!(held_lines(&s, "cx").len(), 2, "no known thread before: no proof of a reset");
    }

    /// reviewer 16:04's ordering (orchestrator's round 2 pin): a `/compact`
    /// waiting across a RESTART is typed at the new CLI's idle edge; that CLI's
    /// own `SessionStart{startup}`, published at its start but consumed only
    /// after the release, must not retire it. Compaction's own
    /// `SessionStart{compact}`, published after the typing, does.
    #[test]
    fn a_delayed_startup_after_a_restart_does_not_release_a_compact() {
        let mut scratch = crate::tmux::Scratch::new("when-idle-restart-compact");
        let s = scratch.session("s");
        agent_with_recipe(&scratch, &s, "cl", "claude", "");
        fake();
        let brief = "[tmm chat 2026-11-06 16:10] lead: @cl the brief";
        busy(&s, "cl");
        waiting(command_when_idle(&s, "cl", "t", "/compact", "m1", "human"));
        assert!(deliver_as(&s, "cl", "t", brief, "m2", false));
        replace_cli(&s, "cl", None, || Ok(())).unwrap();
        let started = now_ns();
        end(&s, "cl");
        flush_at(&s, "cl", "t");
        assert_eq!(typed(), ["/compact"], "typed at the new CLI's idle edge");
        let t = typed_at_ns(telemetry::held_rows(&s, "cl")[0].id).unwrap();
        command_session_started(&s, "cl", Some("startup"), Some(started));
        assert_eq!(held_lines(&s, "cl").len(), 2, "the new CLI's startup is no compaction");
        command_session_started(&s, "cl", Some("compact"), Some(t + 1));
        assert_eq!(held_lines(&s, "cl"), [(brief.to_string(), None)], "compaction's own SessionStart releases it");
    }

    /// Board #67: a real tmux window `dev` (claude) in a managed home, the real hook consumer with the durable
    /// log ON (the owed reply is derived from the end's row and the reply's room row), and a poster that first
    /// runs a COMPETING flush (the feed read's `flush_idle`, the capture tick) and then answers the next of
    /// `posts`: `Ok` writes the real room row under the id it is given, `Err` is a room write that failed. The
    /// order "end fact → competing flush → reply" is made, not raced. A `/compact` is held for `dev` by another
    /// sender while its turn runs (`start`).
    struct OrderRig { backend: &'static str, session: String, root: std::path::PathBuf, pane_id: String, n: std::cell::Cell<u32>, gate: std::sync::Arc<Gate>, hub: crate::agent_notifications::AgentNotificationHub, held: i64, _t: Teardown }
    struct Gate(String, Mutex<Vec<String>>, Mutex<Vec<Result<(), String>>>, Mutex<Vec<String>>);
    impl crate::agent_notifications::RoomPoster for Gate {
        fn post_final(&self, session: &str, agent: &str, end: Option<i64>, body: &str, reply_to: &[String]) -> Result<(), String> {
            super::super::flush_idle(&self.0);
            let answer = self.2.lock().unwrap().remove(0);
            if answer.as_ref().err().map(String::as_str) == Some(RECORD_THEN_STOP) {
                // The reply's transaction commits; the gateway stops before the envelope is accepted.
                crate::server::post_final_for_test(session, agent, end, body, reply_to, |target, _| self.3.lock().unwrap().push(target.to_string()))?;
                return Err("test: the gateway stopped after the reply's transaction".into());
            }
            let mut log = self.1.lock().unwrap();
            log.extend(typed().into_iter().map(|t| format!("typed {t}")));
            log.push(if answer.is_ok() { "reply recorded".into() } else { "reply refused".into() });
            answer?;
            crate::server::post_final_for_test(session, agent, end, body, reply_to, |target, _| self.3.lock().unwrap().push(target.to_string()))
        }
    }
    /// A Gate answer: the reply is recorded, then the gateway stops before the Stop is accepted (board #271).
    const RECORD_THEN_STOP: &str = "record-then-stop";
    struct Teardown(Vec<std::path::PathBuf>);
    impl Drop for Teardown {
        fn drop(&mut self) {
            telemetry::PERSIST_IN_TEST.with(|p| p.set(false));
            for d in &self.0 { let _ = std::fs::remove_dir_all(d); }
        }
    }
    impl OrderRig {
        fn start(server: &crate::tmux::test_support::PrivateTmux, posts: Vec<Result<(), String>>) -> OrderRig {
            Self::start_with(server, "[tmm chat 2026-12-03 10:50] lead: @dev a task", posts)
        }
        /// The rig, its turn opened by `prompt` (board #193: who asked).
        fn start_with(server: &crate::tmux::test_support::PrivateTmux, prompt: &str, posts: Vec<Result<(), String>>) -> OrderRig {
            Self::start_as(server, "claude", prompt, posts)
        }
        /// The rig for `backend` (board #193: kiro, whose Stop carries no reply text).
        fn start_as(server: &crate::tmux::test_support::PrivateTmux, backend: &'static str, prompt: &str, posts: Vec<Result<(), String>>) -> OrderRig {
            use serde_json::json;
            crate::projects::tests::use_test_store();
            telemetry::PERSIST_IN_TEST.with(|p| p.set(true));
            fake();
            let session = format!("tmm-67-order-{}", uuid::Uuid::new_v4());
            let ws = crate::config::test_scratch("tmm-67-order-ws");
            std::fs::create_dir_all(ws.join(".tmm/agents/dev")).unwrap();
            std::fs::write(ws.join(".tmm/agents/dev/launch.json"), json!({ "backend": backend, "input_mode": "queue", "cmd": "x" }).to_string()).unwrap();
            let made = server.run(&["new-session", "-d", "-s", &session, "-n", "dev", "-c", &ws.to_string_lossy(), "sleep 60"]);
            assert!(made.is_ok(), "a tmux server is required");
            let root = crate::config::test_scratch("tmm-67-order-hub");
            let _t = Teardown(vec![ws.clone(), root.clone()]);
            assert!(crate::projects::adopt(&session, Some("order-67")).is_ok());
            let pane_id = server.run(&["display-message", "-p", "-t", &session, "#{pane_id}"]).unwrap().trim().to_string();
            let gate = std::sync::Arc::new(Gate(session.clone(), Mutex::new(Vec::new()), Mutex::new(posts), Mutex::new(Vec::new())));
            let hub = Self::hub(&root, Some(&gate));
            let mut rig = OrderRig { backend, session, root, pane_id, n: std::cell::Cell::new(0), gate, hub, held: 0, _t };
            rig.prompt(prompt);
            assert!(telemetry::turn_busy(&rig.session, "dev"), "control: the turn runs");
            let target = super::super::agent_target(&rig.session, "dev").expect("dev is a managed agent window");
            rig.held = waiting(command_when_idle(&rig.session, "dev", &target, "/compact", "m1", "human"));
            rig
        }
        fn hub(root: &std::path::Path, gate: Option<&std::sync::Arc<Gate>>) -> crate::agent_notifications::AgentNotificationHub {
            let hub = crate::agent_notifications::AgentNotificationHub::load_at(root.to_path_buf());
            if let Some(gate) = gate { hub.set_room_poster(gate.clone()); }
            hub
        }
        fn feed(&self, payload: serde_json::Value) {
            self.write(payload);
            self.hub.consume_inbox();
        }
        /// An envelope the hook wrote that no pass has read yet.
        fn write(&self, payload: serde_json::Value) {
            self.n.set(self.n.get() + 1);
            let env = serde_json::json!({"backend": self.backend, "pane_id": self.pane_id, "payload": payload});
            std::fs::write(self.root.join("inbox").join(format!("{}-ev.json", self.n.get())), serde_json::to_vec(&env).unwrap()).unwrap();
        }
        fn prompt(&self, prompt: &str) {
            self.feed(serde_json::json!({"hook_event_name": "UserPromptSubmit", "prompt": prompt, "session_id": "c1"}));
        }
        fn stop(&self, reply: &str) {
            self.feed(serde_json::json!({"hook_event_name": "Stop", "last_assistant_message": reply, "session_id": "c1"}));
        }
        /// The bodies of `dev`'s replies in the room, in order.
        fn bodies(&self) -> Vec<String> {
            let room = crate::projects::rooms::session_room(&self.session).unwrap();
            let page = crate::projects::rooms::history_page(&room, None, 50);
            page["messages"].as_array().unwrap().iter().filter(|m| m["from"] == "dev").map(|m| m["body"].as_str().unwrap_or("").to_string()).collect()
        }
        /// kiro's session file for `dev` (`reply_fallback` reads its last assistant row); `None` removes it.
        fn kiro_session(&self, reply: Option<&str>) {
            let ws = crate::projects::managed_home(&self.session, "dev").expect("dev is managed");
            let dir = ws.join("sessions/h193/c1");
            match reply {
                Some(text) => {
                    std::fs::create_dir_all(&dir).unwrap();
                    let rows = [serde_json::json!({"payload": {"type": "turn_start"}}), serde_json::json!({"payload": {"type": "assistant", "content": text}})];
                    std::fs::write(dir.join("messages.jsonl"), rows.iter().map(|r| r.to_string()).collect::<Vec<_>>().join("\n")).unwrap();
                }
                None => { let _ = std::fs::remove_dir_all(&dir); }
            }
        }
        fn seen(&self) -> Vec<String> {
            self.gate.1.lock().unwrap().clone()
        }
        /// Every pane a final reply was typed to, in order.
        fn answered(&self) -> Vec<String> {
            self.gate.3.lock().unwrap().clone()
        }
        /// The final replies of `dev` in the room: exactly what a reader sees.
        fn replies(&self) -> usize {
            let room = crate::projects::rooms::session_room(&self.session).unwrap();
            let page = crate::projects::rooms::history_page(&room, None, 50);
            page["messages"].as_array().unwrap().iter().filter(|m| m["from"] == "dev" && m["body"] == "done").count()
        }
    }

    /// Ruling 67-2 (validator-2 note 4): the end hook writes the end fact, then posts the final reply, then
    /// flushes; a competing flush between the fact and the post must not type a held command first.
    /// Measured red on bdeb9994: the poster saw `typed /compact` before the reply.
    #[test]
    fn a_held_command_is_not_typed_between_the_end_fact_and_the_final_reply() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "wi-a_held_command");
        let rig = OrderRig::start(&server, vec![Ok(())]);
        rig.stop("done");
        assert_eq!(rig.seen(), ["reply recorded"], "nothing typed between the end fact and the reply");
        assert_eq!((rig.replies(), typed()), (1, vec!["/compact".to_string()]), "one reply, then one command");
    }

    /// Ruling 67-4 (A), only the DISCHARGE fails once (the reply's room row is not written; every other write
    /// works): the end stays owed, its tail is retried by the next pass, no flush types the command meanwhile,
    /// and the retry writes the row: exactly one room reply, then one command.
    #[test]
    fn a_failed_reply_keeps_the_command_held_until_its_retry_records_it() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "wi-a_failed_reply");
        let rig = OrderRig::start(&server, vec![Err("the room is read-only".into()), Ok(())]);
        rig.stop("done");
        assert_eq!(rig.seen(), ["reply refused"], "the competing flush typed nothing");
        super::super::flush_idle(&rig.session);
        assert!(typed().is_empty(), "the reply is owed: nothing typed by any flush: {:?}", typed());
        assert_eq!((rig.replies(), telemetry::held_rows(&rig.session, "dev").len()), (0, 1), "no reply yet; the command WAITS, cancellable");
        rig.hub.consume_inbox();
        assert_eq!(rig.seen(), ["reply refused", "reply recorded"], "the retry posted the same tail, and its flush still typed nothing first");
        assert_eq!((rig.replies(), typed()), (1, vec!["/compact".to_string()]), "exactly one room reply, then one command");
    }

    /// Ruling 67-4 (A), only the MARK fails once (the end's row, which carries its obligation, is not written;
    /// a SQLite trigger refuses that one INSERT): nothing is published as recorded, nothing is posted or typed,
    /// and the envelope is kept; the next pass writes end + obligation, posts the reply, then one command.
    #[test]
    fn a_failed_owed_end_records_nothing_until_its_retry() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "wi-a_failed_owed");
        let rig = OrderRig::start(&server, vec![Ok(())]);
        let trigger = "temp.fail_owed_end";
        telemetry::exec_test_sql(&format!("CREATE TEMP TRIGGER {} BEFORE INSERT ON activity WHEN NEW.via = '{}' BEGIN SELECT RAISE(ABORT, 'test: the end row failed'); END;", trigger.trim_start_matches("temp."), telemetry::OWES_REPLY));
        rig.stop("done");
        telemetry::exec_test_sql(&format!("DROP TRIGGER {trigger};"));
        assert!(rig.seen().is_empty() && typed().is_empty(), "nothing posted or typed: {:?} {:?}", rig.seen(), typed());
        // Ruling 67-5 (1), validator-2's control: nothing is published in memory either.
        assert!(telemetry::turn_busy(&rig.session, "dev"), "the turn stays busy: no end edge from a write that did not happen");
        assert_eq!(telemetry::end_row(&rig.session, "dev"), None, "and no end at all");
        super::super::flush_idle(&rig.session);
        assert!(typed().is_empty(), "a competing flush types nothing: the end that owes is not written");
        assert_eq!(rig.replies(), 0);
        rig.hub.consume_inbox();
        assert_eq!(rig.seen(), ["reply recorded"], "the retry recorded the end and posted once");
        assert_eq!((rig.replies(), typed()), (1, vec!["/compact".to_string()]), "exactly one room reply, then one command");
    }

    /// Ruling 67-3 (b): the gateway dies between the end fact and the post (`crash_at("after_end")`); a new
    /// hub (the restart) and the start flush type nothing, because the obligation is the end's durable row and
    /// the room has no reply for it; the replayed Stop posts, then exactly one command.
    #[test]
    fn a_restart_between_the_end_fact_and_the_reply_types_nothing_until_the_replay_posts() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "wi-a_restart_betw");
        let mut rig = OrderRig::start(&server, vec![Ok(())]);
        crate::agent_notifications::crash_next_for_test("after_end");
        rig.stop("done");
        assert!(rig.seen().is_empty(), "control: the gateway died before the post");
        let row = telemetry::end_row(&rig.session, "dev").expect("the end is recorded");
        let via = crate::projects::with_store(|st| st.activity_via(row)).unwrap();
        assert_eq!(via.as_deref(), Some(telemetry::OWES_REPLY), "the obligation is the end row's own column");
        rig.hub = OrderRig::hub(&rig.root, Some(&rig.gate));
        super::super::flush_on_start();
        super::super::flush_idle(&rig.session);
        assert!(typed().is_empty(), "after the restart nothing is typed before the replay: {:?}", typed());
        rig.hub.consume_inbox();
        assert_eq!(rig.seen(), ["reply recorded"], "the replayed end posted, nothing typed before it");
        assert_eq!((rig.replies(), typed()), (1, vec!["/compact".to_string()]), "one room reply, then one command");
    }

    /// Board #193 (measured red on b6c917e8: typed to `[]`): the gateway dies between the end row and the reply;
    /// the new hub's replay of the retained Stop records the reply once and types it to the turn's requester
    /// once. The requesters come from the log: an end that still owes its reply has not closed the edge.
    #[test]
    fn a_replay_after_a_crash_past_the_end_row_answers_the_turns_requester() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "wi-a_replay_after");
        let mut rig = OrderRig::start(&server, vec![Ok(())]);
        crate::agent_notifications::crash_next_for_test("after_end");
        rig.stop("done");
        assert!(rig.seen().is_empty(), "control: the gateway died before the post");
        rig.hub = OrderRig::hub(&rig.root, Some(&rig.gate));
        rig.hub.consume_inbox();
        assert_eq!((rig.replies(), rig.answered()), (1, vec!["lead".to_string()]), "recorded once, typed to its requester once");
    }

    /// Board #193, reviewer's P1 on f4a63c20: the replay itself writes another owing end, and the gateway dies
    /// again before ITS post; the next replay still folds the turn the unanswered ends closed: one reply, `lead`.
    #[test]
    fn a_second_crash_during_the_replay_still_answers_the_turns_requester() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "wi-a_second_crash");
        let mut rig = OrderRig::start(&server, vec![Ok(())]);
        crate::agent_notifications::crash_next_for_test("after_end");
        rig.stop("done");
        rig.hub = OrderRig::hub(&rig.root, Some(&rig.gate));
        crate::agent_notifications::crash_next_for_test("after_end");
        rig.hub.consume_inbox();
        assert!(rig.seen().is_empty(), "control: the replay died before its post too");
        let end = telemetry::end_row(&rig.session, "dev");
        rig.hub = OrderRig::hub(&rig.root, Some(&rig.gate));
        rig.hub.consume_inbox();
        assert_eq!((rig.replies(), rig.answered()), (1, vec!["lead".to_string()]), "recorded once, typed to its requester once");
        assert_eq!(telemetry::end_row(&rig.session, "dev"), end, "each replay retried the first end: no second end row");
        assert_eq!(crate::projects::telemetry::derive(&rig.session, "dev", 0).state, "idle", "the window reads idle on that one end");
        assert_eq!(rig.seen().last().map(String::as_str), Some("reply recorded"), "nothing typed before the reply");
        assert_eq!(typed(), ["/compact"], "and #67's held command is typed once, after it");
    }

    /// Board #193 ruling 193-2 (reviewer's note 18): on the replay pass of a Stop whose end still owes, ONE read
    /// (`which`: the end's `via`, or the turn's prompt rows) fails once. The Stop is kept with nothing written,
    /// posted or typed, and the next pass answers the same end's requester once.
    fn a_refused_read_on_the_replay_keeps_the_stop(which: &'static str) {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "wi-refused");
        let mut rig = OrderRig::start(&server, vec![Ok(())]);
        crate::agent_notifications::crash_next_for_test("after_end");
        rig.stop("done");
        let end = telemetry::end_row(&rig.session, "dev");
        rig.hub = OrderRig::hub(&rig.root, Some(&rig.gate));
        crate::projects::store::refuse_next_read_for_test(which);
        rig.hub.consume_inbox();
        assert_eq!((rig.replies(), rig.answered()), (0, Vec::<String>::new()), "{which}: nothing posted or typed on the refused read");
        assert_eq!(std::fs::read_dir(rig.root.join("inbox")).unwrap().count(), 1, "{which}: the Stop is kept");
        assert_eq!(telemetry::end_row(&rig.session, "dev"), end, "{which}: no second end");
        rig.hub.consume_inbox();
        assert_eq!((rig.replies(), rig.answered()), (1, vec!["lead".to_string()]), "{which}: the retry answers lead once");
        assert_eq!(telemetry::end_row(&rig.session, "dev"), end, "{which}: still the same end");
    }
    #[test]
    fn a_refused_owing_end_read_on_the_replay_keeps_the_stop() {
        a_refused_read_on_the_replay_keeps_the_stop("activity_via");
    }
    #[test]
    fn a_refused_requester_read_on_the_replay_keeps_the_stop() {
        a_refused_read_on_the_replay_keeps_the_stop("open_turn_prompts");
    }

    /// Board #193 round 2 (validator's note 24 (i)): a retry writes no fact, so it makes the restore fence a
    /// write makes (#422): under a generation whose hold no longer carries its launch it retries nothing and the
    /// fence reads Replaced (the consumer then drops the Stop, as for a write); with the hold present it retries.
    #[test]
    fn a_retry_under_a_replaced_restore_generation_retries_nothing() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "wi-a_retry_under");
        let rig = OrderRig::start(&server, vec![Ok(())]);
        crate::agent_notifications::crash_next_for_test("after_end");
        rig.stop("done");
        let end = telemetry::end_row(&rig.session, "dev").expect("the end is recorded");
        let gone = telemetry::retry_end_under_for_test(&rig.session, "dev", "L193-gone", end);
        assert_eq!(gone, (Ok(None), telemetry::GenerationWrite::Replaced), "a replaced generation retries nothing");
        telemetry::exec_test_sql("INSERT INTO restore_holds (socket, project_id, batch, ord, slot, launch, stage, since) VALUES ('/s193', 'p', 'b', 0, 'dev', 'L193', 'armed', 0);");
        let held = telemetry::retry_end_under_for_test(&rig.session, "dev", "L193", end);
        telemetry::exec_test_sql("DELETE FROM restore_holds WHERE launch = 'L193';");
        assert_eq!(held, (Ok(Some(end)), telemetry::GenerationWrite::Ok), "control: the current generation retries");
        let via = crate::projects::with_store(|st| st.activity_via(end)).unwrap();
        assert_eq!(via.as_deref(), Some(telemetry::OWES_REPLY), "neither call posted: the end still owes");
    }

    /// Board #193 ruling 193-4: kiro's Stop carries no reply; the first pass reads it from the session file,
    /// keeps it with the Stop, writes the owing end, then the gateway dies. The session file then CHANGES (or,
    /// separately, DISAPPEARS) before a fresh hub replays the Stop: the room gets the ORIGINAL text once, `lead`
    /// is answered once, the end is the same, and the held command is typed after the reply.
    fn a_kiro_replay_posts_the_text_its_first_pass_read(later: Option<&str>) {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "wi-kiroreplay");
        let mut rig = OrderRig::start_as(&server, "kiro", "[tmm chat 2026-12-03 10:50] lead: @dev a task", vec![Ok(())]);
        rig.kiro_session(Some("the original answer"));
        crate::agent_notifications::crash_next_for_test("after_end");
        rig.feed(serde_json::json!({"hook_event_name": "stop", "session_id": "c1"}));
        let end = telemetry::end_row(&rig.session, "dev").expect("the end is recorded");
        rig.kiro_session(later);
        rig.hub = OrderRig::hub(&rig.root, Some(&rig.gate));
        rig.hub.consume_inbox();
        assert_eq!((rig.bodies(), rig.answered()), (vec!["the original answer".to_string()], vec!["lead".to_string()]), "{later:?}: the first pass's text, once");
        assert_eq!(telemetry::end_row(&rig.session, "dev"), Some(end), "{later:?}: the same end");
        assert!(telemetry::take_release_lines_for_test().is_empty(), "{later:?}: nothing released");
        assert_eq!(rig.seen().last().map(String::as_str), Some("reply recorded"), "{later:?}: nothing typed before the reply");
        assert_eq!(typed(), ["/compact"], "{later:?}: the held command after it");
    }
    #[test]
    fn a_kiro_replay_after_its_session_file_changed_posts_the_original_text() {
        a_kiro_replay_posts_the_text_its_first_pass_read(Some("a later turn's answer"));
    }
    #[test]
    fn a_kiro_replay_after_its_session_file_vanished_posts_the_original_text() {
        a_kiro_replay_posts_the_text_its_first_pass_read(None);
    }

    /// Board #193 ruling 193-6 (reviewer's note 48): a kiro Stop padded to just under the reader's 8 MiB ceiling,
    /// with a modest fallback body. Keeping the body would push it over, so nothing is written (one log line) and
    /// the envelope stays readable: after a crash past the end row a fresh hub still consumes it (never dropped),
    /// answers `lead` once and discharges the end.
    #[test]
    fn a_stop_near_the_readers_ceiling_is_not_made_unreadable_by_keeping_its_body() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "wi-a_stop_near_th");
        const CEILING: usize = 8 * 1024 * 1024;
        let mut rig = OrderRig::start_as(&server, "kiro", "[tmm chat 2026-12-03 10:50] lead: @dev a task", vec![Ok(())]);
        rig.kiro_session(Some("the original answer"));
        let stop = |pad: usize| serde_json::json!({"hook_event_name": "stop", "session_id": "c1", "pad": "x".repeat(pad)});
        let size = |pad: usize| serde_json::to_vec(&serde_json::json!({"backend": "kiro", "pane_id": rig.pane_id, "payload": stop(pad)})).unwrap().len();
        let pad = CEILING - 8 - size(0);
        assert_eq!(size(pad), CEILING - 8, "control: the Stop as the hook wrote it is under the ceiling");
        crate::agent_notifications::crash_next_for_test("after_end");
        rig.feed(stop(pad));
        let kept: Vec<_> = std::fs::read_dir(rig.root.join("inbox")).unwrap().flatten().map(|e| e.path()).collect();
        assert_eq!(kept.len(), 1, "control: the Stop is kept after the crash");
        assert_eq!(std::fs::metadata(&kept[0]).unwrap().len() as usize, CEILING - 8, "the envelope was not rewritten");
        let said = crate::agent_notifications::replay::take_not_kept_lines_for_test();
        assert!(said.len() == 1 && said[0].contains("its reply was not kept with it"), "one log line: {said:?}");
        let end = telemetry::end_row(&rig.session, "dev").expect("the end is recorded");
        rig.hub = OrderRig::hub(&rig.root, Some(&rig.gate));
        rig.hub.consume_inbox();
        assert_eq!((rig.bodies(), rig.answered()), (vec!["the original answer".to_string()], vec!["lead".to_string()]), "consumed, one reply to lead");
        let via = crate::projects::with_store(|st| st.activity_via(end)).unwrap();
        assert_eq!(via.as_deref(), Some(crate::projects::store::REPLIED), "the end is discharged");
    }

    /// Board #193 ruling 193-6: a body over the room's bound is kept as the BOUNDED text the room stores; its
    /// replay (the session file gone) posts exactly what the no-crash path posts for the same body, `expected`.
    fn a_long_kiro_body_replays_as_the_rooms_text(long: &str, expected: &str) {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "wi-longkiro");
        let plain = OrderRig::start_as(&server, "kiro", "[tmm chat 2026-12-03 10:50] lead: @dev a task", vec![Ok(())]);
        plain.kiro_session(Some(long));
        plain.feed(serde_json::json!({"hook_event_name": "stop", "session_id": "c1"}));
        assert_eq!(plain.bodies(), [expected], "control: the no-crash path posts the bounded text");
        drop(plain);
        let mut rig = OrderRig::start_as(&server, "kiro", "[tmm chat 2026-12-03 10:50] lead: @dev a task", vec![Ok(())]);
        rig.kiro_session(Some(long));
        crate::agent_notifications::crash_next_for_test("after_end");
        rig.feed(serde_json::json!({"hook_event_name": "stop", "session_id": "c1"}));
        rig.kiro_session(None);
        rig.hub = OrderRig::hub(&rig.root, Some(&rig.gate));
        rig.hub.consume_inbox();
        assert_eq!((rig.bodies(), rig.answered()), (vec![expected.to_string()], vec!["lead".to_string()]), "the replay posts the same bounded text, once");
    }
    #[test]
    fn a_kept_body_over_the_rooms_bound_replays_as_the_text_the_room_would_store() {
        a_long_kiro_body_replays_as_the_rooms_text(&"a".repeat(300 * 1024), &format!("{}\n\n[reply cut at 256 KiB]", "a".repeat(256 * 1024)));
    }
    /// Validator's note 53: a two-byte character straddles the 256 KiB cut, so the bound backs off one byte; the
    /// kept text must not be cut a second time (the marker's own bytes would enter the prefix).
    #[test]
    fn a_kept_body_cut_inside_a_character_replays_as_the_text_the_room_would_store() {
        let long = format!("{}é{}", "a".repeat(256 * 1024 - 1), "b".repeat(1024));
        a_long_kiro_body_replays_as_the_rooms_text(&long, &format!("{}\n\n[reply cut at 256 KiB]", "a".repeat(256 * 1024 - 1)));
    }

    /// Board #193 ruling 193-4: the body cannot be kept with the Stop (its write refused once): nothing is
    /// written (no end, no reply), the Stop is kept, and the next pass keeps it, records the end, and posts once.
    #[test]
    fn a_kiro_body_that_cannot_be_kept_writes_nothing_until_it_can() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "wi-a_kiro_body_th");
        let rig = OrderRig::start_as(&server, "kiro", "[tmm chat 2026-12-03 10:50] lead: @dev a task", vec![Ok(())]);
        rig.kiro_session(Some("the original answer"));
        crate::agent_notifications::replay::refuse_next_keep_for_test();
        rig.feed(serde_json::json!({"hook_event_name": "stop", "session_id": "c1"}));
        assert_eq!((telemetry::end_row(&rig.session, "dev"), rig.bodies(), typed()), (None, Vec::new(), Vec::new()), "nothing written, posted or typed");
        assert!(telemetry::turn_busy(&rig.session, "dev"), "the turn is still open");
        rig.hub.consume_inbox();
        assert_eq!((rig.bodies(), rig.answered()), (vec!["the original answer".to_string()], vec!["lead".to_string()]), "then once");
        assert_eq!(typed(), ["/compact"]);
    }

    /// Board #193 ruling 193-5 (validator's note 37): a fresh process whose log cannot be replayed reads the
    /// window's turn as UNKNOWN; the replay keeps the Stop with nothing posted (never "busy, so an ordinary
    /// Stop"), and once the log reads again the same end is answered once.
    #[test]
    fn a_replay_on_an_unknown_turn_keeps_the_stop() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "wi-a_replay_on_an");
        let mut rig = OrderRig::start(&server, vec![Ok(())]);
        crate::agent_notifications::crash_next_for_test("after_end");
        rig.stop("done");
        let end = telemetry::end_row(&rig.session, "dev");
        telemetry::forget_process_state(&rig.session);
        telemetry::exec_test_sql(&format!("UPDATE activity SET win = CAST(win AS BLOB) WHERE session = '{}'", rig.session));
        rig.hub = OrderRig::hub(&rig.root, Some(&rig.gate));
        rig.hub.consume_inbox();
        assert!(!telemetry::turn_known(&rig.session, "dev"), "control: the turn is unknown");
        assert_eq!((rig.replies(), rig.answered()), (0, Vec::<String>::new()), "nothing posted or typed");
        assert_eq!(std::fs::read_dir(rig.root.join("inbox")).unwrap().count(), 1, "the Stop is kept");
        telemetry::exec_test_sql(&format!("UPDATE activity SET win = CAST(win AS TEXT) WHERE session = '{}'", rig.session));
        rig.hub.consume_inbox();
        assert_eq!((rig.replies(), rig.answered()), (1, vec!["lead".to_string()]), "the same end, answered once");
        assert_eq!(telemetry::end_row(&rig.session, "dev"), end);
    }

    /// Board #193 round 2 (validator's note 24 (ii)), the LEGACY case since ruling 193-4: an end an earlier build
    /// wrote without keeping its body, whose kept Stop now has none. Such a replay has nothing to post: it writes no second
    /// end and releases the first end's obligation (an end with no reply never owed one), so the end is not left
    /// owing for ever and the held command still goes.
    #[test]
    fn a_replayed_stop_with_no_reply_left_releases_its_end() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "wi-a_replayed_sto");
        let mut rig = OrderRig::start(&server, vec![Ok(())]);
        crate::agent_notifications::crash_next_for_test("after_end");
        rig.stop("done");
        let end = telemetry::end_row(&rig.session, "dev").expect("the end is recorded");
        let inbox: Vec<_> = std::fs::read_dir(rig.root.join("inbox")).unwrap().flatten().map(|e| e.path()).collect();
        assert_eq!(inbox.len(), 1, "control: the Stop is kept");
        let bodiless = serde_json::json!({"backend": "claude", "pane_id": rig.pane_id, "payload": {"hook_event_name": "Stop", "session_id": "c1"}});
        std::fs::write(&inbox[0], serde_json::to_vec(&bodiless).unwrap()).unwrap();
        rig.hub = OrderRig::hub(&rig.root, Some(&rig.gate));
        rig.hub.consume_inbox();
        assert_eq!((rig.replies(), rig.answered()), (0, Vec::<String>::new()), "nothing to post");
        assert_eq!(telemetry::end_row(&rig.session, "dev"), Some(end), "no second end");
        let via = crate::projects::with_store(|st| st.activity_via(end)).unwrap();
        assert_eq!(via.as_deref(), Some(""), "the obligation is released");
        assert_eq!(typed(), ["/compact"], "and the held command is typed, not stranded behind it");
        let said = telemetry::take_release_lines_for_test();
        assert!(said.len() == 1 && said[0].contains(&format!("its replayed end {end} had no reply text left")), "one log line names the end: {said:?}");
    }

    /// Board #193, a failed post and then a restart (its in-memory tail is lost): the replay retries the SAME
    /// end, so the room gets one reply and `lead` one line, and the window still has one end row.
    #[test]
    fn a_failed_post_then_a_restart_retries_the_same_end() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "wi-a_failed_post");
        let mut rig = OrderRig::start(&server, vec![Err("the room is read-only".into()), Ok(())]);
        rig.stop("done");
        let end = telemetry::end_row(&rig.session, "dev").expect("the end is recorded");
        rig.hub = OrderRig::hub(&rig.root, Some(&rig.gate));
        rig.hub.consume_inbox();
        assert_eq!((rig.replies(), rig.answered()), (1, vec!["lead".to_string()]), "recorded once, typed to its requester once");
        assert_eq!(telemetry::end_row(&rig.session, "dev"), Some(end), "no second end");
        let via = crate::projects::with_store(|st| st.activity_via(end)).unwrap();
        assert_eq!(via.as_deref(), Some(crate::projects::store::REPLIED), "the retry discharged the first end");
    }

    /// Board #193, leader's note 10 / validator's note 13: the capture tick's provider commit (`commit_provider`,
    /// its real path) posts its notice to an OPEN turn's requester (the control), and nothing while the window is
    /// idle with an end that still owes its reply; the replay then answers `lead` once.
    #[test]
    fn the_provider_tick_posts_nothing_while_an_end_still_owes() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "wi-the_provider_t");
        let open = OrderRig::start(&server, vec![Ok(())]);
        assert!(crate::projects::recovery::commit_provider_for_test(&open.session, "dev", "t1", "no credit left"));
        assert_eq!((open.seen().iter().filter(|l| *l == "reply recorded").count(), open.answered()), (1, vec!["lead".to_string()]), "control: an open turn's notice is posted to lead");
        drop(open);
        let mut rig = OrderRig::start(&server, vec![Ok(())]);
        crate::agent_notifications::crash_next_for_test("after_end");
        rig.stop("done");
        crate::projects::recovery::commit_provider_for_test(&rig.session, "dev", "t2", "no credit left");
        assert!(rig.seen().is_empty() && rig.answered().is_empty(), "nothing posted or typed while the end owes: {:?} {:?}", rig.seen(), rig.answered());
        rig.hub = OrderRig::hub(&rig.root, Some(&rig.gate));
        rig.hub.consume_inbox();
        assert_eq!((rig.replies(), rig.answered()), (1, vec!["lead".to_string()]), "then the replay answers lead once");
    }

    /// Board #193, the control that already held: a crash BEFORE the end row (the envelope kept, no effect run)
    /// is replayed by the new hub as a first pass: one reply, to `lead`.
    #[test]
    fn a_replay_after_a_crash_before_the_end_row_answers_the_turns_requester() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "wi-a_replay_after");
        let mut rig = OrderRig::start(&server, vec![Ok(())]);
        crate::agent_notifications::keep_next_envelope_for_test();
        rig.stop("done");
        assert_eq!(telemetry::end_row(&rig.session, "dev"), None, "control: no end was recorded");
        rig.hub = OrderRig::hub(&rig.root, Some(&rig.gate));
        rig.hub.consume_inbox();
        assert_eq!((rig.replies(), rig.answered()), (1, vec!["lead".to_string()]));
    }

    /// Board #193, leader's note 5 (b): the next turn's prompt is already in the inbox behind the retained Stop
    /// when the new hub starts. The pass consumes in the hooks' order and a kept envelope fences its pane's later
    /// ones, so the replay folds the OLD turn (`lead`), and the next turn answers only its own requester. While
    /// the end owes, the window is idle and a provider notice read is unchanged from main (note 5 (a)).
    #[test]
    fn a_prompt_behind_a_retained_stop_is_recorded_after_its_replay() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "wi-a_prompt_behin");
        let mut rig = OrderRig::start(&server, vec![Ok(()), Ok(())]);
        crate::agent_notifications::crash_next_for_test("after_end");
        rig.stop("done");
        assert_eq!(crate::projects::telemetry::derive(&rig.session, "dev", 0).state, "idle", "an owing end leaves the window idle");
        assert_eq!(crate::agent_notifications::provider_notice_targets(&rig.session, "dev"), ["human"], "a notice read is fail-soft and folds since the end, as on main");
        rig.write(serde_json::json!({"hook_event_name": "UserPromptSubmit", "prompt": "[tmm chat 2026-12-03 10:53] maker: @dev next", "session_id": "c1"}));
        rig.hub = OrderRig::hub(&rig.root, Some(&rig.gate));
        rig.hub.consume_inbox();
        assert_eq!(rig.answered(), ["lead"], "the replay answered the old turn's requester, not the new one's");
        assert!(telemetry::turn_busy(&rig.session, "dev"), "and the queued prompt then opened the next turn");
        rig.stop("done");
        assert_eq!((rig.replies(), rig.answered()), (2, vec!["lead".to_string(), "maker".to_string()]), "each requester once");
    }

    /// Board #193: a turn no one asked for (a line typed at the keyboard) is recorded and typed to no one, by a
    /// first pass and by a replay past the end row alike.
    #[test]
    fn a_turn_with_no_requester_records_its_reply_and_types_it_to_no_one() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "wi-a_turn_with_no");
        let mut rig = OrderRig::start_with(&server, "look at the logs", vec![Ok(()), Ok(())]);
        crate::agent_notifications::crash_next_for_test("after_end");
        rig.stop("done");
        rig.hub = OrderRig::hub(&rig.root, Some(&rig.gate));
        rig.hub.consume_inbox();
        assert_eq!((rig.replies(), rig.answered()), (1, Vec::<String>::new()), "recorded only");
    }

    /// Board #193: a turn that carried two requesters' lines, replayed past the end row: each is answered once.
    #[test]
    fn a_replay_after_a_crash_past_the_end_row_answers_both_requesters_once() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "wi-a_replay_after");
        let mut rig = OrderRig::start(&server, vec![Ok(())]);
        rig.prompt("[tmm chat 2026-12-03 10:51] maker: @dev and this");
        crate::agent_notifications::crash_next_for_test("after_end");
        rig.stop("done");
        rig.hub = OrderRig::hub(&rig.root, Some(&rig.gate));
        rig.hub.consume_inbox();
        assert_eq!((rig.replies(), rig.answered()), (1, vec!["lead".to_string(), "maker".to_string()]));
    }

    /// Board #193, the no-crash path: an end whose reply was recorded closes the edge, so after a restart (the
    /// memo gone, the edge folded from the log) the next turn's reply goes to ITS requester only, never again
    /// to the first turn's.
    #[test]
    fn an_answered_end_closes_the_edge_and_the_next_turn_answers_only_its_own_requester() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "wi-an_answered_en");
        let mut rig = OrderRig::start(&server, vec![Ok(()), Ok(())]);
        rig.stop("done");
        assert_eq!(rig.answered(), ["lead"], "control: the first turn answered lead");
        rig.hub = OrderRig::hub(&rig.root, Some(&rig.gate));
        rig.prompt("[tmm chat 2026-12-03 10:52] maker: @dev next");
        rig.hub = OrderRig::hub(&rig.root, Some(&rig.gate));
        rig.stop("done");
        assert_eq!((rig.replies(), rig.answered()), (2, vec!["lead".to_string(), "maker".to_string()]), "each requester once");
    }

    /// Ruling 67-4, added (validator-2's startup case): a retained end with a reply consumed while NO poster is
    /// installed is owed, never acknowledged unposted: kept, nothing typed; once the poster is in, one room
    /// reply, then one command.
    #[test]
    fn a_reply_with_no_poster_installed_is_owed_until_one_records_it() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "wi-a_reply_with_n");
        let mut rig = OrderRig::start(&server, vec![Ok(())]);
        rig.hub = OrderRig::hub(&rig.root, None);
        rig.stop("done");
        super::super::flush_on_start();
        super::super::flush_idle(&rig.session);
        assert!(typed().is_empty() && rig.replies() == 0, "owed: nothing typed, nothing posted: {:?}", typed());
        assert_eq!(std::fs::read_dir(rig.root.join("inbox")).unwrap().count(), 1, "the Stop stays in the inbox");
        rig.hub.set_room_poster(rig.gate.clone());
        rig.hub.consume_inbox();
        assert_eq!((rig.replies(), typed()), (1, vec!["/compact".to_string()]), "one room reply, then one command");
    }

    /// Ruling 67-5 (2), validator-2's note 41: the discharge is its own durable fact, written in the reply's
    /// room-row transaction, never the transcript row: after one reply and one command, PURGING that reply
    /// (`hub_msg_purge`'s `rooms::delete_messages`, "forgets them for good") changes nothing: a new context
    /// command to the idle agent is typed at once, and a start flush after the purge types nothing extra.
    #[test]
    fn a_purged_reply_stays_discharged() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "wi-a_purged_reply");
        let rig = OrderRig::start(&server, vec![Ok(())]);
        rig.stop("done");
        assert_eq!((rig.replies(), typed()), (1, vec!["/compact".to_string()]), "control: one reply, one command");
        cancel_command(&rig.session, rig.held, "human").expect("the typed /compact stops waiting for its effect");
        let room = crate::projects::rooms::session_room(&rig.session).unwrap();
        let row = telemetry::end_row(&rig.session, "dev").unwrap();
        assert_eq!(crate::projects::rooms::delete_messages(&room, &[reply_id(row)]).unwrap(), 1, "the reply is purged");
        assert_eq!(rig.replies(), 0);
        super::super::flush_on_start();
        assert_eq!(typed(), ["/compact"], "a start flush after the purge types nothing extra");
        let target = super::super::agent_target(&rig.session, "dev").unwrap();
        assert_eq!(command_when_idle(&rig.session, "dev", &target, "/clear", "m9", "human"), Ok(WhenIdle::Typed), "the idle agent gets a new command at once");
        assert_eq!(typed(), ["/compact", "/clear"]);
    }

    /// Board #202, through the real hook consumer: a model turn's Stop with reply text marks its end with the
    /// ENVELOPE's backend, and its posted reply makes it that backend's last answer. The held `/compact` typed at
    /// the idle edge then runs a command turn whose Stop also posts a reply: it is NOT an answer (ruling 202-2).
    /// The window's launch.json naming another backend changes nothing: the backend is the one at the end.
    #[test]
    fn a_replied_model_turn_records_the_envelopes_backend_and_a_command_turn_does_not() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "wi-a_replied_mode");
        let rig = OrderRig::start(&server, vec![Ok(()), Ok(())]);
        let ws = crate::projects::managed_home(&rig.session, "dev").expect("dev is managed");
        std::fs::write(ws.join("launch.json"), serde_json::json!({ "backend": "codex", "input_mode": "queue", "cmd": "x" }).to_string()).unwrap();
        let by = |row: i64| crate::projects::with_store(|st| st.activity_answered_by(row)).unwrap();
        rig.stop("done");
        let first = telemetry::end_row(&rig.session, "dev").unwrap();
        assert_eq!(by(first).as_deref(), Some("claude"), "the envelope's backend, not launch.json's codex");
        let answers = telemetry::last_answers();
        assert!(answers.iter().any(|(b, _, w, _)| b == "claude" && w == "dev"), "{answers:?}");
        rig.prompt("/compact");
        rig.stop("Compacted.");
        assert_eq!(rig.bodies().len(), 2, "control: the command turn's reply was posted too");
        let second = telemetry::end_row(&rig.session, "dev").unwrap();
        assert!(second > first);
        assert_eq!(by(second), None, "a /command turn is no answer");
    }

    /// Ruling 67-6, validator-2's note 49 (measured red at 68f64eb5): the discharge is keyed by the END and
    /// written only by the post made for it. A delayed provider notice posted after this end's reply, through
    /// the same production poster (`end: None`), leaves the end discharged: its row reads `REPLIED`, a start
    /// flush types nothing extra, and a new command to the idle agent is typed at once.
    #[test]
    fn a_notice_posted_after_an_ends_reply_leaves_that_end_discharged() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "wi-a_notice_poste");
        let rig = OrderRig::start(&server, vec![Ok(())]);
        rig.stop("done");
        assert_eq!((rig.replies(), typed()), (1, vec!["/compact".to_string()]), "control: one reply, one command");
        let row = telemetry::end_row(&rig.session, "dev").unwrap();
        let via = || crate::projects::with_store(|st| st.activity_via(row)).unwrap();
        assert_eq!(via().as_deref(), Some(crate::projects::store::REPLIED), "the end's own row is discharged");
        cancel_command(&rig.session, rig.held, "human").expect("the typed /compact stops waiting for its effect");
        crate::server::post_final_for_test(&rig.session, "dev", None, "provider notice", &["human".to_string()], |_, _| {}).expect("the notice is posted");
        assert_eq!(via().as_deref(), Some(crate::projects::store::REPLIED), "a post for no end writes no discharge");
        super::super::flush_on_start();
        assert_eq!(typed(), ["/compact"], "a start flush types nothing extra");
        let target = super::super::agent_target(&rig.session, "dev").unwrap();
        assert_eq!(command_when_idle(&rig.session, "dev", &target, "/clear", "m9", "human"), Ok(WhenIdle::Typed), "the idle agent gets a new command at once");
    }

    /// Ruling 67-3 (c): an end with no reply at all (nothing to post) releases the command at its flush.
    #[test]
    fn an_end_with_no_reply_releases_the_held_command() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "wi-an_end_with_no");
        let rig = OrderRig::start(&server, vec![]);
        rig.stop("");
        assert!(rig.seen().is_empty(), "nothing was posted");
        assert_eq!(typed(), ["/compact"], "released by the end's own flush");
    }

    /// Board #271, the NAMED LIMIT (ruling 271-1 Q1; its cure is #273's), on the room's side: a stop after the reply's
    /// transaction and before the Stop is accepted. The replayed Stop finds its end discharged, writes a new end and
    /// posts the reply once more, to nobody: two room rows, the second `to: []`; the line is SAID to the requester
    /// once (the `said` seam: this rig has no requester pane; what its pane submits is read in
    /// `hub_rpc/return_tests.rs`'s `a_stop_after_the_replys_transaction_types_the_return_once_and_…`).
    #[test]
    fn a_stop_after_the_replys_transaction_posts_it_once_more_to_nobody_and_says_its_line_to_the_requester_once() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "wi-a_stop_after_r");
        let mut rig = OrderRig::start(&server, vec![Err(RECORD_THEN_STOP.into()), Ok(()), Ok(())]);
        rig.stop("done");
        assert_eq!((rig.replies(), rig.answered()), (1, vec!["lead".to_string()]), "recorded, the Stop not accepted");
        rig.hub = OrderRig::hub(&rig.root, Some(&rig.gate));
        super::super::flush_on_start();
        rig.hub.consume_inbox();
        let room = crate::projects::rooms::session_room(&rig.session).unwrap();
        let to: Vec<serde_json::Value> = crate::projects::rooms::history_page(&room, None, 50)["messages"].as_array().unwrap().iter().filter(|m| m["from"] == "dev").map(|m| m["to"].clone()).collect();
        assert_eq!(to, vec![serde_json::json!(["lead"]), serde_json::json!([])], "the second row is to nobody");
        assert_eq!(rig.answered(), vec!["lead".to_string()], "the requester's line said once (the seam, not a pane)");
    }
}

/// Board #288: the lifetime refusal by its typed outcome at both consumers, in a file of its own.
#[cfg(test)]
#[path = "tests/replaced_variant_tests.rs"]
mod replaced_variant_tests;
