//! Board #106: an ask's answer reaches its asker through the one delivery
//! path, after the commit, exactly once. Real tmux, a real managed home, and
//! the fake codex of `exited_hold_tests` (it paints codex's ready line and
//! prints `SUBMIT:<line>` for each Enter; Ctrl-C exits it to the shell).

use super::hub_rpc::handle_hub_request;
use super::test_util::req;
use serde_json::{json, Value};
use crate::tmux::test_support::{GlobalSocket, PrivateTmux};

/// The workspace; the session ends with the test's private server.
struct Teardown(std::path::PathBuf);
impl Drop for Teardown {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const FAKE_CODEX: &str = "\
import os, sys, time, tty
tty.setraw(0)
time.sleep(0.5)  # // grace: nothing may be typed before the ready line; the fake boots 0.5 s (unmeasured, chosen by hand on 2026-11-11, 1cbe9300)
sys.stdout.write('\\u203a Ask Codex to do anything\\r\\n'); sys.stdout.flush()
buf = b''
while True:
    c = os.read(0, 1)
    if c == b'\\x03':
        sys.exit(0)
    if c == b'\\r':
        sys.stdout.write('SUBMIT:' + buf.decode('utf-8', 'replace') + '\\r\\n'); sys.stdout.flush()
        buf = b''
    else:
        buf += c
";

struct Rig {
    session: String,
    ws: std::path::PathBuf,
    target: String,
    cmd: String,
    _teardown: Teardown,
}

impl Rig {
    /// A managed codex window `dev` whose fake CLI is running and ready.
    fn start(server: &PrivateTmux, tag: &str) -> Option<Rig> {
        crate::projects::tests::use_test_store();
        crate::projects::telemetry::PERSIST_IN_TEST.with(|p| p.set(true));
        let session = format!("tmm-{tag}-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch(&format!("tmm-{tag}-ws"));
        let fake = ws.join("codex.py");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::write(&fake, FAKE_CODEX).unwrap();
        let cmd = format!("python3 {}", fake.display());
        Self::make_home(&ws, &cmd);
        let created = server.run(&["new-session", "-d", "-x", "200", "-y", "50", "-s", &session, "-n", "dev", "-c", &ws.to_string_lossy(), "bash --norc --noprofile"]).is_ok();
        if !created {
            eprintln!("no tmux server — skipping");
            let _ = std::fs::remove_dir_all(&ws);
            return None;
        }
        let rig = Rig { target: format!("{session}:dev"), _teardown: Teardown(ws.clone()), session, ws, cmd };
        crate::tmux::new_named_window(&rig.session, "keep", &rig.ws.to_string_lossy()).unwrap();
        crate::projects::adopt(&rig.session, Some(tag)).expect("adopt project");
        crate::tmux::send_command(&rig.target, &rig.cmd).unwrap();
        crate::test_wait::until_saying("the fake codex runs", std::time::Duration::from_millis(10000), || rig.agent() == Some("codex") && rig.screen().contains("Ask Codex"), || format!("{:?}", rig.screen()));
        Some(rig)
    }
    fn make_home(ws: &std::path::Path, cmd: &str) {
        let home = ws.join(".tmm/agents/dev");
        std::fs::create_dir_all(&home).unwrap();
        crate::projects::spawn::LaunchRecipe { backend: "codex", env: &[], cmd, spawned_by: "", team: None, agent_def: "", member: "", from_member: "", input_mode: "" }.write(&home).unwrap();
    }
    fn screen(&self) -> String {
        crate::tmux::capture_pane_plain(&self.target, Some(200)).unwrap_or_default()
    }
    fn agent(&self) -> Option<&'static str> {
        crate::tmux::list_panes(&self.session).unwrap_or_default().into_iter().find(|p| p.window_name == "dev").and_then(|p| p.agent)
    }
    fn submits(&self, needle: &str) -> usize {
        self.screen().lines().filter(|l| l.starts_with("SUBMIT:") && l.contains(needle)).count()
    }
    fn call(&self, method: &str, mut params: Value) -> Result<Value, String> {
        params["session"] = json!(self.session);
        let r = handle_hub_request(&req(method, params), None).typed();
        match r.error {
            Some(e) => Err(e.message),
            None => Ok(r.result.unwrap_or(Value::Null)),
        }
    }
    fn ask(&self, from: &str) -> Result<i64, String> {
        let r = self.call("hub_ask", json!({ "from": from, "question": "Which layout?", "options": [{ "key": "A", "label": "own row" }, { "key": "B", "label": "disk to the card" }], "recommend": "A" }))?;
        Ok(r["ask"]["seq"].as_i64().unwrap())
    }
    fn held(&self) -> usize {
        crate::projects::telemetry::held_rows(&self.session, "dev").len()
    }
    fn room_bodies(&self) -> Vec<String> {
        let r = self.call("hub_log", json!({ "limit": 50 })).unwrap();
        r["messages"].as_array().cloned().unwrap_or_default().iter().map(|m| m["body"].as_str().unwrap_or("").to_string()).collect()
    }
}

/// X1 + I3: a live asker gets the answer typed once, quoting the ask, AFTER
/// the answer is in the room; a retry writes nothing and types nothing.
#[test]
fn a_live_asker_gets_its_answer_once_and_a_retry_types_nothing() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "ask-live");
    let Some(rig) = Rig::start(&server, "ask-live") else { return };
    let seq = rig.ask("dev").unwrap();
    assert!(rig.room_bodies().iter().any(|b| b.starts_with("@human [ask] Which layout?\nA · own row (recommended)")), "{:?}", rig.room_bodies());
    let r = rig.call("hub_ask_answer", json!({ "seq": seq, "option": "a", "text": "keep 24px on Single" })).unwrap();
    assert_eq!((r["applied"].as_bool(), r["ask"]["state"].as_str(), r["ask"]["answer_key"].as_str(), r["ask"]["delivery"].as_str()), (Some(true), Some("answered"), Some("A"), Some("found")), "{r}");
    let closing = r["ask"]["closing"].as_str().unwrap().to_string();
    assert!(closing.starts_with("@dev [re dev ") && closing.ends_with("A · own row — keep 24px on Single"), "{closing}");
    crate::test_wait::until_saying("typed", std::time::Duration::from_millis(10000), || rig.submits("A · own row") == 1, || format!("{:?}", rig.screen()));
    // The retry: the winner's row back, nothing new in the room or the pane.
    let again = rig.call("hub_ask_answer", json!({ "seq": seq, "option": "B" })).unwrap();
    assert_eq!((again["applied"].as_bool(), again["ask"]["answer_key"].as_str()), (Some(false), Some("A")), "{again}");
    assert!(again["refused"].as_str().unwrap().starts_with("already answered at "));
    let dismissed = rig.call("hub_ask_dismiss", json!({ "seq": seq })).unwrap();
    assert_eq!(dismissed["applied"].as_bool(), Some(false));
    crate::test_wait::fenced_submitted(&rig.target); // the calls above typed (or refused) before they returned
    assert_eq!(rig.submits("A · own row"), 1, "once: {:?}", rig.screen());
    assert_eq!(rig.submits("disk to the card"), 0);
    assert_eq!(rig.room_bodies().iter().filter(|b| b.contains("keep 24px")).count(), 1);
    let listed = rig.call("hub_ask_list", json!({ "all": true })).unwrap();
    assert_eq!(listed["asks"].as_array().unwrap().len(), 1);
    assert!(rig.call("hub_ask_list", json!({})).unwrap()["asks"].as_array().unwrap().is_empty(), "no open ask left");
}

