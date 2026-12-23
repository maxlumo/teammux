//! Board #74 review R1: a restart's room line says what ITS launch decided.
//! In a file of its own because hub_rpc.rs is over code-quality.md's
//! 2000-line limit.

use super::*;

/// The notice is read after the start's refresh, from the files the launch
/// reads. Before #74 R1 it was read before: an old managed profile naming
/// the chat's provider A made the reading say "resumes", the refresh then
/// rewrote the profile without a provider, and the launch went fresh under
/// the config's B with no reason in the room.
#[test]
#[cfg(unix)]
fn the_restart_notice_is_the_launch_decision_after_the_refresh() {
    let session = format!("r74-{}", uuid::Uuid::new_v4());
    let ws = crate::config::test_scratch("tmm-r74");
    let wss = ws.to_string_lossy().to_string();
    let home = ws.join(".tmm/agents/cx");
    let codex = home.join("codex");
    let id = "01a1b6a1-7c52-7461-96ad-2b987988a3f6";
    std::fs::create_dir_all(codex.join("sessions/2026/11/07")).unwrap();
    let def = format!("r74-{}", &uuid::Uuid::new_v4().to_string()[..8]);
    crate::projects::registry_save(&serde_json::json!({ "name": def, "backend": "codex", "model": "", "effort": "", "system": "x", "skills": "[]", "mcp": "[]" })).unwrap();
    crate::projects::spawn::LaunchRecipe { backend: "codex", env: &[], cmd: "command codex --profile tmm-agent", spawned_by: "", team: None, agent_def: &def, member: "", from_member: "", input_mode: "" }.write(&home).unwrap();
    // The user's config (which the render links) is on B; the chat ran on A;
    // the old managed profile still names A.
    let user = crate::backends::codex::codex_user_home().join("config.toml");
    std::fs::write(&user, "model_provider = \"b\"\n").unwrap();
    std::fs::write(codex.join("config.toml"), "model_provider = \"b\"\n").unwrap();
    std::fs::write(codex.join(crate::backends::shared::codex_profile_file()), "model_provider = \"a\"\n").unwrap();
    let meta = serde_json::json!({ "type": "session_meta", "payload": { "id": id, "cwd": wss, "model_provider": "a" } });
    std::fs::write(codex.join(format!("sessions/2026/11/07/rollout-2026-11-07T15-29-58-{id}.jsonl")), format!("{meta}\n")).unwrap();
    crate::backends::codex::set_test_version(Some("0.166.0"));
    crate::projects::restore_hold::with_store_for_test(|st| {
        st.insert_project(&crate::projects::store::Project {
            id: session.clone(), name: session.clone(), path: wss.clone(), icon: None,
            session: session.clone(), adopted: false, autostart: false, created_at: 1,
            last_up_at: None, last_seen_at: None, archived: false, room: String::new(),
        })?;
        st.replace_slots(&session, &[crate::projects::store::Slot {
            id: None, ord: 0, window_name: "cx".into(), cwd: String::new(), kind: crate::projects::store::SlotKind::Agent,
            command: Some("codex".into()), auto_run: true, agent_session_id: Some(id.into()), first_seen_at: 1, settled_at: Some(2),
        }])
    }).unwrap();
    // Read before the refresh, as the start did before R1: the old profile's
    // A matches the chat, so it says nothing.
    assert_eq!(crate::projects::spawn::restart_notice::resume_notice_for(&session, "cx"), None, "the stale reading");
    let project = crate::projects::project_for_session(&session).unwrap().unwrap();
    let notice = std::cell::RefCell::new(None);
    let _ = resume_slot(&project, &session, "cx", None, Some(&notice));
    let said = notice.into_inner().expect("the launch's own reason");
    assert!(said.contains("started on a") && said.contains("now on b"), "{said}");
    let line = crate::projects::spawn::relaunch_line(&wss, "cx", Some(id), Some("codex"), &wss).unwrap().unwrap();
    assert!(!line.contains(" resume "), "the launch is fresh, as the room says: {line}");
    crate::backends::codex::set_test_version(None);
    crate::projects::restore_hold::with_store_for_test(|st| st.delete_project(&session)).ok();
    crate::projects::registry_delete(&def).ok();
    std::fs::remove_file(&user).ok();
    std::fs::remove_dir_all(&ws).ok();
}

