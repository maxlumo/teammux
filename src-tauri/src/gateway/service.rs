//! The per-user service that keeps the gateway running (board #323): a
//! launchd LaunchAgent on macOS, a systemd user unit on Linux.
//!
//! IDENTITY, not name: an installed file is ours only if it is EXACTLY the
//! shape we write — for this name, running THIS `tmm` (absolute path) as
//! `gateway start --service` with THIS config root (the `XDG_CONFIG_HOME`
//! base in the file's environment; never a token, never in argv). The plist
//! is read as a structure (XML or binary; Label == the file's name, the
//! whole ProgramArguments array, only the keys tmm writes); the unit by a
//! strict, section-aware grammar that refuses anything it does not
//! interpret (a key set twice, an escape the renderer never writes, …).
//! Only a file that does not exist is absent; any other read or parse
//! problem refuses. A file of our name that is not ours is refused with what
//! it names — never adopted, overwritten or removed; `--replace` backs it up
//! first, for a migration, and restores it step by step on failure.
//!
//! `--service` makes the started gateway read config.toml ALONE, so the
//! service and `status` always see the same thing whatever the user
//! manager's environment holds.
//!
//! Native operations go through `Sys` (tests inject a fake): an unload that
//! fails aborts unless the service is confirmed not loaded; install and
//! restart wait (bounded) until OUR instance runs and the probe says Ours,
//! and fail otherwise. Same bytes and running → nothing happens; only
//! `restart` forces one.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::probe::Verdict;

/// launchd label (the one clawdbjs already runs, #313; deliberately not the
/// app bundle id `com.tmuxmobile.dev`).
pub const LABEL: &str = "cc.voka.tmux-mobile";
/// systemd user unit.
pub const UNIT: &str = "tmux-mobile-gateway.service";
/// The polling budget install/restart wait for our instance to answer: no
/// new poll starts past it, so the wait ends within READY plus one poll
/// (a probe is bounded at 1.5 s; the native queries have no timeout).
pub const READY: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub exe: String,
    /// The XDG base directory (config_dir's parent), not the app dir.
    pub config_home: String,
}

#[derive(Debug, Clone)]
pub struct Spec {
    pub name: String,
    pub id: Identity,
    pub path_env: String,
    /// Board #154: the installing process's LANG / LC_ALL / LC_CTYPE that are set, in that order.
    pub locale: Vec<(String, String)>,
    pub home: String,
    /// launchd only: where stdout/stderr go.
    pub log: String,
}

/// A service name is a bare file name: no separator, no `..`, no leading
/// `.`/`-`, a conservative character set, and `.service` on Linux.
pub fn valid_name(name: &str, mac: bool) -> Result<(), String> {
    let ok_chars = name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '@'));
    if name.is_empty() || !ok_chars || name.contains("..") || name.starts_with('.') || name.starts_with('-') {
        return Err(format!("{name:?} is not a valid service name"));
    }
    if !mac && !name.ends_with(".service") {
        return Err(format!("{name:?} must end in .service"));
    }
    Ok(())
}

/// Board #154: the locale variables the service carries, beside PATH (the hand-written plist the
/// owner ran before #313 set LANG; tmm's did not, so a reboot started the gateway, and everything it
/// forks, without one).
pub const LOCALE_KEYS: &[&str] = &["LANG", "LC_ALL", "LC_CTYPE"];

/// The locale an environment gives the service: each of `LOCALE_KEYS` that is set and not empty
/// (an empty `LC_ALL` means "not set" to every libc), in that order.
pub fn locale_from(get: impl Fn(&str) -> Option<String>) -> Vec<(String, String)> {
    LOCALE_KEYS.iter().filter_map(|k| get(k).filter(|v| !v.is_empty()).map(|v| ((*k).to_string(), v))).collect()
}

fn no_newline(what: &str, v: &str) -> Result<(), String> {
    if v.contains('\n') || v.contains('\r') || v.contains('\0') {
        Err(format!("{what} contains a newline or NUL: {v:?}"))
    } else {
        Ok(())
    }
}

// ─── systemd ────────────────────────────────────────────────────────────────

