//! Board #288 (ruling 288-2 (2)), through the real `hub_command` RPC on posted_tests' private tmux and fake
//! queue-mode agents: an idle `--when-idle` `/command` whose write BEGAN and failed (its Enter failed: the process's
//! tmux socket pointed at a path that does not exist at the door's `tmux::BEFORE_ENTER` seam). Ruling 288-3: the RPC
//! answers an ERROR, its own `not sent — ` prefix (named limit (e)) and then the window and the unconfirmed line's own
//! sentence, of this command, from its sender, at this request's time; no result lists; no accepted room line; held
//! 0, pending 0; one warn; and the command is never typed again.
use super::super::posted_tests::Rig;
use super::super::*;
use crate::server::test_util::req;
use crate::tmux::test_support::{GlobalSocket, PrivateTmux};

#[test]
fn an_idle_command_whose_write_began_and_failed_answers_unconfirmed_through_the_rpc() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "cu-288");
    let rig = Rig::start(&server, "cmd288", &[("a1", None)]);
    let gone = crate::config::test_scratch("no-such-dir-288").join("sock").display().to_string();
    crate::tmux::BEFORE_ENTER.with(|h| *h.borrow_mut() = Some(Box::new(move || crate::tmux::set_socket(Some(gone)))));
    let clock = || chrono::Local::now().format("%H:%M").to_string();
    let before = clock();
    let answer = handle_hub_request(&req("hub_command", serde_json::json!({ "session": rig.session, "agent": "a1", "text": "/IDLE-288", "when_idle": true, "from": "lead" })), None);
    let after = clock();
    crate::tmux::BEFORE_ENTER.with(|h| *h.borrow_mut() = None);
    scope.set(Some(server.socket().to_string()));
    let said = |when: &str| format!("not sent — a1: [tmm] unconfirmed a1 — no confirmation was seen for lead's message of {when}; it may be waiting in its composer, or the confirmation is late. Look at its pane first; do not resend or press Enter because of this line alone.");
    let error = answer.error.map(|e| e.message).unwrap_or_default();
    assert!(error == said(&before) || error == said(&after), "{error:?}");
    assert!(answer.result.is_none(), "no 'sent' and no 'waiting' list: {:?}", answer.result);
    assert!(rig.bodies().is_empty(), "nothing written to the room: {:?}", rig.bodies());
    assert_eq!((rig.held("a1").len(), rig.pending("a1").len()), (0, 0));
    let warns: Vec<String> = crate::projects::telemetry::recent_events(&rig.session, 0).into_iter().filter(|e| e.kind == "warn").map(|e| e.text).collect();
    assert_eq!(warns, vec!["unconfirmed: /IDLE-288".to_string()]);
    crate::projects::delivery::flush(&rig.session, "a1");
    // Read with no fence: a fence's Enter would submit the text the failed write left in the composer (limit (c)).
    let screen = rig.screen("a1");
    assert!(!screen.contains("SUBMIT:/IDLE-288") && screen.matches("/IDLE-288").count() <= 1, "never submitted, never typed again: {screen}");
}
