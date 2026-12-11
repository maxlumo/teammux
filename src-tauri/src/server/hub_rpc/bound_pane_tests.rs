//! Board #422 round 3: a released slot is typed only into its bound pane, by every input branch. Moved whole out of
//! hub_rpc.rs's test module (board #263: that file does not grow, and this row gained an assertion).
use super::super::test_util::req;
use super::tests::Cleanup;
use super::*;

/// Board #422 round 3, H2 review P1-D residuals: a slot a restore
/// RELEASED is bound to that generation's own pane, in the ONE send door
/// every input branch takes — a hub @mention (delivery) and a verbatim
/// `hub_command` alike. In place: both are typed, under the in-server
/// guard, with the text intact. The window swapped for a same-name one:
/// the command is refused, the mention is held, nothing reaches the
/// impostor. Back in place but its pane respawned after the door
/// resolved it (same `%id`, a new process): the guarded write is refused
/// and the new process gets neither the text nor the Enter.
#[test]
fn every_input_branch_types_a_released_slot_only_into_its_bound_pane() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-every_input_br");
    crate::projects::tests::use_test_store();
    let session = format!("tmm-bound-{}", uuid::Uuid::new_v4());
    let ws = crate::config::test_scratch("tmm-bound-ws");
    let home = ws.join(".tmm/agents/lead");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("launch.json"), serde_json::json!({ "backend": "claude", "cmd": "claude", "team": "" }).to_string()).unwrap();
    let created = server.run(&["new-session", "-d", "-s", &session, "-n", "lead", "-c", &ws.to_string_lossy(), "cat"]).is_ok();
    if !created {
        eprintln!("no tmux server — skipping");
        let _ = std::fs::remove_dir_all(&ws);
        return;
    }
    let _cleanup = Cleanup(ws.clone());
    let elsewhere = format!("{session}-elsewhere");
    crate::tmux::run_tmux(&["new-window", "-d", "-t", &format!("={session}:"), "-n", "spare", "cat"]).unwrap();
    crate::projects::adopt(&session, Some("bound-test")).expect("adopt project");
    let id = crate::projects::project_for_session(&session).unwrap().unwrap().id;
    let id2 = id.clone();
    let socket = crate::projects::restore::socket_key();
    let f: Vec<String> = crate::tmux::run_tmux(&["display-message", "-p", "-t", &format!("={session}:lead"), "#{pane_id}\t#{pane_pid}\t#{window_id}\t#{session_id}\t#{pid}\t#{start_time}"])
        .unwrap()
        .trim()
        .split('\t')
        .map(str::to_string)
        .collect();
    let (pane, wid) = (f[0].clone(), f[2].clone());
    let hold = crate::projects::store::Hold {
        socket: socket.clone(),
        project_id: id,
        batch: "b-bound".into(),
        ord: 0,
        slot: "lead".into(),
        launch: uuid::Uuid::new_v4().to_string(),
        stage: crate::projects::store::HoldStage::Released,
        pane: Some(crate::projects::store::HoldPane {
            instance: crate::projects::store::TmuxInstance { socket: socket.clone(), pid: f[4].parse().unwrap(), start_time: f[5].parse().unwrap() },
            session_id: f[3].clone(),
            window_id: wid.clone(),
            pane_id: pane.clone(),
            pane_pid: f[1].parse().unwrap(),
        }),
        since: 1,
        accepted_seq: None,
        not_ready: false,
        reported: false,
        merging: false,
    };
    let batch = crate::projects::store::Batch {
        batch: "b-bound".into(),
        socket: format!("{socket}-unrelated"),
        boot_id: None,
        owner_pid: 0, attempt: 0,
        instance: None,
        source: crate::projects::store::Checkpoint { gen: 0, at: 0, boot_id: None, tmux: None, projects: vec![] },
        closed: None,
        projects: vec![],
    };
    crate::projects::restore_hold::with_store_for_test(|s| s.open_batch(&batch, &[hold], "x")).unwrap();
    let screen = |t: &str| crate::tmux::capture_pane_plain(t, Some(0)).unwrap_or_default();
    let wait_for = |t: &str, text: &str| crate::test_wait::shown(t, text);
    let command = |text: &str| handle_hub_request(&req("hub_command", serde_json::json!({ "session": session, "agent": "lead", "text": text })), None).error.map(|e| e.message).unwrap_or_default();
    let mention = |body: &str| handle_hub_request(&req("hub_post", serde_json::json!({ "session": session, "from": "human", "body": body })), None).typed();
    // In place: both branches are typed under the guard, text intact.
    assert_eq!(command("/goal one #422 $HOME; \"q\""), "");
    wait_for(&pane, "/goal one #422 $HOME; \"q\"");
    mention("@lead in place");
    wait_for(&pane, "in place");
    // A binding that cannot be read writes nothing.
    crate::projects::restore_hold::LIST_FAILS.with(|f| f.set(true));
    let unread = crate::projects::delivery::send_into(&session, "lead", &pane, "four");
    crate::projects::restore_hold::LIST_FAILS.with(|f| f.set(false));
    assert!(unread.is_err());
    crate::test_wait::fenced(&pane);
    assert!(!screen(&pane).contains("four"), "{}", screen(&pane));
    // Nor do holds the store cannot read.
    let launch0 = crate::projects::restore_hold::with_store_for_test(|s| s.project_holds(&socket, &id2)).unwrap().pop().unwrap().launch;
    crate::projects::restore_hold::with_store_for_test(|s| s.corrupt_hold_for_test(&launch0)).unwrap();
    let unread = crate::projects::delivery::send_into(&session, "lead", &pane, "five");
    crate::projects::restore_hold::with_store_for_test(|s| s.exec_test_sql(&format!("UPDATE restore_holds SET stage = 'released' WHERE launch = '{launch0}'"))).unwrap();
    assert!(unread.is_err());
    crate::test_wait::fenced(&pane);
    assert!(!screen(&pane).contains("five"), "{}", screen(&pane));
    // Swapped right before the write (after every check passed): the
    // name-resolved target now leads to a same-name window, and the
    // write still goes to the bound %id, never to the impostor.
    crate::tmux::run_tmux(&["new-session", "-d", "-s", &elsewhere, "cat"]).unwrap();
    let (w2, s2, e2) = (wid.clone(), session.clone(), elsewhere.clone());
    let raced = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let r2 = raced.clone();
    crate::tmux::BEFORE_GUARDED_WRITE.with(|h| {
        *h.borrow_mut() = Some(Box::new(move || {
            crate::tmux::run_tmux(&["move-window", "-s", &w2, "-t", &format!("={e2}:")]).unwrap();
            *r2.lock().unwrap() = crate::tmux::run_tmux(&["new-window", "-d", "-t", &format!("={s2}:"), "-n", "lead", "-P", "-F", "#{pane_id}", "cat"]).unwrap().trim().to_string();
        }))
    });
    let index_target = format!("{session}:{}", crate::tmux::run_tmux(&["display-message", "-p", "-t", &pane, "#{window_index}.#{pane_index}"]).unwrap().trim());
    assert_eq!(crate::projects::delivery::send_into(&session, "lead", &index_target, "/goal raced"), Ok(()));
    wait_for(&pane, "/goal raced");
    crate::test_wait::fenced(&raced.lock().unwrap());
    assert!(!screen(&raced.lock().unwrap()).contains("raced"), "the impostor at the resolved index got nothing");
    crate::tmux::run_tmux(&["kill-pane", "-t", &raced.lock().unwrap()]).unwrap();
    crate::tmux::run_tmux(&["move-window", "-s", &wid, "-t", &format!("={session}:")]).unwrap();
    // Swapped: moved away, a same-name window in its place.
    crate::tmux::run_tmux(&["move-window", "-s", &wid, "-t", &format!("={elsewhere}:")]).unwrap();
    let impostor = crate::tmux::run_tmux(&["new-window", "-d", "-t", &format!("={session}:"), "-n", "lead", "-P", "-F", "#{pane_id}", "cat"]).unwrap().trim().to_string();
    assert!(command("/goal two").contains("lead: restoring, not ready"), "the command is refused");
    mention("@lead while swapped");
    assert_eq!(crate::projects::telemetry::held_rows(&session, "lead").len(), 1, "the mention is held");
    crate::test_wait::fenced(&impostor);
    assert!(!screen(&impostor).contains("two") && !screen(&impostor).contains("while swapped"), "nothing reached the impostor");
    // Back in place. Between the outer checks and the send door's read, a
    // restart of the in-progress restore replaces the generation with an
    // ARMED one: the door's one read refuses, the held line is kept and
    // the pane gets nothing.
    crate::tmux::run_tmux(&["kill-pane", "-t", &impostor]).unwrap();
    crate::tmux::run_tmux(&["move-window", "-s", &wid, "-t", &format!("={session}:")]).unwrap();
    let current = || crate::projects::restore_hold::with_store_for_test(|s| s.project_holds(&socket, &id2)).unwrap().pop().unwrap();
    let released = current();
    let l2 = uuid::Uuid::new_v4().to_string();
    let (rel, l2c) = (released.clone(), l2.clone());
    *crate::projects::restore_hold::BEFORE_SEND_GATE.lock().unwrap() = Some(Box::new(move || {
        assert!(crate::projects::restore_hold::with_store_for_test(|s| s.install_hold(&rel, &l2c, crate::projects::store::HoldStage::Armed, rel.pane.as_ref().unwrap(), 1)).unwrap());
    }));
    crate::projects::delivery::flush(&session, "lead");
    assert_eq!(current().stage, crate::projects::store::HoldStage::Armed, "(the replace happened)");
    assert_eq!(crate::projects::telemetry::held_rows(&session, "lead").len(), 1, "the held line is kept");
    crate::test_wait::fenced(&pane);
    assert!(!screen(&pane).contains("while swapped"), "the armed generation's pane got nothing: {}", screen(&pane));
    // (back to a released generation for the next case)
    let armed = current();
    assert!(crate::projects::restore_hold::with_store_for_test(|s| s.install_hold(&armed, &uuid::Uuid::new_v4().to_string(), crate::projects::store::HoldStage::Released, armed.pane.as_ref().unwrap(), 1)).unwrap());
    // Respawned between the door's resolve and its write. The held line first: a command types it before its own (#263).
    crate::projects::delivery::flush(&session, "lead");
    // Ruling 263-2 (C)(2): the held line is in the pane before the hook is armed.
    wait_for(&pane, "while swapped");
    let p2 = pane.clone();
    crate::tmux::BEFORE_GUARDED_WRITE.with(|h| {
        *h.borrow_mut() = Some(Box::new(move || {
            crate::tmux::run_tmux(&["respawn-pane", "-k", "-t", &p2, "cat"]).unwrap();
        }))
    });
    let err = command("/goal three");
    assert!(err.contains(crate::tmux::BOUND_REFUSED), "{err:?}");
    crate::test_wait::fenced(&pane);
    assert!(!screen(&pane).contains("three"), "the new process got neither the text nor the Enter: {}", screen(&pane));
    // P2: a guarded write's payload is never read as options — a literal
    // `-t`, alone or after a C0 key, is typed as it is.
    let f: Vec<String> = crate::tmux::run_tmux(&["display-message", "-p", "-t", &pane, "#{pane_pid}\t#{pid}\t#{start_time}"]).unwrap().trim().split('\t').map(str::to_string).collect();
    let guard = crate::tmux::WriteGuard { pid: f[1].parse().unwrap(), start_time: f[2].parse().unwrap(), pane_id: pane.clone(), pane_pid: f[0].parse().unwrap() };
    crate::tmux::with_write_guard(Some(guard), || {
        crate::tmux::send_keys(&pane, "P2:", true).unwrap();
        crate::tmux::send_keys(&pane, "-t", true).unwrap();
        crate::tmux::send_keys(&pane, "\x0b-t|", true).unwrap();
    });
    wait_for(&pane, "P2:-t^K-t|");
    assert!(!screen(&pane).contains("-t%"), "{}", screen(&pane));
    let _ = std::fs::remove_dir_all(&ws);
}
