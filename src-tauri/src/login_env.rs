//! The environment of a tmux server the GATEWAY starts (board #210, incident #192).
//!
//! tmux copies the environment of the client that starts its server into the
//! server's global environment, and takes `default-shell` from its `SHELL`.
//! The gateway runs under a service unit, so a server it started (the restore
//! after a loss, the first `project up`) gave every pane the unit's
//! `XDG_CONFIG_HOME`, `PATH` and `SHELL` (measured on 7472e976: default-shell
//! `/bin/bash` for a zsh user, `XDG_CONFIG_HOME=<the unit's>` in a pane). A
//! person who starts tmux from a terminal gives it their LOGIN environment;
//! this module gives a gateway-started server the same:
//!
//! - only for a command that can start a server (`new-session`, `start-server`
//!   and their aliases) and only when NO server answers on the target socket,
//!   chosen once (`target`) and then held. A server that answers is
//!   the person's or an earlier one: its environment is never touched, and
//!   nothing is probed;
//! - the user is the passwd entry of the real uid (HOME, USER, LOGNAME, the
//!   login shell); the login shell is run ONCE, bounded (`probe::run`: its own
//!   session, `PROBE_LIMIT`, the answer on fd 3, stdio `/dev/null`), as
//!   `<shell> -l -i -c 'exec env -0 >&3'`, from the passwd fields, a default
//!   PATH, the gateway's locale and `SESSION`. Its answer, minus what a shell sets for
//!   itself (`DROPPED`), with SHELL = the passwd shell, is the server's;
//! - the session manager's per-user variables (`SESSION`) come from the
//!   gateway's environment: in the probe's starting environment (ruling
//!   210-5), and again after it when the login answer lacks them (210-4);
//! - when the entry, the shell or the probe fails, the server still starts,
//!   from that minimal environment, and the gateway's log says so with the
//!   reason as a word (never the shell's output).
//!
//! The client addresses the target the gateway checked (ruling 210-1): its
//! `TMUX_TMPDIR` is the gateway's (an rc's own is dropped), and a target read
//! from a stale `$TMUX` is named with `-S`. An empty or missing `TMUX_TMPDIR`
//! is `/tmp` in the selector, as tmux falls back (ruling 210-2 (2)), so the
//! connect and a default client look at one socket.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// The login shell's whole start (profile and rc) must fit in this.
pub const PROBE_LIMIT: Duration = Duration::from_secs(5);
/// The PATH the login shell starts from, as login(1) gives one.
pub const DEFAULT_PATH: &str = "/usr/local/bin:/usr/bin:/bin";
/// Set by a shell for itself, never part of what it hands a server.
const DROPPED: &[&str] = &["PWD", "OLDPWD", "_", "SHLVL", "TMUX", "TMUX_PANE"];
/// The gateway's own variables that still belong to the server it starts.
const KEPT: &[&str] = &["LANG", "LC_ALL", "LC_CTYPE"];
/// The session manager's per-user variables (ruling 210-4): a session gets them from the manager,
/// not from a profile, so a login shell started from a cleared environment never has them (measured
/// by the leader on both hosts, #210 note 23). Taken from the gateway's environment, each only when
/// the login answer lacks it; nothing else of the gateway's crosses.
#[cfg(target_os = "macos")]
pub const SESSION: &[&str] = &["TMPDIR", "SSH_AUTH_SOCK"];
#[cfg(not(target_os = "macos"))]
pub const SESSION: &[&str] = &["XDG_RUNTIME_DIR", "DBUS_SESSION_BUS_ADDRESS"];
const SCRIPT: &str = "exec env -0 >&3";

/// A passwd entry's fields the login environment is made from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passwd {
    pub name: OsString,
    pub home: PathBuf,
    pub shell: PathBuf,
}

/// What a start was given: the environment, and the reason it is not the
/// login shell's (`None`: it is).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartEnv {
    pub env: Vec<(OsString, OsString)>,
    pub loss: Option<&'static str>,
}

/// Can `args` start a tmux server?
pub fn starts_server(args: &[&str]) -> bool {
    matches!(args.first(), Some(&("new-session" | "new" | "start-server" | "start")))
}