/// One argument in an ExecStart= line: double-quoted, `\` and `"` escaped,
/// `%` doubled (specifiers), `$` doubled (variable expansion).
pub(crate) fn systemd_arg(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '%' => out.push_str("%%"),
            '$' => out.push_str("$$"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// One `Environment=` assignment: quoted, `\` and `"` escaped, `%` doubled;
/// `$` is literal there (systemd does not expand it in Environment=).
pub(crate) fn systemd_env(key: &str, value: &str) -> String {
    let mut v = String::new();
    for c in value.chars() {
        match c {
            '\\' => v.push_str("\\\\"),
            '"' => v.push_str("\\\""),
            '%' => v.push_str("%%"),
            c => v.push(c),
        }
    }
    format!("Environment=\"{key}={v}\"")
}

/// The inverse of `systemd_arg` for one whole quoted token.
fn unquote_arg(s: &str) -> Option<String> {
    let inner = s.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::new();
    let mut it = inner.chars();
    while let Some(c) = it.next() {
        match c {
            // Only the escapes the renderer writes; systemd reads `\t`, `\n`,
            // `\x..` … as other bytes, so any other escape is not ours.
            '\\' => match it.next()? { c @ ('\\' | '"') => out.push(c), _ => return None },
            '%' => { if it.next()? != '%' { return None; } out.push('%'); }
            '$' => { if it.next()? != '$' { return None; } out.push('$'); }
            '"' => return None,
            c => out.push(c),
        }
    }
    Some(out)
}

/// The inverse of `systemd_env`: `"KEY=value"` → (key, value).
fn unquote_env(s: &str) -> Option<(String, String)> {
    let inner = s.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::new();
    let mut it = inner.chars();
    while let Some(c) = it.next() {
        match c {
            // Only the escapes the renderer writes; systemd reads `\t`, `\n`,
            // `\x..` … as other bytes, so any other escape is not ours.
            '\\' => match it.next()? { c @ ('\\' | '"') => out.push(c), _ => return None },
            '%' => { if it.next()? != '%' { return None; } out.push('%'); }
            '"' => return None,
            c => out.push(c),
        }
    }
    let (k, v) = out.split_once('=')?;
    Some((k.to_string(), v.to_string()))
}

/// `KillMode=process` (board #350): the gateway forks tmux servers (`tmm
/// project up`, the scratch session), and a child inherits its parent's
/// cgroup — so with systemd's default `control-group`, a `systemctl --user
/// restart` of this unit (every `pnpm run gateway:update`) would kill every
/// tmux server the gateway ever started and every agent pane in them.
/// `process` signals the main process only; children live on. Measured on
/// this host 2026-10-12 08:02: the owner's default tmux server sat inside
/// the DEV unit's cgroup for the same reason, and only a `KillMode=none`
/// drop-in had kept `stop` from taking it down. `none` is rejected here:
/// it kills nothing on stop, so a wedged gateway would never be ended.
/// `systemd-run --scope` for the fork was evaluated and rejected: it is a
/// second place that knows about systemd, it is Linux-only while the
/// forking code is shared with macOS, and it needs the bus from inside the
/// service — `KillMode=` is one line that says the same thing to systemd.
pub const KILL_MODE: &str = "process";

/// `OOMPolicy=continue` (board #438). `KillMode=process` leaves every tmux server the
/// gateway forked, and every agent pane's processes, in the gateway unit's cgroup.
/// systemd's default `OOMPolicy=stop` then reads ANY OOM kill inside that cgroup as the
/// unit's own failure ("Failed with result 'oom-kill'") and STOPS the unit. Measured
/// 2026-10-20: a 49 GB python render in a pane was OOM-killed twice (12:00, 12:53) by a
/// host-wide memory exhaustion, and each time systemd stopped the 22 MB gateway and
/// restarted it 8 s later; the tmux servers and every agent survived, but clients
/// dropped and a board post failed. `continue` leaves the kill to the kernel: the
/// victim dies, the gateway keeps serving. It is the other half of #350's design (a
/// child in the cgroup must not take the service with it), on the same layer.
/// launchd has no counterpart: nothing there supervises memory per job.
pub const OOM_POLICY: &str = "continue";

/// What the manager says its `OOMPolicy` is for a unit (board #438).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OomRead {
    /// The effective value.
    Policy(String),
    /// There is no such property on this manager, on positive evidence (the reason).
    Unsupported(String),
    /// The manager did not say (the reason): never evidence of cover.
    Unknown(String),
}

pub fn render_systemd(spec: &Spec) -> Result<String, String> {
    for (w, v) in [("executable", &spec.id.exe), ("config root", &spec.id.config_home), ("PATH", &spec.path_env), ("HOME", &spec.home)] {
        no_newline(w, v)?;
    }
    for (k, v) in &spec.locale {
        no_newline(k, v)?;
    }
    let locale: String = spec.locale.iter().map(|(k, v)| format!("{}\n", systemd_env(k, v))).collect();
    Ok(format!(
        "# Managed by `tmm gateway install` (board #323). Edit with tmm, not by hand.\n\
         [Unit]\n\
         Description=TeamMux gateway\n\
         After=network.target\n\
         \n\
         [Service]\n\
         Type=simple\n\
         ExecStart={} gateway start --service\n\
         {}\n\
         {}\n\
         {}\n\
         {}Restart=on-failure\n\
         RestartSec=3s\n\
         KillMode={}\n\
         OOMPolicy={}\n\
         \n\
         [Install]\n\
         WantedBy=default.target\n",
        systemd_arg(&spec.id.exe),
        systemd_env("XDG_CONFIG_HOME", &spec.id.config_home),
        systemd_env("HOME", &spec.home),
        systemd_env("PATH", &spec.path_env),
        locale,
        KILL_MODE,
        OOM_POLICY,
    ))
}

/// The keys tmm writes, per section. Anything else — another key, a second
/// section of the same name, leading or trailing whitespace, a continuation
/// line, a duplicate key — is syntax we do not interpret, so the unit is
/// not ours (a stricter reader can only refuse more, never adopt more).
const UNIT_KEYS: &[(&str, &[&str])] = &[
    ("Unit", &["Description", "After"]),
    ("Service", &["Type", "ExecStart", "Environment", "Restart", "RestartSec", "KillMode", "OOMPolicy"]),
    ("Install", &["WantedBy"]),
];
/// The environment tmm gives the service (and, since #154, `LOCALE_KEYS` when set); any other
/// variable (LD_PRELOAD, …) could change what runs, so it is not ours.
const ENV_KEYS: &[&str] = &["XDG_CONFIG_HOME", "HOME", "PATH", "LANG", "LC_ALL", "LC_CTYPE"];

/// The identity a unit names, by the strict grammar we write: only the
/// `[Service]` section's `ExecStart=` (exactly one, `"<exe>" gateway start
/// --service`) and `Environment=` (one per key, in our quoted form) are
/// identity; `[Install]`/`[Unit]` never are.
pub fn unit_identity(text: &str) -> Result<Identity, String> {
    let mut section: Option<&str> = None;
    let mut seen_sections: Vec<&str> = Vec::new();
    let mut seen_keys: Vec<(String, String)> = Vec::new();
    let mut exec: Option<String> = None;
    let mut env: Vec<(String, String)> = Vec::new();
    for line in text.split('\n') {
        if line.is_empty() || (line.starts_with('#') && !line.ends_with('\\')) {
            continue;
        }
        if line != line.trim() || line.ends_with('\\') || line.contains('\r') {
            return Err(format!("a line in a form tmm does not write: {line:?}"));
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            let Some((known, _)) = UNIT_KEYS.iter().find(|(n, _)| *n == name) else { return Err(format!("a section tmm does not write: {line}")) };
            if seen_sections.contains(known) {
                return Err(format!("a second {line} section"));
            }
            seen_sections.push(known);
            section = Some(known);
            continue;
        }
        let sec = section.ok_or_else(|| format!("a line before any section: {line}"))?;
        let (key, value) = line.split_once('=').ok_or_else(|| format!("not a key=value line: {line}"))?;
        let allowed = UNIT_KEYS.iter().find(|(n, _)| *n == sec).map(|(_, k)| *k).unwrap_or(&[]);
        if !allowed.contains(&key) {
            return Err(format!("[{sec}] {key}= is not a key tmm writes"));
        }
        if sec == "Service" && key == "Environment" {
            let (k, v) = unquote_env(value).ok_or_else(|| format!("an Environment= line tmm did not write: {line}"))?;
            if !ENV_KEYS.contains(&k.as_str()) {
                return Err(format!("Environment {k} is not one tmm sets"));
            }
            if env.iter().any(|(e, _)| *e == k) {
                return Err(format!("Environment {k} is set twice"));
            }
            env.push((k, v));
            continue;
        }
        if seen_keys.iter().any(|(s, k)| s == sec && k == key) {
            return Err(format!("[{sec}] {key}= appears twice"));
        }
        seen_keys.push((sec.to_string(), key.to_string()));
        if sec == "Service" && key == "ExecStart" {
            exec = Some(value.to_string());
        }
    }
    let exec = exec.ok_or("no ExecStart= in [Service]")?;
    let quoted = exec.strip_suffix(" gateway start --service").ok_or("ExecStart is not `<tmm> gateway start --service`")?;
    let exe = unquote_arg(quoted).ok_or("ExecStart's executable is not in tmm's quoting")?;
    let config_home = env.into_iter().find(|(k, _)| k == "XDG_CONFIG_HOME").map(|(_, v)| v).ok_or("no XDG_CONFIG_HOME in [Service]")?;
    Ok(Identity { exe, config_home })
}

/// Does this unit text (already known to be ours) carry the one line that
/// keeps a restart from killing the tmux servers the gateway forked? `None`
/// when the key is absent (a unit from before #350), else its value — only
/// `KILL_MODE` protects; `none` would, but is not what we write.
pub fn unit_kill_mode(text: &str) -> Option<String> {
    unit_service_key(text, "KillMode")
}

/// The unit file's `OOMPolicy=` (board #438): `None` when absent, a unit from before the
/// fix, which systemd reads as its default, `stop`.
pub fn unit_oom_policy(text: &str) -> Option<String> {
    unit_service_key(text, "OOMPolicy")
}

fn unit_service_key(text: &str, key: &str) -> Option<String> {
    let prefix = format!("{key}=");
    let mut in_service = false;
    for line in text.split('\n') {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            in_service = name == "Service";
            continue;
        }
        if in_service {
            if let Some(v) = line.strip_prefix(&prefix) {
                return Some(v.to_string());
            }
        }
    }
    None
}

