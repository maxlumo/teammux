//! Board #297b (ruling 297-4 (6)): `hub_wake_task` is granted to the local socket ITSELF at the connection's dispatch.
//! A TCP peer and a forwarded one, logged in with the right token, are refused with TASK_LOCAL_ONLY before the hub
//! sees the call; the local peer reaches the hub (its own refusal there is a different sentence). Each over an
//! in-process socket pair, as the connection tests' own login does. A sealed TCP login takes the same `peer` test by
//! source (the guard reads the peer, never the cipher): named, not driven here.
use super::*;
use crate::agent_notifications::AgentNotificationHub;

fn ctx() -> ConnContext {
    ConnContext {
        token: Arc::new("tok-297".into()),
        doors: Arc::new(crate::server::keys::test_doors()),
        machine_id: Arc::new("m-297".into()),
        auth_tracker: Arc::new(Mutex::new(HashMap::new())),
        resize_tracker: Arc::new(std::sync::Mutex::new(Default::default())),
        grace_secs: 0,
        notifications: Arc::new(AgentNotificationHub::load()),
        endpoint: Arc::new(serde_json::json!({ "port": 19297, "config": "/cfg" })),
        trusted_proxies: Arc::new(Default::default()),
        listen: Arc::new(serde_json::json!({ "host": "127.0.0.1", "port": 19297, "tls": false })),
        noise: Arc::new(crate::server::noise::NoiseDoor::production(&[7; 32])),
    }
}

/// Log in as `peer` with the right token, then ask `hub_wake_task`: its error message.
async fn ask(peer: Peer) -> String {
    let (client, server) = tokio::net::UnixStream::pair().unwrap();
    tokio::spawn(dispatch(server, peer, ctx(), false));
    let (mut ws, _) = tokio_tungstenite::client_async("ws://local/", client).await.unwrap();
    let _nonce = ws.next().await;
    ws.send(Message::Text(r#"{"id":1,"method":"auth","params":{"token":"tok-297"}}"#.into())).await.unwrap();
    let login = ws.next().await.unwrap().unwrap().to_text().unwrap().to_string();
    assert!(login.contains("\"authenticated\":true"), "{login}");
    let call = r#"{"id":2,"method":"hub_wake_task","params":{"session":"no-such-297","argv":[],"cwd":"/","pairs":[],"every":600}}"#;
    ws.send(Message::Text(call.into())).await.unwrap();
    loop {
        let text = ws.next().await.unwrap().unwrap().to_text().unwrap_or("").to_string();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
        if v["id"] == 2 {
            let _ = ws.close(None).await;
            return v["error"]["message"].as_str().unwrap_or("").to_string();
        }
    }
}

#[tokio::test]
async fn a_repeating_command_is_set_only_on_the_local_socket() {
    crate::projects::tests::use_test_store();
    for peer in [Peer::Tcp("127.0.0.1:40297".parse().unwrap()), Peer::Forwarded { client: "10.0.0.9".parse().unwrap(), via: "127.0.0.1:40298".parse().unwrap() }] {
        assert_eq!(ask(peer).await, TASK_LOCAL_ONLY);
    }
    let local = ask(Peer::Local).await;
    assert!(!local.is_empty() && local != TASK_LOCAL_ONLY, "the local socket reaches the hub, which refuses the empty command itself: {local}");
}
