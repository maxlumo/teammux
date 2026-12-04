//! Board #76 (reviewer's retro on #70; ruling 76-1): the codex model list through the PRODUCTION
//! library, end to end: config.toml -> the baseline login shell -> the real `tmm readiness-probe`
//! helper -> `codex debug models` -> the frame parse -> the cache -> `projects::models::answer`.
//! `cargo test --lib` cannot see this path: there `listed_by_codex` is the cfg(test) stand-in and
//! the helper's PATH is a fixture dir. An integration test links the library as shipped. In
//! November a probe linked a stale library because `cargo test --lib` rebuilt only its own test
//! binary, so the linked build's commit is asserted equal to the checkout's HEAD before any
//! result is read.
//!
//! The helper is found beside the CALLER's executable (`spawn::tmm_dir`), so this test stages a
//! copy of itself and of the real `tmm` (CARGO_BIN_EXE_tmm) in a private directory, with a fake
//! `codex` beside them, and runs that copy for the cases.
//!
//! tmux (incident #192, 2026-12-03): the copy starts a PRIVATE server. Every tmux call names its
//! socket with `-S <the path this test created>`, the kill included, and a guard kills it on every
//! exit path. The row refuses to start anywhere but the isolated runner, before any tmux work.
#![cfg(target_os = "linux")]

use std::path::{Path, PathBuf};
use std::process::Command;

const ROW: &str = "the_codex_model_list_reaches_answer_through_the_real_helper";
const CHILD: &str = "CODEX_MODELS_PATH_CHILD";

/// Inside the isolated runner: its marker AND a container (scripts/isolation-guard.mjs's rule).
fn inside_runner() -> bool {
    std::env::var("ISOLATED_RUNNER").as_deref() == Ok("1") && Path::new("/.dockerenv").exists()
}