/// X2: the asker's CLI exited to the shell: the answer is held (#77), never
/// typed into the shell, and reaches the restarted CLI once.
#[test]
fn an_answer_to_an_asker_whose_cli_exited_is_held_and_reaches_it_after_a_restart() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "ask-exited");
    let Some(rig) = Rig::start(&server, "ask-exited") else { return };
    let seq = rig.ask("dev").unwrap();
    crate::tmux::run_tmux(&["send-keys", "-t", &rig.target, "C-c"]).unwrap();
    crate::test_wait::until_saying("it exited", std::time::Duration::from_millis(10000), || rig.agent().is_none(), || format!("{:?}", rig.screen()));
    let marker = rig.ws.join("marker");
    let r = rig.call("hub_ask_dismiss", json!({ "seq": seq })).unwrap();
    assert_eq!((r["applied"].as_bool(), r["ask"]["state"].as_str(), r["ask"]["delivery"].as_str()), (Some(true), Some("dismissed"), Some("found")), "{r}");
    let _ = marker;
    assert_eq!(rig.held(), 1, "held, not typed into the shell: {:?}", rig.screen());
    crate::test_wait::fenced_showing(&rig.target, 1); // the CLI exited: a shell, which echoes each typed line
    assert!(!rig.screen().contains("dismissed: I will not"), "nothing in the shell: {:?}", rig.screen());
    let r = rig.call("hub_agent_restart", json!({ "agent": "dev" }));
    assert!(r.is_ok(), "{r:?}");
    crate::test_wait::until_saying("rig.submits('dismissed: I will not answer this') == 1", std::time::Duration::from_millis(20000), || rig.submits("dismissed: I will not answer this") == 1, || format!("{:?}", rig.screen()));
    assert_eq!(rig.held(), 0);
    crate::test_wait::fenced_submitted(&rig.target);
    assert_eq!(rig.submits("dismissed: I will not answer this"), 1);
}

/// X3: a STOPPED asker: nothing typed, nothing queued, the outcome recorded.
#[test]
fn an_answer_to_a_stopped_asker_is_recorded_and_neither_typed_nor_queued() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "ask-stopped");
    let Some(rig) = Rig::start(&server, "ask-stopped") else { return };
    let seq = rig.ask("dev").unwrap();
    rig.call("hub_agent_stop", json!({ "agent": "dev" })).unwrap();
    crate::test_wait::until_saying("stopped", std::time::Duration::from_millis(10000), || !crate::tmux::list_panes(&rig.session).unwrap_or_default().iter().any(|p| p.window_name == "dev"), String::new);
    let r = rig.call("hub_ask_answer", json!({ "seq": seq, "text": "later" })).unwrap();
    assert_eq!((r["applied"].as_bool(), r["ask"]["state"].as_str(), r["ask"]["delivery"].as_str()), (Some(true), Some("answered"), Some("stopped")), "{r}");
    assert_eq!(rig.held(), 0, "no second queue");
    let listed = rig.call("hub_ask_list", json!({ "all": true })).unwrap();
    assert_eq!(listed["asks"][0]["delivery"].as_str(), Some("stopped"), "the outcome is on the ask: {listed}");
}

/// W1: a same-name replacement is not the asker: the answer is recorded,
/// delivery `gone`, nothing typed; the new agent cannot withdraw it.
#[test]
fn a_same_name_replacement_is_not_the_asker() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "ask-replaced");
    let Some(rig) = Rig::start(&server, "ask-replaced") else { return };
    let seq = rig.ask("dev").unwrap();
    let home = rig.ws.join(".tmm/agents/dev");
    std::fs::remove_dir_all(&home).unwrap();
    Rig::make_home(&rig.ws, &rig.cmd);
    let w = rig.call("hub_ask_withdraw", json!({ "seq": seq, "from": "dev", "why": "mine now" })).unwrap_err();
    assert!(w.contains("only the asker withdraws") && w.contains("replaced"), "{w}");
    let r = rig.call("hub_ask_answer", json!({ "seq": seq, "option": "B" })).unwrap();
    assert_eq!((r["applied"].as_bool(), r["ask"]["delivery"].as_str()), (Some(true), Some("gone")), "{r}");
    crate::test_wait::fenced_submitted(&rig.target); // the calls above typed (or refused) before they returned
    assert_eq!(rig.submits("disk to the card"), 0, "never typed to somebody else: {:?}", rig.screen());
}

