//! Board #267: every road that records a message and then types it holds its lines in the transaction that records
//! the message (the #261 mechanism: `posted::prepare`, `Held::lines` inside the road's own store step,
//! `Held::deliver` after it). Measured on main 7620fe52 (#267 note 4): a stop between a road's record and its typing
//! left the message in the room, nothing typed and nothing said. Each row goes through the road's real door on a
//! private tmux with posted_tests' fake queue-mode codex agents; the stop is the one seam in `Held::deliver`
//! (`posted::STOP_AFTER_RECORD`), the restart the start's own recovery (`Rig::restart`).

use super::posted_tests::Rig;
use super::*;
use crate::tmux::test_support::{GlobalSocket, PrivateTmux};

/// Every held deliveries row INSERT is rejected (a TEMP trigger on the test store's connection; the suite is
/// sequential), the rest of the store stays up: a road's transaction then fails whole. Dropped on drop.
struct HeldInsertsRejected;
impl HeldInsertsRejected {
    fn now() -> HeldInsertsRejected {
        crate::projects::restore_hold::with_store_for_test(|s| s.exec_test_sql("CREATE TEMP TRIGGER no_held_rows_267 BEFORE INSERT ON deliveries WHEN NEW.held = 1 BEGIN SELECT RAISE(ABORT, 'the held row cannot be stored'); END;")).unwrap();
        HeldInsertsRejected
    }
}
impl Drop for HeldInsertsRejected {
    fn drop(&mut self) {
        let _ = crate::projects::restore_hold::with_store_for_test(|s| s.exec_test_sql("DROP TRIGGER IF EXISTS no_held_rows_267;"));
    }
}

/// The lines `agent` submitted that hold `marker`, each with its stamp cut (`[tmm chat <stamp>] ` → `[tmm chat] `).
fn typed_lines(rig: &Rig, agent: &str, marker: &str) -> Vec<String> {
    rig.submits(agent, marker);
    rig.screen(agent)
        .lines()
        .filter_map(|l| l.trim_end().strip_prefix("SUBMIT:"))
        .filter(|l| l.contains(marker))
        .map(|l| match l.strip_prefix("[tmm chat ").and_then(|r| r.split_once("] ")) {
            Some((_, rest)) => format!("[tmm chat] {rest}"),
            None => l.to_string(),
        })
        .collect()
}

/// Empties `posted::BEFORE_RECORD` on drop, so a row that fails leaves no hook for the next test's post.
struct SlotCleared;
impl Drop for SlotCleared {
    fn drop(&mut self) {
        posted::BEFORE_RECORD.lock().unwrap().take();
    }
}

fn due_wake(rig: &Rig, body: &str) -> crate::projects::store::Wake {
    crate::projects::wakes::schedule(&rig.session, "lead", body, crate::projects::now() as i64).unwrap()
}

fn pending_wakes(rig: &Rig) -> usize {
    crate::projects::wakes::pending(Some(&rig.session)).len()
}

/// ROAD 5, the stop after the wake's transaction (its claim, its room line and its held rows). Red on the parent: the
/// line was typed with nothing durable before it, so a stop there left it with no row (#267 note 4: typed 0, said 0).
#[test]
fn a_stop_after_a_fired_wakes_transaction_types_it_once_after_the_restart() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r267-wake");
    let rig = Rig::start(&server, "wake", &[("lead", None), ("a1", None)]);
    let w = due_wake(&rig, "@a1 WAKE-267");
    posted::STOP_AFTER_RECORD.with(|s| s.set(true));
    let in_store = crate::tmux::CALLS_IN_STORE.load(std::sync::atomic::Ordering::SeqCst);
    fire_wake(w.id);
    assert_eq!(crate::tmux::CALLS_IN_STORE.load(std::sync::atomic::Ordering::SeqCst), in_store, "no tmux command while the wake held the store");
    assert_eq!(pending_wakes(&rig), 0, "claimed");
    assert!(rig.bodies().iter().any(|b| b == "[wake] @a1 WAKE-267"), "its room line");
    assert_eq!(rig.held("a1").len(), 1, "the line is a held row from the wake's own transaction");
    assert_eq!(rig.submits("a1", "WAKE-267"), 0, "nothing typed before the stop");
    rig.restart();
    rig.restart();
    assert_eq!(rig.submits("a1", "WAKE-267"), 1, "typed once after the restart, not again by a second");
    rig.echo("a1");
    rig.sweep();
    assert_eq!(rig.reports("a1"), 0, "{:?}", rig.bodies());
}

