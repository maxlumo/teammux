//! The plan of a team restart (boards #286, #311): what restarting a team does to every agent of a project. The rule
//! (board #311): it applies the team's CURRENT definition to every agent this team defines, its members and the forks of
//! its members, but never starts a fork the person STOPPED (its Stop mark, #422, says so; a closed window does not: a
//! restart that failed after its kill leaves one too). Every other running agent is left as it is, with the reason said.

use super::{in_current_team, recipe_provenance, team_windows_from_recipes, window_names_now};
use serde_json::Value;
use std::path::Path;

/// One home's launch recipe, as far as a team reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RecipeHome {
    pub(crate) window: String,
    /// The team path it is in ('' = standalone).
    pub(crate) team: String,
    /// The member slot it holds ('' = none: a runtime joiner, a fork, a solo agent).
    pub(crate) member: String,
    /// A fork of a team member: `<team path>/<member>`, whose definition it runs (board #383).
    pub(crate) from_member: String,
}

/// Every home in `workspace` with a readable recipe, by window. Fail-soft: an unreadable recipe contributes nothing.
pub(crate) fn recipe_homes(workspace: &str) -> Vec<RecipeHome> {
    let Ok(entries) = std::fs::read_dir(Path::new(workspace).join(".tmm").join("agents")) else { return Vec::new() };
    let mut out: Vec<RecipeHome> = entries.flatten().filter_map(|entry| {
        let v: Value = serde_json::from_str(&std::fs::read_to_string(entry.path().join("launch.json")).ok()?).ok()?;
        let get = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
        Some(RecipeHome { window: entry.file_name().to_string_lossy().into_owned(), team: get("team"), member: get("member"), from_member: get("from_member") })
    }).collect();
    out.sort_by(|a, b| a.window.cmp(&b.window));
    out
}

/// Why a team restart leaves a running agent as it is (board #311): the true reason, which the room line says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kept {
    /// It joined the team at runtime and runs a definition of its own (board #382).
    Joined,
    /// A fork of this member (`<team path>/<member>`), which the team's definition no longer has. Never stopped for that.
    MemberGone(String),
    /// A fork of a member of ANOTHER team (`<team path>/<member>`), now in the restarted one.
    OtherTeam(String),
    /// A fork of the restarted team's member, now in another team ('' = standalone).
    Moved { member: String, now: String },
}

fn root_of(path: &str) -> &str {
    path.split('/').next().unwrap_or("")
}

/// THE decision for a home that holds no member slot, on a restart of team `root`: `None` = the restart is not about
/// it; `Ok` = a fork of a member the team still has, restarted with that member's current definition; `Err` = left as
/// it is, and why. `has` asks the CURRENT definition for (team path, member).
fn slotless(home: &RecipeHome, root: &str, has: impl Fn(&str, &str) -> bool) -> Option<Result<(), Kept>> {
    let here = root_of(&home.team) == root;
    if root.is_empty() || !home.member.is_empty() {
        return None;
    }
    let Some((path, member)) = home.from_member.rsplit_once('/') else { return here.then_some(Err(Kept::Joined)) };
    match (here, root_of(path) == root) {
        (true, true) if has(path, member) => Some(Ok(())),
        (true, true) => Some(Err(Kept::MemberGone(home.from_member.clone()))),
        (true, false) => Some(Err(Kept::OtherTeam(home.from_member.clone()))),
        (false, true) => Some(Err(Kept::Moved { member: home.from_member.clone(), now: root_of(&home.team).to_string() })),
        (false, false) => None,
    }
}

/// Does a restart of the team this window is in restart it, though it holds no member slot (`hub_agents`'
/// `restarts_with_team`, which the menu's count and its ask-first read)? The same decision as the plan's, and the same
/// Stop mark; one that cannot be read is not counted, as the restart would not start it.
pub fn fork_restarts_with_team(session: &str, workspace: &str, window: &str) -> bool {
    let Some(p) = recipe_provenance(workspace, window) else { return false };
    let home = RecipeHome { window: window.to_string(), team: p.team, member: p.member, from_member: p.from_member };
    slotless(&home, root_of(&home.team), in_current_team) == Some(Ok(())) && crate::projects::agent_is_stopped(session, window) == Ok(false)
}

/// What a team restart does to this workspace's members (board #286): the
/// CURRENT definition decides. A member with a home here (its recipe names
/// the team) that the definition still has is restarted (a stopped one is
/// started, as `hub_agent_restart` does); one it no longer has is stopped
/// if live, its home kept; a member the definition has and no home here
/// is spawned. Pure: `homes` are (window, team path, member) off the
/// recipes, `current` the definition's (path, member), `live` the windows
/// running now. `add_slotless` adds the agents that hold no member slot.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct TeamPlan {
    pub restart: Vec<String>,
    pub stop: Vec<String>,
    pub spawn: Vec<(String, String)>,
    /// Forks of members the team still has (board #311), window or none: each is restarted at its turn unless it
    /// carries the Stop mark then.
    pub forks: Vec<String>,
    /// Running agents left as they are, each with the reason.
    pub kept: Vec<(String, Kept)>,
}

