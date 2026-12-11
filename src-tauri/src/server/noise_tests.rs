//! Board #236 rows: the device road on the gateway (rulings 236-2, 236-3; plan § 4 "When a handshake
//! counts"). The published vectors, the framing, and the login through `dispatch` with in-memory
//! books (test code only: a production gateway has none, ruling 236-2 (d)).
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use futures_util::{SinkExt, StreamExt};
use snow::Builder;
use tokio_tungstenite::tungstenite::Message;

use super::connection::{dispatch, ConnContext, Peer};
use super::AuthTracker;
use super::noise::{Books, DeviceBook, Known, NoiseDoor, PairingBook, IK, IKPSK2};
use super::wire::{RecvHalf, SendHalf};
use crate::agent_notifications::AgentNotificationHub;

// ── The published vectors (ruling 236-2 (f)) ─────────────────────────────────────────────────

/// The published file, read at test time (board #251: no committed copy, no hash literal).
/// NAMED LIMIT (rulings 251-1 (1), 251-2 (3)): the file is found through the RUN's `CARGO_HOME`
/// (else `~/.cargo`), as the first `registry/src/*/snow-0.10.3/tests/vectors/cacophony.txt`, not
/// through the path the compiler built snow from; the isolated runner and the gates use one
/// registry for both, so there they are the same unpacked crate. Its bytes are not pinned: they are
/// as trustworthy as the snow code under test (cargo checks the crate's archive against Cargo.lock's
/// checksum once, when it unpacks it, not the unpacked directory afterwards). What the row DOES pin
/// is each vector's exact shape (`decode_vector`) and that every message in it was run, so a
/// stripped, emptied or malformed vector fails naming its protocol and field. NAMED LIMIT (ruling
/// 251-4): a member duplicated in the file's JSON is read as serde_json reads it (the last wins).
fn published_file() -> Vec<u8> {
    let home = std::env::var("CARGO_HOME").map(std::path::PathBuf::from).unwrap_or_else(|_| std::path::PathBuf::from(std::env::var("HOME").unwrap()).join(".cargo"));
    let src = home.join("registry/src");
    for index in std::fs::read_dir(&src).unwrap_or_else(|e| panic!("{}: {e}", src.display())).flatten() {
        let f = index.path().join("snow-0.10.3/tests/vectors/cacophony.txt");
        if let Ok(b) = std::fs::read(&f) {
            return b;
        }
    }
    panic!("snow 0.10.3's tests/vectors/cacophony.txt is not under {}: the vectors cannot be checked against it", src.display());
}

/// The two suites of ruling 236-3 (b), each exactly once in the published file, by name.
fn published_vectors() -> Vec<(String, serde_json::Value)> {
    let file: serde_json::Value = serde_json::from_slice(&published_file()).expect("cacophony.txt is JSON");
    let all = file["vectors"].as_array().expect("a vectors list");
    [IK, IKPSK2].iter().map(|name| {
        let hits: Vec<&serde_json::Value> = all.iter().filter(|v| v["protocol_name"] == *name).collect();
        assert_eq!(hits.len(), 1, "{name}: exactly one published vector");
        (name.to_string(), hits[0].clone())
    }).collect()
}

/// The published file's shape of each selected vector at snow 0.10.3 (read from it on 2026-12-10,
/// rulings 251-2 (2), 251-3 (3)): EXACTLY these fields; 6 messages (two handshake, then transport),
/// each exactly a non-empty payload and ciphertext; every key and the handshake hash 32 bytes; and
/// for IKpsk2 exactly one psk on each end, 32 bytes. Prologues are 9 bytes.
const MESSAGES: usize = 6;
const KEYS: [&str; 6] = ["init_static", "init_ephemeral", "init_remote_static", "resp_static", "resp_ephemeral", "handshake_hash"];
const PROLOGUES: [&str; 2] = ["init_prologue", "resp_prologue"];
const PSKS: [&str; 2] = ["init_psks", "resp_psks"];

/// A vector decoded ONCE, every field checked before anything uses it (ruling 251-3 (3)): the
/// shape check and the handshake read the same values, and a malformed field fails naming the
/// protocol and the field, never in an unwrap.
struct Vector { keys: HashMap<&'static str, [u8; 32]>, prologues: HashMap<&'static str, Vec<u8>>, psks: Option<([u8; 32], [u8; 32])>, messages: Vec<(Vec<u8>, Vec<u8>)> }

fn hex_field(name: &str, field: &str, v: &serde_json::Value) -> Result<Vec<u8>, String> {
    let text = v.as_str().ok_or_else(|| format!("{name}: {field} is not a string"))?;
    hex::decode(text).map_err(|e| format!("{name}: {field} is not hex ({e})"))
}

fn key32(name: &str, field: &str, v: &serde_json::Value) -> Result<[u8; 32], String> {
    let b = hex_field(name, field, v)?;
    let n = b.len();
    b.try_into().map_err(|_| format!("{name}: {field} is {n} byte(s), the published vector has 32"))
}

fn decode_vector(name: &str, v: &serde_json::Value) -> Result<Vector, String> {
    let with_psk = match name { IK => false, IKPSK2 => true, _ => return Err(format!("{name}: no pinned shape")) };
    let obj = v.as_object().ok_or_else(|| format!("{name}: the vector is not an object"))?;
    let mut want: Vec<&str> = ["protocol_name", "messages"].into_iter().chain(KEYS).chain(PROLOGUES).collect();
    if with_psk { want.extend(PSKS); }
    for k in obj.keys() {
        if !want.contains(&k.as_str()) { return Err(format!("{name}: {k} is not a field of the published vector")); }
    }
    for k in &want {
        if !obj.contains_key(*k) { return Err(format!("{name}: {k} is missing")); }
    }
    let mut keys = HashMap::new();
    for k in KEYS { keys.insert(k, key32(name, k, &v[k])?); }
    let mut prologues = HashMap::new();
    for k in PROLOGUES {
        let b = hex_field(name, k, &v[k])?;
        if b.len() != 9 { return Err(format!("{name}: {k} is {} byte(s), the published vector has 9", b.len())); }
        prologues.insert(k, b);
    }
    let psks = if with_psk {
        let one = |k: &str| -> Result<[u8; 32], String> {
            let list = v[k].as_array().ok_or_else(|| format!("{name}: {k} is not a list"))?;
            if list.len() != 1 { return Err(format!("{name}: {k} holds {} psk(s), the published vector has 1", list.len())); }
            key32(name, k, &list[0])
        };
        Some((one("init_psks")?, one("resp_psks")?))
    } else { None };
    let list = v["messages"].as_array().ok_or_else(|| format!("{name}: messages is not a list"))?;
    if list.len() != MESSAGES { return Err(format!("{name}: {} message(s), the published vector has {MESSAGES}", list.len())); }
    let mut messages = Vec::new();
    for (k, m) in list.iter().enumerate() {
        let fields = m.as_object().map(|o| { let mut f: Vec<&str> = o.keys().map(String::as_str).collect(); f.sort(); f });
        if fields.as_deref() != Some(&["ciphertext", "payload"][..]) { return Err(format!("{name}: message {k} is not exactly a payload and a ciphertext")); }
        let (p, c) = (hex_field(name, &format!("message {k} payload"), &m["payload"])?, hex_field(name, &format!("message {k} ciphertext"), &m["ciphertext"])?);
        if p.is_empty() || c.is_empty() { return Err(format!("{name}: message {k} has an empty payload or ciphertext")); }
        messages.push((p, c));
    }
    Ok(Vector { keys, prologues, psks, messages })
}

