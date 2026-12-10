//! `tmm agent engine <name> v2|v3 [--yes]` (board #226, ruling 226-7 (B)) through the REAL CLI against a FAKE
//! server: told first (nothing sent without --yes), then the move and, for a running agent, its restart. The RPC's
//! own refusals and its one room line are the server's (`server/hub_rpc/agent_settings_tests.rs`).
#![cfg(target_os = "linux")]

use futures_util::{SinkExt, StreamExt};
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

struct Fake {
    calls: Arc<Mutex<Vec<String>>>,
    addr: String,
}

/// `running`: what the fake's `hub_agent_engine` says of the agent; `changed`: whether the move applied.
fn fake(changed: bool, running: bool) -> Fake {
    let calls: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let seen = calls.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_io().build().unwrap();
        rt.block_on(async move {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            tx.send(listener.local_addr().unwrap().to_string()).unwrap();
            loop {
                let Ok((stream, _)) = listener.accept().await else { return };
                let seen = seen.clone();
                let Ok(mut ws) = tokio_tungstenite::accept_async(stream).await else { continue };
                let Some(Ok(Message::Text(_))) = ws.next().await else { continue };
                let _ = ws.send(Message::Text(r#"{"id":1,"result":{"ok":true,"authenticated":true,"caps":[]}}"#.to_string().into())).await;
                let Some(Ok(Message::Text(raw))) = ws.next().await else { continue };
                let call: serde_json::Value = serde_json::from_str(&raw).unwrap();
                let method = call["method"].as_str().unwrap_or_default().to_string();
                seen.lock().unwrap().push(method.clone());
                let result = match method.as_str() {
                    "hub_agent_engine" => serde_json::json!({ "agent": "dev", "engine": call["params"]["engine"], "changed": changed, "running": running }),
                    _ => serde_json::json!({ "ok": true }),
                };
                let _ = ws.send(Message::Text(serde_json::json!({ "id": 2, "result": result }).to_string().into())).await;
                let _ = ws.close(None).await;
            }
        });
    });
    Fake { calls, addr: format!("ws://{}", rx.recv().unwrap()) }
}

impl Fake {
    fn run(&self, args: &[&str]) -> (Option<i32>, String, String) {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_tmm"))
            .args(args)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", { let h = tmux_mobile::config::test_scratch("tmm-home-226"); std::fs::create_dir_all(&h).unwrap(); h })
            .env("TMM_SERVER", &self.addr)
            .env("TMM_TOKEN", "t")
            .env("TMM_PROJECT", "p")
            .output()
            .unwrap();
        (out.status.code(), String::from_utf8_lossy(&out.stdout).to_string(), String::from_utf8_lossy(&out.stderr).to_string())
    }
    fn methods(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

#[test]
fn the_move_is_told_first_and_sends_nothing_without_yes() {
    let f = fake(true, true);
    let (code, _, err) = f.run(&["agent", "engine", "dev", "v3"]);
    assert_eq!(code, Some(1), "{err}");
    assert!(err.contains("moving dev to v3 starts its conversation fresh") && err.contains("Nothing was changed") && err.contains("tmm agent engine dev v3 --yes"), "{err}");
    assert!(f.methods().is_empty(), "nothing was sent");
    let (code, _, err) = f.run(&["agent", "engine", "dev", "v1", "--yes"]);
    assert_eq!(code, Some(5), "a usage error: {err}");
    assert!(err.contains("agent engine is v2 or v3"), "{err}");
    let (code, _, err) = f.run(&["agent", "engine", "dev"]);
    assert_eq!(code, Some(5), "a usage error: {err}");
    assert!(f.methods().is_empty());
}

#[test]
fn with_yes_a_running_agent_is_moved_then_restarted_and_a_stopped_one_only_moved() {
    let f = fake(true, true);
    let (code, out, err) = f.run(&["agent", "engine", "dev", "v3", "--yes"]);
    assert_eq!(code, Some(0), "{out} {err}");
    assert_eq!(f.methods(), vec!["hub_agent_engine", "hub_agent_restart"]);
    assert!(out.contains("dev → v3, restarted on it (a fresh conversation)"), "{out}");
    let f = fake(true, false);
    let (_, out, _) = f.run(&["agent", "engine", "dev", "v3", "--yes"]);
    assert_eq!(f.methods(), vec!["hub_agent_engine"], "a stopped agent is not started");
    assert!(out.contains("dev → v3 at its next start"), "{out}");
    let f = fake(false, true);
    let (_, out, _) = f.run(&["agent", "engine", "dev", "v2", "--yes"]);
    assert_eq!(f.methods(), vec!["hub_agent_engine"], "already on it: no restart");
    assert!(out.contains("dev already runs v2"), "{out}");
}
