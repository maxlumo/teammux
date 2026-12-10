//! `tmm gateway pair` and `tmm gateway devices …` (board #237, S3b of #218; design note 7 § I and
//! ruling 237-1 on #237): THIS machine's gateway, through its local socket only (the host's tmm is
//! the admin of decision 8; nothing here goes over TCP).
use serde_json::{json, Value};

use super::{fail, Ctx, Flags, Local, EXIT_ERR, EXIT_NET, EXIT_USAGE};

/// The usage line of the devices verbs.
pub(super) const USAGE: &str = "gateway devices [--output json] | gateway devices revoke <id> [--with-admitted] | gateway devices revoke --all [--yes] | gateway devices admin <id> on|off | gateway devices dismiss";

/// One call on this machine's gateway over its local socket, needing cap `devices`.
async fn local_rpc(method: &str, params: Value) -> Result<Value, (i32, String)> {
    let cfg = tmux_mobile::config::Config::peek_service();
    let config_dir = tmux_mobile::config::config_dir();
    let socket = super::socket_for(false, std::env::var_os("TMM_SOCKET"), &config_dir)
        .map_err(|e| (EXIT_USAGE, e))?
        .ok_or_else(|| (EXIT_USAGE, "the devices are managed through the gateway's local socket, and TMM_SOCKET is set empty".to_string()))?;
    let ctx = Ctx {
        server: String::new(),
        socket: Some(socket.clone()),
        endpoint: super::own_endpoint(cfg.port, &config_dir),
        token: String::new(),
        project: None,
        agent: None,
        json: false,
    };
    let deadline = tokio::time::Instant::now() + super::CONNECT_TIMEOUT;
    let stream = match super::local_connect(&socket, deadline).await {
        Local::Ready(s) => s,
        Local::Absent => return Err((EXIT_NET, format!("no gateway answers on this machine's local socket {}: start it (tmm gateway start)", socket.display()))),
        Local::Refused(why) => return Err((EXIT_NET, why)),
    };
    let (ws, _) = tokio::time::timeout_at(deadline, tokio_tungstenite::client_async("ws://localhost/", stream))
        .await
        .map_err(|_| (EXIT_NET, format!("the local socket {} did not finish the handshake in time", socket.display())))?
        .map_err(|e| (EXIT_NET, format!("the local socket {} refused the handshake: {e}", socket.display())))?;
    super::session(ws, &ctx, method, params, Some("devices"), Some(&ctx.endpoint), None).await
}

async fn call(what: &str, method: &str, params: Value) -> Value {
    local_rpc(method, params).await.unwrap_or_else(|(code, msg)| fail(code, &format!("{what}: {msg}")))
}

/// `tmm gateway pair [--name <n>] [--admin] [--address <url>]`: a pairing code minted on the
/// gateway, its link (and QR for one address) printed ONCE, to a terminal only.
pub(super) async fn pair(flags: &Flags) {
    use std::io::IsTerminal;
    use tmux_mobile::gateway::link;
    // Everything that can refuse here refuses BEFORE the gateway mints anything.
    if !std::io::stdout().is_terminal() {
        fail(EXIT_ERR, "gateway pair: the link carries a pairing code, so it is printed only to a terminal: run it in one. Nothing was minted.");
    }
    let name = flags.get("name").cloned().flatten().unwrap_or_default();
    let name = tmux_mobile::server::devices::valid_name(&name).unwrap_or_else(|e| fail(EXIT_USAGE, &format!("gateway pair: {e}. Nothing was minted.")));
    let cfg = tmux_mobile::config::Config::peek_service();
    let tls = cfg.tls_cert.is_some() && cfg.tls_key.is_some();
    let given = flags.get("address").cloned().flatten();
    let addresses = link::addresses(given.as_deref(), &cfg.host, cfg.port, tls, &link::ipv4s()).unwrap_or_else(|e| fail(EXIT_USAGE, &format!("gateway pair: {e}. Nothing was minted.")));
    let socket = cfg.tmux_socket.clone().unwrap_or_default();
    // A link of the right shape for every address is checked with a stand-in code first, so a
    // refused one mints nothing.
    let probe: Option<Vec<String>> = addresses.iter().map(|a| link::pairing_link(a, "c", "k", &socket)).collect();
    if probe.is_none() {
        fail(EXIT_USAGE, "gateway pair: no link can be made for that address. Nothing was minted.");
    }
    let r = call("gateway pair", "devices_pair", json!({ "name": name, "admin": flags.contains_key("admin") })).await;
    let (Some(code), Some(sk), Some(expires)) = (r["code"].as_str(), r["sk"].as_str(), r["expires_at"].as_i64()) else {
        fail(EXIT_ERR, "gateway pair: the gateway's answer is not a pairing code");
    };
    let links: Vec<String> = addresses.iter().filter_map(|a| link::pairing_link(a, code, sk, &socket)).collect();
    let until = chrono::DateTime::from_timestamp(expires, 0).map(|t| t.with_timezone(&chrono::Local).format("%H:%M").to_string()).unwrap_or_default();
    println!("✓ a pairing code for \"{name}\"{}: it works ONCE, until {until} (10 minutes).", if flags.contains_key("admin") { ", as an admin device" } else { "" });
    println!();
    for l in &links {
        println!("{l}");
        if links.len() == 1 {
            match link::qr_lines(l) {
                Ok(qr) => qr.iter().for_each(|line| println!("{line}")),
                Err(e) => println!("(no QR: {e})"),
            }
        }
        println!();
    }
    if links.len() > 1 {
        println!("One link per address of this machine; give --address <url> for the one your devices use, and its QR.");
    }
    println!("Open the link on the device to pair (on another machine's tmm: tmm setup --pair <link>). A gateway restart drops an unused code.");
}

