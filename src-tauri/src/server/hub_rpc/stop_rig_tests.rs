//! Board #261, acceptance 1 and 2 on a REAL gateway process of this tree (design note 7's rig, made a row): a
//! private tmux server this test creates, a scratch HOME and XDG roots, a config pointing at that socket on a free
//! port, 12 fake queue-mode codex agents, `@all` sent by the real `tmm`, the gateway SIGKILLed as soon as the first
//! agent shows the line (mid fan-out: typing is about 245 ms per recipient), then started again. The property, per
//! agent: typed at most once, and an agent the line never reached is said in the room (`[tmm] unconfirmed <agent>`
//! or `[tmm] not delivered to <agent>`). The fake sends no hooks, so a line that WAS typed is also reported
//! unconfirmed once its ack window passes; that is the fake's limit, not a loss. On main the agents not reached at
//! the kill were never typed and nothing said so (note 7: a4-a12, 60 s after the restart).
//!
//! Board #267 (ruling 267-1 (F)): the same rig for road 5, a wake to `@all` scheduled 10 s ahead (`--in`'s least) by the real `tmm`
//! and fired by the gateway's own sleeper. On main the wake, claimed and posted, was never fired again and the agents
//! not reached at the kill were never typed and nothing said (#267 note 4, in-process).
//!
//! They run a gateway binary, so they are ignored in the ordinary suite. Build this tree's binaries first, then run
//! them: `cd src-tauri && cargo build --offline --no-default-features --bin server --bin tmm`, then
//! `pnpm run test:rust -- --lib -- --ignored a_real_gateway_killed_mid_fan_out`, both inside `scripts/isolated.mjs`.
use crate::tmux::test_support::{GlobalSocket, PrivateTmux};

const FAKE: &str = "\
import os, sys, time, tty
tty.setraw(0)
time.sleep(1.0)  # // grace: nothing may be typed before the ready marker, as #38's fake
sys.stdout.write('\\u203a Ask Codex to do anything\\r\\n'); sys.stdout.flush()
buf = b''
while True:
    c = os.read(0, 1)
    if c == b'\\r':
        sys.stdout.write('SUBMIT:' + buf.decode('utf-8', 'replace')[-30:] + '\\r\\n'); sys.stdout.flush()
        buf = b''
    else:
        buf += c
";

pub(super) fn bin(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/debug").join(name)
}

#[test]
#[ignore = "runs this tree's gateway binary: build target/debug/server and tmm first (see the module doc)"]
fn a_real_gateway_killed_mid_fan_out_types_each_agent_once_or_says_so() {
    killed_mid_fan_out("r261", "KILL-261", &["send", "@all KILL-261"]);
}

#[test]
#[ignore = "runs this tree's gateway binary: build target/debug/server and tmm first (see the module doc)"]
fn a_real_gateway_killed_mid_fan_out_of_a_fired_wake_types_each_agent_once_or_says_so() {
    killed_mid_fan_out("r267", "WAKE-267", &["send", "@all WAKE-267", "--in", "10s"]);
}

