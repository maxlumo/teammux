//! Board #220: what ends a restore hold, per backend, through the real
//! executor on a private tmux server (`-S`): the evidence each backend was
//! measured to give in the live rig (`live-check restore-evidence`), the
//! person's `tmm agent release`, and the agent the restore never launches.
use super::super::super::restore_hold::{on_session_start, release_by_person, release_ready, tick_not_ready, PersonRelease, Release};
use super::super::super::store::HoldStage;
use super::*;

/// The managed fake agent `name` of `p` paints `frame` and then runs `then`
/// (`exec sh` for a REFUSED resume: the pane becomes the shell). Its recipe
/// stays the fakes' claude for the restore's strict door, which checks the
/// conversation in the home; `as_backend` names the backend under test
/// once the hold is armed, as the evidence reads it then (the recipe).
fn paints(p: &Proj, name: &str, frame: &str, then: &str) {
    let home = p.ws.join(".tmm/agents").join(name);
    std::fs::write(home.join("frame.txt"), frame).unwrap();
    std::fs::write(home.join("fake.sh"), format!("cat {}; {then}\n", home.join("frame.txt").display())).unwrap();
}

fn as_backend(p: &Proj, name: &str, backend: &str) {
    let file = p.ws.join(".tmm/agents").join(name).join("launch.json");
    let mut recipe: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    recipe["backend"] = backend.into();
    std::fs::write(file, recipe.to_string()).unwrap();
}

fn hold_of(socket: &str, p: &Proj, slot: &str) -> Option<super::super::super::store::Hold> {
    holds(socket, p).into_iter().find(|h| h.slot == slot)
}

fn room(p: &Proj) -> String {
    super::super::super::rooms::history_page(&format!("proj:{}", p.session), None, 50).to_string()
}

/// validator-2's TITLED thread (note 34, real codex-cli 0.166.0) resumed under
/// the managed status line: the ready screen a restored codex paints.
const CODEX_TITLED: &str = "  >_ OpenAI Codex (v0.166.0)\n     /work/v220-title.7fHyjq/project\n\n› Fixture prompt to record a local thread; no live model.\n\n■ {\"error\":{\"message\":\"local fixture completion intentionally refused\",\"type\":\"invalid_request_error\"}}\n\n› Ask Codex to do anything\n\n  gpt-5 default · /work/v220-title.7fHyjq/project · Fixture Thread Has A Title\n  ? for shortcuts                                                                                                                                         ⚠ 2 warnings · f2 to view\n";
/// The same codex on an id its home does not hold: it refuses and exits.
const CODEX_REFUSED: &str = "ERROR: No saved session found with ID b08ba98a-1e40-4148-855a-3a0728f94d84. Run\n`codex resume` without an ID to choose from existing sessions.\n";
/// validator-2's frame (note 16, real codex 0.166.0, own -S socket): the
/// refusal, then the shell prompt of a working folder named after codex's
/// ready marker. The product's ready rule alone took it as ready.
const CODEX_REFUSED_MARKED_CWD: &str = "ERROR: No saved session found with ID 12345678-2def-4abc-9f02-001122334455. Run `codex resume` without an ID to choose from existing sessions.\n\nFIXTURE_CODEX_EXIT=1\nfixture:/tmp/v220.na6MzV/Ask Codex to do anything$\n";

/// The restore's screen half is codex's loaded composer by structure
/// (ruling 220-15, `codex::composer_ready`): the resumed frame passes, a
/// refusal's shell does not, even in a folder named after the marker
/// (validator-2, note 16), which the marker-anywhere rule passed.
#[test]
fn codexs_screen_proof_is_its_own_composer_not_a_marked_shell() {
    use super::super::super::restore_hold::ready_screen;
    let codex = crate::backends::Backend::Codex;
    assert!(ready_screen(codex, CODEX_TITLED), "resumed: ready");
    assert!(!ready_screen(codex, &format!("$ . launch.sh\n{CODEX_REFUSED}$ ")), "a plain refusal: not ready");
    assert!(!ready_screen(codex, CODEX_REFUSED_MARKED_CWD), "the marked folder's shell: not codex's composer");
}

