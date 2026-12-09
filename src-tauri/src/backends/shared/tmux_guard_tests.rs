//! Rows of board #209. Every tmux server here is a stand-in the test started on a socket
//! under its own scratch directory, and every destroy names that socket with -S (testing.md
//! § A hand-built rig names its tmux server). The suite runs only in the isolated runner.
use super::*;
use std::process::{Command, Output};
use std::time::Duration;

/// The tmux the guard execs: this process's, found without the guard (none is on it here).
fn real() -> PathBuf {
    real_tmux(Path::new("/nonexistent-guard")).expect("tests need tmux on PATH")
}

/// One rig: a scratch dir, the guard rendered into `<dir>/guard`, and the servers it started.
struct Rig {
    dir: PathBuf,
    guard: PathBuf,
    servers: std::cell::RefCell<Vec<PathBuf>>,
}

impl Rig {
    /// `gateway`: the socket the guard is told the gateway drives (relative to the rig dir).
    fn new(name: &str, gateway: &str) -> Rig {
        let dir = crate::config::test_scratch(name);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = std::fs::canonicalize(&dir).unwrap();
        let guard = dir.join("guard");
        ensure_in(&guard, &dir.join(gateway).to_string_lossy()).unwrap();
        Rig { dir, guard, servers: Default::default() }
    }

    /// Start a stand-in server on `<dir>/<rel>` (its directory 0700, as tmux wants).
    fn server(&self, rel: &str) -> PathBuf {
        use std::os::unix::fs::DirBuilderExt;
        let sock = self.dir.join(rel);
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(sock.parent().unwrap()).unwrap();
        let out = self.real(&["-S", sock.to_str().unwrap(), "-f", "/dev/null", "new-session", "-d", "-s", "standin", "sleep 600"], &[]);
        assert!(out.status.success(), "stand-in on {}: {out:?}", sock.display());
        self.servers.borrow_mut().push(sock.clone());
        sock
    }

    fn alive(&self, sock: &Path) -> bool {
        self.real(&["-S", sock.to_str().unwrap(), "has-session", "-t", "=standin"], &[]).status.success()
    }

    fn env(&self, cmd: &mut Command, vars: &[(&str, &str)]) {
        let path = format!("{}:{}:/usr/bin:/bin", self.guard.display(), real().parent().unwrap().display());
        cmd.env_clear().env("PATH", path).current_dir(&self.dir);
        for k in ["LANG", "LC_ALL"] {
            if let Ok(v) = std::env::var(k) {
                cmd.env(k, v);
            }
        }
        cmd.envs(vars.iter().copied());
    }

    /// `tmux <args>` through the guard, by its file.
    fn guarded(&self, args: &[&str], vars: &[(&str, &str)]) -> Output {
        let mut cmd = Command::new(self.guard.join("tmux"));
        self.env(&mut cmd, vars);
        cmd.args(args).output().unwrap()
    }

    /// The same call on the real binary, same environment.
    fn real(&self, args: &[&str], vars: &[(&str, &str)]) -> Output {
        let mut cmd = Command::new(real());
        self.env(&mut cmd, vars);
        cmd.args(args).output().unwrap()
    }

    /// A shell line with the guard first on PATH, as an agent's tool shell has it.
    fn sh(&self, line: &str, vars: &[(&str, &str)]) -> Output {
        let mut cmd = Command::new("/bin/sh");
        self.env(&mut cmd, vars);
        cmd.args(["-c", line]).output().unwrap()
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        for sock in self.servers.borrow().iter() {
            assert!(sock.starts_with(&self.dir), "a rig kills only its own sockets");
            let _ = Command::new(real()).env_clear().args(["-S", sock.to_str().unwrap(), "kill-server"]).output();
        }
    }
}

fn refused(out: &Output) -> bool {
    out.status.code() == Some(1) && String::from_utf8_lossy(&out.stderr).starts_with("tmux guard: refused")
}

fn tmux_env(sock: &Path) -> String {
    format!("{},1,0", sock.display())
}

/// The refusal rows' shape (ruling 209-4): the guard is rendered with an inert RECORDER as its real
/// binary, so a guard that regresses shows a recorded call, never a dead server. The protected
/// "servers" are plain Unix sockets the test binds; no tmux process runs in these rows.
struct Rec {
    dir: PathBuf,
    guard: PathBuf,
    recorder: PathBuf,
    calls: PathBuf,
    _sockets: Vec<std::os::unix::net::UnixListener>,
}

