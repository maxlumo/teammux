//! Board #285, ruling 285-2 (2): long-echo's tap is controlled against the REAL writer. The helper's text comes from
//! the product (`AgentNotificationHub::ensure_helper`, the template the gateway writes), and the tap is put into it by
//! long-echo's own `tapped` and `put_tap`, cut out of `docker/live/long-echo-lib.sh` (never written again here). Then the
//! tapped helper runs with one payload: with a tap directory it can write, the payload lands in the inbox and in the
//! tap; with one it cannot write, in the inbox only, which is the case long-echo's cell calls `tap-missed`. A shell
//! and the helper run; the helper's tmux probe needs `$TMUX`, which is not set, so no tmux runs.
use crate::agent_notifications::AgentNotificationHub;

/// The helper's file name under its root (the gateway's `tmux-mobile-agent-notify`).
const HELPER: &str = "tmux-mobile-agent-notify";
/// The line of the template the tap's pattern anchors on.
const ANCHOR: &str = "IFS= read -r payload || true";

/// long-echo's `tapped` line and `put_tap` function, as the file holds them.
fn tap_functions() -> String {
    let block = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docker/live/long-echo-lib.sh")).expect("long-echo-lib.sh");
    let tapped = block.lines().find(|l| l.trim_start().starts_with("tapped() {")).expect("tapped()").to_string();
    let start = block.find("  put_tap() {\n").expect("put_tap()");
    let end = start + block[start..].find("\n  }\n").expect("put_tap's end") + "\n  }\n".len();
    format!("{tapped}\n{}", &block[start..end])
}

fn files(dir: &std::path::Path) -> usize {
    std::fs::read_dir(dir).map(|d| d.filter_map(Result::ok).filter(|e| e.file_name().to_string_lossy().ends_with(".json")).count()).unwrap_or(0)
}

/// One run of the tapped helper: (envelopes in the inbox, payloads in the tap).
fn run(writable: bool) -> (usize, usize) {
    let root = crate::config::test_scratch("le285-tap");
    std::fs::create_dir_all(&root).unwrap();
    let hub = AgentNotificationHub::load_at(root.join("agent-notifications"));
    hub.ensure_helper().expect("the product writes its helper");
    let helper = root.join("agent-notifications").join(HELPER);
    let text = std::fs::read_to_string(&helper).unwrap();
    assert_eq!(text.lines().filter(|l| *l == ANCHOR).count(), 1, "the template holds the anchored line once");
    let tap = root.join("tap");
    std::fs::create_dir_all(&tap).unwrap();
    use std::os::unix::fs::PermissionsExt;
    if !writable {
        std::fs::set_permissions(&tap, std::fs::Permissions::from_mode(0o555)).unwrap();
        // A runner that can write a read-only directory (root) cannot run this case: said by name, never a false red.
        assert!(std::fs::write(tap.join("probe"), "").is_err(), "this row needs a runner that is not root: the read-only tap directory was writable");
    }
    let put = std::process::Command::new("bash")
        .arg("-c")
        .arg(format!("{}\nput_tap && tapped", tap_functions()))
        .env("helper", &helper)
        .env("tap", &tap)
        .status()
        .expect("bash");
    assert!(put.success(), "long-echo's put_tap taps the product's helper");
    let tapped = std::fs::read_to_string(&helper).unwrap();
    assert_eq!(tapped.lines().filter(|l| l.ends_with("# long-echo tap")).count(), 1, "one tap line");
    let payload = r#"{"hook_event_name":"UserPromptSubmit","prompt":"LE285-CONTROL"}"#;
    let mut child = std::process::Command::new("sh")
        .arg(&helper)
        .arg("codex")
        .env("TMUX_PANE", "%1")
        .env_remove("TMUX")
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("the helper");
    use std::io::Write;
    child.stdin.take().unwrap().write_all(format!("{payload}\n").as_bytes()).unwrap();
    assert!(child.wait().unwrap().success(), "the helper exits 0");
    let counts = (files(&root.join("agent-notifications").join("inbox")), files(&tap));
    std::fs::set_permissions(&tap, std::fs::Permissions::from_mode(0o755)).unwrap();
    let _ = std::fs::remove_dir_all(&root);
    counts
}

#[test]
fn the_real_helper_tapped_by_long_echo_writes_the_tap_and_still_the_inbox_when_the_tap_cannot_be_written() {
    assert_eq!(run(true), (1, 1), "a tap it can write: the inbox and the tap");
    assert_eq!(run(false), (1, 0), "a tap it cannot write: the inbox only (long-echo's tap-missed)");
}