/// pi (SessionId): only a SessionStart of this launch naming the conversation
/// the restore asked for releases. Another id keeps the hold, nothing typed,
/// and the room is told ONCE, in facts (ruling 220-4 (3)); from then it needs
/// a person and the 120 s tick posts no second line (ruling 220-5; red at
/// 38447304: `restore_confirming`, then a second line). Red at cdc5eb27: pi had no
/// evidence, neither envelope released (`restore_evidence` None).
#[test]
fn a_restored_pi_is_released_only_by_its_session_start_naming_the_asked_conversation() {
    use_test_store();
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r220-pi");
    let socket = server.socket().to_string();
    let p = declare("r220pi", vec![agent_slot("dev")]);
    paints(&p, "dev", "pi 1.5.0\n", "exec sleep 600");
    publish(&socket, &[&p]);
    run(&inputs(&socket)).unwrap();
    as_backend(&p, "dev", "pi");
    let h = hold_of(&socket, &p, "dev").unwrap();
    assert_eq!(h.stage, HoldStage::Armed);
    let pane = h.pane.clone().unwrap().pane_id;
    let other = "db81bcbc-bdac-4aa2-9808-db81e52e7b15";
    assert_eq!(on_session_start(&h.launch, &pane, Some("startup"), Some(other)), Ok(Release::Not), "another conversation");
    assert_eq!(on_session_start(&h.launch, &pane, Some("startup"), Some(other)), Ok(Release::Not));
    assert_eq!(hold_of(&socket, &p, "dev").unwrap().stage, HoldStage::Armed, "still held");
    assert_eq!(room(&p).matches("[tmm] restored dev opened conversation db81bcbc, not the asked conv-dev; it stays held").count(), 1, "said once: {}", room(&p));
    // Ruling 220-5: a person is needed from this moment (Release on the
    // card), and the deadline's tick says nothing more.
    let detail = || super::super::super::telemetry::derive(&p.session, "dev", 0).detail;
    assert_eq!(detail(), super::super::super::telemetry::RESTORE_NOT_READY_DETAIL, "needs a person at once");
    with_store(|s| s.age_hold_for_test(&h.launch, 200)).unwrap();
    tick_not_ready();
    assert!(!room(&p).contains("dev was restored but has not shown it is ready"), "no second line: {}", room(&p));
    assert_eq!(on_session_start(&h.launch, &pane, Some("startup"), None), Ok(Release::Not), "no id is not the asked one");
    assert_eq!(on_session_start(&h.launch, &pane, Some("startup"), Some("conv-dev")), Ok(Release::Released), "the asked conversation");
    assert_eq!(hold_of(&socket, &p, "dev").unwrap().stage, HoldStage::Released);
}

