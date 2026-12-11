//! Board #271: a final reply's return (road 6) holds its requesters' lines in the reply's own transaction, so a
//! gateway that stops between the reply's record and its typing loses nothing (measured on main 7620fe52, #267 note 4:
//! the requester never typed). Each row goes through the real `post_final_with` on a private tmux with posted_tests'
//! fake queue-mode codex agents; the stop is the one seam in `Held::deliver` (`STOP_AFTER_RECORD`) or the
//! Nth flip (`delivery::STOP_AT_FLIP`), the restart the start's own recovery (`Rig::restart`). The replier is `dev`;
//! what its pane shows is checked, since a notice typed into it would open a turn in an agent that just ended one.

use super::super::posted_tests::Rig;
use super::*;
use crate::projects::{delivery, telemetry};
use crate::tmux::test_support::{GlobalSocket, PrivateTmux};

/// `dev`'s final reply `body` to `reply_to`, through the production poster's own function; an end that owes nothing
/// (`end`), so the discharge is a no-op and the row's id is the reply's.
fn reply(rig: &Rig, end: Option<i64>, body: &str, reply_to: &[&str]) -> Result<(), String> {
    let to: Vec<String> = reply_to.iter().map(|s| s.to_string()).collect();
    crate::server::post_final_for_test(&rig.session, "dev", end, body, &to, |_, _| {})
}

fn call(rig: &Rig, method: &str, mut p: serde_json::Value) -> Result<serde_json::Value, String> {
    p["session"] = rig.session.clone().into();
    let r = handle_hub_request(&super::super::super::test_util::req(method, p), None);
    match r.error {
        Some(e) => Err(e.message),
        None => Ok(r.result.unwrap()),
    }
}

/// Every line `agent` submitted that starts with `[tmm` (a typed chat line or a notice), its stamp cut.
fn submitted(rig: &Rig, agent: &str, marker: &str) -> Vec<String> {
    rig.submits(agent, marker);
    rig.screen(agent)
        .lines()
        .filter_map(|l| l.trim_end().strip_prefix("SUBMIT:"))
        .filter(|l| l.contains(marker))
        .map(|l| match l.strip_prefix("[tmm chat ").and_then(|r| r.split_once("] ")) {
            Some((_, rest)) => format!("[tmm chat] {rest}"),
            None => l.to_string(),
        })
        .collect()
}

/// The room's `[tmm]` lines that hold `needle`.
fn tmm_lines(rig: &Rig, needle: &str) -> Vec<String> {
    rig.bodies().into_iter().filter(|b| b.starts_with("[tmm]") && b.contains(needle)).collect()
}

/// (r1, the half this ticket holds) The stop after the reply's transaction: the requester's line is a held row of
/// that transaction, carrying the reply row's id; nothing typed before the stop; the restart types it once. Red on
/// 3efd1591: no row stood between the reply and its typing (#267 note 4: typed 0).
#[test]
fn a_stop_after_a_final_replys_transaction_types_its_return_once_after_the_restart() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r271-stop");
    let rig = Rig::start(&server, "rstop", &[("lead", None), ("dev", None)]);
    STOP_AFTER_RECORD.with(|s| s.set(true));
    let in_store = crate::tmux::CALLS_IN_STORE.load(std::sync::atomic::Ordering::SeqCst);
    reply(&rig, Some(910_001), "RET-271", &["lead", "human"]).unwrap();
    assert_eq!(crate::tmux::CALLS_IN_STORE.load(std::sync::atomic::Ordering::SeqCst), in_store, "no tmux command while the reply held the store");
    let id = crate::projects::delivery::reply_id(910_001);
    assert_eq!(rig.held("lead").iter().map(|r| r.msg_id.as_str()).collect::<Vec<_>>(), [id.as_str()], "lead's return, from the reply's own transaction");
    assert_eq!(rig.submits("lead", "RET-271"), 0, "nothing typed before the stop");
    rig.restart();
    rig.restart();
    assert_eq!(submitted(&rig, "lead", "RET-271"), ["[tmm chat] dev: [reply] RET-271"], "typed once, main's line");
    rig.echo("lead");
    rig.sweep();
    assert_eq!(rig.reports("lead"), 0, "{:?}", rig.bodies());
}

