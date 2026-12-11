//! Board #219: a line accepted for an agent is delivered once, or its sender
//! is told (agent-status.md § Killing an agent's CLI; hub-composer.md § A
//! window that is gone). Each road a restore hold ends by, through the real
//! RPCs, on a private tmux server each row creates (`PrivateTmux`, destroyed
//! by its own socket). dev is a fake queue-mode codex (its ready placeholder
//! after 1 s, `SUBMIT:<line>` per Enter) under an ARMED restore hold, with
//! two lines from lead held for it; lead is a managed `cat`, so a notice
//! typed to it shows on its screen.

use super::super::test_util::req;
use super::*;
use crate::projects::telemetry;
use crate::tmux::test_support::{GlobalSocket, PrivateTmux};

const FAKE: &str = "\
import os, sys, time, tty
tty.setraw(0)
started = time.time()
time.sleep(1.0)  # // grace: nothing may be typed before the ready marker, as #38's fake
sys.stdout.write('\\u203a Ask Codex to do anything\\r\\n'); sys.stdout.flush()
buf = b''
while True:
    c = os.read(0, 1)
    if c == b'\\r':
        sys.stdout.write('SUBMIT:%.1f:' % (time.time() - started) + buf.decode('utf-8', 'replace') + '\\r\\n'); sys.stdout.flush()
        buf = b''
    else:
        buf += c
";

struct Case {
    session: String,
    agent: String,
    ws: std::path::PathBuf,
    socket: String,
}

impl Drop for Case {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.ws);
    }
}

impl Case {
    /// `agent` (the fake codex) and lead, in an adopted project; its two
    /// lines held under an armed restore hold of `agent`'s pane.
    fn held(tag: &str, agent: &str) -> Case {
        crate::projects::tests::use_test_store();
        let session = format!("tmm-219-{tag}-{}", &uuid::Uuid::new_v4().to_string()[..8]);
        let ws = crate::config::test_scratch(&format!("tmm-219-{tag}"));
        let home = ws.join(".tmm/agents").join(agent);
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(ws.join("cli.py"), FAKE).unwrap();
        let cmd = format!("exec -a codex python3 {}", ws.join("cli.py").display());
        crate::projects::spawn::LaunchRecipe { backend: "codex", env: &[], cmd: &cmd, spawned_by: "", team: None, agent_def: "", member: "", from_member: "", input_mode: "queue" }.write(&home).unwrap();
        let lead = ws.join(".tmm/agents/lead");
        std::fs::create_dir_all(&lead).unwrap();
        std::fs::write(lead.join("launch.json"), serde_json::json!({ "backend": "claude", "cmd": "claude", "team": "" }).to_string()).unwrap();
        let dir = ws.to_string_lossy().to_string();
        crate::tmux::run_tmux(&["new-session", "-d", "-x", "200", "-y", "50", "-s", &session, "-n", agent, "-c", &dir, &format!("bash -c '{cmd}'")]).expect("the private server");
        crate::tmux::run_tmux(&["new-window", "-d", "-t", &format!("={session}:"), "-n", "lead", "-c", &dir, "cat"]).unwrap();
        crate::projects::adopt(&session, Some(&format!("t219-{tag}"))).expect("adopt");
        let c = Case { session, agent: agent.to_string(), ws, socket: crate::projects::restore::socket_key() };
        c.arm();
        c.post("ALPHAWORD");
        c.post("BETAWORD");
        assert_eq!(c.held_count(), 2, "both held under the restore hold");
        c
    }

