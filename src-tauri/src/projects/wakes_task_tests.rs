//! Board #297b: a repeating COMMAND through `schedule_task` and its three occurrence steps (ruling 297-5). The set
//! refuses by name (the bounds, the argument list, the directory, a pair outside the five or given twice, a task of
//! the derived name); the pairs are stored with the launcher's clearing and never listed; the list shows the
//! argument list; an argument holding an address names nobody; a run of skips, read from the positive closed list,
//! is said once, a claim's 'starting' neither breaking nor starting one.
use super::*;

fn session() -> String {
    super::super::tests::use_test_store();
    format!("wake-task-{}", uuid::Uuid::new_v4())
}

fn dir() -> String {
    let d = crate::config::test_scratch("tmm-297b-wakes");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::canonicalize(&d).unwrap().to_string_lossy().to_string()
}

fn argv(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

fn pair(k: &str, v: &str) -> (String, String) {
    (k.to_string(), v.to_string())
}

fn task(session: &str, argv: &[String], cwd: &str, pairs: &[(String, String)], every: i64, taken: &[String]) -> Result<Wake, String> {
    schedule_task(&TaskSchedule { session, sender: "lead", argv, cwd, pairs, every, due: None }, taken)
}

fn set(s: &str, args: &[&str], pairs: &[(String, String)]) -> Result<Wake, String> {
    task(s, &argv(args), &dir(), pairs, 600, &[])
}

#[test]
fn the_set_refuses_by_name_and_touches_nothing() {
    let s = session();
    let d = dir();
    let refused = |every: i64, args: &[&str], cwd: &str, pairs: &[(String, String)]| task(&s, &argv(args), cwd, pairs, every, &[]).unwrap_err();
    assert_eq!(refused(300, &["true"], &d, &[]), "a repeating command can be at most once every 10 minutes (--every 10m or longer)");
    assert_eq!(refused(8 * 86400, &["true"], &d, &[]), "a repeating command must come at least once every 7 days (--every 7d or shorter)");
    assert_eq!(refused(600, &[], &d, &[]), "a repeating command needs a command: tmm task start --every 1d -- <cmd…>");
    assert_eq!(refused(600, &["true"], "relative/dir", &[]), "its working directory must be an existing absolute directory");
    assert_eq!(refused(600, &["true"], "/no/such/dir-297b", &[]), "its working directory must be an existing absolute directory");
    assert_eq!(refused(600, &["true"], &d, &[pair("HOME", "/h")]), "HOME is not an identity a repeating command may carry (TMM_PROJECT, TMM_AGENT, XDG_CONFIG_HOME, TMM_SERVER, TMM_SOCKET)");
    assert_eq!(refused(600, &["true"], &d, &[pair("TMM_AGENT", "a"), pair("TMM_AGENT", "b")]), "TMM_AGENT is given twice");
    assert!(list_answer(Some(&s)).unwrap()["wakes"].as_array().unwrap().is_empty(), "nothing was set");
}

/// The collision is read against the id actually allocated (validator-2, note 59 (1)): every name the next ids can
/// take is "taken", so the set is refused by that name and rolled back.
#[test]
fn a_task_of_the_derived_name_refuses_the_set() {
    let s = session();
    let first = set(&s, &["true"], &[]).unwrap().id;
    let taken: Vec<String> = (first + 1..first + 2000).map(crate::tasks::scheduled_name).collect();
    let e = task(&s, &argv(&["true"]), &dir(), &[], 600, &taken).unwrap_err();
    let n: i64 = e.strip_prefix("a task named every-").and_then(|r| r.split(' ').next()).and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("{e}"));
    assert!(n > first, "{e}");
    assert_eq!(e, format!("a task named every-{n} already exists; nothing was set (tmm task stop every-{n} first)"));
    let ids: Vec<i64> = list_answer(Some(&s)).unwrap()["wakes"].as_array().unwrap().iter().map(|w| w["id"].as_i64().unwrap()).collect();
    assert_eq!(ids, vec![first], "the refused set left no row");
}

