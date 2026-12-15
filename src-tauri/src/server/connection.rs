//! One client connection: WS accept (with the HTTP download peel-off),
//! auth + optional E2E handshake, the request/push pump, heartbeat, and
//! the per-subscription capture loop. Split from server.rs 2026-07-22 —
//! content unchanged.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;

use tokio::net::TcpStream;
use tokio::sync::Mutex;
use tokio_tungstenite::{accept_async_with_config, tungstenite::Message, tungstenite::protocol::WebSocketConfig};

use futures_util::{SinkExt, StreamExt};
use hmac::{Hmac, Mac};
use rand::RngCore;
use sha2::Sha256;

use crate::tmux;

use super::download::handle_http_download;
use super::rpc::{handle_request, handle_subscribe, handle_unsubscribe, Request, Response, Subscriptions, ERR_AUTH, ERR_INTERNAL, ERR_PARSE};
use super::wire::{decode_wire_payload, derive_key, derive_session_keys, encode_wire_payload, hex_to_bytes, provided_token_matches, RecvHalf, SendHalf, E2E_VERSION};
use super::{AuthTracker, NotificationHub, Outbound, ResizeTracker,
    AUTH_LOCKOUT_SECS, AUTH_TRACKER_GC_AFTER_SECS, CONN_ID_COUNTER, MAX_AUTH_FAILURES,
    MAX_CAPTURE_FAILURES, SUBSCRIPTION_POLL_MS};

/// Board #297b: the refusal of `hub_wake_task` to a peer that is not the local socket.
pub(super) const TASK_LOCAL_ONLY: &str = "a repeating command is set only on this machine's local socket (tmm task start --every); nothing was set";

const WS_MAX_MESSAGE_BYTES: usize = 80 * 1024 * 1024;
const WS_MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;
/// Before auth a peer has proven nothing, so it gets a small budget: the
/// handshake is two frames of a few hundred bytes, and a connection that has
/// not authenticated within the deadline is closed. Without these, N idle
/// sockets each hold a connection's tasks and an 80 MB message allowance on a
/// port that listens on 0.0.0.0 by default.
const PRE_AUTH_MAX_MESSAGE_BYTES: usize = 8 * 1024;
const AUTH_DEADLINE_SECS: u64 = 10;
/// The keepalive: a ping every 15 s; no pong for 45 s tears the connection down.
const PING_INTERVAL_SECS: u64 = 15;
const PING_DEADLINE_SECS: u64 = 45;

/// (ping interval, ping deadline, auth deadline) in seconds: the constants
/// above. A test shortens them (`TestTimings`), so the disconnect reasons
/// those deadlines give are pinned without a minute of waiting (board #417);
/// a build that ships has no override.
#[cfg(not(test))]
fn timings() -> (u64, u64, u64) {
    (PING_INTERVAL_SECS, PING_DEADLINE_SECS, AUTH_DEADLINE_SECS)
}
#[cfg(test)]
pub(super) static TEST_TIMINGS: std::sync::Mutex<(u64, u64, u64)> = std::sync::Mutex::new((PING_INTERVAL_SECS, PING_DEADLINE_SECS, AUTH_DEADLINE_SECS));
#[cfg(test)]
fn timings() -> (u64, u64, u64) {
    *TEST_TIMINGS.lock().unwrap()
}

/// Configure aggressive TCP keepalive on a freshly accepted connection.
///
/// Why: home routers / cellular NAT gateways drop "idle" TCP entries from
/// their state tables after as little as ~30 s. Without keepalive the next
/// packet hits a dropped entry, the gateway sends RST, and the WebSocket
/// dies with a 1006 abnormal close (ECONNRESET on the server side).
///
/// We already have a 15 s WebSocket PING — but that runs in user space and
/// may queue behind other traffic, drift past 30 s in adverse scheduling,
/// or fail to reach the gateway when buffered. TCP keepalive is a kernel
/// timer emitting empty ACK packets that **always** count as activity to
/// stateful firewalls. Combining both is a small belt-and-suspenders.
///
/// Tunables:
///   IDLE = 20 s — start sending probes after 20 s without any data on
///                 the socket. Far below the typical 30–60 s NAT idle
///                 threshold.
///   INTERVAL = 5 s — probe every 5 s if the first one didn't ack.
///   COUNT = OS default (typically 3–9). The connection is considered
///          dead after IDLE + INTERVAL × COUNT, so ~35 s worst case.
pub(super) fn enable_tcp_keepalive(stream: &TcpStream) {
    use socket2::{SockRef, TcpKeepalive};
    let ka = TcpKeepalive::new()
        .with_time(std::time::Duration::from_secs(20))
        .with_interval(std::time::Duration::from_secs(5));
    let sock = SockRef::from(stream);
    if let Err(e) = sock.set_tcp_keepalive(&ka) {
        eprintln!("⚠️  failed to enable TCP keepalive: {}", e);
    }
}

pub(super) fn ws_config() -> WebSocketConfig {
    let mut cfg = WebSocketConfig::default();
    cfg.max_message_size = Some(WS_MAX_MESSAGE_BYTES);
    cfg.max_frame_size = Some(WS_MAX_FRAME_BYTES);
    cfg
}

async fn subscription_loop(
    out_tx: tokio::sync::mpsc::UnboundedSender<Outbound>,
    subs: Subscriptions,
    snapshots_inflight: Arc<std::sync::atomic::AtomicUsize>,
) {
    let mut interval = tokio::time::interval(std::time::Duration::from_millis(SUBSCRIPTION_POLL_MS));
    let mut fail_counts: HashMap<String, u32> = HashMap::new();
    loop {
        interval.tick().await;
        // Backpressure: latest-frame-wins. While a previous snapshot is still
        // queued or being written to a slow socket, skip the whole tick —
        // don't even run the tmux captures. The next tick after the link
        // drains captures *current* content, so the client always converges
        // on the freshest frame instead of replaying a backlog of stale ones.
        if snapshots_inflight.load(std::sync::atomic::Ordering::Acquire) > 0 {
            continue;
        }
        let targets: Vec<(String, String)> = {
            let map = subs.lock().await;
            map.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
        };
        if targets.is_empty() {
            continue;
        }
        for (target, prev) in targets {
            let t = target.clone();
            let t2 = target.clone();
            let (new_content, cursor, trailing_trimmed, current_cmd) = match tokio::task::spawn_blocking(move || {
                // Get cursor first for pane width, then capture content immediately after
                // to minimize race window between the two tmux calls
                let info = tmux::cursor_info_with_cmd(&t2).unwrap_or((0, 0, 24, 80, String::new()));
                let (content, trailing) = tmux::capture_pane_with_width(&t, None, info.3)?;
                // Re-read cursor to get position matching the captured content.
                // Reuse the previous current_cmd — its value rarely flips
                // mid-tick and one tmux call is cheaper than two.
                let info2 = tmux::cursor_info_with_cmd(&t2).unwrap_or(info.clone());
                Ok::<_, String>((content, (info2.0, info2.1, info2.2, info2.3), trailing, info2.4))
            })
            .await
            {
                Ok(Ok(v)) => {
                    fail_counts.remove(&target);
                    v
                }
                _ => {
                    let count = fail_counts.entry(target.clone()).or_insert(0);
                    *count += 1;
                    if *count >= MAX_CAPTURE_FAILURES {
                        subs.lock().await.remove(&target);
                        fail_counts.remove(&target);
                        // Notify client that pane is gone
                        let msg = serde_json::json!({
                            "id": null,
                            "method": "pane_closed",
                            "params": { "target": target }
                        });
                        let _ = out_tx.send(Outbound::Encrypted(serde_json::to_string(&msg).unwrap()));
                    }
                    continue;
                }
            };
            // state_key is only used for change detection; including the
            // current command makes "command changed but content didn't"
            // (rare but possible: `clear` + new shell prompt) a real diff.
            let state_key = format!(
                "{}\x00{},{},{},{}\x00{}",
                new_content, cursor.0, cursor.1, cursor.2, cursor.3, current_cmd
            );
            if state_key == prev {
                continue;
            }
            subs.lock()
                .await
                .insert(target.clone(), state_key);
            let content_changed = !prev.is_empty()
                && prev.split('\x00').next().unwrap_or("") != new_content;
            // Detect command changes by comparing the third \x00-delimited
            // segment. Empty `prev` means first push → always include cmd.
            let prev_cmd = prev.split('\x00').nth(2).unwrap_or("");
            let cmd_changed = prev.is_empty() || prev_cmd != current_cmd;
            // Send raw tmux cursor position + trailing trimmed count for xterm.js row mapping
            let cursor_obj = serde_json::json!({ "x": cursor.0, "y": cursor.1, "w": cursor.3, "h": cursor.2, "t": trailing_trimmed });
            // Only include current_command when it actually changed, to keep
            // the hot path frame ~zero bytes heavier than before.
            let mut params = serde_json::Map::new();
            params.insert("target".into(), serde_json::Value::String(target.clone()));
            if content_changed || prev.is_empty() {
                params.insert("content".into(), serde_json::Value::String(new_content));
            }
            params.insert("cursor".into(), cursor_obj);
            if cmd_changed {
                params.insert("current_command".into(), serde_json::Value::String(current_cmd));
                // The pane's agent rides with every command change (board
                // #260): the terminal's keyboard overlay asks "is this a chat
                // TUI?", and that verdict has ONE definition — the listing's
                // process-derived `TmuxPane::agent` — not a second matcher in
                // the client over a process name. Once per change, not per frame.
                let t = target.clone();
                let agent = tokio::task::spawn_blocking(move || tmux::pane_agent(&t)).await.ok().flatten();
                params.insert("agent".into(), agent.map_or(serde_json::Value::Null, |a| serde_json::Value::String(a.into())));
            }
            let msg = serde_json::json!({
                "id": null,
                "method": "pane_output",
                "params": params,
            });
            // Increment BEFORE send: the send task decrements after the
            // frame hits the socket, so the counter can never be observed
            // at 0 while a snapshot is actually pending.
            snapshots_inflight.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
            if out_tx.send(Outbound::Snapshot(serde_json::to_string(&msg).unwrap())).is_err() {
                snapshots_inflight.fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
                return; // receiver has shut down
            }
        }
    }
}

