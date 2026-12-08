//! Backend settings (board #207; design docs/exec-plans/2026-12-07-backend-settings.md §2, §2b, slice 1).
//!
//! A person sets a backend's key in the app (slice 1: dsh and kiro) or with `tmm`; it is kept in the
//! store (`projects::store::backend_settings`) and given only to that
//! backend's MANAGED agents when they start, through ONE door: the launch
//! line runs `tmm secret-exec` (`exec`), which checks the launch and puts the
//! key into the launched CLI's environment only. The recipe holds the
//! revision, never a value (`stamp`), and a line is wrapped only for a
//! backend that has had a setting (`wrap`): revision 0 launches with the
//! line it always had, byte for byte (ruling 207-1 (3)).
//!
//! What a backend accepts is declared here per backend (`decl`); the plan a
//! launch follows, and that readiness reads, is `plan::effective`.

pub mod exec;
pub mod plan;

use super::Backend;
use serde_json::Value;
use std::path::Path;

/// What one backend accepts in slice 1: its secret names, the one built-in
/// destination they are bound to (no editable endpoint in this slice, ruling
/// 204-2 (4)), and the program its MANAGED launch runs, which the helper
/// alone may exec with them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decl {
    pub secrets: &'static [&'static str],
    pub destination: &'static str,
    pub program: &'static str,
}

/// The backend's declaration, or `None` for one that takes no settings yet.
pub fn decl(b: Backend) -> Option<Decl> {
    match b {
        // dsh's deepseek route reads its key from the environment (dsh.rs § auth). Its managed pane is
        // `exec zsh -i`, and each turn is a fresh dsh that the shell starts: the shell is the one process that
        // lives for the incarnation, so it is what the helper starts (ruling 207-1 (2)).
        Backend::Dsh => Some(Decl { secrets: &[super::dsh::KEY_ENV], destination: "deepseek-official (built-in endpoint)", program: "zsh" }),
        // kiro is AWS-hosted with no endpoint to choose; KIRO_API_KEY is its documented key (design §1).
        Backend::Kiro => Some(Decl { secrets: &["KIRO_API_KEY"], destination: "kiro (built-in)", program: "kiro-cli" }),
        // Not codex (ruling 207-2): measured on codex-cli 0.166.0 (#207 rig run2), its built-in openai provider does
        // not read OPENAI_API_KEY from the environment (exec sends no Authorization; the TUI opens its browser
        // sign-in), so no measured door puts an app-kept key into a managed codex.
        _ => None,
    }
}

/// The (name, destination) pairs the store checks a write against.
pub fn declared(d: &Decl) -> Vec<(&'static str, &'static str)> {
    d.secrets.iter().map(|n| (*n, d.destination)).collect()
}

/// The environment variable the helper sets on the CLI it starts: `<backend>:<revision>`, never a value. The
/// notify helper copies it into every envelope that incarnation produces (ruling 207-1 (1)); the consumer
/// credits it only when the prefix is the envelope's own backend (`launched_revision`).
pub const REV_ENV: &str = "TMM_SETTINGS_REV";

/// The settings revision an envelope's incarnation was launched with, from the field the notify helper wrote
/// (`settings_rev`, the raw `TMM_SETTINGS_REV`, or `?` when it was not plain). Absent: a launch the helper did
/// not wrap, which exists only while the backend has never had a setting, so revision 0. Its own backend and
/// digits: that revision. Anything else (another backend's value inherited by a CLI started inside an agent, a
/// malformed one): unknown, `None`, never credited (reviewer note 4 on #207).
pub fn launched_revision(field: Option<&str>, backend: &str) -> Option<i64> {
    let Some(raw) = field else { return Some(0) };
    let (b, n) = raw.split_once(':')?;
    if b != backend || n.is_empty() || n.len() > 18 || !n.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    n.parse().ok()
}

/// The backend's current revision, for a recipe: `Ok(None)` for a backend that takes no settings (its recipe
/// is not touched), `Err` when the store cannot be read (the start is refused, never launched on a guess).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn recipe_revision(backend: &str) -> Result<Option<i64>, String> {
    match Backend::parse(backend).and_then(decl) {
        None => Ok(None),
        Some(_) => crate::projects::backend_settings::revision(backend).map(Some).map_err(|e| format!("the backend settings could not be read, so the agent is not started: {e}")),
    }
}