impl Rec {
    /// `gateway` is the socket the guard is told the gateway drives, relative to the dir.
    fn new(name: &str, gateway: &str) -> Rec {
        use std::os::unix::fs::PermissionsExt;
        let dir = crate::config::test_scratch(name);
        std::fs::create_dir_all(dir.join("guard")).unwrap();
        let dir = std::fs::canonicalize(&dir).unwrap();
        let (guard, recorder, calls) = (dir.join("guard"), dir.join("recorder"), dir.join("calls"));
        std::fs::write(&recorder, format!("#!/bin/sh\nprintf '%s\\n' \"$*\" >> {}\n", crate::shell::quote_always(&calls.to_string_lossy()))).unwrap();
        std::fs::set_permissions(&recorder, std::fs::Permissions::from_mode(0o700)).unwrap();
        let text = script(&recorder.to_string_lossy(), &guard.to_string_lossy(), &dir.join(gateway).to_string_lossy(), unsafe { libc::getuid() });
        std::fs::write(guard.join("tmux"), text).unwrap();
        std::fs::set_permissions(guard.join("tmux"), std::fs::Permissions::from_mode(0o700)).unwrap();
        Rec { dir, guard, recorder, calls, _sockets: Vec::new() }
    }

    /// A bound Unix socket at `<dir>/<rel>`: a protected server's file, with nothing behind it.
    fn socket(&mut self, rel: &str) -> PathBuf {
        let sock = self.dir.join(rel);
        std::fs::create_dir_all(sock.parent().unwrap()).unwrap();
        self._sockets.push(std::os::unix::net::UnixListener::bind(&sock).unwrap());
        sock
    }

    fn calls(&self) -> String {
        std::fs::read_to_string(&self.calls).unwrap_or_default()
    }

    fn cmd(&self, mut cmd: Command, vars: &[(&str, &str)]) -> Output {
        cmd.env_clear().env("PATH", format!("{}:/usr/bin:/bin", self.guard.display())).current_dir(&self.dir).envs(vars.iter().copied());
        cmd.output().unwrap()
    }

    fn guarded(&self, args: &[&str], vars: &[(&str, &str)]) -> Output {
        let mut cmd = Command::new(self.guard.join("tmux"));
        cmd.args(args);
        self.cmd(cmd, vars)
    }

    fn sh(&self, line: &str, vars: &[(&str, &str)]) -> Output {
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", line]);
        self.cmd(cmd, vars)
    }

    /// Refused, and the recorder never saw it.
    fn refuses(&self, args: &[&str], vars: &[(&str, &str)]) {
        let before = self.calls();
        let out = self.guarded(args, vars);
        assert_eq!(self.calls(), before, "{args:?} {vars:?}: the recorder was called");
        assert!(refused(&out), "{args:?} {vars:?}: {out:?}");
    }

    /// Passed to the real binary with its argv unchanged.
    fn passes(&self, args: &[&str], vars: &[(&str, &str)]) {
        let before = self.calls();
        let out = self.guarded(args, vars);
        assert!(out.status.success(), "{args:?} {vars:?}: {out:?}");
        assert_eq!(self.calls(), format!("{before}{}\n", args.join(" ")), "{args:?} {vars:?}");
    }
}