/// (r4, r7, r8) Quiet on a miss, for an end's reply and for the notice arm: a requester stopped (declared, no pane) or
/// unknown holds no row and is said nowhere (no `[tmm] offline` line, nothing typed into the replier); the live one
/// is typed once; a reply to the person alone holds nothing.
#[test]
fn a_return_to_a_requester_not_reached_is_quiet_and_a_reply_to_the_person_holds_nothing() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r271-quiet");
    let rig = Rig::start(&server, "rquiet", &[("lead", None), ("dev", None)]);
    // `gone`: declared by its home, no window (a stopped agent).
    let home = rig.ws.join(".tmm/agents/gone");
    std::fs::create_dir_all(&home).unwrap();
    crate::projects::spawn::LaunchRecipe { backend: "codex", env: &[], cmd: "x", spawned_by: "", team: None, agent_def: "", member: "", from_member: "", input_mode: "queue" }.write(&home).unwrap();
    for (end, marker) in [(Some(910_002), "QEND-271"), (None, "QNOTE-271")] {
        reply(&rig, end, marker, &["lead", "gone", "ghost", "human"]).unwrap();
        assert_eq!(submitted(&rig, "lead", marker), [format!("[tmm chat] dev: [reply] {marker}")], "{marker}: the live requester, once");
        assert!(tmm_lines(&rig, "offline").is_empty(), "{marker}: no offline line: {:?}", rig.bodies());
        assert!(submitted(&rig, "dev", "[tmm").is_empty(), "{marker}: nothing typed into the replier");
        assert!(rig.held("gone").is_empty() && rig.pending("gone").is_empty(), "{marker}: no row for a stopped requester");
    }
    reply(&rig, Some(910_003), "PERSON-271", &["human"]).unwrap();
    assert!(["lead", "dev"].iter().all(|a| rig.held(a).is_empty() && rig.submits(a, "PERSON-271") == 0), "a reply to the person alone holds nothing");
}

/// (r5) A return typed and stopped before its keys (its flip, then nothing): the sweep says it ONCE in the room, naming
/// the replier's message, and types NO notice into the replier for it. A return is known by its row's id (ruling
/// 271-3 (2)), never by text: an agent's own post whose body begins with `[reply]`, stopped the same way, is an
/// ordinary message, reported in the room AND its sender told, as on main.
#[test]
fn an_unconfirmed_return_is_said_in_the_room_and_its_replier_is_not_told_for_it() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r271-unconf");
    let rig = Rig::start(&server, "runconf", &[("lead", None), ("dev", None)]);
    delivery::STOP_AT_FLIP.with(|s| s.set(1));
    reply(&rig, Some(910_004), "UNC-271", &["lead"]).unwrap();
    delivery::STOP_AT_FLIP.with(|s| s.set(1));
    rig.post(serde_json::json!({ "from": "dev", "body": "[reply] SHAPED-271 @lead" }));
    assert_eq!((rig.submits("lead", "UNC-271"), rig.submits("lead", "SHAPED-271"), rig.pending("lead").len()), (0, 0, 2), "both typed rows, nothing in the pane");
    rig.restart();
    rig.sweep();
    rig.sweep();
    let lines = tmm_lines(&rig, "unconfirmed lead");
    assert_eq!(lines.len(), 2, "one room line per row: {:?}", rig.bodies());
    assert!(lines.iter().all(|l| l.contains("dev's message")), "each names dev's message: {lines:?}");
    assert_eq!(notices_in(&rig, "dev"), 1, "dev is told ONCE, for its ordinary post, never for its return: {:?}", rig.screen("dev"));
    assert_eq!((rig.submits("lead", "UNC-271"), rig.submits("lead", "SHAPED-271")), (0, 0), "never typed again");
}

