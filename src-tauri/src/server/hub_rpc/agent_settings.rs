//! One agent's own settings, each through one RPC (board #226): `hub_agent_input_mode` (board #271), moved out of
//! hub_rpc.rs as it was, to make room beside it for an agent's engine (`hub_agent_engine`).

use super::{agent_backend, live_agent, RpcError};
use crate::projects::rooms;
use super::super::rpc::param;

pub(super) fn input_mode(session: &str, p: &serde_json::Value, room: &str) -> Result<serde_json::Value, RpcError> {
    let agent: &str = &live_agent(session, p)?;
    let mode = param(p, "mode")?;
    if !matches!(mode, "queue" | "steer") {
        return Err(RpcError::InvalidParams(format!("mode must be queue or steer, not '{mode}'")));
    }
    if crate::projects::managed_home(session, agent).is_none() {
        return Err(RpcError::InvalidParams(format!("'{agent}' is not an agent this app started")));
    }
    let key = agent_backend(session, agent).and_then(|b| b.live_input_toggle()).ok_or_else(|| {
        RpcError::InvalidParams(format!("'{agent}' cannot switch queue/steer while it runs"))
    })?;
    // The delivery target, so the switch serializes with every line
    // typed into this pane: the window's delivery lock (the one the
    // mode is read under, validator 04:48), then its send lock (04:31).
    let Some(target) = crate::projects::delivery::agent_target(session, agent) else {
        return Err(RpcError::InvalidParams(format!("no live window named '{agent}' in session '{session}'")));
    };
    let want = if mode == "steer" { "steer" } else { "queue" };
    let changed = crate::projects::delivery::switch_input_mode(session, agent, &target, want, key)
        .map_err(|e| RpcError::Internal(format!("{agent}: {e}")))?;
    if changed {
        let _ = rooms::post(room, agent, &format!("[tmm] switched {agent} — {mode} mode (this session)"));
    }
    Ok(serde_json::json!({ "agent": agent, "mode": mode, "changed": changed }))
}

/// `hub_agent_engine` {agent, engine} (board #226, ruling 226-7 (B)): move ONE agent to another engine of its
/// backend (kiro: v2 or v3). The declaration changes; a running agent takes it at the restart its caller makes
/// (`tmm agent engine` restarts it through `hub_agent_restart`), a stopped one at its next start. ONE room line,
/// which says the conversation starts fresh (measured on #226: V3 never resumes a V2 conversation). Returns
/// `{agent, engine, changed, running}`.
pub(super) fn engine(session: &str, p: &serde_json::Value, room: &str) -> Result<serde_json::Value, RpcError> {
    let agent = param(p, "agent")?;
    let engine = param(p, "engine")?;
    if !matches!(engine, "v2" | "v3") {
        return Err(RpcError::InvalidParams(format!("engine must be v2 or v3, not '{engine}'")));
    }
    let Some(home) = crate::projects::managed_home(session, agent) else {
        return Err(RpcError::InvalidParams(format!("'{agent}' is not an agent this app started")));
    };
    let backend = crate::projects::delivery::recipe_backend(session, agent)
        .ok_or_else(|| RpcError::InvalidParams(format!("'{agent}' has no launch recipe to read its backend from")))?;
    let project = crate::projects::project_for_session(session).map_err(RpcError::Internal)?
        .ok_or_else(|| RpcError::InvalidParams(format!("no project for session '{session}'")))?;
    let changed = backend.move_engine(&home, agent, std::path::Path::new(&project.path), engine)
        .ok_or_else(|| RpcError::InvalidParams(format!("'{agent}' runs {}, which has one engine", backend.name())))?
        .map_err(RpcError::InvalidParams)?;
    let running = super::window_of_agent(session, agent).is_some();
    if changed {
        let _ = rooms::post(room, agent, &format!("[tmm] moved {agent} to {engine}: its conversation starts fresh (the other engine does not carry it over){}", if running { "" } else { "; it takes effect at its next start" }));
    }
    Ok(serde_json::json!({ "agent": agent, "engine": engine, "changed": changed, "running": running }))
}

#[cfg(test)]
#[path = "agent_settings_tests.rs"]
mod tests;
