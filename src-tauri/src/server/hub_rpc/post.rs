//! `hub_post`: the one door a message takes into a room (person, agent, a status line), moved out of hub_rpc.rs's
//! dispatch arm (board #257: that file is over 2000 lines and does not grow); since then it also takes the client's
//! message id (board #257), and records the message with its held deliveries in one transaction (board #261,
//! `posted`).
use super::*;
use crate::projects::rooms;

pub(super) fn hub_post(session: &str, p: &serde_json::Value, room: &str) -> Result<serde_json::Value, RpcError> {
    let raw_body = param(p, "body")?;
    // Board #257: a post the CLIENT names, validated at the door; its digest is the request AS IT ARRIVED, taken
    // before the quote (whose time is formatted against now) and the status prefix are built.
    let requested = match p.get("id") {
        None | Some(serde_json::Value::Null) => None,
        Some(v) => {
            let id = client_post_id(v)?;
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
    // `detached` (board #285): the CLI found the call is not the sender
    // agent's own turn (a watcher it left behind, cron), so its copy is
    // typed like a wake's. A courtesy flag, as `from` is: the skip only
    // stops a turn looping into itself.
    let detached = p.get("detached").and_then(|v| v.as_bool()).unwrap_or(false);
    // A record-only post with no id of the client's is the message alone, as before.
    if record_only && requested.is_none() {
        let recipients = addressed(session, &body);
        return rooms::post_routed(room, from, &body, &recipients).map_err(RpcError::Internal);
    }
    // DELIVERY: an idle agent sits at its prompt and reads nothing — @mentions
    // are typed into the mentioned agents' panes so the chat actually reaches
    // them (an agent that is mid-task gets the line held for its turn's end).
    // Board #261: the message and one held row per recipient are ONE
    // transaction, delivered after it (`posted`). Hook-sourced posts skip
    // delivery entirely to prevent reply loops (see record_only above).
    let post = posted::Post { session, room, from, body: &body, detached, route: confirmed, request: requested, record_only };
    match posted::post(post).map_err(RpcError::Internal)? {
        Err(why) => Err(RpcError::InvalidParams(why)),
        // A post that raced this one under the same id recorded it first.
        Ok((msg, false)) => repeat(Ok(msg)),
        Ok((msg, true)) => Ok(msg),
    }
}

/// The client's message id as the door takes it, or its refusal by name. An id the server derives for a row of its
/// own is refused by a fixed sentence that does not echo it (board #270): hub-composer.md § the id rule.
fn client_post_id(v: &serde_json::Value) -> Result<&str, RpcError> {
    if v.as_str().is_some_and(crate::projects::delivery::is_reply_id) {
        return Err(RpcError::InvalidParams("id: that form is one the server makes".into()));
    }
    v.as_str().filter(|s| valid_post_id(s)).ok_or_else(|| RpcError::InvalidParams("id: 8 to 64 characters of A-Z a-z 0-9 _ -, not digits alone".into()))
}

/// Board #257: a client-made message id: 8 to 64 characters of `[A-Za-z0-9_-]`, and not digits alone after an optional
/// leading minus, whatever their count: `re` reads such a string as a sequence number, so that message could not be
/// quoted by its id. Decided by the characters, never by whether an integer type can hold them (validator-2 note 29).
/// Nor one the server derives for a row of its own (board #270, `delivery::is_reply_id`).
fn valid_post_id(id: &str) -> bool {
    let digits = id.strip_prefix('-').unwrap_or(id);
    !crate::projects::delivery::is_reply_id(id)
        && (8..=64).contains(&id.len())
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

#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
#[path = "post_id_tests.rs"]
mod id_tests;
