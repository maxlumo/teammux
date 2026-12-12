//! Board #261: a posted message and its deliveries are recorded together, so a gateway that stops in between loses
//! nothing (agent-status.md § A post's deliveries are written with it). Each row goes through the real `hub_post` on a
//! private tmux server it creates (`PrivateTmux`, destroyed by its own socket), with fake queue-mode codex agents
//! (`exec -a codex python3`: the ready placeholder after 1 s, `SUBMIT:<line>` per Enter). A gateway stop is the test's
//! own seam at each boundary (`posted::STOP_AFTER_RECORD`: right after the post's transaction; `delivery::STOP_AT_FLIP`:
//! after the Nth flip to typed, before its keys, and nothing after it). The restart is the start's own recovery,
//! `telemetry::recover_on_start` then `delivery::flush_on_start`. The fake sends no hooks, so a row a test wants
//! confirmed is settled by its echo through `telemetry::record_prompt`, as a real CLI's prompt hook does.

use super::super::test_util::req;
use super::*;
use crate::projects::{delivery, telemetry};
use crate::tmux::test_support::{GlobalSocket, PrivateTmux};

const FAKE: &str = "\
import os, sys, time, tty
tty.setraw(0)
time.sleep(1.0)  # // grace: nothing may be typed before the ready marker, as #38's fake
sys.stdout.write('\\u203a Ask Codex to do anything\\r\\n'); sys.stdout.flush()
buf = b''
while True:
    c = os.read(0, 1)
    if c == b'\\r':
        sys.stdout.write('SUBMIT:' + buf.decode('utf-8', 'replace') + '\\r\\n'); sys.stdout.flush()
        buf = b''
    else:
        buf += c
";

/// Board #278: `FAKE` as the real CLIs read a paste. It turns bracketed paste on (`ESC[?2004h`) before its ready
/// marker, so tmux's `paste-buffer -p` wraps a paste in `ESC[200~` … `ESC[201~`; an Enter inside a paste is text (shown
/// as a line break), an Enter outside one submits.
const PASTE_FAKE: &str = "\
import os, sys, time, tty
tty.setraw(0)
sys.stdout.write('\\x1b[?2004h'); sys.stdout.flush()
time.sleep(1.0)  # // grace: nothing may be typed before the ready marker, as #38's fake
sys.stdout.write('\\u203a Ask Codex to do anything\\r\\n'); sys.stdout.flush()
buf = b''
pasting = False
while True:
    buf += os.read(0, 1)
    if buf.endswith(b'\\x1b[200~'):
        pasting, buf = True, buf[:-6]
    elif buf.endswith(b'\\x1b[201~'):
        pasting, buf = False, buf[:-6]
    elif buf.endswith(b'\\r') and not pasting:
        text = buf[:-1].decode('utf-8', 'replace').replace('\\r', '\\r\\n')
        sys.stdout.write('SUBMIT:' + text + '\\r\\n'); sys.stdout.flush()
        buf = b''
";

pub(super) struct Rig {
    pub(super) session: String,
    pub(super) room: String,
    pub(super) ws: std::path::PathBuf,
}

impl Drop for Rig {
    fn drop(&mut self) {
        delivery::STOP_AT_FLIP.with(|s| s.set(0));
        posted::STOP_AFTER_RECORD.with(|s| s.set(false));
        let _ = std::fs::remove_dir_all(&self.ws);
    }
}

impl Rig {
    /// `agents` fake codex agents in an adopted project, each `(name, team)`, all at their prompt.
    pub(super) fn start(server: &PrivateTmux, tag: &str, agents: &[(&str, Option<&str>)]) -> Rig {
        Rig::start_as(server, tag, agents, "codex", "queue")
    }

    /// `start` with the fake run as `backend` in `mode` ("" for a backend with no input mode).
    pub(super) fn start_as(server: &PrivateTmux, tag: &str, agents: &[(&str, Option<&str>)], backend: &str, mode: &str) -> Rig {
        Rig::start_fake(server, tag, agents, backend, mode, FAKE)
    }

    /// `start` with `PASTE_FAKE`: agents that read a bracketed paste as one prompt (board #278).
    pub(super) fn start_pasting(server: &PrivateTmux, tag: &str, agents: &[(&str, Option<&str>)]) -> Rig {
        Rig::start_fake(server, tag, agents, "codex", "queue", PASTE_FAKE)
    }