/// codex (ResumedProcess, rulings 220-8 to 220-11), through the capture tick
/// on the private server, every pane painting the same ready screen: released
/// only where a process in the pane terminal's FOREGROUND group has the whole
/// argument list of codex resuming the asked id (cx; cl, whose program path
/// is longer than the pane listing's 160-character display cap). Held: codex
/// resuming another id (cv), a shell whose arguments carry `resume <id>`
/// (cs), `resume` not directly before the id (cn), codex resuming the asked
/// id in ANOTHER session, as codex's app-server daemon runs (cb), a refused
/// resume (cy), and a resume the product predicts codex refuses, a chat
/// started on another provider (cp, ruling 220-13). On a codex version other than the measured one nothing is
/// evidence and every hold needs a person at once (gate). Red at b42cdbf0:
/// the footer rule released none of these (main's status line paints no id).
#[test]
fn a_restored_codex_is_released_only_by_its_foreground_process_resuming_the_asked_id() {
    use_test_store();
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r220-cx");
    let socket = server.socket().to_string();
    const ASKED: &str = "01a25862-cdf2-7c80-bb86-f4be10029cdb";
    const OTHER: &str = "0badc0de-0000-4000-8000-000000000000";
    let long = format!("/{}/codex", "x".repeat(170));
    let codex = |args: &str| format!("exec -a codex bash -c 'sleep 600; :' {args}");
    let cases: Vec<(&str, &str, String, &str)> = vec![
        ("cx", CODEX_TITLED, codex(&format!("resume {ASKED}")), "codex"),
        ("cp", CODEX_TITLED, codex(&format!("resume {ASKED}")), "codex"),
        ("cl", CODEX_TITLED, format!("exec -a {long} bash -c 'sleep 600; :' resume {ASKED}"), long.as_str()),
        ("cv", CODEX_TITLED, codex(&format!("resume {OTHER}")), "codex"),
        ("cs", CODEX_TITLED, format!("exec -a sh bash -c 'sleep 600; :' resume {ASKED}"), "sh"),
        ("cn", CODEX_TITLED, codex(&format!("resume --x {ASKED}")), "codex"),
        ("cb", CODEX_TITLED, format!("setsid bash -c \"exec -a codex bash -c 'sleep 600; :' resume {ASKED}\" & exec sleep 600"), "sleep"),
        ("cy", CODEX_REFUSED, "exec sh".to_string(), "sh"),
    ];
    let slots: Vec<Slot> = cases.iter().enumerate().map(|(i, c)| Slot { ord: i as i64, agent_session_id: Some(ASKED.into()), ..agent_slot(c.0) }).collect();
    let p = declare("r220cx", slots);
    for (name, frame, run, _) in &cases {
        let home = p.ws.join(".tmm/agents").join(name);
        std::fs::write(home.join("run.sh"), format!("{run}\n")).unwrap();
        paints(&p, name, frame, &format!("exec bash {}", home.join("run.sh").display()));
    }
    // cp: the asked chat was started on ANOTHER provider than the home's:
    // the product predicts codex refuses it (board #74, `resume_refusal`).
    let cp = p.ws.join(".tmm/agents/cp/codex");
    std::fs::create_dir_all(cp.join("sessions/2026/12/09")).unwrap();
    std::fs::write(cp.join("config.toml"), "model = \"gpt-6.2-sol\"\nmodel_provider = \"ust\"\n").unwrap();
    let meta = serde_json::json!({ "type": "session_meta", "payload": { "id": ASKED, "cwd": p.ws.to_string_lossy(), "cli_version": "0.166.0", "model_provider": "amazon-bedrock-runtime" } });
    std::fs::write(cp.join(format!("sessions/2026/12/09/rollout-2026-12-09T03-00-00-{ASKED}.jsonl")), format!("{meta}\n{{\"type\":\"event_msg\"}}\n")).unwrap();
    publish(&socket, &[&p]);
    run(&inputs(&socket)).unwrap();
    use super::super::super::restore_hold::foreground::foreground_argvs;
    for (name, _, run, argv0) in &cases {
        as_backend(&p, name, "codex");
        let pane = hold_of(&socket, &p, name).unwrap().pane.unwrap();
        crate::test_wait::until("the fake runs its process in the foreground", std::time::Duration::from_secs(20), || {
            foreground_argvs(pane.pane_pid).is_some_and(|fg| fg.iter().any(|a| a.first().map(String::as_str) == Some(argv0) && (run.contains("resume") == a.iter().any(|w| w == "resume") || *name == "cb")))
        });
    }
    crate::test_wait::until("every frame painted", std::time::Duration::from_secs(20), || cases.iter().all(|(name, frame, _, _)| {
        let pane = hold_of(&socket, &p, name).unwrap().pane.unwrap().pane_id;
        let marker = if *frame == CODEX_REFUSED { "No saved session found" } else { "Ask Codex to do anything" };
        server.run(&["capture-pane", "-p", "-J", "-t", &pane]).unwrap_or_default().contains(marker)
    }));
    // The gate: another codex version has no evidence; held, a person's at once.
    crate::backends::codex::set_test_version(Some("0.165.0"));
    assert_eq!(release_ready(), Vec::<String>::new(), "unmeasured version: nothing released");
    assert_eq!(super::super::super::telemetry::derive(&p.session, "cx", 0).detail, super::super::super::telemetry::RESTORE_NOT_READY_DETAIL);
    crate::backends::codex::set_test_version(Some(crate::backends::codex::RESTORE_REFUSAL_MEASURED));
    let mut released = release_ready();
    released.sort();
    let mut want = vec![hold_of(&socket, &p, "cx").unwrap().launch, hold_of(&socket, &p, "cl").unwrap().launch];
    want.sort();
    assert_eq!(released, want, "only the foreground codex resuming the asked id");
    for slot in ["cp", "cv", "cs", "cn", "cb", "cy"] {
        assert_eq!(hold_of(&socket, &p, slot).unwrap().stage, HoldStage::Armed, "{slot} stays held");
    }
}

