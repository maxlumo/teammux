//! Backend readiness (board #492): for each backend, is its CLI installed on
//! the managed launch PATH, is what a NEW managed agent of it needs set up,
//! and — only where a free authenticated query exists, and only when a
//! person asks — does it answer. The one RPC is `backends_check`; `tmm agent
//! backends` prints the same rows. Design and rules:
//! docs/design-docs/features/agents-overview.md § Backend readiness.
//!
//! WHAT IS CHECKED is a BASELINE, built in the order spawn builds a pane
//! (`projects::spawn::materialize` + `launch_window`): the tmux server's
//! GLOBAL environment, the tmux `default-shell` run as a login + interactive
//! shell (so the user's rc files run, as in every pane), then the recipe
//! layer on top (PATH = `agent_launch_path(tmm_dir, gateway PATH)`, and each
//! backend's render carry). It names no project, so a session's own
//! environment is not in it, and it says what a new agent on the CLI's
//! DEFAULT provider/model would meet — not what a definition that picks
//! another model, or an existing home, would.
//!
//! WHAT IS RETURNED is facts as words: present / missing / unknown, the
//! evidence (`via`), the names of missing variables, and a reason class.
//! Never a value. The login shell's own stdout and stderr go to /dev/null;
//! the answer comes back on fd 3, written by this binary's hidden
//! `tmm readiness-probe` helper as ONE framed line that the gateway parses
//! against fixed fields and word lists. The frame's nonce is a correlation
//! marker against stray output, not authentication: the rc is the user's own
//! trusted code and can read it (reviewer P2-E). Non-exposure rests on the
//! field and value allow-lists.

use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::Backend;
use crate::probe::{self, Channel, Failure};

/// One state and one next step per backend (board #202).
pub mod next;

/// A Refresh's budget: its REPLY arrives within it, preparation included
/// (`Flight`, orchestrator ruling on #492). The work's own deadline sits
/// inside it (`work_deadline`), so a normal finish near the edge is not a
/// timeout. A file-system call that never returns can keep one worker
/// blocked; until it returns, a Refresh answers `check_timeout` without
/// starting more work.
pub const REFRESH_BUDGET: Duration = Duration::from_secs(15);
/// An explicit Test's whole budget, preparation included: kiro's whoami (at
/// most 10 s) and its model catalogue (the rest, at most 20 s) are two
/// stages inside it.
pub const TEST_BUDGET: Duration = Duration::from_secs(30);
const VERSION_LIMIT: Duration = Duration::from_secs(10);
const TMUX_LIMIT: Duration = Duration::from_secs(2);
const CLAUDE_LIMIT: Duration = Duration::from_secs(5);
const WHOAMI_LIMIT: Duration = Duration::from_secs(10);
const CATALOGUE_LIMIT: Duration = Duration::from_secs(20);
/// What the helper keeps back from the outer deadline, so its own children
/// (each in its own process group) always end before the outer kill comes.
const HELPER_MARGIN: Duration = Duration::from_millis(1500);
/// The most of the helper's frame that is read; a longer one is refused.
/// The worst frame (MAX_NAMES names of 128 bytes, each `"NAME":false,`, and
/// the claude answer) is about 2.4 KB.
const FRAME_CAP: u64 = 4 * 1024;
/// The `kiro-models` frame's cap: the discovery budget's ids
/// (`models::MAX_IDS` × `MAX_ID_CHARS`, each quoted with a comma) and the
/// frame around them. Model ids are what the editor shows, not values.
const MODELS_FRAME_CAP: u64 = 300 * 1024;
/// How long the whole `kiro-models` probe may take: the login shell, then
/// `chat --list-models` (~3 s measured, a network round trip).
pub const MODELS_BUDGET: Duration = Duration::from_secs(25);
/// The most of a user config file that is read; a larger one is unknown.
const CONFIG_CAP: u64 = 1024 * 1024;
/// The shells the baseline runs: one POSIX script. Anything else is unknown.
const SHELLS: &[&str] = &["sh", "bash", "zsh", "dash", "ksh"];
/// The backends with an explicit Test in phase 1 (orchestrator, #492).
pub const TESTABLE: &[Backend] = &[Backend::Kiro];
/// At most this many variable names are asked about in one probe.
const MAX_NAMES: usize = 16;

/// The ONE script the login shell runs after its rc files: no
/// interpolation, no eval. `$1` is the helper; every other value is an
/// argument. stdin, stdout and stderr were /dev/null before the shell
/// started; only the helper's stdout is moved to fd 3.
const SCRIPT: &str = r#"h=$1; shift; exec "$h" readiness-probe "$@" >&3 2>/dev/null </dev/null"#;

/// A presence fact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Present,
    Missing,
    Unknown,
}

impl State {
    pub fn word(self) -> &'static str {
        match self {
            State::Present => "present",
            State::Missing => "missing",
            State::Unknown => "unknown",
        }
    }
}

/// Where a 'set up' fact comes from: an artefact's presence, or the CLI's
/// own answer to "are you signed in" (still not "the credentials work").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Basis {
    Presence,
    Cli,
}

/// What a new managed agent of a backend needs, as found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetUp {
    pub state: State,
    pub basis: Basis,
    /// The evidence, as words and names only (`auth.json`, `env DEEPSEEK_API_KEY`).
    pub via: Option<String>,
    /// Variable names whose absence makes it missing.
    pub missing: Vec<String>,
    /// A reason class (`docs § Backend readiness` lists them).
    pub reason: Option<&'static str>,
}

impl SetUp {
    pub fn present(via: impl Into<String>) -> SetUp {
        SetUp { state: State::Present, basis: Basis::Presence, via: Some(via.into()), missing: Vec::new(), reason: None }
    }
    pub fn missing(names: Vec<String>, reason: &'static str) -> SetUp {
        SetUp { state: State::Missing, basis: Basis::Presence, via: None, missing: names, reason: Some(reason) }
    }
    pub fn unknown(reason: &'static str) -> SetUp {
        SetUp { state: State::Unknown, basis: Basis::Presence, via: None, missing: Vec::new(), reason: Some(reason) }
    }
    pub(crate) fn with_via(mut self, via: impl Into<String>) -> SetUp {
        self.via = Some(via.into());
        self
    }
    fn by_cli(mut self) -> SetUp {
        self.basis = Basis::Cli;
        self
    }
    fn to_json(&self) -> Value {
        json!({
            "state": self.state.word(),
            "basis": match self.basis { Basis::Presence => "presence", Basis::Cli => "cli" },
            "via": self.via,
            "missing": self.missing,
            "reason": self.reason,
        })
    }
}

/// What deciding a backend's 'set up' needs, declared in the backend's own
/// file (`Backend::set_up_need`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Need {
    /// Decided from the user's files alone.
    Found(SetUp),
    /// Present when ANY of these variables is set in the baseline, else
    /// missing. Build with `Need::env`, which validates the names.
    Env { any_of: Vec<String> },
    /// Claude Code's own `auth status`, asked in the baseline with the
    /// carried settings (claude).
    ClaudeAuth,
    /// Unknown until a person runs the Test (kiro, ruled (c) on #492).
    TestOnly,
}

impl Need {
    /// `Env`, or unknown when a name is not a variable name: names come from
    /// the user's config files, so they are untrusted (reviewer P1-B).
    pub fn env(any_of: Vec<String>) -> Need {
        if any_of.is_empty() || !any_of.iter().all(|n| env_name_ok(n)) {
            return Need::Found(SetUp::unknown("invalid_env_name"));
        }
        Need::Env { any_of }
    }
}

/// A variable name: a letter or `_`, then letters, digits or `_`, at most 128.
pub fn env_name_ok(name: &str) -> bool {
    let mut chars = name.chars();
    name.len() <= 128
        && chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// A user config file, read so it cannot hold the check (reviewer P1-B):
/// opened non-blocking (a FIFO cannot stall the open), checked on the OPEN
/// descriptor to be a regular file, read to at most `CONFIG_CAP`.
/// `Ok(None)` when it is absent; otherwise a reason class.
pub(crate) fn read_small(path: &Path) -> Result<Option<String>, &'static str> {
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    let file = match std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("config_unreadable"),
    };
    let meta = file.metadata().map_err(|_| "config_unreadable")?;
    if !meta.is_file() {
        return Err("config_not_regular");
    }
    // The read itself is the cap: one byte past it is refused.
    let mut text = String::new();
    match file.take(CONFIG_CAP + 1).read_to_string(&mut text) {
        Ok(n) if n as u64 > CONFIG_CAP => Err("config_too_large"),
        Ok(_) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::InvalidData => Err("config_invalid"),
        Err(_) => Err("config_unreadable"),
    }
}

