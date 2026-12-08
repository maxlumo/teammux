//! Board #211 rows. The store rows need no tmux; the server rows run on a
//! `PrivateTmux` socket this test made, inside the isolated runner, and kill
//! only that server (by its own -S socket, or its process by the pid read
//! from that socket).
use super::*;
use crate::projects::store::{Checkpoint, CheckpointProject, CheckpointWindow, Project, Slot, TmuxInstance};
use crate::projects::tests::use_test_store;
use crate::tmux::test_support::{GlobalSocket, PrivateTmux};

fn cp(boot: &str, tmux: Option<u32>, projects: &[&str]) -> Checkpoint {
    Checkpoint {
        gen: 0,
        at: 1_700_000_000,
        boot_id: Some(boot.into()),
        tmux: tmux.map(|pid| TmuxInstance { socket: "s".into(), pid, start_time: 1 }),
        projects: projects
            .iter()
            .map(|id| CheckpointProject { id: id.to_string(), session: id.to_string(), windows: vec![CheckpointWindow { name: "sh1".into(), kind: SlotKind::Shell, managed: false, backend: None, agent_session_id: None }] })
            .collect(),
    }
}

fn tick(socket: &str, c: Checkpoint) -> u64 {
    with_store(|s| s.commit_tick(&[], Some((socket, c)))).unwrap().unwrap()
}

#[test]
fn a_loss_is_the_checkpoints_own_edge_once_per_loss_in_this_boot_only() {
    use_test_store();
    let socket = format!("/loss/{}", uuid::Uuid::new_v4());
    let loss = || with_store(|s| s.loss(&socket)).unwrap();
    let seen = tick(&socket, cp("b", Some(1), &["p"]));
    assert_eq!(loss(), None, "a server seen is no loss");
    tick(&socket, cp("b", None, &[]));
    assert_eq!(loss().map(|l| (l.lost_gen, l.told)), Some((seen, false)), "no server where one was: a loss, named by the last checkpoint that saw it");
    let first = loss();
    tick(&socket, cp("b", None, &[]));
    assert_eq!(loss(), first, "a further empty tick records nothing new");
    with_store(|s| s.clear_loss(&socket)).unwrap();
    // Another instance replacing the one that held projects is a loss too.
    tick(&socket, cp("b", Some(2), &["p"]));
    let seen2 = tick(&socket, cp("b", Some(2), &["p"]));
    tick(&socket, cp("b", Some(3), &[]));
    assert_eq!(loss().map(|l| l.lost_gen), Some(seen2));
    with_store(|s| s.clear_loss(&socket)).unwrap();
    // A server that held no project, and another boot, are not.
    tick(&socket, cp("b", Some(4), &[]));
    tick(&socket, cp("b", None, &[]));
    assert_eq!(loss(), None, "nothing was live");
    tick(&socket, cp("b", Some(5), &["p"]));
    tick(&socket, cp("c", None, &[]));
    assert_eq!(loss(), None, "another boot is the reboot restore's, not this notice");
}

/// A declared project with one settled shell, and its session on `server`.
fn live_project(server: &PrivateTmux, name: &str) -> (String, String) {
    let ws = crate::config::test_scratch(&format!("tmm-loss-{name}"));
    std::fs::create_dir_all(&ws).unwrap();
    let ws = ws.canonicalize().unwrap().to_string_lossy().to_string();
    let id = format!("{name}-{}", &uuid::Uuid::new_v4().simple().to_string()[..6]);
    let project = Project { id: id.clone(), name: id.clone(), path: ws.clone(), icon: None, session: id.clone(), adopted: false, autostart: false, created_at: 1, last_up_at: None, last_seen_at: None, archived: false, room: String::new() };
    with_store(|s| s.insert_project(&project)).unwrap();
    let slot = Slot { id: None, ord: 0, window_name: "sh1".into(), cwd: ws.clone(), kind: SlotKind::Shell, command: None, auto_run: false, agent_session_id: None, first_seen_at: 1, settled_at: Some(2) };
    with_store(|s| s.replace_slots(&id, &[slot])).unwrap();
    server.run(&["new-session", "-d", "-s", &id, "-n", "sh1", "-c", &ws, "/bin/sh"]).unwrap();
    (id.clone(), format!("proj:{id}"))
}

fn msgs(room: &str) -> Vec<(String, String)> {
    let (m, _, _) = with_store(|s| s.hub_page(room, None, 100)).unwrap();
    m.into_iter().map(|m| (m.body.clone(), crate::projects::rooms::news_kind(&m.sender, &m.kind, &m.body).as_str().to_string())).collect()
}

