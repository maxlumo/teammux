//! One state and one next step per backend (board #202, the accepted design
//! docs/exec-plans/2026-12-07-backends-setup.md §2.1, rulings 200-1, 200-2,
//! 202-1, 202-2). `next` is the ONE place a state is decided: the Backends
//! page and `tmm agent backends` print its answer and never derive one.
//!
//! Its inputs are the facts a Refresh already found (installed, set up) and
//! ONE durable fact, the backend's last answer (`Store::last_answers`: a
//! completed end whose reply was posted, `via` = `replied`, and which was
//! recorded at that end as a model turn of this backend, `answered_by`).
//! What each backend can tell a person to do next (its install line, its
//! sign-in, the files and variable names it reads) is declared in the
//! backend's own file (`Backend::setup`).
use super::super::Backend;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Where an install line was measured. A server on another OS or arch gets the
/// vendor's line marked as not measured there, and no landing directory.
pub struct Measured {
    pub os: &'static str,
    pub arch: &'static str,
    pub distro: &'static str,
    pub date: &'static str,
    pub version: &'static str,
}

/// The CLI's own installer, as measured (#200 audit §1).
pub struct Install {
    pub line: &'static str,
    /// The directory the measured installer put the program in, `~`-relative.
    pub dir: &'static str,
    /// The vendor's installer URL the line fetches (or the package page).
    pub url: &'static str,
    pub measured: Measured,
}

