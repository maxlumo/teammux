//! `tmm agent backends …` (boards #492, #202, #207), moved out of tmm.rs to make room. The readiness rows,
//! the model lists and the files are as they were; `settings`, `set` and `unset` are #207's: a backend's keys
//! set in the app, by name only. A value comes from stdin, never from an argument, and nothing prints one.
//! `set` and `unset` talk to the server ONLY over its local socket (ruling 207-4: tmm logs in with a plain
//! token, so over TCP a key would travel in clear), decided before stdin is read; from a terminal the value is
//! read only once echo is confirmed off, and the terminal is restored on every way out.
use super::backends_text::{self, backends_text, models_text};
use super::{fail, rpc, rpc_needing, Ctx, Flags, EXIT_USAGE};
use serde_json::{json, Value};

pub(super) async fn run(ctx: &Ctx, rest: &[String], flags: &Flags) {
    match rest.get(1).map(String::as_str) {
        Some("settings") => return settings(ctx, rest).await,
        Some("set") => return set(ctx, rest, false).await,
        Some("unset") => return set(ctx, rest, true).await,
        _ => {}
    }
    if flags.contains_key("models") {
        // The model catalogue (board #511 P3): the SAME models_list the
        // agent editor reads, one answer per spawnable backend, so an
        // agent can see what a person picking a model sees.
        if flags.contains_key("test") {
            fail(EXIT_USAGE, "--models lists each CLI's declared models; --test runs one CLI's check. Give one of them");
        }
        let mut answers = Vec::new();
        for backend in tmux_mobile::projects::agents::SPAWNABLE_BACKENDS {
            answers.push(rpc(ctx, "models_list", json!({ "backend": backend })).await);
        }
        if ctx.json {
            println!("{}", json!({ "models": answers }));
        } else {
            print!("{}", models_text(&answers));
        }
        return;
    }
    let test = flags.get("test").cloned().flatten();
    // Board #202: what one backend reads, by path and presence, and its variable names.
    // `--files` is a switch (`tmm log --files` is one too); the backend is the word after `backends`.
    if flags.contains_key("files") {
        let name = rest.get(1).cloned().unwrap_or_else(|| fail(EXIT_USAGE, "--files names a backend: tmm agent backends --files <backend>"));
        if test.is_some() { fail(EXIT_USAGE, "--files lists what a CLI reads; --test runs one CLI's check. Give one of them"); }
        let r = rpc(ctx, "backends_check", json!({})).await;
        match backends_text::files_text(&r, &name) {
            Some(text) if !ctx.json => print!("{text}"),
            Some(_) => println!("{}", r["backends"].as_array().and_then(|a| a.iter().find(|b| b["name"] == name.as_str())).map(|b| json!({ "name": name, "files": b["files"], "vars": b["vars"] })).unwrap_or_default()),
            None => fail(EXIT_USAGE, &format!("no files for '{name}': not a backend this server lists, or an older server")),
        }
        return;
    }
    let params = match &test {
        Some(t) => json!({ "test": t }),
        None => json!({}),
    };
    let r = rpc(ctx, "backends_check", params).await;
    if ctx.json {
        println!("{r}");
    } else {
        print!("{}", backends_text(&r));
    }
}

fn backend_word(rest: &[String], verb: &str) -> String {
    rest.get(2).cloned().unwrap_or_else(|| fail(EXIT_USAGE, &format!("{verb} names a backend: tmm agent backends {verb} <backend>{}", if verb == "settings" { "" } else { " <NAME>" })))
}

async fn settings(ctx: &Ctx, rest: &[String]) {
    let backend = backend_word(rest, "settings");
    let r = rpc_needing(ctx, "backend_settings", "backend_settings_list", json!({ "backend": backend })).await;
    if ctx.json {
        println!("{r}");
    } else {
        print!("{}", settings_text(&r));
    }
}

