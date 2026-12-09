//! `tmm setup` (board #323) and `--host <addr> [--replace]` (board #216), moved out of tmm.rs to make room.
use super::{fail, Flags, EXIT_ERR, EXIT_USAGE};

/// `tmm setup` (board #323), and `--host <addr> [--replace]` (board #216): the listen address with no question,
/// for an installing agent.
pub(super) fn cmd_setup(flags: &Flags) {
    if let Some(host) = flags.get("host").cloned() {
        let host = host.unwrap_or_else(|| fail(EXIT_USAGE, "setup --host needs an address: tmm setup --host 127.0.0.1"));
        match tmux_mobile::gateway::setup::run_host(&host, flags.contains_key("replace")) {
            Ok(true) => return,
            Ok(false) => std::process::exit(EXIT_ERR),
            Err(e) => fail(EXIT_ERR, &format!("setup: {e}")),
        }
    }
    if flags.contains_key("replace") {
        fail(EXIT_USAGE, "setup --replace goes with --host: tmm setup --host 127.0.0.1 --replace");
    }
    match tmux_mobile::gateway::setup::run_interactive() {
        Ok(tmux_mobile::gateway::setup::FirstRun::Cancelled) => std::process::exit(EXIT_ERR),
        Ok(_) => {}
        Err(e) => fail(EXIT_ERR, &format!("setup: {e}")),
    }
}
