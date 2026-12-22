//! `hub_team_restart` (boards #286, #311). What it does to whom is decided by `projects::spawn`'s team plan.

use super::*;
use crate::projects::{rooms, spawn::Kept};

/// A team restart ALIGNS the team with its current definition (board
/// #286, owner 2026-09-30: an edited dev-squad kept its old roster):
/// members it no longer has are stopped (homes kept), members it
/// gained are spawned, and every member it still has is restarted
/// from the definition (a stopped one is started). A fork of a member it
/// still has is restarted with that member's current definition, unless the
/// person stopped it (board #311: its Stop mark). Per-agent restart
/// stays a recipe replay. One room line per member, as ever.
/// `only` (a retry, validator 06:53): the names a previous run reported
/// failed — members by window, a spawn by member name. Everything else
/// succeeded and is never run again (#258: a success is never retried).
pub(super) fn team_restart(session: &str, room: &str, p: &serde_json::Value) -> Result<serde_json::Value, RpcError> {
    let team = param(p, "team")?;
    let only: Option<Vec<String>> = p.get("only").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect());
    let plan = crate::projects::spawn::team_plan_for(session, team).map_err(RpcError::InvalidParams)?;
    let plan = match &only {
        Some(names) => crate::projects::spawn::only_names(plan, names),
        None => plan,
    };
    run_plan(session, room, team, plan, only.is_some())
}

/// Carry out a plan already read. `named`: the caller named its agents, so one that is not started is answered for.
fn run_plan(session: &str, room: &str, team: &str, plan: crate::projects::spawn::TeamPlan, named: bool) -> Result<serde_json::Value, RpcError> {
    let mut errors = Vec::new();
    let mut stopped = Vec::new();
    for w in &plan.stop {
        // Stopped by the definition's owner: the same Stop as the
        // button's, durable before the kill (board #422).
        match stop_agent_window(session, w) {
            Err(e) => errors.push(serde_json::json!({ "name": w, "error": e })),
            Ok(()) => {
                let _ = rooms::post(room, w, &format!("[tmm] stopped {w} — no longer in team {team}"));
                stopped.push(w.clone());
            }
        }
    }
    // New members first, so the restarted members' rosters name them.
    let mut spawned = Vec::new();
    if !plan.spawn.is_empty() {
        let wanted: Vec<String> = plan.spawn.iter().map(|(_, m)| m.clone()).collect();
        let r = crate::projects::spawn::spawn_team_members(session, team, "", "", true, Some(&wanted)).map_err(RpcError::InvalidParams)?;
        for m in r.get("spawned").and_then(|v| v.as_array()).cloned().unwrap_or_default() {
            let win = m.get("window_name").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let _ = rooms::post(room, &win, &format!("[tmm] spawned {win} — team {team}"));
            spawned.push(win);
        }
        errors.extend(r.get("errors").and_then(|v| v.as_array()).cloned().unwrap_or_default());
    }
    let mut restarted = Vec::new();
    let mut kept = Vec::new();
    for w in plan.restart.iter().chain(&plan.forks) {
        // One start verb per member: the permit precedes its kill.
        let permit = match crate::projects::start_permit(session, w) {
            Ok(p) => p,
            Err(e) => {
                errors.push(serde_json::json!({ "name": w, "error": format!("restart failed: {e}") }));
                continue;
            }
        };
        // A fork the person stopped stays stopped (board #311), decided by the permit's own read of the mark at this
        // turn, so a Stop since the plan was read counts.
        if plan.forks.contains(w) && permit.stopped() {
            // Running all the same (board #313): a Stop that failed before its kill, or one given between a restart's
            // kill and its new window. The Stop wins, and it is said, never passed over.
            if window_of_agent(session, w).is_some() {
                let why = format!("it runs, but a Stop stands on it, so the team restart left it as it is; to start it afresh and clear the Stop: tmm agent restart {w}");
                if named {
                    errors.push(serde_json::json!({ "name": w, "error": why }));
                } else {
                    let _ = rooms::post(room, w, &format!("[tmm] kept {w} — {why}"));
                    kept.push(w.clone());
                }
            } else if named {
                errors.push(serde_json::json!({ "name": w, "error": format!("it is stopped, and a team restart does not start a stopped fork; start it with: tmm agent restart {w}") }));
            }
            continue;
        }
        let before = crate::projects::delivery::recipe_backend(session, w);
        let launch = match launch_backend(session, w) {
            Ok(launch) => launch,
            Err(e) => {
                errors.push(serde_json::json!({ "name": w, "error": e }));
                continue;
            }
        };
        let mut owned = None;
        if let Some(n) = window_of_agent(session, w) {
            match crate::projects::delivery::replace_cli(session, w, launch, || kill_agent_cli(session, w, n)) {
                Ok(id) => owned = Some(id),
                Err(e) => {
                    errors.push(serde_json::json!({ "name": w, "error": e }));
                    continue;
                }
            }
        }
        match start_agent_owned(session, w, permit, owned, launch) {
            Ok((_, notice)) => {
                let _ = rooms::post(room, w, &crate::projects::spawn::restart_notice::restart_line(w, before, crate::projects::delivery::recipe_backend(session, w), notice.as_deref()));
                restarted.push(w.clone());
            }
            Err(e) => errors.push(serde_json::json!({ "name": w, "error": format!("restart failed: {e}") })),
        }
    }
    // The agents of the team this restart does not define (boards #382, #311)
    // are left as they are, and the room says why (once, not on a retry of
    // the failed names: `only_names` keeps none).
    for (w, why) in &plan.kept {
        if window_of_agent(session, w).is_some() {
            let _ = rooms::post(room, w, &kept_line(w, team, why));
            kept.push(w.clone());
        }
    }
    Ok(serde_json::json!({ "team": team, "restarted": restarted, "stopped": stopped, "spawned": spawned, "kept": kept, "errors": errors }))
}

/// What a team restart says about an agent it leaves running as it was
/// (boards #382, #311): one line per agent, with the true reason.
pub(super) fn kept_line(win: &str, team: &str, why: &Kept) -> String {
    let because = match why {
        Kept::Joined => format!("joined team {team}, not in its definition"),
        Kept::MemberGone(member) => format!("a fork of {member}, which team {team}'s definition no longer has"),
        Kept::OtherTeam(member) => format!("in team {team}, but a fork of {member}, so another team defines it"),
        Kept::Moved { member, now } if now.is_empty() => format!("a fork of {member} that left team {team}"),
        Kept::Moved { member, now } => format!("a fork of {member}, now in team {now}"),
    };
    format!("[tmm] kept {win} — {because}: the restart left it as it is")
}

#[cfg(test)]
#[path = "team_restart_tests.rs"]
mod tests;