    fn arm(&self) {
        let id = crate::projects::project_for_session(&self.session).unwrap().unwrap().id;
        let f: Vec<String> = crate::tmux::run_tmux(&["display-message", "-p", "-t", &format!("={}:{}", self.session, self.agent), "#{pane_id}\t#{pane_pid}\t#{window_id}\t#{session_id}\t#{pid}\t#{start_time}"])
            .unwrap()
            .trim()
            .split('\t')
            .map(str::to_string)
            .collect();
        let socket = self.socket.clone();
        let hold = crate::projects::store::Hold {
            socket: socket.clone(),
            project_id: id,
            batch: "b-219".into(),
            ord: 0,
            slot: self.agent.clone(),
            launch: uuid::Uuid::new_v4().to_string(),
            stage: crate::projects::store::HoldStage::Armed,
            pane: Some(crate::projects::store::HoldPane {
                instance: crate::projects::store::TmuxInstance { socket: socket.clone(), pid: f[4].parse().unwrap(), start_time: f[5].parse().unwrap() },
                session_id: f[3].clone(),
                window_id: f[2].clone(),
                pane_id: f[0].clone(),
                pane_pid: f[1].parse().unwrap(),
            }),
            since: crate::projects::now(),
            accepted_seq: None,
            not_ready: false,
            reported: false,
            merging: false,
        };
        let batch = crate::projects::store::Batch {
            batch: "b-219".into(),
            socket: format!("{socket}-unrelated"),
            boot_id: None,
            owner_pid: 0,
            attempt: 0,
            instance: None,
            source: crate::projects::store::Checkpoint { gen: 0, at: 0, boot_id: None, tmux: None, projects: vec![] },
            closed: None,
            projects: vec![],
        };
        // The launch door's creation authorization (`@tmm_rl`), as a restore's window carries one.
        crate::tmux::run_tmux(&["set-option", "-w", "-t", &f[2], "@tmm_rl", &hold.launch]).unwrap();
        crate::projects::restore_hold::with_store_for_test(|s| s.open_batch(&batch, &[hold], "x")).unwrap();
    }

    fn call(&self, m: &str, agent: Option<&str>) {
        let mut p = serde_json::json!({ "session": self.session });
        if let Some(a) = agent {
            p["agent"] = a.into();
        }
        let r = handle_hub_request(&req(m, p), None).typed();
        assert!(r.error.is_none(), "{m}: {:?}", r.error.map(|e| e.message));
    }

    fn post(&self, word: &str) {
        let body = format!("@{} reply only {word}", self.agent);
        let r = handle_hub_request(&req("hub_post", serde_json::json!({ "session": self.session, "from": "lead", "body": body })), None).typed();
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
    }

    fn held_count(&self) -> usize {
        crate::projects::telemetry::held_rows(&self.session, &self.agent).len()
    }

    fn submits(&self) -> Vec<String> {
        let screen = crate::tmux::capture_pane_plain(&format!("{}:{}", self.session, self.agent), Some(200)).unwrap_or_default();
        screen.lines().filter(|l| l.starts_with("SUBMIT:")).map(str::to_string).collect()
    }

    /// The slot's restore holds: (stage, pane).
    fn holds(&self) -> Vec<(crate::projects::store::HoldStage, String)> {
        let id = crate::projects::project_for_session(&self.session).unwrap().unwrap().id;
        let hs = crate::projects::restore_hold::with_store_for_test(|s| s.project_holds(&self.socket, &id)).unwrap();
        hs.into_iter().filter(|h| h.slot == self.agent).map(|h| (h.stage, h.pane.map(|p| p.pane_id).unwrap_or_default())).collect()
    }

    fn undelivered(&self, window: &str) -> Vec<String> {
        crate::projects::telemetry::recent_events(&self.session, 0).into_iter().filter(|e| e.window == window && e.kind == "warn" && e.text.starts_with("undelivered")).map(|e| e.text).collect()
    }

    fn room(&self) -> Vec<String> {
        let page = crate::projects::rooms::history_page(&project_room(&self.session).unwrap(), None, 50);
        page["messages"].as_array().unwrap().iter().map(|m| m["body"].as_str().unwrap_or("").to_string()).collect()
    }