/// The warning `status` prints, and the reason a stop is refused, for a unit
/// of ours whose EFFECTIVE `KillMode` (the manager's, drop-ins included) is
/// not `process`. Each mode gets its own truth: the default and
/// `control-group` (and `mixed`, whose SIGKILL still sweeps the cgroup) kill
/// the forked tmux servers; `none` spares them but can never end a wedged
/// gateway; an unknown value is treated as the dangerous one.
pub fn kill_mode_warning(name: &str, found: Option<&str>) -> String {
    let hazard = match found {
        None => "no KillMode= in effect (systemd's default, control-group): a restart of this service (every `pnpm run gateway:update`) would kill every tmux server the gateway started and every agent in them".to_string(),
        Some("control-group") | Some("mixed") => format!("KillMode={} in effect: a restart of this service (every `pnpm run gateway:update`) would kill every tmux server the gateway started and every agent in them", found.unwrap()),
        Some("none") => "KillMode=none in effect: a stop would spare the tmux servers but could never end a wedged gateway".to_string(),
        Some(other) => format!("KillMode={other} in effect, which tmm does not know; treated as unsafe"),
    };
    format!("{name} — {hazard}. Fix: `tmm gateway install` rewrites the unit with KillMode={KILL_MODE} and applies it in place (daemon-reload; no restart, nothing stopped). If a drop-in sets KillMode, remove it (`systemctl --user cat {name}` shows it) and run `systemctl --user daemon-reload`.")
}

/// The warning `status` prints for a unit of ours whose EFFECTIVE `OOMPolicy` is not
/// `continue` (board #438). Not a reason to refuse a stop (a restart is unaffected by
/// it); a reason to say what one OOM kill anywhere in the cgroup would do.
pub fn oom_policy_warning(name: &str, found: Option<&str>) -> String {
    let now = match found {
        None => "no OOMPolicy= in the unit (the manager's DefaultOOMPolicy applies; stop unless changed)".to_string(),
        Some(v) => format!("OOMPolicy={v} in effect"),
    };
    format!("{name} — {now}: an OOM kill of ANY process in this service's cgroup, which holds every tmux server the gateway started and every agent pane's processes (KillMode={KILL_MODE}), stops the gateway as well (measured 2026-10-20, board #438; the default comes from the manager's DefaultOOMPolicy). Fix: `tmm gateway install` rewrites the unit with OOMPolicy={OOM_POLICY} and applies it in place (daemon-reload; no restart, nothing stopped). If a drop-in sets OOMPolicy, remove it (`systemctl --user cat {name}` shows it) and run `systemctl --user daemon-reload`.")
}

/// `status` when the manager would not say what its `OOMPolicy` is (board #438): not "fine".
pub fn oom_unknown_warning(name: &str, why: &str) -> String {
    format!("{name} — OOMPolicy unknown: {why}, so whether an OOM kill of a process in this service's cgroup stops the gateway is NOT known. `tmm gateway install` reloads and reads it back once `systemctl --user show {name} -p OOMPolicy` works.")
}

// ─── launchd ────────────────────────────────────────────────────────────────

pub fn render_plist(spec: &Spec) -> Result<String, String> {
    use plist::{Dictionary, Value};
    for (w, v) in [("label", &spec.name), ("executable", &spec.id.exe), ("config root", &spec.id.config_home), ("PATH", &spec.path_env), ("HOME", &spec.home), ("log", &spec.log)] {
        no_newline(w, v)?;
    }
    for (k, v) in &spec.locale {
        no_newline(k, v)?;
    }
    let mut env = Dictionary::new();
    env.insert("XDG_CONFIG_HOME".into(), Value::String(spec.id.config_home.clone()));
    env.insert("HOME".into(), Value::String(spec.home.clone()));
    env.insert("PATH".into(), Value::String(spec.path_env.clone()));
    for (k, v) in &spec.locale {
        env.insert(k.clone(), Value::String(v.clone()));
    }
    let mut d = Dictionary::new();
    d.insert("Label".into(), Value::String(spec.name.clone()));
    d.insert(
        "ProgramArguments".into(),
        Value::Array(["gateway", "start", "--service"].iter().fold(vec![Value::String(spec.id.exe.clone())], |mut a, s| {
            a.push(Value::String((*s).into()));
            a
        })),
    );
    d.insert("EnvironmentVariables".into(), Value::Dictionary(env));
    d.insert("RunAtLoad".into(), Value::Boolean(true));
    d.insert("KeepAlive".into(), Value::Boolean(true));
    d.insert("StandardOutPath".into(), Value::String(spec.log.clone()));
    d.insert("StandardErrorPath".into(), Value::String(spec.log.clone()));
    let mut out = Vec::new();
    Value::Dictionary(d).to_writer_xml(&mut out).map_err(|e| e.to_string())?;
    let mut text = String::from_utf8(out).map_err(|e| e.to_string())?;
    text.push('\n');
    Ok(text)
}

/// The identity a plist names, read as a structure: Label == `name`, and
/// ProgramArguments exactly `[<exe>, gateway, start, --service]`.
pub fn plist_identity(bytes: &[u8], name: &str) -> Result<Identity, String> {
    let v = plist::Value::from_reader(std::io::Cursor::new(bytes)).map_err(|e| format!("not a readable plist: {e}"))?;
    let d = v.as_dictionary().ok_or("the plist is not a dictionary")?;
    // Only the keys tmm writes: `Program`, `WorkingDirectory`, `UserName`,
    // `inetdCompatibility`, … would change what runs or how.
    const KEYS: &[&str] = &["Label", "ProgramArguments", "EnvironmentVariables", "RunAtLoad", "KeepAlive", "StandardOutPath", "StandardErrorPath"];
    if let Some(k) = d.keys().find(|k| !KEYS.contains(&k.as_str())) {
        return Err(format!("{k} is not a key tmm writes"));
    }
    let label = d.get("Label").and_then(|l| l.as_string()).ok_or("no Label")?;
    if label != name {
        return Err(format!("its Label is {label:?}, not {name:?}"));
    }
    let args: Vec<&str> = d.get("ProgramArguments").and_then(|a| a.as_array()).ok_or("no ProgramArguments")?
        .iter().map(|a| a.as_string()).collect::<Option<_>>().ok_or("a ProgramArguments entry is not a string")?;
    let [exe, "gateway", "start", "--service"] = args.as_slice() else {
        return Err(format!("it runs {args:?}, not `<tmm> gateway start --service`"));
    };
    let env = d.get("EnvironmentVariables").and_then(|e| e.as_dictionary()).ok_or("no EnvironmentVariables")?;
    if let Some(k) = env.keys().find(|k| !ENV_KEYS.contains(&k.as_str())) {
        return Err(format!("EnvironmentVariables {k} is not one tmm sets"));
    }
    let root = env.get("XDG_CONFIG_HOME").and_then(|r| r.as_string()).ok_or("no XDG_CONFIG_HOME")?;
    Ok(Identity { exe: (*exe).to_string(), config_home: root.to_string() })
}

/// Where the file for `name` lives.
pub fn file_for(name: &str, mac: bool, home: &Path) -> PathBuf {
    if mac {
        home.join("Library/LaunchAgents").join(format!("{name}.plist"))
    } else {
        home.join(".config/systemd/user").join(name)
    }
}

// ─── The decision ───────────────────────────────────────────────────────────

/// What is on disk for a name.
#[derive(Debug, PartialEq, Eq)]
pub enum OnDisk {
    Absent,
    Ours { bytes: Vec<u8> },
    NotOurs(String),
}

