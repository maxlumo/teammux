//! Is OUR gateway already answering on this machine? (board #323)
//!
//! A real loopback login with this machine's own token, compared on machine
//! id — the server's existing auth, so no unauthenticated method is added.
//! Three verdicts, and only `None` (the connection was refused: nothing is
//! listening) lets a caller start a server:
//!
//! - `Ours` — the login succeeded and the machine id is ours.
//! - `Occupied` — something answers but cannot be proven ours: not a
//!   WebSocket, the token is refused, another machine's id, a TLS failure
//!   (including a certificate that does not name the loopback address), or
//!   no answer within the deadline. Never treated as free.
//! - `None` — connection refused.
//!
//! A config with NO token never logs in (board #503): nothing can be ours,
//! and an empty-token proof is a bad credential that spends the per-IP
//! lockout of whatever listens. Its port is checked by a bind instead,
//! (socket2, no SO_REUSEADDR, never listened on, inside DEADLINE), which
//! opens no connection: free is `None`, taken or undecidable `Occupied`.
//!
//! The address and scheme come from the effective `Config`: a wildcard bind
//! (`0.0.0.0` / `::`) is reached on the matching loopback, a specific address
//! on itself; `wss` when a TLS certificate is configured, trusting exactly
//! that certificate (a self-signed gateway proves itself) and checking it
//! against the address dialled.

use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;

use crate::config::Config;

pub const DEADLINE: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// `build` is the gateway's own, from its login answer; None for a
    /// gateway older than board #368, which sends none. `lockout` is how
    /// that process keys its auth lockout (board #441), None before #441.
    /// `listen` is the address its listener bound (board #222), None before #222.
    /// `keys` is the running gateway's keys STATE (`file`, `this_start`, `changed`; board #234), None before #234.
    Ours { machine_id: String, url: String, build: Option<crate::build_info::Build>, lockout: Option<serde_json::Value>, listen: Option<serde_json::Value>, keys: Option<String> },
    Occupied(String),
    None,
}

/// Where a local client reaches the gateway `cfg` describes (the one rule:
/// `Config::local_url`, which the desktop app's first address uses too).
pub fn local_url(cfg: &Config) -> String {
    cfg.local_url()
}

/// The pure verdict over a DECRYPTED login answer (tested without a socket).
/// Peer text never reaches the reason.
pub(crate) fn judge(answer: &serde_json::Value, our_machine: &str, url: &str) -> Verdict {
    let r = answer.get("result");
    if r.and_then(|r| r.get("authenticated")).and_then(|v| v.as_bool()) != Some(true) {
        return Verdict::Occupied(format!("{url} answered, but not as a TeamMux gateway"));
    }
    let id = r.and_then(|r| r.get("machine_id")).and_then(|v| v.as_str()).unwrap_or("");
    if id == our_machine && !id.is_empty() {
        Verdict::Ours { machine_id: id.to_string(), url: url.to_string(), build: r.and_then(crate::build_info::parse), lockout: r.and_then(|r| r.get("lockout")).cloned(), listen: r.and_then(|r| r.get("listen")).cloned(), keys: r.and_then(|r| r.get("keys")).and_then(|v| v.as_str()).map(str::to_string) }
    } else {
        Verdict::Occupied(format!("{url} is another machine's gateway"))
    }
}

/// `host:port` in the one spelling `tmm gateway status` and INSTALL.md use: IPv6 in brackets (`[::1]:9899`).
fn spell(host: &str, port: u64) -> String {
    let host = host.trim_matches(['[', ']']);
    if host.contains(':') { format!("[{host}]:{port}") } else { format!("{host}:{port}") }
}

/// The `listen` line of `tmm gateway status` (board #222) for `cfg` and the probe's `verdict`.
pub fn listen_line(cfg: &Config, verdict: &Verdict) -> String {
    let running = match verdict { Verdict::Ours { listen, .. } => listen.as_ref(), _ => None };
    listen_text(&cfg.host, cfg.port, cfg.tls_cert.is_some() && cfg.tls_key.is_some(), running)
}

/// The line itself, pure: the address the RUNNING gateway of ours says its listener bound (`running`, from its login
/// answer), never inferred from config.toml, which may be newer than the process or overridden at its start. The
/// first word is always the address in effect where it is known. A different address names both; the causes only as
/// possibilities, and the remedy only where it is true (rulings 222-1 (2), 222-2 (2): `tmm gateway restart` restarts
/// the SERVICE, which reads the file alone); a file host that is a NAME states both sides and no cause (222-2 (4)). No
/// answer, or one from a gateway older than #222, gives the configured address, said to be that.
fn listen_text(cfg_host: &str, cfg_port: u16, cfg_tls: bool, running: Option<&serde_json::Value>) -> String {
    let tls = |t: bool| if t { " (TLS)" } else { "" };
    let configured = format!("{}{}", spell(cfg_host, cfg_port.into()), tls(cfg_tls));
    let bound = running.and_then(|r| Some((r.get("host")?.as_str()?.parse::<std::net::IpAddr>().ok()?, r.get("port")?.as_u64()?, r.get("tls")?.as_bool()?)));
    let Some((ip, port, on)) = bound else { return format!("{configured} (configured; no running gateway of ours said where it listens)") };
    let now = format!("{}{}", spell(&ip.to_string(), port), tls(on));
    let file_ip = cfg_host.trim_matches(['[', ']']).parse::<std::net::IpAddr>().ok();
    if file_ip == Some(ip) && u64::from(cfg_port) == port && cfg_tls == on {
        return now;
    }
    if file_ip.is_none() {
        return format!("{now} \u{2014} the address this gateway bound; config.toml says {configured}");
    }
    format!("{now} \u{2014} the address this gateway bound; config.toml says {configured} (the file may have changed after it started, or HOST, PORT or TLS may have been set when it started); a start that reads only the file binds the file's address: the service by tmm gateway restart, a gateway started by hand by stopping it and starting it without those variables")
}

/// The socket address the last TCP probe of a url connected to (`attempt`), so the status compares with what
/// was REACHED, not with config.toml's text (a name like `localhost` is already resolved there).
static REACHED: std::sync::Mutex<Option<(String, std::net::SocketAddr)>> = std::sync::Mutex::new(None);