    /// Both lines typed once, ALPHAWORD first; nothing held, nothing said lost.
    fn typed_once_in_order(&self) {
        crate::test_wait::until_saying("both held lines reach the next CLI", std::time::Duration::from_secs(15), || self.submits().iter().any(|l| l.contains("BETAWORD")), || format!("held={} holds={:?} submits={:?} undelivered={:?}", self.held_count(), self.holds(), self.submits(), self.undelivered(&self.agent)));
        let s = self.submits();
        let at = |w: &str| s.iter().position(|l| l.contains(w));
        assert_eq!((s.iter().filter(|l| l.contains("ALPHAWORD")).count(), s.iter().filter(|l| l.contains("BETAWORD")).count()), (1, 1), "once each: {s:?}");
        assert!(at("ALPHAWORD") < at("BETAWORD"), "in order: {s:?}");
        assert_eq!(self.held_count(), 0);
        assert!(self.undelivered(&self.agent).is_empty(), "{:?}", self.undelivered(&self.agent));
    }

    /// lead's pane shows the one notice for a single message to `recipient`.
    fn lead_told_one(&self, recipient: &str, reason: &str) {
        crate::test_wait::shown(&format!("{}:lead", self.session), &format!("to @{recipient} was not typed: {reason}"));
    }

    /// lead's pane shows the one notice naming `recipient` and both messages.
    fn lead_told(&self, recipient: &str, reason: &str) {
        let lead = format!("{}:lead", self.session);
        crate::test_wait::shown(&lead, &format!("to @{recipient} were not typed: {reason}"));
        let screen = crate::tmux::capture_pane_plain(&lead, Some(200)).unwrap_or_default();
        assert!(screen.contains("ALPHAWORD") && screen.contains("BETAWORD"), "the notice names both messages: {screen}");
    }
}

/// THE ROW (leader's ruling 219-2): what a stopped agent's next start
/// receives does not depend on whether anyone read the roster in between.
/// Red at bf68939e: the roster read (`hub_agents` → `retain_windows`) retired
/// both lines as `undelivered (its window closed)` and the start typed nothing.
#[test]
fn a_stopped_agents_held_lines_survive_a_roster_read_and_reach_its_next_start() {
    let scope = GlobalSocket::hold();
    let _server = PrivateTmux::start(&scope, "219-roster");
    let c = Case::held("roster", "dev");
    c.call("hub_agent_stop", Some("dev"));
    crate::projects::restore_hold::prune();
    c.call("hub_agents", None);
    assert_eq!(c.held_count(), 2, "the roster read keeps a stopped agent's held lines: {:?}", c.undelivered("dev"));
    c.call("hub_agent_restart", Some("dev"));
    c.typed_once_in_order();
}

/// The control: the same road with no roster read (green at bf68939e too).
#[test]
fn a_stopped_agents_held_lines_reach_its_next_start() {
    let scope = GlobalSocket::hold();
    let _server = PrivateTmux::start(&scope, "219-control");
    let c = Case::held("control", "dev");
    c.call("hub_agent_stop", Some("dev"));
    crate::projects::restore_hold::prune();
    c.call("hub_agent_restart", Some("dev"));
    c.typed_once_in_order();
}

/// A person's Stop ends the restore hold with the CLI: a Start before the
/// capture tick's prune is an ordinary start. Red at bf68939e: the start
/// re-armed the hold on the new pane and both lines stayed held.
#[test]
fn a_start_right_after_a_stop_is_an_ordinary_start() {
    let scope = GlobalSocket::hold();
    let _server = PrivateTmux::start(&scope, "219-noprune");
    let c = Case::held("noprune", "dev");
    c.call("hub_agent_stop", Some("dev"));
    assert!(c.holds().is_empty(), "the stop retired the hold: {:?}", c.holds());
    c.call("hub_agent_restart", Some("dev"));
    assert!(c.holds().is_empty(), "no hold re-armed: {:?}", c.holds());
    c.typed_once_in_order();
}

