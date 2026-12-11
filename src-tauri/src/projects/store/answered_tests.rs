//! Board #202: an end that ANSWERED names its backend, and each backend's last answer is read from that durable
//! fact alone (rulings 202-1, 202-2): a completed end, a prompt of its turn that is not a `/command`, and its reply
//! posted (`via` = `REPLIED`).
use super::*;

const OWES: &str = crate::projects::telemetry::OWES_REPLY;

/// One turn of window `w`: its prompts, then a completed end that owes its reply. Returns the end's row.
fn turn(store: &Store, w: &str, ts: u64, prompts: &[&str], end_text: &str) -> i64 {
    for (i, p) in prompts.iter().enumerate() {
        store.insert_dated_activity("s", w, ts + i as u64, "prompt", p, "", "local", "", "").unwrap();
    }
    store.insert_dated_activity("s", w, ts + 100, "notif", end_text, "", OWES, "", "").unwrap()
}

fn replied(store: &Store, end: i64) {
    store.hub_append_discharging("proj:s", &format!("reply-{end}"), 1, "dev", "[]", "msg", "done", end, "s", |_, _| Vec::new()).unwrap();
}

#[test]
fn a_model_turn_that_replied_is_the_backends_last_answer() {
    let store = Store::open_memory().unwrap();
    let end = turn(&store, "dev", 1_700_000_000_000, &["fix the bug"], "completed");
    assert_eq!(store.mark_answered_by("s", "dev", end, "pi", Some(0)), Ok(true));
    assert_eq!(store.last_answers().unwrap(), vec![], "not posted yet: no answer");
    replied(&store, end);
    assert_eq!(store.last_answers().unwrap(), vec![("pi".to_string(), 1_700_000_000, "dev".to_string(), 0)]);
}

#[test]
fn a_command_turn_a_failed_end_and_a_turn_without_a_prompt_are_no_answer() {
    let store = Store::open_memory().unwrap();
    let cmd = turn(&store, "dev", 1_000, &["/compact"], "completed");
    assert_eq!(store.mark_answered_by("s", "dev", cmd, "claude", Some(0)), Ok(false), "a /command is not a model turn");
    replied(&store, cmd);
    let failed = turn(&store, "dev", 2_000, &["go"], "failed");
    assert_eq!(store.mark_answered_by("s", "dev", failed, "claude", Some(0)), Ok(false), "a failed end");
    let bare = store.insert_dated_activity("s", "dev", 3_000, "notif", "completed", "", OWES, "", "").unwrap();
    assert_eq!(store.mark_answered_by("s", "dev", bare, "claude", Some(0)), Ok(false), "no prompt in its turn");
    assert_eq!(store.last_answers().unwrap(), vec![]);
}

#[test]
fn a_mixed_turn_with_one_real_prompt_answers() {
    let store = Store::open_memory().unwrap();
    let end = turn(&store, "dev", 1_000, &["/compact", "[tmm chat] lead: now fix it"], "completed");
    assert_eq!(store.mark_answered_by("s", "dev", end, "codex", Some(0)), Ok(true));
    replied(&store, end);
    assert_eq!(store.last_answers().unwrap(), vec![("codex".to_string(), 1, "dev".to_string(), 0)]);
}

/// The backend is the one recorded AT the end: a window that answered as pi and then runs codex gives codex
/// nothing until codex itself answers, and pi keeps its own answer.
#[test]
fn a_window_switched_from_pi_to_codex_credits_pi_only() {
    let store = Store::open_memory().unwrap();
    let pi_end = turn(&store, "dev", 10_000, &["hello"], "completed");
    store.mark_answered_by("s", "dev", pi_end, "pi", Some(0)).unwrap();
    replied(&store, pi_end);
    // Restarted as codex: its first turn is a /command, then an empty completion that posts nothing.
    let cmd = turn(&store, "dev", 20_000, &["/status"], "completed");
    assert_eq!(store.mark_answered_by("s", "dev", cmd, "codex", Some(0)), Ok(false));
    replied(&store, cmd);
    assert_eq!(store.last_answers().unwrap(), vec![("pi".to_string(), 10, "dev".to_string(), 0)]);
    let codex_end = turn(&store, "dev", 30_000, &["go on"], "completed");
    store.mark_answered_by("s", "dev", codex_end, "codex", Some(0)).unwrap();
    replied(&store, codex_end);
    assert_eq!(store.last_answers().unwrap(), vec![("codex".to_string(), 30, "dev".to_string(), 0), ("pi".to_string(), 10, "dev".to_string(), 0)]);
}

/// Rows from before the column existed read NULL and count for nothing, even when their reply was posted.
#[test]
fn an_end_from_before_the_change_counts_for_nothing() {
    let store = Store::open_memory().unwrap();
    let old = turn(&store, "dev", 1_000, &["hi"], "completed");
    replied(&store, old);
    assert_eq!(store.last_answers().unwrap(), vec![]);
    assert_eq!(store.mark_answered_by("s", "dev", old, "pi", Some(0)), Ok(true), "only a qualifying end is ever marked, once");
    assert_eq!(store.mark_answered_by("s", "dev", old, "codex", Some(0)), Ok(false), "a marked end keeps its backend");
}

/// The fact is durable: a reopened store (a gateway restart) still has it.
#[test]
fn the_last_answer_survives_a_restart() {
    let path = crate::config::test_scratch("tmm-answered").join("state.db");
    {
        let store = Store::open(&path).unwrap();
        let end = turn(&store, "dev", 5_000, &["work"], "completed");
        store.mark_answered_by("s", "dev", end, "kimi", Some(0)).unwrap();
        replied(&store, end);
    }
    let store = Store::open(&path).unwrap();
    assert_eq!(store.last_answers().unwrap(), vec![("kimi".to_string(), 5, "dev".to_string(), 0)]);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}
