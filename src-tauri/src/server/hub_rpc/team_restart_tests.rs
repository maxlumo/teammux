//! Board #311 through the real RPC and a real private tmux: the owner changed a member's model and restarted the team;
//! the member took it and its fork did not.

use super::*;
use serde_json::{json, Value};

const STOPPED: &str = "it is stopped, and a team restart does not start a stopped fork; start it with: tmm agent restart {}";
const MARKED: &str = "it runs, but a Stop stands on it, so the team restart left it as it is; to start it afresh and clear the Stop: tmm agent restart dev-2";

#[test]
fn the_kept_lines_say_the_true_reason() {
    let line = |why| kept_line("x", "squad", &why);
    assert_eq!(line(Kept::Joined), "[tmm] kept x — joined team squad, not in its definition: the restart left it as it is");
    assert_eq!(line(Kept::MemberGone("squad/dev".into())), "[tmm] kept x — a fork of squad/dev, which team squad's definition no longer has: the restart left it as it is");
    assert_eq!(line(Kept::OtherTeam("ops/run".into())), "[tmm] kept x — in team squad, but a fork of ops/run, so another team defines it: the restart left it as it is");
    assert_eq!(line(Kept::Moved { member: "squad/dev".into(), now: "ops".into() }), "[tmm] kept x — a fork of squad/dev, now in team ops: the restart left it as it is");
    assert_eq!(line(Kept::Moved { member: "squad/dev".into(), now: String::new() }), "[tmm] kept x — a fork of squad/dev that left team squad: the restart left it as it is");
}