/// A TOML file of the user's (`read_small`): `Ok(None)` when it is absent,
/// a reason class when it cannot be read or parsed.
pub(crate) fn read_toml(path: &Path) -> Result<Option<toml::Table>, &'static str> {
    match read_small(path)? {
        Some(text) => text.parse::<toml::Table>().map(Some).map_err(|_| "config_invalid"),
        None => Ok(None),
    }
}

/// What Claude's render carries (`shared::claude_carry_of`: the env block and
/// the credential commands), read with `read_small` so an unreadable or
/// invalid settings file is a reason, never the empty carry an absent one is.
pub(crate) fn claude_carry(path: &Path) -> Result<Value, &'static str> {
    match read_small(path)? {
        None => Ok(super::shared::claude_carry_of(&json!({}))),
        Some(text) => serde_json::from_str::<Value>(&text).map(|v| super::shared::claude_carry_of(&v)).map_err(|_| "config_invalid"),
    }
}

/// The variable NAMES a dotenv file sets (`NAME=…`, `export NAME=…`).
/// Values are never kept. Absent file = none.
pub(crate) fn dotenv_names(path: &Path) -> Result<Vec<String>, &'static str> {
    let Some(text) = read_small(path)? else { return Ok(Vec::new()) };
    Ok(text
        .lines()
        .filter_map(|l| {
            let l = l.trim();
            let l = l.strip_prefix("export ").map(str::trim_start).unwrap_or(l);
            let (name, _) = l.split_once('=')?;
            let name = name.trim();
            env_name_ok(name).then(|| name.to_string())
        })
        .collect())
}

/// INSTALLED: the launch program on the managed PATH, and its version.
/// `state` is missing only when no PATH directory has it; a directory that
/// could not be looked at, or a probe that was lost, is unknown (P1-D).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub state: State,
    pub path: Option<PathBuf>,
    pub version: Option<String>,
    pub reason: Option<String>,
}

impl Installed {
    fn to_json(&self) -> Value {
        json!({
            "state": self.state.word(),
            "path": self.path.as_ref().map(|p| p.to_string_lossy().into_owned()),
            "version": self.version,
            "reason": self.reason,
        })
    }
}

/// The PATH walk (`tmux::find_on_path`, no subprocess) + `--version`
/// through the one runner. Missing ONLY when no PATH directory has the
/// program; a directory that could not be looked at is unknown; a version
/// that times out or fails is installed with its version unknown (P2-D).
pub fn installed(program: &str, path: &str, deadline: Instant) -> Installed {
    #[cfg(test)]
    test_seam::walking();
    let abs = match crate::tmux::find_on_path(program, path.as_ref()) {
        Ok(Some(abs)) => abs,
        Ok(None) => return Installed { state: State::Missing, path: None, version: None, reason: Some("not_found".into()) },
        Err(_) => return Installed { state: State::Unknown, path: None, version: None, reason: Some("path_unreadable".into()) },
    };
    // The walk above came out of the same deadline (reviewer P1-B residual);
    // nothing starts once it has passed.
    let limit = VERSION_LIMIT.min(deadline.saturating_duration_since(Instant::now()));
    if limit.is_zero() {
        return Installed { state: State::Present, path: Some(abs), version: None, reason: Some("version_timeout".into()) };
    }
    let mut cmd = std::process::Command::new(&abs);
    cmd.arg("--version").env("PATH", path);
    match probe::run(cmd, limit, Channel::Stdout, probe::READ_CAP) {
        Ok(out) => match version_word(&out) {
            Some(v) => Installed { state: State::Present, path: Some(abs), version: Some(v), reason: None },
            None => Installed { state: State::Present, path: Some(abs), version: None, reason: Some("version_unreadable".into()) },
        },
        Err(f) => Installed { state: State::Present, path: Some(abs), version: None, reason: Some(format!("version_{}", f.word())) },
    }
}

/// A backend whose managed pane runs ANOTHER program it cannot start without
/// (board #511): dsh's whole CLI is a zsh rc (`dsh::LAUNCH` is `exec zsh -i`),
/// so a host with dsh but no zsh got a pane that died at start while this
/// check said "installed". The CLI being present is not enough there.
pub fn needs_programs(b: Backend, found: Installed, path: &str) -> Installed {
    if found.state != State::Present || b != Backend::Dsh {
        return found;
    }
    match crate::tmux::find_on_path("zsh", path.as_ref()) {
        Ok(Some(_)) => found,
        Ok(None) => Installed { state: State::Missing, reason: Some("needs_zsh".into()), ..found },
        Err(_) => Installed { state: State::Unknown, reason: Some("path_unreadable".into()), ..found },
    }
}

/// The version in a `--version` answer: the first word of its first line
/// (split at spaces and `/`) that starts with a digit and has a dot, of
/// version characters only, at most 32. Measured shapes (2026-11-01):
/// `kiro-cli 2.34.0`, `2.1.304 (Claude Code)`, `codex-cli 0.162.1`,
/// `grok 1.0.52 (0920c8169e27) [alpha]`, `omp/18.2.10`, `2.1.1`,
/// `0.2.0-rc.2`. Anything else is no version, never the raw line.
pub fn version_word(out: &str) -> Option<String> {
    out.lines().next()?.split(|c: char| c.is_whitespace() || c == '/').find_map(|w| {
        let ok = w.len() <= 32
            && w.starts_with(|c: char| c.is_ascii_digit())
            && w.contains('.')
            && w.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'));
        ok.then(|| w.to_string())
    })
}

/// The baseline a pane would start from (see the module doc).
#[derive(Debug, Clone)]
pub struct Baseline {
    pub shell: PathBuf,
    pub env: Vec<(OsString, OsString)>,
    pub home: PathBuf,
}

/// Is `shell` one the baseline runs?
pub fn shell_ok(shell: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    shell.is_absolute()
        && shell.file_name().and_then(|n| n.to_str()).is_some_and(|n| SHELLS.contains(&n))
        && std::fs::metadata(shell).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// The baseline from the RUNNING tmux server: its global environment and
/// default-shell. Never starts tmux, never falls back to the gateway's own
/// environment.
fn baseline(deadline: Instant) -> Result<Baseline, &'static str> {
    let tmux = |args: &[&str]| {
        let mut cmd = std::process::Command::new(crate::tmux::find_tmux());
        if let Some(socket) = crate::tmux::get_socket() {
            cmd.args(["-S", &socket]);
        }
        cmd.args(args);
        let limit = TMUX_LIMIT.min(deadline.saturating_duration_since(Instant::now()));
        probe::run(cmd, limit, Channel::Stdout, probe::READ_CAP)
    };
    let env_text = tmux(&["show-environment", "-g"]).map_err(|f| match f {
        Failure::Exit | Failure::NotFound => "no_tmux",
        Failure::Timeout => "probe_timeout",
        _ => "probe_failed",
    })?;
    let shell = tmux(&["show", "-gv", "default-shell"]).map_err(|_| "no_tmux")?;
    let env = parse_tmux_env(&env_text);
    let home = env.iter().find(|(k, _)| k == "HOME").map(|(_, v)| PathBuf::from(v)).ok_or("baseline_incomplete")?;
    let shell = PathBuf::from(shell.trim());
    if !shell_ok(&shell) {
        return Err("shell_unsupported");
    }
    Ok(Baseline { shell, env, home })
}

/// `tmux show-environment -g` as pairs: `NAME=value` rows, `-NAME` (removed
/// from the environment) dropped.
pub fn parse_tmux_env(text: &str) -> Vec<(OsString, OsString)> {
    text.lines()
        .filter(|l| !l.starts_with('-'))
        .filter_map(|l| l.split_once('='))
        .filter(|(k, _)| env_name_ok(k))
        .map(|(k, v)| (OsString::from(k), OsString::from(v)))
        .collect()
}

/// A private scratch directory (0700), removed with everything in it when
/// dropped, on every exit path.
pub struct Scratch(PathBuf);