/// ROAD 5 with no stop: a wake to `@all` reaches its own sender too (#275) and every line is main's, byte for byte
/// past the stamp (the literal is what main 7620fe52 typed in this row, its `@` shown as `＠`).
#[test]
fn a_fired_wake_to_all_is_typed_as_on_main_its_sender_included() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r267-wakeall");
    let rig = Rig::start(&server, "wakeall", &[("lead", None), ("a1", None)]);
    let w = due_wake(&rig, "@all ALL-267");
    fire_wake(w.id);
    for a in ["lead", "a1"] {
        assert_eq!(typed_lines(&rig, a, "ALL-267"), ["[tmm chat] lead: [wake] ＠all ALL-267"], "{a}");
        assert!(rig.held(a).is_empty(), "{a}");
    }
}

/// ROAD 5, all or none: the held row cannot be stored, so the claim and the room line roll back with it: the wake is
/// still due, nothing is in the room, nothing typed; with the store well again the next try fires it once.
#[test]
fn a_wake_whose_held_row_cannot_be_stored_stays_due_and_fires_once_later() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r267-wakefail");
    let rig = Rig::start(&server, "wakefail", &[("lead", None), ("a1", None)]);
    let w = due_wake(&rig, "@a1 FAIL-267");
    {
        let _rejected = HeldInsertsRejected::now();
        fire_wake(w.id);
    }
    assert_eq!(pending_wakes(&rig), 1, "still due");
    assert!(!rig.bodies().iter().any(|b| b.contains("FAIL-267")), "no room line");
    assert!(rig.pending("a1").is_empty() && rig.held("a1").is_empty(), "no row");
    assert_eq!(rig.submits("a1", "FAIL-267"), 0);
    fire_wake(w.id);
    assert_eq!((pending_wakes(&rig), rig.submits("a1", "FAIL-267")), (0, 1), "fired once");
}

/// ROAD 5, what is compared inside the transaction (ruling 267-1 (C)): the wake's session moves (a rename) after its
/// recipients were resolved and before the claim. The transaction rolls back and the wake stays due, so nothing is
/// typed into the old session; the next try (the sleeper's, 5 s after a fire that left it pending) fires it once,
/// into the session it now names.
#[test]
fn a_wake_moved_to_another_session_while_it_fires_rolls_back_and_fires_once_into_the_new_one() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r267-wakemove");
    let old = Rig::start(&server, "wakeold", &[("lead", None), ("a1", None)]);
    let new = Rig::start(&server, "wakenew", &[("lead", None), ("a1", None)]);
    let w = due_wake(&old, "@a1 MOVE-267");
    let (id, to) = (w.id, new.session.clone());
    assert!(posted::BEFORE_RECORD.lock().unwrap().is_none(), "the process-wide slot is free");
    let _slot = SlotCleared;
    *posted::BEFORE_RECORD.lock().unwrap() = Some(Box::new(move || {
        crate::projects::restore_hold::with_store_for_test(|s| s.exec_test_sql(&format!("UPDATE wakes SET session = '{to}' WHERE id = {id};"))).unwrap();
    }));
    fire_wake(w.id);
    assert_eq!(pending_wakes(&new), 1, "rolled back: still due, now in the new session");
    assert!(!old.bodies().iter().chain(new.bodies().iter()).any(|b| b.contains("MOVE-267")), "no room line in either");
    fire_wake(w.id);
    assert_eq!((old.submits("a1", "MOVE-267"), new.submits("a1", "MOVE-267")), (0, 1), "typed once, into the new session");
    assert_eq!(pending_wakes(&new), 0);
}

fn call(rig: &Rig, method: &str, mut p: serde_json::Value) -> Result<serde_json::Value, String> {
    p["session"] = rig.session.clone().into();
    // The typing run as the connection's tail runs it, after the answer (board #263).
    let r = handle_hub_request(&super::super::test_util::req(method, p), None).typed();
    match r.error {
        Some(e) => Err(e.message),
        None => Ok(r.result.unwrap()),
    }
}

