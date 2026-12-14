//! Board #297: the repeating wake through its doors. `hub_wake_every` is named once and refuses its bounds by name;
//! each occurrence rides the ONE wake path (`posted::fire_wake`) and the ONE delivery road, on a private tmux with
//! posted_tests' fake queue-mode codex agents. The rows set the row's due time in the store (no real waiting).

use super::super::posted_tests::Rig;
use crate::server::test_util::req;
use super::super::*;
use crate::projects::wakes::{self, SKIP_HELD, SKIP_NOT_UP, SKIP_NO_ONE};
use crate::tmux::test_support::{GlobalSocket, PrivateTmux};
use serde_json::json;

fn call(method: &str, p: serde_json::Value) -> Result<serde_json::Value, String> {
    let r = handle_hub_request(&req(method, p), None).typed();
    match r.error {
        Some(e) => Err(e.message),
        None => Ok(r.result.unwrap_or_default()),
    }
}

/// The wake `id` made due now, read as the sleeper reads it.
fn due_now(id: i64) -> crate::projects::store::Wake {
    crate::projects::restore_hold::with_store_for_test(|s| s.exec_test_sql(&format!("UPDATE wakes SET due_at = {} WHERE id = {id}", crate::projects::now()))).unwrap();
    wakes::due(id).unwrap().expect("pending")
}

fn last_word(id: i64) -> Option<String> {
    wakes::due(id).unwrap().expect("still pending").last_word
}

/// The four wake methods are routed to wakes::dispatch (each reaches its own door's refusal) and another name falls
/// through to the hub's refusal, which is what an older server answers `tmm send --every` (no cap: ruling 297-1 (2)).
#[test]
fn the_wake_methods_are_routed_and_an_unknown_one_is_refused_by_name() {
    let session = super::super::tests::project_with(&["lead"]);
    for (method, params, want) in [
        ("hub_wake_add", json!({ "session": session, "body": "@lead x" }), "missing required param: due"),
        ("hub_wake_cancel", json!({ "session": session }), "missing required param: id"),
        ("hub_wake_every", json!({ "session": session, "body": "@lead x" }), "missing required param: every (seconds)"),
        ("hub_wake_every", json!({ "session": session, "body": "@lead x", "every": 600, "due": "soon" }), "due: unix seconds"),
        ("hub_wake_every", json!({ "session": session, "from": "lead", "body": "@lead x", "every": 300 }), "at most once every 10 minutes"),
        ("hub_wake_nope", json!({ "session": session }), "unknown hub method: hub_wake_nope"),
    ] {
        let e = call(method, params.clone()).unwrap_err();
        assert!(e.contains(want), "{method} {params}: {e}");
    }
    assert!(call("hub_wake_list", json!({ "session": session })).unwrap()["wakes"].as_array().unwrap().is_empty());
}