/// Who is on the other end, as the accept site knows it (board #440). A TCP
/// peer has an address and is subject to the per-IP auth lockout; a `Local`
/// peer came through the gateway's own 0600 Unix socket and is not: it
/// neither checks the lockout, nor counts a failure into it, nor clears a TCP
/// counter by succeeding. No made-up 127.0.0.1 stands in for it.
///
/// `Forwarded` (board #441) is a TCP peer inside `trusted_proxies` whose
/// request named its client in X-Forwarded-For: the lockout is keyed by that
/// client, decided once in `dispatch` from the request head
/// (`client_ip::lockout_key`), and every check, count and clear uses it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Peer {
    Tcp(SocketAddr),
    Forwarded { via: SocketAddr, client: std::net::IpAddr },
    Local,
}

impl Peer {
    /// The peer's KIND as one word, no address (board #269 row 2): what the frame log says of who read.
    pub(super) fn kind(&self) -> &'static str {
        match self {
            Peer::Tcp(_) => "tcp",
            Peer::Forwarded { .. } => "forwarded",
            Peer::Local => "local",
        }
    }

    /// The lockout's key, for the peers it applies to.
    fn tracked_ip(&self) -> Option<std::net::IpAddr> {
        match self {
            Peer::Tcp(a) => Some(super::client_ip::canonical(a.ip())),
            Peer::Forwarded { client, .. } => Some(*client),
            Peer::Local => None,
        }
    }
}

impl std::fmt::Display for Peer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Peer::Tcp(a) => write!(f, "{a}"),
            Peer::Forwarded { via, client } => write!(f, "{client} (via {via})"),
            Peer::Local => f.write_str("local socket"),
        }
    }
}

/// What every connection shares with the server (board #151): built once at
/// the accept site and cloned per connection — every member is an `Arc` or a
/// `Copy`, so the clone is six pointer bumps. Per-connection facts (`addr`,
/// `conn_id`, the start instant) stay positional: they are minted at
/// different points of the accept path, not shared.
#[derive(Clone)]
pub struct ConnContext {
    pub token: Arc<String>,
    /// The door keys (board #234): the labelled subkeys of the gateway's K that sign `/dl`,
    /// `/up` and the scope door. The token is for the login only.
    pub doors: Arc<super::keys::DoorKeys>,
    pub machine_id: Arc<String>,
    pub auth_tracker: AuthTracker,
    pub resize_tracker: ResizeTracker,
    pub grace_secs: u64,
    pub notifications: NotificationHub,
    /// What a LOCAL login is told about the gateway it reached (board #440):
    /// this config's TCP port and canonical config dir, recorded at bind, so a
    /// tmm can refuse a socket that is not its own config's gateway.
    pub endpoint: Arc<serde_json::Value>,
    /// Whose X-Forwarded-For the lockout believes (board #441), from
    /// config.toml at start; `Off` keys every TCP login by its peer.
    pub trusted_proxies: Arc<super::client_ip::TrustedProxies>,
    /// The address this process's TCP listener bound (board #222), for authenticated logins only.
    pub listen: Arc<serde_json::Value>,
    /// The device road (board #236): `S` and, from S3b, the books; none before it.
    pub noise: Arc<super::noise::NoiseDoor>,
}

/// One failed login from `peer`, counted in the lockout (a TCP peer only; board #440).
async fn count_auth_failure(auth_tracker: &AuthTracker, peer: &Peer) {
    if let Some(ip) = peer.tracked_ip() {
        let mut tracker = auth_tracker.lock().await;
        let entry = tracker.entry(ip).or_insert((0, tokio::time::Instant::now()));
        if entry.1.elapsed().as_secs() >= AUTH_LOCKOUT_SECS { *entry = (0, tokio::time::Instant::now()); }
        entry.0 += 1;
        let fails = entry.0;
        drop(tracker);
        eprintln!("🚫 Auth failed from {} (attempt {})", peer, fails);
    } else {
        eprintln!("🚫 Auth failed from {} (not counted: no lockout here)", peer);
    }
}

/// Test seam (board #235): the prologues the connections of this process kept, in order.
#[cfg(test)]
pub(crate) mod test_seam {
    pub static KEPT: std::sync::Mutex<Vec<Vec<u8>>> = std::sync::Mutex::new(Vec::new());
    pub fn kept(prologue: &[u8]) {
        KEPT.lock().unwrap().push(prologue.to_vec());
    }
}

/// The running gateway's keys state for a login answer (board #234): its word only. The state reads
/// and parses config.toml, so it runs on the blocking pool, never on a runtime worker
/// (architecture.md: synchronous I/O in spawn_blocking; ruling 234-4 (5)).
async fn keys_word() -> Option<&'static str> {
    tokio::task::spawn_blocking(|| super::keys::running_state().map(|s| s.word())).await.ok().flatten()
}

pub async fn handle_connection(stream: TcpStream, addr: SocketAddr, ctx: ConnContext) {
    dispatch(stream, Peer::Tcp(addr), ctx, false).await
}

/// The one door for a connection, plain or TLS (board #323, `dispatch.rs`):
/// read the request head (bounded), route it, and hand the handler a
/// stream that replays every byte already read.
pub(super) async fn dispatch<S>(mut stream: S, peer: Peer, ctx: ConnContext, tls: bool)
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    use super::dispatch::{classify, read_head, Prefixed, Route};
    let (bytes, end) = match read_head(&mut stream).await {
        Ok(h) => h,
        Err(why) => {
            eprintln!("❌ {peer}: {why}");
            return;
        }
    };
    let route = classify(&bytes[..end]);
    // The lockout key, once, from the head already read (board #441): a TCP
    // peer inside trusted_proxies is keyed by the client its X-Forwarded-For
    // names, anything else by itself. Only a WebSocket login uses it.
    let peer = match (peer, &route) {
        (Peer::Tcp(addr), Route::WebSocket) => {
            let key = super::client_ip::lockout_key_logged(addr.ip(), &bytes[..end], &ctx.trusted_proxies);
            if key == super::client_ip::canonical(addr.ip()) { Peer::Tcp(addr) } else { Peer::Forwarded { via: addr, client: key } }
        }
        (p, _) => p,
    };
    let stream = Prefixed::new(bytes, stream);
    // The local socket is tmm's door: WebSocket only, no downloads or UI.
    match (peer, route) {
        (_, Route::WebSocket) => {}
        (Peer::Local, _) => return super::ui::bad_request(stream).await,
        // Only a WebSocket head is keyed as Forwarded; the arms say both.
        (Peer::Tcp(addr) | Peer::Forwarded { via: addr, .. }, Route::Download) => return handle_http_download(stream, addr, ctx.doors).await,
        (Peer::Tcp(_) | Peer::Forwarded { .. }, Route::Upload) => return super::upload::handle_http_upload(stream, ctx.doors).await,
        (Peer::Tcp(_) | Peer::Forwarded { .. }, Route::Static { head, target, accept }) => return super::ui::serve(stream, head, &target, &accept).await,
        (Peer::Tcp(_) | Peer::Forwarded { .. }, Route::Bad) => return super::ui::bad_request(stream).await,
    }

    let conn_id = CONN_ID_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let conn_started_at = std::time::Instant::now();
    println!("📱 Client connected{}: {} (conn_id={})", if tls { " (TLS)" } else { "" }, peer, conn_id);

    // Check if IP is locked out, and opportunistically GC old entries so
    // the tracker doesn't grow unbounded under a distributed scan. A local
    // peer has no IP and is never locked out (board #440).
    if let Some(ip) = peer.tracked_ip() {
        let mut tracker = ctx.auth_tracker.lock().await;
        tracker.retain(|_ip, (_fails, since)| {
            since.elapsed().as_secs() < AUTH_TRACKER_GC_AFTER_SECS
        });
        if let Some((fails, since)) = tracker.get(&ip) {
            if *fails >= MAX_AUTH_FAILURES && since.elapsed().as_secs() < AUTH_LOCKOUT_SECS {
                eprintln!("🚫 Rejected {} (locked out, {} failures)", peer, fails);
                return;
            }
        }
    }

    let ws_stream = match accept_async_with_config(stream, Some(ws_config())).await {
        Ok(ws) => ws,
        Err(e) => {
            eprintln!("❌ {} handshake failed for {}: {}", if tls { "WSS" } else { "WebSocket" }, peer, e);
            return;
        }
    };

    handle_connection_ws(ws_stream, peer, ctx, conn_id, conn_started_at).await;
}

