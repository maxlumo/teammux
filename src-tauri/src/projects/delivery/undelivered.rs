//! The ONE retire door for a held line its recipient can no longer take
//! (board #219; hub-composer.md § A window that is gone, agent-status.md §
//! Killing an agent's CLI): its recipient's LIFETIME ended (removed, or the
//! name now another agent's) or its PLAIN window closed. Each row is retired
//! and said `undelivered (reason)` on the recipient's feed, as before; the
//! room gets one line naming the messages, and each AGENT sender one line in
//! its pane, so a line accepted for an agent is delivered once or its sender
//! is told. A person's Escape keeps its own drop (`telemetry::drop_held`,
//! #257 decision 1): the person did it and sees it.

use super::super::store::DeliveryRow;
use super::telemetry;

/// Why a plain window's held line was not typed (board #404 review).
pub(crate) const WINDOW_CLOSED: &str = "its window closed";

/// Retire `rows` of `session`:`window`, said once each, and tell the room and
/// every agent sender of the ones this call retired. Only rows still present
/// are retired: a row typed or retired meanwhile is not said again. A row is
/// deleted only TOGETHER with the room line that names it, in one store
/// transaction (ruling 219-6): when the room cannot be read, or the line
/// cannot be written, nothing is retired, stderr says how many lines and
/// why, and the rows stay held for the next trigger (the flush, the roster
/// poll); no `not delivered` line names a row that stays.
pub(crate) fn retire(session: &str, window: &str, rows: &[DeliveryRow], reason: &str) {
    if rows.is_empty() {
        return;
    }
    let kept = |why: String| eprintln!("⚠️  {session}:{window}: {} held line(s) not retired ({reason}): {why}", rows.len());
    let room = match super::super::rooms::session_room(session) {
        Ok(room) => room,
        Err(e) => return kept(format!("the room cannot be read ({e})")),
    };
    let now = chrono::Local::now();
    // Each row's own message, by row id; a row with none (a board notice, a typed first prompt) names no sender.
    let msg_of: std::collections::HashMap<i64, super::super::store::HubMsg> = rows
        .iter()
        .filter(|r| !r.msg_id.is_empty())
        .filter_map(|r| super::super::with_store(|s| s.hub_message_by_id(&room, &r.msg_id)).ok().flatten().map(|m| (r.id, m)))
        .collect();
    // (sender, "HH:MM \"excerpt\"") of each, for the room line.
    let what = |m: &super::super::store::HubMsg| format!("{} \"{}\"", super::short_when(m.ts, now), excerpt(&m.body));
    let named_of: std::collections::HashMap<i64, (String, String)> = msg_of.iter().map(|(id, m)| (*id, (m.sender.clone(), what(m)))).collect();
    let ids: Vec<i64> = rows.iter().map(|r| r.id).collect();
    let line_for = |retired: &[i64]| {
        let named: Vec<(String, String)> = retired.iter().filter_map(|id| named_of.get(id).cloned()).collect();
        let first = retired.iter().min().copied().unwrap_or_default();
        super::super::store::OnceLine { room: room.clone(), id: format!("undelivered:{session}:{window}:{first}"), sender: super::NOTICE_SENDER.to_string(), body: room_line(window, reason, &named, retired.len()) }
    };
    let (retired, message) = match super::super::with_store(|s| s.retire_with_line(&ids, line_for, now.timestamp_millis())) {
        Ok(done) => done,
        Err(e) => return kept(format!("the room line could not be written ({e})")),
    };
    super::super::rooms::push_stored(message.as_slice());
    for row in rows.iter().filter(|r| retired.contains(&r.id)) {
        telemetry::record_undelivered(session, window, &row.shown(), reason);
    }
    // Who is told, through the one rule (`notices::told`, board #271).
    let mut by_sender: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    for m in retired.iter().filter_map(|id| msg_of.get(id)) {
        if let Some(sender) = super::notices::told(m).filter(|s| *s != window) {
            by_sender.entry(sender.to_string()).or_default().push(what(m));
        }
    }
    if by_sender.is_empty() {
        return;
    }
    let (session, window, reason, stamp) = (session.to_string(), window.to_string(), reason.to_string(), now.format("%Y-%m-%d %H:%M").to_string());
    // On its own thread, bound to this server (board #140): the caller may
    // hold the recipient's window lock, and a sender's pane takes its own.
    crate::tmux::spawn_bound(move || {
        for (sender, whats) in by_sender {
            let _ = super::super::deliver_chat_line(&session, &sender, &notice(&window, &reason, &whats, &stamp));
        }
    });
}

/// The first words of a message, one line, for naming it.
fn excerpt(body: &str) -> String {
    let flat = body.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= 60 { flat } else { format!("{}…", flat.chars().take(60).collect::<String>()) }
}

/// The room's record: which messages were not delivered to `recipient`, and why.
pub fn room_line(recipient: &str, reason: &str, named: &[(String, String)], count: usize) -> String {
    let lines = |n: usize| if n == 1 { "1 held line".to_string() } else { format!("{n} held lines") };
    let mut parts: Vec<String> = named.iter().map(|(sender, what)| format!("{sender}'s message of {what}")).collect();
    match count.saturating_sub(named.len()) {
        0 => {}
        rest if parts.is_empty() => parts.push(lines(rest)),
        rest => parts.push(format!("and {} with no message to name", lines(rest))),
    }
    let what = parts.join(", ");
    format!("[tmm] not delivered to {recipient} ({reason}): {what}. Nothing was typed; resend it if it still matters.")
}

/// The one line an agent sender's pane gets, in the stamped RESULT shape that
/// asks nothing of the reply edge (#347, #437), as `may_be_lost_notice`.
pub fn notice(recipient: &str, reason: &str, whats: &[String], stamp: &str) -> String {
    let (msgs, it) = if whats.len() == 1 { ("message", "it") } else { ("messages", "them") };
    format!(
        "[tmm chat {stamp}] {}: [reply] not delivered — your {msgs} of {} to @{recipient} {} not typed: {reason}. Resend {it} if it still matters.",
        super::NOTICE_SENDER,
        whats.join(", "),
        if whats.len() == 1 { "was" } else { "were" },
    )
}

#[cfg(test)]
#[path = "undelivered_tests.rs"]
mod tests;