impl Scratch {
    pub fn new() -> std::io::Result<Scratch> {
        use std::os::unix::fs::DirBuilderExt;
        // temp-dir: allow (production: the readiness probe's private 0700 directory, removed on drop)
        let dir = std::env::temp_dir().join(format!("tmm-readiness-{}", uuid::Uuid::new_v4().simple()));
        std::fs::DirBuilder::new().mode(0o700).create(&dir)?;
        Ok(Scratch(dir))
    }
    pub fn path(&self) -> &Path {
        &self.0
    }
    /// A 0600 file in it, through the one private writer (`safe_fs::publish`
    /// into the held directory: `write_private` only writes under a `.tmm`
    /// directory, and the scratch is not one).
    pub fn write(&self, name: &str, body: &str) -> std::io::Result<PathBuf> {
        let dir = crate::safe_fs::private_dir(&self.0)?;
        crate::safe_fs::publish(&dir, name, body.as_bytes())?;
        Ok(self.0.join(name))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What the probe asks the helper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    /// Which of `names` are set; and, with a config dir, Claude's sign-in.
    Refresh { names: Vec<String>, claude_dir: Option<PathBuf> },
    /// kiro's whoami, then its model catalogue, run as the ABSOLUTE `program` the Test's own PATH walk
    /// identified (ruling 202-10): never looked up by name again, so a program placed earlier on the PATH while
    /// the Test runs is not the one that answers.
    KiroTest { program: PathBuf },
    /// kiro's model ids, in the environment a pane gets (2026-11-04: the
    /// gateway's own environment has no `KIRO_API_KEY`, which the user's zsh
    /// rc exports, so `--list-models` there opened a browser login and failed).
    KiroModels,
    /// codex's effective catalogue (`codex debug models`, board #70), with
    /// `CODEX_HOME` = this private scratch dir holding a copy of the user's
    /// config: codex writes into its home, and the user's is only read.
    CodexModels { home: PathBuf },
}

/// Claude Code's answer to `auth status`, as words.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClaudeAnswer {
    pub signed_in: Option<bool>,
    pub method: Option<String>,
    pub provider: Option<String>,
    pub fail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WhoamiAnswer {
    pub signed_in: Option<bool>,
    pub method: Option<String>,
    pub fail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogueAnswer {
    pub answers: Option<bool>,
    pub count: Option<u32>,
    pub fail: Option<String>,
}

/// The helper's one frame, after the nonce.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields, tag = "mode", rename_all = "kebab-case")]
pub enum Frame {
    Refresh { env: BTreeMap<String, bool>, claude: Option<ClaudeAnswer> },
    KiroTest { whoami: WhoamiAnswer, models: CatalogueAnswer },
    KiroModels { ids: Option<Vec<String>>, fail: Option<String> },
    CodexModels { ids: Option<Vec<String>>, fail: Option<String> },
}

const CLAUDE_METHODS: &[&str] = &["oauth", "api_key", "third_party", "other"];
const CLAUDE_PROVIDERS: &[&str] = &["first_party", "bedrock", "vertex", "foundry", "other"];
const KIRO_METHODS: &[&str] = &["iam_identity_center", "builder_id", "other"];
const FAIL_WORDS: &[&str] = &["not_found", "spawn_failed", "timeout", "exit", "unreadable", "lost", "overflow", "bad_answer"];

fn word_in(w: &Option<String>, set: &[&str]) -> bool {
    w.as_deref().is_none_or(|w| set.contains(&w))
}

/// Read the helper's fd-3 text as exactly one frame for `ask`, or the
/// reason class `probe_protocol`: one line, `<nonce> <json>`, the fields of
/// the asked mode only, the asked names only, words from the lists only.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn parse_frame(text: &str, nonce: &str, ask: &Ask) -> Result<Frame, &'static str> {
    const BAD: &str = "probe_protocol";
    let line = text.strip_suffix('\n').ok_or(BAD)?;
    if line.contains('\n') {
        return Err(BAD);
    }
    let body = line.strip_prefix(nonce).and_then(|r| r.strip_prefix(' ')).ok_or(BAD)?;
    let frame: Frame = serde_json::from_str(body).map_err(|_| BAD)?;
    match (&frame, ask) {
        (Frame::Refresh { env, claude }, Ask::Refresh { names, claude_dir }) => {
            let asked: std::collections::BTreeSet<&String> = names.iter().collect();
            let got: std::collections::BTreeSet<&String> = env.keys().collect();
            if asked != got || claude.is_some() != claude_dir.is_some() {
                return Err(BAD);
            }
            if let Some(c) = claude {
                if !word_in(&c.method, CLAUDE_METHODS) || !word_in(&c.provider, CLAUDE_PROVIDERS) || !word_in(&c.fail, FAIL_WORDS) {
                    return Err(BAD);
                }
            }
        }
        (Frame::KiroTest { whoami, models }, Ask::KiroTest { .. }) => {
            if !word_in(&whoami.method, KIRO_METHODS) || !word_in(&whoami.fail, FAIL_WORDS) || !word_in(&models.fail, FAIL_WORDS) {
                return Err(BAD);
            }
        }
        // Ids XOR a failure word; the ids within the discovery budget.
        (Frame::KiroModels { ids, fail }, Ask::KiroModels) => {
            let ids_ok = ids.as_ref().is_none_or(|ids| {
                !ids.is_empty() && crate::projects::models::bounded(ids.clone(), crate::backends::ModelKind::Authoritative).is_ok()
            });
            if ids.is_some() == fail.is_some() || !ids_ok || !word_in(fail, FAIL_WORDS) {
                return Err(BAD);
            }
        }
        // codex's ids are SUGGESTIONS: they cross untrimmed (review R2), and
        // the gateway's `bounded` keeps what fits and says the list was cut.
        // The frame cap bounds the bytes.
        (Frame::CodexModels { ids, fail }, Ask::CodexModels { .. }) => {
            let ids_ok = ids.as_ref().is_none_or(|ids| !ids.is_empty());
            if ids.is_some() == fail.is_some() || !ids_ok || !word_in(fail, FAIL_WORDS) {
                return Err(BAD);
            }
        }
        _ => return Err(BAD),
    }
    Ok(frame)
}

/// Run the baseline's login shell with the fixed script and read the
/// helper's frame from fd 3. The environment is the baseline's ONLY (the
/// gateway's own is cleared); control values travel as arguments.
pub fn shell_probe(base: &Baseline, helper: &Path, overlay_path: &str, ask: &Ask, deadline: Instant) -> Result<Frame, &'static str> {
    let nonce = uuid::Uuid::new_v4().simple().to_string();
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining < HELPER_MARGIN * 2 {
        return Err("probe_timeout");
    }
    let helper_deadline = std::time::SystemTime::now() + remaining - HELPER_MARGIN;
    let helper_deadline_ms = helper_deadline.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let mut cmd = crate::login_env::login_shell(&base.shell, &base.env, &base.home, SCRIPT);
    cmd.arg("tmm-readiness").arg(helper).arg(&nonce).arg(helper_deadline_ms.to_string()).arg(overlay_path);
    match ask {
        Ask::Refresh { names, claude_dir } => {
            cmd.arg("refresh").arg(claude_dir.as_deref().map(Path::as_os_str).unwrap_or("-".as_ref()));
            cmd.args(names);
        }
        Ask::KiroTest { program } => {
            cmd.arg("kiro-test").arg(program);
        }
        Ask::KiroModels => {
            cmd.args(["kiro-models", "-"]);
        }
        Ask::CodexModels { home } => {
            cmd.arg("codex-models").arg(home);
        }
    }
    let cap = if matches!(ask, Ask::KiroModels | Ask::CodexModels { .. }) { MODELS_FRAME_CAP } else { FRAME_CAP };
    let text = probe::run(cmd, remaining, Channel::Fd3, cap).map_err(|f| match f {
        Failure::Timeout => "probe_timeout",
        Failure::Overflow => "probe_protocol",
        _ => "probe_failed",
    })?;
    parse_frame(&text, nonce.as_str(), ask)
}