pub(super) async fn handle_connection_ws<S>(ws_stream: tokio_tungstenite::WebSocketStream<S>, peer: Peer, ctx: ConnContext, conn_id: u64, conn_started_at: std::time::Instant)
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    let ConnContext { token, doors, machine_id, auth_tracker, resize_tracker, grace_secs, notifications, endpoint, trusted_proxies, listen, noise } = ctx;
    let addr = peer;
    // Check if IP is locked out (a local peer never is, board #440).
    if let Some(ip) = peer.tracked_ip() {
        let tracker = auth_tracker.lock().await;
        if let Some((fails, since)) = tracker.get(&ip) {
            if *fails >= MAX_AUTH_FAILURES && since.elapsed().as_secs() < AUTH_LOCKOUT_SECS {
                eprintln!("🚫 Rejected {} (locked out, {} failures)", peer, fails);
                return;
            }
        }
    }

    let (ws_sender, mut receiver) = ws_stream.split();
    let subs: Subscriptions = Arc::new(Mutex::new(HashMap::new()));
    // conn_id allocated above so the "connected" log line carries it.
    let hostname = gethostname::gethostname().to_string_lossy().to_string();
    let mut authenticated = false;
    // hub message-push task (board #107): the project rooms' own broadcast
    // channel, started once right after auth succeeds and aborted on
    // disconnect. Desktop-only, like the store it reads.
    #[cfg_attr(any(target_os = "android", target_os = "ios"), allow(unused_mut))]
    let mut hub_push_handle: Option<tokio::task::JoinHandle<()>> = None;
    // Receive-side cipher lives in this task and guards strict decrypt
    // ordering. Send-side cipher is handed off to the dedicated send task
    // (below) so business tasks can finish out of order without corrupting
    // the encrypt counter.
    let mut recv_cipher: Option<RecvHalf> = None;

    // Outbound channel: every response / push goes through this single
    // consumer, which encrypts (in FIFO) and ws.send()s. That is what lets
    // multiple business tasks run in parallel — they just enqueue strings.
    let (out_tx, mut out_rx) = tokio::sync::mpsc::unbounded_channel::<Outbound>();

    // --- Send task ---
    // shutdown: raised if the send task fails. The receiver uses it to
    // break out of ws.recv() promptly so we don't sit in onmessage while
    // responses are silently piling up in the out_rx queue (whose consumer
    // is gone).
    let shutdown = Arc::new(tokio::sync::Notify::new());
    let shutdown_tx = shutdown.clone();
    // Who raised `shutdown` first (board #417): the disconnect line names it.
    let torn_down_by: Arc<std::sync::Mutex<Option<&'static str>>> = Arc::new(std::sync::Mutex::new(None));
    let torn_down_by_send = torn_down_by.clone();
    // Snapshot in-flight counter shared between the subscription loop
    // (producer, increments + skips ticks while > 0) and the send task
    // (consumer, decrements after ws.send resolves).
    let snapshots_inflight = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let snapshots_inflight_send = snapshots_inflight.clone();
    let send_task = tokio::spawn(async move {
        let mut ws_sender = ws_sender;
        let mut cipher: Option<SendHalf> = None;
        while let Some(msg) = out_rx.recv().await {
            let is_snapshot = matches!(msg, Outbound::Snapshot(_));
            let frame = match msg {
                Outbound::Plain(s) => Message::Text(s.into()),
                Outbound::InitCipher(c) => { cipher = Some(c); continue; }
                Outbound::Ping(data) => Message::Ping(data.into()),
                Outbound::Encrypted(s) | Outbound::Snapshot(s) => {
                    if let Some(ref mut c) = cipher {
                        // 1. Frame + (optionally) deflate the JSON.
                        // 2. Encrypt the framed plaintext.
                        // 3. Send as a BINARY WebSocket frame — no base64.
                        // The framing byte rides INSIDE the ciphertext so the
                        // receiver only learns it after decrypting (it's not
                        // sensitive in itself, but keeping it inside avoids
                        // any accidental side-channel where wire size +
                        // tag together leak more than wire size alone).
                        let plaintext = encode_wire_payload(&s);
                        let ciphertext = c.encrypt(&plaintext);
                        Message::Binary(ciphertext.into())
                    } else {
                        // Plain-token fallback (no session cipher). Stays
                        // TEXT + raw JSON — same as before this change. We
                        // never compress here; the path is reserved for
                        // legacy http:// clients without Web Crypto, and
                        // simplicity matters more than bytes.
                        Message::Text(s.into())
                    }
                }
            };
            let send_result = ws_sender.send(frame).await;
            // Decrement regardless of send outcome — on error we break and
            // the connection tears down, but a clean counter avoids the
            // subscription loop spinning on a stale "in flight" forever if
            // teardown is slow.
            if is_snapshot {
                snapshots_inflight_send.fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
            }
            if send_result.is_err() {
                break;
            }
        }
        // Channel closed OR ws.send failed. Either way, whoever's still
        // writing to out_tx should stop as soon as possible — tell the
        // receiver to bail.
        torn_down_by_send.lock().unwrap().get_or_insert("our send failed");
        shutdown_tx.notify_waiters();
    });

    // Step 1: Send server_nonce (plain, pre-cipher). `e2e` advertises the
    // newest handshake this server speaks; a client that understands it asks
    // for it in its auth params, an older client ignores the field and gets v1.
    // Board #235: `version` and `auth` too (`wire::greeting`), and the frame's
    // text is kept EXACTLY as sent: its bytes are the Noise prologue (#236).
    let mut server_nonce = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut server_nonce);
    let greeting = super::wire::greeting(&server_nonce, noise.kinds());
    let prologue = super::wire::noise_prologue(&greeting);
    #[cfg(test)]
    test_seam::kept(&prologue);
    // Board #236: a device-road login between message 2 and its confirmation (changes nothing).
    let mut pending: Option<super::noise::Pending> = None;
    // Board #237: who this connection is, for the devices RPCs; set once, at its login.
    let mut who: Option<super::devices::Who> = None;
    // Board #237: a device-road connection ends when its device is revoked (its watcher).
    let mut revoke_watch: Option<tokio::task::JoinHandle<()>> = None;
    if out_tx.send(Outbound::Plain(greeting)).is_err() {
        return;
    }

    // Start subscription polling task (enqueues to out_tx like any task)
    let sub_handle = tokio::spawn(subscription_loop(out_tx.clone(), subs.clone(), snapshots_inflight.clone()));

    // Start keepalive: server sends WS PING every 15s; browsers auto-reply
    // with PONG in the WS layer without running app code, so this probes
    // TCP liveness without contending for the encrypt/send mutex. If we
    // haven't seen a PONG in PING_DEADLINE_SECS, assume the link is dead
    // and tell the connection to tear down.
    let last_pong_at = Arc::new(std::sync::Mutex::new(std::time::Instant::now()));
    let (ping_interval_secs, ping_deadline_secs, auth_deadline_secs) = timings();
    let ping_handle = {
        let out_tx = out_tx.clone();
        let last_pong_at = last_pong_at.clone();
        let shutdown_for_ping = shutdown.clone();
        let torn_down_by = torn_down_by.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(ping_interval_secs));
            tick.tick().await; // discard immediate first tick
            loop {
                tick.tick().await;
                let elapsed = last_pong_at.lock().unwrap().elapsed().as_secs();
                if elapsed > ping_deadline_secs {
                    eprintln!("💀 ping deadline exceeded ({}s > {}s) conn_id={}; tearing down", elapsed, ping_deadline_secs, conn_id);
                    torn_down_by.lock().unwrap().get_or_insert("our ping deadline (no pong)");
                    shutdown_for_ping.notify_waiters();
                    return;
                }
                if out_tx.send(Outbound::Ping(b"hb".to_vec())).is_err() {
                    return; // send task gone
                }
            }
        })
    };

    let auth_deadline = tokio::time::sleep(std::time::Duration::from_secs(auth_deadline_secs));  // wait: the client logs in within auth_deadline_secs, or the connection is closed
    tokio::pin!(auth_deadline);
    // Why this connection ended, for the disconnect line (board #417). Set
    // where the loop is left; none set = the peer ended the stream.
    let mut why: Option<String> = None;
    while let Some(msg) = tokio::select! {
        m = receiver.next() => m,
        _ = shutdown.notified() => {
            // The send task died, or our ping deadline fired.
            why = Some(torn_down_by.lock().unwrap().unwrap_or("our send failed").to_string());
            None
        }
        _ = &mut auth_deadline, if !authenticated => {
            eprintln!("⏱️  no auth within {}s from {} conn_id={}; closing", auth_deadline_secs, addr, conn_id);
            why = Some("our auth deadline".into());
            None
        }
    } {
        let msg = match msg {
            Ok(m) => m,
            Err(e) => {
                // Ruling 236-12 (2): with a device login pending, a frame the WebSocket layer
                // refuses (too large, malformed, not UTF-8) is a wrong frame in the confirmation's
                // place: counted once. A transport that simply ends is not a frame (236-9).
                // An ALLOW-LIST of frames that ARRIVED and were refused (ruling 236-13); anything
                // else, an unknown variant included, is an end and not counted. tungstenite 0.26.2
                // reads a stream that ends with no close frame as
                // Protocol(ResetWithoutClosingHandshake) and a TCP reset as Io: both are ends.
                use tokio_tungstenite::tungstenite::{error::ProtocolError as P, Error as WsError};
                let wrong_frame = match &e {
                    // A message or frame past the size limits.
                    WsError::Capacity(_) => true,
                    // A text frame that is not UTF-8.
                    WsError::Utf8 => true,
                    // A frame that arrived malformed: reserved bits set, unmasked from a client, a
                    // fragmented or oversized control frame, an unknown opcode or frame type, a
                    // continuation with nothing to continue or a fragment expected and not sent, a
                    // close frame whose code is invalid.
                    WsError::Protocol(
                        P::NonZeroReservedBits
                        | P::UnmaskedFrameFromClient
                        | P::FragmentedControlFrame
                        | P::ControlFrameTooBig
                        | P::UnknownControlFrameType(_)
                        | P::UnknownDataFrameType(_)
                        | P::UnexpectedContinueFrame
                        | P::ExpectedFragment(_)
                        | P::InvalidOpcode(_)
                        | P::InvalidCloseSequence,
                    ) => true,
                    _ => false,
                };
                if wrong_frame && pending.take().is_some() {
                    count_auth_failure(&auth_tracker, &peer).await;
                }
                why = Some(read_error_reason(&e));
                // Annotate with conn_id + how long the connection had been
                // up. This is the path that fires on TCP RST / network
                // teardown; the "uptime" number is the most useful clue
                // when chasing NAT-dropped sessions.
                let up = conn_started_at.elapsed().as_secs();
                eprintln!(
                    "❌ Read error from {} (conn_id={}, authed={}, up={}s): {}",
                    addr, conn_id, authenticated, up, e
                );
                break;
            }
        };

        // Resolve every data-frame variant to plaintext JSON, then run the
        // existing request pipeline below. Control frames (Close/Ping/Pong)
        // fall through to the inner match.
        let plaintext: Option<String> = match &msg {
            Message::Text(text) => {
                // Ruling 236-12 (2): with a device login pending, ANY text frame (an oversized one
                // too) is a wrong frame in the confirmation's place: counted once, then closed.
                if pending.take().is_some() {
                    count_auth_failure(&auth_tracker, &peer).await;
                    eprintln!("❌ Text frame in place of the device confirmation from {} conn_id={}; closing", addr, conn_id);
                    why = Some("a text frame on the device road".into());
                    break;
                }
                if !authenticated && text.len() > PRE_AUTH_MAX_MESSAGE_BYTES {
                    eprintln!("❌ {} byte frame before auth from {} conn_id={}; closing", text.len(), addr, conn_id);
                    why = Some("oversized frame before auth".into());
                    break;
                }
                if recv_cipher.as_ref().is_some_and(|c| c.is_noise()) {
                    // Board #236: the device road speaks binary only (ruling 236-8 (3)).
                    eprintln!("❌ Text frame on the device road from {} conn_id={}; closing", addr, conn_id);
                    why = Some("a text frame on the device road".into());
                    break;
                }
                if let Some(ref mut rc) = recv_cipher {
                    // Legacy: text + base64-encoded ciphertext + raw JSON
                    // plaintext. Kept for any old clients still using it;
                    // the new wire path goes through Message::Binary.
                    use base64::Engine;
                    let ct = base64::engine::general_purpose::STANDARD.decode(text.as_bytes()).unwrap_or_default();
                    match rc.decrypt(&ct) {
                        Ok(pt) => Some(String::from_utf8_lossy(&pt).to_string()),
                        Err(_) => { eprintln!("❌ Decrypt failed (text path) from {} conn_id={}", addr, conn_id); why = Some("decrypt failed".into()); break; }
                    }
                } else {
                    Some(text.to_string())
                }
            }
            Message::Binary(bytes) if pending.is_some() => {
                // Board #236: the initiator's first transport message CONFIRMS the device-road
                // login; only now does anything change (plan § 4 "When a handshake counts").
                let p = pending.take().expect("pending checked");
                // Subscribed BEFORE the confirmation writes, so a revoke right after it is seen.
                let revokes = super::devices::subscribe();
                let (door, first) = (noise.clone(), bytes.to_vec());
                let confirmed = tokio::task::spawn_blocking(move || p.confirm(&door, &first)).await.ok().flatten();
                let Some((login, rc, sc)) = confirmed else {
                    count_auth_failure(&auth_tracker, &peer).await;
                    why = Some("auth refused (device login not confirmed)".into());
                    break;
                };
                let device = login.device.clone();
                who = Some(if peer == Peer::Local { super::devices::Who::Local } else { super::devices::Who::Device { id: login.device.clone(), key: login.key } });
                revoke_watch = Some(tokio::spawn(super::devices::watch_revoke(revokes, device.clone(), shutdown.clone(), torn_down_by.clone())));
                authenticated = true;
                if let Some(ip) = peer.tracked_ip() { auth_tracker.lock().await.remove(&ip); }
                recv_cipher = Some(rc);
                let _ = out_tx.send(Outbound::InitCipher(sc));
                let mut result = serde_json::json!({"authenticated":true,"machine_id":*machine_id,"hostname":&hostname,"device":device,"rotate":login.rotate,"build":crate::build_info::json(),"caps":super::login_caps(true),"lockout":trusted_proxies.describe(),"listen":*listen,"keys":keys_word().await});
                if peer == Peer::Local { result["endpoint"] = (*endpoint).clone(); }
                let _ = out_tx.send(Outbound::Encrypted(serde_json::to_string(&serde_json::json!({ "result": result })).unwrap()));
                #[cfg(not(any(target_os = "android", target_os = "ios")))]
                {
                    hub_push_handle = Some(tokio::spawn(super::hub_rpc::hub_push_loop(out_tx.clone())));
                }
                continue;
            }
            Message::Binary(bytes) => {
                // New wire: binary ciphertext, plaintext = framing byte +
                // (optionally deflated) JSON. Auth must already be set up.
                let Some(rc) = recv_cipher.as_mut() else {
                    eprintln!("❌ Binary frame before auth from {} conn_id={}", addr, conn_id);
                    why = Some("binary frame before auth".into());
                    break;
                };
                match rc.decrypt(bytes) {
                    Ok(pt) => match decode_wire_payload(&pt) {
                        Ok(s) => Some(s),
                        Err(e) => { eprintln!("❌ Wire decode failed from {} conn_id={}: {}", addr, conn_id, e); why = Some("wire decode failed".into()); break; }
                    },
                    Err(_) => { eprintln!("❌ Decrypt failed (binary path) from {} conn_id={} bytes_len={}", addr, conn_id, bytes.len()); why = Some("decrypt failed".into()); break; }
                }
            }
            _ => None,
        };

        if let Some(plaintext) = plaintext {
                let req = match serde_json::from_str::<Request>(&plaintext) {
                    Ok(r) => r,
                    Err(e) => {
                        let r = Response::err(None, ERR_PARSE, format!("invalid JSON: {}", e));
                        let _ = out_tx.send(if recv_cipher.is_some() {
                            Outbound::Encrypted(serde_json::to_string(&r).unwrap())
                        } else {
                            Outbound::Plain(serde_json::to_string(&r).unwrap())
                        });
                        continue;
                    }
                };

                if !authenticated {
                    // Auth must stay strictly serial (it sets up the ciphers).
                    if req.method != "auth" {
                        let r = Response::err(req.id, ERR_AUTH, "auth required — send {\"method\":\"auth\",\"params\":{\"token\":\"...\"}} first".into());
                        let _ = out_tx.send(Outbound::Plain(serde_json::to_string(&r).unwrap()));
                        why = Some("a request before auth".into());
                        break;
                    }
                    if let Some(kind) = req.params.get("kind") {
                        // Board #236: the device road (`device`, `pair`). Message 1 is read under
                        // S and the greeting's prologue; message 2 answers as one plain frame.
                        let kind = kind.as_str().unwrap_or("");
                        let m1 = req.params.get("noise").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        // The books read state.db: on the blocking pool (ruling 237-1 (b)).
                        let (door, kind, pro) = (noise.clone(), kind.to_string(), prologue.clone());
                        let answered = tokio::task::spawn_blocking(move || super::noise::respond(&door, &kind, &m1, &pro)).await.unwrap_or(Err(super::noise::Refused::Handshake));
                        match answered {
                            Ok((m2, p)) => {
                                pending = Some(p);
                                let _ = out_tx.send(Outbound::Plain(serde_json::json!({ "noise": hex::encode(m2) }).to_string()));
                                continue;
                            }
                            Err(r) => {
                                count_auth_failure(&auth_tracker, &peer).await;
                                let resp = Response::err(req.id, ERR_AUTH, r.say().into());
                                let _ = out_tx.send(Outbound::Plain(serde_json::to_string(&resp).unwrap()));
                                why = Some(format!("auth refused ({})", r.say()));
                                break;
                            }
                        }
                    }
                    let client_nonce_hex = req.params.get("client_nonce").and_then(|v| v.as_str()).unwrap_or("");
                    let proof_hex = req.params.get("proof").and_then(|v| v.as_str()).unwrap_or("");
                    let plain_token = req.params.get("token").and_then(|v| v.as_str()).unwrap_or("");

                    if !client_nonce_hex.is_empty() && !proof_hex.is_empty() {
                        // Encrypted auth
                        let client_nonce_bytes = hex_to_bytes(client_nonce_hex).unwrap_or_default();
                        let proof_bytes = hex_to_bytes(proof_hex).unwrap_or_default();
                        if client_nonce_bytes.len() != 16 {
                            let r = Response::err(req.id, ERR_AUTH, "invalid client_nonce".into());
                            let _ = out_tx.send(Outbound::Plain(serde_json::to_string(&r).unwrap()));
                            why = Some("auth refused (invalid client_nonce)".into());
                            break;
                        }
                        let mut cn = [0u8; 16];
                        cn.copy_from_slice(&client_nonce_bytes);
                        // The client picks the version it asked for; anything
                        // but an explicit `e2e: 2` is the v1 handshake, where
                        // one key served as proof key and both cipher keys.
                        let e2e_version = match req.params.get("e2e").and_then(|v| v.as_u64()) {
                            Some(E2E_VERSION) => E2E_VERSION,
                            _ => 1,
                        };
                        let (proof_key, recv_key, send_key) = if e2e_version == E2E_VERSION {
                            let k = derive_session_keys(&token, &server_nonce, &cn);
                            (k.proof, k.c2s, k.s2c)
                        } else {
                            let k = derive_key(&token, &server_nonce, &cn);
                            (k, k, k)
                        };
                        let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(&proof_key).unwrap();
                        // Bind proof to BOTH nonces so a captured proof from
                        // a previous handshake can't be replayed: each
                        // session has a fresh (server_nonce, client_nonce)
                        // pair, and the MAC commits to both.
                        mac.update(&server_nonce);
                        mac.update(&cn);
                        if mac.verify_slice(&proof_bytes).is_ok() {
                            authenticated = true;
                            who = Some(if peer == Peer::Local { super::devices::Who::Local } else { super::devices::Who::Token { sealed: true } });
                            if let Some(ip) = peer.tracked_ip() { auth_tracker.lock().await.remove(&ip); }
                            // Split into two independent cipher halves — one
                            // for the receive path (this task), one for the
                            // send path (send task). Under v2 they hold
                            // different keys, so the two directions can never
                            // seal two frames under one (key, nonce).
                            recv_cipher = Some(RecvHalf::aes(&recv_key));
                            // The InitCipher message must be queued before
                            // any Encrypted message so the send task has its
                            // cipher ready. We enqueue it first, then the
                            // auth response.
                            let _ = out_tx.send(Outbound::InitCipher(SendHalf::aes(&send_key)));
                            let mut result = serde_json::json!({"authenticated":true,"machine_id":*machine_id,"hostname":&hostname,"e2e":e2e_version,"build":crate::build_info::json(),"caps":super::login_caps(true),"lockout":trusted_proxies.describe(),"listen":*listen,"keys":keys_word().await});
                            if peer == Peer::Local { result["endpoint"] = (*endpoint).clone(); }
                            let resp = serde_json::to_string(&serde_json::json!({ "result": result })).unwrap();
                            let _ = out_tx.send(Outbound::Encrypted(resp));
                            #[cfg(not(any(target_os = "android", target_os = "ios")))]
                            {
                                hub_push_handle = Some(tokio::spawn(super::hub_rpc::hub_push_loop(out_tx.clone())));
                            }
                            continue;
                        } else {
                            if let Some(ip) = peer.tracked_ip() {
                                let mut tracker = auth_tracker.lock().await;
                                let entry = tracker.entry(ip).or_insert((0, tokio::time::Instant::now()));
                                if entry.1.elapsed().as_secs() >= AUTH_LOCKOUT_SECS { *entry = (0, tokio::time::Instant::now()); }
                                entry.0 += 1;
                                eprintln!("🚫 Auth failed from {} (attempt {})", peer, entry.0);
                            } else {
                                eprintln!("🚫 Auth failed from {} (not counted: no lockout here)", peer);
                            }
                            let r = Response::err(req.id, ERR_AUTH, "invalid proof".into());
                            let _ = out_tx.send(Outbound::Plain(serde_json::to_string(&r).unwrap()));
                            why = Some("auth refused (invalid proof)".into());
                            break;
                        }
                    } else if peer == Peer::Local || provided_token_matches(plain_token, &token) {
                        who = Some(if peer == Peer::Local { super::devices::Who::Local } else { super::devices::Who::Token { sealed: false } });
                        // Legacy plain token auth (http:// fallback). On the LOCAL socket a token is neither
                        // required nor checked (board #243, ruling 243-1 (1)): the peer's uid was checked at
                        // accept (SO_PEERCRED), and a managed agent carrying an older token in its environment
                        // must go on working after a rotation. An encrypted login there still needs the proof.
                        authenticated = true;
                        if let Some(ip) = peer.tracked_ip() { auth_tracker.lock().await.remove(&ip); }
                        // `lockout` (board #441): how THIS process keys the auth
                        // lockout, which `tmm gateway status` shows instead of
                        // guessing from a config file that may be newer.
                        let mut answer = serde_json::json!({ "authenticated": true, "machine_id": *machine_id, "hostname": &hostname, "build": crate::build_info::json(), "caps": super::login_caps(peer == Peer::Local), "lockout": trusted_proxies.describe(), "listen": *listen, "keys": keys_word().await });
                        // Only a LOCAL login, and only once it succeeded, is
                        // told which gateway it reached (board #440).
                        if peer == Peer::Local { answer["endpoint"] = (*endpoint).clone(); }
                        let r = Response::ok(req.id, answer);
                        let _ = out_tx.send(Outbound::Plain(serde_json::to_string(&r).unwrap()));
                        #[cfg(not(any(target_os = "android", target_os = "ios")))]
                        {
                            hub_push_handle = Some(tokio::spawn(super::hub_rpc::hub_push_loop(out_tx.clone())));
                        }
                        continue;
                    } else {
                        if let Some(ip) = peer.tracked_ip() {
                            let mut tracker = auth_tracker.lock().await;
                            let entry = tracker.entry(ip).or_insert((0, tokio::time::Instant::now()));
                            if entry.1.elapsed().as_secs() >= AUTH_LOCKOUT_SECS { *entry = (0, tokio::time::Instant::now()); }
                            entry.0 += 1;
                            let fails = entry.0;
                            drop(tracker);
                            eprintln!("🚫 Auth failed from {} (attempt {})", peer, fails);
                        } else {
                            eprintln!("🚫 Auth failed from {} (not counted: no lockout here)", peer);
                        }
                        let r = Response::err(req.id, ERR_AUTH, "invalid token".into());
                        let _ = out_tx.send(Outbound::Plain(serde_json::to_string(&r).unwrap()));
                        why = Some("auth refused (invalid token)".into());
                        break;
                    }
                }

                // Post-auth dispatch. Each request is processed in its own
                // task so a slow one (fs_download) doesn't block
                // the receive loop from reading / dispatching the next one.
                // Responses are funneled through out_tx and the send task
                // keeps their encrypt + ws.send in FIFO order.
                // Board #207: a key is written only over an encrypted login or the 0600 local socket (design §7).
                #[cfg_attr(any(target_os = "android", target_os = "ios"), allow(unused_variables))]
                let confidential = recv_cipher.is_some() || peer == Peer::Local;
                let subs_c = subs.clone();
                let tracker_c = resize_tracker.clone();
                let out_tx_c = out_tx.clone();
                let doors_c = doors.clone();
                let notifications_c = notifications.clone();
                let who_c = who.clone();
                let kind = peer.kind();
                tokio::spawn(async move {
                    // Every handler below that touches SQLite, spawns tmux, or
                    // sleeps (send_command settles 200 ms per delivery) is
                    // synchronous and runs on the blocking pool: a worker
                    // thread that sits in `tmux send-keys` for an `@all`
                    // delivery would otherwise stall every connection's
                    // pushes and pings for the duration. Only the subscription
                    // map edits stay on the async side — they hold an async
                    // mutex and do no I/O.
                    let method = req.method.clone();
                    // Board #266, TEMPORARY: the time to PRODUCE the answer, taken here at the dispatch (no road is touched).
                    let (started, post_id) = (std::time::Instant::now(), super::frame_bound::post_id_of(&method, &req.params));
                    let response = match method.as_str() {
                        #[cfg(not(any(target_os = "android", target_os = "ios")))]
                        super::backend_settings_rpc::WRITE if !confidential => Response::err(req.id, super::rpc::ERR_INVALID_PARAMS, super::backend_settings_rpc::NOT_CONFIDENTIAL.into()),
                        // Board #297b (ruling 297-4 (6)): a repeating COMMAND is set on the local socket ITSELF; any other
                        // peer, a sealed TCP login included, is refused before the hub sees it.
                        "hub_wake_task" if peer != Peer::Local => Response::err(req.id, super::rpc::ERR_INVALID_PARAMS, TASK_LOCAL_ONLY.into()),
                        // Board #237: the devices RPCs know who asks (decision 8) and whether it is sealed.
                        m if m.starts_with("devices_") => {
                            let id = req.id;
                            tokio::task::spawn_blocking(move || Response::from_outcome(id, super::devices::dispatch(&req.method, &req.params, who_c.as_ref(), confidential)))
                                .await
                                .unwrap_or_else(|e| Response::err(None, ERR_INTERNAL, format!("task panic: {}", e)))
                        }
                        "subscribe" => {
                            let mut map = subs_c.lock().await;
                            handle_subscribe(&req.params, &mut map)
                        }
                        "unsubscribe" => {
                            let mut map = subs_c.lock().await;
                            handle_unsubscribe(&req.params, &mut map)
                        }
                        m if m.starts_with("hub_") => tokio::task::spawn_blocking(move || super::hub_rpc::handle_hub_request(&req, Some(&notifications_c)))
                            .await
                            .unwrap_or_else(|e| Response::err(None, ERR_INTERNAL, format!("task panic: {}", e))),
                        "resize_pane" => {
                            let id = req.id;
                            let p = &req.params;
                            let target = p.get("target").and_then(|v| v.as_str()).unwrap_or("").to_string();
                            let cols = p.get("cols").and_then(|v| v.as_u64()).unwrap_or(80) as usize;
                            let rows = p.get("rows").and_then(|v| v.as_u64()).unwrap_or(24) as usize;
                            let tracker = tracker_c.clone();
                            tokio::task::spawn_blocking(move || {
                                match tmux::resize_pane(&target, cols, rows) {
                                    Ok(()) => {
                                        let win = target.split('.').next().unwrap_or(&target).to_string();
                                        let session = target.split(':').next().unwrap_or(&target);
                                        let _ = tmux::set_resize_hook(session);
                                        // Register this conn as an active holder
                                        // of `win`, and cancel any in-flight
                                        // restore task — the window is actively
                                        // being used at a known size again.
                                        let mut t = tracker.lock().unwrap();
                                        let first_time_for_conn = t
                                            .per_conn
                                            .entry(conn_id)
                                            .or_default()
                                            .insert(win.clone());
                                        let state = t.per_window.entry(win).or_default();
                                        if let Some(h) = state.pending_restore.take() {
                                            h.abort();
                                        }
                                        if first_time_for_conn {
                                            state.active_conns = state.active_conns.saturating_add(1);
                                        }
                                        Response::ok(id, serde_json::json!({ "ok": true }))
                                    }
                                    Err(e) => Response::err(id, ERR_INTERNAL, e),
                                }
                            }).await.unwrap_or_else(|e| Response::err(None, ERR_INTERNAL, format!("task panic: {}", e)))
                        }
                        _ => tokio::task::spawn_blocking(move || handle_request(&req, &doors_c))
                            .await
                            .unwrap_or_else(|e| Response::err(None, ERR_INTERNAL, format!("task panic: {}", e))),
                    };
                    // The one exit (board #263): the answer's frame, then the typing its request owes.
                    super::answer::send(&out_tx_c, &method, kind, started, post_id.as_deref(), response).await;
                });
            continue; // data frame handled
        }
        // Control frames fall through to here.
        match msg {
            Message::Close(frame) => {
                why = Some(match frame {
                    Some(f) => format!("peer close frame ({})", u16::from(f.code)),
                    None => "peer close frame".into(),
                });
                break;
            }
            Message::Ping(_) => {
                // Browsers don't usually send WS PINGs (they only reply to
                // ours). If some non-browser client does, we just ignore it
                // here — the connection survives fine without an explicit
                // Pong because our own keepalive going the other way is what
                // we rely on.
            }
            Message::Pong(_) => {
                // Reply to our own keepalive ping: mark the link as alive.
                *last_pong_at.lock().unwrap() = std::time::Instant::now();
            }
            _ => {}
        }
    }

    // Board #236, ruling 236-9: a device-road login answered and then ended cleanly (the peer closed,
    // or the auth deadline passed) before its confirmation changed nothing and is NOT counted: only
    // the holder of a valid key or code gets that far. A wrong frame in the confirmation's place was
    // counted where it was read.
    drop(pending);
    sub_handle.abort();
    ping_handle.abort();
    if let Some(h) = hub_push_handle.take() {
        h.abort();
    }
    if let Some(h) = revoke_watch.take() {
        h.abort();
    }
    drop(out_tx); // close the channel so the send task finishes
    let _ = send_task.await;
    // Schedule restoration of any windows this connection resized, but only
    // for windows where this conn was the last remaining holder. Other
    // still-connected clients might be actively driving the same window at
    // a different size; in that case we just decrement and leave the window
    // alone. A grace timer absorbs short reconnects so the pane doesn't get
    // reflowed twice (once on disconnect, once on the reconnect resize).
    let windows = {
        let mut t = resize_tracker.lock().unwrap();
        t.per_conn.remove(&conn_id).unwrap_or_default()
    };
    // Decision made under the lock; side-effects (tmux call / await) happen
    // after the guard is dropped so the future stays Send.
    enum Decision { Skip, RestoreNow, Scheduled }
    for win in windows {
        let decision = {
            let mut t = resize_tracker.lock().unwrap();
            let Some(state) = t.per_window.get_mut(&win) else { continue };
            state.active_conns = state.active_conns.saturating_sub(1);
            if state.active_conns > 0 {
                Decision::Skip
            } else {
                // Defensively abort any existing pending (shouldn't be one,
                // since we only reach here as the final holder leaves).
                if let Some(h) = state.pending_restore.take() {
                    h.abort();
                }
                if grace_secs == 0 {
                    Decision::RestoreNow
                } else {
                    let tracker_c = resize_tracker.clone();
                    let w = win.clone();
                    let grace = std::time::Duration::from_secs(grace_secs);
                    let handle = tokio::spawn(async move {
                        tokio::time::sleep(grace).await;  // grace: the window keeps the client size for disconnect_grace_secs; a successful resize_pane of that window aborts the restore (disconnect-grace.md)
                        // Re-check: a reconnect during the sleep would have
                        // aborted us, but abort is delivered at the next
                        // await point — we may have already passed the
                        // sleep. Confirm active_conns is still 0 before
                        // touching tmux.
                        let should_restore = {
                            let t = tracker_c.lock().unwrap();
                            t.per_window.get(&w).map(|s| s.active_conns == 0).unwrap_or(false)
                        };
                        if !should_restore { return; }
                        let w2 = w.clone();
                        let _ = tokio::task::spawn_blocking(move || tmux::run_resize_window_auto(&w2)).await;
                        eprintln!("📐 Restored window '{}' to auto-size (after {}s grace)", w, grace.as_secs());
                        let mut t = tracker_c.lock().unwrap();
                        if let Some(s) = t.per_window.get(&w) {
                            if s.active_conns == 0 {
                                t.per_window.remove(&w);
                            }
                        }
                    });
                    state.pending_restore = Some(handle);
                    Decision::Scheduled
                }
            }
        };
        match decision {
            Decision::Skip => {}
            Decision::RestoreNow => {
                let w = win.clone();
                let _ = tokio::task::spawn_blocking(move || tmux::run_resize_window_auto(&w)).await;
                eprintln!("📐 Restored window '{}' to auto-size", win);
                let mut t = resize_tracker.lock().unwrap();
                if let Some(s) = t.per_window.get(&win) {
                    if s.active_conns == 0 && s.pending_restore.is_none() {
                        t.per_window.remove(&win);
                    }
                }
            }
            Decision::Scheduled => {
                eprintln!("⏳ Window '{}' scheduled for restore in {}s", win, grace_secs);
            }
        }
    }
    let up = conn_started_at.elapsed().as_secs();
    let why = why.unwrap_or_else(|| "peer ended the stream (no close frame)".into());
    #[cfg(test)]
    DISCONNECTS.lock().unwrap().push((match peer { Peer::Tcp(a) | Peer::Forwarded { via: a, .. } => a.port(), Peer::Local => 0 }, why.clone()));
    println!(
        "👋 Client disconnected: {} (conn_id={}, authed={}, up={}s, reason={})",
        addr, conn_id, authenticated, up, why
    );
}

