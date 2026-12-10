//! `tmm gateway rotate-key` (board #234), moved out of tmm.rs to make room (board #243).
use super::{fail, EXIT_ERR, EXIT_USAGE};

pub(super) fn rotate_key() {
    // Board #234: a new static key S through config.toml's one editing door; K and every other
    // byte stay, and no key is printed.
    match tmux_mobile::server::keys::rotate_static() {
        Ok(()) => println!("✓ the gateway's static key was replaced in {}. It takes effect at the gateway's next start (tmm gateway restart). Once devices are paired, every device must pair again.", tmux_mobile::config::config_file().display()),
        Err(e) => fail(EXIT_ERR, &format!("gateway rotate-key: {e}")),
    }
}

/// `tmm gateway rotate-token [--address <url>]` (board #243, ruling 243-1): a new login token in
/// config.toml, the link and QR that carry it printed FIRST, what the rotation does to who is
/// connected, then the restart on the person's yes. Refused, with nothing written, when TOKEN is set
/// in this environment (that gateway runs on TOKEN, not the file) and when stdout is not a terminal
/// (the link carries the login; an agent's transcript goes to its model provider).
pub(super) async fn rotate_token(name: &str, flags: &super::Flags) {
    use std::io::{BufRead, IsTerminal, Write};
    use tmux_mobile::gateway::link;
    if std::env::var_os("TOKEN").is_some() {
        fail(EXIT_ERR, "gateway rotate-token: TOKEN is set in this environment, and a gateway started from it runs on TOKEN, not on config.toml: rotate it where TOKEN is set, or unset it. Nothing was written.");
    }
    if !std::io::stdout().is_terminal() {
        fail(EXIT_ERR, "gateway rotate-token: the new link carries the login, so it is printed only to a terminal: run it in one. Nothing was written.");
    }
    let cfg = tmux_mobile::config::Config::peek_service();
    let tls = cfg.tls_cert.is_some() && cfg.tls_key.is_some();
    let given = flags.get("address").cloned().flatten();
    let addresses = link::addresses(given.as_deref(), &cfg.host, cfg.port, tls, &link::ipv4s()).unwrap_or_else(|e| fail(EXIT_USAGE, &format!("gateway rotate-token: {e}. Nothing was written.")));
    // Everything printed is prepared BEFORE the write (validator #243 note 11): a link for every address, and
    // the QR of a single one; one that cannot be made refuses with nothing written.
    let token = tmux_mobile::config::new_token();
    let socket = cfg.tmux_socket.clone().unwrap_or_default();
    let links: Vec<String> = addresses.iter().map(|a| link::connection_link(a, &token, &socket)).collect::<Option<_>>()
        .unwrap_or_else(|| fail(EXIT_USAGE, "gateway rotate-token: no link can be made for that address. Nothing was written."));
    let qr = match links.as_slice() {
        [one] => Some(link::qr_lines(one).unwrap_or_else(|e| fail(EXIT_USAGE, &format!("gateway rotate-token: {e}; give a shorter --address. Nothing was written.")))),
        _ => None,
    };
    tmux_mobile::config::set_token(&token).unwrap_or_else(|e| fail(EXIT_ERR, &format!("gateway rotate-token: {e}")));
    println!("✓ a new login token is in {}.", tmux_mobile::config::config_file().display());
    println!();
    for l in &links {
        println!("{l}");
        qr.iter().flatten().for_each(|line| println!("{line}"));
        println!();
    }
    if addresses.len() > 1 {
        println!("One link per address of this machine; give --address <url> for the one your devices use, and its QR.");
    }
    println!("Every device that used the old token must scan this link once (Add server › Scan, or open the link).");
    println!("At the restart: every app and browser is logged out until it scans the new link; tmm on this machine");
    println!("(its local socket) goes on working; a tmm that reaches this gateway over TCP rereads config.toml once.");
    println!("The way back, if the link was not scanned: run tmm gateway rotate-token again for a new link, or put a token");
    println!("of your own in config.toml before the restart.");
    print!("Restart the gateway now so it takes the new token? [y/N] ");
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    if std::io::stdin().is_terminal() {
        let _ = std::io::stdin().lock().read_line(&mut answer);
    } else {
        println!();
    }
    if !matches!(answer.trim(), "y" | "Y" | "yes") {
        println!("not restarted: the gateway keeps the old token until its next start (tmm gateway restart).");
        return;
    }
    let n = name.to_string();
    let r = tokio::task::spawn_blocking(move || tmux_mobile::gateway::service::Sys::real().and_then(|sys| tmux_mobile::gateway::service::restart(&sys, &n)))
        .await.unwrap_or_else(|e| Err(e.to_string()));
    match r {
        Ok(pid) => println!("✓ {name} restarted (pid {pid}): it now takes the new token."),
        Err(e) => fail(EXIT_ERR, &format!("gateway rotate-token: the token was written, but the restart failed: {e}. Restart it yourself (tmm gateway restart, or stop and start the gateway you run).")),
    }
}