/// An open ask from `asker` with one option, `A`, whose label carries `marker`; its seq.
fn open_ask(rig: &Rig, asker: &str, marker: &str) -> i64 {
    let r = call(rig, "hub_ask", serde_json::json!({ "from": asker, "question": "go?", "options": [{ "key": "A", "label": marker }] })).unwrap();
    r["ask"]["seq"].as_i64().unwrap()
}

/// ROAD 4, the stop after the close's transaction (the closing message, the ask's state and the asker's held row),
/// for an answer, a dismissal and a skip (#298). Red on the parent: no row stood between the close and the typing (#267 note 4).
/// A repeat after the restart is refused (`applied` false) and holds nothing.
#[test]
fn a_stop_after_an_asks_close_types_its_line_once_after_the_restart() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r267-ask");
    let rig = Rig::start(&server, "ask", &[("a1", None)]);
    for (method, marker, said) in [("hub_ask_answer", "ANS-267", "ANS-267"), ("hub_ask_dismiss", "DIS-267", "dismissed: I will not answer this"), ("hub_ask_skip", "SKIP-298", "skipped: no answer needed")] {
        let seq = open_ask(&rig, "a1", marker);
        let p = if method == "hub_ask_answer" { serde_json::json!({ "seq": seq, "option": "A" }) } else { serde_json::json!({ "seq": seq }) };
        posted::STOP_AFTER_RECORD.with(|s| s.set(true));
        let in_store = crate::tmux::CALLS_IN_STORE.load(std::sync::atomic::Ordering::SeqCst);
        let r = call(&rig, method, p.clone()).unwrap();
        assert_eq!(crate::tmux::CALLS_IN_STORE.load(std::sync::atomic::Ordering::SeqCst), in_store, "{method}: no tmux command while the close held the store");
        assert_eq!(r["applied"].as_bool(), Some(true), "{method}: {r}");
        let closing = crate::projects::asks::get(seq).unwrap().unwrap().closed_seq.expect("closed");
        let id = crate::projects::rooms::message_by_ref(&rig.room, &closing.to_string()).unwrap()["id"].as_str().unwrap().to_string();
        let held = rig.held("a1");
        assert_eq!(held.iter().map(|h| h.msg_id.as_str()).collect::<Vec<_>>(), [id.as_str()], "{method}: the asker's row, from the close's own transaction");
        assert_eq!(rig.submits("a1", said), 0, "{method}: nothing typed before the stop");
        rig.restart();
        rig.restart();
        assert_eq!(rig.submits("a1", said), 1, "{method}: typed once after the restart");
        rig.echo("a1");
        let again = call(&rig, method, p).unwrap();
        assert_eq!((again["applied"].as_bool(), rig.held("a1").len(), rig.pending("a1").len()), (Some(false), 0, 0), "{method}: a repeat is refused and holds nothing");
        assert_eq!(rig.submits("a1", said), 1, "{method}: and types nothing");
    }
    rig.sweep();
    assert_eq!(rig.reports("a1"), 0, "{:?}", rig.bodies());
}

/// ROAD 4 with no stop: an idle asker gets main's line (the literal is what main 7620fe52 typed in this row); a BUSY
/// asker's line is held, and the ask's delivery word is `found` for it, as main wrote it (ruling 267-1 (D)).
#[test]
fn an_asks_answer_is_typed_as_on_main_and_a_busy_askers_line_is_held_with_the_word_found() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r267-askword");
    let rig = Rig::start(&server, "askword", &[("a1", None), ("a2", None)]);
    let seq = open_ask(&rig, "a1", "IDLE-267");
    let r = call(&rig, "hub_ask_answer", serde_json::json!({ "seq": seq, "option": "A" })).unwrap();
    assert_eq!(r["ask"]["delivery"].as_str(), Some("found"), "{r}");
    let typed = typed_lines(&rig, "a1", "IDLE-267");
    assert_eq!(typed.len(), 1, "{typed:?}");
    assert!(typed[0].starts_with("[tmm chat] human: ＠a1 [re a1 ") && typed[0].ends_with(": 「＠human [ask] go?」] A · IDLE-267"), "{typed:?}");
    let seq = open_ask(&rig, "a2", "BUSY-267");
    crate::projects::telemetry::record_prompt(&rig.session, "a2", "[tmm chat 2026-12-11 09:00] lead: @a2 a long task");
    assert!(crate::projects::telemetry::turn_busy(&rig.session, "a2"), "a2's turn runs");
    let r = call(&rig, "hub_ask_answer", serde_json::json!({ "seq": seq, "option": "A" })).unwrap();
    assert_eq!((r["ask"]["delivery"].as_str(), rig.held("a2").len(), rig.submits("a2", "BUSY-267")), (Some("found"), 1, 0), "held for the busy asker, said found: {r}");
}

