//! `hub_post`: the one door a message takes into a room (person, agent, a status line), moved out of hub_rpc.rs's
//! dispatch arm (board #257: that file is over 2000 lines and does not grow); since then it also takes the client's
//! message id (board #257) and delivers a stored row through `deliver_stored`.
use super::*;
use crate::projects::rooms;

pub(super) fn hub_post(session: &str, p: &serde_json::Value, room: &str) -> Result<serde_json::Value, RpcError> {
    let raw_body = param(p, "body")?;
    // Board #257: a post the CLIENT names, validated at the door; its digest is the request AS IT ARRIVED, taken
    // before the quote (whose time is formatted against now) and the status prefix are built.
    let requested = match p.get("id") {
        None | Some(serde_json::Value::Null) => None,
        Some(v) => {
            let id = v.as_str().filter(|s| valid_post_id(s)).ok_or_else(|| RpcError::InvalidParams("id: 8 to 64 characters of A-Z a-z 0-9 _ -, not digits alone".into()))?;
            Some((id.to_string(), request_digest(room, p)))
        }
    };
    // The same request again is recognised FIRST (validator-2 L3), before anything that reads today's state: the
    // quoted message, the roster `expect_to` is compared with.
    if let Some((id, digest)) = &requested {
        if let Some(prior) = rooms::post_prior(room, id, digest).map_err(RpcError::Internal)? {
            return repeat(prior);
        }
    }
    let from = p.get("from").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).unwrap_or("human");
    let is_status = p.get("status").and_then(|v| v.as_bool()).unwrap_or(false);
    // A reply (board #290): `re` names a message of THIS room by id or
    // seq, and the quote token is built here, from the stored row —
    // one formatter for the composer and `tmm send --re`, the sender
    // and time from the record, never the client.
    let quote = match p.get("re").and_then(|v| v.as_str().map(str::to_string).or_else(|| v.as_i64().map(|n| n.to_string()))) {
        Some(re) if !re.trim().is_empty() => {
            let m = rooms::message_by_ref(&room, re.trim())
                .ok_or_else(|| RpcError::InvalidParams(format!("no message '{re}' in this room")))?;
            let when = quote_when(m["ts"].as_i64().unwrap_or(0), chrono::Local::now());
            crate::address::quote_token(m["from"].as_str().unwrap_or("?"), &when, m["body"].as_str().unwrap_or(""))
        }
        _ => String::new(),
    };
    let raw_body = if quote.is_empty() { raw_body.to_string() } else { quote_into(&quote, raw_body) };
    let raw_body = raw_body.as_str();
    let body = if is_status {
        format!("[tmm status working] {raw_body}")
    } else {
        raw_body.to_string()
    };
    // record_only = true means the message is stored but NEVER typed
    // into any agent's pane. Required for hook-sourced auto-replies:
    // if an automatic post addresses a peer, delivery would type into
    // that peer's pane, triggering their own stop hook, which then
    // auto-posts back — a ping-pong loop. The caller is responsible
    // for setting this when the origin is a hook.
    let record_only =
        is_status || p.get("record_only").and_then(|v| v.as_bool()).unwrap_or(false);
    // Board #112 (leader note 15, F4): a project page's action is CONFIRMED with the set of
    // agents it reaches. `expect_to` carries that set; the post goes only if the server's
    // own resolution of the body, now, is the same set, and otherwise nothing is stored or
    // typed and the answer names the set it would reach, for the person to confirm again.
    //
    // Round 2 (validator's HOLD at 7124e1f0, leader note 22): the comparison alone was not
    // atomic, because the delivery resolved `@all` AGAIN later and an agent that appeared
    // between the two received the line. THE CONFIRMED LIST IS THE ROUTE: the post is
    // stored with those recipients and delivered to exactly those names through the one
    // delivery path, never by a second resolution of the text; one that went away is
    // reported not reached, with why. The comparison stays as the door's refusal.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let mut confirmed: Option<Vec<String>> = None;
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    if let Some(expect) = p.get("expect_to") {
        let mut want: Vec<String> = expect.as_array().ok_or_else(|| RpcError::InvalidParams("expect_to: a list of names".into()))?
            .iter().map(|v| v.as_str().map(str::to_string)).collect::<Option<_>>().ok_or_else(|| RpcError::InvalidParams("expect_to: a list of names".into()))?;
        want.sort();
        want.dedup();
        let now = reached(session, &body).map_err(RpcError::Internal)?;
        if now != want {
            return Ok(serde_json::json!({ "recipients_changed": now }));
        }
        confirmed = Some(want);
    }
    if let Some((id, digest)) = requested {
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        let route = confirmed.clone();
        #[cfg(any(target_os = "android", target_os = "ios"))]
        let route: Option<Vec<String>> = None;
        let recipients = route.clone().unwrap_or_else(|| addressed(session, &body));
        return match rooms::post_requested(room, &id, from, &body, &recipients, &digest).map_err(RpcError::Internal)? {
            Err(why) => Err(RpcError::InvalidParams(why)),
            // A post that raced this one under the same id recorded it first.
            Ok((msg, false)) => repeat(Ok(msg)),
            Ok((msg, true)) if record_only => Ok(msg),
            Ok((msg, true)) => {
                let detached = p.get("detached").and_then(|v| v.as_bool()).unwrap_or(false);
                Ok(deliver_stored(session, room, from, &body, detached, route, msg).0)
            }
        };
    }
    let msg = if record_only {
        let recipients = addressed(session, &body);
        rooms::post_routed(&room, from, &body, &recipients).map_err(RpcError::Internal)?
    } else {
        // DELIVERY: an idle agent sits at its prompt and reads
        // nothing — @mentions are typed into the mentioned agents'
        // panes so the chat actually reaches them. (An agent that
        // is mid-task sees the line queued in its input box.)
        // Hook-sourced posts skip delivery entirely to prevent
        // reply loops (see record_only comment above).
        //
        // `detached` (board #285): the CLI found the call is not the
        // sender agent's own turn (a watcher it left behind, cron),
        // so its copy is typed like a wake's. A courtesy flag, as
        // `from` is: the skip only stops a turn looping into itself.
        let detached = p.get("detached").and_then(|v| v.as_bool()).unwrap_or(false);
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if let Some(to) = confirmed {
            return post_and_deliver_routed(session, &room, from, &body, detached, Some(to)).map(|(msg, _)| msg).map_err(RpcError::Internal);
        }
        post_and_deliver(session, &room, from, &body, detached).map_err(RpcError::Internal)?
    };
    Ok(msg)
}