/// Row 1: the incident's line (#192, builder session row 614), with TMUX naming a protected socket
/// as it named the real server: every tmux call is refused and none reaches the binary.
#[test]
fn the_incidents_exact_line_is_refused_and_reaches_nothing() {
    let mut rec = Rec::new("tg-incident", "gw/none");
    let real_server = rec.socket("real/default");
    let line = "d=$(mktemp -d); TMUX_TMPDIR=$d tmux -f /dev/null list-sessions; echo rc=$?; \
        TMUX_TMPDIR=$d tmux -f /dev/null new-session -d -s x cat; echo rc=$?; TMUX_TMPDIR=$d tmux kill-session -t x; \
        TMUX_TMPDIR=$d tmux -f /dev/null new-session -d -s y cat; TMUX_TMPDIR=$d tmux list-sessions; echo rc=$?; \
        TMUX_TMPDIR=$d tmux kill-server; echo rc=$?; rm -rf $d";
    let out = rec.sh(line, &[("TMUX", &tmux_env(&real_server))]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(stdout.matches("rc=1").count(), 4, "{stdout}");
    assert_eq!(stderr.matches("tmux guard: refused").count(), 6, "{stderr}");
    assert!(stderr.contains("in a pane TMUX wins over TMUX_TMPDIR"), "{stderr}");
    assert_eq!(rec.calls(), "", "no call reached tmux");
}

/// Row 2 and amendment 1 (refusals): kill-server on $TMUX's socket, by any spelling of its path, or
/// on the gateway's, by -S or -L, TMUX set or not, and with no socket at all, is refused.
#[test]
fn kill_server_on_a_protected_server_is_refused() {
    let uid = unsafe { libc::getuid() };
    let gw_rel = format!("tmp/tmux-{uid}/default");
    let mut rec = Rec::new("tg-protected", &gw_rel);
    let pane = rec.socket("pane/s");
    let gateway = rec.socket(&gw_rel);
    std::fs::create_dir_all(rec.dir.join("own")).unwrap();
    let here = tmux_env(&pane);
    let tmpdir = rec.dir.join("tmp");
    let tmpdir = tmpdir.to_str().unwrap();
    let dotted = format!("{}/../pane/./s", rec.dir.join("own").display());
    let doubled = format!("{}//pane//s", rec.dir.display());
    for (args, vars) in [
        (vec!["-S", pane.to_str().unwrap(), "kill-server"], vec![("TMUX", here.as_str())]),
        (vec!["-S", dotted.as_str(), "kill-server"], vec![("TMUX", here.as_str())]),
        (vec!["-S", doubled.as_str(), "kill-server"], vec![("TMUX", here.as_str())]),
        (vec!["-S", gateway.to_str().unwrap(), "kill-server"], vec![]),
        (vec!["-L", "default", "kill-server"], vec![("TMUX_TMPDIR", tmpdir)]),
        (vec!["-Ldefault", "kill-server"], vec![("TMUX_TMPDIR", tmpdir), ("TMUX", here.as_str())]),
        (vec!["kill-server"], vec![]),
        (vec!["kill-server"], vec![("TMUX", here.as_str())]),
        // Ruling 209-5: a -L label that is a protected socket's file name, whatever TMUX_TMPDIR
        // says (one that does not exist: tmux then resolves it under its default directory).
        (vec!["-L", "default", "kill-server"], vec![("TMUX_TMPDIR", "/nonexistent-209")]),
        (vec!["-L", "default", "kill-server"], vec![("TMUX_TMPDIR", "")]),
        (vec!["-L", "s", "kill-server"], vec![("TMUX", here.as_str()), ("TMUX_TMPDIR", "/nonexistent-209")]),
        (vec!["-Ls", "kill-server"], vec![("TMUX", here.as_str())]),
    ] {
        rec.refuses(&args, &vars);
    }
    // A socket the caller names that is not protected (it need not exist) is the caller's own.
    let own = rec.dir.join("own/s");
    rec.passes(&["-S", own.to_str().unwrap(), "kill-server"], &[("TMUX", &here)]);
    rec.passes(&["-L", "mine", "kill-server"], &[("TMUX", &here), ("TMUX_TMPDIR", "/nonexistent-209")]);
}

/// Ruling 209-3 (1): a protected server is known by its FILE (`-ef`, the leaf included), not its
/// spelling. A link to its socket, a link to its directory, a link that leads nowhere: refused; a
/// link to a socket of the caller's own passes.
#[test]
fn a_link_to_a_protected_socket_is_refused_by_its_identity() {
    let mut rec = Rec::new("tg-link", "gw/default");
    let pane = rec.socket("pane/s");
    let gateway = rec.socket("gw/default");
    let own = rec.socket("own/s");
    let here = tmux_env(&pane);
    std::fs::create_dir_all(rec.dir.join("links")).unwrap();
    let link = |name: &str, to: &Path| {
        let l = rec.dir.join("links").join(name);
        std::os::unix::fs::symlink(to, &l).unwrap();
        l
    };
    let to_pane = link("pane", &pane);
    let to_gw = link("gw", &gateway);
    let to_dir = link("dir", &rec.dir.join("pane"));
    let dangling = link("none", &rec.dir.join("nothing/here"));
    let to_own = link("own", &own);
    for (target, vars) in [
        (to_pane, vec![("TMUX", here.as_str())]),
        (to_gw, vec![]),
        (to_dir.join("s"), vec![("TMUX", here.as_str())]),
        (dangling, vec![("TMUX", here.as_str())]),
    ] {
        rec.refuses(&["-S", target.to_str().unwrap(), "kill-server"], &vars);
    }
    rec.passes(&["-S", to_own.to_str().unwrap(), "kill-server"], &[("TMUX", &here)]);
}

/// Amendment 2: kill-server is recognised by its accepted prefixes, after global options and
/// inside a command sequence, plain or glued; kill-session, kill-window and the ambiguous kill-se
/// are not, and reach the binary unchanged.
#[test]
fn kill_server_is_recognised_in_every_form_tmux_accepts() {
    let mut rec = Rec::new("tg-forms", "gw/none");
    let pane = rec.socket("pane/s");
    let here = tmux_env(&pane);
    for args in [
        &["kill-ser"][..],
        &["kill-serv"],
        &["kill-serve"],
        &["-2", "-u", "-f", "/dev/null", "kill-server"],
        &["-uf/dev/null", "kill-server"],
        &["list-sessions", ";", "kill-server"],
        &["ls;", "kill-server"],
        &["ls", ";kill-server"],
        &["kill-server;"],
    ] {
        rec.refuses(args, &[("TMUX", &here)]);
    }
    for args in [&["kill-session", "-t", "=nosuch"][..], &["kill-window", "-t", "=nosuch:"], &["kill-se"]] {
        rec.passes(args, &[("TMUX", &here)]);
    }
}

/// Rule (b), its exact promise (ruling 209-3 (2)): refused when TMUX names a server that does not
/// live in the directory TMUX_TMPDIR names; one that lives there passes, whatever its label.
#[test]
fn a_tmux_tmpdir_call_is_refused_only_when_tmux_names_a_server_outside_it() {
    let uid = unsafe { libc::getuid() };
    let mut rec = Rec::new("tg-tmpdir-b", "gw/none");
    let inside_default = rec.socket(&format!("iso/tmux-{uid}/default"));
    let inside_other = rec.socket(&format!("iso/tmux-{uid}/other"));
    let outside = rec.socket(&format!("elsewhere/tmux-{uid}/default"));
    let iso = rec.dir.join("iso");
    let iso = iso.to_str().unwrap();
    rec.refuses(&["list-sessions"], &[("TMUX_TMPDIR", iso), ("TMUX", &tmux_env(&outside))]);
    rec.passes(&["list-sessions"], &[("TMUX_TMPDIR", iso), ("TMUX", &tmux_env(&inside_default))]);
    rec.passes(&["list-sessions"], &[("TMUX_TMPDIR", iso), ("TMUX", &tmux_env(&inside_other))]);
    rec.passes(&["list-sessions"], &[("TMUX_TMPDIR", iso)]);
    rec.passes(&["-S", outside.to_str().unwrap(), "list-sessions"], &[("TMUX_TMPDIR", iso), ("TMUX", &tmux_env(&outside))]);
}

/// Row 5, the stated limit: tmux called by an absolute path is not intercepted. Shown with the
/// recorder: the guard first on PATH, the recorder called by its path records the destroy.
#[test]
fn tmux_by_its_absolute_path_is_not_stopped() {
    let mut rec = Rec::new("tg-abs", "gw/none");
    let pane = rec.socket("pane/s");
    let out = rec.sh(&format!("{} kill-server", crate::shell::quote_always(&rec.recorder.to_string_lossy())), &[("TMUX", &tmux_env(&pane))]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(rec.calls(), "kill-server\n", "nothing intercepted it");
}

/// Row 2 (pass, real tmux on owned sockets only): kill-server -S <a server this test started> ends
/// that server and no other.
#[test]
fn kill_server_on_an_own_socket_ends_only_that_server() {
    let rig = Rig::new("tg-own", "gw/none");
    let pane = rig.server("pane/s");
    let own = rig.server("own/s");
    let out = rig.guarded(&["-S", own.to_str().unwrap(), "kill-server"], &[("TMUX", &tmux_env(&pane))]);
    assert!(out.status.success(), "{out:?}");
    crate::test_wait::until("the own server is gone", Duration::from_secs(10), || !rig.alive(&own));
    assert!(rig.alive(&pane), "only that server ended");
}

/// Row 3 (real tmux, no destroy): TMUX_TMPDIR with TMUX unset is a real isolation (test-rust.mjs's
/// form) and passes; the server is where TMUX_TMPDIR put it.
#[test]
fn a_tmux_tmpdir_that_really_isolates_passes() {
    let uid = unsafe { libc::getuid() };
    let rig = Rig::new("tg-tmpdir", "gw/none");
    let iso = rig.dir.join("iso");
    std::fs::create_dir_all(&iso).unwrap();
    let sock = iso.join(format!("tmux-{uid}/default"));
    rig.servers.borrow_mut().push(sock.clone());
    let iso_s = iso.to_str().unwrap();
    let out = rig.guarded(&["-f", "/dev/null", "new-session", "-d", "-s", "standin", "sleep 600"], &[("TMUX_TMPDIR", iso_s)]);
    assert!(out.status.success(), "{out:?}");
    assert!(rig.alive(&sock), "the server is where TMUX_TMPDIR put it");
}

/// Row 4: an ordinary call is tmux's own, byte for byte: exit code, stdout, stderr.
#[test]
fn ordinary_calls_pass_byte_for_byte() {
    let rig = Rig::new("tg-bytes", "gw/none");
    let pane = rig.server("pane/s");
    let p = pane.to_str().unwrap();
    let none = rig.dir.join("none/s");
    let here = tmux_env(&pane);
    for args in [
        &["-V"][..],
        &["list-sessions", "-F", "#{session_name} #{session_windows}"],
        &["-S", p, "display-message", "-p", "#{socket_path}"],
        &["-S", none.to_str().unwrap(), "list-sessions"],
        &["-S", p, "no-such-command"],
        &["-S", p, "list-sessions", "-F"],
    ] {
        let (g, r) = (rig.guarded(args, &[("TMUX", &here)]), rig.real(args, &[("TMUX", &here)]));
        assert_eq!((g.status.code(), &g.stdout, &g.stderr), (r.status.code(), &r.stdout, &r.stderr), "{args:?}");
    }
    let out = rig.guarded(&["-S", p, "display-message", "-p", "#{socket_path}"], &[]);
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), p);
}