/// ROAD 4, all or none: the asker's held row cannot be stored, so the close rolls back whole: the ask is still open,
/// no closing message, no row; the person's next answer applies and is typed once.
#[test]
fn an_asks_close_whose_held_row_cannot_be_stored_leaves_the_ask_open() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r267-askfail");
    let rig = Rig::start(&server, "askfail", &[("a1", None)]);
    let seq = open_ask(&rig, "a1", "AFAIL-267");
    let before = rig.bodies().len();
    {
        let _rejected = HeldInsertsRejected::now();
        assert!(call(&rig, "hub_ask_answer", serde_json::json!({ "seq": seq, "option": "A" })).is_err(), "refused");
    }
    let a = crate::projects::asks::get(seq).unwrap().unwrap();
    assert_eq!((a.state.as_str(), a.closed_seq, rig.bodies().len(), rig.pending("a1").len() + rig.held("a1").len()), ("open", None, before, 0), "nothing stored");
    let r = call(&rig, "hub_ask_answer", serde_json::json!({ "seq": seq, "option": "A" })).unwrap();
    assert_eq!((r["applied"].as_bool(), rig.submits("a1", "AFAIL-267")), (Some(true), 1), "{r}");
}

/// A board save that assigns a new issue titled `title` to `name` as `lead` and hands it off; the answer.
fn assign(rig: &Rig, title: &str, name: &str) -> Result<serde_json::Value, String> {
    call(rig, "hub_board_save", serde_json::json!({ "title": title, "assignee": name, "who": "lead", "dispatch": true }))
}

fn handoffs(rig: &Rig, id: i64, name: &str) -> Option<i64> {
    crate::projects::restore_hold::with_store_for_test(|s| s.issue_handoff_last(&rig.session, id, name)).unwrap()
}

/// ROAD 3, the stop after the hand-off's transaction (the brief, the hand-off fact and its recipient's held row).
/// Red on the parent: no row stood between the brief and its typing (#267 note 4).
#[test]
fn a_stop_after_a_hand_offs_transaction_types_its_brief_once_after_the_restart() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r267-brief");
    let rig = Rig::start(&server, "brief", &[("lead", None), ("a1", None)]);
    posted::STOP_AFTER_RECORD.with(|s| s.set(true));
    let in_store = crate::tmux::CALLS_IN_STORE.load(std::sync::atomic::Ordering::SeqCst);
    let r = assign(&rig, "BRIEF-267", "a1").unwrap();
    assert_eq!(crate::tmux::CALLS_IN_STORE.load(std::sync::atomic::Ordering::SeqCst), in_store, "no tmux command while the hand-off held the store");
    assert_eq!(r["dispatch"].as_str(), Some("sent"), "{r}");
    let id = r["id"].as_i64().unwrap();
    assert!(handoffs(&rig, id, "a1").is_some(), "the hand-off fact");
    assert_eq!(rig.held("a1").len(), 1, "the brief is a held row from the hand-off's own transaction");
    assert_eq!(rig.submits("a1", "BRIEF-267"), 0, "nothing typed before the stop");
    rig.restart();
    rig.restart();
    assert_eq!(rig.submits("a1", "BRIEF-267"), 1, "typed once after the restart");
    rig.echo("a1");
    rig.sweep();
    assert_eq!(rig.reports("a1"), 0, "{:?}", rig.bodies());
}