/// Board #257: a client-made message id: 8 to 64 characters of `[A-Za-z0-9_-]`, and not digits alone after an optional
/// leading minus, whatever their count: `re` reads such a string as a sequence number, so that message could not be
/// quoted by its id. Decided by the characters, never by whether an integer type can hold them (validator-2 note 29).
fn valid_post_id(id: &str) -> bool {
    let digits = id.strip_prefix('-').unwrap_or(id);
    (8..=64).contains(&id.len())
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        && !(!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

/// The answer to the same request again (ruling 257-3 (1)): the first row with `duplicate`, and NOTHING is typed; an
/// interrupted delivery is the queue's to complete. The first answer's `offline` list is not stored, so a repeat has
/// none. A refusal is by name.
fn repeat(prior: Result<serde_json::Value, String>) -> Result<serde_json::Value, RpcError> {
    let mut msg = prior.map_err(RpcError::InvalidParams)?;
    if let Some(obj) = msg.as_object_mut() {
        obj.insert("duplicate".into(), true.into());
    }
    Ok(msg)
}

/// Board #257 (ruling 257-2 (2)): the digest of the request as the client sent it, in a fixed order: the room, then
/// each parameter that decides what is stored or typed, as it arrived (absent is null).
fn request_digest(room: &str, p: &serde_json::Value) -> String {
    use sha2::{Digest, Sha256};
    let fields: Vec<serde_json::Value> = ["body", "re", "from", "status", "record_only", "expect_to", "detached"]
        .iter()
        .map(|k| p.get(*k).cloned().unwrap_or(serde_json::Value::Null))
        .collect();
    let canon = serde_json::json!([room, fields]).to_string();
    hex::encode(Sha256::digest(canon.as_bytes()))
}

/// Deliver a STORED row through the one delivery path (`deliver_mentions`, or the routed path when a person
/// confirmed the set, board #112): the row, with `offline` (#347) when a mention reached no pane, and the names a
/// live managed pane was found for. Moved out of `post_and_deliver_routed` (board #257) so a post the client named
/// is delivered by the same code after its own record.
pub(super) fn deliver_stored(session: &str, room: &str, from: &str, body: &str, detached: bool, to: Option<Vec<String>>, mut msg: serde_json::Value) -> (serde_json::Value, Vec<String>) {
    let seq = msg.get("seq").and_then(|v| v.as_i64());
    let id = msg.get("id").and_then(|v| v.as_str()).unwrap_or_default().to_string();
    let (found, offline) = match to {
        None => deliver_mentions(session, from, body, room, seq, &id, detached),
        Some(to) => {
            let names = crate::projects::names::names(session);
            deliver_routed_with(Routed { session, from, body, room, before_seq: seq, msg_id: &id, to_sender: detached, names, to, home: None }, crate::tmux::list_panes)
        }
    };
    if !offline.is_empty() {
        // The answer carries it so the CALLER can say it where its user is
        // looking — `tmm send` on stderr (#347).
        let rows: Vec<serde_json::Value> = offline.iter().map(|(name, why)| serde_json::json!({ "name": name, "why": why })).collect();
        if let Some(obj) = msg.as_object_mut() {
            obj.insert("offline".into(), serde_json::Value::Array(rows));
        }
    }
    (msg, found)
}