/// Board #38, orchestrator's condition (1): every queue-mode backend (kiro,
/// codex, dsh) has a ready edge a restart can wait on; kiro's is its
/// composer placeholder, measured on 2.37.1.
#[test]
fn every_queue_mode_backend_has_a_ready_edge() {
    use crate::backends::Backend;
    for b in [Backend::Kiro, Backend::Codex, Backend::Dsh] {
        let c = b.startup_confirmation().unwrap_or_else(|| panic!("{b:?} has a ready edge"));
        assert_eq!(c.cli, b, "{b:?}: its own CLI is the foreground half");
    }
    let kiro = Backend::Kiro.startup_confirmation().unwrap();
    let settled = "kiro · claude-opus-5.5 · ◔ 1%    ~/b38-ws · (master)\n›  ask a question or describe a task ↵";
    let booting = "~/b38-ws · (master)\n›  Initializing · type to queue a message";
    assert_eq!(crate::backends::shared::startup_step(settled, &kiro, true), crate::backends::shared::StartupStep::Ready);
    assert_eq!(crate::backends::shared::startup_step(booting, &kiro, true), crate::backends::shared::StartupStep::Wait, "Initializing is not ready");
}

/// Board #315: a project of real windows, each agent's recipe `sleep 600` under pi, with the running hub's own inbox.
/// A slot is one capture tick behind the hub, as within 20 s of a `/new`.
struct Lag {
    session: String,
    id: String,
    ws: std::path::PathBuf,
    root: std::path::PathBuf,
    hub: &'static crate::agent_notifications::AgentNotificationHub,
    n: std::cell::Cell<u32>,
}

impl Lag {
    fn new(server: &crate::tmux::test_support::PrivateTmux, tag: &str, agents: &[(&str, Option<&str>, &str)]) -> Lag {
        crate::projects::tests::use_test_store();
        let session = format!("tmm-315-{tag}-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-315-ws");
        let cwd = ws.to_string_lossy().to_string();
        server.start_session("restart_tests::Lag", &["new-session", "-d", "-x", "200", "-y", "50", "-s", &session, "-n", "anchor", "-c", &cwd, "sleep 600"]);
        let root = crate::config::test_scratch("tmm-315-hub");
        std::fs::create_dir_all(root.join("inbox")).unwrap();
        let hub: &'static _ = Box::leak(Box::new(crate::agent_notifications::AgentNotificationHub::load_at(root.clone())));
        *crate::projects::capture::TEST_SESSIONS.lock().unwrap() = Some(hub);
        let mut lag = Lag { session, id: String::new(), ws, root, hub, n: Default::default() };
        for (name, team, from) in agents {
            lag.hire(name, *team, from);
        }
        crate::projects::adopt(&lag.session, Some(tag)).unwrap();
        lag.id = crate::projects::project_for_session(&lag.session).unwrap().unwrap().id;
        lag
    }
    fn home(&self, agent: &str) -> std::path::PathBuf {
        self.ws.join(".tmm/agents").join(agent)
    }
    fn hire(&self, agent: &str, team: Option<&str>, from: &str) {
        std::fs::create_dir_all(self.home(agent)).unwrap();
        let member = if from.is_empty() && team.is_some() { agent } else { "" };
        crate::projects::spawn::LaunchRecipe { backend: "pi", env: &[], cmd: "sleep 600", spawned_by: "", team, agent_def: "", member, from_member: from, input_mode: "" }.write(&self.home(agent)).unwrap();
        crate::tmux::new_named_window(&self.session, agent, &self.ws.to_string_lossy()).unwrap();
    }
    fn slots(&self, slots: &[(&str, Option<&str>)]) {
        let rows: Vec<_> = slots.iter().enumerate().map(|(i, (name, conv))| crate::projects::store::Slot {
            id: None, ord: i as i64, window_name: name.to_string(), cwd: String::new(), kind: crate::projects::store::SlotKind::Agent,
            command: Some("pi".into()), auto_run: true, agent_session_id: conv.map(str::to_string), first_seen_at: 1, settled_at: Some(2),
        }).collect();
        crate::projects::restore_hold::with_store_for_test(|s| s.replace_slots(&self.id, &rows)).unwrap();
    }
    fn recorded(&self, agent: &str) -> Option<String> {
        crate::projects::restore_hold::with_store_for_test(|s| s.slots(&self.id)).unwrap().into_iter().find(|s| s.window_name == agent).and_then(|s| s.agent_session_id)
    }
    /// pi's own SessionStart, through the inbox: what a `/new` sends.
    fn starts(&self, agent: &str, conv: &str) {
        self.n.set(self.n.get() + 1);
        let pane = crate::tmux::find_window_by_name(&self.session, agent).unwrap();
        let hook = serde_json::json!({ "backend": "pi", "pane_id": pane, "payload": { "hook_event_name": "SessionStart", "source": "new", "session_id": conv } });
        std::fs::write(self.root.join("inbox").join(format!("{}.json", self.n.get())), hook.to_string()).unwrap();
        self.hub.consume_inbox();
    }
    fn call(&self, method: &str, mut params: serde_json::Value) -> serde_json::Value {
        params["session"] = serde_json::json!(self.session);
        let r = handle_hub_request(&Request { id: Some(1), method: method.into(), params }, None);
        assert!(r.error.is_none(), "{method}: {:?}", r.error.map(|e| e.message));
        r.result.unwrap()
    }
    fn restart(&self, agent: &str) -> String {
        self.call("hub_agent_restart", serde_json::json!({ "agent": agent }));
        self.launched(agent)
    }
    /// The line the agent's window was started with.
    fn launched(&self, agent: &str) -> String {
        std::fs::read_to_string(self.home(agent).join(format!("launch-{agent}.sh"))).unwrap()
    }
}