    fn start_fake(server: &PrivateTmux, tag: &str, agents: &[(&str, Option<&str>)], backend: &str, mode: &str, fake: &str) -> Rig {
        crate::projects::tests::use_test_store();
        let session = format!("tmm-261-{tag}-{}", &uuid::Uuid::new_v4().to_string()[..8]);
        let ws = crate::config::test_scratch(&format!("tmm-261-{tag}"));
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::write(ws.join("cli.py"), fake).unwrap();
        let cmd = format!("exec -a {backend} python3 {}", ws.join("cli.py").display());
        let dir = ws.to_string_lossy().to_string();
        for (i, (name, team)) in agents.iter().enumerate() {
            let home = ws.join(".tmm/agents").join(name);
            std::fs::create_dir_all(&home).unwrap();
            crate::projects::spawn::LaunchRecipe { backend, env: &[], cmd: &cmd, spawned_by: "", team: *team, agent_def: "", member: "", from_member: "", input_mode: mode }.write(&home).unwrap();
            let run = format!("bash -c '{cmd}'");
            if i == 0 {
                server.run(&["new-session", "-d", "-x", "200", "-y", "50", "-s", &session, "-n", name, "-c", &dir, &run]).expect("the private server");
            } else {
                server.run(&["new-window", "-d", "-t", &format!("={session}:"), "-n", name, "-c", &dir, &run]).unwrap();
            }
        }
        crate::projects::adopt(&session, Some(&format!("t261-{tag}"))).expect("adopt");
        let room = project_room(&session).unwrap();
        let rig = Rig { session, room, ws };
        for (name, _) in agents {
            crate::test_wait::until_saying(&format!("{name} ready"), std::time::Duration::from_secs(20), || rig.screen(name).contains("Ask Codex"), || rig.screen(name));
        }
        rig
    }

    /// Board #276: `agent`'s pane and home replaced by a new agent of the same name (a new home, so a new lifetime),
    /// its window taking the old one's place; waits for the new one's ready line.
    pub(super) fn replace(&self, server: &PrivateTmux, agent: &str) {
        let home = self.ws.join(".tmm/agents").join(agent);
        let index = server.run(&["display-message", "-p", "-t", &self.target(agent), "#{window_index}"]).expect("its index").trim().to_string();
        server.run(&["kill-window", "-t", &self.target(agent)]).expect("the old window goes");
        std::fs::remove_dir_all(&home).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        let cmd = format!("exec -a codex python3 {}", self.ws.join("cli.py").display());
        crate::projects::spawn::LaunchRecipe { backend: "codex", env: &[], cmd: &cmd, spawned_by: "", team: None, agent_def: "", member: "", from_member: "", input_mode: "queue" }.write(&home).unwrap();
        let dir = self.ws.to_string_lossy().to_string();
        server.run(&["new-window", "-d", "-t", &format!("={}:{index}", self.session), "-n", agent, "-c", &dir, &format!("bash -c '{cmd}'")]).expect("the new window");
        crate::test_wait::until_saying(&format!("{agent} ready again"), std::time::Duration::from_secs(20), || self.screen(agent).contains("Ask Codex"), || self.screen(agent));
    }

    pub(super) fn target(&self, agent: &str) -> String {
        format!("{}:{agent}", self.session)
    }

    pub(super) fn screen(&self, agent: &str) -> String {
        crate::tmux::capture_pane_plain(&self.target(agent), Some(200)).unwrap_or_default()
    }

    /// How many times `agent` submitted a line holding `marker`, once every write before this call has been read.
    pub(super) fn submits(&self, agent: &str, marker: &str) -> usize {
        crate::test_wait::fenced_submitted(&self.target(agent));
        self.screen(agent).lines().filter(|l| l.starts_with("SUBMIT:") && l.contains(marker)).count()
    }

    pub(super) fn post(&self, p: serde_json::Value) -> serde_json::Value {
        let r = self.post_unrun(p).typed();
        r.result.unwrap()
    }

    /// `post`, its typing not run (board #263): the answer as it leaves, before the typing its tail runs.
    pub(super) fn post_unrun(&self, p: serde_json::Value) -> crate::server::rpc::Response {
        let mut p = p;
        p["session"] = self.session.clone().into();
        let r = handle_hub_request(&req("hub_post", p), None);
        assert!(r.error.is_none(), "{:?}", r.error.as_ref().map(|e| &e.message));
        r
    }

    pub(super) fn held(&self, agent: &str) -> Vec<crate::projects::store::DeliveryRow> {
        telemetry::held_rows(&self.session, agent)
    }

    pub(super) fn pending(&self, agent: &str) -> Vec<crate::projects::store::DeliveryRow> {
        crate::projects::restore_hold::with_store_for_test(|s| s.pending_deliveries(&self.session, Some(agent))).unwrap()
    }