/// Board #243 (rulings 243-3, 243-6 (2)): after `rotate-token` without a restart, the file's token is refused by
/// the gateway that runs here on the previous one. DERIVED, not guessed: only when the probe's TCP login with the
/// file's token was refused (`verdict` is that exact refusal for `cfg`'s address), the probe kept the address it
/// reached, AND the gateway on this config's LOCAL socket (which admits by uid since #243, so no token is sent)
/// gives this machine's id, the same TLS, and a `listen` holding that address. Else None: today's line.
pub async fn previous_token_owner(cfg: &Config, verdict: &Verdict) -> Option<Verdict> {
    let url = local_url(cfg);
    if !matches!(verdict, Verdict::Occupied(why) if *why == Refusal::TokenRefused.say(&url)) {
        return None;
    }
    let reached = REACHED.lock().unwrap_or_else(|e| e.into_inner()).clone().filter(|(u, _)| *u == url).map(|(_, at)| at)?;
    let path = crate::server::local_socket_path(&crate::config::config_dir());
    let answer = tokio::time::timeout(DEADLINE, async {
        use futures_util::{SinkExt, StreamExt};
        let stream = tokio::net::UnixStream::connect(&path).await.ok()?;
        let (mut ws, _) = tokio_tungstenite::client_async("ws://localhost/", stream).await.ok()?;
        let _greeting = ws.next().await?;
        ws.send(tokio_tungstenite::tungstenite::Message::Text(r#"{"id":1,"method":"auth","params":{}}"#.into())).await.ok()?;
        let reply = ws.next().await?.ok()?;
        let _ = ws.close(None).await;
        serde_json::from_str::<serde_json::Value>(reply.to_text().ok()?).ok()
    }).await.ok().flatten()?;
    previous_token_judge(&answer, &cfg.machine_id, &url, reached, url.starts_with("wss://"))
}

/// The pure half of `previous_token_owner` over the socket's login answer: ours (by id), the same TLS, a listen
/// port equal to the reached port, and a listen host that READS as an IP and is the reached IP or the wildcard of
/// its family (a wildcard listener holds the port on every address). Nothing passes because two values could not
/// be read (ruling 243-5).
pub(crate) fn previous_token_judge(answer: &serde_json::Value, our_machine: &str, url: &str, reached: std::net::SocketAddr, tls: bool) -> Option<Verdict> {
    let v = judge(answer, our_machine, url);
    let Verdict::Ours { listen: Some(l), .. } = &v else { return None };
    let host = l.get("host").and_then(|h| h.as_str()).and_then(|h| h.trim_matches(['[', ']']).parse::<std::net::IpAddr>().ok())?;
    let holds = host == reached.ip() || (host.is_unspecified() && host.is_ipv4() == reached.ip().is_ipv4());
    (holds && l.get("port").and_then(|p| p.as_u64()) == Some(reached.port().into()) && l.get("tls").and_then(|t| t.as_bool()) == Some(tls)).then_some(v)
}

pub async fn probe(cfg: &Config) -> Verdict {
    probe_and_ask(cfg, None).await.0
}

/// What an authenticated request on the probe's own session answered.
#[derive(Debug, Clone, PartialEq)]
pub enum Asked {
    Result(serde_json::Value),
    /// The gateway does not know the method (an older version).
    Unknown,
    /// It answered with an error, or not within the deadline — classified.
    Failed(String),
}

/// Probe, and — only when the gateway is provably OURS — send ONE request
/// on the SAME authenticated session (board #323: `tmm ui` asks `ui_info`
/// this way; never a second connection, never the raw token). Bounded by
/// the probe deadline as a whole.
pub async fn probe_and_ask(cfg: &Config, ask: Option<&str>) -> (Verdict, Option<Asked>) {
    let url = local_url(cfg);
    // Board #503: a config with NO token has no gateway of its own (a
    // gateway mints its token at its first start), so nothing that answers
    // can be ours, and an authentication with an empty token is a bad
    // credential: on this host it put 3 "Auth failed … invalid proof" lines
    // on the live gateway per full test run (a fresh-config `gateway
    // status` in config_root_cli and config_root_service), and it spends the
    // per-IP lockout of whatever listens. So the port is checked by BINDING
    // it, which opens no connection at all.
    if cfg.token.is_empty() {
        return (unowned(cfg, &url).await, None);
    }
    match tokio::time::timeout(DEADLINE, attempt(cfg, &url, ask)).await {
        Ok(v) => v,
        Err(_) => (Verdict::Occupied(format!("{url} did not answer within {} ms", DEADLINE.as_millis())), None),
    }
}

/// The verdict for a config without a token (reviewer P1-C on 586c6fbb): a
/// BIND of its port through socket2, with no SO_REUSEADDR and never a listen,
/// inside the probe's DEADLINE. An IP literal binds directly; a hostname is
/// resolved within the same budget. Free is `None`; taken or undecidable is
/// `Occupied`, never `Ours`, and no connection is made.
async fn unowned(cfg: &Config, url: &str) -> Verdict {
    unowned_with(cfg, url, |host, port| async move { tokio::net::lookup_host((host.as_str(), port)).await.map(|a| a.collect::<Vec<_>>()) }).await
}

/// `unowned` with the name resolution as a seam (validator P2-V3 on
/// 94f02481: a resolver that never answers must still end inside DEADLINE).
async fn unowned_with<F, Fut>(cfg: &Config, url: &str, resolve: F) -> Verdict
where
    F: FnOnce(String, u16) -> Fut,
    Fut: std::future::Future<Output = std::io::Result<Vec<std::net::SocketAddr>>>,
{
    let taken = || Verdict::Occupied(format!("{url}: port unavailable; no credentials to identify it; not asked"));
    let host = cfg.host.trim_matches(['[', ']']).to_string();
    let addrs: Vec<std::net::SocketAddr> = match host.parse::<std::net::IpAddr>() {
        Ok(ip) => vec![std::net::SocketAddr::new(ip, cfg.port)],
        Err(_) => match tokio::time::timeout(DEADLINE, resolve(host, cfg.port)).await {
            Ok(Ok(found)) => found,
            _ => return taken(),
        },
    };
    if addrs.is_empty() {
        return taken();
    }
    for addr in addrs {
        if !bind_only(addr) {
            return taken();
        }
    }
    Verdict::None
}

/// Whether `addr` can be bound right now, bound the way the REAL start binds
/// (reviewer/validator P1-C on 94f02481: server/mod.rs uses tokio's
/// TcpListener::bind, which leaves IPV6_V6ONLY at the OS default; on a
/// dual-stack default `[::]:port` then conflicts with an IPv4 holder, so the
/// check must not set v6only either). A fresh socket, SO_REUSEADDR left OFF
/// (std's TcpListener turns it on, and on macOS that can bind beside a
/// listener), bound and dropped, never listened on.
fn bind_only(addr: std::net::SocketAddr) -> bool {
    use socket2::{Domain, Protocol, Socket, Type};
    let Ok(s) = Socket::new(Domain::for_address(addr), Type::STREAM, Some(Protocol::TCP)) else { return false };
    if s.set_reuse_address(false).is_err() {
        return false;
    }
    s.bind(&addr.into()).is_ok()
}

async fn attempt(cfg: &Config, url: &str, ask: Option<&str>) -> (Verdict, Option<Asked>) {
    let authority = url.split("://").nth(1).unwrap_or_default().to_string();
    let tcp = match TcpStream::connect(&authority.replace(['[', ']'], "")).await {
        Ok(s) => {
            // The address this probe actually reached, kept for the status's derivation (ruling 243-6 (2)).
            if let Ok(at) = s.peer_addr() { *REACHED.lock().unwrap_or_else(|e| e.into_inner()) = Some((url.to_string(), at)); }
            s
        }
        Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => return (Verdict::None, None),
        Err(e) => return (Verdict::Occupied(format!("cannot reach {url}: {e}")), None),
    };
    if url.starts_with("wss://") {
        match tls_connect(cfg, &authority, tcp).await {
            Ok(s) => session(s, url, cfg, ask).await,
            Err(e) => (Verdict::Occupied(format!("TLS to {url} failed: {e}")), None),
        }
    } else {
        session(tcp, url, cfg, ask).await
    }
}

async fn session<S>(stream: S, url: &str, cfg: &Config, ask: Option<&str>) -> (Verdict, Option<Asked>)
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    // Board #250 (ruling 250-1 (a)): the key, if any, through the ONE lookup; a present but unusable
    // key file refuses, never the token road.
    let key = match super::device_file::lookup(&crate::config::config_dir(), url) {
        super::device_file::Lookup::Absent => None,
        super::device_file::Lookup::Key(h) => Some(DeviceKey { key: h.device_private, pinned: h.gateway_public }),
        super::device_file::Lookup::Refused(why) => return (Verdict::Occupied(why), None),
    };
    let (answer, mut sess) = match login(stream, url, &cfg.token, key.as_ref()).await {
        Ok(x) => x,
        Err(r) => return (Verdict::Occupied(r.say(url)), None),
    };
    let verdict = judge(&answer, &cfg.machine_id, url);
    let asked = match (ask, &verdict) {
        (Some(method), Verdict::Ours { .. }) => Some(sess.request(method, serde_json::json!({})).await),
        _ => None,
    };
    let _ = sess.ws.close(None).await;
    (verdict, asked)
}

/// An authenticated session: frames sealed under c2s / opened under s2c,
/// each direction with its own counter (the server's `SendHalf`/`RecvHalf` rule:
/// nonce = 4 zero bytes + the counter, big-endian). On the device road
/// (board #236) the two directions are snow's stateless transport, framed by
/// `noise_frame`, with the same counter per direction.
pub(crate) struct Session<S> {
    ws: tokio_tungstenite::WebSocketStream<S>,
    road: Road,
    sent: u64,
    received: u64,
}

enum Road {
    Token { c2s: aes_gcm::Aes256Gcm, s2c: aes_gcm::Aes256Gcm },
    Device(snow::StatelessTransportState),
}

/// What tmm's device road needs (board #236; S3b and S5 give tmm its key file): this machine's
/// static X25519 private key and the gateway's `S` it pinned.
pub(crate) struct DeviceKey {
    pub key: [u8; 32],
    pub pinned: [u8; 32],
}

fn nonce(counter: u64) -> [u8; 12] {
    let mut n = [0u8; 12];
    n[4..].copy_from_slice(&counter.to_be_bytes());
    n
}

impl<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin> Session<S> {
    fn open(&mut self, b: &[u8]) -> Result<serde_json::Value, Refusal> {
        use aes_gcm::aead::Aead;
        let plain = match &self.road {
            Road::Token { s2c, .. } => {
                let n = nonce(self.received);
                self.received += 1;
                s2c.decrypt(aes_gcm::Nonce::from_slice(&n), b).map_err(|_| Refusal::Undecryptable)?
            }
            Road::Device(ts) => {
                let received = &mut self.received;
                noise_frame::open(b, |c, out| { let n = *received; *received += 1; ts.read_message(n, c, out) }).map_err(|_| Refusal::Undecryptable)?
            }
        };
        let json = crate::server::decode_wire_payload(&plain).map_err(|_| Refusal::Undecryptable)?;
        serde_json::from_str(&json).map_err(|_| Refusal::Undecryptable)
    }

    /// One request (id 2), then the sealed frames in order until its reply.
    /// Error text from the peer is never quoted.
    /// One payload sealed for the gateway, in order.
    fn seal(&mut self, payload: &[u8]) -> Result<Vec<u8>, ()> {
        use aes_gcm::aead::Aead;
        match &self.road {
            Road::Token { c2s, .. } => {
                let n = nonce(self.sent);
                self.sent += 1;
                c2s.encrypt(aes_gcm::Nonce::from_slice(&n), payload).map_err(|_| ())
            }
            Road::Device(ts) => {
                let sent = &mut self.sent;
                noise_frame::seal(payload, |p, out| { let n = *sent; *sent += 1; ts.write_message(n, p, out) }).map_err(|_| ())
            }
        }
    }

    pub(crate) async fn request(&mut self, method: &str, params: serde_json::Value) -> Asked {
        match self.request_frame(method, params).await {
            Ok(v) => {
                if let Some(r) = v.get("result") {
                    return Asked::Result(r.clone());
                }
                let code = v.get("error").and_then(|e| e.get("code")).and_then(|c| c.as_i64());
                if code == Some(-32601) { Asked::Unknown } else { Asked::Failed(format!("the gateway refused {method}")) }
            }
            Err(why) => Asked::Failed(why),
        }
    }

    /// One request (id 2) and its reply FRAME (`{id, result}` or `{id, error}`), skipping the
    /// notifications on the session; or why there is none (board #250: tmm's device road reads the
    /// frame as its token road does). Peer text is never quoted.
    pub(crate) async fn request_frame(&mut self, method: &str, params: serde_json::Value) -> Result<serde_json::Value, String> {
        let req = serde_json::json!({ "id": 2, "method": method, "params": params }).to_string();
        let Ok(sealed) = self.seal(&crate::server::encode_wire_payload(&req)) else {
            return Err("could not seal the request".into());
        };
        if self.ws.send(Message::Binary(sealed.into())).await.is_err() {
            return Err("the gateway closed the session".into());
        }
        while let Some(m) = self.ws.next().await {
            match m {
                Ok(Message::Binary(b)) => match self.open(&b) {
                    Ok(v) if v.get("id").and_then(|i| i.as_i64()) == Some(2) => return Ok(v),
                    Ok(_) => continue, // a notification on the session
                    Err(_) => return Err("a reply that did not decrypt".into()),
                },
                Ok(Message::Ping(_) | Message::Pong(_)) => continue,
                // Board #236 (ruling 236-8 (3)): on the device road a text frame is not the
                // gateway's; the session ends, by name. The token road ends as it always did.
                Ok(Message::Text(_)) if matches!(self.road, Road::Device(_)) => {
                    let _ = self.ws.close(None).await;
                    return Err("a text frame on the device road".into());
                }
                _ => break,
            }
        }
        Err("the gateway closed the session".into())
    }

    pub(crate) async fn close(&mut self) {
        let _ = self.ws.close(None).await;
    }
}

/// How a client logs in, from the pre-login frame (board #235, plan § 4 "Negotiation, no
/// downgrade", ruling 235-2): the ONE rule, mirrored by `chooseAuth` in
/// src/lib/core/login-frame.ts. A login `version` greater than this tmm knows stops before any
/// proof (absent = 0). A client offers ONLY a kind the gateway listed: with a device key, `device`
/// (not listed: refused, downgraded or replaced, the token never offered); without one, `token`
/// (not listed: needs pairing, no proof sent). A frame without `auth` reads as `["token"]`; a
/// PRESENT `auth` that is not a list of strings, or a present `version` that is not a
/// non-negative integer, stops first: the frame cannot be read (ruling 235-4).
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum AuthChoice {
    Token,
    Device,
}

pub(crate) fn auth_choice(frame: &serde_json::Value, holds_device_key: bool) -> Result<AuthChoice, Refusal> {
    // Ruling 235-4: only an ABSENT field takes the legacy reading; a present one of another shape
    // is a frame this tmm cannot read. Validity first, then the version, then the kind.
    let version = match frame.get("version") {
        None => 0,
        Some(v) => v.as_u64().ok_or(Refusal::UnreadableFrame)?,
    };
    let offered: Vec<&str> = match frame.get("auth") {
        None => vec!["token"],
        Some(a) => {
            let list = a.as_array().ok_or(Refusal::UnreadableFrame)?;
            list.iter().map(|v| v.as_str().ok_or(Refusal::UnreadableFrame)).collect::<Result<_, _>>()?
        }
    };
    if version > crate::server::LOGIN_VERSION {
        return Err(Refusal::NewerLogin);
    }
    match holds_device_key {
        true if offered.contains(&"device") => Ok(AuthChoice::Device),
        true => Err(Refusal::Downgraded),
        false if offered.contains(&"token") => Ok(AuthChoice::Token),
        false => Err(Refusal::NeedsPairing),
    }
}

/// The server's own challenge login, so the token never crosses the wire:
/// wait for the `server_nonce` greeting (anything else is not our gateway),
/// answer with a fresh client nonce and an HMAC proof under the v2 proof
/// key, and accept only a reply ENCRYPTED under the s2c key — which only a
/// holder of the same token can produce. A peer that does not greet, or
/// whose reply does not decrypt, is classified, never quoted.
pub(crate) async fn login<S, R>(stream: S, url: R, token: &str, device: Option<&DeviceKey>) -> Result<(serde_json::Value, Session<S>), Refusal>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
    R: tokio_tungstenite::tungstenite::client::IntoClientRequest + Unpin,
{
    use aes_gcm::KeyInit;
    use hmac::Mac;
    use rand::RngCore;
    let (mut ws, _) = tokio_tungstenite::client_async(url, stream).await.map_err(|_| Refusal::NotWebSocket)?;
    // 1. The greeting.
    let server_nonce = loop {
        match ws.next().await {
            Some(Ok(Message::Text(t))) => {
                let v: serde_json::Value = serde_json::from_str(&t).map_err(|_| Refusal::NoGreeting)?;
                v.get("server_nonce").and_then(|n| n.as_str()).ok_or(Refusal::NoGreeting)?;
                // Board #235: the one rule; board #236: the device road when tmm holds a key.
                match (auth_choice(&v, device.is_some())?, device) {
                    (AuthChoice::Device, Some(d)) => return device_login(ws, &crate::server::noise_prologue(&t), d, None, &std::sync::atomic::AtomicBool::new(false)).await.map_err(|(r, _)| r),
                    (AuthChoice::Token, _) => {}
                    _ => return Err(Refusal::NoGreeting),
                }
                let hex = v.get("server_nonce").and_then(|n| n.as_str()).ok_or(Refusal::NoGreeting)?;
                let bytes = hex::decode(hex).map_err(|_| Refusal::NoGreeting)?;
                break <[u8; 16]>::try_from(bytes.as_slice()).map_err(|_| Refusal::NoGreeting)?;
            }
            Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
            _ => return Err(Refusal::NoGreeting),
        }
    };
    // 2. Prove, never send, the token.
    let mut client_nonce = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut client_nonce);
    let keys = crate::server::derive_session_keys(token, &server_nonce, &client_nonce);
    let mut mac = <hmac::Hmac<sha2::Sha256> as Mac>::new_from_slice(&keys.proof).map_err(|_| Refusal::NoGreeting)?;
    mac.update(&server_nonce);
    mac.update(&client_nonce);
    let proof = hex::encode(mac.finalize().into_bytes());
    let hello = serde_json::json!({ "id": 1, "method": "auth",
        "params": { "client_nonce": hex::encode(client_nonce), "proof": proof, "e2e": crate::server::E2E_VERSION } });
    ws.send(Message::Text(hello.to_string().into())).await.map_err(|_| Refusal::NoGreeting)?;
    // 3. Only an answer sealed under our s2c key counts.
    while let Some(m) = ws.next().await {
        match m {
            Ok(Message::Binary(b)) => {
                let c2s = aes_gcm::Aes256Gcm::new_from_slice(&keys.c2s).map_err(|_| Refusal::Undecryptable)?;
                let s2c = aes_gcm::Aes256Gcm::new_from_slice(&keys.s2c).map_err(|_| Refusal::Undecryptable)?;
                let mut sess = Session { ws, road: Road::Token { c2s, s2c }, sent: 0, received: 0 };
                // The first frame of the s2c stream.
                let answer = sess.open(&b)?;
                return Ok((answer, sess));
            }
            // A plain answer here is an auth error (or not our gateway).
            Ok(Message::Text(_)) => return Err(Refusal::TokenRefused),
            Ok(Message::Ping(_) | Message::Pong(_)) => continue,
            _ => return Err(Refusal::TokenRefused),
        }
    }
    Err(Refusal::TokenRefused)
}