pub fn read_on_disk(file: &Path, name: &str, me: &Identity, mac: bool) -> OnDisk {
    let bytes = match std::fs::read(file) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return OnDisk::Absent,
        Err(e) => return OnDisk::NotOurs(format!("{} cannot be read ({e})", file.display())),
    };
    let id = if mac {
        plist_identity(&bytes, name)
    } else {
        std::str::from_utf8(&bytes).map_err(|_| "not UTF-8".to_string()).and_then(unit_identity)
    };
    match id {
        Ok(id) if id == *me => OnDisk::Ours { bytes },
        Ok(id) => OnDisk::NotOurs(format!("{} runs {} with config root {} — not this tmm ({}, {})", file.display(), id.exe, id.config_home, me.exe, me.config_home)),
        Err(why) => OnDisk::NotOurs(format!("{} was not written by tmm gateway for this name ({why})", file.display())),
    }
}

/// What `install` will do (pure).
#[derive(Debug, PartialEq, Eq)]
pub enum Plan {
    Create,
    Keep,
    Update,
    /// Ours, and the ONLY difference from what we would write now is a missing
    /// `KillMode=` (board #350) and/or `OOMPolicy=` (board #438) — a unit from before
    /// the fix. The protection is applied in place (write + daemon-reload); no restart.
    Protect,
    Refuse(String),
}

pub fn plan(on_disk: &OnDisk, rendered: &str) -> Plan {
    match on_disk {
        OnDisk::Absent => Plan::Create,
        OnDisk::Ours { bytes } if bytes.as_slice() == rendered.as_bytes() => Plan::Keep,
        OnDisk::Ours { bytes } if only_protections_differ(bytes, rendered) => Plan::Protect,
        OnDisk::Ours { .. } => Plan::Update,
        OnDisk::NotOurs(why) => Plan::Refuse(format!("{why}; use --replace to back it up and take over")),
    }
}

/// Is `rendered` exactly `on_disk` plus our protection lines it lacks, `KillMode=` (board
/// #350) and/or `OOMPolicy=` (board #438), and nothing else? (Only a systemd unit can differ
/// this way; a plist is never `Protect`.) Each is one line the manager applies to a RUNNING
/// unit on `daemon-reload`, which is what makes the upgrade restart-free.
fn only_protections_differ(on_disk: &[u8], rendered: &str) -> bool {
    let Ok(text) = std::str::from_utf8(on_disk) else { return false };
    let mut reduced = rendered.to_string();
    let mut removed = false;
    for line in [format!("KillMode={KILL_MODE}\n"), format!("OOMPolicy={OOM_POLICY}\n")] {
        if !text.contains(&line) && reduced.contains(&line) {
            reduced = reduced.replacen(&line, "", 1);
            removed = true;
        }
    }
    removed && reduced == text
}

// ─── Effects, through an injectable system ──────────────────────────────────

pub struct Sys {
    pub mac: bool,
    pub home: PathBuf,
    pub uid: String,
    pub me: Identity,
    /// The configuration root this process uses (board #472): the log lives in it. It is the root
    /// `config::config_dir()` chose, not a name rebuilt from `me.config_home`.
    pub root: PathBuf,
    pub path_env: String,
    /// Board #154: the locale the service gets (`locale_from` of this process's environment).
    pub locale_env: Vec<(String, String)>,
    /// Run a native command: Ok(stdout) or Err(stderr).
    pub run: Box<dyn Fn(&str, &[&str]) -> Result<String, String>>,
    /// The local probe of the config the service reads.
    pub probe: Box<dyn Fn() -> Verdict>,
    /// Board #156: does process `pid` still exist (kill(pid, 0))?
    pub alive: Box<dyn Fn(u32) -> bool>,
    pub sleep: Box<dyn Fn(Duration)>,
}