#[test]
fn the_vectors_come_from_the_pinned_crate_the_build_compiled() {
    let toml = include_str!("../../Cargo.toml");
    assert!(toml.lines().any(|l| l.starts_with("snow = { version = \"=0.10.3\"")), "snow is pinned to the version whose file is read");
    // This row catches the vector's SHAPE (fields, counts, lengths, hex); a payload or ciphertext of the right
    // shape but other bytes (one shortened) is caught by the_published_ik_and_ikpsk2_vectors_pass, byte for byte.
    for (name, v) in published_vectors() {
        decode_vector(&name, &v).unwrap_or_else(|e| panic!("{e}"));
    }
}

/// The decode refuses every malformed vector by protocol and field (validator's controls on #251:
/// a stripped vector, an extra psk on IK, a 1-byte psk, a non-hex key, an odd-length key; and an
/// empty payload, a missing field).
#[test]
fn a_malformed_vector_fails_its_decode_by_protocol_and_field() {
    let vs = published_vectors();
    let (ik, psk2) = (&vs[0].1, &vs[1].1);
    let refuse = |name: &str, v: serde_json::Value| decode_vector(name, &v).err().unwrap_or_else(|| panic!("{name}: accepted"));
    let edit = |v: &serde_json::Value, f: &dyn Fn(&mut serde_json::Value)| { let mut c = v.clone(); f(&mut c); c };
    let some_psk = psk2["resp_psks"].clone();
    assert_eq!(refuse(IK, edit(ik, &|c| c["messages"].as_array_mut().unwrap().truncate(2))), format!("{IK}: 2 message(s), the published vector has 6"));
    assert_eq!(refuse(IK, edit(ik, &|c| c["resp_psks"] = some_psk.clone())), format!("{IK}: resp_psks is not a field of the published vector"));
    assert_eq!(refuse(IKPSK2, edit(psk2, &|c| c["resp_psks"] = serde_json::json!(["00"]))), format!("{IKPSK2}: resp_psks is 1 byte(s), the published vector has 32"));
    assert_eq!(refuse(IKPSK2, edit(psk2, &|c| c["init_psks"] = serde_json::json!([]))), format!("{IKPSK2}: init_psks holds 0 psk(s), the published vector has 1"));
    assert!(refuse(IK, edit(ik, &|c| c["resp_static"] = serde_json::json!("zz".repeat(32)))).starts_with(&format!("{IK}: resp_static is not hex")));
    assert!(refuse(IK, edit(ik, &|c| c["init_static"] = serde_json::json!("a".repeat(65)))).starts_with(&format!("{IK}: init_static is not hex")));
    assert_eq!(refuse(IK, edit(ik, &|c| c["messages"][3]["payload"] = serde_json::json!(""))), format!("{IK}: message 3 has an empty payload or ciphertext"));
    assert_eq!(refuse(IK, edit(ik, &|c| { c.as_object_mut().unwrap().remove("handshake_hash"); })), format!("{IK}: handshake_hash is missing"));
}

/// Both vectors through snow, exactly as the gateway builds its states (fixed ephemerals: the
/// vectors' own, a test-only door of snow), with the DECODED values only.
#[test]
fn the_published_ik_and_ikpsk2_vectors_pass() {
    for (name, v) in &published_vectors() {
        let d = decode_vector(name, v).unwrap_or_else(|e| panic!("{e}"));
        let k = |f: &str| &d.keys[f];
        let mut ib = Builder::new(name.parse().unwrap()).local_private_key(k("init_static")).unwrap().remote_public_key(k("init_remote_static")).unwrap().prologue(&d.prologues["init_prologue"]).unwrap().fixed_ephemeral_key_for_testing_only(k("init_ephemeral"));
        let mut rb = Builder::new(name.parse().unwrap()).local_private_key(k("resp_static")).unwrap().prologue(&d.prologues["resp_prologue"]).unwrap().fixed_ephemeral_key_for_testing_only(k("resp_ephemeral"));
        if let Some((a, b)) = d.psks.as_ref() {
            ib = ib.psk(2, a).unwrap();
            rb = rb.psk(2, b).unwrap();
        }
        let mut i = ib.build_initiator().unwrap();
        let mut r = rb.build_responder().unwrap();
        let mut ran = 0;
        let mut buf = vec![0u8; 65535];
        let mut out = vec![0u8; 65535];
        // Two handshake messages, then transport, alternating initiator and responder.
        for (n, (payload, cipher)) in d.messages.iter().take(2).enumerate() {
            let (w, rd) = if n % 2 == 0 { (&mut i, &mut r) } else { (&mut r, &mut i) };
            let len = w.write_message(payload, &mut buf).unwrap();
            assert_eq!(&buf[..len], &cipher[..], "{name} message {n}");
            let p = rd.read_message(&buf[..len], &mut out).unwrap();
            assert_eq!(&out[..p], &payload[..]);
            ran += 1;
        }
        assert_eq!(i.get_handshake_hash(), &k("handshake_hash")[..], "{name} handshake hash");
        let mut i = i.into_transport_mode().unwrap();
        let mut r = r.into_transport_mode().unwrap();
        for (n, (payload, cipher)) in d.messages.iter().enumerate().skip(2) {
            let (w, rd) = if n % 2 == 0 { (&mut i, &mut r) } else { (&mut r, &mut i) };
            let len = w.write_message(payload, &mut buf).unwrap();
            assert_eq!(&buf[..len], &cipher[..], "{name} message {n}");
            let p = rd.read_message(&buf[..len], &mut out).unwrap();
            assert_eq!(&out[..p], &payload[..]);
            ran += 1;
        }
        assert_eq!(ran, MESSAGES, "{name}: {ran} message(s) run through the handshake and the transport, the published vector has {MESSAGES}");
    }
}

