//! The processes in a pane's terminal FOREGROUND process group, each with
//! its WHOLE argument list (board #220, rulings 220-8, 220-9, 220-11), and
//! the one definition of "this CLI takes typed text now" built on it (board
//! #225, ruling 225-1: `takes_text`). Moved here from `restore_hold/` so the
//! start hold, the spawn waiter, pi's SessionStart release and the restore
//! all reach the same reader.
//! The pane's own process (its shell) names its terminal's foreground group
//! (`tpgid`); a member is a process of that group descending from it. A
//! process in the background of the shell, or in another session (codex's
//! persistent app-server daemon), is not a member. The argument list is read
//! whole for one pid (Linux: `/proc/<pid>/cmdline`, every boundary kept;
//! macOS: `ps -ww`, a named limit, see `argv`), never the 160-character
//! display chain of the pane listing.
//! Anything that cannot be read is `None`: the caller keeps the hold.

use std::collections::HashMap;

/// pid → (ppid, pgid, tpgid), from one `ps` of the whole table.
type Table = HashMap<u32, (u32, i64, i64)>;

fn table() -> Option<Table> {
    let out = std::process::Command::new("ps").args(["-axo", "pid=,ppid=,pgid=,tpgid="]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let mut t = Table::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        let [pid, ppid, pgid, tpgid] = f[..] else { continue };
        t.insert(pid.parse().ok()?, (ppid.parse().ok()?, pgid.parse().ok()?, tpgid.parse().ok()?));
    }
    Some(t)
}

/// Does `pid` descend from `root` (or is it `root`)?
fn descends(t: &Table, mut pid: u32, root: u32) -> bool {
    for _ in 0..64 {
        if pid == root {
            return true;
        }
        match t.get(&pid) {
            Some(&(ppid, _, _)) if ppid != pid && ppid != 0 => pid = ppid,
            _ => return false,
        }
    }
    false
}

/// One process's whole argument list. Linux: `/proc/<pid>/cmdline` is the
/// arguments each ended by a NUL; only the final terminator is dropped, so an
/// EMPTY argument stays one (validator-2, note 63: dropping every empty one
/// joined `resume` to an id two places on). macOS, a NAMED LIMIT (ruling
/// 220-12): the list is read from `ps` as one line and split on whitespace,
/// so argument boundaries are not preserved there; it differs from the truth
/// only when an argument itself holds whitespace, which the product's own
/// launch line never has around the id. Not measured on a Mac.
pub(crate) fn argv(pid: u32) -> Option<Vec<String>> {
    #[cfg(target_os = "linux")]
    {
        argv_of_cmdline(&std::fs::read(format!("/proc/{pid}/cmdline")).ok()?)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let out = std::process::Command::new("ps").args(["-ww", "-o", "args=", "-p", &pid.to_string()]).output().ok()?;
        let v: Vec<String> = String::from_utf8_lossy(&out.stdout).split_whitespace().map(str::to_string).collect();
        (out.status.success() && !v.is_empty()).then_some(v)
    }
}

/// `cmdline`'s bytes → the arguments, the final terminator dropped and every
/// other boundary kept; `None` for an empty read.
pub(crate) fn argv_of_cmdline(raw: &[u8]) -> Option<Vec<String>> {
    if raw.is_empty() {
        return None;
    }
    let body = raw.strip_suffix(&[0]).unwrap_or(raw);
    Some(body.split(|b| *b == 0).map(|a| String::from_utf8_lossy(a).into_owned()).collect())
}

/// The whole argument lists of the foreground group of the terminal whose
/// first process is `pane_pid`; `None` when the table or that process
/// cannot be read, or the terminal has no foreground group. A member whose
/// arguments cannot be read is left out (it cannot be evidence).
pub(crate) fn foreground_argvs(pane_pid: u32) -> Option<Vec<Vec<String>>> {
    let t = table()?;
    let &(_, _, tpgid) = t.get(&pane_pid)?;
    if tpgid <= 0 {
        return None;
    }
    let mut members: Vec<u32> = t.iter().filter(|(&pid, &(_, pgid, _))| pgid == tpgid && descends(&t, pid, pane_pid)).map(|(&pid, _)| pid).collect();
    members.sort_unstable();
    Some(members.into_iter().filter_map(argv).collect())
}

