//! `tmm setup` (board #323), `--host <addr> [--replace]` (board #216), moved out of tmm.rs to make room, and
//! `--pair <link> [--replace]` (board #250, `device_cmd`).
use super::{fail, Flags, EXIT_ERR, EXIT_USAGE};

/// `tmm setup` (board #323), and `--host <addr> [--replace]` (board #216): the listen address with no question,
/// for an installing agent.
pub(super) async fn cmd_setup(flags: &Flags) {
    // Board #250: `--pair <link> [--replace]` makes this machine's tmm a paired device.
    #[cfg(unix)]
    if flags.contains_key("pair") {
        return super::device_cmd::setup_pair(flags).await;
    }
    if let Some(host) = flags.get("host").cloned() {
        let host = host.unwrap_or_else(|| fail(EXIT_USAGE, "setup --host needs an address: tmm setup --host 127.0.0.1"));
        match tmux_mobile::gateway::setup::run_host(&host, flags.contains_key("replace")) {
            Ok(true) => return,
            Ok(false) => std::process::exit(EXIT_ERR),
            Err(e) => fail(EXIT_ERR, &format!("setup: {e}")),
        }
    }
    if flags.contains_key("replace") {
        fail(EXIT_USAGE, "setup --replace goes with --host or --pair: tmm setup --host 127.0.0.1 --replace");
    }
    match tmux_mobile::gateway::setup::run_interactive() {
        Ok(tmux_mobile::gateway::setup::FirstRun::Cancelled) => std::process::exit(EXIT_ERR),
        Ok(_) => {}
        Err(e) => fail(EXIT_ERR, &format!("setup: {e}")),
    }
}