/// One numbered human step of a sign-in (or a key) that is not ONE command.
/// Codes, never prose: the page and the CLI word them.
#[derive(Clone, Copy)]
pub enum Step {
    /// Run the line (the page types or copies it).
    RunLine,
    /// Type this inside the CLI once it runs (pi's `/login`).
    Type(&'static str),
    /// Follow the CLI's own setup screens (omp's first start).
    FollowSetup,
    /// Add the variable to the server's login shell startup file.
    AddToLoginShell(&'static str),
    /// Come back to the page.
    Return,
}

impl Step {
    fn to_json(self) -> Value {
        match self {
            Step::RunLine => json!({ "step": "run_line" }),
            Step::Type(text) => json!({ "step": "type", "text": text }),
            Step::FollowSetup => json!({ "step": "follow_setup" }),
            Step::AddToLoginShell(name) => json!({ "step": "add_to_login_shell", "name": name }),
            Step::Return => json!({ "step": "return" }),
        }
    }
}

/// How a person signs a CLI in: ONE executable line, or a line followed by
/// numbered human steps, or no sign-in at all (a key in the environment).
pub enum Login {
    Line(&'static str),
    Steps(&'static str, &'static [Step]),
    None,
}

/// A backend's setup knowledge, declared in its own file.
pub struct Setup {
    pub install: Install,
    pub login: Login,
    /// The user files it reads. EVERY one may hold a secret (design §2.4), so
    /// each is said by path and presence only, never opened or read here.
    pub files: Vec<PathBuf>,
    /// The variable NAMES it reads from the environment (never a value).
    pub vars: &'static [&'static str],
}

/// The states, in the design's words.
pub const STATES: &[&str] = &["check", "install", "sign_in", "set_key", "answered", "ready", "test", "unverified"];

/// The order Next steps are offered in (design §2.1: cheapest first).
const NEXT_ORDER: &[&str] = &["check", "sign_in", "set_key", "test", "install"];

/// A reason that means the CHECK could not decide, not that anything is missing.
fn check_reason(code: &str) -> bool {
    code.starts_with("check_")
        || code.starts_with("probe_")
        || matches!(
            code,
            "no_tmux" | "baseline_incomplete" | "shell_unsupported" | "helper_missing" | "scratch_failed" | "path_unreadable"
                | "cli_timeout" | "cli_lost" | "cli_spawn_failed" | "cli_not_found"

        )
}

/// A backend's last answer on this server: when (unix seconds) and by which agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastAnswer {
    pub at: i64,
    pub agent: String,
}

/// A Test's result kept for its backend (ruling 202-3): measured, dated evidence like the last answer. Kept in
/// MEMORY only (a projection, gone at a gateway restart), and forgotten by a newer Test or a change of the
/// installed fact it was taken under (state, path or version).
#[derive(Debug, Clone, PartialEq)]
pub struct Tested {
    /// Unix seconds of the Test.
    pub at: i64,
    /// The Test's set up fact (`present` signed in per the CLI, `missing` not signed in).
    pub set_up: Value,
    /// The Test's answers fact (`yes` with a model count, …).
    pub answers: Value,
}

struct Kept {
    /// The program the Test ran: its path, and its file's identity then (device, inode, size, mtime). A Refresh
    /// row whose program is another path, or the same path with another file, is another installation.
    path: PathBuf,
    identity: Identity,
    tested: Tested,
    /// The backend's settings revision the Test ran under (ruling 207-5): read only while it is current.
    revision: i64,
}

/// A backend's current settings revision, the one place readiness asks it: 0 for a backend that takes none,
/// `None` when the store cannot be read (no credit, nothing kept).
pub fn current_revision(b: &str) -> Option<i64> {
    match Backend::parse(b).and_then(crate::backends::settings::decl) {
        None => Some(0),
        Some(_) => crate::projects::backend_settings::revision(b).ok(),
    }
}

pub type Identity = (u64, u64, u64, i64, i64);

/// A file's identity by `stat` alone (nothing opened): device, inode, size, mtime seconds and nanoseconds.
pub fn identity(p: &Path) -> Option<Identity> {
    use std::os::unix::fs::MetadataExt;
    let m = std::fs::metadata(p).ok()?;
    Some((m.dev(), m.ino(), m.size(), m.mtime(), m.mtime_nsec()))
}

static KEPT: std::sync::Mutex<BTreeMap<String, Kept>> = std::sync::Mutex::new(BTreeMap::new());

/// Keep `b`'s Test (ruling 202-3), bound to the program it RAN: `program` is the path the Test's own PATH walk
/// found, and `before` that file's identity taken BEFORE the probe ran. The identity is taken again now; a program
/// replaced while the Test ran (the two differ) keeps nothing, so one file's answer is never kept for another.
/// Only a Test that decided the sign-in is kept; one that decided nothing, or ran no program it could name,
/// forgets the older one. No file-system call is made under the lock.
///
/// `started_under` (ruling 207-5) is the settings revision read when the Test STARTED: a Test that ran across a
/// save (the revision now differs, or either could not be read) keeps nothing.
pub fn keep_test(b: &str, program: Option<&Path>, before: Option<Identity>, set_up: &Value, answers: &Value, at: i64, started_under: Option<i64>) {
    let revision = match (started_under, current_revision(b)) {
        (Some(a), Some(now)) if a == now => Some(now),
        _ => None,
    };
    let decided = matches!(s(set_up, "state"), Some("present") | Some("missing")) && revision.is_some();
    let after = program.and_then(identity);
    let bound = match (program, before, after) {
        (Some(p), Some(b4), Some(now)) if b4 == now => Some((p.to_path_buf(), now)),
        _ => None,
    };
    let mut kept = KEPT.lock().unwrap_or_else(|p| p.into_inner());
    match bound {
        Some((path, identity)) if decided => {
            kept.insert(b.to_string(), Kept { path, identity, tested: Tested { at, set_up: set_up.clone(), answers: answers.clone() }, revision: revision.unwrap_or(0) });
        }
        _ => {
            kept.remove(b);
        }
    }
}

/// Forget `b`'s kept Test (a Test refused because its program is not installed).
pub fn forget_test(b: &str) {
    KEPT.lock().unwrap_or_else(|p| p.into_inner()).remove(b);
}

/// `b`'s kept Test while the row's program is the very file the Test ran. Only an OBSERVED change forgets it (ruling
/// 202-7): a row that says not installed, another path, or that path holding another file. A row or a `stat` that
/// could not look (installed unknown, a timed-out or failed check, an unreadable file) neither uses nor drops it.
/// The lock is held only to copy and to drop: the `stat` runs without it, so a stalled file system never holds a
/// reader of the cache.
pub fn kept_test(b: &str, installed: &Value) -> Option<Tested> {
    let (path, id, tested, revision) = {
        let kept = KEPT.lock().unwrap_or_else(|p| p.into_inner());
        let e = kept.get(b)?;
        (e.path.clone(), e.identity, e.tested.clone(), e.revision)
    };
    // Ruling 207-5: a Test taken under other settings describes no launch of these.
    if current_revision(b) != Some(revision) {
        return None;
    }
    let changed = match s(installed, "state") {
        Some("missing") => true,
        Some("present") if s(installed, "path").map(Path::new) != Some(path.as_path()) => true,
        Some("present") => match identity(&path) {
            Some(now) if now == id => return Some(tested),
            Some(_) => true,
            None => false,
        },
        _ => false,
    };
    if changed {
        let mut kept = KEPT.lock().unwrap_or_else(|p| p.into_inner());
        // Drop only the entry read above: a newer Test kept meanwhile is not ours to forget.
        if kept.get(b).is_some_and(|e| e.path == path && e.identity == id && e.tested == tested) {
            kept.remove(b);
        }
    }
    None
}

/// The row a Test's answer carries (ruling 202-8), from what THAT Test observed: its program `p` present at the path
/// its walk found, and the set up a Refresh leaves to a Test; decided with the kept Test like any row. The last
/// Refresh row `last` gives only what is not a state fact: its version word when it names the same path, and its
/// files and vars. It is history, so it never uses or drops the kept result. `plan` puts the backend's settings
/// plan on the row before it is decided, as on every Refresh row (board #214: without it a Test's row of kiro had
/// no `settings`, so its card lost the Set here step until the next Refresh).
pub fn test_row(b: Backend, p: &Path, last: Option<&Value>, answered: Option<&LastAnswer>, plan: &dyn Fn(&mut Value)) -> Value {
    let same_path = last.filter(|r| r.pointer("/installed/path").and_then(Value::as_str) == p.to_str());
    let version = same_path.and_then(|r| r.pointer("/installed/version").cloned()).unwrap_or(Value::Null);
    let mut row = json!({ "name": b.name(), "program": b.launch_program(),
        "installed": { "state": "present", "path": p.display().to_string(), "version": version, "reason": null },
        "set_up": { "state": "unknown", "basis": "presence", "via": null, "missing": [], "reason": "test_only" },
        "answers": { "state": "unknown", "count": null, "reason": "test_only" } });
    if let Some(r) = last {
        row["files"] = r.get("files").cloned().unwrap_or(Value::Null);
        row["vars"] = r.get("vars").cloned().unwrap_or(Value::Null);
    }
    plan(&mut row);
    annotate_row(&mut row, b, answered);
    row
}

/// The `files` and `vars` of a row no check reached (a Refresh that timed out): the declared paths and names with
/// nothing looked at, so the row has its full shape without any file-system call.
pub fn unlooked(setup: &Setup) -> (Value, Value) {
    let files = setup.files.iter().map(|p| json!({ "path": tilde(p), "present": null, "may_hold_secret": true })).collect();
    (Value::Array(files), vars_json(setup.vars, &[], None))
}

#[cfg(test)]
pub fn forget_tests() {
    KEPT.lock().unwrap_or_else(|p| p.into_inner()).clear();
}

/// What `next` decided for one row.
#[derive(Debug, Clone, PartialEq)]
pub struct Decision {
    pub state: &'static str,
    pub counted: bool,
    pub basis: Value,
    pub action: &'static str,
}

fn s<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k).and_then(Value::as_str)
}