/// Board #220, ruling 220-1 (4), closing #219's named limit: a PERSON's
/// restart of a held agent ends its restore hold, as Stop then Start does:
/// no hold after it, both held lines typed once, in order, at the new CLI's
/// ready edge, and the room line says the hold ended. Red at cdc5eb27: the
/// restart re-armed the hold on the new pane and both lines stayed held.
#[test]
fn a_persons_restart_of_a_held_agent_ends_the_hold_and_types_its_lines() {
    let scope = GlobalSocket::hold();
    let _server = PrivateTmux::start(&scope, "219-restart");
    let c = Case::held("restart", "dev");
    c.call("hub_agent_restart", Some("dev"));
    assert!(c.holds().is_empty(), "the restart ended the hold: {:?}", c.holds());
    c.typed_once_in_order();
    assert!(c.room().iter().any(|b| b.starts_with("[tmm] restarted dev") && b.ends_with("(its restore hold ended)")), "{:?}", c.room());
}

/// A REMOVE is a lifetime end: the held lines are not typed, each agent sender
/// is told which messages were not delivered, the room records them, and no
/// hold is left behind, so a same-name spawn is not held and gets nothing of
/// its predecessor's, even when the pane listing cannot be read during the
/// remove. Red at bf68939e: lead was told nothing, the room had only
/// `[tmm] removed`, and the spawn re-armed the old hold on its pane; at
/// ed425131 the unreadable listing left the hold for the spawn to re-arm.
#[test]
fn a_removed_agents_held_lines_are_said_to_their_senders_and_its_successor_starts_clean() {
    let scope = GlobalSocket::hold();
    let _server = PrivateTmux::start(&scope, "219-remove");
    let name = "r219";
    crate::projects::registry_save(&serde_json::json!({ "name": name, "backend": "kiro", "model": "", "effort": "", "input_mode": "steer", "system": "x", "skills": "[]", "mcp": "[]" })).unwrap();
    let c = Case::held("remove", name);
    // Ruling 219-3 (2): the remove's hold ends whatever a listing says.
    crate::projects::restore_hold::LIST_FAILS.with(|f| f.set(true));
    let r = handle_hub_request(&req("hub_agent_remove", serde_json::json!({ "session": c.session, "agent": name })), None);
    crate::projects::restore_hold::LIST_FAILS.with(|f| f.set(false));
    assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
    assert_eq!(c.held_count(), 0);
    assert_eq!(c.undelivered(name).len(), 2, "{:?}", c.undelivered(name));
    c.lead_told(name, crate::projects::telemetry::REMOVED);
    let room = c.room();
    // Ruling 219-4: the room line names each SENDER with its message.
    let said: Vec<&String> = room.iter().filter(|b| b.starts_with(&format!("[tmm] not delivered to {name} (the agent was removed):"))).collect();
    assert_eq!(said.len(), 1, "{room:?}");
    assert!(said[0].contains("lead's message of") && said[0].matches("lead's message of").count() == 2 && said[0].contains("ALPHAWORD") && said[0].contains("BETAWORD"), "{said:?}");
    assert!(c.holds().is_empty(), "the remove left no hold: {:?}", c.holds());
    let r = crate::projects::spawn::spawn(&crate::projects::spawn::SpawnRequest { session: &c.session, agent: name, by: "lead", ..Default::default() }).unwrap();
    assert_eq!(r["window_name"], name);
    assert!(c.holds().is_empty(), "the successor is not held: {:?}", c.holds());
    assert_eq!(c.held_count(), 0);
    let screen = crate::tmux::capture_pane_plain(&format!("{}:{name}", c.session), Some(200)).unwrap_or_default();
    assert!(!screen.contains("ALPHAWORD") && !screen.contains("BETAWORD"), "{screen}");
    crate::projects::registry_delete(name).ok();
}

