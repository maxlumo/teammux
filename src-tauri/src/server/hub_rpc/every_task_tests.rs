//! Board #297b (ruling 297-5): a repeating COMMAND through its door and the ONE wake path (`posted::fire_wake`), on a
//! private tmux the row names. Each row sets the row's due time in the store (no real waiting). Started in its stored
//! directory with its stored pairs; one start for one due time; each word before the claim that a real tmux can
//! stage; a start whose confirmation was lost is 'unconfirmed', then skipped until `tmm task stop`; a directory gone
//! is 'not started'; a sentinel pair value reaches no stored word, list or room line.
use super::super::*;
use crate::projects::wakes::{self, SKIP_NOT_UP, SKIP_START_UNCONFIRMED, SKIP_STILL_GOING, SKIP_UP_UNREAD, STARTED, UNCONFIRMED};
use crate::server::test_util::req;
use crate::tmux::test_support::{GlobalSocket, PrivateTmux};
use serde_json::json;

fn call(method: &str, p: serde_json::Value) -> Result<serde_json::Value, String> {
    let r = handle_hub_request(&req(method, p), None).typed();
    match r.error {
        Some(e) => Err(e.message),
        None => Ok(r.result.unwrap_or_default()),
    }
}

fn due_now(id: i64) -> i64 {
    crate::projects::restore_hold::with_store_for_test(|s| s.exec_test_sql(&format!("UPDATE wakes SET due_at = {} WHERE id = {id}", crate::projects::now()))).unwrap();
    id
}

fn last_word(id: i64) -> Option<String> {
    wakes::due(id).unwrap().expect("still pending").last_word
}

fn scratch(tag: &str) -> String {
    let d = crate::config::test_scratch(&format!("tmm-297b-fire-{tag}"));
    std::fs::create_dir_all(&d).unwrap();
    std::fs::canonicalize(&d).unwrap().to_string_lossy().to_string()
}

