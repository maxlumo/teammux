//! Board #225 (ruling 225-1): ONE definition of "this CLI takes typed text
//! now" (`foreground::takes_text`): the backend's own `composer_ready`, then
//! its CLI in the pane terminal's foreground group. The start hold's road is
//! driven through the product (`delivery::begin_start` before the kill, a new
//! pane, a held line, `delivery::flush`) on a private tmux server.
use crate::backends::Backend;
use crate::tmux::test_support::{GlobalSocket, PrivateTmux};

/// Real frames: Claude Code 2.1.319 in the rig (network none,
/// the rig frames posted on #225; log 225-claude-frames2.log): fresh, resumed,
/// a fresh start in a folder named `bypass permissions on`, a refused resume
/// (`No conversation found`, exit, the shell), a frame mid-turn; codex
/// 0.166.0, a titled thread resumed (validator-2, #220 note 34).
const CLAUDE_FRESH: &str = " ▐▛███▛█   Claude Code v2.1.319\n▝▜██████▀  Opus 5.5 · API Usage Billing\n ▝▝   ▝▝   /work/b225-claude.YrEwyA/project\n────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────\n❯  \n────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────\n  ⏵⏵ bypass permissions on (shift+tab to cycle) · ← for agents                                      ◐ medium · /effort\n";
const CLAUDE_RESUMED: &str = " ▐▛███▛█   Claude Code v2.1.319\n▝▜██████▀  Opus 5.5 · API Usage Billing\n ▝▝   ▝▝   /work/b225-claude.YrEwyA/project\n❯ Fixture prompt, no network.                                                                                           \n────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────\n❯  \n────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────\n  ⏵⏵ bypass permissions on (shift+tab to cycle) · ← for agents                                      ◐ medium · /effort\n";
const CLAUDE_MARKED_FRESH: &str = " ▐▛███▛█   Claude Code v2.1.319\n▝▜██████▀  Opus 5.5 · API Usage Billing\n ▝▝   ▝▝   /work/b225-claude.YrEwyA/bypass permissions on\n────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────\n❯  \n────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────\n  ⏵⏵ bypass permissions on (shift+tab to cycle) · ← for agents                                      ◐ medium · /effort\n";
const CLAUDE_REFUSED: &str = "No conversation found with session ID: 12345678-2def-4abc-9f02-001122334455\nEXIT=1\nbash-5.2$ \n";
const CLAUDE_AFTER_PROMPT: &str = " ▐▛███▛█   Claude Code v2.1.319\n▝▜██████▀  Opus 5.5 · API Usage Billing\n ▝▝   ▝▝   /work/b225-claude.YrEwyA/project\n⚠ Remote managed settings failed to load (unexpected error) · no remote policy applied · /status for details\n❯ Fixture prompt, no network.                                                                                           \n✻ Can't reach the API server — check your internet or DNS (EAI_AGAIN) · Retrying in 1s · attempt 4/10                   \n────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────\n❯  \n────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────\n  ⏵⏵ bypass permissions on (shift+tab to cycle) · esc to interrupt\n";
const CODEX_TITLED: &str = "  >_ OpenAI Codex (v0.166.0)\n     /work/v220-title.7fHyjq/project\n\n› Fixture prompt to record a local thread; no live model.\n\n■ {\"error\":{\"message\":\"local fixture completion intentionally refused\",\"type\":\"invalid_request_error\"}}\n\n› Ask Codex to do anything\n\n  gpt-5 default · /work/v220-title.7fHyjq/project · Fixture Thread Has A Title\n  ? for shortcuts                                                                                                                                         ⚠ 2 warnings · f2 to view\n";