/// `set` (a value from stdin) or `unset`, as one revision typed for the revision and destination just read.
/// Every step is over the local socket, and the transport is settled before anything is read.
async fn set(ctx: &Ctx, rest: &[String], remove: bool) {
    let verb = if remove { "unset" } else { "set" };
    let backend = backend_word(rest, verb);
    let name = rest.get(3).cloned().unwrap_or_else(|| fail(EXIT_USAGE, &format!("{verb} names a key: tmm agent backends {verb} {backend} <NAME>")));
    if rest.len() > 4 {
        fail(EXIT_USAGE, &format!("{verb} takes a backend and a NAME only; a value is read from stdin, never from an argument. Nothing was saved."));
    }
    let list = local_rpc(ctx, "backend_settings_list", json!({ "backend": backend })).await;
    let rev = list["revision"].as_i64().unwrap_or(0);
    let destination = list["destination"].as_str().unwrap_or("").to_string();
    let change = if remove {
        json!({ "name": name, "remove": true })
    } else {
        let value = read_value(&name, &backend);
        json!({ "name": name, "value": value })
    };
    let r = local_rpc(ctx, "backend_settings_save", json!({ "backend": backend, "expect_revision": rev, "destination": destination, "changes": [change] })).await;
    if ctx.json {
        println!("{r}");
    } else {
        print!("{}{}", if remove { format!("Removed {name} for {backend}.\n") } else { format!("Saved {name} for {backend}. It is kept on this server, given only to {backend}'s agents, and never shown again.\n") }, settings_text(&r));
    }
}

/// What `set`/`unset` say when there is no local socket to use (ruling 207-4).
const NOT_LOCAL: &str = "a key is set only over this server's local socket, and this tmm would reach the server over TCP (--server or TMM_SERVER), where it logs in with a plain token. Run it on the server itself. Nothing was read or sent.";