impl Sys {
    /// The real system for this process.
    pub fn real() -> Result<Sys, String> {
        let me = current_identity()?;
        Ok(Sys {
            mac: cfg!(target_os = "macos"),
            home: std::env::var_os("HOME").map(PathBuf::from).ok_or("HOME is not set")?,
            // SAFETY: getuid has no preconditions.
            uid: unsafe { libc::getuid() }.to_string(),
            me,
            root: crate::config::config_dir(),
            path_env: std::env::var("PATH").unwrap_or_default(),
            locale_env: locale_from(|k| std::env::var(k).ok()),
            run: Box::new(|cmd, args| {
                let out = std::process::Command::new(cmd).args(args).output().map_err(|e| format!("{cmd}: {e}"))?;
                if out.status.success() {
                    Ok(String::from_utf8_lossy(&out.stdout).into())
                } else {
                    Err(format!("{cmd} {}: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim()))
                }
            }),
            probe: Box::new(|| {
                let cfg = crate::config::Config::peek_service();
                tokio::runtime::Builder::new_current_thread().enable_all().build()
                    .map(|rt| rt.block_on(super::probe::probe(&cfg)))
                    .unwrap_or_else(|e| Verdict::Occupied(e.to_string()))
            }),
            // SAFETY: kill with signal 0 sends nothing; it only asks whether the pid exists.
            alive: Box::new(|pid| unsafe { libc::kill(pid as libc::pid_t, 0) == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM) }),
            sleep: Box::new(std::thread::sleep),
        })
    }

    pub fn file(&self, name: &str) -> PathBuf {
        file_for(name, self.mac, &self.home)
    }

    pub fn spec(&self, name: &str) -> Spec {
        let log = self.root.join("gateway.log");
        Spec { name: name.into(), id: self.me.clone(), path_env: self.path_env.clone(), locale: self.locale_env.clone(), home: self.home.to_string_lossy().into(), log: log.to_string_lossy().into() }
    }

    fn target(&self, name: &str) -> String {
        format!("gui/{}/{name}", self.uid)
    }

    /// The running pid of the service, if it runs. `None` folds "not
    /// running" and "could not tell" together — fine for a read-only status
    /// line, NOT for a decision to stop; that one uses `run_state`.
    pub fn running(&self, name: &str) -> Option<u32> {
        match self.run_state(name) {
            RunState::Running(pid) => Some(pid),
            _ => None,
        }
    }

    /// Whether `name` has a process the manager would signal, in three
    /// states, because "I could not tell" must never be read as "nothing to
    /// kill" (reviewer P1-R1 on 00097c80). systemd: `Running(pid)` whenever
    /// the manager reports a MainPID > 0 in ANY state — activating,
    /// deactivating and reloading still have a process a stop would hit —
    /// `Stopped` only for an explicit inactive/failed/dead answer with no
    /// pid, and `Unknown` for a failed query, a missing field or an
    /// unparseable pid. launchd: `print` succeeding with a pid, succeeding
    /// without one, or failing with its own not-loaded message; anything else
    /// is `Unknown`.
    pub fn run_state(&self, name: &str) -> RunState {
        if self.mac {
            return match (self.run)("launchctl", &["print", &self.target(name)]) {
                Ok(out) => match out.lines().find_map(|l| l.trim().strip_prefix("pid = ")).map(|p| p.trim().parse::<u32>()) {
                    Some(Ok(pid)) if pid > 0 => RunState::Running(pid),
                    Some(Ok(_)) | None => RunState::Stopped,
                    Some(Err(_)) => RunState::Unknown("launchctl print: pid is not a number".into()),
                },
                Err(e) if e.contains("Could not find service") => RunState::Stopped,
                Err(e) => RunState::Unknown(format!("launchctl print: {e}")),
            };
        }
        let out = match (self.run)("systemctl", &["--user", "show", name, "--property=ActiveState,MainPID"]) {
            Ok(o) => o,
            Err(e) => return RunState::Unknown(format!("systemctl show: {e}")),
        };
        let active = out.lines().find_map(|l| l.trim().strip_prefix("ActiveState=")).map(str::trim);
        let pid = out.lines().find_map(|l| l.trim().strip_prefix("MainPID=")).map(str::trim);
        let (Some(active), Some(pid)) = (active, pid) else {
            return RunState::Unknown(format!("systemctl show answered without ActiveState/MainPID: {}", out.trim()));
        };
        let Ok(pid) = pid.parse::<u32>() else {
            return RunState::Unknown(format!("systemctl show: MainPID={pid:?} is not a number"));
        };
        if pid > 0 {
            return RunState::Running(pid);
        }
        match active {
            "inactive" | "failed" | "dead" => RunState::Stopped,
            // No pid but not plainly stopped: between states, or something
            // we do not read. Not evidence that nothing would be killed.
            other => RunState::Unknown(format!("systemctl show: ActiveState={other} with no MainPID")),
        }
    }

    /// The `KillMode` the MANAGER will use when it stops `name` now — not
    /// what any file says. `systemctl show -p KillMode` answers from the
    /// loaded unit, drop-ins included; measured 2026-10-12 on this host:
    /// after a `daemon-reload` the value follows the file for an
    /// already-running unit (same MainPID), so protection can be applied
    /// without a restart, and read back before anything is stopped. Linux
    /// only; `None` when the manager will not say.
    pub fn effective_kill_mode(&self, name: &str) -> Option<String> {
        if self.mac {
            return None;
        }
        let out = (self.run)("systemctl", &["--user", "show", name, "--property=KillMode"]).ok()?;
        out.lines().find_map(|l| l.trim().strip_prefix("KillMode=")).map(str::to_string).filter(|v| !v.is_empty())
    }

    /// The `OOMPolicy` the MANAGER applies to `name` now (board #438): what `systemctl --user
    /// show -p OOMPolicy` says, drop-ins included. Measured on this host (systemd 252,
    /// 2026-10-20): after a `daemon-reload` the value of a RUNNING unit follows the file with
    /// the same MainPID, exactly like KillMode, so it is applied without a restart and read
    /// back. Three answers, because "could not read it" is not "it is covered" (reviewer
    /// P1), and every one comes from the RUNNING manager's own answer, never from the
    /// `systemctl` client's version (the client binary can differ from the manager after a
    /// package upgrade or downgrade): the property with a value is `Policy`; a SUCCESSFUL
    /// `show` that has no such property is `Unsupported` (the manager does not know it:
    /// systemd before v243, or launchd); a failed query, or a line with an empty value, is
    /// `Unknown`.
    pub fn effective_oom_policy(&self, name: &str) -> OomRead {
        if self.mac {
            return OomRead::Unsupported("launchd has no OOM policy".into());
        }
        match (self.run)("systemctl", &["--user", "show", name, "--property=OOMPolicy"]) {
            Ok(out) => match out.lines().find_map(|l| l.trim().strip_prefix("OOMPolicy=")) {
                Some(v) if !v.is_empty() => OomRead::Policy(v.to_string()),
                Some(_) => OomRead::Unknown("the manager answered an empty OOMPolicy".into()),
                None => OomRead::Unsupported("the running manager's answer has no OOMPolicy property (systemd before v243)".into()),
            },
            Err(e) => OomRead::Unknown(format!("`systemctl --user show -p OOMPolicy` failed: {e}")),
        }
    }

    /// After a reload: is the policy in effect? `Ok(true)` only when the manager READS BACK
    /// `continue`. A different value (a drop-in) and an unreadable answer are errors that
    /// stop nothing and say so; the file stays, and the next plain `install` finishes the
    /// job. `Ok(false)` is a manager that cannot have the property at all (positive
    /// evidence). Unlike KillMode this gates no stop; it only refuses to call a unit
    /// protected that is not known to be.
    fn oom_policy_confirmed(&self, name: &str) -> Result<bool, String> {
        match self.effective_oom_policy(name) {
            OomRead::Policy(v) if v == OOM_POLICY => Ok(true),
            OomRead::Policy(v) => Err(format!("the unit file carries OOMPolicy={OOM_POLICY} but the manager reports OOMPolicy={v} after a reload — look for a drop-in (`systemctl --user cat {name}`); nothing was stopped")),
            OomRead::Unsupported(_) => Ok(false),
            OomRead::Unknown(why) => Err(format!("the unit file carries OOMPolicy={OOM_POLICY} but the manager's value could not be read back ({why}), so it is NOT known to be in effect; nothing was stopped — run `tmm gateway install` again once `systemctl --user show {name} -p OOMPolicy` works")),
        }
    }

    /// The ONE question every path that would stop a RUNNING systemd unit of
    /// ours asks first (board #350): will the manager signal only our
    /// process, or the whole cgroup — which holds every tmux server the
    /// gateway forked and every agent pane in them? Only an effective
    /// `KillMode=process` passes. `none` would spare the children but can
    /// never end a wedged gateway, so it is refused too; anything else, or no
    /// answer, is refused: an unknown stop policy is treated as the dangerous
    /// one. launchd has no cgroup kill: always allowed.
    pub fn stop_allowed(&self, name: &str) -> Result<(), String> {
        if self.mac {
            return Ok(());
        }
        match self.run_state(name) {
            // Manager says plainly: nothing runs, so nothing is killed.
            RunState::Stopped => Ok(()),
            RunState::Unknown(why) => Err(format!("refusing to stop or restart {name}: cannot tell whether it runs ({why}), and a stop under an unknown KillMode could kill every tmux server the gateway started")),
            RunState::Running(_) => match self.effective_kill_mode(name) {
                Some(v) if v == KILL_MODE => Ok(()),
                found => Err(format!("refusing to stop or restart {name}: {}", kill_mode_warning(name, found.as_deref()))),
            },
        }
    }

    /// Is the service loaded at all (so an unload is needed)? Only an
    /// explicit "not loaded" answer is false; a query that fails for any
    /// other reason is an error, never "stopped".
    fn loaded(&self, name: &str) -> Result<bool, String> {
        if self.mac {
            match (self.run)("launchctl", &["print", &self.target(name)]) {
                Ok(_) => Ok(true),
                // launchctl's own answer for a label that is not loaded.
                Err(e) if e.contains("Could not find service") => Ok(false),
                Err(e) => Err(format!("cannot tell whether {name} is loaded: {e}")),
            }
        } else {
            let out = (self.run)("systemctl", &["--user", "show", name, "--property=LoadState,ActiveState,UnitFileState"])
                .map_err(|e| format!("cannot tell whether {name} is loaded: {e}"))?;
            let not_found = out.lines().any(|l| l.trim() == "LoadState=not-found");
            let inactive = out.lines().any(|l| l.trim() == "ActiveState=inactive");
            let disabled = out.lines().any(|l| matches!(l.trim(), "UnitFileState=disabled" | "UnitFileState="));
            Ok(!(not_found || (inactive && disabled)))
        }
    }

    fn load(&self, name: &str, file: &Path) -> Result<(), String> {
        if self.mac {
            (self.run)("launchctl", &["bootstrap", &format!("gui/{}", self.uid), &file.to_string_lossy()]).map(|_| ())
        } else {
            (self.run)("systemctl", &["--user", "daemon-reload"])?;
            (self.run)("systemctl", &["--user", "enable", "--now", name]).map(|_| ())
        }
    }

    /// Stop and unload; a failure is fine only when it is confirmed not loaded.
    /// Goes through `stop_allowed` first: this is the boundary at which a
    /// control-group kill would take the forked tmux servers down.
    fn unload(&self, name: &str) -> Result<(), String> {
        self.stop_allowed(name)?;
        let r = if self.mac {
            (self.run)("launchctl", &["bootout", &self.target(name)]).map(|_| ())
        } else {
            (self.run)("systemctl", &["--user", "disable", "--now", name]).map(|_| ())
        };
        match r {
            Ok(()) => Ok(()),
            Err(e) => match self.loaded(name) {
                Ok(false) => Ok(()),
                Ok(true) => Err(format!("could not stop {name}: {e}")),
                Err(q) => Err(format!("could not stop {name}: {e}; {q}")),
            },
        }
    }

    /// Wait (bounded) until OUR instance runs (a stable pid) and the probe
    /// says Ours.
    fn ready(&self, name: &str) -> Result<u32, String> {
        let step = Duration::from_millis(250);
        // The deadline counts the sleeps AND the time spent probing and
        // querying, so the wait is READY in total, not READY of sleeping.
        let start = std::time::Instant::now();
        let mut slept = Duration::ZERO;
        let mut last = String::from("it did not start");
        loop {
            let busy = start.elapsed().saturating_sub(slept.min(start.elapsed()));
            if slept + busy > READY {
                break;
            }
            if let Some(pid) = self.running(name) {
                match (self.probe)() {
                    Verdict::Ours { .. } if self.running(name) == Some(pid) => return Ok(pid),
                    Verdict::Ours { .. } => last = "it restarted while being checked".into(),
                    Verdict::Occupied(w) => last = w,
                    Verdict::None => last = "it runs but does not listen yet".into(),
                }
            } else {
                last = format!("{name} is not running");
            }
            (self.sleep)(step);
            slept += step;
        }
        Err(format!("{name} is not answering after {} s: {last}", READY.as_secs()))
    }

    fn write(&self, file: &Path, text: &str) -> Result<(), String> {
        let dir = file.parent().ok_or("service file has no directory")?;
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let tmp = dir.join(format!(".{}.tmm-new", file.file_name().unwrap_or_default().to_string_lossy()));
        std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, file).map_err(|e| { let _ = std::fs::remove_file(&tmp); e.to_string() })
    }
}

