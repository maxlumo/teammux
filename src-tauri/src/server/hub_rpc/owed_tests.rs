//! Board #276 (ruling 276-1): no RPC answer waits for a DELIVERY. The six call sites that typed inside their request
//! (the live page's flush and its sweep's notice to a sender; a board note's notice, the review notice, the change
//! notice, `--notify`'s notice) owe their typing to #263's list, run by the connection's tail after the answer. Each
//! row calls the real door (`handle_hub_request`) into posted_tests' fake queue-mode codex agents on a private tmux
//! server, reads the panes at the answer (nothing typed) and after the typing runs (each line once). ORDER, never a time.
use super::super::posted_tests::Rig;
use crate::server::test_util::req;
use super::*;
use crate::tmux::test_support::{GlobalSocket, PrivateTmux};

/// `method` through the door this rig's session, its answer as it leaves (its typing not run).
fn call(rig: &Rig, method: &str, p: serde_json::Value) -> crate::server::rpc::Response {
    let mut p = p;
    p["session"] = rig.session.clone().into();
    let r = handle_hub_request(&req(method, p), None);
    assert!(r.error.is_none(), "{method}: {:?}", r.error.as_ref().map(|e| &e.message));
    r
}

/// An issue assigned to `a1`, filed by `a2`, its id.
fn issue(rig: &Rig) -> i64 {
    let r = call(rig, "hub_board_save", serde_json::json!({ "title": "t276", "assignee": "a1", "who": "a2" })).typed();
    r.result.as_ref().and_then(|v| v["id"].as_i64()).expect("the issue's id")
}

/// The live page's read with three windows holding a row whose typing never ran: nothing typed at its answer (on
/// main the read typed all three before it answered: 247 ms a window, #276 note 3); each typed once after.
#[test]
fn the_live_read_answers_before_its_flush_and_the_flush_still_types_each_held_row_once() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "p276-read");
    let rig = Rig::start(&server, "read276", &[("a1", None), ("a2", None), ("a3", None)]);
    rig.post_unrun(serde_json::json!({ "from": "human", "body": "@a1 @a2 @a3 NET-276" })).left_held();
    let read = call(&rig, "hub_activity", serde_json::json!({}));
    for a in ["a1", "a2", "a3"] {
        assert_eq!(rig.submits(a, "NET-276"), 0, "{a}: nothing typed at the read's answer");
    }
    read.typed();
    for a in ["a1", "a2", "a3"] {
        assert_eq!(rig.submits(a, "NET-276"), 1, "{a}: the read's flush typed it once");
    }
}

/// Ruling 276-1 (2): a read with nothing held owes nothing, so a poll starts no typing.
#[test]
fn a_live_read_with_nothing_held_owes_no_typing() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "p276-none");
    let rig = Rig::start(&server, "none276", &[("a1", None)]);
    let read = call(&rig, "hub_activity", serde_json::json!({}));
    assert!(read.typing.is_empty(), "nothing held: nothing owed");
    // A page further back is no live read: it owes nothing either, even with a row held.
    rig.post_unrun(serde_json::json!({ "from": "human", "body": "@a1 BACK-276" })).left_held();
    let back = call(&rig, "hub_activity", serde_json::json!({ "before_ts": 1 }));
    assert!(back.typing.is_empty(), "a walk back through history owes no flush");
    call(&rig, "hub_activity", serde_json::json!({})).typed();
}

/// The board's own notices: a note's notice to assignee and reporter, the review notice to the reporter, and the
/// change notice to the assignee, each typed after its answer, once.
#[test]
fn the_boards_notices_are_typed_after_their_answers() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "p276-board");
    let rig = Rig::start(&server, "board276", &[("a1", None), ("a2", None)]);
    let id = issue(&rig);
    let note = call(&rig, "hub_board_note", serde_json::json!({ "id": id, "body": "NOTE-276", "who": "lead" }));
    assert_eq!((rig.submits("a1", "NOTE-276"), rig.submits("a2", "NOTE-276")), (0, 0), "the note's answer: nothing typed");
    note.typed();
    assert_eq!((rig.submits("a1", "NOTE-276"), rig.submits("a2", "NOTE-276")), (1, 1), "then assignee and reporter once each");
    let review = call(&rig, "hub_board_save", serde_json::json!({ "id": id, "status": "review", "who": "a1" }));
    assert_eq!(rig.submits("a2", "review"), 0, "the review notice: nothing typed at the answer");
    review.typed();
    assert_eq!(rig.submits("a2", "review"), 1, "then the reporter once");
    let change = call(&rig, "hub_board_save", serde_json::json!({ "id": id, "status": "doing", "who": "lead" }));
    assert_eq!(rig.submits("a1", "review → doing"), 0, "the change notice: nothing typed at the answer");
    change.typed();
    assert_eq!(rig.submits("a1", "review → doing"), 1, "then the assignee once");
}