/// The guard names the real tmux by its absolute path; with that gone it walks PATH past its
/// own directory, never into itself, and with none left it says so (127) instead of looping.
#[test]
fn the_guard_finds_the_real_tmux_without_recursion() {
    let rig = Rig::new("tg-find", "gw/none");
    let text = std::fs::read_to_string(rig.guard.join("tmux")).unwrap();
    assert!(text.contains(&format!("real={}\n", crate::shell::quote_always(&real().to_string_lossy()))), "{text}");
    let own = std::fs::canonicalize(&rig.guard).unwrap();
    std::fs::write(rig.guard.join("tmux"), script("/nonexistent/tmux", &own.to_string_lossy(), "", 0)).unwrap();
    let v = rig.guarded(&["-V"], &[]);
    assert_eq!((v.status.code(), &v.stdout), (Some(0), &rig.real(&["-V"], &[]).stdout), "{v:?}");
    let mut cmd = Command::new(rig.guard.join("tmux"));
    cmd.env_clear().env("PATH", format!("{}:{}", rig.guard.display(), rig.dir.display())).arg("-V");
    let mut child = cmd.stderr(std::process::Stdio::piped()).spawn().unwrap();
    crate::test_wait::until("the guard ends", Duration::from_secs(10), || child.try_wait().unwrap().is_some());
    let out = child.wait_with_output().unwrap();
    assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(127), "tmux guard: no tmux found on PATH\n"));
}