#[test]
fn a_team_restart_gives_a_members_running_forks_the_current_definition_and_keeps_the_others_as_they_are() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-team-forks");
    crate::projects::tests::use_test_store();
    let session = format!("tmm-tforks-{}", uuid::Uuid::new_v4());
    let team = format!("tforks{}", std::process::id());
    let ws = crate::config::test_scratch("tmm-tforks-ws");
    let cwd = ws.to_string_lossy().to_string();
    let homes = ws.join(".tmm/agents");
    let recipe = |name: &str, team: &str, member: &str, from: &str| {
        let home = homes.join(name);
        std::fs::create_dir_all(&home).unwrap();
        crate::projects::spawn::LaunchRecipe { backend: "kiro", env: &[], cmd: "sleep 600", spawned_by: "", team: Some(team), agent_def: "", member, from_member: from, input_mode: "" }.write(&home).unwrap();
    };
    let of = |m: &str| format!("{team}/{m}");
    recipe("dev", &team, "dev", "");
    recipe("dev-2", &team, "", &of("dev"));
    recipe("dev-2-2", &team, "", &of("dev"));
    recipe("dev-3", &team, "", &of("dev")); // stopped below
    recipe("gone-2", &team, "", &of("gone"));
    recipe("helper", &team, "", "");
    recipe("moved", "elsewhere", "", &of("dev"));
    let save = |model: &str, effort: &str, role: &str| crate::projects::tests::resave_team(&json!({ "name": team, "description": "", "members": json!([
        { "name": "dev", "role": role, "agent": { "name": "", "backend": "kiro", "model": model, "effort": effort, "system": "x", "skills": "[]", "mcp": "[]" } },
    ]).to_string() })).unwrap();
    save("claude-sonnet-4.5", "low", "writes it");
    server.start_session("hub_rpc::team_restart_forks", &["new-session", "-d", "-x", "200", "-y", "50", "-s", &session, "-n", "anchor", "-c", &cwd, "sleep 600"]);
    for w in ["dev", "dev-2", "dev-2-2", "gone-2", "helper", "moved"] {
        crate::tmux::new_named_window(&session, w, &cwd).unwrap();
    }
    crate::projects::adopt(&session, Some("tforks")).unwrap();
    let id = crate::projects::project_for_session(&session).unwrap().unwrap().id;
    let call = |method: &str, params: Value| {
        let r = handle_hub_request(&Request { id: Some(1), method: method.into(), params }, None);
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        r.result.unwrap()
    };
    let config = |name: &str| std::fs::read_to_string(homes.join(name).join("agents").join(format!("{name}.json"))).unwrap_or_default();
    let read_recipe = |name: &str| -> Value { serde_json::from_str(&std::fs::read_to_string(homes.join(name).join("launch.json")).unwrap()).unwrap() };
    let pane = |name: &str| server.run(&["display-message", "-p", "-t", &format!("={session}:={name}"), "#{pane_id}"]).unwrap_or_default().trim().to_string();
    let lines = || rooms::history_page(&project_room(&session).unwrap(), None, 100)["messages"].as_array().unwrap().iter().map(|m| m["body"].as_str().unwrap_or("").to_string()).collect::<Vec<_>>();

    // A young fork, stopped by the person's own Stop before any slot of it was recorded: the mark needs none.
    crate::tmux::new_named_window(&session, "dev-3", &cwd).unwrap();
    assert_eq!(crate::projects::restore_hold::with_store_for_test(|st| st.slots(&id)).unwrap().iter().filter(|s| s.window_name == "dev-3").count(), 0);
    call("hub_agent_stop", json!({ "session": session, "agent": "dev-3" }));

    // What the menu counts and asks about is what the server will restart.
    let rows = call("hub_agents", json!({ "session": session }));
    let with_team = |v: &Value| v["agents"].as_array().unwrap().iter().filter(|a| a["restarts_with_team"] == true).map(|a| a["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(with_team(&rows), ["dev-2", "dev-2-2"], "{rows}");
    crate::projects::mark_agent_stopped(&session, "dev-2-2").unwrap();
    assert_eq!(with_team(&call("hub_agents", json!({ "session": session }))), ["dev-2"], "a marked fork is not counted, window or none");
    crate::projects::tests::forget_stop(&id, "dev-2-2");

    save("claude-haiku-4.5", "high", "reviews it");
    let before: Vec<String> = ["gone-2", "helper", "moved"].iter().map(|w| pane(w)).collect();
    // The fork's own conversation, as the slot capture records it.
    let talk = "7b1f0e52-3c7e-4a55-9a5e-2f1d6f0c9a11";
    crate::projects::restore_hold::with_store_for_test(|st| st.replace_slots(&id, &[crate::projects::store::Slot {
        id: None, ord: 0, window_name: "dev-2".into(), cwd: String::new(), kind: crate::projects::store::SlotKind::Agent,
        command: Some("kiro".into()), auto_run: true, agent_session_id: Some(talk.into()), first_seen_at: 1, settled_at: Some(2),
    }])).unwrap();
    let r = call("hub_team_restart", json!({ "session": session, "team": team }));
    assert_eq!(r["errors"], json!([]), "{r}");
    assert_eq!(r["restarted"], json!(["dev", "dev-2", "dev-2-2"]), "{r}");
    assert_eq!(r["kept"], json!(["gone-2", "helper", "moved"]), "{r}");
    for name in ["dev", "dev-2", "dev-2-2"] {
        let c = config(name);
        assert!(c.contains("claude-haiku-4.5") && c.contains("reviews it") && !c.contains("writes it"), "{name} runs the current definition: {c}");
    }
    for name in ["dev-2", "dev-2-2"] {
        let v = read_recipe(name);
        assert_eq!((v["team"].as_str(), v["member"].as_str(), v["from_member"].as_str()), (Some(team.as_str()), Some(""), Some(of("dev").as_str())), "it still holds no member slot");
        assert!(config(name).contains(&format!("\\\"{name}\\\"")), "it keeps its own name: {}", config(name));
        assert!(lines().iter().any(|l| l.starts_with(&format!("[tmm] restarted {name}"))), "{:?}", lines());
    }
    let launched = std::fs::read_to_string(homes.join("dev-2/launch-dev-2.sh")).unwrap();
    assert!(launched.contains(&format!("--resume-id {talk}")), "the fork resumes its own conversation: {launched}");
    assert_eq!(before, ["gone-2", "helper", "moved"].iter().map(|w| pane(w)).collect::<Vec<_>>(), "the kept ones were not touched");
    assert!(before.iter().all(|p| p.starts_with('%')), "{before:?}");
    assert!(window_of_agent(&session, "dev-3").is_none(), "a stopped fork is not started");
    for (name, why) in [("gone-2", "no longer has"), ("helper", "joined team"), ("moved", "now in team elsewhere")] {
        assert_eq!(lines().iter().filter(|l| l.starts_with(&format!("[tmm] kept {name} — ")) && l.contains(why)).count(), 1, "{:?}", lines());
    }

    // `only` names one fork and nobody else.
    let (member, fork) = (pane("dev"), pane("dev-2-2"));
    let r = call("hub_team_restart", json!({ "session": session, "team": team, "only": ["dev-2-2", "dev-3"] }));
    assert_eq!((&r["restarted"], &r["kept"], &r["errors"]), (&json!(["dev-2-2"]), &json!([]), &json!([{ "name": "dev-3", "error": STOPPED.replace("{}", "dev-3") }])), "{r}");
    assert_eq!(pane("dev"), member, "the member was not restarted");
    assert_ne!(pane("dev-2-2"), fork, "the fork was");
    assert!(window_of_agent(&session, "dev-3").is_none(), "a stopped fork is not started by its name either");

    let _ = crate::projects::delete(&id);
    crate::projects::teams_delete(&team).ok();
    let _ = std::fs::remove_dir_all(&ws);
}

/// Validator, note 5: a fork whose restart failed after its kill had no window, so no later plan had it: the retry
/// answered with no error and the fork stayed down. The Stop mark, not the window, says who was stopped.
#[test]
fn a_fork_whose_restart_failed_comes_back_and_one_the_person_stopped_does_not() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-team-fork-retry");
    crate::projects::tests::use_test_store();
    let session = format!("tmm-tfretry-{}", uuid::Uuid::new_v4());
    let team = format!("tfretry{}", std::process::id());
    let ws = crate::config::test_scratch("tmm-tfretry-ws");
    let cwd = ws.to_string_lossy().to_string();
    let homes = ws.join(".tmm/agents");
    for (name, member, from) in [("dev", "dev", String::new()), ("dev-2", "", format!("{team}/dev"))] {
        let home = homes.join(name);
        std::fs::create_dir_all(&home).unwrap();
        crate::projects::spawn::LaunchRecipe { backend: "kiro", env: &[], cmd: "sleep 600", spawned_by: "", team: Some(&team), agent_def: "", member, from_member: &from, input_mode: "" }.write(&home).unwrap();
    }
    crate::projects::tests::resave_team(&json!({ "name": team, "description": "", "members": json!([
        { "name": "dev", "role": "r", "agent": { "name": "", "backend": "kiro", "model": "claude-sonnet-4.5", "effort": "low", "system": "x", "skills": "[]", "mcp": "[]" } },
    ]).to_string() })).unwrap();
    server.start_session("hub_rpc::team_restart_retry", &["new-session", "-d", "-x", "200", "-y", "50", "-s", &session, "-n", "anchor", "-c", &cwd, "sleep 600"]);
    for w in ["dev", "dev-2"] {
        crate::tmux::new_named_window(&session, w, &cwd).unwrap();
    }
    crate::projects::adopt(&session, Some("tfretry")).unwrap();
    let id = crate::projects::project_for_session(&session).unwrap().unwrap().id;
    let call = |method: &str, params: Value| {
        let r = handle_hub_request(&Request { id: Some(1), method: method.into(), params }, None);
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        r.result.unwrap()
    };
    let whole = json!({ "session": session, "team": team });
    let named = json!({ "session": session, "team": team, "only": ["dev-2"] });
    let up = || window_of_agent(&session, "dev-2").is_some();
    let failed = |r: &Value| r["errors"].as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();

    // Its config's path is a directory, so the start fails after the kill; then the path is free again.
    let block = homes.join("dev-2/agents/dev-2.json");
    for (second, back) in [(&named, json!(["dev-2"])), (&whole, json!(["dev", "dev-2"]))] {
        let _ = std::fs::remove_file(&block);
        std::fs::create_dir_all(&block).unwrap();
        let r = call("hub_team_restart", whole.clone());
        assert_eq!((failed(&r), up()), (vec!["dev-2".to_string()], false), "the restart failed and its window is gone: {r}");
        std::fs::remove_dir_all(&block).unwrap();
        let r = call("hub_team_restart", second.clone());
        assert_eq!((&r["restarted"], &r["errors"], up()), (&back, &json!([]), true), "{r}");
    }

    // Board #313: a Stop that wrote its mark and then failed before its kill leaves the fork RUNNING with the mark on
    // it. The person's Stop wins, and nobody is told it is stopped, or told nothing.
    let sql = |q: &str| crate::projects::restore_hold::with_store_for_test(|st| st.exec_test_sql(q)).unwrap();
    sql("ALTER TABLE deliveries RENAME TO deliveries_313");
    let failed_stop = handle_hub_request(&Request { id: Some(1), method: "hub_agent_stop".into(), params: json!({ "session": session, "agent": "dev-2" }) }, None);
    sql("ALTER TABLE deliveries_313 RENAME TO deliveries");
    assert!(failed_stop.error.is_some() && up() && crate::projects::agent_is_stopped(&session, "dev-2").unwrap(), "running, with a Stop on it");
    let window = || server.run(&["display-message", "-p", "-t", &format!("={session}:=dev-2"), "#{pane_id}"]).unwrap();
    let same = window();
    let r = call("hub_team_restart", whole.clone());
    assert_eq!((&r["restarted"], &r["kept"], &r["errors"]), (&json!(["dev"]), &json!(["dev-2"]), &json!([])), "{r}");
    let said = rooms::history_page(&project_room(&session).unwrap(), None, 100)["messages"].as_array().unwrap().iter().filter(|m| m["body"] == format!("[tmm] kept dev-2 — {MARKED}")).count();
    assert_eq!(said, 1, "the room says why");
    let r = call("hub_team_restart", named.clone());
    assert_eq!((&r["restarted"], &r["errors"]), (&json!([]), &json!([{ "name": "dev-2", "error": MARKED }])), "{r}");
    assert_eq!(window(), same, "neither touched it");
    call("hub_agent_restart", json!({ "session": session, "agent": "dev-2" }));
    assert!(window() != same && !crate::projects::agent_is_stopped(&session, "dev-2").unwrap(), "what the words say to do does it");

    // Stopped after the plan was read: the mark at its turn decides, for the whole restart and for a named one.
    let room = project_room(&session).unwrap();
    let plan = || crate::projects::spawn::team_plan_for(&session, &team).unwrap();
    let (first, second) = (plan(), crate::projects::spawn::only_names(plan(), &["dev-2".to_string()]));
    assert_eq!((&first.forks, &second.forks), (&vec!["dev-2".to_string()], &vec!["dev-2".to_string()]));
    call("hub_agent_stop", json!({ "session": session, "agent": "dev-2" }));
    let r = run_plan(&session, &room, &team, first, false).unwrap();
    assert_eq!((&r["restarted"], &r["errors"], up()), (&json!(["dev"]), &json!([]), false), "{r}");
    let stopped = json!([{ "name": "dev-2", "error": STOPPED.replace("{}", "dev-2") }]);
    let r = run_plan(&session, &room, &team, second, true).unwrap();
    assert_eq!((&r["restarted"], &r["errors"], up()), (&json!([]), &stopped, false), "{r}");

    // A mark that cannot be read names the fork and starts nothing.
    crate::projects::restore_hold::with_store_for_test(|st| st.exec_test_sql(&format!("UPDATE meta SET value = CAST(value AS BLOB) WHERE key LIKE '%{id}:dev-2'"))).unwrap();
    for params in [&whole, &named] {
        let r = call("hub_team_restart", params.clone());
        assert_eq!((failed(&r), up()), (vec!["dev-2".to_string()], false), "{r}");
        assert_ne!(r["errors"], stopped, "unread is not said to be stopped: {r}");
    }

    let _ = crate::projects::delete(&id);
    crate::projects::teams_delete(&team).ok();
    let _ = std::fs::remove_dir_all(&ws);
}

