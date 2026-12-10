use serde::Deserialize;
use serde_json;
use std::path::PathBuf;

#[derive(Deserialize, Default, Clone)]
struct FileConfig {
    host: Option<String>,
    port: Option<u16>,
    token: Option<String>,
    tmux_socket: Option<String>,
    tls_cert: Option<String>,
    tls_key: Option<String>,
    scrollback: Option<usize>,
    // Seconds to wait after the last client on a resized tmux window
    // disconnects before restoring that window to auto-size. 0 = restore
    // immediately (legacy behavior). Default 600 (10 min) so short
    // reconnects (backgrounded app, network blip) skip the reflow cycle.
    disconnect_grace_secs: Option<u64>,
    // The kiro-cli agent engine managed kiro agents launch with: "v2" (the
    // CLI's default, ours too) or "v3" (kiro-cli 2.22.1's KAS engine). Read
    // at spawn and at every refresh; an agent takes it at its next restart
    // (board #207).
    kiro_engine: Option<String>,
    // A built web UI directory (`dist/`) the gateway serves on its own port
    // (board #323). Absolute. Unset: the UI embedded in the binary (feature
    // `embed-ui`), else none. Read from config.toml only.
    ui_dir: Option<String>,
    // Bring back, at gateway start, the sessions and agents a host reboot
    // took down (board #422). Default true since the live acceptance of
    // round 4 (false turns it off; an unreadable file is off); read once per
    // start (and per decision a capture tick needs).
    restore_on_start: Option<bool>,
    // The proxies whose X-Forwarded-For the auth lockout believes (board
    // #441): IPs or CIDRs. Absent or empty: the lockout is keyed by the TCP
    // peer, as before. Read loosely (any TOML value) so a wrong shape turns
    // only this key off, never the whole file. config.toml only.
    trusted_proxies: Option<toml::Value>,
    // How many managed agents one project may run at once (board #178,
    // `agent_cap()`). Read loosely, like trusted_proxies: a wrong shape costs
    // this key only. Read at every spawn and team expansion.
    agent_cap: Option<toml::Value>,
}

#[derive(Clone)]
pub struct Config {
    pub host: String,
    pub port: u16,
    pub token: String,
    pub machine_id: String,
    pub tmux_socket: Option<String>,
    pub tls_cert: Option<String>,
    pub tls_key: Option<String>,
    pub scrollback: usize,
    pub disconnect_grace_secs: u64,
    pub kiro_engine: String,
    pub ui_dir: Option<String>,
    /// The auth lockout's trusted proxies (board #441, `server::client_ip`).
    pub trusted_proxies: crate::server::client_ip::TrustedProxies,
}

/// `restore_on_start` in config.toml (board #422), side-effect free. ON only
/// for a config that says so or that is VALID and does not mention it — the
/// default flipped with the round 4 live acceptance
/// (`scripts/restore-acceptance.sh`). A config.toml that cannot be read or
/// parsed is OFF, said on stderr: a person's opt-out must not be lost to a
/// torn file (round 4 review P1-D). A person's `tmm project restore --run`
/// has its own admission and does not ask this.
pub fn restore_on_start() -> bool {
    restore_switch(config_path().as_path(), std::fs::read_to_string(config_path())).unwrap_or_else(|e| {
        eprintln!("config: automatic restore is OFF: {e}");
        false
    })
}

/// The switch from one read of `path` (`restore_on_start`): absent file or
/// key → on; the key's value; unreadable or unparseable → `Err`.
fn restore_switch(path: &std::path::Path, read: std::io::Result<String>) -> Result<bool, String> {
    match read {
        // Never `{e}`: toml's message quotes the offending line, and
        // config.toml holds the gateway token (round 4 review). The same
        // kind-and-position text `tmm setup` prints (`validate_file`).
        Ok(text) => match toml::from_str::<FileConfig>(&text) {
            Ok(c) => Ok(c.restore_on_start.unwrap_or(true)),
            Err(_) => Err(format!("{} cannot be parsed ({})", path.display(), validate_file(&text).err().unwrap_or_else(|| "not valid TOML".into()))),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(true),
        Err(e) => Err(format!("{} cannot be read ({e})", path.display())),
    }
}

/// The kiro engine door, side-effect free (no token/machine-id seeding — the
/// backend reads it at spawn/refresh time): `KIRO_ENGINE` env, else
/// `kiro_engine` in config.toml, else "v3" (board #226). Anything but v2/v3 is v3 with a
/// note on stderr.
pub fn kiro_engine() -> String {
    let raw = std::env::var("KIRO_ENGINE")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| {
            std::fs::read_to_string(config_path())
                .ok()
                .and_then(|t| toml::from_str::<FileConfig>(&t).ok())
                .and_then(|c| c.kiro_engine)
        })
        .unwrap_or_default();
    normalize_engine(&raw)
}

/// The agent cap when nothing valid is set (board #178). The owner said 8 was
/// too small and gave no number; 16 is the leader's choice (2026-11-26).
pub const AGENT_CAP_DEFAULT: usize = 16;
/// The largest agent cap accepted; a larger value is a typo, not a plan.
pub const AGENT_CAP_MAX: usize = 64;

/// How many managed agents one project may run at once — the ONE reader of
/// the cap (board #178; until then a constant 8 in spawn.rs): `AGENT_CAP` env,
/// else `agent_cap` in config.toml, else 16. Side-effect free and read at
/// every spawn and team expansion, so a change applies with no gateway
/// restart. An unreadable file is unset.
pub fn agent_cap() -> usize {
    let file = std::fs::read_to_string(config_path())
        .ok()
        .and_then(|t| toml::from_str::<FileConfig>(&t).ok())
        .and_then(|c| c.agent_cap);
    agent_cap_from(std::env::var("AGENT_CAP").ok().as_deref(), file.as_ref())
}

/// The cap from one env value and one file value (`agent_cap`): a whole
/// number 1..=64, else the default with a note on stderr — never a 0 that
/// would refuse every hire.
fn agent_cap_from(env: Option<&str>, file: Option<&toml::Value>) -> usize {
    let (key, value) = match (env.map(str::trim).filter(|v| !v.is_empty()), file) {
        (Some(v), _) => ("AGENT_CAP", v.parse::<i64>().map_err(|_| format!("{v:?}"))),
        (None, Some(v)) => ("agent_cap", v.as_integer().ok_or_else(|| v.to_string())),
        (None, None) => return AGENT_CAP_DEFAULT,
    };
    match value {
        Ok(n) if (1..=AGENT_CAP_MAX as i64).contains(&n) => n as usize,
        Ok(n) => agent_cap_note(key, &n.to_string()),
        Err(shown) => agent_cap_note(key, &shown),
    }
}

#[cfg(test)]
thread_local! {
    /// Test seam (#178 round 2): how many cap notes this thread has said.
    pub(crate) static AGENT_CAP_NOTES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn agent_cap_note(key: &str, shown: &str) -> usize {
    #[cfg(test)]
    AGENT_CAP_NOTES.with(|n| n.set(n.get() + 1));
    eprintln!("config: {key} {shown} is not a whole number from 1 to {AGENT_CAP_MAX} — using {AGENT_CAP_DEFAULT}");
    AGENT_CAP_DEFAULT
}

pub fn normalize_engine(raw: &str) -> String {
    match raw.trim() {
        // Board #226: V3 is the default for NEW managed kiro agents (kiro removes V2 in January); an existing agent
        // keeps its own declared engine (backends::kiro::agent_engine), so this default moves nobody.
        "" | "v3" => "v3".into(),
        "v2" => "v2".into(),
        other => {
            eprintln!("config: kiro_engine {other:?} is not v2|v3 — using v3");
            "v3".into()
        }
    }
}

/// Parse `text` as config.toml with the ONE schema `Config::load` reads
/// (board #323: `tmm setup` writes through this, never a second schema).
/// Unknown keys are allowed, as they always were.
///
/// The error NEVER quotes the file: toml's own message prints the offending
/// line, and that line may hold the token (board #323 review). Only the
/// kind of problem and where it is.
pub fn validate_file(text: &str) -> Result<(), String> {
    toml::from_str::<FileConfig>(text).map(|_| ()).map_err(|e| {
        let at = e.span().map(|r| {
            let before = &text[..r.start.min(text.len())];
            let line = before.matches('\n').count() + 1;
            let col = before.rsplit('\n').next().map(|l| l.chars().count()).unwrap_or(0) + 1;
            format!(" at line {line}, column {col}")
        }).unwrap_or_default();
        let kind = if text.parse::<toml::Table>().is_err() { "not valid TOML" } else { "a value of the wrong type or out of range" };
        format!("{kind}{at}")
    })
}

/// Where config.toml lives.
pub fn config_file() -> PathBuf {
    config_path()
}

fn config_path() -> PathBuf {
    dirs_next().join("config.toml")
}

/// The listen address when neither the file nor `HOST` names one: every network (`tmm setup --host` names it when it
/// refuses a file with no host, board #216 ruling 216-16).
pub const DEFAULT_HOST: &str = "0.0.0.0";

/// The configuration directory: `<base>/teammux` on a fresh install, and
/// `<base>/tmux-mobile` on an install that already has one (board #472, B1).
/// ONE directory per process, chosen by [`init_root`] (or on first use) and
/// never changed afterwards.
pub fn config_dir() -> PathBuf {
    dirs_next()
}

/// The directory name of a fresh install, and the one an install made before the
/// rename keeps. Both are names under the same XDG base.
pub const ROOT_NAME: &str = "teammux";
pub const LEGACY_ROOT_NAME: &str = "tmux-mobile";

/// What looking at one of the two names found.
#[derive(Debug)]
enum Found {
    Absent,
    /// A directory, or a link that reaches one; `reaches` is its real path and is
    /// used ONLY to ask whether two names lead to the same place, never returned.
    Dir { reaches: PathBuf },
}

/// Look at one name without writing. "Absent" means NotFound and nothing else:
/// a name that cannot be examined (permission, a loop, a dangling link, not a
/// directory, a link owned by someone else) refuses, it is never read as absent.
fn examine(path: &std::path::Path) -> Result<Found, String> {
    use std::os::unix::fs::MetadataExt;
    let link = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Found::Absent),
        Err(e) => return Err(format!("cannot examine {}: {e}", path.display())),
    };
    if link.file_type().is_symlink() && link.uid() != crate::safe_fs::euid() {
        return Err(format!("{} is a symbolic link owned by another user", path.display()));
    }
    let target = std::fs::metadata(path)
        .map_err(|e| format!("{} cannot be followed ({e}); a dangling or looping link?", path.display()))?;
    if !target.is_dir() {
        return Err(format!("{} is not a directory", path.display()));
    }
    let reaches = std::fs::canonicalize(path).map_err(|e| format!("cannot resolve {}: {e}", path.display()))?;
    Ok(Found::Dir { reaches })
}