fn decide(socket: &str) {
    *crate::projects::restore::TICK_BOOT.lock().unwrap() = Some("boot-loss".into());
    with_store(|s| s.set_restore_decided(socket, "boot-loss")).unwrap();
}

/// The likelier real loss (#438's OOM): the server PROCESS killed, its pid
/// read from the test's own socket.
fn kill_process(server: &PrivateTmux) {
    let pid: i32 = server.run(&["display", "-p", "#{pid}"]).unwrap().trim().parse().unwrap();
    // SAFETY: a pid this test's own server reported, inside the isolated runner.
    assert_eq!(unsafe { libc::kill(pid, libc::SIGKILL) }, 0);
    crate::test_wait::until("the killed server is gone", std::time::Duration::from_secs(10), || {
        crate::tmux::run_tmux_on(Some(server.socket()), &["list-sessions"]).is_err_and(|e| crate::tmux::session_confirmed_absent(&e))
    });
}

#[test]
fn a_killed_server_rings_once_naming_every_lost_project_and_each_room_keeps_a_record() {
    use_test_store();
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "loss-kill");
    let socket = server.socket().to_string();
    decide(&socket);
    let (a, room_a) = live_project(&server, "alpha");
    let (b, room_b) = live_project(&server, "beta");
    crate::projects::capture::capture_once().unwrap();
    assert_eq!(with_store(|s| s.loss(&socket)).unwrap(), None);
    kill_process(&server);
    crate::projects::capture::capture_once().unwrap();
    let (ma, mb) = (msgs(&room_a), msgs(&room_b));
    assert_eq!(ma.len(), 1, "{ma:?}");
    assert_eq!(ma[0].1, "alert", "ONE ringing line: {ma:?}");
    assert!(ma[0].0.contains(&a) && ma[0].0.contains(&b) && ma[0].0.contains("tmm project restore --run"), "{ma:?}");
    assert_eq!(mb.len(), 1, "{mb:?}");
    assert_eq!(mb[0].1, "none", "the other room keeps a record that does not ring: {mb:?}");
    // P2-4: facts and the person's act, never an imperative addressed to a reader.
    assert!(ma[0].0.contains("nothing is restored until a person asks"), "{ma:?}");
    // It names the doors that exist (validator-2 on 7eb4924b: the Dashboard door was removed): the bar and the CLI.
    assert!(ma[0].0.contains("Restore on the app's notice bar") && !ma[0].0.contains("Dashboard"), "{ma:?}");
    assert!(with_store(|s| s.loss(&socket)).unwrap().unwrap().told);
    crate::projects::capture::capture_once().unwrap();
    assert_eq!((msgs(&room_a).len(), msgs(&room_b).len()), (1, 1), "told once");
    // `tmm project restore` (show) says the loss stands; dismiss clears the notice and keeps the evidence.
    let shown = crate::projects::restore_run::restore_rpc("show").unwrap();
    assert_eq!(shown["loss"]["projects"].as_array().unwrap().len(), 2, "{shown}");
    let d = crate::projects::restore_run::restore_rpc("dismiss").unwrap();
    assert_eq!(d["dismissed"], true);
    assert_eq!(d["loss"]["dismissed"], true, "dismissed and still standing: {d}");
    assert!(crate::projects::restore_run::restore_rpc("loss").unwrap()["loss"].is_null(), "no bar");
    assert_eq!(crate::projects::restore_run::restore_rpc("dismiss").unwrap()["dismissed"], false);
}

#[test]
fn a_persons_own_down_of_the_last_project_gives_no_notice() {
    use_test_store();
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "loss-down");
    let socket = server.socket().to_string();
    decide(&socket);
    let (a, room) = live_project(&server, "solo");
    crate::projects::capture::capture_once().unwrap();
    crate::projects::projects::down(&a).unwrap();
    crate::test_wait::until("tmux exits with its last session", std::time::Duration::from_secs(10), || {
        crate::tmux::run_tmux_on(Some(&socket), &["list-sessions"]).is_err_and(|e| crate::tmux::session_confirmed_absent(&e))
    });
    crate::projects::capture::capture_once().unwrap();
    assert!(msgs(&room).iter().all(|(body, _)| !body.contains("lost at")), "{:?}", msgs(&room));
    assert_eq!(with_store(|s| s.loss(&socket)).unwrap(), None, "nothing to tell: no standing loss, no banner");
}