/// (r6) A held return retired (#219: its requester's lifetime ended while it waited) beside an ordinary held line:
/// ONE room line naming both messages; the ordinary line's sender (zed) told, the replier not.
#[test]
fn a_retired_return_is_said_in_the_room_and_its_replier_is_not_told() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r271-retire");
    let rig = Rig::start(&server, "rretire", &[("lead", None), ("zed", None), ("dev", None)]);
    telemetry::record_prompt(&rig.session, "lead", "[tmm chat 2026-12-11 13:00] human: @lead a long task");
    assert!(telemetry::turn_busy(&rig.session, "lead"), "lead's turn runs");
    // The control: an ordinary line from zed, held too; the retire's notices run on their own thread, one sender after
    // another in name order, and zed sorts after dev: zed's notice is the fact that dev's turn came.
    rig.post(serde_json::json!({ "from": "zed", "body": "@lead HELDORD-271" }));
    reply(&rig, Some(910_005), "RETIRE-271", &["lead"]).unwrap();
    let rows = rig.held("lead");
    assert_eq!(rows.len(), 2, "both held for the busy requester");
    delivery::undelivered::retire(&rig.session, "lead", &rows, delivery::undelivered::WINDOW_CLOSED);
    crate::test_wait::until_saying("zed's notice", std::time::Duration::from_secs(10), || notices_seen(&rig, "zed") == 1, || rig.screen("zed"));
    let lines = tmm_lines(&rig, "not delivered to lead");
    assert_eq!(lines.len(), 1, "{:?}", rig.bodies());
    assert!(lines[0].contains("dev's message") && lines[0].contains("zed's message"), "it names both messages: {lines:?}");
    assert_eq!(notices_in(&rig, "dev"), 0, "no notice in the replier's pane: {:?}", rig.screen("dev"));
}

/// All or none: the return's held row cannot be stored, so the reply's row (and an end's discharge) rolls back with
/// it: the post is an error, the room holds no reply, nothing is typed; once the store takes rows the retry posts
/// once and types once.
#[test]
fn a_reply_whose_held_row_cannot_be_stored_stores_nothing_and_its_retry_types_once() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r271-fail");
    let rig = Rig::start(&server, "rfail", &[("lead", None), ("dev", None)]);
    crate::projects::restore_hold::with_store_for_test(|s| s.exec_test_sql("CREATE TEMP TRIGGER no_held_rows_271 BEFORE INSERT ON deliveries WHEN NEW.held = 1 BEGIN SELECT RAISE(ABORT, 'the held row cannot be stored'); END;")).unwrap();
    let out = reply(&rig, Some(910_006), "FAIL-271", &["lead"]);
    crate::projects::restore_hold::with_store_for_test(|s| s.exec_test_sql("DROP TRIGGER IF EXISTS no_held_rows_271;")).unwrap();
    assert!(out.is_err(), "{out:?}");
    assert!(!rig.bodies().iter().any(|b| b == "FAIL-271"), "no reply row");
    assert_eq!(rig.submits("lead", "FAIL-271"), 0);
    reply(&rig, Some(910_006), "FAIL-271", &["lead"]).unwrap();
    assert_eq!((rig.bodies().iter().filter(|b| *b == "FAIL-271").count(), rig.submits("lead", "FAIL-271")), (1, 1), "posted once, typed once");
}

/// The durable activity log on for one row (the sweep reads steered events from it), off again on drop.
struct Persisted;
impl Persisted {
    fn now() -> Persisted {
        telemetry::PERSIST_IN_TEST.with(|p| p.set(true));
        Persisted
    }
}
impl Drop for Persisted {
    fn drop(&mut self) {
        telemetry::PERSIST_IN_TEST.with(|p| p.set(false));
    }
}

/// The pane notices `agent` has shown so far (a submitted `[tmm chat …] tmm: …` line); no fence, for a wait's poll.
fn notices_seen(rig: &Rig, agent: &str) -> usize {
    rig.screen(agent).lines().filter(|l| l.trim_end().starts_with("SUBMIT:[tmm chat") && l.contains("] tmm: ")).count()
}

/// The pane notices typed into `agent`, once every write before this call has been read.
fn notices_in(rig: &Rig, agent: &str) -> usize {
    crate::test_wait::fenced_submitted(&rig.target(agent));
    notices_seen(rig, agent)
}

