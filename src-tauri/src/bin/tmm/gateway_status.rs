//! `tmm gateway`'s status text and its lines, moved out of tmm.rs unchanged (board #234: room for
//! the gateway's keys line; a file over 2,000 lines does not grow).
use serde_json::Value;

pub(super) fn done_words(done: &tmux_mobile::gateway::service::Done) -> String {
    use tmux_mobile::gateway::service::Done;
    match done {
        Done::Installed(pid) => format!("installed and answering (pid {pid})"),
        Done::AlreadyRunning(pid) => format!("already installed and answering (pid {pid})"),
        Done::Started(pid) => format!("installed; started and answering (pid {pid})"),
        Done::Updated(pid) => format!("updated, restarted and answering (pid {pid})"),
        Done::Protected(pid) => format!("now KillMode={} and OOMPolicy={} in effect, applied in place — nothing was restarted (pid {pid})", tmux_mobile::gateway::service::KILL_MODE, tmux_mobile::gateway::service::OOM_POLICY),
        Done::ProtectedWithoutOom(pid) => format!("now KillMode={} in effect, applied in place — nothing was restarted (pid {pid}); the running systemd does not report OOMPolicy (before v243), so an OOM kill inside the service's cgroup still stops the gateway", tmux_mobile::gateway::service::KILL_MODE),
        Done::Replaced { pid, backup } => format!("replaced and answering (pid {pid}); the previous file is kept at {}", backup.display()),
    }
}

/// The service state and the local probe's verdict — read-only (nothing is
/// created); true when OUR gateway answers.
pub(super) fn print_status(sys: &tmux_mobile::gateway::service::Sys, name: &str, show_token: bool) -> bool {
    use tmux_mobile::gateway::{probe, service};
    let cfg = tmux_mobile::config::Config::peek_service();
    let (installed, pid) = service::state(sys, name);
    let svc = match (&installed, pid) {
        (Ok(true), Some(p)) => format!("installed, running (pid {p})"),
        (Ok(true), None) => "installed, not running".into(),
        (Ok(false), _) => "not installed".into(),
        (Err(e), _) => e.clone(),
    };
    let verdict = (sys.probe)();
    // Board #243 (ruling 243-3): our own gateway still on the token from before a rotation is not "occupied".
    let previous = matches!(verdict, probe::Verdict::Occupied(_)).then(|| {
        tokio::runtime::Builder::new_current_thread().enable_all().build().ok().and_then(|rt| rt.block_on(probe::previous_token_owner(&cfg, &verdict)))
    }).flatten();
    let rotated = previous.is_some();
    let verdict = previous.unwrap_or(verdict);
    let answer = match &verdict {
        probe::Verdict::Ours { url, .. } => format!("answering at {url} (this machine)"),
        probe::Verdict::Occupied(why) => format!("occupied — {why}"),
        probe::Verdict::None => "not running (nothing listens on the port)".into(),
    };
    println!("service   {name}: {svc}");
    if rotated {
        println!("token     the gateway running here is this machine's and still runs on the token from before config.toml's: tmm gateway restart applies the file's");
    }
    if let Some(w) = service::protection_warning(sys, name) {
        eprintln!("warning   {w}");
    }
    if let Some(v) = service::oom_view(sys, name) {
        println!("oom       {}", v.shown);
        if let Some(w) = v.warning {
            eprintln!("warning   {w}");
        }
    }
    println!("gateway   {answer}");
    if let probe::Verdict::Ours { build, lockout, .. } = &verdict {
        println!("build     {}", build_line(build.as_ref(), &tmux_mobile::build_info::Build::ours()));
        println!("lockout   {}", lockout_line(lockout.as_ref(), &cfg.trusted_proxies.describe()));
    }
    println!("listen    {}", probe::listen_line(&cfg, &verdict));
    println!("config    {}", tmux_mobile::config::config_dir().display());
    // Board #234 (rulings 234-1 (1), 234-2 (1)): one line only when the RUNNING gateway does not
    // run on config.toml's keys (its own answer, as `listen`), or, with none of ours answering,
    // when the file cannot hold them; never a key, never a quote of the file.
    let running = match &verdict { probe::Verdict::Ours { keys, .. } => keys.as_deref(), _ => None };
    let parses = std::fs::read_to_string(tmux_mobile::config::config_file()).map_or(true, |t| tmux_mobile::config::validate_file(&t).is_ok());
    if let Some(line) = keys_line(running, tmux_mobile::server::keys::persisted_state(), parses) {
        println!("keys      {line}");
    }
    if tmux_mobile::config::root_is_legacy() {
        println!("          (this install predates the rename to Teammux and keeps its directory; a fresh one uses teammux)");
    }
    // Board #243 (ruling 243-1 (3)): a token neither generated nor at least 32 characters long is named
    // short; never shown. The token the FILE holds (or TOKEN's, when set here).
    if !cfg.token.is_empty() && tmux_mobile::gateway::link::token_is_short(&cfg.token) {
        println!("token     short (not a generated one, under 32 characters): tmm gateway rotate-token makes a new one");
    }
    let token = if cfg.token.is_empty() { " (none yet — run tmm setup or tmm gateway)".to_string() }
        else if show_token { format!(" {}", cfg.token) } else { " (tmm gateway status --show-token)".into() };
    println!("connect   from the app: the address of this machine, port {}, and the token{token}", cfg.port);
    matches!(verdict, probe::Verdict::Ours { .. })
}