/// A retry's plan (validator 06:53): only the names the previous run
/// reported failed — a restart or stop by window, a spawn by member name.
/// What is kept is said once, by the whole restart, not by a narrowed one.
/// Pure.
pub fn only_names(plan: TeamPlan, names: &[String]) -> TeamPlan {
    TeamPlan {
        restart: plan.restart.into_iter().filter(|w| names.contains(w)).collect(),
        stop: plan.stop.into_iter().filter(|w| names.contains(w)).collect(),
        spawn: plan.spawn.into_iter().filter(|(_, m)| names.contains(m)).collect(),
        forks: plan.forks.into_iter().filter(|w| names.contains(w)).collect(),
        kept: Vec::new(),
    }
}

pub fn team_plan(homes: &[(String, String, String)], current: &[(String, String)], live: &[String]) -> TeamPlan {
    let mut plan = TeamPlan::default();
    for (window, path, member) in homes {
        if current.iter().any(|(p, m)| p == path && m == member) {
            plan.restart.push(window.clone());
        } else if live.contains(window) {
            plan.stop.push(window.clone());
        }
    }
    for (path, member) in current {
        if !homes.iter().any(|(_, p, m)| p == path && m == member) {
            plan.spawn.push((path.clone(), member.clone()));
        }
    }
    plan
}

/// The agents that hold no member slot, added to the plan of a restart of `root` (board #311). A fork it defines is
/// planned whether or not its window is open; a kept agent needs a word only while it runs. Pure.
fn add_slotless(mut plan: TeamPlan, homes: &[RecipeHome], root: &str, current: &[(String, String)], live: &[String]) -> TeamPlan {
    let has = |path: &str, member: &str| current.iter().any(|(p, m)| p == path && m == member);
    for home in homes {
        match slotless(home, root, has) {
            Some(Ok(())) => plan.forks.push(home.window.clone()),
            Some(Err(why)) if live.contains(&home.window) => plan.kept.push((home.window.clone(), why)),
            _ => {}
        }
    }
    plan
}

/// The inputs of `team_plan` for `team_name` in `session`, read from the
/// registry, the recipes and tmux.
pub fn team_plan_for(session: &str, team_name: &str) -> Result<TeamPlan, String> {
    let team = crate::projects::team_get(team_name)?.ok_or_else(|| format!("no team named '{team_name}'"))?;
    let flat = crate::projects::teams::expand(&team, &|n| crate::projects::team_get(n), None)?;
    let project = crate::projects::project_for_session(session)?.ok_or_else(|| format!("no project for session '{session}'"))?;
    let mut homes: Vec<(String, String, String)> = team_windows_from_recipes(&project.path, &team.name)
        .into_iter()
        .map(|((path, member), window)| (window, path, member))
        .collect();
    homes.sort();
    let current: Vec<(String, String)> = flat.iter().map(|f| (f.path.clone(), f.member.name.trim().to_string())).collect();
    let live = window_names_now(session)?;
    Ok(add_slotless(team_plan(&homes, &current, &live), &recipe_homes(&project.path), &team.name, &current, &live))
}

/// Board #286: the team restart plan. The owner's edit (archivist out,
/// reviewer in) against a workspace where orchestrator runs, validator is
/// stopped and archivist runs: orchestrator and validator restart (the
/// stopped one starts), archivist stops, reviewer spawns. A home whose
/// member left and is already stopped is left alone; a nested member is
/// matched by path AND name.
#[cfg(test)]
mod team_plan_tests {
    use super::{team_plan, TeamPlan};
    #[test]
    fn a_team_restart_aligns_with_the_current_definition() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let home = |w: &str, p: &str, m: &str| (w.to_string(), p.to_string(), m.to_string());
        let homes = [
            home("orchestrator", "dev-squad", "orchestrator"),
            home("validator", "dev-squad", "validator"),
            home("archivist", "dev-squad", "archivist"),
            home("old", "dev-squad", "old"),
            home("rev-2", "dev-squad/review", "rev"),
        ];
        let current = [("dev-squad", "orchestrator"), ("dev-squad", "validator"), ("dev-squad", "reviewer"), ("dev-squad", "rev"), ("dev-squad/review", "rev")]
            .map(|(p, m)| (p.to_string(), m.to_string()));
        let plan = team_plan(&homes, &current, &s(&["orchestrator", "archivist", "rev-2", "shell"]));
        assert_eq!(plan, TeamPlan {
            restart: s(&["orchestrator", "validator", "rev-2"]),
            stop: s(&["archivist"]),
            spawn: vec![("dev-squad".into(), "reviewer".into()), ("dev-squad".into(), "rev".into())],
            ..Default::default()
        });
        assert_eq!(team_plan(&[], &[], &[]), TeamPlan::default());
        // A retry keeps only what failed (validator 06:53).
        assert_eq!(super::only_names(plan, &s(&["validator", "reviewer"])), TeamPlan {
            restart: s(&["validator"]),
            stop: vec![],
            spawn: vec![("dev-squad".into(), "reviewer".into())],
            ..Default::default()
        });
    }
}

#[cfg(test)]
#[path = "team_restart_tests.rs"]
mod fork_tests;
