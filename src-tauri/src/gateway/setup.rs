//! First-run setup (board #323, owner 2026-10-09: "如果本地没有 TMM 的配置，启动时
//! 可以提供配置引导").
//!
//! `tmm setup` runs it alone; `tmm gateway` / `gateway install|start` run it
//! when config.toml does not exist yet. A terminal only: without one nothing
//! is asked, and only what `Config::load` already does on its own happens
//! (a token and a machine id), which the caller says.
//!
//! The answers land in config.toml through the ONE schema Config reads
//! (`config::validate_file`), edited in the file's own text by
//! `config_door::set_keys` (board #246): every key it did not ask about, every
//! comment, every line ending, and an answered key's own spacing and inline
//! comment, stay. Nothing is written when the
//! existing file does not parse, when the reader cancels (EOF / an empty
//! line where a value is required is not a cancel — it takes the default),
//! or when an answer is invalid. The write is atomic (a 0600 temp file in
//! the same directory, then rename), because the file holds the token.

use std::io::{BufRead, Write};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answers {
    pub port: u16,
    pub host: String,
    /// None = tmux's default socket.
    pub tmux_socket: Option<String>,
    pub token: String,
    /// Both or neither.
    pub tls: Option<(String, String)>,
    /// How each answer came (board #234, rulings 234-4 (1), 234-5 (1)), decided again inside
    /// config.toml's door on the file as it is under the lock (`apply`).
    pub how: Hows,
}

/// How one answer came.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum How {
    /// The person typed it (an address, a path), or 'n' (a new token), or '-' (cleared): applied
    /// as given.
    #[default]
    Given,
    /// Enter on a value the file HAD when it was shown: the file's state under the lock is left as
    /// it is, present or absent, byte for byte (Enter is not an instruction to restore or rewrite).
    Kept,
    /// The wizard made it because the file had none (the port, the address, a new token): set only
    /// where the file under the lock still lacks the key.
    Default,
}

/// `How` per field (`Answers::how`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hows {
    pub port: How,
    pub host: How,
    pub tmux_socket: How,
    pub token: How,
    pub tls: How,
}

/// What the wizard starts from: the current file's values, else the defaults.
#[derive(Debug, Clone)]
pub struct Start {
    pub port: u16,
    pub host: String,
    pub tmux_socket: Option<String>,
    pub token: Option<String>,
    pub tls: Option<(String, String)>,
    /// The file had a port / a host (else the value above is the wizard's default).
    pub had_port: bool,
    pub had_host: bool,
    /// The socket of a running tmux server, offered as a hint.
    pub detected_socket: Option<String>,
    /// What a relative path answer is resolved against (the caller's cwd)
    /// and what `~` means: paths are SAVED absolute, because the service
    /// runs from another directory.
    pub cwd: std::path::PathBuf,
    pub home: Option<std::path::PathBuf>,
}

/// `v` as an absolute path: `~` / `~/…` expanded, a relative path joined to
/// `cwd`. Lexical only — the file need not exist (a socket may not yet).
pub fn absolute(v: &str, cwd: &Path, home: Option<&Path>) -> Result<String, String> {
    let p = if v == "~" {
        home.ok_or("~ needs HOME")?.to_path_buf()
    } else if let Some(rest) = v.strip_prefix("~/") {
        home.ok_or("~ needs HOME")?.join(rest)
    } else if v.starts_with('~') {
        return Err(format!("{v}: only ~ and ~/… are expanded"));
    } else {
        cwd.join(v)
    };
    Ok(p.to_string_lossy().into_owned())
}

impl Start {
    pub fn from_file(text: &str, detected_socket: Option<String>, cwd: std::path::PathBuf, home: Option<std::path::PathBuf>) -> Result<Self, String> {
        crate::config::validate_file(text)?;
        let doc: toml::Table = text.parse().map_err(|_| "not valid TOML".to_string())?;
        let s = |k: &str| doc.get(k).and_then(|v| v.as_str()).map(str::to_string).filter(|v| !v.is_empty());
        let port = doc.get("port").and_then(|v| v.as_integer()).and_then(|p| u16::try_from(p).ok()).unwrap_or(9899);
        let tls = match (s("tls_cert"), s("tls_key")) {
            (Some(c), Some(k)) => Some((c, k)),
            _ => None,
        };
        let had_port = doc.get("port").and_then(|v| v.as_integer()).and_then(|p| u16::try_from(p).ok()).is_some();
        Ok(Start { port, host: s("host").unwrap_or_else(|| "0.0.0.0".into()), had_port, had_host: s("host").is_some(), tmux_socket: s("tmux_socket"), token: s("token"), tls, detected_socket, cwd, home })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Done(Answers),
    Cancelled,
}

/// One answer: `Some((value, kept))`, `kept` when the person pressed Enter on the default;
/// `None` at EOF.
fn ask(input: &mut dyn BufRead, out: &mut dyn Write, prompt: &str, default: &str) -> Result<Option<(String, bool)>, String> {
    if default.is_empty() {
        write!(out, "{prompt}: ").map_err(|e| e.to_string())?;
    } else {
        write!(out, "{prompt} [{default}]: ").map_err(|e| e.to_string())?;
    }
    out.flush().map_err(|e| e.to_string())?;
    let mut line = String::new();
    if input.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
        return Ok(None); // EOF: cancelled
    }
    let v = line.trim();
    Ok(Some(if v.is_empty() { (default.to_string(), true) } else { (v.to_string(), false) }))
}