/// Is a process of `pane_pid`'s terminal foreground group running `b`'s CLI
/// (its program by the product's one derivation, `agents::argv_agent`, on
/// each whole argument list)? Unreadable is no.
pub(crate) fn cli_in_foreground(pane_pid: u32, b: crate::backends::Backend) -> bool {
    foreground_argvs(pane_pid).is_some_and(|fg| fg.iter().any(|argv| super::agents::argv_agent(argv).is_some_and(|a| a.backend == b.name())))
}

/// THE definition of "`b`'s CLI in pane `pane` takes typed text now" (board
/// #225, rulings 225-1 and 225-2), for every caller: the CLI's own screen
/// says so (`Backend::composer_ready`, read first), and only then its process
/// door (`owns_input`). No process is read on a capture that is not ready.
pub(crate) fn takes_text(b: crate::backends::Backend, pane: &str, screen: &str) -> bool {
    b.composer_ready(screen) && owns_input(pane, b)
}

/// The process half, by `b`'s own door (`Backend::input_owner`, ruling
/// 225-2) for `pane` on the current server: its CLI in the pane terminal's
/// foreground group (by the pane's first process); dsh's pid-bound readiness
/// file in its managed home; or, where the process was not yet observed on
/// the real CLI, nothing more than the screen. A pane that cannot be read is
/// no. pi's SessionStart release asks it too (its screen releases nothing).
pub(crate) fn owns_input(pane: &str, b: crate::backends::Backend) -> bool {
    use crate::backends::InputOwner;
    let pane_pid = || crate::tmux::pane_format(pane, "#{pane_pid}").and_then(|p| p.parse::<u32>().ok());
    match b.input_owner() {
        InputOwner::NotYet => true,
        InputOwner::Foreground => pane_pid().is_some_and(|pid| cli_in_foreground(pid, b)),
        InputOwner::ReadyFile => pane_home(pane).zip(pane_pid()).is_some_and(|(home, pid)| b.input_ready(&home, Some(pid)) == Some(true)),
    }
}

/// The managed home of the agent whose window holds `pane`: its project's
/// folder by the session, the agent by the window's name.
fn pane_home(pane: &str) -> Option<std::path::PathBuf> {
    let names = crate::tmux::pane_format(pane, "#{session_name}\t#{window_name}")?;
    let (session, window) = names.split_once('\t')?;
    let ws = super::project_for_session(session).ok().flatten()?.path;
    super::agents::home_dir(&ws, window)
}

#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
#[path = "foreground/takes_text_tests.rs"]
mod takes_text_tests;

/// Test seam (board #225): what a fake CLI paints to look ready to
/// `composer_ready`: claude's input box and mode line around `ready`; the
/// others' `ready` as given.
#[cfg(test)]
pub(crate) fn test_ready_paint(backend: &str, ready: &str) -> String {
    if backend != "claude" {
        return ready.to_string();
    }
    let rule = "\u{2500}".repeat(40);
    format!("{rule}\r\n\u{276f} \r\n{rule}\r\n  \u{23f5}\u{23f5} {ready}")
}

/// Test seam (board #225): the program name a fake CLI runs under, the
/// backend its home's recipe names (default codex), so the foreground half
/// sees that backend's CLI.
#[cfg(test)]
pub(crate) fn test_argv0(ws: &std::path::Path) -> String {
    std::fs::read_to_string(ws.join(".tmm/agents/dev/launch.json")).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).and_then(|v| v["backend"].as_str().map(str::to_string)).unwrap_or_else(|| "codex".into())
}
