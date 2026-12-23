//! Board #229 (testing.md #406, incident #192; rulings 229-6, 229-7): no tmux launch and no tmux
//! destroy enters or leaves a source file uncounted. Over every `.rs` file under src-tauri (but
//! `target/` and `gen/`) and every file under `scripts/`, the RAW text of each file, comments,
//! strings and this file included, is counted for three tokens, exactly as grep counts them:
//!
//! - verb:   `grep -o -E 'kill-(server|session|window)'`
//! - door:   `grep -o -w -E 'kill_(session|window|server)'`
//! - launch: `grep -o 'Command::new([^)]*tmux'` (on one line, to the first `)`; `find_tmux(`
//!   is not counted on its own)
//!
//! `TABLE` holds every non-zero count with what the occurrences are, in words. A destroy a test
//! runs is named by its ROUTE (board #231, ruling 231-1 (7)):
//! - private: the command names a server the test made (`-S`, `run_tmux_on(Some(..))`,
//!   `server.run`);
//! - scoped: a call through the global socket while the test holds `GlobalSocket::hold` and its
//!   `PrivateTmux`, so the global names that private server (tmux/test_support.rs; the order is
//!   pinned by tmux.rs's `a_private_tmux_destroys_before_its_scope_restores`);
//! - run-default: a call through the global with no held scope, so it reaches the run's default
//!   server. Under `pnpm run test:rust` that is a server under a fresh TMUX_TMPDIR with TMUX and
//!   TMUX_PANE dropped (scripts/test-rust.mjs; row "the test process cannot see the real tmux:
//!   TMUX/TMUX_PANE gone, TMUX_TMPDIR fresh" in scripts/test-rust.test.ts); inside the runner /tmp
//!   is the container's own tmpfs (scripts/isolated.mjs; row "the container's /tmp is its own
//!   tmpfs and no host path is mounted at or under it" in scripts/isolated.test.ts); a cargo test
//!   harness started on the host is refused before it runs (#282: scripts/cargo-runner.sh; row "a
//!   harness (its parent directory named deps), in every target shape, is refused by name with 96
//!   and not started; with the variable kept it runs with its arguments; any other executable runs
//!   unchanged (#282 (8))" in scripts/cargo-runner.test.ts), except on the routes testing.md names.
//! Other occurrences are data (never run), product, or a comment. The words are a DECLARATION
//! read in review; the row proves nothing about a call. Any count that differs, in either
//! direction, a file the table names that holds none, or a file that holds one the table does not
//! name, fails by name. NAMED LIMIT: nothing here holds a destroy's target EXACT (`=<name>:`,
//! through `tmux::exact_session`); a new destroy is a new counted line, and its target is read in
//! review.
use std::collections::BTreeMap;
use std::path::Path;