/// `tmm gateway status`'s keys line (board #234): the RUNNING gateway's state when one of ours
/// answers with it (`file`, `this_start`, `changed`, ruling 234-2 (1)); else the file's (a gateway
/// not running, older than #234, or one status could not log into). `None` when nothing needs
/// saying. A `changed` line says what a restart will do, from what the file holds NOW (ruling
/// 234-4 (3)). `parses`: config.toml parses (or does not exist); when it does not, the FILE's line
/// says that a start's login token is its own too (ruling 234-4 (4): status cannot log into such a
/// gateway, so the file's line is the one a person sees).
pub(super) fn keys_line(running: Option<&str>, file: tmux_mobile::server::keys::Persisted, parses: bool) -> Option<&'static str> {
    use tmux_mobile::server::keys::Persisted;
    match (running, file) {
        (Some("file"), _) => None,
        (Some("this_start"), _) => Some("this start only: config.toml could not hold the gateway's keys, so this gateway runs on keys of its own and its download and upload links end at its next restart"),
        (Some("changed"), Persisted::Yes) => Some("changed: config.toml's keys are no longer the ones this gateway runs on (repaired, rotated or remade since it started); a restart uses the file's keys (tmm gateway restart)"),
        (Some("changed"), Persisted::NotYet) => Some("changed: config.toml no longer holds the keys this gateway runs on; a restart makes new keys and writes them there, and links signed before it end"),
        (Some("changed"), Persisted::No) => Some("changed: config.toml can no longer hold the keys this gateway runs on (a key is malformed or the file does not parse); a restart runs on keys of its own until the file is repaired"),
        (_, Persisted::Yes) => None,
        (_, Persisted::NotYet) => Some("config.toml has none yet: the gateway makes them at its next start"),
        (_, Persisted::No) if !parses => Some("config.toml does not parse: a gateway started on it runs on keys of its own each start, and on a login token of its own too (unless TOKEN is set in the gateway's environment), so clients must be given the token again after each restart until the file is repaired"),
        (_, Persisted::No) => Some("config.toml cannot hold them (a key is malformed or the file cannot be read): a gateway started on it runs on keys of its own each start"),
    }
}