/// Acceptance (1), (3) and (6) of #297 on the real road: an occurrence is posted and typed like a line sent now and
/// the row stays pending at its next time; while that line is still HELD (the gateway stopped right after the
/// occurrence's transaction) the next occurrence is skipped, said once in the room and typed to the setter, who is
/// not a recipient; a later skip of the same run says nothing; after the restart's flush the line is typed once and
/// the next occurrence is posted again.
#[test]
fn an_occurrence_is_typed_and_while_it_is_held_the_next_is_skipped_and_said_once() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r297-every");
    let rig = Rig::start(&server, "every", &[("lead", None), ("a1", None)]);
    let w = call("hub_wake_every", json!({ "session": rig.session, "from": "lead", "body": "@a1 EVERY-297", "every": 600 })).unwrap();
    let id = w["id"].as_i64().unwrap();
    assert_eq!(w["every_secs"], 600);
    posted::fire_wake(due_now(id).id);
    // A second fire of the same id at once (ruling 297-3 (2)): one room line, one move, one typing.
    let moved = wakes::due(id).unwrap().expect("still pending");
    posted::fire_wake(id);
    let again = wakes::due(id).unwrap().expect("still pending");
    assert_eq!((again.due_at, again.last_due, again.last_word.as_deref()), (moved.due_at, moved.last_due, Some("posted")), "no second move");
    assert_eq!(rig.bodies().iter().filter(|b| b.as_str() == "[wake] @a1 EVERY-297").count(), 1, "one room line");
    assert_eq!(rig.submits("a1", "EVERY-297"), 1, "typed like a line sent now, once");
    let after = wakes::due(id).unwrap().expect("still pending");
    assert!(after.due_at > crate::projects::now() as i64, "moved to its next time");
    assert_eq!(after.last_word.as_deref(), Some("posted"));
    rig.echo("a1");

    posted::STOP_AFTER_RECORD.with(|s| s.set(true));
    posted::fire_wake(due_now(id).id);
    assert_eq!(rig.held("a1").len(), 1, "the second line is held, not typed");
    posted::fire_wake(due_now(id).id);
    assert_eq!(last_word(id).as_deref(), Some(SKIP_HELD));
    let said = format!("[tmm] wake #{id} (every 10m: @a1 EVERY-297) {SKIP_HELD}");
    assert_eq!(rig.bodies().iter().filter(|b| **b == said).count(), 1, "said once in the room");
    crate::test_wait::until_saying("the setter's notice", std::time::Duration::from_secs(10), || rig.screen("lead").contains("your repeating wake"), || rig.screen("lead"));
    posted::fire_wake(due_now(id).id);
    assert_eq!(rig.bodies().iter().filter(|b| **b == said).count(), 1, "a later skip of the run says nothing");
    assert_eq!(rig.held("a1").len(), 1, "and holds nothing more");

    rig.restart();
    assert_eq!(rig.submits("a1", "EVERY-297"), 2, "the held line typed once after the restart");
    rig.echo("a1");
    posted::fire_wake(due_now(id).id);
    assert_eq!(last_word(id).as_deref(), Some("posted"));
    assert_eq!(rig.submits("a1", "EVERY-297"), 3);
    assert_eq!(rig.bodies().iter().filter(|b| b.as_str() == "[wake] @a1 EVERY-297").count(), 3, "three posted occurrences");
}

/// Ruling 297-2 (the fifth word as narrowed): decided from the SAME resolution the delivery is built from. Every
/// recipient stopped: skipped, nothing recorded as a `[wake]` line. One stopped and one reachable: posted. A wake to
/// the person alone: posted, the room line is its delivery.
#[test]
fn no_recipient_that_can_receive_it_skips_and_the_person_or_one_reachable_agent_posts() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r297-noone");
    let rig = Rig::start(&server, "noone", &[("lead", None), ("a1", None)]);
    call("hub_agent_stop", json!({ "session": rig.session, "agent": "a1" })).expect("a1 stopped");
    let every = |body: &str| call("hub_wake_every", json!({ "session": rig.session, "from": "lead", "body": body, "every": 600 })).unwrap()["id"].as_i64().unwrap();
    let (stopped, mixed, person) = (every("@a1 NOONE-297"), every("@a1 @lead MIXED-297"), every("@human PERSON-297"));
    for id in [stopped, mixed, person] {
        posted::fire_wake(due_now(id).id);
    }
    assert_eq!(last_word(stopped).as_deref(), Some(SKIP_NO_ONE));
    assert!(!rig.bodies().iter().any(|b| b.starts_with("[wake] @a1 NOONE-297")), "no [wake] line nobody can receive");
    assert_eq!((last_word(mixed).as_deref(), last_word(person).as_deref()), (Some("posted"), Some("posted")));
    assert_eq!(rig.submits("lead", "MIXED-297"), 1, "the reachable one is typed");
    assert!(rig.bodies().iter().any(|b| b == "[wake] @human PERSON-297"));
}