/// Which directory under `base` is the configuration root (board #472, B1). Pure
/// choice, no write: nothing is created, renamed, linked or deleted here.
///
/// | `teammux` | `tmux-mobile` | result |
/// |---|---|---|
/// | absent | absent | `teammux` (a fresh install creates it) |
/// | absent | a directory | `tmux-mobile`, for good: an existing install keeps its directory |
/// | a directory | absent | `teammux` |
/// | a directory | a directory, SAME real place | `teammux` (the other name is another way in) |
/// | a directory | a directory, DIFFERENT places | refused, whichever side is empty |
/// | anything that cannot be examined or is not a directory | | refused |
///
/// The result is `base` joined with one of the two names, so its parent is `base`
/// exactly as given: the half of the gateway service's identity that is the XDG base.
pub(crate) fn resolve_root(base: &std::path::Path) -> Result<PathBuf, String> {
    let new = base.join(ROOT_NAME);
    let old = base.join(LEGACY_ROOT_NAME);
    let refuse = |why: String| format!("{why}. Nothing was changed.");
    match (examine(&new).map_err(&refuse)?, examine(&old).map_err(&refuse)?) {
        (Found::Absent, Found::Absent) => Ok(new),
        (Found::Absent, Found::Dir { .. }) => Ok(old),
        (Found::Dir { .. }, Found::Absent) => Ok(new),
        (Found::Dir { reaches: a }, Found::Dir { reaches: b }) if a == b => Ok(new),
        (Found::Dir { reaches: a }, Found::Dir { reaches: b }) => Err(format!(
            "Two configuration directories exist and they are different places: {} (reaches {}) and {} (reaches {}). \
             TeamMux does not choose between them and does not merge them: the token, the machine id and state.db may differ. \
             Move or remove the one you do not want, then start again. Nothing was changed.",
            new.display(), a.display(), old.display(), b.display()
        )),
    }
}

/// The XDG base: `$XDG_CONFIG_HOME` when absolute, else `$HOME/.config`. Taken as the
/// environment gives it, never resolved: the gateway service records it.
#[cfg(not(test))]
fn xdg_base() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from(".config"))
}

/// Decide the configuration root ONCE for this process and remember the answer
/// (or the refusal). Call it at the first point that needs the configuration,
/// before the first config, database, lock or hook access; an entry that reads no
/// configuration (`--help`, `claude-statusline`, a local `task`) does not call it.
/// Calling it again returns the same answer.
pub fn init_root() -> Result<PathBuf, String> {
    #[cfg(not(test))]
    {
        root().clone()
    }
    #[cfg(test)]
    {
        Ok(dirs_next())
    }
}

#[cfg(not(test))]
fn root() -> &'static Result<PathBuf, String> {
    static ROOT: std::sync::OnceLock<Result<PathBuf, String>> = std::sync::OnceLock::new();
    ROOT.get_or_init(|| resolve_root(&xdg_base()))
}

/// Is the chosen root the one an install made before the rename keeps?
pub fn root_is_legacy() -> bool {
    config_dir().file_name().is_some_and(|n| n == LEGACY_ROOT_NAME)
}

#[cfg(not(test))]
fn dirs_next() -> PathBuf {
    // A refusal stops the process, loudly, before anything is written: an entry that
    // forgot `init_root()` still never works on a different root than another consumer.
    match root() {
        Ok(dir) => dir.clone(),
        Err(why) => panic!("{why}"),
    }
}

/// The unit-test process never sees the operator's config directory. Every
/// `config_dir()` consumer (config.toml, AGENTS.md, the hooks helper,
/// skills-cache, the default state.db) resolves to ONE empty temp directory
/// created once per test process — so a test cannot forget to isolate
/// itself, and the file defaults (`kiro_engine` = v3 since #226, no AGENTS.md, …) are
/// what every test measures. Per-test opt-in had already failed once (the
/// spawn tests once pointed the whole process at the real state.db, see
/// `projects::tests::use_test_store`), and it failed again when the live
/// `kiro_engine = "v3"` turned three v2-default assertions red on this host
/// (board #216, 2026-09-20). Tests that WRITE config files use their own
/// subdirectory under this one, not its root.
#[cfg(test)]
fn dirs_next() -> PathBuf {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| fresh_process_dir("tmm-config-test")).clone()
}

/// Test support, shared by the lib tests and the integration crate (boards
/// #216, #268): a fresh, empty `<temp>/<prefix>-<pid>` for THIS process. The
/// name is per process so concurrent cargo runs never share (or wipe) one;
/// but a process-wide directory is held for the whole run and has no drop to
/// remove it, so it is reclaimed at the door instead: every
/// `<prefix>-<n>` sibling whose process `n` is gone is removed first. A live
/// process's directory is never touched; a reused pid only keeps an old
/// directory one run longer.
#[doc(hidden)]
pub fn fresh_process_dir(prefix: &str) -> PathBuf {
    let tmp = std::env::temp_dir();
    if let Ok(entries) = std::fs::read_dir(&tmp) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let pid = name
                .to_str()
                .and_then(|n| n.strip_prefix(prefix))
                .and_then(|n| n.strip_prefix('-'))
                .and_then(|n| n.parse::<libc::pid_t>().ok());
            if pid.is_some_and(|pid| !process_alive(pid)) {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }
    let dir = tmp.join(format!("{prefix}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create the per-process test dir");
    dir
}

/// Test support (board #500): where ONE test may put a directory of its own,
/// `<root>/<name>-<uuid>`, nothing created. `root` is this process's
/// `fresh_process_dir("tmm-scratch")`, taken once, so a test that never
/// removes what it made leaks nothing: the next run reclaims the whole root
/// at the door. Before this, ~180 per-test workspaces were left directly in
/// the temp dir by every run (`tmm-r2-*`, `tmm-review-*`, …), never removed.
/// The suffix is 12 hex digits, not a full uuid: some of these paths are tmux
/// SOCKETS, and a Unix socket path is capped at ~108 bytes (a private
/// `TMPDIR` plus the root plus a full uuid crossed it). The root is 0700, as
/// a socket's directory must be for the restore to start tmux there (board
/// #508: `tmux::ensure_socket_dir` refuses a directory others can reach).
#[doc(hidden)]
pub fn test_scratch(name: &str) -> PathBuf {
    static ROOT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    let id = uuid::Uuid::new_v4().simple().to_string();
    ROOT.get_or_init(|| {
        let root = fresh_process_dir("tmm-scratch");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).expect("make the per-process scratch root private");
        }
        root
    })
    .join(format!("{name}-{}", &id[..12]))
}