/// One call over this config's local socket, never over TCP: an absent socket refuses, naming why.
async fn local_rpc(ctx: &Ctx, method: &str, params: Value) -> Value {
    #[cfg(unix)]
    {
        use super::Local;
        let Some(path) = &ctx.socket else { fail(EXIT_USAGE, NOT_LOCAL) };
        let deadline = tokio::time::Instant::now() + super::CONNECT_TIMEOUT;
        match super::local_connect(path, deadline).await {
            Local::Ready(stream) => {
                let ws = match tokio::time::timeout_at(deadline, tokio_tungstenite::client_async("ws://localhost/", stream)).await {
                    Ok(Ok((ws, _))) => ws,
                    _ => fail(super::EXIT_NET, &format!("the local socket {} did not finish the handshake; nothing was sent", path.display())),
                };
                match super::session(ws, ctx, method, params, Some("backend_settings"), Some(&ctx.endpoint), None).await {
                    Ok(v) => v,
                    Err((code, msg)) => fail(code, &msg),
                }
            }
            Local::Absent => fail(super::EXIT_NET, &format!("this server's local socket {} does not answer, and a key is set only over it. Nothing was read or sent.", path.display())),
            Local::Refused(why) => fail(super::EXIT_NET, &format!("{why}. Nothing was read or sent.")),
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (ctx, method, params);
        fail(EXIT_USAGE, NOT_LOCAL)
    }
}

/// One line from stdin, the trailing newline dropped. From a terminal, ONLY once echo is confirmed off
/// (refused, reading nothing, when it cannot be), and the terminal is put back on every way out: the read's
/// end, an error, and SIGINT / SIGTERM / SIGHUP / SIGQUIT while it waits.
fn read_value(name: &str, backend: &str) -> String {
    use std::io::{BufRead, IsTerminal};
    let stdin = std::io::stdin();
    let read = || {
        let mut line = String::new();
        stdin.lock().read_line(&mut line).map(|_| line)
    };
    let line = match read_guarded(stdin.is_terminal(), Quiet::start, || eprint!("{name} for {backend} (not shown): "), read) {
        Ok(Ok(line)) => line,
        Ok(Err(_)) => fail(EXIT_USAGE, "the value could not be read from stdin. Nothing was saved."),
        Err(()) => fail(EXIT_USAGE, &format!("echo could not be turned off on this terminal, so {name} is not read from it (it would be shown). Pipe it instead: printenv {name} | tmm agent backends set {backend} {name}. Nothing was read.")),
    };
    let value = line.strip_suffix('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).unwrap_or(&line).to_string();
    if value.is_empty() {
        fail(EXIT_USAGE, &format!("no value on stdin for {name}; to remove it, use: tmm agent backends unset {backend} {name}. Nothing was saved."));
    }
    value
}

/// The order of a read: from a terminal, echo off FIRST (`Err` and no read when it cannot be), then the
/// prompt, the read, and the terminal restored (the guard dropped) before anything else happens.
pub(super) fn read_guarded<Q, R>(tty: bool, quiet: impl FnOnce() -> Option<Q>, prompt: impl FnOnce(), read: impl FnOnce() -> R) -> Result<R, ()> {
    if !tty {
        return Ok(read());
    }
    let guard = quiet().ok_or(())?;
    prompt();
    let out = read();
    drop(guard);
    eprintln!();
    Ok(out)
}

/// Echo off on fd 0 while it lives, verified by reading the attributes back; restored when dropped, and by a
/// signal handler if the process is ended while it waits. The order closes every window (reviewer on
/// d00ad88f): the attributes are read and kept, the handlers installed (the previous dispositions kept), and
/// only then is echo turned off; on the way out the terminal is restored first, then the previous
/// dispositions.
#[cfg(unix)]
pub(super) struct Quiet {
    previous: Vec<(libc::c_int, libc::sigaction)>,
}

#[cfg(unix)]
const SIGNALS: [libc::c_int; 4] = [libc::SIGINT, libc::SIGTERM, libc::SIGHUP, libc::SIGQUIT];

/// The attributes to put back, written before any handler can run and read only by the handler and `drop`.
#[cfg(unix)]
static mut SAVED: std::mem::MaybeUninit<libc::termios> = std::mem::MaybeUninit::uninit();
#[cfg(unix)]
static ARMED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(unix)]
extern "C" fn restore_and_exit(sig: libc::c_int) {
    // SAFETY: SAVED is fully written before ARMED is set; tcsetattr and _exit are async-signal-safe.
    if ARMED.load(std::sync::atomic::Ordering::SeqCst) {
        unsafe { libc::tcsetattr(0, libc::TCSANOW, (*std::ptr::addr_of!(SAVED)).as_ptr()) };
    }
    unsafe { libc::_exit(128 + sig) };
}

#[cfg(unix)]
impl Quiet {
    pub(super) fn start() -> Option<Quiet> {
        // SAFETY: plain termios and sigaction calls on fd 0 and this process; structs zeroed and filled by them.
        unsafe {
            let mut t: libc::termios = std::mem::zeroed();
            if libc::tcgetattr(0, &mut t) != 0 {
                return None;
            }
            (*std::ptr::addr_of_mut!(SAVED)).write(t);
            ARMED.store(true, std::sync::atomic::Ordering::SeqCst);
            let mut previous = Vec::new();
            for sig in SIGNALS {
                let mut act: libc::sigaction = std::mem::zeroed();
                act.sa_sigaction = restore_and_exit as *const () as libc::sighandler_t;
                libc::sigemptyset(&mut act.sa_mask);
                let mut old: libc::sigaction = std::mem::zeroed();
                if libc::sigaction(sig, &act, &mut old) != 0 {
                    // A handler that cannot be installed leaves a window: put back the ones already
                    // installed and refuse, before echo is touched (reviewer on 130ad7f3).
                    for (s, o) in &previous {
                        libc::sigaction(*s, o, std::ptr::null_mut());
                    }
                    ARMED.store(false, std::sync::atomic::Ordering::SeqCst);
                    return None;
                }
                previous.push((sig, old));
            }
            let quiet = Quiet { previous };
            // From here a signal restores the terminal. `quiet` puts everything back if echo cannot be turned off.
            if !echo_off(&t) {
                return None;
            }
            Some(quiet)
        }
    }
}

#[cfg(unix)]
impl Drop for Quiet {
    fn drop(&mut self) {
        // SAFETY: SAVED was written in `start`; the previous dispositions are the ones sigaction returned.
        unsafe {
            libc::tcsetattr(0, libc::TCSANOW, (*std::ptr::addr_of!(SAVED)).as_ptr());
            ARMED.store(false, std::sync::atomic::Ordering::SeqCst);
            for (sig, old) in &self.previous {
                libc::sigaction(*sig, old, std::ptr::null_mut());
            }
        }
    }
}

#[cfg(not(unix))]
pub(super) struct Quiet;
#[cfg(not(unix))]
impl Quiet {
    pub(super) fn start() -> Option<Quiet> { None }
}

/// Turn echo off on fd 0 (from the attributes `t` read before) and CONFIRM it by reading them back; `false`
/// when it cannot be confirmed (the caller's guard then restores `t`).
#[cfg(unix)]
fn echo_off(t: &libc::termios) -> bool {
    // SAFETY: tcsetattr/tcgetattr on fd 0 with structs copied from or filled by the calls.
    unsafe {
        let mut quiet = *t;
        quiet.c_lflag &= !(libc::ECHO | libc::ECHONL);
        if libc::tcsetattr(0, libc::TCSANOW, &quiet) != 0 {
            return false;
        }
        let mut now: libc::termios = std::mem::zeroed();
        libc::tcgetattr(0, &mut now) == 0 && now.c_lflag & libc::ECHO == 0
    }
}

/// What `settings` prints: each name, set or not, and what it is for; the revision; the running agents that keep
/// the old setting. Names only.
pub(super) fn settings_text(r: &Value) -> String {
    let backend = r["backend"].as_str().unwrap_or("?");
    let mut out = format!("{backend} settings (revision {})\n", r["revision"].as_i64().unwrap_or(0));
    for n in r["names"].as_array().into_iter().flatten() {
        let name = n["name"].as_str().unwrap_or("?");
        let state = if n["set"] == true { "set" } else { "not set" };
        out.push_str(&format!("  {name:<18} {state:<8} for {}\n", n["bound_to"].as_str().unwrap_or("?")));
    }
    match r["running_old"].as_u64().unwrap_or(0) {
        0 => {}
        1 => out.push_str(&format!("1 running {backend} agent keeps the old setting until it restarts.\n")),
        n => out.push_str(&format!("{n} running {backend} agents keep the old setting until they restart.\n")),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reviewer P1 on #207: from a terminal, nothing is read unless echo is off first, and the terminal is
    /// restored before anything after the read.
    #[test]
    fn a_terminal_is_read_only_after_echo_is_off_and_is_restored_after() {
        use std::cell::RefCell;
        let log = RefCell::new(Vec::new());
        struct Guard<'a>(&'a RefCell<Vec<&'static str>>);
        impl Drop for Guard<'_> {
            fn drop(&mut self) { self.0.borrow_mut().push("restore"); }
        }
        // Echo cannot be turned off: refused, no prompt, nothing read.
        let r = read_guarded(true, || None::<Guard>, || log.borrow_mut().push("prompt"), || log.borrow_mut().push("read"));
        assert!(r.is_err());
        assert!(log.borrow().is_empty(), "{:?}", log.borrow());
        // It can: off, prompt, read, restored, in that order.
        let r = read_guarded(true, || { log.borrow_mut().push("off"); Some(Guard(&log)) }, || log.borrow_mut().push("prompt"), || log.borrow_mut().push("read"));
        assert!(r.is_ok());
        assert_eq!(*log.borrow(), ["off", "prompt", "read", "restore"]);
        // A pipe: read as it is, no terminal touched.
        log.borrow_mut().clear();
        assert!(read_guarded(false, || { log.borrow_mut().push("off"); None::<Guard> }, || log.borrow_mut().push("prompt"), || log.borrow_mut().push("read")).is_ok());
        assert_eq!(*log.borrow(), ["read"]);
    }

    #[test]
    fn settings_text_names_each_key_set_or_not_and_the_running_agents() {
        let r = json!({ "backend": "dsh", "revision": 3, "destination": "deepseek-official (built-in endpoint)", "running_old": 2,
            "names": [{ "name": "DEEPSEEK_API_KEY", "kind": "secret", "set": true, "bound_to": "deepseek-official (built-in endpoint)", "set_at": 1 }] });
        assert_eq!(
            settings_text(&r),
            "dsh settings (revision 3)\n  DEEPSEEK_API_KEY   set      for deepseek-official (built-in endpoint)\n2 running dsh agents keep the old setting until they restart.\n"
        );
        let r = json!({ "backend": "kiro", "revision": 0, "running_old": 0, "names": [{ "name": "KIRO_API_KEY", "set": false, "bound_to": "kiro (built-in)" }] });
        assert_eq!(settings_text(&r), "kiro settings (revision 0)\n  KIRO_API_KEY       not set  for kiro (built-in)\n");
    }
}
