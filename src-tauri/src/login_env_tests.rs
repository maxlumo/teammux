//! Board #210 rows: a server this process starts gets the login environment;
//! one that answers is never touched. Every server is a `PrivateServer` on a
//! socket this test made, destroyed by that socket; the run is the isolated
//! runner's (test:rust refuses elsewhere).
use super::*;
use crate::tmux::test_support::PrivateServer;
use std::time::Instant;

/// While held, `passwd()` answers a fake entry whose shell is `<dir>/zsh`, a
/// POSIX script that, run as the probe runs a login shell, runs `rc`, exports a marker, then the probe's
/// script; run any other way (default-shell for a pane's command) it is /bin/sh.
struct FakeLogin {
    dir: PathBuf,
}

impl FakeLogin {
    fn new(tag: &str, rc: &str) -> Self {
        let dir = crate::config::test_scratch(&format!("login-env-{tag}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("home")).unwrap();
        let shell = dir.join("zsh");
        std::fs::write(&shell, format!("#!/bin/sh\n# The probe's form: $1=-l $2=-i $3=-c $4=its script. Any other (a pane's `-c <cmd>`): a plain sh.\n[ \"$1 $2 $3\" = \"-l -i -c\" ] || exec /bin/sh \"$@\"\n{rc}\nexport LOGIN_MARK=from-the-login-shell\neval \"$4\"\n")).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&shell, std::fs::Permissions::from_mode(0o755)).unwrap();
        *PASSWD_FAKE.lock().unwrap() = Some(Some(Passwd { name: "person".into(), home: dir.join("home"), shell }));
        FakeLogin { dir }
    }
    fn shell(&self) -> String {
        self.dir.join("zsh").to_string_lossy().into_owned()
    }
}

impl Drop for FakeLogin {
    fn drop(&mut self) {
        *PASSWD_FAKE.lock().unwrap() = None;
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn global_env(s: &PrivateServer) -> Vec<String> {
    s.run(&["show-environment", "-g"]).unwrap().lines().map(str::to_string).collect()
}

/// A variable of this process that no login shell sets: the stand-in for
/// the unit's XDG_CONFIG_HOME and PATH (cargo sets it for every test run).
const GATEWAY_ONLY: &str = "CARGO_MANIFEST_DIR";

#[test]
fn only_a_server_starting_command_is_prepared() {
    for a in ["new-session", "new", "start-server", "start"] {
        assert!(starts_server(&[a, "-d"]), "{a}");
    }
    for a in ["list-sessions", "kill-server", "new-window", "show-environment", "attach"] {
        assert!(!starts_server(&[a]), "{a}");
    }
    assert!(!starts_server(&[]));
}

#[test]
fn a_server_the_gateway_starts_gets_the_login_shell_and_its_environment_not_the_gateways() {
    assert!(std::env::var_os(GATEWAY_ONLY).is_some(), "the gateway-only stand-in is set in this process");
    let login = FakeLogin::new("plain", "");
    let s = PrivateServer::new("login-env-plain");
    s.run(&["new-session", "-d", "-s", "p", "/bin/sh"]).unwrap();
    let env = global_env(&s);
    assert_eq!(s.run(&["show", "-gv", "default-shell"]).unwrap().trim(), login.shell(), "default-shell is the passwd shell");
    assert!(env.contains(&"LOGIN_MARK=from-the-login-shell".to_string()), "{env:?}");
    assert!(env.contains(&format!("SHELL={}", login.shell())), "{env:?}");
    assert!(env.contains(&format!("HOME={}", login.dir.join("home").display())), "{env:?}");
    assert!(env.contains(&format!("PATH={DEFAULT_PATH}")), "the login shell's PATH, not this process's: {env:?}");
    assert!(!env.iter().any(|l| l.starts_with(&format!("{GATEWAY_ONLY}="))), "a gateway-only variable leaked: {env:?}");
    // PWD is tmux's own: it sets it from the starting client's directory, for a person's server too.
    assert!(!env.iter().any(|l| l.starts_with("TMUX=") || l.starts_with("SHLVL=") || l.starts_with("OLDPWD=")), "{env:?}");
}

#[test]
fn a_server_that_already_answers_is_never_touched_and_nothing_is_probed() {
    let s = PrivateServer::new("login-env-answers");
    // Started as a person would, from this process's environment, not through prepare.
    let ok = Command::new(crate::tmux::find_tmux()).args(["-S", &s.socket, "new-session", "-d", "-s", "own", "/bin/sh"]).status().unwrap();
    assert!(ok.success());
    let before = global_env(&s);
    let login = FakeLogin::new("answers", "touch \"$HOME/../probed\"");
    s.run(&["new-session", "-d", "-s", "second", "/bin/sh"]).unwrap();
    assert_eq!(global_env(&s), before, "the server's global environment is unchanged");
    assert!(before.iter().any(|l| l.starts_with(&format!("{GATEWAY_ONLY}="))), "it is still the person's: {before:?}");
    assert!(!login.dir.join("probed").exists(), "no login shell ran");
}

#[test]
fn an_rc_that_prints_or_reads_the_terminal_still_gives_its_environment() {
    let _login = FakeLogin::new("noisy", "echo rc-stdout; echo rc-stderr >&2; read x </dev/tty; stty -g </dev/tty; read y");
    let s = PrivateServer::new("login-env-noisy");
    let t = Instant::now();
    s.run(&["new-session", "-d", "-s", "p", "/bin/sh"]).unwrap();
    assert!(t.elapsed() < PROBE_LIMIT, "{:?}", t.elapsed());
    let env = global_env(&s);
    assert!(env.contains(&"LOGIN_MARK=from-the-login-shell".to_string()), "{env:?}");
    assert!(!env.iter().any(|l| l.contains("rc-stdout") || l.contains("rc-stderr")), "{env:?}");
}

#[test]
fn an_rc_that_hangs_is_cut_at_the_bound_and_the_server_still_starts_minimal() {
    let login = FakeLogin::new("hangs", "sleep 60");
    let s = PrivateServer::new("login-env-hangs");
    let t = Instant::now();
    s.run(&["new-session", "-d", "-s", "p", "/bin/sh"]).unwrap();
    let took = t.elapsed();
    assert!(took >= PROBE_LIMIT && took < PROBE_LIMIT + Duration::from_secs(3), "{took:?}");
    let env = global_env(&s);
    assert!(!env.iter().any(|l| l.starts_with("LOGIN_MARK=")), "{env:?}");
    assert!(!env.iter().any(|l| l.starts_with(&format!("{GATEWAY_ONLY}="))), "{env:?}");
    assert!(env.contains(&format!("SHELL={}", login.shell())), "{env:?}");
    assert_eq!(s.run(&["show", "-gv", "default-shell"]).unwrap().trim(), login.shell());
    assert_eq!(start_env(passwd().as_ref(), &|_| None).loss, Some("timeout"), "the reason is a word");
}

/// An inert `tmux` for the rc (review on 9a36e2e9): it records its arguments and the `TMUX` it saw,
/// and starts nothing, so a call the rc makes is SEEN wherever it would have gone.
fn recorder(login: &FakeLogin) -> PathBuf {
    let bin = login.dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let rec = bin.join("tmux");
    std::fs::write(&rec, format!("#!/bin/sh\necho \"TMUX=$TMUX args=$*\" >> {}\nexit 1\n", login.dir.join("tmux-calls").display())).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&rec, std::fs::Permissions::from_mode(0o755)).unwrap();
    login.dir.join("tmux-calls")
}

#[test]
fn an_rc_that_starts_or_attaches_tmux_does_not_recurse() {
    let login = FakeLogin::new("tmux-rc", "PATH=\"$HOME/../bin:$PATH\"\n[ -z \"$TMUX\" ] && exec tmux new -A -s main\ntmux new-session -d -s rc-made /bin/sh; tmux attach");
    let calls = recorder(&login);
    let s = PrivateServer::new("login-env-tmux-rc");
    let t = Instant::now();
    s.run(&["new-session", "-d", "-s", "p", "/bin/sh"]).unwrap();
    assert!(t.elapsed() < PROBE_LIMIT, "{:?}", t.elapsed());
    let env = global_env(&s);
    assert!(env.contains(&"LOGIN_MARK=from-the-login-shell".to_string()), "the guard line saw TMUX set and the probe answered: {env:?}");
    let seen = std::fs::read_to_string(&calls).unwrap_or_default();
    assert_eq!(seen, format!("TMUX={PROBE_TMUX} args=new-session -d -s rc-made /bin/sh\nTMUX={PROBE_TMUX} args=attach\n"),
        "the guarded exec did not fire, and every tmux the rc ran saw the socket that cannot exist");
    assert_eq!(s.run(&["list-sessions", "-F", "#{session_name}"]).unwrap().trim(), "p");
}

/// An inert tmux CLIENT for the rows whose target is implicit (ruling 210-2 (1)): it records its
/// arguments and the addressing it was given, and starts nothing, so where a start WOULD go is read
/// from the record, never left to the code under test. Real servers run only on PrivateServer's -S.
fn client_recorder(tag: &str) -> (PathBuf, PathBuf) {
    let dir = crate::config::test_scratch(&format!("login-env-client-{tag}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (bin, out) = (dir.join("tmux"), dir.join("calls"));
    std::fs::write(&bin, format!("#!/bin/sh\nprintf 'args=%s TMUX=%s TMUX_TMPDIR=%s LOGIN_MARK=%s\\n' \"$*\" \"${{TMUX-unset}}\" \"${{TMUX_TMPDIR-unset}}\" \"${{LOGIN_MARK-unset}}\" >> {0}\nfor n in XDG_RUNTIME_DIR DBUS_SESSION_BUS_ADDRESS TMPDIR SSH_AUTH_SOCK UNIT_ONLY XDG_CONFIG_HOME INVOCATION_ID DOCKER_HOST; do eval \"v=\\${{$n-unset}}\"; echo \"$n=$v\"; done >> {0}.vars\n", out.display())).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    (bin, out)
}

/// One prepared run of the recorder, started from `set` (the gateway's addressing) and a marker of
/// the gateway's own; the line it recorded.
fn recorded(bin: &Path, out: &Path, set: &[(&str, &str)], own: &dyn Fn(&str) -> Option<OsString>) -> String {
    let mut cmd = Command::new(bin);
    cmd.env_remove("TMUX").env_remove("TMUX_TMPDIR").env("LOGIN_MARK", "the-gateways-own");
    for (k, v) in set {
        cmd.env(k, v);
    }
    prepare_in(&mut cmd, None, &["new-session"], own);
    assert!(cmd.args(["new-session", "-d"]).status().unwrap().success());
    let line = std::fs::read_to_string(out).unwrap();
    std::fs::remove_file(out).unwrap();
    let _ = std::fs::remove_file(out.with_extension("vars"));
    line
}

/// `recorded`'s second record: the session-manager and unit names, one `NAME=value` per line.
fn recorded_vars(bin: &Path, out: &Path, set: &[(&str, &str)], own: &dyn Fn(&str) -> Option<OsString>) -> Vec<String> {
    let mut cmd = Command::new(bin);
    cmd.env_clear();
    for (k, v) in set {
        cmd.env(k, v);
    }
    prepare_in(&mut cmd, None, &["new-session"], own);
    assert!(cmd.args(["new-session", "-d"]).status().unwrap().success());
    let vars = std::fs::read_to_string(out.with_extension("vars")).unwrap();
    let _ = std::fs::remove_file(out);
    std::fs::remove_file(out.with_extension("vars")).unwrap();
    vars.lines().map(str::to_string).collect()
}

#[cfg(not(target_os = "macos"))]
#[test]
fn the_session_managers_variables_cross_only_when_the_login_answer_lacks_them_and_nothing_else_does() {
    let (bin, out) = client_recorder("session");
    let ours = crate::config::test_scratch("login-env-session");
    std::fs::create_dir_all(&ours).unwrap();
    let gateway: Vec<(&str, String)> = vec![
        ("TMUX_TMPDIR", ours.to_string_lossy().into_owned()),
        ("XDG_RUNTIME_DIR", "/run/user/marker-from-the-manager".into()),
        ("DBUS_SESSION_BUS_ADDRESS", "unix:path=/marker/bus".into()),
        ("UNIT_ONLY", "from-the-unit".into()),
        ("XDG_CONFIG_HOME", "/marker/unit-config".into()),
        ("INVOCATION_ID", "marker".into()),
    ];
    let set: Vec<(&str, &str)> = gateway.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let own = |k: &str| gateway.iter().find(|(n, _)| *n == k).map(|(_, v)| OsString::from(v));
    {
        let _login = FakeLogin::new("session", "");
        assert_eq!(recorded_vars(&bin, &out, &set, &own), ["XDG_RUNTIME_DIR=/run/user/marker-from-the-manager", "DBUS_SESSION_BUS_ADDRESS=unix:path=/marker/bus",
            "TMPDIR=unset", "SSH_AUTH_SOCK=unset", "UNIT_ONLY=unset", "XDG_CONFIG_HOME=unset", "INVOCATION_ID=unset", "DOCKER_HOST=unset"]);
    }
    // Ruling 210-5: the rc runs WITH them, so a value it derives from one is whole (at 4ab94995 it
    // recorded 'unix:///docker.sock').
    {
        let _login = FakeLogin::new("session-derive", "export DOCKER_HOST=\"unix://$XDG_RUNTIME_DIR/docker.sock\"");
        let vars = recorded_vars(&bin, &out, &set, &own);
        assert!(vars.contains(&"DOCKER_HOST=unix:///run/user/marker-from-the-manager/docker.sock".to_string()), "{vars:?}");
    }
    // The login rc's own value wins.
    let _login = FakeLogin::new("session-rc", "export DBUS_SESSION_BUS_ADDRESS=unix:path=/rc/own-bus");
    assert_eq!(recorded_vars(&bin, &out, &set, &own)[..2], ["XDG_RUNTIME_DIR=/run/user/marker-from-the-manager".to_string(), "DBUS_SESSION_BUS_ADDRESS=unix:path=/rc/own-bus".to_string()]);
    let _ = std::fs::remove_dir_all(&ours);
}

#[test]
fn a_stale_tmux_is_a_target_to_connect_to_and_the_start_is_held_to_it() {
    let (bin, out) = client_recorder("stale");
    let _login = FakeLogin::new("stale", "export TMUX_TMPDIR=/rc/elsewhere");
    let dead = crate::config::test_scratch("login-env-dead.sock");
    let stale = format!("{},4242,0", dead.display());
    let own = |k: &str| (k == "TMUX").then(|| OsString::from(&stale));
    assert_eq!(target(None, &own), dead);
    // Nothing listens there: prepared, and named with -S, since the login environment has no $TMUX.
    assert_eq!(recorded(&bin, &out, &[("TMUX", &stale)], &own),
        format!("args=-S {} new-session -d TMUX=unset TMUX_TMPDIR=unset LOGIN_MARK=from-the-login-shell\n", dead.display()));
    // An inert listener on that target: a server answers, so nothing is changed or probed.
    let _l = std::os::unix::net::UnixListener::bind(&dead).unwrap();
    assert_eq!(recorded(&bin, &out, &[("TMUX", &stale)], &own),
        format!("args=new-session -d TMUX={stale} TMUX_TMPDIR=unset LOGIN_MARK=the-gateways-own\n"));
    let _ = std::fs::remove_file(&dead);
}

#[test]
fn on_the_implicit_default_the_client_keeps_the_gateways_tmux_tmpdir_whatever_the_rc_exports() {
    let (bin, out) = client_recorder("implicit");
    let _login = FakeLogin::new("implicit", "export TMUX_TMPDIR=/rc/elsewhere");
    let ours = crate::config::test_scratch("login-env-ours");
    std::fs::create_dir_all(&ours).unwrap();
    let ours_s = ours.to_string_lossy().into_owned();
    let own = |k: &str| (k == "TMUX_TMPDIR").then(|| OsString::from(&ours_s));
    assert_eq!(recorded(&bin, &out, &[("TMUX_TMPDIR", &ours_s)], &own),
        format!("args=new-session -d TMUX=unset TMUX_TMPDIR={ours_s} LOGIN_MARK=from-the-login-shell\n"));
    let _ = std::fs::remove_dir_all(&ours);
}

#[test]
fn the_target_is_the_socket_then_tmux_then_tmux_tmpdir() {
    let uid = unsafe { libc::getuid() };
    let none = |_: &str| None;
    assert_eq!(target(Some("/s/x"), &|_| Some("/t/y,1,0".into())), PathBuf::from("/s/x"));
    assert_eq!(target(None, &|k| (k == "TMUX").then(|| "/t/y,1,0".into())), PathBuf::from("/t/y"));
    assert_eq!(target(None, &|k| (k == "TMUX_TMPDIR").then(|| "/usr".into())), PathBuf::from(format!("/usr/tmux-{uid}/default")));
    assert_eq!(target(None, &none), PathBuf::from(format!("/tmp/tmux-{uid}/default")));
    // Rulings 210-2 (2), 210-3: an empty TMUX_TMPDIR is unset (it gave a relative path), and one naming
    // no directory is /tmp too, as tmux falls back (measured on 3.2a, #209 note 14; 3.6a, testing.md § #406).
    assert_eq!(target(None, &|k| (k == "TMUX_TMPDIR").then(|| "".into())), PathBuf::from(format!("/tmp/tmux-{uid}/default")));
    assert_eq!(target(None, &|k| (k == "TMUX_TMPDIR").then(|| "/nonexistent/tmm-210".into())), PathBuf::from(format!("/tmp/tmux-{uid}/default")));
}

#[test]
fn without_a_passwd_entry_or_a_known_shell_the_environment_is_minimal_and_says_why() {
    let own = |k: &str| match k {
        "HOME" => Some(OsString::from("/home/x")),
        "LANG" => Some("C.UTF-8".into()),
        "XDG_CONFIG_HOME" | "PATH" => Some("from-the-unit".into()),
        _ => None,
    };
    let none = start_env(None, &own);
    assert_eq!(none.loss, Some("no_passwd_entry"));
    assert_eq!(none.env, vec![("HOME".into(), "/home/x".into()), ("PATH".into(), DEFAULT_PATH.into()), ("LANG".into(), "C.UTF-8".into())]);
    // The minimal environment carries the session manager's variables too (ruling 210-4).
    let with_bus = start_env(None, &|k| (k == SESSION[0]).then(|| OsString::from("marker")));
    assert!(with_bus.env.contains(&(SESSION[0].into(), "marker".into())), "{:?}", with_bus.env);
    let fish = Passwd { name: "p".into(), home: "/home/p".into(), shell: "/usr/bin/fish".into() };
    let f = start_env(Some(&fish), &own);
    assert_eq!(f.loss, Some("shell_unsupported"));
    assert!(f.env.contains(&("SHELL".into(), "/usr/bin/fish".into())) && !f.env.iter().any(|(_, v)| v == "from-the-unit"), "{:?}", f.env);
}
