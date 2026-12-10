//! Reading a reply frame (moved out of tmm.rs to make room, board #250; no change).
use futures_util::StreamExt;
use serde_json::Value;
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message;

use super::{EXIT_NET, EXIT_NOT_FOUND, EXIT_USAGE, RPC_TIMEOUT};

/// A reply frame read as tmm reads it, on either road (board #250).
pub(super) fn reply_of(reply: Value) -> Result<Value, (i32, String)> {
    if let Some(err) = reply.get("error") {
        let code = err.get("code").and_then(|c| c.as_i64()).unwrap_or(0);
        let msg = err.get("message").and_then(|m| m.as_str()).unwrap_or("unknown error").to_string();
        // -32601 method-not-found → the hub isn't on this server (mobile, or
        // old build). -32602 covers "no window named X" style lookups.
        let exit = match code {
            -32601 => EXIT_NOT_FOUND,
            -32602 => EXIT_USAGE,
            _ => 1,
        };
        return Err((exit, msg));
    }
    Ok(reply.get("result").cloned().unwrap_or(Value::Null))
}

/// How long a method's reply may take. Ordinary calls answer within
/// `RPC_TIMEOUT`; backend readiness runs bounded probes on the gateway host
/// (board #492: a Refresh replies within 15 s, a Test within 30 s); this is
/// the transport's wait, above both, never an open-ended one.
pub(super) fn reply_timeout(method: &str) -> Duration {
    match method {
        "backends_check" => Duration::from_secs(40),
        _ => RPC_TIMEOUT,
    }
}

pub(super) async fn read_reply(
    ws: &mut (impl StreamExt<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin),
    want_id: u64,
    timeout: Duration,
) -> Result<Value, (i32, String)> {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        let msg = tokio::time::timeout_at(deadline, ws.next())
            .await
            .map_err(|_| (EXIT_NET, "rpc timeout".to_string()))?
            .ok_or((EXIT_NET, "connection closed".to_string()))?
            .map_err(|e| (EXIT_NET, format!("recv failed: {e}")))?;
        if let Message::Text(text) = msg {
            if let Ok(v) = serde_json::from_str::<Value>(&text) {
                // Skip pushes (no id) and other ids — we only await ours.
                if v.get("id").and_then(|i| i.as_u64()) == Some(want_id) {
                    return Ok(v);
                }
            }
        }
    }
}