/// This tmm and this config root.
pub fn current_identity() -> Result<Identity, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe.canonicalize().unwrap_or(exe);
    let dir = crate::config::config_dir();
    let dir = if dir.is_absolute() { dir } else { std::env::current_dir().map_err(|e| e.to_string())?.join(dir) };
    let base = dir.parent().ok_or("config dir has no parent")?.to_path_buf();
    Ok(Identity { exe: exe.to_string_lossy().into(), config_home: base.to_string_lossy().into() })
}

/// What the manager says about a unit's process — three answers, because the
/// decision to stop must not read "could not tell" as "nothing to kill".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunState {
    Running(u32),
    Stopped,
    Unknown(String),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Done {
    Installed(u32),
    AlreadyRunning(u32),
    Started(u32),
    Updated(u32),
    /// The unit gained `KillMode=` and/or `OOMPolicy=` and the manager applied it to
    /// the running instance (daemon-reload); nothing was restarted.
    Protected(u32),
    /// As `Protected`, on a manager that has no `OOMPolicy` at all (systemd before v243):
    /// KillMode is in effect, the OOM protection does not exist there.
    ProtectedWithoutOom(u32),
    Replaced { pid: u32, backup: PathBuf },
}

/// A backup name no earlier backup has.
fn backup_for(file: &Path) -> Result<PathBuf, String> {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let base = file.file_name().unwrap_or_default().to_string_lossy().to_string();
    for n in 0..1000 {
        let p = file.with_file_name(format!("{base}.bak-{stamp}-{n}"));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&p) {
            Ok(_) => return Ok(p),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("no free backup name".into())
}

/// Install (or keep) the service `name` for this tmm and config root.
pub fn install(sys: &Sys, name: &str, replace: bool) -> Result<Done, String> {
    valid_name(name, sys.mac)?;
    let spec = sys.spec(name);
    let rendered = if sys.mac { render_plist(&spec)? } else { render_systemd(&spec)? };
    let file = sys.file(name);
    let on_disk = read_on_disk(&file, name, &sys.me, sys.mac);
    // Whether OUR unit has a process the manager would signal — three
    // answers, and "cannot tell" refuses here, before any file is written
    // (reviewer P1-R1): every arm below either stops or starts a service,
    // and both need to know what is there.
    // Board #156: this first read is also the earliest observation of the old process, kept for
    // `observed()`: a later read that FAILS must not erase a pid seen here.
    let first = sys.run_state(name);
    let ours_running = match (&on_disk, &first) {
        (OnDisk::Ours { .. }, RunState::Running(_)) => true,
        (OnDisk::Ours { .. }, RunState::Unknown(why)) => return Err(format!("cannot tell whether {name} runs ({why}); nothing was changed — a stop under an unknown state and KillMode could kill every tmux server the gateway started")),
        _ => false,
    };
    if sys.mac {
        std::fs::create_dir_all(Path::new(&spec.log).parent().unwrap_or(Path::new("."))).map_err(|e| e.to_string())?;
    }
    match plan(&on_disk, &rendered) {
        // Same bytes and running is a no-op ONLY if the manager has the
        // protection in effect. The file alone proves nothing: a previous
        // install may have written it and failed at daemon-reload, or a
        // drop-in may override it. So the file is reloaded and read back —
        // idempotent, stops nothing — and the gate decides (reviewer P1-R2).
        Plan::Keep if ours_running => {
            // Anything but a confirmed `continue` or a manager that cannot have the property
            // reloads and reads back (a failed or empty query is "not known", not "fine").
            let oom_stale = match sys.effective_oom_policy(name) {
                OomRead::Policy(v) => v != OOM_POLICY,
                OomRead::Unsupported(_) => false,
                OomRead::Unknown(_) => true,
            };
            if !sys.mac && (sys.effective_kill_mode(name).as_deref() != Some(KILL_MODE) || oom_stale) {
                (sys.run)("systemctl", &["--user", "daemon-reload"])?;
                sys.stop_allowed(name).map_err(|e| format!("{e}; the unit file already carries KillMode={KILL_MODE} but the manager does not report it in effect after a reload — look for a drop-in (`systemctl --user cat {name}`); nothing was stopped"))?;
                let covered = sys.oom_policy_confirmed(name)?;
                let pid = sys.running(name).unwrap_or(0);
                return Ok(if covered { Done::Protected(pid) } else { Done::ProtectedWithoutOom(pid) });
            }
            let pid = sys.ready(name)?;
            Ok(Done::AlreadyRunning(pid))
        }
        Plan::Keep => {
            port_free(sys)?;
            sys.unload(name)?;
            sys.load(name, &file)?;
            Ok(Done::Started(sys.ready(name)?))
        }
        Plan::Create => {
            port_free(sys)?;
            sys.write(&file, &rendered)?;
            sys.load(name, &file)?;
            Ok(Done::Installed(sys.ready(name)?))
        }
        // An Update stops the running instance to start the new text, and
        // Protect exists because that stop may be the dangerous one. So on a
        // running unit BOTH first establish the protection without stopping
        // anything — write the new text, `daemon-reload`, read the manager's
        // effective KillMode back — and only an effective `process` lets the
        // stop proceed. If the manager does not confirm it (a reload error, a
        // drop-in forcing another mode, an older systemd), nothing is stopped:
        // the old instance keeps running and the error says what to look at.
        Plan::Update | Plan::Protect if ours_running => {
            let protecting = matches!(plan(&on_disk, &rendered), Plan::Protect);
            // The new text is written and the manager asked to load it;
            // nothing is stopped yet. A failure here leaves the file as the
            // new text on purpose: the next plain `install` finds `Keep` and
            // takes the reload-and-confirm path above, so the half-done state
            // is recovered by the same command that was interrupted — no
            // rollback to report, and no way to be stuck.
            sys.write(&file, &rendered)?;
            if !sys.mac {
                (sys.run)("systemctl", &["--user", "daemon-reload"]).map_err(|e| format!("{e}; the unit file now carries KillMode={KILL_MODE} but the manager has not loaded it — run `tmm gateway install` again once `systemctl --user daemon-reload` works; nothing was stopped"))?;
            }
            sys.stop_allowed(name).map_err(|e| format!("{e}; the unit file now carries KillMode={KILL_MODE} but the manager does not report it in effect after a reload — look for a drop-in (`systemctl --user cat {name}`); nothing was stopped"))?;
            let covered = sys.oom_policy_confirmed(name)?;
            if protecting {
                // Protection applied in place; the running instance is the
                // right binary already. No restart.
                let pid = sys.running(name).unwrap_or(0);
                return Ok(if covered { Done::Protected(pid) } else { Done::ProtectedWithoutOom(pid) });
            }
            // Protection in effect: now the stop is safe. A stop that fails
            // leaves the new text loaded — harmless (the running instance is
            // the old binary with the new, safer KillMode) and self-healing
            // the same way; the error says what did not happen.
            // A stop that fails here leaves the NEW text loaded and the OLD
            // instance running — safe (KillMode=process is in effect), but
            // the running process still has its start-time Environment/PATH,
            // and the next `install` will see Keep + protected and change
            // nothing. Applying the new text is then an explicit restart,
            // once the stop failure is fixed; the message says exactly that.
            let old = observed(sys, name, &first)?;
            sys.unload(name).map_err(|e| format!("{e}; the unit text and KillMode={KILL_MODE} are loaded, but the old instance still runs with its start-time environment — fix the stop failure, then `tmm gateway restart` to apply the new text (a plain `install` will now find nothing to change)"))?;
            // #156: the stopped instance may still be exiting and holding the port.
            released(sys, name, old)?;
            sys.load(name, &file)?;
            Ok(Done::Updated(sys.ready(name)?))
        }
        Plan::Update | Plan::Protect => {
            port_free(sys)?;
            sys.unload(name)?;
            sys.write(&file, &rendered)?;
            sys.load(name, &file)?;
            Ok(Done::Updated(sys.ready(name)?))
        }
        Plan::Refuse(why) if !replace => Err(why),
        // The migration: the old service of THIS name may be the one
        // answering on the port (the #313 hand plist). It is backed up and
        // stopped FIRST; only then must the port be free — so an unrelated
        // occupant still refuses, and the old service is put back.
        Plan::Refuse(_) => {
            // Round 2: the old state is established before anything, the backup included.
            let old = observed(sys, name, &first)?;
            let backup = backup_for(&file)?;
            std::fs::copy(&file, &backup).map_err(|e| format!("back up {}: {e}", file.display()))?;
            let was_running = match old { Old::Pid(p) => Some(p), Old::Stopped => None };
            sys.unload(name).map_err(|e| format!("{e}; nothing changed, the old file is still in place (copy at {})", backup.display()))?;
            let up = released(sys, name, old)
                .map_err(|e| format!("{e} (after stopping the old {name})"))
                .and_then(|_| sys.write(&file, &rendered))
                .and_then(|_| sys.load(name, &file))
                .and_then(|_| sys.ready(name));
            match up {
                Ok(pid) => Ok(Done::Replaced { pid, backup }),
                Err(e) => {
                    let restored = sys.unload(name)
                        .and_then(|_| std::fs::copy(&backup, &file).map(|_| ()).map_err(|e| format!("copy back: {e}")))
                        .and_then(|_| sys.load(name, &file))
                        .and_then(|_| if was_running.is_none() || sys.running(name).is_some() { Ok(()) } else { Err("the restored service did not start".into()) });
                    match restored {
                        Ok(()) if was_running.is_some() => Err(format!("{e}; the previous service was restored from {} and runs again", backup.display())),
                        Ok(()) => Err(format!("{e}; the previous file was restored from {}", backup.display())),
                        Err(r) => Err(format!("{e}; restoring the previous service ALSO failed ({r}) — the old file is kept at {}", backup.display())),
                    }
                }
            }
        }
    }
}

/// What one install knows of the old process BEFORE it stops anything (board #156 rounds 1-2,
/// validator's HOLD at cd382a08, reviewer note 15, leader's amended ruling). `Pid`: the manager
/// named its process (in any read of this install). `Stopped`: a read that succeeded, before the
/// stop, said nothing was running: there is no process to wait for. A state that could not be
/// read is not one of these: `observed` refuses before anything is unloaded.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Old {
    Pid(u32),
    Stopped,
}