/// Board #116 (reviewer R1 on #106): an answer HELD for a busy asker keeps the
/// asker's lifetime. The asker replaced before its turn ends (a new home, a
/// new lifetime; nothing purged, the window kept): the flush types nothing,
/// and the held answer is said undelivered. Removing the asker drops it at
/// once.
#[test]
fn a_held_answer_never_reaches_a_same_name_replacement() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "ask-held-replaced");
    let Some(rig) = Rig::start(&server, "ask-held-replaced") else { return };
    let seq = rig.ask("dev").unwrap();
    crate::projects::telemetry::record_prompt(&rig.session, "dev", "[tmm chat 2026-11-11 11:00] human: @dev a long task");
    let r = rig.call("hub_ask_answer", json!({ "seq": seq, "option": "B" })).unwrap();
    assert_eq!(r["applied"].as_bool(), Some(true), "{r}");
    assert_eq!(rig.held(), 1, "held behind the busy turn");
    let home = rig.ws.join(".tmm/agents/dev");
    std::fs::remove_dir_all(&home).unwrap();
    Rig::make_home(&rig.ws, &rig.cmd);
    crate::projects::telemetry::record_notification(&rig.session, "dev", "completed");
    crate::projects::delivery::flush(&rig.session, "dev");
    assert_eq!(rig.held(), 0, "retired, not kept for it");
    crate::test_wait::fenced_submitted(&rig.target); // the calls above typed (or refused) before they returned
    assert_eq!(rig.submits("disk to the card"), 0, "never typed to another lifetime: {:?}", rig.screen());

    // The remove's own call drops a held answer.
    let seq = rig.ask("dev").unwrap();
    crate::projects::telemetry::record_prompt(&rig.session, "dev", "[tmm chat 2026-11-11 11:05] human: @dev another task");
    rig.call("hub_ask_answer", json!({ "seq": seq, "option": "A" })).unwrap();
    assert_eq!(rig.held(), 1);
    crate::projects::managed::agent_remove(&rig.session, "dev").expect("removed");
    assert_eq!(rig.held(), 0, "dropped with the agent");
}

impl Rig {
    /// The same name again after a remove: a new home (a new lifetime) and a
    /// new `dev` window running the fake codex.
    fn recreate(&self) {
        Self::make_home(&self.ws, &self.cmd);
        crate::tmux::new_named_window(&self.session, "dev", &self.ws.to_string_lossy()).unwrap();
        crate::tmux::send_command(&self.target, &self.cmd).unwrap();
        crate::test_wait::until_saying("the new fake codex runs", std::time::Duration::from_millis(10000), || self.agent() == Some("codex") && self.screen().contains("Ask Codex"), || format!("{:?}", self.screen()));
    }
    /// Every delivery row of this session, held or typed.
    fn rows(&self) -> usize {
        crate::projects::restore_hold::with_store_for_test(|s| s.pending_deliveries(&self.session, None)).unwrap().len() + self.held()
    }
}

/// Board #116 round 2 (reviewer R1): the composer found `dev` managed, then
/// the agent was removed before its line was BOUND. The bind refuses it, said
/// `undelivered (the agent it was meant for was removed or replaced)`; no row
/// is written, so a same-name agent created after gets nothing.
#[test]
fn a_composer_line_whose_agent_is_removed_before_the_bind_is_refused() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "bind-removed");
    let Some(rig) = Rig::start(&server, "bind-removed") else { return };
    crate::projects::telemetry::record_prompt(&rig.session, "dev", "[tmm chat 2026-11-11 13:00] human: @dev a long task");
    let (s, d) = (rig.session.clone(), ());
    let _ = d;
    crate::projects::delivery::BEFORE_BIND.with(|h| *h.borrow_mut() = Some(Box::new(move || {
        crate::projects::managed::agent_remove(&s, "dev").expect("removed");
    })));
    rig.call("hub_post", json!({ "from": "human", "body": "@dev REMOVED-BEFORE-BIND" })).unwrap();
    crate::projects::delivery::BEFORE_BIND.with(|h| *h.borrow_mut() = None);
    assert_eq!(rig.rows(), 0, "nothing held or typed unbound");
    let warns: Vec<String> = crate::projects::telemetry::recent_events(&rig.session, 0).into_iter().filter(|e| e.kind == "warn").map(|e| e.text).collect();
    assert!(warns.iter().any(|w| w.starts_with("undelivered (the agent it was meant for was removed or replaced)") && w.contains("REMOVED-BEFORE-BIND")), "{warns:?}");
    rig.recreate();
    crate::projects::delivery::flush(&rig.session, "dev");
    crate::test_wait::fenced_submitted(&rig.target); // the calls above typed (or refused) before they returned
    assert_eq!(rig.submits("REMOVED-BEFORE-BIND"), 0, "{:?}", rig.screen());
}

/// The same race for an ask's closing line: bound to the asker's lifetime at
/// the bind, so the asker removed and created again there types nothing into
/// the new agent, now or at a later flush.
#[test]
fn an_answer_whose_asker_is_replaced_at_the_bind_reaches_nobody() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "bind-ask");
    let Some(rig) = Rig::start(&server, "bind-ask") else { return };
    let seq = rig.ask("dev").unwrap();
    let (s, ws, cmd) = (rig.session.clone(), rig.ws.clone(), rig.cmd.clone());
    crate::projects::delivery::BEFORE_BIND.with(|h| *h.borrow_mut() = Some(Box::new(move || {
        crate::projects::managed::agent_remove(&s, "dev").expect("removed");
        Rig::make_home(&ws, &cmd);
        crate::tmux::new_named_window(&s, "dev", &ws.to_string_lossy()).unwrap();
        crate::tmux::send_command(&format!("{s}:dev"), &cmd).unwrap();
        crate::test_wait::until("the new agent's fake shows ready", std::time::Duration::from_secs(10), || crate::tmux::capture_pane_plain(&format!("{s}:dev"), Some(200)).unwrap_or_default().contains("Ask Codex"));
    })));
    rig.call("hub_ask_answer", json!({ "seq": seq, "option": "B" })).unwrap();
    crate::projects::delivery::BEFORE_BIND.with(|h| *h.borrow_mut() = None);
    crate::projects::telemetry::record_notification(&rig.session, "dev", "completed");
    crate::projects::delivery::flush(&rig.session, "dev");
    assert_eq!(rig.held(), 0, "and not kept for it");
    crate::test_wait::fenced_submitted(&rig.target); // the calls above typed (or refused) before they returned
    assert_eq!(rig.submits("disk to the card"), 0, "never typed to the new agent: {:?}", rig.screen());
}

