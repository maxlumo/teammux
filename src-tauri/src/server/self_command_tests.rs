//! Board #67 (owner 2026-11-07: "you can also compact your own context"; approved 2026-12-03): an agent
//! may schedule a CONTEXT command for ITSELF with `--when-idle`, typed at its own next idle edge through
//! the one deliveries queue. Through the real door (`hub_command`), real tmux panes (`cat`, so what is
//! typed is read back from the pane) and real managed homes. The guard is `delivery::self_command`.

use super::hub_rpc::handle_hub_request;
use super::test_util::req;
use crate::projects::{delivery, telemetry};
use crate::tmux::test_support::{GlobalSocket, PrivateTmux};
use serde_json::json;

/// The workspace; the session ends with the test's private server.
struct Teardown(std::path::PathBuf);
impl Drop for Teardown {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A project with one `cat` window per `(name, backend)` on the test's private server; `None` when it cannot start.
fn rig(server: &PrivateTmux, tag: &str, agents: &[(&str, &str)]) -> Option<(String, Teardown)> {
    crate::projects::tests::use_test_store();
    let session = format!("tmm-67-{tag}-{}", uuid::Uuid::new_v4());
    let ws = crate::config::test_scratch(&format!("tmm-67-{tag}-ws"));
    for (name, backend) in agents {
        let home = ws.join(".tmm/agents").join(name);
        std::fs::create_dir_all(&home).unwrap();
        let cmd = format!("{backend} {name}");
        crate::projects::spawn::LaunchRecipe { backend, env: &[], cmd: &cmd, spawned_by: "", team: None, agent_def: "", member: "", from_member: "", input_mode: "queue" }.write(&home).unwrap();
    }
    let (first, _) = agents[0];
    if server.run(&["new-session", "-d", "-s", &session, "-n", first, "-c", &ws.to_string_lossy(), "cat"]).is_err() {
        eprintln!("no tmux server — skipping");
        let _ = std::fs::remove_dir_all(&ws);
        return None;
    }
    let teardown = Teardown(ws.clone());
    for (name, _) in &agents[1..] {
        server.run(&["new-window", "-d", "-t", &session, "-n", name, "-c", &ws.to_string_lossy(), "cat"]).unwrap();
    }
    crate::projects::adopt(&session, Some(&format!("self-{tag}"))).expect("adopt project");
    Some((session, teardown))
}

fn pane(session: &str, window: &str) -> String {
    crate::test_wait::fenced(&format!("{session}:{window}"));
    crate::tmux::capture_pane_plain(&format!("{session}:{window}"), Some(0)).unwrap_or_default()
}

/// How many times `needle` was typed: `cat` shows each typed line twice (the tty's echo, then its output).
fn typed(text: &str, needle: &str) -> usize {
    text.lines().filter(|l| l.contains(needle)).count() / 2
}

fn command(session: &str, agent: &str, text: &str, from: &str, when_idle: bool) -> Result<serde_json::Value, String> {
    let r = handle_hub_request(&req("hub_command", json!({ "session": session, "agent": agent, "text": text, "from": from, "when_idle": when_idle })), None);
    r.result.ok_or_else(|| r.error.map(|e| e.message).unwrap_or_default())
}

/// The end hook's steps with no reply to post (its order rows are in `delivery/when_idle.rs`): the end fact, then the flush.
fn end_turn(session: &str, window: &str) {
    telemetry::record_notification_with(session, window, "completed", crate::backends::EndQuality::Said);
    delivery::flush(session, window);
}

/// Acceptance 1 and ruling 67-2 (2): from its own BUSY turn, `lead` holds its `/compact`; it is not typed
/// while the turn runs and is typed at the turn's end, alone. From an agent that is ALREADY idle (a
/// detached script that inherited `TMM_AGENT`), the same call is typed now: that is its idle edge. The
/// server decides on the pane's turn facts, never on who called.
#[test]
fn an_agents_own_context_command_waits_for_its_turn_end_or_goes_now_when_idle() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "67-own");
    let Some((s, _t)) = rig(&server, "own", &[("lead", "pi")]) else { return };
    telemetry::record_prompt(&s, "lead", "[tmm chat 2026-12-03 11:00] human: @lead a task");
    let held = command(&s, "lead", "/compact", "lead", true).expect("a context command for itself is accepted");
    assert_eq!(held["sent"], json!([]));
    let id = held["waiting"][0]["id"].as_i64().expect("it prints its waiting id");
    assert_eq!(held["waiting"], json!([{ "agent": "lead", "id": id }]));
    assert!(!pane(&s, "lead").contains("/compact"), "never into the turn that sent it: {:?}", pane(&s, "lead"));
    delivery::flush_idle(&s);
    assert!(!pane(&s, "lead").contains("/compact"), "no other trigger types it mid-turn either");
    end_turn(&s, "lead");
    assert_eq!(typed(&pane(&s, "lead"), "/compact"), 1, "typed once, at the turn's end: {:?}", pane(&s, "lead"));
    // Acceptance 5: it started no turn and fabricated no edge; the agent reads idle.
    assert!(!telemetry::turn_busy(&s, "lead"), "the command is no turn");
    let now = command(&s, "lead", "/compact", "lead", true).expect("idle: accepted");
    assert_eq!((now["sent"].clone(), now["waiting"].clone()), (json!(["lead"]), json!([])), "already idle: typed now");
    assert_eq!(typed(&pane(&s, "lead"), "/compact"), 2);
}