/// THE rule (design §2.1), first match wins. A current negative fact comes
/// before any past success; 'not verified' and 'no sign-in found' are their
/// own states and are never counted.
pub fn decide(row: &Value, has_login: bool, testable: bool, last: Option<&LastAnswer>, tested: Option<&Tested>) -> Decision {
    let installed = row.get("installed").cloned().unwrap_or(Value::Null);
    let set_up = row.get("set_up").cloned().unwrap_or(Value::Null);
    let i_state = s(&installed, "state").unwrap_or("unknown");
    let i_reason = s(&installed, "reason").unwrap_or("");
    let u_state = s(&set_up, "state").unwrap_or("unknown");
    let u_reason = s(&set_up, "reason").unwrap_or("");
    let via = set_up.get("via").cloned().unwrap_or(Value::Null);
    let d = |state, counted, basis, action| Decision { state, counted, basis, action };
    // 1. The check could not say whether it is installed.
    if i_state != "present" && i_state != "missing" {
        return d("check", false, json!({ "kind": "reason", "code": if i_reason.is_empty() { "unknown" } else { i_reason } }), "refresh");
    }
    // 2. Not installed (not on the managed PATH, or dsh without zsh).
    if i_state == "missing" {
        return d("install", false, json!({ "kind": "reason", "code": if i_reason.is_empty() { "not_found" } else { i_reason } }), "install");
    }
    // 3. A definite negative: signed out, no credential, a variable unset.
    if u_state == "missing" {
        let basis = if u_reason == "env_unset" {
            json!({ "kind": "env_missing", "names": set_up.get("missing").cloned().unwrap_or(json!([])) })
        } else {
            json!({ "kind": "signed_out", "code": u_reason })
        };
        return if has_login { d("sign_in", false, basis, "sign_in") } else { d("set_key", false, basis, "set_key") };
    }
    // A row a Refresh leaves to a Test reads the kept Test (ruling 202-3): one that said not signed in is a
    // current definite negative, dated.
    let to_test = u_reason == "test_only" && testable;
    let tested = tested.filter(|_| to_test);
    if let Some(t) = tested.filter(|t| s(&t.set_up, "state") == Some("missing")) {
        let basis = json!({ "kind": "tested", "at": t.at, "signed_in": false, "code": s(&t.set_up, "reason") });
        return if has_login { d("sign_in", false, basis, "sign_in") } else { d("set_key", false, basis, "set_key") };
    }
    // The credential itself could not be looked at NOW (board #208, ruling 208-3: codex's auth.json, a stat
    // error other than absence): the check could not decide, whatever was answered before. Only this reason;
    // other backends' unreadable configs keep rows 7 and 9.
    if u_state == "unknown" && u_reason == "auth_unreadable" {
        return d("check", false, json!({ "kind": "reason", "code": u_reason }), "refresh");
    }
    // 4. It answered on this server (a positive, dated, durable fact).
    if let Some(a) = last {
        return d("answered", true, json!({ "kind": "answered", "at": a.at, "agent": a.agent }), "new_agent");
    }
    // 5. Signed in per the CLI, or a credential found.
    if u_state == "present" {
        let kind = match s(&set_up, "basis") { Some("cli") => "cli", Some("app") => "app", _ => "credential" }; // "app": set in the app (#207)
        return d("ready", true, json!({ "kind": kind, "via": via }), "new_agent");
    }
    // 5b. A kept Test said signed in per the CLI (ruling 202-3), with the model count when it answered.
    if let Some(t) = tested.filter(|t| s(&t.set_up, "state") == Some("present")) {
        let models = if s(&t.answers, "state") == Some("yes") { t.answers.get("count").cloned().unwrap_or(Value::Null) } else { Value::Null };
        return d("ready", true, json!({ "kind": "tested", "at": t.at, "signed_in": true, "via": t.set_up.get("via").cloned().unwrap_or(Value::Null), "models": models }), "new_agent");
    }
    // 6. Only a Test can tell (kiro, installed), and none is kept.
    if to_test {
        return d("test", false, json!({ "kind": "reason", "code": "test_only" }), "test");
    }
    // 7. The check could not decide the sign-in.
    if check_reason(u_reason) {
        return d("check", false, json!({ "kind": "reason", "code": u_reason }), "refresh");
    }
    // 8. Nothing to sign in with was found.
    let none_found = u_reason == "config_absent" || (u_reason == "credential_store_unverified" && s(&set_up, "via").is_some_and(|v| v.starts_with("no ")));
    if none_found && has_login {
        return d("sign_in", false, json!({ "kind": "none_found", "via": via }), "sign_in");
    }
    // 9. Something to read that nobody read: its first answer decides.
    d("unverified", false, json!({ "kind": "unverified", "via": via, "code": if u_reason.is_empty() { Value::Null } else { json!(u_reason) } }), "new_agent")
}

