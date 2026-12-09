//! The processes in a held pane's terminal FOREGROUND process group, each
//! with its WHOLE argument list (board #220, rulings 220-8, 220-9, 220-11).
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