/// Its project not up: skipped by that word, and nothing is brought up (tmux still has no such session).
#[test]
fn a_project_that_is_not_up_skips_and_brings_nothing_up() {
    let scope = GlobalSocket::hold();
    let _server = PrivateTmux::start(&scope, "r297-down");
    crate::projects::tests::use_test_store();
    let session = format!("tmm-297-down-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
    let id = wakes::schedule_every(&session, "lead", "@dev DOWN-297", 600, None).unwrap().id;
    posted::fire_wake(due_now(id).id);
    assert_eq!(last_word(id).as_deref(), Some(SKIP_NOT_UP));
    // A second fire of the same id at once (the reviewer's case, #297): it reads the moved row, whose time has not
    // come, and writes nothing: one move, one line.
    let moved = wakes::due(id).unwrap().unwrap();
    posted::fire_wake(id);
    let again = wakes::due(id).unwrap().unwrap();
    assert_eq!((again.due_at, again.last_due), (moved.due_at, moved.last_due), "no second move");
    assert_eq!(crate::tmux::session_up(&session), Ok(false), "nothing was created");
    let room = crate::projects::rooms::session_room(&session).unwrap();
    // And no second line: the one line below is the room's whole history.
    let bodies: Vec<String> = crate::projects::rooms::history_page(&room, None, 20)["messages"].as_array().unwrap().iter().map(|m| m["body"].as_str().unwrap().to_string()).collect();
    assert_eq!(bodies, vec![format!("[tmm] wake #{id} (every 10m: @dev DOWN-297) {SKIP_NOT_UP}")]);
}

/// The person's cancel of an agent's repeating wake is typed to its setter on the notice road; the setter's removal
/// ends its other repeating wake with one room line; an old label of the setter in the body makes it a recipient,
/// so its first skip is recorded and typed to nobody (validator-2's precision (2)).
#[test]
fn the_persons_cancel_tells_the_setter_and_its_removal_ends_its_wakes() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r297-end");
    let rig = Rig::start(&server, "end", &[("lead", None), ("a1", None)]);
    call("hub_agent_rename", json!({ "session": rig.session, "agent": "lead", "label": "boss" })).unwrap();
    call("hub_agent_rename", json!({ "session": rig.session, "agent": "boss", "label": "chief" })).unwrap();
    let every = |body: &str| call("hub_wake_every", json!({ "session": rig.session, "from": "chief", "body": body, "every": 3600 })).unwrap();
    // The setter cancels under its label and an old label; another agent cannot (validator-2, #297).
    for by in ["chief", "boss"] {
        let own = every("@a1 OWN-CANCEL-297")["id"].clone();
        call("hub_wake_cancel", json!({ "session": rig.session, "id": own, "by": by })).unwrap_or_else(|e| panic!("{by}: {e}"));
    }
    let physical = every("@a1 PHYSICAL-297")["id"].clone();
    call("hub_wake_cancel", json!({ "session": rig.session, "id": physical, "by": "lead" })).unwrap();
    // A one-shot stored before this change under a raw (old) label: still cancelled by the name that set it, and by
    // the physical name it resolves to.
    for by in ["boss", "lead"] {
        let raw = call("hub_wake_add", json!({ "session": rig.session, "from": "boss", "body": "@a1 RAW-297", "due": crate::projects::now() + 3600 })).unwrap();
        assert_eq!(raw["sender"], "boss", "the one-shot door stores the name as given");
        call("hub_wake_cancel", json!({ "session": rig.session, "id": raw["id"], "by": by })).unwrap_or_else(|e| panic!("{by}: {e}"));
    }
    let theirs = every("@a1 NOT-YOURS-297")["id"].clone();
    assert!(call("hub_wake_cancel", json!({ "session": rig.session, "id": theirs, "by": "a1" })).unwrap_err().contains("only they or the human"));
    call("hub_wake_cancel", json!({ "session": rig.session, "id": theirs, "by": "lead" })).unwrap();
    let w = every("@a1 CANCEL-297");
    assert_eq!(w["sender"], "lead", "the setter is stored by its physical name");
    call("hub_wake_cancel", json!({ "session": rig.session, "id": w["id"], "by": "human" })).unwrap();
    crate::test_wait::until_saying("the cancel notice", std::time::Duration::from_secs(10), || rig.screen("lead").contains("was cancelled by the person"), || rig.screen("lead"));

    let own = every("@boss OWN-297")["id"].as_i64().unwrap();
    let w = due_now(own);
    let (o, _) = wakes::occur_stored(w.id, w.due_at, &w.session, &wakes::fired_recipients(&w), Some(SKIP_NOT_UP), |_, _| Vec::new()).unwrap().unwrap();
    assert!(!o.extra, "an old label of the setter is the setter: typed to nobody");
    assert_eq!(o.msg.map(|m| m.to_json).as_deref(), Some("[]"));

    crate::projects::agent_remove(&rig.session, "lead").expect("removed");
    assert!(wakes::due(own).unwrap().is_none(), "ended with its setter");
    assert!(rig.bodies().iter().any(|b| *b == format!("[tmm] the wake #{own} of lead ended with its setter")));
}