/// The launcher's clearing (`tasks::starter_env`): the four TMM names always stored, empty when absent or empty;
/// XDG_CONFIG_HOME only when given. No list shows a pair or the directory; the list shows the argument list.
#[test]
fn the_pairs_are_stored_with_the_launchers_clearing_and_never_listed() {
    let s = session();
    let sentinel = format!("SENTINEL-{}", uuid::Uuid::new_v4().simple());
    let w = set(&s, &["sh", "-c", "echo hi"], &[pair("TMM_AGENT", &sentinel), pair("TMM_SERVER", "")]).unwrap();
    let stored: Vec<(String, String)> = serde_json::from_str(w.pairs_json.as_deref().unwrap()).unwrap();
    assert_eq!(stored, vec![pair("TMM_PROJECT", ""), pair("TMM_AGENT", &sentinel), pair("TMM_SERVER", ""), pair("TMM_SOCKET", "")]);
    let with_config = set(&s, &["true"], &[pair("XDG_CONFIG_HOME", "/cfg-297b")]).unwrap();
    assert!(with_config.pairs_json.as_deref().unwrap().contains(r#"["XDG_CONFIG_HOME","/cfg-297b"]"#), "{:?}", with_config.pairs_json);
    let listed = list_answer(Some(&s)).unwrap();
    let row = listed["wakes"].as_array().unwrap().iter().find(|r| r["id"] == w.id).unwrap().clone();
    assert_eq!(row["argv"], serde_json::json!(["sh", "-c", "echo hi"]));
    assert_eq!(row["body"], format!("task every-{}", w.id));
    let text = listed.to_string();
    assert!(!text.contains(&sentinel) && !text.contains("pairs") && !text.contains("\"cwd\""), "{text}");
}

/// No reader takes a recipient from a command row: an argument holding '@dev' names nobody.
#[test]
fn an_address_in_an_argument_names_nobody() {
    let s = session();
    let w = set(&s, &["tmm", "send", "@dev hello"], &[]).unwrap();
    assert!(!w.body.contains('@'), "{}", w.body);
    for name in ["dev", "lead", "all"] {
        assert!(!addressed_to(&w, name), "{name}");
    }
    // Whatever its body holds, a row with an argument list is a command and addresses nobody (one reading).
    let odd = Wake { body: "@dev @all x".into(), ..w };
    assert!(!addressed_to(&odd, "dev") && !addressed_to(&odd, "lead"));
}

/// The five words in their order, the first that applies being the word (two that apply: the earlier).
#[test]
fn the_five_words_before_the_claim_are_read_in_their_order() {
    let task = |run: &str, state: crate::tasks::State| crate::tasks::Task {
        name: "every-1".into(),
        session: "p".into(),
        window: "@1".into(),
        pane: "%1".into(),
        cmd: "sh".into(),
        state,
        pid: "1".into(),
        started: 1,
        dead_at: 0,
        wake_error: String::new(),
        dead_stamp: 0,
        run: run.into(),
    };
    let running = || Ok(Some(task("r1", crate::tasks::State::Running)));
    let unread = || Err::<Option<crate::tasks::Task>, String>("no server".into());
    assert_eq!(task_before_claim(Err("denied".into()), running), Some("skipped: whether its project is up could not be read"));
    assert_eq!(task_before_claim(Ok(false), running), Some("skipped: its project is not up"), "not up AND still going: the earlier word");
    assert_eq!(task_before_claim(Ok(true), unread), Some("skipped: whether the previous run is still going could not be read"));
    assert_eq!(task_before_claim(Ok(true), || Ok(Some(task("starting:x", crate::tasks::State::Running)))), Some("skipped: its previous start was not confirmed (stopping its task clears it)"));
    assert_eq!(task_before_claim(Ok(true), running), Some("skipped: the previous run is still going"));
    assert_eq!(task_before_claim(Ok(true), || Ok(Some(task("r1", crate::tasks::State::Exited(0))))), None, "a finished run: claim it");
    assert_eq!(task_before_claim(Ok(true), || Ok(None)), None, "no task yet: claim it");
}

/// One occurrence: `word` either a skip before the claim or a start's result after it. The room's `[tmm]` lines.
fn occur(id: i64, word: &str) {
    let due = now();
    crate::projects::restore_hold::with_store_for_test(|s| s.exec_test_sql(&format!("UPDATE wakes SET due_at = {due} WHERE id = {id}"))).unwrap();
    if word.starts_with("skipped: ") {
        let word: &'static str = [SKIP_NOT_UP, SKIP_STILL_GOING].into_iter().find(|w| *w == word).unwrap();
        task_skip(id, due, word).unwrap().expect("written");
    } else {
        let (w, prior) = task_claim(id, due).unwrap().expect("claimed");
        if word != "starting" {
            task_result(&w, due, word, prior.as_deref()).unwrap().expect("written");
        }
    }
}

fn lines(s: &str) -> Vec<String> {
    let room = crate::projects::rooms::session_room(s).unwrap();
    crate::projects::rooms::history_page(&room, None, 50)["messages"].as_array().unwrap().iter().map(|m| m["body"].as_str().unwrap().to_string()).filter(|b| b.starts_with("[tmm] wake")).collect()
}

/// The reviewer's three run-rule rows (note 61, answered in note 64).
#[test]
fn a_run_of_skips_is_said_once_and_a_claims_starting_neither_breaks_nor_starts_one() {
    let gone = "not started: its directory is gone";
    let s = session();
    let id = set(&s, &["true"], &[]).unwrap().id;
    for word in ["started", "started", gone, gone] {
        occur(id, word);
    }
    assert_eq!(lines(&s), vec![format!("[tmm] wake #{id} (every 10m: task every-{id}) {gone}")], "started, started, not started, not started: one line");

    let s = session();
    let id = set(&s, &["true"], &[]).unwrap().id;
    occur(id, "starting");
    occur(id, SKIP_STILL_GOING);
    assert_eq!(lines(&s), vec![format!("[tmm] wake #{id} (every 10m: task every-{id}) {SKIP_STILL_GOING}")], "a stale starting, then a skip: one line");

    let s = session();
    let id = set(&s, &["true"], &[]).unwrap().id;
    for word in [gone, "started", gone] {
        occur(id, word);
    }
    assert_eq!(lines(&s).len(), 2, "not started, started, not started: two lines: {:?}", lines(&s));
    assert!(!is_skip(Some("starting")) && !is_skip(Some("started")) && !is_skip(Some("posted")));
    assert!(is_skip(Some(UNCONFIRMED)) && is_skip(Some(gone)) && is_skip(Some(SKIP_START_UNCONFIRMED)));
}

/// Ruling 297-6 (3): 'not started' is a CLOSED list with one definition. Every producing reason, iterated from the one
/// list, makes a run word; a lookalike (no reason, an unknown one, a reason with a trailing blank) does not.
#[test]
fn not_started_is_a_closed_list_asked_as_a_whole_word() {
    assert_eq!(NOT_STARTED_REASONS.len(), 7);
    for reason in NOT_STARTED_REASONS {
        assert!(is_skip(Some(&not_started(reason))), "{reason}");
    }
    for lookalike in ["not started: ", "not started: the moon is full", "not started: its project is not up ", "not started:its project is not up"] {
        assert!(!is_skip(Some(lookalike)), "{lookalike:?}");
    }
    assert_eq!(not_started(crate::tasks::TASKS_UNREAD), "not started: the tasks could not be read");
    assert_eq!(not_started(STORED_UNREAD), "not started: its stored command could not be read");
}