/// (file from the repository root, class, count, what they are). One number per file and class;
/// where kinds are mixed, the words give the split.
const TABLE: &[(&str, &str, usize, &str)] = &[
    ("src-tauri/src/server/hub_rpc/posted_tests.rs", "verb", 1, "private: Rig::replace's server.run kill-window on the PrivateTmux the test created (board #276)"),
    ("scripts/restore-acceptance.sh", "verb", 2, "private: both are tmux -S \"$SOCK\" on the rig's own socket"),
    ("scripts/test-rust.mjs", "verb", 2, "1 private (spawn tmux -S <its socket> kill-server), 1 a comment"),
    ("scripts/test-rust.test.ts", "verb", 1, "data: the recorded argv its row asserts"),
    ("scripts/live-targets.test.ts", "verb", 12, "data: the #292 inventory row's parser plants (text it parses), its stand-in's verb names and B2b's named set of acting verbs; this file starts no tmux"),
    ("src-tauri/src/agent_notifications.rs", "verb", 4, "1 private (run_tmux_on(Some(socket2))), 2 run-default (DshRig's drop: run_tmux kill-session of its own session, exact; a_refused_rig_delivery_says_why: run_tmux kill-window of a pane id it read), 1 a comment"),
    ("src-tauri/src/backends/dsh/dsh_tests.rs", "verb", 7, "run-default: run_tmux kill-session teardowns of sessions the test made, each exact"),
    ("src-tauri/src/backends/readiness.rs", "launch", 1, "product: the baseline probe of the running server"),
    ("src-tauri/src/backends/shared/tmux_guard.rs", "verb", 19, "product: the tmux guard's script text and its refusal messages"),
    ("src-tauri/src/backends/shared/tmux_guard_tests.rs", "launch", 3, "1 data (Rec: the guard in front of an inert recorder, ruling 209-4), 2 private (Rig: the guard in front of the real tmux on sockets the rig makes); its real() launches of tmux (Rig's run and its Drop) are not counted, the named limit in the tree"),
    ("src-tauri/src/backends/shared/tmux_guard_tests.rs", "verb", 35, "34 data (argument lists and shell lines handed to the guard and its recorder), 1 private (the rig's Drop: kill-server with -S on its own socket)"),
    ("src-tauri/src/gateway/setup.rs", "launch", 1, "product: display-message for the socket path"),
    ("src-tauri/src/login_env_tests.rs", "launch", 1, "private: find_tmux() with -S on the test's socket"),
    ("src-tauri/src/login_env_tests.rs", "verb", 1, "data: a verb login_env classifies"),
    ("src-tauri/src/main.rs", "door", 3, "run-default: the bin target's TestSession and t03 through the product's exact kill_session (a bin target cannot reach the lib's scope; not moved by #229)"),
    ("src-tauri/src/projects/capture.rs", "verb", 2, "1 private (a test's run_tmux_on(Some(sock))), 1 a comment"),
    ("src-tauri/src/projects/delivery/lifetime.rs", "verb", 5, "scoped: tests' run_tmux kill-window and kill-session, exact, under the Lifetime's PrivateTmux"),
    ("src-tauri/src/projects/foreground/takes_text_tests.rs", "verb", 1, "private: server.run on the Road's own PrivateTmux (#225)"),
    ("src-tauri/src/projects/managed.rs", "door", 1, "product: removing an agent's window"),
    ("src-tauri/src/projects/projects.rs", "door", 4, "2 product (down's kill_window, a doc mention), 2 run-default (two test guards' drop through the exact kill_session)"),
    ("src-tauri/src/projects/projects.rs", "verb", 1, "a comment"),
    ("src-tauri/src/projects/reconcile.rs", "door", 1, "product: reconcile's kill_session"),
    ("src-tauri/src/projects/restore.rs", "verb", 2, "comments"),
    ("src-tauri/src/projects/restore_run.rs", "verb", 18, "2 product (the executor's kill-window commands), 14 private (tests: server.run 13, run_tmux_on(Some(sock)) 1), 2 data (command strings its guard judges and refuses)"),
    ("src-tauri/src/projects/restore_run/tests/evidence_tests.rs", "verb", 2, "private: server.run"),
    ("src-tauri/src/projects/scratch.rs", "door", 6, "1 product (scratch's own teardown), 5 run-default (its tests through the exact kill_session)"),
    ("src-tauri/src/projects/scratch.rs", "verb", 1, "a comment"),
    ("src-tauri/src/projects/telemetry.rs", "verb", 1, "private: run_tmux_on(Some(server.socket()))"),
    ("src-tauri/src/server/frame_bound_tests.rs", "door", 2, "data: the frame bound's classification names the two destroy-door RPC methods (#265); nothing is called"),
    ("src-tauri/src/server/hub_rpc.rs", "door", 2, "1 product (the stop path's kill_window), 1 scoped (a_restart_before_the_slot_settles_brings_the_agent_back_in_its_own_home: kill_window of =<session>:<window>)"),
    ("src-tauri/src/server/hub_rpc.rs", "verb", 5, "3 private (Booting::window and its restart thread: run_tmux_on(Some(socket)); the failed-start case: server.run), 2 comments"),
    ("src-tauri/src/server/hub_rpc/held_stop_tests.rs", "verb", 2, "scoped: run_tmux kill-window of =<session>:plain, under each test's PrivateTmux"),
    ("src-tauri/src/server/hub_rpc/restart_tests.rs", "door", 2, "scoped: kill_window of =<session>:<window>, under each test's PrivateTmux (#315)"),
    ("src-tauri/src/server/mod.rs", "door", 1, "product: the server's method list"),
    ("src-tauri/src/server/rpc.rs", "door", 7, "4 product (the kill_session / kill_window RPC methods and their doors), 3 run-default (sessions_page_kills_record_the_persons_intent calls those RPCs: the window by its exact session and native id, the session by the exact door)"),
    ("src-tauri/src/tasks.rs", "door", 18, "3 product (the task paths' kill_window), 15 tests through the exact kill_session: 12 scoped (the seven that run the reaper, five more), 3 run-default (a_stale_finalizer_leaves_a_newer_transition_untouched, an_earlier_start_resuming_before_its_respawn_leaves_the_later_run_running, a_fresh_start_publishes_its_name_and_its_transition_together)"),
    ("src-tauri/src/tasks.rs", "verb", 2, "1 product (if_same_run's kill-window), 1 scoped (a_reaper_resuming_at_the_start_boundary_cannot_touch_the_new_run builds a kill-window command for a pane id it read and runs it through if_same_run)"),
    ("src-tauri/src/tasks/scheduled_tests.rs", "verb", 2, "data: the verbs its recorder row asserts a scheduled start never issues (board #297b, ruling 297-6 (1))"),
    ("src-tauri/src/tmux.rs", "door", 15, "2 product (the kill_session and kill_window definitions), 12 through the exact door: tmux::Scratch's pre-clean and drop 2, by the caller: run-default or scoped (scoped where the test holds its PrivateTmux before the Scratch, as hub_rpc.rs's rows do), its tests' calls 10 run-default, 1 a mention in an assert message"),
    ("src-tauri/src/tmux.rs", "launch", 2, "product: run_tmux_raw and the second launch path"),
    ("src-tauri/src/tmux.rs", "verb", 11, "2 product (kill_session's and kill_window's commands), 2 run-default (session_targets_are_exact_never_prefix_matches's pre-clean: run_tmux kill-session, exact), 3 data (an asserted message, a quoting row's two), 4 comments"),
    ("src-tauri/src/tmux/test_support.rs", "verb", 3, "1 private (destroy_private_server: kill-server with -S), 1 a doc comment, 1 its refusal message"),
    ("src-tauri/src/tmux_socket_pin_tests.rs", "door", 24, "data: this row's own header, table words and controls"),
    ("src-tauri/src/tmux_socket_pin_tests.rs", "launch", 6, "data: this row's own controls"),
    ("src-tauri/src/tmux_socket_pin_tests.rs", "verb", 23, "data: this row's own header, table words and controls"),
    ("src-tauri/tests/codex_models_path.rs", "launch", 1, "private: its tmux(socket, …) helper spells -S"),
    ("src-tauri/tests/codex_models_path.rs", "verb", 3, "1 private (through that helper), 1 a doc comment, 1 a message"),
];