/// Ruling 271-3 (6), validator's control (#271 note 27, measured red on 90bc078e): a return typed into its requester
/// and not yet echoed, then the requester STOPPED (`hub_agent_stop`: a kill's in-flight take). The room names the
/// replier's message, and NOTHING is typed into the replier's pane; the same for the provider notice's arm.
#[test]
fn a_requester_stopped_after_a_typed_return_tells_the_room_and_not_the_replier() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r271-stopnotice");
    for (end, marker) in [(Some(910_011), "KEND-271"), (None, "KNOTE-271")] {
        let rig = Rig::start(&server, &format!("rkill{}", end.is_some()), &[("lead", None), ("zed", None), ("dev", None)]);
        // The control: an ordinary line from zed, unechoed too. The kill's notices are typed on their own thread, one
        // sender after another in name order; zed sorts after dev, so zed's notice is the fact that dev's turn came.
        rig.post(serde_json::json!({ "from": "zed", "body": "@lead BOBLINE-271" }));
        reply(&rig, end, marker, &["lead"]).unwrap();
        assert_eq!((rig.submits("lead", marker), rig.pending("lead").len()), (1, 2), "{marker}: both typed, not yet echoed");
        call(&rig, "hub_agent_stop", serde_json::json!({ "agent": "lead" })).unwrap();
        crate::test_wait::until_saying(&format!("{marker}: zed's notice"), std::time::Duration::from_secs(10), || notices_seen(&rig, "zed") == 1, || rig.screen("zed"));
        let lines = tmm_lines(&rig, "dev");
        assert_eq!(lines.len(), 1, "{marker}: one room line, naming the replier's message too: {:?}", rig.bodies());
        assert_eq!(notices_in(&rig, "dev"), 0, "{marker}: nothing typed into the replier: {:?}", rig.screen("dev"));
    }
}

/// Ruling 271-3 (6), validator's second control: a return steered in BEHIND an ordinary line (the requester runs steer
/// and the ordinary line is still in flight, unechoed: #442). The sweep's one report names both; the ordinary
/// line's sender is told in its pane, the replier is not.
#[test]
fn a_return_steered_behind_an_ordinary_line_tells_that_lines_sender_and_not_the_replier() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r271-steered");
    // The sweep reads the steered events from the durable log (#442), as a gateway does.
    let _log = Persisted::now();
    let rig = Rig::start_as(&server, "rsteer", &[("lead", None), ("bob", None), ("dev", None)], "codex", "steer");
    rig.post(serde_json::json!({ "from": "bob", "body": "@lead ORD-271" }));
    assert_eq!((rig.submits("lead", "ORD-271"), rig.pending("lead").len()), (1, 1), "the ordinary line typed, unechoed");
    reply(&rig, Some(910_012), "STEER-271", &["lead"]).unwrap();
    assert_eq!(rig.submits("lead", "STEER-271"), 1, "the return steered in behind the unechoed line (#442)");
    rig.sweep();
    let lines = tmm_lines(&rig, "unconfirmed lead");
    assert_eq!(lines.len(), 1, "one report for the group: {:?}", rig.bodies());
    assert!(lines[0].contains("bob's message") && lines[0].contains("followed it into the same prompt: dev "), "it names both: {lines:?}");
    assert_eq!((notices_in(&rig, "bob"), notices_in(&rig, "dev")), (1, 0), "bob told, the replier not");
}

