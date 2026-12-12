//! Board #263 (ruling 263-1 (8)) on a REAL gateway process of this tree: a post's answer leaves before its typing,
//! and every recipient is still typed exactly once after it. The rig is #261's (`stop_rig_tests`): a private tmux
//! server this test creates, a scratch HOME and XDG roots, a config pointing at that socket on a free port, 24 fake
//! queue-mode codex agents, the project adopted over the gateway's own socket. ORDER is asserted, never a time: at the
//! answer fewer than n recipients are typed (n = 12 and 24; on main it was n of n, note 4); each recipient typed once
//! after; the same with the socket closed right after the request, and through the real `tmm send` to 24. The times and
//! the load are PRINTED (1, 6, 12 and 24 recipients; with `RIG_263_BURN=<n>` again under n busy processes). Board
//! #276 adds the live read sent straight after a post to 24: answered before the typing, every pane typed once.
//!
//! It runs a gateway binary, so it is ignored in the ordinary suite. Build this tree's binaries first, then run it:
//! `cd src-tauri && cargo build --offline --no-default-features --bin server --bin tmm`, then
//! `pnpm run test:rust -- --lib -- --ignored a_real_gateway_answers_a_post_before_its_typing`, both inside
//! `scripts/isolated.mjs`.
use super::super::stop_rig_tests::bin;
use crate::tmux::test_support::{GlobalSocket, PrivateTmux};
use futures_util::{SinkExt, StreamExt};
use std::time::{Duration, Instant};

const TOKEN: &str = "rig-token-263";
/// #261's fake, its SUBMIT line keeping the last 60 characters: a marker and a fence (`test_wait::fenced_submitted`)
/// each fit, and a line to 24 names does not wrap.
const FAKE: &str = "\
import os, sys, time, tty
tty.setraw(0)
time.sleep(1.0)  # // grace: nothing may be typed before the ready marker, as #38's fake
sys.stdout.write('\\u203a Ask Codex to do anything\\r\\n'); sys.stdout.flush()
buf = b''
while True:
    c = os.read(0, 1)
    if c == b'\\r':
        sys.stdout.write('SUBMIT:' + buf.decode('utf-8', 'replace')[-60:] + '\\r\\n'); sys.stdout.flush()
        buf = b''
    else:
        buf += c
";
type Socket = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// One authenticated client socket to the rig's gateway, as the app holds it.
struct Client {
    rt: tokio::runtime::Runtime,
    ws: Option<Socket>,
    next: u64,
}

impl Client {
    fn connect(port: u16) -> Client {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let ws = rt.block_on(async {
            let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}/")).await.unwrap();
            let _ = ws.next().await;
            ws.send(text(serde_json::json!({"method": "auth", "params": {"token": TOKEN}}))).await.unwrap();
            let _ = ws.next().await;
            ws
        });
        Client { rt, ws: Some(ws), next: 10 }
    }

    /// `method` sent, and its answer with the time from the send to it.
    fn call(&mut self, method: &str, params: serde_json::Value) -> (serde_json::Value, Duration) {
        self.next += 1;
        let id = self.next;
        let ws = self.ws.as_mut().unwrap();
        self.rt.block_on(async {
            let t0 = Instant::now();
            ws.send(text(serde_json::json!({"id": id, "method": method, "params": params}))).await.unwrap();
            loop {
                let m = ws.next().await.expect("the gateway closed the socket").unwrap();
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(m.to_text().unwrap_or("")) {
                    if v["id"] == id {
                        return (v, t0.elapsed());
                    }
                }
            }
        })
    }

    /// `method` sent, and the socket closed at once, its answer never read.
    fn send_and_close(mut self, method: &str, params: serde_json::Value) {
        let mut ws = self.ws.take().unwrap();
        self.rt.block_on(async {
            ws.send(text(serde_json::json!({"id": 1, "method": method, "params": params}))).await.unwrap();
            let _ = ws.close(None).await;
        });
    }
}

fn text(v: serde_json::Value) -> tokio_tungstenite::tungstenite::Message {
    tokio_tungstenite::tungstenite::Message::Text(v.to_string().into())
}

/// Busy processes, killed however the row ends (a failing row must not leave them spinning).
struct Burners(Vec<std::process::Child>);