/// The ONE socket a client with this `socket` and environment (`own`) reaches
/// (ruling 210-1 (1)): `-S`, else `tmux::implicit_socket`'s answer for `own`.
/// A `$TMUX` naming a server that is gone is a target like any other, never
/// proof that one runs: only a connect to the target says that.
pub fn target(socket: Option<&str>, own: &dyn Fn(&str) -> Option<OsString>) -> PathBuf {
    socket.map(PathBuf::from).unwrap_or_else(|| crate::tmux::implicit_socket_in(own))
}

/// The real uid's passwd entry (`getpwuid_r`), `None` when there is none.
pub fn passwd() -> Option<Passwd> {
    #[cfg(test)]
    if let Some(p) = PASSWD_FAKE.lock().unwrap().clone() {
        return p;
    }
    let mut buf = vec![0u8; 16 * 1024];
    // SAFETY: an all-zero passwd is a valid out-parameter; buf outlives every read of the result.
    let mut pw: libc::passwd = unsafe { std::mem::zeroed() };
    let mut out: *mut libc::passwd = std::ptr::null_mut();
    let rc = unsafe { libc::getpwuid_r(libc::getuid(), &mut pw, buf.as_mut_ptr().cast(), buf.len(), &mut out) };
    if rc != 0 || out.is_null() || pw.pw_name.is_null() || pw.pw_dir.is_null() || pw.pw_shell.is_null() {
        return None;
    }
    let field = |p: *const libc::c_char| OsStr::from_bytes(unsafe { std::ffi::CStr::from_ptr(p) }.to_bytes()).to_os_string();
    Some(Passwd { name: field(pw.pw_name), home: field(pw.pw_dir).into(), shell: field(pw.pw_shell).into() })
}

/// Test seam: the passwd entry `passwd()` answers (`Some(None)`: none).
#[cfg(test)]
pub(crate) static PASSWD_FAKE: std::sync::Mutex<Option<Option<Passwd>>> = std::sync::Mutex::new(None);

/// `TMUX` as the login shell sees it: set, as in every pane, so an rc's
/// `[ -z "$TMUX" ] && exec tmux …` does nothing, and naming a socket that
/// cannot exist (its parent is a file), so a tmux the rc runs anyway reaches
/// no server and can create none (ruling on #210 note 3 (2): nothing recurses).
pub const PROBE_TMUX: &str = "/dev/null/tmm-login-probe,0,0";

/// THE login shell a probe runs (one definition, readiness and the server
/// start, #210 note 3 (1)): `<shell> -l -i -c <script> <args…>`, started from
/// `env` ONLY (the gateway's own is cleared) plus `PROBE_TMUX`, in `home`.
/// The caller runs it through `probe::run` on fd 3, so its rc's output never
/// reaches the answer and its start is bounded.
pub fn login_shell<'a>(shell: &Path, env: impl IntoIterator<Item = &'a (OsString, OsString)>, home: &Path, script: &str) -> Command {
    let mut cmd = Command::new(shell);
    cmd.env_clear().envs(env.into_iter().map(|(k, v)| (k, v))).env("TMUX", PROBE_TMUX).current_dir(home);
    cmd.args(["-l", "-i", "-c", script]);
    cmd
}

/// The environment a server this gateway starts gets: `passwd` and the
/// gateway's own variables (`own`) in, the login shell run once.
pub fn start_env(passwd: Option<&Passwd>, own: &dyn Fn(&str) -> Option<OsString>) -> StartEnv {
    let mut start = start_env_login(passwd, own);
    for k in SESSION {
        if let Some(v) = own(k).filter(|_| !start.env.iter().any(|(e, _)| e == k)) {
            start.env.push((OsString::from(k), v));
        }
    }
    start
}