#[test]
fn a_loss_recorded_but_not_told_is_told_by_the_next_tick_and_never_twice() {
    use_test_store();
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "loss-death");
    let socket = server.socket().to_string();
    decide(&socket);
    let (_a, room) = live_project(&server, "gamma");
    crate::projects::capture::capture_once().unwrap();
    crate::tmux::test_support::destroy_private_server(&socket).unwrap();
    // The gateway died after the tick's commit and before the lines: only the record exists.
    let gen = with_store(|s| s.checkpoint(&socket)).unwrap().unwrap().gen;
    let mut empty = with_store(|s| s.checkpoint(&socket)).unwrap().unwrap();
    empty.tmux = None;
    empty.projects.clear();
    empty.at = 1_700_000_100;
    with_store(|s| s.commit_tick(&[], Some((&socket, empty)))).unwrap();
    assert_eq!(with_store(|s| s.loss(&socket)).unwrap().map(|l| (l.lost_gen, l.told)), Some((gen, false)));
    assert!(msgs(&room).is_empty());
    tell_if_due(&socket);
    tell_if_due(&socket);
    assert_eq!(msgs(&room).len(), 1, "{:?}", msgs(&room));
}

#[test]
fn a_restore_run_clears_the_loss_and_a_second_run_after_it_makes_nothing_new() {
    use_test_store();
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "loss-run");
    let socket = server.socket().to_string();
    decide(&socket);
    let (a, _room) = live_project(&server, "delta");
    crate::projects::capture::capture_once().unwrap();
    kill_process(&server);
    crate::projects::capture::capture_once().unwrap();
    assert!(with_store(|s| s.loss(&socket)).unwrap().is_some());
    let run_now = || {
        *crate::projects::restore_run::SPAWN_HOOK.lock().unwrap() = Some(Box::new(|i, s| {
            crate::projects::restore_run::continue_schedule(i, s);
        }));
        crate::projects::restore_run::restore_rpc("run").unwrap()
    };
    run_now();
    assert_eq!(with_store(|s| s.loss(&socket)).unwrap(), None, "the person acted");
    let windows = || server.run(&["list-windows", "-t", &format!("={a}:"), "-F", "#{window_name}"]).unwrap_or_default();
    let after_first = windows();
    assert!(after_first.lines().any(|w| w == "sh1"), "restored: {after_first:?}");
    run_now();
    assert_eq!(windows(), after_first, "a second --run after a completed one makes nothing new");
}

/// Ruling 211-7: while a loss stands, what was lost stays known whatever server appears, and
/// Restore brings back what is still down and leaves what is up alone.
fn lost_two<'g>(scope: &'g GlobalSocket, tag: &str) -> (PrivateTmux<'g>, String, String, String) {
    let server = PrivateTmux::start(scope, tag);
    let socket = server.socket().to_string();
    decide(&socket);
    let (a, _) = live_project(&server, "alpha");
    let (b, _) = live_project(&server, "beta");
    crate::projects::capture::capture_once().unwrap();
    kill_process(&server);
    crate::projects::capture::capture_once().unwrap();
    (server, socket, a, b)
}

fn shown_names() -> Vec<String> {
    let shown = crate::projects::restore_run::restore_rpc("show").unwrap();
    shown["loss"]["projects"].as_array().map(|a| a.iter().map(|p| p["name"].as_str().unwrap().to_string()).collect()).unwrap_or_default()
}

fn run_now() {
    *crate::projects::restore_run::SPAWN_HOOK.lock().unwrap() = Some(Box::new(|i, s| { crate::projects::restore_run::continue_schedule(i, s); }));
    crate::projects::restore_run::restore_rpc("run").unwrap();
}

fn windows_of(server: &PrivateTmux, session: &str) -> String {
    server.run(&["list-windows", "-t", &format!("={session}:"), "-F", "#{window_name}"]).unwrap_or_default()
}

#[test]
fn a_bare_server_after_the_loss_keeps_what_was_lost_and_restore_brings_both_back() {
    use_test_store();
    let scope = GlobalSocket::hold();
    let (server, _socket, a, b) = lost_two(&scope, "loss-bare");
    // A person types `tmux`: a new server on the same socket, holding none of the projects.
    server.run(&["new-session", "-d", "-s", "bare", "/bin/sh"]).unwrap();
    crate::projects::capture::capture_once().unwrap();
    let mut want = vec![a.clone(), b.clone()];
    want.sort();
    assert_eq!(shown_names(), want, "the loss still names both");
    run_now();
    assert!(windows_of(&server, &a).contains("sh1") && windows_of(&server, &b).contains("sh1"), "both back");
}