/// The device road (board #236, plan § 4): Noise IK against the pinned `S`, the greeting's bytes as
/// prologue; message 2 (a plain frame) must read under `S`; the confirmation (the empty payload as
/// the first transport message); then only the answer sealed in the session counts.
/// With `pair` = (the code's id, its PSK) the same road is the PAIRING (board #250): IKpsk2, message 1's
/// payload the id. The error's flag says whether the confirmation was SENT (ruling 250-1 (c)): after it,
/// the gateway may have enrolled the key, and nothing here can tell. `begun` is set the moment the
/// confirmation's write BEGINS, so a caller whose deadline cancels this future reads the same fact
/// (ruling 250-1 (c), leader's note 19 on #250).
async fn device_login<S>(mut ws: tokio_tungstenite::WebSocketStream<S>, prologue: &[u8], d: &DeviceKey, pair: Option<(&[u8], [u8; 32])>, begun: &std::sync::atomic::AtomicBool) -> Result<(serde_json::Value, Session<S>), (Refusal, bool)>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let before = |r: Refusal| (r, false);
    let pattern = if pair.is_some() { crate::server::noise::IKPSK2 } else { crate::server::noise::IK };
    let mut hs = snow::Builder::new(pattern.parse().map_err(|_| before(Refusal::NoGreeting))?)
        .local_private_key(&d.key)
        .and_then(|b| b.remote_public_key(&d.pinned))
        .and_then(|b| b.prologue(prologue))
        .and_then(|b| match &pair { Some((_, psk)) => b.psk(2, psk), None => Ok(b) })
        .and_then(|b| b.build_initiator())
        .map_err(|_| before(Refusal::NoGreeting))?;
    let mut buf = vec![0u8; noise_frame::NOISE_MAX];
    let n = hs.write_message(pair.map(|p| p.0).unwrap_or(&[]), &mut buf).map_err(|_| before(Refusal::NoGreeting))?;
    let kind = if pair.is_some() { "pair" } else { "device" };
    let hello = serde_json::json!({ "id": 1, "method": "auth", "params": { "kind": kind, "noise": hex::encode(&buf[..n]) } });
    ws.send(Message::Text(hello.to_string().into())).await.map_err(|_| before(Refusal::NoGreeting))?;
    let m2 = loop {
        match ws.next().await {
            Some(Ok(Message::Text(t))) => {
                let v: serde_json::Value = serde_json::from_str(&t).map_err(|_| before(Refusal::DeviceRefused))?;
                break v.get("noise").and_then(|m| m.as_str()).and_then(|m| hex::decode(m).ok()).ok_or(before(Refusal::DeviceRefused))?;
            }
            Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
            _ => return Err(before(Refusal::DeviceRefused)),
        }
    };
    hs.read_message(&m2, &mut buf).map_err(|_| before(Refusal::OtherGateway))?;
    let ts = hs.into_stateless_transport_mode().map_err(|_| before(Refusal::OtherGateway))?;
    let mut sess = Session { ws, road: Road::Device(ts), sent: 0, received: 0 };
    let confirmation = sess.seal(&[]).map_err(|_| before(Refusal::OtherGateway))?;
    // From the send on, the confirmation may have reached the gateway (`true`).
    begun.store(true, std::sync::atomic::Ordering::SeqCst);
    sess.ws.send(Message::Binary(confirmation.into())).await.map_err(|_| (Refusal::DeviceRefused, true))?;
    while let Some(m) = sess.ws.next().await {
        match m {
            Ok(Message::Binary(b)) => {
                let answer = sess.open(&b).map_err(|r| (r, true))?;
                return Ok((answer, sess));
            }
            Ok(Message::Ping(_) | Message::Pong(_)) => continue,
            _ => break,
        }
    }
    Err((Refusal::DeviceRefused, true))
}

