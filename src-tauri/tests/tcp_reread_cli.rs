//! Board #243, ruling 243-4 (A): a tmm whose TCP login was refused READS config.toml's token once, and nothing
//! else: it never creates a token, an id or a file. A stand-in gateway on 127.0.0.1 counts logins and calls and,
//! at the first login, changes the config file the way each case needs (the moment a rotation would land).
#![cfg(unix)]

use futures_util::{SinkExt, StreamExt};
use std::sync::{Arc, Mutex};
use tokio_tungstenite::tungstenite::Message;

#[derive(Default, Debug)]
struct Seen { logins: Vec<String>, calls: usize }

async fn stand_in(listener: tokio::net::TcpListener, accept: &'static str, file: std::path::PathBuf, change: Option<String>, fifo: bool, seen: Arc<Mutex<Seen>>) {
    let mut first = true;
    while let Ok((tcp, _)) = listener.accept().await {
        let Ok(mut ws) = tokio_tungstenite::accept_async(tcp).await else { continue };
        let _ = ws.send(Message::Text(r#"{"server_nonce":"00"}"#.into())).await;
        let Some(Ok(m)) = ws.next().await else { continue };
        let v: serde_json::Value = serde_json::from_str(m.to_text().unwrap_or("")).unwrap_or_default();
        let token = v["params"]["token"].as_str().unwrap_or("").to_string();
        seen.lock().unwrap().logins.push(token.clone());
        if first {
            first = false;
            if let Some(text) = &change { std::fs::write(&file, text).unwrap(); }
            // Ruling 243-6 (3): machine_id becomes a FIFO, which blocks whoever opens it: a reread that opened
            // anything but config.toml would hang here (the case's 20 s bound fails it).
            if fifo {
                let id = file.with_file_name("machine_id");
                std::fs::remove_file(&id).unwrap();
                assert!(std::process::Command::new("mkfifo").arg(&id).status().unwrap().success());
            }
        }
        if token != accept {
            let _ = ws.send(Message::Text(r#"{"id":1,"error":{"code":-32001,"message":"invalid token"}}"#.into())).await;
            continue;
        }
        let _ = ws.send(Message::Text(r#"{"id":1,"result":{"authenticated":true,"caps":[]}}"#.into())).await;
        if let Some(Ok(_call)) = ws.next().await {
            seen.lock().unwrap().calls += 1;
            let _ = ws.send(Message::Text(r#"{"id":2,"result":{"projects":[]}}"#.into())).await;
        }
    }
}

fn case(name: &str, change: Option<&str>, accept: &'static str, tmm_token: Option<&str>) -> (std::process::Output, Seen, String, String) {
    case_with(name, change, accept, tmm_token, false)
}

fn case_with(name: &str, change: Option<&str>, accept: &'static str, tmm_token: Option<&str>, fifo: bool) -> (std::process::Output, Seen, String, String) {
    let top = tmux_mobile::config::test_scratch(&format!("tcp-reread-{name}"));
    let _ = std::fs::remove_dir_all(&top);
    let dir = top.join("cfg/teammux");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("config.toml");
    std::fs::write(&file, "port = 19960\ntoken = \"t-old\"\n").unwrap();
    std::fs::write(dir.join("machine_id"), "5f0c1a2b-3c4d-4e5f-8a9b-0c1d2e3f4a5b\n").unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let listener = rt.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(Seen::default()));
    rt.spawn(stand_in(listener, accept, file.clone(), change.map(str::to_string), fifo, seen.clone()));
    let mut c = std::process::Command::new(env!("CARGO_BIN_EXE_tmm"));
    c.args(["project", "list"]).env_clear().env("HOME", &top).env("XDG_CONFIG_HOME", top.join("cfg")).env("PATH", "/usr/bin:/bin")
        .env("TMUX_TMPDIR", &top).env("TMM_SERVER", format!("ws://127.0.0.1:{port}"));
    if let Some(t) = tmm_token { c.env("TMM_TOKEN", t); }
    let mut child = c.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap();
    // Ruling 243-8: the case is bounded by reading the CHILD's own state, and killed through its handle at the
    // deadline; no thread outlives the case and no signal goes to a pid number. The pipes are drained while it
    // runs, and each reader ends at the child's exit (EOF).
    let drain = |mut p: Box<dyn std::io::Read + Send>| std::thread::spawn(move || { let mut b = Vec::new(); let _ = p.read_to_end(&mut b); b });
    let (stdout, stderr) = (drain(Box::new(child.stdout.take().unwrap())), drain(Box::new(child.stderr.take().unwrap())));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let status = loop {
        if let Some(s) = child.try_wait().unwrap() {
            break s;
        }
        if std::time::Instant::now() >= deadline {
            child.kill().unwrap();
            break child.wait().unwrap();
        }
        // wait: the child's own exit status, read by try_wait above, until the deadline
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    let out = std::process::Output { status, stdout: stdout.join().unwrap(), stderr: stderr.join().unwrap() };
    let after = std::fs::read_to_string(&file).unwrap();
    let files: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    drop(rt);
    let s = std::mem::take(&mut *seen.lock().unwrap());
    let _ = std::fs::remove_dir_all(&top);
    (out, s, after, { let mut f = files; f.sort(); f.join(",") })
}

#[test]
fn the_reread_is_a_read() {
    // Replaced on disk: two logins, the second with the file's new token, exactly one call.
    let (out, s, _, _) = case("replaced", Some("port = 19960\ntoken = \"t-new\"\n"), "t-new", None);
    assert!(out.status.success(), "{out:?}");
    assert_eq!((s.logins.as_slice(), s.calls), (&["t-old".to_string(), "t-new".to_string()][..], 1));
    // The same, with every other file of the config directory a trap (machine_id a FIFO): it completes.
    let (out, s, _, _) = case_with("only-config", Some("port = 19960\ntoken = \"t-new\"\n"), "t-new", None, true);
    assert!(out.status.success(), "the reread opened no other file: {out:?}");
    assert_eq!((s.logins.len(), s.calls), (2, 1));
    // Unchanged: one login, no call, refused.
    let (out, s, after, _) = case("unchanged", None, "t-new", None);
    assert!(!out.status.success());
    assert_eq!((s.logins.len(), s.calls), (1, 0));
    assert_eq!(after, "port = 19960\ntoken = \"t-old\"\n");
    // The token removed from the file: ONE login, and the file byte-identical: no token made, nothing written.
    let (out, s, after, files) = case("removed", Some("port = 19960\n"), "t-new", None);
    assert!(!out.status.success());
    assert_eq!((s.logins.len(), s.calls), (1, 0));
    assert_eq!(after, "port = 19960\n", "the reread wrote nothing");
    assert_eq!(files, "config.toml,machine_id", "no file made");
    // TMM_TOKEN set: no reread, even with a new token on disk.
    let (out, s, _, _) = case("env", Some("port = 19960\ntoken = \"t-new\"\n"), "t-new", Some("t-old"));
    assert!(!out.status.success());
    assert_eq!((s.logins.len(), s.calls), (1, 0));
}
