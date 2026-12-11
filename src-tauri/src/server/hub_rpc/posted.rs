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

/// Board #271: the final reply's return, through the rows of this module (kept beside it, as hub_rpc.rs may not grow).
#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
#[path = "return_tests.rs"]
mod return_tests;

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
    Ok(post_found(p)?.map(|(msg, recorded, _)| (msg, recorded)))
}

/// `post`, also answering the windows a live managed pane was FOUND for (the line was handed to the one delivery
/// path for each: board #507 review P1-D), which `board note --notify` reports as what it attempted (road 2, #267).
pub(super) fn post_found(p: Post<'_>) -> Result<Result<(serde_json::Value, bool, Vec<String>), String>, String> {
    let Post { session, room, from, body, detached, route, request, record_only } = p;
    let recipients = route.unwrap_or_else(|| addressed(session, body));
    let held = prepare_held(session, from, recipients, detached, None, record_only);
    let stored = crate::projects::rooms::post_held(room, session, request.as_ref().map(|(id, digest)| (id.as_str(), digest.as_str())), from, body, &held.recipients, |s, msg| held.lines(s, msg))?;
    let (mut msg, recorded) = match stored {
        Ok(stored) => stored,
        Err(why) => return Ok(Err(why)),
    };
    if !recorded {
        return Ok(Ok((msg, false, Vec::new())));
    }
    let (reached, offline) = held.deliver(room);
    with_offline(&mut msg, &offline);
    Ok(Ok((msg, true, reached)))
}

/// A message's recipients, resolved BEFORE the store step that records it (board #261; #267: every road that records
/// a message and then types it): who is found (`resolve`), each one's lifetime bound (`given`: the lifetime its caller
/// resolved, an ask's asker, board #116), and the hold's own marks taken (`before_hold`). Then `lines`, INSIDE the
/// road's own transaction, builds each bound recipient's held row from the stored message; and `deliver`, AFTER it
/// commits, delivers those rows through the one decision.
pub(in crate::server) struct Held<'a> {
    session: &'a str,
    from: &'a str,
    pub(super) recipients: Vec<String>,
    reach: Option<Reach>,
    /// Per `reach`'s target, in order: its bound lifetime, or why the bind refused it.
    bound: Vec<Result<Option<String>, crate::projects::delivery::Unbound>>,
    names: crate::address::Names,
    /// The shown line of each refused bind, built with the rows, for its `undelivered` record.
    refused_lines: std::cell::RefCell<Vec<String>>,
    /// A final reply's return (board #271): a recipient not reached is said nowhere (no offline room line, no notice
    /// typed into the agent that just ended its turn), as `deliver_chat_line` was quiet.
    quiet: bool,
}

/// `Held` for `recipients` of a message `from` sends (`to_sender`: it may reach its own sender, a fired wake or a
/// detached post). `record_only`: nobody is resolved and nothing will be held.
pub(super) fn prepare_held<'a>(session: &'a str, from: &'a str, recipients: Vec<String>, to_sender: bool, given: Option<&str>, record_only: bool) -> Held<'a> {
    prepare_held_with(session, from, recipients, to_sender, given, record_only, crate::tmux::list_panes)
}

/// `prepare_held` with the pane lister injected (board #347 review P1-A): tmux answering with an ERROR is the one
/// thing no real session can stage safely.
#[allow(clippy::too_many_arguments)]
pub(super) fn prepare_held_with<'a>(
    session: &'a str,
    from: &'a str,
    recipients: Vec<String>,
    to_sender: bool,
    given: Option<&str>,
    record_only: bool,
    list_panes: impl FnOnce(&str) -> Result<Vec<crate::tmux::TmuxPane>, String>,
) -> Held<'a> {
    prepare_in(session, from, recipients, to_sender, given, record_only, routed::Expand::Mentions, list_panes)
}