/// Board #313: with nobody of a team running, the menu counts the member, the joiner and the fork (`stopped_teams`),
/// and the team restart behind "Start stopped" starts the member alone. The Hub starts the rest one by one, by the
/// per-agent start, which is an explicit start: a Stop does not hold it, and a fork takes its member's definition.
#[test]
fn a_stopped_team_is_counted_whole_and_each_one_the_restart_leaves_starts_by_its_own_start() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-team-start");
    crate::projects::tests::use_test_store();
    let session = format!("tmm-tstart-{}", uuid::Uuid::new_v4());
    let team = format!("tstart{}", std::process::id());
    let ws = crate::config::test_scratch("tmm-tstart-ws");
    let cwd = ws.to_string_lossy().to_string();
    let homes = ws.join(".tmm/agents");
    for (name, member, from) in [("dev", "dev", String::new()), ("dev-2", "", format!("{team}/dev")), ("helper", "", String::new())] {
        let home = homes.join(name);
        std::fs::create_dir_all(&home).unwrap();
        crate::projects::spawn::LaunchRecipe { backend: "kiro", env: &[], cmd: "sleep 600", spawned_by: "", team: Some(&team), agent_def: "", member, from_member: &from, input_mode: "" }.write(&home).unwrap();
    }
    let save = |model: &str| crate::projects::tests::resave_team(&json!({ "name": team, "description": "", "members": json!([
        { "name": "dev", "role": "r", "agent": { "name": "", "backend": "kiro", "model": model, "effort": "low", "system": "x", "skills": "[]", "mcp": "[]" } },
    ]).to_string() })).unwrap();
    save("claude-sonnet-4.5");
    server.start_session("hub_rpc::team_start", &["new-session", "-d", "-x", "200", "-y", "50", "-s", &session, "-n", "anchor", "-c", &cwd, "sleep 600"]);
    for w in ["dev", "dev-2", "helper"] {
        crate::tmux::new_named_window(&session, w, &cwd).unwrap();
    }
    crate::projects::adopt(&session, Some("tstart")).unwrap();
    let id = crate::projects::project_for_session(&session).unwrap().unwrap().id;
    let call = |method: &str, params: Value| {
        let r = handle_hub_request(&Request { id: Some(1), method: method.into(), params }, None);
        assert!(r.error.is_none(), "{method}: {:?}", r.error.map(|e| e.message));
        r.result.unwrap()
    };
    for w in ["dev", "dev-2", "helper"] {
        call("hub_agent_stop", json!({ "session": session, "agent": w }));
    }
    save("claude-haiku-4.5");
    let counted = call("hub_agents", json!({ "session": session }))["stopped_teams"].clone();
    assert_eq!(counted, json!({ "dev": team, "dev-2": team, "helper": team }), "what the menu counts");
    let r = call("hub_team_restart", json!({ "session": session, "team": team }));
    assert_eq!((&r["restarted"], &r["spawned"], &r["kept"], &r["errors"]), (&json!(["dev"]), &json!([]), &json!([]), &json!([])), "{r}");
    for w in ["dev-2", "helper"] {
        assert!(window_of_agent(&session, w).is_none(), "{w} is left, and the answer does not name it");
        call("hub_agent_restart", json!({ "session": session, "agent": w }));
        assert!(window_of_agent(&session, w).is_some() && !crate::projects::agent_is_stopped(&session, w).unwrap(), "{w} started");
    }
    let config = std::fs::read_to_string(homes.join("dev-2/agents/dev-2.json")).unwrap();
    assert!(config.contains("claude-haiku-4.5"), "the fork runs its member's current definition: {config}");

    let _ = crate::projects::delete(&id);
    crate::projects::teams_delete(&team).ok();
    let _ = std::fs::remove_dir_all(&ws);
}