/// Board #275 (ruling 275-1; the limit ruling 271-3 (4) named, measured on main by validator, #271 note 36): a return
/// the sweep reported is NOT named again when its requester is then stopped: one room line naming it. The mirror and
/// the positive control: zed's line typed AFTER the sweep is unreported, so the stop names it once and tells zed; the
/// stop's notices run on their own thread in name order, so zed's second notice is the fact that dev's turn came.
#[test]
fn a_return_reported_by_the_sweep_is_named_once_when_its_requester_is_stopped_and_the_replier_is_never_told() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r275-once");
    let rig = Rig::start(&server, "ronce", &[("lead", None), ("dev", None), ("zed", None)]);
    rig.post(serde_json::json!({ "from": "zed", "body": "@lead ZEDLINE-275" }));
    reply(&rig, Some(910_013), "ONCE-275", &["lead"]).unwrap();
    assert_eq!(rig.submits("lead", "ONCE-275"), 1);
    rig.sweep();
    assert_eq!(tmm_lines(&rig, "dev's message").len(), 1, "the sweep's line: {:?}", rig.bodies());
    rig.post(serde_json::json!({ "from": "zed", "body": "@lead ZEDLATE-275" }));
    assert_eq!(rig.submits("lead", "ZEDLATE-275"), 1, "typed after the sweep, unreported");
    call(&rig, "hub_agent_stop", serde_json::json!({ "agent": "lead" })).unwrap();
    crate::test_wait::until_saying("zed's two notices", std::time::Duration::from_secs(10), || notices_seen(&rig, "zed") == 2, || rig.screen("zed"));
    assert_eq!(tmm_lines(&rig, "dev's message").len(), 1, "named once, by the sweep: {:?}", rig.bodies());
    let stopped = tmm_lines(&rig, "stopped mid-turn");
    assert_eq!((stopped.len(), stopped.first().map(|l| l.matches("zed's message").count())), (1, Some(1)), "the stop names zed's later line once: {stopped:?}");
    assert_eq!((notices_in(&rig, "zed"), notices_in(&rig, "dev")), (2, 0), "zed: the sweep's and the stop's; the replier: none");
}

/// Board #275, validator's control (an ordinary post, #271 note 36): reported by the sweep, then its recipient
/// stopped. Every pending line was reported, so the stop writes NO room line, no feed warn and no notice, retires the
/// row, and answers and says itself as before. The positive control: zed's unreported line to dev, dev stopped, is
/// named and zed told for it. (A pane shows a typed `@` as `＠`, so the screen is matched without it.)
#[test]
fn a_stop_whose_every_line_was_reported_says_nothing_more_and_retires_them() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r275-nothing");
    let rig = Rig::start(&server, "rnothing", &[("lead", None), ("dev", None), ("zed", None)]);
    rig.post(serde_json::json!({ "from": "zed", "body": "@lead ORDLINE-275" }));
    assert_eq!(rig.submits("lead", "ORDLINE-275"), 1);
    rig.sweep();
    assert_eq!(tmm_lines(&rig, "zed's message").len(), 1, "the sweep's line: {:?}", rig.bodies());
    let answer = call(&rig, "hub_agent_stop", serde_json::json!({ "agent": "lead" })).unwrap();
    assert_eq!(answer, serde_json::json!({ "stopped": "lead" }), "the answer, as before");
    assert!(rig.bodies().iter().any(|b| b == "[tmm] stopped lead"), "the room's stop line, as before");
    assert_eq!((tmm_lines(&rig, "unconfirmed lead — stopped").len(), rig.pending("lead").len()), (0, 0), "no second line, the row retired: {:?}", rig.bodies());
    let warned = telemetry::recent_events(&rig.session, 0).into_iter().filter(|e| e.window == "lead" && e.text.starts_with("may be lost")).count();
    assert_eq!(warned, 0, "no feed warn");
    rig.post(serde_json::json!({ "from": "zed", "body": "@dev CONTROL-275" }));
    assert_eq!(rig.submits("dev", "CONTROL-275"), 1);
    call(&rig, "hub_agent_stop", serde_json::json!({ "agent": "dev" })).unwrap();
    crate::test_wait::until_saying("zed's notice for dev", std::time::Duration::from_secs(10), || rig.screen("zed").contains("dev may be lost"), || rig.screen("zed"));
    assert_eq!(tmm_lines(&rig, "unconfirmed dev — stopped").len(), 1, "the control is named: {:?}", rig.bodies());
    let told = notices_in(&rig, "zed");
    let screen = rig.screen("zed");
    assert_eq!((screen.matches("lead may be lost").count(), told), (0, 2), "zed: the sweep's and dev's stop's: {screen}");
}

