//! The wake RPCs (board #275; docs/design-docs/features/tmm-cli.md), moved
//! here as they were (board #297): the names are written once, in `dispatch`.

use super::{param, RpcError};
use serde_json::Value;

/// The wake methods, named once (board #297): `None` for any other name, so
/// the hub's dispatch refuses it as unknown.
pub(super) fn dispatch(method: &str, session: &str, p: &Value) -> Option<Result<Value, RpcError>> {
    Some(match method {
        // Scheduled wakes (board #275): `tmm send "@name text" --in/--at`
        // declares one; the server's sleeper fires it (`fire_wake`).
        "hub_wake_add" => add(session, p),
        "hub_wake_list" => list(session, p),
        "hub_wake_cancel" => cancel(session, p),
        // A repeating wake (board #297): its own method, so an older server refuses it by name.
        "hub_wake_every" => every(session, p),
        _ => return None,
    })
}

fn add(session: &str, p: &Value) -> Result<Value, RpcError> {
    let from = p.get("from").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).unwrap_or("human");
    let body = param(p, "body")?;
    let due = p.get("due").and_then(|v| v.as_i64()).ok_or_else(|| RpcError::InvalidParams("missing required param: due".into()))?;
    let w = crate::projects::wakes::schedule(session, from, body, due).map_err(RpcError::InvalidParams)?;
    Ok(serde_json::to_value(&w).unwrap_or_default())
}

fn list(session: &str, p: &Value) -> Result<Value, RpcError> {
    let all = p.get("all").and_then(|v| v.as_bool()).unwrap_or(false);
    crate::projects::wakes::list_answer(if all { None } else { Some(session) }).map_err(RpcError::Internal)
}

fn cancel(session: &str, p: &Value) -> Result<Value, RpcError> {
    let id = p.get("id").and_then(|v| v.as_i64()).ok_or_else(|| RpcError::InvalidParams("missing required param: id".into()))?;
    let by = p.get("by").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).unwrap_or("human");
    // The person's cancel of an agent's repeating wake types its setter one notice, on the notice road (board #297).
    if let Some(w) = crate::projects::wakes::cancel(session, id, by).map_err(RpcError::InvalidParams)? {
        let line = crate::projects::delivery::wake_cancelled_notice(&crate::projects::wakes::named(&w), &super::stamp_now());
        let _ = super::posted::owe_notice(session, &w.sender, &line);
    }
    Ok(serde_json::json!({ "id": id, "cancelled": true }))
}

/// `hub_wake_every` {from?, body, every (seconds), due?}: a repeating wake, first at `due` or one interval from now.
fn every(session: &str, p: &Value) -> Result<Value, RpcError> {
    let from = p.get("from").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).unwrap_or("human");
    let body = param(p, "body")?;
    let every = p.get("every").and_then(|v| v.as_i64()).ok_or_else(|| RpcError::InvalidParams("missing required param: every (seconds)".into()))?;
    let due = match p.get("due") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_i64().ok_or_else(|| RpcError::InvalidParams("due: unix seconds".into()))?),
    };
    // The setter is stored by its PHYSICAL name, resolved once here (a label names the same agent), so its cancel
    // and its removal find the row whatever it is called later (board #297, note 10 (4)).
    let from = crate::projects::names::resolve(session, from);
    let w = crate::projects::wakes::schedule_every(session, &from, body, every, due).map_err(RpcError::InvalidParams)?;
    Ok(serde_json::to_value(&w).unwrap_or_default())
}

/// Board #297: the repeating wake through its doors, on a private tmux.
#[cfg(test)]
#[path = "every_tests.rs"]
mod every_tests;