/// The wizard over any input/output (pure enough to test with scripted
/// answers). Re-asks an invalid answer up to three times, then cancels.
pub fn wizard(input: &mut dyn BufRead, out: &mut dyn Write, start: &Start, new_token: &dyn Fn() -> String) -> Result<Outcome, String> {
    macro_rules! get {
        ($prompt:expr, $default:expr, $check:expr) => {{
            let mut got = None;
            for _ in 0..3 {
                let Some((v, kept)) = ask(input, out, $prompt, $default)? else { return Ok(Outcome::Cancelled) };
                match $check(&v) {
                    Ok(x) => { got = Some((x, kept)); break; }
                    Err(e) => writeln!(out, "  {e}").map_err(|e| e.to_string())?,
                }
            }
            match got { Some(x) => x, None => return Ok(Outcome::Cancelled) }
        }};
    }
    writeln!(out, "TeamMux setup — {}", crate::config::config_file().display()).map_err(|e| e.to_string())?;
    let (port, kept_port) = get!("Port", &start.port.to_string(), |v: &str| v.parse::<u16>().ok().filter(|p| *p > 0).ok_or("a port is 1–65535".to_string()));
    writeln!(out, "  0.0.0.0 = reachable from your phone on this network (the token is the guard, not encryption — use TLS or Tailscale off your LAN);").map_err(|e| e.to_string())?;
    writeln!(out, "  127.0.0.1 = this machine only.").map_err(|e| e.to_string())?;
    let (host, kept_host) = get!("Listen on", &start.host, |v: &str| v.parse::<std::net::IpAddr>().map(|_| v.to_string()).map_err(|_| "an IP address, e.g. 0.0.0.0 or 127.0.0.1".to_string()));
    if let Some(d) = &start.detected_socket {
        writeln!(out, "  a running tmux server uses {d}; leave empty for tmux's default socket.").map_err(|e| e.to_string())?;
    }
    let sock_default = start.tmux_socket.clone().unwrap_or_default();
    let abs = |v: &str| absolute(v, &start.cwd, start.home.as_deref());
    // With a value already set, Enter KEEPS it; `-` is how to clear it.
    let sock_prompt = if sock_default.is_empty() { "tmux socket (-S path, empty = default)" } else { "tmux socket (-S path; Enter keeps it, - = default)" };
    let (tmux_socket, kept_socket) = get!(sock_prompt, &sock_default, |v: &str| {
        if v.is_empty() || v == "-" { Ok(None) } else { abs(v).map(Some) }
    });
    // Keeping the file's token is Kept, a token made because the file has none is Default; asking
    // for a NEW one is Given.
    let (token, how_token) = match &start.token {
        Some(t) => {
            let (keep, _) = get!("Keep the existing token? (y/n)", "y", |v: &str| match v.to_ascii_lowercase().as_str() {
                "y" | "yes" => Ok(true),
                "n" | "no" => Ok(false),
                _ => Err("y or n".to_string()),
            });
            if keep { (t.clone(), How::Kept) } else { (new_token(), How::Given) }
        }
        None => (new_token(), How::Default),
    };
    let tls_default = start.tls.as_ref().map(|(c, _)| c.clone()).unwrap_or_default();
    let cert_prompt = if tls_default.is_empty() { "TLS certificate (PEM path, empty = no TLS)" } else { "TLS certificate (PEM path; Enter keeps it, - = no TLS)" };
    let (cert, kept_tls) = get!(cert_prompt, &tls_default, |v: &str| {
        if v.is_empty() || v == "-" { return Ok(None) }
        let a = abs(v)?;
        if Path::new(&a).is_file() { Ok(Some(a)) } else { Err(format!("no file at {a}")) }
    });
    // Whether Enter was pressed on the key too (ruling 234-6: the pair is Kept only with Enter on both).
    let mut kept_key = true;
    let tls = match cert {
        None => None,
        Some(c) => {
            let key_default = start.tls.as_ref().map(|(_, k)| k.clone()).unwrap_or_default();
            let (key, entered) = get!("TLS private key (PEM path)", &key_default, |v: &str| {
                let a = abs(v)?;
                if Path::new(&a).is_file() { Ok(a) } else { Err(format!("a key file is required with a certificate (no file at {a:?})")) }
            });
            kept_key = entered;
            Some((c, key))
        }
    };
    // Enter on a value the file had is Kept; Enter on the wizard's own default is Default; a typed
    // answer is Given. Decided from what the person did at the prompt, BEFORE any normalisation of
    // the value (absolute paths), never by comparing values (ruling 234-6).
    let how = |entered: bool, had: bool| if !entered { How::Given } else if had { How::Kept } else { How::Default };
    let how = Hows {
        port: how(kept_port, start.had_port),
        host: how(kept_host, start.had_host),
        tmux_socket: how(kept_socket, start.tmux_socket.is_some()),
        token: how_token,
        tls: how(kept_tls && kept_key, start.tls.is_some()),
    };
    Ok(Outcome::Done(Answers { port, host, tmux_socket, token, tls, how }))
}