/// The recipe with its `settings_revision`: written when the backend has had a setting, REMOVED otherwise (a
/// recipe merges the keys of the one it replaces, so an old number must not survive a reset), untouched for a
/// backend that takes none.
pub fn stamp(mut recipe: Value, revision: Option<i64>) -> Value {
    if let (Value::Object(o), Some(rev)) = (&mut recipe, revision) {
        if rev > 0 {
            o.insert("settings_revision".into(), Value::from(rev));
        } else {
            o.remove("settings_revision");
        }
    }
    recipe
}

/// The revision a home's recipe was prepared with (0 when it names none).
pub fn recipe_revision_in(home: &Path) -> Result<i64, String> {
    let text = std::fs::read_to_string(home.join("launch.json")).map_err(|e| format!("launch.json: {e}"))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("launch.json: {e}"))?;
    Ok(v.get("settings_revision").and_then(Value::as_i64).unwrap_or(0))
}

/// Prepare a launch at the backend's CURRENT settings revision (ruling 207-3): every launch is a new process,
/// so `up` and the restore after a reboot start on the settings of now, as a spawn or a restart does. The
/// recipe's `settings_revision` is stamped through its one door (`recipe::update_recipe`, `stamp`), and only
/// when it differs, so a recipe already at the current revision is not rewritten. Nothing else of the recipe
/// changes. `Err` when the store cannot be read: the start is refused, never made on a guess.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn prepare_launch(home: &Path, backend: &str) -> Result<i64, String> {
    let Some(rev) = recipe_revision(backend)? else { return Ok(0) };
    if recipe_revision_in(home).ok() != Some(rev) {
        crate::projects::recipe::update_recipe(home, |slot| {
            if let Some(v) = slot.take() {
                *slot = Some(stamp(v, Some(rev)));
            }
        })?;
    }
    Ok(rev)
}

/// The one launch line: `cmd` (the identity command, with its resume and first prompt) run through the helper
/// when the backend has had a setting, at the revision `prepare_launch` stamped, else `cmd` exactly as before.
/// The helper's own path and the home are quoted; the program after `--` stays a bare word the helper resolves
/// on the managed PATH. A save between this stamp and the exec is the helper's race guard: refused by name.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn wrap(cmd: &str, backend: &str, home: &Path) -> Result<String, String> {
    if Backend::parse(backend).and_then(decl).is_none() {
        return Ok(cmd.to_string());
    }
    let rev = prepare_launch(home, backend)?;
    if rev == 0 {
        return Ok(cmd.to_string());
    }
    let tmm = crate::projects::spawn::tmm_dir().map(|d| d.join("tmm")).ok_or("the tmm helper's directory is unknown, so the agent is not started")?;
    Ok(wrap_with(cmd, backend, home, rev, &tmm))
}

/// The length of the leading `NAME=value ` assignment words of a line (a resume dialect puts its session there:
/// dsh's `TMM_DSH_SESSION=<id> exec zsh -i`). A value is bare or single-quoted segments, as `shell::quote` writes.
fn assignments_len(cmd: &str) -> usize {
    let b = cmd.as_bytes();
    let mut at = 0;
    loop {
        let start = at;
        let mut i = at;
        if i < b.len() && (b[i].is_ascii_alphabetic() || b[i] == b'_') {
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
        }
        if i == start || i >= b.len() || b[i] != b'=' {
            return start;
        }
        i += 1;
        while i < b.len() && b[i] != b' ' {
            if b[i] == b'\'' {
                match b[i + 1..].iter().position(|c| *c == b'\'') {
                    Some(end) => i += end + 2,
                    None => return start,
                }
            } else {
                i += 1;
            }
        }
        while i < b.len() && b[i] == b' ' {
            i += 1;
        }
        at = i;
    }
}

/// `wrap`'s text, for a known helper path. Leading assignment words stay in front (they set the helper's
/// environment, which the CLI inherits), then `command` / `exec`, then the helper.
pub fn wrap_with(cmd: &str, backend: &str, home: &Path, rev: i64, tmm: &Path) -> String {
    let (assign, cmd) = cmd.split_at(assignments_len(cmd));
    let (lead, rest) = match cmd.split_once(' ') {
        Some((w @ ("command" | "exec"), rest)) => (format!("{w} "), rest),
        _ => (String::new(), cmd),
    };
    format!(
        "{assign}{lead}{} secret-exec {backend} --rev {rev} --home {} -- {rest}",
        crate::shell::quote(&tmm.to_string_lossy()),
        crate::shell::quote(&home.to_string_lossy()),
    )
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
