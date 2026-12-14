//! Board #297b: a repeating COMMAND's rows in the store (v49). The insert names its task from the id it allocated and
//! rolls back on a collision; the claim is guarded as a message's occurrence and returns the word it replaced; the
//! result is guarded on its claim's due time and 'starting'; a cancel before the claim wins the occurrence, one after
//! it lets the started run's result be written and stops every later claim; v48 rows are kept by the v49 step.
use super::*;

fn name_of(id: i64) -> String {
    format!("every-{id}")
}

fn row(argv_json: &str, due_at: i64) -> NewTask<'_> {
    NewTask { session: "p", sender: "lead", argv_json, cwd: "/tmp", pairs_json: "[]", due_at, every_secs: 600 }
}

fn command(s: &Store, due: i64) -> i64 {
    s.insert_wake_task(&row(r#"["sh","-c","true"]"#, due), 100, name_of, |_| false).unwrap()
}

#[test]
fn a_command_row_names_its_task_from_its_id_and_a_taken_name_rolls_the_insert_back() {
    let s = Store::open_memory().unwrap();
    let id = command(&s, 1000);
    let w = s.wake(id).unwrap().unwrap();
    assert_eq!((w.body, w.argv_json.as_deref(), w.cwd.as_deref(), w.every_secs), (format!("task every-{id}"), Some(r#"["sh","-c","true"]"#), Some("/tmp"), Some(600)));
    let next = id + 1;
    let e = s.insert_wake_task(&row(r#"["true"]"#, 1000), 100, name_of, |n| n == format!("every-{next}")).unwrap_err();
    assert_eq!(e, format!("a task named every-{next} already exists; nothing was set (tmm task stop every-{next} first)"));
    let ids: Vec<i64> = s.pending_wakes(None).unwrap().into_iter().map(|w| w.id).collect();
    assert_eq!(ids, vec![id], "rolled back: no row of the refused set");
}

#[test]
fn the_claim_is_guarded_returns_the_word_it_replaced_and_moves_the_row_once() {
    let s = Store::open_memory().unwrap();
    let id = command(&s, 1000);
    assert!(s.task_claim(id, 999, 2000).unwrap().is_none(), "another due time than the row's");
    assert!(s.task_claim(id, 1000, 999).unwrap().is_none(), "its time has not come");
    let message = s.insert_wake_every("p", "lead", "@dev x", 1000, 600, 100).unwrap();
    assert!(s.task_claim(message, 1000, 2000).unwrap().is_none(), "a message row is never claimed as a command");
    s.exec_test_sql(&format!("UPDATE wakes SET last_word = 'not started: its directory is gone' WHERE id = {id}")).unwrap();
    let (w, prior) = s.task_claim(id, 1000, 2000).unwrap().expect("claimed");
    assert_eq!((w.id, prior.as_deref()), (id, Some("not started: its directory is gone")));
    let moved = s.wake(id).unwrap().unwrap();
    assert_eq!((moved.due_at, moved.last_due, moved.last_word.as_deref()), (2200, Some(1000), Some("starting")));
    assert!(s.task_claim(id, 1000, 2000).unwrap().is_none(), "no second claim of one due time");
}

#[test]
fn the_result_is_written_once_over_its_own_claim() {
    let s = Store::open_memory().unwrap();
    let id = command(&s, 1000);
    s.task_claim(id, 1000, 2000).unwrap().unwrap();
    assert_eq!(s.task_result(id, 999, "started", None, 1).unwrap(), None, "another claim's due time");
    assert_eq!(s.task_result(id, 1000, "started", None, 1).unwrap(), Some(None));
    assert_eq!(s.wake(id).unwrap().unwrap().last_word.as_deref(), Some("started"));
    assert_eq!(s.task_result(id, 1000, "unconfirmed: the start was issued and its result could not be read", None, 1).unwrap(), None, "the word is no longer 'starting'");
    assert_eq!(s.wake(id).unwrap().unwrap().last_word.as_deref(), Some("started"));
    s.task_claim(id, 2200, 2300).unwrap().expect("the next occurrence claimed");
    let line = s.task_result(id, 2200, "not started: its project is not up", Some(("proj:p", r#"["lead"]"#, "[tmm] the line")), 2).unwrap().expect("written");
    assert_eq!(line.map(|m| (m.sender, m.to_json, m.body)), Some(("tmm".into(), r#"["lead"]"#.into(), "[tmm] the line".into())), "the run's first line in the result's transaction");
}

#[test]
fn a_cancel_before_the_claim_wins_and_one_after_it_keeps_the_result_and_stops_the_next() {
    let s = Store::open_memory().unwrap();
    let before = command(&s, 1000);
    assert!(s.cancel_wake(before, 1500).unwrap());
    assert!(s.task_claim(before, 1000, 2000).unwrap().is_none(), "the cancel committed first wins this occurrence");
    let after = command(&s, 1000);
    s.task_claim(after, 1000, 2000).unwrap().unwrap();
    assert!(s.cancel_wake(after, 2001).unwrap());
    assert_eq!(s.task_result(after, 1000, "started", None, 1).unwrap(), Some(None), "the start that was made keeps its result");
    assert!(s.task_claim(after, 2200, 2300).unwrap().is_none(), "and no later occurrence is claimed");
}

/// v48 -> v49 adds the three columns; every row is kept, and an older repeating message reads as a message.
#[test]
fn v48_wakes_gain_the_command_columns_and_keep_every_row() {
    let scratch = crate::tmux::Scratch::new("store-wakes-v49");
    let path = std::path::Path::new(&scratch.path()).join("state.db");
    {
        let s = Store::open(&path).unwrap();
        s.conn
            .execute_batch(
                "ALTER TABLE wakes DROP COLUMN argv_json; ALTER TABLE wakes DROP COLUMN cwd; ALTER TABLE wakes DROP COLUMN pairs_json;
                 INSERT INTO wakes (session, sender, body, due_at, created_at, every_secs) VALUES ('p', 'lead', '@dev kept', 1000, 1, 600);
                 PRAGMA user_version = 48;",
            )
            .unwrap();
    }
    let s = Store::open(&path).unwrap();
    let v: i64 = s.conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
    assert_eq!(v, 49);
    let rows = s.pending_wakes(None).unwrap();
    assert_eq!(rows.iter().map(|w| (w.body.as_str(), w.every_secs, w.argv_json.is_none())).collect::<Vec<_>>(), vec![("@dev kept", Some(600), true)]);
    let id = command(&s, 2000);
    assert!(s.wake(id).unwrap().unwrap().argv_json.is_some());
}