/// Amendment 3: the file is made sure of by whoever puts its directory on a PATH, with no
/// gateway start: absent, stale or not executable, it is rewritten 0700; unwritable, the PATH
/// still comes back with the directory first.
#[test]
fn the_guard_is_made_sure_of_where_it_is_put_on_a_path() {
    use std::os::unix::fs::PermissionsExt;
    let dir = crate::config::test_scratch("tg-ensure").join("g");
    for damage in [None, Some("stale"), Some("mode")] {
        match damage {
            None => {}
            Some("stale") => std::fs::write(dir.join("tmux"), "#!/bin/sh\nexec /usr/bin/tmux \"$@\"\n").unwrap(),
            _ => std::fs::set_permissions(dir.join("tmux"), std::fs::Permissions::from_mode(0o600)).unwrap(),
        }
        ensure_in(&dir, "/gw").unwrap();
        let meta = std::fs::metadata(dir.join("tmux")).unwrap();
        assert_eq!(meta.permissions().mode() & 0o777, 0o700, "{damage:?}");
        assert!(std::fs::read_to_string(dir.join("tmux")).unwrap().contains("TeamMux tmux guard"), "{damage:?}");
    }
    assert_eq!(prepend(&dir, &format!("/usr/bin:{}:/bin", dir.display())), format!("{}:/usr/bin:/bin", dir.display()));
    // SAFETY: geteuid has no preconditions.
    if unsafe { libc::geteuid() } != 0 {
        let locked = crate::config::test_scratch("tg-locked");
        std::fs::create_dir_all(&locked).unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o500)).unwrap();
        assert!(ensure_in(&locked.join("g"), "/gw").is_err(), "a guard that cannot be written is an error for the caller to log");
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    assert!(first_on("/usr/bin:/bin").starts_with(&format!("{}:", super::dir().display())));
    assert!(super::dir().join("tmux").is_file(), "first_on wrote it, no gateway start");
}