/// The checkout's HEAD, read from git at RUN time (ruling 76-2): never SOURCE_COMMIT, the input
/// build.rs stamps COMMIT from, so a stale stamp cannot agree with itself. Unreadable fails by name.
fn checkout_head() -> String {
    let out = Command::new("git").args(["rev-parse", "--short=8", "HEAD"]).current_dir(env!("CARGO_MANIFEST_DIR")).output().expect("git runs");
    assert!(out.status.success(), "the checkout's HEAD cannot be read: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

/// `tmux -S <socket> args…`, the one way this file calls tmux.
fn tmux(socket: &Path, args: &[&str]) -> std::process::Output {
    Command::new("tmux").arg("-S").arg(socket).args(args).output().expect("tmux runs")
}

/// `tmux -S <socket> kill-server`, then CONFIRM the server is gone: tmux answers 'no server
/// running' (the socket file is left) or cannot connect to an absent socket. Anything else within
/// 5 s is an unknown cleanup, an Err that fails the test (ruling 76-2).
/// The kill's own answer is kept (ruling 76-2 (3), validator note 28): a kill that failed for any
/// reason but absence FAILS the test even when the server is then confirmed gone. Returns whether
/// absence was confirmed (the stage may then be removed) and every problem seen.
fn stop_server(socket: &Path) -> (bool, Result<(), String>) {
    let absent = |err: &str| err.contains("no server running") || (err.contains("error connecting to") && err.contains("No such file or directory"));
    let kill = tmux(socket, &["kill-server"]);
    let kill_err = String::from_utf8_lossy(&kill.stderr).trim().to_string();
    let kill_says = if kill.status.success() || absent(&kill_err) { None } else { Some(format!("kill-server failed ({}): {kill_err:?}", kill.status)) };
    let mut last = String::new();
    for _ in 0..50 {
        let r = tmux(socket, &["list-sessions"]);
        last = String::from_utf8_lossy(&r.stderr).trim().to_string();
        if !r.status.success() && absent(&last) {
            return (true, kill_says.map_or(Ok(()), |k| Err(format!("the private server at {} is gone, but {k}", socket.display()))));
        }
        std::thread::sleep(std::time::Duration::from_millis(100)); // wait: the killed private server is gone, re-read every 100 ms up to 5 s
    }
    (false, Err(format!("the private server at {} is not confirmed gone: {last:?}{}", socket.display(), kill_says.map(|k| format!("; {k}")).unwrap_or_default())))
}

/// The parent's stage, owned from the moment it exists (reviewer note 18, validator note 22): any
/// unwind after that (a copy, the spawn, a later assert) removes it in Drop. Its socket, if the
/// copy left one, is confirmed gone first; when that cannot be confirmed the directory is KEPT and
/// said, since its socket state is unknown. The normal path calls `finish` and asserts its result.
struct Stage {
    dir: PathBuf,
    done: bool,
}
impl Stage {
    fn finish(&mut self) -> Result<(), String> {
        self.done = true;
        let socket = self.dir.join("tmux.sock");
        let (gone, said) = if socket.exists() { stop_server(&socket) } else { (true, Ok(())) };
        if !gone {
            return said; // the socket's state is unknown: the directory is kept
        }
        // Confirmed gone: the stage is removed, and a failed kill still fails the test.
        let removed = std::fs::remove_dir_all(&self.dir).map_err(|e| format!("the stage {} was not removed: {e}", self.dir.display()));
        match (said, removed) {
            (Ok(()), r) => r,
            (Err(k), Ok(())) => Err(k),
            (Err(k), Err(r)) => Err(format!("{k}; {r}")),
        }
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        if !self.done {
            if let Err(e) = self.finish() {
                eprintln!("[codex-models-path] cleanup after a failure: {e}; the stage is kept");
            }
        }
    }
}

/// The copy's server, stopped on every exit path: explicitly (its result asserted) after the cases,
/// or by this guard when a case panicked (that test is failing already).
struct Server {
    socket: PathBuf,
    stopped: bool,
}
impl Drop for Server {
    fn drop(&mut self) {
        if !self.stopped {
            if let (_, Err(e)) = stop_server(&self.socket) {
                eprintln!("[codex-models-path] {e}");
            }
        }
    }
}

#[test]
fn the_codex_model_list_reaches_answer_through_the_real_helper() {
    // Before either branch (reviewer note 9): an inherited child flag must not reach the cases.
    assert!(inside_runner(), "this row runs only inside the isolated runner: node scripts/isolated.mjs -- pnpm run test:rust");
    if std::env::var_os(CHILD).is_some() {
        return cases();
    }
    // HEAD before anything is made (validator note 22): its failure leaves nothing behind.
    let head = checkout_head();
    // The stage: a copy of this executable and of the real tmm, side by side (copies: current_exe
    // resolves a link to its target's directory). Owned by its guard from its creation.
    let stage = tmux_mobile::config::test_scratch("cmp");
    let _ = std::fs::remove_dir_all(&stage);
    std::fs::create_dir_all(&stage).unwrap();
    let mut owned = Stage { dir: stage.clone(), done: false };
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&stage, std::fs::Permissions::from_mode(0o700)).unwrap();
    let me = stage.join("codex-models-path");
    std::fs::copy(std::env::current_exe().unwrap(), &me).unwrap();
    std::fs::copy(env!("CARGO_BIN_EXE_tmm"), stage.join("tmm")).unwrap();
    let home = stage.join("home");
    std::fs::create_dir_all(home.join("codex")).unwrap();
    let out = Command::new(&me)
        .args(["--exact", ROW, "--nocapture", "--test-threads=1"])
        .env(CHILD, "1")
        .env("HOME", &home)
        .env("CODEX_HOME", home.join("codex"))
        .env("CHECK_HEAD", &head)
        .env_remove("TMUX")
        .env_remove("TMUX_PANE")
        .env_remove("TMUX_SOCKET")
        .output()
        .unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    println!("{text}");
    // The copy stopped its server; whatever it left, by its exact path, is confirmed gone here
    // before the stage (its socket's directory) is removed. An unknown cleanup fails the row.
    let cleanup = owned.finish();
    assert!(out.status.success(), "the staged copy failed");
    cleanup.unwrap_or_else(|e| panic!("cleanup: {e}"));
    // The copy ran THIS row (libtest's summary) and reached every case's line: a setup that passed
    // without the cases is not a pass.
    assert!(text.contains("test result: ok. 1 passed; 0 failed"), "the staged copy ran the row");
    for case in ["1100-valid-ids:", "invalid-and-overlong-ids:", "frame-overflow:", "the private server is confirmed gone"] {
        assert!(text.contains(&format!("[codex-models-path] {case}")), "the staged copy reached case {case}");
    }
}

/// The staged copy: identity first, then a private tmux, then one line per case.
fn cases() {
    let head = std::env::var("CHECK_HEAD").expect("CHECK_HEAD");
    let linked = tmux_mobile::build_info::COMMIT;
    println!("[codex-models-path] linked production commit: {linked}; checkout HEAD: {head}");
    assert_eq!(linked, head, "the linked production library is not the checkout's HEAD");
    let stage = std::env::current_exe().unwrap().parent().unwrap().to_path_buf();
    assert!(stage.join("tmm").is_file(), "the real tmm is not beside this copy: the helper would be missing");
    let codex_home = PathBuf::from(std::env::var("CODEX_HOME").unwrap());
    let catalogue = stage.join("catalogue.json");
    let served = stage.join("served.log");
    // The fake codex: only `debug models`, and it records the size of what it served.
    std::fs::write(
        stage.join("codex"),
        format!("#!/bin/sh\n[ \"$*\" = 'debug models' ] || exit 2\nwc -c < '{c}' >> '{s}'\ncat '{c}'\n", c = catalogue.display(), s = served.display()),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(stage.join("codex"), std::fs::Permissions::from_mode(0o755)).unwrap();

    let socket = stage.join("tmux.sock");
    let started = tmux(&socket, &["-f", "/dev/null", "new-session", "-d", "-s", "codex-models"]);
    assert!(started.status.success(), "the private tmux server: {}", String::from_utf8_lossy(&started.stderr));
    let mut server = Server { socket: socket.clone(), stopped: false };
    assert!(tmux(&socket, &["set-option", "-g", "default-shell", "/bin/bash"]).status.success());
    tmux_mobile::tmux::set_socket(Some(socket.display().to_string()));

    let run = |tag: &str, slugs: &[String]| {
        let entries: Vec<String> = slugs.iter().map(|s| serde_json::json!({ "slug": s, "visibility": "list" }).to_string()).collect();
        std::fs::write(&catalogue, format!("{{\"models\":[{}]}}", entries.join(","))).unwrap();
        // A new config text per case: a new cache stamp, so each case asks codex.
        std::fs::write(codex_home.join("config.toml"), format!("model = \"m0\"\nmodel_provider = \"ust\"\n# {tag}\n")).unwrap();
        let before = std::fs::read_to_string(&served).unwrap_or_default().lines().count();
        let answer = tmux_mobile::projects::models::answer("codex");
        let sizes: Vec<u64> = std::fs::read_to_string(&served).unwrap_or_default().lines().skip(before).filter_map(|l| l.trim().parse().ok()).collect();
        assert!(tmux_mobile::projects::models::validate("codex", "typed-outside-list").is_ok(), "{tag}: a typed id outside the list is accepted");
        (answer, sizes)
    };

    let (a, served1) = run("1100-valid-ids", &(0..1100).map(|i| format!("m{i}")).collect::<Vec<_>>());
    assert_eq!(served1.len(), 1, "case 1: codex served the catalogue once: {served1:?}");
    let ids = a["models"].as_array().expect("case 1: a list reaches the answer");
    assert_eq!((ids.len(), a["kind"].as_str(), a["complete"].as_bool(), a["list_reason"].as_str()), (1024, Some("suggestions"), Some(false), Some("overflow")), "case 1: {a}");
    assert_eq!((ids[0].as_str(), ids[1023].as_str()), (Some("m0"), Some("m1023")), "case 1: the first 1024, in order");
    println!("[codex-models-path] 1100-valid-ids: models=1024 (m0..m1023), kind=suggestions, complete=false, list_reason=overflow; typed id accepted");

    let (a, served2) = run("invalid-and-overlong-ids", &["m0".into(), "x".repeat(257), "bad\nmodel".into(), "m1".into()]);
    assert_eq!(served2.len(), 1, "case 2: codex served the catalogue once: {served2:?}");
    assert_eq!(a["models"], serde_json::json!(["m0", "m1"]), "case 2: the overlong and the control-character ids are discarded: {a}");
    assert_eq!((a["complete"].as_bool(), a["list_reason"].as_str()), (Some(false), Some("overflow")), "case 2: the incomplete warning stays: {a}");
    println!("[codex-models-path] invalid-and-overlong-ids: models=[m0, m1], complete=false, list_reason=overflow; typed id accepted");

    let (a, served3) = run("frame-overflow", &(0..1500).map(|i| format!("{i}{}", "x".repeat(300))).collect::<Vec<_>>());
    assert!(served3.len() == 1 && served3[0] > 300 * 1024, "case 3: codex served the oversized catalogue (the helper ran): {served3:?}");
    assert_eq!((a["models"].clone(), a["list_reason"].as_str()), (serde_json::Value::Null, Some("cli_failed")), "case 3: a frame over the byte cap fails whole: {a}");
    println!("[codex-models-path] frame-overflow: codex served {} bytes; models=null, list_reason=cli_failed; typed id accepted", served3[0]);
    server.stopped = true;
    stop_server(&socket).1.unwrap_or_else(|e| panic!("cleanup: {e}"));
    println!("[codex-models-path] the private server is confirmed gone");
}
