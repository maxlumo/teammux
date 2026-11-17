//! Board #155: `tmm teams set` and `tmm teams save` through the REAL CLI against a FAKE server
//! that answers a scripted sequence of calls (`teams_list`, `teams_save`, …) and records every
//! save it is sent. It speaks what `try_rpc` speaks: token auth as id 1, one call as id 2, a
//! fresh connection per RPC.
#![cfg(target_os = "linux")]

use futures_util::{SinkExt, StreamExt};
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

type Script = Vec<serde_json::Value>;

/// A server announcing `caps`, answering the n-th call with `script[n]` (`{"result": …}` or
/// `{"error": …}`), and recording each call's method and params.
fn fake(caps: &[&str], script: Script) -> (String, Arc<Mutex<Vec<serde_json::Value>>>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (tx, rx) = std::sync::mpsc::channel();
    let (caps, log) = (serde_json::json!(caps), seen.clone());
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_io().build().unwrap();
        rt.block_on(async move {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            tx.send(listener.local_addr().unwrap().to_string()).unwrap();
            let mut script = script.into_iter();
            loop {
                let Ok((stream, _)) = listener.accept().await else { return };
                let Ok(mut ws) = tokio_tungstenite::accept_async(stream).await else { continue };
                let Some(Ok(Message::Text(_))) = ws.next().await else { continue };
                let login = serde_json::json!({ "id": 1, "result": { "ok": true, "authenticated": true, "caps": caps } });
                let _ = ws.send(Message::Text(login.to_string().into())).await;
                let Some(Ok(Message::Text(call))) = ws.next().await else { continue };
                let call: serde_json::Value = serde_json::from_str(&call).unwrap();
                log.lock().unwrap().push(serde_json::json!({ "method": call["method"], "params": call["params"] }));
                let mut body = script.next().unwrap_or_else(|| serde_json::json!({ "error": { "code": -32603, "message": "unscripted call" } }));
                body["id"] = serde_json::json!(2);
                let _ = ws.send(Message::Text(body.to_string().into())).await;
                let _ = ws.close(None).await;
            }
        });
    });
    (format!("ws://{}", rx.recv().unwrap()), seen)
}

fn run(server: &str, args: &[&str]) -> (bool, String, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_tmm"))
        .args(args)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", { let h = tmux_mobile::config::test_scratch("tmm-home"); std::fs::create_dir_all(&h).unwrap(); h })
        .env("TMM_SERVER", server)
        .env("TMM_TOKEN", "t")
        .env("TMM_PROJECT", "p")
        .env("TMM_AGENT", "orchestrator")
        .output()
        .unwrap();
    (out.status.success(), String::from_utf8_lossy(&out.stdout).to_string(), String::from_utf8_lossy(&out.stderr).to_string())
}

const CAPS: &[&str] = &["mcp_masked", "team_rev"];
fn listed(rev: &str, description: &str, model: &str) -> serde_json::Value {
    serde_json::json!({ "result": { "teams": [{ "name": "crew", "description": description, "rev": rev,
        "members": serde_json::json!([{ "name": "c", "base": "builder", "role": "build", "model": model }]).to_string() }] } })
}
fn stale() -> serde_json::Value {
    serde_json::json!({ "error": { "code": -32012, "message": "team 'crew' changed since it was read", "data": { "current": null } } })
}
fn saves(seen: &Arc<Mutex<Vec<serde_json::Value>>>) -> Vec<serde_json::Value> {
    seen.lock().unwrap().iter().filter(|c| c["method"] == "teams_save").map(|c| c["params"]["def"].clone()).collect()
}

/// One field on the rev it read; refused as stale, read again: the description changed
/// elsewhere, so the model is re-applied once on the new rev and the description is kept.
#[test]
fn teams_set_re_applies_once_over_a_change_elsewhere() {
    let ok = serde_json::json!({ "result": { "ok": true, "name": "crew", "members": 1 } });
    let (server, seen) = fake(CAPS, vec![listed("r1", "D1", "m1"), stale(), listed("r2", "D9", "m1"), ok]);
    let (ok, out, err) = run(&server, &["teams", "set", "crew", "--member", "c", "--model", "m2"]);
    assert!(ok, "{out:?} {err:?}");
    assert!(out.contains("✓ saved team crew (re-applied over a newer change elsewhere in it)"), "{out:?}");
    let s = saves(&seen);
    assert_eq!((s[0]["base"].as_str(), s[1]["base"].as_str(), s[1]["description"].as_str()), (Some("r1"), Some("r2"), Some("D9")));
    let model = |d: &serde_json::Value| serde_json::from_str::<serde_json::Value>(d["members"].as_str().unwrap()).unwrap()[0]["model"].clone();
    assert_eq!((model(&s[0]), model(&s[1])), (serde_json::json!("m2"), serde_json::json!("m2")));
}

/// The SAME field changed meanwhile: refused, its value now printed, and no second save.
#[test]
fn teams_set_refuses_when_its_own_field_changed_meanwhile() {
    let (server, seen) = fake(CAPS, vec![listed("r1", "D1", "m1"), stale(), listed("r2", "D1", "m7")]);
    let (ok, out, err) = run(&server, &["teams", "set", "crew", "--member", "c", "--model", "m2"]);
    assert!(!ok, "{out:?}");
    assert!(err.contains("changed since you read it") && err.contains("m7"), "{err:?}");
    assert_eq!(saves(&seen).len(), 1, "nothing re-sent");
}

/// An older server (no `team_rev`) would overwrite whatever it is sent: both verbs refuse
/// before any save is sent.
#[test]
fn teams_set_and_save_refuse_an_older_server_before_sending() {
    let (server, seen) = fake(&["mcp_masked"], vec![listed("r1", "D1", "m1")]);
    let (ok, _out, err) = run(&server, &["teams", "set", "crew", "--description", "D2"]);
    assert!(!ok && err.contains("team_rev"), "{err:?}");
    let (ok, _out, err) = run(&server, &["teams", "save", "--name", "crew", "--def", r#"[{"name":"m","base":"d1"}]"#]);
    assert!(!ok && err.contains("team_rev"), "{err:?}");
    assert!(saves(&seen).is_empty(), "no save reached it");
}

/// `tmm teams save` without --description sends none (the server keeps it), with --base its rev.
#[test]
fn teams_save_sends_no_description_it_was_not_given_and_its_base() {
    let ok = serde_json::json!({ "result": { "ok": true, "name": "crew", "members": 1 } });
    let (server, seen) = fake(CAPS, vec![ok]);
    let (ok, out, err) = run(&server, &["teams", "save", "--name", "crew", "--def", r#"[{"name":"m","base":"d1"}]"#, "--base", "r1"]);
    assert!(ok, "{out:?} {err:?}");
    let s = saves(&seen);
    assert_eq!((s[0].get("description"), s[0]["base"].as_str()), (None, Some("r1")));
}
