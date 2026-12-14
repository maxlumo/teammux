//! Board #297b (ruling 297-4 (3), (4)): the one start path with the SCHEDULED policy, on a private tmux the row
//! names. It never creates a session; it applies its directory to a new and a reused window and checks it at each
//! start; it never touches a task of its name in another session or a running one; a failed confirmation after the
//! respawn is 'unconfirmed'. The ordinary door refuses the reserved name.
use super::*;
use crate::tmux::test_support::{GlobalSocket, PrivateTmux};

fn sh(c: &str) -> Vec<String> {
    vec!["sh".into(), "-c".into(), c.into()]
}

fn dir(tag: &str) -> String {
    let d = crate::config::test_scratch(&format!("tmm-297b-{tag}"));
    std::fs::create_dir_all(&d).unwrap();
    std::fs::canonicalize(&d).unwrap().to_string_lossy().to_string()
}

fn finished(name: &str) {
    crate::test_wait::until_saying(
        &format!("{name} finished"),
        std::time::Duration::from_secs(10),
        || find(name).is_some_and(|t| !t.is_running()),
        || format!("{:?}", find(name).map(|t| t.state_str().to_string())),
    );
}

#[test]
fn the_ordinary_door_refuses_a_schedules_name() {
    for name in ["every-1", "every-42"] {
        let e = start(name, &sh("true"), Some("tmm-297b-any"), false, None, &[]).unwrap_err().to_string();
        assert!(e.contains("made by its schedule"), "{name}: {e}");
    }
    assert!(!reserved_name("every-") && !reserved_name("every-1x") && !reserved_name("nightly"), "only every-<digits> is reserved");
}

#[test]
fn a_scheduled_start_never_brings_a_session_up_and_checks_its_directory() {
    let scope = GlobalSocket::hold();
    let _server = PrivateTmux::start(&scope, "r297b-up");
    let d = dir("up");
    // Another session keeps the server up, so the one listing succeeds and the target's absence is what is read.
    tmux::ensure_session(&format!("tmm-297b-keep-{}", std::process::id()), &d).unwrap();
    let gone = format!("tmm-297b-gone-{}", std::process::id());
    assert!(matches!(start_scheduled("every-9001", &sh("true"), &gone, &d, &[]), Scheduled::NotStarted(NOT_UP)));
    assert_eq!(tmux::session_up(&gone), Ok(false), "nothing was created");
    assert!(matches!(start_scheduled("every-9001", &sh("true"), &gone, "/no/such/dir-297b", &[]), Scheduled::NotStarted(DIR_GONE)));
    assert!(matches!(start_scheduled("every-9001", &sh("true"), &gone, "relative/dir", &[]), Scheduled::NotStarted(DIR_GONE)));
}

#[test]
fn the_directory_is_applied_to_a_new_and_a_reused_window_and_another_sessions_task_is_never_touched() {
    let scope = GlobalSocket::hold();
    let _server = PrivateTmux::start(&scope, "r297b-dir");
    let (a, b) = (dir("a"), dir("b"));
    let session = format!("tmm-297b-s-{}", std::process::id());
    tmux::ensure_session(&session, &a).unwrap();
    let name = "every-9002";
    assert!(matches!(start_scheduled(name, &sh("pwd"), &session, &a, &[]), Scheduled::Started(_)), "a new window");
    finished(name);
    assert!(logs(name, 5, None).unwrap().contains(&a), "{}", logs(name, 5, None).unwrap());
    assert!(matches!(start_scheduled(name, &sh("pwd"), &session, &b, &[]), Scheduled::Started(_)), "the finished window reused");
    finished(name);
    assert!(logs(name, 5, None).unwrap().contains(&b), "the reused window runs in the stored directory: {}", logs(name, 5, None).unwrap());
    let other = format!("tmm-297b-o-{}", std::process::id());
    tmux::ensure_session(&other, &a).unwrap();
    let before = find(name).unwrap();
    assert!(matches!(start_scheduled(name, &sh("pwd"), &other, &a, &[]), Scheduled::NotStarted(ELSEWHERE)));
    let after = find(name).unwrap();
    assert_eq!((after.pane, after.session, after.run), (before.pane, before.session, before.run), "untouched");
    assert!(matches!(start_scheduled("every-9003", &sh("sleep 30"), &session, &a, &[]), Scheduled::Started(_)));
    assert!(matches!(start_scheduled("every-9003", &sh("true"), &session, &a, &[]), Scheduled::NotStarted(STILL_GOING)), "a running one is never replaced");
}

/// The deciding edge (ruling 297-4 (4)): the respawn was attempted, then the final id could not be published (a later
/// transition planted at the existing seam): 'unconfirmed', never 'not started'.
#[test]
fn a_start_whose_confirmation_fails_after_the_respawn_is_unconfirmed() {
    let scope = GlobalSocket::hold();
    let _server = PrivateTmux::start(&scope, "r297b-unc");
    let d = dir("unc");
    let session = format!("tmm-297b-u-{}", std::process::id());
    tmux::ensure_session(&session, &d).unwrap();
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            *BEFORE_PUBLISH.lock().unwrap() = None;
        }
    }
    let _reset = Reset;
    *BEFORE_PUBLISH.lock().unwrap() = Some(Box::new(|pane: &str| {
        tmux::run_tmux(&["set-option", "-w", "-t", pane, OPT_RUN, "starting:another"]).expect("a later transition");
    }));
    assert!(matches!(start_scheduled("every-9004", &sh("sleep 5"), &session, &d, &[]), Scheduled::Unconfirmed));
}

