//! Board #263 (ruling 263-1): a post's answer is made when its transaction commits, and its typing runs after the
//! answer has left: the answer carries it (`Typing`, never on the wire), the connection's one tail runs it
//! (`server::answer::send`). Each row posts through the real door (`handle_hub_request`) into fake queue-mode codex
//! agents on a private tmux server (#261's `Rig`), and runs the typing itself by the function the tail runs, so the
//! order between an answer and its typing is the row's own and never a race.
use super::super::posted_tests::Rig;
use crate::server::test_util::req;
use super::*;
use crate::tmux::test_support::{GlobalSocket, PrivateTmux};

/// The offset of `marker` in `agent`'s screen, once every write before this call has been read.
fn at(rig: &Rig, agent: &str, marker: &str) -> usize {
    crate::test_wait::fenced_submitted(&rig.target(agent));
    let screen = rig.screen(agent);
    screen.find(marker).unwrap_or_else(|| panic!("{agent} shows {marker}: {screen}"))
}

/// Ruling 263-1 (8), the deterministic control of order: post A, post B, B's typing run FIRST, then A's. Every pane
/// shows A then B, each once (B's run types the window's held rows in row order, A's among them), and A's run then
/// types nothing.
#[test]
fn a_later_posts_typing_run_first_types_both_in_room_order_and_the_earlier_types_nothing() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "p263-order");
    let rig = Rig::start(&server, "order263", &[("a1", None), ("a2", None)]);
    let mut a = rig.post_unrun(serde_json::json!({ "from": "human", "body": "@a1 @a2 FIRST-263" }));
    let mut b = rig.post_unrun(serde_json::json!({ "from": "lead", "body": "@a1 @a2 SECOND-263" }));
    for agent in ["a1", "a2"] {
        assert_eq!(rig.held(agent).len(), 2, "{agent}: both lines held at the answers, nothing typed yet");
        assert_eq!((rig.submits(agent, "FIRST-263"), rig.submits(agent, "SECOND-263")), (0, 0), "{agent}: the positive control below types into this same pane");
    }
    b.typing.run();
    for agent in ["a1", "a2"] {
        assert!(at(&rig, agent, "FIRST-263") < at(&rig, agent, "SECOND-263"), "{agent}: room order");
        assert_eq!((rig.submits(agent, "FIRST-263"), rig.submits(agent, "SECOND-263")), (1, 1), "{agent}: each once");
        assert!(rig.held(agent).is_empty(), "{agent}");
    }
    a.typing.run();
    for agent in ["a1", "a2"] {
        assert_eq!(rig.submits(agent, "FIRST-263"), 1, "{agent}: A's own run typed nothing more");
    }
}

/// Ruling 263-1 (8): a repeat of the same id (#257) answers `duplicate` with nothing to type.
#[test]
fn a_repeat_of_the_same_id_answers_duplicate_with_nothing_to_type() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "p263-repeat");
    let rig = Rig::start(&server, "repeat263", &[("a1", None)]);
    let post = serde_json::json!({ "from": "human", "body": "@a1 REPEAT-263", "id": "repeat-263-id" });
    let first = rig.post_unrun(post.clone());
    assert!(!first.typing.is_empty(), "the first answer owes a1's line");
    first.typed();
    let again = rig.post_unrun(post);
    assert_eq!(again.result.as_ref().unwrap()["duplicate"], true);
    assert!(again.typing.is_empty(), "a duplicate owes nothing");
    assert_eq!(rig.submits("a1", "REPEAT-263"), 1);
}

/// Ruling 263-1 (5)(a): a plain `/command` sent after a post's answer, the post's typing not yet run, runs that
/// window's held rows first: the pane shows the line, then the command. The post's own run then types nothing.
#[test]
fn a_plain_command_after_an_unrun_post_is_typed_after_its_line() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "p263-command");
    let rig = Rig::start(&server, "command263", &[("a1", None)]);
    let mut post = rig.post_unrun(serde_json::json!({ "from": "human", "body": "@a1 LINE-263" }));
    assert_eq!(rig.held("a1").len(), 1, "the line is held at the answer");
    let r = handle_hub_request(&req("hub_command", serde_json::json!({ "session": rig.session, "agent": "a1", "text": "/cmd263" })), None);
    assert!(r.error.is_none(), "{:?}", r.error.as_ref().map(|e| &e.message));
    assert!(r.typing.is_empty(), "a command owes no typing after its answer");
    assert!(at(&rig, "a1", "LINE-263") < at(&rig, "a1", "/cmd263"), "the line, then the command: {}", rig.screen("a1"));
    post.typing.run();
    assert_eq!(rig.submits("a1", "LINE-263"), 1, "typed once");
}

