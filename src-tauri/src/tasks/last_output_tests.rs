//! Board #314: a finished task keeps its last output. tmux marks a pane dead on its process's end alone and closes the
//! pty with what it had not read yet, unless the pane has a pipe (server.c `server_child_exited`, window.c
//! `window_pane_destroy_ready`; 3.2a and 3.6a). The row makes that state every time: the server is paused, the task
//! writes more than one read's worth and ends, and only then the server goes on, with both waiting for it.
use super::*;
use crate::test_wait::until;
use crate::tmux::test_support::{GlobalSocket, PrivateTmux};
use std::time::Duration;

/// The private server, paused; it goes on when this drops, a failed row included.
struct Paused(libc::pid_t);
impl Paused {
    fn hold(server: &PrivateTmux) -> Self {
        let pid = server.run(&["display-message", "-p", "#{pid}"]).unwrap().trim().parse().unwrap();
        assert_eq!(unsafe { libc::kill(pid, libc::SIGSTOP) }, 0);
        Paused(pid)
    }
}
impl Drop for Paused {
    fn drop(&mut self) {
        unsafe { libc::kill(self.0, libc::SIGCONT) };
    }
}

/// Ended and not yet reaped by its paused parent, the tmux server.
fn ended(pid: &str) -> bool {
    let out = std::process::Command::new("ps").args(["-o", "stat=", "-p", pid]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().starts_with('Z')
}

#[test]
fn a_task_that_ends_while_tmux_is_behind_keeps_its_last_output() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r314");
    let d = crate::config::test_scratch("tmm-314");
    std::fs::create_dir_all(&d).unwrap();
    let name = format!("tmm-314-{}", std::process::id());
    let secs = Duration::from_secs(10);
    // A new window, then the same window reused: a run's pipe is its own.
    for run in ["first", "second"] {
        let (go, seen) = (d.join(format!("{run}-go")), d.join(format!("{run}-seen")));
        let cmd = format!("until [ -e '{}' ]; do sleep 0.01; done; seq 1500; echo last-of-{run}; exit 7", go.display());
        // What a wake reads: the pane at its own death.
        let wake = format!("tmux -S {} capture-pane -p -t '#{{pane_id}}' > '{}.part'; mv '{}.part' '{}'", server.socket(), seen.display(), seen.display(), seen.display());
        let task = start(&name, &["sh".into(), "-c".into(), cmd], Some("tmm-314"), true, Some(&wake), &[]).expect("starts");
        {
            let _paused = Paused::hold(&server);
            std::fs::write(&go, "").unwrap();
            until(&format!("the {run} run ended"), secs, || ended(&task.pid.to_string()));
        }
        until(&format!("the {run} run is dead"), secs, || find(&name).is_some_and(|t| !t.is_running()));
        assert_eq!(find(&name).unwrap().state, State::Exited(7), "{run}: its exit code is its own");
        let tail = logs(&name, 2, None).unwrap();
        let last: Vec<&str> = tail.lines().map(str::trim_end).collect();
        assert_eq!(last, ["1500".to_string(), format!("last-of-{run}")], "{run}: the logs' last lines");
        until(&format!("the {run} run's wake"), secs, || seen.exists());
        assert!(std::fs::read_to_string(&seen).unwrap().contains(&format!("last-of-{run}")), "{run}: the wake's read has them too");
    }
    let _ = remove(&name);
    let _ = std::fs::remove_dir_all(&d);
}