#[allow(clippy::too_many_arguments)]
fn prepare_in<'a>(
    session: &'a str,
    from: &'a str,
    recipients: Vec<String>,
    to_sender: bool,
    given: Option<&str>,
    record_only: bool,
    expand: routed::Expand,
    list_panes: impl FnOnce(&str) -> Result<Vec<crate::tmux::TmuxPane>, String>,
) -> Held<'a> {
    // Everything that asks tmux, the project or a lifetime happens HERE, before the store's lock (code-quality.md).
    let reach = (!record_only && !recipients.is_empty()).then(|| resolve(session, from, &recipients, to_sender, expand, list_panes));
    let bound: Vec<_> = match &reach {
        Some(Reach::Found(r)) => r.targets.iter().map(|t| crate::projects::delivery::bind_lifetime(session, &t.window, given)).collect(),
        _ => Vec::new(),
    };
    if let Some(Reach::Found(r)) = &reach {
        for (t, b) in r.targets.iter().zip(&bound) {
            if b.is_ok() {
                crate::projects::telemetry::before_hold(session, &t.window);
            }
        }
    }
    #[cfg(test)]
    if let Some(f) = BEFORE_RECORD.lock().unwrap().take() {
        f()
    }
    Held { session, from, recipients, reach, bound, names: crate::projects::names::names(session), refused_lines: Default::default(), quiet: false }
}

/// `Held` for a final reply's return (road 6, board #271): `from` the replying agent, `requesters` the physical names
/// its edge carries that may have a pane, each bound to its lifetime AT THE REPLY (#116); quiet on a miss.
///
/// Its requesters are EXACT agent names by construction (ruling 271-3 (3), 271-4 (c)): a reserved word
/// (`address::is_routing_word`, the one definition that keeps any agent or label from holding it) is dropped, and the
/// rest are resolved with no expansion at all (`Expand::Exact`), as the old door looked for a window of that exact name.
pub(in crate::server) fn prepare_return<'a>(session: &'a str, from: &'a str, requesters: Vec<String>) -> Held<'a> {
    let requesters: Vec<String> = requesters.into_iter().filter(|name| !crate::address::is_routing_word(name)).collect();
    Held { quiet: true, ..prepare_in(session, from, requesters, false, None, false, routed::Expand::Exact, crate::tmux::list_panes) }
}