// ── The framing (ruling 236-3 (a)) ───────────────────────────────────────────────────────────

/// A finished IK session's two ends as the gateway holds them (stateless transport, a counter per
/// half): (initiator's send, responder's receive).
pub(super) fn halves() -> (SendHalf, RecvHalf) {
    let p: snow::params::NoiseParams = IK.parse().unwrap();
    let s = Builder::new(p.clone()).generate_keypair().unwrap();
    let d = Builder::new(p.clone()).generate_keypair().unwrap();
    let mut i = Builder::new(p.clone()).local_private_key(&d.private).unwrap().remote_public_key(&s.public).unwrap().build_initiator().unwrap();
    let mut r = Builder::new(p).local_private_key(&s.private).unwrap().build_responder().unwrap();
    let (mut a, mut b) = (vec![0u8; 65535], vec![0u8; 65535]);
    let n = i.write_message(&[], &mut a).unwrap();
    r.read_message(&a[..n], &mut b).unwrap();
    let n = r.write_message(&[], &mut a).unwrap();
    i.read_message(&a[..n], &mut b).unwrap();
    // The initiator's send half and the responder's receive half, each from its own session's pair.
    let (_, tx) = super::wire::noise_pair(i.into_stateless_transport_mode().unwrap());
    let (rx, _) = super::wire::noise_pair(r.into_stateless_transport_mode().unwrap());
    (tx, rx)
}

/// The [length][message] chunks of one framed message.
fn chunks(m: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < m.len() {
        let n = u16::from_be_bytes([m[at], m[at + 1]]) as usize;
        out.push(m[at..at + 2 + n].to_vec());
        at += 2 + n;
    }
    out
}

#[test]
fn a_payload_rides_full_chunks_and_a_shorter_last_one_and_comes_back_whole() {
    // (payload length, chunks): 65,518 fills one; one more byte needs a second.
    for (len, want) in [(0usize, 1usize), (65_518, 1), (65_519, 2), (65_520, 2), (5 * 1024 * 1024, 81)] {
        let (mut tx, mut rx) = halves();
        let payload: Vec<u8> = (0..len).map(|i| (i % 251) as u8).collect();
        let m = tx.encrypt(&payload);
        let c = chunks(&m);
        assert_eq!(c.len(), want, "{len} bytes");
        assert!(c.iter().all(|c| c.len() - 2 <= 65_535), "every Noise message within its limit");
        assert_eq!(rx.decrypt(&m).unwrap(), payload, "{len} bytes back whole");
    }
}

#[test]
fn a_truncated_reordered_altered_or_extended_message_fails_whole() {
    let payload = vec![7u8; 65_518 * 2 + 10]; // three chunks
    let cases: Vec<(&str, Box<dyn Fn(Vec<Vec<u8>>) -> Vec<u8>>, &str)> = vec![
        ("the last chunk dropped", Box::new(|c: Vec<Vec<u8>>| c[..2].concat()), "Truncated"),
        ("two chunks swapped", Box::new(|c: Vec<Vec<u8>>| [c[1].clone(), c[0].clone(), c[2].clone()].concat()), "Decrypt"),
        ("a byte flipped", Box::new(|c: Vec<Vec<u8>>| { let mut m = c.concat(); m[100] ^= 1; m }), "Decrypt"),
        ("a length past the end", Box::new(|c: Vec<Vec<u8>>| { let mut m = c.concat(); m.truncate(m.len() - 1); m }), "Length"),
    ];
    for (what, cut, fault) in cases {
        let (mut tx, mut rx) = halves();
        let m = tx.encrypt(&payload);
        let err = rx.decrypt(&cut(chunks(&m))).unwrap_err();
        assert!(err.contains(fault), "{what}: {err}");
    }
    // An extra chunk after the last: a second message's chunk appended.
    let (mut tx, mut rx) = halves();
    let one = tx.encrypt(b"one");
    let two = tx.encrypt(b"two");
    let err = rx.decrypt(&[one, two].concat()).unwrap_err();
    assert!(err.contains("Trailing"), "{err}");
}

/// Ruling 236-6 (the reviewer's P2 on #236): a half knows its direction BY TYPE. Both Noise halves
/// share one session state with a counter each from 0, so a seal on the receive side would reuse a
/// (key, nonce) of the send stream; `RecvHalf` has no seal and `SendHalf` no open (read from source,
/// since a call that does not compile cannot be a runtime row), and nothing else in the server can
/// seal or open.
#[test]
fn a_half_seals_or_opens_by_its_type_and_nothing_else_does_either() {
    let src = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/server/wire.rs")).unwrap();
    let block = |head: &str| { let at = src.find(head).unwrap_or_else(|| panic!("{head}")); let rest = &src[at..]; rest[..rest.find("\n}\n").unwrap()].to_string() };
    let (send, recv) = (block("impl SendHalf {"), block("impl RecvHalf {"));
    assert!(send.contains("fn encrypt(") && !send.contains("fn decrypt(") && !send.contains("read_message"), "SendHalf only seals");
    assert!(recv.contains("fn decrypt(") && !recv.contains("fn encrypt(") && !recv.contains("write_message"), "RecvHalf only opens");
    assert_eq!(src.matches("ts.write_message(").count(), 1, "one seal on the device road, SendHalf's");
    assert_eq!(src.matches("ts.read_message(").count(), 1, "one open on the device road, RecvHalf's");
    assert!(!src.contains("struct HalfCipher"), "no half that does both");
    // Ruling 236-10: ONE constructor makes the Noise pair, consuming the state; nothing else.
    assert_eq!(src.matches("Road::Noise(ts").count(), 2 + 2, "the pair's two halves, and the two match arms");
    assert_eq!(src.matches("fn noise_pair(ts: snow::StatelessTransportState) -> (RecvHalf, SendHalf)").count(), 1, "it takes the state by value");
    assert!(!src.contains("derive(Clone") && !src.contains("impl Clone"), "no half, road or state is cloned out");
    let server = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/server");
    for f in ["noise.rs", "connection.rs", "mod.rs"] {
        let t = std::fs::read_to_string(server.join(f)).unwrap();
        assert!(!t.contains("Road::Noise") && !t.contains("SendHalf {") && !t.contains("RecvHalf {"), "{f} makes no half itself");
    }
    let (mut tx, mut rx) = halves();
    assert_eq!(rx.decrypt(&tx.encrypt(b"one")).unwrap(), b"one");
}

// ── The login through dispatch, with in-memory books ─────────────────────────────────────────