/// The structural screens (ruling 225-1 (2)): claude's mode line under its
/// own input box and codex's own composer line are ready; the marker in a
/// shell line, a header's folder, or a refusal is not.
#[test]
fn claudes_and_codexs_screens_are_read_by_their_own_structure() {
    // A MANAGED claude (the rig's write-guard check, 2.1.319): its status line sits
    // between the lower rule and the mode line.
    let rule = "\u{2500}".repeat(60);
    let managed = format!(" ▐▛███▜▌   Claude Code v2.1.319\n▝▜█████▛▘  Opus 5.5 · API Usage Billing\n  ▘▘ ▝▝    /work/live\n{rule}\n\u{276f}\u{a0}\n{rule}\n  [CC] · Opus 5.5 · effort medium\n  ⏵⏵ bypass permissions on (shift+tab to cycle)\n");
    for (what, f) in [("fresh", CLAUDE_FRESH), ("resumed", CLAUDE_RESUMED), ("fresh in a folder named after the words", CLAUDE_MARKED_FRESH), ("mid-turn", CLAUDE_AFTER_PROMPT), ("managed, with its status line", managed.as_str())] {
        assert!(Backend::Claude.composer_ready(f), "claude {what}");
    }
    assert!(!Backend::Claude.composer_ready(CLAUDE_REFUSED), "a refusal");
    assert!(!Backend::Claude.composer_ready("fixture:/w/bypass permissions on$ claude --resume x\n"), "the words in a shell line");
    let header_only = CLAUDE_MARKED_FRESH.lines().take(3).collect::<Vec<_>>().join("\n");
    assert!(!Backend::Claude.composer_ready(&header_only), "the words in the header's folder only");
    assert!(!Backend::Claude.composer_ready("  ⏵⏵ bypass permissions on (shift+tab to cycle)\n"), "the mode line with no input box above it");
    assert!(Backend::Codex.composer_ready(CODEX_TITLED));
    assert!(!Backend::Codex.composer_ready("fixture:/w/Ask Codex to do anything$ codex resume x\n"));
}

/// The backends NOT structural yet (ruling 225-1 (2)): their marker ANYWHERE,
/// pinned here so the limit is visible: a shell line carrying it is ready
/// for their screen half (only the foreground half then stands).
#[test]
fn kiro_kimi_and_dsh_still_accept_their_marker_anywhere() {
    assert!(Backend::Kiro.composer_ready("fixture:/w/ask a question or describe a task$ "));
    assert!(Backend::Kimi.composer_ready("fixture:/w/Welcome to Kimi Code$ "));
    assert!(Backend::Dsh.composer_ready("fixture:/w/dsh ›$ "));
    assert!(!Backend::Pi.composer_ready("anything"), "pi: no screen, its SessionStart");
}

struct Road<'g> {
    _server: PrivateTmux<'g>,
    session: String,
}