impl Drop for Lag {
    fn drop(&mut self) {
        *crate::projects::capture::TEST_SESSIONS.lock().unwrap() = None;
        let _ = crate::projects::delete(&self.id);
        let _ = (std::fs::remove_dir_all(&self.ws), std::fs::remove_dir_all(&self.root));
    }
}

/// Board #315: the slot learns a new conversation at the capture tick, the hub at once. A restart within the tick
/// resumes the new one, `project up` too; the slot itself is left to the tick, its one writer. A gateway that
/// started since knows none, and the slot decides (the named limit).
#[test]
fn a_restart_right_after_new_resumes_the_new_conversation() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "315-restart");
    let lag = Lag::new(&server, "solo", &[("dev", None, "")]);
    lag.slots(&[("dev", Some("conv-old"))]);
    assert!(lag.restart("dev").contains("--session-id conv-old"), "nothing newer is known");
    lag.starts("dev", "conv-new");
    let line = lag.restart("dev");
    assert!(line.contains("--session-id conv-new") && !line.contains("conv-old"), "{line}");
    assert_eq!(lag.recorded("dev").as_deref(), Some("conv-old"), "the start writes no slot");
    lag.starts("dev", "conv-newer");
    crate::tmux::kill_window(&format!("={}:dev", lag.session)).unwrap();
    crate::projects::up(&lag.id).unwrap();
    assert!(lag.launched("dev").contains("--session-id conv-newer"), "project up: {}", lag.launched("dev"));
}

