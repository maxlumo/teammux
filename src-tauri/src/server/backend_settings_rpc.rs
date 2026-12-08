//! Board #207: the backend settings RPCs. `backend_settings_list` says names, set / not set, the destination
//! and the revision; `backend_settings_save` writes one revision, all or nothing, and answers the list. No
//! answer and no error carries a value. The save is refused on a connection that is neither encrypted nor
//! the local socket (`connection.rs`, the one place that knows).

use super::rpc::RpcError;
use crate::projects::store::SettingChange;
use serde_json::Value;

/// The methods this file answers.
pub(super) const METHODS: &[&str] = &["backend_settings_list", "backend_settings_save"];

/// The one method that carries a value.
pub(super) const WRITE: &str = "backend_settings_save";

/// What a refused remote write says (design §7: never over a connection without E2E).
pub(super) const NOT_CONFIDENTIAL: &str = "a key is written only over an encrypted connection or this server's local socket; this connection is neither, so nothing was saved";

fn keys_only(p: &Value, allowed: &[&str], method: &str) -> Result<(), RpcError> {
    match p.as_object() {
        Some(o) if o.keys().all(|k| allowed.contains(&k.as_str())) => Ok(()),
        _ => Err(RpcError::InvalidParams(format!("{method} takes only {}", allowed.join(", ")))),
    }
}

fn changes(p: &Value) -> Result<Vec<SettingChange>, RpcError> {
    let bad = || RpcError::InvalidParams("changes: a list of {name, value} or {name, remove: true}".into());
    let list = p.get("changes").and_then(Value::as_array).ok_or_else(bad)?;
    list.iter()
        .map(|c| {
            let o = c.as_object().ok_or_else(bad)?;
            let name = o.get("name").and_then(Value::as_str).filter(|n| !n.is_empty()).ok_or_else(bad)?.to_string();
            match (o.get("value"), o.get("remove"), o.len()) {
                (Some(Value::String(v)), None, 2) => Ok(SettingChange::Set { name, value: v.clone() }),
                (None, Some(Value::Bool(true)), 2) => Ok(SettingChange::Remove { name }),
                _ => Err(bad()),
            }
        })
        .collect()
}

pub(super) fn dispatch(method: &str, p: &Value) -> Result<Value, RpcError> {
    let backend = || p.get("backend").and_then(Value::as_str).filter(|b| !b.is_empty()).ok_or_else(|| RpcError::InvalidParams("missing required param: backend".into()));
    match method {
        "backend_settings_list" => {
            keys_only(p, &["backend"], method)?;
            crate::projects::backend_settings::list(backend()?).map_err(RpcError::InvalidParams)
        }
        "backend_settings_save" => {
            keys_only(p, &["backend", "expect_revision", "destination", "changes"], method)?;
            let expect = p.get("expect_revision").and_then(Value::as_i64).ok_or_else(|| RpcError::InvalidParams("missing required param: expect_revision (the revision the dialog was opened on)".into()))?;
            let destination = p.get("destination").and_then(Value::as_str).ok_or_else(|| RpcError::InvalidParams("missing required param: destination (where the key was typed for)".into()))?;
            crate::projects::backend_settings::save(backend()?, expect, destination, changes(p)?).map_err(RpcError::InvalidParams)
        }
        _ => Err(RpcError::MethodNotFound(method.to_string())),
    }
}

#[cfg(test)]
#[path = "backend_settings_rpc_tests.rs"]
mod tests;