/// The disconnect reason for a read error (board #417): a TCP reset or
/// timeout from the peer's side of the network, or a protocol error.
fn read_error_reason(e: &tokio_tungstenite::tungstenite::Error) -> String {
    use tokio_tungstenite::tungstenite::error::{Error, ProtocolError};
    match e {
        Error::Io(io) => match io.kind() {
            std::io::ErrorKind::ConnectionReset => "TCP reset by peer".into(),
            std::io::ErrorKind::TimedOut => "TCP timed out".into(),
            std::io::ErrorKind::ConnectionAborted => "TCP aborted".into(),
            std::io::ErrorKind::BrokenPipe => "TCP broken pipe".into(),
            k => format!("IO error ({k:?})"),
        },
        Error::Protocol(ProtocolError::ResetWithoutClosingHandshake) => "peer reset without a close handshake".into(),
        Error::ConnectionClosed | Error::AlreadyClosed => "connection already closed".into(),
        other => format!("protocol error ({other})"),
    }
}

/// Board #297b: the repeating command's door, by peer.
#[cfg(test)]
#[path = "connection/task_door_tests.rs"]
mod task_door_tests;

/// Test-only: every disconnect line's (peer port, reason), in order.
#[cfg(test)]
static DISCONNECTS: std::sync::Mutex<Vec<(u16, String)>> = std::sync::Mutex::new(Vec::new());