/// `existing` (the file as it is NOW, under config.toml's lock) with the answers set — every
/// other key and comment kept — checked against the one schema. An answer the person gave is set
/// as given; a Kept one leaves `existing` as it is; a Default one is set only where `existing`
/// lacks the key: so what another writer put there, or removed, while the questions were asked
/// stays as that writer left it (board #234, rulings 234-4 (1), 234-5 (1)).
pub fn apply(existing: &str, a: &Answers) -> Result<crate::config_door::Changes, String> {
    crate::config::validate_file(existing).map_err(|e| format!("config.toml does not parse ({e}); fix or move it — nothing was written"))?;
    let doc: toml::Table = existing.parse().map_err(|_| "config.toml is not valid TOML — nothing was written".to_string())?;
    let there = |k: &str| doc.get(k).is_some_and(|v| v.as_str().is_none_or(|s| !s.is_empty()));
    // Given: applied; Kept: the file's state left as it is; Default: set only where it is missing.
    let set = |how: How, key: &str| match how {
        How::Given => true,
        How::Kept => false,
        How::Default => !there(key),
    };
    // The changes, which the door applies in the file's own text (config_door::set_keys, board #246): a replaced
    // value keeps its line, an inserted key the file's line endings, a removed key takes only its own line.
    let mut changes: crate::config_door::Changes = Vec::new();
    if set(a.how.port, "port") {
        changes.push(("port", Some(i64::from(a.port).into())));
    }
    if set(a.how.host, "host") {
        changes.push(("host", Some(a.host.as_str().into())));
    }
    if set(a.how.token, "token") {
        changes.push(("token", Some(a.token.as_str().into())));
    }
    if set(a.how.tmux_socket, "tmux_socket") {
        changes.push(("tmux_socket", a.tmux_socket.as_deref().map(Into::into)));
    }
    if set(a.how.tls, "tls_cert") {
        let (c, k) = a.tls.as_ref().map(|(c, k)| (c.as_str(), k.as_str())).unzip();
        changes.push(("tls_cert", c.map(Into::into)));
        changes.push(("tls_key", k.map(Into::into)));
    }
    crate::config::validate_file(&crate::config_door::set_keys(existing, &changes)?)?;
    Ok(changes)
}


fn detect_socket() -> Option<String> {
    let out = std::process::Command::new("tmux").args(["display-message", "-p", "#{socket_path}"]).output().ok()?;
    let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !p.is_empty()).then_some(p)
}

/// config.toml as it is: `None` only when it does not EXIST. Any other
/// read failure, non-UTF-8 bytes or a file the schema rejects is an error —
/// and nothing is written or initialised after one (fail closed).
pub fn read_existing(path: &Path) -> Result<Option<String>, String> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{} cannot be read ({}) — nothing was written", path.display(), e.kind())),
    };
    let text = String::from_utf8(bytes).map_err(|_| format!("{} is not UTF-8 text — nothing was written", path.display()))?;
    crate::config::validate_file(&text).map_err(|e| format!("{} does not parse ({e}); fix or move it — nothing was written", path.display()))?;
    Ok(Some(text))
}

/// What the setup step decided.
#[derive(Debug, PartialEq, Eq)]
pub enum FirstRun {
    /// config.toml already existed and parses: nothing asked.
    Existing,
    /// The reader answered and config.toml was written.
    Proceed,
    /// The reader cancelled (EOF, three bad answers): nothing was written,
    /// and the command that asked MUST stop — no unit, no start.
    Cancelled,
    /// No terminal and no config.toml: the defaults a first start makes (a
    /// token and a machine id) were created, and the caller says so.
    NonInteractiveDefaults,
}