#[test]
fn an_up_of_one_lost_project_leaves_the_other_known_and_restore_brings_only_it() {
    use_test_store();
    let scope = GlobalSocket::hold();
    let (server, socket, a, b) = lost_two(&scope, "loss-up");
    crate::projects::projects::up(&a).unwrap();
    crate::projects::capture::capture_once().unwrap();
    assert_eq!(shown_names(), vec![b.clone()], "the other one is still lost and named");
    let before = windows_of(&server, &a);
    run_now();
    assert!(windows_of(&server, &b).contains("sh1"), "the one still down came back");
    assert_eq!(windows_of(&server, &a), before, "the one already up is left alone");
    assert_eq!(with_store(|s| s.loss(&socket)).unwrap(), None);
}

#[test]
fn the_notice_ends_when_nothing_lost_is_still_down() {
    use_test_store();
    let scope = GlobalSocket::hold();
    let (_server, socket, a, b) = lost_two(&scope, "loss-allup");
    crate::projects::projects::up(&a).unwrap();
    crate::projects::projects::up(&b).unwrap();
    crate::projects::capture::capture_once().unwrap();
    assert_eq!(with_store(|s| s.loss(&socket)).unwrap(), None, "each brought back by its own up: no standing loss, no bar");
}

#[test]
fn a_kill_and_a_new_server_between_two_ticks_is_told() {
    use_test_store();
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "loss-swap");
    let socket = server.socket().to_string();
    decide(&socket);
    let (a, room) = live_project(&server, "alpha");
    crate::projects::capture::capture_once().unwrap();
    kill_process(&server);
    server.run(&["new-session", "-d", "-s", "bare", "/bin/sh"]).unwrap();
    crate::projects::capture::capture_once().unwrap();
    let m = msgs(&room);
    assert_eq!(m.len(), 1, "{m:?}");
    assert!(m[0].0.contains(&a) && m[0].1 == "alert", "another instance is a loss, and it is told: {m:?}");
    assert_eq!(shown_names(), vec![a]);
}

#[test]
fn the_bars_read_answers_no_loss_from_the_record_and_a_dismiss_leaves_a_record_line() {
    use_test_store();
    let scope = GlobalSocket::hold();
    let none = crate::projects::restore_run::restore_rpc("loss").unwrap();
    assert!(none["loss"].is_null(), "{none}");
    let (_server, _socket, a, _b) = lost_two(&scope, "loss-dismiss");
    let l = crate::projects::restore_run::restore_rpc("loss").unwrap();
    assert_eq!(l["loss"]["projects"].as_array().unwrap().len(), 2, "{l}");
    crate::projects::restore_run::restore_rpc("dismiss").unwrap();
    let room = format!("proj:{a}");
    assert!(msgs(&room).iter().any(|(body, kind)| body.contains("was dismissed") && kind == "none"), "every app re-reads on this line: {:?}", msgs(&room));
    assert!(crate::projects::restore_run::restore_rpc("loss").unwrap()["loss"].is_null());
}

#[test]
fn a_loss_of_an_earlier_boot_is_not_standing_and_the_reboot_restore_reads_its_own_evidence() {
    use_test_store();
    let scope = GlobalSocket::hold();
    let (_server, socket, _a, _b) = lost_two(&scope, "loss-reboot");
    assert!(standing(&socket).unwrap().is_some());
    *crate::projects::restore::TICK_BOOT.lock().unwrap() = Some("boot-after-reboot".into());
    assert!(standing(&socket).unwrap().is_none(), "another boot: the record is not read");
    let (latest, _) = checkpoints(&socket).unwrap();
    assert_eq!(latest, with_store(|s| s.checkpoint(&socket)).unwrap(), "the socket's own evidence, as before #211");
}