/// The verbs `f` sent to `socket`, recorded by the tmux seam (board #140).
fn verbs(socket: &str, f: impl FnOnce() -> Scheduled) -> (Scheduled, Vec<String>) {
    *tmux::CALLS.lock().unwrap() = Some(Vec::new());
    let r = f();
    let calls = tmux::CALLS.lock().unwrap().take().unwrap_or_default();
    (r, calls.into_iter().filter(|(s, _)| s.as_deref() == Some(socket)).filter_map(|(_, a)| a.into_iter().next()).collect())
}

const NEVER: [&str; 4] = ["kill-window", "kill-pane", "kill-session", "new-session"];

/// Ruling 297-6 (1): under the scheduled policy the ordinary match is never entered. On the recorder, in each case of
/// its own closed match, no kill and no session creation is issued: the listing failed; a task of the name in
/// another session; a running one and a transitional one in the exact session; a dead one there (its pane reused);
/// none, with the session gone and with it up (a new window, the positive control that the recorder records).
#[test]
fn the_scheduled_start_issues_no_kill_and_no_session_creation_in_any_case() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r297b-rec");
    let sock = server.socket().to_string();
    let d = dir("rec");
    let pid = std::process::id();
    let (here, there) = (format!("tmm-297b-rh-{pid}"), format!("tmm-297b-rt-{pid}"));
    tmux::ensure_session(&here, &d).unwrap();
    tmux::ensure_session(&there, &d).unwrap();
    let clean = |case: &str, calls: &[String]| assert!(!calls.iter().any(|v| NEVER.contains(&v.as_str())), "{case}: {calls:?}");

    assert!(matches!(start_scheduled("every-9101", &sh("true"), &there, &d, &[]), Scheduled::Started(_)));
    finished("every-9101");
    let (r, calls) = verbs(&sock, || start_scheduled("every-9101", &sh("true"), &here, &d, &[]));
    assert!(matches!(r, Scheduled::NotStarted(ELSEWHERE)), "{r:?}");
    clean("another session's dead task", &calls);
    assert_eq!(find("every-9101").unwrap().session, there, "untouched");

    assert!(matches!(start_scheduled("every-9102", &sh("sleep 30"), &here, &d, &[]), Scheduled::Started(_)));
    let (r, calls) = verbs(&sock, || start_scheduled("every-9102", &sh("true"), &here, &d, &[]));
    assert!(matches!(r, Scheduled::NotStarted(STILL_GOING)), "running: {r:?}");
    clean("running", &calls);

    {
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) {
                *BEFORE_PUBLISH.lock().unwrap() = None;
            }
        }
        let _reset = Reset;
        *BEFORE_PUBLISH.lock().unwrap() = Some(Box::new(|pane: &str| {
            tmux::run_tmux(&["set-option", "-w", "-t", pane, OPT_RUN, "starting:another"]).expect("a later transition");
        }));
        assert!(matches!(start_scheduled("every-9103", &sh("true"), &here, &d, &[]), Scheduled::Unconfirmed));
    }
    let (r, calls) = verbs(&sock, || start_scheduled("every-9103", &sh("true"), &here, &d, &[]));
    assert!(matches!(r, Scheduled::NotStarted(STILL_GOING)), "transitional: {r:?}");
    clean("transitional", &calls);

    assert!(matches!(start_scheduled("every-9104", &sh("true"), &here, &d, &[]), Scheduled::Started(_)));
    finished("every-9104");
    let pane = find("every-9104").unwrap().pane;
    let (r, calls) = verbs(&sock, || start_scheduled("every-9104", &sh("true"), &here, &d, &[]));
    assert!(matches!(r, Scheduled::Started(_)), "dead: {r:?}");
    clean("dead, reused", &calls);
    assert!(!calls.iter().any(|v| v == "new-window"), "its pane reused: {calls:?}");
    assert_eq!(find("every-9104").unwrap().pane, pane);

    let gone = format!("tmm-297b-rg-{pid}");
    let (r, calls) = verbs(&sock, || start_scheduled("every-9105", &sh("true"), &gone, &d, &[]));
    assert!(matches!(r, Scheduled::NotStarted(NOT_UP)), "none, session gone: {r:?}");
    clean("none, session gone", &calls);
    assert_eq!(tmux::session_up(&gone), Ok(false));

    let (r, calls) = verbs(&sock, || start_scheduled("every-9106", &sh("true"), &here, &d, &[]));
    assert!(matches!(r, Scheduled::Started(_)), "none: {r:?}");
    clean("none, a new window", &calls);
    assert!(calls.iter().any(|v| v == "new-window"), "the recorder records: {calls:?}");

    let shut = std::path::PathBuf::from(dir("rec-shut")).join("closed");
    std::fs::create_dir_all(&shut).unwrap();
    std::fs::set_permissions(&shut, std::os::unix::fs::PermissionsExt::from_mode(0o000)).unwrap();
    struct Reopen(std::path::PathBuf);
    impl Drop for Reopen {
        fn drop(&mut self) {
            let _ = std::fs::set_permissions(&self.0, std::os::unix::fs::PermissionsExt::from_mode(0o700));
        }
    }
    let _reopen = Reopen(shut.clone());
    let denied = shut.join("sock").to_string_lossy().to_string();
    scope.set(Some(denied.clone()));
    let (r, calls) = verbs(&denied, || start_scheduled("every-9107", &sh("true"), &here, &d, &[]));
    assert!(matches!(r, Scheduled::NotStarted(TASKS_UNREAD)), "the listing failed: {r:?}");
    clean("the listing failed", &calls);
    assert_eq!(calls, vec!["list-windows".to_string()], "one listing, then nothing");
}