    pub(super) fn bodies(&self) -> Vec<String> {
        crate::projects::rooms::history_page(&self.room, None, 200)["messages"].as_array().unwrap().iter().map(|m| m["body"].as_str().unwrap_or("").to_string()).collect()
    }

    /// The room's `[tmm] unconfirmed <agent>` and `[tmm] not delivered to <agent>` lines.
    pub(super) fn reports(&self, agent: &str) -> usize {
        self.bodies().iter().filter(|b| b.starts_with(&format!("[tmm] unconfirmed {agent} ")) || b.starts_with(&format!("[tmm] not delivered to {agent} "))).count()
    }

    /// What an agent's prompt hook does with the lines it submitted: each pending row is settled by its echo, and the
    /// turn the echo opened ends.
    pub(super) fn echo(&self, agent: &str) {
        for row in self.pending(agent) {
            assert!(telemetry::record_prompt(&self.session, agent, &row.line), "the echo settles {}", row.id);
            telemetry::record_notification(&self.session, agent, "completed");
        }
    }

    /// The gateway's start: the turn recovery, then the start's flush of every held line.
    pub(super) fn restart(&self) {
        delivery::STOP_AT_FLIP.with(|s| s.set(0));
        telemetry::recover_on_start();
        delivery::flush_on_start();
    }

    /// The capture tick's sweep, past the ack window.
    pub(super) fn sweep(&self) {
        telemetry::backdate_deliveries_for_test(&self.session, 50);
        delivery::report_unconfirmed(&self.session);
    }
}

/// Acceptance 1 and 2 at the first boundary: the message and its held rows were committed, nothing after ran. After
/// the restart each recipient's line is typed once, and nothing types it again. On main this left a message nobody
/// received and nothing reported (design note 1, and on a real process note 7). No tmux command runs while the post
/// holds the store (condition (5)).
#[test]
fn a_stop_after_the_posts_transaction_types_each_line_once_after_the_restart() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "p261-record");
    let rig = Rig::start(&server, "record", &[("a1", None), ("a2", None), ("a3", None)]);
    posted::STOP_AFTER_RECORD.with(|s| s.set(true));
    let in_store = crate::tmux::CALLS_IN_STORE.load(std::sync::atomic::Ordering::SeqCst);
    rig.post(serde_json::json!({ "from": "human", "body": "@all REC-261" }));
    assert_eq!(crate::tmux::CALLS_IN_STORE.load(std::sync::atomic::Ordering::SeqCst), in_store, "no tmux command while the post held the store");
    assert!(rig.bodies().iter().any(|b| b == "@all REC-261"), "the message is in the room");
    for a in ["a1", "a2", "a3"] {
        assert_eq!(rig.held(a).len(), 1, "{a}: its line is a held row from the same transaction");
        assert_eq!(rig.submits(a, "REC-261"), 0, "{a}: nothing typed before the stop");
    }
    rig.restart();
    rig.restart();
    for a in ["a1", "a2", "a3"] {
        assert_eq!(rig.submits(a, "REC-261"), 1, "{a}: typed once after the restart, and not again by a second one");
        assert!(rig.held(a).is_empty(), "{a}");
        rig.echo(a);
    }
    rig.sweep();
    assert!(["a1", "a2", "a3"].iter().all(|a| rig.reports(a) == 0), "nothing to report: {:?}", rig.bodies());
}

/// Acceptance 2 at every boundary of one fan-out (condition (1)): `@all` to three idle agents, the gateway stopped at
/// the second recipient's flip, after its row is typed and before its keys. a1 was typed (the boundary after the
/// keys), a2 is a typed row with nothing in its pane, a3's row is still held. After the restart: a1 and a3 typed
/// once, a2 never typed and reported ONCE by the sweep; nothing twice, nobody silent.
#[test]
fn a_stop_mid_fan_out_leaves_each_recipient_typed_once_or_reported_once() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "p261-fanout");
    let rig = Rig::start(&server, "fanout", &[("a1", None), ("a2", None), ("a3", None)]);
    delivery::STOP_AT_FLIP.with(|s| s.set(2));
    rig.post(serde_json::json!({ "from": "human", "body": "@all FAN-261" }));
    let at_stop: Vec<(usize, usize, usize)> = ["a1", "a2", "a3"].iter().map(|a| (rig.submits(a, "FAN-261"), rig.pending(a).len(), rig.held(a).len())).collect();
    assert_eq!(at_stop, vec![(1, 1, 0), (0, 1, 0), (0, 0, 1)], "(typed, typed rows, held rows) per agent at the stop");
    rig.restart();
    rig.restart();
    let typed: Vec<usize> = ["a1", "a2", "a3"].iter().map(|a| rig.submits(a, "FAN-261")).collect();
    assert_eq!(typed, vec![1, 0, 1], "a3 typed once by the restart, a2 never");
    rig.echo("a1");
    rig.echo("a3");
    rig.sweep();
    rig.sweep();
    let reported: Vec<usize> = ["a1", "a2", "a3"].iter().map(|a| rig.reports(a)).collect();
    assert_eq!(reported, vec![0, 1, 0], "a2 is said once, the others need nothing: {:?}", rig.bodies());
    assert_eq!(rig.submits("a2", "FAN-261"), 0, "and still never typed");
}