/// `~/…` for a path under HOME, else the path.
pub fn tilde(p: &Path) -> String {
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from).filter(|h| !h.as_os_str().is_empty()) {
        if let Ok(rest) = p.strip_prefix(&home) {
            return format!("~/{}", rest.display());
        }
    }
    p.display().to_string()
}

/// A file's presence by `stat` alone (nothing is opened or read): true,
/// false (not there), or null (it could not be looked at).
pub fn presence(p: &Path) -> Value {
    match std::fs::symlink_metadata(p) {
        Ok(_) => json!(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!(false),
        Err(_) => Value::Null,
    }
}

/// The `files` field: path and presence, every file marked as one that may hold a secret.
pub fn files_json(setup: &Setup) -> Value {
    Value::Array(setup.files.iter().map(|p| json!({ "path": tilde(p), "present": presence(p), "may_hold_secret": true })).collect())
}

/// The `vars` field: the declared names plus the ones the set-up need asked,
/// each set / not set from the login-shell probe (null when it did not answer).
pub fn vars_json(declared: &[&str], asked: &[String], env: Option<&BTreeMap<String, bool>>) -> Value {
    let mut names: Vec<String> = declared.iter().map(|n| n.to_string()).collect();
    for n in asked {
        if !names.contains(n) {
            names.push(n.clone());
        }
    }
    Value::Array(names.iter().map(|n| json!({ "name": n, "set": env.and_then(|e| e.get(n)).copied() })).collect())
}

/// Whether a measured line was measured on THIS server's OS and arch.
fn measured_here(m: &Measured) -> bool {
    m.os == std::env::consts::OS && m.arch == std::env::consts::ARCH
}

/// The `next` object for a decision.
fn next_json(state: &str, action: &str, setup: &Setup, row: &Value) -> Value {
    let none = json!({ "action": action, "line": null, "steps": null, "install": null });
    match state {
        "install" if s(row.get("installed").unwrap_or(&Value::Null), "reason") == Some("needs_zsh") => {
            json!({ "action": action, "line": null, "steps": [{ "step": "install_zsh" }, { "step": "return" }], "install": null })
        }
        "install" => {
            let i = &setup.install;
            let here = measured_here(&i.measured);
            json!({
                "action": action, "line": i.line, "steps": null,
                "install": {
                    "dir": if here { json!(i.dir) } else { Value::Null },
                    "url": i.url,
                    "measured": { "os": i.measured.os, "arch": i.measured.arch, "distro": i.measured.distro, "date": i.measured.date, "version": i.measured.version },
                    "here": here,
                },
            })
        }
        "sign_in" => match &setup.login {
            Login::Line(line) => json!({ "action": action, "line": line, "steps": null, "install": null }),
            Login::Steps(line, steps) => json!({ "action": action, "line": line, "steps": steps.iter().map(|s| s.to_json()).collect::<Vec<_>>(), "install": null }),
            Login::None => none,
        },
        "set_key" => {
            let names: Vec<String> = row.pointer("/set_up/missing").and_then(Value::as_array).map(|a| a.iter().filter_map(|n| n.as_str().map(String::from)).collect()).unwrap_or_default();
            let mut steps: Vec<Value> = names.iter().map(|n| json!({ "step": "add_to_login_shell", "name": n })).collect();
            steps.push(Step::Return.to_json());
            json!({ "action": action, "line": null, "steps": steps, "install": null })
        }
        _ => none,
    }
}

/// Board #214: the key a person can set IN THE APP for this step, or null. Only for a backend that takes settings
/// (`settings::decl`), on a step that asks for a key or a sign-in, when the store was read (`settings.revision` is a
/// number) and a declared name is NOT set: a key that is set and still refused is not "set it here" (ruling 214-1
/// (1)). That also covers a withheld key (the person's environment routes the CLI elsewhere): the plan withholds
/// only a key the app holds (`settings::plan::effective`), so its row has no unset name and the person's own
/// environment leads. Which of the two ways the page leads with (set here, or the CLI line) is the page's.
fn app_json(b: Backend, state: &str, row: &Value) -> Value {
    let settings = row.get("settings").unwrap_or(&Value::Null);
    let usable = matches!(state, "set_key" | "sign_in")
        && crate::backends::settings::decl(b).is_some()
        && settings.get("revision").is_some_and(Value::is_i64);
    let unset: Vec<&str> = settings.get("names").and_then(Value::as_array).into_iter().flatten()
        .filter(|n| n.get("set") == Some(&Value::Bool(false)))
        .filter_map(|n| n.get("name").and_then(Value::as_str))
        .collect();
    match unset.first() {
        Some(first) if usable => json!({ "names": unset, "cli": format!("tmm agent backends set {} {first}", b.name()) }),
        _ => Value::Null,
    }
}

/// Put `state`, `counted`, `basis` and `next` on one row of `backend`.
pub fn annotate_row(row: &mut Value, b: Backend, last: Option<&LastAnswer>) {
    let setup = b.setup();
    let has_login = !matches!(setup.login, Login::None);
    let installed = row.get("installed").cloned().unwrap_or(Value::Null);
    let tested = kept_test(b.name(), &installed);
    let d = decide(row, has_login, super::TESTABLE.contains(&b), last, tested.as_ref());
    let mut next = next_json(d.state, d.action, &setup, row);
    next["app"] = app_json(b, d.state, row);
    if let Value::Object(o) = row {
        o.insert("state".into(), json!(d.state));
        o.insert("counted".into(), json!(d.counted));
        o.insert("basis".into(), d.basis);
        o.insert("next".into(), next);
    }
}

/// The top-level summary of annotated rows, so neither the page nor the CLI counts.
pub fn summary(rows: &[Value]) -> Value {
    let name = |r: &Value| s(r, "name").unwrap_or("").to_string();
    let state = |r: &Value| s(r, "state").unwrap_or("").to_string();
    let ready = rows.iter().filter(|r| r.get("counted") == Some(&json!(true))).count();
    let unverified: Vec<String> = rows.iter().filter(|r| state(r) == "unverified").map(name).collect();
    let next: Vec<Value> = NEXT_ORDER
        .iter()
        .filter_map(|st| {
            let names: Vec<String> = rows.iter().filter(|r| state(r) == *st).map(name).collect();
            (!names.is_empty()).then(|| json!({ "state": st, "names": names }))
        })
        .collect();
    json!({ "ready": ready, "total": rows.len(), "unverified": unverified, "next": next })
}

/// Every backend's last answer on this server, read from the store; an
/// unreadable store gives none (no credit), never an error.
/// Board #207: only an answer under the backend's CURRENT settings revision counts (§2b); one under an earlier
/// or unknown revision is history. A backend whose revision cannot be read gets no credit.
pub fn last_answers() -> BTreeMap<String, LastAnswer> {
    let mut out = BTreeMap::new();
    for (b, at, agent, rev) in crate::projects::telemetry::last_answers() {
        if current_revision(&b) == Some(rev) {
            out.insert(b, LastAnswer { at, agent });
        }
    }
    out
}

/// Annotate a whole Refresh answer: every row, then the summary.
pub fn annotate(mut answer: Value, last: &BTreeMap<String, LastAnswer>) -> Value {
    if let Some(rows) = answer.get_mut("backends").and_then(Value::as_array_mut) {
        for row in rows.iter_mut() {
            if let Some(b) = s(row, "name").and_then(Backend::parse) {
                annotate_row(row, b, last.get(b.name()));
            }
        }
        let sum = summary(rows);
        answer["summary"] = sum;
    }
    answer
}

#[cfg(test)]
#[path = "next_tests.rs"]
mod tests;
