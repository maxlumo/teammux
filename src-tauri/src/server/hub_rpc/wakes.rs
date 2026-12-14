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
        // A repeating COMMAND (board #297b): granted only to the local socket, at the connection's dispatch.
        "hub_wake_task" => task(session, p),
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

/// `hub_wake_task` {from?, argv, cwd, pairs, every, due?} (board #297b). The connection grants it to the local socket
/// ITSELF (connection.rs); here its fields are typed and the task names are read, successfully, before the store.
fn task(session: &str, p: &Value) -> Result<Value, RpcError> {
    let bad = |m: &str| RpcError::InvalidParams(m.into());
    let from = p.get("from").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).unwrap_or("human");
    let argv: Vec<String> = p.get("argv").and_then(|v| v.as_array()).ok_or_else(|| bad("argv: a list of strings"))?
        .iter().map(|a| a.as_str().map(str::to_string)).collect::<Option<_>>().ok_or_else(|| bad("argv: a list of strings"))?;
    let cwd = param(p, "cwd")?;
    let mut pairs = Vec::new();
    for pair in p.get("pairs").and_then(|v| v.as_array()).ok_or_else(|| bad("pairs: a list of [name, value]"))? {
        match pair.as_array().map(|x| (x.first().and_then(|v| v.as_str()), x.get(1).and_then(|v| v.as_str()), x.len())) {
            Some((Some(k), Some(v), 2)) => pairs.push((k.to_string(), v.to_string())),
            _ => return Err(bad("pairs: a list of [name, value]")),
        }
    }
    let every = p.get("every").and_then(|v| v.as_i64()).ok_or_else(|| bad("missing required param: every (seconds)"))?;
    let due = match p.get("due") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_i64().ok_or_else(|| bad("due: unix seconds"))?),
    };
    // A failed listing is never "no tasks" at a door that acts on absence (ruling 297-6 (6)): tmux saying it has no
    // server refuses too, fail closed.
    let taken: Vec<String> = crate::tasks::try_list().map_err(|_| bad("the tasks could not be read; nothing was set"))?.into_iter().map(|t| t.name).collect();
    let from = crate::projects::names::resolve(session, from);
    let schedule = crate::projects::wakes::TaskSchedule { session, sender: &from, argv: &argv, cwd, pairs: &pairs, every, due };
    let w = crate::projects::wakes::schedule_task(&schedule, &taken).map_err(RpcError::InvalidParams)?;
    let mut v = serde_json::to_value(&w).unwrap_or_default();
    v["task"] = crate::tasks::scheduled_name(w.id).into();
    Ok(v)
}

/// ONE occurrence of a repeating COMMAND (board #297b, ruling 297-5), on the one wake path. The five words before
/// the claim, in order, the first that stops it being its word: whether its project is up could not be read; not up;
/// whether the previous run is still going could not be read; its previous start was not confirmed; the previous run
/// is still going. Then the claim (guarded as a message's), the start through the one start path with the scheduled
/// policy, and the result in its own guarded transaction. A run's first skip is said once, typed to an agent setter
/// on the notice road. No tmux error text is stored, listed, pushed or logged.
pub(super) fn fire_task(w: &crate::projects::store::Wake) {
    use crate::projects::wakes;
    let name = crate::tasks::scheduled_name(w.id);
    // "The previous run" is a task of its name in the project's EXACT session (ruling 297-6 (1)); one elsewhere goes on
    // to the claim and is refused at the start by its own word.
    let before = wakes::task_before_claim(crate::tmux::session_up(&w.session), || crate::tasks::try_list().map(|ts| ts.into_iter().find(|t| t.name == name && t.session == w.session)));
    let said = |w: &crate::projects::store::Wake, word: &str, written: Option<(Option<crate::projects::store::HubMsg>, bool)>| {
        let Some((line, notice)) = written else { return };
        if let Some(msg) = line {
            crate::projects::rooms::push_stored(std::slice::from_ref(&msg));
        }
        if notice {
            let _ = super::posted::owe_notice(&w.session, &w.sender, &crate::projects::delivery::wake_skipped_notice(&wakes::named(w), word, w.id, &super::stamp_now()));
        }
    };
    if let Some(word) = before {
        match wakes::task_skip(w.id, w.due_at, word) {
            Ok(written) => said(w, word, written),
            Err(e) => eprintln!("[wake] {} not fired, kept due: {e}", w.id),
        }
        return;
    }
    let (claimed, prior) = match wakes::task_claim(w.id, w.due_at) {
        Ok(Some(c)) => c,
        Ok(None) => return,
        Err(e) => return eprintln!("[wake] {} not claimed, kept due: {e}", w.id),
    };
    // A stored command that no longer parses is its own reason, never 'tmux refused the start' (ruling 297-6 (5)).
    let stored = || -> Option<(Vec<String>, Vec<(String, String)>, String)> {
        let argv: Vec<String> = serde_json::from_str(claimed.argv_json.as_deref()?).ok().filter(|a: &Vec<String>| !a.is_empty())?;
        Some((argv, serde_json::from_str(claimed.pairs_json.as_deref()?).ok()?, claimed.cwd.clone()?))
    };
    let started = match stored() {
        None => crate::tasks::Scheduled::NotStarted(wakes::STORED_UNREAD),
        Some((argv, pairs, cwd)) => crate::tasks::start_scheduled(&name, &argv, &claimed.session, &cwd, &pairs),
    };
    let word = match started {
        crate::tasks::Scheduled::Started(_) => wakes::STARTED.to_string(),
        crate::tasks::Scheduled::NotStarted(reason) => {
            if reason == crate::tasks::REFUSED {
                eprintln!("{}", refused_line(w.id));
            }
            wakes::not_started(reason)
        }
        crate::tasks::Scheduled::Unconfirmed => wakes::UNCONFIRMED.to_string(),
    };
    match wakes::task_result(&claimed, w.due_at, &word, prior.as_deref()) {
        Ok(written) => said(&claimed, &word, written),
        Err(e) => eprintln!("[wake] {}: its result could not be recorded: {e}", w.id),
    }
}

/// The gateway's log line for a refused start (ruling 297-6 (5)): a function of the wake's ID ALONE, so no stored pair
/// and no tmux text can reach it by type.
pub(super) fn refused_line(id: i64) -> String {
    format!("[wake] #{id}: {}", crate::tasks::REFUSED)
}

/// Board #297: the repeating wake through its doors, on a private tmux.
#[cfg(test)]
#[path = "every_tests.rs"]
mod every_tests;

/// Board #297b: the repeating command through its door and the one wake path, on a private tmux.
#[cfg(test)]
#[path = "every_task_tests.rs"]
mod every_task_tests;