/// Ruling 271-3 (3), 271-4 (c) (the reviewer's P2, confirmed by validator): a final reply's requesters are EXACT agent
/// names. An edge element that reads as routing syntax elsewhere reaches nobody, as the old door, which asked for a
/// window of that exact name: the word for everyone (any case) and a team's name give a held-row count of ZERO for
/// every agent and nothing typed; a label still reaches its agent once (the old door resolved labels too).
#[test]
fn a_returns_requesters_are_exact_names_never_an_expansion() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r271-exact");
    let rig = Rig::start(&server, "rexact", &[("lead", Some("t271")), ("dev", None), ("zed", None)]);
    call(&rig, "hub_agent_rename", serde_json::json!({ "agent": "zed", "label": "zlab" })).unwrap();
    let agents = ["lead", "dev", "zed"];
    for (n, word) in ["all", "ALL", "t271"].iter().enumerate() {
        let marker = format!("EXACT{n}-271");
        reply(&rig, Some(910_020 + n as i64), &marker, &[word]).unwrap();
        let rows: usize = agents.iter().map(|a| rig.held(a).len() + rig.pending(a).len()).sum();
        let typed: usize = agents.iter().map(|a| rig.submits(a, &marker)).sum();
        assert_eq!((rows, typed), (0, 0), "{word}: no row for any agent, nothing typed");
    }
    reply(&rig, Some(910_030), "LABEL-271", &["zlab"]).unwrap();
    assert_eq!(agents.map(|a| rig.submits(a, "LABEL-271")), [0, 0, 1], "a label reaches its agent once");
}

/// The production poster's function, as `HubRoomPoster` calls it; `stop` makes it a gateway that stops right after the
/// reply's transaction (the Stop is then not accepted: its envelope stays in the inbox).
struct Poster {
    stop: bool,
}
impl crate::agent_notifications::RoomPoster for Poster {
    fn post_final(&self, session: &str, agent: &str, end: Option<i64>, body: &str, reply_to: &[String]) -> Result<(), String> {
        crate::server::post_final_for_test(session, agent, end, body, reply_to, |_, _| {})?;
        if self.stop {
            return Err("test: the gateway stopped after the reply's transaction".into());
        }
        Ok(())
    }
}