/// Acceptance 2 and 3: without `--when-idle` a self command is refused, busy or idle, and the refusal
/// names the form that works; with it, any command that is not a context command of that backend is
/// refused as before; a backend that declares none (dsh) refuses by name; `all` still skips the sender.
/// Nothing is typed into the sender's pane by any refusal.
#[test]
fn a_self_command_is_refused_unless_it_is_a_context_command_held_for_the_idle_edge() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "67-refuse");
    let Some((s, _t)) = rig(&server, "refuse", &[("lead", "pi"), ("ds", "dsh"), ("dev", "pi"), ("ki", "kiro")]) else { return };
    let form = "tmm send \"@lead /compact\" --when-idle";
    let idle = command(&s, "lead", "/compact", "lead", false).unwrap_err();
    assert!(idle.contains("cannot send a command to itself") && idle.contains(form), "{idle}");
    telemetry::record_prompt(&s, "lead", "[tmm chat 2026-12-03 11:01] human: @lead a task");
    let busy = command(&s, "lead", "/compact", "lead", false).unwrap_err();
    assert_eq!(busy, idle, "refused the same way while busy");
    let other = command(&s, "lead", "/model claude-opus", "lead", true).unwrap_err();
    assert_eq!(other, "'lead' cannot send /model to itself: only its context commands (/compact, /new) can wait for its own idle edge");
    let none = command(&s, "ds", "/new", "ds", true).unwrap_err();
    assert_eq!(none, "'ds' cannot send /new to itself: dsh declares no context command an agent can schedule for itself");
    let kiro = command(&s, "ki", "/compact", "ki", true).unwrap_err();
    assert_eq!(kiro, "'ki' cannot send /compact to itself: kiro declares no context command an agent can schedule for itself", "kiro: none until measured (ruling 67-3)");
    let all = command(&s, "all", "/clear", "lead", false).expect("all reaches the others");
    assert!(!all["sent"].as_array().unwrap().contains(&json!("lead")), "all = everyone but the sender: {all}");
    assert!(!pane(&s, "lead").contains('/'), "nothing typed into the sender: {:?}", pane(&s, "lead"));
    assert!(telemetry::held_rows(&s, "lead").is_empty(), "and nothing held for it");
}

/// Acceptance 4: a line sent before the self command and one sent after it keep #45's order. pi takes a
/// line into a running turn (it is typed at once and its echo joins the turn); the command waits for that
/// turn's end, and the line sent after it waits behind the command: before < /compact < after.
#[test]
fn a_self_command_keeps_its_place_between_earlier_and_later_lines() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "67-order");
    let Some((s, _t)) = rig(&server, "order", &[("lead", "pi")]) else { return };
    let post = |body: &str| handle_hub_request(&req("hub_post", json!({ "session": s, "body": body, "from": "human" })), None).typed();
    telemetry::record_prompt(&s, "lead", "[tmm chat 2026-12-03 11:02] human: @lead a task");
    assert!(post("@lead before").error.is_none());
    let text = pane(&s, "lead");
    let first = text.lines().find(|l| l.contains("lead before")).unwrap_or_else(|| panic!("pi takes it now: {text:?}")).trim().to_string();
    telemetry::record_prompt(&s, "lead", &first);
    command(&s, "lead", "/compact", "lead", true).expect("held");
    assert!(post("@lead after").error.is_none());
    assert!(!pane(&s, "lead").contains("lead after"), "the later line waits behind the held command");
    end_turn(&s, "lead");
    let text = pane(&s, "lead");
    assert!(text.contains("/compact") && !text.contains("lead after"), "the command, alone, at the turn's end: {text:?}");
    delivery::flush(&s, "lead");
    let text = pane(&s, "lead");
    let at = |needle: &str| text.find(needle).unwrap_or_else(|| panic!("{needle} in {text:?}"));
    assert!(at("lead before") < at("/compact") && at("/compact") < at("lead after"), "the order holds: {text:?}");
}

/// Acceptance 5, a clear-type command (ruling 67-1: pi's `/new`): after it is typed the agent reads idle
/// and the next delivery is typed at once, stamped like any delivery; nothing waits behind a reset whose
/// effect pi does not report.
#[test]
fn after_an_agents_own_new_the_next_delivery_is_typed_as_any_delivery() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "67-new");
    let Some((s, _t)) = rig(&server, "new", &[("lead", "pi")]) else { return };
    telemetry::record_prompt(&s, "lead", "[tmm chat 2026-12-03 11:03] human: @lead a task");
    command(&s, "lead", "/new", "lead", true).expect("pi's /new is a context command");
    end_turn(&s, "lead");
    assert_eq!(typed(&pane(&s, "lead"), "/new"), 1, "{:?}", pane(&s, "lead"));
    assert!(!telemetry::turn_busy(&s, "lead"), "the reset is no turn");
    assert!(telemetry::held_rows(&s, "lead").is_empty(), "no effect declared: nothing stays held");
    let r = handle_hub_request(&req("hub_post", json!({ "session": s, "body": "@lead the next brief", "from": "human" })), None).typed();
    assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
    let text = pane(&s, "lead");
    let line = text.lines().find(|l| l.contains("lead the next brief")).unwrap_or_else(|| panic!("typed at once: {text:?}"));
    assert!(line.trim_start().starts_with("[tmm chat ") && line.contains("] human: \u{ff20}lead the next brief"), "stamped as any delivery: {line:?}");
}
