//! `hub_agent_release` (board #220): a command ends a restore hold, for one
//! agent or each member of a team, through the one release path
//! (`restore_hold::release_by_person`). The held lines are flushed by the
//! existing rules, in order; a refusal names its reason. The room line
//! states the fact (ruling 220-4 (3)): released by command, not by
//! evidence; the call carries no caller, so none is named.

use super::RpcError;
use crate::projects::rooms;
use crate::projects::restore_hold::{release_by_person, PersonRelease};

/// `{agent}` or `{team}`: `{released: [names], refused: [{name, error}]}`.
/// One agent's refusal is the RPC's error, so `tmm agent release <name>`
/// exits non-zero with its reason.
pub(super) fn release(session: &str, p: &serde_json::Value, room: &str) -> Result<serde_json::Value, RpcError> {
    let team = p.get("team").and_then(|v| v.as_str());
    let names: Vec<String> = match team {
        Some(team) => {
            let project = crate::projects::project_for_session(session).map_err(RpcError::Internal)?.ok_or_else(|| RpcError::InvalidParams(format!("no project for session '{session}'")))?;
            // Every agent its recipe puts in the team, joined ones included: the one reader.
            let mut members: Vec<String> = crate::projects::spawn::team_homes(&project.path, team).into_iter().map(|(window, _, _)| window).collect();
            members.sort();
            members.dedup();
            if members.is_empty() {
                return Err(RpcError::InvalidParams(format!("no agent of this project is in team '{team}'")));
            }
            members
        }
        None => vec![super::live_agent(session, p)?],
    };
    let (mut released, mut refused) = (Vec::new(), Vec::new());
    for name in &names {
        match release_by_person(session, name) {
            Ok(PersonRelease::Released) => {
                let _ = rooms::post(room, name, &format!("[tmm] released {name} by command, not by evidence"));
                released.push(name.clone());
            }
            Ok(PersonRelease::Refused(why)) | Err(why) => refused.push(serde_json::json!({ "name": name, "error": why })),
        }
    }
    if team.is_none() {
        if let Some(why) = refused.first().and_then(|r| r["error"].as_str()) {
            return Err(RpcError::InvalidParams(why.to_string()));
        }
    }
    Ok(serde_json::json!({ "released": released, "refused": refused }))
}
