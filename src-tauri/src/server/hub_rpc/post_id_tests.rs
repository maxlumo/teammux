//! Board #270: a post cannot take the id a final reply will need. A final reply's row id is `reply-<the end's row>`
//! (`delivery::reply_id`), `hub_msgs.id` is unique across rooms, and #257's rule for a client-made id accepted that
//! form, so a post naming the next end's reply id took it first and the reply could never be recorded.
//!
//! The row runs a REAL gateway process of this tree (a cfg(test) build writes no activity rows, so its ends carry no
//! row and their replies a random id: the collision cannot happen there). A private tmux server the row creates, a
//! scratch HOME and XDG roots, a managed `dev` window running a shell, its hooks sent by the gateway's own helper from
//! inside the pane. Ignored in the ordinary suite. Build this tree's binaries first, then run it:
//! `cd src-tauri && cargo build --offline --no-default-features --bin server --bin tmm`, then
//! `pnpm run test:rust -- --lib -- --ignored a_post_naming_the_next_ends_reply_id`, both inside `scripts/isolated.mjs`.
use super::RpcError;
use crate::tmux::test_support::{GlobalSocket, PrivateTmux};

/// Acceptance 3: no final reply's id is a client's, for sampled rows up to the largest i64; ordinary ids still are.
#[test]
fn a_final_replys_id_is_never_a_clients_and_ordinary_ids_still_are() {
    for n in [10, 13, 99, 1_000, 99_999_999, i64::MAX] {
        let id = crate::projects::delivery::reply_id(n);
        assert!(!super::valid_post_id(&id), "{id} is the server's");
        let refused = super::client_post_id(&serde_json::json!(id)).unwrap_err();
        assert!(matches!(&refused, RpcError::InvalidParams(m) if m == "id: that form is one the server makes"), "{id}: {refused:?}");
    }
    // The form is read by its maker, as a round trip: nothing looser is refused.
    for n in [0, -5, i64::MIN, i64::MAX] {
        assert!(crate::projects::delivery::is_reply_id(&crate::projects::delivery::reply_id(n)), "{n}");
    }
    for other in ["reply-", "reply-007", "reply-+13", "reply-13x", "reply- 13", "Reply-13", "reply-99999999999999999999"] {
        assert!(!crate::projects::delivery::is_reply_id(other), "{other} is no reply_id");
    }
    // A uuid, the app's form (22 characters of base64url from 16 random bytes, send-outcome.ts newPostId), #257's.
    for id in ["2f7c1d0e-9b3a-4c5d-8e6f-0a1b2c3d4e5f", "Q2xpZW50LW1hZGUtaWQtMQ", "cid-257-aaaa", "1234567a", "replyX-13", "areply-13", "reply-007x", "reply-0013"] {
        assert!(super::valid_post_id(id), "{id} is a client's");
        assert_eq!(super::client_post_id(&serde_json::json!(id)).ok(), Some(id), "{id}");
    }
    // #257's other refusals keep their sentence.
    let short = super::client_post_id(&serde_json::json!("short")).unwrap_err();
    assert!(matches!(&short, RpcError::InvalidParams(m) if m.starts_with("id: 8 to 64")), "{short:?}");
}

fn bin(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/debug").join(name)
}