/// Conditions (3), (4) and 261-2 (E), (F): rows are typed in room order whichever thread takes the window first, and a
/// row another trigger typed is a no-op for the posting thread. A's post stops after its transaction (its row held);
/// B's post then types A and B as ONE combined prompt, A first. C's row is typed by a turn-end flush; the posting
/// thread's own delivery then types nothing. A road (2) line (board note --notify's `post_and_deliver_routed`)
/// for a window holding a road (1) row is held behind it and typed after it.
#[test]
fn rows_are_typed_once_in_room_order_whoever_flushes_them() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "p261-order");
    let rig = Rig::start(&server, "order", &[("a1", None)]);
    posted::STOP_AFTER_RECORD.with(|s| s.set(true));
    rig.post(serde_json::json!({ "from": "human", "body": "@a1 ORDER-A" }));
    rig.post(serde_json::json!({ "from": "lead", "body": "@a1 ORDER-B" }));
    let screen = rig.screen("a1");
    let order: Vec<&str> = screen.lines().filter(|l| l.starts_with("SUBMIT:")).filter_map(|l| ["ORDER-A", "ORDER-B"].into_iter().find(|m| l.contains(m))).collect();
    assert_eq!(order, vec!["ORDER-A", "ORDER-B"], "room order: {screen}");
    assert_eq!((rig.submits("a1", "ORDER-A"), rig.submits("a1", "ORDER-B")), (1, 1));
    let rows = rig.pending("a1");
    assert_eq!(rows.len(), 2, "two promises, one prompt");
    rig.echo("a1");

    posted::STOP_AFTER_RECORD.with(|s| s.set(true));
    rig.post(serde_json::json!({ "from": "human", "body": "@a1 RACE-C" }));
    delivery::flush(&rig.session, "a1");
    delivery::deliver_recorded(&rig.session, "a1", &rig.target("a1"));
    assert_eq!(rig.submits("a1", "RACE-C"), 1, "typed once: the posting thread found nothing left to type");
    rig.echo("a1");

    posted::STOP_AFTER_RECORD.with(|s| s.set(true));
    rig.post(serde_json::json!({ "from": "human", "body": "@a1 MIXED-D" }));
    post_and_deliver_routed(&rig.session, &rig.room, "lead", "@a1 MIXED-E", false, None).unwrap();
    let screen = rig.screen("a1");
    let order: Vec<&str> = screen.lines().filter(|l| l.starts_with("SUBMIT:")).filter_map(|l| ["MIXED-D", "MIXED-E"].into_iter().find(|m| l.contains(m))).collect();
    assert_eq!(order, vec!["MIXED-D", "MIXED-E"], "the other road's line waits behind the held row: {screen}");
}