impl Held<'_> {
    fn found(&self) -> Option<&routed::Resolved> {
        match &self.reach {
            Some(Reach::Found(r)) => Some(r),
            _ => None,
        }
    }

    /// The held row of each bound recipient of `msg`, built inside the road's transaction from the stored row (its
    /// body, and the team context read at its own seq through the store that transaction holds).
    pub(super) fn lines(&self, s: &crate::projects::store::Store, msg: &crate::projects::store::HubMsg) -> Vec<crate::projects::store::post_requests::HeldLine> {
        let Some(r) = self.found() else { return Vec::new() };
        let (history, clipped) = if r.needs_context { history_in(s, &msg.room, msg.seq, &r.managed_names) } else { (Vec::new(), false) };
        let mut held = Vec::new();
        let mut refused = self.refused_lines.borrow_mut();
        refused.clear();
        for (t, bound) in r.targets.iter().zip(&self.bound) {
            let line = typed_line(&self.names, self.from, &msg.body, t, &history, clipped);
            match bound {
                Ok(home) => held.push(crate::projects::store::post_requests::HeldLine { window: t.window.clone(), line: line.text, ask_at: line.ask_at, home: home.clone() }),
                Err(_) => refused.push(crate::address::shown(&line.text, line.ask_at)),
            }
        }
        held
    }

    /// The held row of each bound requester of a final reply (board #271): `line`, the reply's own typed text, built
    /// by its caller from the stored row; no team context and no read of the room (ruling 271-1 (D)).
    pub(in crate::server) fn return_lines(&self, line: &str) -> Vec<crate::projects::store::post_requests::HeldLine> {
        let Some(r) = self.found() else { return Vec::new() };
        let mut held = Vec::new();
        let mut refused = self.refused_lines.borrow_mut();
        refused.clear();
        for (t, bound) in r.targets.iter().zip(&self.bound) {
            match bound {
                Ok(home) => held.push(crate::projects::store::post_requests::HeldLine { window: t.window.clone(), line: line.to_string(), ask_at: 0, home: home.clone() }),
                Err(_) => refused.push(line.to_string()),
            }
        }
        held
    }

    /// After the road's transaction committed: each bound recipient's rows through the one decision, a refused bind
    /// said, the recipients not reached reported. The windows found, and the names not reached with why.
    pub(in crate::server) fn deliver(self, room: &str) -> (Vec<String>, Vec<(String, &'static str)>) {
        let session = self.session;
        #[cfg(test)]
        if STOP_AFTER_RECORD.with(|s| s.replace(false)) {
            return (Vec::new(), Vec::new());
        }
        match &self.reach {
            None => (Vec::new(), Vec::new()),
            Some(Reach::Unreached { .. }) if self.quiet => (Vec::new(), Vec::new()),
            Some(Reach::Unreached { ws, checked }) => (Vec::new(), offline_report(session, room, self.from, &self.recipients, &[], ws.as_deref(), *checked)),
            Some(Reach::Found(r)) => {
                let mut refused: Vec<(String, &'static str)> = Vec::new();
                let mut lines = self.refused_lines.take().into_iter();
                for (t, bound) in r.targets.iter().zip(&self.bound) {
                    // A test's gateway stop mid fan-out: nothing after it runs.
                    #[cfg(test)]
                    if crate::projects::delivery::STOP_AT_FLIP.with(|s| s.get()) == crate::projects::delivery::STOPPED {
                        return (Vec::new(), Vec::new());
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
                let reached: Vec<String> = r.targets.iter().map(|t| t.window.clone()).collect();
                let mut offline = if self.quiet { Vec::new() } else { offline_report(session, room, self.from, &self.recipients, &reached, r.ws.as_deref(), true) };
                offline.extend(refused);
                (reached, offline)
            }
        }
    }
}

/// Fire one scheduled wake (board #275), called by `projects::wakes::run` on a blocking thread with the wake's id.
/// Its recipients are resolved first, for the session the pending row names (with its sender: a self-wake reaches
/// its own pane); then ONE store transaction claims it, reads its project, appends its room line and holds each
/// recipient's row (#122, #267), and is rolled back whole when anything fails or the row's session or recipients
/// changed meanwhile (ruling 267-2: what the line stores as its recipients is what its rows were prepared for):
/// the wake stays due and the sleeper tries again after its back-off. Only then is each row delivered. A fired wake
/// has no caller to answer: its room line is the record.
pub(in crate::server) fn fire_wake(id: i64) {
    let w = match crate::projects::wakes::due(id) {
        Ok(Some(w)) => w,
        Ok(None) => return,
        Err(e) => return eprintln!("[wake] {id} not fired, kept due: {e}"),
    };
    let held = prepare_held(&w.session, &w.sender, crate::projects::wakes::fired_recipients(&w), true, None, false);
    let (_, crate::projects::Resolved { room, .. }, msg) = match crate::projects::wakes::fire_stored(id, &w.session, &held.recipients, |s, msg| held.lines(s, msg)) {
        Ok(Some(fired)) => fired,
        Ok(None) => return,
        Err(e) => return eprintln!("[wake] {id} not fired, kept due: {e}"),
    };
    crate::projects::rooms::push_stored(std::slice::from_ref(&msg));
    let _ = held.deliver(&room);
}

/// The room's history before `seq`, routed for the team context, read through the store the post's transaction
/// holds (the same page and archive `deliver_routed_with` reads through the room).
fn history_in(s: &crate::projects::store::Store, room: &str, seq: i64, managed: &[String]) -> (Vec<RoutedChat>, bool) {
    let (msgs, more, _) = s.hub_page(room, Some(seq), TEAM_CONTEXT_HISTORY_LIMIT).unwrap_or((Vec::new(), false, 0));
    let hidden: std::collections::HashSet<String> = s.archived_ids(room).unwrap_or_default().into_iter().collect();
    let messages: Vec<serde_json::Value> = msgs.iter().map(crate::projects::rooms::message_json).collect();
    (route_chat_history_hiding(&messages, managed, &hidden), more)
}