/// The pairing (board #250): the greeting must offer `pair`, then the device road with the code.
pub(crate) async fn pair_login<S, R>(stream: S, url: R, d: &DeviceKey, code_id: &[u8], psk: [u8; 32], begun: &std::sync::atomic::AtomicBool) -> Result<(serde_json::Value, Session<S>), (Refusal, bool)>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
    R: tokio_tungstenite::tungstenite::client::IntoClientRequest + Unpin,
{
    let before = |r: Refusal| (r, false);
    let (mut ws, _) = tokio_tungstenite::client_async(url, stream).await.map_err(|_| before(Refusal::NotWebSocket))?;
    loop {
        match ws.next().await {
            Some(Ok(Message::Text(t))) => {
                let v: serde_json::Value = serde_json::from_str(&t).map_err(|_| before(Refusal::NoGreeting))?;
                v.get("server_nonce").and_then(|n| n.as_str()).ok_or(before(Refusal::NoGreeting))?;
                let offers = v.get("auth").and_then(|a| a.as_array()).is_some_and(|a| a.iter().any(|k| k.as_str() == Some("pair")));
                if !offers {
                    return Err(before(Refusal::NoPairing));
                }
                return device_login(ws, &crate::server::noise_prologue(&t), d, Some((code_id, psk)), begun).await;
            }
            Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
            _ => return Err(before(Refusal::NoGreeting)),
        }
    }
}

/// Why a listener is not provably ours — classified, so no peer bytes (which
/// could be our own request echoed back) ever reach a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    NotWebSocket,
    NoGreeting,
    /// It no longer offers the device login to a client that holds a device key (board #235).
    Downgraded,
    /// It does not list the token and this client holds no device key (ruling 235-2).
    NeedsPairing,
    /// It names a login version newer than this tmm knows (ruling 235-2).
    NewerLogin,
    /// A present `auth` or `version` that is not of its shape (ruling 235-4).
    UnreadableFrame,
    TokenRefused,
    Undecryptable,
    /// The device login was refused, or the gateway ended it (board #236).
    DeviceRefused,
    /// Message 2 does not read under the pinned `S` (board #236; plan § 4, the one-try rule).
    OtherGateway,
    /// Its greeting does not offer `pair` (board #250).
    NoPairing,
}

impl Refusal {
    pub(crate) fn say(self, url: &str) -> String {
        match self {
            Refusal::NotWebSocket => format!("{url} is not a WebSocket server"),
            Refusal::NoGreeting => format!("{url} speaks WebSocket but not the TeamMux protocol"),
            Refusal::Downgraded => format!("{url} no longer offers the device login: this gateway was downgraded or replaced"),
            Refusal::NeedsPairing => format!("{url} needs pairing: on the gateway's host run tmm gateway pair, then here tmm setup --pair <link>"),
            Refusal::NewerLogin => format!("{url} speaks a newer login: update tmm"),
            Refusal::UnreadableFrame => format!("{url} sent a login frame this tmm cannot read: update tmm"),
            Refusal::TokenRefused => format!("a gateway at {url} refused this machine's token"),
            Refusal::Undecryptable => format!("{url} answered without knowing this machine's token"),
            Refusal::DeviceRefused => format!("a gateway at {url} refused this machine's device key"),
            Refusal::OtherGateway => format!("{url} now answers as another gateway, or that gateway's key changed"),
            Refusal::NoPairing => format!("{url} does not offer pairing: its gateway is older than this tmm, or pairing is stopped there"),
        }
    }
}

async fn tls_connect(
    cfg: &Config,
    authority: &str,
    tcp: TcpStream,
) -> Result<tokio_rustls::client::TlsStream<TcpStream>, String> {
    use tokio_rustls::rustls;
    let path = cfg.tls_cert.as_deref().ok_or("no certificate configured")?;
    let pem = std::fs::read(path).map_err(|e| format!("cannot read {path}: {e}"))?;
    let certs: Vec<_> = rustls_pemfile::certs(&mut &pem[..]).filter_map(|c| c.ok()).collect();
    let leaf = certs.first().cloned().ok_or_else(|| format!("{path} holds no certificate"))?;
    let mut roots = rustls::RootCertStore::empty();
    for c in &certs {
        roots.add(c.clone()).map_err(|e| e.to_string())?;
    }
    let provider = rustls::crypto::CryptoProvider::get_default().cloned()
        .unwrap_or_else(|| Arc::new(rustls::crypto::aws_lc_rs::default_provider()));
    // The TLS library's own verification (signature, validity period,
    // subjectAltName against the dialled address), with the configured
    // certificate as the only trust anchor — plus a pin, so a different leaf
    // that the configured file could vouch for is not accepted either.
    let webpki = rustls::client::WebPkiServerVerifier::builder_with_provider(Arc::new(roots), provider.clone())
        .build().map_err(|e| e.to_string())?;
    let verifier = Arc::new(Pinned { leaf: leaf.as_ref().to_vec(), inner: webpki });
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions().map_err(|e| e.to_string())?
        .dangerous().with_custom_certificate_verifier(verifier).with_no_client_auth();
    let host = authority.rsplit_once(':').map(|(h, _)| h).unwrap_or(authority).trim_matches(['[', ']']).to_string();
    let name = rustls::pki_types::ServerName::try_from(host).map_err(|e| e.to_string())?;
    tokio_rustls::TlsConnector::from(Arc::new(config)).connect(name, tcp).await.map_err(|e| {
        let msg = e.to_string();
        if msg.contains("CaUsedAsEndEntity") {
            "the configured certificate is a CA certificate; the gateway needs a leaf certificate (basicConstraints CA:FALSE) naming this address".into()
        } else {
            msg
        }
    })
}

