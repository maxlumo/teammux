//! The kiro engine door (board #207), its launch-line segment (#487, #215) and the replay of stored lines (#215).
//! MOVED AS IT WAS from backends/kiro.rs at #215 round 2 (that file is near 2000 lines): TRUST_WORKSPACE,
//! reconcile_recipe_engine, reconcile_engine_in. WRITTEN NEW by #215: engine_flag/engine_segment/engine_segment_for
//! (the named harness and its version condition, the major an INPUT), installed_major, launch_major, home_major,
//! replay_path and replay_line_for.

use serde_json::{json, Value};
use std::path::Path;

use super::launch_engine_is_v3;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use super::VERSION_PROGRAM;

/// The v3 engine's answer to its launch-time "Trust this workspace?" menu
/// (board #487, kiro-cli 2.34.0: "Skip the prompt for this launch only (V3
/// only)"). A managed pane is unattended, so the menu parked every relaunched
/// agent whose isolated home had never answered it.
pub(crate) const TRUST_WORKSPACE: &str = "--trust-workspace";

/// The launch-line segment that NAMES the managed agent's harness (board #215): ` --v2`, or ` --v3 --trust-workspace`
/// when the app-wide engine door is open. A line that names none relies on the home's saved `chat.agentEngine`, and
/// kiro-cli 3.x shows a user who saved V2 a one-time "Switch to V3 / Keep V2" notice, which parked an unattended
/// pane (the leader, 12-08); "Kiro CLI skips the prompt when the launch already names a harness"
/// (kiro.dev/docs/cli/agent-harness, cited 2026-12-09, not measured: the no-network rig asks for a login first). The
/// door is `kiro_engine` in config.toml (`KIRO_ENGINE` overrides), read at spawn and at refresh: an agent takes the
/// new engine at its next restart (board #207). The trust flag rides with v3 because the prompt it answers is the v3
/// engine's (board #487). `major` is an INPUT (ruling 215-12): the caller read it before any section.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn engine_flag(major: Option<u64>) -> String {
    engine_segment_for(&crate::config::kiro_engine(), major)
}

/// The PATH a STORED line replays under: the recipe's own PATH when it recorded one (the very PATH its pane runs
/// with), else the PATH a new pane gets (`shared::pane_path` of no env).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn replay_path(home: Option<&Path>) -> String {
    let recorded = home.and_then(|h| std::fs::read_to_string(h.join("launch.json")).ok()).and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|r| {
        r.get("env")?.as_array()?.iter().filter_map(|p| p.as_array()).rev().find(|p| p.first().and_then(Value::as_str) == Some("PATH"))?.get(1)?.as_str().map(str::to_string)
    });
    recorded.unwrap_or_else(|| super::shared::pane_path(&[]))
}

/// The pure half: the segment for an engine name (anything but v3 is v2) and the installed kiro-cli's major version
/// (ruling 215-4, the reviewer's P2-4): `--v2`/`--v3` are named only on kiro-cli 3 or newer, where the notice lives;
/// an older or unreadable version keeps the line it had before #215 (no segment for v2, `--agent-engine v3
/// --trust-workspace` for v3), so a kiro that does not know the flags is never handed them.
pub(crate) fn engine_segment_for(engine: &str, major: Option<u64>) -> String {
    let named = major.is_some_and(|m| m >= 3);
    match (engine, named) {
        ("v3", true) => format!(" --v3 {TRUST_WORKSPACE}"),
        ("v3", false) => format!(" --agent-engine v3 {TRUST_WORKSPACE}"),
        (_, true) => " --v2".to_string(),
        (_, false) => String::new(),
    }
}

/// NEW (#215, rulings 215-8, 215-9, 215-12): the major of the kiro-cli a pane on `path` started in `dir` runs, read
/// by the one reader (`shared::installed_version_on`: the system's own lookup on that PATH from that directory, so a
/// relative PATH entry names the pane's own binary; `--version`, bounded to 10 s). Called by the operation that
/// builds the line, ONCE, before any section is taken (`launch_major`, `home_major`), never by the render or the
/// replay, which take the major as an argument. No memory: a failed probe is unknown for that operation.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn installed_major(path: &str, dir: &Path) -> Option<u64> {
    super::shared::installed_version_on(VERSION_PROGRAM, path, Some(dir)).and_then(|v| v.split('.').next()?.parse().ok())
}