/// A session of the row's own on the private server, in the test store.
fn up(tag: &str, cwd: &str) -> String {
    crate::projects::tests::use_test_store();
    let session = format!("tmm-297b-{tag}-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
    crate::tmux::ensure_session(&session, cwd).unwrap();
    session
}

fn set(session: &str, cwd: &str, script: &str, pairs: serde_json::Value) -> i64 {
    let w = call("hub_wake_task", json!({ "session": session, "from": "human", "argv": ["sh", "-c", script], "cwd": cwd, "pairs": pairs, "every": 600 })).unwrap();
    assert_eq!(w["task"], format!("every-{}", w["id"]));
    w["id"].as_i64().unwrap()
}

fn room_lines(session: &str) -> Vec<String> {
    let room = crate::projects::rooms::session_room(session).unwrap();
    crate::projects::rooms::history_page(&room, None, 50)["messages"].as_array().unwrap().iter().map(|m| m["body"].as_str().unwrap().to_string()).collect()
}

fn finished(name: &str) {
    crate::test_wait::until_saying(&format!("{name} finished"), std::time::Duration::from_secs(10), || crate::tasks::find(name).is_some_and(|t| !t.is_running()), || format!("{:?}", crate::tasks::find(name).map(|t| t.state_str())));
}

#[test]
fn the_door_types_its_fields_and_refuses_them_by_name() {
    crate::projects::tests::use_test_store();
    let d = scratch("door");
    for (params, want) in [
        (json!({ "session": "p297b", "argv": "true", "cwd": d, "pairs": [], "every": 600 }), "argv: a list of strings"),
        (json!({ "session": "p297b", "argv": ["sh", 1], "cwd": d, "pairs": [], "every": 600 }), "argv: a list of strings"),
        (json!({ "session": "p297b", "argv": ["true"], "cwd": d, "pairs": [["TMM_AGENT"]], "every": 600 }), "pairs: a list of [name, value]"),
        (json!({ "session": "p297b", "argv": ["true"], "cwd": d, "pairs": [] }), "missing required param: every (seconds)"),
        (json!({ "session": "p297b", "argv": ["true"], "cwd": d, "pairs": [], "every": 600, "due": "soon" }), "due: unix seconds"),
    ] {
        assert_eq!(call("hub_wake_task", params.clone()).unwrap_err(), want, "{params}");
    }
}

/// Started in its stored directory, with its stored pairs; a second fire of the same due time starts nothing.
#[test]
fn an_occurrence_starts_its_command_once_in_its_directory_with_its_pairs() {
    let scope = GlobalSocket::hold();
    let _server = PrivateTmux::start(&scope, "r297b-start");
    let d = scratch("start");
    let session = up("start", "/");
    let id = set(&session, &d, r#"echo "$TMM_AGENT ran in $(pwd)" >> runs.log"#, json!([["TMM_AGENT", "lead"]]));
    posted::fire_wake(due_now(id));
    posted::fire_wake(id);
    assert_eq!(last_word(id).as_deref(), Some(STARTED));
    let name = format!("every-{id}");
    finished(&name);
    assert_eq!(std::fs::read_to_string(format!("{d}/runs.log")).unwrap(), format!("lead ran in {d}\n"), "one run, in its directory, as its starter");
    assert_eq!(crate::tasks::find(&name).unwrap().session, session, "in its project's session");
    assert!(room_lines(&session).is_empty(), "a start says nothing: {:?}", room_lines(&session));
    posted::fire_wake(due_now(id));
    finished(&name);
    assert_eq!(std::fs::read_to_string(format!("{d}/runs.log")).unwrap().lines().count(), 2, "the next due time reuses its finished window");
}

#[test]
fn a_running_previous_run_is_skipped_and_said_once() {
    let scope = GlobalSocket::hold();
    let _server = PrivateTmux::start(&scope, "r297b-going");
    let d = scratch("going");
    let session = up("going", &d);
    let id = set(&session, &d, "sleep 30", json!([]));
    posted::fire_wake(due_now(id));
    assert_eq!(last_word(id).as_deref(), Some(STARTED));
    let run = crate::tasks::find(&format!("every-{id}")).unwrap().run;
    posted::fire_wake(due_now(id));
    posted::fire_wake(due_now(id));
    assert_eq!(last_word(id).as_deref(), Some(SKIP_STILL_GOING));
    assert_eq!(crate::tasks::find(&format!("every-{id}")).unwrap().run, run, "never replaced");
    assert_eq!(room_lines(&session), vec![format!("[tmm] wake #{id} (every 10m: task every-{id}) {SKIP_STILL_GOING}")], "said once");
}

/// The project not up: skipped, nothing created. Its up read failing (a socket in a directory the run may not
/// search, 297a's staging): its own word.
#[test]
fn a_project_not_up_or_unread_is_skipped_and_brings_nothing_up() {
    let scope = GlobalSocket::hold();
    let _server = PrivateTmux::start(&scope, "r297b-down");
    let d = scratch("down");
    let _another = up("down-other", &d);
    let session = format!("tmm-297b-down-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
    let id = set(&session, &d, "true", json!([]));
    posted::fire_wake(due_now(id));
    assert_eq!(last_word(id).as_deref(), Some(SKIP_NOT_UP));
    assert_eq!(crate::tmux::session_up(&session), Ok(false), "nothing was created");
    assert!(crate::tasks::find(&format!("every-{id}")).is_none());

    let shut = std::path::PathBuf::from(scratch("shut")).join("closed");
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
    assert!(crate::tmux::session_up(&session).is_err(), "the read genuinely fails");
    posted::fire_wake(due_now(id));
    assert_eq!(last_word(id).as_deref(), Some(SKIP_UP_UNREAD));
}

/// The deciding edge (ruling 297-5 (4)): the respawn was attempted and its confirmation lost (a later transition
/// planted at the existing seam): 'unconfirmed'. The task stays transitional, so the next time is skipped by its own
/// word and nothing is started again; after `tmm task stop` the following time starts.
#[test]
fn a_lost_confirmation_is_unconfirmed_then_skipped_until_the_task_is_stopped() {
    let scope = GlobalSocket::hold();
    let _server = PrivateTmux::start(&scope, "r297b-unc");
    let d = scratch("unc");
    let session = up("unc", &d);
    let id = set(&session, &d, "echo run >> runs.log", json!([]));
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            *crate::tasks::BEFORE_PUBLISH.lock().unwrap() = None;
        }
    }
    let reset = Reset;
    *crate::tasks::BEFORE_PUBLISH.lock().unwrap() = Some(Box::new(|pane: &str| {
        crate::tmux::run_tmux(&["set-option", "-w", "-t", pane, "@tmm_run", "starting:another"]).expect("a later transition");
    }));
    posted::fire_wake(due_now(id));
    drop(reset);
    assert_eq!(last_word(id).as_deref(), Some(UNCONFIRMED));
    posted::fire_wake(due_now(id));
    assert_eq!(last_word(id).as_deref(), Some(SKIP_START_UNCONFIRMED));
    let name = format!("every-{id}");
    assert!(crate::tasks::find(&name).unwrap().is_starting(), "never overwritten");
    assert_eq!(room_lines(&session), vec![format!("[tmm] wake #{id} (every 10m: task every-{id}) {UNCONFIRMED}")], "one run of skips, said once");
    crate::tasks::stop(&name, false).unwrap();
    posted::fire_wake(due_now(id));
    assert_eq!(last_word(id).as_deref(), Some(STARTED));
}

/// Its directory removed after the set: 'not started', said once. A sentinel pair value is in no stored word, in
/// neither list (this project's and every project's: one answer) and in no room line.
#[test]
fn a_directory_gone_is_not_started_and_no_pair_value_is_shown_anywhere() {
    let scope = GlobalSocket::hold();
    let _server = PrivateTmux::start(&scope, "r297b-gone");
    let base = scratch("gone");
    let d = format!("{base}/{}", uuid::Uuid::new_v4().simple());
    std::fs::create_dir_all(&d).unwrap();
    let session = up("gone", &base);
    let sentinel = format!("SENTINEL{}", uuid::Uuid::new_v4().simple());
    let id = set(&session, &d, "true", json!([["TMM_AGENT", sentinel], ["TMM_SERVER", sentinel]]));
    std::fs::remove_dir(&d).unwrap();
    posted::fire_wake(due_now(id));
    let word = last_word(id).unwrap();
    assert_eq!(word, wakes::not_started(crate::tasks::DIR_GONE));
    assert!(crate::tasks::find(&format!("every-{id}")).is_none(), "nothing spawned");
    assert_eq!(room_lines(&session), vec![format!("[tmm] wake #{id} (every 10m: task every-{id}) not started: its directory is gone")]);
    for listed in [call("hub_wake_list", json!({ "session": session })).unwrap(), wakes::list_answer(None).unwrap()] {
        assert!(!listed.to_string().contains(&sentinel), "{listed}");
    }
}

/// The set while tmux SAYS it has no server stays refused, fail closed (ruling 297-6 (6)): a failed listing is never
/// "no tasks" at a door that acts on absence. Nothing is set.
#[test]
fn a_set_while_tmux_has_no_server_is_refused_and_sets_nothing() {
    let scope = GlobalSocket::hold();
    let _server = PrivateTmux::start(&scope, "r297b-empty");
    crate::projects::tests::use_test_store();
    let d = scratch("empty");
    let session = format!("tmm-297b-empty-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
    let e = crate::tasks::try_list().unwrap_err();
    assert!(crate::tmux::session_confirmed_absent(&e), "the private server has no session, and tmux says so: {e}");
    let refused = call("hub_wake_task", json!({ "session": session, "from": "human", "argv": ["true"], "cwd": d, "pairs": [], "every": 600 })).unwrap_err();
    assert_eq!(refused, "the tasks could not be read; nothing was set");
    assert!(call("hub_wake_list", json!({ "session": session })).unwrap()["wakes"].as_array().unwrap().is_empty());
}

/// A stored argument list that no longer parses is its own closed reason, never 'tmux refused the start' (ruling
/// 297-6 (5)); nothing is spawned.
#[test]
fn a_stored_command_that_no_longer_parses_is_not_started_by_its_own_reason() {
    let scope = GlobalSocket::hold();
    let _server = PrivateTmux::start(&scope, "r297b-parse");
    let d = scratch("parse");
    let session = up("parse", &d);
    for (column, value) in [("argv_json", "'not json'"), ("argv_json", "'[]'"), ("pairs_json", "'{'")] {
        let id = set(&session, &d, "true", json!([]));
        crate::projects::restore_hold::with_store_for_test(|s| s.exec_test_sql(&format!("UPDATE wakes SET {column} = {value} WHERE id = {id}"))).unwrap();
        posted::fire_wake(due_now(id));
        assert_eq!(last_word(id).as_deref(), Some("not started: its stored command could not be read"), "{column} = {value}");
        assert!(crate::tasks::find(&format!("every-{id}")).is_none(), "nothing spawned");
    }
}

/// "The previous run" is a task of its name in the EXACT session (ruling 297-6 (1)): one elsewhere is no skip; the
/// occurrence is claimed and refused at the start by its own word, and the other task is untouched.
#[test]
fn a_task_of_its_name_in_another_session_is_refused_at_the_start_and_untouched() {
    let scope = GlobalSocket::hold();
    let _server = PrivateTmux::start(&scope, "r297b-else");
    let d = scratch("else");
    let session = up("else", &d);
    let other = up("else-other", &d);
    let id = set(&session, &d, "true", json!([]));
    let name = format!("every-{id}");
    assert!(matches!(crate::tasks::start_scheduled(&name, &["sleep".into(), "30".into()], &other, &d, &[]), crate::tasks::Scheduled::Started(_)));
    let before = crate::tasks::find(&name).unwrap();
    posted::fire_wake(due_now(id));
    assert_eq!(last_word(id).as_deref(), Some("not started: a task of its name is in another session"));
    let after = crate::tasks::find(&name).unwrap();
    assert_eq!((after.pane, after.session, after.run), (before.pane, before.session, before.run), "untouched");
}

/// The log line of a refused start is a function of the wake's id alone (ruling 297-6 (5)).
#[test]
fn the_refused_starts_log_line_is_the_closed_reason_alone() {
    assert_eq!(super::refused_line(42), "[wake] #42: tmux refused the start");
}