/// The pinned leaf, then the library's full verification.
#[derive(Debug)]
struct Pinned {
    leaf: Vec<u8>,
    inner: Arc<tokio_rustls::rustls::client::WebPkiServerVerifier>,
}

impl tokio_rustls::rustls::client::danger::ServerCertVerifier for Pinned {
    fn verify_server_cert(
        &self,
        end_entity: &tokio_rustls::rustls::pki_types::CertificateDer<'_>,
        intermediates: &[tokio_rustls::rustls::pki_types::CertificateDer<'_>],
        server_name: &tokio_rustls::rustls::pki_types::ServerName<'_>,
        ocsp: &[u8],
        now: tokio_rustls::rustls::pki_types::UnixTime,
    ) -> Result<tokio_rustls::rustls::client::danger::ServerCertVerified, tokio_rustls::rustls::Error> {
        if end_entity.as_ref() != self.leaf.as_slice() {
            return Err(tokio_rustls::rustls::Error::General("the gateway's certificate is not the configured one".into()));
        }
        self.inner.verify_server_cert(end_entity, intermediates, server_name, ocsp, now)
    }
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &tokio_rustls::rustls::pki_types::CertificateDer<'_>,
        dss: &tokio_rustls::rustls::DigitallySignedStruct,
    ) -> Result<tokio_rustls::rustls::client::danger::HandshakeSignatureValid, tokio_rustls::rustls::Error> {
        self.inner.verify_tls12_signature(message, cert, dss)
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &tokio_rustls::rustls::pki_types::CertificateDer<'_>,
        dss: &tokio_rustls::rustls::DigitallySignedStruct,
    ) -> Result<tokio_rustls::rustls::client::danger::HandshakeSignatureValid, tokio_rustls::rustls::Error> {
        self.inner.verify_tls13_signature(message, cert, dss)
    }
    fn supported_verify_schemes(&self) -> Vec<tokio_rustls::rustls::SignatureScheme> {
        self.inner.supported_verify_schemes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Board #235 (ruling 235-2): the client rule's five cases and the version (the same table as
    /// login-frame.ts `chooseAuth`).
    #[test]
    fn a_client_offers_only_a_listed_kind_and_never_the_token_with_a_device_key() {
        let with = serde_json::json!({ "server_nonce": "00", "version": 1, "auth": ["token", "device", "pair"] });
        let token_only = serde_json::json!({ "server_nonce": "00", "version": 1, "auth": ["token"] });
        let devices_only = serde_json::json!({ "server_nonce": "00", "version": 1, "auth": ["device", "pair"] });
        let older = serde_json::json!({ "server_nonce": "00", "e2e": 2 });
        assert_eq!(auth_choice(&token_only, false).unwrap(), AuthChoice::Token, "1. no key, token listed");
        assert_eq!(auth_choice(&older, false).unwrap(), AuthChoice::Token, "2. no key, no auth list: [token]");
        assert!(matches!(auth_choice(&devices_only, false), Err(Refusal::NeedsPairing)), "3. no key, token not listed");
        assert_eq!(auth_choice(&with, true).unwrap(), AuthChoice::Device, "4. a key, device listed");
        for f in [&token_only, &older] {
            assert!(matches!(auth_choice(f, true), Err(Refusal::Downgraded)), "5. a key, device not listed: never the token");
        }
        assert!(matches!(auth_choice(&serde_json::json!({ "version": 2, "auth": ["token"] }), false), Err(Refusal::NewerLogin)), "a newer version stops before any proof");
        assert_eq!(auth_choice(&serde_json::json!({ "auth": ["token"] }), false).unwrap(), AuthChoice::Token, "absent version: 0");
        // The ORDER: the version first, so a too-new gateway listing no token says update, not pairing.
        assert!(matches!(auth_choice(&serde_json::json!({ "version": 2, "auth": ["device", "pair"] }), false), Err(Refusal::NewerLogin)));
        assert_eq!(Refusal::Downgraded.say("ws://g"), "ws://g no longer offers the device login: this gateway was downgraded or replaced");
        // Ruling 235-3, replaced on the tmm side by #250 (ruling 250-1, acceptance 2): the two real
        // commands, on the gateway's host and here, both of which exist in this build.
        assert_eq!(Refusal::NeedsPairing.say("ws://g"), "ws://g needs pairing: on the gateway's host run tmm gateway pair, then here tmm setup --pair <link>");
        assert_eq!(Refusal::NewerLogin.say("ws://g"), "ws://g speaks a newer login: update tmm");
    }

    /// Ruling 235-4: the shapes a present `auth` or `version` must not have (an absent one is the
    /// older gateway's frame). The same list as login-frame.test.ts.
    fn unreadable_frames() -> Vec<serde_json::Value> {
        use serde_json::json;
        vec![
            json!({ "auth": null }), json!({ "auth": "token" }), json!({ "auth": {} }), json!({ "auth": ["token", 1] }),
            json!({ "version": null }), json!({ "version": "1" }), json!({ "version": -1 }), json!({ "version": 0.5 }),
        ]
    }

    #[test]
    fn a_present_field_not_of_its_shape_stops_before_any_proof() {
        for f in unreadable_frames() {
            for key in [false, true] {
                assert!(matches!(auth_choice(&f, key), Err(Refusal::UnreadableFrame)), "{f}, key {key}");
            }
        }
        // The order: validity before the version, and before the kind.
        assert!(matches!(auth_choice(&serde_json::json!({ "version": 2, "auth": null }), false), Err(Refusal::UnreadableFrame)));
        assert!(matches!(auth_choice(&serde_json::json!({ "version": "x", "auth": ["device", "pair"] }), false), Err(Refusal::UnreadableFrame)));
        // An empty list is read, then refused for its kinds.
        assert!(matches!(auth_choice(&serde_json::json!({ "version": 0, "auth": [] }), false), Err(Refusal::NeedsPairing)));
        assert_eq!(Refusal::UnreadableFrame.say("ws://g"), "ws://g sent a login frame this tmm cannot read: update tmm");
    }

    /// Ruling 235-4, at the probe's door: a greeting of each unreadable shape gets nothing back.
    #[tokio::test]
    async fn an_unreadable_login_frame_is_answered_with_nothing() {
        for shape in unreadable_frames() {
            let (l, port) = listener().await;
            let mut greeting = serde_json::json!({ "server_nonce": "00112233445566778899aabbccddeeff", "e2e": 2 });
            for (k, v) in shape.as_object().unwrap() { greeting[k] = v.clone(); }
            let text = greeting.to_string();
            let server = tokio::spawn(async move {
                let (s, _) = l.accept().await.unwrap();
                let mut ws = tokio_tungstenite::accept_async(s).await.unwrap();
                let _ = ws.send(Message::Text(text.into())).await;
                let mut got = 0;
                while let Some(Ok(m)) = ws.next().await {
                    if matches!(m, Message::Text(_) | Message::Binary(_)) { got += 1; }
                }
                got
            });
            match probe(&cfg(port)).await {
                Verdict::Occupied(why) => assert!(why.contains("cannot read"), "{shape}: {why}"),
                v => panic!("{shape}: {v:?}"),
            }
            assert_eq!(server.await.unwrap(), 0, "{shape}: nothing is sent");
        }
    }

    fn cfg(port: u16) -> Config {
        let mut c = Config::load();
        c.host = "0.0.0.0".into();
        c.port = port;
        c.token = "tok-ours".into();
        c.machine_id = "m-ours".into();
        c.tls_cert = None;
        c.tls_key = None;
        c
    }

    /// Board #503: a config with no token never dials. A port held by a
    /// listener reads Occupied and that listener sees NO connection (the old
    /// probe logged in there with an empty token: "invalid proof" on the
    /// live gateway, 3 per full run); a free port reads None.
    #[tokio::test]
    async fn a_config_without_a_token_checks_its_port_by_binding_and_never_dials() {
        let held = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        held.set_nonblocking(true).unwrap();
        let mut c = cfg(held.local_addr().unwrap().port());
        c.host = "127.0.0.1".into();
        c.token = String::new();
        let (v, asked) = probe_and_ask(&c, Some("ui_info")).await;
        match v {
            Verdict::Occupied(why) => assert!(why.contains("port unavailable; no credentials to identify it; not asked"), "{why}"),
            other => panic!("a held port is occupied, never ours: {other:?}"),
        }
        assert_eq!(asked, None, "nothing is asked without a login");
        assert_eq!(held.accept().map_err(|e| e.kind()).err(), Some(std::io::ErrorKind::WouldBlock), "no connection reached the listener");
        let free = held.local_addr().unwrap().port();
        drop(held);
        c.port = free;
        assert_eq!(probe(&c).await, Verdict::None, "a free port is free");
        // The bind leaves nothing behind: the port is still free for a real
        // start, and it was never listened on.
        assert!(std::net::TcpListener::bind(("127.0.0.1", free)).is_ok(), "nothing kept or listening");
    }

    /// Reviewer P1-C on 586c6fbb: a wildcard bind is checked as configured,
    /// and a name that does not resolve is undecidable (Occupied, never
    /// `Ours`, never `None`), answered within the probe's budget.
    #[tokio::test]
    async fn the_no_token_check_reads_wildcards_and_bounds_a_name_it_cannot_resolve() {
        let held = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut c = cfg(held.local_addr().unwrap().port());
        c.token = String::new();
        c.host = "0.0.0.0".into();
        assert!(matches!(probe(&c).await, Verdict::Occupied(_)), "a wildcard bind meets the loopback listener");
        // Validator P1-V1 on 94f02481: an IPv4 wildcard holder makes the
        // IPv6 wildcard unavailable to the real (dual-stack default) start,
        // so the check must say so too.
        let v4 = std::net::TcpListener::bind("0.0.0.0:0").unwrap();
        c.port = v4.local_addr().unwrap().port();
        c.host = "::".into();
        assert!(matches!(probe(&c).await, Verdict::Occupied(_)), "[::] beside an IPv4 wildcard holder is not free");
        drop(v4);
        // P2-V3: a resolver that never answers ends inside the budget.
        c.host = "slow.example".into();
        let t = std::time::Instant::now();
        let never = |_: String, _: u16| std::future::pending::<std::io::Result<Vec<std::net::SocketAddr>>>();
        let v = tokio::time::timeout(DEADLINE + std::time::Duration::from_secs(2), unowned_with(&c, "ws://slow.example:1", never))
            .await
            .expect("the resolution is bounded by DEADLINE, not left to hang");
        assert!(matches!(v, Verdict::Occupied(ref w) if w.contains("not asked")), "{v:?}");
        assert!(t.elapsed() >= DEADLINE && t.elapsed() <= DEADLINE + std::time::Duration::from_millis(500), "the budget is what ended it: {:?}", t.elapsed());
    }

    #[test]
    fn the_local_url_follows_the_bind_and_tls() {
        let mut c = cfg(9899);
        assert_eq!(local_url(&c), "ws://127.0.0.1:9899");
        c.host = "::".into();
        assert_eq!(local_url(&c), "ws://[::1]:9899");
        c.host = "100.64.0.7".into();
        assert_eq!(local_url(&c), "ws://100.64.0.7:9899", "a specific bind is dialled on itself");
        c.host = "fd00::2".into();
        assert_eq!(local_url(&c), "ws://[fd00::2]:9899");
        c.tls_cert = Some("/c.pem".into());
        c.tls_key = Some("/k.pem".into());
        assert!(local_url(&c).starts_with("wss://"));
    }

    /// Board #222: the `listen` line is the RUNNING gateway's own answer for the socket it bound (validator note 19
    /// on #216: HOST=0.0.0.0 at a foreground start bound every interface while the line printed the file's
    /// 127.0.0.1). Expected strings are literals.
    #[test]
    fn the_listen_line_is_the_address_the_running_gateway_bound() {
        let bound = |host: &str, port: u16, tls: bool| serde_json::json!({ "host": host, "port": port, "tls": tls });
        // The same address: the line is unchanged.
        assert_eq!(listen_text("127.0.0.1", 9899, false, Some(&bound("127.0.0.1", 9899, false))), "127.0.0.1:9899");
        assert_eq!(listen_text("127.0.0.1", 9899, true, Some(&bound("127.0.0.1", 9899, true))), "127.0.0.1:9899 (TLS)");
        // The same address in another spelling (compared parsed); IPv6 is written [addr]:port.
        assert_eq!(listen_text("0:0:0:0:0:0:0:1", 9899, false, Some(&bound("::1", 9899, false))), "[::1]:9899");
        // Another address: what it bound first, what the file says, both possible causes, and the restart.
        assert_eq!(listen_text("127.0.0.1", 9899, false, Some(&bound("0.0.0.0", 9899, false))),
            "0.0.0.0:9899 \u{2014} the address this gateway bound; config.toml says 127.0.0.1:9899 (the file may have changed after it started, or HOST, PORT or TLS may have been set when it started); a start that reads only the file binds the file's address: the service by tmm gateway restart, a gateway started by hand by stopping it and starting it without those variables");
        assert_eq!(listen_text("::1", 9899, false, Some(&bound("::", 9899, false))),
            "[::]:9899 \u{2014} the address this gateway bound; config.toml says [::1]:9899 (the file may have changed after it started, or HOST, PORT or TLS may have been set when it started); a start that reads only the file binds the file's address: the service by tmm gateway restart, a gateway started by hand by stopping it and starting it without those variables");
        // A file host that is a NAME (validator note 7: 'localhost' bound [::1] with no override and no edit): both sides,
        // no cause asserted, no remedy.
        assert_eq!(listen_text("localhost", 9899, false, Some(&bound("::1", 9899, false))), "[::1]:9899 \u{2014} the address this gateway bound; config.toml says localhost:9899");
        // No running gateway of ours, or an older one that sends no address: the configured one, said so.
        let configured = "127.0.0.1:9899 (configured; no running gateway of ours said where it listens)";
        assert_eq!(listen_text("127.0.0.1", 9899, false, None), configured);
        assert_eq!(listen_text("127.0.0.1", 9899, false, Some(&serde_json::json!({ "host": 7 }))), configured, "an unreadable answer is not believed");
        assert_eq!(listen_text("::", 9899, true, None), "[::]:9899 (TLS) (configured; no running gateway of ours said where it listens)");
        // judge() carries the gateway's own answer, and None for an older gateway.
        let url = "ws://127.0.0.1:1";
        let with = serde_json::json!({ "id": 1, "result": { "authenticated": true, "machine_id": "m", "listen": bound("0.0.0.0", 9899, false) } });
        let Verdict::Ours { listen, .. } = judge(&with, "m", url) else { panic!("ours") };
        assert_eq!(listen, Some(bound("0.0.0.0", 9899, false)));
        let older = serde_json::json!({ "id": 1, "result": { "authenticated": true, "machine_id": "m" } });
        let Verdict::Ours { listen, .. } = judge(&older, "m", url) else { panic!("ours") };
        assert_eq!(listen, None);
    }

    /// Board #368: `tmm gateway status` names the RUNNING gateway's build from
    /// its login answer; an older gateway sends none and says so.
    #[test]
    fn ours_carries_the_gateways_build_when_the_login_answer_has_one() {
        let url = "ws://127.0.0.1:1";
        let with = serde_json::json!({ "id": 1, "result": { "authenticated": true, "machine_id": "m", "build": crate::build_info::json() } });
        let Verdict::Ours { build, .. } = judge(&with, "m", url) else { panic!("ours") };
        assert_eq!(build, Some(crate::build_info::Build::ours()));
        let without = serde_json::json!({ "id": 1, "result": { "authenticated": true, "machine_id": "m" } });
        let Verdict::Ours { build, .. } = judge(&without, "m", url) else { panic!("ours") };
        assert_eq!(build, None, "an older gateway sends no build");
    }

    #[test]
    fn the_verdict_is_ours_only_for_a_login_with_our_machine_id() {
        let url = "ws://127.0.0.1:1";
        let ok = |id: &str| serde_json::json!({ "id": 1, "result": { "authenticated": true, "machine_id": id } });
        assert!(matches!(judge(&ok("m-ours"), "m-ours", url), Verdict::Ours { .. }));
        assert!(matches!(judge(&ok("m-else"), "m-ours", url), Verdict::Occupied(_)), "another machine");
        assert!(matches!(judge(&ok(""), "m-ours", url), Verdict::Occupied(_)));
        assert!(matches!(judge(&serde_json::json!({ "hello": 1 }), "m-ours", url), Verdict::Occupied(_)));
    }

    /// A fake listener for each case, on a free loopback port.
    async fn listener() -> (tokio::net::TcpListener, u16) {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let p = l.local_addr().unwrap().port();
        (l, p)
    }
    /// A WebSocket peer that greets like a gateway (or not) and then sends
    /// one plain text frame.
    async fn ws_answering(greet: bool, answer: serde_json::Value) -> u16 {
        let (l, port) = listener().await;
        tokio::spawn(async move {
            let (s, _) = l.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(s).await.unwrap();
            if greet {
                let _ = ws.send(Message::Text(serde_json::json!({ "server_nonce": "00112233445566778899aabbccddeeff", "e2e": 2 }).to_string().into())).await;
                let _ = ws.next().await;
            }
            let _ = ws.send(Message::Text(answer.to_string().into())).await;
        });
        port
    }

    #[tokio::test]
    async fn the_probe_tells_occupied_and_free_apart_without_quoting_the_peer() {
        // A gateway-shaped peer refusing the proof (a plain error frame).
        let refused = ws_answering(true, serde_json::json!({ "id": 1, "error": { "code": -32001, "message": "LEAK-ME" } })).await;
        match probe(&cfg(refused)).await { Verdict::Occupied(w) => assert!(w.contains("refused") && !w.contains("LEAK-ME"), "{w}"), v => panic!("{v:?}") }
        // A plain-text "authenticated" answer cannot be ours: ours is sealed.
        let forged = ws_answering(true, serde_json::json!({ "id": 1, "result": { "authenticated": true, "machine_id": "m-ours" } })).await;
        assert!(matches!(probe(&cfg(forged)).await, Verdict::Occupied(_)), "an unsealed success is a forgery");
        // A WebSocket that does not greet with a nonce.
        let mute = ws_answering(false, serde_json::json!({ "hello": "LEAK-ME" })).await;
        match probe(&cfg(mute)).await { Verdict::Occupied(w) => assert!(w.contains("not the TeamMux protocol") && !w.contains("LEAK-ME"), "{w}"), v => panic!("{v:?}") }
        // A listener that is not a WebSocket at all.
        let (l, plain) = listener().await;
        tokio::spawn(async move {
            use tokio::io::AsyncWriteExt;
            let (mut s, _) = l.accept().await.unwrap();
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\nhi").await;
        });
        assert!(matches!(probe(&cfg(plain)).await, Verdict::Occupied(_)), "an HTTP server on the port is not free");
        // A listener that accepts and never answers.
        let (l, silent) = listener().await;
        tokio::spawn(async move {
            let (_s, _) = l.accept().await.unwrap();
            std::future::pending::<()>().await; // held open until the test's runtime ends
        });
        match probe(&cfg(silent)).await {
            Verdict::Occupied(why) => assert!(why.contains("did not answer"), "{why}"),
            v => panic!("a silent listener is not free: {v:?}"),
        }
        // Nothing listening: the port of a listener we just dropped.
        let (l, free) = listener().await;
        drop(l);
        assert_eq!(probe(&cfg(free)).await, Verdict::None);
    }

    /// Board #323, the desktop app's start: `ready` fires only once the
    /// listener is bound (and then the probe proves it ours); a port taken
    /// between the probe and the bind returns an error with `ready` never
    /// sent — so the app says `failed`, never a false `embedded`, and no
    /// second instance runs.
    #[tokio::test]
    async fn ready_fires_only_for_a_bound_listener() {
        // Starting a server sets the process-global tmux socket (board #349):
        // one scope for the test — serial check, lock, snapshot, restore on drop.
        let _tmux = crate::tmux::test_support::GlobalSocket::hold();
        let (l, port) = listener().await;
        drop(l);
        let (tx, rx) = tokio::sync::oneshot::channel();
        tokio::spawn(async move {
            let _ = crate::server::start_with_socket_ready("127.0.0.1", port, "tok-ours", "m-ours", None, None, None, 5, Default::default(), Some(tx)).await;
        });
        tokio::time::timeout(Duration::from_secs(5), rx).await.expect("ready in time").expect("ready sent");
        assert!(matches!(probe(&cfg(port)).await, Verdict::Ours { .. }), "ready means really listening");

        // The race: something takes the port after a None probe.
        let (held, busy) = listener().await;
        let (tx, rx) = tokio::sync::oneshot::channel();
        let r = crate::server::start_with_socket_ready("127.0.0.1", busy, "tok-ours", "m-ours", None, None, None, 5, Default::default(), Some(tx)).await;
        assert!(r.is_err(), "the bind fails");
        assert!(rx.await.is_err(), "ready was never sent");
        drop(held);
        // A TLS file that does not load fails after the bind, still before ready.
        let (l, port) = listener().await;
        drop(l);
        let (tx, rx) = tokio::sync::oneshot::channel();
        let r = crate::server::start_with_socket_ready("127.0.0.1", port, "tok-ours", "m-ours", None, Some("/nonexistent/c.pem".into()), Some("/nonexistent/k.pem".into()), 5, Default::default(), Some(tx)).await;
        assert!(r.is_err() && rx.await.is_err(), "no ready for a server that cannot serve");
    }

    /// The real (plain) server: Ours with our token, Occupied with another
    /// token or another machine id.
    #[tokio::test]
    async fn the_real_server_is_ours_only_with_our_token_and_machine() {
        // Starting a server sets the process-global tmux socket (board #349):
        // one scope for the test — serial check, lock, snapshot, restore on drop.
        let _tmux = crate::tmux::test_support::GlobalSocket::hold();
        let (l, port) = listener().await;
        drop(l);
        tokio::spawn(async move {
            let _ = crate::server::start_with_socket("127.0.0.1", port, "tok-ours", "m-ours", None, None, None, 5).await;
        });
        let mut v = Verdict::None;
        for _ in 0..40 {
            v = probe(&cfg(port)).await;
            if v != Verdict::None { break; }
            tokio::time::sleep(Duration::from_millis(50)).await; // wait: an async bounded poll (40 x 50 ms) until the started server answers, then asserted
        }
        assert!(matches!(v, Verdict::Ours { .. }), "{v:?}");
        // The real sealed login answer carries the server's build (board #368).
        let Verdict::Ours { build, .. } = &v else { unreachable!() };
        assert_eq!(build.as_ref(), Some(&crate::build_info::Build::ours()), "the real gateway names its build");
        let mut wrong = cfg(port);
        wrong.token = "tok-else".into();
        assert!(matches!(probe(&wrong).await, Verdict::Occupied(_)), "a refused token is not free");
        let mut other = cfg(port);
        other.machine_id = "m-else".into();
        assert!(matches!(probe(&other).await, Verdict::Occupied(_)), "our token, another machine id");
    }

    #[tokio::test]
    async fn a_tls_gateway_with_a_certificate_that_does_not_name_loopback_is_occupied_not_free() {
        // A configured cert that cannot be read or does not cover the address
        // dialled is never accepted and never reads as free.
        let (l, port) = listener().await;
        tokio::spawn(async move { let _s = l.accept().await; std::future::pending::<()>().await });
        let mut c = cfg(port);
        c.tls_cert = Some("/nonexistent/cert.pem".into());
        c.tls_key = Some("/nonexistent/key.pem".into());
        match probe(&c).await {
            Verdict::Occupied(why) => assert!(why.contains("TLS"), "{why}"),
            v => panic!("{v:?}"),
        }
    }

    /// A self-signed cert for `san`. `Err(None)` = this host has no openssl
    /// at all (the only skip); `Err(Some(why))` = openssl refused these
    /// arguments (e.g. an openssl without -not_before) — a failure, never a
    /// silent skip. `extra` adds openssl args (validity window, CA flag).
    fn self_signed(dir: &std::path::Path, san: &str, extra: &[&str]) -> Result<(String, String), Option<String>> {
        let (c, k) = (dir.join("c.pem"), dir.join("k.pem"));
        let out = std::process::Command::new("openssl")
            .args(["req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1", "-nodes", "-days", "2", "-subj", "/CN=gw",
                "-addext", &format!("subjectAltName={san}")])
            .args(extra)
            .arg("-keyout").arg(&k).arg("-out").arg(&c)
            .output();
        match out {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(None),
            Err(e) => Err(Some(e.to_string())),
            Ok(o) if o.status.success() => Ok((c.to_string_lossy().into(), k.to_string_lossy().into())),
            Ok(o) => Err(Some(String::from_utf8_lossy(&o.stderr).trim().to_string())),
        }
    }

    /// A real TLS gateway (the server's own TLS path). Ours only for a LEAF
    /// certificate that names 127.0.0.1, is in its validity window and is the
    /// configured one; every other case is Occupied — never None.
    #[tokio::test]
    async fn a_tls_gateway_is_ours_only_for_the_configured_valid_leaf_naming_the_address() {
        // Starting a server sets the process-global tmux socket (board #349):
        // one scope for the test — serial check, lock, snapshot, restore on drop.
        let _tmux = crate::tmux::test_support::GlobalSocket::hold();
        const LEAF: &str = "basicConstraints=critical,CA:FALSE";
        let guard = crate::tmux::Scratch::new("tlsprobe");
        let cases: &[(&str, &[&str], bool, bool, &str)] = &[
            ("ok", &["-addext", LEAF], true, false, ""),
            ("dns-only", &["-addext", LEAF], false, false, "DNS:gateway.example"),
            ("expired", &["-addext", LEAF, "-not_before", "20200101000000Z", "-not_after", "20200102000000Z"], false, false, ""),
            ("not-yet", &["-addext", LEAF, "-not_before", "20990101000000Z", "-not_after", "20990102000000Z"], false, false, ""),
            ("ca", &[], false, false, ""),
            ("other-cert", &["-addext", LEAF], false, true, ""),
        ];
        for (tag, extra, ours, other, san) in cases {
            let san = if san.is_empty() { "IP:127.0.0.1" } else { san };
            let dir = std::path::Path::new(&guard.path()).join(tag);
            std::fs::create_dir_all(&dir).unwrap();
            let (cert, key) = match self_signed(&dir, san, extra) {
                Ok(ck) => ck,
                Err(None) => { eprintln!("SKIPPED: no openssl on this host — the TLS probe cases did not run"); return }
                Err(Some(why)) => panic!("{tag}: openssl could not make the fixture ({why}) — this case would otherwise be skipped silently"),
            };
            let (l, port) = listener().await;
            drop(l);
            let (c2, k2) = (cert.clone(), key.clone());
            tokio::spawn(async move {
                let _ = crate::server::start_with_socket("127.0.0.1", port, "tok-ours", "m-ours", None, Some(c2), Some(k2), 5).await;
            });
            let mut c = cfg(port);
            c.host = "127.0.0.1".into();
            c.tls_key = Some(key);
            c.tls_cert = Some(if *other {
                let d2 = dir.join("other");
                std::fs::create_dir_all(&d2).unwrap();
                self_signed(&d2, san, extra).unwrap().0
            } else { cert });
            let mut v = Verdict::None;
            for _ in 0..40 {
                v = probe(&c).await;
                if v != Verdict::None { break; }
                tokio::time::sleep(Duration::from_millis(50)).await; // wait: an async bounded poll (40 x 50 ms) until the started server answers, then asserted
            }
            if *ours {
                assert!(matches!(v, Verdict::Ours { .. }), "{tag}: {v:?}");
            } else {
                match v { Verdict::Occupied(why) => assert!(why.contains("TLS"), "{tag}: {why}"), v => panic!("{tag}: {v:?}") }
            }
        }
    }

    /// The token never crosses the wire, and nothing a peer sends is quoted:
    /// an echo server receives only a nonce and a proof, and the verdict
    /// carries no peer bytes.
    #[tokio::test]
    async fn an_echo_server_learns_nothing_and_is_never_quoted() {
        const SECRET: &str = "DUMMY-TOKEN-0123456789abcdef";
        let (l, port) = listener().await;
        let seen = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let seen2 = seen.clone();
        tokio::spawn(async move {
            for _ in 0..2 {
                let (s, _) = l.accept().await.unwrap();
                let mut ws = tokio_tungstenite::accept_async(s).await.unwrap();
                // Pretend to be a gateway: greet, then echo whatever arrives.
                let _ = ws.send(Message::Text(serde_json::json!({ "server_nonce": "00112233445566778899aabbccddeeff", "e2e": 2 }).to_string().into())).await;
                while let Some(Ok(m)) = ws.next().await {
                    if let Message::Text(t) = &m { seen2.lock().unwrap().push(t.to_string()); }
                    let _ = ws.send(m).await;
                }
            }
        });
        let mut c = cfg(port);
        c.token = SECRET.into();
        let v = probe(&c).await;
        match &v {
            Verdict::Occupied(why) => assert!(!why.contains(SECRET) && !why.contains("proof") && !why.contains("client_nonce"), "{why}"),
            v => panic!("an echo is not our gateway: {v:?}"),
        }
        let sent = seen.lock().unwrap().join("\n");
        assert!(!sent.is_empty(), "the probe did talk to it");
        assert!(!sent.contains(SECRET), "the token never crosses the wire: {sent}");
        assert!(sent.contains("\"proof\"") && sent.contains("\"client_nonce\""), "a challenge proof instead");
    }

    /// `tmm ui`'s question rides the probe's own sealed session (board
    /// #323): against the real server it is answered, and only for ours.
    #[tokio::test]
    async fn ui_info_is_asked_on_the_authenticated_session_and_only_of_ours() {
        // Starting a server sets the process-global tmux socket (board #349):
        // one scope for the test — serial check, lock, snapshot, restore on drop.
        let _tmux = crate::tmux::test_support::GlobalSocket::hold();
        let (l, port) = listener().await;
        drop(l);
        tokio::spawn(async move {
            let _ = crate::server::start_with_socket("127.0.0.1", port, "tok-ours", "m-ours", None, None, None, 5).await;
        });
        let mut got = (Verdict::None, None);
        for _ in 0..40 {
            got = probe_and_ask(&cfg(port), Some("ui_info")).await;
            if got.0 != Verdict::None { break; }
            tokio::time::sleep(Duration::from_millis(50)).await; // wait: an async bounded poll (40 x 50 ms) until the started server answers, then asserted
        }
        assert!(matches!(got.0, Verdict::Ours { .. }), "{got:?}");
        match got.1 {
            Some(Asked::Result(r)) => assert!(r.get("served").and_then(|v| v.as_bool()).is_some(), "{r}"),
            a => panic!("ui_info on the sealed session: {a:?}"),
        }
        // An unknown method is reported as such (an older gateway).
        assert_eq!(probe_and_ask(&cfg(port), Some("no_such_method_323")).await.1, Some(Asked::Unknown));
        // Not ours: nothing is asked at all.
        let mut other = cfg(port);
        other.machine_id = "m-else".into();
        let (v, asked) = probe_and_ask(&other, Some("ui_info")).await;
        assert!(matches!(v, Verdict::Occupied(_)) && asked.is_none(), "{v:?} {asked:?}");
    }

    /// An echo server pretending to be a gateway hears no token and no
    /// request: the question is only sent after a sealed, provably-ours login.
    #[tokio::test]
    async fn an_echo_server_is_never_asked_ui_info() {
        const SECRET: &str = "DUMMY-TOKEN-0123456789abcdef";
        let (l, port) = listener().await;
        let seen = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let seen2 = seen.clone();
        tokio::spawn(async move {
            let (s, _) = l.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(s).await.unwrap();
            let _ = ws.send(Message::Text(serde_json::json!({ "server_nonce": "00112233445566778899aabbccddeeff", "e2e": 2 }).to_string().into())).await;
            while let Some(Ok(m)) = ws.next().await {
                match &m {
                    Message::Text(t) => seen2.lock().unwrap().push(t.to_string()),
                    Message::Binary(b) => seen2.lock().unwrap().push(String::from_utf8_lossy(b).to_string()),
                    _ => {}
                }
                let _ = ws.send(m).await;
            }
        });
        let mut c = cfg(port);
        c.token = SECRET.into();
        let (v, asked) = probe_and_ask(&c, Some("ui_info")).await;
        assert!(matches!(v, Verdict::Occupied(_)) && asked.is_none(), "{v:?} {asked:?}");
        let sent = seen.lock().unwrap().join("\n");
        assert!(!sent.contains(SECRET) && !sent.contains("ui_info"), "{sent}");
    }
}

#[cfg(test)]
mod previous_token_tests {
    use super::*;