/// The helper (`tmm readiness-probe`), run by the fixed script inside the
/// baseline shell. Local only: it never calls the gateway and never starts
/// an agent. Arguments: nonce, deadline (unix ms), overlay PATH, mode,
/// claude config dir or `-`, then the variable names. Prints its one frame
/// on stdout (the script made that fd 3); exit 2 with nothing printed when
/// an argument is not what the gateway sends.
pub fn helper_main(args: &[String]) -> i32 {
    // The fixed script gave this process fd 3 as well as stdout; a CLI it
    // runs must not inherit it, or a CLI's lingering child would hold the
    // gateway's read open until the deadline.
    // SAFETY: a plain fcntl on a descriptor number; a closed fd 3 only
    // makes it fail, which is fine.
    unsafe {
        libc::fcntl(3, libc::F_SETFD, libc::FD_CLOEXEC);
    }
    match helper_frame(args, &|n| std::env::var_os(n).is_some_and(|v| !v.is_empty())) {
        Some(line) => {
            print!("{line}");
            0
        }
        None => 2,
    }
}

/// `helper_main`'s frame, with the environment lookup injected. Pure but
/// for the CLIs it runs.
pub fn helper_frame(args: &[String], is_set: &dyn Fn(&str) -> bool) -> Option<String> {
    let [nonce, deadline, overlay, mode, claude_dir, names @ ..] = args else { return None };
    if nonce.len() != 32 || !nonce.chars().all(|c| c.is_ascii_hexdigit()) || overlay.is_empty() {
        return None;
    }
    let deadline_ms: u64 = deadline.parse().ok()?;
    let deadline = std::time::UNIX_EPOCH + Duration::from_millis(deadline_ms);
    let left = |cap: Duration| cap.min(deadline.duration_since(std::time::SystemTime::now()).unwrap_or_default());
    let frame = match mode.as_str() {
        "refresh" => {
            if names.len() > MAX_NAMES || !names.iter().all(|n| env_name_ok(n)) {
                return None;
            }
            let env = names.iter().map(|n| (n.clone(), is_set(n))).collect();
            let claude = match claude_dir.as_str() {
                "-" => None,
                dir if Path::new(dir).is_absolute() => Some(claude_status(overlay, Path::new(dir), left(CLAUDE_LIMIT))),
                _ => return None,
            };
            Frame::Refresh { env, claude }
        }
        // The program is the absolute path the Test identified (ruling 202-10); a bare name is refused.
        "kiro-test" if names.is_empty() && Path::new(claude_dir).is_absolute() => {
            let program = Path::new(claude_dir);
            let whoami = kiro_whoami(overlay, program, left(WHOAMI_LIMIT));
            // The catalogue takes what the whoami left, at most 20 s.
            let models = kiro_catalogue(overlay, program, left(CATALOGUE_LIMIT));
            Frame::KiroTest { whoami, models }
        }
        "kiro-models" if names.is_empty() && claude_dir == "-" => kiro_model_ids(overlay, left(CATALOGUE_LIMIT)),
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        "codex-models" if names.is_empty() && Path::new(claude_dir).is_absolute() => codex_model_ids(overlay, Path::new(claude_dir), left(CATALOGUE_LIMIT)),
        _ => return None,
    };
    Some(format!("{nonce} {}\n", serde_json::to_string(&frame).ok()?))
}

/// `claude auth status` with the carried settings: its JSON read for the
/// three fields, each mapped onto a word list. Nothing else of it is kept.
fn claude_status(overlay: &str, config_dir: &Path, limit: Duration) -> ClaudeAnswer {
    let mut cmd = std::process::Command::new("claude");
    cmd.args(["auth", "status"]).env("PATH", overlay).env("CLAUDE_CONFIG_DIR", config_dir);
    let fail = |w: &str| ClaudeAnswer { signed_in: None, method: None, provider: None, fail: Some(w.into()) };
    let (out, code) = match probe::run_status_as(cmd, limit, Channel::Stdout, probe::READ_CAP, probe::Group::Caller) {
        Ok(r) => r,
        Err(f) => return fail(f.word()),
    };
    let logged_in = serde_json::from_str::<Value>(&out).ok().and_then(|v| v.get("loggedIn").and_then(Value::as_bool));
    // Only the measured pairs (2.1.304, board #492): signed in is exit 0 with
    // `loggedIn: true`; signed out is exit 1 with `loggedIn: false`. Any
    // other exit, or a pair that disagrees, is no answer.
    let signed_in = match (logged_in, code) {
        (Some(true), Some(0)) => true,
        (Some(false), Some(1)) => false,
        (_, Some(0)) => return fail("bad_answer"),
        _ => return fail("exit"),
    };
    let Ok(v) = serde_json::from_str::<Value>(&out) else { return fail("bad_answer") };
    let method = v.get("authMethod").and_then(Value::as_str).map(|m| match m {
        "oauth_token" | "oauth" | "claude.ai" => "oauth",
        "api_key" | "apiKey" => "api_key",
        "third_party" => "third_party",
        _ => "other",
    });
    let provider = v.get("apiProvider").and_then(Value::as_str).map(|p| match p {
        "firstParty" => "first_party",
        "bedrock" => "bedrock",
        "vertex" => "vertex",
        "foundry" => "foundry",
        _ => "other",
    });
    ClaudeAnswer { signed_in: Some(signed_in), method: method.map(String::from), provider: provider.map(String::from), fail: None }
}

/// `kiro-cli whoami`: exit 0 is signed in (the method from its first line,
/// as a word; the start URL and account never kept). Signed out is the ONE
/// measured shape (#202, kiro-cli 3.8.2, 2026-12-07, a fresh non-root
/// container): exit 1 with stdout exactly `Not logged in`. 2.x was not
/// measured. Any other failing exit is no answer (`exit`), never "signed out".
fn kiro_whoami(overlay: &str, program: &Path, limit: Duration) -> WhoamiAnswer {
    let mut cmd = std::process::Command::new(program);
    cmd.arg("whoami").env("PATH", overlay);
    match probe::run_status_as(cmd, limit, Channel::Stdout, probe::READ_CAP, probe::Group::Caller) {
        Ok((out, Some(0))) => {
            let first = out.lines().next().unwrap_or("");
            let method = if first.contains("IAM Identity Center") {
                "iam_identity_center"
            } else if first.contains("Builder ID") {
                "builder_id"
            } else {
                "other"
            };
            WhoamiAnswer { signed_in: Some(true), method: Some(method.into()), fail: None }
        }
        Ok((out, Some(1))) if out.trim() == "Not logged in" => WhoamiAnswer { signed_in: Some(false), method: None, fail: None },
        Ok(_) => WhoamiAnswer { signed_in: None, method: None, fail: Some("exit".into()) },
        Err(f) => WhoamiAnswer { signed_in: None, method: None, fail: Some(f.word().into()) },
    }
}

/// kiro's model catalogue (`chat --list-models`, the free authenticated
/// query `kiro::model_list` already uses): answers when it lists a model.
fn kiro_catalogue(overlay: &str, program: &Path, limit: Duration) -> CatalogueAnswer {
    let mut cmd = std::process::Command::new(program);
    cmd.args(["chat", "--list-models", "-f", "json"]).env("PATH", overlay);
    match probe::run_status_as(cmd, limit, Channel::Stdout, probe::READ_CAP, probe::Group::Caller) {
        Ok((_, code)) if code != Some(0) => CatalogueAnswer { answers: None, count: None, fail: Some("exit".into()) },
        Ok((out, _)) => match serde_json::from_str::<Value>(&out).ok().and_then(|v| v.get("models")?.as_array().map(Vec::len)) {
            Some(0) => CatalogueAnswer { answers: Some(false), count: Some(0), fail: None },
            Some(n) => CatalogueAnswer { answers: Some(true), count: Some(n.min(u32::MAX as usize) as u32), fail: None },
            None => CatalogueAnswer { answers: None, count: None, fail: Some("bad_answer".into()) },
        },
        Err(f) => CatalogueAnswer { answers: None, count: None, fail: Some(f.word().into()) },
    }
}

/// kiro's model ids (`chat --list-models -f json`, read whole by the parser
/// `kiro::model_list` has always used), or the failure class.
fn kiro_model_ids(overlay: &str, limit: Duration) -> Frame {
    let mut cmd = std::process::Command::new("kiro-cli");
    cmd.args(["chat", "--list-models", "-f", "json"]).env("PATH", overlay);
    let fail = |w: &str| Frame::KiroModels { ids: None, fail: Some(w.into()) };
    match probe::run_status_as(cmd, limit, Channel::Stdout, MODELS_FRAME_CAP, probe::Group::Caller) {
        Ok((_, code)) if code != Some(0) => fail("exit"),
        Ok((out, _)) => match crate::backends::kiro::model_list_from(out.as_bytes()) {
            Ok((ids, _)) => Frame::KiroModels { ids: Some(ids), fail: None },
            Err(_) => fail("bad_answer"),
        },
        Err(f) => fail(f.word()),
    }
}