/// Ruling 263-1 (4), 263-2 (C)(1): the poster's offline notice is deferred with the rows. An agent posts to a live
/// agent and to a declared one with no window: at the answer neither line is in a pane; after the run the live one
/// holds the line once and the poster's pane holds the notice once.
#[test]
fn an_agent_posters_offline_notice_is_typed_after_the_answer() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "p263-notice");
    let rig = Rig::start(&server, "notice263", &[("a1", None), ("a2", None)]);
    let home = rig.ws.join(".tmm/agents/ghost");
    std::fs::create_dir_all(&home).unwrap();
    crate::projects::spawn::LaunchRecipe { backend: "codex", env: &[], cmd: "codex", spawned_by: "", team: None, agent_def: "", member: "", from_member: "", input_mode: "queue" }.write(&home).unwrap();
    let mut r = rig.post_unrun(serde_json::json!({ "from": "a1", "body": "@a2 @ghost NOTICE-263" }));
    assert_eq!(r.result.as_ref().unwrap()["offline"][0]["name"], "ghost", "the answer names the stopped agent");
    // The typed notice's address is the shown form (`＠`), so the count reads the name and its reason.
    let notices = || rig.submits("a1", "ghost (stopped): your message is in the room");
    assert_eq!((notices(), rig.submits("a2", "NOTICE-263")), (0, 0), "nothing typed at the answer");
    r.typing.run();
    assert_eq!((notices(), rig.submits("a2", "NOTICE-263")), (1, 1), "after the run: the notice once, the line once");
}

/// Ruling 263-1 (1): the typing is not on the wire, and running it twice types once.
#[test]
fn an_answer_owing_typing_serialises_as_one_without_and_runs_once() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "p263-wire");
    let rig = Rig::start(&server, "wire263", &[("a1", None)]);
    let mut r = rig.post_unrun(serde_json::json!({ "from": "human", "body": "@a1 WIRE-263" }));
    assert!(!r.typing.is_empty());
    let bare = crate::server::rpc::Response::ok(r.id, r.result.clone().unwrap());
    assert_eq!(serde_json::to_string(&r).unwrap(), serde_json::to_string(&bare).unwrap());
    r.typing.run();
    r.typing.run();
    assert!(r.typing.is_empty());
    assert_eq!(rig.submits("a1", "WIRE-263"), 1, "typed once by two runs");
}

/// Ruling 263-1 (2): the tail queues the answer and then types, and the typing does not depend on the socket: with
/// the channel's receiver gone (a closed connection) the line is still typed.
#[test]
fn the_tail_types_after_the_answer_with_the_socket_gone() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "p263-tail");
    let rig = Rig::start(&server, "tail263", &[("a1", None), ("a2", None)]);
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
    let (open, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let r = rig.post_unrun(serde_json::json!({ "from": "human", "body": "@a1 OPEN-263" }));
    rt.block_on(crate::server::answer::send(&open, "hub_post", "local", std::time::Instant::now(), None, r));
    assert!(matches!(rx.try_recv(), Ok(crate::server::Outbound::Encrypted(_))), "the answer was queued");
    assert_eq!(rig.submits("a1", "OPEN-263"), 1, "the positive control: typed through the tail");
    let (gone, rx) = tokio::sync::mpsc::unbounded_channel();
    drop(rx);
    let r = rig.post_unrun(serde_json::json!({ "from": "human", "body": "@a2 GONE-263" }));
    rt.block_on(crate::server::answer::send(&gone, "hub_post", "local", std::time::Instant::now(), None, r));
    assert_eq!(rig.submits("a2", "GONE-263"), 1, "typed with the socket gone");
}

/// Ruling 263-1 (3): a panic in the typing is said by name, with the session and the windows not reached; the ones
/// before it were typed. And the end of a typing that took a second or more is said (the literal shape).
#[test]
fn the_typing_says_its_panic_and_its_slow_end() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "p263-panic");
    let rig = Rig::start(&server, "panic263", &[("a1", None), ("a2", None), ("a3", None)]);
    let r = rig.post_unrun(serde_json::json!({ "from": "human", "body": "@all PANIC-263" }));
    super::PANIC_AT_STEP.with(|p| p.set(2));
    let mut r = r;
    let line = std::mem::take(&mut r.typing).after_answer("hub_post").expect("a panic is said");
    assert_eq!(line, format!("✗ typing after the answer panicked: hub_post in {}: a test's panic in the typing; not reached: a2 a3", rig.session));
    assert_eq!(rig.submits("a1", "PANIC-263"), 1, "the step before it was typed");
    assert_eq!((rig.held("a2").len(), rig.held("a3").len()), (1, 1), "the rest stay held for the queue's nets");
    let ms = std::time::Duration::from_millis;
    assert_eq!(super::slow_typing("hub_post", ms(999), 3, "a1 a2 a3"), None);
    assert_eq!(super::slow_typing("hub_post", ms(1000), 3, "a1 a2 a3").as_deref(), Some("⏱ slow typing after the answer: hub_post 1000 ms, 3 steps: a1 a2 a3"));
}