/// ROAD 3 with no stop: the brief an idle assignee gets is main's (the literal is what main 7620fe52 typed in this
/// row); an issue that is not there stores nothing and holds nothing.
#[test]
fn a_brief_is_typed_as_on_main_and_a_missing_issue_holds_nothing() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r267-briefmain");
    let rig = Rig::start(&server, "briefmain", &[("lead", None), ("a1", None)]);
    let r = assign(&rig, "MAIN-267", "a1").unwrap();
    let id = r["id"].as_i64().unwrap();
    let take = format!("Please `tmm board take {id}` to start, note findings on it, move to review when done.");
    let typed = typed_lines(&rig, "a1", "MAIN-267");
    assert_eq!(typed, [format!("[tmm chat] lead: ＠a1 [board #{id}] lead assigned this to you: MAIN-267.")], "{typed:?}");
    assert_eq!(rig.submits("a1", &take), 1, "its second line");
    assert_eq!(issue_brief(&rig.session, &rig.room, "lead", "a1", id + 100).unwrap(), None);
    assert!(rig.held("a1").is_empty() && handoffs(&rig, id + 100, "a1").is_none(), "no issue: no message, no row");
}

/// ROAD 3, all or none: the brief's held row cannot be stored, so the brief and the hand-off fact roll back with it:
/// the save is said `failed`, no brief, no fact (so the next hand-off is the whole brief again), nothing typed.
#[test]
fn a_hand_off_whose_held_row_cannot_be_stored_stores_neither_brief_nor_fact() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r267-brieffail");
    let rig = Rig::start(&server, "brieffail", &[("lead", None), ("a1", None)]);
    let r = {
        let _rejected = HeldInsertsRejected::now();
        assign(&rig, "BFAIL-267", "a1").unwrap()
    };
    let id = r["id"].as_i64().unwrap();
    assert_eq!(r["dispatch"].as_str(), Some("failed"), "{r}");
    assert!(!rig.bodies().iter().any(|b| b.contains("assigned this to you: BFAIL-267")), "no brief (the save's own `[tmm] assigned` record stays): {:?}", rig.bodies());
    assert_eq!((handoffs(&rig, id, "a1"), rig.pending("a1").len() + rig.held("a1").len(), rig.submits("a1", "BFAIL-267")), (None, 0, 0), "no fact, no row, nothing typed");
}

/// A note on a new issue by `lead`, announced with `--notify` to `to`; the answer.
fn notify(rig: &Rig, body: &str, to: &[&str]) -> Result<serde_json::Value, String> {
    let id = call(rig, "hub_board_save", serde_json::json!({ "title": "noted", "who": "lead" }))?["id"].as_i64().unwrap();
    call(rig, "hub_board_note", serde_json::json!({ "id": id, "who": "lead", "body": body, "notify": to }))
}

/// ROAD 2, the stop after the announcement's transaction (its room line and its recipients' held rows). Red on the
/// parent: no row stood between the line and its typing (#267 note 4). The answer still says what was attempted.
#[test]
fn a_stop_after_a_notified_notes_transaction_types_it_once_after_the_restart() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r267-note");
    let rig = Rig::start(&server, "note", &[("lead", None), ("a1", None), ("a2", None)]);
    posted::STOP_AFTER_RECORD.with(|s| s.set(true));
    let in_store = crate::tmux::CALLS_IN_STORE.load(std::sync::atomic::Ordering::SeqCst);
    let r = notify(&rig, "NOTE-267", &["a1", "a2"]).unwrap();
    assert_eq!(crate::tmux::CALLS_IN_STORE.load(std::sync::atomic::Ordering::SeqCst), in_store, "no tmux command while the post held the store");
    assert_eq!(r["room"]["state"].as_str(), Some("recorded"), "{r}");
    for a in ["a1", "a2"] {
        assert_eq!(rig.held(a).len(), 1, "{a}: a held row from the announcement's own transaction");
        assert_eq!(rig.submits(a, "NOTE-267"), 0, "{a}: nothing typed before the stop");
    }
    rig.restart();
    rig.restart();
    for a in ["a1", "a2"] {
        assert_eq!(rig.submits(a, "NOTE-267"), 1, "{a}: typed once after the restart");
        rig.echo(a);
    }
    rig.sweep();
    assert_eq!((rig.reports("a1"), rig.reports("a2")), (0, 0), "{:?}", rig.bodies());
}