#[test]
#[ignore = "runs this tree's gateway binary (a cfg(test) build writes no activity rows, so its ends have no reply id to take): build target/debug/server and tmm first (see the module doc)"]
fn a_post_naming_the_next_ends_reply_id_is_refused_and_the_final_reply_is_recorded() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r270");
    let socket = server.socket().to_string();
    let root = crate::config::test_scratch("tmm-r270");
    let (home, cfg, ws) = (root.join("home"), root.join("xdg-config"), root.join("ws"));
    for d in [&home, &cfg.join("teammux"), &ws.join(".tmm/agents/dev")] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::write(ws.join(".tmm/agents/dev/launch.json"), "{}").unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    std::fs::write(cfg.join("teammux/config.toml"), format!("host = \"127.0.0.1\"\nport = {port}\ntoken = \"rig-token-270\"\ntmux_socket = \"{socket}\"\n")).unwrap();
    let session = "r270";
    server.run(&["new-session", "-d", "-x", "200", "-y", "50", "-s", session, "-n", "dev", "-c", &ws.to_string_lossy(), "bash --norc --noprofile"]).unwrap();
    let envs = |c: &mut std::process::Command| {
        c.env_clear().env("PATH", "/usr/bin:/bin").env("HOME", &home).env("XDG_CONFIG_HOME", &cfg).env("XDG_DATA_HOME", root.join("xdg-data")).env("XDG_STATE_HOME", root.join("xdg-state"));
    };
    // The gateway, killed when the row ends, a failed wait included.
    struct Gateway(std::process::Child);
    impl Drop for Gateway {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let _gw = Gateway({
        let mut c = std::process::Command::new(bin("server"));
        envs(&mut c);
        c.stdout(std::fs::File::create(root.join("gw.log")).unwrap()).stderr(std::fs::File::create(root.join("gw.err")).unwrap());
        c.spawn().expect("this tree's gateway binary (see the module doc)")
    });
    let gw_err = || std::fs::read_to_string(root.join("gw.err")).unwrap_or_default();
    // One RPC connection for the whole row, as the app holds one.
    crate::test_wait::until_saying("the gateway listens", std::time::Duration::from_secs(30), || std::net::TcpStream::connect(("127.0.0.1", port)).is_ok(), gw_err);
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let mut conn = rt.block_on(async {
        use futures_util::{SinkExt, StreamExt};
        let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}/")).await.expect("the gateway answers");
        let _ = ws.next().await;
        ws.send(tokio_tungstenite::tungstenite::Message::Text(serde_json::json!({"method": "auth", "params": {"token": "rig-token-270"}}).to_string().into())).await.unwrap();
        let _ = ws.next().await;
        ws
    });
    let mut next_id = 10;
    let mut call = |method: &str, params: serde_json::Value| -> serde_json::Value {
        next_id += 1;
        let id = next_id;
        rt.block_on(async {
            use futures_util::{SinkExt, StreamExt};
            conn.send(tokio_tungstenite::tungstenite::Message::Text(serde_json::json!({"id": id, "method": method, "params": params}).to_string().into())).await.unwrap();
            loop {
                let msg = conn.next().await.expect("an answer").expect("a frame");
                let v: serde_json::Value = serde_json::from_str(msg.to_text().unwrap_or("{}")).unwrap_or_default();
                if v["id"] == id {
                    return v;
                }
            }
        })
    };
    let adopted = call("project_adopt", serde_json::json!({"session": session, "name": session}));
    assert!(adopted.get("error").is_none(), "adopted: {adopted} {}", gw_err());

    let db = rusqlite::Connection::open_with_flags(cfg.join("teammux/state.db"), rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let helper = cfg.join("teammux/agent-notifications/tmux-mobile-agent-notify");
    // A hook of dev's CLI: the gateway's own helper, run INSIDE the pane (TMUX and TMUX_PANE are the pane's).
    let hook = |payload: serde_json::Value| {
        let line = format!("printf '%s\\n' '{}' | {} claude", payload.to_string().replace('\'', ""), helper.display());
        server.run(&["send-keys", "-t", &format!("={session}:dev"), "-l", &line]).unwrap();
        server.run(&["send-keys", "-t", &format!("={session}:dev"), "Enter"]).unwrap();
    };
    let rows = |kind: &str| -> Vec<(i64, String, String)> {
        let mut st = db.prepare("SELECT id, text, via FROM activity WHERE session = ?1 AND kind = ?2 ORDER BY id").unwrap();
        st.query_map(rusqlite::params![session, kind], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().filter_map(Result::ok).collect()
    };
    crate::test_wait::until_saying("the helper is installed", std::time::Duration::from_secs(30), || helper.exists(), gw_err);
    // Twelve prompts first, so the next activity rows have ids of two digits and more: `reply-<n>` passes #257's
    // length rule from n = 10 (8 characters).
    for i in 0..12 {
        hook(serde_json::json!({"hook_event_name": "UserPromptSubmit", "prompt": format!("lead: @dev step {i}"), "session_id": "c1"}));
    }
    crate::test_wait::until_saying("the twelve prompts are facts", std::time::Duration::from_secs(30), || rows("prompt").len() >= 12, gw_err);

    // The claims: the reply ids of the next twenty activity rows, whichever of them the end is written as.
    let seq: i64 = db.query_row("SELECT seq FROM sqlite_sequence WHERE name = 'activity'", [], |r| r.get(0)).unwrap();
    let claims: Vec<(String, serde_json::Value)> = (seq + 1..=seq + 20)
        .map(|row| {
            let id = crate::projects::delivery::reply_id(row);
            let r = call("hub_post", serde_json::json!({"session": session, "from": "human", "body": format!("claim {id}"), "id": id, "record_only": true}));
            (id, r)
        })
        .collect();
    let taken: Vec<&String> = claims.iter().filter(|(_, r)| r.get("error").is_none()).map(|(id, _)| id).collect();
    // An ordinary post in their place, under an id of the app's kind: it is stored, and takes no reply's row.
    let ordinary = call("hub_post", serde_json::json!({"session": session, "from": "human", "body": "an ordinary post", "id": uuid::Uuid::new_v4().to_string(), "record_only": true}));
    assert!(ordinary.get("error").is_none(), "an ordinary id is a client's: {ordinary}");

    hook(serde_json::json!({"hook_event_name": "Stop", "last_assistant_message": "REPLY-270 done", "session_id": "c1"}));
    crate::test_wait::until_saying("the end is a fact", std::time::Duration::from_secs(20), || rows("notif").iter().any(|(_, t, _)| t == "completed"), gw_err);
    let replies = || -> Vec<(String, String)> {
        let mut st = db.prepare("SELECT id, body FROM hub_msgs WHERE sender = 'dev' ORDER BY seq").unwrap();
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().filter_map(Result::ok).collect()
    };
    let end = || rows("notif").into_iter().find(|(_, t, _)| t == "completed");
    let inbox = || std::fs::read_dir(cfg.join("teammux/agent-notifications/inbox")).map(|d| d.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_string()).filter(|f| f.ends_with(".json")).collect::<Vec<_>>()).unwrap_or_default();
    let state = || {
        let refusals: std::collections::BTreeSet<String> = claims.iter().filter_map(|(_, r)| r["error"]["message"].as_str().map(str::to_string)).collect();
        format!(
            "[r270] claims taken {} of {} ({taken:?}); refusals {refusals:?}; the end {:?}; reply rows {:?}; prompts {:?}; envelopes in the inbox {:?}; gateway log: {}",
            taken.len(),
            claims.len(),
            end(),
            replies(),
            rows("prompt").iter().map(|(_, t, _)| t.clone()).collect::<Vec<_>>(),
            inbox(),
            gw_err().lines().filter(|l| l.contains("kept for a retry") || l.contains("reply")).collect::<Vec<_>>().join(" | ")
        )
    };
    // The agent's next turn: its prompt is a fact only if the inbox did not stall behind the end.
    hook(serde_json::json!({"hook_event_name": "UserPromptSubmit", "prompt": "lead: @dev next", "session_id": "c1"}));
    crate::test_wait::until_saying("the agent's next prompt is a fact", std::time::Duration::from_secs(10), || rows("prompt").iter().any(|(_, t, _)| t.contains("next")), state);
    crate::test_wait::until_saying("the final reply is recorded", std::time::Duration::from_secs(10), || !replies().is_empty(), state);
    eprintln!("{}", state());
    for (id, r) in &claims {
        assert_eq!(r["error"]["message"].as_str(), Some("id: that form is one the server makes"), "{id}: refused by a fixed sentence that does not echo the id: {r}");
    }
    let replies = replies();
    assert_eq!(replies.len(), 1, "the final reply is recorded once: {replies:?}");
    assert!(replies[0].1.contains("REPLY-270"), "{replies:?}");
    let (row, _, via) = end().expect("the end");
    assert_eq!((replies[0].0.as_str(), via.as_str()), (crate::projects::delivery::reply_id(row).as_str(), crate::projects::store::REPLIED), "the reply holds its end's id and discharged it");
    let _ = std::fs::remove_dir_all(&root);
}
