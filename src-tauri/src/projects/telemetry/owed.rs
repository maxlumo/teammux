//! An end that still owes its final reply (board #67) and the replay of the Stop that owes it (board #193).
//!
//! The end hook writes the end row (`via` = `OWES_REPLY`) before it posts the reply; the post discharges it. A
//! gateway that dies in between keeps the Stop, and its replay is THAT end's retry: no second end, the requesters
//! of the turn that end closed, the same end's id for the post. Every read here is fallible, and each caller chooses
//! its own safe side: #67's barrier counts a failed read as owed, a replay keeps the Stop.

use super::*;

/// The window's latest end when it still owes its final reply; `Ok(None)` when it has no durable end or the end
/// owes nothing. The ONE definition of "the latest end still owes" (#67's `reply_owed`, #193's retry).
pub fn latest_end_owing(session: &str, window: &str) -> Result<Option<i64>, String> {
    let Some(row) = end_row(session, window).filter(|_| persists()) else { return Ok(None) };
    Ok(super::super::with_store(|s| s.activity_via(row))?.filter(|via| via == OWES_REPLY).map(|_| row))
}

/// The end a Stop RETRIES (#193): the window is idle (no fact since its latest end) and that end still owes.
/// A window whose turn is UNKNOWN (its log could not be replayed, #394) is an Err, never "busy, so nothing owes"
/// (ruling 193-5): unknown is busy for typing, and the safe side for a replay is to keep the Stop.
pub fn owed_end(session: &str, window: &str) -> Result<Option<i64>, String> {
    if persists() && !turn_known(session, window) {
        return Err("its turn is not known: the log could not be replayed".into());
    }
    if turn_busy(session, window) {
        return Ok(None);
    }
    latest_end_owing(session, window)
}

/// Visit the senders of every prompt of the turn `end` closed (the prompts after the end before it), oldest first.
pub fn for_each_input_of_end(session: &str, window: &str, end: i64, mut visit: impl FnMut(&[String])) -> Result<usize, String> {
    super::super::with_store(|s| s.for_each_open_turn_prompt(session, window, None, Some(end), |text, stored| visit(&senders(text, stored))))
}

/// One input's senders: its stored `requesters` (#257), or, for an older row, its text parsed by `address::requesters`.
pub(super) fn senders(text: &str, stored: Option<&str>) -> Vec<String> {
    stored.and_then(|j| serde_json::from_str::<Vec<String>>(j).ok()).unwrap_or_else(|| crate::address::requesters(text))
}

/// The retry of an owing `end` in place of a new end row (#193): `Ok(Some(end))` to post under it. A retry writes no
/// fact, so the two checks a write makes are made here: under a restore generation, its hold must still carry the
/// launch (#422: a replaced generation's Stop has no effect, its fence noted as a write's would be); and a Stop that
/// has NO reply to post releases the end's obligation with one log line, so the end is not stranded owing for ever.
/// Since ruling 193-4 a body read from a session file is kept with the Stop before its end is written
/// (`agent_notifications::replay::keep_body`), so only an end written by an earlier build (b6c917e8, 2026-12-03)
/// and interrupted before this one reaches the release. A failed read or write is an Err.
pub fn retry_end(session: &str, window: &str, end: i64, posts: bool) -> Result<Option<i64>, String> {
    if let Some(launch) = generation_for(session, window) {
        match super::super::with_store(|s| s.hold_by_launch(&launch)) {
            Ok(Some(_)) => {}
            Ok(None) => {
                note_generation_write(session, window, super::super::store::GENERATION_REPLACED);
                return Ok(None);
            }
            Err(e) => {
                note_generation_write(session, window, &e);
                return Ok(None);
            }
        }
    }
    if !posts {
        super::super::with_store(|s| s.release_owed_end(end))?;
        let line = format!("⚠  {session}:{window}: its replayed end {end} had no reply text left: nothing was returned to its requesters");
        eprintln!("{line}");
        #[cfg(test)]
        RELEASED.with(|r| r.borrow_mut().push(line));
    }
    Ok(Some(end))
}

/// Test seam: `retry_end` under the restore generation `launch`, and how its fence went.
#[cfg(test)]
pub(crate) fn retry_end_under_for_test(session: &str, window: &str, launch: &str, end: i64) -> (Result<Option<i64>, String>, GenerationWrite) {
    with_generation(Some((session, window, launch)), || retry_end(session, window, end, true))
}

#[cfg(test)]
thread_local! {
    /// Test witness: the log lines `retry_end` wrote for a released end, on this thread.
    static RELEASED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}
/// Test witness: take the release lines said on this thread.
#[cfg(test)]
pub(crate) fn take_release_lines_for_test() -> Vec<String> { RELEASED.with(|r| r.take()) }

/// Board #202: `record_owing_end`, and when this end is a model turn that ANSWERED, the backend it ran AT this end
/// recorded on its row (`answered_by`), from the hook envelope's own `backend`. It qualifies only when it is
/// `completed`, its reply is real text (`EndQuality::Said`, the proof `note_answered` already reads), it owes the
/// room that reply, and a prompt of its turn is not a `/command` (ruling 202-2). A mark that cannot be written is
/// no credit, never an error: the end itself is recorded as before. Board #207: with the settings revision the
/// answering incarnation was LAUNCHED with, from the envelope's own stamp (`settings_rev`), never today's recipe.
pub fn record_owing_end_by(session: &str, window: &str, kind: &str, quality: EndQuality, failure: Option<&str>, owes: bool, backend: &str, settings_rev: Option<&str>) -> Option<i64> {
    let row = record_owing_end(session, window, kind, quality, failure, owes);
    if let (Some(end), Some(b)) = (row.filter(|r| *r > 0), crate::backends::Backend::parse(backend)) {
        if kind == "completed" && quality == EndQuality::Said && owes && persists() {
            let rev = crate::backends::settings::launched_revision(settings_rev, b.name());
            let _ = queue(|s| s.mark_answered_by(session, window, end, b.name(), rev));
        }
    }
    row
}

/// Board #202: each backend's last answer per settings revision, `Store::last_answers`; an unreadable store gives none (no credit).
pub fn last_answers() -> Vec<(String, i64, String, i64)> {
    if !persists() {
        return Vec::new();
    }
    queue(|s| s.last_answers()).unwrap_or_default()
}