/// How long the pre-stop observation may take: a small part of `READY`, counted the same way.
const OBSERVE: Duration = Duration::from_millis(2_000);

/// Establish the old service's state BEFORE the stop, in one bounded step: the read the install
/// made first (`first`; a pid seen there is kept), then reads repeated inside `OBSERVE`. Still
/// unknown at the bound: an error, and the caller has stopped nothing, so there is nothing to
/// restore. After the stop the registration is gone by design (`bootout` removes it), so a
/// "not loaded" read THEN says nothing about the process: this is the only place a
/// "nothing runs" answer counts.
fn observed(sys: &Sys, name: &str, first: &RunState) -> Result<Old, String> {
    if let RunState::Running(p) = first { return Ok(Old::Pid(*p)); }
    let step = Duration::from_millis(250);
    let start = std::time::Instant::now();
    let mut slept = Duration::ZERO;
    let mut why = match first { RunState::Unknown(w) => w.clone(), _ => String::new() };
    loop {
        let busy = start.elapsed().saturating_sub(slept.min(start.elapsed()));
        if slept + busy > OBSERVE {
            return Err(format!("could not read whether {name} runs ({why}) within {} s; nothing was stopped or changed", OBSERVE.as_secs()));
        }
        match sys.run_state(name) {
            RunState::Running(p) => return Ok(Old::Pid(p)),
            RunState::Stopped => return Ok(Old::Stopped),
            RunState::Unknown(w) => why = w,
        }
        (sys.sleep)(step);
        slept += step;
    }
}