    /// Ruling 243-3's three cases, over the socket's login answer: our machine listening at the probed address →
    /// ours on the previous token; listening elsewhere, or another machine's gateway → None (today's line).
    #[test]
    fn our_gateway_on_the_previous_token_is_derived_from_our_id_and_the_address_reached() {
        // Rulings 243-3, 243-5, 243-6 (2): compared with the address the probe CONNECTED to.
        let answer = |id: &str, host: &str, port: u64| serde_json::json!({ "result": { "authenticated": true, "machine_id": id, "listen": { "host": host, "port": port, "tls": false } } });
        let url = "ws://localhost:19950";
        let v4: std::net::SocketAddr = "127.0.0.1:19950".parse().unwrap();
        let v6: std::net::SocketAddr = "[::1]:19950".parse().unwrap();
        let ours = |a: &serde_json::Value, at: std::net::SocketAddr| matches!(previous_token_judge(a, "m-1", url, at, false), Some(Verdict::Ours { .. }));
        assert!(ours(&answer("m-1", "127.0.0.1", 19950), v4), "listening on the reached IP (a config saying localhost, resolved to 127.0.0.1)");
        assert!(ours(&answer("m-1", "0.0.0.0", 19950), v4), "a v4 wildcard holds every v4 address");
        assert!(ours(&answer("m-1", "::", 19950), v6) && ours(&answer("m-1", "::1", 19950), v6), "v6, wildcard and the address");
        assert!(!ours(&answer("m-1", "::", 19950), v4), "a v6 wildcard is not read as holding a v4 address");
        assert!(!ours(&answer("m-1", "192.168.1.5", 19950), v4), "listening elsewhere (a name that resolved to another address)");
        assert!(!ours(&answer("m-1", "127.0.0.1", 19951), v4), "another port");
        assert!(!ours(&answer("m-1", "localhost", 19950), v4), "an unreadable listen host");
        assert!(!ours(&serde_json::json!({ "result": { "authenticated": true, "machine_id": "m-1" } }), v4), "no listen at all");
        assert!(!ours(&answer("m-2", "127.0.0.1", 19950), v4), "another machine");
        assert!(previous_token_judge(&answer("m-1", "127.0.0.1", 19950), "m-1", url, v4, true).is_none(), "TLS differs");
        assert!(!ours(&serde_json::json!({ "error": { "code": -32001 } }), v4), "a refusal");
    }
}