/// The most of `codex debug models`' stdout that is read: it carries every
/// model's base instructions (745 260 bytes measured on codex-cli 0.166.0);
/// only the ids go into the frame.
const CODEX_DEBUG_CAP: u64 = 8 * 1024 * 1024;

/// codex's offered model ids (`codex debug models`, read by
/// `codex::debug_model_ids`) with `CODEX_HOME` = `home`. NOT trimmed here
/// (review R2): a cut made on this side of the probe would reach the
/// gateway as a complete list; `models::bounded` there trims and says so.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn codex_model_ids(overlay: &str, home: &Path, limit: Duration) -> Frame {
    let mut cmd = std::process::Command::new("codex");
    cmd.args(["debug", "models"]).env("PATH", overlay).env("CODEX_HOME", home);
    let fail = |w: &str| Frame::CodexModels { ids: None, fail: Some(w.into()) };
    match probe::run_status_as(cmd, limit, Channel::Stdout, CODEX_DEBUG_CAP, probe::Group::Caller) {
        Ok((_, code)) if code != Some(0) => fail("exit"),
        Ok((out, _)) => match crate::backends::codex::debug_model_ids(out.as_bytes()) {
            Some(ids) => Frame::CodexModels { ids: Some(ids), fail: None },
            None => fail("bad_answer"),
        },
        Err(f) => fail(f.word()),
    }
}

/// codex's offered model ids for `config` (the user's config.toml text), in
/// the environment a pane gets (board #70). The copy lives in a private
/// scratch dir (0700, the file 0600) that is removed on every exit path; the
/// user's codex home is never written.
pub fn codex_models(config: &str, deadline: Instant) -> Result<Vec<String>, &'static str> {
    let base = baseline(deadline)?;
    let helper = helper().ok_or("helper_missing")?;
    let scratch = Scratch::new().map_err(|_| "scratch_failed")?;
    scratch.write("config.toml", config).map_err(|_| "scratch_failed")?;
    let ask = Ask::CodexModels { home: scratch.path().to_path_buf() };
    let got = shell_probe(&base, &helper, &overlay_path(), &ask, deadline);
    drop(scratch);
    match got? {
        Frame::CodexModels { ids: Some(ids), .. } => Ok(ids),
        _ => Err("cli_failed"),
    }
}

/// kiro's model ids in the environment a pane gets: the baseline login shell
/// (the same one readiness uses), the helper's `kiro-models` mode. Like
/// Test, `--list-models` writes kiro's own `data.sqlite3`; it runs on a
/// catalogue request, at most once per `models` cache period.
pub fn kiro_models(deadline: Instant) -> Result<Vec<String>, &'static str> {
    let base = baseline(deadline)?;
    let helper = helper().ok_or("helper_missing")?;
    match shell_probe(&base, &helper, &overlay_path(), &Ask::KiroModels, deadline)? {
        Frame::KiroModels { ids: Some(ids), .. } => Ok(ids),
        _ => Err("cli_failed"),
    }
}

/// A reason class in words, for `tmm agent backends` (the app's own text is
/// its i18n table, keyed by the same class).
pub fn reason_text(code: &str) -> &'static str {
    match code {
        "not_found" => "not on the managed PATH",
        "version_timeout" => "its --version timed out",
        "version_exit" => "its --version failed",
        "version_unreadable" => "its --version answer was not a version",
        "version_not_found" | "version_spawn_failed" | "version_lost" => "its --version could not run",
        "no_tmux" => "no tmux server is running to read the pane environment from",
        "baseline_incomplete" => "the tmux environment has no HOME",
        "shell_unsupported" => "the tmux default-shell is not sh, bash, zsh, dash or ksh",
        "helper_missing" => "tmm is not next to the server binary",
        "scratch_failed" => "a private scratch directory could not be made",
        "probe_timeout" => "the login-shell check timed out",
        "probe_failed" => "the login-shell check failed",
        "probe_lost" => "the check stopped without an answer",
        "probe_protocol" => "the login-shell check gave no well-formed answer",
        "config_unreadable" => "its config could not be read",
        "config_invalid" => "its config is invalid",
        "config_absent" => "it has no config file",
        "invalid_env_name" => "its config names an invalid variable",
        "aws_chain" => "an AWS credential chain, known at its first run",
        "unrecognised_provider" => "its provider is not one this check knows",
        "credential_store_unverified" => "its credential store is not checked",
        "test_only" => "only a Test can tell: tmm agent backends --test kiro",
        "check_timeout" => "the check did not answer in time (a hung file system can hold it; it answers this until that call returns)",
        "not_signed_in" => "the CLI says it is not signed in",
        "cli_not_found" => "the CLI was not found by the check",
        "cli_spawn_failed" => "the CLI would not start",
        "cli_timeout" => "the CLI's own check timed out",
        "cli_exit" => "the CLI's own check exited with a failure it does not explain",
        "cli_unreadable" | "cli_bad_answer" | "cli_overflow" => "the CLI's own check gave no answer this check reads",
        "cli_lost" => "the CLI's own check stopped without an answer",
        "path_unreadable" => "a directory on the managed PATH could not be looked at",
        "config_not_regular" => "its config is not a regular file",
        "config_too_large" => "its config is larger than 1 MiB",
        "env_unset" => "not set in the login shell's environment",
        "app_beside_own" => "a key is set in the app, and the CLI's own sign-in beside it may be used first; which one it uses was not measured",
        "no_auth" => "no auth.json and no config: run grok's login or add a [model.*] with env_key",
        "no_auth_json" => "no auth.json: codex is not signed in on this server",
        "auth_unreadable" => "its auth.json could not be looked at",
        "first_run" => "known at its first run",
        "empty_catalogue" => "it listed no models",
        "needs_zsh" => "its managed shell is zsh, which is not on the managed PATH",
        _ => "unknown reason",
    }
}

/// One backend's row.
fn row(b: Backend, installed: &Installed, set_up: &SetUp, answers: Value) -> Value {
    json!({
        "name": b.name(),
        "program": b.launch_program(),
        "installed": installed.to_json(),
        "set_up": set_up.to_json(),
        "answers": answers,
    })
}

/// Fold a backend's need with the baseline probe's answer.
pub fn decide(need: &Need, probe: &Result<Frame, &'static str>) -> SetUp {
    match need {
        Need::Found(s) => s.clone(),
        Need::TestOnly => SetUp::unknown("test_only"),
        Need::Env { any_of } => match probe {
            Err(reason) => SetUp::unknown(reason),
            Ok(Frame::Refresh { env, .. }) => match any_of.iter().find(|n| env.get(*n) == Some(&true)) {
                Some(n) => SetUp::present(format!("env {n}")),
                None if any_of.iter().all(|n| env.get(n) == Some(&false)) => SetUp::missing(any_of.clone(), "env_unset"),
                None => SetUp::unknown("probe_protocol"),
            },
            Ok(_) => SetUp::unknown("probe_protocol"),
        },
        Need::ClaudeAuth => match probe {
            Err(reason) => SetUp::unknown(reason),
            Ok(Frame::Refresh { claude: Some(c), .. }) => match (c.signed_in, &c.fail) {
                (Some(true), _) => SetUp::present(format!(
                    "{}/{}",
                    c.method.as_deref().unwrap_or("other"),
                    c.provider.as_deref().unwrap_or("other")
                ))
                .by_cli(),
                (Some(false), _) => SetUp::missing(Vec::new(), "not_signed_in").by_cli(),
                (None, fail) => SetUp::unknown(cli_reason(fail.as_deref())).by_cli(),
            },
            Ok(_) => SetUp::unknown("probe_protocol"),
        },
    }
}

/// A CLI's failure class as the reason a row carries (P1-D: the class is
/// kept to the RPC and the CLI text, never folded into one word).
fn cli_reason(fail: Option<&str>) -> &'static str {
    match fail {
        Some("not_found") => "cli_not_found",
        Some("spawn_failed") => "cli_spawn_failed",
        Some("timeout") => "cli_timeout",
        Some("exit") => "cli_exit",
        Some("unreadable") => "cli_unreadable",
        Some("lost") => "cli_lost",
        Some("overflow") => "cli_overflow",
        _ => "cli_bad_answer",
    }
}