/// Round 3 (validator's P2 at the real ask door): the asker removed, or its
/// project deleted, after the close checked the asker's home and before the
/// bind, with NO replacement yet. The given home is verified at the bind:
/// refused, no row, and the ask's delivery word is the refusal, `gone`.
#[test]
fn an_answer_whose_asker_is_gone_at_the_bind_writes_no_row_and_says_gone() {
    for how in ["remove", "delete"] {
        let scope = GlobalSocket::hold();
        let server = PrivateTmux::start(&scope, &format!("bind-gone-{how}"));
        let Some(rig) = Rig::start(&server, &format!("bind-gone-{how}")) else { return };
        let seq = rig.ask("dev").unwrap();
        crate::projects::telemetry::record_prompt(&rig.session, "dev", "[tmm chat 2026-11-11 15:00] human: @dev a long task");
        let s = rig.session.clone();
        let id = crate::projects::project_for_session(&rig.session).unwrap().unwrap().id;
        let how2 = how.to_string();
        crate::projects::delivery::BEFORE_BIND.with(|h| *h.borrow_mut() = Some(Box::new(move || {
            if how2 == "remove" {
                crate::projects::managed::agent_remove(&s, "dev").expect("removed");
            } else {
                crate::projects::delete(&id).expect("deleted");
            }
        })));
        let r = handle_hub_request(&req("hub_ask_answer", json!({ "session": rig.session, "seq": seq, "option": "B" })), None).typed();
        crate::projects::delivery::BEFORE_BIND.with(|h| *h.borrow_mut() = None);
        let r = r.result.unwrap_or(Value::Null);
        assert_eq!((r["applied"].as_bool(), r["ask"]["delivery"].as_str()), (Some(true), Some("gone")), "{how}: {r}");
        assert_eq!(rig.rows(), 0, "{how}: no row for the dead home");
        let warns: Vec<String> = crate::projects::telemetry::recent_events(&rig.session, 0).into_iter().filter(|e| e.kind == "warn").map(|e| e.text).collect();
        assert!(warns.iter().any(|w| w.starts_with("undelivered (the agent it was meant for was removed or replaced)") && w.contains("disk to the card")), "{how}: {warns:?}");
    }
}

/// A delivery that captured its target before `projects::delete` binds after
/// it: refused, and no row is written under the old session name for a
/// same-name project to inherit (leader's amended rule).
#[test]
fn a_line_whose_project_is_deleted_before_the_bind_writes_no_row() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "bind-deleted");
    let Some(rig) = Rig::start(&server, "bind-deleted") else { return };
    crate::projects::telemetry::record_prompt(&rig.session, "dev", "[tmm chat 2026-11-11 13:10] human: @dev a long task");
    let id = crate::projects::project_for_session(&rig.session).unwrap().unwrap().id;
    crate::projects::delivery::BEFORE_BIND.with(|h| *h.borrow_mut() = Some(Box::new(move || {
        crate::projects::delete(&id).expect("deleted");
    })));
    let target = rig.target.clone();
    let ok = crate::projects::delivery::deliver(&rig.session, "dev", &target, "[tmm chat 13:11] human: @dev DELETED-BEFORE-BIND", 0, "");
    crate::projects::delivery::BEFORE_BIND.with(|h| *h.borrow_mut() = None);
    assert!(!ok, "refused");
    assert!(crate::projects::project_for_session(&rig.session).unwrap().is_none(), "the project is gone");
    assert_eq!(rig.rows(), 0, "no row under the old session name");
}

/// D4 + R1/R5/R9 and the cited message's room (leader, note 4): the doors.
/// Every refusal stores nothing.
#[test]
fn the_doors_refuse_and_store_nothing_and_a_withdrawal_cites_this_room_only() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "ask-doors");
    let Some(rig) = Rig::start(&server, "ask-doors") else { return };
    let before = rig.room_bodies().len();
    for (params, want) in [
        (json!({ "from": "stranger", "question": "q" }), "is not one"),
        (json!({ "from": "human", "question": "q" }), "only a managed agent"),
        (json!({ "from": "dev", "question": "q", "issue": 999 }), "no issue #999"),
        (json!({ "from": "dev", "question": " " }), "needs a question"),
        (json!({ "from": "dev", "question": "q", "options": [{ "key": "A", "label": "x" }], "recommend": "Z" }), "not one of the options"),
    ] {
        let e = rig.call("hub_ask", params.clone()).unwrap_err();
        assert!(e.contains(want), "{params}: {e}");
    }
    assert_eq!(rig.room_bodies().len(), before, "nothing stored");
    assert!(rig.call("hub_ask_list", json!({ "all": true })).unwrap()["asks"].as_array().unwrap().is_empty());

    let seq = rig.ask("dev").unwrap();
    assert!(rig.call("hub_ask_answer", json!({ "seq": seq })).unwrap_err().contains("an option or some text"));
    assert!(rig.call("hub_ask_answer", json!({ "seq": seq, "option": "Q" })).unwrap_err().contains("not an option"));
    assert!(rig.call("hub_ask_withdraw", json!({ "seq": seq, "from": "keep", "why": "x" })).unwrap_err().contains("only the asker"));
    assert!(rig.call("hub_ask_withdraw", json!({ "seq": seq, "from": "dev", "why": " " })).unwrap_err().contains("says why"));
    // A message of ANOTHER room cannot be cited.
    let other = crate::projects::rooms::post("proj:elsewhere", "human", "可以").unwrap();
    let e = rig.call("hub_ask_withdraw", json!({ "seq": seq, "from": "dev", "why": "answered in chat", "re": other["seq"] })).unwrap_err();
    assert!(e.contains("no message"), "{e}");
    assert_eq!(rig.call("hub_ask_list", json!({})).unwrap()["asks"][0]["state"].as_str(), Some("open"), "still open after every refusal");
    // The person says 可以 in chat; the asker withdraws citing it: withdrawn, never answered.
    let said = rig.call("hub_post", json!({ "from": "human", "body": "可以", "record_only": true })).unwrap();
    let w = rig.call("hub_ask_withdraw", json!({ "seq": seq, "from": "dev", "why": "answered in chat", "re": said["seq"] })).unwrap();
    assert_eq!((w["applied"].as_bool(), w["ask"]["state"].as_str(), w["ask"]["answer_key"].as_str()), (Some(true), Some("withdrawn"), None), "{w}");
    let closing = w["ask"]["closing"].as_str().unwrap();
    assert!(closing.contains("withdrawn: answered in chat — citing [re human ") && closing.contains("可以"), "{closing}");
    // An ask in another project's room is not this room's.
    assert!(rig.call("hub_ask_answer", json!({ "seq": seq + 1000, "text": "x" })).unwrap_err().contains("no ask"));
    assert!(rig.call("hub_ask_skip", json!({ "seq": seq + 1000 })).unwrap_err().contains("no ask"));
    // Board #298: the skip is the person's own close in its own words (a `from` is not read); a
    // later close of the skipped ask is refused with the skip as the winner.
    let skipped = rig.ask("dev").unwrap();
    let k = rig.call("hub_ask_skip", json!({ "seq": skipped, "from": "dev" })).unwrap();
    assert_eq!((k["applied"].as_bool(), k["ask"]["state"].as_str(), k["ask"]["said"].as_str()), (Some(true), Some("skipped"), Some(crate::server::hub_rpc::asks::SKIP_SAID)), "{k}");
    let closing = k["ask"]["closing"].as_str().unwrap();
    assert!(closing.starts_with("@dev [re dev ") && closing.ends_with("(not approval of your recommendation: read the room since you asked; if you still need something, say it in ONE room message to the person; do not open the same ask again)"), "{closing}");
    let late = rig.call("hub_ask_dismiss", json!({ "seq": skipped })).unwrap();
    assert_eq!((late["applied"].as_bool(), late["ask"]["state"].as_str()), (Some(false), Some("skipped")), "{late}");
}

