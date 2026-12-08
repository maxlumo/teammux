//! The effective plan (design §2b): for ONE launch of a backend at the current revision, which of the app's
//! keys reach the CLI, which are withheld and why, and which other credential source sits beside the app's
//! key. The SAME function serves the helper at exec (`exec`, with its own environment and the home's files)
//! and readiness (`apply_to_row`, with the login shell's answer and the person's files), so the check cannot
//! describe a launch other than the one that runs (ruling 204-1 (3)).
//!
//! Slice 1 (dsh and kiro, ruling 207-2) has no editable endpoint (ruling 204-2 (4)): a key is bound to its
//! backend's built-in destination, and when the person's own environment routes the CLI elsewhere the app's
//! key is WITHHELD, with the reason (reviewer's note on #204).

use super::super::Backend;
use serde_json::{json, Value};

/// What the plan is decided from. Names and presence only, never a value.
#[derive(Debug, Default, Clone)]
pub struct Facts {
    /// The names the app holds a value for, at this revision.
    pub stored: Vec<String>,
    /// Whether a variable is set (non-empty) in the environment the CLI will inherit.
    pub env_set: std::collections::BTreeMap<String, bool>,
    /// kiro: the file its own sign-in is kept in exists.
    pub kiro_signin: bool,
}

/// Why the app's key does not reach this launch. Codes, never prose; `detail` is a plain word or a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Withheld {
    pub code: &'static str,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// The stored names the helper puts into the CLI's environment.
    pub inject: Vec<String>,
    pub withheld: Option<Withheld>,
    /// Another credential source the CLI may use before the app's key, whose precedence was not measured
    /// (ruling 207-1 (4)): while it exists the plan is "not verified", never "ready on the app's key".
    pub beside: Option<String>,
}

/// THE plan of `b` for these facts; `None` for a backend that takes no settings.
pub fn effective(b: Backend, f: &Facts) -> Option<Plan> {
    let d = super::decl(b)?;
    let stored: Vec<String> = d.secrets.iter().filter(|n| f.stored.iter().any(|s| s == *n)).map(|n| n.to_string()).collect();
    let (withheld, beside) = match b {
        Backend::Dsh => {
            let w = (f.env_set.get("DEEPSEEK_BASE_URL") == Some(&true)).then(|| Withheld { code: "env_base_url", detail: "DEEPSEEK_BASE_URL".into() });
            (w, None)
        }
        Backend::Kiro => (None, f.kiro_signin.then(|| "kiro-cli sign-in (data.sqlite3)".to_string())),
        _ => (None, None),
    };
    let withheld = withheld.filter(|_| !stored.is_empty());
    let inject = if withheld.is_some() { Vec::new() } else { stored };
    Some(Plan { inject, withheld, beside })
}

/// The names the plan reads from the environment, beside the declared keys: the login-shell probe asks them.
pub fn env_names(b: Backend) -> &'static [&'static str] {
    match b {
        Backend::Dsh => &["DEEPSEEK_BASE_URL"],
        _ => &[],
    }
}

/// The person's files the plan reads for `b`, for readiness. Only `beside` depends on them, which never
/// changes what the helper injects; it decides whether the row may say ready on the app's key.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn person_facts(b: Backend, f: &mut Facts) {
    if b == Backend::Kiro {
        f.kiro_signin = kiro_signin_file().is_some_and(|p| p.is_file());
    }
}

/// Where kiro-cli keeps its own sign-in (kiro::setup's second file).
pub fn kiro_signin_file() -> Option<std::path::PathBuf> {
    std::env::var_os("HOME").filter(|h| !h.is_empty()).map(|h| std::path::PathBuf::from(h).join(".local/share/kiro-cli/data.sqlite3"))
}

/// Put the plan on one Refresh row of `b` (readiness reads the SAME plan the launch uses, design §2b):
/// - the app holds a key that reaches the launch and nothing else may win: set up `present` on the basis
///   `app`, naming the key, so the row is ready "set in the app (NAME)";
/// - beside another source of the CLI's own (kiro's sign-in file), whose order was not measured: set up
///   `unknown` with the reason `app_beside_own`, so the row says not verified and names that source;
/// - withheld: the person's own facts stay as they were, and the row says why the app's key is not used.
///   Every row of a backend with settings carries `settings`: the revision and each name, set or not.
pub fn apply_to_row(b: Backend, row: &mut Value, f: &Facts, revision: i64) {
    let Some(plan) = effective(b, f) else { return };
    let d = super::decl(b).expect("a plan has a declaration");
    let names: Vec<Value> = d.secrets.iter().map(|n| json!({ "name": n, "set": f.stored.iter().any(|s| s == n), "bound_to": d.destination })).collect();
    let withheld = plan.withheld.as_ref().map(|w| json!({ "code": w.code, "detail": w.detail }));
    row["settings"] = json!({ "revision": revision, "names": names, "withheld": withheld, "beside": plan.beside });
    let Some(name) = plan.inject.first() else { return };
    row["set_up"] = match &plan.beside {
        None => json!({ "state": "present", "basis": "app", "via": name, "missing": [], "reason": null }),
        Some(other) => json!({ "state": "unknown", "basis": "app", "via": other, "missing": [], "reason": "app_beside_own" }),
    };
}

#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;
