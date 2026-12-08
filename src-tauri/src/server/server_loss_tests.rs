//! Board #211, P1-1 (the reviewer's measurement before the Dashboard door):
//! with NO tmux server, does a lost project's room and Dashboard read answer,
//! and does the restore's own show (the app shell's bar, ruling 211-4) carry
//! the loss with no session? A private server on this test's
//! own socket, killed by that socket, inside the isolated runner.

use super::hub_rpc::handle_hub_request;
use super::test_util::req;
use serde_json::json;

#[test]
fn with_no_server_a_lost_projects_room_and_dashboard_answer_and_the_restore_show_carries_the_loss() {
    use crate::projects::store::{Project, Slot, SlotKind};
    use crate::projects::restore_hold::with_store_for_test as with_store;
    crate::projects::tests::use_test_store();
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "loss-dash");
    let socket = server.socket().to_string();
    *crate::projects::restore::TICK_BOOT.lock().unwrap() = Some("boot-dash".into());
    with_store(|s| s.set_restore_decided(&socket, "boot-dash")).unwrap();
    let ws = crate::config::test_scratch("tmm-loss-dash");
    std::fs::create_dir_all(&ws).unwrap();
    let ws = ws.canonicalize().unwrap().to_string_lossy().to_string();
    let id = format!("dash-{}", &uuid::Uuid::new_v4().simple().to_string()[..6]);
    let project = Project { id: id.clone(), name: id.clone(), path: ws.clone(), icon: None, session: id.clone(), adopted: false, autostart: false, created_at: 1, last_up_at: None, last_seen_at: None, archived: false, room: String::new() };
    with_store(|s| s.insert_project(&project)).unwrap();
    let slot = Slot { id: None, ord: 0, window_name: "sh1".into(), cwd: ws.clone(), kind: SlotKind::Shell, command: None, auto_run: false, agent_session_id: None, first_seen_at: 1, settled_at: Some(2) };
    with_store(|s| s.replace_slots(&id, &[slot])).unwrap();
    server.run(&["new-session", "-d", "-s", &id, "-n", "sh1", "-c", &ws, "/bin/sh"]).unwrap();
    crate::projects::capture::capture_once().unwrap();
    crate::tmux::test_support::destroy_private_server(&socket).unwrap();
    crate::test_wait::until("the server is gone", std::time::Duration::from_secs(10), || {
        crate::tmux::run_tmux_on(Some(&socket), &["list-sessions"]).is_err_and(|e| crate::tmux::session_confirmed_absent(&e))
    });
    crate::projects::capture::capture_once().unwrap();
    let call = |method: &str| {
        let r = handle_hub_request(&req(method, json!({ "session": id })), None);
        match r.error {
            Some(e) => Err(e.message),
            None => Ok(r.result.unwrap_or_default()),
        }
    };
    // The room the ring points at reads from the store: it answers with no server.
    let log = call("hub_log").expect("the lost project's room answers with no server");
    println!("[211-P1-1] hub_log with no server: {} message(s)", log["messages"].as_array().map(|a| a.len()).unwrap_or(0));
    // The Dashboard read: the fold's pane listing is "absent", a real answer.
    let d = call("hub_dashboard").expect("the lost project's Dashboard answers with no server");
    println!("[211-P1-1] hub_dashboard with no server: answered, {} agent(s)", d["agents"].as_array().map(|a| a.len()).unwrap_or(0));
    assert!(d.get("server_loss").is_none(), "one read, one bar: the Dashboard carries no loss (ruling 211-4 (c))");
    let shown = crate::projects::restore_run::restore_rpc("show").unwrap();
    assert_eq!(shown["loss"]["projects"][0]["name"], json!(id), "{shown}");
}