/// `start_env` before the session manager's variables: the login answer, or the minimal one.
fn start_env_login(passwd: Option<&Passwd>, own: &dyn Fn(&str) -> Option<OsString>) -> StartEnv {
    let kept = || KEPT.iter().filter_map(|k| own(k).map(|v| (OsString::from(k), v)));
    let Some(pw) = passwd else {
        // No entry: what little is known, and the gateway's HOME, never its PATH.
        let mut env: Vec<_> = own("HOME").map(|h| (OsString::from("HOME"), h)).into_iter().collect();
        env.push(("PATH".into(), DEFAULT_PATH.into()));
        env.extend(kept());
        return StartEnv { env, loss: Some("no_passwd_entry") };
    };
    let mut base: Vec<(OsString, OsString)> = vec![
        ("HOME".into(), pw.home.clone().into()),
        ("USER".into(), pw.name.clone()),
        ("LOGNAME".into(), pw.name.clone()),
        ("SHELL".into(), pw.shell.clone().into()),
        ("PATH".into(), DEFAULT_PATH.into()),
    ];
    base.extend(kept());
    // Ruling 210-5: the profile runs with the session manager's variables, as in a real session, so a
    // value it derives from them (DOCKER_HOST from XDG_RUNTIME_DIR, an ssh-agent it would start when
    // SSH_AUTH_SOCK is unset) is right; `start_env` still adds any the answer lacks.
    base.extend(SESSION.iter().filter_map(|k| own(k).map(|v| (OsString::from(k), v))));
    if !crate::backends::readiness::shell_ok(&pw.shell) {
        return StartEnv { env: base, loss: Some("shell_unsupported") };
    }
    let cmd = login_shell(&pw.shell, &base, &pw.home, SCRIPT);
    let text = match crate::probe::run(cmd, PROBE_LIMIT, crate::probe::Channel::Fd3, crate::probe::READ_CAP) {
        Ok(t) => t,
        Err(f) => return StartEnv { env: base, loss: Some(f.word()) },
    };
    let mut env: Vec<(OsString, OsString)> = text
        .split('\0')
        .filter_map(|kv| kv.split_once('='))
        .filter(|(k, _)| crate::backends::readiness::env_name_ok(k) && !DROPPED.contains(k) && *k != "SHELL")
        .map(|(k, v)| (OsString::from(k), OsString::from(v)))
        .collect();
    if !env.iter().any(|(k, _)| k == "HOME") {
        return StartEnv { env: base, loss: Some("baseline_incomplete") };
    }
    env.push(("SHELL".into(), pw.shell.clone().into()));
    for (k, v) in kept() {
        if !env.iter().any(|(e, _)| *e == k) {
            env.push((k, v));
        }
    }
    StartEnv { env, loss: None }
}

/// Give `cmd`, a tmux client about to run `args` on `socket`, the login
/// environment when it is the one that starts the server; otherwise leave it.
pub fn prepare(cmd: &mut Command, socket: Option<&str>, args: &[&str]) {
    prepare_in(cmd, socket, args, &|k| std::env::var_os(k))
}

/// `prepare` with the gateway's environment given. The target is chosen once,
/// before anything changes, and a client whose environment is replaced still
/// addresses it: the gateway's own `TMUX_TMPDIR`, and `-S` for a target read
/// from `$TMUX`, so the new environment (no `$TMUX`, an rc's own
/// `TMUX_TMPDIR`) can never move the start to another socket.
pub fn prepare_in(cmd: &mut Command, socket: Option<&str>, args: &[&str], own: &dyn Fn(&str) -> Option<OsString>) {
    if !starts_server(args) {
        return;
    }
    let to = target(socket, own);
    if std::os::unix::net::UnixStream::connect(&to).is_ok() {
        return;
    }
    let start = start_env(passwd().as_ref(), own);
    if let Some(why) = start.loss {
        eprintln!("tmux: a server this gateway may start gets a minimal environment, not the login shell's ({why})");
    }
    // Ruling 210-1 (2): the client addresses `to` whatever the rc exported: TMUX_TMPDIR exactly as the
    // gateway has it (tmux then makes its own default directory, as before), and a target that came
    // from `$TMUX` named on the line, since the login environment carries no `$TMUX`.
    cmd.env_clear().envs(start.env).env_remove("TMUX_TMPDIR");
    if let Some(d) = own("TMUX_TMPDIR") {
        cmd.env("TMUX_TMPDIR", d);
    }
    if socket.is_none() && own("TMUX").is_some_and(|t| !t.is_empty()) {
        cmd.arg("-S").arg(&to);
    }
}

#[cfg(test)]
#[path = "login_env_tests.rs"]
mod tests;
