//! Backend settings, the server's side (board #207): the declared store's doors for the RPC, the CLI, the
//! launch and readiness. Values go IN here and come out ONLY through `for_exec`, which only `tmm
//! secret-exec` calls (design §2: no store reader). Every answer is names, set / not set, destinations and
//! revisions.

use crate::backends::settings::{decl, declared};
use crate::backends::Backend;
use super::store::{SaveRefused, SettingChange};
use serde_json::{json, Value};

/// The store these doors use. Under test it is the calling THREAD's own in-memory store: a test's saved key
/// changes its backend's revision, and every launch line of that backend in the process (other tests' fixture
/// recipes too) would then go through the helper (#207 gate: two hub_rpc restart rows went red). A test sees
/// only the settings it saved itself.
#[cfg(not(test))]
fn with_settings<T>(f: impl FnOnce(&mut super::store::Store) -> Result<T, String>) -> Result<T, String> {
    super::with_store(f)
}
#[cfg(test)]
fn with_settings<T>(f: impl FnOnce(&mut super::store::Store) -> Result<T, String>) -> Result<T, String> {
    thread_local! { static OWN: std::cell::RefCell<Option<super::store::Store>> = const { std::cell::RefCell::new(None) }; }
    OWN.with(|own| {
        let mut own = own.borrow_mut();
        if own.is_none() {
            *own = Some(super::store::Store::open_memory()?);
        }
        f(own.as_mut().expect("opened above"))
    })
}

/// A settings backend, or the refusal naming the ones there are.
pub fn settings_backend(name: &str) -> Result<Backend, String> {
    Backend::parse(name).filter(|b| decl(*b).is_some()).ok_or_else(|| {
        let have: Vec<&str> = Backend::ALL.iter().filter(|b| decl(**b).is_some()).map(|b| b.name()).collect();
        format!("'{name}' takes no settings in the app; these do: {}", have.join(", "))
    })
}

/// The backend's current revision (0: never had a setting).
pub fn revision(backend: &str) -> Result<i64, String> {
    with_settings(|s| s.backend_settings_revision(backend))
}

/// The set names of `backend`, for readiness's plan.
pub fn stored_names(backend: &str) -> Result<(i64, Vec<String>), String> {
    with_settings(|s| s.backend_settings_list(backend)).map(|(r, rows)| (r, rows.into_iter().map(|r| r.name).collect()))
}

/// What a list says: every declared name, set or not, the destination, and the revision. Never a value.
pub fn list(backend: &str) -> Result<Value, String> {
    let b = settings_backend(backend)?;
    let d = decl(b).expect("a settings backend");
    let (rev, rows) = with_settings(|s| s.backend_settings_list(b.name()))?;
    let names: Vec<Value> = d
        .secrets
        .iter()
        .map(|n| {
            let row = rows.iter().find(|r| r.name == *n);
            json!({ "name": n, "kind": "secret", "set": row.is_some(), "bound_to": row.map(|r| r.bound_to.as_str()).unwrap_or(d.destination), "set_at": row.map(|r| r.set_at) })
        })
        .collect();
    Ok(json!({ "backend": b.name(), "revision": rev, "destination": d.destination, "names": names, "running_old": running_old(b, rev) }))
}

/// A value as it may be stored: one line of printable text, at most 4096 bytes. The refusal never repeats it.
fn value_ok(v: &str) -> Result<(), String> {
    if v.is_empty() {
        return Err("the value is empty; to remove a key, use remove".into());
    }
    if v.len() > 4096 || v.chars().any(|c| c.is_control()) {
        return Err("the value must be one line of printable text, at most 4096 bytes".into());
    }
    Ok(())
}

/// Save one or more changes as ONE revision. `expect` and `destination` are what the write was typed for.
/// Answers the list after the save; the refusal names why, never a value.
pub fn save(backend: &str, expect: i64, destination: &str, changes: Vec<SettingChange>) -> Result<Value, String> {
    let b = settings_backend(backend)?;
    let d = decl(b).expect("a settings backend");
    for c in &changes {
        if let SettingChange::Set { value, .. } = c {
            value_ok(value)?;
        }
    }
    let now = super::now() as i64;
    let saved = with_settings(|s| Ok(s.backend_settings_save(b.name(), &declared(&d), expect, destination, &changes, now)))?;
    match saved {
        Ok(_) => {
            // A kept Test was taken under the old settings (§2b): it no longer describes a launch.
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            crate::backends::readiness::next::forget_test(b.name());
            list(b.name())
        }
        Err(SaveRefused::Store(e)) => Err(e),
        Err(e) => Err(e.to_string()),
    }
}

/// The values of `backend` at `revision`, for `tmm secret-exec` ONLY.
pub(crate) fn for_exec(backend: &str, revision: i64) -> Result<Vec<(String, String, String)>, String> {
    with_settings(|s| s.backend_settings_for_exec(backend, revision))
}

/// How many RUNNING managed agents of `b` were prepared with another revision than `rev` (design §5: they
/// keep their old setting until they restart). A project or window that cannot be read counts for nothing.
fn running_old(b: Backend, rev: i64) -> usize {
    let Ok(projects) = with_settings(|s| s.list_projects(false)) else { return 0 };
    let mut n = 0;
    for p in projects {
        for (window, _) in crate::tmux::list_named_windows(&p.session) {
            let Some(home) = super::agents::home_dir(&p.path, &window) else { continue };
            let Ok(text) = std::fs::read_to_string(home.join("launch.json")) else { continue };
            let Ok(recipe) = serde_json::from_str::<Value>(&text) else { continue };
            if recipe.get("backend").and_then(Value::as_str) == Some(b.name()) && recipe.get("settings_revision").and_then(Value::as_i64).unwrap_or(0) != rev {
                n += 1;
            }
        }
    }
    n
}

#[cfg(test)]
#[path = "backend_settings_tests.rs"]
mod tests;