/// A PLAIN window that closes with lines held for it: retired through the
/// same door, so lead is told and the room records them. Red at bf68939e:
/// only the recipient's feed said it.
#[test]
fn a_plain_windows_held_lines_are_said_to_their_senders_when_it_closes() {
    let scope = GlobalSocket::hold();
    let _server = PrivateTmux::start(&scope, "219-plain");
    let c = Case::held("plain", "dev");
    crate::tmux::run_tmux(&["new-window", "-d", "-t", &format!("={}:", c.session), "-n", "plain", "cat"]).unwrap();
    let room = project_room(&c.session).unwrap();
    for word in ["ALPHAWORD", "BETAWORD"] {
        let m = crate::projects::rooms::post(&room, "lead", &format!("@plain reply only {word}")).unwrap();
        let line = format!("[tmm chat 2026-12-08 12:00] lead: @plain reply only {word}");
        crate::projects::telemetry::record_held_for(&c.session, "plain", &line, 0, m["id"].as_str().unwrap(), None).unwrap();
    }
    crate::tmux::run_tmux(&["kill-window", "-t", &format!("={}:plain", c.session)]).unwrap();
    c.call("hub_agents", None);
    assert_eq!(crate::projects::telemetry::held_rows(&c.session, "plain").len(), 0);
    assert_eq!(c.undelivered("plain").len(), 2, "{:?}", c.undelivered("plain"));
    c.lead_told("plain", "its window closed");
    assert!(c.room().iter().any(|b| b.starts_with("[tmm] not delivered to plain (its window closed): lead's message of")), "{:?}", c.room());
    assert_eq!(c.held_count(), 2, "dev's own lines are untouched");
}

/// Board #404 review: only a pane listing that SUCCEEDED retires windows.
/// A session tmux cannot list (here: none by that name) proves nothing
/// about its windows — their held lines stay held, nothing is reported
/// undelivered — while a listing that succeeds without the window
/// reports them once.
#[test]
fn a_failed_pane_read_is_not_proof_that_a_window_is_gone() {
    crate::projects::tests::use_test_store();
    let session = format!("tmm-404-read-{}", uuid::Uuid::new_v4().simple());
    telemetry::record_held(&session, "dev", "[tmm chat 2026-10-16 12:30] lead: @dev held", 0, "").unwrap();
    let undelivered = || {
        telemetry::recent_events(&session, 0).into_iter().filter(|e| e.kind == "warn" && e.text.starts_with("undelivered")).count()
    };
    let _ = agent_states(&session);
    assert_eq!(telemetry::held_rows(&session, "dev").len(), 1, "a failed read retired nothing");
    assert_eq!(undelivered(), 0);
    telemetry::retain_windows(&session, &["other".to_string()]);
    assert_eq!(telemetry::held_rows(&session, "dev").len(), 0);
    assert_eq!(undelivered(), 1, "a confirmed absence reports it once");
}

/// Ruling 219-3 (1): a REFUSED remove (its home's processes cannot be
/// listed) retires nothing and tells nobody; its lines wait for the agent's
/// next start. Red at ed425131: both lines retired and said "the agent was
/// removed" before the refusal. Ruling 219-5 (c): its window was killed, so
/// it is a stopped agent and its restore hold ends as a Stop's does: the
/// next start is ordinary and types both. Red at ffde52e7: the hold stayed.
#[test]
fn a_refused_remove_retires_nothing_and_tells_nobody() {
    let scope = GlobalSocket::hold();
    let _server = PrivateTmux::start(&scope, "219-refused");
    let c = Case::held("refused", "dev");
    crate::projects::managed::fault::set_enumerate("test: the process list cannot be read");
    let r = handle_hub_request(&req("hub_agent_remove", serde_json::json!({ "session": c.session, "agent": "dev" })), None);
    crate::projects::managed::fault::clear();
    assert!(r.error.as_ref().is_some_and(|e| e.message.contains("was not removed")), "{:?}", r.error.map(|e| e.message));
    assert_eq!(c.held_count(), 2, "{:?}", c.undelivered("dev"));
    assert!(c.undelivered("dev").is_empty());
    assert!(!c.room().iter().any(|b| b.starts_with("[tmm] not delivered")), "{:?}", c.room());
    assert!(c.holds().is_empty(), "ended as a Stop's: {:?}", c.holds());
    c.call("hub_agent_restart", Some("dev"));
    c.typed_once_in_order();
}