/// `dev`'s hook inbox in `rig` (the real consumer, the durable log on): lead asks dev, then dev's Stop ends the turn.
struct Hooks {
    root: std::path::PathBuf,
    pane: String,
    n: std::cell::Cell<u32>,
    _log: Persisted,
}
impl Hooks {
    fn on(rig: &Rig) -> Hooks {
        let log = Persisted::now();
        let root = crate::config::test_scratch("r271-hooks");
        let target = crate::tmux::find_window_by_name(&rig.session, "dev").expect("dev's pane");
        let pane = crate::tmux::pane_format(&target, "#{pane_id}").expect("its id");
        Hooks { root, pane, n: std::cell::Cell::new(0), _log: log }
    }
    fn hub(&self, poster: Poster) -> crate::agent_notifications::AgentNotificationHub {
        let hub = crate::agent_notifications::AgentNotificationHub::load_at(self.root.clone());
        hub.set_room_poster(std::sync::Arc::new(poster));
        hub
    }
    fn write(&self, payload: serde_json::Value) {
        self.n.set(self.n.get() + 1);
        let env = serde_json::json!({ "backend": "claude", "pane_id": self.pane, "payload": payload });
        std::fs::write(self.root.join("inbox").join(format!("{}-ev.json", self.n.get())), serde_json::to_vec(&env).unwrap()).unwrap();
    }
    fn ask_then_stop(&self, hub: &crate::agent_notifications::AgentNotificationHub, reply: &str) {
        self.write(serde_json::json!({ "hook_event_name": "UserPromptSubmit", "prompt": "[tmm chat 2026-12-11 15:40] lead: @dev a task", "session_id": "c1" }));
        hub.consume_inbox();
        self.write(serde_json::json!({ "hook_event_name": "Stop", "last_assistant_message": reply, "session_id": "c1" }));
        hub.consume_inbox();
    }
    fn kept(&self) -> usize {
        std::fs::read_dir(self.root.join("inbox")).unwrap().count()
    }
}
impl Drop for Hooks {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// The dev rows of the room holding `body`, by their recipients.
fn reply_rows(rig: &Rig, body: &str) -> Vec<serde_json::Value> {
    crate::projects::rooms::history_page(&rig.room, None, 200)["messages"].as_array().unwrap().iter().filter(|m| m["from"] == "dev" && m["body"] == body).map(|m| m["to"].clone()).collect()
}

/// All or none, on the real end edge (ruling 271-3 (5)(a), validator's note 24): the return's held row cannot be
/// stored, so the Stop's post fails whole: no reply row, the END STILL OWES its reply, the Stop is KEPT in the inbox.
/// With the store taking rows again the next pass posts once, and the requester's pane submits it once.
#[test]
fn a_reply_whose_held_row_cannot_be_stored_leaves_its_end_owing_and_its_stop_kept() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r271-owing");
    let rig = Rig::start_as(&server, "rowing", &[("lead", None), ("dev", None)], "claude", "");
    let hooks = Hooks::on(&rig);
    let hub = hooks.hub(Poster { stop: false });
    crate::projects::restore_hold::with_store_for_test(|s| s.exec_test_sql("CREATE TEMP TRIGGER no_held_rows_271b BEFORE INSERT ON deliveries WHEN NEW.held = 1 BEGIN SELECT RAISE(ABORT, 'the held row cannot be stored'); END;")).unwrap();
    hooks.ask_then_stop(&hub, "OWING-271");
    let end = telemetry::end_row(&rig.session, "dev").expect("the end is recorded");
    let via = crate::projects::restore_hold::with_store_for_test(|s| s.activity_via(end)).unwrap();
    crate::projects::restore_hold::with_store_for_test(|s| s.exec_test_sql("DROP TRIGGER IF EXISTS no_held_rows_271b;")).unwrap();
    assert_eq!((reply_rows(&rig, "OWING-271").len(), via.as_deref(), hooks.kept()), (0, Some(telemetry::OWES_REPLY), 1), "no reply row, the end owes, the Stop kept");
    assert_eq!(rig.submits("lead", "OWING-271"), 0);
    hub.consume_inbox();
    assert_eq!((reply_rows(&rig, "OWING-271").len(), hooks.kept()), (1, 0), "posted once, the Stop accepted");
    crate::test_wait::until_saying("lead submits the return", std::time::Duration::from_secs(10), || rig.submits("lead", "OWING-271") == 1, || rig.screen("lead"));
    assert_eq!(rig.submits("lead", "OWING-271"), 1, "typed once");
}

/// The named limit, read from the REQUESTER'S PANE (ruling 271-3 (5)(b), validator's note 25): a gateway that stops
/// right after the reply's transaction, before the Stop is accepted. The restart's flush types the return into lead
/// ONCE; the replayed Stop then posts the reply once more, to nobody (#273), and lead's pane still holds it once.
#[test]
fn a_stop_after_the_replys_transaction_types_the_return_once_and_the_replay_posts_it_to_nobody() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r271-limit");
    let rig = Rig::start_as(&server, "rlimit", &[("lead", None), ("dev", None)], "claude", "");
    let hooks = Hooks::on(&rig);
    STOP_AFTER_RECORD.with(|s| s.set(true));
    hooks.ask_then_stop(&hooks.hub(Poster { stop: true }), "LIMIT-271");
    assert_eq!((reply_rows(&rig, "LIMIT-271"), hooks.kept(), rig.submits("lead", "LIMIT-271")), (vec![serde_json::json!(["lead"])], 1, 0), "recorded, the Stop kept, nothing typed");
    rig.restart();
    let hub = hooks.hub(Poster { stop: false });
    hub.consume_inbox();
    assert_eq!(reply_rows(&rig, "LIMIT-271"), vec![serde_json::json!(["lead"]), serde_json::json!([])], "the replay's row is to nobody");
    assert_eq!((hooks.kept(), rig.submits("lead", "LIMIT-271")), (0, 1), "the Stop accepted; lead's pane holds the return once");
}