/// ROAD 2 with no stop: the announcement an idle recipient gets is main's (the literal is what main 7620fe52 typed in
/// this row); the answer names the pane found as `attempted` and records the person, who has none, as on main.
#[test]
fn a_notified_note_is_typed_as_on_main_and_its_answer_says_what_was_attempted() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r267-notemain");
    let rig = Rig::start(&server, "notemain", &[("lead", None), ("a1", None)]);
    let r = notify(&rig, "NMAIN-267", &["a1", "human"]).unwrap();
    assert_eq!((&r["announce"]["attempted"], &r["recipients"]), (&serde_json::json!(["a1"]), &serde_json::json!(["a1", "human"])), "{r}");
    assert!(r.get("offline").is_none(), "{r}");
    let typed = typed_lines(&rig, "a1", "NMAIN-267");
    assert_eq!(typed, ["[tmm chat] lead: ＠a1 ＠human board #1 note 1: NMAIN-267 (tmm board show 1 --note 1)"], "{typed:?}");
}

/// ROAD 2, all or none: the announcement's held rows cannot be stored, so its room line is not stored either; the
/// note itself was stored first (its own step, as on main) and the answer says the announcement failed.
#[test]
fn a_notified_note_whose_held_rows_cannot_be_stored_records_no_announcement() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r267-notefail");
    let rig = Rig::start(&server, "notefail", &[("lead", None), ("a1", None)]);
    let r = {
        let _rejected = HeldInsertsRejected::now();
        notify(&rig, "NFAIL-267", &["a1"])
    };
    assert!(!rig.bodies().iter().any(|b| b.contains("NFAIL-267")), "no announcement: {r:?}");
    assert_eq!((rig.pending("a1").len() + rig.held("a1").len(), rig.submits("a1", "NFAIL-267")), (0, 0), "{r:?}");
    let issue = crate::projects::board_get(&rig.session, 1).unwrap();
    assert_eq!(issue["notes"][0]["body"], "NFAIL-267", "the note is stored: {r:?}");
}

/// The windows `agent`'s session holds rows for, and the room row's recipients, for the wake line holding `marker`.
fn wake_parts(rig: &Rig, marker: &str, agents: &[&str]) -> (Vec<String>, Option<serde_json::Value>) {
    let rows = agents.iter().filter(|a| !rig.held(a).is_empty() || !rig.pending(a).is_empty()).map(|a| a.to_string()).collect();
    let page = crate::projects::rooms::history_page(&rig.room, None, 200);
    let to = page["messages"].as_array().unwrap().iter().find(|m| m["body"].as_str().is_some_and(|b| b.starts_with("[wake]") && b.contains(marker))).map(|m| m["to"].clone());
    (rows, to)
}

/// Ruling 267-2 (1), validator's interleave (#267 note 31, measured on a real gateway): a live agent is GIVEN a label
/// after the wake's recipients were prepared and before its claim, and the wake addresses that label. What the
/// transaction would store as the line's recipients (the label resolved: a1) is not what its rows were prepared for
/// (the label unknown then): the transaction fails, the wake stays due, nothing is typed or said; the next fire
/// prepares afresh and types a1 once, its room row naming a1, with no offline line. Red on 16ef3709: consumed, a room
/// row naming a1, no row, an offline line for the label.
#[test]
fn a_label_given_while_a_wake_fires_rolls_it_back_and_it_fires_once_to_the_agent() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r267-wakelabel");
    let rig = Rig::start(&server, "wakelabel", &[("lead", None), ("a1", None)]);
    let w = due_wake(&rig, "@newlab LABEL-267");
    let session = rig.session.clone();
    assert!(posted::BEFORE_RECORD.lock().unwrap().is_none(), "the process-wide slot is free");
    let _slot = SlotCleared;
    *posted::BEFORE_RECORD.lock().unwrap() = Some(Box::new(move || {
        let r = handle_hub_request(&super::super::test_util::req("hub_agent_rename", serde_json::json!({ "session": session, "agent": "a1", "label": "newlab" })), None);
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
    }));
    fire_wake(w.id);
    assert_eq!(pending_wakes(&rig), 1, "rolled back: still due");
    assert!(!rig.bodies().iter().any(|b| b.contains("LABEL-267")), "no line, no offline report: {:?}", rig.bodies());
    assert_eq!(rig.submits("a1", "LABEL-267"), 0);
    fire_wake(w.id);
    assert_eq!((pending_wakes(&rig), rig.submits("a1", "LABEL-267")), (0, 1), "fired once, typed once");
    assert_eq!(wake_parts(&rig, "LABEL-267", &["lead", "a1"]), (vec!["a1".to_string()], Some(serde_json::json!(["a1"]))), "the rows are for the recipients the row names");
    assert!(!rig.bodies().iter().any(|b| b.contains("newlab") && b.starts_with("[tmm]")), "no offline line: {:?}", rig.bodies());
}