/// The major for a NEW kiro pane of `backend` in `workspace` (a spawn): read on the PATH a new pane gets, in the
/// directory it starts in; None without a probe for any other backend.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn launch_major(backend: &str, workspace: &Path) -> Option<u64> {
    (backend == "kiro").then(|| installed_major(&super::shared::pane_path(&[]), workspace)).flatten()
}

/// The major for the STORED kiro line of `home` in `workspace` (a refresh, a re-render, a replay): read on the PATH
/// its recipe recorded, in the directory its pane starts in; None without a probe when the recipe is another
/// backend's.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn home_major(home: &Path, workspace: &Path) -> Option<u64> {
    let backend = std::fs::read_to_string(home.join("launch.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|r| r.get("backend")?.as_str().map(str::to_string));
    matches!(backend.as_deref(), Some("kiro") | None).then(|| installed_major(&replay_path(Some(home)), workspace)).flatten()
}

/// A STORED line as it is replayed (ruling 215-5, validator note 16: the restore's exact resume and `project up`
/// replay the recorded line without a refresh; `project up` with another backend's conversation too, ruling 215-6):
/// the engine THAT line recorded is kept (never today's door, so a replay never crosses engines) and spelled the way
/// `engine_segment_for` spells it for `major`, in both directions; with the major unknown the stored line is replayed
/// as stored. Pure: the caller read `major` (`home_major`) before any section.
pub(crate) fn replay_line_for(cmd: &str, major: Option<u64>) -> String {
    // Unknown: the stored line as stored (ruling 215-7 (a)). A known version, older or newer, gets the ONE reconcile
    // for the line's own engine, which leaves a line already in that spelling as it is (the reviewer's note on
    // validator note 23: no second branch).
    if major.is_none() {
        return cmd.to_string();
    }
    let engine = if launch_engine_is_v3(cmd) { "v3" } else { "v2" };
    reconcile_engine_in(cmd, &engine_segment_for(engine, major)).unwrap_or_else(|| cmd.to_string())
}

/// Bring a launch recipe's engine segment in line with the door: every older spelling of a harness choice
/// (`--agent-engine <x>`, `--v2`, `--v3`, `--trust-workspace`) goes, and the door's segment is put at the end, or just
/// before a trailing `kick` (#487 P2-A) — so a recipe written before #215 names its harness at its next start (kiro
/// refuses `--v2`/`--v3` beside `--agent-engine`). Exact token surgery on the recorded line, like
/// `migrate_launch_model`.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn reconcile_recipe_engine(home: &Path, major: Option<u64>) -> Result<bool, String> {
    // Through the recipe's one door (board #384): the read is inside the
    // home's section and only `cmd` changes, so a team move is never undone.
    // `major` was read by the refresh before any section (ruling 215-12): nothing is observed here.
    let flag = engine_flag(major);
    crate::projects::recipe::update_recipe(home, |slot| {
        let Some(recipe) = slot.as_mut() else { return false };
        let Some(cmd) = recipe.get("cmd").and_then(Value::as_str) else { return false };
        let Some(next) = reconcile_engine_in(cmd, &flag) else { return false };
        recipe["cmd"] = json!(next);
        true
    })
}

/// The pure half: `Some(new line)` when the engine segment has to change.
pub(crate) fn reconcile_engine_in(cmd: &str, flag: &str) -> Option<String> {
    let before: Vec<&str> = cmd.split_whitespace().collect();
    let mut tokens: Vec<&str> = Vec::with_capacity(before.len());
    let mut skip_value = false;
    for t in &before {
        if skip_value {
            skip_value = false;
            continue;
        }
        match *t {
            "--agent-engine" => skip_value = true,
            "--v2" | "--v3" | TRUST_WORKSPACE => {}
            _ => tokens.push(t),
        }
    }
    let at = if tokens.last() == Some(&"kick") { tokens.len() - 1 } else { tokens.len() };
    tokens.splice(at..at, flag.split_whitespace());
    (tokens != before).then(|| tokens.join(" "))
}