/// The Test's facts: whoami as 'set up (per the CLI)', the catalogue as
/// 'answers'.
pub fn decide_test(probe: &Result<Frame, &'static str>) -> (SetUp, Value) {
    let unknown_answers = |reason: &str| json!({ "state": "unknown", "count": null, "reason": reason });
    match probe {
        Err(reason) => (SetUp::unknown(reason), unknown_answers(reason)),
        Ok(Frame::KiroTest { whoami, models }) => {
            let set_up = match whoami.signed_in {
                Some(true) => SetUp::present(whoami.method.clone().unwrap_or_else(|| "other".into())).by_cli(),
                Some(false) => SetUp::missing(Vec::new(), "not_signed_in").by_cli(),
                None => SetUp::unknown(cli_reason(whoami.fail.as_deref())).by_cli(),
            };
            let answers = match models.answers {
                Some(true) => json!({ "state": "yes", "count": models.count, "reason": null }),
                Some(false) => json!({ "state": "no", "count": 0, "reason": "empty_catalogue" }),
                None => unknown_answers(cli_reason(models.fail.as_deref())),
            };
            (set_up, answers)
        }
        Ok(_) => (SetUp::unknown("probe_protocol"), unknown_answers("probe_protocol")),
    }
}

/// The helper binary: `tmm` next to the server.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn helper() -> Option<PathBuf> {
    let h = crate::projects::spawn::tmm_dir()?.join("tmm");
    h.is_file().then_some(h)
}

/// The user's Claude settings, the file `shared::claude_user_carry` reads.
#[cfg(not(test))]
fn claude_settings_path() -> PathBuf {
    super::shared::claude_user_settings()
}

/// Under test, an empty PATH: a Refresh in a unit test finds no CLI and
/// starts none of the developer's.
#[cfg(test)]
fn overlay_path() -> String {
    crate::config::fresh_process_dir("tmm-rdy-fixture-path").to_string_lossy().into_owned()
}

/// Seams for the unit tests of the Refresh's own threads (reviewer P1-B,
/// round 3): a delay after the preparation, a gate the PATH walk waits on,
/// and a count of the version threads started. Test builds only.
#[cfg(test)]
mod test_seam {
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
    use std::sync::{Condvar, Mutex};
    pub static PREP_DELAY_MS: AtomicU64 = AtomicU64::new(0);
    pub static PANIC_AFTER_SPAWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    /// A controlled panic after the version threads exist (the P2 row).
    pub fn maybe_panic() {
        if PANIC_AFTER_SPAWN.swap(false, Ordering::SeqCst) {
            panic!("test_seam: a controlled panic after the spawn");
        }
    }
    pub static SPAWNS: AtomicUsize = AtomicUsize::new(0);
    pub static GATE: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());
    pub fn prepared() {
        let ms = PREP_DELAY_MS.load(Ordering::SeqCst);
        if ms > 0 {
            std::thread::sleep(std::time::Duration::from_millis(ms)); // wait: the control's own knob, a preparation that takes at least ms (a lower bound)
        }
    }
    pub fn spawned() {
        SPAWNS.fetch_add(1, Ordering::SeqCst);
    }
    /// Waits while the gate is closed.
    pub fn walking() {
        let (lock, open) = &GATE;
        let closed = lock.lock().unwrap_or_else(|p| p.into_inner());
        drop(open.wait_while(closed, |c| *c).unwrap_or_else(|p| p.into_inner()));
    }
    pub fn close() {
        *GATE.0.lock().unwrap_or_else(|p| p.into_inner()) = true;
    }
    pub fn open() {
        *GATE.0.lock().unwrap_or_else(|p| p.into_inner()) = false;
        GATE.1.notify_all();
    }
}

/// Under test, never the developer's real settings (the backends' own
/// `*_user_home` pattern).
#[cfg(test)]
fn claude_settings_path() -> PathBuf {
    crate::config::fresh_process_dir("tmm-rdy-fixture-claude").join("settings.json")
}

/// The managed PATH, the same call spawn makes.
#[cfg(all(not(test), not(any(target_os = "android", target_os = "ios"))))]
fn overlay_path() -> String {
    super::shared::agent_launch_path(crate::projects::spawn::tmm_dir().as_deref(), &std::env::var("PATH").unwrap_or_default())
}

/// The baseline probe for a Refresh: the claude carry (already read, see
/// `refresh`) written into a scratch dir that lives exactly as long as the
/// probe.
fn refresh_probe(needs: &[(Backend, Need)], claude_carry: Option<&Value>, deadline: Instant) -> Result<Frame, &'static str> {
    let names: Vec<String> = {
        let mut all: Vec<String> = needs.iter().flat_map(|(_, n)| match n { Need::Env { any_of } => any_of.clone(), _ => Vec::new() }).collect();
        // The names each backend declares it reads (#202), so the page can say set / not set.
        all.extend(needs.iter().flat_map(|(b, _)| b.setup().vars.iter().chain(super::settings::plan::env_names(*b)).map(|n| n.to_string())).filter(|n| env_name_ok(n)));
        all.sort();
        all.dedup();
        all
    };
    let wants_claude = claude_carry.is_some() && needs.iter().any(|(_, n)| *n == Need::ClaudeAuth);
    if names.is_empty() && !wants_claude {
        return Ok(Frame::Refresh { env: BTreeMap::new(), claude: None });
    }
    let base = baseline(deadline)?;
    let helper = helper().ok_or("helper_missing")?;
    let scratch = Scratch::new().map_err(|_| "scratch_failed")?;
    let claude_dir = if let Some(carry) = claude_carry.filter(|_| wants_claude) {
        let settings = carry.to_string();
        scratch.write("settings.json", &settings).map_err(|_| "scratch_failed")?;
        Some(scratch.path().to_path_buf())
    } else {
        None
    };
    let ask = Ask::Refresh { names, claude_dir };
    let got = shell_probe(&base, &helper, &overlay_path(), &ask, deadline);
    drop(scratch);
    got
}

/// One Refresh: every backend's row. Never runs a Test.
pub fn refresh(deadline: Instant) -> Value {
    let path = overlay_path();
    // Each preparation step reads through `read_small`; after EACH one the
    // same deadline decides whether to go on (reviewer P1-B, round 3). One
    // that ran past it starts nothing more: the reply has gone (timed out),
    // and this result would not be read.
    let carry = claude_carry(&claude_settings_path());
    #[cfg(test)]
    test_seam::prepared();
    if Instant::now() >= deadline {
        return refresh_timed_out();
    }
    let mut needs: Vec<(Backend, Need)> = Vec::new();
    for b in Backend::ALL {
        let need = b.set_up_need();
        needs.push(match (&need, &carry) {
            // Unreadable settings: the carry is unknown, so is claude.
            (Need::ClaudeAuth, Err(r)) => (b, Need::Found(SetUp::unknown(r))),
            _ => (b, need),
        });
        if Instant::now() >= deadline {
            return refresh_timed_out();
        }
    }
    // From here on the threads this work starts are ITS OWN: they run in a
    // `std::thread::scope`, which joins every one before the scope ends on
    // ANY way out, a panic in the spawn or the shell probe included
    // (reviewer P2 on #492 phase 1), so the flight stays taken until they
    // have all ended and a stuck one is never piled on. Only the CALLER
    // times out, through the flight's deadline.
    std::thread::scope(|scope| {
        let versions: Vec<_> = Backend::ALL
            .iter()
            .map(|b| {
                let (program, path) = (b.launch_program(), path.as_str());
                #[cfg(test)]
                test_seam::spawned();
                let b = *b;
                scope.spawn(move || needs_programs(b, installed(program, path, deadline), path))
            })
            .collect();
        #[cfg(test)]
        test_seam::maybe_panic();
        let probe = refresh_probe(&needs, carry.as_ref().ok(), deadline);
        let rows: Vec<Value> = needs
            .iter()
            .zip(versions)
            .map(|((b, need), v)| {
                let installed = v.join().unwrap_or(Installed { state: State::Unknown, path: None, version: None, reason: Some("probe_lost".into()) });
                let answers = if TESTABLE.contains(b) {
                    json!({ "state": "unknown", "count": null, "reason": "test_only" })
                } else {
                    json!({ "state": "unknown", "count": null, "reason": "first_run" })
                };
                let mut r = row(*b, &installed, &decide(need, &probe), answers);
                // #202: what it reads, by path and presence, and its variable names, set or not.
                let setup = b.setup();
                let asked = match need { Need::Env { any_of } => any_of.clone(), _ => Vec::new() };
                let env = match &probe { Ok(Frame::Refresh { env, .. }) => Some(env), _ => None };
                r["files"] = next::files_json(&setup);
                r["vars"] = next::vars_json(setup.vars, &asked, env);
                settings_plan(*b, &mut r, env);
                r
            })
            .collect();
        json!({ "backends": rows, "scope": "default", "baseline": probe.as_ref().err().copied() })
    })
}