/// `kill(pid, 0)`: alive, or alive but not ours (EPERM). Nonsense pids count
/// as alive so they are never reclaimed.
pub(crate) fn process_alive(pid: libc::pid_t) -> bool {
    if pid <= 0 {
        return true;
    }
    // SAFETY: signal 0 performs only the existence and permission check.
    let found = unsafe { libc::kill(pid, 0) } == 0;
    found || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

fn optional_env_override(value: Option<String>, fallback: Option<String>) -> Option<String> {
    match value {
        Some(value) if value.trim().is_empty() => None,
        Some(value) => Some(value),
        None => fallback,
    }
}

/// The environment variables that override config.toml (`Config::load`).
pub const ENV_OVERRIDES: &[&str] = &["HOST", "PORT", "TOKEN", "TMUX_SOCKET", "TLS_CERT", "TLS_KEY", "SCROLLBACK", "DISCONNECT_GRACE_SECS", "KIRO_ENGINE", "AGENT_CAP"];

impl Config {
    /// Where a client on THIS machine reaches the gateway this config
    /// describes — the ONE rule (board #323): a wildcard bind (`0.0.0.0`,
    /// `::`) on the matching loopback, a specific address on itself (IPv6
    /// in brackets), `wss` when both TLS files are set. The gateway probe,
    /// `tmm ui` and the desktop app's first address all use it.
    pub fn local_url(&self) -> String {
        let host = match self.host.trim() {
            "" | "0.0.0.0" => "127.0.0.1".to_string(),
            "::" | "[::]" => "[::1]".to_string(),
            h if h.contains(':') && !h.starts_with('[') => format!("[{h}]"),
            h => h.to_string(),
        };
        let scheme = if self.tls_cert.is_some() && self.tls_key.is_some() { "wss" } else { "ws" };
        format!("{scheme}://{host}:{}", self.port)
    }

    /// Load config: file < env vars. Auto-generates token if missing everywhere.
    pub fn load() -> Self {
        Self::load_with(&|k| std::env::var(k).ok())
    }

    /// What the installed gateway service runs with (board #323): config.toml
    /// ALONE — `tmm gateway start --service` loads this, so whatever the user
    /// manager's environment holds, the service and `tmm gateway status`
    /// read the same thing. Creates a token / machine id on a first start,
    /// as any start does.
    pub fn load_service() -> Self {
        Self::load_with(&|_| None)
    }

    /// The same file-only view, READ-ONLY: nothing is created (no token, no
    /// machine id), so `status` never makes a machine look configured. A
    /// missing token or id is empty.
    pub fn peek_service() -> Self {
        Self::peek_at(&dirs_next())
    }

    fn peek_at(dir: &std::path::Path) -> Self {
        let file_cfg = std::fs::read_to_string(dir.join("config.toml"))
            .ok()
            .and_then(|s| toml::from_str::<FileConfig>(&s).ok())
            .unwrap_or_default();
        let machine_id = std::fs::read_to_string(dir.join("machine_id")).map(|s| s.trim().to_string()).unwrap_or_default();
        Self::from_parts(&|_| None, file_cfg, String::new(), machine_id)
    }

    fn load_with(env: &dyn Fn(&str) -> Option<String>) -> Self {
        let file_cfg = std::fs::read_to_string(config_path())
            .ok()
            .and_then(|s| toml::from_str::<FileConfig>(&s).ok())
            .unwrap_or_default();

        let token = env("TOKEN")
            .or(file_cfg.token.clone())
            .unwrap_or_else(|| {
                let t = uuid::Uuid::new_v4().to_string();
                save_token(&t).ok().flatten().unwrap_or(t)
            });

        Self::from_parts(env, file_cfg, token, load_or_create_machine_id())
    }

    fn from_parts(env: &dyn Fn(&str) -> Option<String>, file_cfg: FileConfig, token: String, machine_id: String) -> Self {
        let token = if token.is_empty() { env("TOKEN").or(file_cfg.token.clone()).unwrap_or_default() } else { token };
        Config {
            host: env("HOST")
                .or(file_cfg.host)
                .unwrap_or(DEFAULT_HOST.into()),
            port: env("PORT")
                .and_then(|p| p.parse().ok())
                .or(file_cfg.port)
                .unwrap_or(9899),
            token,
            machine_id,
            tmux_socket: env("TMUX_SOCKET").or(file_cfg.tmux_socket),
            tls_cert: optional_env_override(env("TLS_CERT"), file_cfg.tls_cert),
            tls_key: optional_env_override(env("TLS_KEY"), file_cfg.tls_key),
            scrollback: env("SCROLLBACK")
                .and_then(|s| s.parse().ok())
                .or(file_cfg.scrollback)
                .unwrap_or(500),
            disconnect_grace_secs: env("DISCONNECT_GRACE_SECS")
                .and_then(|s| s.parse().ok())
                .or(file_cfg.disconnect_grace_secs)
                .unwrap_or(600),
            kiro_engine: normalize_engine(
                &env("KIRO_ENGINE").or(file_cfg.kiro_engine).unwrap_or_default(),
            ),
            ui_dir: file_cfg.ui_dir.filter(|d| !d.trim().is_empty()),
            trusted_proxies: trusted_proxies(file_cfg.trusted_proxies.as_ref()),
        }
    }
}

/// `trusted_proxies` from config.toml: absent is OFF; a list of strings is
/// parsed entry by entry; any other shape is ignored as a whole, with the
/// reason (board #441).
fn trusted_proxies(v: Option<&toml::Value>) -> crate::server::client_ip::TrustedProxies {
    use crate::server::client_ip::TrustedProxies;
    let Some(v) = v else { return TrustedProxies::Off };
    let Some(list) = v.as_array() else { return TrustedProxies::Ignored("not a list of addresses".into()) };
    let mut entries = Vec::with_capacity(list.len());
    for (i, e) in list.iter().enumerate() {
        match e.as_str() {
            Some(s) => entries.push(s.to_string()),
            None => return TrustedProxies::Ignored(format!("entry {} is not a string", i + 1)),
        }
    }
    TrustedProxies::from_config(Some(&entries))
}

/// A machine_id that is not a uuid once its writer had time to finish is
/// CORRUPTION, not an identity (board #99 round 2, orchestrator note 10):
/// nothing runs on an id the file disagrees with. The process stops, naming
/// the file and the remedy.
fn load_or_create_machine_id() -> String {
    machine_id_at(&dirs_next()).unwrap_or_else(|e| {
        eprintln!("tmm: {e}");
        std::process::exit(78); // EX_CONFIG
    })
}

/// The machine's id: the one `<dir>/machine_id` holds, created once (board
/// #99). An id is published only COMPLETE and a reader never adopts an
/// incomplete one (orchestrator, note 5): the new id is written whole to a
/// private file, then published under the name by a door that fails when
/// the name exists: a hard link; where the filesystem has none, a
/// no-replace rename (`renameat2` RENAME_NOREPLACE, Linux); else an
/// exclusive create plus write, the one door that shows an empty file for
/// a moment. Of two processes that start with no file (the gateway and the
/// entrypoint's tmm, seen in the e2e smoke) one wins and the other re-reads
/// the winner's id. A reader that finds an empty or non-uuid file waits for
/// it to complete (`settled`, up to 1 s); still not a uuid then, it is an
/// error naming the file, never an adopted id (round 2, note 10).
fn machine_id_at(dir: &std::path::Path) -> Result<String, String> {
    let path = dir.join("machine_id");
    if let Some(id) = settled(&path)? { return Ok(id); }
    // Every way this can fail is an error, never a fresh id held only in
    // memory (round 3, validator-2 note 14, orchestrator note 15): the file
    // would not hold it, and the next process would make another.
    let unknown = |what: String| format!("{} could not be created ({what}); this machine's identity is unknown, so nothing was started", path.display());
    let id = uuid::Uuid::new_v4().to_string();
    std::fs::create_dir_all(dir).map_err(|e| unknown(format!("its directory: {e}")))?;
    let tmp = dir.join(format!(".machine_id.{}", uuid::Uuid::new_v4().simple()));
    std::fs::write(&tmp, &id).map_err(|e| { let _ = std::fs::remove_file(&tmp); unknown(format!("writing {}: {e}", tmp.display())) })?;
    let published = publish(&tmp, &path, &id);
    let _ = std::fs::remove_file(&tmp);
    match published {
        Ok(()) => Ok(id),
        // The name was taken: the winner's id, or the error if it never completes.
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => settled(&path)?.ok_or_else(|| format!("{} vanished while it was being created", path.display())),
        Err(e) => Err(unknown(e.to_string())),
    }
}

/// Put the complete id at `path` unless something is there already
/// (`AlreadyExists`), through the first door this filesystem has.
fn publish(tmp: &std::path::Path, path: &std::path::Path, id: &str) -> std::io::Result<()> {
    let exists = |e: &std::io::Error| e.kind() == std::io::ErrorKind::AlreadyExists;
    // What each door said, for the error when none works.
    let mut tried: Vec<String> = Vec::new();
    #[cfg(test)]
    let (no_link, no_rename) = test_seam::doors_off(path);
    #[cfg(not(test))]
    let (no_link, no_rename) = (false, false);
    if no_link {
        tried.push("hard link: off (test)".into());
    } else {
        match std::fs::hard_link(tmp, path) {
            Err(e) if !exists(&e) => tried.push(format!("hard link: {e}")),
            done => return done,
        }
    }
    #[cfg(target_os = "linux")]
    if no_rename {
        tried.push("no-replace rename: off (test)".into());
    } else {
        match rename_noreplace(tmp, path) {
            Err(e) if !exists(&e) => tried.push(format!("no-replace rename: {e}")),
            done => return done,
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = no_rename;
    use std::io::Write;
    let mut f = match std::fs::OpenOptions::new().write(true).create_new(true).open(path) {
        Err(e) if !exists(&e) => { tried.push(format!("exclusive create: {e}")); return Err(std::io::Error::other(tried.join("; "))); }
        other => other?,
    };
    #[cfg(test)]
    let written = test_seam::write(path, &mut f, id);
    #[cfg(not(test))]
    let written = f.write_all(id.as_bytes());
    if let Err(e) = written {
        // OUR exclusive file, partly written: removed, so it never stands as
        // an id and the next start can create one.
        drop(f);
        let _ = std::fs::remove_file(path);
        tried.push(format!("exclusive create, write: {e}"));
        return Err(std::io::Error::other(tried.join("; ")));
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn rename_noreplace(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let c = |p: &std::path::Path| std::ffi::CString::new(p.as_os_str().as_bytes()).map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidInput));
    let (a, b) = (c(from)?, c(to)?);
    // SAFETY: two valid NUL-terminated paths; renameat2 reads them only.
    let r = unsafe { libc::syscall(libc::SYS_renameat2, libc::AT_FDCWD, a.as_ptr(), libc::AT_FDCWD, b.as_ptr(), libc::RENAME_NOREPLACE) };
    if r == 0 { Ok(()) } else { Err(std::io::Error::last_os_error()) }
}

/// What `path` holds once it is complete: `Ok(None)` when there is no
/// file, `Ok(Some(id))` when it holds a uuid. A file that is empty or not a
/// uuid may be an exclusive create whose write has not landed (or landed in
/// part); it is re-read until it is a uuid, up to 1 s. Still not one then,
/// it is corruption: an error naming the file and what to do, never an id.
fn settled(path: &std::path::Path) -> Result<Option<String>, String> {
    let read = || std::fs::read_to_string(path).ok().map(|s| s.trim().to_string());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
    loop {
        let Some(got) = read() else { return Ok(None) };
        if uuid::Uuid::parse_str(&got).is_ok() { return Ok(Some(got)); }
        #[cfg(test)]
        test_seam::NOT_YET.lock().unwrap().push(path.to_path_buf());
        if std::time::Instant::now() >= deadline {
            return Err(format!("{} does not hold a machine id (it holds {} bytes that are not a uuid); this machine's identity is unknown, so nothing was started. If no other process is writing it, delete the file and start again: a new id is made.", path.display(), got.len()));
        }
        std::thread::sleep(std::time::Duration::from_millis(10));  // wait: a concurrent exclusive create finishes writing the uuid, re-read every 10 ms for at most 1 s
    }
}

/// Test seam (board #99, validator-2 notes 4 and 9): for ONE directory, turn
/// the link door off (and the rename door, with `rename: false`), and delay
/// the exclusive create's write; `SPLIT` writes its first 8 bytes before the
/// delay (a partial write a reader can see).
#[cfg(test)]
pub(crate) mod test_seam {
    use std::path::{Path, PathBuf};
    /// (dir, write delay ms, rename door on)
    pub static DIR: std::sync::Mutex<Option<(PathBuf, u64, bool)>> = std::sync::Mutex::new(None);
    pub static SPLIT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    /// After the first 8 bytes the write fails (ENOSPC), validator-2 note 14.
    pub static FAIL_REST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    /// Every path a reader found not (yet) holding a uuid: the witness that it is waiting (#159 B5b).
    pub static NOT_YET: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());
    /// The exclusive create's write, as the seam shapes it for this dir.
    pub fn write(path: &Path, f: &mut std::fs::File, id: &str) -> std::io::Result<()> {
        use std::io::Write;
        use std::sync::atomic::Ordering::SeqCst;
        if doors_off(path).0 && (SPLIT.load(SeqCst) || FAIL_REST.load(SeqCst)) {
            f.write_all(&id.as_bytes()[..8])?;
            if FAIL_REST.load(SeqCst) { return Err(std::io::Error::from_raw_os_error(28)); }
            before_write(path);
            return f.write_all(&id.as_bytes()[8..]);
        }
        before_write(path);
        f.write_all(id.as_bytes())
    }
    pub fn doors_off(path: &Path) -> (bool, bool) {
        DIR.lock().unwrap().as_ref().filter(|(d, _, _)| path.starts_with(d)).map_or((false, false), |(_, _, rename)| (true, !rename))
    }
    pub fn before_write(path: &Path) {
        let ms = DIR.lock().unwrap().as_ref().filter(|(d, _, _)| path.starts_with(d)).map(|(_, ms, _)| *ms);
        if let Some(ms) = ms { std::thread::sleep(std::time::Duration::from_millis(ms)); } // wait: the rows' own knob, a write that lands at least ms late; their asserts hold for every interleaving
    }
}

/// Write the token a start generated into config.toml (board #234, ruling 234-3): through the
/// one door (`config_door::edit`: the file's lock, the file as it is now, an atomic 0600 write),
/// as a TOP-LEVEL key with `config_door::set_keys` (board #246), as `tmm setup` writes it. A file that already has a
/// top-level token is left byte-identical; a file that does not parse is not written (that start
/// runs on its own token, as before). Answers the token the FILE now holds, so a start that raced
/// another one runs on the token that was written. Before #234 the line was appended, which put it
/// inside a trailing `[table]` where nothing reads it, so every later start made a new token
/// (measured on main 5d87e245, #234 note 20).
fn save_token(token: &str) -> Result<Option<String>, String> {
    let path = dirs_next().join("config.toml");
    crate::config_door::edit(&path, |now| {
        let now = now.unwrap_or("");
        if validate_file(now).is_err() {
            return Ok((None, vec![]));
        }
        let doc: toml::Table = now.parse().map_err(|_| "not valid TOML".to_string())?;
        if let Some(t) = doc.get("token").and_then(|v| v.as_str()) {
            return Ok((Some(t.to_string()), vec![]));
        }
        // Inserted by the door in the file's own text, every existing byte kept (board #246).
        Ok((Some(token.to_string()), vec![("token", Some(token.into()))]))
    })
}

/// The token config.toml holds at its top level, READ and nothing else (validator #243 note 21: not the machine
/// id, never a write): what a refused TCP login rereads. Empty when the file is absent, unreadable or has none.
pub fn file_token() -> String {
    std::fs::read_to_string(config_path()).ok().and_then(|t| t.parse::<toml::Table>().ok()).and_then(|t| t.get("token")?.as_str().map(str::to_string)).unwrap_or_default()
}

/// A new generated token for `set_token` (a uuid v4, the form `token_is_short` never warns about).
pub fn new_token() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// `tmm gateway rotate-token` (board #243): `token` as config.toml's top-level token, through the one door;
/// every other byte of the file stays, the old value's own comment and spacing on its line included (validator
/// #243 note 11). A file that is absent, does not parse or has no top-level token is refused, written nothing:
/// there is nothing to rotate, and the command's only write is the value splice (ruling 243-7 (2)). The caller
/// made the token and prepared everything it prints BEFORE this write.
pub fn set_token(token: &str) -> Result<(), String> {
    let path = config_path();
    crate::config_door::edit(&path, |now| {
        let now = now.ok_or_else(|| format!("{} does not exist: run tmm setup first", path.display()))?;
        validate_file(now).map_err(|e| format!("{} does not parse ({e}): repair it first; nothing was written", path.display()))?;
        // The token's VALUE is replaced in the text itself, at the span the parser gives it: every other byte of
        // the file stays, the line's spacing, its comment and its line ending included (ruling 243-4 (C)).
        // The door applies it with config_door::set_keys, the one way a value is replaced (board #246).
        if now.parse::<toml::Table>().ok().and_then(|t| t.get("token").map(toml::Value::is_str)) != Some(true) {
            return Err(format!("{} has no token to replace: the gateway writes one at its first start, or run tmm setup; nothing was written", path.display()));
        }
        Ok(((), vec![("token", Some(token.into()))]))
    })
}

/// Tighten permissions on existing config.toml if we can. Safe to call on
/// every startup: no-op on non-unix; no-op if file absent; clamps to 0600
/// otherwise. This is a belt-and-braces measure for configs written by
/// older versions (pre-hardening) or by a manual edit that widened perms.
#[cfg(unix)]
pub fn harden_config_perms() {
    harden_path_0600(&config_path());
}
#[cfg(not(unix))]
pub fn harden_config_perms() {}

/// Clamp `path`'s mode to 0600 if any group/other bits are set. No-op on
/// non-unix. Extracted so it can be unit-tested without touching
/// `~/.config/tmux-mobile`.
#[cfg(unix)]
fn harden_path_0600(path: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(meta) = std::fs::metadata(path) {
        let mode = meta.permissions().mode() & 0o777;
        if mode & 0o077 != 0 {
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
    }
}
#[cfg(not(unix))]
#[allow(dead_code)]
fn harden_path_0600(_path: &std::path::Path) {}

#[cfg(all(test, unix))]
mod tests {

    /// Board #234 (ruling 234-3): the token a start generates is written as a TOP-LEVEL key
    /// through config.toml's door. Measured on main 5d87e245 (#234 note 20): appended after a
    /// trailing table it landed INSIDE the table, unread, and every later start ran on a new token.
    #[test]
    fn a_generated_token_is_a_top_level_key_and_stays_the_same() {
        let p = super::config_path();
        let at = |text: &str| { std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(&p, text).unwrap(); };
        let load = || super::Config::load_with(&|_| None).token;
        // (a) a trailing table, no token: two starts, the same token, the line before the table.
        at("port = 19881\n\n[mine]\nnote = \"keep\"\n");
        let a = load();
        assert_eq!(load(), a, "the second start runs on the first start's token");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), format!("port = 19881\ntoken = \"{a}\"\n\n[mine]\nnote = \"keep\"\n"));
        // A commented-out or in-table "token" no longer suppresses the insert.
        for text in ["# token = \"old\"\nport = 19882\n", "port = 19883\n[mine]\ntoken = \"in-table\"\n"] {
            at(text);
            let t = load();
            assert_eq!(load(), t, "{text:?}");
            let root: toml::Table = std::fs::read_to_string(&p).unwrap().parse().unwrap();
            assert_eq!(root.get("token").and_then(|v| v.as_str()), Some(t.as_str()), "{text:?}");
        }
        // (b) a file that does not parse: not written; each start runs on a token of its own, as before.
        at("port = 19884\nhost = \"127.0.0.1\n");
        let (x, y) = (load(), load());
        assert_ne!(x, y);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "port = 19884\nhost = \"127.0.0.1\n", "never written");
        // (c) a top-level token (both live gateways' shape): read, and the file byte-identical.
        let live = "# mine\nport = 9899\nhost = \"0.0.0.0\"\ntoken = \"t-top\"\n\n[mine]\nnote = \"keep\"\n";
        at(live);
        assert_eq!(load(), "t-top");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), live);
        // The environment's token: the file is not written, as before #234.
        at("port = 19885\n");
        assert_eq!(super::Config::load_with(&|k| (k == "TOKEN").then(|| "t-env".to_string())).token, "t-env");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "port = 19885\n");
        let _ = std::fs::remove_file(&p);
    }

    /// Board #243: `rotate-token`'s edit: a new uuid as the top-level token, every other byte of the file
    /// kept (comments, order, tables); an absent or unparseable file is refused and not written.
    #[test]
    fn set_token_changes_only_the_token_value() {
        let p = super::config_path();
        let at = |text: &str| { std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(&p, text).unwrap(); };
        at("# mine\nport = 9899\nhost = \"0.0.0.0\"\ntoken   =   \"hunter2\"   # my own, rotated below\n\n[mine]\nnote = \"keep\"\n");
        let t = super::new_token();
        super::set_token(&t).unwrap();
        assert!(t.len() == 36 && !crate::gateway::link::token_is_short(&t), "a generated uuid: {t}");
        // Validator #243 note 11: the line's own spacing and comment stay; only the value changes.
        assert_eq!(std::fs::read_to_string(&p).unwrap(), format!("# mine\nport = 9899\nhost = \"0.0.0.0\"\ntoken   =   \"{t}\"   # my own, rotated below\n\n[mine]\nnote = \"keep\"\n"));
        assert_ne!(super::new_token(), t, "each rotation a new token");
        // Ruling 243-7 (2): no top-level token → refused, the file byte-identical (validator #243 note 37's file:
        // CRLF endings and an unrelated table); a token only inside a table is not the top-level one.
        for none in ["port = 9899\r\nhost = \"0.0.0.0\"\r\n\r\n[mine]\r\nnote = \"keep\"\r\nother = 1\r\n", "port = 1\n[t]\ntoken = \"x\"\n"] {
            at(none);
            assert!(super::set_token("t-new").unwrap_err().contains("has no token to replace"), "{none:?}");
            assert_eq!(std::fs::read(&p).unwrap(), none.as_bytes(), "{none:?}");
        }
        // Ruling 243-4 (C): unusual spacing, the last line with no newline, CRLF: only the value's string changes.
        for (before, after) in [("port = 1\ntoken=\"old\"", "port = 1\ntoken=\"{t}\""), ("port = 1\r\ntoken = 'old' # mine\r\n", "port = 1\r\ntoken = \"{t}\" # mine\r\n"), ("port = 1\n\ttoken\t=\t\"old\"\t\n", "port = 1\n\ttoken\t=\t\"{t}\"\t\n")] {
            at(before);
            let t = super::new_token();
            super::set_token(&t).unwrap();
            assert_eq!(std::fs::read_to_string(&p).unwrap(), after.replace("{t}", &t), "{before:?}");
        }
        // Unparseable or absent: refused, nothing written.
        at("port = = 1\n");
        assert!(super::set_token("t").unwrap_err().contains("does not parse"));
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "port = = 1\n");
        std::fs::remove_file(&p).unwrap();
        assert!(super::set_token("t").unwrap_err().contains("does not exist"));
        assert!(!p.exists());
    }

    /// Board #178: the agent cap's door. Unset → 16; a whole number 1..=64
    /// from the file or the env (env wins); anything else → 16, never a 0
    /// that would refuse every hire.
    #[test]
    fn the_agent_cap_reads_env_over_file_and_falls_back_to_16() {
        let file = |t: &str| toml::from_str::<FileConfig>(t).unwrap().agent_cap;
        assert_eq!(agent_cap_from(None, None), 16, "unset");
        assert_eq!(agent_cap_from(None, file("agent_cap = 24").as_ref()), 24, "the file");
        assert_eq!(agent_cap_from(Some("12"), file("agent_cap = 24").as_ref()), 12, "env over file");
        assert_eq!(agent_cap_from(Some(" "), file("agent_cap = 24").as_ref()), 24, "a blank env is unset");
        assert_eq!(agent_cap_from(None, file("agent_cap = 1").as_ref()), 1);
        assert_eq!(agent_cap_from(None, file("agent_cap = 64").as_ref()), 64);
        for bad in ["agent_cap = 0", "agent_cap = -3", "agent_cap = 65", "agent_cap = 2.5", "agent_cap = \"many\"", "agent_cap = true"] {
            assert_eq!(agent_cap_from(None, file(bad).as_ref()), 16, "{bad}");
        }
        for bad in ["0", "x", "65", "-1", "8.0"] {
            assert_eq!(agent_cap_from(Some(bad), None), 16, "env {bad}");
        }
        // A wrong shape costs this key only: the rest of the file still loads.
        let text = "agent_cap = \"many\"\nport = 19879\n";
        assert!(validate_file(text).is_ok());
        assert_eq!(toml::from_str::<FileConfig>(text).unwrap().port, Some(19879));
    }

    /// Board #323: the service view reads config.toml ALONE (the environment
    /// is never consulted), and the read-only view creates nothing.
    #[test]
    fn the_service_view_ignores_the_environment_and_peeking_creates_nothing() {
        let env = |k: &str| match k { "PORT" => Some("1".to_string()), "HOST" => Some("9.9.9.9".to_string()), "TOKEN" => Some("from-env".to_string()), _ => None };
        let file = FileConfig { port: Some(19877), host: Some("127.0.0.1".into()), token: Some("from-file".into()), ..Default::default() };
        let svc = Config::from_parts(&|_| None, file.clone(), String::new(), "m".into());
        assert_eq!((svc.port, svc.host.as_str(), svc.token.as_str()), (19877, "127.0.0.1", "from-file"));
        let shell = Config::from_parts(&env, file, String::new(), "m".into());
        assert_eq!((shell.port, shell.host.as_str(), shell.token.as_str()), (1, "9.9.9.9", "from-env"), "an interactive load still honours overrides");
        // peek: nothing written where nothing existed; a file is read as is.
        let dir = dirs_next().join("peek-323");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = Config::peek_at(&dir);
        assert!(p.token.is_empty() && p.machine_id.is_empty());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "status never configures a machine");
        std::fs::write(dir.join("config.toml"), "port = 19878\ntoken = \"t\"\n").unwrap();
        std::fs::write(dir.join("machine_id"), "mid\n").unwrap();
        let p = Config::peek_at(&dir);
        assert_eq!((p.port, p.token.as_str(), p.machine_id.as_str()), (19878, "t", "mid"));
    }

    /// Board #99: the gateway and the entrypoint's `tmm` both start with no
    /// machine_id file (seen in the e2e smoke: gw-a's login said d3e6e2fa…,
    /// its file a8509150…). Every concurrent creator ends with the id the
    /// file holds.
    #[test]
    fn concurrent_creators_agree_on_the_id_the_file_holds() {
        for round in 0..40 {
            let dir = test_scratch(&format!("machine-id-race-{round}"));
            let go = std::sync::Arc::new(std::sync::Barrier::new(8));
            let ids: Vec<String> = (0..8)
                .map(|_| { let (d, g) = (dir.clone(), go.clone()); std::thread::spawn(move || { g.wait(); super::machine_id_at(&d).expect("an id") }) })
                .collect::<Vec<_>>().into_iter().map(|h| h.join().unwrap()).collect();
            let file = std::fs::read_to_string(dir.join("machine_id")).unwrap();
            assert!(!file.trim().is_empty(), "round {round}: the file holds an id");
            for id in &ids { assert_eq!(id, file.trim(), "round {round}: every creator uses the file's id ({ids:?})"); }
        }
    }

    /// Validator-2 note 4, orchestrator note 5: with no link and no rename
    /// (the exclusive-create door) and its write delayed, every concurrent
    /// creator still ends with the id the file holds; and a reader that
    /// finds an empty file written late takes the final id.
    #[test]
    fn the_exclusive_create_door_never_hands_out_an_incomplete_id() {
        // Rounds 0-9: neither link nor rename (the exclusive create, its write
        // delayed 120 ms); 10-19: no link, the no-replace rename (Linux).
        for round in 0..20 {
            let dir = test_scratch(&format!("machine-id-nolink-{round}"));
            *super::test_seam::DIR.lock().unwrap() = Some((dir.clone(), 120, round >= 10));
            let go = std::sync::Arc::new(std::sync::Barrier::new(8));
            let ids: Vec<String> = (0..8)
                .map(|_| { let (d, g) = (dir.clone(), go.clone()); std::thread::spawn(move || { g.wait(); super::machine_id_at(&d).expect("an id") }) })
                .collect::<Vec<_>>().into_iter().map(|h| h.join().unwrap()).collect();
            *super::test_seam::DIR.lock().unwrap() = None;
            let file = std::fs::read_to_string(dir.join("machine_id")).unwrap();
            assert!(uuid::Uuid::parse_str(file.trim()).is_ok(), "round {round}: a complete id: {file:?}");
            for id in &ids { assert_eq!(id, file.trim(), "round {round}: {ids:?}"); }
        }
        let dir = test_scratch("machine-id-late");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("machine_id"), "").unwrap();
        let late = uuid::Uuid::new_v4().to_string();
        let (d, l) = (dir.clone(), late.clone());
        // Written only once the reader has found the file empty: the order the row means is made.
        let writer = std::thread::spawn(move || {
            crate::test_wait::until("the reader found the file empty", std::time::Duration::from_secs(10), || super::test_seam::NOT_YET.lock().unwrap().contains(&d.join("machine_id")));
            std::fs::write(d.join("machine_id"), l).unwrap();
        });
        assert_eq!(super::machine_id_at(&dir), Ok(late), "an empty file is waited for, not adopted or replaced");
        writer.join().unwrap();
    }

    /// Round 2 (validator-2 note 9, orchestrator note 10): a create whose
    /// write lands only IN PART within the reader's 1 s is corruption. No
    /// reader takes the part as an id: it gets an error naming the file. A
    /// file that never becomes a uuid (hand-written junk, a dead writer) is
    /// the same error; a part completed within the second is the id.
    #[test]
    fn a_partial_or_non_uuid_machine_id_is_an_error_never_an_adopted_id() {
        // A split write: 8 bytes, then the rest 1.5 s later (past the deadline).
        let dir = test_scratch("machine-id-split");
        *super::test_seam::DIR.lock().unwrap() = Some((dir.clone(), 1500, false));
        super::test_seam::SPLIT.store(true, std::sync::atomic::Ordering::SeqCst);
        let go = std::sync::Arc::new(std::sync::Barrier::new(4));
        let got: Vec<Result<String, String>> = (0..4)
            .map(|_| { let (d, g) = (dir.clone(), go.clone()); std::thread::spawn(move || { g.wait(); super::machine_id_at(&d) }) })
            .collect::<Vec<_>>().into_iter().map(|h| h.join().unwrap()).collect();
        super::test_seam::SPLIT.store(false, std::sync::atomic::Ordering::SeqCst);
        *super::test_seam::DIR.lock().unwrap() = None;
        let file = std::fs::read_to_string(dir.join("machine_id")).unwrap();
        for r in &got {
            match r {
                Ok(id) => assert_eq!(id, file.trim(), "an id is only ever the complete one: {got:?}"),
                Err(e) => assert!(e.contains("machine_id") && e.contains("not a uuid"), "{e}"),
            }
        }
        assert!(got.iter().any(|r| r.is_err()), "a reader past the deadline errs: {got:?}");
        assert!(!got.iter().any(|r| r.as_ref().is_ok_and(|id| id.len() < 36)), "never the 8-byte part: {got:?}");
        // Junk that never becomes a uuid.
        let junk = test_scratch("machine-id-junk");
        std::fs::create_dir_all(&junk).unwrap();
        std::fs::write(junk.join("machine_id"), "eeac9f36").unwrap();
        let e = super::machine_id_at(&junk).expect_err("junk is not an id");
        assert!(e.contains(&junk.join("machine_id").display().to_string()), "the error names the file: {e}");
        assert_eq!(std::fs::read_to_string(junk.join("machine_id")).unwrap(), "eeac9f36", "and leaves it for a person to look at");
    }

    /// Round 3 (validator-2 note 14, orchestrator note 15): when no door can
    /// publish the id (the last one's write fails part-way, ENOSPC), or the
    /// private file cannot even be written, it is an error naming the file
    /// and the doors; no id is adopted, and nothing partial is left behind.
    #[test]
    #[cfg(unix)]
    fn a_failed_publication_is_an_error_and_no_id_is_adopted() {
        use std::os::unix::fs::PermissionsExt;
        let dir = test_scratch("machine-id-enospc");
        *super::test_seam::DIR.lock().unwrap() = Some((dir.clone(), 0, false));
        super::test_seam::FAIL_REST.store(true, std::sync::atomic::Ordering::SeqCst);
        let r = super::machine_id_at(&dir);
        super::test_seam::FAIL_REST.store(false, std::sync::atomic::Ordering::SeqCst);
        *super::test_seam::DIR.lock().unwrap() = None;
        let e = r.expect_err("no id when no door published one");
        assert!(e.contains("machine_id") && e.contains("hard link") && (cfg!(not(target_os = "linux")) || e.contains("no-replace rename")) && e.contains("exclusive create, write") && e.contains("nothing was started"), "{e}");
        assert!(!dir.join("machine_id").exists(), "the partial file is not left to stand as an id");
        assert_eq!(super::machine_id_at(&dir).map(|id| id.len()), Ok(36), "the next start, doors back, creates one");
        // The private file cannot be written: the directory refuses.
        let ro = test_scratch("machine-id-readonly");
        std::fs::create_dir_all(&ro).unwrap();
        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o500)).unwrap();
        let r = super::machine_id_at(&ro);
        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(r.as_ref().is_err_and(|e| e.contains("could not be created")), "{r:?}");
    }

    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static TEST_CTR: AtomicUsize = AtomicUsize::new(0);

    fn mkfile(mode: u32) -> std::path::PathBuf {
        let n = TEST_CTR.fetch_add(1, Ordering::Relaxed);
        let p = test_scratch(&format!("tmux_mobile_cfg_test_{n}"));
        std::fs::write(&p, b"token = \"x\"\n").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode)).unwrap();
        p
    }

    #[test]
    fn harden_tightens_0644_to_0600() {
        let p = mkfile(0o644);
        harden_path_0600(&p);
        let m = std::fs::metadata(&p).unwrap().permissions().mode() & 0o777;
        assert_eq!(m, 0o600, "expected 0600, got {:o}", m);
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn harden_leaves_0600_alone() {
        let p = mkfile(0o600);
        harden_path_0600(&p);
        let m = std::fs::metadata(&p).unwrap().permissions().mode() & 0o777;
        assert_eq!(m, 0o600);
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn a_dead_process_dir_is_reclaimed_and_a_live_one_kept() {
        let prefix = "tmm-reclaim-test";
        let mut dead = std::process::Command::new("true").spawn().unwrap();
        let dead_pid = dead.id();
        dead.wait().unwrap(); // exited and reaped: kill(pid, 0) says ESRCH
        let mut live = std::process::Command::new("sleep").arg("30").spawn().unwrap();
        // temp-dir: allow (this test is about fresh_process_dir's reclaim AT THE TOP of the temp dir)
        let tmp = std::env::temp_dir();
        let dead_dir = tmp.join(format!("{prefix}-{dead_pid}"));
        let live_dir = tmp.join(format!("{prefix}-{}", live.id()));
        let other = tmp.join(format!("{prefix}-notapid"));
        for d in [&dead_dir, &live_dir, &other] {
            std::fs::create_dir_all(d).unwrap();
        }
        let own = fresh_process_dir(prefix);
        assert_eq!(own, tmp.join(format!("{prefix}-{}", std::process::id())));
        assert!(own.is_dir() && std::fs::read_dir(&own).unwrap().next().is_none(), "own dir is fresh and empty");
        assert!(!dead_dir.exists(), "a dead process's dir is reclaimed");
        assert!(live_dir.exists(), "a live process's dir is never touched");
        assert!(other.exists(), "a non-pid suffix is not ours to judge");
        let _ = live.kill();
        let _ = live.wait();
        for d in [&own, &live_dir, &other] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// Which bytes of a Rust source are CODE: not inside a comment (line or
    /// nested block), a string, a raw string (any `#` count, `br` too) or a
    /// char literal. A `'` starts a char literal only as `'x'` or `'\…'`, so
    /// a lifetime or a label stays code. A minimal lexer, because the item
    /// boundaries below must not be fooled by a brace in a string (reviewer
    /// P1-A on 6766fc8c: `dsh.rs`'s MCP_ECHO raw string holds a column-0
    /// `}` that ended its test module early) and the crate has no Rust
    /// parser to borrow.
    fn code_mask(src: &str) -> Vec<bool> {
        let b = src.as_bytes();
        let mut code = vec![true; b.len()];
        let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
        let mut i = 0;
        let mut mark = |code: &mut Vec<bool>, from: usize, to: usize| for k in from..to.min(code.len()) { code[k] = false };
        while i < b.len() {
            let c = b[i];
            let prev = if i > 0 { b[i - 1] } else { b' ' };
            if c == b'/' && b.get(i + 1) == Some(&b'/') {
                let e = src[i..].find('\n').map_or(b.len(), |n| i + n);
                mark(&mut code, i, e);
                i = e;
            } else if c == b'/' && b.get(i + 1) == Some(&b'*') {
                let (mut depth, mut j) = (0usize, i);
                while j < b.len() {
                    if b[j] == b'/' && b.get(j + 1) == Some(&b'*') { depth += 1; j += 2; continue }
                    if b[j] == b'*' && b.get(j + 1) == Some(&b'/') { depth -= 1; j += 2; if depth == 0 { break } continue }
                    j += 1;
                }
                mark(&mut code, i, j);
                i = j;
            } else if c == b'r' && !ident(prev) || (c == b'r' && prev == b'b' && (i < 2 || !ident(b[i - 2]))) {
                let mut j = i + 1;
                while b.get(j) == Some(&b'#') { j += 1 }
                if b.get(j) == Some(&b'"') {
                    let close = format!("\"{}", "#".repeat(j - i - 1));
                    let e = src[j + 1..].find(&close).map_or(b.len(), |n| j + 1 + n + close.len());
                    mark(&mut code, i, e);
                    i = e;
                } else {
                    i += 1;
                }
            } else if c == b'"' {
                let mut j = i + 1;
                while j < b.len() && b[j] != b'"' { if b[j] == b'\\' { j += 1 } j += 1 }
                mark(&mut code, i, j + 1);
                i = j + 1;
            } else if c == b'\'' {
                let rest = &src[i + 1..];
                // `len`: where the closing quote is, counted from after the opening one.
                let len = if rest.starts_with('\\') {
                    rest.get(2..).and_then(|r| r.find('\'')).map(|n| n + 2)
                } else {
                    rest.chars().next().filter(|_| rest[rest.chars().next().map_or(0, char::len_utf8)..].starts_with('\'')).map(|ch| ch.len_utf8())
                };
                match len {
                    Some(n) => { mark(&mut code, i, i + n + 2); i += n + 2 }
                    None => i += 1, // a lifetime or a label: code
                }
            } else {
                i += 1;
            }
        }
        code
    }

    /// A cfg predicate that REQUIRES `test`: `test` itself, or an `all(…)`
    /// listing one at any position, nested `all` included. `any(test, …)`
    /// compiles in production when another arm holds, and `not(test)` is
    /// production, so neither counts (validator P2 on c6eab263).
    fn cfg_requires_test(pred: &str) -> bool {
        let pred = pred.trim();
        if pred == "test" { return true }
        let Some(list) = pred.strip_prefix("all").map(str::trim_start)
            .and_then(|r| r.strip_prefix('(')).and_then(|r| r.strip_suffix(')')) else { return false };
        let (mut depth, mut quoted, mut start) = (0i32, false, 0);
        let mut items = Vec::new();
        for (i, c) in list.char_indices() {
            match c {
                '"' => quoted = !quoted,
                '(' if !quoted => depth += 1,
                ')' if !quoted => depth -= 1,
                ',' if !quoted && depth == 0 => { items.push(&list[start..i]); start = i + 1 }
                _ => {}
            }
        }
        items.push(&list[start..]);
        items.into_iter().any(cfg_requires_test)
    }

    /// Every bare `temp_dir()` use in TEST code of one file: all of it for a
    /// `tests/` file (`whole`), else every item under a `#[cfg(…)]` attribute
    /// whose predicate requires `test` (`cfg_requires_test`), from the attribute to the brace that
    /// closes the item (or its `;`), braces counted in code only. Lines
    /// carrying `temp-dir: allow (<reason>)`, or under one, are skipped.
    fn bare_temp_uses(label: &str, text: &str, whole: bool) -> Vec<String> {
        // Built from pieces, so these lines are not hits themselves.
        let needle = concat!("temp_dir", "()");
        let marker = concat!("temp-dir: ", "allow (");
        let code = code_mask(text);
        let b = text.as_bytes();
        let line_of = |pos: usize| text[..pos].bytes().filter(|&c| c == b'\n').count();
        let lines: Vec<&str> = text.lines().collect();
        let mut inside = vec![whole; lines.len() + 1];
        if !whole {
            let mut at = 0;
            for (n, line) in text.split_inclusive('\n').enumerate() {
                let t = line.trim_start();
                let pos = at + (line.len() - t.len());
                at += line.len();
                let attr = t.strip_prefix("#[cfg(").is_some_and(|r| {
                    let mut depth = 1i32;
                    let close = r.find(|c| { depth += match c { '(' => 1, ')' => -1, _ => 0 }; depth == 0 });
                    close.is_some_and(|e| cfg_requires_test(&r[..e]))
                });
                if !attr || !code[pos] { continue }
                // The item after the attribute(s): its first code `{` or `;`
                // outside parentheses and brackets.
                let mut j = pos + t.find(']').map_or(0, |e| e + 1);
                let (mut nest, mut end) = (0i32, b.len());
                while j < b.len() {
                    if code[j] {
                        match b[j] {
                            b'(' | b'[' => nest += 1,
                            b')' | b']' => nest -= 1,
                            b';' if nest == 0 => { end = j; break }
                            b'{' if nest == 0 => {
                                let mut depth = 0i32;
                                let mut k = j;
                                while k < b.len() {
                                    if code[k] { if b[k] == b'{' { depth += 1 } else if b[k] == b'}' { depth -= 1; if depth == 0 { break } } }
                                    k += 1;
                                }
                                end = k;
                                break;
                            }
                            _ => {}
                        }
                    }
                    j += 1;
                }
                for k in n..=line_of(end.min(b.len().saturating_sub(1))) { if k < inside.len() { inside[k] = true } }
            }
        }
        let mut bare = Vec::new();
        let mut at = 0;
        for (n, line) in lines.iter().enumerate() {
            let allowed = line.contains(marker) || (n > 0 && lines[n - 1].contains(marker));
            let hit = line.match_indices(needle).any(|(off, _)| code[at + off]);
            if inside[n] && hit && !allowed { bare.push(format!("{label}:{}: {}", n + 1, line.trim_start())) }
            at += line.len() + 1;
        }
        bare
    }

    /// Board #500: test code takes its temp space from `fresh_process_dir` or
    /// `test_scratch`, never a bare `temp_dir()` — a bare join left ~180
    /// per-test directories in the temp dir on every full run. Test code is
    /// every `tests/` file and, in `src/`, every item whose cfg requires
    /// `test` (`bare_temp_uses`). A site whose LOCATION is the point
    /// carries `temp-dir: allow (<reason>)` on its line or the line above;
    /// production code is not looked at.
    #[test]
    fn test_code_takes_temp_space_from_the_one_mechanism() {
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut files = Vec::new();
        let mut walk = vec![manifest.join("src"), manifest.join("tests")];
        while let Some(dir) = walk.pop() {
            for e in std::fs::read_dir(&dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() { walk.push(p) } else if p.extension().is_some_and(|x| x == "rs") { files.push(p) }
            }
        }
        let mut bare = Vec::new();
        for f in &files {
            let text = std::fs::read_to_string(f).unwrap();
            let label = f.strip_prefix(manifest).unwrap().display().to_string();
            bare.extend(bare_temp_uses(&label, &text, f.starts_with(manifest.join("tests"))));
        }
        assert!(bare.is_empty(), "test code uses the bare temp dir; take config::test_scratch or fresh_process_dir instead: {bare:#?}");
    }

    /// The guard's boundaries on the shapes that fooled or could fool it
    /// (reviewer P1-A on 6766fc8c).
    #[test]
    fn the_temp_dir_guard_finds_test_items_by_code_braces_only() {
        let t = concat!("temp_dir", "()");
        let allow = concat!("temp-dir: ", "allow (why)");
        // A raw string whose text has a column-0 `}` (the dsh.rs MCP_ECHO
        // shape): the module goes on after it, and a call after it is caught.
        let raw = format!("fn prod() {{}}\n#[cfg(test)]\nmod tests {{\n    const JS: &str = r#\"function f() {{\n}}\n\"#;\n    fn later() {{ let _ = std::env::{t}; }}\n}}\n");
        assert_eq!(bare_temp_uses("raw", &raw, false).len(), 1, "{raw}");
        // A production call after the real end of a test item is not caught.
        let after = format!("#[cfg(test)]\nfn helper() {{ let _ = 1; }}\nfn prod() {{ let _ = std::env::{t}; }}\n");
        assert!(bare_temp_uses("after", &after, false).is_empty(), "{after}");
        // A one-statement item ends at its `;`.
        let stmt = format!("#[cfg(test)]\nuse std::path::{{Path, PathBuf}};\nfn prod() {{ let _ = std::env::{t}; }}\n");
        assert!(bare_temp_uses("stmt", &stmt, false).is_empty(), "{stmt}");
        // A char literal brace and a lifetime do not move the boundary.
        let chars = format!("#[cfg(test)]\nmod t {{\n    fn f<'a>(x: &'a str) -> char {{ let _ = x; '}}' }}\n    fn g() {{ let _ = std::env::{t}; }}\n}}\n");
        assert_eq!(bare_temp_uses("chars", &chars, false).len(), 1, "{chars}");
        // A lone lifetime is code, so a call after it and before a real char
        // literal is still seen (read as a char literal, the lifetime would
        // hide everything up to that next quote).
        let lifetime = format!("#[cfg(test)]\nmod t {{\n    fn f(x: &'static str) {{ let _ = x; }}\n    fn g() {{ let _ = std::env::{t}; }}\n    fn h() -> char {{ 'z' }}\n}}\n");
        assert_eq!(bare_temp_uses("lifetime", &lifetime, false).len(), 1, "{lifetime}");
        // Braces in comments and strings, then a call: still inside.
        let text = format!("#[cfg(all(test, unix))]\nmod t {{\n    // }}\n    /* }} /* }} */ */\n    const S: &str = \"}}\";\n    fn g() {{ let _ = std::env::{t}; }}\n}}\n");
        assert_eq!(bare_temp_uses("text", &text, false).len(), 1, "{text}");
        // The named allow still works, on the line or the line above.
        let allowed = format!("#[cfg(test)]\nmod t {{\n    // {allow}\n    fn g() {{ let _ = std::env::{t}; }}\n}}\n");
        assert!(bare_temp_uses("allowed", &allowed, false).is_empty(), "{allowed}");
        // A tests/ file is test code all through.
        assert_eq!(bare_temp_uses("it", &format!("fn g() {{ let _ = std::env::{t}; }}\n"), true).len(), 1);
    }

    /// An item is test code when its cfg REQUIRES test, wherever `test` sits
    /// in an `all(…)`; `any(test, …)` and `not(test)` are not test code
    /// (validator P2 on c6eab263: `all(unix, test)` escaped a prefix match).
    #[test]
    fn the_temp_dir_guard_reads_test_code_from_the_cfg_predicate() {
        let t = concat!("temp_dir", "()");
        let item = |cfg: &str| format!("#[cfg({cfg})]\nmod m {{\n    fn g() {{ let _ = std::env::{t}; }}\n}}\n");
        for cfg in ["test", "all(test, unix)", "all(unix, test)", "all(unix, all(feature = \"a,b\", test))"] {
            assert_eq!(bare_temp_uses(cfg, &item(cfg), false).len(), 1, "{cfg} requires test");
        }
        for cfg in ["any(test, feature = \"x\")", "not(test)", "all(unix, not(test))", "unix", "all(unix, tests)"] {
            assert!(bare_temp_uses(cfg, &item(cfg), false).is_empty(), "{cfg} does not require test");
        }
    }

    #[test]
    fn harden_on_missing_file_is_noop() {
        let p = test_scratch("tmux_mobile_cfg_test_nonexistent");
        let _ = std::fs::remove_file(&p);
        harden_path_0600(&p); // must not panic
    }

    #[test]
    fn empty_optional_env_value_disables_file_fallback() {
        let fallback = Some("configured.pem".to_string());
        assert_eq!(
            optional_env_override(Some(String::new()), fallback.clone()),
            None
        );
        assert_eq!(optional_env_override(None, fallback.clone()), fallback);
        assert_eq!(
            optional_env_override(Some("override.pem".to_string()), None),
            Some("override.pem".to_string()),
        );
    }
}

/// Bookmarks: read/write ~/.config/tmux-mobile/bookmarks.json
fn bookmarks_path() -> std::path::PathBuf {
    dirs_next().join("bookmarks.json")
}

pub fn get_bookmarks() -> Vec<String> {
    std::fs::read_to_string(bookmarks_path())
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
        .unwrap_or_default()
}

pub fn save_bookmarks(bookmarks: &[String]) -> Result<(), String> {
    let dir = dirs_next();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string(bookmarks).map_err(|e| e.to_string())?;
    std::fs::write(bookmarks_path(), json).map_err(|e| e.to_string())
}

/// User preferences: synced key-value store at ~/.config/tmux-mobile/prefs.json
fn prefs_path() -> std::path::PathBuf {
    dirs_next().join("prefs.json")
}

pub fn get_prefs() -> serde_json::Value {
    std::fs::read_to_string(prefs_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(serde_json::json!({}))
}

pub fn set_prefs(key: &str, value: serde_json::Value) -> Result<(), String> {
    let dir = dirs_next();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut prefs: serde_json::Map<String, serde_json::Value> = std::fs::read_to_string(prefs_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    prefs.insert(key.to_string(), value);
    let json = serde_json::to_string_pretty(&prefs).map_err(|e| e.to_string())?;
    std::fs::write(prefs_path(), json).map_err(|e| e.to_string())
}

/// Tauri command: return config for frontend auto-fill
pub fn get_config_json() -> serde_json::Value {
    let cfg = Config::load();
    serde_json::json!({
        "host": cfg.host,
        "port": cfg.port,
        "token": cfg.token,
        "tmux_socket": cfg.tmux_socket,
        // The desktop app's first address (board #323): the same rule the
        // gateway probe dials, so bind address, IPv6 and TLS agree.
        "url": cfg.local_url(),
    })
}

/// Per-session "last opened in TeamMux" timestamp store.
/// Persisted to ~/.config/tmux-mobile/session_usage.json as a name → unix-seconds map.
/// Used by the Sessions page to sort recently-used sessions to the top.
fn session_usage_path() -> std::path::PathBuf {
    dirs_next().join("session_usage.json")
}

pub fn get_session_usage() -> std::collections::HashMap<String, u64> {
    std::fs::read_to_string(session_usage_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn touch_session(name: &str) -> Result<(), String> {
    let dir = dirs_next();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut map = get_session_usage();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    map.insert(name.to_string(), now);
    let json = serde_json::to_string(&map).map_err(|e| e.to_string())?;
    std::fs::write(session_usage_path(), json).map_err(|e| e.to_string())
}


#[cfg(test)]
mod restore_switch_tests {
    use super::restore_switch;
    use std::io::{Error, ErrorKind};
    /// Round 4 review P1-D: the default is ON only for a valid config without
    /// the key (or no file at all); a file that cannot be read or parsed is
    /// OFF, never "the default", so a person's `false` survives a torn file.
    /// Board #441: `trusted_proxies` is read loosely, so a wrong shape turns
    /// only that key off; the rest of the file (the token) still loads.
    #[test]
    fn trusted_proxies_is_off_unless_a_list_of_addresses_and_never_breaks_the_file() {
        use crate::server::client_ip::TrustedProxies;
        use super::{Config, FileConfig};
        let read = |toml_text: &str| {
            let file: FileConfig = toml::from_str(toml_text).expect("the file still parses");
            Config::from_parts(&|_| None, file, String::new(), "m".into())
        };
        assert_eq!(read("token = \"t\"").trusted_proxies, TrustedProxies::Off);
        assert_eq!(read("token = \"t\"\ntrusted_proxies = []").trusted_proxies, TrustedProxies::Off);
        let on = read("token = \"t\"\ntrusted_proxies = [\"127.0.0.1/32\", \"::1\"]");
        assert!(matches!(on.trusted_proxies, TrustedProxies::On(ref c) if c.len() == 2));
        let wrong = read("token = \"t\"\ntrusted_proxies = \"127.0.0.1\"");
        assert_eq!(wrong.trusted_proxies, TrustedProxies::Ignored("not a list of addresses".into()));
        assert_eq!(wrong.token, "t", "the rest of the file loads");
        assert_eq!(read("token = \"t\"\ntrusted_proxies = [1]").trusted_proxies, TrustedProxies::Ignored("entry 1 is not a string".into()));
        assert_eq!(read("token = \"t\"\ntrusted_proxies = [\"127.0.0.1\", \"localhost\"]").trusted_proxies, TrustedProxies::Ignored("entry 2 is not an IP address or CIDR".into()));
    }

    #[test]
    fn the_restore_switch_is_on_by_default_and_off_when_the_config_cannot_be_read() {
        let p = std::path::Path::new("/c/config.toml");
        assert_eq!(restore_switch(p, Err(Error::from(ErrorKind::NotFound))), Ok(true), "no file: the default");
        assert_eq!(restore_switch(p, Ok("port = 1\n".into())), Ok(true), "valid, no key: the default");
        assert_eq!(restore_switch(p, Ok("restore_on_start = true\n".into())), Ok(true));
        assert_eq!(restore_switch(p, Ok("restore_on_start = false\n".into())), Ok(false));
        let torn = restore_switch(p, Ok("restore_on_start = false\nport = \"".into()));
        assert!(torn.as_ref().is_err_and(|e| e.contains("cannot be parsed")), "{torn:?}");
        // A torn token line: OFF, located, and the token never printed.
        let leak = restore_switch(p, Ok("token = \"SENTINEL_SECRET\nrestore_on_start = false\n".into()));
        let msg = leak.as_ref().err().cloned().unwrap_or_default();
        assert!(msg.contains("cannot be parsed") && msg.contains("line "), "{msg}");
        assert!(!msg.contains("SENTINEL") && !msg.contains("token ="), "the diagnostic must not quote the file: {msg}");
        let denied = restore_switch(p, Err(Error::from(ErrorKind::PermissionDenied)));
        assert!(denied.as_ref().is_err_and(|e| e.contains("cannot be read")), "{denied:?}");
    }

    /// Validator N3: the wrapper the start reads applies the rule — a torn
    /// config.toml in this process's config dir is OFF, a valid one without
    /// the key ON. The file before is restored (the dir is shared per
    /// process).
    #[test]
    fn restore_on_start_is_off_for_a_torn_config_toml() {
        struct Back(std::path::PathBuf, Option<String>);
        impl Drop for Back {
            fn drop(&mut self) {
                match &self.1 {
                    Some(t) => std::fs::write(&self.0, t).unwrap(),
                    None => {
                        let _ = std::fs::remove_file(&self.0);
                    }
                }
            }
        }
        let path = super::config_path();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let _back = Back(path.clone(), std::fs::read_to_string(&path).ok());
        std::fs::write(&path, "restore_on_start = false\nport = \"").unwrap();
        assert!(!super::restore_on_start(), "a torn file is off");
        std::fs::write(&path, "port = 1\n").unwrap();
        assert!(super::restore_on_start(), "control: a valid file without the key is on");
    }
}

#[cfg(test)]
mod engine_tests {
    use super::normalize_engine;
    /// Board #207: the kiro engine door has two positions; anything else is the default, V3 since board #226 (the
    /// engine of NEW agents; an existing agent keeps its own declared one).
    #[test]
    fn engine_door_is_v2_or_v3() {
        assert_eq!(normalize_engine(""), "v3", "unset: V3 for new agents (board #226)");
        assert_eq!(normalize_engine("v2"), "v2");
        assert_eq!(normalize_engine(" v3 "), "v3");
        assert_eq!(normalize_engine("v1"), "v3", "v1 is not offered: the default");
        assert_eq!(normalize_engine("kas"), "v3");
    }
}

/// Board #472, B1: the table that chooses the configuration root, on real directories.
#[cfg(test)]
mod root_choice_tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn base(tag: &str) -> PathBuf {
        let b = test_scratch(&format!("tmm-root-{tag}"));
        let _ = std::fs::remove_dir_all(&b);
        std::fs::create_dir_all(&b).unwrap();
        b
    }

    fn listing(dir: &std::path::Path) -> Vec<String> {
        let mut out = Vec::new();
        fn walk(d: &std::path::Path, out: &mut Vec<String>) {
            let mut es: Vec<_> = std::fs::read_dir(d).unwrap().flatten().collect();
            es.sort_by_key(|e| e.file_name());
            for e in es {
                let m = std::fs::symlink_metadata(e.path()).unwrap();
                out.push(format!("{} {}", e.path().display(), if m.file_type().is_symlink() { "link" } else if m.is_dir() { "dir" } else { "file" }));
                if m.is_dir() { walk(&e.path(), out); }
            }
        }
        walk(dir, &mut out);
        out
    }

    #[test]
    fn the_rows_of_the_table() {
        let b = base("rows");
        assert_eq!(resolve_root(&b).unwrap(), b.join("teammux"), "neither exists: a fresh install is teammux");
        std::fs::create_dir(b.join("tmux-mobile")).unwrap();
        assert_eq!(resolve_root(&b).unwrap(), b.join("tmux-mobile"), "only the old one: it stays the root");
        std::fs::remove_dir(b.join("tmux-mobile")).unwrap();
        std::fs::create_dir(b.join("teammux")).unwrap();
        assert_eq!(resolve_root(&b).unwrap(), b.join("teammux"), "only the new one");
    }

    #[test]
    fn two_names_for_the_same_place_choose_teammux_and_keep_the_base_as_the_parent() {
        let b = base("same");
        let ext = base("same-ext").join("disk/state");
        std::fs::create_dir_all(&ext).unwrap();
        symlink(&ext, b.join("teammux")).unwrap();
        symlink(&ext, b.join("tmux-mobile")).unwrap();
        let root = resolve_root(&b).unwrap();
        assert_eq!(root, b.join("teammux"));
        assert_eq!(root.parent().unwrap(), b, "the parent is the base as given, never the disk the links lead to");
        // the other direction: the new name is a link to the old directory
        let c = base("same-alias");
        std::fs::create_dir(c.join("tmux-mobile")).unwrap();
        symlink(c.join("tmux-mobile"), c.join("teammux")).unwrap();
        assert_eq!(resolve_root(&c).unwrap(), c.join("teammux"));
    }

    #[test]
    fn two_different_places_refuse_whichever_side_is_empty_and_write_nothing() {
        for (tag, new_full, old_full) in [("ee", false, false), ("ef", false, true), ("fe", true, false), ("ff", true, true)] {
            let b = base(tag);
            std::fs::create_dir(b.join("teammux")).unwrap();
            std::fs::create_dir(b.join("tmux-mobile")).unwrap();
            if new_full { std::fs::write(b.join("teammux/config.toml"), "token = \"n\"").unwrap(); }
            if old_full { std::fs::write(b.join("tmux-mobile/config.toml"), "token = \"o\"").unwrap(); }
            let before = listing(&b);
            let why = resolve_root(&b).unwrap_err();
            assert!(why.contains("Two configuration directories exist") && why.contains("Nothing was changed"), "{tag}: {why}");
            assert!(why.contains(&b.join("teammux").display().to_string()) && why.contains(&b.join("tmux-mobile").display().to_string()), "both paths named: {why}");
            assert_eq!(listing(&b), before, "{tag}: nothing created, renamed, linked or deleted");
        }
    }

    #[test]
    fn a_name_that_cannot_be_read_as_a_directory_refuses_and_is_never_absent() {
        let looped = base("loop");
        symlink(looped.join("teammux"), looped.join("teammux")).unwrap();
        assert!(resolve_root(&looped).unwrap_err().contains("cannot be followed"));
        let dangling = base("dangling");
        symlink(dangling.join("nowhere"), dangling.join("tmux-mobile")).unwrap();
        assert!(resolve_root(&dangling).unwrap_err().contains("cannot be followed"), "a dangling link is not 'absent'");
        let file = base("file");
        std::fs::write(file.join("teammux"), "x").unwrap();
        assert!(resolve_root(&file).unwrap_err().contains("not a directory"));
        // The other name is checked even when the first is absent or fine.
        let both = base("second");
        std::fs::create_dir(both.join("teammux")).unwrap();
        std::fs::write(both.join("tmux-mobile"), "x").unwrap();
        assert!(resolve_root(&both).is_err(), "an unreadable second name refuses too");
        // Permission denied while looking is an error, not 'absent' (skipped as root, which can look anywhere).
        if crate::safe_fs::euid() != 0 {
            use std::os::unix::fs::PermissionsExt;
            let locked = base("locked");
            std::fs::create_dir(locked.join("inner")).unwrap();
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
            let r = resolve_root(&locked.join("inner"));
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).unwrap();
            assert!(r.unwrap_err().contains("cannot examine"), "permission denied is not NotFound");
        }
    }
}