impl Drop for Burners {
    fn drop(&mut self) {
        for b in &mut self.0 {
            let _ = b.kill();
            let _ = b.wait();
        }
    }
}

fn load() -> String {
    std::fs::read_to_string("/proc/loadavg").unwrap_or_default().split(' ').take(3).collect::<Vec<_>>().join(" ")
}

#[test]
#[ignore = "runs this tree's gateway binary: build target/debug/server and tmm first (see the module doc)"]
fn a_real_gateway_answers_a_post_before_its_typing() {
    let session = "r263";
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, session);
    let root = crate::config::test_scratch("tmm-r263");
    let (home, cfg, ws) = (root.join("home"), root.join("xdg-config"), root.join("ws"));
    for d in [&home, &cfg.join("teammux"), &ws] {
        std::fs::create_dir_all(d).unwrap();
    }
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    std::fs::write(cfg.join("teammux/config.toml"), format!("host = \"127.0.0.1\"\nport = {port}\ntoken = \"{TOKEN}\"\ntmux_socket = \"{}\"\n", server.socket())).unwrap();
    std::fs::write(ws.join("cli.py"), FAKE).unwrap();
    let cmd = format!("exec -a codex python3 {}", ws.join("cli.py").display());
    let names: Vec<String> = (1..=24).map(|i| format!("a{i}")).collect();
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
    let target = |n: &str| format!("{session}:{n}");
    let screen = |n: &str| crate::tmux::capture_pane_plain(&target(n), Some(400)).unwrap_or_default();
    let submits = |n: &str, m: &str| screen(n).lines().filter(|l| l.starts_with("SUBMIT:") && l.contains(m)).count();
    for n in &names {
        crate::test_wait::until_saying(&format!("{n} ready"), Duration::from_secs(40), || screen(n).contains("Ask Codex"), || screen(n));
    }
    let envs = |c: &mut std::process::Command| {
        c.env_clear().env("PATH", "/usr/bin:/bin").env("HOME", &home).env("XDG_CONFIG_HOME", &cfg).env("XDG_DATA_HOME", root.join("xdg-data")).env("XDG_STATE_HOME", root.join("xdg-state"));
    };
    let mut gw = {
        let mut c = std::process::Command::new(bin("server"));
        envs(&mut c);
        c.stdout(std::fs::File::create(root.join("gw.log")).unwrap()).stderr(std::fs::File::create(root.join("gw.err")).unwrap());
        c.spawn().expect("this tree's gateway binary (see the module doc)")
    };
    let tmm = |args: &[&str]| {
        let mut c = std::process::Command::new(bin("tmm"));
        envs(&mut c);
        c.env("TMM_SERVER", format!("ws://127.0.0.1:{port}")).env("TMM_TOKEN", TOKEN).env("TMM_PROJECT", session).args(args);
        c.output().unwrap()
    };
    let gw_err = || std::fs::read_to_string(root.join("gw.err")).unwrap_or_default();
    crate::test_wait::until_saying("the gateway answers", Duration::from_secs(30), || tmm(&["log", "--limit", "1"]).status.success(), gw_err);
    let mut client = Client::connect(port);
    let (adopted, _) = client.call("project_adopt", serde_json::json!({"session": session, "name": session}));
    assert!(adopted.get("error").is_none(), "adopted: {adopted}");

    let marker = std::cell::Cell::new(0);
    let fresh = || {
        marker.set(marker.get() + 1);
        format!("M263x{}", marker.get())
    };
    let to = |n: usize| names[..n].iter().map(|a| format!("@{a} ")).collect::<String>();
    // Every one of the first `n` typed `m` exactly once, once every write before this call has been read.
    let typed_once = |n: usize, m: &str| {
        crate::test_wait::until_saying(&format!("{n} recipients typed {m}"), Duration::from_secs(90), || names[..n].iter().all(|a| submits(a, m) > 0), || screen(&names[n - 1]));
        let once: Vec<usize> = names[..n].iter().map(|a| {
            crate::test_wait::fenced_submitted(&target(a));
            submits(a, m)
        }).collect();
        assert!(once.iter().all(|c| *c == 1), "each recipient typed {m} exactly once: {once:?}");
    };

    // ORDER at the answer, over one socket as the app sends it; the times printed.
    let round = |client: &mut Client, label: &str| {
        for n in [1usize, 6, 12, 24] {
            let m = fresh();
            let t0 = Instant::now();
            let (r, answer) = client.call("hub_post", serde_json::json!({"session": session, "from": "human", "body": format!("{}{m}", to(n))}));
            assert!(r.get("error").is_none(), "{r}");
            let at_answer = names[..n].iter().filter(|a| submits(a, &m) > 0).count();
            crate::test_wait::until_saying(&format!("{n} typed"), Duration::from_secs(90), || names[..n].iter().all(|a| submits(a, &m) > 0), || screen(&names[n - 1]));
            let last = t0.elapsed();
            eprintln!("[r263] {label} n={n} answer_ms={} typed_at_answer={at_answer}/{n} last_typed_ms={} load={}", answer.as_millis(), last.as_millis(), load());
            if n >= 12 {
                assert!(at_answer < n, "{label}: the answer for {n} came before the typing: {at_answer} of {n} typed at it");
            }
            typed_once(n, &m);
        }
    };
    round(&mut client, "idle");

    // The socket closed at once, its answer never read: the typing does not depend on it.
    let m = fresh();
    Client::connect(port).send_and_close("hub_post", serde_json::json!({"session": session, "from": "human", "body": format!("{}{m}", to(12))}));
    typed_once(12, &m);
    eprintln!("[r263] socket closed at once: 12 of 12 typed once");

    // The real CLI: `tmm send` to 24 answers before the typing, with its usual output and exit.
    let m = fresh();
    let t0 = Instant::now();
    let sent = tmm(&["send", &format!("{}{m}", to(24))]);
    let wall = t0.elapsed();
    let at_exit = names.iter().filter(|a| submits(a, &m) > 0).count();
    eprintln!("[r263] tmm send n=24 wall_ms={} exit={:?} typed_at_exit={at_exit}/24 load={}", wall.as_millis(), sent.status.code(), load());
    assert!(sent.status.success(), "{}", String::from_utf8_lossy(&sent.stderr));
    assert!(String::from_utf8_lossy(&sent.stdout).contains("✓ sent"), "{}", String::from_utf8_lossy(&sent.stdout));
    assert!(at_exit < 24, "tmm send returned before the typing: {at_exit} of 24 typed at its exit");
    typed_once(24, &m);

    // Board #276: the live read sent at once after a post to 24, on a second socket: its answer no longer waits for
    // the typing, and the two typists (the post's tail and the read's owed flush) take each window's lock in turn, so
    // every pane shows the line exactly once; that all 24 are typed at all is the positive control (`typed_once`).
    let reading = |client: &mut Client, other: &mut Client, label: &str| {
        let m = fresh();
        let (r, post) = client.call("hub_post", serde_json::json!({"session": session, "from": "human", "body": format!("{}{m}", to(24))}));
        assert!(r.get("error").is_none(), "{r}");
        let (a, read) = other.call("hub_activity", serde_json::json!({"session": session}));
        assert!(a.get("error").is_none(), "{a}");
        let at_read = names.iter().filter(|a| submits(a, &m) > 0).count();
        eprintln!("[r276] {label} post n=24 answer_ms={} then hub_activity answer_ms={} typed_at_read_answer={at_read}/24 load={}", post.as_millis(), read.as_millis(), load());
        assert!(at_read < 24, "{label}: the read answered before the typing: {at_read} of 24 typed at it");
        typed_once(24, &m);
    };
    reading(&mut client, &mut Client::connect(port), "idle");

    // The same rounds under load, printed only (`RIG_263_BURN=<n>` busy processes; a `TMM_` name would not cross `test-rust.mjs`).
    let burn: usize = std::env::var("RIG_263_BURN").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    if burn > 0 {
        let _burners = Burners((0..burn).map(|_| std::process::Command::new("python3").args(["-c", "while True: pass"]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap()).collect());
        let busy = || load().split(' ').next().and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0) >= burn as f64 * 0.75;
        crate::test_wait::until_saying("the load rises", Duration::from_secs(120), busy, load);
        // A fresh socket: the first one went unread while the load rose, and the gateway's keepalive closed it.
        round(&mut Client::connect(port), "loaded");
        reading(&mut Client::connect(port), &mut Client::connect(port), "loaded");
    }
    let _ = gw.kill();
    let _ = gw.wait();
    let _ = std::fs::remove_dir_all(&root);
}
