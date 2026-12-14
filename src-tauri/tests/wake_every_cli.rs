//! `tmm send "@x text" --every <span> [--in | --at]` and `tmm wake list` (board #297) through the REAL CLI against a
//! FAKE server. What these watch is what the CLI sends and prints: `hub_wake_every` with the interval in seconds and
//! the first time only when one was given; an older server's refusal by the method's name, with no fallback to a
//! one-shot; the usage refusals that send nothing; and the list's interval and last occurrence. The bounds and the
//! fire are the server's, pinned in `projects/wakes.rs` and `server/hub_rpc/every_tests.rs`.
#![cfg(target_os = "linux")]

use futures_util::{SinkExt, StreamExt};
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

type Calls = Arc<Mutex<Vec<(String, serde_json::Value)>>>;

/// `older`: a server without `hub_wake_every`, which answers it as an unknown method.
fn fake(older: bool) -> (String, Calls) {
    let calls: Calls = Arc::new(Mutex::new(Vec::new()));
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
                let login = r#"{"id":1,"result":{"ok":true,"authenticated":true,"caps":["board_dispatch"]}}"#;
                let _ = ws.send(Message::Text(login.to_string().into())).await;
                let Some(Ok(Message::Text(raw))) = ws.next().await else { continue };
                let call: serde_json::Value = serde_json::from_str(&raw).unwrap();
                let method = call["method"].as_str().unwrap_or_default().to_string();
                seen.lock().unwrap().push((method.clone(), call["params"].clone()));
                let answer = match method.as_str() {
                    "hub_wake_every" if older => serde_json::json!({ "id": 2, "error": { "code": -32601, "message": "unknown hub method: hub_wake_every" } }),
                    "hub_wake_every" => serde_json::json!({ "id": 2, "result": { "id": 41, "session": "p", "sender": "lead", "body": call["params"]["body"], "due_at": 1_900_000_000, "created_at": 1, "every_secs": call["params"]["every"] } }),
                    "hub_wake_list" => serde_json::json!({ "id": 2, "result": { "wakes": [
                        { "id": 41, "session": "p", "sender": "lead", "body": "@dev check the queue", "due_at": 1_900_000_000, "created_at": 1, "every_secs": 1800, "every": "30m", "last_due": 1_899_998_200, "last_word": "skipped: its project is not up" },
                        { "id": 42, "session": "p", "sender": "lead", "body": "@dev once", "due_at": 1_900_000_600, "created_at": 1, "every_secs": null, "last_due": null, "last_word": null },
                        { "id": 43, "session": "p", "sender": "lead", "body": "task every-43", "due_at": 1_900_001_200, "created_at": 1, "every_secs": 86400, "every": "1d", "last_due": null, "last_word": null, "argv": ["rsync", "-a", "--delete", "/home/me/projects/", "/mnt/backup/projects/", "--exclude", "node_modules"] }
                    ] } }),
                    "hub_wake_task" => serde_json::json!({ "id": 2, "result": { "id": 43, "session": "p", "sender": "lead", "body": "task every-43", "due_at": 1_900_000_000, "created_at": 1, "every_secs": call["params"]["every"], "task": "every-43" } }),
                    _ => serde_json::json!({ "id": 2, "result": { "id": 7 } }),
                };
                let _ = ws.send(Message::Text(answer.to_string().into())).await;
                let _ = ws.close(None).await;
            }
        });
    });
    (format!("ws://{}", rx.recv().unwrap()), calls)
}

fn run(addr: &str, args: &[&str]) -> (Option<i32>, String, String) {
    run_in(&std::env::current_dir().unwrap(), addr, args)
}

fn run_in(dir: &std::path::Path, addr: &str, args: &[&str]) -> (Option<i32>, String, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_tmm"))
        .args(args)
        .current_dir(dir)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", { let h = tmux_mobile::config::test_scratch("tmm-home"); std::fs::create_dir_all(&h).unwrap(); h })
        .env("TZ", "UTC")
        .env("TMM_SERVER", addr)
        .env("TMM_TOKEN", "t")
        .env("TMM_PROJECT", "p")
        .env("TMM_AGENT", "lead")
        .output()
        .unwrap();
    (out.status.code(), String::from_utf8_lossy(&out.stdout).to_string(), String::from_utf8_lossy(&out.stderr).to_string())
}

fn methods(calls: &Calls) -> Vec<String> {
    calls.lock().unwrap().iter().map(|(m, _)| m.clone()).collect()
}