/// The one setup step, over any input/output. `interactive` = a terminal
/// is attached; `force` = `tmm setup` (ask even when the file exists).
pub fn setup_step(path: &Path, interactive: bool, force: bool, input: &mut dyn BufRead, out: &mut dyn Write, detected: Option<String>, cwd: std::path::PathBuf, home: Option<std::path::PathBuf>, new_token: &dyn Fn() -> String, init_defaults: &dyn Fn()) -> Result<FirstRun, String> {
    // The same read/validate boundary in every mode, BEFORE anything else.
    let existing = read_existing(path)?;
    if existing.is_some() && !force {
        return Ok(FirstRun::Existing);
    }
    if !interactive {
        if existing.is_some() {
            return Ok(FirstRun::Existing);
        }
        init_defaults();
        return Ok(FirstRun::NonInteractiveDefaults);
    }
    let text = existing.unwrap_or_default();
    let start = Start::from_file(&text, detected, cwd, home)?;
    match wizard(input, out, &start, new_token)? {
        Outcome::Cancelled => Ok(FirstRun::Cancelled),
        // Board #234 (ruling 234-4 (1)): through config.toml's one door, and the DECISIONS made
        // there on the file as it is under its lock: `apply` sets what the person gave and leaves
        // what another writer put there meanwhile (the keys, a token a first start wrote). A token
        // the wizard made is used only if the file still has none, and setup says when it was not.
        Outcome::Done(a) => {
            let kept_other = crate::config_door::edit(path, |now| {
                let now = match now {
                    Some(t) => { crate::config::validate_file(t).map_err(|e| format!("{} does not parse ({e}); fix or move it — nothing was written", path.display()))?; t }
                    None => "",
                };
                let made_token = a.how.token == How::Default;
                let theirs = made_token && now.parse::<toml::Table>().ok().and_then(|t| t.get("token").and_then(|v| v.as_str()).map(|s| !s.is_empty())).unwrap_or(false);
                apply(now, &a).map(|changes| (theirs, changes))
            })?;
            if kept_other {
                writeln!(out, "  config.toml got a token while the questions were asked (a gateway's first start); that token is kept").map_err(|e| e.to_string())?;
            }
            Ok(FirstRun::Proceed)
        }
    }
}

fn step_here(force: bool) -> Result<FirstRun, String> {
    use std::io::IsTerminal;
    let path = crate::config::config_file();
    let stdin = std::io::stdin();
    let interactive = stdin.is_terminal();
    let mut input = stdin.lock();
    let mut out = std::io::stdout();
    let cwd = std::env::current_dir().map_err(|e| format!("cwd: {e}"))?;
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let r = setup_step(&path, interactive, force, &mut input, &mut out, detect_socket(), cwd, home,
        &|| uuid::Uuid::new_v4().to_string(), &|| { let _ = crate::config::Config::load(); })?;
    match r {
        FirstRun::Proceed => {
            println!("✓ wrote {}", path.display());
            println!("  next: tmm gateway   (installs and starts the background service)");
        }
        FirstRun::Cancelled => println!("\nsetup cancelled — nothing was written"),
        FirstRun::NonInteractiveDefaults => eprintln!("setup: not a terminal — nothing asked; defaults apply ({} has a token and nothing else). Run tmm setup in a terminal to choose.", path.display()),
        FirstRun::Existing if force => eprintln!("setup: not a terminal — nothing asked; {} is unchanged", path.display()),
        FirstRun::Existing => {}
    }
    Ok(r)
}

/// `tmm setup`.
pub fn run_interactive() -> Result<FirstRun, String> {
    step_here(true)
}

/// The first-run step of `tmm gateway`: asks only when there is no
/// config.toml yet; refuses (Err) when the existing file cannot be read.
pub fn first_run() -> Result<FirstRun, String> {
    step_here(false)
}

/// What `tmm setup --host <addr> [--replace]` did (board #216, ruling 216-8): the one non-interactive door to the
/// listen address, so an installing agent never edits config.toml in a shell (a path with a space and an indented
/// `host` line both broke the guide's edit, validator note 31).
#[derive(Debug, PartialEq, Eq)]
pub enum HostSet {
    /// No config.toml: created with the defaults a first start makes (a token, a machine id) and this host.
    Created,
    /// The file had no host and `--replace` was given: set (every other key and comment kept).
    Set,
    /// The file exists with no host and `--replace` was not given: nothing written (an existing install's address,
    /// in effect the default, is the person's: ruling 216-16, withdrawing 216-9's 'no host -> set').
    Unset,
    /// The file already says this host: nothing written.
    Same,
    /// The file says ANOTHER host and `--replace` was not given: nothing written. Carries the file's host.
    Different(String),
    /// `--replace`: the other host was replaced by this one. Carries the old one.
    Replaced(String),
}

/// The decision and the changes for `existing` (None = no file), pure: `host` must be an IP address, the file must
/// parse, and the result is checked against the one schema. A new file gets `new_token()`; an existing token is
/// never touched.
pub fn host_edit(existing: Option<&str>, host: &str, replace: bool, new_token: &dyn Fn() -> String) -> Result<(HostSet, crate::config_door::Changes), String> {
    host.parse::<std::net::IpAddr>().map_err(|_| format!("--host takes an IP address, e.g. 127.0.0.1 or 0.0.0.0 (got {host:?}); nothing was written"))?;
    let text = existing.unwrap_or_default();
    crate::config::validate_file(text).map_err(|e| format!("config.toml does not parse ({e}); nothing was written"))?;
    let doc: toml::Table = text.parse().map_err(|_| "config.toml is not valid TOML — nothing was written".to_string())?;
    let now = doc.get("host").and_then(|v| v.as_str()).map(str::to_string).filter(|h| !h.is_empty());
    // ADDRESSES, not spellings (ruling 216-14, validator note 52: a non-canonical IPv6 of the same address).
    let wanted: std::net::IpAddr = host.parse().expect("parsed above");
    let outcome = match (&now, existing) {
        (Some(h), _) if h.parse::<std::net::IpAddr>().ok() == Some(wanted) => return Ok((HostSet::Same, vec![])),
        (Some(h), _) if !replace => return Ok((HostSet::Different(h.clone()), vec![])),
        (Some(h), _) => HostSet::Replaced(h.clone()),
        (None, None) => HostSet::Created,
        (None, Some(_)) if !replace => return Ok((HostSet::Unset, vec![])),
        (None, Some(_)) => HostSet::Set,
    };
    // Applied by the door in the file's own text (config_door::set_keys, board #246): the old host's line keeps
    // its comment.
    let mut changes: crate::config_door::Changes = vec![("host", Some(host.into()))];
    if outcome == HostSet::Created {
        // The file's own token, never one from the environment: the service reads the file only.
        changes.push(("token", Some(new_token().into())));
    }
    crate::config::validate_file(&crate::config_door::set_keys(text, &changes)?)?;
    Ok((outcome, changes))
}

