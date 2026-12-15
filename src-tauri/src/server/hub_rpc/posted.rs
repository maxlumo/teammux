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
/// Board #263: a post's answer leaves before its typing, on a real gateway (ignored: it runs this tree's binary).
#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
#[path = "answer_rig_tests.rs"]
mod answer_rig_tests;
/// Board #263: the answer's typing, in-process: order, the tail, the guard, the door's one caller.
#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
#[path = "answer_tests.rs"]
mod answer_tests;
#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
#[path = "owed_tests.rs"]
mod owed_tests;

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
    let (reached, offline) = held.deliver_after_answer(room);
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
    /// Board #297 (ruling 297-2, the fifth word as narrowed): from THIS resolution, the one the delivery is built from,
    /// the word that stops a repeating wake's occurrence, or None. Who can receive it could not be read: the project
    /// or tmux could not be asked. No recipient can receive it: the resolution succeeded and no agent can be typed or
    /// held (none found, or every bind refused), and the person is not addressed (a wake to the person is posted: the
    /// room line is its delivery; the person has no pane and is never a stopped agent).
    pub(in crate::server) fn receivable_word(&self) -> Option<&'static str> {
        use crate::projects::wakes::{SKIP_NO_ONE, SKIP_WHO_UNREAD};
        match &self.reach {
            Some(Reach::Unreached { checked: false, .. }) => Some(SKIP_WHO_UNREAD),
            _ if self.recipients.iter().any(|r| r == crate::address::HUMAN) => None,
            Some(Reach::Found(_)) if self.bound.iter().any(Result::is_ok) => None,
            _ => Some(SKIP_NO_ONE),
        }
    }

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

    /// After the road's transaction committed, typing now: each bound recipient's rows through the one decision, a
    /// refused bind said, the recipients not reached reported. The windows found, and the names not reached with why.
    /// A fired wake and a final reply's return (board #263: nobody waits for their answer).
    pub(in crate::server) fn deliver(self, room: &str) -> (Vec<String>, Vec<(String, &'static str)>) {
        let (reached, offline, mut typing) = self.report(room);
        typing.run();
        (reached, offline)
    }

    /// `deliver` for a road whose caller waits for its answer (board #263: hub_post and tmm send, board note
    /// --notify, the dispatching save's brief, an ask's answer): the same report now, and the typing handed to the
    /// request's list (`answering`), which runs after the answer has left. Outside a request it types now.
    pub(in crate::server) fn deliver_after_answer(self, room: &str) -> (Vec<String>, Vec<(String, &'static str)>) {
        let (reached, offline, typing) = self.report(room);
        owe(typing);
        (reached, offline)
    }

    /// The half of the delivery that types nothing (board #263): a refused bind said, the recipients not reached
    /// reported in the room, and what is left to type, in the order it is typed: each bound recipient's rows, then
    /// the poster's offline notice. `STOP_AFTER_RECORD` is read here (nothing after the transaction runs, the report
    /// included); `delivery::STOP_AT_FLIP` in the typing (`Typing::run`).
    fn report(self, room: &str) -> (Vec<String>, Vec<(String, &'static str)>, Typing) {
        let session = self.session;
        let mut typing = Typing::default();
        #[cfg(test)]
        if STOP_AFTER_RECORD.with(|s| s.replace(false)) {
            return (Vec::new(), Vec::new(), typing);
        }
        match &self.reach {
            None => (Vec::new(), Vec::new(), typing),
            Some(Reach::Unreached { .. }) if self.quiet => (Vec::new(), Vec::new(), typing),
            Some(Reach::Unreached { ws, checked }) => {
                let offline = offline_report(session, room, self.from, &self.recipients, &[], ws.as_deref(), *checked, &mut typing);
                (Vec::new(), offline, typing)
            }
            Some(Reach::Found(r)) => {
                let mut refused: Vec<(String, &'static str)> = Vec::new();
                let mut lines = self.refused_lines.take().into_iter();
                for (t, bound) in r.targets.iter().zip(&self.bound) {
                    match bound {
                        Ok(_) => typing.steps.push(Step::Rows { session: session.to_string(), window: t.window.clone(), target: t.target.clone() }),
                        // A found agent whose bind refused the line (#116): no row, said as before.
                        Err(why) => {
                            crate::projects::telemetry::record_undelivered(session, &t.window, &lines.next().unwrap_or_default(), why.reason());
                            refused.push((t.window.clone(), why.word()));
                        }
                    }
                }
                let reached: Vec<String> = r.targets.iter().map(|t| t.window.clone()).collect();
                let mut offline = if self.quiet { Vec::new() } else { offline_report(session, room, self.from, &self.recipients, &reached, r.ws.as_deref(), true, &mut typing) };
                offline.extend(refused);
                (reached, offline, typing)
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
    if w.argv_json.is_some() {
        return super::wakes::fire_task(&w);
    }
    if w.every_secs.is_some() {
        return fire_repeating(&w);
    }
    let held = prepare_held(&w.session, &w.sender, crate::projects::wakes::fired_recipients(&w), true, None, false);
    let (_, crate::projects::Resolved { room, .. }, msg) = match crate::projects::wakes::fire_stored(id, &w.session, &held.recipients, |s, msg| held.lines(s, msg)) {
        Ok(Some(fired)) => fired,
        Ok(None) => return,
        Err(e) => return eprintln!("[wake] {id} not fired, kept due: {e}"),
    };
    crate::projects::rooms::push_stored(std::slice::from_ref(&msg));
    let _ = held.deliver(&room);
}

/// ONE occurrence of a repeating wake (board #297), on the one wake path. Its reads are made in the ONE order of
/// ruling 297-2 and the first that stops it is its word: whether its project is up (`tmux::session_up`; nothing is
/// created and no session is brought up), then who can receive it (the SAME resolution its delivery is built from,
/// `Held::receivable_word`), then, inside the store's transaction, whether the previous posted line is still held.
/// Tmux is not in the transaction: a line posted to a project that stopped in between is held or refused by the one
/// delivery path, as a one-shot's is. A committed post is delivered as a one-shot's; a committed first skip owes its
/// setter the notice when the setter is not a recipient (`owe_notice`, the notice road).
fn fire_repeating(w: &crate::projects::store::Wake) {
    use crate::projects::wakes;
    let up = match crate::tmux::session_up(&w.session) {
        Err(_) => Some(wakes::SKIP_UP_UNREAD),
        Ok(false) => Some(wakes::SKIP_NOT_UP),
        Ok(true) => None,
    };
    let recipients = wakes::fired_recipients(w);
    let held = up.is_none().then(|| prepare_held(&w.session, &w.sender, recipients.clone(), true, None, false));
    let before = up.or_else(|| held.as_ref().and_then(Held::receivable_word));
    let fired = wakes::occur_stored(w.id, w.due_at, &w.session, &recipients, before, |s, msg| held.as_ref().map(|h| h.lines(s, msg)).unwrap_or_default());
    let (o, room) = match fired {
        Ok(Some(fired)) => fired,
        Ok(None) => return,
        Err(e) => return eprintln!("[wake] {} not fired, kept due: {e}", w.id),
    };
    if let Some(msg) = &o.msg {
        crate::projects::rooms::push_stored(std::slice::from_ref(msg));
    }
    if o.word == crate::projects::store::wakes::POSTED_WORD {
        if let Some(h) = held {
            let _ = h.deliver(&room);
        }
    } else if o.extra {
        let _ = owe_notice(&w.session, &w.sender, &crate::projects::delivery::wake_skipped_notice(&wakes::named(&o.wake), &o.word, w.id, &stamp_now()));
    }
}

/// A plain `/command` into `window` (board #263, ruling 263-1 (5)(a)): first the window's releasable held rows, by
/// the decision the next delivery runs (`delivery::deliver_recorded`), then the command through the one send door.
/// So a message whose answer left before its typing is still typed before a command sent after that answer, as
/// when the answer waited for it; a row the decision keeps (a busy queue-mode CLI) stays held behind the command.
pub(super) fn command_after_rows(session: &str, window: &str, target: &str, text: &str) -> Result<(), String> {
    crate::projects::delivery::deliver_recorded(session, window, target);
    // A typed `/command` may compact, clear or change the model (board #258): the window's context figure is forgotten.
    crate::projects::vitals::forget_context(session, window);
    crate::projects::delivery::send_into(session, window, target, text)
}

/// The room's history before `seq`, routed for the team context, read through the store the post's transaction
/// holds (the same page and archive `deliver_routed_with` reads through the room).
fn history_in(s: &crate::projects::store::Store, room: &str, seq: i64, managed: &[String]) -> (Vec<RoutedChat>, bool) {
    let (msgs, more, _) = s.hub_page(room, Some(seq), TEAM_CONTEXT_HISTORY_LIMIT).unwrap_or((Vec::new(), false, 0));
    let hidden: std::collections::HashSet<String> = s.archived_ids(room).unwrap_or_default().into_iter().collect();
    let messages: Vec<serde_json::Value> = msgs.iter().map(crate::projects::rooms::message_json).collect();
    (route_chat_history_hiding(&messages, managed, &hidden), more)
}

/// Board #263: the typing a request still owes when its answer leaves. A post's answer is complete when its
/// transaction commits (its rows are durable and held, its `offline` decided), so the roads a caller waits on hand
/// their typing here instead of running it inside the request: the answer carries it (`rpc::Response::typing`, never
/// on the wire) and the connection's one tail runs it after the answer is queued (`server::answer`). Each step is
/// the one decision a turn's end runs (`delivery::deliver_recorded`), or the poster's offline notice. Running it
/// twice is harmless: `run` takes its steps, and a window whose held rows are gone types nothing.
#[derive(Default)]
pub(in crate::server) struct Typing {
    steps: Vec<Step>,
    /// A row that means its rows to stay held said so (`leave_held`), so the test guard lets it go.
    #[cfg(test)]
    left: bool,
}

enum Step {
    /// A recipient's held rows, typed in row order under its window lock, or kept held.
    Rows { session: String, window: String, target: String },
    /// A notice the product types into an agent's pane: the poster's offline notice (`routed::offline_report`), the
    /// board's own notices, the sweep's to a sender (board #276). Bound to what the lookup found at the answer, the
    /// physical window and its home (ruling 276-2: a notice is owed to the pane found, never to a name).
    Notice { session: String, window: String, home: Option<String>, line: String },
    /// The live page's flush of every held window (`delivery::flush_idle`, board #276): the net for a row whose
    /// typing never ran.
    Flush { session: String },
}

impl Step {
    fn session(&self) -> &str {
        match self {
            Step::Rows { session, .. } | Step::Notice { session, .. } | Step::Flush { session } => session,
        }
    }
    fn window(&self) -> &str {
        match self {
            Step::Rows { window, .. } => window,
            Step::Notice { window, .. } => window,
            Step::Flush { .. } => "(the held windows)",
        }
    }
}

// A test's panic in the typing at its Nth step (0: none), for the log row of `after_answer`.
#[cfg(test)]
thread_local! { pub(crate) static PANIC_AT_STEP: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }

impl Typing {
    fn of(steps: Vec<Step>) -> Typing {
        Typing {
            steps,
            #[cfg(test)]
            left: false,
        }
    }

    pub(in crate::server) fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// A notice for `to`, typed after the rows (board #263): owed only when `to` has a live managed pane now, bound
    /// to that window and its home (ruling 276-2); true when it is owed.
    pub(super) fn notice(&mut self, session: &str, to: &str, line: String) -> bool {
        let Some((window, _)) = crate::projects::chat_line_target(session, to) else { return false };
        let Ok(home) = crate::projects::delivery::bind_lifetime(session, &window, None) else { return false };
        self.steps.push(Step::Notice { session: session.to_string(), window, home, line });
        true
    }

    /// Type every step now, in order. A test row that reads the panes after a post calls this, the function the
    /// connection's tail runs.
    pub(in crate::server) fn run(&mut self) {
        let steps = std::mem::take(&mut self.steps);
        type_steps(&steps, &std::cell::Cell::new(0));
    }

    /// The tail's run (`server::answer`), after the answer is queued: the line to log, if any. Its end when it took
    /// `SLOW_TYPING` or more (the method, the milliseconds, the windows: #266's slow line no longer holds the
    /// typing), or a panic by name with the session and the windows it did not reach.
    pub(in crate::server) fn after_answer(mut self, method: &str) -> Option<String> {
        let steps = std::mem::take(&mut self.steps);
        let (started, done) = (std::time::Instant::now(), std::cell::Cell::new(0));
        let typed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| type_steps(&steps, &done)));
        let windows = |from: usize| steps[from..].iter().map(Step::window).collect::<Vec<_>>().join(" ");
        match typed {
            Err(panic) => {
                let why = panic.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| panic.downcast_ref::<String>().cloned()).unwrap_or_default();
                let session = steps.first().map(Step::session).unwrap_or_default();
                Some(format!("✗ typing after the answer panicked: {method} in {session}: {why}; not reached: {}", windows(done.get())))
            }
            Ok(()) => slow_typing(method, started.elapsed(), steps.len(), &windows(0)),
        }
    }

    /// A row that means the request's rows to stay held (a stop's row, or one that reads the held rows): says so,
    /// and the test guard lets the list go unrun.
    #[cfg(test)]
    pub(in crate::server) fn leave_held(mut self) {
        self.left = true;
    }
}

/// A typing step that took this long says its end (ruling 263-1 (3)): #266's figure, kept here because the typing
/// left that line's time for good while #266's line is temporary.
pub(in crate::server) const SLOW_TYPING: std::time::Duration = std::time::Duration::from_secs(1);

/// The line for a typing step that took `took`, or None under `SLOW_TYPING`.
pub(in crate::server) fn slow_typing(method: &str, took: std::time::Duration, steps: usize, windows: &str) -> Option<String> {
    (took >= SLOW_TYPING).then(|| format!("⏱ slow typing after the answer: {method} {} ms, {steps} steps: {windows}", took.as_millis()))
}

/// The one loop over a list's steps; `done` counts the steps finished, for the panic's line.
fn type_steps(steps: &[Step], done: &std::cell::Cell<usize>) {
    for step in steps {
        // A test's gateway stop mid fan-out: nothing after it runs.
        #[cfg(test)]
        if crate::projects::delivery::STOP_AT_FLIP.with(|s| s.get()) == crate::projects::delivery::STOPPED {
            return;
        }
        #[cfg(test)]
        if PANIC_AT_STEP.with(|p| p.replace(p.get().saturating_sub(1))) == 1 {
            panic!("a test's panic in the typing");
        }
        match step {
            Step::Rows { session, window, target } => crate::projects::delivery::deliver_recorded(session, window, target),
            Step::Notice { session, window, home, line } => {
                crate::projects::deliver_chat_line_bound(session, window, home.as_deref(), line);
            }
            Step::Flush { session } => crate::projects::delivery::flush_idle(session),
        }
        done.set(done.get() + 1);
    }
}

/// The test guard (ruling 263-1 (7)): a list dropped with steps unrun fails by name, unless its row said
/// `leave_held`; never while the thread is already panicking, so a failing row is not aborted.
#[cfg(test)]
impl Drop for Typing {
    fn drop(&mut self) {
        if !self.steps.is_empty() && !self.left && !std::thread::panicking() {
            let windows: Vec<&str> = self.steps.iter().map(Step::window).collect();
            panic!("board #263: a request's typing was dropped unrun ({windows:?}): call run() to type it, or leave_held() when the row means its rows to stay held");
        }
    }
}

// The list of the request this thread is answering (`answering`), None outside one.
thread_local! { static OWED: std::cell::RefCell<Option<Vec<Step>>> = const { std::cell::RefCell::new(None) }; }

/// Run `f`, a request's dispatch, collecting the typing its roads owe (`Held::deliver_after_answer`): its outcome,
/// and that list. The one production caller is `handle_hub_request`. The thread's previous list is put back however
/// `f` ends, so a panic leaves no open list behind on a pool thread.
pub(in crate::server) fn answering<T>(f: impl FnOnce() -> T) -> (T, Typing) {
    struct Restore(Option<Vec<Step>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let before = self.0.take();
            OWED.with(|o| *o.borrow_mut() = before);
        }
    }
    let restore = Restore(OWED.with(|o| o.replace(Some(Vec::new()))));
    let out = f();
    let steps = OWED.with(|o| o.borrow_mut().take()).unwrap_or_default();
    drop(restore);
    (out, Typing::of(steps))
}

/// Hand `typing` to the request this thread is answering; outside one (a row calling a road's function itself), type
/// it now.
fn owe(mut typing: Typing) {
    let steps = std::mem::take(&mut typing.steps);
    let left = OWED.with(|o| match o.borrow_mut().as_mut() {
        Some(list) => {
            list.extend(steps);
            None
        }
        None => Some(steps),
    });
    if let Some(steps) = left {
        Typing::of(steps).run();
    }
}

/// Board #276 (ruling 276-1): no answer waits for a delivery. A notice the product decides to type into `to`'s pane
/// is owed to the request's list, typed after the answer (outside a request, at once), bound to the pane found now
/// (`Typing::notice`); true when it is owed, which `--notify`'s `attempted` reports. A notice is not a row: a stop or a
/// panic between the answer and its step loses it unreported (named limit (a)).
pub(super) fn owe_notice(session: &str, to: &str, line: &str) -> bool {
    let mut typing = Typing::default();
    let owed = typing.notice(session, to, line.to_string());
    owe(typing);
    owed
}

/// The live page's read (board #276): the sweep runs in the read (its room lines and warns are on the page), and its
/// notices to the senders are owed; the flush of the held windows is owed when the session holds any at the read
/// (ruling 276-1 (2)): a read with nothing held owes nothing.
pub(super) fn owe_live_read(session: &str) {
    let mut typing = Typing::default();
    for (to, line) in crate::projects::delivery::sweep_unconfirmed(session).1 {
        let _ = typing.notice(session, &to, line);
    }
    if !crate::projects::telemetry::held_windows(session).is_empty() {
        typing.steps.push(Step::Flush { session: session.to_string() });
    }
    owe(typing);
}

/// Board #288: an idle held command whose write began and failed, through the real hub_command, on a private tmux.
#[cfg(test)]
#[path = "command_unconfirmed_tests.rs"]
mod command_unconfirmed_tests;