impl<'g> Road<'g> {
    /// A managed `dev` of `backend` whose start is marked (as a restart marks
    /// it, before the kill), then a NEW pane running `run`.
    fn start(scope: &'g GlobalSocket, tag: &str, backend: Backend, frame: &str, run: impl Fn(&str) -> String) -> Road<'g> {
        crate::projects::tests::use_test_store();
        let server = PrivateTmux::start(scope, tag);
        let session = format!("tmm-225-{tag}-{}", &uuid::Uuid::new_v4().simple().to_string()[..6]);
        let ws = crate::config::test_scratch(&format!("tmm-225-{tag}"));
        let home = ws.join(".tmm/agents/dev");
        std::fs::create_dir_all(&home).unwrap();
        crate::projects::spawn::LaunchRecipe { backend: backend.name(), env: &[], cmd: "sleep 600", spawned_by: "", team: None, agent_def: "", member: "", from_member: "", input_mode: "queue" }.write(&home).unwrap();
        std::fs::write(ws.join("frame.txt"), frame).unwrap();
        let dir = ws.to_string_lossy().to_string();
        server.run(&["new-session", "-d", "-x", "200", "-y", "50", "-s", &session, "-n", "keep", "-c", &dir, "sleep 600"]).unwrap();
        server.run(&["new-window", "-d", "-t", &format!("={session}:"), "-n", "dev", "-c", &dir, "sleep 600"]).unwrap();
        crate::projects::adopt(&session, Some(&format!("t225-{tag}"))).expect("adopt");
        assert!(crate::projects::delivery::begin_start(&session, "dev", Some(backend)).unwrap().is_some(), "held for {backend:?}");
        server.run(&["kill-window", "-t", &format!("={session}:dev")]).unwrap();
        std::fs::write(ws.join("run.sh"), format!("{}\n", run(&dir))).unwrap();
        let inner = format!("bash {}; exec bash --norc --noprofile -i", ws.join("run.sh").display());
        server.run(&["new-window", "-d", "-t", &format!("={session}:"), "-n", "dev", "-c", &dir, "bash", "--norc", "--noprofile", "-c", &inner]).unwrap();
        let _ = &ws;
        let road = Road { _server: server, session };
        let marker = frame.lines().find(|l| !l.trim().is_empty()).unwrap_or("").to_string();
        crate::test_wait::until_saying("the pane painted its frame", std::time::Duration::from_secs(15), || road.screen().contains(marker.trim()), || road.screen());
        road
    }
    fn screen(&self) -> String {
        crate::tmux::capture_pane_plain(&format!("={}:dev", self.session), Some(200)).unwrap_or_default()
    }
    fn send(&self, word: &str) {
        let pane = crate::tmux::find_window_by_name(&self.session, "dev").unwrap();
        crate::projects::delivery::deliver(&self.session, "dev", &pane, &format!("reply only {word}"), 0, "");
        crate::projects::delivery::flush(&self.session, "dev");
    }
    fn held(&self) -> usize {
        crate::projects::telemetry::held_rows(&self.session, "dev").len()
    }
}

/// `run` for a process named `argv0` that paints the frame, never reads its
/// input, and exits after `secs` (the shell then reads what was typed).
fn painter(argv0: &str, ws: &str, secs: u32) -> String {
    format!("exec -a {argv0} python3 -c 'import sys,time; sys.stdout.write(open(\"{ws}/frame.txt\").read()); sys.stdout.flush(); time.sleep({secs})'") // wait: the painter lives `secs`, then exits to the shell (the fake CLI's life)
}

/// The red (#225 note 3, the probe): a process named as the CLI is alive in
/// the foreground, its marker stands only in a SHELL line, it exits without
/// reading. Before: the start hold called it ready, typed the line, and bash
/// RAN it. Now: held, nothing typed, for codex and claude (structural).
#[test]
fn a_marker_in_shell_text_never_releases_a_start_and_the_shell_runs_nothing() {
    for (tag, backend, frame) in [
        ("cx", Backend::Codex, "fixture:/w/Ask Codex to do anything$ codex resume 12345678-2def-4abc-9f02-001122334455\n"),
        ("cl", Backend::Claude, "fixture:/w/bypass permissions on$ claude --resume 12345678-2def-4abc-9f02-001122334455\n"),
    ] {
        let scope = GlobalSocket::hold();
        let road = Road::start(&scope, tag, backend, frame, |w| painter(backend.name(), w, 3));
        road.send("SHELLWORD");
        assert_eq!(road.held(), 1, "{tag}: held while the shell text shows the marker");
        std::thread::sleep(std::time::Duration::from_secs(5)); // grace: nothing may be typed and run by bash once the painter exits at 3 s (measured in the probe, #225 note 3)
        road.send("SHELLWORD2");
        let screen = road.screen();
        assert!(!screen.contains("command not found") && !screen.contains("reply only"), "{tag}: nothing typed, nothing run: {screen}");
        assert!(road.held() >= 1, "{tag}: still held");
        drop(road);
    }
}

/// The two halves together: the REAL ready screen under its own CLI in the
/// foreground releases the start (claude and codex); the same screen with the
/// CLI in ANOTHER session (as a background daemon runs) and a `sleep` in the
/// foreground stays held.
#[test]
fn a_real_ready_screen_releases_only_with_its_cli_in_the_foreground() {
    for (tag, backend, frame, background) in [
        ("rcl", Backend::Claude, CLAUDE_FRESH, false),
        ("rcx", Backend::Codex, CODEX_TITLED, false),
        ("bcl", Backend::Claude, CLAUDE_FRESH, true),
    ] {
        let scope = GlobalSocket::hold();
        let road = Road::start(&scope, tag, backend, frame, |w| {
            std::fs::write(format!("{w}/paint.sh"), format!("{}\n", painter(backend.name(), w, 600))).unwrap();
            if background { format!("setsid bash {w}/paint.sh & exec -a sleeper sleep 600") } else { painter(backend.name(), w, 600) }
        });
        road.send("READYWORD");
        if background {
            assert_eq!(road.held(), 1, "{tag}: the screen is ready but its CLI is not in the foreground");
        } else {
            crate::test_wait::until_saying("released and typed", std::time::Duration::from_secs(10), || road.held() == 0, || road.screen());
        }
    }
}

/// Ruling 225-2 (1): dsh's process half is its OWN door, the pid-bound
/// readiness file (`Backend::input_ready`), because a managed dsh's
/// foreground process is its `zsh -i` (validator-2, #225 note 22: on the
/// tip before this a real dsh never got its brief). A stand-in: the pane's
/// first process is a shell, its foreground child is a process NAMED zsh
/// painting dsh's prompt; with the ready file naming the pane's pid the start
/// is released, without it the line stays held. No `dsh` on the PATH needed.
#[test]
fn dsh_takes_text_by_its_ready_file_never_by_a_program_name() {
    for (tag, with_file) in [("dshf", true), ("dshn", false)] {
        let scope = GlobalSocket::hold();
        let road = Road::start(&scope, tag, Backend::Dsh, "fixture:/w/dsh ›\n", |w| {
            let claim = if with_file { format!("mkdir -p {w}/.tmm/agents/dev/dsh/tmm && echo \"$PPID %0\" > {w}/.tmm/agents/dev/dsh/tmm/ready; ") } else { String::new() };
            format!("{claim}{}", painter("zsh", w, 600))
        });
        road.send("DSHWORD");
        if with_file {
            crate::test_wait::until_saying("released and typed", std::time::Duration::from_secs(10), || road.held() == 0, || road.screen());
        } else {
            std::thread::sleep(std::time::Duration::from_secs(2)); // grace: a release would come at the first flush; 2 s covers the delivery's own poll
            assert_eq!(road.held(), 1, "{tag}: no ready file, no release");
        }
    }
}

/// Ruling 225-2 (2) and its amendment (note 25): the process half is applied
/// only where it was observed on the real CLI. kiro and kimi are not yet
/// observed (#226 measures kiro on this host), so their start is as on main:
/// their ready screen releases it even with their CLI OUTSIDE the foreground
/// group (in another session) and a `sleep` in it, the case that holds
/// claude in `a_real_ready_screen_releases_only_with_its_cli_in_the_foreground`.
#[test]
fn kiro_and_kimi_start_on_their_screen_alone_until_their_process_is_observed() {
    for (tag, backend, program, frame) in [
        ("kro", Backend::Kiro, "kiro-cli", "ask a question or describe a task\n"),
        ("kmi", Backend::Kimi, "kimi", "Welcome to Kimi Code\n"),
    ] {
        let scope = GlobalSocket::hold();
        let road = Road::start(&scope, tag, backend, frame, |w| {
            std::fs::write(format!("{w}/paint.sh"), format!("{}\n", painter(program, w, 600))).unwrap();
            format!("setsid bash {w}/paint.sh & exec -a sleeper sleep 600")
        });
        road.send("SCREENWORD");
        crate::test_wait::until_saying("released on the screen alone", std::time::Duration::from_secs(10), || road.held() == 0, || road.screen());
    }
}
