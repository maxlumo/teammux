//! Board #231 (ruling 231-2 with note 39 (a)): every rig's start goes through ONE door,
//! `test_support::start_session`, which fails BY NAME when tmux cannot start the session:
//! Rust's summary has no skipped count, so a rig that returned None let its test return early
//! and read as a pass. The eleven starts return their rig, so the compiler holds their callers.
//! The door's one negative row is staged on a server whose socket sits in a directory that does
//! not exist: no tmux server can start there, and nothing live is contacted.
use super::test_support::{GlobalSocket, PrivateTmux};

#[test]
fn a_rig_whose_session_cannot_start_fails_by_its_name_with_what_tmux_said() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start_unstartable(&scope);
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        server.start_session("the named rig", &["new-session", "-d", "-s", "never", "cat"]);
    }));
    let why = failed.expect_err("a session that cannot start is a failure, never a return");
    let why = why.downcast_ref::<String>().cloned().unwrap_or_default();
    assert!(why.starts_with("the named rig: its tmux session did not start ("), "{why}");
    // NAMED LIMIT (reviewer, #231 note 45): these are tmux 3.2a's and 3.6a's words; another tmux may
    // word it otherwise, and this row would then be red by its words, not by a dead start.
    assert!(why.contains("stderr \"error c"), "tmux's own words are in the failure (error creating, or error connecting when new-session exited 0 as 3.2a does here): {why}");
    assert!(why.contains(server.socket()), "and it names the socket it tried: {why}");
}

/// The door needs the session's name to check that it started, and refuses before tmux runs
/// without it. No server and no scope: the socket named is a path in a directory that does not
/// exist, so even a door that ran tmux would reach nothing live.
#[test]
fn a_start_with_no_session_name_is_refused_before_tmux_runs() {
    let nowhere = crate::config::test_scratch("tmm-test-no-such-dir/tmm-test-nameless").with_extension("sock");
    let refused = std::panic::catch_unwind(|| {
        super::test_support::start_session("the nameless rig", Some(&nowhere.to_string_lossy()), &["new-session", "-d", "cat"]);
    });
    let why = refused.expect_err("a start the door cannot check is refused, never a return");
    let why = why.downcast_ref::<String>().cloned().unwrap_or_default();
    assert_eq!(why, "the nameless rig: start_session needs the session's name (`-s <name>`) to check that it started; nothing was run");
}