/// L1/L2: the asks follow the room through a rename and an archive.
#[test]
fn asks_follow_the_room_through_a_rename_and_an_archive() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "ask-rename");
    let Some(rig) = Rig::start(&server, "ask-rename") else { return };
    let seq = rig.ask("dev").unwrap();
    let project = crate::projects::project_for_session(&rig.session).unwrap().unwrap();
    crate::projects::set_archived(&project.id, true).unwrap();
    let listed = rig.call("hub_ask_list", json!({})).unwrap();
    assert_eq!(listed["asks"][0]["seq"].as_i64(), Some(seq), "archived: {listed}");
    crate::projects::set_archived(&project.id, false).unwrap();
    // A unique new name; the renamed session ends with the private server
    // (board #229; validator S2's guard that followed the rename is gone with
    // the bare teardown it backed). A session name is the slug of the project
    // name, at most 24 characters.
    let renamed = format!("ask-rn-{}", &uuid::Uuid::new_v4().simple().to_string()[..12]);
    crate::projects::rename(&project.id, &renamed).unwrap();
    let session = crate::projects::project_for_session(&renamed).ok().flatten().map(|p| p.session).expect("the renamed project");
    assert_eq!(session, renamed, "the tmux session follows the project's name");
    let r = handle_hub_request(&req("hub_ask_list", json!({ "session": session })), None).result.unwrap();
    assert_eq!(r["asks"][0]["seq"].as_i64(), Some(seq), "renamed: {r}");
}

// Item 3 (nothing typed before the commit, and a close that did not apply delivers nothing) is held by the close's
// own transaction since board #267: the line is a held row written WITH the closing message, on the applied branch
// alone, and delivered after the commit; pinned through the real door in `hub_rpc/roads_held_tests.rs` (road 4).

/// Validator F1 (round 1): a supplied field of the wrong type is refused at
/// the door, never defaulted away; nothing is stored.
#[test]
fn a_wrong_typed_field_is_refused_and_nothing_is_stored() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "ask-types");
    let Some(rig) = Rig::start(&server, "ask-types") else { return };
    let before = rig.room_bodies().len();
    for (params, want) in [
        (json!({ "from": "dev", "question": "q", "options": { "A": "alpha", "B": "beta" } }), "options: a list"),
        (json!({ "from": "dev", "question": "q", "options": [{ "key": "A", "label": "alpha", "extra": 1 }] }), "options: a list"),
        (json!({ "from": "dev", "question": "q", "options": [{ "key": 1, "label": "alpha" }] }), "options: a list"),
        (json!({ "from": "dev", "question": "q", "options": [{ "key": "A", "label": "alpha" }], "recommend": 7 }), "recommend: a string"),
        (json!({ "from": "dev", "question": 42 }), "question: a string"),
        (json!({ "from": "dev", "question": "q", "issue": true }), "issue: an integer"),
        (json!({ "from": ["dev"], "question": "q" }), "from: a string"),
    ] {
        let e = rig.call("hub_ask", params.clone()).unwrap_err();
        assert!(e.contains(want) && e.contains("nothing was written"), "{params}: {e}");
    }
    assert_eq!(rig.room_bodies().len(), before, "nothing stored");
    let seq = rig.ask("dev").unwrap();
    for (method, params, want) in [
        ("hub_ask_withdraw", json!({ "seq": seq, "from": "dev", "why": "x", "re": true }), "re: a room message"),
        ("hub_ask_withdraw", json!({ "seq": seq, "from": "dev", "why": 5 }), "why: a string"),
        ("hub_ask_answer", json!({ "seq": seq, "option": 1 }), "option: a string"),
        ("hub_ask_answer", json!({ "seq": seq, "text": ["x"] }), "text: a string"),
        ("hub_ask_answer", json!({ "seq": true, "text": "x" }), "seq: an integer"),
        ("hub_ask_skip", json!({ "seq": true }), "seq: an integer"),
        ("hub_ask_list", json!({ "all": "yes" }), "all: true or false"),
    ] {
        let e = rig.call(method, params.clone()).unwrap_err();
        assert!(e.contains(want), "{method} {params}: {e}");
    }
    // Board #298 (ruling 298-2 (F2)): the ask methods are named ONCE, in asks::dispatch. This row holds that each of
    // the six names is ROUTED there (it reaches an ask door's own type refusal) and that a name that is not an
    // ask's falls through to the hub's refusal; four doors refuse a wrong-typed seq in the same words, so it cannot
    // tell them apart. A swap of dismiss and skip in the list (a mutant, run once on 32fa5a65) is caught by three
    // behaviour rows: an_answer_to_an_asker_whose_cli_exited_is_held_and_reaches_it_after_a_restart,
    // the_doors_refuse_and_store_nothing_and_a_withdrawal_cites_this_room_only and roads_held_tests'
    // a_stop_after_an_asks_close_types_its_line_once_after_the_restart. No other pair of the four was swapped.
    for (method, params, want) in [
        ("hub_ask", json!({ "from": "dev", "question": 42 }), "question: a string"),
        ("hub_ask_answer", json!({ "seq": true }), "seq: an integer"),
        ("hub_ask_dismiss", json!({ "seq": true }), "seq: an integer"),
        ("hub_ask_skip", json!({ "seq": true }), "seq: an integer"),
        ("hub_ask_withdraw", json!({ "seq": true }), "seq: an integer"),
        ("hub_ask_list", json!({ "all": 1 }), "all: true or false"),
        ("hub_ask_nope", json!({}), "unknown hub method: hub_ask_nope"),
    ] {
        let e = rig.call(method, params.clone()).unwrap_err();
        assert!(e.contains(want), "{method} {params}: {e}");
    }
    let open = rig.call("hub_ask_list", json!({})).unwrap();
    assert_eq!(open["asks"][0]["state"].as_str(), Some("open"), "still open: {open}");
    assert_eq!(rig.room_bodies().len(), before + 1, "only the ask itself was stored");
    // Round 2 (validator note 44, leader note 37): the types are checked
    // BEFORE the state is read, so a malformed field on a CLOSED ask is still
    // -32602, never "already answered"; a well-formed retry still reads the
    // winner back.
    rig.call("hub_ask_answer", json!({ "seq": seq, "option": "A" })).unwrap();
    let closed = rig.room_bodies().len();
    for (method, params, want) in [
        ("hub_ask_answer", json!({ "seq": seq, "option": 1 }), "option: a string"),
        ("hub_ask_answer", json!({ "seq": seq, "text": [] }), "text: a string"),
        ("hub_ask_withdraw", json!({ "seq": seq, "from": "dev", "why": "x", "re": true }), "re: a room message"),
        ("hub_ask_withdraw", json!({ "seq": seq, "from": "dev", "why": 5 }), "why: a string"),
        ("hub_ask_withdraw", json!({ "seq": seq, "from": 3, "why": "x" }), "from: a string"),
    ] {
        let e = rig.call(method, params.clone()).unwrap_err();
        assert!(e.contains(want), "closed ask, {method} {params}: {e}");
    }
    let retry = rig.call("hub_ask_answer", json!({ "seq": seq, "option": "B" })).unwrap();
    assert_eq!((retry["applied"].as_bool(), retry["ask"]["answer_key"].as_str()), (Some(false), Some("A")), "{retry}");
    assert_eq!(rig.room_bodies().len(), closed, "nothing written after the close");
}