/// Every backend's first spawn (and restart, team spawn and fork, which all render through
/// `materialize`) records the guard first on its recipe PATH; a recipe written before #209 gets
/// it at its next relaunch (up and the restore replay through `recipe_parts`).
#[test]
fn every_launch_path_of_every_backend_carries_the_guard_first() {
    crate::projects::tests::use_test_store();
    let ws = crate::config::test_scratch("tg-recipe");
    let ws_str = ws.to_string_lossy().to_string();
    let guard = super::dir().to_string_lossy().into_owned();
    let home_of = |w: &str| crate::projects::spawn::agent_home(&ws_str, w);
    for backend in crate::backends::Backend::NAMES {
        let name = format!("tg{backend}");
        crate::projects::registry_save(&serde_json::json!({ "name": name, "backend": backend, "system": "x", "skills": "[]", "mcp": "[]" })).unwrap();
        let def = crate::projects::registry_get(&name).unwrap().unwrap();
        crate::projects::spawn::materialize(&crate::projects::recipe::recipe_section(&home_of(&name)), &def, &name, "proj", &ws_str, "", "human", None, &name, "", "", None)
            .unwrap_or_else(|e| panic!("{backend}: {e}"));
        let recipe: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(home_of(&name).join("launch.json")).unwrap()).unwrap();
        let path = recipe["env"].as_array().unwrap().iter().rev().find(|kv| kv[0] == "PATH").map(|kv| kv[1].as_str().unwrap().to_string()).unwrap();
        assert!(path.starts_with(&format!("{guard}:")), "{backend}: {path}");
        assert_eq!(path.matches(guard.as_str()).count(), 1, "{backend}: once: {path}");
    }
    let old = "tgold";
    let home = home_of(old);
    std::fs::create_dir_all(&home).unwrap();
    crate::projects::spawn::LaunchRecipe {
        backend: "kiro",
        env: &[("PATH".to_string(), "/usr/bin:/bin".to_string()), ("TMM_AGENT".to_string(), old.to_string())],
        cmd: "command kiro-cli chat --agent tgold",
        spawned_by: "", team: None, agent_def: "", member: "", from_member: "", input_mode: "",
    }
    .write(&home)
    .unwrap();
    let _ = std::fs::remove_file(super::dir().join("tmux"));
    let line = crate::projects::spawn::relaunch_line(&ws_str, old, None, None, &ws_str).unwrap().unwrap();
    assert!(line.starts_with(&format!("PATH={} ", crate::shell::quote(&format!("{guard}:/usr/bin:/bin")))), "{line}");
    assert!(super::dir().join("tmux").is_file(), "the relaunch wrote the guard, no gateway start");
}

/// Amendment 5, measured: a window a client creates (`tmm task start`'s new-window and
/// respawn-window) takes the CLIENT's PATH, not the server's, so a task an agent starts has the
/// guard first because the agent's tmm has it (tmux 3.2a here; spawn.c sets PATH from a client
/// that is not attached).
#[test]
fn a_window_an_agent_creates_carries_its_path_and_so_the_guard() {
    let rig = Rig::new("tg-task", "gw/none");
    let pane = rig.server("pane/s");
    let p = pane.to_str().unwrap();
    let out = rig.dir.join("path.out");
    let cmd = format!("echo \"$PATH\" > {}; sleep 600", out.display());
    let made = rig.guarded(&["-S", p, "new-window", "-d", "-t", "=standin:", &cmd], &[]);
    assert!(made.status.success(), "{made:?}");
    crate::test_wait::until("the window wrote its PATH", Duration::from_secs(10), || std::fs::read_to_string(&out).is_ok_and(|s| s.ends_with('\n')));
    let path = std::fs::read_to_string(&out).unwrap();
    assert!(path.starts_with(&format!("{}:", rig.guard.display())), "{path}");
}

