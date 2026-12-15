//! The ONE retire door for a held line its recipient can no longer take
//! (board #219; hub-composer.md § A window that is gone, agent-status.md §
//! Killing an agent's CLI): its recipient's LIFETIME ended (removed, or the
//! name now another agent's) or its PLAIN window closed. Each row is retired
//! and said `undelivered (reason)` on the recipient's feed, as before; the
//! room gets one line naming the messages, and each AGENT sender one line in
//! its pane, so a line accepted for an agent is delivered once or its sender
//! is told. A person's Escape keeps its own drop (`telemetry::drop_held`,
//! #257 decision 1): the person did it and sees it. A held `/command` whose
//! write began and failed leaves by the same door in the UNCONFIRMED state's
//! own words (board #288, `Retired::Unconfirmed`): one state, one form.

use super::super::store::DeliveryRow;
use super::telemetry;

/// Why a plain window's held line was not typed (board #404 review).
pub(crate) const WINDOW_CLOSED: &str = "its window closed";

/// What a retirement says (board #288): `Undelivered` nothing was typed, with its reason (the line is not owed);
/// `Unconfirmed` a held command's write began and failed, so it may be waiting in the composer: the words of an
/// unconfirmed line (`unconfirmed_line`, the feed's `unconfirmed:` warn, `unconfirmed_notice`), never that no key landed.
#[derive(Clone, Copy)]
pub(crate) enum Retired<'a> {
    Undelivered(&'a str),
    Unconfirmed,
}

pub(crate) fn retire(session: &str, window: &str, rows: &[DeliveryRow], reason: &str) {
    retire_as(session, window, rows, Retired::Undelivered(reason));
}

/// Retire `rows` of `session`:`window`, said once each, and tell the room and
/// every agent sender of the ones this call retired. Only rows still present
/// are retired: a row typed or retired meanwhile is not said again. A row is
/// deleted only TOGETHER with the room line that names it, in one store
/// transaction (ruling 219-6): when the room cannot be read, or the line
/// cannot be written, nothing is retired, stderr says how many lines and
/// why, and the rows stay held for the next trigger (the flush, the roster
/// poll); no `not delivered` line names a row that stays.
pub(crate) fn retire_as(session: &str, window: &str, rows: &[DeliveryRow], state: Retired<'_>) {
    if rows.is_empty() {
        return;
    }
    let reason = match state {
        Retired::Undelivered(reason) => reason,
        Retired::Unconfirmed => "its write began and failed",
    };
    let kept = |why: String| eprintln!("⚠️  {session}:{window}: {} held line(s) not retired ({reason}): {why}", rows.len());
    let room = match super::super::rooms::session_room(session) {
        Ok(room) => room,
        Err(e) => return kept(format!("the room cannot be read ({e})")),
    };
    let now = chrono::Local::now();
    // Each row's own message, by row id, read ONCE: the check and the map are that one read (ruling 288-4 (1)). A row
    // with none (a board notice, a typed first prompt) names no sender.
    let mut msg_of: std::collections::HashMap<i64, super::super::store::HubMsg> = Default::default();
    for r in rows.iter().filter(|r| !r.msg_id.is_empty()) {
        match super::super::with_store(|s| s.hub_message_by_id(&room, &r.msg_id)) {
            Ok(Some(m)) => {
                msg_of.insert(r.id, m);
            }
            Ok(None) => {}
            // An UNCONFIRMED retire names its sender or none, so a failed read is never taken as "no message" (board
            // #288, code-quality.md § 2): nothing is retired, the row stays for its named limit.
            Err(e) if matches!(state, Retired::Unconfirmed) => return kept(format!("its message could not be read ({e})")),
            // Undelivered keeps main's form: a failed read names no sender.
            Err(_) => {}
        }
    }
    // (sender, "HH:MM \"excerpt\"") of each, for the room line.
    let what = |m: &super::super::store::HubMsg| format!("{} \"{}\"", super::short_when(m.ts, now), excerpt(&m.body));
    let named_of: std::collections::HashMap<i64, (String, String)> = msg_of.iter().map(|(id, m)| (*id, (m.sender.clone(), what(m)))).collect();
    let ids: Vec<i64> = rows.iter().map(|r| r.id).collect();
    let line_for = |retired: &[i64]| {
        let named: Vec<(String, String)> = retired.iter().filter_map(|id| named_of.get(id).cloned()).collect();
        let first = retired.iter().min().copied().unwrap_or_default();
        let (id, body) = match state {
            Retired::Undelivered(_) => (format!("undelivered:{session}:{window}:{first}"), room_line(window, reason, &named, retired.len())),
            // The unconfirmed line's own form and id (board #437): its sender and time, or none when the room holds no message.
            // The sender is the one already read for the room line (`named_of`): no second read of a message's sender.
            Retired::Unconfirmed => (super::super::store::unconfirmed_line_id(first), match (named_of.get(&first), msg_of.get(&first)) {
                (Some((sender, _)), Some(m)) => super::unconfirmed_line(window, sender, &super::short_when(m.ts, now), &[]),
                _ => super::unconfirmed_line_without_source(window, &[]),
            }),
        };
        super::super::store::OnceLine { room: room.clone(), id, sender: super::NOTICE_SENDER.to_string(), body }
    };
    let (retired, message) = match super::super::with_store(|s| s.retire_with_line(&ids, line_for, now.timestamp_millis())) {
        Ok(done) => done,
        Err(e) => return kept(format!("the room line could not be written ({e})")),
    };
    super::super::rooms::push_stored(message.as_slice());
    for row in rows.iter().filter(|r| retired.contains(&r.id)) {
        match state {
            Retired::Undelivered(_) => telemetry::record_undelivered(session, window, &row.shown(), reason),
            Retired::Unconfirmed => telemetry::record_warn(session, window, &unconfirmed_warn(&row.shown())),
        }
    }
    // Who is told, through the one rule (`notices::told`, board #271).
    let mut by_sender: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    for m in retired.iter().filter_map(|id| msg_of.get(id)) {
        if let Some(sender) = super::notices::told(m).filter(|s| *s != window) {
            let said = match state {
                Retired::Undelivered(_) => what(m),
                Retired::Unconfirmed => super::short_when(m.ts, now),
            };
            by_sender.entry(sender.to_string()).or_default().push(said);
        }
    }
    if by_sender.is_empty() {
        return;
    }
    let (session, window, reason, stamp) = (session.to_string(), window.to_string(), reason.to_string(), now.format("%Y-%m-%d %H:%M").to_string());
    let unconfirmed = matches!(state, Retired::Unconfirmed);
    // On its own thread, bound to this server (board #140): the caller may
    // hold the recipient's window lock, and a sender's pane takes its own.
    crate::tmux::spawn_bound(move || {
        for (sender, whats) in by_sender {
            let line = if unconfirmed {
                super::unconfirmed_notice(&whats.iter().map(|w| (window.as_str(), w.as_str())).collect::<Vec<_>>(), &stamp)
            } else {
                notice(&window, &reason, &whats, &stamp)
            };
            let _ = super::super::deliver_chat_line(&session, &sender, &line);
        }
    });
}

/// The feed's warn for an unconfirmed row: the ONE definition, for the sweep (`telemetry::sweep_deliveries`) and a
/// held command's begun write (board #288).
pub(crate) fn unconfirmed_warn(shown: &str) -> String {
    let cut: String = shown.chars().take(160).collect();
    format!("unconfirmed: {cut}{}", if shown.chars().count() > 160 { "…" } else { "" })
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