/// Validator F2 (round 1): the answer goes to the asker ALONE. An `@name` or
/// `@all` inside an option label or the person's comment is text: another
/// managed agent's pane gets nothing.
#[test]
fn an_answer_naming_another_agent_reaches_only_the_asker() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "ask-route");
    let Some(rig) = Rig::start(&server, "ask-route") else { return };
    // A second managed agent, a plain `cat` pane that would echo anything typed.
    let other = rig.ws.join(".tmm/agents/other");
    std::fs::create_dir_all(&other).unwrap();
    crate::projects::spawn::LaunchRecipe { backend: "codex", env: &[], cmd: "cat", spawned_by: "", team: None, agent_def: "", member: "", from_member: "", input_mode: "" }.write(&other).unwrap();
    crate::tmux::new_named_window(&rig.session, "other", &rig.ws.to_string_lossy()).unwrap();
    crate::tmux::send_command(&format!("{}:other", rig.session), "cat").unwrap();
    let r = rig.call("hub_ask", json!({ "from": "dev", "question": "Who reviews?", "options": [{ "key": "A", "label": "consult @other marker-route" }, { "key": "B", "label": "everyone @all" }] })).unwrap();
    let seq = r["ask"]["seq"].as_i64().unwrap();
    let a = rig.call("hub_ask_answer", json!({ "seq": seq, "option": "A", "text": "and tell @all" })).unwrap();
    assert_eq!((a["applied"].as_bool(), a["ask"]["delivery"].as_str()), (Some(true), Some("found")), "{a}");
    crate::test_wait::until_saying("the asker got it", std::time::Duration::from_millis(10000), || rig.submits("marker-route") == 1, || format!("{:?}", rig.screen()));
    crate::test_wait::fenced(&format!("{}:other", rig.session)); // the answer was typed before it returned; `other` runs cat
    let theirs = crate::tmux::capture_pane_plain(&format!("{}:other", rig.session), Some(200)).unwrap_or_default();
    assert!(!theirs.contains("marker-route"), "never typed into another agent: {theirs:?}");
    let rows = crate::projects::telemetry::recent_events(&rig.session, 0).into_iter().filter(|e| e.kind == "prompt" && e.text.contains("marker-route")).map(|e| e.window).collect::<Vec<_>>();
    assert!(rows.iter().all(|w| w == "dev"), "one recipient's delivery rows only: {rows:?}");
    assert_eq!(a["ask"]["said"].as_str(), Some("A · consult @other marker-route — and tell @all"));
}