/// `tmm gateway devices …`.
pub(super) async fn devices(rest: &[String], flags: &Flags) {
    let json_out = flags.get("output").cloned().flatten().as_deref() == Some("json");
    let verb = rest.first().map(String::as_str).unwrap_or("");
    let args = rest.get(1..).unwrap_or_default();
    let switch_only = |allowed: &[&str]| {
        for f in ["with-admitted", "all", "yes", "output"] {
            if flags.contains_key(f) && !allowed.contains(&f) {
                fail(EXIT_USAGE, &format!("gateway devices {verb}: --{f} does not go with it: {USAGE}"));
            }
        }
    };
    match verb {
        "" => {
            switch_only(&["output"]);
            let r = call("gateway devices", "devices_list", json!({})).await;
            if json_out {
                println!("{r}");
            } else {
                print!("{}", list_text(&r, now_secs()));
            }
        }
        "revoke" => {
            switch_only(&["with-admitted", "all", "yes"]);
            let all = flags.contains_key("all");
            let params = match (args, all) {
                ([], false) => fail(EXIT_USAGE, &format!("gateway devices revoke needs a device id, or --all: {USAGE}")),
                ([_, ..], true) => fail(EXIT_USAGE, "gateway devices revoke: a device id or --all, not both"),
                ([], true) if flags.contains_key("with-admitted") => fail(EXIT_USAGE, "gateway devices revoke: --all already takes every device; --with-admitted goes with an id"),
                ([], true) => {
                    if !flags.contains_key("yes") && !confirmed("Revoke EVERY device and replace the signing key K? Every device must pair again. [y/N] ") {
                        fail(EXIT_ERR, "gateway devices revoke --all: not confirmed (on no terminal, give --yes). Nothing was revoked.");
                    }
                    json!({ "all": true })
                }
                ([id], false) => json!({ "id": id, "with_admitted": flags.contains_key("with-admitted") }),
                (_, false) => fail(EXIT_USAGE, "gateway devices revoke takes one device id"),
            };
            let r = call("gateway devices revoke", "devices_revoke", params).await;
            let ids: Vec<&str> = r["revoked"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
            if ids.is_empty() {
                println!("no device was live: nothing revoked");
            } else {
                println!("✓ revoked {}: their live connections ended", ids.join(", "));
            }
            if r["url_key_replaced"] == true {
                println!("The signing key K was replaced in config.toml. It takes effect at the gateway's next start: links signed before now stay valid until the restart, at most 4 h, and no device can pair until then.");
                restart_offer();
            } else if let Some(why) = r["url_key_error"].as_str() {
                // Ruling 237-3 (2): the revoke happened; only K did not change. A partial result.
                fail(EXIT_ERR, &format!("gateway devices revoke --all: the devices ARE revoked and their connections ended, but the signing key K was NOT replaced ({why}), so links signed before now stay valid until they expire (at most 4 h). Fix config.toml, then run tmm gateway devices revoke --all again (it revokes nothing more and replaces K)."));
            }
        }
        "admin" => {
            switch_only(&[]);
            let (id, on) = match args {
                [id, w] if w == "on" => (id, true),
                [id, w] if w == "off" => (id, false),
                _ => fail(EXIT_USAGE, "gateway devices admin <id> on|off"),
            };
            call("gateway devices admin", "devices_admin", json!({ "id": id, "admin": on })).await;
            println!("✓ {id} is {}", if on { "an admin device: it may admit and revoke devices" } else { "no longer an admin device" });
        }
        "dismiss" => {
            switch_only(&[]);
            if !args.is_empty() {
                fail(EXIT_USAGE, "gateway devices dismiss takes no argument");
            }
            let list = call("gateway devices dismiss", "devices_list", json!({})).await;
            let Some(top) = list["notices"].as_array().and_then(|n| n.first()).and_then(|n| n["id"].as_i64()) else {
                println!("no device notice to dismiss");
                return;
            };
            let r = call("gateway devices dismiss", "devices_dismiss", json!({ "upto": top })).await;
            println!("✓ dismissed {} device notice(s); they stay in tmm gateway devices", r["dismissed"].as_i64().unwrap_or(0));
        }
        other => fail(EXIT_USAGE, &format!("gateway devices {other}: {USAGE}")),
    }
}

fn now_secs() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn confirmed(question: &str) -> bool {
    use std::io::{BufRead, IsTerminal, Write};
    if !std::io::stdin().is_terminal() {
        return false;
    }
    print!("{question}");
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    let _ = std::io::stdin().lock().read_line(&mut answer);
    matches!(answer.trim(), "y" | "Y" | "yes")
}

/// Decision 4: the restart is offered, as rotate-token offers it.
fn restart_offer() {
    if !confirmed("Restart the gateway now so the new K takes effect? [y/N] ") {
        println!("not restarted (tmm gateway restart when you are ready).");
        return;
    }
    let mac = cfg!(target_os = "macos");
    let name = std::env::var("TMM_GATEWAY_SERVICE").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| (if mac { tmux_mobile::gateway::service::LABEL } else { tmux_mobile::gateway::service::UNIT }).to_string());
    match tmux_mobile::gateway::service::Sys::real().and_then(|sys| tmux_mobile::gateway::service::restart(&sys, &name)) {
        Ok(pid) => println!("✓ {name} restarted (pid {pid}): the new K is in effect."),
        Err(e) => fail(EXIT_ERR, &format!("gateway devices revoke --all: K was written, but the restart failed: {e}. Restart it yourself (tmm gateway restart).")),
    }
}

