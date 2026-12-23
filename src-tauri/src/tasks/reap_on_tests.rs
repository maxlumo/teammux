//! Board #231 (ruling 231-1 (5), amendments (a) and (h)): the reaper's one test helper,
//! `tests::reap_on`, asserts that the global the product reads IS the test's private server
//! before the reaper lists anything. This row calls it with one private server while the global
//! names another, and the helper is red at that assertion. No server here is live: neither socket
//! has had a session made on it, and the one the global names sits in a directory that does not
//! exist, so a helper without its assertion would reach nothing live either (it would list
//! nothing, return, and this row would be red because nothing failed; a helper that listed first
//! is red by the recorded tmux calls).
use super::tests::reap_on;
use crate::tmux::test_support::{GlobalSocket, PrivateTmux};

/// The recorded calls on this row's own sockets. The recorder holds the whole process's, and a watcher another test
/// left may call its own server meanwhile (leader's gate on 984cc436, 2026-12-22: red once on such a capture-pane).
fn on(sockets: &[&str], calls: Vec<(Option<String>, Vec<String>)>) -> Vec<(Option<String>, Vec<String>)> {
    calls.into_iter().filter(|(s, _)| s.as_deref().is_none_or(|s| sockets.contains(&s))).collect()
}

/// A stranger's call while a row records: on a socket whose directory does not exist, so it reaches nothing.
fn stranger() {
    let third = crate::config::test_scratch("tmm-317-third").join("none/s").to_string_lossy().to_string();
    let _ = crate::tmux::run_tmux_on(Some(&third), &["list-sessions"]);
}

#[test]
fn a_row_judges_the_calls_on_its_own_sockets_and_on_no_named_one() {
    let call = |s: Option<&str>| (s.map(str::to_string), vec!["list-panes".to_string()]);
    let all = vec![call(Some("/a")), call(Some("/third")), call(Some("/b")), call(None)];
    assert_eq!(on(&["/a", "/b"], all), vec![call(Some("/a")), call(Some("/b")), call(None)]);
}

#[test]
fn the_reaper_helper_fails_by_name_when_the_global_names_another_server() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "reap-on");
    let other = PrivateTmux::start_unstartable(&scope);
    assert_eq!(crate::tmux::get_socket().as_deref(), Some(other.socket()), "the staging: the global names the other server");
    // The sentinel: every tmux command this process runs while the helper runs is recorded (the
    // tmux seam, board #140), so a helper that listed before it asserted is red here too. The
    // recorder is taken in its own statement, so a missing one fails by name with the seam's lock
    // released (an expect under the lock poisoned it and aborted the run, measured).
    *crate::tmux::CALLS.lock().unwrap() = Some(Vec::new());
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| { stranger(); reap_on(server.socket(), None) }));
    let calls = crate::tmux::CALLS.lock().unwrap().take();
    let calls = on(&[server.socket(), other.socket()], calls.expect("the tmux seam's recorder (tmux::CALLS) was set before the call and is still there"));
    assert!(calls.is_empty(), "no tmux command ran before the refusal: {calls:?}");
    let why = failed.expect_err("a reaper aimed at a server the global does not name is a failure, never a run");
    let why = why.downcast_ref::<String>().cloned().unwrap_or_default();
    assert!(why.starts_with("reap_on: the global names Some("), "{why}");
    assert!(why.contains(other.socket()) && why.contains(server.socket()), "it names both servers: {why}");
    assert!(why.ends_with("the reaper was not run and nothing was listed"), "{why}");
    // The positive control: the recorder SEES. One harmless tmux call through the product's door on
    // the unstartable socket (its directory does not exist, so nothing live is reached) is recorded
    // as exactly that one command.
    *crate::tmux::CALLS.lock().unwrap() = Some(Vec::new());
    let _ = crate::tmux::run_tmux_on(Some(other.socket()), &["list-sessions"]);
    let seen = crate::tmux::CALLS.lock().unwrap().take();
    let seen = on(&[server.socket(), other.socket()], seen.expect("the tmux seam's recorder (tmux::CALLS) was set before the control and is still there"));
    assert_eq!(seen, vec![(Some(other.socket().to_string()), vec!["list-sessions".to_string()])], "the recorder records the one control call");
}

/// A socket that is not a private test server is refused by name even when the global names it:
/// the helper asks `is_private_socket` first, so a caller that hands it the global's own value
/// cannot run the reaper on any server. The path sits in this test's scratch directory, has no
/// server, and its name lacks the private prefix.
#[test]
fn the_reaper_helper_refuses_a_socket_that_is_not_a_private_test_server() {
    let scope = GlobalSocket::hold();
    let not_private = crate::config::test_scratch("not-private").with_extension("sock").to_string_lossy().to_string();
    scope.set(Some(not_private.clone()));
    assert_eq!(crate::tmux::get_socket().as_deref(), Some(not_private.as_str()), "the staging: the global names that path");
    *crate::tmux::CALLS.lock().unwrap() = Some(Vec::new());
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| { stranger(); reap_on(&not_private, None) }));
    let calls = crate::tmux::CALLS.lock().unwrap().take();
    let calls = on(&[&not_private], calls.expect("the tmux seam's recorder (tmux::CALLS) was set before the call and is still there"));
    assert!(calls.is_empty(), "no tmux command ran before the refusal: {calls:?}");
    let why = failed.expect_err("a socket that is not a private test server is a failure, never a run");
    let why = why.downcast_ref::<String>().cloned().unwrap_or_default();
    assert_eq!(why, format!("reap_on: {not_private:?} is not a private test server (tmux::test_support::is_private_socket); the reaper was not run and nothing was listed"));
}
