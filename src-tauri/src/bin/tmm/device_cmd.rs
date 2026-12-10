//! tmm as a paired device (board #250): `tmm setup --pair <link> [--replace]`, and the device road of
//! an explicit-TCP call (rulings 250-1 (a), 250-3 (i)). The roads themselves are the library's
//! `gateway::device_road`; this file only words them and maps them to tmm's exit codes.
use serde_json::Value;
use tmux_mobile::gateway::{device_file, device_road};

use super::{fail, Flags, EXIT_AUTH, EXIT_ERR, EXIT_NET, EXIT_NOT_FOUND, EXIT_USAGE};

/// The road an explicit-TCP call takes, from the ONE lookup: `None` = the token road (only when no
/// key file exists for that address); `Some` = this call's whole outcome on the device road, or the
/// refusal of a present but unusable key file. Never both: nothing here falls back to the token.
pub(super) async fn by_key(server: &str, method: &str, params: Value, need: Option<&str>, sent: Option<&std::cell::Cell<bool>>) -> Option<Result<Value, (i32, String)>> {
    let held = match device_file::lookup(&tmux_mobile::config::config_dir(), server) {
        device_file::Lookup::Absent => return None,
        device_file::Lookup::Refused(why) => return Some(Err((EXIT_AUTH, why))),
        device_file::Lookup::Key(h) => h,
    };
    // Conservative: from here the call may reach the gateway, so a caller never repeats it.
    if let Some(sent) = sent {
        sent.set(true);
    }
    Some(match device_road::call(&held, method, params, need, super::CONNECT_TIMEOUT, super::reply_timeout(method)).await {
        Ok(reply) => super::reply_of(reply),
        Err(device_road::Failed::Net(m)) => Err((EXIT_NET, m)),
        Err(device_road::Failed::Auth(m)) => Err((EXIT_AUTH, m)),
        Err(device_road::Failed::Missing(cap)) => Err((EXIT_NOT_FOUND, super::cap_refusal(&cap))),
    })
}

/// `tmm setup --pair - | <link> [--replace]`: `-` reads the link from stdin (one line; from a terminal
/// with echo off, through the same guard `tmm agent backends set` reads a secret with), so the link is
/// in no process's arguments (leader's handoff check on #250).
pub(super) async fn setup_pair(flags: &Flags) {
    let given = flags.get("pair").cloned().flatten().unwrap_or_else(|| fail(EXIT_USAGE, "setup --pair needs the link 'tmm gateway pair' printed on the gateway's host: tmm setup --pair - (then paste it)"));
    let link = if given == "-" { link_from_stdin() } else { given };
    if flags.contains_key("host") {
        fail(EXIT_USAGE, "setup --pair and --host are two commands: run them one at a time");
    }
    let replace = flags.contains_key("replace");
    // tmm starts no process here: the link reaches no other process's arguments.
    match device_road::pair(&tmux_mobile::config::config_dir(), &link, replace, std::time::Duration::from_secs(10)).await {
        Ok(p) => {
            println!("✓ paired with {} as device {}: tmm --server {} now logs in with this machine's device key", p.address, p.device, p.address);
            if !p.durable {
                println!("paired and installed; the key file could not be made durable (its directory's sync failed): a crash soon may lose it, and then pair again");
            }
            match p.old.as_deref() {
                Some("") => println!("the device this tmm held before is still enrolled on {} until it is revoked or idles out (30 days): on its host, find it with tmm gateway devices and revoke it", p.address),
                Some(old) => println!("the device {old} this tmm held before is still enrolled on {} until it is revoked or idles out (30 days): on its host run tmm gateway devices revoke {old}", p.address),
                None => {}
            }
        }
        Err(e) => fail(EXIT_ERR, &format!("setup --pair: {e}")),
    }
}

/// One line from stdin: the pairing link. From a terminal only once echo is confirmed off.
fn link_from_stdin() -> String {
    use std::io::{BufRead, IsTerminal};
    let stdin = std::io::stdin();
    let read = || {
        let mut line = String::new();
        stdin.lock().read_line(&mut line).map(|_| line)
    };
    let line = match super::backends_cmd::read_guarded(stdin.is_terminal(), super::backends_cmd::Quiet::start, || eprint!("the pairing link (not shown): "), read) {
        Ok(Ok(line)) => line,
        Ok(Err(_)) => fail(EXIT_USAGE, "setup --pair: the link could not be read from stdin. Nothing was paired."),
        Err(()) => fail(EXIT_USAGE, "setup --pair: echo could not be turned off on this terminal, so the link is not read from it (it would be shown). Pipe it instead. Nothing was paired."),
    };
    let link = line.trim().to_string();
    if link.is_empty() {
        fail(EXIT_USAGE, "setup --pair -: no link on stdin. Nothing was paired.");
    }
    link
}