/// Reviewer R2 (round 3): every door resolves a name through the ONE
/// `Names`: the physical name, the current label and a previous label all
/// reach the asker; the row and the wire keep the physical name; the list
/// carries the labels; another agent's label is not the asker.
#[test]
fn the_ask_doors_resolve_labels_and_the_list_carries_them() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "ask-labels");
    let Some(rig) = Rig::start(&server, "ask-labels") else { return };
    let other = rig.ws.join(".tmm/agents/other");
    std::fs::create_dir_all(&other).unwrap();
    crate::projects::spawn::LaunchRecipe { backend: "codex", env: &[], cmd: "cat", spawned_by: "", team: None, agent_def: "", member: "", from_member: "", input_mode: "" }.write(&other).unwrap();
    crate::projects::names::rename(&rig.session, "dev", Some("robin")).unwrap();
    crate::projects::names::rename(&rig.session, "other", Some("olive")).unwrap();
    // Asked under the CURRENT label: stored and sent as the physical name.
    let first = rig.call("hub_ask", json!({ "from": "robin", "question": "q1" })).unwrap();
    assert_eq!(first["ask"]["asker"].as_str(), Some("dev"), "{first}");
    // A label change before the list and before the close: the old label is
    // now a PREVIOUS label and still reaches it.
    crate::projects::names::rename(&rig.session, "dev", Some("robert")).unwrap();
    let second = rig.call("hub_ask", json!({ "from": "robin", "question": "q2" })).unwrap();
    assert_eq!(second["ask"]["asker"].as_str(), Some("dev"));
    let third = rig.call("hub_ask", json!({ "from": "dev", "question": "q3" })).unwrap();
    assert_eq!(third["ask"]["asker"].as_str(), Some("dev"), "the physical name too");
    let list = rig.call("hub_ask_list", json!({})).unwrap();
    let names = crate::address::Names::from_json(&list["labels"]);
    assert_eq!(names.shown("dev"), "robert", "the list carries the labels: {list}");
    let line = crate::projects::asks::cli::ask_line(&list["asks"][0], &names);
    assert!(line.contains(" robert: q1"), "the CLI shows the asker by its current label: {line}");
    // Withdraw under each of its names; another agent's label is refused.
    let seq = |v: &Value| v["ask"]["seq"].as_i64().unwrap();
    let e = rig.call("hub_ask_withdraw", json!({ "seq": seq(&first), "from": "olive", "why": "x" })).unwrap_err();
    assert!(e.contains("only the asker"), "{e}");
    for (ask, name) in [(&first, "robert"), (&second, "robin"), (&third, "dev")] {
        let w = rig.call("hub_ask_withdraw", json!({ "seq": seq(ask), "from": name, "why": "done" })).unwrap();
        assert_eq!((w["applied"].as_bool(), w["ask"]["state"].as_str()), (Some(true), Some("withdrawn")), "{name}: {w}");
        assert_eq!(crate::address::Names::from_json(&w["labels"]).shown("dev"), "robert", "every ask answer carries the labels: {w}");
    }
    // Every ask answer carries the labels (leader, round 3): the ask itself,
    // an answer, and a refusal, whose CLI line shows the current label.
    assert_eq!(crate::address::Names::from_json(&first["labels"]).shown("dev"), "robin", "{first}");
    let fourth = rig.call("hub_ask", json!({ "from": "robert", "question": "q4" })).unwrap();
    let a = rig.call("hub_ask_answer", json!({ "seq": seq(&fourth), "text": "yes" })).unwrap();
    assert_eq!(crate::address::Names::from_json(&a["labels"]).shown("dev"), "robert", "{a}");
    let refused = rig.call("hub_ask_dismiss", json!({ "seq": seq(&fourth) })).unwrap();
    let said = crate::projects::asks::cli::outcome(&refused).unwrap_err();
    assert!(said.contains(" robert: q4") && said.contains("already answered"), "{said}");
}

/// Board #112 (leader note 15, F4): a project page's post is confirmed with the agents it
/// reaches; `expect_to` makes the server deliver ONLY that set, read by its own resolution at that
/// moment (@all as every managed agent), and otherwise store and type nothing and name the set.
#[test]
fn a_post_with_expect_to_goes_only_to_the_set_the_person_confirmed() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "expect-to");
    let Some(rig) = Rig::start(&server, "expect-to") else { return };
    let before = rig.room_bodies().len();
    let changed = rig.call("hub_post", json!({ "body": "@dev approve the mix", "expect_to": ["dev", "qa"] })).unwrap();
    assert_eq!(changed, json!({ "recipients_changed": ["dev"] }), "a set that differs: refused, naming the server's");
    assert_eq!(rig.room_bodies().len(), before, "nothing stored");
    // An agent added after the confirm: @all now reaches it too, so the old confirmation refuses.
    let qa = rig.ws.join(".tmm/agents/qa");
    std::fs::create_dir_all(&qa).unwrap();
    crate::projects::spawn::LaunchRecipe { backend: "codex", env: &[], cmd: "true", spawned_by: "", team: None, agent_def: "", member: "", from_member: "", input_mode: "" }.write(&qa).unwrap();
    let all = rig.call("hub_post", json!({ "body": "@all stop", "expect_to": ["dev"] })).unwrap();
    assert_eq!(all, json!({ "recipients_changed": ["dev", "qa"] }));
    assert_eq!(rig.room_bodies().len(), before);
    // The same set: delivered as any post.
    let ok = rig.call("hub_post", json!({ "body": "@dev approve the mix", "expect_to": ["dev"] })).unwrap();
    assert!(ok["seq"].as_i64().is_some(), "{ok}");
    assert!(rig.room_bodies().iter().any(|b| b == "@dev approve the mix"));
    assert!(rig.call("hub_post", json!({ "body": "@dev x", "expect_to": "dev" })).is_err(), "a list, or nothing");
}

/// Board #112 round 2 (validator's HOLD at 7124e1f0, F4; leader note 22): the confirmed list IS
/// the route. A live managed `qa` (a `cat` pane that echoes whatever is typed) is NOT in the list,
/// though the body says `@all`: the line, stored and delivered through the one path, reaches the
/// listed `dev` only, and `qa` gets nothing. This is what an agent that appears between the door's
/// comparison and the delivery is: present at the delivery, absent from the confirmation.
#[test]
fn a_confirmed_post_is_delivered_to_its_list_never_to_a_second_reading_of_all() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "expect-route");
    let Some(rig) = Rig::start(&server, "expect-route") else { return };
    let qa = rig.ws.join(".tmm/agents/qa");
    std::fs::create_dir_all(&qa).unwrap();
    crate::projects::spawn::LaunchRecipe { backend: "codex", env: &[], cmd: "cat", spawned_by: "", team: None, agent_def: "", member: "", from_member: "", input_mode: "" }.write(&qa).unwrap();
    crate::tmux::new_named_window(&rig.session, "qa", &rig.ws.to_string_lossy()).unwrap();
    crate::tmux::send_command(&format!("{}:qa", rig.session), "cat").unwrap();
    let room = crate::projects::project_for_session(&rig.session).unwrap().unwrap().room;
    let (msg, found) = super::hub_rpc::post_and_deliver_routed(&rig.session, &room, "human", "@dev route-marker @all", false, Some(vec!["dev".into()])).unwrap();
    assert_eq!(found, ["dev"], "found: only the list");
    assert!(msg["seq"].as_i64().is_some(), "{msg}");
    crate::test_wait::until_saying("dev got it", std::time::Duration::from_millis(10000), || rig.submits("route-marker") == 1, || format!("{:?}", rig.screen()));
    std::thread::sleep(std::time::Duration::from_millis(1500)); // grace: qa must NOT receive it
    let theirs = crate::tmux::capture_pane_plain(&format!("{}:qa", rig.session), Some(200)).unwrap_or_default();
    assert!(!theirs.contains("route-marker"), "never typed into an agent outside the list: {theirs:?}");
    let rows = crate::projects::telemetry::recent_events(&rig.session, 0).into_iter().filter(|e| e.kind == "prompt" && e.text.contains("route-marker")).map(|e| e.window).collect::<Vec<_>>();
    assert!(rows.iter().all(|w| w == "dev"), "delivery rows for the list only: {rows:?}");
    // A name in the list that no live pane holds is reported, not dropped.
    let (gone, _) = super::hub_rpc::post_and_deliver_routed(&rig.session, &room, "human", "@dev @ghost gone-marker", false, Some(vec!["dev".into(), "ghost".into()])).unwrap();
    assert!(gone["offline"].as_array().is_some_and(|o| o.iter().any(|r| r["name"] == "ghost")), "{gone}");
}