/// The rig: `session` adopted with 12 fake agents, `trigger` run by the real `tmm` in the background, the gateway
/// killed when the first agent shows `marker`, then started again; each agent typed once or said once.
fn killed_mid_fan_out(session: &str, marker: &str, trigger: &[&str]) {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, session);
    let socket = server.socket().to_string();
    let root = crate::config::test_scratch(&format!("tmm-{session}"));
    let (home, cfg, ws) = (root.join("home"), root.join("xdg-config"), root.join("ws"));
    for d in [&home, &cfg.join("teammux"), &ws] {
        std::fs::create_dir_all(d).unwrap();
    }
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    std::fs::write(cfg.join("teammux/config.toml"), format!("host = \"127.0.0.1\"\nport = {port}\ntoken = \"rig-token-261\"\ntmux_socket = \"{socket}\"\n")).unwrap();
    std::fs::write(ws.join("cli.py"), FAKE).unwrap();
    let cmd = format!("exec -a codex python3 {}", ws.join("cli.py").display());
    let names: Vec<String> = (1..=12).map(|i| format!("a{i}")).collect();
    let dir = ws.to_string_lossy().to_string();
    for (i, name) in names.iter().enumerate() {
        let h = ws.join(".tmm/agents").join(name);
        std::fs::create_dir_all(&h).unwrap();
        crate::projects::spawn::LaunchRecipe { backend: "codex", env: &[], cmd: &cmd, spawned_by: "", team: None, agent_def: "", member: "", from_member: "", input_mode: "queue" }.write(&h).unwrap();
        let run = format!("bash -c '{cmd}'");
        if i == 0 {
            server.run(&["new-session", "-d", "-x", "200", "-y", "50", "-s", session, "-n", name, "-c", &dir, &run]).unwrap();
        } else {
            server.run(&["new-window", "-d", "-t", &format!("={session}:"), "-n", name, "-c", &dir, &run]).unwrap();
        }
    }
    let screen = |n: &str| crate::tmux::capture_pane_plain(&format!("{session}:{n}"), Some(200)).unwrap_or_default();
    let submits = |n: &str, m: &str| screen(n).lines().filter(|l| l.starts_with("SUBMIT:") && l.contains(m)).count();
    for n in &names {
        crate::test_wait::until_saying(&format!("{n} ready"), std::time::Duration::from_secs(20), || screen(n).contains("Ask Codex"), || screen(n));
    }
    let envs = |c: &mut std::process::Command| {
        c.env_clear().env("PATH", "/usr/bin:/bin").env("HOME", &home).env("XDG_CONFIG_HOME", &cfg).env("XDG_DATA_HOME", root.join("xdg-data")).env("XDG_STATE_HOME", root.join("xdg-state"));
    };
    let start = || {
        let mut c = std::process::Command::new(bin("server"));
        envs(&mut c);
        c.stdout(std::fs::File::create(root.join("gw.log")).unwrap()).stderr(std::fs::File::create(root.join("gw.err")).unwrap());
        c.spawn().expect("this tree's gateway binary (see the module doc)")
    };
    let tmm = |args: &[&str]| {
        let mut c = std::process::Command::new(bin("tmm"));
        envs(&mut c);
        c.env("TMM_SERVER", format!("ws://127.0.0.1:{port}")).env("TMM_TOKEN", "rig-token-261").env("TMM_PROJECT", session).args(args);
        c.output().unwrap()
    };
    let gw_err = || std::fs::read_to_string(root.join("gw.err")).unwrap_or_default();
    let mut gw = start();
    crate::test_wait::until_saying("the gateway answers", std::time::Duration::from_secs(30), || tmm(&["log", "--limit", "1"]).status.success(), gw_err);
    // The project, adopted through the gateway's own RPC (plain token), as the app does.
    let adopted = {
        use futures_util::{SinkExt, StreamExt};
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async move {
            let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}/")).await.unwrap();
            let _ = ws.next().await;
            ws.send(tokio_tungstenite::tungstenite::Message::Text(serde_json::json!({"method": "auth", "params": {"token": "rig-token-261"}}).to_string().into())).await.unwrap();
            let _ = ws.next().await;
            ws.send(tokio_tungstenite::tungstenite::Message::Text(serde_json::json!({"id": 2, "method": "project_adopt", "params": {"session": session, "name": session}}).to_string().into())).await.unwrap();
            format!("{:?}", ws.next().await)
        })
    };
    assert!(!adopted.contains("\"error\""), "adopted: {adopted}");

    // The sender in a background process; the kill as soon as the first agent shows the line.
    let mut c = std::process::Command::new(bin("tmm"));
    envs(&mut c);
    c.env("TMM_SERVER", format!("ws://127.0.0.1:{port}")).env("TMM_TOKEN", "rig-token-261").env("TMM_PROJECT", session).args(trigger);
    let sender = c.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap();
    crate::test_wait::until_saying("the first agent shows the line", std::time::Duration::from_secs(40), || names.iter().any(|n| submits(n, marker) > 0), || screen("a1"));
    gw.kill().unwrap(); // SIGKILL, mid fan-out
    let _ = gw.wait();
    let at_kill: Vec<usize> = names.iter().map(|n| submits(n, marker)).collect();
    let sent = sender.wait_with_output().unwrap();
    assert!(at_kill.iter().any(|n| *n == 0), "the kill came mid fan-out: {at_kill:?}");

    let mut gw = start();
    crate::test_wait::until_saying("the gateway answers again", std::time::Duration::from_secs(30), || tmm(&["log", "--limit", "1"]).status.success(), gw_err);
    let log = || String::from_utf8_lossy(&tmm(&["log", "--limit", "100"]).stdout).to_string();
    let said = |n: &str| {
        let l = log();
        l.matches(&format!("[tmm] unconfirmed {n} ")).count() + l.matches(&format!("[tmm] not delivered to {n} ")).count()
    };
    // Typed after the restart, or said: past the 45 s ack window and the capture tick's sweep.
    crate::test_wait::until_saying("every agent typed or said", std::time::Duration::from_secs(120), || names.iter().all(|n| submits(n, marker) == 1 || said(n) == 1), log);
    let after: Vec<(usize, usize)> = names.iter().map(|n| (submits(n, marker), said(n))).collect();
    let _ = gw.kill();
    let _ = gw.wait();
    eprintln!(
        "[{session}] tmm exit {:?} ({}); typed per agent at the kill {at_kill:?}; (typed, said) per agent after the restart {after:?}",
        sent.status.code(),
        String::from_utf8_lossy(&sent.stderr).trim()
    );
    for (n, (typed, reported)) in names.iter().zip(&after) {
        assert!(*typed <= 1, "{n} typed twice: {after:?}");
        assert!(*reported <= 1, "{n} said twice: {after:?}");
        assert!(*typed == 1 || *reported == 1, "{n} neither typed nor said: {after:?}");
    }
    let _ = std::fs::remove_dir_all(&root);
}