const VERBS: [&str; 3] = ["kill-server", "kill-session", "kill-window"];
const DOORS: [&str; 3] = ["kill_session", "kill_window", "kill_server"];

/// The three counts of one text, as the grep lines in the header count them.
pub(crate) fn count(text: &str) -> [(&'static str, usize); 3] {
    let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    let verbs = VERBS.iter().map(|v| text.matches(v).count()).sum();
    let doors = DOORS
        .iter()
        .map(|d| text.match_indices(d).filter(|(at, _)| !word(text[..*at].chars().next_back()) && !word(text[at + d.len()..].chars().next())).count())
        .sum();
    // grep's leftmost-longest, non-overlapping matches of `Command::new([^)]*tmux` on each line:
    // a match runs to the LAST `tmux` before the first `)`, and the next search starts after it.
    let launches = text
        .lines()
        .map(|line| {
            let (mut n, mut from) = (0, 0);
            while let Some(at) = line[from..].find("Command::new(").map(|i| from + i) {
                let arg_at = at + "Command::new(".len();
                let arg = line[arg_at..].split(')').next().unwrap_or("");
                match arg.rfind("tmux") {
                    Some(i) => { n += 1; from = arg_at + i + "tmux".len() }
                    None => from = arg_at,
                }
            }
            n
        })
        .sum();
    [("verb", verbs), ("door", doors), ("launch", launches)]
}

/// Every file under `dir` that `keep` takes, but the directories in `skip` (whole paths).
fn files(dir: &Path, skip: &[std::path::PathBuf], keep: &dyn Fn(&Path) -> bool, out: &mut Vec<std::path::PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            if !skip.contains(&p) { files(&p, skip, keep, out) }
        } else if keep(&p) {
            out.push(p)
        }
    }
}

/// Every (file, class) → count over the row's scope, from the repository root `repo`.
pub(crate) fn derive(repo: &Path) -> BTreeMap<(String, &'static str), usize> {
    let mut all = Vec::new();
    // Only src-tauri's build artefacts are outside the scope; every file under scripts/ is in.
    files(&repo.join("src-tauri"), &[repo.join("src-tauri/target"), repo.join("src-tauri/gen")], &|p| p.extension().is_some_and(|x| x == "rs"), &mut all);
    files(&repo.join("scripts"), &[], &|_| true, &mut all);
    let mut out = BTreeMap::new();
    for f in &all {
        let text = String::from_utf8_lossy(&std::fs::read(f).unwrap()).to_string();
        let label = f.strip_prefix(repo).unwrap().display().to_string();
        for (class, n) in count(&text) {
            if n > 0 { out.insert((label.clone(), class), n); }
        }
    }
    out
}