#[derive(Default)]
struct MemDevices {
    known: Mutex<HashMap<[u8; 32], String>>,
    revoked: Mutex<HashSet<[u8; 32]>>,
    confirmed: Mutex<Vec<String>>,
}
impl DeviceBook for MemDevices {
    fn lookup(&self, key: &[u8; 32]) -> Known {
        if self.revoked.lock().unwrap().contains(key) {
            return Known::Refused;
        }
        self.known.lock().unwrap().get(key).map_or(Known::Refused, |id| Known::Device(id.clone()))
    }
    fn confirmed(&self, device: &str, _key: &[u8; 32]) -> Option<bool> {
        self.confirmed.lock().unwrap().push(device.to_string());
        Some(false)
    }
}

#[derive(Default)]
struct MemPairing {
    codes: Mutex<HashMap<Vec<u8>, [u8; 32]>>,
    consumed: Mutex<Vec<(Vec<u8>, [u8; 32])>>,
}
impl PairingBook for MemPairing {
    fn psk(&self, id: &[u8]) -> Option<[u8; 32]> {
        self.codes.lock().unwrap().get(id).copied()
    }
    fn consume(&self, id: &[u8], key: &[u8; 32]) -> Option<String> {
        self.codes.lock().unwrap().remove(id)?;
        self.consumed.lock().unwrap().push((id.to_vec(), *key));
        Some(format!("dev-{}", hex::encode(&id[..2])))
    }
}

pub(super) struct Rig {
    pub(super) s: snow::Keypair,
    devices: Arc<MemDevices>,
    pairing: Arc<MemPairing>,
    tracker: AuthTracker,
}

impl Rig {
    pub(super) fn new() -> Self {
        let s = Builder::new(IK.parse().unwrap()).generate_keypair().unwrap();
        Rig { s, devices: Arc::default(), pairing: Arc::default(), tracker: Arc::new(tokio::sync::Mutex::new(HashMap::new())) }
    }
    fn ctx(&self, books: bool) -> ConnContext {
        let key: [u8; 32] = self.s.private.clone().try_into().unwrap();
        let noise = if books {
            NoiseDoor::with_books(&key, Books { devices: self.devices.clone(), pairing: self.pairing.clone() })
        } else {
            NoiseDoor::production(&key)
        };
        self.ctx_with(noise)
    }
    /// A connection context on `noise` (board #237: a door with the real `devices::Gate`).
    pub(super) fn ctx_with(&self, noise: NoiseDoor) -> ConnContext {
        ConnContext {
            token: Arc::new("tok-236".into()),
            doors: Arc::new(crate::server::keys::test_doors()),
            machine_id: Arc::new("m-236".into()),
            auth_tracker: self.tracker.clone(),
            resize_tracker: Arc::new(std::sync::Mutex::new(Default::default())),
            grace_secs: 0,
            notifications: Arc::new(AgentNotificationHub::load()),
            endpoint: Arc::new(serde_json::json!({ "port": 1, "config": "/c" })),
            trusted_proxies: Arc::new(Default::default()),
            listen: Arc::new(serde_json::json!({ "host": "127.0.0.1", "port": 1, "tls": false })),
            noise: Arc::new(noise),
        }
    }
    fn device(&self, id: &str) -> snow::Keypair {
        let d = Builder::new(IK.parse().unwrap()).generate_keypair().unwrap();
        self.devices.known.lock().unwrap().insert(d.public.clone().try_into().unwrap(), id.into());
        d
    }
    pub(super) fn fails(&self) -> u32 {
        self.fails_of("192.0.2.36")
    }
    pub(super) fn fails_of(&self, ip: &str) -> u32 {
        self.tracker.try_lock().unwrap().get(&ip.parse::<std::net::IpAddr>().unwrap()).map_or(0, |e| e.0)
    }
}

pub(super) type Ws = tokio_tungstenite::WebSocketStream<tokio::net::UnixStream>;

/// A TCP peer's connection through `dispatch`, and the greeting's text.
pub(super) async fn connect(ctx: ConnContext) -> (Ws, String) {
    let (client, server) = tokio::net::UnixStream::pair().unwrap();
    tokio::spawn(dispatch(server, Peer::Tcp("192.0.2.36:4000".parse().unwrap()), ctx, false));
    let (mut ws, _) = tokio_tungstenite::client_async("ws://local/", client).await.unwrap();
    let greeting = ws.next().await.unwrap().unwrap().into_text().unwrap().to_string();
    (ws, greeting)
}

/// The prologue both ends bind (`wire::noise_prologue`).
pub(super) fn prologue(greeting: &str) -> Vec<u8> {
    super::wire::noise_prologue(greeting)
}

/// The initiator's handshake state for `kind` against `pinned`.
pub(super) fn initiator(kind: &str, local: &[u8], pinned: &[u8], prologue: &[u8], psk: Option<&[u8; 32]>) -> snow::HandshakeState {
    let pattern = if kind == "pair" { IKPSK2 } else { IK };
    let mut b = Builder::new(pattern.parse().unwrap()).local_private_key(local).unwrap().remote_public_key(pinned).unwrap().prologue(prologue).unwrap();
    if let Some(k) = psk {
        b = b.psk(2, k).unwrap();
    }
    b.build_initiator().unwrap()
}

pub(super) async fn send_m1<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(ws: &mut tokio_tungstenite::WebSocketStream<S>, kind: &str, hs: &mut snow::HandshakeState, payload: &[u8]) -> Vec<u8> {
    let mut buf = vec![0u8; 65535];
    let n = hs.write_message(payload, &mut buf).unwrap();
    let m1 = buf[..n].to_vec();
    ws.send(Message::Text(serde_json::json!({ "id": 1, "method": "auth", "params": { "kind": kind, "noise": hex::encode(&m1) } }).to_string().into())).await.unwrap();
    m1
}

pub(super) async fn next_text<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(ws: &mut tokio_tungstenite::WebSocketStream<S>) -> String {
    loop {
        match ws.next().await {
            Some(Ok(Message::Text(t))) => return t.to_string(),
            Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
            other => return format!("{other:?}"),
        }
    }
}

/// Read message 2 and take the session as the client holds it: (send, receive).
pub(super) async fn finish<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(ws: &mut tokio_tungstenite::WebSocketStream<S>, mut hs: snow::HandshakeState) -> Result<(SendHalf, RecvHalf), String> {
    let t = next_text(ws).await;
    let v: serde_json::Value = serde_json::from_str(&t).map_err(|_| t.clone())?;
    let m2 = hex::decode(v["noise"].as_str().ok_or_else(|| t.clone())?).unwrap();
    let mut out = vec![0u8; 65535];
    hs.read_message(&m2, &mut out).map_err(|e| format!("message 2: {e:?}"))?;
    let (rx, tx) = super::wire::noise_pair(hs.into_stateless_transport_mode().unwrap());
    Ok((tx, rx))
}

