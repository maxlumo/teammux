//! The kiro engine door (board #207), its launch-line segment (#487, #215) and the replay of stored lines (#215).
//! MOVED AS IT WAS from backends/kiro.rs at #215 round 2 (that file is near 2000 lines): TRUST_WORKSPACE,
//! reconcile_recipe_engine, reconcile_engine_in. WRITTEN NEW by #215: engine_flag/engine_segment/engine_segment_for
//! (the named harness and its version condition, the major an INPUT), installed_major, launch_major, home_major,
//! replay_path and replay_line_for.

use serde_json::{json, Value};
use std::path::Path;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use super::VERSION_PROGRAM;

/// The v3 engine's answer to its launch-time "Trust this workspace?" menu
/// (board #487, kiro-cli 2.34.0: "Skip the prompt for this launch only (V3
/// only)"). A managed pane is unattended, so the menu parked every relaunched
/// agent whose isolated home had never answered it.
pub(crate) const TRUST_WORKSPACE: &str = "--trust-workspace";

/// THE engine of one managed kiro agent (board #226, ruling 226-7 (A)): ONE declared fact, read by this one
/// function. The declaration is the agent's own home settings key `chat.agentEngine` (kiro's own key, ours to write,
/// `ENGINE_KEY`), written at the agent's SPAWN from the app-wide door and afterwards only by a person's move
/// (`set_agent_engine`); a start never rewrites it from the door, so changing `kiro_engine` moves nobody (a move
/// loses the conversation: V3 never resumes a V2 one, measured on #226). An agent spawned before #226 keeps what
/// its last launch actually carried, read from the stored shapes in this order: the settings key (every home since
/// #207 holds the engine its last start ran); else its recipe's line, through the ONE line parser `line_engine`
/// (`--v3` or `--agent-engine v3`: v3; `--v2` or `--agent-engine v2`: v2); else a recipe whose line names neither
/// flag: v2 (such a line ran v2: before kiro-cli 3 no flag was v2, #215). `None`: no settings and no recipe, a NEW
/// agent: the caller takes the app-wide door.
pub(crate) fn agent_engine(home: &Path) -> Option<String> {
    let settings = std::fs::read_to_string(home.join("settings").join("cli.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
    if let Some(e) = settings.as_ref().and_then(|v| v.get(super::ENGINE_KEY)).and_then(Value::as_str).filter(|e| matches!(*e, "v2" | "v3")) {
        return Some(e.to_string());
    }
    let cmd = std::fs::read_to_string(home.join("launch.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|r| r.get("cmd")?.as_str().map(str::to_string))?;
    Some(line_engine(&cmd).unwrap_or("v2").to_string())
}

/// The engine of a NEW agent or of one whose home declares none: the declaration, else the app-wide door.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn engine_of(home: &Path) -> String {
    agent_engine(home).unwrap_or_else(crate::config::kiro_engine)
}

/// THE line parser (board #226): the engine a kiro launch line names, or `None` when it names neither flag.
/// Called by `agent_engine` for a stored line, and by the resume and replay of the line about to run.
pub(crate) fn line_engine(cmd: &str) -> Option<&'static str> {
    let tokens: Vec<&str> = cmd.split_whitespace().collect();
    let named = |e: &str| tokens.iter().any(|t| *t == format!("--{e}")) || tokens.windows(2).any(|w| w[0] == "--agent-engine" && w[1] == e);
    if named("v3") { Some("v3") } else if named("v2") { Some("v2") } else { None }
}

/// The launch-line segment that NAMES the managed agent's harness (board #215): ` --v2`, or ` --v3 --trust-workspace`
/// when the app-wide engine door is open. A line that names none relies on the home's saved `chat.agentEngine`, and
/// kiro-cli 3.x shows a user who saved V2 a one-time "Switch to V3 / Keep V2" notice, which parked an unattended
/// pane (the leader, 12-08); "Kiro CLI skips the prompt when the launch already names a harness"
/// (kiro.dev/docs/cli/agent-harness, cited 2026-12-09, not measured: the no-network rig asks for a login first). The
/// door is `kiro_engine` in config.toml (`KIRO_ENGINE` overrides), read at spawn and at refresh: an agent takes the
/// new engine at its next restart (board #207). The trust flag rides with v3 because the prompt it answers is the v3
/// engine's (board #487). `major` is an INPUT (ruling 215-12): the caller read it before any section.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn engine_flag(home: &Path, major: Option<u64>) -> String {
    engine_segment_for(&engine_of(home), major)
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
    let engine = line_engine(cmd).unwrap_or("v2");
    reconcile_engine_in(cmd, &engine_segment_for(engine, major)).unwrap_or_else(|| cmd.to_string())
}

/// Bring a launch recipe's engine segment in line with the agent's declared engine (`agent_engine`; the door only for
/// a home that declares none): every older spelling of a harness choice
/// (`--agent-engine <x>`, `--v2`, `--v3`, `--trust-workspace`) goes, and the door's segment is put at the end, or just
/// before a trailing `kick` (#487 P2-A) — so a recipe written before #215 names its harness at its next start (kiro
/// refuses `--v2`/`--v3` beside `--agent-engine`). Exact token surgery on the recorded line, like
/// `migrate_launch_model`. The caller holds the home's section (board #226 (C): kiro's `refresh` writes the settings
/// and the line under that one owner, as a move does).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn reconcile_recipe_engine(section: &crate::projects::recipe::RecipeSection, home: &Path, major: Option<u64>) -> Result<bool, String> {
    // Through the recipe's one door (board #384): the read is inside the
    // home's section and only `cmd` changes, so a team move is never undone.
    // `major` was read by the refresh before any section (ruling 215-12): nothing is observed here.
    // The AGENT's declared engine (board #226), never the door's: a start moves nobody.
    let flag = engine_flag(home, major);
    crate::projects::recipe::update_in(section, |slot| {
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

/// A person's MOVE of one agent to another engine (board #226 (B), `tmm agent engine`; ruling 226-10 (C)): the PAIR
/// changes or nothing does. The pair is the declaration (the settings key `ENGINE_KEY`, the one door that writes it
/// after the spawn) and the stored line (the recipe's `cmd`, which `tmm project up` and the restore replay). Both are
/// written under the home's ONE owner, its recipe section (`recipe::recipe_section`, board #384), which every other
/// writer of this pair holds: the spawn's materialize, the restart's `refresh_agent` (render_kiro inside it) and
/// kiro's `refresh` (settings, reconcile, backfill). `Ok(false)` ONLY when both already say `engine`; a pair that
/// disagrees is brought into agreement. When the second write fails the first is put back; if that fails too, the
/// error names both paths and says they disagree. An unreadable or non-object settings file, an unreadable recipe,
/// or a recipe with no usable line (none, no `cmd`, not a string, empty), is refused with nothing changed. The caller restarts a running agent and says the conversation starts
/// fresh.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn move_engine(home: &Path, name: &str, workspace: &Path, engine: &str) -> Result<bool, String> {
    if !matches!(engine, "v2" | "v3") {
        return Err(format!("the engine is v2 or v3, not '{engine}'"));
    }
    // A separate process, read before the section (ruling 215-12).
    let major = home_major(home, workspace);
    let section = crate::projects::recipe::recipe_section(home);
    let path = home.join("settings").join("cli.json");
    // An existing settings file that cannot be read or is not a JSON object is REFUSED, never replaced: its bytes are
    // the person's to recover (validator, #226 note 32 (5)). Absent: a new object.
    let before = match std::fs::read_to_string(&path) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("'{name}': {} cannot be read ({e}); nothing was changed", path.display())),
    };
    let mut root = match &before {
        Some(t) => serde_json::from_str::<Value>(t).ok().filter(Value::is_object)
            .ok_or_else(|| format!("'{name}': {} is not a JSON object; nothing was changed", path.display()))?,
        None => json!({}),
    };
    let recipe = section.read().map_err(|e| format!("'{name}': {e}; nothing was changed"))?;
    // A recipe the move cannot use is refused before either write (ruling 226-11 (C), validator note 53): none, no
    // `cmd`, a `cmd` that is not a string, an empty one. Without a line there is nothing to replay, so the pair
    // cannot be made to agree.
    let recipe_path = home.join("launch.json");
    let line = match recipe.as_ref().map(|r| r.get("cmd")) {
        None => return Err(format!("'{name}': {} does not exist, so there is no line to move; nothing was changed", recipe_path.display())),
        Some(Some(Value::String(c))) if !c.trim().is_empty() => c.as_str(),
        Some(_) => return Err(format!("'{name}': {} holds no usable line (its cmd is missing, empty or not a string); nothing was changed", recipe_path.display())),
    };
    let declared = root.get(super::ENGINE_KEY).and_then(Value::as_str) == Some(engine);
    let next_line = Some(line).filter(|c| line_engine(c).unwrap_or("v2") != engine).and_then(|c| reconcile_engine_in(c, &engine_segment_for(engine, major)));
    if declared && next_line.is_none() {
        return Ok(false);
    }
    if !declared {
        root.as_object_mut().expect("an object").insert(super::ENGINE_KEY.into(), json!(engine));
        std::fs::create_dir_all(home.join("settings")).map_err(|e| format!("'{name}': {e}; nothing was changed"))?;
        super::shared::write_atomic(&path, &serde_json::to_string_pretty(&root).unwrap()).map_err(|e| format!("'{name}': {e}; nothing was changed"))?;
    }
    let Some(next) = next_line else { return Ok(true) };
    let written = crate::projects::recipe::update_in(&section, |slot| {
        if let Some(r) = slot.as_mut() {
            r["cmd"] = json!(next);
        }
    });
    let Err(e) = written else { return Ok(true) };
    if declared {
        return Err(format!("'{name}': {e}; nothing was changed"));
    }
    let undo = match &before {
        Some(t) => super::shared::write_atomic(&path, t),
        None => std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display())),
    };
    match undo {
        Ok(()) => Err(format!("'{name}': {e}; nothing was changed")),
        Err(u) => Err(format!("'{name}': {e}; putting {} back failed too ({u}), so {} and {} now DISAGREE: the settings say {engine}, the line does not", path.display(), path.display(), home.join("launch.json").display())),
    }
}