/// Ruling 263-1 (7): the test guard. A list dropped unrun fails by name; `leave_held` lets it go; a row already
/// failing is not aborted by it (its own panic is the one reported).
#[test]
fn a_typing_dropped_unrun_fails_by_name_unless_left_held() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "p263-guard");
    let rig = Rig::start(&server, "guard263", &[("a1", None)]);
    let r = rig.post_unrun(serde_json::json!({ "from": "human", "body": "@a1 GUARD-263" }));
    let dropped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || drop(r))).unwrap_err();
    let why = dropped.downcast_ref::<String>().cloned().unwrap_or_default();
    assert!(why.starts_with("board #263: a request's typing was dropped unrun ([\"a1\"])"), "{why}");
    rig.post_unrun(serde_json::json!({ "from": "human", "body": "@a1 LEFT-263" })).left_held();
    let failing = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _unrun = rig.post_unrun(serde_json::json!({ "from": "human", "body": "@a1 FAILING-263" }));
        panic!("the row's own failure");
    }))
    .unwrap_err();
    assert_eq!(failing.downcast_ref::<&str>().copied(), Some("the row's own failure"));
    assert_eq!(["GUARD-263", "LEFT-263", "FAILING-263"].map(|m| rig.submits("a1", m)), [0, 0, 0], "nothing of the three was typed");
    assert_eq!(rig.held("a1").len(), 3);
}

/// Ruling 263-1 (6): the door that collects a request's typing has ONE production caller, the connection, whose
/// tail runs it after the answer; a second caller that dropped the list would answer success and type nothing. The
/// list is opened in one place, the roads that defer are the four RPC roads, and the tail queues the frame before
/// it types. Counted over production code (`spawn_pin_tests::production`, test modules left out).
#[test]
fn the_door_that_owes_typing_has_one_production_caller() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let read = |f: &str| crate::tmux::spawn_pin_tests::production(&std::fs::read_to_string(src.join(f)).unwrap());
    let mut callers = Vec::new();
    let mut stack = vec![src.clone()];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "rs") && !p.to_string_lossy().ends_with("_tests.rs") {
                let text = crate::tmux::spawn_pin_tests::production(&std::fs::read_to_string(&p).unwrap());
                let n = text.matches("handle_hub_request(").count() - text.matches("fn handle_hub_request(").count();
                if n > 0 {
                    callers.push((p.strip_prefix(&src).unwrap().to_string_lossy().to_string(), n));
                }
            }
        }
    }
    assert_eq!(callers, vec![("server/connection.rs".to_string(), 1)], "handle_hub_request's production callers");
    let hub = read("server/hub_rpc.rs");
    assert_eq!(hub.matches("posted::answering(").count(), 1, "the list is opened by handle_hub_request alone");
    let deferring: Vec<usize> = ["server/hub_rpc/posted.rs", "server/hub_rpc.rs", "server/hub_rpc/asks.rs"].iter().map(|f| read(f).matches(".deliver_after_answer(").count()).collect();
    assert_eq!(deferring, vec![1, 1, 1], "post_found (hub_post, board note --notify), issue_brief, an ask's close");
    let tail = read("server/answer.rs");
    let (queued, typed) = (tail.find("out.send(").unwrap(), tail.find("after_answer(").unwrap());
    assert!(queued < typed, "the frame is queued before the typing runs");
    // The method reaches the log only past the empty list's WHOLE early return (rulings 263-2 (B), 263-3 (1)): a list
    // is non-empty only through a deferring arm's literal, so what is logged is never a client's text. The control: the
    // same text with its `return;` taken out fails the predicate.
    let returns_first = |text: &str| {
        let early = "    if typing.is_empty() {\n        return;\n    }\n";
        matches!((text.find(early), text.find("let label = method")), (Some(e), Some(l)) if e < l)
    };
    assert!(returns_first(&tail), "the label is taken only on the non-empty branch");
    assert!(!returns_first(&tail.replacen("        return;\n", "", 1)), "the control: a branch that no longer returns fails");
    // #266's removal list deletes frame_bound's slow-line helpers; the typing's log is permanent and uses none of them
    // but the `slow` call that list names (validator-2, #263).
    for gone in ["method_label", "slow_line", "post_id_of", "SLOW_LABELS", "frame_bound::SLOW"] {
        assert!(!tail.contains(gone), "answer.rs calls #266's temporary {gone}");
    }
}