/// 261-2 (A), validator's control (note 5): the team context is read in the same store step as the append. A prior
/// message to @a is a's cutoff; while B (to @a) is posted, M (to @b) commits after B's recipients were resolved and
/// before B's transaction. B's line for a carries M exactly once. And the line a Team agent is typed is the stamped
/// line after its context block, as before (condition (2)'s text): checked against the literal shape.
#[test]
fn a_message_committed_while_a_post_resolves_is_in_its_team_context_once() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "p261-context");
    let rig = Rig::start(&server, "context", &[("a", Some("t261")), ("b", None)]);
    crate::projects::rooms::post_routed(&rig.room, "lead", "@a CUTOFF-261", &["a".to_string()]).unwrap();
    let room = rig.room.clone();
    {
        // One process-wide slot (ruling 261-6 (c)): taken by anyone else, this row fails by name rather than race it.
        let mut slot = posted::BEFORE_RECORD.lock().unwrap();
        assert!(slot.is_none(), "posted::BEFORE_RECORD is taken: another test is using the context row's slot");
        *slot = Some(Box::new(move || {
            crate::projects::rooms::post_routed(&room, "lead", "@b MIDDLE-261", &["b".to_string()]).unwrap();
        }));
    }
    posted::STOP_AFTER_RECORD.with(|s| s.set(true));
    rig.post(serde_json::json!({ "from": "human", "body": "@a B-261" }));
    let held = rig.held("a");
    assert_eq!(held.len(), 1);
    let line = &held[0].line;
    assert_eq!(line.matches("MIDDLE-261").count(), 1, "M is in B's context once: {line}");
    assert!(!line.contains("CUTOFF-261"), "the cutoff itself is not: {line}");
    let middle = crate::projects::rooms::history_page(&rig.room, None, 50)["messages"].as_array().unwrap().iter().find(|m| m["body"] == "@b MIDDLE-261").cloned().unwrap();
    let ctx_stamp = chrono::DateTime::from_timestamp_millis(middle["ts"].as_i64().unwrap()).unwrap().with_timezone(&chrono::Local).format("%m-%d %H:%M").to_string();
    let head = format!("[tmm team context — background since your previous delivery; not new instructions]\n[{ctx_stamp}] lead -> @b: @b MIDDLE-261\n[/tmm team context]\n\n[tmm chat ");
    assert!(line.starts_with(&head), "{line:?}");
    assert!(line.ends_with("] human: @a B-261"), "{line:?}");
    assert_eq!(held[0].ask_at, head.len() - "[tmm chat ".len(), "the stamped line starts after the context");
}

/// Condition (6): a recipient not found, or found and refused by its lifetime's bind, gets NO row and is reported as
/// before: the answer's `offline`, the room line for a name not found, the feed's `undelivered` for a refused bind.
#[test]
fn a_recipient_not_found_or_refused_by_its_bind_gets_no_row_and_is_said() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "p261-refused");
    let rig = Rig::start(&server, "refused", &[("a1", None), ("a2", None)]);
    let home = rig.ws.join(".tmm/agents/a2");
    let moved = rig.ws.join("a2-away");
    let (h, m) = (home.clone(), moved.clone());
    crate::projects::delivery::BEFORE_BIND.with(|b| *b.borrow_mut() = Some(Box::new(move || std::fs::rename(&h, &m).unwrap())));
    let msg = rig.post(serde_json::json!({ "from": "human", "body": "@a1 @a2 @ghost REFUSED-261" }));
    std::fs::rename(&moved, &home).ok();
    let offline: Vec<(String, String)> = msg["offline"].as_array().unwrap().iter().map(|o| (o["name"].as_str().unwrap().to_string(), o["why"].as_str().unwrap().to_string())).collect();
    assert!(offline.contains(&("ghost".to_string(), "unknown".to_string())), "{offline:?}");
    assert!(offline.iter().any(|(n, _)| n == "a2"), "the refused bind is answered by its own word: {offline:?}");
    assert!(rig.bodies().iter().any(|b| b.starts_with("[tmm] offline ghost")), "{:?}", rig.bodies());
    assert_eq!(rig.submits("a1", "REFUSED-261"), 1, "a1 typed");
    assert!(rig.held("a2").is_empty() && rig.pending("a2").is_empty(), "no row for a2");
    let warns: Vec<String> = telemetry::recent_events(&rig.session, 0).into_iter().filter(|e| e.kind == "warn" && e.window == "a2").map(|e| e.text).collect();
    assert!(warns.iter().any(|w| w.starts_with("undelivered (") && w.contains("REFUSED-261")), "{warns:?}");
}

/// Condition (8), #257's end-to-end row: a post the client named, the gateway stopped after its transaction,
/// restarted, and the client sends the same request again (its answer was lost): one message, one typed line, the
/// repeat answers the first row and types nothing.
#[test]
fn a_named_post_stopped_after_its_record_is_completed_by_the_queue_and_its_repeat_types_nothing() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "p261-repeat");
    let rig = Rig::start(&server, "repeat", &[("a1", None)]);
    let request = serde_json::json!({ "from": "human", "body": "@a1 NAMED-261", "id": "cid-261-stop" });
    posted::STOP_AFTER_RECORD.with(|s| s.set(true));
    let first = rig.post(request.clone());
    rig.restart();
    assert_eq!(rig.submits("a1", "NAMED-261"), 1, "the queue completed it");
    let again = rig.post(request);
    assert_eq!(again["duplicate"], true, "{again}");
    assert_eq!(again["id"], first["id"]);
    assert_eq!(rig.submits("a1", "NAMED-261"), 1, "the repeat typed nothing");
    assert_eq!(rig.bodies().iter().filter(|b| *b == "@a1 NAMED-261").count(), 1, "one message");
}

