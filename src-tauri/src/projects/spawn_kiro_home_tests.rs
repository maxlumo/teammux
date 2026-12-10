//! spawn.rs's kiro home row, moved out of spawn.rs as it was (board #226: that file is over 2000 lines and does not
//! grow).
use super::*;
use super::tests::def;

#[test]
fn kiro_home_is_isolated_and_wired_to_tmm() {
    let dir = crate::config::test_scratch("tmm-spawn-kiro");
    let mut d = def("kiro");
    d.model = "claude-haiku-4.5".into();
    // The V2 line is this row's subject: the home DECLARES v2 (board #226: the agent's own engine; V3 is the door's
    // default for a new one).
    std::fs::create_dir_all(dir.join("settings")).unwrap();
    std::fs::write(dir.join("settings/cli.json"), r#"{"chat.agentEngine":"v2"}"#).unwrap();
    let r = render_kiro(&d, "tester", &dir, &dir, &build_prompt(&d, "tester", "proj", "fix the bug", "lead", ""), &[], None).unwrap();
    assert!(r.env.iter().any(|(k, v)| k == "KIRO_HOME" && v.contains("tmm-spawn-kiro")), "home must be the isolated dir");
    // Board #183: a managed pane is unattended — kiro-cli's launch-time
    // "Refresh it now with mwinit? [y/N]" would park the agent until a
    // human types. kiro-cli 2.21.4 reads this switch beside that prompt.
    assert!(r.env.iter().any(|(k, v)| k == "KIRO_SKIP_MIDWAY_CHECK" && v == "1"), "no y/N gate at an unattended launch: {:?}", r.env);
    let conf: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("agents/tester.json")).unwrap()).unwrap();
    // The model lives in the CONFIG, not on the launch line: kiro's TUI
    // treats an unknown `--model` as a warning and runs its default, so a
    // flag made a wrong id invisible (owner report, 2026-08-19).
    assert_eq!(conf.get("model").and_then(|m| m.as_str()), Some("claude-haiku-4.5"));
    assert!(!r.cmd.contains("--model"), "no model on the launch line: {}", r.cmd);
    // Board #207 (kiro-cli 2.22.1): the 3.0 profile shape for both engines —
    // hooks as a named ARRAY, permissions.rules allowing all — so the CLI's
    // "still in the 2.0 format" upgrade (and its .bak) never runs on our
    // homes; the v3 engine reads the model from the home settings.
    let hooks = conf.get("hooks").and_then(|h| h.as_array()).expect("3.0 hooks are an array");
    let triggers: Vec<&str> = hooks.iter().map(|h| h["trigger"].as_str().unwrap()).collect();
    assert_eq!(triggers, ["preToolUse", "postToolUse", "userPromptSubmit", "stop"]);
    assert!(hooks.iter().all(|h| h["action"]["type"] == "command" && h["name"].as_str().unwrap().starts_with("tmm-")));
    assert!(hooks.iter().all(|h| h.get("matcher").is_none()), "no matcher key on any hook — \"*\" invalidates a 3.0 profile: {hooks:?}");
    assert_eq!(conf["permissions"]["rules"][0]["capability"], "all");
    let settings: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("settings/cli.json")).unwrap()).unwrap();
    assert_eq!(settings.get("chat.defaultModel").and_then(|m| m.as_str()), Some("claude-haiku-4.5"), "v3 reads the model here");
    assert_eq!(settings.get("chat.enableAutoAgentUpgrade").and_then(|m| m.as_bool()), Some(true));
    // The home declares v2 (above): the launch line is what it was.
    assert!(!r.cmd.contains("--agent-engine"), "v2 default leaves no trace: {}", r.cmd);
    // Board #487 (kiro-cli 2.34.0): the v3 engine's launch-time "Trust this
    // workspace?" menu parked an unattended relaunch. The flag that skips
    // it is v3-only, so it rides with the engine: never on the v2 line, on
    // the v3 line, and reconciled into a v3 recipe written before #487.
    assert!(!r.cmd.contains("--trust-workspace"), "v2 line untouched: {}", r.cmd);
    let v3 = crate::backends::kiro::reconcile_engine_in(&r.cmd, " --agent-engine v3 --trust-workspace").unwrap();
    assert!(v3.ends_with(" --agent-engine v3 --trust-workspace"), "{v3}");
    let pre487 = format!("{} --agent-engine v3", r.cmd);
    assert_eq!(crate::backends::kiro::reconcile_engine_in(&pre487, " --agent-engine v3 --trust-workspace").as_deref(), Some(v3.as_str()), "an old v3 recipe is upgraded");
    let prompt = conf.get("prompt").and_then(|p| p.as_str()).unwrap();
    assert!(prompt.contains("tmm send"), "the tmm paragraph IS the integration");
    // Board #106: the one door for a question to the person, never repeated.
    assert!(prompt.contains("goes through `tmm ask \"question\" --option KEY=label … --recommend KEY`") && prompt.contains("never repeat an open ask") && prompt.contains("`tmm ask list --all`"), "{prompt}");
    // Board #111: the page is optional, and its one example of a project file.
    assert!(prompt.contains("A project page is optional: `tmm dashboard publish <dir>`") && prompt.contains("`../../../<path from the project root>`"), "{prompt}");
    assert!(!prompt.contains("fix the bug"), "brief is delivered as the first user message");
    // Board #436: a kiro agent reads every delivered `@` as `＠`, and its
    // own config says so, as the last bullet of the collaboration flow.
    assert!(prompt.ends_with(&format!("for the remaining commands.\n{}", crate::backends::Backend::AT_TYPED_NOTE)), "{prompt}");
    // The prompt must NOT carry a date: it is replayed every time the window
    // is restored, so a baked-in "today" becomes a lie. The KICK carries it.
    let year = chrono::Local::now().format("%Y").to_string();
    assert!(!prompt.contains(&year), "no wall-clock date in a replayed prompt");
    // NOTHING is sent to an agent that was spawned without a brief: an
    // invented first prompt is a message the user never wrote, and it made
    // agents reason about nothing (owner, 2026-08-18).
    assert!(first_prompt("", "").is_none(), "no brief, no prompt");
    assert!(first_prompt("   ", "").is_none(), "whitespace is not a brief");
    // A brief IS something to consume: delivered as the first message,
    // stamped like every later one.
    let p = first_prompt("fix the flaky test", "lead").unwrap();
    assert!(p.starts_with(&format!("[tmm chat {year}-")), "a delivered brief is stamped: {p}");
    assert!(p.contains("] lead: "), "the reply edge names the briefer: {p}");
    assert!(p.ends_with("fix the flaky test"), "the brief is the message: {p}");
    assert!(conf.get("mcpServers").and_then(|m| m.get("files")).is_some(), "registry MCP def must materialize");
    // Tool hooks feed telemetry (3.0 array since #207: find by trigger).
    assert!(conf["hooks"].as_array().unwrap().iter().any(|h| h["trigger"] == "preToolUse"));
    // The CLI settings ship with the home: queue mode is the DEFAULT for
    // every managed kiro agent (owner, 2026-08-20 — a line typed at a busy
    // agent waits for the turn to end instead of steering it mid-flight),
    // and the trust-all confirmation stays off.
    let cli: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("settings/cli.json")).unwrap()).unwrap();
    assert_eq!(cli.get("chat.defaultInterruptBehavior").and_then(|v| v.as_str()), Some("queue"));
    assert_eq!(cli.get("chat.disableTrustAllConfirmation").and_then(|v| v.as_bool()), Some(true));
    // MCP schemas defer into kiro's own tool_search — always (0/0), so a
    // big tool set never floods the context (owner, 2026-08-28).
    assert_eq!(cli.get("toolSearch.enabled").and_then(|v| v.as_bool()), Some(true));
    assert_eq!(cli.get("toolSearch.minPct").and_then(|v| v.as_u64()), Some(0));
    assert_eq!(cli.get("toolSearch.minTokens").and_then(|v| v.as_u64()), Some(0));
    // A restart must replay the FULL identity, not the bare backend line:
    // the user-space config's hooks never fire (measured), so losing
    // KIRO_HOME/--agent makes a restarted agent observably deaf.
    LaunchRecipe { backend: "kiro", env: &r.env, cmd: &r.cmd, spawned_by: "", team: None, agent_def: "", member: "", from_member: "", input_mode: "" }.write(&dir).unwrap();
    let line = relaunch_line(
        dir.parent().unwrap().parent().unwrap().to_str().unwrap(),
        "tester", Some("abc-123"), None, dir.parent().unwrap().parent().unwrap().to_str().unwrap(),
    );
    // agent_home(workspace, name) = <ws>/.tmm/agents/<name>; our temp dir is
    // not that shape, so call the parts directly instead:
    let recipe: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("launch.json")).unwrap()).unwrap();
    assert_eq!(recipe["backend"], "kiro");
    let cmd = recipe["cmd"].as_str().unwrap();
    assert!(cmd.contains("--agent tester"), "identity survives: {cmd}");
    assert!(!cmd.contains("session start"), "no synthetic kick anywhere: {cmd}");
    let _ = line; // shape of the ws path differs in this fixture; covered below
    // Turn start resets the same-turn dedup flag. Without it a managed
    // agent that calls `tmm send` once never auto-posts again.
    let turn: Vec<&serde_json::Value> = conf["hooks"].as_array().unwrap().iter().filter(|h| h["trigger"] == "userPromptSubmit").collect();
    assert_eq!(turn.len(), 1, "managed kiro must carry the turn-start hook");
    assert!(
        turn[0]["action"]["command"].as_str().is_some_and(|c| c.contains("tmux-mobile")),
        "turn-start hook must run the notify helper, got {turn:?}"
    );
    assert!(!r.cmd.contains("@team"), "no team plumbing in registry agents");
    std::fs::remove_dir_all(&dir).ok();
}