/// Board #278's burst: five posts to `a1` whose typing has not run, held in room order, then every typing run, the
/// last post's first (ruling 278-1: one run types the window's held rows, the others find nothing). Returns the held
/// rows' lines in room order as typed and the SUBMIT lines the pane shows, the fence's left out.
fn burst(rig: &Rig) -> (Vec<String>, String, Vec<String>) {
    let mut answers: Vec<_> = (1..=5).map(|i| rig.post_unrun(serde_json::json!({ "from": "human", "body": format!("@a1 BURST{i}-278") }))).collect();
    let held = rig.held("a1");
    assert_eq!(held.len(), 5, "five rows held at the answers, nothing typed yet");
    assert!(held.windows(2).all(|w| w[0].id < w[1].id), "the rows are in room order");
    answers.last_mut().unwrap().typing.run();
    for a in &mut answers {
        a.typing.run();
    }
    crate::test_wait::fenced_submitted(&rig.target("a1"));
    let screen = rig.screen("a1");
    let submits = screen.lines().filter(|l| l.starts_with("SUBMIT:") && !l.contains("fence-")).map(|l| l.trim_end().to_string()).collect();
    // A pane is typed `＠` for `@` (a typed line carries no address of its own); the room keeps `@`.
    let typed: Vec<String> = held.iter().map(|r| r.line.replace('@', "＠")).collect();
    for (i, line) in typed.iter().enumerate() {
        assert!(line.ends_with(&format!("human: ＠a1 BURST{}-278", i + 1)), "row {} is post {}: {line}", i + 1, i + 1);
    }
    (typed, screen, submits)
}

/// Board #278 (what #263 changed for a burst), into a CLI that reads a bracketed paste as one prompt, as the real
/// CLIs measured do: ONE submission holding the five lines in room order, joined as `flush_locked` joins a batch (a
/// blank line between lines) and nothing between; each row typed once; the CLI's ONE echo of it settles all five,
/// so nothing is reported.
#[test]
fn a_burst_of_posts_is_one_submission_in_room_order_settled_by_its_one_echo() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "p278-burst");
    let rig = Rig::start_pasting(&server, "burst278", &[("a1", None)]);
    let (lines, screen, submits) = burst(&rig);
    assert_eq!(submits.len(), 1, "ONE submission: {screen}");
    // The pane shows each pasted line break as a line break, so the screen from the SUBMIT to the fence's SUBMIT is
    // the submitted text line for line.
    let from = screen.find("SUBMIT:").unwrap() + "SUBMIT:".len();
    let shown: Vec<&str> = screen[from..].lines().map(str::trim_end).take_while(|l| !l.starts_with("SUBMIT:fence-")).collect();
    let expected = vec![lines[0].as_str(), "", lines[1].as_str(), "", lines[2].as_str(), "", lines[3].as_str(), "", lines[4].as_str()];
    assert_eq!(shown, expected, "the five lines in room order, a blank line between, nothing else: {screen}");
    assert_eq!(rig.pending("a1").len(), 5, "five rows typed, each waiting for its echo");
    // The CLI's prompt hook echoes what it submitted: the text the pane shows.
    assert!(crate::projects::telemetry::record_prompt(&rig.session, "a1", &shown.join("\n")), "the one echo settles the batch");
    assert!(rig.pending("a1").is_empty(), "every row settled by that one echo");
    rig.sweep();
    assert_eq!(rig.reports("a1"), 0, "nothing to report: {:?}", rig.bodies());
}

/// Ruling 278-1's named risk, as a row: the same burst into a CLI that does NOT turn bracketed paste on. tmux's paste
/// sends each line break of the combined text as an Enter, so the five lines arrive as NINE submissions (measured
/// on the draft, 2026-12-11): each line alone, in room order, with an empty submission for each blank separator line.
/// A change to the separator or the paste door shows here.
#[test]
fn a_burst_into_a_cli_without_bracketed_paste_is_split_at_every_line_break() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "p278-split");
    let rig = Rig::start(&server, "split278", &[("a1", None)]);
    let (lines, screen, submits) = burst(&rig);
    assert_eq!(submits.len(), 9, "nine submissions: {screen}");
    let alone = [lines[0].as_str(), "", lines[1].as_str(), "", lines[2].as_str(), "", lines[3].as_str(), "", lines[4].as_str()];
    let expected: Vec<String> = alone.iter().map(|l| format!("SUBMIT:{l}")).collect();
    assert_eq!(submits, expected, "each line alone in room order, an empty submission between: {screen}");
}