/// Rulings 261-4 and 261-5 (1): a write that began and failed is never typed again. The pane's process is replaced
/// between the text and its Enter (the native guard refuses the Enter): the row stays typed, no trigger types it
/// again, and the sweep reports it once. The control: refused by the mode check, before any key, the line is held and
/// typed once when the mode clears (the copy-mode row in hub_rpc's tests, through the same path).
#[test]
fn a_write_that_failed_after_its_text_is_reported_once_and_never_typed_again() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "p261-invoked");
    let rig = Rig::start(&server, "invoked", &[("a1", None)]);
    let pane = rig.target("a1");
    let run = format!("bash -c 'exec -a codex python3 {}'", rig.ws.join("cli.py").display());
    let (p, r) = (pane.clone(), run.clone());
    crate::tmux::BEFORE_ENTER.with(|h| *h.borrow_mut() = Some(Box::new(move || {
        crate::tmux::run_tmux(&["respawn-pane", "-k", "-t", &p, &r]).unwrap();
    })));
    rig.post(serde_json::json!({ "from": "human", "body": "@a1 INVOKED-261" }));
    crate::tmux::BEFORE_ENTER.with(|h| *h.borrow_mut() = None);
    crate::test_wait::until_saying("the new process ready", std::time::Duration::from_secs(20), || rig.screen("a1").contains("Ask Codex"), || rig.screen("a1"));
    assert!(rig.held("a1").is_empty(), "not held again");
    assert_eq!(rig.pending("a1").len(), 1, "a typed row, owed its echo");
    delivery::flush(&rig.session, "a1");
    rig.restart();
    assert_eq!(rig.submits("a1", "INVOKED-261"), 0, "never typed again, into the old process or the new one");
    rig.sweep();
    rig.sweep();
    assert_eq!(rig.reports("a1"), 1, "said once: {:?}", rig.bodies());
}

/// The window's turn made unknown (#394): its log holds a row that does not decode, and the process forgets what it
/// saw.
fn unknown_turn(rig: &Rig, agent: &str) {
    let old = crate::projects::now() - 60;
    crate::projects::restore_hold::with_store_for_test(|st| st.insert_dated_activity(&rig.session, agent, old * 1000, "prompt", "a turn", "", "app", "", "")).unwrap();
    telemetry::forget_process_state(&rig.session);
    telemetry::test_exec_sql(&format!("UPDATE activity SET win = CAST(win AS BLOB) WHERE session = '{}'", rig.session));
    telemetry::recover_on_start();
    assert!(!telemetry::turn_known(&rig.session, agent), "the log cannot be read: the turn is unknown");
}

/// Rulings 261-6 and 261-8 through the real `hub_post`: a backend that declares NO input mode (claude here) is typed
/// at once on main whatever its turn, never asked; so its held rows are released at any trigger while its session's
/// log cannot be read (#394's unknown turn). A post alone, a post behind an older held line (both typed, in order),
/// and two posts overlapping on the window in either order of their two deliveries: each line typed once, A first.
#[test]
fn posts_to_a_backend_with_no_input_mode_are_typed_while_its_turn_is_unknown() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "p261-nomode");
    let rig = Rig::start_as(&server, "nomode", &[("a1", None)], "claude", "");
    assert_eq!(delivery::input_mode(&rig.session, "a1"), None, "claude has no input mode");
    unknown_turn(&rig, "a1");
    rig.post(serde_json::json!({ "from": "human", "body": "@a1 NOMODE-261" }));
    assert_eq!(rig.submits("a1", "NOMODE-261"), 1, "typed at once, as on main");
    telemetry::record_held(&rig.session, "a1", "[tmm chat 03:00] lead: @a1 OLDER-261", 0, "m-older").unwrap();
    rig.post(serde_json::json!({ "from": "human", "body": "@a1 BEHIND-261" }));
    let order = |a: &str, b: &str| {
        let screen = rig.screen("a1");
        screen.lines().filter(|l| l.starts_with("SUBMIT:")).filter_map(|l| [a, b].into_iter().find(|m| l.contains(m))).map(str::to_string).collect::<Vec<_>>()
    };
    assert_eq!((rig.submits("a1", "OLDER-261"), rig.submits("a1", "BEHIND-261")), (1, 1));
    assert_eq!(order("OLDER-261", "BEHIND-261"), vec!["OLDER-261", "BEHIND-261"], "the older line first");
    // Two posts overlapping on the window: A recorded and stopped before its delivery, then B; B's delivery first.
    posted::STOP_AFTER_RECORD.with(|s| s.set(true));
    rig.post(serde_json::json!({ "from": "human", "body": "@a1 OVERLAP-A1" }));
    rig.post(serde_json::json!({ "from": "lead", "body": "@a1 OVERLAP-B1" }));
    delivery::deliver_recorded(&rig.session, "a1", &rig.target("a1"));
    assert_eq!((rig.submits("a1", "OVERLAP-A1"), rig.submits("a1", "OVERLAP-B1")), (1, 1));
    assert_eq!(order("OVERLAP-A1", "OVERLAP-B1"), vec!["OVERLAP-A1", "OVERLAP-B1"], "B's thread first: A first");
    // The other order: both recorded, A's delivery decides first, B's then has nothing left.
    for body in ["@a1 OVERLAP-A2", "@a1 OVERLAP-B2"] {
        posted::STOP_AFTER_RECORD.with(|s| s.set(true));
        rig.post(serde_json::json!({ "from": "human", "body": body }));
    }
    delivery::deliver_recorded(&rig.session, "a1", &rig.target("a1"));
    delivery::deliver_recorded(&rig.session, "a1", &rig.target("a1"));
    assert_eq!((rig.submits("a1", "OVERLAP-A2"), rig.submits("a1", "OVERLAP-B2")), (1, 1));
    assert_eq!(order("OVERLAP-A2", "OVERLAP-B2"), vec!["OVERLAP-A2", "OVERLAP-B2"], "A's thread first: A first");
    assert!(rig.held("a1").is_empty());
}

