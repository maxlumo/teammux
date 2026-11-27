//! Board #181 (owner, 2026-11-27, answer A: "永远取新名字（如 claude-2）；停掉的只用"重启"拉起"):
//! a hire from the registry never starts in an existing home; a stopped agent is started by
//! Restart or by its team. Rows at the one name reservation every new spawn takes.
use super::*;

/// A stopped registry agent's home: its recipe, written through the one door.
fn recipe(ws: &str, name: &str, def: &str) {
    let home = agent_home(ws, name);
    std::fs::create_dir_all(&home).unwrap();
    LaunchRecipe { backend: "claude", env: &[], cmd: "command claude", spawned_by: "", team: None, agent_def: def, member: "", from_member: "", input_mode: "" }.write(&home).unwrap();
}
fn bytes(ws: &str, name: &str) -> Vec<(String, Vec<u8>)> {
    let mut v: Vec<_> = std::fs::read_dir(agent_home(ws, name)).unwrap().map(|e| e.unwrap()).map(|e| (e.file_name().to_string_lossy().to_string(), std::fs::read(e.path()).unwrap())).collect();
    v.sort();
    v
}
const HIRE: Starting = Starting { team: "", member: "" };

/// A1: beside its definition's stopped 'claude', a hire is 'claude-2' with no home yet, the
/// stopped home byte for byte as it was; the next hire (claude-2 now live) is 'claude-3'.
#[test]
fn a_hire_beside_its_definitions_stopped_home_takes_the_next_name_and_leaves_it_alone() {
    let ws = crate::config::test_scratch("tmm-181-hire");
    let w = ws.to_string_lossy().to_string();
    recipe(&w, "claude", "claude");
    std::fs::write(agent_home(&w, "claude").join("session.jsonl"), "the old conversation").unwrap();
    let before = bytes(&w, "claude");
    let first = reserve_name(&w, &|| Ok(Vec::new()), &HIRE, None, "claude").unwrap();
    assert_eq!(first.name(), "claude-2");
    assert!(!agent_home(&w, "claude-2").exists(), "a reservation writes no home");
    drop(first);
    let second = reserve_name(&w, &|| Ok(vec!["claude-2".to_string()]), &HIRE, None, "claude").unwrap();
    assert_eq!(second.name(), "claude-3");
    assert_eq!(bytes(&w, "claude"), before, "the stopped agent's home is untouched");
    let _ = std::fs::remove_dir_all(&ws);
}

/// A2: an explicit name that is a stopped agent's home is refused with the verb that starts
/// it; a running one keeps today's refusal; nothing is reserved either way.
#[test]
fn an_explicit_name_of_a_stopped_agent_is_refused_with_restart() {
    let ws = crate::config::test_scratch("tmm-181-explicit");
    let w = ws.to_string_lossy().to_string();
    recipe(&w, "claude", "claude");
    let stopped = reserve_name(&w, &|| Ok(Vec::new()), &HIRE, Some("claude"), "claude").err();
    assert_eq!(stopped.as_deref(), Some("the name 'claude' is another agent's home — claude is stopped: restart it (tmm agent restart claude), or pick another name; not started"));
    let running = reserve_name(&w, &|| Ok(vec!["claude".to_string()]), &HIRE, Some("claude"), "claude").err();
    assert_eq!(running.as_deref(), Some("the name 'claude' is already running — taken by another agent, not started"));
    assert!(!in_flight().contains(&(w.clone(), "claude".to_string())));
    let _ = std::fs::remove_dir_all(&ws);
}

/// A4: all nine names in use, some by stopped agents: the refusal names the stopped ones and
/// the two verbs; with none stopped, it says so.
#[test]
fn when_every_name_is_used_the_refusal_names_the_stopped_agents() {
    let ws = crate::config::test_scratch("tmm-181-nine");
    let w = ws.to_string_lossy().to_string();
    let names: Vec<String> = std::iter::once("claude".to_string()).chain((2..10).map(|i| format!("claude-{i}"))).collect();
    for n in &names {
        recipe(&w, n, "claude");
    }
    let live: Vec<String> = names.iter().filter(|n| !["claude", "claude-3"].contains(&n.as_str())).cloned().collect();
    let some = reserve_name(&w, &|| Ok(live.clone()), &HIRE, None, "claude").err();
    assert_eq!(some.as_deref(), Some("every name for 'claude' (claude … claude-9) is in use in this project; stopped: claude, claude-3 — restart one (tmm agent restart <name>) or remove one (tmm agent remove <name>)"));
    let all = reserve_name(&w, &|| Ok(names.clone()), &HIRE, None, "claude").err();
    assert_eq!(all.as_deref(), Some("every name for 'claude' (claude … claude-9) is in use in this project; none is stopped — stop and remove one (tmm agent remove <name>)"));
    let _ = std::fs::remove_dir_all(&ws);
}