/// The confirmation (the empty payload as the first transport message), then the login answer.
pub(super) async fn confirm(ws: &mut Ws, tx: &mut SendHalf, rx: &mut RecvHalf) -> serde_json::Value {
    ws.send(Message::Binary(tx.encrypt(&[]).into())).await.unwrap();
    let answer = loop {
        match ws.next().await.unwrap().unwrap() {
            Message::Binary(b) => break b,
            Message::Ping(_) | Message::Pong(_) => continue,
            m => panic!("not the sealed answer: {m:?}"),
        }
    };
    let plain = super::wire::decode_wire_payload(&rx.decrypt(&answer).unwrap()).unwrap();
    serde_json::from_str(&plain).unwrap()
}

/// Wait until the gateway closed the connection, so what it counts at the end is counted. A
/// gateway that keeps it open fails the row in 10 s instead of hanging it.
pub(super) async fn closed(ws: &mut Ws) {
    let drained = async { while let Some(Ok(_)) = ws.next().await {} };
    tokio::time::timeout(std::time::Duration::from_secs(10), drained).await.expect("the gateway closed the connection");
}

#[tokio::test]
async fn a_production_gateway_refuses_the_device_login_and_counts_it() {
    let rig = Rig::new();
    let d = Builder::new(IK.parse().unwrap()).generate_keypair().unwrap();
    for kind in ["device", "pair"] {
        let (mut ws, greeting) = connect(rig.ctx(false)).await;
        let mut hs = initiator(kind, &d.private, &rig.s.public, &prologue(&greeting), (kind == "pair").then_some(&[1; 32]));
        send_m1(&mut ws, kind, &mut hs, if kind == "pair" { &[0; 8] } else { &[] }).await;
        let t = next_text(&mut ws).await;
        assert!(t.contains("does not offer the device login"), "{kind}: {t}");
        closed(&mut ws).await;
    }
    assert_eq!(rig.fails(), 2, "each counted in the lockout");
    let greeting = connect(rig.ctx(false)).await.1;
    let auth: serde_json::Value = serde_json::from_str::<serde_json::Value>(&greeting).unwrap()["auth"].clone();
    assert_eq!(auth, serde_json::json!(["token"]), "and it announces neither kind");
}