/// Ruling 261-8, validator's measured sequence on e87722ec (note 47), in-process: a named post to a backend with no
/// input mode is refused before any key by copy mode (held, one warning); the gateway stops; while it is down the
/// session's log turns unreadable and the person leaves copy mode; the restart's own flush types it once; the client
/// sends the same request again: the first row, nothing typed. And a stop after a post's transaction, the replay
/// failing: the start's flush types it once, and its repeat types nothing.
#[test]
fn a_held_post_to_a_backend_with_no_input_mode_is_typed_once_by_the_restart_while_its_turn_is_unknown() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "p261-nomode-restart");
    let rig = Rig::start_as(&server, "nomode-restart", &[("a1", None)], "grok", "");
    let pane = rig.target("a1");
    crate::tmux::run_tmux(&["copy-mode", "-t", &pane]).unwrap();
    let copy = serde_json::json!({ "from": "human", "body": "@a1 COPY-261", "id": "cid-261-copy" });
    rig.post(copy.clone());
    assert_eq!(rig.held("a1").len(), 1, "refused before any key: held");
    unknown_turn(&rig, "a1");
    crate::tmux::run_tmux(&["send-keys", "-t", &pane, "-X", "cancel"]).unwrap();
    rig.restart();
    assert_eq!(rig.submits("a1", "COPY-261"), 1, "the restart's flush typed it once");
    assert_eq!(rig.post(copy)["duplicate"], true);
    let warns = telemetry::recent_events(&rig.session, 0).into_iter().filter(|e| e.kind == "warn" && e.text.starts_with("held (")).count();
    assert_eq!(warns, 1, "one warning while it was held");
    let stopped = serde_json::json!({ "from": "human", "body": "@a1 STOPPED-261", "id": "cid-261-stopped" });
    posted::STOP_AFTER_RECORD.with(|s| s.set(true));
    rig.post(stopped.clone());
    unknown_turn(&rig, "a1");
    rig.restart();
    rig.restart();
    assert_eq!(rig.post(stopped)["duplicate"], true);
    assert_eq!((rig.submits("a1", "COPY-261"), rig.submits("a1", "STOPPED-261")), (1, 1), "each typed once");
}

/// Ruling 261-8 keeps #394's protection where it was written: a QUEUE-mode backend whose turn is unknown keeps the
/// post's row held, at the post and at every later trigger, and types it once its turn is read.
#[test]
fn a_post_to_a_queue_mode_backend_whose_turn_is_unknown_stays_held() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "p261-queue-unknown");
    let rig = Rig::start(&server, "queue-unknown", &[("a1", None)]);
    unknown_turn(&rig, "a1");
    rig.post(serde_json::json!({ "from": "human", "body": "@a1 QUEUE-UNKNOWN-261" }));
    for _ in 0..3 {
        delivery::flush(&rig.session, "a1");
    }
    rig.restart();
    assert_eq!(rig.held("a1").len(), 1, "held while the turn is unknown");
    assert_eq!(rig.submits("a1", "QUEUE-UNKNOWN-261"), 0);
}