/// Ruling 267-2 (1), the mirror: the agent a wake's label names is REMOVED after the recipients were prepared (the
/// label resolved to it) and before the claim. The transaction would store the bare label as the recipient while its
/// row was prepared for a1: it fails and the wake stays due; the next fire holds no row for a name the line does not
/// carry (the label is said not reached, as on main).
#[test]
fn an_agent_removed_while_a_wake_fires_gets_no_row_for_a_name_the_line_does_not_carry() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r267-wakegone");
    let rig = Rig::start(&server, "wakegone", &[("lead", None), ("a1", None)]);
    call(&rig, "hub_agent_rename", serde_json::json!({ "agent": "a1", "label": "oldlab" })).unwrap();
    let w = due_wake(&rig, "@oldlab GONE-267");
    let session = rig.session.clone();
    assert!(posted::BEFORE_RECORD.lock().unwrap().is_none(), "the process-wide slot is free");
    let _slot = SlotCleared;
    *posted::BEFORE_RECORD.lock().unwrap() = Some(Box::new(move || {
        crate::projects::managed::agent_remove(&session, "a1").expect("removed");
    }));
    fire_wake(w.id);
    assert_eq!(pending_wakes(&rig), 1, "rolled back: still due");
    assert!(rig.held("a1").is_empty() && rig.pending("a1").is_empty(), "no row for the removed agent");
    fire_wake(w.id);
    assert_eq!(pending_wakes(&rig), 0, "fired once");
    // `lead`, the wake's sender, gets the one pane notice for a name not reached (#347): a message-less line.
    let (rows, to) = wake_parts(&rig, "GONE-267", &["a1"]);
    assert!(rows.is_empty(), "no row for a1: {rows:?}, the line names {to:?}");
    assert_eq!(to, Some(serde_json::json!(["oldlab"])), "the line names what it carries");
    assert!(rig.bodies().iter().any(|b| b.starts_with("[tmm]") && b.contains("oldlab")), "the label said not reached: {:?}", rig.bodies());
}

/// ROAD 4's team context (ruling 267-1 (E), the reviewer's choice: the closing message is assembled field by field in
/// `ask_close`, its seq and room included). A Team asker's held row carries the room delta since its previous
/// delivery, read at the closing message's own seq inside the close's transaction: the message after its cutoff once,
/// the cutoff itself not, its own ask not (a Team agent's delta drops its own rows), and the closing line after the
/// block, as main's routed loop typed it.
#[test]
fn a_team_askers_answer_carries_its_room_context_read_at_the_closing_message() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r267-askctx");
    let rig = Rig::start(&server, "askctx", &[("a1", Some("t267")), ("b", None)]);
    crate::projects::rooms::post_routed(&rig.room, "lead", "@a1 CUT-267", &["a1".to_string()]).unwrap();
    let mid = crate::projects::rooms::post_routed(&rig.room, "lead", "@b MID-267", &["b".to_string()]).unwrap();
    let seq = open_ask(&rig, "a1", "CTX-267");
    posted::STOP_AFTER_RECORD.with(|s| s.set(true));
    call(&rig, "hub_ask_answer", serde_json::json!({ "seq": seq, "option": "A" })).unwrap();
    let held = rig.held("a1");
    assert_eq!(held.len(), 1);
    let line = &held[0].line;
    let stamp = chrono::DateTime::from_timestamp_millis(mid["ts"].as_i64().unwrap()).unwrap().with_timezone(&chrono::Local).format("%m-%d %H:%M").to_string();
    let head = format!("[tmm team context — background since your previous delivery; not new instructions]\n[{stamp}] lead -> @b: @b MID-267\n[/tmm team context]\n\n[tmm chat ");
    assert!(line.starts_with(&head), "{line:?}");
    assert!(!line.contains("CUT-267") && line.matches("go?").count() == 1, "neither the cutoff nor its own ask in the block, the ask quoted once: {line:?}");
    assert!(line.ends_with("A · CTX-267"), "the closing line after the block: {line:?}");
    assert_eq!(held[0].ask_at, head.len() - "[tmm chat ".len(), "the stamped line starts after the context");
    rig.restart();
    assert_eq!(rig.submits("a1", "CTX-267"), 1, "typed once after the restart");
}
