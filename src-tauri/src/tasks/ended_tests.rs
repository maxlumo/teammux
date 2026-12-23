//! Board #317: a task that ends by itself has its exit code and its one wake. tmux 3.2a with libutempter loses the end of
//! a process whose pty closed first: no code, no `pane-died`, no wake, until another child of the server ends.
use super::*;
use crate::test_wait::until;
use crate::tmux::test_support::{GlobalSocket, PrivateTmux};
use std::time::Duration;

const SECS: Duration = Duration::from_secs(10);

fn sh(c: String) -> Vec<String> {
    vec!["sh".into(), "-c".into(), c]
}

/// The order itself, made every time: a task that closes its tty and works on. Its pty must not be the first to end.
#[test]
fn a_task_that_closed_its_tty_runs_until_its_process_ends_and_has_its_code() {
    let scope = GlobalSocket::hold();
    let _server = PrivateTmux::start(&scope, "r317-tty");
    let d = crate::config::test_scratch("tmm-317-tty");
    std::fs::create_dir_all(&d).unwrap();
    let name = format!("tmm-317-tty-{}", std::process::id());
    let (at, go) = (d.join("closed"), d.join("go"));
    // It waits for its pipe to hold the tty (its own second child), then closes every end of its own.
    let cmd = format!("until [ -e '{0}/held' ]; do sleep 0.01; done; exec 0<&- 1>&- 2>&-; : > '{1}'; until [ -e '{2}' ]; do sleep 0.01; done; exit 5", d.display(), at.display(), go.display());
    let task = start(&name, &sh(cmd), Some("tmm-317"), true, None, &[]).expect("starts");
    let tty = tmux::run_tmux(&["display-message", "-p", "-t", &task.pane, "#{pane_tty}"]).unwrap().trim().to_string();
    let holders = || {
        let out = std::process::Command::new("ps").args(["-eo", "pid=,args="]).output().unwrap();
        String::from_utf8_lossy(&out.stdout).lines().filter(|l| l.trim_end().ends_with(" cat")).filter_map(|l| l.split_whitespace().next().map(str::to_string))
            .filter(|pid| std::fs::read_link(format!("/proc/{pid}/fd/3")).is_ok_and(|p| p.to_string_lossy() == tty)).count()
    };
    until("the pipe holds the tty", SECS, || holders() == 1);
    std::fs::write(d.join("held"), "").unwrap();
    until("the task closed its tty", SECS, || at.exists());
    // tmux has answered more than one command since: an end of the pty would have been seen.
    for _ in 0..20 {
        assert_eq!(find(&name).unwrap().state, State::Running, "its process runs");
    }
    std::fs::write(&go, "").unwrap();
    until("the task ended", SECS, || find(&name).is_some_and(|t| !t.is_running()));
    assert_eq!(find(&name).unwrap().state, State::Exited(5));
    let _ = remove(&name);
    let _ = std::fs::remove_dir_all(&d);
}

/// Forty tasks that end in one instant, with no wake and then each with one: every one has its code, and its one wake.
/// They end after every start's own child has, so nothing but their own ends makes tmux look again.
#[test]
fn tasks_that_end_together_each_have_their_code_and_one_wake() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r317-many");
    let d = crate::config::test_scratch("tmm-317-many");
    std::fs::create_dir_all(&d).unwrap();
    let names: Vec<String> = (0..40).map(|i| format!("tmm-317-m{i}-{}", std::process::id())).collect();
    let not_five = || list().into_iter().filter(|t| t.state != State::Exited(5)).map(|t| format!("{} {}", t.name, t.state_str())).collect::<Vec<_>>();
    for woken in [false, true] {
        let (go, log) = (d.join(format!("go-{woken}")), d.join(format!("wakes-{woken}")));
        for name in &names {
            let wake = format!("echo {name}:#{{pane_dead_status}} >> '{}'", log.display());
            start(name, &sh(format!("until [ -e '{}' ]; do sleep 0.01; done; exit 5", go.display())), Some("tmm-317"), true, woken.then_some(wake.as_str()), &[]).expect("starts");
        }
        let tmux_pid = server.run(&["display-message", "-p", "#{pid}"]).unwrap().trim().to_string();
        let nudges = || {
            let out = std::process::Command::new("ps").args(["-eo", "ppid=,args="]).output().unwrap();
            String::from_utf8_lossy(&out.stdout).lines().filter(|l| l.split_whitespace().next() == Some(&tmux_pid) && l.trim_end().ends_with(NUDGE)).count()
        };
        until("the starts' own children ended", SECS, || nudges() == 0);
        std::fs::write(&go, "").unwrap();
        crate::test_wait::until_saying("every task has its code", SECS, || not_five().is_empty(), || format!("{:?}", not_five()));
        let mut want: Vec<String> = names.iter().filter(|_| woken).map(|n| format!("{n}:5")).collect();
        want.sort();
        let wakes = || { let mut w: Vec<String> = std::fs::read_to_string(&log).unwrap_or_default().lines().map(str::to_string).collect(); w.sort(); w };
        crate::test_wait::until_saying("each wake ran", SECS, || wakes().len() >= want.len(), || format!("{:?}", wakes()));
        assert_eq!(wakes(), want, "once each, with the code");
    }
    for name in &names {
        let _ = remove(name);
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// The other two parts are pinned as set, not by their effect, which comes in bursts (24 of 1,000 short runs without
/// the first; without the second, most rounds of twenty lose none and one lost fourteen): the start's own child, in
/// the respawn's list, and the child at the end of a task that has no wake.
#[test]
fn a_start_brings_a_child_that_ends_after_it_and_a_task_with_no_wake_one_at_its_end() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r317-nudge");
    let name = format!("tmm-317-nudge-{}", std::process::id());
    *tmux::CALLS.lock().unwrap() = Some(Vec::new());
    let started = start(&name, &sh("true".into()), Some("tmm-317"), true, None, &[]);
    let calls = tmux::CALLS.lock().unwrap().take().unwrap_or_default();
    started.expect("starts");
    let list: Vec<&String> = calls.iter().filter(|(s, _)| s.as_deref() == Some(server.socket())).filter_map(|(_, a)| a.last()).filter(|c| c.contains("'respawn-window'")).collect();
    assert_eq!(list.len(), 1, "{calls:?}");
    let after = list[0].split_once(" ; ").expect("a list").1;
    assert!(after.starts_with("'pipe-pane' ") && after.ends_with(" ; 'run-shell' '-b' 'sleep 1'"), "{after}");
    let hooks = server.run(&["show-hooks", "-p", "-t", &find(&name).unwrap().pane]).unwrap();
    assert!(hooks.lines().any(|l| l.starts_with("pane-died") && l.trim_end().ends_with("run-shell -b true")), "{hooks}");
    let _ = remove(&name);
}