/// Board #277 (ruling 277-1 (5)), the reviewer's note 9 (b) on a real pane: a post to an idle agent whose pane is in
/// copy mode is refused before any key, and putting its row back on hold FAILS (the planted trigger stands for a real
/// store failure at the rehold: a full disk, a locked or read-only state.db). The row is then pending and was never
/// typed: no trigger types it later (read from the pane after copy mode ends; the positive control, a line posted
/// at the end, IS typed into the same pane), the feed does not say it "will be typed", and the sweep reports it once.
#[test]
fn a_post_refused_by_copy_mode_whose_rehold_fails_is_reported_once_and_never_typed() {
    const NO_REHOLD: &str =
        concat!("CREATE TEMP TRIGGER no_rehold_277 BEFORE UPDATE OF held ON deliveries ", "WHEN NEW.held > OLD.held BEGIN SELECT RAISE(ABORT, 'no rehold'); END;");
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "p277-rehold");
    let rig = Rig::start(&server, "rehold277", &[("a1", None)]);
    let pane = rig.target("a1");
    crate::tmux::run_tmux(&["copy-mode", "-t", &pane]).unwrap();
    crate::projects::restore_hold::with_store_for_test(|s| s.exec_test_sql(NO_REHOLD)).unwrap();
    rig.post(serde_json::json!({ "from": "human", "body": "@a1 REHOLD-277" }));
    crate::projects::restore_hold::with_store_for_test(|s| s.exec_test_sql("DROP TRIGGER IF EXISTS no_rehold_277;")).unwrap();
    assert_eq!((rig.held("a1").len(), rig.pending("a1").len()), (0, 1), "neither held nor typed: a pending row");
    crate::tmux::run_tmux(&["send-keys", "-t", &pane, "-X", "cancel"]).unwrap();
    delivery::flush(&rig.session, "a1");
    rig.restart();
    assert_eq!(rig.submits("a1", "REHOLD-277"), 0, "never typed: {}", rig.screen("a1"));
    let held_warns = telemetry::recent_events(&rig.session, 0).into_iter().filter(|e| e.kind == "warn" && e.text.starts_with("held (")).count();
    assert_eq!(held_warns, 0, "no 'will be typed' warning for a row that is not held");
    rig.sweep();
    rig.sweep();
    assert_eq!(rig.reports("a1"), 1, "reported once: {:?}", rig.bodies());
    rig.post(serde_json::json!({ "from": "human", "body": "@a1 CONTROL-277" }));
    assert_eq!((rig.submits("a1", "CONTROL-277"), rig.submits("a1", "REHOLD-277")), (1, 0), "the control IS typed into this pane");
}

/// Board #286, ruling 286-2 (1) made exact (note 34): one refusal of one command has ONE form. A `/command` too long
/// for one tmux command, sent to an idle agent plainly and with `--when-idle` (released inside the request), is
/// refused in the same answer with the door's sentence, and adds the same to the room and to the feed; nothing is
/// typed and nothing is owed. The control just under the bound, `--when-idle`, is sent and submitted once.
#[test]
fn a_command_over_the_bound_has_one_form_whether_sent_plainly_or_when_idle() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "p-a_command_over");
    let rig = Rig::start(&server, "cmd286", &[("a1", None)]);
    let warns = || telemetry::recent_events(&rig.session, 0).into_iter().filter(|e| e.kind == "warn").count();
    let call = |text: &str, when_idle: bool| handle_hub_request(&req("hub_command", serde_json::json!({ "session": rig.session, "agent": "a1", "text": text, "when_idle": when_idle })), None);
    let said = |text: &str, when_idle: bool| {
        let (room, feed) = (rig.bodies().len(), warns());
        let error = call(text, when_idle).error.map(|e| e.message).unwrap_or_default();
        (error, rig.bodies().len() - room, warns() - feed)
    };
    let over = format!("/OVER-286 {}", "a".repeat(16_384));
    let (plain, plain_room, plain_feed) = said(&over, false);
    let (idle, idle_room, idle_feed) = said(&over, true);
    assert!(plain.starts_with("not sent — a1: too long to type as one line: its command is "), "{plain:?}");
    assert_eq!(idle, plain, "the same answer");
    assert!(plain_feed > 0, "the plain road says it in the feed");
    assert_eq!((idle_room, idle_feed), (plain_room, plain_feed), "the same in the room and the feed");
    assert_eq!((rig.held("a1").len(), rig.pending("a1").len()), (0, 0), "nothing owed");
    let under = format!("/UNDER-286 {}", "b".repeat(16_000));
    let sent = call(&under, true);
    assert!(sent.error.is_none(), "{:?}", sent.error.map(|e| e.message));
    assert_eq!(rig.submits("a1", "/UNDER-286"), 1, "typed once");
    assert_eq!(rig.submits("a1", "/OVER-286"), 0, "the refused command typed nothing");
}