/// Board #207 (§2b): the row read through the SAME plan a launch follows, from the app's stored names, the
/// login shell's answer and the person's files. A store that cannot be read marks the row's settings unknown
/// and leaves its facts as the person's own.
fn settings_plan(b: Backend, r: &mut Value, env: Option<&BTreeMap<String, bool>>) {
    if super::settings::decl(b).is_none() {
        return;
    }
    let Ok((revision, stored)) = crate::projects::backend_settings::stored_names(b.name()) else {
        r["settings"] = json!({ "revision": null, "reason": "store_unreadable" });
        return;
    };
    let mut f = super::settings::plan::Facts { stored, env_set: env.cloned().unwrap_or_default(), ..Default::default() };
    super::settings::plan::person_facts(b, &mut f);
    let before = r["set_up"].clone();
    super::settings::plan::apply_to_row(b, r, &f, revision);
    // A login shell that did not answer cannot say whether it routes the CLI elsewhere: the row keeps the
    // check's own (undecided) fact rather than "ready on the app's key".
    if env.is_none() && !super::settings::plan::env_names(b).is_empty() {
        r["set_up"] = before;
    }
}

/// One explicit Test of `b` (in `TESTABLE`), running `program`, the absolute path its walk identified.
pub fn test(b: Backend, program: &Path, deadline: Instant) -> Value {
    let probe = (|| {
        let base = baseline(deadline)?;
        let helper = helper().ok_or("helper_missing")?;
        shell_probe(&base, &helper, &overlay_path(), &Ask::KiroTest { program: program.to_path_buf() }, deadline)
    })();
    let (set_up, answers) = decide_test(&probe);
    json!({ "test": { "name": b.name(), "set_up": set_up.to_json(), "answers": answers } })
}

/// One flight per key: a second caller while one runs gets the SAME answer
/// instead of starting another (reviewer P1-C). A Refresh and a Test are
/// different keys, so neither ever stands in for the other.
///
/// The work never runs on a caller's thread (reviewer P1-B residual): it
/// runs on ONE worker, and every caller, the one that started it included,
/// waits at most until the flight's own deadline (its budget, fixed when it
/// starts), then answers `timed_out`. What no deadline can
/// end is a file-system call that never returns; then that one worker stays
/// blocked, the flight stays taken, and every later caller joins it and
/// answers `timed_out` at once, so no second worker starts.
pub struct Flight {
    slot: std::sync::Mutex<Option<std::sync::Arc<Shared>>>,
}

struct Shared {
    deadline: Instant,
    /// The work's answer and when it came: an answer that came after the
    /// deadline never replaces the timed-out reply.
    done: std::sync::Mutex<Option<(Value, Instant)>>,
    ready: std::sync::Condvar,
}

/// Where the work's own deadline sits inside a flight's: a tenth of the
/// budget before it, derived from the one budget constant, so the work ends
/// and its answer is read before the reply is due.
pub fn work_deadline(flight_deadline: Instant, budget: Duration) -> Instant {
    flight_deadline - budget / 10
}

impl Flight {
    pub const fn new() -> Flight {
        Flight { slot: std::sync::Mutex::new(None) }
    }

    /// Run `work` on a worker, or join the run in flight; answer within the
    /// flight's `budget` (fixed when it starts) or `timed_out()`. `work` is
    /// handed `work_deadline` of that same budget.
    pub fn run(&'static self, budget: Duration, timed_out: impl Fn() -> Value, work: impl FnOnce(Instant) -> Value + Send + 'static) -> Value {
        let shared = {
            let mut slot = self.slot.lock().unwrap_or_else(|p| p.into_inner());
            match slot.as_ref() {
                Some(s) => s.clone(),
                None => {
                    let deadline = Instant::now() + budget;
                    let s = std::sync::Arc::new(Shared { deadline, done: std::sync::Mutex::new(None), ready: std::sync::Condvar::new() });
                    *slot = Some(s.clone());
                    let worker = s.clone();
                    let work_until = work_deadline(deadline, budget);
                    // Bound to the starter's server (board #140): the work reaches tmux
                    // (refresh → baseline reads show-environment / default-shell).
                    crate::tmux::spawn_bound(move || {
                        let v = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(work_until))).unwrap_or_else(|_| json!({ "error": "check_failed" }));
                        *worker.done.lock().unwrap_or_else(|p| p.into_inner()) = Some((v, Instant::now()));
                        worker.ready.notify_all();
                        // Only THIS flight is cleared: the slot holds it until now.
                        let mut slot = self.slot.lock().unwrap_or_else(|p| p.into_inner());
                        if slot.as_ref().is_some_and(|cur| std::sync::Arc::ptr_eq(cur, &worker)) {
                            slot.take();
                        }
                    });
                    s
                }
            }
        };
        let wait = shared.deadline.saturating_duration_since(Instant::now());
        let done = shared.done.lock().unwrap_or_else(|p| p.into_inner());
        let (done, _) = shared.ready.wait_timeout_while(done, wait, |d| d.is_none()).unwrap_or_else(|p| p.into_inner());
        match done.as_ref() {
            Some((v, at)) if *at <= shared.deadline => v.clone(),
            _ => timed_out(),
        }
    }
}

static REFRESH: Flight = Flight::new();
static KIRO_TEST: Flight = Flight::new();

/// A Refresh that did not answer by its deadline: every backend, every fact
/// unknown, `check_timeout`. The shape of a normal reply.
fn refresh_timed_out() -> Value {
    let rows: Vec<Value> = Backend::ALL
        .iter()
        .map(|b| {
            let unknown = Installed { state: State::Unknown, path: None, version: None, reason: Some("check_timeout".into()) };
            let mut r = row(*b, &unknown, &SetUp::unknown("check_timeout"), json!({ "state": "unknown", "count": null, "reason": "check_timeout" }));
            // #202: the full row shape, with nothing looked at.
            let (files, vars) = next::unlooked(&b.setup());
            r["files"] = files;
            r["vars"] = vars;
            r
        })
        .collect();
    json!({ "backends": rows, "scope": "default", "baseline": "check_timeout" })
}

// ── Availability (board #7) ─────────────────────────────────────────────
// Owner 2026-11-05 05:43: "如果本地系统配置没有安装或者配置，就灰掉". ONE rule
// decides whether an agent's harness is usable on this server, and every
// place that offers a spawn reads it through `registry_list` (the Agents
// page, the roster and project pickers, the team member picker, `tmm
// registry list`). It reads the server's LAST Refresh; nothing waits on a
// check (tenet 4, orchestrator ruling on #7): with no report yet, every
// agent's availability is unknown and one background Refresh starts.

/// Why a backend row makes its agents unavailable, or None. Only a DEFINITE
/// missing fact greys (the Backends rule, board #492: a failed or absent
/// check never turns a fact into "not installed"): the CLI first, then its
/// set up. `unknown` never greys.
pub fn unavailable(row: &Value) -> Option<Value> {
    let missing = |k: &str| row.get(k).filter(|f| f.get("state").and_then(Value::as_str) == Some("missing"));
    if let Some(f) = missing("installed") {
        return Some(json!({ "reason": f.get("reason").cloned().unwrap_or(Value::Null), "missing": [] }));
    }
    missing("set_up").map(|f| json!({
        "reason": f.get("reason").cloned().unwrap_or(Value::Null),
        "missing": f.get("missing").cloned().filter(Value::is_array).unwrap_or_else(|| json!([])),
    }))
}