fn when(t: i64) -> String {
    chrono::DateTime::from_timestamp(t, 0).map(|t| t.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string()).unwrap_or_else(|| "?".into())
}

/// The list as text: one line per device (every `how = token` row marked), then the notices.
pub(super) fn list_text(r: &Value, _now: i64) -> String {
    let mut out = String::new();
    let devices = r["devices"].as_array().cloned().unwrap_or_default();
    let name_of = |id: &str| devices.iter().find(|d| d["id"] == id).and_then(|d| d["name"].as_str()).map(str::to_string);
    if devices.is_empty() {
        out.push_str("no device is paired (tmm gateway pair makes a link for one)\n");
    }
    for d in &devices {
        let state = d["state"].as_str().unwrap_or("?");
        let state = match d["why"].as_str() {
            Some(why) if state == "revoked" => format!("revoked ({why})"),
            _ => state.to_string(),
        };
        let by = match d["admitted_by"].as_str().unwrap_or("?") {
            "host" => "the host".to_string(),
            "token" => "the token".to_string(),
            id => name_of(id).map(|n| format!("{n} ({id})")).unwrap_or_else(|| id.to_string()),
        };
        out.push_str(&format!(
            "{}  {}  {}{}{}  admitted by {} {}  last login {}\n",
            d["id"].as_str().unwrap_or("?"),
            d["name"].as_str().unwrap_or("?"),
            state,
            if d["admin"] == true { "  admin" } else { "" },
            if d["how"] == "token" { "  [enrolled by the token]" } else { "" },
            by,
            when(d["admitted_at"].as_i64().unwrap_or(0)),
            when(d["last_seen"].as_i64().unwrap_or(0)),
        ));
    }
    let notices: Vec<&Value> = r["notices"].as_array().map(|n| n.iter().filter(|n| n["dismissed_at"].is_null()).collect()).unwrap_or_default();
    if !notices.is_empty() {
        out.push_str("\nnotices (tmm gateway devices dismiss):\n");
        for n in notices {
            let device = n["device"].as_str().map(|id| name_of(id).map(|nm| format!("{nm} ({id})")).unwrap_or_else(|| id.to_string()));
            let who = match n["by"].as_str() {
                Some("host") => "the host".to_string(),
                Some("token") => "the token".to_string(),
                Some(id) => name_of(id).unwrap_or_else(|| id.to_string()),
                None => String::new(),
            };
            let what = match (n["kind"].as_str().unwrap_or(""), device) {
                ("enrolled", Some(d)) => format!("{d} was added by {who}"),
                ("reuse", Some(d)) => format!("{d} was revoked: its key was used out of turn"),
                ("revoked", Some(d)) => format!("{d} was revoked by {who}"),
                ("revoked", None) => format!("every device was revoked by {who}"),
                ("key_changed", _) => "this gateway's key is not the one its devices were paired to; pairing is stopped".to_string(),
                (k, _) => k.to_string(),
            };
            out.push_str(&format!("  {}  {what}\n", when(n["at"].as_i64().unwrap_or(0))));
        }
    }
    out
}