/// Board #315: the same for a team restart, a member and a fork of it, through its own RPC.
#[test]
fn a_team_restart_right_after_new_resumes_the_new_conversations() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "315-team");
    let team = format!("t315x{}", std::process::id());
    crate::projects::tests::use_test_store();
    crate::projects::tests::resave_team(&serde_json::json!({ "name": team, "description": "", "members": serde_json::json!([
        { "name": "dev", "role": "r", "agent": { "name": "", "backend": "pi", "model": "", "effort": "", "system": "x", "skills": "[]", "mcp": "[]" } },
    ]).to_string() })).unwrap();
    let lag = Lag::new(&server, "team", &[("dev", Some(&team), ""), ("dev-2", Some(&team), &format!("{team}/dev"))]);
    lag.slots(&[("dev", Some("dev-old")), ("dev-2", Some("fork-old"))]);
    lag.starts("dev", "dev-new");
    lag.starts("dev-2", "fork-new");
    let r = lag.call("hub_team_restart", serde_json::json!({ "team": team }));
    assert_eq!((&r["restarted"], &r["errors"]), (&serde_json::json!(["dev", "dev-2"]), &serde_json::json!([])), "{r}");
    for (agent, conv) in [("dev", "dev"), ("dev-2", "fork")] {
        let line = lag.launched(agent);
        assert!(line.contains(&format!("--session-id {conv}-new")) && !line.contains(&format!("{conv}-old")), "{agent}: {line}");
    }
    crate::projects::teams_delete(&team).ok();
}

/// Board #315, ruling note 2 (2): the hub's memory is an agent's only while its home lives. One removed and hired
/// again under its name gets nothing from it at a start; a window that is no managed agent keeps its slot's.
#[test]
fn a_same_name_agent_hired_later_does_not_get_the_old_conversation() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "315-rehire");
    let lag = Lag::new(&server, "hire", &[("dev", None, ""), ("own", None, "")]);
    lag.slots(&[("dev", None), ("own", None)]);
    lag.starts("dev", "conv-first");
    assert_eq!(lag.hub.agent_session_for(&lag.session, "dev", "pi").as_deref(), Some("conv-first"));
    lag.call("hub_agent_remove", serde_json::json!({ "agent": "dev" }));
    lag.hire("dev", None, "");
    lag.slots(&[("dev", None), ("own", Some("own-old"))]);
    let line = lag.restart("dev");
    assert!(!line.contains("conv-first"), "{line}");
    lag.starts("dev", "conv-second");
    assert!(lag.restart("dev").contains("--session-id conv-second"), "its own is known");
    // A hand-started agent has no home to say whose id it is, nor a check that the new conversation can be resumed.
    lag.starts("own", "own-new");
    std::fs::remove_dir_all(lag.home("own")).unwrap();
    crate::tmux::kill_window(&format!("={}:own", lag.session)).unwrap();
    let (project, slots) = crate::projects::capture::to_start(&lag.id).unwrap();
    assert_eq!((project.id.as_str(), slots.iter().find(|s| s.window_name == "own").unwrap().agent_session_id.as_deref()), (lag.id.as_str(), Some("own-old")));
}

/// Board #315: the capture tick reads the same memory, so it wrote the removed agent's conversation into the slot of
/// the one hired after it.
#[test]
fn the_capture_tick_does_not_give_a_new_hire_the_removed_agents_conversation() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "315-tick");
    let lag = Lag::new(&server, "tick", &[("dev", None, "")]);
    let seen = || crate::projects::capture::observe(&lag.session, &lag.ws.to_string_lossy(), lag.hub).unwrap().into_iter().find(|o| o.window_name == "dev").unwrap().agent_session_id;
    lag.slots(&[("dev", None)]);
    lag.starts("dev", "conv-first");
    assert_eq!(seen().as_deref(), Some("conv-first"));
    lag.call("hub_agent_remove", serde_json::json!({ "agent": "dev" }));
    lag.hire("dev", None, "");
    assert_eq!(seen(), None);
    lag.starts("dev", "conv-second");
    assert_eq!(seen().as_deref(), Some("conv-second"));
}

/// Board #315 (leader, 2026-12-22): a home whose id cannot be read has no remembered conversation. The slot's is
/// resumed and the start goes on.
#[test]
fn a_home_id_that_cannot_be_read_leaves_the_slots_conversation() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "315-unread");
    let lag = Lag::new(&server, "unread", &[("dev", None, "")]);
    lag.slots(&[("dev", Some("conv-old"))]);
    lag.starts("dev", "conv-new");
    std::fs::write(lag.home("dev").join(crate::projects::asks::HOME_ID_FILE), "").unwrap();
    let line = lag.restart("dev");
    assert!(line.contains("--session-id conv-old"), "{line}");
}