/// Ruling 211-13: while a loss of this boot stands, what was lost stays known and restorable until
/// a restore or nothing lost is still down: not a new server, not a Dismiss, not a second loss.
#[test]
fn a_dismiss_deletes_nothing_and_after_a_new_server_a_run_still_restores_both() {
    use_test_store();
    let scope = GlobalSocket::hold();
    let (server, socket, a, b) = lost_two(&scope, "loss-dismiss-run");
    assert_eq!(crate::projects::restore_run::restore_rpc("dismiss").unwrap()["dismissed"], true);
    server.run(&["new-session", "-d", "-s", "bare", "/bin/sh"]).unwrap();
    crate::projects::capture::capture_once().unwrap();
    let shown = crate::projects::restore_run::restore_rpc("show").unwrap();
    assert_eq!(shown["loss"]["dismissed"], true, "show says dismissed and still restorable: {shown}");
    assert_eq!(shown["loss"]["projects"].as_array().unwrap().len(), 2, "{shown}");
    run_now();
    assert!(windows_of(&server, &a).contains("sh1") && windows_of(&server, &b).contains("sh1"), "a run after a dismiss restores both");
    assert_eq!(with_store(|s| s.loss(&socket)).unwrap(), None);
}

#[test]
fn a_second_loss_while_one_stands_adds_to_it_and_is_told_again() {
    use_test_store();
    let scope = GlobalSocket::hold();
    let (server, socket, a, b) = lost_two(&scope, "loss-second");
    // alpha brought up by hand, then taken down: the server exits with its last session.
    crate::projects::projects::up(&a).unwrap();
    crate::projects::capture::capture_once().unwrap();
    crate::projects::projects::down(&a).unwrap();
    crate::test_wait::until("tmux exits with its last session", std::time::Duration::from_secs(10), || {
        crate::tmux::run_tmux_on(Some(&socket), &["list-sessions"]).is_err_and(|e| crate::tmux::session_confirmed_absent(&e))
    });
    crate::projects::capture::capture_once().unwrap();
    assert_eq!(shown_names(), vec![b.clone()], "beta is still lost and named (alpha was taken down by the person)");
    let loss = with_store(|s| s.loss(&socket)).unwrap().expect("still standing");
    assert!(loss.evidence.projects.iter().any(|p| p.id == b), "the standing evidence kept beta");
    let _ = server;
}

#[test]
fn a_second_loss_names_everything_still_down_in_a_new_ringing_line() {
    use_test_store();
    let scope = GlobalSocket::hold();
    let (server, _socket, a, b) = lost_two(&scope, "loss-again");
    crate::projects::projects::up(&a).unwrap();
    crate::projects::capture::capture_once().unwrap();
    kill_process(&server);
    crate::projects::capture::capture_once().unwrap();
    let rings: Vec<_> = msgs(&format!("proj:{a}")).into_iter().filter(|(_, k)| k == "alert").collect();
    assert_eq!(rings.len(), 2, "told once more: {rings:?}");
    assert!(rings.iter().any(|(body, _)| body.contains(&a) && body.contains(&b)), "naming everything down again: {rings:?}");
}

#[test]
fn the_loss_ending_by_hand_leaves_a_record_line_so_every_shell_re_reads() {
    use_test_store();
    let scope = GlobalSocket::hold();
    let (_server, _socket, a, b) = lost_two(&scope, "loss-endline");
    crate::projects::projects::up(&a).unwrap();
    crate::projects::projects::up(&b).unwrap();
    crate::projects::capture::capture_once().unwrap();
    assert!(msgs(&format!("proj:{a}")).iter().any(|(body, k)| body.contains("nothing the lost tmux server held is left to restore") && k == "none"), "{:?}", msgs(&format!("proj:{a}")));
}

#[test]
fn a_run_confirmed_for_a_loss_that_no_longer_stands_is_refused_and_nothing_runs() {
    use_test_store();
    let scope = GlobalSocket::hold();
    let (server, socket, a, _b) = lost_two(&scope, "loss-pin");
    let gen = with_store(|s| s.loss(&socket)).unwrap().unwrap().lost_gen;
    let e = pinned_rpc("run", Some(gen + 99), None).unwrap_err();
    assert!(e.contains("no longer stands"), "{e}");
    assert!(!windows_of(&server, &a).contains("sh1"), "nothing ran");
    *crate::projects::restore_run::SPAWN_HOOK.lock().unwrap() = Some(Box::new(|i, s| { crate::projects::restore_run::continue_schedule(i, s); }));
    pinned_rpc("run", Some(gen), None).unwrap();
    assert!(windows_of(&server, &a).contains("sh1"), "the pinned loss runs");
}