#[tokio::test]
async fn a_known_device_logs_in_and_only_the_confirmation_changes_state() {
    let rig = Rig::new();
    let d = rig.device("dev-a");
    let (mut ws, greeting) = connect(rig.ctx(true)).await;
    let mut hs = initiator("device", &d.private, &rig.s.public, &prologue(&greeting), None);
    send_m1(&mut ws, "device", &mut hs, &[]).await;
    let (mut tx, mut rx) = finish(&mut ws, hs).await.unwrap();
    assert!(rig.devices.confirmed.lock().unwrap().is_empty(), "message 2 sent: nothing recorded yet");
    let answer = confirm(&mut ws, &mut tx, &mut rx).await;
    assert_eq!(answer["result"]["authenticated"], true, "{answer}");
    assert_eq!(answer["result"]["machine_id"], "m-236");
    assert_eq!(answer["result"]["device"], "dev-a");
    assert_eq!(*rig.devices.confirmed.lock().unwrap(), ["dev-a"], "the confirmed login is recorded once");
    assert_eq!(rig.fails(), 0);

    // ONE ORDER PER DIRECTION (ruling 236-3 (c)): fifty requests at once, each answered, every
    // frame opened in order under its half's own counter.
    for id in 0..50u64 {
        let req = serde_json::json!({ "id": 100 + id, "method": "ping", "params": {} }).to_string();
        ws.send(Message::Binary(tx.encrypt(&super::wire::encode_wire_payload(&req)).into())).await.unwrap();
    }
    let mut ids = HashSet::new();
    while ids.len() < 50 {
        match ws.next().await.unwrap().unwrap() {
            Message::Binary(b) => {
                let v: serde_json::Value = serde_json::from_str(&super::wire::decode_wire_payload(&rx.decrypt(&b).unwrap()).unwrap()).unwrap();
                if let Some(id) = v["id"].as_u64() {
                    assert_eq!(v["result"], "pong", "{v}");
                    ids.insert(id);
                }
            }
            Message::Ping(_) | Message::Pong(_) => {}
            m => panic!("{m:?}"),
        }
    }
    assert_eq!(ids, (100..150).collect::<HashSet<u64>>());

    // A text frame on the device road ends the session.
    ws.send(Message::Text(r#"{"id":9,"method":"ping"}"#.into())).await.unwrap();
    closed(&mut ws).await;
}

#[tokio::test]
async fn a_wrong_pinned_key_an_unknown_or_revoked_device_is_refused_at_message_one_and_counted() {
    let rig = Rig::new();
    let d = rig.device("dev-a");
    let other = Builder::new(IK.parse().unwrap()).generate_keypair().unwrap();
    let revoked = rig.device("dev-r");
    rig.devices.revoked.lock().unwrap().insert(revoked.public.clone().try_into().unwrap());
    let cases: [(&str, &[u8], &[u8]); 3] = [
        ("a wrong pinned key", &d.private, &other.public),
        ("an unknown device", &other.private, &rig.s.public),
        ("a revoked device", &revoked.private, &rig.s.public),
    ];
    for (n, (what, local, pinned)) in cases.into_iter().enumerate() {
        let (mut ws, greeting) = connect(rig.ctx(true)).await;
        let mut hs = initiator("device", local, pinned, &prologue(&greeting), None);
        send_m1(&mut ws, "device", &mut hs, &[]).await;
        let t = next_text(&mut ws).await;
        assert!(t.contains("device login refused"), "{what}: {t}");
        closed(&mut ws).await;
        assert_eq!(rig.fails(), n as u32 + 1, "{what}: counted");
    }
    assert!(rig.devices.confirmed.lock().unwrap().is_empty(), "nothing recorded");
}

#[tokio::test]
async fn a_replayed_or_unconfirmed_message_one_changes_nothing_and_only_a_wrong_thing_counts() {
    let rig = Rig::new();
    let d = rig.device("dev-a");
    rig.pairing.codes.lock().unwrap().insert(vec![5; 8], [9; 32]);

    // Ruling 236-9: message 1 + 2, and the initiator ends cleanly before confirming: NOT counted.
    let (mut ws, greeting) = connect(rig.ctx(true)).await;
    let mut hs = initiator("device", &d.private, &rig.s.public, &prologue(&greeting), None);
    let recorded = send_m1(&mut ws, "device", &mut hs, &[]).await;
    finish(&mut ws, hs).await.unwrap();
    ws.close(None).await.unwrap();
    closed(&mut ws).await;
    assert_eq!(rig.fails(), 0, "a clean end before the confirmation is not counted");

    // The same with the auth deadline passing (1 s here): not counted either, and the socket is closed.
    let restore = *super::connection::TEST_TIMINGS.lock().unwrap();
    *super::connection::TEST_TIMINGS.lock().unwrap() = (restore.0, restore.1, 1);
    let (mut ws, greeting) = connect(rig.ctx(true)).await;
    *super::connection::TEST_TIMINGS.lock().unwrap() = restore;
    let mut hs = initiator("device", &d.private, &rig.s.public, &prologue(&greeting), None);
    send_m1(&mut ws, "device", &mut hs, &[]).await;
    finish(&mut ws, hs).await.unwrap();
    closed(&mut ws).await;
    assert_eq!(rig.fails(), 0, "the deadline closes it, uncounted");

    // A text frame in the confirmation's place: counted.
    let (mut ws, greeting) = connect(rig.ctx(true)).await;
    let mut hs = initiator("device", &d.private, &rig.s.public, &prologue(&greeting), None);
    send_m1(&mut ws, "device", &mut hs, &[]).await;
    finish(&mut ws, hs).await.unwrap();
    ws.send(Message::Text(r#"{"id":2,"method":"ping"}"#.into())).await.unwrap();
    closed(&mut ws).await;
    assert_eq!(rig.fails(), 1, "a wrong frame in the confirmation's place counts");
    assert!(rig.devices.confirmed.lock().unwrap().is_empty(), "and nothing was recorded");

    // The recorded message 1 replayed on a new connection: another greeting, another prologue.
    let (mut ws, _) = connect(rig.ctx(true)).await;
    ws.send(Message::Text(serde_json::json!({ "id": 1, "method": "auth", "params": { "kind": "device", "noise": hex::encode(&recorded) } }).to_string().into())).await.unwrap();
    let t = next_text(&mut ws).await;
    assert!(t.contains("device login refused"), "a replay: {t}");
    closed(&mut ws).await;
    assert_eq!(rig.fails(), 2, "a replay counts");

    // A pairing answered and confirmed with garbage: the code stays, nothing recorded.
    let p = Builder::new(IK.parse().unwrap()).generate_keypair().unwrap();
    let (mut ws, greeting) = connect(rig.ctx(true)).await;
    let mut hs = initiator("pair", &p.private, &rig.s.public, &prologue(&greeting), Some(&[9; 32]));
    send_m1(&mut ws, "pair", &mut hs, &[5; 8]).await;
    finish(&mut ws, hs).await.unwrap();
    ws.send(Message::Binary(vec![0, 20, 1, 2, 3].into())).await.unwrap();
    closed(&mut ws).await;
    assert_eq!(rig.fails(), 3, "a failed confirmation counts");
    assert!(rig.pairing.codes.lock().unwrap().contains_key(&vec![5u8; 8]), "the code is not consumed");
    assert!(rig.pairing.consumed.lock().unwrap().is_empty() && rig.devices.confirmed.lock().unwrap().is_empty(), "nothing changed");
}

#[tokio::test]
async fn a_pairing_is_consumed_only_on_confirmation_and_a_wrong_code_is_refused_and_kept() {
    let rig = Rig::new();
    rig.pairing.codes.lock().unwrap().insert(vec![5; 8], [9; 32]);
    let p = Builder::new(IK.parse().unwrap()).generate_keypair().unwrap();

    // The right id, a wrong secret: message 2 does not read on the device; nothing is consumed.
    let (mut ws, greeting) = connect(rig.ctx(true)).await;
    let mut hs = initiator("pair", &p.private, &rig.s.public, &prologue(&greeting), Some(&[8; 32]));
    send_m1(&mut ws, "pair", &mut hs, &[5; 8]).await;
    assert!(finish(&mut ws, hs).await.err().unwrap().contains("message 2"), "a wrong code fails the handshake");
    ws.close(None).await.unwrap();
    closed(&mut ws).await;
    // Ruling 236-9: the device, unable to read message 2, ends cleanly: not counted (the secret is 128
    // random bits, and a guess can be tested only against message 2, offline as well as on line).
    assert_eq!(rig.fails(), 0);
    assert!(rig.pairing.codes.lock().unwrap().contains_key(&vec![5u8; 8]), "a wrong code does not consume it");

    // An unknown id: refused at message 1.
    let (mut ws, greeting) = connect(rig.ctx(true)).await;
    let mut hs = initiator("pair", &p.private, &rig.s.public, &prologue(&greeting), Some(&[9; 32]));
    send_m1(&mut ws, "pair", &mut hs, &[6; 8]).await;
    assert!(next_text(&mut ws).await.contains("device login refused"));
    closed(&mut ws).await;
    assert_eq!(rig.fails(), 1, "an unknown id is refused at message 1, counted");

    // The right code: consumed at the confirmation, under the device's key.
    let (mut ws, greeting) = connect(rig.ctx(true)).await;
    let mut hs = initiator("pair", &p.private, &rig.s.public, &prologue(&greeting), Some(&[9; 32]));
    send_m1(&mut ws, "pair", &mut hs, &[5; 8]).await;
    let (mut tx, mut rx) = finish(&mut ws, hs).await.unwrap();
    assert!(rig.pairing.consumed.lock().unwrap().is_empty(), "not before the confirmation");
    let answer = confirm(&mut ws, &mut tx, &mut rx).await;
    assert_eq!(answer["result"]["authenticated"], true, "{answer}");
    assert_eq!(answer["result"]["device"], "dev-0505");
    let key: [u8; 32] = p.public.clone().try_into().unwrap();
    assert_eq!(*rig.pairing.consumed.lock().unwrap(), [(vec![5u8; 8], key)], "consumed once, under the device's key");
    assert_eq!(rig.fails(), 0, "a success clears the counter");
}

/// Acceptance 4 (ruling 236-5): the web client, with the committed WebAssembly module, logs in on the
/// device road against THIS native gateway: node runs the real connection.ts and the product's loader
/// (scripts/noise-cross.mjs) against a gateway on a loopback port with in-memory books.
#[tokio::test]
async fn the_web_client_logs_in_on_the_device_road_against_the_native_gateway() {
    let rig = Rig::new();
    let d = rig.device("dev-web");
    rig.pairing.codes.lock().unwrap().insert(vec![0x0c; 8], [0x2a; 32]);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (login, pairing) = (rig.ctx(true), rig.ctx(true));
    tokio::spawn(async move {
        for ctx in [login, pairing] {
            let (stream, addr) = listener.accept().await.unwrap();
            tokio::spawn(super::connection::handle_connection(stream, addr, ctx));
        }
    });
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
    let run = tokio::process::Command::new("node")
        .current_dir(&repo)
        .args(["scripts/noise-cross.mjs", &format!("ws://127.0.0.1:{port}/"), &hex::encode(&rig.s.public), &hex::encode(&d.private), &hex::encode([0x0c; 8]), &hex::encode([0x2a; 32])])
        .output();
    let out = tokio::time::timeout(std::time::Duration::from_secs(60), run).await.expect("node finished within 60 s").expect("node runs (the row needs node on PATH)");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "node: {}\n{stdout}\n{}", out.status, String::from_utf8_lossy(&out.stderr));
    let v: serde_json::Value = serde_json::from_str(stdout.trim().lines().last().unwrap_or("")).unwrap_or_else(|_| panic!("{stdout}"));
    assert_eq!(v["machine"], "m-236", "{v}");
    assert_eq!(v["sealed"], true);
    assert_eq!(v["pings"], serde_json::json!(vec!["pong"; 20]));
    assert_eq!(v["big"], "pong", "a one-megabyte request is opened whole");
    // IKpsk2 from the module's initiator: the code is consumed, under the new device's id.
    assert_eq!(v["paired"], "dev-0c0c", "{v}");
    assert_eq!(rig.pairing.consumed.lock().unwrap().len(), 1, "the code is consumed once");
    // A pairing's confirmation is the consume itself (#237: the new device's first key is current).
    assert_eq!(*rig.devices.confirmed.lock().unwrap(), ["dev-web"], "the login confirmed once; the pairing by its consume");
}

#[tokio::test]
async fn a_door_with_books_announces_device_and_pair_and_one_without_only_the_token() {
    let rig = Rig::new();
    let auth = |g: String| serde_json::from_str::<serde_json::Value>(&g).unwrap()["auth"].clone();
    assert_eq!(auth(connect(rig.ctx(true)).await.1), serde_json::json!(["token", "device", "pair"]));
    assert_eq!(auth(connect(rig.ctx(false)).await.1), serde_json::json!(["token"]));
}

/// tmm's device road (board #236): `probe::login` with a device key logs in through `dispatch`,
/// asks on the sealed session, and is refused by name for a wrong pinned key or an unknown key.
#[tokio::test]
async fn tmm_logs_in_on_the_device_road_and_names_a_wrong_pinned_key() {
    use crate::gateway::probe::{login, DeviceKey};
    let rig = Rig::new();
    let d = rig.device("dev-tmm");
    let key = |k: &[u8]| -> [u8; 32] { k.try_into().unwrap() };
    let dial = |device: DeviceKey| {
        let (client, server) = tokio::net::UnixStream::pair().unwrap();
        tokio::spawn(dispatch(server, Peer::Tcp("192.0.2.36:4000".parse().unwrap()), rig.ctx(true), false));
        async move { login(client, "ws://local/", "no-token", Some(&device)).await }
    };
    let (answer, mut sess) = dial(DeviceKey { key: key(&d.private), pinned: key(&rig.s.public) }).await.map_err(|r| format!("{r:?}")).unwrap();
    assert_eq!(answer["result"]["machine_id"], "m-236", "{answer}");
    assert_eq!(answer["result"]["device"], "dev-tmm");
    assert!(matches!(sess.request("ping", serde_json::json!({})).await, crate::gateway::probe::Asked::Result(v) if v == "pong"));
    let other = Builder::new(IK.parse().unwrap()).generate_keypair().unwrap();
    let wrong = dial(DeviceKey { key: key(&d.private), pinned: key(&other.public) }).await.err().map(|r| format!("{r:?}"));
    assert_eq!(wrong.as_deref(), Some("DeviceRefused"), "a wrong pinned key: the gateway cannot read message 1");
    let unknown = dial(DeviceKey { key: key(&other.private), pinned: key(&rig.s.public) }).await.err().map(|r| format!("{r:?}"));
    assert_eq!(unknown.as_deref(), Some("DeviceRefused"));
}

/// A peer that logs `tmm` in (the device road under `s`, or the token road for any proof) and then
/// answers the first request with a TEXT frame: what tmm's session does with it (ruling 236-8 (3)).
async fn peer_answering_text(device_road: bool, s: snow::Keypair) -> tokio::net::UnixStream {
    let (client, server) = tokio::net::UnixStream::pair().unwrap();
    tokio::spawn(async move {
        let mut ws = tokio_tungstenite::accept_async(server).await.unwrap();
        let nonce = [7u8; 16];
        let greeting = super::wire::greeting(&nonce, if device_road { super::wire::DEVICE_AUTH_KINDS } else { super::wire::AUTH_KINDS });
        ws.send(Message::Text(greeting.clone().into())).await.unwrap();
        let hello: serde_json::Value = serde_json::from_str(&next_text_any(&mut ws).await).unwrap();
        let answer = super::wire::encode_wire_payload(r#"{"result":{"authenticated":true,"machine_id":"m-text"}}"#);
        let mut send = if device_road {
            let mut hs = Builder::new(IK.parse().unwrap()).local_private_key(&s.private).unwrap().prologue(&prologue(&greeting)).unwrap().build_responder().unwrap();
            let mut buf = vec![0u8; 65535];
            hs.read_message(&hex::decode(hello["params"]["noise"].as_str().unwrap()).unwrap(), &mut buf).unwrap();
            let n = hs.write_message(&[], &mut buf).unwrap();
            ws.send(Message::Text(serde_json::json!({ "noise": hex::encode(&buf[..n]) }).to_string().into())).await.unwrap();
            let (_, send) = super::wire::noise_pair(hs.into_stateless_transport_mode().unwrap());
            let _confirmation = ws.next().await;
            send
        } else {
            let cn: [u8; 16] = hex::decode(hello["params"]["client_nonce"].as_str().unwrap()).unwrap().try_into().unwrap();
            SendHalf::aes(&super::wire::derive_session_keys("no-token", &nonce, &cn).s2c)
        };
        ws.send(Message::Binary(send.encrypt(&answer).into())).await.unwrap();
        let _request = ws.next().await;
        ws.send(Message::Text(r#"{"id":2,"result":"not sealed"}"#.into())).await.unwrap();
        while let Some(Ok(_)) = ws.next().await {}
    });
    client
}

async fn next_text_any<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(ws: &mut tokio_tungstenite::WebSocketStream<S>) -> String {
    loop {
        if let Some(Ok(Message::Text(t))) = ws.next().await { return t.to_string(); }
    }
}

#[tokio::test]
async fn tmm_ends_a_device_session_on_a_text_frame_and_the_token_road_is_as_before() {
    use crate::gateway::probe::{login, Asked, DeviceKey};
    let s = Builder::new(IK.parse().unwrap()).generate_keypair().unwrap();
    let d = Builder::new(IK.parse().unwrap()).generate_keypair().unwrap();
    let key = DeviceKey { key: d.private.clone().try_into().unwrap(), pinned: s.public.clone().try_into().unwrap() };
    let (_, mut sess) = login(peer_answering_text(true, s).await, "ws://local/", "no-token", Some(&key)).await.map_err(|r| format!("{r:?}")).unwrap();
    assert_eq!(sess.request("ping", serde_json::json!({})).await, Asked::Failed("a text frame on the device road".into()), "the device road ends, by name");
    let unused = Builder::new(IK.parse().unwrap()).generate_keypair().unwrap();
    let (_, mut sess) = login(peer_answering_text(false, unused).await, "ws://local/", "no-token", None).await.map_err(|r| format!("{r:?}")).unwrap();
    assert_eq!(sess.request("ping", serde_json::json!({})).await, Asked::Failed("the gateway closed the session".into()), "the token road: today's outcome");
}

/// Ruling 236-12 (2): with a device login pending, EVERY frame that is not the confirmation is
/// counted once and ends the connection: an oversized text frame, and a binary frame the WebSocket
/// layer refuses as too large. Without one pending, an oversized text frame is refused as on main,
/// uncounted.
#[tokio::test]
async fn with_a_login_pending_every_wrong_frame_counts_once_and_without_one_the_oversize_rule_is_unchanged() {
    let rig = Rig::new();
    let d = rig.device("dev-a");
    let pending = || async {
        let (mut ws, greeting) = connect(rig.ctx(true)).await;
        let mut hs = initiator("device", &d.private, &rig.s.public, &prologue(&greeting), None);
        send_m1(&mut ws, "device", &mut hs, &[]).await;
        finish(&mut ws, hs).await.unwrap();
        ws
    };
    // Oversized text (9 KB, past the 8 KB pre-auth budget) in the confirmation's place.
    let mut ws = pending().await;
    ws.send(Message::Text("x".repeat(9 * 1024).into())).await.unwrap();
    closed(&mut ws).await;
    assert_eq!(rig.fails(), 1, "an oversized text frame in its place counts once");
    // A binary frame past the 16 MB frame limit: the WebSocket layer refuses it, counted once.
    let mut ws = pending().await;
    let _ = ws.send(Message::Binary(vec![0u8; 17 * 1024 * 1024].into())).await;
    closed(&mut ws).await;
    assert_eq!(rig.fails(), 2, "an oversized binary frame in its place counts once");
    // No login pending: the oversized text frame is refused as on main, and not counted.
    let (mut ws, _) = connect(rig.ctx(true)).await;
    ws.send(Message::Text("x".repeat(9 * 1024).into())).await.unwrap();
    closed(&mut ws).await;
    assert_eq!(rig.fails(), 2, "without a pending login the oversize refusal is uncounted, as before");
    assert!(rig.devices.confirmed.lock().unwrap().is_empty());
}

/// Ruling 236-13 (validator-2 and the reviewer on 63498ae9): a peer that drops the connection without
/// the closing handshake is read as Protocol(ResetWithoutClosingHandshake), and a TCP reset as an
/// I/O error. With a login pending both are ENDS (ruling 236-9), not wrong frames: not counted.
#[tokio::test]
async fn a_pending_login_dropped_without_a_close_frame_or_reset_is_not_counted() {
    let rig = Rig::new();
    let d = rig.device("dev-a");
    let (client, server) = tokio::net::UnixStream::pair().unwrap();
    let gateway = tokio::spawn(dispatch(server, Peer::Tcp("192.0.2.36:4000".parse().unwrap()), rig.ctx(true), false));
    let (mut ws, _) = tokio_tungstenite::client_async("ws://local/", client).await.unwrap();
    let greeting = ws.next().await.unwrap().unwrap().into_text().unwrap().to_string();
    let mut hs = initiator("device", &d.private, &rig.s.public, &prologue(&greeting), None);
    send_m1(&mut ws, "device", &mut hs, &[]).await;
    finish(&mut ws, hs).await.unwrap();
    drop(ws); // the socket closes with no close frame
    // The gateway's connection task has ended (the fact), then the count is read.
    tokio::time::timeout(std::time::Duration::from_secs(10), gateway).await.expect("the gateway saw the end").unwrap();
    assert_eq!(rig.fails(), 0, "a dropped connection is an end, not counted");

    // Ruling 236-15: on REAL loopback TCP, under the 127.0.0.1 key, a COUNTED case first (a text
    // frame in the confirmation's place: +1 exactly), so the rig is shown to count under that key;
    // then a drop with no close frame and a reset (SO_LINGER 0) leave the count where it is.
    // NAMED LIMIT: from outside, the row cannot tell a reset from a FIN (the kernel decides what
    // SO_LINGER 0 sends, and both roads are uncounted in the code); it shows the count only.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let pending_tcp = || async {
        let ctx = rig.ctx(true);
        let accept = listener.accept();
        let tcp = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let (stream, addr) = accept.await.unwrap();
        let gateway = tokio::spawn(super::connection::handle_connection(stream, addr, ctx));
        let (mut ws, _) = tokio_tungstenite::client_async(format!("ws://127.0.0.1:{port}/"), tcp).await.unwrap();
        let greeting = ws.next().await.unwrap().unwrap().into_text().unwrap().to_string();
        let mut hs = initiator("device", &d.private, &rig.s.public, &prologue(&greeting), None);
        send_m1(&mut ws, "device", &mut hs, &[]).await;
        finish(&mut ws, hs).await.unwrap();
        (ws, gateway)
    };
    let ended = |gateway: tokio::task::JoinHandle<()>| async move {
        tokio::time::timeout(std::time::Duration::from_secs(10), gateway).await.expect("the gateway's connection ended").unwrap();
    };
    let (mut ws, gateway) = pending_tcp().await;
    ws.send(Message::Text(r#"{"id":2,"method":"ping"}"#.into())).await.unwrap();
    ended(gateway).await;
    assert_eq!(rig.fails_of("127.0.0.1"), 1, "the control: this rig counts under 127.0.0.1");
    let (ws, gateway) = pending_tcp().await;
    drop(ws); // no close frame
    ended(gateway).await;
    assert_eq!(rig.fails_of("127.0.0.1"), 1, "a drop with no close frame over TCP is an end, not counted");
    let (ws, gateway) = pending_tcp().await;
    ws.get_ref().set_linger(Some(std::time::Duration::ZERO)).unwrap();
    drop(ws); // SO_LINGER 0
    ended(gateway).await;
    assert_eq!(rig.fails_of("127.0.0.1"), 1, "a reset is an end, not counted");
}