/// `--notify`'s answer names the targets whose live pane was found at the answer, with nothing typed then; each
/// notice is typed once after (ruling 276-1 (6): the field says what was DONE, found and queued).
#[test]
fn a_notify_answer_names_what_it_found_and_the_notice_follows() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "p276-notify");
    let rig = Rig::start(&server, "notify276", &[("a1", None), ("a2", None), ("a3", None)]);
    let id = issue(&rig);
    let r = call(&rig, "hub_board_note", serde_json::json!({ "id": id, "body": "NOTIFY-276", "who": "lead", "notify": ["a3"] }));
    let answer = r.result.clone().unwrap();
    assert_eq!(answer["notice"], serde_json::json!({ "targets": ["a1", "a2"], "attempted": ["a1", "a2"] }), "{answer}");
    assert_eq!(answer["announce"]["attempted"], serde_json::json!(["a3"]), "{answer}");
    for a in ["a1", "a2", "a3"] {
        assert_eq!(rig.submits(a, "NOTIFY-276"), 0, "{a}: nothing typed at the answer");
    }
    r.typed();
    for a in ["a1", "a2", "a3"] {
        assert_eq!(rig.submits(a, "NOTIFY-276"), 1, "{a}: once, after the answer");
    }
}

/// The sweep's notice to an agent sender: the capture tick types it at once, the live read owes it; both from the
/// one decision (`delivery::sweep_unconfirmed`'s pairs, ruling 271-3 kept).
#[test]
fn the_sweeps_notice_is_typed_by_the_tick_at_once_and_owed_by_the_read() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "p276-sweep");
    let rig = Rig::start(&server, "sweep276", &[("a1", None), ("a2", None)]);
    let unconfirmed = |a: &str| {
        crate::test_wait::fenced_submitted(&rig.target(a));
        rig.screen(a).lines().filter(|l| l.starts_with("SUBMIT:") && l.contains("[reply] unconfirmed")).count()
    };
    rig.post(serde_json::json!({ "from": "a1", "body": "@a2 TICK-276" }));
    rig.sweep();
    assert_eq!(unconfirmed("a1"), 1, "the tick: typed at once");
    rig.post(serde_json::json!({ "from": "a1", "body": "@a2 READ-276" }));
    crate::projects::telemetry::backdate_deliveries_for_test(&rig.session, 50);
    let read = call(&rig, "hub_activity", serde_json::json!({}));
    assert_eq!(unconfirmed("a1"), 1, "the read's answer: its notice not typed yet");
    read.typed();
    assert_eq!(unconfirmed("a1"), 2, "then once");
}

/// A panic in a Notice step leaves the steps after it unreached and says so by name: the read's flush named, so a
/// lost net is seen (ruling 276-1, named limit (a): a notice is not a row; the next read owes the flush again).
#[test]
fn a_panic_in_a_notice_step_names_the_flush_it_did_not_reach() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "p276-panic");
    let rig = Rig::start(&server, "panic276", &[("a1", None), ("a2", None)]);
    rig.post(serde_json::json!({ "from": "a1", "body": "@a2 LATE-276" }));
    crate::projects::telemetry::backdate_deliveries_for_test(&rig.session, 50);
    rig.post_unrun(serde_json::json!({ "from": "human", "body": "@a2 HELD-276" })).left_held();
    let read = call(&rig, "hub_activity", serde_json::json!({}));
    PANIC_AT_STEP.with(|p| p.set(1));
    let line = std::mem::take(&mut { read }.typing).after_answer("hub_activity").expect("the panic is said");
    PANIC_AT_STEP.with(|p| p.set(0));
    assert!(line.starts_with("✗ typing after the answer panicked: hub_activity in "), "{line}");
    assert!(line.ends_with("not reached: a1 (the held windows)"), "the notice and the flush named: {line}");
    assert_eq!(rig.submits("a2", "HELD-276"), 0, "the flush did not run");
    call(&rig, "hub_activity", serde_json::json!({})).typed();
    assert_eq!(rig.submits("a2", "HELD-276"), 1, "the next read owes it again and types it once");
}

