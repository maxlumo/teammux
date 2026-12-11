//! Board #261: a posted message and its deliveries are recorded together. `hub_post` (and `tmm send`, which posts
//! through it) used to commit the message alone and only then decide, recipient by recipient, to type the line or
//! hold it; a gateway that stopped in between (every deploy restarts it) left a message nobody received and nothing
//! reported. Now the recipients are resolved first (tmux, the project, each one's lifetime), then ONE store
//! transaction writes the message, #257's request when the client named the id, and one HELD deliveries row per
//! recipient with its final line (the team context read in that same step), and only then is each recipient's row
//! delivered through the one decision (`delivery::deliver_recorded`). From that commit on, every recipient's line is
//! a row the existing queue types once or reports (agent-status.md § A post's deliveries are written with it).
use super::*;
use super::routed::{resolve, typed_line, with_offline, Reach};

/// One post on its way: where, by whom, what, to whom (`route`: the set a person confirmed, else the body's
/// addresses), the client's id and digest (#257), and whether it is only recorded.
pub(super) struct Post<'a> {
    pub(super) session: &'a str,
    pub(super) room: &'a str,
    pub(super) from: &'a str,
    pub(super) body: &'a str,
    pub(super) detached: bool,
    pub(super) route: Option<Vec<String>>,
    pub(super) request: Option<(String, String)>,
    pub(super) record_only: bool,
}

// Board #261's boundary: a gateway that stops right after the post's transaction, taken once.
#[cfg(test)]
thread_local! { pub(crate) static STOP_AFTER_RECORD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
/// Run once between the recipients' resolution and the post's transaction (validator's context row, #261 note 5). One
/// process-wide slot: safe while the Rust suite runs one test at a time, as it does.
#[cfg(test)]
pub(crate) static BEFORE_RECORD: std::sync::Mutex<Option<Box<dyn FnOnce() + Send>>> = std::sync::Mutex::new(None);

/// Record `p` with its held rows and deliver them. `Ok(Ok((row, true)))` recorded now, with `offline` when a
/// recipient was not reached; `Ok(Ok((row, false)))` the row an earlier post under the same id recorded (nothing
/// typed); `Ok(Err(why))` refused; `Err` the store failed, and nothing was recorded or typed.
pub(super) fn post(p: Post<'_>) -> Result<Result<(serde_json::Value, bool), String>, String> {
    let Post { session, room, from, body, detached, route, request, record_only } = p;
    let recipients = route.unwrap_or_else(|| addressed(session, body));
    // Everything that asks tmux, the project or a lifetime happens HERE, before the store's lock (code-quality.md).
    let reach = (!record_only && !recipients.is_empty()).then(|| resolve(session, from, &recipients, detached, crate::tmux::list_panes));
    let names = crate::projects::names::names(session);
    let found: Vec<(&routed::Target, Result<Option<String>, crate::projects::delivery::Unbound>)> = match &reach {
        Some(Reach::Found(r)) => r.targets.iter().map(|t| (t, crate::projects::delivery::bind_lifetime(session, &t.window, None))).collect(),
        _ => Vec::new(),
    };
    for (t, bound) in &found {
        if bound.is_ok() {
            crate::projects::telemetry::before_hold(session, &t.window);
        }
    }
    #[cfg(test)]
    if let Some(f) = BEFORE_RECORD.lock().unwrap().take() {
        f()
    }
    let mut refused_lines: Vec<String> = Vec::new();
    let stored = crate::projects::rooms::post_held(room, session, request.as_ref().map(|(id, digest)| (id.as_str(), digest.as_str())), from, body, &recipients, |s, msg| {
        let Some(Reach::Found(r)) = &reach else { return Vec::new() };
        let (history, clipped) = if r.needs_context { history_in(s, room, msg.seq, &r.managed_names) } else { (Vec::new(), false) };
        let mut held = Vec::new();
        for (t, bound) in &found {
            let line = typed_line(&names, from, body, t, &history, clipped);
            match bound {
                Ok(home) => held.push(crate::projects::store::post_requests::HeldLine { window: t.window.clone(), line: line.text, ask_at: line.ask_at, home: home.clone() }),
                Err(_) => refused_lines.push(crate::address::shown(&line.text, line.ask_at)),
            }
        }
        held
    })?;
    let (mut msg, recorded) = match stored {
        Ok(stored) => stored,
        Err(why) => return Ok(Err(why)),
    };
    if !recorded {
        return Ok(Ok((msg, false)));
    }
    #[cfg(test)]
    if STOP_AFTER_RECORD.with(|s| s.replace(false)) {
        return Ok(Ok((msg, true)));
    }
    let offline = match &reach {
        None => Vec::new(),
        Some(Reach::Unreached { ws, checked }) => offline_report(session, room, from, &recipients, &[], ws.as_deref(), *checked),
        Some(Reach::Found(r)) => {
            let mut refused: Vec<(String, &'static str)> = Vec::new();
            let mut lines = refused_lines.into_iter();
            for (t, bound) in &found {
                // A test's gateway stop mid fan-out: nothing after it runs.
                #[cfg(test)]
                if crate::projects::delivery::STOP_AT_FLIP.with(|s| s.get()) == crate::projects::delivery::STOPPED {
                    return Ok(Ok((msg, true)));
                }
                match bound {
                    Ok(_) => crate::projects::delivery::deliver_recorded(session, &t.window, &t.target),
                    // A found agent whose bind refused the line (#116): no row, said as before.
                    Err(why) => {
                        crate::projects::telemetry::record_undelivered(session, &t.window, &lines.next().unwrap_or_default(), why.reason());
                        refused.push((t.window.clone(), why.word()));
                    }
                }
            }
            let reached: Vec<String> = found.iter().map(|(t, _)| t.window.clone()).collect();
            let mut offline = offline_report(session, room, from, &recipients, &reached, r.ws.as_deref(), true);
            offline.extend(refused);
            offline
        }
    };
    with_offline(&mut msg, &offline);
    Ok(Ok((msg, true)))
}

/// The room's history before `seq`, routed for the team context, read through the store the post's transaction
/// holds (the same page and archive `deliver_routed_with` reads through the room).
fn history_in(s: &crate::projects::store::Store, room: &str, seq: i64, managed: &[String]) -> (Vec<RoutedChat>, bool) {
    let (msgs, more, _) = s.hub_page(room, Some(seq), TEAM_CONTEXT_HISTORY_LIMIT).unwrap_or((Vec::new(), false, 0));
    let hidden: std::collections::HashSet<String> = s.archived_ids(room).unwrap_or_default().into_iter().collect();
    let messages: Vec<serde_json::Value> = msgs.iter().map(crate::projects::rooms::message_json).collect();
    (route_chat_history_hiding(&messages, managed, &hidden), more)
}