/// What makes a harness unusable, in words, from an `unavailable`
/// availability's `reason` and `missing`: "not on the managed PATH", or
/// "missing DEEPSEEK_API_KEY (not set in the login shell's environment)".
/// The ONE wording (board #15) `tmm registry list`, `tmm teams list` and both
/// start refusals (an agent's, a team's) print.
pub fn unusable_text(availability: &Value) -> String {
    let why = availability.get("reason").and_then(Value::as_str).map(reason_text).unwrap_or("its readiness check found it unusable");
    let names: Vec<&str> = availability.get("missing").and_then(Value::as_array).map(|m| m.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    if names.is_empty() { why.to_string() } else { format!("missing {} ({why})", names.join(", ")) }
}

/// The last Refresh that FOUND a fact. One that found nothing (timed out,
/// failed, every fact undecided) keeps the report before it. In memory only:
/// a disposable projection (tenet 7), gone with the process.
#[derive(Default)]
pub struct LastReport(std::sync::Mutex<Option<Vec<Value>>>);

impl LastReport {
    pub const fn new() -> LastReport {
        LastReport(std::sync::Mutex::new(None))
    }

    pub fn remember(&self, answer: &Value) {
        let Some(rows) = answer.get("backends").and_then(Value::as_array) else { return };
        let decided = |f: Option<&Value>| f.and_then(|f| f.get("state")).and_then(Value::as_str).is_some_and(|s| s != "unknown");
        if !rows.iter().any(|r| decided(r.get("installed")) || decided(r.get("set_up"))) {
            return;
        }
        *self.0.lock().unwrap_or_else(|p| p.into_inner()) = Some(rows.clone());
    }

    pub fn checked(&self) -> bool {
        self.0.lock().unwrap_or_else(|p| p.into_inner()).is_some()
    }

    /// The last report's row named `backend` (#202: a Test's row is decided again from it).
    pub fn row(&self, backend: &str) -> Option<Value> {
        let guard = self.0.lock().unwrap_or_else(|p| p.into_inner());
        guard.as_ref()?.iter().find(|r| r.get("name").and_then(Value::as_str) == Some(backend)).cloned()
    }

    /// `unavailable` for the row named `backend`; None when there is no
    /// report or it names no such row.
    pub fn unavailable(&self, backend: &str) -> Option<Value> {
        let guard = self.0.lock().unwrap_or_else(|p| p.into_inner());
        guard.as_ref()?.iter().find(|r| r.get("name").and_then(Value::as_str) == Some(backend)).and_then(unavailable)
    }
}

static LAST: LastReport = LastReport::new();
static KICKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The server's availability view for `registry_list`: whether a report
/// exists, and a per-backend reader. With none, ONE background Refresh
/// starts (once per process: a check that keeps failing is not re-run on
/// every list; the Backends section's Refresh is the way to try again).
pub fn availability() -> (bool, impl Fn(&str) -> Option<Value>) {
    let checked = LAST.checked();
    if !checked && !KICKED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        // Bound to the starter's server (board #140): automatic → refresh_once reaches tmux.
        #[cfg(not(test))]
        crate::tmux::spawn_bound(|| {
            let _ = automatic();
        });
    }
    (checked, |backend: &str| LAST.unavailable(backend))
}

/// One Refresh through the bounded REFRESH flight (joining one in flight),
/// whose answer becomes the last report (board #7): the Backends button, the
/// background check a first list starts, and `first`.
fn refresh_once() -> Value {
    REFRESH.run(REFRESH_BUDGET, || next::annotate(refresh_timed_out(), &BTreeMap::new()), |deadline| {
        // Every Refresh's answer, a late one or a background one included,
        // is what availability reads. Each row gets its one state (#202).
        let v = next::annotate(refresh(deadline), &next::last_answers());
        LAST.remember(&v);
        v
    })
}

/// `backends_check {first: true}` (board #7 round 2, reviewer 08:57: an open
/// page must update when the first background Refresh lands). With a report
/// it answers `{checked: true}` at once and probes nothing; without one it
/// runs the one Refresh, which JOINS the flight a first `registry_list`
/// started, so the waiting page gets that check's end and no second probe.
/// Bounded by REFRESH_BUDGET. `tmm registry list` never asks it: tmm never
/// blocks.
///
/// Round 3 (reviewer 10:23): the automatic check is ONE per process (AUTO).
/// After one that found nothing, a later `first` answers that same outcome
/// and probes nothing; the Backends section's Refresh is the way to try
/// again, and a Refresh that finds facts makes `first` answer at once.
pub fn first() -> Value {
    first_with(&LAST, &AUTO, refresh_once)
}

/// The one automatic check's outcome: the background check a first list
/// starts and every `first` share it; concurrent callers wait for it.
static AUTO: std::sync::OnceLock<Value> = std::sync::OnceLock::new();

#[cfg(not(test))]
fn automatic() -> Value {
    AUTO.get_or_init(refresh_once).clone()
}

fn first_with(last: &LastReport, auto: &std::sync::OnceLock<Value>, run: impl FnOnce() -> Value) -> Value {
    if last.checked() {
        return json!({ "checked": true });
    }
    auto.get_or_init(run).clone()
}

/// A Test that did not answer by its deadline.
fn test_timed_out(b: Backend) -> Value {
    json!({ "test": { "name": b.name(), "set_up": SetUp::unknown("check_timeout").to_json(), "answers": { "state": "unknown", "count": null, "reason": "check_timeout" } } })
}

/// The `backends_check` RPC: a Refresh, or with `test` an explicit Test of a
/// `TESTABLE` backend. `Err` is an invalid-params message.
pub fn check(test_of: Option<&str>) -> Result<Value, String> {
    match test_of {
        None => Ok(refresh_once()),
        Some(name) => {
            let b = Backend::parse(name).ok_or_else(|| format!("unknown backend '{name}'"))?;
            if !TESTABLE.contains(&b) {
                return Err(format!("no Test for {} in this phase", b.name()));
            }
            // #202: all of a Test's work runs in its one bounded flight (the PATH walk, the Test, the store read).
            let answer = KIRO_TEST.run(TEST_BUDGET, move || test_timed_out(b), move |deadline| {
                // No Test runs for a CLI that is not on the managed PATH (a walk only, nothing started), and a kept
                // result for it is forgotten.
                let program = match crate::tmux::find_on_path(b.launch_program(), overlay_path().as_ref()) {
                    Ok(None) => {
                        next::forget_test(b.name());
                        return json!({ "refused": format!("{} is not installed on this server (not on the managed PATH); nothing was run", b.launch_program()) });
                    }
                    Ok(Some(p)) => PathBuf::from(p),
                    // A PATH that could not be walked identifies no file, so nothing is run (ruling 202-10).
                    Err(_) => {
                        next::forget_test(b.name());
                        let unknown = SetUp::unknown("path_unreadable");
                        return json!({ "test": { "name": b.name(), "set_up": unknown.to_json(), "answers": { "state": "unknown", "count": null, "reason": "path_unreadable" } } });
                    }
                };
                let program = Some(program);
                // The file's identity BEFORE the probe runs, so a program replaced during the Test is caught.
                let before = program.as_deref().and_then(next::identity);
                // And the settings revision it starts under (ruling 207-5).
                let started_under = next::current_revision(b.name());
                let mut answer = test(b, program.as_deref().unwrap_or(Path::new("")), deadline);
                // The server keeps the Test (ruling 202-3), bound to the program this Test found and ran.
                let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
                next::keep_test(b.name(), program.as_deref(), before, &answer["test"]["set_up"], &answer["test"]["answers"], at, started_under);
                // The row as this Test leaves it (ruling 202-8), built from what THIS Test observed: its program at the
                // path its walk found, and the set up a Refresh leaves to a Test. A historical Refresh row never uses
                // or drops the kept result (one that still said 'missing' before an install would drop it). A Test that
                // could not name its program states no row; the page reads the next Refresh.
                if let Some(p) = &program {
                    answer["test"]["row"] = next::test_row(b, p, LAST.row(b.name()).as_ref(), next::last_answers().get(b.name()), &|r| settings_plan(b, r, None));
                }
                answer
            });
            if let Some(refused) = answer.get("refused").and_then(Value::as_str) {
                return Err(refused.to_string());
            }
            Ok(answer)
        }
    }
}

#[cfg(test)]
#[path = "readiness/scratch_dir_tests.rs"]
mod scratch_dir_tests;

#[cfg(test)]
#[path = "readiness/readiness_tests.rs"]
mod tests;