/// `tmm setup --host <addr> [--replace]`: no question, no token printed. `Ok(false)` = refused (another host is set
/// and `--replace` was not given), with the reason already said.
pub fn run_host(host: &str, replace: bool) -> Result<bool, String> {
    let path = crate::config::config_file();
    // Measured on #216: a first start made by Config::load with TOKEN exported wrote no token to the file, so the
    // new file's token is made here (the file is what the service reads). Board #234: through config.toml's one
    // door, deciding on the file as it is under its lock.
    let outcome = crate::config_door::edit(&path, |now| {
        if let Some(t) = now {
            crate::config::validate_file(t).map_err(|e| format!("{} does not parse ({e}); fix or move it — nothing was written", path.display()))?;
        }
        host_edit(now, host, replace, &|| uuid::Uuid::new_v4().to_string())
    })?;
    match &outcome {
        HostSet::Created => println!("✓ wrote {} with host = \"{host}\" and a new token (not shown)", path.display()),
        HostSet::Set => println!("✓ {}: host = \"{host}\" (the rest unchanged)", path.display()),
        HostSet::Same => println!("✓ {}: host is already \"{host}\"; nothing written", path.display()),
        HostSet::Replaced(old) => println!("✓ {}: host \"{old}\" replaced by \"{host}\"", path.display()),
        HostSet::Unset => {
            eprintln!("setup: {} exists and has no host, so \"{}\" is in effect; nothing was written. To change it: tmm setup --host {host} --replace", path.display(), crate::config::DEFAULT_HOST);
            return Ok(false);
        }
        HostSet::Different(old) => {
            eprintln!("setup: {} already says host = \"{old}\"; nothing was written. To change it: tmm setup --host {host} --replace", path.display());
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The text the door writes for `apply`'s changes (board #246: the writer returns changes, the door applies them).
    pub(crate) fn applied(existing: &str, a: &Answers) -> Result<String, String> {
        crate::config_door::set_keys(existing, &apply(existing, a)?)
    }

    /// `host_edit` with the text the door would write (`None`: no change).
    pub(crate) fn host_text(existing: Option<&str>, host: &str, replace: bool, new_token: &dyn Fn() -> String) -> Result<(HostSet, Option<String>), String> {
        let (o, changes) = host_edit(existing, host, replace, new_token)?;
        Ok((o, if changes.is_empty() { None } else { Some(crate::config_door::set_keys(existing.unwrap_or(""), &changes)?) }))
    }

    fn start(text: &str) -> Start {
        Start::from_file(text, Some("/tmp/tmux-1000/default".into()), "/work/here".into(), Some("/home/u".into())).unwrap()
    }
    fn run(text: &str, script: &str) -> (Outcome, String) {
        let mut out = Vec::new();
        let o = wizard(&mut script.as_bytes(), &mut out, &start(text), &|| "fresh-token".into()).unwrap();
        (o, String::from_utf8(out).unwrap())
    }

    #[test]
    fn defaults_come_from_the_file_and_an_empty_answer_keeps_them() {
        let (o, out) = run("port = 9900\nhost = \"127.0.0.1\"\ntoken = \"old\"\n", "\n\n\n\n\n");
        assert_eq!(o, Outcome::Done(Answers { port: 9900, host: "127.0.0.1".into(), tmux_socket: None, token: "old".into(), tls: None, how: Hows { port: How::Kept, host: How::Kept, tmux_socket: How::Default, token: How::Kept, tls: How::Default } }));
        assert!(out.contains("0.0.0.0 = reachable from your phone") && out.contains("127.0.0.1 = this machine only"));
        assert!(out.contains("/tmp/tmux-1000/default"), "the detected socket is offered");
        let (o, _) = run("", "\n\n\n\n");
        assert_eq!(o, Outcome::Done(Answers { port: 9899, host: "0.0.0.0".into(), tmux_socket: None, token: "fresh-token".into(), tls: None, how: Hows { port: How::Default, host: How::Default, tmux_socket: How::Default, token: How::Default, tls: How::Default } }), "fresh: 0.0.0.0 and a new token, all the wizard's defaults");
    }

    #[test]
    fn invalid_answers_are_asked_again_and_eof_cancels() {
        let (o, out) = run("", "99999\n0\n8080\nlocalhost\n127.0.0.1\n/tmp/s\n\n");
        assert!(out.contains("a port is 1–65535") && out.contains("an IP address"));
        assert_eq!(o, Outcome::Done(Answers { port: 8080, host: "127.0.0.1".into(), tmux_socket: Some("/tmp/s".into()), token: "fresh-token".into(), tls: None, how: Hows { port: How::Given, host: How::Given, tmux_socket: How::Given, token: How::Default, tls: How::Default } }));
        assert_eq!(run("", "8080\n").0, Outcome::Cancelled, "EOF mid-way writes nothing");
        assert_eq!(run("", "x\nx\nx\n").0, Outcome::Cancelled, "three bad answers cancel");
        // An existing value: Enter keeps it, and the prompt says how to clear it.
        let (o, out) = run("tmux_socket = \"/s\"\ntls_cert = \"/c\"\ntls_key = \"/k\"\n", "\n\n\n-\n");
        assert!(out.contains("Enter keeps it, - = default") && out.contains("Enter keeps it, - = no TLS"), "{out}");
        assert!(matches!(o, Outcome::Done(Answers { tmux_socket: Some(ref s), tls: None, .. }) if s == "/s"), "{o:?}");
        let (_, out) = run("", "\n\n\n\n");
        assert!(!out.contains("Enter keeps"), "no value: the plain prompt");
        let (o, _) = run("token = \"old\"\n", "\n\n\nn\n\n");
        assert!(matches!(o, Outcome::Done(Answers { ref token, .. }) if token == "fresh-token"), "declining to keep the token makes a new one");
    }

    /// Ruling 234-6: Enter on every value the file HAD yields Kept for all five fields, whatever
    /// normalisation would make of the value (relative socket and TLS paths, a '~' path); the
    /// classification never compares values. A typed key makes the TLS pair Given.
    #[test]
    fn enter_on_every_shown_value_is_kept_for_all_five_fields() {
        let dir = crate::config::test_scratch("setup-kept");
        std::fs::create_dir_all(dir.join("tls")).unwrap();
        std::fs::write(dir.join("tls/c.pem"), "x").unwrap();
        std::fs::write(dir.join("tls/k.pem"), "x").unwrap();
        let text = "port = 9900\nhost = \"127.0.0.1\"\ntoken = \"old\"\ntmux_socket = \"~/s.sock\"\ntls_cert = \"tls/c.pem\"\ntls_key = \"tls/k.pem\"\n";
        let start = Start::from_file(text, None, dir.clone(), Some("/home/u".into())).unwrap();
        let mut out = Vec::new();
        let o = wizard(&mut "\n\n\ny\n\n\n".as_bytes(), &mut out, &start, &|| "fresh".into()).unwrap();
        let Outcome::Done(a) = o else { panic!("done") };
        assert_eq!(a.how, Hows { port: How::Kept, host: How::Kept, tmux_socket: How::Kept, token: How::Kept, tls: How::Kept }, "{a:?}");
        assert_eq!(applied(text, &a).unwrap(), text, "the file byte for byte");
        // A typed key makes the pair Given (the certificate's Enter is not enough).
        let o = wizard(&mut format!("\n\n\ny\n\n{}\n", dir.join("tls/k.pem").display()).as_bytes(), &mut Vec::new(), &start, &|| "fresh".into()).unwrap();
        let Outcome::Done(a) = o else { panic!("done") };
        assert_eq!(a.how.tls, How::Given);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn tls_needs_both_existing_files() {
        let dir = crate::config::test_scratch("setup-tls");
        std::fs::create_dir_all(&dir).unwrap();
        let (c, k) = (dir.join("c.pem"), dir.join("k.pem"));
        std::fs::write(&c, "x").unwrap();
        std::fs::write(&k, "x").unwrap();
        let script = format!("\n\n\n/nope.pem\n{}\n/nope.key\n{}\n", c.display(), k.display());
        let (o, out) = run("", &script);
        assert!(out.contains("no file at /nope.pem") && out.contains("a key file is required"));
        assert!(matches!(o, Outcome::Done(Answers { tls: Some(_), .. })));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn apply_sets_the_answers_and_keeps_every_other_key_and_comment() {
        let existing = "# my notes\ntoken = \"old\"\nteam_rules = \"keep me\"\n# about tls\ntls_cert = \"/c\"\ntls_key = \"/k\"\n\n[extra]\nx = 1\n";
        let a = Answers { port: 9900, host: "127.0.0.1".into(), tmux_socket: Some("/s".into()), token: "old".into(), tls: None, how: Hows::default() };
        let text = applied(existing, &a).unwrap();
        assert!(text.contains("# my notes") && text.contains("team_rules = \"keep me\"") && text.contains("[extra]\nx = 1"));
        assert!(text.contains("port = 9900") && text.contains("host = \"127.0.0.1\"") && text.contains("tmux_socket = \"/s\""));
        assert!(!text.contains("tls_cert") && !text.contains("tls_key"), "no TLS answered: both removed");
        crate::config::validate_file(&text).unwrap();
        assert!(applied("port = \"not a number\"\n", &a).is_err(), "a file that does not parse is never rewritten");
        assert!(applied("port = 99999\n", &a).is_err(), "out of range for the schema");
    }

    #[cfg(unix)]
    #[test]
    fn the_write_is_atomic_and_0600() {
        use std::os::unix::fs::PermissionsExt;
        let dir = crate::config::test_scratch("setup-write");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("config.toml");
        std::fs::write(&p, "token = \"a\"\n").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o644)).unwrap();
        // Board #234: the one door (`config_door::edit`) is the only writer; its lock file stays beside the file.
        crate::config_door::edit(&p, |_| Ok(((), vec![("token", Some("b".into()))]))).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "token = \"b\"\n");
        assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
        let names: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names.iter().filter(|n| *n != ".config.toml.lock").count(), 1, "no temp file left behind: {names:?}");
        std::fs::remove_dir_all(&dir).ok();
    }

    fn scratch(tag: &str) -> std::path::PathBuf {
        let d = crate::config::test_scratch(&format!("setup-{tag}"));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    /// One step with scripted answers; `inits` counts default initialisation.
    fn step(path: &Path, interactive: bool, force: bool, script: &str, cwd: &Path) -> (Result<FirstRun, String>, usize) {
        let n = std::cell::Cell::new(0);
        let mut out = Vec::new();
        let r = setup_step(path, interactive, force, &mut script.as_bytes(), &mut out, None, cwd.to_path_buf(), Some("/home/u".into()), &|| "fresh".into(), &|| n.set(n.get() + 1));
        (r, n.get())
    }

    #[test]
    fn a_cancel_writes_nothing_and_says_cancelled() {
        let d = scratch("cancel");
        let p = d.join("config.toml");
        assert_eq!(step(&p, true, false, "8080\n", &d).0, Ok(FirstRun::Cancelled), "EOF");
        assert_eq!(step(&p, true, false, "x\nx\nx\n", &d).0, Ok(FirstRun::Cancelled), "three strikes");
        assert!(!p.exists(), "nothing written");
        assert_eq!(step(&p, true, false, "\n\n\n\n", &d).0, Ok(FirstRun::Proceed));
        assert!(p.exists());
        assert_eq!(step(&p, true, false, "", &d).0, Ok(FirstRun::Existing), "an existing file is not asked again");
        std::fs::remove_dir_all(&d).ok();
    }

    /// Only NotFound is a first run. Unreadable, non-UTF-8 or invalid →
    /// Err in BOTH modes, bytes unchanged, no defaults initialised.
    #[test]
    fn a_file_that_cannot_be_read_fails_closed_in_both_modes() {
        let d = scratch("closed");
        let p = d.join("config.toml");
        let cases: Vec<(&str, Vec<u8>)> = vec![
            ("invalid toml", b"token = \"DUMMY-SECRET-0123\"x\n".to_vec()),
            ("wrong type", b"token = \"DUMMY-SECRET-0123\"\nport = \"DUMMY-SECRET-0123\"\n".to_vec()),
            ("not utf-8", vec![0x74, 0x6f, 0xff, 0xfe, 0x0a]),
        ];
        for (what, bytes) in &cases {
            std::fs::write(&p, bytes).unwrap();
            for interactive in [true, false] {
                for force in [true, false] {
                    let (r, inits) = step(&p, interactive, force, "\n\n\n\n\n", &d);
                    let e = r.expect_err(what);
                    assert!(!e.contains("DUMMY-SECRET"), "{what}: the error quotes the file: {e}");
                    assert_eq!(inits, 0, "{what}: no token/machine id created");
                    assert_eq!(&std::fs::read(&p).unwrap(), bytes, "{what}: bytes unchanged");
                }
            }
        }
        // A directory where the file should be: a read error, not "absent".
        std::fs::remove_file(&p).unwrap();
        std::fs::create_dir(&p).unwrap();
        let (r, inits) = step(&p, false, false, "", &d);
        assert!(r.is_err() && inits == 0, "{r:?}");
        std::fs::remove_dir(&p).unwrap();
        // Missing + no terminal: the defaults a first start makes.
        assert_eq!(step(&p, false, false, "", &d), (Ok(FirstRun::NonInteractiveDefaults), 1));
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_parse_error_names_kind_and_place_never_the_line() {
        let e = crate::config::validate_file("port = 1\ntoken = \"DUMMY-SECRET-0123\"x\n").unwrap_err();
        assert!(!e.contains("DUMMY") && e.contains("not valid TOML") && e.contains("line 2"), "{e}");
        let e = crate::config::validate_file("port = \"DUMMY-SECRET-0123\"\n").unwrap_err();
        assert!(!e.contains("DUMMY") && e.contains("wrong type") && e.contains("line 1"), "{e}");
    }

    /// Paths are saved absolute (the service runs elsewhere): a relative
    /// answer resolves against the caller's cwd, `~` against HOME; a socket
    /// need not exist yet.
    #[test]
    fn paths_are_saved_absolute() {
        let d = scratch("abs");
        std::fs::write(d.join("c.pem"), "x").unwrap();
        std::fs::write(d.join("k.pem"), "x").unwrap();
        let p = d.join("config.toml");
        assert_eq!(step(&p, true, false, "\n\nrun/tmux.sock\nc.pem\nk.pem\n", &d).0, Ok(FirstRun::Proceed));
        let text = std::fs::read_to_string(&p).unwrap();
        let get = |k: &str| text.lines().find_map(|l| l.strip_prefix(&format!("{k} = \""))).map(|v| v.trim_end_matches('"').to_string()).unwrap();
        assert_eq!(get("tls_cert"), d.join("c.pem").to_string_lossy());
        assert_eq!(get("tls_key"), d.join("k.pem").to_string_lossy());
        assert_eq!(get("tmux_socket"), d.join("run/tmux.sock").to_string_lossy(), "a socket not created yet is still absolute");
        // Read from anywhere else, the same files are named.
        for k in ["tls_cert", "tls_key"] { assert!(Path::new(&get(k)).is_absolute() && Path::new(&get(k)).is_file()); }
        assert_eq!(absolute("~/s", Path::new("/x"), Some(Path::new("/home/u"))).unwrap(), "/home/u/s");
        assert!(absolute("~bob/s", Path::new("/x"), Some(Path::new("/home/u"))).is_err());
        std::fs::remove_dir_all(&d).ok();
    }
    /// Board #216 (ruling 216-8): the five cases of `--host`, and the two spellings the guide's shell edit broke.
    #[test]
    fn setting_the_host_creates_sets_keeps_refuses_or_replaces_and_never_touches_the_token() {
        let (o, t) = host_text(None, "127.0.0.1", false, &|| "fresh-token".into()).unwrap();
        assert_eq!(o, HostSet::Created);
        assert_eq!(t.as_deref(), Some("host = \"127.0.0.1\"\ntoken = \"fresh-token\"\n"));
        let file = "# mine\ntoken = \"secret-t\"\n\n[tls]\n";
        // An existing file with no host is an existing install: refused without --replace (ruling 216-16).
        assert_eq!(host_text(Some(file), "127.0.0.1", false, &|| unreachable!()).unwrap(), (HostSet::Unset, None));
        let (o, t) = host_text(Some(file), "127.0.0.1", true, &|| unreachable!()).unwrap();
        assert_eq!(o, HostSet::Set);
        let t = t.unwrap();
        assert!(t.contains("# mine") && t.contains("token = \"secret-t\""), "{t}");
        let parsed: toml::Table = toml::from_str(&t).unwrap();
        assert_eq!(parsed["host"].as_str(), Some("127.0.0.1"), "a top-level key, not under [tls]: {t}");
        assert!(parsed["tls"].as_table().unwrap().get("host").is_none());
        assert_eq!(host_text(Some("host = \"127.0.0.1\"\ntoken = \"x\"\n"), "127.0.0.1", false, &|| unreachable!()).unwrap(), (HostSet::Same, None));
        assert_eq!(host_text(Some("host = \"0.0.0.0\"\ntoken = \"x\"\n"), "127.0.0.1", false, &|| unreachable!()).unwrap(), (HostSet::Different("0.0.0.0".into()), None), "another host: nothing written");
        let (o, t) = host_text(Some("host = \"0.0.0.0\"\ntoken = \"x\"\n"), "127.0.0.1", true, &|| unreachable!()).unwrap();
        assert_eq!((o, t.as_deref()), (HostSet::Replaced("0.0.0.0".into()), Some("host = \"127.0.0.1\"\ntoken = \"x\"\n")));
        // Validator note 31: an indented host line is a host (the guide's grep missed it and prepended a second one).
        assert_eq!(host_text(Some("  host = \"0.0.0.0\"\ntoken = \"x\"\n"), "127.0.0.1", false, &|| unreachable!()).unwrap(), (HostSet::Different("0.0.0.0".into()), None));
        // The same address in another spelling is the same (ruling 216-14): nothing written.
        assert_eq!(host_text(Some("host = \"0:0:0:0:0:0:0:1\"\ntoken = \"x\"\n"), "::1", false, &|| unreachable!()).unwrap(), (HostSet::Same, None));
        assert_eq!(host_text(Some("host = \"::1\"\ntoken = \"x\"\n"), "0000::0001", false, &|| unreachable!()).unwrap(), (HostSet::Same, None));
        assert!(host_text(Some(file), "localhost", false, &|| unreachable!()).unwrap_err().contains("an IP address"));
        assert!(host_text(Some("host = [\n"), "127.0.0.1", false, &|| unreachable!()).unwrap_err().contains("does not parse"));
    }

}
