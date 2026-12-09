//! Board #323 (reviewer setup P1-1/2/4): the first-run setup through the REAL
//! `tmm gateway install` control flow — an isolated HOME and config root, a
//! fake init system on PATH that only logs, and a test service name. A
//! cancel or an unreadable config stops the whole command: no config, no
//! unit, no native call, no secret on the terminal.
#![cfg(target_os = "linux")]

use std::path::{Path, PathBuf};
use std::process::Command;

struct World {
    root: PathBuf,
    calls: PathBuf,
}

impl World {
    fn new(tag: &str) -> World {
        let root = tmux_mobile::config::test_scratch(&format!("setup-cli-{tag}"));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::create_dir_all(root.join("cfg/tmux-mobile")).unwrap();
        let calls = root.join("calls.log");
        for tool in ["systemctl", "launchctl", "journalctl"] {
            let f = root.join("bin").join(tool);
            std::fs::write(&f, format!("#!/bin/sh\necho \"{tool} $*\" >> '{}'\nexit 0\n", calls.display())).unwrap();
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        World { root, calls }
    }
    fn config(&self) -> PathBuf {
        self.root.join("cfg/tmux-mobile/config.toml")
    }
    fn cmd(&self, program: &str) -> Command {
        let mut c = Command::new(program);
        c.env_clear()
            .env("HOME", &self.root)
            .env("XDG_CONFIG_HOME", self.root.join("cfg"))
            .env("PATH", format!("{}:/usr/bin:/bin", self.root.join("bin").display()))
            .env("TMM_GATEWAY_SERVICE", format!("tmux-mobile-gateway-test-{}.service", std::process::id()))
            .current_dir(&self.root);
        c
    }
    fn native_calls(&self) -> String {
        std::fs::read_to_string(&self.calls).unwrap_or_default()
    }
    fn units(&self) -> usize {
        std::fs::read_dir(self.root.join(".config/systemd/user")).map(|d| d.count()).unwrap_or(0)
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn have(tool: &str) -> bool {
    Command::new("sh").args(["-c", &format!("command -v {tool}")]).output().map(|o| o.status.success()).unwrap_or(false)
}

/// `tmm gateway install` in a pty, with `answers` on its stdin then EOF.
fn in_pty(w: &World, answers: &str) -> (i32, String) {
    let tmm = env!("CARGO_BIN_EXE_tmm");
    let mut c = w.cmd("script");
    c.args(["-qec", &format!("{tmm} gateway install"), "/dev/null"]).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    let mut child = c.spawn().unwrap();
    use std::io::Write;
    child.stdin.take().unwrap().write_all(answers.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    (out.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

#[test]
fn a_cancelled_first_run_installs_and_starts_nothing() {
    if !have("script") {
        eprintln!("SKIPPED: no script(1) for a pty");
        return;
    }
    let w = World::new("cancel");
    let (code, out) = in_pty(&w, "8080\n");
    assert_ne!(code, 0, "{out}");
    assert!(out.contains("setup cancelled") && out.contains("nothing was installed or started"), "{out}");
    assert!(!w.config().exists(), "no config written");
    assert!(!w.root.join("cfg/tmux-mobile/machine_id").exists(), "no machine id");
    assert_eq!(w.units(), 0, "no unit");
    assert_eq!(w.native_calls(), "", "no native call");
}

#[test]
fn an_unreadable_config_stops_the_command_and_quotes_nothing() {
    let w = World::new("closed");
    let bad = "port = 1\ntoken = \"DUMMY-SECRET-0123\"x\n";
    std::fs::write(w.config(), bad).unwrap();
    let tmm = env!("CARGO_BIN_EXE_tmm");
    // No terminal (stdin closed) and, where available, a terminal too.
    let out = w.cmd(tmm).args(["gateway", "install"]).stdin(std::process::Stdio::null()).output().unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(!out.status.success(), "{text}");
    assert!(text.contains("does not parse") && text.contains("line 2"), "{text}");
    let mut seen = vec![text];
    if have("script") {
        let (code, t) = in_pty(&w, "\n\n\n\n\n");
        assert_ne!(code, 0, "{t}");
        seen.push(t);
    }
    for t in &seen {
        assert!(!t.contains("DUMMY-SECRET"), "the secret reached the terminal: {t}");
    }
    assert_eq!(std::fs::read_to_string(w.config()).unwrap(), bad, "bytes unchanged");
    assert!(!w.root.join("cfg/tmux-mobile/machine_id").exists(), "no machine id");
    assert_eq!(w.units(), 0);
    assert_eq!(w.native_calls(), "", "no native call");
}

#[test]
fn paths_answered_relative_are_absolute_for_the_service() {
    if !have("script") {
        eprintln!("SKIPPED: no script(1) for a pty");
        return;
    }
    if !have("openssl") {
        eprintln!("SKIPPED: no openssl to make a certificate");
        return;
    }
    let w = World::new("abs");
    let ok = Command::new("openssl")
        .args(["req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1", "-nodes", "-days", "2", "-subj", "/CN=gw", "-addext", "subjectAltName=IP:127.0.0.1", "-keyout", "k.pem", "-out", "c.pem"])
        .current_dir(&w.root).output().unwrap();
    assert!(ok.status.success(), "openssl: {}", String::from_utf8_lossy(&ok.stderr));
    let tmm = env!("CARGO_BIN_EXE_tmm");
    // A FREE port, never a fixed one (board #476): two agents' Rust gates on
    // one host ran this test at once and the second gateway failed with
    // 'Address already in use'. The OS hands out a port nobody holds; it is
    // released at once for the gateway to take.
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    // `tmm setup` from the scratch dir with relative answers …
    let mut c = w.cmd("script");
    c.args(["-qec", &format!("{tmm} setup"), "/dev/null"]).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped());
    let mut child = c.spawn().unwrap();
    use std::io::Write;
    child.stdin.take().unwrap().write_all(format!("{port}\n127.0.0.1\nsock\nc.pem\nk.pem\n").as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
    // … and the service's view (config.toml alone) from ANOTHER cwd names the same files.
    let text = std::fs::read_to_string(w.config()).unwrap();
    for (k, f) in [("tls_cert", "c.pem"), ("tls_key", "k.pem"), ("tmux_socket", "sock")] {
        let want = format!("{k} = \"{}\"", w.root.join(f).display());
        assert!(text.contains(&want), "{k}: {text}");
    }
    // The managed start, from `/`: it must load the cert and key it was told.
    let mut srv = w.cmd(tmm).current_dir("/").args(["gateway", "start", "--service"])
        .stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap();
    // Read both streams as they come and stop at the listening line, at most 20 s (board #159 B5a).
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let pipes: Vec<Box<dyn std::io::Read + Send>> = vec![Box::new(srv.stdout.take().unwrap()), Box::new(srv.stderr.take().unwrap())];
    for pipe in pipes { let tx = tx.clone(); std::thread::spawn(move || { use std::io::BufRead; for line in std::io::BufReader::new(pipe).lines().map_while(Result::ok) { let _ = tx.send(line); } }); }
    let (want, mut log, until) = (format!("listening on wss://127.0.0.1:{port}"), String::new(), std::time::Instant::now() + std::time::Duration::from_secs(20));
    while !log.contains(&want) { match rx.recv_timeout(until.saturating_duration_since(std::time::Instant::now())) { Ok(line) => { log.push_str(&line); log.push('\n'); } Err(_) => break } }
    let _ = srv.kill();
    let _ = srv.wait();
    assert!(log.contains(&format!("listening on wss://127.0.0.1:{port}")), "the service started from / found its TLS files: {log}");
}

/// Board #216 (ruling 216-8): `tmm setup --host` through the REAL CLI, in an isolated root: the five cases, the two
/// spellings the guide's shell edit broke (a config path with a space, an indented host line), the token never on
/// the output, the file 0600 and byte-for-byte unchanged when nothing is written.
#[test]
fn setup_host_sets_the_listen_address_with_no_question_and_never_overwrites_another() {
    use std::os::unix::fs::PermissionsExt;
    let tmm = env!("CARGO_BIN_EXE_tmm");
    let w = World::new("host");
    // A config root whose path holds a space (validator note 31: the guide's awk cut it).
    let spaced = w.root.join("has space");
    std::fs::create_dir_all(&spaced).unwrap();
    let run = |args: &[&str]| {
        let mut c = w.cmd(tmm);
        c.env("XDG_CONFIG_HOME", &spaced).args(args);
        let o = c.output().unwrap();
        (o.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
    };
    let cfg = spaced.join("teammux/config.toml");
    // 1. No config: created, with this host and a token that is not printed.
    let (code, out) = run(&["setup", "--host", "127.0.0.1"]);
    assert_eq!(code, 0, "{out}");
    let text = std::fs::read_to_string(&cfg).unwrap();
    let file: toml::Table = toml::from_str(&text).unwrap();
    assert_eq!(file["host"].as_str(), Some("127.0.0.1"), "{text}");
    let token = file["token"].as_str().unwrap().to_string();
    assert!(!token.is_empty() && !out.contains(&token), "the token is not printed: {out}");
    assert_eq!(std::fs::metadata(&cfg).unwrap().permissions().mode() & 0o777, 0o600);
    // 2. The same host: nothing written.
    let before = std::fs::read(&cfg).unwrap();
    let (code, out) = run(&["setup", "--host", "127.0.0.1"]);
    assert_eq!((code, std::fs::read(&cfg).unwrap() == before), (0, true), "{out}");
    assert!(out.contains("already"), "{out}");
    // 3. Another host: refused, named, nothing written; 4. --replace changes only the host.
    let wide = format!("host = \"0.0.0.0\"\ntoken = \"{token}\"\n# a comment of the person's\n");
    std::fs::write(&cfg, &wide).unwrap();
    let (code, out) = run(&["setup", "--host", "127.0.0.1"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("already says host = \"0.0.0.0\"") && out.contains("--replace") && !out.contains(&token), "{out}");
    assert_eq!(std::fs::read_to_string(&cfg).unwrap(), wide, "byte for byte");
    let (code, out) = run(&["setup", "--host", "127.0.0.1", "--replace"]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(std::fs::read_to_string(&cfg).unwrap(), wide.replace("0.0.0.0", "127.0.0.1"), "only the host changed");
    // 5. An indented host line is a host (the guide's grep missed it and prepended a second one).
    let indented = format!("  host = \"0.0.0.0\"\ntoken = \"{token}\"\n");
    std::fs::write(&cfg, &indented).unwrap();
    let (code, _) = run(&["setup", "--host", "127.0.0.1"]);
    assert_eq!((code, std::fs::read_to_string(&cfg).unwrap()), (1, indented));
    // An existing file with no host (a first launch's token-only config, its gateway on 0.0.0.0): an existing install,
    // refused byte for byte with the address in effect and --replace named (ruling 216-16); with --replace, set at
    // the top level, the table kept.
    let token_only = format!("token = \"{token}\"\n\n[extra]\nkey = 1\n");
    std::fs::write(&cfg, &token_only).unwrap();
    let (code, out) = run(&["setup", "--host", "127.0.0.1"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("has no host, so \"0.0.0.0\" is in effect") && out.contains("--replace") && !out.contains(&token), "{out}");
    assert_eq!(std::fs::read_to_string(&cfg).unwrap(), token_only, "byte for byte");
    let (code, out) = run(&["setup", "--host", "127.0.0.1", "--replace"]);
    assert_eq!(code, 0, "{out}");
    let file: toml::Table = toml::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
    assert_eq!(file["host"].as_str(), Some("127.0.0.1"));
    // An exported TOKEN (measured on #216: a first start then wrote no token into the file): the new file still gets
    // a token of its own, never the environment's, and neither is printed.
    std::fs::remove_file(&cfg).unwrap();
    let mut c = w.cmd(tmm);
    let o = c.env("XDG_CONFIG_HOME", &spaced).env("TOKEN", "synthetic-216-env").args(["setup", "--host", "127.0.0.1"]).output().unwrap();
    let out = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    assert_eq!(o.status.code(), Some(0), "{out}");
    let file: toml::Table = toml::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
    let own = file["token"].as_str().unwrap().to_string();
    assert!(!own.is_empty() && own != "synthetic-216-env" && !out.contains("synthetic-216-env") && !out.contains(&own), "{out}");
    // The same ADDRESS in another spelling is the same (ruling 216-14, validator note 52): exit 0, nothing written.
    std::fs::write(&cfg, format!("host = \"0:0:0:0:0:0:0:1\"\ntoken = \"{own}\"\n")).unwrap();
    let before = std::fs::read(&cfg).unwrap();
    let (code, out) = run(&["setup", "--host", "::1"]);
    assert_eq!((code, std::fs::read(&cfg).unwrap() == before), (0, true), "{out}");
    // Not an address: refused, nothing written.
    let (code, out) = run(&["setup", "--host", "my-laptop"]);
    assert!(code != 0 && out.contains("an IP address"), "{out}");
}
