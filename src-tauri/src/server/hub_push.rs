//! The hub's push loop to one connection, moved out of hub_rpc.rs to make room (board #237, ruling 237-2).

/// Pump newly-appended hub messages to one connection (board #107). The wire
/// frame keeps the `team_message` method name the client has always listened
/// for — renaming the frame would break every deployed client for zero
/// behaviour change. Lagged receivers re-sync via hub_log on demand.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) async fn hub_push_loop(out_tx: tokio::sync::mpsc::UnboundedSender<super::Outbound>) {
    let mut rx = crate::projects::rooms::subscribe();
    let mut renamed = crate::projects::names::subscribe();
    let mut devices = super::devices::subscribe();
    loop {
        let msg = tokio::select! {
            m = rx.recv() => m,
            // Board #237: `devices_changed` (no payload) after any change to the devices or their
            // notices, so an open shell reads again; a lagged receiver is told once too.
            d = devices.recv() => {
                match d {
                    Ok(super::devices::Event::Changed) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                        let frame = serde_json::json!({ "id": null, "method": "devices_changed", "params": {} });
                        if out_tx.send(super::Outbound::Encrypted(serde_json::to_string(&frame).unwrap())).is_err() {
                            return;
                        }
                    }
                    Ok(_) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                }
                continue;
            }
            // Board #20: one `agent_renamed {session, agent, label, aliases}`
            // per rename, so an open client re-labels without a poll.
            r = renamed.recv() => {
                match r {
                    Ok(json) => {
                        let frame = serde_json::json!({ "id": null, "method": "agent_renamed", "params": serde_json::from_str::<serde_json::Value>(&json).unwrap_or(serde_json::Value::Null) });
                        if out_tx.send(super::Outbound::Encrypted(serde_json::to_string(&frame).unwrap())).is_err() {
                            return;
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                }
                continue;
            }
        };
        match msg {
            Ok(msg_json) => {
                let frame = serde_json::json!({
                    "id": null,
                    "method": "team_message",
                    "params": { "message": serde_json::from_str::<serde_json::Value>(&msg_json).unwrap_or(serde_json::Value::Null) },
                });
                if out_tx.send(super::Outbound::Encrypted(serde_json::to_string(&frame).unwrap())).is_err() {
                    return; // send task gone
                }
            }
            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
            Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
        }
    }
}