/// The running gateway's build, as `tmm gateway status` prints it: its own
/// words (an older gateway sends none), and — when it is not the build of this
/// `tmm` — which one this is, because that mismatch is the stale-gateway tell
/// (board #368).
pub(super) fn build_line(gateway: Option<&tmux_mobile::build_info::Build>, ours: &tmux_mobile::build_info::Build) -> String {
    match gateway {
        None => "unknown (this gateway predates build identity)".into(),
        Some(g) if g.commit == ours.commit && g.version == ours.version => g.line(),
        Some(g) => format!("{} — this tmm is {}", g.line(), ours.line()),
    }
}

/// How the RUNNING gateway keys its auth lockout (board #441), from its own
/// login answer — never inferred from config.toml, which may be newer than
/// the process. A config that says otherwise is named as waiting for a
/// restart.
pub(super) fn lockout_line(running: Option<&Value>, configured: &Value) -> String {
    let say = |v: &Value| -> String {
        let proxies = v.get("trusted_proxies").and_then(|p| p.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default();
        match (v.get("keyed_by").and_then(|k| k.as_str()), v.get("ignored").and_then(|i| i.as_str())) {
            (Some("x-forwarded-for"), _) => format!("keyed by X-Forwarded-For behind {proxies}"),
            (Some("peer"), Some(why)) => format!("keyed by the TCP peer (trusted_proxies ignored: {why})"),
            (Some("peer"), None) => "keyed by the TCP peer".into(),
            _ => "unknown".into(),
        }
    };
    let Some(running) = running else { return "unknown (this gateway predates board #441)".into() };
    let now = say(running);
    if running == configured { now } else { format!("{now} — config.toml says {}; tmm gateway restart applies it", say(configured)) }
}

#[cfg(test)]
mod tests {
    use super::keys_line;
    use tmux_mobile::server::keys::Persisted;

    /// Board #234 (ruling 234-1 (1)): the status says the keys only when they are not persisted.
    #[test]
    fn the_keys_line_says_the_running_gateways_state_and_else_the_files() {
        const THIS: &str = "this start only: config.toml could not hold the gateway's keys, so this gateway runs on keys of its own and its download and upload links end at its next restart";
        let all = || [Persisted::Yes, Persisted::NotYet, Persisted::No];
        for file in all() {
            assert_eq!(keys_line(Some("file"), file, true), None, "the running gateway's answer wins over the file");
        }
        for file in all() {
            assert_eq!(keys_line(Some("this_start"), file, true), Some(THIS));
        }
        // Ruling 234-4 (3): a changed line says what a restart will do, from what the file holds now.
        assert_eq!(keys_line(Some("changed"), Persisted::Yes, true), Some("changed: config.toml's keys are no longer the ones this gateway runs on (repaired, rotated or remade since it started); a restart uses the file's keys (tmm gateway restart)"));
        assert_eq!(keys_line(Some("changed"), Persisted::NotYet, true), Some("changed: config.toml no longer holds the keys this gateway runs on; a restart makes new keys and writes them there, and links signed before it end"));
        assert_eq!(keys_line(Some("changed"), Persisted::No, true), Some("changed: config.toml can no longer hold the keys this gateway runs on (a key is malformed or the file does not parse); a restart runs on keys of its own until the file is repaired"));
        // No answer of ours: the file's line; ruling 234-4 (4): the token sentence is on it when the file does not parse.
        assert_eq!(keys_line(None, Persisted::Yes, true), None);
        assert_eq!(keys_line(None, Persisted::NotYet, true), Some("config.toml has none yet: the gateway makes them at its next start"));
        assert_eq!(keys_line(None, Persisted::No, false), Some("config.toml does not parse: a gateway started on it runs on keys of its own each start, and on a login token of its own too (unless TOKEN is set in the gateway's environment), so clients must be given the token again after each restart until the file is repaired"));
        assert_eq!(keys_line(None, Persisted::No, true), Some("config.toml cannot hold them (a key is malformed or the file cannot be read): a gateway started on it runs on keys of its own each start"));
        assert_eq!(keys_line(Some("a word from the future"), Persisted::Yes, true), None, "an unknown word falls back to the file");
    }

}