/// What differs between the table and the tree, each line naming file, class, expected, found.
pub(crate) fn differences(found: &BTreeMap<(String, &'static str), usize>, table: &[(&str, &str, usize, &str)]) -> Vec<String> {
    let mut out = Vec::new();
    for (file, class, n, _) in table {
        let got = found.iter().find(|((f, c), _)| f == file && c == class).map_or(0, |(_, n)| *n);
        if got != *n { out.push(format!("{file} [{class}]: the table says {n}, the file holds {got}")) }
    }
    for ((file, class), n) in found {
        if !table.iter().any(|(f, c, ..)| f == file && c == class) { out.push(format!("{file} [{class}]: not in the table, the file holds {n}")) }
    }
    out
}

#[test]
fn every_tmux_launch_and_destroy_is_counted_in_the_table() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let diff = differences(&derive(repo), TABLE);
    assert!(
        diff.is_empty(),
        "a tmux launch or destroy entered or left a file uncounted; change the number and its words in TABLE in the same commit (testing.md § A Rust test reaches tmux only through a server it names): {diff:#?}"
    );
}

/// Every earlier witness the reading rows missed (validator, #229 notes 15, 16, 27, 34; the
/// reviewer, notes 17, 36) is a token here, and counts 1.
#[test]
fn every_earlier_witness_counts() {
    let one = |text: &str, class: &str| count(text).into_iter().find(|(c, _)| *c == class).map(|(_, n)| n);
    for (text, class) in [
        (r#"Command::new("tmux").env("-S","fixture").arg("kill-server").output();"#, "verb"),
        (r##"Command::new(real()).arg(r#"kill-server"#).output();"##, "verb"),
        (r#"fn teardown() { let _ = crate::tmux::kill_session("fixture"); }"#, "door"),
        ("#[test]\nfn top_level() { tmux::kill_window(\"=x:\").unwrap(); }\n", "door"),
        ("tmux kill-server>/dev/null\n", "verb"),
        ("spawn('tmux', [\n  'kill-server',\n]);\n", "verb"),
        (r#"crate::tmux::run_tmux_on(None, &["kill-server"]).unwrap();"#, "verb"),
        (r#"let _ = if_same_run(&t, true, &format!("kill-window -t {}", t.pane));"#, "verb"),
        ("let c = std::process::Command::new(crate::tmux::find_tmux());", "launch"),
        ("let c = Command::new(tmux_bin);", "launch"),
    ] {
        assert_eq!(one(text, class), Some(1), "{class} in {text:?}");
    }
    assert_eq!(count("tmux::kill_session(a); tmux::kill_session(b);")[1], ("door", 2), "two on a line are two");
    assert_eq!(count("pub fn kill_window(t: &str) {}")[1], ("door", 1), "a definition counts");
    assert_eq!(count("kill_sessions(); my_kill_session();")[1], ("door", 0), "a door is a whole word");
    assert_eq!(count("Command::new(real()).arg(\"x\")")[2], ("launch", 0), "the named limit: a program whose spelling does not say tmux");
    assert_eq!(count(r#"Command::new(Command::new("tmux").get_program().to_owned())"#)[2], ("launch", 1), "nested on one line: grep's one match");
    assert_eq!(count(r#"let (a, b) = (Command::new("tmux"), Command::new("tmux"));"#)[2], ("launch", 2), "two on a line are two");
}

/// The scope is every file under scripts/ and every .rs under src-tauri but its own target/ and
/// gen/ (validator, #229 note 43: a scripts/gen or scripts/target file was skipped by basename).
#[test]
fn the_scope_skips_only_src_tauris_build_artefacts() {
    let repo = crate::config::test_scratch("tmm-229-scope");
    let one = concat!("tmux kill", "-server\n");
    for f in ["scripts/plain.sh", "scripts/gen/a.sh", "scripts/target/b.sh", "scripts/node_modules/c.js", "src-tauri/src/plain.rs", "src-tauri/src/gen/d.rs", "src-tauri/target/e.rs", "src-tauri/gen/f.rs"] {
        std::fs::create_dir_all(repo.join(f).parent().unwrap()).unwrap();
        std::fs::write(repo.join(f), one).unwrap();
    }
    let found: Vec<String> = derive(&repo).into_keys().map(|(f, _)| f).collect();
    assert_eq!(found, ["scripts/gen/a.sh", "scripts/node_modules/c.js", "scripts/plain.sh", "scripts/target/b.sh", "src-tauri/src/gen/d.rs", "src-tauri/src/plain.rs"]);
    let _ = std::fs::remove_dir_all(&repo);
}

/// The table fails in both directions, naming file, class, expected and found.
#[test]
fn the_table_fails_by_name_both_ways() {
    let found: BTreeMap<(String, &'static str), usize> = [(("a.rs".to_string(), "verb"), 2), (("b.sh".to_string(), "verb"), 1)].into();
    let table = [("a.rs", "verb", 1, "x"), ("c.rs", "door", 1, "y")];
    assert_eq!(
        differences(&found, &table),
        ["a.rs [verb]: the table says 1, the file holds 2", "c.rs [door]: the table says 1, the file holds 0", "b.sh [verb]: not in the table, the file holds 1"]
    );
}