/// Board #156: a stop can RETURN before the stopped process has exited, and then the port check
/// that follows meets a listener that is still open. What is what (reviewer note 15, R2):
/// MEASURED on clawdbjs 2026-11-17 11:27: after stopping the old cc.voka.tmux-mobile the port
/// check refused with "ws://127.0.0.1:9899 is not a WebSocket server", and the restore put the
/// old service back. INFERRED: that the listener was the old process still exiting. CITED
/// (launchctl(1), launchd.plist(5), systemctl(1)): `launchctl bootout` removes the job from the
/// domain, so KeepAlive (which governs a loaded job) cannot start it again; `systemctl --user
/// disable --now` waits for its stop job. So after a stop the install WAITS, within `READY`,
/// until the old process is GONE and the port is free. Gone is observed, never inferred: the pid
/// captured before the stop is seen dead (`Sys.alive`); a pre-stop "nothing ran" needs no wait;
/// no read after the stop is used as proof. A free port alone proves nothing about the process.
/// As in `ready()`, the budget is checked BEFORE each poll, so no observation starts past it,
/// and at the bound the refusal is the last poll's reason: the pid that still runs, or the port.
fn released(sys: &Sys, name: &str, mut old: Old) -> Result<(), String> {
    let step = Duration::from_millis(250);
    let start = std::time::Instant::now();
    let mut slept = Duration::ZERO;
    let mut last = String::new();
    loop {
        let busy = start.elapsed().saturating_sub(slept.min(start.elapsed()));
        if slept + busy > READY {
            return Err(last);
        }
        if let Old::Pid(p) = old {
            if !(sys.alive)(p) {
                old = Old::Stopped;
            }
        }
        match &old {
            Old::Pid(p) => last = format!("the stopped {name} (pid {p}) still runs after {} s", READY.as_secs()),
            Old::Stopped => match port_free(sys) {
                Ok(()) => return Ok(()),
                Err(e) => last = e,
            },
        }
        (sys.sleep)(step);
        slept += step;
    }
}

/// Nothing of ours runs: the port must be free, or a new instance could
/// only fail — and another gateway answering would mask that.
fn port_free(sys: &Sys) -> Result<(), String> {
    match (sys.probe)() {
        Verdict::None => Ok(()),
        Verdict::Ours { url, .. } => Err(format!("this machine's gateway already answers at {url}, outside this service (a foreground `tmm gateway start`, or another service); stop it first")),
        Verdict::Occupied(who) => Err(format!("the port is held: {who}")),
    }
}

fn ours_installed(sys: &Sys, name: &str) -> Result<Option<PathBuf>, String> {
    valid_name(name, sys.mac)?;
    let file = sys.file(name);
    match read_on_disk(&file, name, &sys.me, sys.mac) {
        OnDisk::Absent => Ok(None),
        OnDisk::Ours { .. } => Ok(Some(file)),
        OnDisk::NotOurs(why) => Err(format!("{why}; refusing")),
    }
}

pub fn uninstall(sys: &Sys, name: &str) -> Result<bool, String> {
    let Some(file) = ours_installed(sys, name)? else { return Ok(false) };
    sys.unload(name)?;
    std::fs::remove_file(&file).map_err(|e| e.to_string())?;
    if !sys.mac {
        (sys.run)("systemctl", &["--user", "daemon-reload"])?;
    }
    Ok(true)
}

pub fn restart(sys: &Sys, name: &str) -> Result<u32, String> {
    let file = ours_installed(sys, name)?.ok_or_else(|| format!("{name} is not installed: run tmm gateway install"))?;
    // `pnpm run gateway:update` comes through here after every merge: the
    // manager's effective KillMode decides whether this restart is safe.
    sys.stop_allowed(name)?;
    if sys.mac {
        if (sys.run)("launchctl", &["kickstart", "-k", &sys.target(name)]).is_err() {
            sys.load(name, &file)?;
        }
    } else {
        (sys.run)("systemctl", &["--user", "restart", name])?;
    }
    sys.ready(name)
}

/// Installed (ours?) and the running pid — read-only.
pub fn state(sys: &Sys, name: &str) -> (Result<bool, String>, Option<u32>) {
    (ours_installed(sys, name).map(|f| f.is_some()), sys.running(name))
}

/// For an installed unit of ours on systemd: the warning to print when the
/// protection is not in effect (board #350), else `None`. Read-only. The
/// EFFECTIVE value — the manager's — is what matters while the unit runs;
/// when it does not run, the file is the only thing that will be loaded, so
/// the file is read. `None` for launchd, an absent unit, or one not ours.
pub fn protection_warning(sys: &Sys, name: &str) -> Option<String> {
    if sys.mac {
        return None;
    }
    let file = ours_installed(sys, name).ok()??;
    let found = match sys.run_state(name) {
        RunState::Running(_) => sys.effective_kill_mode(name),
        RunState::Stopped => std::fs::read_to_string(file).ok().and_then(|t| unit_kill_mode(&t)),
        // Not knowing whether it runs is not knowing whether it is protected.
        RunState::Unknown(why) => return Some(format!("{name}: cannot tell whether it runs ({why}), so whether KillMode={KILL_MODE} protects it is unknown; nothing of tmm's will stop or restart it until the manager answers")),
    };
    match found {
        Some(v) if v == KILL_MODE => None,
        found => Some(kill_mode_warning(name, found.as_deref())),
    }
}

/// What `status` shows for an installed unit of ours on systemd (board #438): the policy as
/// the MANAGER reports it while the unit runs (the file only declares what the next load
/// applies), as the file says when it does not run, or "unknown" with the reason; and, when an
/// OOM kill of a process in the unit's cgroup would stop the gateway or that is not known,
/// the warning. A manager whose own successful answer has no such property (systemd before v243) is
/// shown as such and not warned about. `None` on launchd, for a unit that is not ours, or when
/// the run state itself is unknown (`protection_warning` says that).
pub struct OomView {
    pub shown: String,
    pub warning: Option<String>,
}

pub fn oom_view(sys: &Sys, name: &str) -> Option<OomView> {
    if sys.mac {
        return None;
    }
    let file = ours_installed(sys, name).ok()??;
    let (found, source) = match sys.run_state(name) {
        RunState::Running(_) => match sys.effective_oom_policy(name) {
            OomRead::Policy(v) => (Some(v), "manager"),
            OomRead::Unsupported(why) => return Some(OomView { shown: format!("not available ({why})"), warning: None }),
            OomRead::Unknown(why) => return Some(OomView { shown: format!("unknown ({why})"), warning: Some(oom_unknown_warning(name, &why)) }),
        },
        RunState::Stopped => (std::fs::read_to_string(file).ok().and_then(|t| unit_oom_policy(&t)), "unit file; not running"),
        RunState::Unknown(_) => return None,
    };
    let shown = match &found {
        Some(v) => format!("OOMPolicy={v} ({source})"),
        None => format!("no OOMPolicy in the unit ({source})"),
    };
    let warning = match found {
        Some(v) if v == OOM_POLICY => None,
        found => Some(oom_policy_warning(name, found.as_deref())),
    };
    Some(OomView { shown, warning })
}

/// The warning half of [`oom_view`].
pub fn oom_warning(sys: &Sys, name: &str) -> Option<String> {
    oom_view(sys, name)?.warning
}

/// The command that shows the service's log — for OUR service only.
pub fn logs_command(sys: &Sys, name: &str, follow: bool) -> Result<(String, Vec<String>), String> {
    ours_installed(sys, name)?.ok_or_else(|| format!("{name} is not installed"))?;
    Ok(if sys.mac {
        let mut a = vec!["-n".to_string(), "100".into()];
        if follow { a.push("-f".into()); }
        a.push(sys.spec(name).log);
        ("tail".into(), a)
    } else {
        let mut a = vec!["--user".to_string(), "-u".into(), name.into(), "-n".into(), "100".into(), "--no-pager".into()];
        if follow { a.push("-f".into()); }
        ("journalctl".into(), a)
    })
}

#[cfg(test)]
#[path = "service_tests.rs"]
mod tests;