/// The feed's "undelivered (… removed or replaced)" rows of `window`, the bound door's word for a refused line.
fn refused(rig: &Rig, window: &str) -> usize {
    crate::projects::telemetry::recent_events(&rig.session, 0).into_iter().filter(|e| e.window == window && e.kind == "warn" && e.text.contains("removed or replaced")).count()
}

/// Ruling 276-2 (amended): a notice is owed to the AGENT found at its answer, its lifetime, never to a name or a pane
/// position. validator-2's witness on 8244dfb6, as a row: a note's notices owed to a1 and a2; a1's pane and home are
/// replaced by a new a1 on the SAME window and pane index (the precondition: the target string is the same, so a cure
/// by comparing targets is red here); the new a1's own line arrives first (the positive control); then the step runs:
/// the new a1 gets nothing of the old notice and the feed says it was refused, and a2 (unchanged) gets it once.
#[test]
fn a_board_notice_owed_to_a_replaced_agent_is_refused_and_never_typed_into_its_successor() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "p276-bound");
    let rig = Rig::start(&server, "bound276", &[("a1", None), ("a2", None)]);
    let id = issue(&rig);
    let note = call(&rig, "hub_board_note", serde_json::json!({ "id": id, "body": "BOUND-276", "who": "lead" }));
    let before = crate::projects::delivery::agent_target(&rig.session, "a1").expect("a1's pane");
    rig.replace(&server, "a1");
    assert_eq!(crate::projects::delivery::agent_target(&rig.session, "a1").as_deref(), Some(before.as_str()), "the successor stands at the same target");
    rig.post(serde_json::json!({ "from": "human", "body": "@a1 OWN-276" }));
    assert_eq!(rig.submits("a1", "OWN-276"), 1, "the successor takes a line of its own");
    note.typed();
    assert_eq!(rig.submits("a1", "BOUND-276"), 0, "the successor gets nothing of the old notice");
    assert_eq!(refused(&rig, "a1"), 1, "the bound door said it was refused");
    assert_eq!(rig.submits("a2", "BOUND-276"), 1, "the unchanged reporter gets it once");
}

/// The same for the sweep's notice to a sender, which goes through the same step.
#[test]
fn the_sweeps_notice_owed_to_a_replaced_sender_is_refused() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "p276-bsweep");
    let rig = Rig::start(&server, "bsweep276", &[("a1", None), ("a2", None)]);
    rig.post(serde_json::json!({ "from": "a1", "body": "@a2 SWEPT-276" }));
    crate::projects::telemetry::backdate_deliveries_for_test(&rig.session, 50);
    let read = call(&rig, "hub_activity", serde_json::json!({}));
    let before = crate::projects::delivery::agent_target(&rig.session, "a1").expect("a1's pane");
    rig.replace(&server, "a1");
    assert_eq!(crate::projects::delivery::agent_target(&rig.session, "a1").as_deref(), Some(before.as_str()), "the successor stands at the same target");
    rig.post(serde_json::json!({ "from": "human", "body": "@a1 OWN2-276" }));
    assert_eq!(rig.submits("a1", "OWN2-276"), 1, "the successor takes a line of its own");
    read.typed();
    crate::test_wait::fenced_submitted(&rig.target("a1"));
    assert!(!rig.screen("a1").contains("[reply] unconfirmed"), "the successor gets nothing of the old notice: {}", rig.screen("a1"));
    assert_eq!(refused(&rig, "a1"), 1, "the bound door said it was refused");
}