/// Board #257 (rulings 257-1 to 257-3): a post the CLIENT names is recorded once and typed once. A second post
/// under that id with the same request answers the first row (`duplicate`) and types nothing; another request
/// under it, or an id outside the door's rule, is refused by name.
#[test]
fn a_post_the_client_named_is_recorded_once_and_typed_once() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "post-id");
    let rig = Rig::start(&server, "post-id").expect("the rig: a private tmux server and its fake agent (a witness that cannot observe fails by name)");
    let post = json!({ "body": "@dev cid-marker", "id": "cid-257-aaaa" });
    let first = rig.call("hub_post", post.clone()).unwrap();
    assert_eq!(first["id"], "cid-257-aaaa", "the client's id is the row's: {first}");
    assert!(first.get("duplicate").is_none(), "{first}");
    crate::test_wait::until_saying("typed once", std::time::Duration::from_millis(10000), || rig.submits("cid-marker") == 1, || format!("{:?}", rig.screen()));
    let prompts = || crate::projects::telemetry::recent_events(&rig.session, 0).into_iter().filter(|e| e.kind == "prompt" && e.text.contains("cid-marker")).count();
    let typed = prompts();
    let again = rig.call("hub_post", post).unwrap();
    assert_eq!((again["duplicate"].as_bool(), &again["seq"], &again["id"]), (Some(true), &first["seq"], &first["id"]), "{again}");
    assert_eq!(rig.room_bodies().iter().filter(|b| b.contains("cid-marker")).count(), 1, "recorded once");
    assert_eq!(prompts(), typed, "the repeat hands nothing to the delivery path");
    let other = rig.call("hub_post", json!({ "body": "@dev cid-marker, edited", "id": "cid-257-aaaa" })).unwrap_err();
    assert!(other.contains("another request"), "{other}");
    for bad in [json!("short"), json!("has space in it"), json!(12345678), json!("x".repeat(65)), json!("12345678"), json!("-12345678"), json!("1".repeat(30)), json!(format!("-{}", "9".repeat(40)))] {
        let e = rig.call("hub_post", json!({ "body": "never stored", "id": bad })).unwrap_err();
        assert!(e.contains("id: 8 to 64"), "{bad}: {e}");
    }
    assert!(!rig.room_bodies().iter().any(|b| b == "never stored"), "a refused id stores nothing");
    let lettered = rig.call("hub_post", json!({ "body": "a lettered id", "id": "1234567a" })).unwrap();
    assert_eq!(lettered["id"], "1234567a", "digits with one letter are an id");
}

/// Board #257 (validator-2 L3, the reviewer's (2)): a repeat is recognised by its id and digest BEFORE anything that
/// reads today's state: the quoted message gone since the first post, the repeat still answers the first row.
#[test]
fn a_repeat_is_recognised_before_the_quote_is_built_again() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "post-id-re");
    let rig = Rig::start(&server, "post-id-re").expect("the rig: a private tmux server and its fake agent (a witness that cannot observe fails by name)");
    let quoted = rig.call("hub_post", json!({ "body": "a line to quote", "from": "dev", "record_only": true })).unwrap();
    let post = json!({ "body": "on it", "re": quoted["id"], "id": "cid-257-rrrr" });
    let first = rig.call("hub_post", post.clone()).unwrap();
    let room = crate::projects::project_for_session(&rig.session).unwrap().unwrap().room;
    crate::projects::rooms::delete_messages(&room, &[quoted["id"].as_str().unwrap().to_string()]).unwrap();
    let again = rig.call("hub_post", post).unwrap();
    assert_eq!((again["duplicate"].as_bool(), &again["id"]), (Some(true), &first["id"]), "{again}");
}

/// Board #257 (validator-2 L3): a confirmed post's repeat after the roster moved answers the first row, never
/// `recipients_changed`: the lookup by id and digest comes before `expect_to` is compared.
#[test]
fn a_repeat_with_expect_to_after_the_roster_moved_answers_the_first_row() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "post-id-to");
    let rig = Rig::start(&server, "post-id-to").expect("the rig: a private tmux server and its fake agent (a witness that cannot observe fails by name)");
    let post = json!({ "body": "@all roster-marker", "expect_to": ["dev"], "id": "cid-257-tttt" });
    let first = rig.call("hub_post", post.clone()).unwrap();
    assert!(first.get("recipients_changed").is_none(), "{first}");
    let qa = rig.ws.join(".tmm/agents/qa");
    std::fs::create_dir_all(&qa).unwrap();
    crate::projects::spawn::LaunchRecipe { backend: "codex", env: &[], cmd: "cat", spawned_by: "", team: None, agent_def: "", member: "", from_member: "", input_mode: "" }.write(&qa).unwrap();
    crate::tmux::new_named_window(&rig.session, "qa", &rig.ws.to_string_lossy()).unwrap();
    let fresh = rig.call("hub_post", json!({ "body": "@all roster-marker", "expect_to": ["dev"] })).unwrap();
    assert!(fresh.get("recipients_changed").is_some(), "the roster did move: a new request is told so: {fresh}");
    let again = rig.call("hub_post", post).unwrap();
    assert_eq!((again["duplicate"].as_bool(), &again["id"]), (Some(true), &first["id"]), "{again}");
}