/// The process rule on whole argument lists (ruling 220-8): the native
/// binary or node's `codex.js`; `resume` immediately followed by an argument
/// EQUAL to the asked id; nothing from a joined string or another program.
#[test]
fn codex_resumes_only_by_its_own_whole_argument_list() {
    let id = "01a25862-cdf2-7c80-bb86-f4be10029cdb";
    let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<String>>();
    let r = |a: &[&str]| crate::backends::codex::argv_resumes(&v(a), id);
    assert!(r(&["/usr/local/lib/node_modules/@openai/codex/node_modules/@openai/codex-linux-x64/vendor/x86_64-unknown-linux-musl/bin/codex", "resume", id, "--profile", "tmm-agent"]), "the native binary under npm (path past the display cap)");
    assert!(r(&["node", "/usr/local/lib/node_modules/@openai/codex/bin/codex.js", "resume", id]), "the npm wrapper");
    assert!(r(&["/home/u/.local/bin/codex", "resume", id, "-c", "x=1"]), "this host's static binary");
    assert!(!r(&["codex", "resume", "0badc0de-0000-4000-8000-000000000000"]), "another id");
    assert!(!r(&["bash", "-c", "codex resume x", "resume", id]), "a shell");
    assert!(!r(&["node", "/srv/other.js", "resume", id]), "node running something else");
    assert!(!r(&["codex", "resume", "--x", id]), "not adjacent");
    assert!(!r(&["codex", "resume", &format!("{id}x")]), "a longer word");
    assert!(!r(&["codex", &format!("resume {id}")]), "one joined word");
    assert!(!r(&["codex", "app-server"]), "the daemon");
    assert!(!r(&[]), "nothing read");
    // validator-2, note 63 (its bytes; red at 4a426f96): an EMPTY argument is an argument.
    use super::super::super::restore_hold::foreground::argv_of_cmdline;
    let read = |raw: &[u8]| argv_of_cmdline(raw).map(|a| crate::backends::codex::argv_resumes(&a, id));
    assert_eq!(read(format!("codex\0resume\0{id}\0").as_bytes()), Some(true), "adjacent");
    assert_eq!(read(format!("codex\0resume\0\0{id}\0").as_bytes()), Some(false), "an empty argument between them");
    assert_eq!(read(format!("codex\0resume {id}\0").as_bytes()), Some(false), "one argument holding both words");
    assert_eq!(read(b""), None, "nothing read");
    assert_eq!(super::super::super::restore_hold::foreground::foreground_argvs(u32::MAX - 7), None, "an unreadable pane process: no foreground, held");
}

/// No evidence (omp, kiro): held, shown at once, never reported "not ready"
/// by the 120 s timer (ruling 220-1 (5)); a backend with evidence (claude) is
/// (`a_held_window_past_its_deadline_is_reported_once…`). Ended by a person:
/// `release_by_person` releases an armed hold; refuses one already released,
/// one whose pane is gone, and a slot with no hold, each with its reason.
/// Red at cdc5eb27: no release command existed, and the timer reported omp.
#[test]
fn an_agent_with_no_evidence_is_held_without_a_timer_until_a_person_releases_it() {
    use_test_store();
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r220-omp");
    let socket = server.socket().to_string();
    let p = declare("r220omp", vec![agent_slot("om"), Slot { ord: 1, ..agent_slot("ki") }]);
    publish(&socket, &[&p]);
    run(&inputs(&socket)).unwrap();
    as_backend(&p, "om", "omp");
    as_backend(&p, "ki", "kiro");
    let (om, ki) = (hold_of(&socket, &p, "om").unwrap(), hold_of(&socket, &p, "ki").unwrap());
    let detail = |w: &str| super::super::super::telemetry::derive(&p.session, w, 0).detail;
    assert_eq!(detail("om"), super::super::super::telemetry::RESTORE_NOT_READY_DETAIL, "held, shown at once");
    for h in [&om, &ki] {
        with_store(|s| s.age_hold_for_test(&h.launch, 200)).unwrap();
    }
    tick_not_ready();
    assert!(!room(&p).contains("was restored but has not shown it is ready"), "no timer: {}", room(&p));
    assert!(!hold_of(&socket, &p, "om").unwrap().reported);
    assert_eq!(release_by_person(&p.session, "om"), Ok(PersonRelease::Released));
    assert_eq!(hold_of(&socket, &p, "om").unwrap().stage, HoldStage::Released);
    assert_ne!(detail("om"), super::super::super::telemetry::RESTORE_NOT_READY_DETAIL, "out at once");
    assert_eq!(release_by_person(&p.session, "om"), Ok(PersonRelease::Refused("om is not held: its restore was already released".into())));
    server.run(&["kill-window", "-t", &ki.pane.clone().unwrap().window_id]).unwrap();
    assert_eq!(release_by_person(&p.session, "ki"), Ok(PersonRelease::Refused("ki's restored pane is gone; start it with tmm agent restart ki".into())));
    assert_eq!(release_by_person(&p.session, "nobody"), Ok(PersonRelease::Refused("nobody is not held by a restore".into())));
}

