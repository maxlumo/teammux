//! The hold door of the one deliveries table (boards #257, #116, #261): a line held, the batch released before its
//! keys and held again when refused before them, and a steered batch settled once its keys are in. Moved verbatim
//! out of telemetry.rs (board #261: a move-only commit, so that file does not grow; only the store's path changes).

use super::*;

/// A line for a busy queue-mode agent (board #257): a row in the ONE
/// deliveries table, persisted like every other, but not typed yet. It is
/// invisible to the echo match and the sweep until `release_held` marks it
/// typed at the turn's end.
/// `Err` when the row could not be written: the caller must not report the
/// line as queued (it falls back to typing it now, board #257 review).
pub fn record_held(session: &str, window: &str, line: &str, ask_at: usize, msg_id: &str) -> Result<(), String> {
    record_held_for(session, window, line, ask_at, msg_id, None)
}

/// `record_held` with the LIFETIME the line is for (board #116): the
/// recipient's home id, which the flush compares before it types. `None`
/// stores none, and the line is typed as before.
pub fn record_held_for(session: &str, window: &str, line: &str, ask_at: usize, msg_id: &str, home: Option<&str>) -> Result<(), String> {
    before_hold(session, window);
    queue(|s| s.insert_held(&super::super::store::NewHeld { session, window, line, ask_at, ts: now(), msg_id, home }))
}

/// What a hold takes before its row is written (board #261: also before a post's own transaction holds rows, which
/// runs no telemetry inside it): the session's recovery mark, read BEFORE the insert so the row is this process's,
/// and the window's record, so `retain_windows` sees it.
pub fn before_hold(session: &str, window: &str) {
    recovery_mark(session);
    with_rec(session, window, |_| {});
}

/// The rows are about to be typed: they become ordinary pending deliveries
/// whose ack clock starts now. Called BEFORE the typing, like
/// `record_delivery` is the record of a promise — an echo racing the end
/// of `send_command` must already find them. All or nothing (one
/// transaction); on `Err` nothing flipped and the caller must type nothing.
pub fn release_held(ids: &[i64]) -> Result<(), String> {
    let now = now();
    queue(|s| s.set_deliveries_held(&ids.iter().map(|id| (*id, now, false)).collect::<Vec<_>>(), false))
}

/// The typing was refused before any key: the batch goes back to held, still owed, each row with the time it was
/// held at and its warned mark (board #261: its held warning is said once while it cannot be written). All or
/// nothing, like the release.
pub fn rehold(batch: &[super::super::store::DeliveryRow]) -> Result<(), String> {
    queue(|s| s.set_deliveries_held(&batch.iter().map(|r| (r.id, r.ts, r.warned)).collect::<Vec<_>>(), true))
}

/// Typed rows whose lines were STEERED into a running turn (#276, board #261): they owe no echo, so once their keys
/// are in they are deleted, ONE transaction. A row already gone (an echo settled it) is no error.
pub fn settle_steered(ids: &[i64]) -> Result<(), String> {
    queue(|s| s.delete_typed_deliveries(ids))
}