/// Ruling 219-6: a held row is deleted only together with the room line
/// naming it. The line's write refused (`RETIRE_LINE_FAILS`): the plain
/// window's lines stay held, nothing is said anywhere; the next poll, with
/// the write possible, retires them with their line. Red at ffde52e7: the
/// rows were deleted and said on the feed, and the room line was lost.
#[test]
fn a_held_line_is_retired_only_with_its_room_line() {
    let scope = GlobalSocket::hold();
    let _server = PrivateTmux::start(&scope, "219-line");
    let c = Case::held("line", "dev");
    crate::tmux::run_tmux(&["new-window", "-d", "-t", &format!("={}:", c.session), "-n", "plain", "cat"]).unwrap();
    let room = project_room(&c.session).unwrap();
    let m = crate::projects::rooms::post(&room, "lead", "@plain reply only ALPHAWORD").unwrap();
    crate::projects::telemetry::record_held_for(&c.session, "plain", "[tmm chat 2026-12-08 12:00] lead: @plain reply only ALPHAWORD", 0, m["id"].as_str().unwrap(), None).unwrap();
    crate::tmux::run_tmux(&["kill-window", "-t", &format!("={}:plain", c.session)]).unwrap();
    let said = || c.room().iter().filter(|b| b.starts_with("[tmm] not delivered to plain")).count();
    crate::projects::store::RETIRE_LINE_FAILS.store(true, std::sync::atomic::Ordering::Relaxed);
    c.call("hub_agents", None);
    crate::projects::store::RETIRE_LINE_FAILS.store(false, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(telemetry::held_rows(&c.session, "plain").len(), 1, "kept held");
    assert_eq!((said(), c.undelivered("plain").len()), (0, 0), "nothing said for a row that stays");
    c.call("hub_agents", None);
    assert_eq!(telemetry::held_rows(&c.session, "plain").len(), 0);
    assert_eq!((said(), c.undelivered("plain").len()), (1, 1), "retired with its line, once");
    c.lead_told_one("plain", "its window closed");
}

/// Ruling 219-3 (3), its nearest observable equivalent: the roster poll
/// decides a stopped agent's window ONCE. A typed row recorded for it after
/// the first poll is not deleted by the second, so the second wrote nothing
/// for it (whether it read the home is not observable here). Red at
/// ed425131: every poll ran the window's DELETE.
#[test]
fn a_stopped_agents_window_is_decided_once_by_the_roster_poll() {
    let scope = GlobalSocket::hold();
    let _server = PrivateTmux::start(&scope, "219-poll");
    let c = Case::held("poll", "dev");
    c.call("hub_agent_stop", Some("dev"));
    c.call("hub_agents", None);
    telemetry::record_delivery(&c.session, "dev", "[tmm chat 2026-12-08 12:00] lead: a typed probe row", "");
    let pending = || crate::projects::restore_hold::with_store_for_test(|s| s.pending_deliveries(&c.session, Some("dev"))).unwrap().len();
    assert_eq!(pending(), 1);
    c.call("hub_agents", None);
    assert_eq!(pending(), 1, "the second poll wrote nothing for the stopped window");
    assert_eq!(c.held_count(), 2);
}

/// Board #220 (2): `tmm agent release <name>` ends a hold the backend gives
/// no evidence for (this codex's batch names no conversation): the held
/// lines are typed once, in order, the room states the fact (released by
/// command, not by evidence; ruling 220-4 (3): no caller recorded); a second
/// release is refused with its reason, as the RPC's error. Red at cdc5eb27:
/// no such verb (the RPC answered method-not-found) and both lines stayed held.
#[test]
fn a_person_releases_a_held_agent_and_its_lines_are_typed_once_in_order() {
    let scope = GlobalSocket::hold();
    let _server = PrivateTmux::start(&scope, "220-release");
    let c = Case::held("release", "dev");
    let r = handle_hub_request(&req("hub_agent_release", serde_json::json!({ "session": c.session, "agent": "dev" })), None);
    assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
    assert_eq!(r.result.unwrap()["released"], serde_json::json!(["dev"]));
    c.typed_once_in_order();
    assert!(c.room().iter().any(|b| b == "[tmm] released dev by command, not by evidence"), "{:?}", c.room());
    let again = handle_hub_request(&req("hub_agent_release", serde_json::json!({ "session": c.session, "agent": "dev" })), None);
    assert_eq!(again.error.map(|e| e.message).as_deref(), Some("dev is not held: its restore was already released"));
}

/// `--team`: every agent its recipe puts in the team is released, each
/// answered; one not held is listed with its reason, never an error.
#[test]
fn a_team_release_ends_each_members_hold_and_names_the_rest() {
    let scope = GlobalSocket::hold();
    let _server = PrivateTmux::start(&scope, "220-team");
    let c = Case::held("team", "dev");
    for (name, member) in [("dev", "dev"), ("lead", "lead")] {
        let file = c.ws.join(".tmm/agents").join(name).join("launch.json");
        let mut recipe: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        recipe["team"] = "squad220".into();
        recipe["member"] = member.into();
        std::fs::write(file, recipe.to_string()).unwrap();
    }
    let r = handle_hub_request(&req("hub_agent_release", serde_json::json!({ "session": c.session, "team": "squad220" })), None);
    assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
    let v = r.result.unwrap();
    assert_eq!(v["released"], serde_json::json!(["dev"]));
    assert_eq!(v["refused"], serde_json::json!([{ "name": "lead", "error": "lead is not held by a restore" }]));
    c.typed_once_in_order();
    let none = handle_hub_request(&req("hub_agent_release", serde_json::json!({ "session": c.session, "team": "nobody220" })), None);
    assert_eq!(none.error.map(|e| e.message).as_deref(), Some("no agent of this project is in team 'nobody220'"));
}

/// Board #220 (4), amended by ruling 220-4 (4): a held agent is shown held
/// from its first second, in the roster the app and `tmm agent list` read.
/// A backend that has evidence (this fake codex, on the measured version) waits for its own
/// (`restore_confirming`, not a person's) until the deadline, and only then
/// needs a person, with the detail whose words name the release. Red at
/// cdc5eb27: no detail before 120 s; red at 788b1c24: `restore_not_ready`
/// (a person's) from second 0.
#[test]
fn a_held_agent_is_shown_held_at_once() {
    let scope = GlobalSocket::hold();
    let _server = PrivateTmux::start(&scope, "220-shown");
    let c = Case::held("shown", "dev");
    // codex has evidence only on the measured version (ruling 220-11).
    crate::backends::codex::set_test_version(Some(crate::backends::codex::RESTORE_REFUSAL_MEASURED));
    let detail = || {
        let v = handle_hub_request(&req("hub_agents", serde_json::json!({ "session": c.session })), None).result.unwrap();
        v["agents"].as_array().unwrap().iter().find(|a| a["name"] == "dev").map(|a| a["detail"].clone()).unwrap_or_default()
    };
    assert_eq!(detail(), "restore_confirming", "held at once, waiting for its own evidence");
    let launch = crate::projects::restore_hold::with_store_for_test(|s| s.socket_holds(&c.socket)).unwrap().into_iter().find(|h| h.slot == "dev").unwrap().launch;
    crate::projects::restore_hold::with_store_for_test(|s| s.age_hold_for_test(&launch, 200)).unwrap();
    assert_eq!(detail(), "restore_not_ready", "past the deadline without it: a person's");
    assert_eq!(crate::projects::recovery::person_remedy("restore_not_ready"), Some("restored, not confirmed; tmm agent release <name>, or type a prompt into it"));
    assert_eq!(crate::projects::recovery::person_remedy("restore_confirming"), None, "not a person's");
}