/// An agent whose restore record holds NO session id is never launched by
/// the restore (ruling 220-2): skipped with its reason, no window, no hold.
#[test]
fn an_agent_with_no_saved_conversation_gets_no_window_and_no_hold() {
    use_test_store();
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r220-noid");
    let socket = server.socket().to_string();
    let p = declare("r220noid", vec![agent_slot("dev"), Slot { ord: 1, agent_session_id: None, ..agent_slot("nid") }]);
    publish(&socket, &[&p]);
    let plan = super::show(&socket, Some("boot-after"), true, false).unwrap().to_string();
    assert!(plan.contains("\"name\":\"nid\"") && plan.contains("no saved conversation"), "the plan skips it, with its reason: {plan}");
    run(&inputs(&socket)).unwrap();
    assert!(hold_of(&socket, &p, "nid").is_none(), "no hold: {:?}", holds(&socket, &p));
    assert!(hold_of(&socket, &p, "dev").is_some(), "the control is held");
    assert!(!names(&server, &p.session).contains(&"nid".to_string()), "no window: {:?}", names(&server, &p.session));
    let batch = with_store(|s| s.last_batch(&socket)).unwrap().unwrap();
    assert!(!batch.projects.iter().flat_map(|bp| bp.windows.iter()).any(|w| w.name == "nid"), "nothing launched for it");
}

/// K-spawn (validator, 95b78e72), amended by board #220: the SPAWN door
/// (`spawn::launch_window`, a hire or a restart's fallback) asks
/// `before_launch` like reconcile's, and a spawn is a PERSON's start verb
/// (it takes a permit): spawning into a slot a restore still holds, its
/// pane gone, ends that hold; nothing new is armed and the line names no
/// launch.
#[test]
fn a_spawn_into_a_held_slot_ends_its_hold() {
    use_test_store();
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "r3-spawn");
    let socket = server.socket().to_string();
    let p = declare("r3spawn", vec![agent_slot("dev")]);
    publish(&socket, &[&p]);
    run(&inputs(&socket)).unwrap();
    let old = holds(&socket, &p)[0].clone();
    assert_eq!(old.stage, HoldStage::Armed);
    server.run(&["new-window", "-d", "-t", &format!("={}:", p.session), "-n", "spare", "/bin/sh"]).unwrap();
    server.run(&["kill-window", "-t", &old.pane.clone().unwrap().window_id]).unwrap();
    super::super::super::registry_save(&serde_json::json!({ "name": "r3spdef", "backend": "kiro", "system": "Spawn door.", "skills": "[]", "mcp": "[]" })).unwrap();
    let r = super::super::super::spawn::spawn(&super::super::super::spawn::SpawnRequest {
        session: &p.session,
        agent: "r3spdef",
        window_name: Some("dev".into()),
        resume: true,
        ..Default::default()
    });
    super::super::super::registry_delete("r3spdef").ok();
    assert!(r.is_ok(), "{r:?}");
    assert!(holds(&socket, &p).is_empty(), "the hold ended: {:?}", holds(&socket, &p));
    let staged = std::fs::read_to_string(p.ws.join(".tmm/agents/dev/launch-dev.sh")).unwrap_or_default();
    assert!(!staged.contains("TMM_LAUNCH="), "the line names no launch: {staged}");
}