#[test]
fn a_repeating_wake_is_sent_with_its_interval_and_a_first_time_only_when_given() {
    let (addr, calls) = fake(false);
    let (code, out, err) = run(&addr, &["send", "@dev check the queue", "--every", "30m"]);
    assert_eq!(code, Some(0), "{err}");
    assert!(out.starts_with("✓ wake #41 every 30m, first at ") && out.trim_end().ends_with("— cancel: tmm wake cancel 41"), "{out}");
    let (m, p) = calls.lock().unwrap().last().cloned().unwrap();
    assert_eq!(m, "hub_wake_every");
    assert_eq!((p["every"].as_i64(), p["due"].is_null(), p["from"].as_str(), p["body"].as_str()), (Some(1800), true, Some("lead"), Some("@dev check the queue")));
    let (code, _, err) = run(&addr, &["send", "@dev check", "--every", "1h", "--in", "10m"]);
    assert_eq!(code, Some(0), "{err}");
    let p = calls.lock().unwrap().last().unwrap().1.clone();
    assert_eq!(p["every"].as_i64(), Some(3600));
    assert!(p["due"].as_i64().is_some(), "the first time given: {p}");
}

#[test]
fn an_older_server_refuses_it_by_name_and_nothing_else_is_sent() {
    let (addr, calls) = fake(true);
    let (code, out, err) = run(&addr, &["send", "@dev check", "--every", "30m"]);
    assert_ne!(code, Some(0), "{out}");
    assert!(err.contains("unknown hub method: hub_wake_every"), "{err}");
    assert_eq!(methods(&calls), vec!["hub_wake_every".to_string()], "no one-shot in its place");
}

#[test]
fn the_usage_refusals_send_nothing() {
    let (addr, calls) = fake(false);
    for args in [
        &["send", "@dev x", "--every"][..],
        &["send", "@dev x", "--every", "soon"][..],
        &["send", "@dev x", "--every", "30m", "--in", "1m", "--at", "14:30"][..],
        &["send", "@dev x", "--every", "30m", "--when-idle"][..],
    ] {
        let (code, _, err) = run(&addr, args);
        assert_eq!(code, Some(5), "{args:?}: {err}");
    }
    // Ruling 297-3 (4): --every is one more companion --cancel refuses, in the tool's own line.
    let (code, _, err) = run(&addr, &["send", "--cancel", "12", "--every", "10m"]);
    assert_eq!((code, err.trim_end().ends_with("--cancel takes only the id: tmm send --cancel 12")), (Some(5), true), "{err}");
    assert!(methods(&calls).iter().all(|m| m != "hub_wake_every" && m != "hub_wake_add" && m != "hub_command_cancel"), "{:?}", methods(&calls));
}

#[test]
fn the_list_shows_a_repeating_wakes_interval_and_its_last_occurrence() {
    let (addr, _) = fake(false);
    let (code, out, err) = run(&addr, &["wake", "list"]);
    assert_eq!(code, Some(0), "{err}");
    let lines: Vec<&str> = out.lines().collect();
    assert!(lines[0].contains("every 30m lead: @dev check the queue  (last ") && lines[0].ends_with(": skipped: its project is not up)"), "{out}");
    assert!(!lines[1].contains("every") && lines[1].ends_with("lead: @dev once"), "{out}");
    // Board #297b (ruling 297-6 (4)): a command's argument list is printed WHOLE, past the message preview's 60.
    assert!(lines[2].ends_with("every 1d lead: task every-43: rsync -a --delete /home/me/projects/ /mnt/backup/projects/ --exclude node_modules"), "{out}");
}