#[cfg(test)]
mod disconnect_reason_tests {
    use super::*;
    use tokio_tungstenite::tungstenite::{self, error::ProtocolError, protocol::frame::coding::CloseCode, protocol::CloseFrame};

    #[test]
    fn a_read_error_names_what_happened_on_the_wire() {
        let io = |k| tungstenite::Error::Io(std::io::Error::from(k));
        assert_eq!(read_error_reason(&io(std::io::ErrorKind::ConnectionReset)), "TCP reset by peer");
        assert_eq!(read_error_reason(&io(std::io::ErrorKind::TimedOut)), "TCP timed out");
        assert_eq!(read_error_reason(&tungstenite::Error::Protocol(ProtocolError::ResetWithoutClosingHandshake)), "peer reset without a close handshake");
        assert!(read_error_reason(&tungstenite::Error::Protocol(ProtocolError::HandshakeIncomplete)).starts_with("protocol error ("));
    }

    /// Board #417: the disconnect line names WHY, through a real server: a
    /// close frame, a refused token, a TCP reset (SO_LINGER 0) and a FIN
    /// with no close frame are four different reasons.
    #[tokio::test]
    async fn the_disconnect_line_names_the_reason() {
        use futures_util::{SinkExt, StreamExt};
        let _tmux = crate::tmux::test_support::GlobalSocket::hold();
        let port = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };
        tokio::spawn(async move {
            let _ = crate::server::start_with_socket("127.0.0.1", port, "tok-417", "m-417", None, None, None, 5).await;
        });
        let connect = || async move {
            for _ in 0..100 {
                if let Ok(s) = tokio::net::TcpStream::connect(("127.0.0.1", port)).await {
                    return s;
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await; // wait: the server listens on its port; an async poll that panics at its bound (a sync until would block the runtime the server runs on)
            }
            panic!("the server never listened");
        };
        let login = |token: &'static str| async move {
            let tcp = connect().await;
            let local = tcp.local_addr().unwrap().port();
            let (mut ws, _) = tokio_tungstenite::client_async(format!("ws://127.0.0.1:{port}/"), tcp).await.unwrap();
            let _nonce = ws.next().await.unwrap().unwrap();
            ws.send(tungstenite::Message::Text(format!(r#"{{"id":1,"method":"auth","params":{{"token":"{token}"}}}}"#).into())).await.unwrap();
            let reply = ws.next().await.unwrap().unwrap();
            (ws, local, reply.to_text().unwrap_or("").to_string())
        };
        let reason_of = |local: u16| async move {
            for _ in 0..100 {
                if let Some((_, why)) = DISCONNECTS.lock().unwrap().iter().find(|(p, _)| *p == local) {
                    return why.clone();
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await; // wait: the server records this peer's disconnect reason; an async poll that panics at its bound
            }
            panic!("no disconnect line for peer port {local}");
        };

        let (mut ws, a, reply) = login("tok-417").await;
        assert!(reply.contains("\"authenticated\":true"), "{reply}");
        ws.send(tungstenite::Message::Close(Some(CloseFrame { code: CloseCode::Normal, reason: "".into() }))).await.unwrap();
        assert_eq!(reason_of(a).await, "peer close frame (1000)");

        let (_ws, b, reply) = login("tok-wrong").await;
        assert!(reply.contains("invalid token"), "{reply}");
        assert_eq!(reason_of(b).await, "auth refused (invalid token)");

        let (ws, c, _) = login("tok-417").await;
        ws.get_ref().set_linger(Some(std::time::Duration::ZERO)).unwrap();
        drop(ws);
        assert_eq!(reason_of(c).await, "TCP reset by peer");

        let (ws, d, _) = login("tok-417").await;
        drop(ws);
        let why = reason_of(d).await;
        assert!(why == "peer reset without a close handshake" || why == "peer ended the stream (no close frame)", "{why}");
    }

    /// Board #417, validator: the two reasons OUR deadlines give — the ping
    /// deadline is what 142 of clawdbjs's 392 tunnel teardowns were. With the
    /// timings shortened (ping every 1 s, no pong for 2 s, 1 s to log in), a
    /// client that logs in and then never reads (so it never answers a ping)
    /// ends on "our ping deadline (no pong)", and one that never logs in on
    /// "our auth deadline". Restored on drop, whatever the outcome.
    #[tokio::test]
    async fn our_two_deadlines_name_themselves() {
        use futures_util::{SinkExt, StreamExt};
        struct Restore;
        impl Drop for Restore {
            fn drop(&mut self) {
                *TEST_TIMINGS.lock().unwrap() = (PING_INTERVAL_SECS, PING_DEADLINE_SECS, AUTH_DEADLINE_SECS);
            }
        }
        let _restore = Restore;
        *TEST_TIMINGS.lock().unwrap() = (1, 2, 1);
        let _tmux = crate::tmux::test_support::GlobalSocket::hold();
        let port = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };
        tokio::spawn(async move {
            let _ = crate::server::start_with_socket("127.0.0.1", port, "tok-417", "m-417", None, None, None, 5).await;
        });
        let connect = || async move {
            for _ in 0..100 {
                if let Ok(s) = tokio::net::TcpStream::connect(("127.0.0.1", port)).await {
                    return s;
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await; // wait: the server listens on its port; an async poll that panics at its bound (a sync until would block the runtime the server runs on)
            }
            panic!("the server never listened");
        };
        let reason_of = |local: u16| async move {
            for _ in 0..200 {
                if let Some((_, why)) = DISCONNECTS.lock().unwrap().iter().find(|(p, _)| *p == local) {
                    return why.clone();
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await; // wait: the server records this peer's disconnect reason; an async poll that panics at its bound
            }
            panic!("no disconnect line for peer port {local}");
        };
        // Logged in, then deaf: nothing reads, so no ping is answered.
        let tcp = connect().await;
        let deaf = tcp.local_addr().unwrap().port();
        let (mut ws, _) = tokio_tungstenite::client_async(format!("ws://127.0.0.1:{port}/"), tcp).await.unwrap();
        let _nonce = ws.next().await.unwrap().unwrap();
        ws.send(tungstenite::Message::Text(r#"{"id":1,"method":"auth","params":{"token":"tok-417"}}"#.into())).await.unwrap();
        let reply = ws.next().await.unwrap().unwrap();
        assert!(reply.to_text().unwrap_or("").contains("\"authenticated\":true"), "{reply:?}");
        // Never logs in.
        let tcp = connect().await;
        let silent = tcp.local_addr().unwrap().port();
        let (mut quiet, _) = tokio_tungstenite::client_async(format!("ws://127.0.0.1:{port}/"), tcp).await.unwrap();
        let _nonce = quiet.next().await.unwrap().unwrap();
        assert_eq!(reason_of(silent).await, "our auth deadline");
        assert_eq!(reason_of(deaf).await, "our ping deadline (no pong)");
        drop((ws, quiet));
    }
}

/// Board #440: the lockout belongs to TCP peers only. A login through the
/// local socket is never refused by it, never counted into it, never clears
/// it, and is the only login told the gateway's endpoint.
#[cfg(all(test, unix))]
mod local_peer_tests {
    use super::*;
    use crate::agent_notifications::AgentNotificationHub;

    fn ctx(tracker: AuthTracker) -> ConnContext {
        ConnContext {
            token: Arc::new("tok-440".into()),
            doors: Arc::new(crate::server::keys::test_doors()),
            machine_id: Arc::new("m-440".into()),
            auth_tracker: tracker,
            resize_tracker: Arc::new(std::sync::Mutex::new(Default::default())),
            grace_secs: 0,
            notifications: Arc::new(AgentNotificationHub::load()),
            endpoint: Arc::new(serde_json::json!({ "port": 19440, "config": "/cfg" })),
            trusted_proxies: Arc::new(Default::default()),
            listen: Arc::new(serde_json::json!({ "host": "127.0.0.1", "port": 19440, "tls": false })),
            noise: Arc::new(crate::server::noise::NoiseDoor::production(&[7; 32])),
        }
    }

    /// One plain-token login over an in-process socket pair, as `peer`.
    async fn login(peer: Peer, tracker: &AuthTracker, token: &str) -> String {
        let (client, server) = tokio::net::UnixStream::pair().unwrap();
        tokio::spawn(dispatch(server, peer, ctx(tracker.clone()), false));
        let (mut ws, _) = match tokio_tungstenite::client_async("ws://local/", client).await {
            Ok(ws) => ws,
            Err(e) => return format!("handshake refused: {e}"),
        };
        let _nonce = ws.next().await;
        ws.send(Message::Text(format!(r#"{{"id":1,"method":"auth","params":{{"token":"{token}"}}}}"#).into())).await.unwrap();
        let reply = ws.next().await.and_then(|m| m.ok()).map(|m| m.to_text().unwrap_or("").to_string()).unwrap_or_default();
        let _ = ws.close(None).await;
        reply
    }

    /// Board #235: the pre-login frame carries the login version and the auth kinds, no gateway
    /// key and no machine id, and the prologue the connection KEEPS is made from the frame's bytes
    /// exactly as they arrived on the wire.
    #[tokio::test]
    async fn the_greeting_carries_version_and_auth_and_its_bytes_are_the_kept_prologue() {
        let tracker: AuthTracker = Arc::new(Mutex::new(HashMap::new()));
        let (client, server) = tokio::net::UnixStream::pair().unwrap();
        let before = test_seam::KEPT.lock().unwrap().len();
        tokio::spawn(dispatch(server, Peer::Tcp("127.0.0.1:40235".parse().unwrap()), ctx(tracker), false));
        let (mut ws, _) = tokio_tungstenite::client_async("ws://local/", client).await.unwrap();
        let frame = ws.next().await.unwrap().unwrap().to_text().unwrap().to_string();
        let _ = ws.close(None).await;
        let v: serde_json::Value = serde_json::from_str(&frame).unwrap();
        assert_eq!(v["version"], 1);
        assert_eq!(v["auth"], serde_json::json!(["token"]));
        assert_eq!(v["e2e"], 2);
        assert!(v.get("machine_id").is_none() && !frame.contains("t440") && !frame.contains("noise"), "{frame}");
        let kept = test_seam::KEPT.lock().unwrap();
        assert!(kept[before..].iter().any(|p| *p == super::super::wire::noise_prologue(&frame)), "the kept prologue is the frame as it went over the wire");
    }

    fn locked(tracker: &AuthTracker, ip: std::net::IpAddr) {
        tracker.try_lock().unwrap().insert(ip, (MAX_AUTH_FAILURES, tokio::time::Instant::now()));
    }

    #[tokio::test]
    async fn a_local_login_ignores_the_tcp_lockout_and_never_feeds_or_clears_it() {
        let tracker: AuthTracker = Arc::new(Mutex::new(HashMap::new()));
        let lo: std::net::IpAddr = "127.0.0.1".parse().unwrap();
        locked(&tracker, lo);
        // The control: a TCP peer from the locked IP is refused before the handshake.
        let tcp = login(Peer::Tcp("127.0.0.1:5555".parse().unwrap()), &tracker, "tok-440").await;
        assert!(tcp.starts_with("handshake refused"), "a locked TCP peer is refused: {tcp}");
        // The local peer logs in although 127.0.0.1 is locked, and is told the endpoint.
        let ok = login(Peer::Local, &tracker, "tok-440").await;
        let v: serde_json::Value = serde_json::from_str(&ok).unwrap();
        assert_eq!(v["result"]["authenticated"], true, "{ok}");
        assert_eq!(v["result"]["endpoint"], serde_json::json!({ "port": 19440, "config": "/cfg" }));
        assert_eq!(tracker.lock().await.get(&lo).map(|e| e.0), Some(MAX_AUTH_FAILURES), "a local success never clears the TCP counter");
        // Board #243: a stale token over the local socket is not checked (the uid was), and counted nowhere.
        let stale = login(Peer::Local, &tracker, "tok-wrong").await;
        assert_eq!(serde_json::from_str::<serde_json::Value>(&stale).unwrap()["result"]["authenticated"], true, "{stale}");
        let snapshot: Vec<_> = tracker.lock().await.iter().map(|(ip, (n, _))| (*ip, *n)).collect();
        assert_eq!(snapshot, vec![(lo, MAX_AUTH_FAILURES)], "a local login adds nothing");
    }

    /// Board #243 (ruling 243-1 (1)): on the local socket no token, the right one and a stale one all log in;
    /// over TCP only the right one does.
    #[tokio::test]
    async fn the_local_socket_neither_requires_nor_checks_a_token_and_tcp_still_does() {
        let tracker: AuthTracker = Arc::new(Mutex::new(HashMap::new()));
        let authed = |reply: &str| serde_json::from_str::<serde_json::Value>(reply).ok().and_then(|v| v["result"]["authenticated"].as_bool()) == Some(true);
        for (token, tcp_ok) in [("", false), ("tok-440", true), ("tok-before-the-rotation", false)] {
            assert!(authed(&login(Peer::Local, &tracker, token).await), "local socket, token {token:?}");
            let tcp = login(Peer::Tcp("127.0.0.1:5556".parse().unwrap()), &tracker, token).await;
            assert_eq!(authed(&tcp), tcp_ok, "tcp, token {token:?}: {tcp}");
        }
        // With no token field at all, as a client that sends none would.
        let (client, server) = tokio::net::UnixStream::pair().unwrap();
        tokio::spawn(dispatch(server, Peer::Local, ctx(tracker.clone()), false));
        let (mut ws, _) = tokio_tungstenite::client_async("ws://local/", client).await.unwrap();
        let _nonce = ws.next().await;
        ws.send(Message::Text(r#"{"id":1,"method":"auth","params":{}}"#.into())).await.unwrap();
        let reply = ws.next().await.and_then(|m| m.ok()).map(|m| m.to_text().unwrap_or("").to_string()).unwrap_or_default();
        assert!(authed(&reply), "no token field: {reply}");
    }

    /// The encrypted login's failure branch too: a bad proof over the local
    /// socket is refused and counted nowhere.
    #[tokio::test]
    async fn a_bad_proof_over_the_local_socket_is_refused_and_not_counted() {
        let tracker: AuthTracker = Arc::new(Mutex::new(HashMap::new()));
        let (client, server) = tokio::net::UnixStream::pair().unwrap();
        tokio::spawn(dispatch(server, Peer::Local, ctx(tracker.clone()), false));
        let (mut ws, _) = tokio_tungstenite::client_async("ws://local/", client).await.unwrap();
        let _nonce = ws.next().await;
        let auth = serde_json::json!({ "id": 1, "method": "auth", "params": { "client_nonce": "00".repeat(16), "proof": "00".repeat(32), "e2e": 2 } });
        ws.send(Message::Text(auth.to_string().into())).await.unwrap();
        let reply = ws.next().await.and_then(|m| m.ok()).map(|m| m.to_text().unwrap_or("").to_string()).unwrap_or_default();
        assert!(reply.contains("invalid proof"), "{reply}");
        assert!(tracker.lock().await.is_empty(), "a local failure adds nothing to the lockout");
        // The control: the same bad proof from a TCP peer IS counted.
        let (client, server) = tokio::net::UnixStream::pair().unwrap();
        tokio::spawn(dispatch(server, Peer::Tcp("10.4.4.4:1".parse().unwrap()), ctx(tracker.clone()), false));
        let (mut ws, _) = tokio_tungstenite::client_async("ws://local/", client).await.unwrap();
        let _nonce = ws.next().await;
        ws.send(Message::Text(auth.to_string().into())).await.unwrap();
        let _ = ws.next().await;
        assert_eq!(tracker.lock().await.get(&"10.4.4.4".parse().unwrap()).map(|e| e.0), Some(1));
    }

    /// Board #207, ruling 207-4: the write door is announced only to a login that cannot carry a key in clear.
    #[tokio::test]
    async fn the_key_door_is_announced_to_the_local_socket_and_never_to_a_plain_tcp_login() {
        let tracker: AuthTracker = Arc::new(Mutex::new(HashMap::new()));
        let caps = |reply: &str| serde_json::from_str::<serde_json::Value>(reply).unwrap()["result"]["caps"].clone();
        let local = caps(&login(Peer::Local, &tracker, "tok-440").await);
        assert!(local.as_array().unwrap().iter().any(|c| c == "backend_settings"), "{local}");
        let tcp = caps(&login(Peer::Tcp("10.7.7.7:1".parse().unwrap()), &tracker, "tok-440").await);
        assert!(tcp.as_array().unwrap().iter().all(|c| c != "backend_settings") && tcp.as_array().unwrap().iter().any(|c| c == "backends_check"), "{tcp}");
    }

    /// Board #222, ruling 222-1 (1): the bound address is told only in an AUTHENTICATED login answer, to a TCP and a
    /// local login alike; nothing a client reads before it logs in (the nonce, a refusal) carries it.
    #[tokio::test]
    async fn the_bound_address_is_told_only_after_a_login_succeeds() {
        let tracker: AuthTracker = Arc::new(Mutex::new(HashMap::new()));
        let bound = serde_json::json!({ "host": "127.0.0.1", "port": 19440, "tls": false });
        for peer in [Peer::Local, Peer::Tcp("10.2.2.2:1".parse().unwrap())] {
            let ok: serde_json::Value = serde_json::from_str(&login(peer, &tracker, "tok-440").await).unwrap();
            assert_eq!(ok["result"]["listen"], bound, "{ok}");
        }
        // A refusal (over TCP: the local socket checks no token since board #243) says nothing of it.
        let bad = login(Peer::Tcp("10.2.2.3:1".parse().unwrap()), &tracker, "tok-wrong").await;
        assert!(bad.contains("invalid token") && !bad.contains("listen") && !bad.contains("19440"), "{bad}");
        // Before the login: the first frame (the nonce) says nothing of it either.
        let (client, server) = tokio::net::UnixStream::pair().unwrap();
        tokio::spawn(dispatch(server, Peer::Local, ctx(tracker.clone()), false));
        let (mut ws, _) = tokio_tungstenite::client_async("ws://local/", client).await.unwrap();
        let first = ws.next().await.and_then(|m| m.ok()).map(|m| m.to_text().unwrap_or("").to_string()).unwrap_or_default();
        assert!(!first.is_empty() && !first.contains("listen") && !first.contains("19440"), "{first}");
    }

    #[tokio::test]
    async fn a_tcp_login_still_counts_and_is_never_told_the_endpoint() {
        let tracker: AuthTracker = Arc::new(Mutex::new(HashMap::new()));
        let peer = Peer::Tcp("10.1.2.3:40000".parse().unwrap());
        for _ in 0..MAX_AUTH_FAILURES {
            assert!(login(peer, &tracker, "tok-wrong").await.contains("invalid token"));
        }
        assert_eq!(tracker.lock().await.get(&"10.1.2.3".parse().unwrap()).map(|e| e.0), Some(MAX_AUTH_FAILURES));
        assert!(login(peer, &tracker, "tok-440").await.starts_with("handshake refused"), "locked after five");
        let other = login(Peer::Tcp("10.9.9.9:1".parse().unwrap()), &tracker, "tok-440").await;
        let v: serde_json::Value = serde_json::from_str(&other).unwrap();
        assert_eq!(v["result"]["authenticated"], true);
        assert!(v["result"].get("endpoint").is_none(), "a TCP login is not told the endpoint: {other}");
    }

    // ── Board #441: the key behind a trusted proxy ─────────────────────────
    fn trusting(tracker: AuthTracker) -> ConnContext {
        ConnContext { trusted_proxies: Arc::new(super::super::client_ip::TrustedProxies::from_config(Some(&["127.0.0.1/32".to_string()]))), ..ctx(tracker) }
    }

    /// A plain-token login through `dispatch` from TCP peer `peer`, with the
    /// given X-Forwarded-For lines, under `c`.
    async fn login_as(c: ConnContext, peer: &str, xff: &[&str], token: &str) -> String {
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        let (client, server) = tokio::net::UnixStream::pair().unwrap();
        tokio::spawn(dispatch(server, Peer::Tcp(peer.parse().unwrap()), c, false));
        let mut req = "ws://local/".into_client_request().unwrap();
        for v in xff { req.headers_mut().append("X-Forwarded-For", v.parse().unwrap()); }
        let (mut ws, _) = match tokio_tungstenite::client_async(req, client).await {
            Ok(ws) => ws,
            Err(e) => return format!("handshake refused: {e}"),
        };
        let _nonce = ws.next().await;
        ws.send(Message::Text(format!(r#"{{"id":1,"method":"auth","params":{{"token":"{token}"}}}}"#).into())).await.unwrap();
        let reply = ws.next().await.and_then(|m| m.ok()).map(|m| m.to_text().unwrap_or("").to_string()).unwrap_or_default();
        let _ = ws.close(None).await;
        reply
    }

    fn count(tracker: &AuthTracker, ip: &str) -> Option<u32> {
        tracker.try_lock().unwrap().get(&ip.parse::<std::net::IpAddr>().unwrap()).map(|e| e.0)
    }

    #[tokio::test]
    async fn behind_a_trusted_proxy_five_failures_lock_the_forwarded_client_not_the_proxy() {
        let tracker: AuthTracker = Arc::new(Mutex::new(HashMap::new()));
        let t = || trusting(tracker.clone());
        for _ in 0..MAX_AUTH_FAILURES {
            assert!(login_as(t(), "127.0.0.1:40001", &["198.51.100.1"], "tok-wrong").await.contains("invalid token"));
        }
        assert_eq!(count(&tracker, "198.51.100.1"), Some(MAX_AUTH_FAILURES), "counted under the forwarded client");
        assert_eq!(count(&tracker, "127.0.0.1"), None, "the proxy is not counted");
        // A is refused before the handshake (the pre-accept check uses the key) …
        assert!(login_as(t(), "127.0.0.1:40002", &["198.51.100.1"], "tok-440").await.starts_with("handshake refused"));
        // … B, behind the same proxy, logs in and is told how the lockout is keyed.
        let ok = login_as(t(), "127.0.0.1:40003", &["198.51.100.2"], "tok-440").await;
        let v: serde_json::Value = serde_json::from_str(&ok).unwrap();
        assert_eq!(v["result"]["authenticated"], true, "{ok}");
        assert_eq!(v["result"]["lockout"], serde_json::json!({ "keyed_by": "x-forwarded-for", "trusted_proxies": ["127.0.0.1/32"] }));
        assert_eq!(count(&tracker, "198.51.100.1"), Some(MAX_AUTH_FAILURES), "B's success does not clear A");
        // A spoofed left part cannot pick the key: the right-most untrusted entry is A.
        assert!(login_as(t(), "127.0.0.1:40004", &["203.0.113.66, 198.51.100.1"], "tok-440").await.starts_with("handshake refused"));
        // A local login does not clear A either.
        let local = login(Peer::Local, &tracker, "tok-440").await;
        assert!(local.contains("\"authenticated\":true"), "{local}");
        assert_eq!(count(&tracker, "198.51.100.1"), Some(MAX_AUTH_FAILURES), "a local success does not clear A");
        // A's own success clears A's counter (the same key clears it).
        tracker.lock().await.insert("198.51.100.1".parse().unwrap(), (1, tokio::time::Instant::now()));
        let a = login_as(t(), "127.0.0.1:40005", &["198.51.100.1"], "tok-440").await;
        assert!(a.contains("\"authenticated\":true"), "{a}");
        assert_eq!(count(&tracker, "198.51.100.1"), None, "A's success clears A");
    }

    #[tokio::test]
    async fn off_or_untrusted_or_unusable_headers_key_by_the_peer_as_before() {
        let tracker: AuthTracker = Arc::new(Mutex::new(HashMap::new()));
        // OFF: the header is never read; failures count against the peer.
        assert!(login_as(ctx(tracker.clone()), "127.0.0.1:40010", &["198.51.100.1"], "tok-wrong").await.contains("invalid token"));
        assert_eq!(count(&tracker, "127.0.0.1"), Some(1));
        assert_eq!(count(&tracker, "198.51.100.1"), None);
        let off = login_as(ctx(tracker.clone()), "127.0.0.1:40011", &[], "tok-440").await;
        assert_eq!(serde_json::from_str::<serde_json::Value>(&off).unwrap()["result"]["lockout"], serde_json::json!({ "keyed_by": "peer" }));
        tracker.lock().await.clear();
        // ON, but the peer is not a trusted proxy: keyed by itself.
        assert!(login_as(trusting(tracker.clone()), "10.0.0.9:40012", &["198.51.100.1"], "tok-wrong").await.contains("invalid token"));
        assert_eq!(count(&tracker, "10.0.0.9"), Some(1));
        assert_eq!(count(&tracker, "198.51.100.1"), None);
        // ON, trusted peer, no header / a bad entry / only trusted entries: the peer.
        for xff in [&[][..], &["unknown"][..], &["127.0.0.1"][..], &[""][..]] {
            assert!(login_as(trusting(tracker.clone()), "127.0.0.1:40013", xff, "tok-wrong").await.contains("invalid token"), "{xff:?}");
        }
        assert_eq!(count(&tracker, "127.0.0.1"), Some(4), "every unusable header fails closed to the peer");
    }

    /// The E2E login, through the real dispatch with the header: a bad proof
    /// counts under the forwarded client, a good one clears that client only.
    #[tokio::test]
    async fn the_encrypted_login_counts_and_clears_under_the_same_key() {
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        let tracker: AuthTracker = Arc::new(Mutex::new(HashMap::new()));
        let e2e = |token: &'static str, xff: &'static str| {
            let c = trusting(tracker.clone());
            async move {
                let (client, server) = tokio::net::UnixStream::pair().unwrap();
                tokio::spawn(dispatch(server, Peer::Tcp("127.0.0.1:40020".parse().unwrap()), c, false));
                let mut req = "ws://local/".into_client_request().unwrap();
                req.headers_mut().append("X-Forwarded-For", xff.parse().unwrap());
                crate::gateway::probe::login(client, req, token, None).await.map(|(answer, _)| answer)
            }
        };
        assert!(e2e("tok-wrong", "198.51.100.7").await.is_err(), "a wrong token's proof is refused");
        assert_eq!(count(&tracker, "198.51.100.7"), Some(1), "counted under the forwarded client");
        tracker.lock().await.insert("198.51.100.8".parse().unwrap(), (2, tokio::time::Instant::now()));
        let answer = e2e("tok-440", "198.51.100.7").await.expect("the right token logs in");
        assert_eq!(answer["result"]["lockout"]["keyed_by"], "x-forwarded-for", "{answer}");
        assert_eq!(count(&tracker, "198.51.100.7"), None, "its success clears its own key");
        assert_eq!(count(&tracker, "198.51.100.8"), Some(2), "and no other");
        assert_eq!(count(&tracker, "127.0.0.1"), None, "the proxy was never counted");
    }

    #[tokio::test]
    async fn the_local_socket_serves_websocket_only() {
        let (mut client, server) = tokio::net::UnixStream::pair().unwrap();
        tokio::spawn(dispatch(server, Peer::Local, ctx(Arc::new(Mutex::new(HashMap::new()))), false));
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        client.write_all(b"GET /dl?path=%2Fetc%2Fpasswd&exp=1&sig=x HTTP/1.1\r\nHost: h\r\n\r\n").await.unwrap();
        let mut out = String::new();
        let _ = client.read_to_string(&mut out).await;
        assert!(out.starts_with("HTTP/1.1 400"), "no download over the local socket: {out}");
    }

    #[tokio::test]
    async fn the_local_socket_takes_no_upload() {
        let (mut client, server) = tokio::net::UnixStream::pair().unwrap();
        tokio::spawn(dispatch(server, Peer::Local, ctx(Arc::new(Mutex::new(HashMap::new()))), false));
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        client.write_all(b"PUT /up/0123456789abcdef0123456789abcdef?exp=1&sig=x HTTP/1.1\r\nContent-Length: 0\r\n\r\n").await.unwrap();
        let mut out = String::new();
        let _ = client.read_to_string(&mut out).await;
        assert!(out.starts_with("HTTP/1.1 400"), "no upload over the local socket: {out}");
    }
}