/// The project's up read FAILS (validator-2, #297; ruling 297-3 (6)), staged by the existing seam: the process's tmux
/// socket set to a path the row names that is not a socket, so tmux cannot be asked (not "not there"). The occurrence
/// takes that word, the earlier one, though its previous line is still held too, and posts nothing.
#[test]
fn a_failed_up_read_is_its_own_word_before_a_held_previous_line_and_posts_nothing() {
    let scope = GlobalSocket::hold();
    crate::projects::tests::use_test_store();
    let dir = crate::config::test_scratch("tmm-297-unread");
    std::fs::create_dir_all(&dir).unwrap();
    // A socket in a directory we may not search: tmux says "error connecting to … (Permission denied)", measured as
    // "could not check" (tmux.rs session_confirmed_absent), never "not there".
    let shut = dir.join("shut");
    std::fs::create_dir_all(&shut).unwrap();
    std::fs::set_permissions(&shut, std::os::unix::fs::PermissionsExt::from_mode(0o000)).unwrap();
    struct Reopen(std::path::PathBuf);
    impl Drop for Reopen {
        fn drop(&mut self) {
            let _ = std::fs::set_permissions(&self.0, std::os::unix::fs::PermissionsExt::from_mode(0o700));
        }
    }
    let _reopen = Reopen(shut.clone());
    scope.set(Some(shut.join("sock").to_string_lossy().to_string()));
    let session = format!("tmm-297-unread-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
    assert!(crate::tmux::session_up(&session).is_err(), "the read genuinely fails: {:?}", crate::tmux::session_up(&session));
    let id = wakes::schedule_every(&session, "lead", "@dev UNREAD-297", 600, None).unwrap().id;
    crate::projects::restore_hold::with_store_for_test(|s| {
        s.exec_test_sql(&format!("UPDATE wakes SET last_msg = 'm-297-unread', last_word = 'posted' WHERE id = {id}"))?;
        s.insert_held_delivery(&session, "dev", "a held line", 0, 1, "m-297-unread")
    })
    .unwrap();
    posted::fire_wake(due_now(id).id);
    assert_eq!(last_word(id).as_deref(), Some(crate::projects::wakes::SKIP_UP_UNREAD), "the earlier word is stored");
    let room = crate::projects::rooms::session_room(&session).unwrap();
    let bodies: Vec<String> = crate::projects::rooms::history_page(&room, None, 20)["messages"].as_array().unwrap().iter().map(|m| m["body"].as_str().unwrap().to_string()).collect();
    assert!(!bodies.iter().any(|b| b.starts_with("[wake]")), "nothing posted: {bodies:?}");
}

/// Who can receive it could not be read: tmux answered the up read but its pane listing FAILED. A real session
/// cannot stage that pair (ruling 297-3 (6): said, not seamed), so the decision is held at its deciding read through
/// the existing pane-lister seam (`prepare_held_with`, board #347) on the delivery's own resolution; the fire's arm
/// that takes it (`fire_repeating`: `up.or_else(|| held.receivable_word())`) is held by source.
#[test]
fn a_failed_pane_listing_is_who_can_receive_it_could_not_be_read_never_none() {
    use crate::projects::wakes::{SKIP_NO_ONE, SKIP_WHO_UNREAD};
    let session = super::super::tests::project_with(&["lead"]);
    let recipients = vec!["lead".to_string()];
    let failed = posted::prepare_held_with(&session, "lead", recipients.clone(), true, None, false, |_| Err("server exited unexpectedly".into()));
    assert_eq!(failed.receivable_word(), Some(SKIP_WHO_UNREAD));
    let gone = posted::prepare_held_with(&session, "lead", recipients.clone(), true, None, false, |_| Err(format!("can't find session: {session}")));
    assert_eq!(gone.receivable_word(), Some(SKIP_NO_ONE), "tmux SAID it is not there: nobody can receive it");
    let none = posted::prepare_held_with(&session, "lead", recipients, true, None, false, |_| Ok(Vec::new()));
    assert_eq!(none.receivable_word(), Some(SKIP_NO_ONE), "listed, and nobody there");
    let person = posted::prepare_held_with(&session, "lead", vec!["human".to_string()], true, None, false, |_| Err("server exited unexpectedly".into()));
    assert_eq!(person.receivable_word(), Some(SKIP_WHO_UNREAD), "the failed read comes first, even for the person (ruled order)");
}