/// Ruling 297-3 (S1): the one-shot's block moved to wake_cmd.rs and changed shape in the feature commit; its old
/// behaviour, in the tool's own lines. `--in` and `--at` each send hub_wake_add with exactly the fields as before;
/// both given is the same refusal; neither cannot reach the block (the parser refuses a valued flag with no value).
#[test]
fn the_one_shot_wake_answers_as_before() {
    let (addr, calls) = fake(false);
    for args in [&["send", "@dev check", "--in", "10m"][..], &["send", "@dev check", "--at", "2026-12-31 09:00"][..]] {
        let (code, out, err) = run(&addr, args);
        assert_eq!(code, Some(0), "{args:?}: {err}");
        assert!(out.starts_with("✓ wake #7 at ") && out.trim_end().ends_with("— cancel: tmm wake cancel 7"), "{out}");
        let (m, p) = calls.lock().unwrap().last().cloned().unwrap();
        assert_eq!(m, "hub_wake_add");
        let mut keys: Vec<&str> = p.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort();
        assert_eq!(keys, ["body", "due", "from", "session"], "{args:?}");
        assert_eq!((p["body"].as_str(), p["from"].as_str(), p["session"].as_str()), (Some("@dev check"), Some("lead"), Some("p")));
        assert!(p["due"].as_i64().is_some());
    }
    let before = methods(&calls).len();
    let (code, _, err) = run(&addr, &["send", "@dev check", "--in", "10m", "--at", "14:30"]);
    assert_eq!((code, err.trim_end().ends_with("give one of --in <10m|2h|1h30m> or --at <14:30|2026-09-30 09:00>")), (Some(5), true), "{err}");
    let (code, _, err) = run(&addr, &["send", "@dev check", "--at"]);
    assert_eq!((code, err.contains("--at needs a value")), (Some(5), true), "{err}");
    assert_eq!(methods(&calls).len(), before, "nothing sent");
}

/// Board #297b: `tmm task start --every` sends `hub_wake_task` with the argument list, this process's directory and
/// the starter's identity pairs (`tasks::starter_env`), and prints the task's name and how to stop a run.
#[test]
fn a_repeating_command_is_sent_with_its_argv_its_directory_and_its_pairs() {
    let (addr, calls) = fake(false);
    let here = tmux_mobile::config::test_scratch("tmm-297b-cli-cwd");
    std::fs::create_dir_all(&here).unwrap();
    let here = std::fs::canonicalize(&here).unwrap();
    let (code, out, err) = run_in(&here, &addr, &["task", "start", "--every", "1d", "--at", "02:00", "--", "sh", "-c", "echo @dev hi"]);
    assert_eq!(code, Some(0), "{err}");
    assert!(out.starts_with("✓ wake #43 every 1d: task every-43, first at ") && out.trim_end().ends_with("— logs: tmm task logs every-43; cancel: tmm wake cancel 43 (a running task goes on: tmm task stop every-43)"), "{out}");
    let (m, p) = calls.lock().unwrap().last().cloned().unwrap();
    assert_eq!(m, "hub_wake_task");
    assert_eq!((p["argv"].clone(), p["cwd"].as_str(), p["every"].as_i64(), p["from"].as_str(), p["session"].as_str()), (serde_json::json!(["sh", "-c", "echo @dev hi"]), here.to_str(), Some(86400), Some("lead"), Some("p")));
    assert!(p["due"].as_i64().is_some(), "{p}");
    assert_eq!(p["pairs"], serde_json::json!([["TMM_PROJECT", "p"], ["TMM_AGENT", "lead"], ["TMM_SERVER", addr], ["TMM_SOCKET", ""]]));
}

#[test]
fn a_repeating_command_refuses_a_name_and_the_ordinary_starts_flags_and_sends_nothing() {
    let (addr, calls) = fake(false);
    for (args, want) in [
        (&["task", "start", "nightly", "--every", "1d", "--", "true"][..], "a repeating task is named by its schedule (every-<id>): tmm task start --every 1d -- <cmd…>"),
        (&["task", "start", "--every", "1d", "--session", "x", "--", "true"][..], "--session cannot go with --every: a repeating task runs in its own project's session, under its schedule's name"),
        (&["task", "start", "--every", "1d", "--replace", "--", "true"][..], "--replace cannot go with --every: a repeating task runs in its own project's session, under its schedule's name"),
        (&["task", "start", "--every", "1d", "--wake", "--", "true"][..], "--wake cannot go with --every: a repeating task runs in its own project's session, under its schedule's name"),
        (&["task", "start", "--every", "1d"][..], "task start --every needs a command after `--`: tmm task start --every 1d -- ./backup.sh"),
        (&["task", "start", "nightly", "--in", "10m", "--", "true"][..], "--in and --at give a REPEATING task's first time: tmm task start --every 1d --at 02:00 -- <cmd…>"),
    ] {
        let (code, _, err) = run(&addr, args);
        assert_eq!((code, err.trim_end().ends_with(want)), (Some(5), true), "{args:?}: {err}");
    }
    assert!(methods(&calls).is_empty(), "nothing sent: {:?}", methods(&calls));
}