#[test]
fn a_project_lost_again_is_kept_as_it_was_the_second_time() {
    use_test_store();
    let scope = GlobalSocket::hold();
    let (server, socket, a, _b) = lost_two(&scope, "loss-newer");
    // alpha comes back, gains a window, and is lost again with the server.
    crate::projects::projects::up(&a).unwrap();
    server.run(&["new-window", "-d", "-t", &format!("={a}:"), "-n", "sh2", "/bin/sh"]).unwrap();
    crate::projects::capture::capture_once().unwrap();
    let windows = |e: &crate::projects::store::Checkpoint| e.projects.iter().find(|p| p.id == a).map(|p| p.windows.iter().map(|w| w.name.clone()).collect::<Vec<_>>()).unwrap_or_default();
    kill_process(&server);
    crate::projects::capture::capture_once().unwrap();
    let loss = with_store(|s| s.loss(&socket)).unwrap().unwrap();
    assert_eq!(loss.evidence.projects.iter().filter(|p| p.id == a).count(), 1, "alpha once");
    assert!(windows(&loss.evidence).contains(&"sh2".to_string()), "the newer entry won: {:?}", windows(&loss.evidence));
}

#[test]
fn with_a_loss_dismissed_the_persons_own_down_of_the_last_project_neither_rings_nor_undismisses() {
    use_test_store();
    let scope = GlobalSocket::hold();
    let (_server, socket, a, b) = lost_two(&scope, "loss-dismiss-down");
    crate::projects::restore_run::restore_rpc("dismiss").unwrap();
    crate::projects::projects::up(&a).unwrap();
    crate::projects::capture::capture_once().unwrap();
    crate::projects::projects::down(&a).unwrap();
    crate::test_wait::until("tmux exits with its last session", std::time::Duration::from_secs(10), || {
        crate::tmux::run_tmux_on(Some(&socket), &["list-sessions"]).is_err_and(|e| crate::tmux::session_confirmed_absent(&e))
    });
    crate::projects::capture::capture_once().unwrap();
    let loss = with_store(|s| s.loss(&socket)).unwrap().expect("still standing");
    assert!(loss.dismissed && loss.told, "kept dismissed, not told again: {loss:?}");
    assert_eq!(msgs(&format!("proj:{a}")).iter().filter(|(_, k)| k == "alert").count(), 1, "one ring only");
    assert!(loss.evidence.projects.iter().any(|p| p.id == b), "beta still kept");
}

#[test]
fn a_run_confirmed_for_names_that_are_no_longer_all_down_is_refused() {
    use_test_store();
    let scope = GlobalSocket::hold();
    let (server, socket, a, b) = lost_two(&scope, "loss-names");
    let gen = with_store(|s| s.loss(&socket)).unwrap().unwrap().lost_gen;
    crate::projects::projects::up(&a).unwrap();
    crate::projects::capture::capture_once().unwrap();
    let pid_before = server.run(&["list-panes", "-t", &format!("={a}:"), "-F", "#{pane_pid}"]).unwrap();
    let e = pinned_rpc("run", Some(gen), Some(vec![a.clone(), b.clone()])).unwrap_err();
    assert!(e.contains("changed since the confirm"), "{e}");
    assert!(!windows_of(&server, &b).contains("sh1"), "nothing ran");
    assert_eq!(server.run(&["list-panes", "-t", &format!("={a}:"), "-F", "#{pane_pid}"]).unwrap(), pid_before);
    *crate::projects::restore_run::SPAWN_HOOK.lock().unwrap() = Some(Box::new(|i, s| { crate::projects::restore_run::continue_schedule(i, s); }));
    pinned_rpc("run", Some(gen), Some(vec![b.clone()])).unwrap();
    assert!(windows_of(&server, &b).contains("sh1"), "the confirm that names what is still down runs");
}

#[test]
fn the_loss_ending_by_the_persons_own_down_says_nothing_is_left_to_restore() {
    use_test_store();
    let scope = GlobalSocket::hold();
    let (_server, socket, a, b) = lost_two(&scope, "loss-enddown");
    // Each lost project taken down by the person: nothing is left to restore (they are still down).
    with_store(|s| s.set_project_down(&a)).unwrap();
    with_store(|s| s.set_project_down(&b)).unwrap();
    crate::projects::capture::capture_once().unwrap();
    assert_eq!(with_store(|s| s.loss(&socket)).unwrap(), None);
    let lines = msgs(&format!("proj:{a}"));
    assert!(lines.iter().any(|(body, k)| body.contains("is left to restore") && k == "none"), "{lines:?}");
    assert!(!lines.iter().any(|(body, _)| body.contains("still down") || body.contains("runs again")), "no untrue end line: {lines:?}");
}
