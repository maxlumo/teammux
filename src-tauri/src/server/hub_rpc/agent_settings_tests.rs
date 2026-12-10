//! `hub_agent_engine` (board #226, ruling 226-7 (B)) through the real RPC: its refusals by name, a move to the engine
//! the agent runs changes nothing, a move rewrites the declaration and posts ONE room line saying the conversation
//! starts fresh. A project on a private tmux server; the agents are homes with recipes, none running.
use super::super::handle_hub_request;
use crate::server::test_util::req;

#[test]
fn the_engine_move_refuses_by_name_changes_one_declaration_and_says_so_once() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-engine-226");
    crate::projects::tests::use_test_store();
    let session = format!("tmm-engine-226-{}", uuid::Uuid::new_v4());
    let ws = crate::config::test_scratch("tmm-engine-226-ws");
    let _ = std::fs::remove_dir_all(&ws);
    std::fs::create_dir_all(&ws).unwrap();
    server.run(&["new-session", "-d", "-s", &session, "-n", "keep", "-c", &ws.to_string_lossy(), "bash --norc --noprofile"])
        .expect("the private tmux server gave no session: this test cannot observe the move");
    crate::projects::adopt(&session, Some("engine-226")).expect("adopt project");
    let kiro = ws.join(".tmm/agents/dev");
    std::fs::create_dir_all(kiro.join("settings")).unwrap();
    std::fs::write(kiro.join("settings/cli.json"), serde_json::json!({ "chat.agentEngine": "v2" }).to_string()).unwrap();
    crate::projects::spawn::LaunchRecipe { backend: "kiro", env: &[], cmd: "command kiro-cli chat --agent dev --trust-all-tools --v2", spawned_by: "", team: None, agent_def: "", member: "", from_member: "", input_mode: "queue" }.write(&kiro).unwrap();
    let codex = ws.join(".tmm/agents/cx");
    std::fs::create_dir_all(&codex).unwrap();
    crate::projects::spawn::LaunchRecipe { backend: "codex", env: &[], cmd: "command codex", spawned_by: "", team: None, agent_def: "", member: "", from_member: "", input_mode: "queue" }.write(&codex).unwrap();
    let call = |agent: &str, engine: &str| handle_hub_request(&req("hub_agent_engine", serde_json::json!({ "session": session, "agent": agent, "engine": engine })), None);
    let err = |agent: &str, engine: &str| call(agent, engine).error.map(|e| e.message).unwrap_or_default();
    let lines = || {
        let page = crate::projects::rooms::history_page(&super::super::project_room(&session).unwrap(), None, 50);
        page["messages"].as_array().unwrap().iter().filter_map(|m| m["body"].as_str()).filter(|b| b.contains("[tmm] moved")).map(str::to_string).collect::<Vec<_>>()
    };
    assert_eq!(err("dev", "v1"), "engine must be v2 or v3, not 'v1'");
    assert_eq!(err("ghost", "v3"), "'ghost' is not an agent this app started");
    assert_eq!(err("cx", "v3"), "'cx' runs codex, which has one engine");
    let same = call("dev", "v2").result.unwrap();
    assert_eq!((same["changed"].as_bool(), same["running"].as_bool()), (Some(false), Some(false)));
    assert!(lines().is_empty(), "no move, no line");
    let moved = call("dev", "v3").result.unwrap();
    assert_eq!(moved["changed"].as_bool(), Some(true));
    assert_eq!(crate::backends::kiro::agent_engine(&kiro).as_deref(), Some("v3"), "the declaration moved");
    assert_eq!(lines(), vec!["[tmm] moved dev to v3: its conversation starts fresh (the other engine does not carry it over); it takes effect at its next start".to_string()]);
    let _ = std::fs::remove_dir_all(&ws);
}
