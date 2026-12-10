//! Board #237 rows: the devices behind the device road, through the real door and a real snow
//! initiator, on a `Gate` over its own state.db (`Db::Own`). Keys and codes are made at run time.
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use futures_util::SinkExt;
use serde_json::json;
use snow::Builder;
use tokio_tungstenite::tungstenite::Message;

use super::super::noise::{Books, NoiseDoor, IK};
use super::super::noise_tests::{closed, connect, finish, initiator, next_text, prologue, send_m1, Rig};
use super::*;
use crate::projects::store::devices::{HOST, OVERLAP_SECS};
use crate::projects::store::Store;

struct G {
    rig: Rig,
    gate: Arc<Gate>,
    persisted: Arc<AtomicBool>,
    clock: Arc<AtomicI64>,
    k_rotations: Arc<std::sync::atomic::AtomicUsize>,
}

const T0: i64 = 2_000_000_000;

fn gate() -> G {
    let rig = Rig::new();
    let public: [u8; 32] = rig.s.public.clone().try_into().unwrap();
    let persisted = Arc::new(AtomicBool::new(true));
    let clock = Arc::new(AtomicI64::new(T0));
    let k_rotations = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let (p, c, k) = (persisted.clone(), clock.clone(), k_rotations.clone());
    let gate = Gate::new(Db::Own(Mutex::new(Store::open_memory().unwrap())), public, Box::new(move || p.load(Ordering::SeqCst)), Box::new(move || c.load(Ordering::SeqCst)))
        .rotating_k_with(Box::new(move || { k.fetch_add(1, Ordering::SeqCst); Ok(()) }));
    G { rig, gate: Arc::new(gate), persisted, clock, k_rotations }
}

impl G {
    fn door(&self) -> NoiseDoor {
        let key: [u8; 32] = self.rig.s.private.clone().try_into().unwrap();
        NoiseDoor::with_books(&key, Books { devices: self.gate.clone(), pairing: self.gate.clone() })
    }
    fn rpc(&self, method: &str, p: serde_json::Value, who: &Who) -> Result<serde_json::Value, String> {
        self.gate.dispatch(method, &p, who, true).map_err(|e| match e {
            RpcError::InvalidParams(m) | RpcError::Internal(m) => m,
            other => format!("{other:?}"),
        })
    }
    /// A code minted by the host's tmm: (id, secret).
    fn mint(&self, name: &str) -> (Vec<u8>, Vec<u8>) {
        let r = self.rpc("devices_pair", json!({ "name": name }), &Who::Local).unwrap();
        let code = b64(r["code"].as_str().unwrap());
        assert_eq!(code.len(), 24, "8 bytes of id and 16 of secret");
        (code[..8].to_vec(), code[8..].to_vec())
    }
}

fn b64(s: &str) -> Vec<u8> {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(s).unwrap()
}

fn keypair() -> snow::Keypair {
    Builder::new(IK.parse().unwrap()).generate_keypair().unwrap()
}

/// Pair `d` with the code (id, secret) through a real connection: the login answer, or the refusal.
async fn pair(g: &G, d: &snow::Keypair, id: &[u8], secret: &[u8]) -> Result<serde_json::Value, String> {
    let (mut ws, greeting) = connect(g.rig.ctx_with(g.door())).await;
    let psk = pairing_psk(secret);
    let mut hs = initiator("pair", &d.private, &g.rig.s.public, &prologue(&greeting), Some(&psk));
    send_m1(&mut ws, "pair", &mut hs, id).await;
    let (mut tx, mut rx) = finish(&mut ws, hs).await?;
    confirm_or_close(&mut ws, &mut tx, &mut rx).await
}

/// Log `d` in through a real connection; the connection stays open for the caller.
async fn login(g: &G, d: &snow::Keypair) -> Result<(super::super::noise_tests::Ws, serde_json::Value), String> {
    let (mut ws, greeting) = connect(g.rig.ctx_with(g.door())).await;
    let mut hs = initiator("device", &d.private, &g.rig.s.public, &prologue(&greeting), None);
    send_m1(&mut ws, "device", &mut hs, &[]).await;
    let (mut tx, mut rx) = finish(&mut ws, hs).await?;
    let answer = confirm_or_close(&mut ws, &mut tx, &mut rx).await?;
    Ok((ws, answer))
}

/// The confirmation, then the answer; `Err` when the gateway closes instead.
async fn confirm_or_close(ws: &mut super::super::noise_tests::Ws, tx: &mut super::super::wire::SendHalf, rx: &mut super::super::wire::RecvHalf) -> Result<serde_json::Value, String> {
    use futures_util::StreamExt;
    ws.send(Message::Binary(tx.encrypt(&[]).into())).await.unwrap();
    loop {
        match ws.next().await {
            Some(Ok(Message::Binary(b))) => {
                let plain = super::super::wire::decode_wire_payload(&rx.decrypt(&b).unwrap()).unwrap();
                return Ok(serde_json::from_str(&plain).unwrap());
            }
            Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
            other => return Err(format!("closed: {other:?}")),
        }
    }
}

fn public(d: &snow::Keypair) -> [u8; 32] {
    d.public.clone().try_into().unwrap()
}

#[tokio::test]
async fn a_minted_code_pairs_once_and_only_its_confirmation_enrols() {
    let g = gate();
    let (id, secret) = g.mint("phone");
    let d = keypair();
    let answer = pair(&g, &d, &id, &secret).await.unwrap();
    assert_eq!(answer["result"]["authenticated"], true, "{answer}");
    let device = answer["result"]["device"].as_str().unwrap().to_string();
    let list = g.rpc("devices_list", json!({}), &Who::Local).unwrap();
    assert_eq!(list["devices"][0]["id"], device.as_str());
    assert_eq!(list["devices"][0]["name"], "phone");
    assert_eq!(list["devices"][0]["how"], "pair");
    assert_eq!(list["devices"][0]["admitted_by"], "host");
    assert_eq!(list["notices"][0]["kind"], "enrolled");
    // Single use: the same code again is refused at message 1 (unknown), counted.
    let again = pair(&g, &keypair(), &id, &secret).await;
    assert!(again.is_err(), "{again:?}");
    assert_eq!(g.rig.fails(), 1, "the second use is counted");
    // The new device logs in with its key.
    let (_ws, a) = login(&g, &d).await.unwrap();
    assert_eq!(a["result"]["device"], device.as_str());
    assert_eq!(a["result"]["rotate"], false);
}

#[tokio::test]
async fn a_wrong_secret_an_expired_code_and_an_unconfirmed_pairing_enrol_nothing() {
    let g = gate();
    let (id, secret) = g.mint("phone");
    let mut wrong = secret.clone();
    wrong[0] ^= 1;
    assert!(pair(&g, &keypair(), &id, &wrong).await.is_err(), "message 2 does not open under a wrong secret");
    // Message 1 and 2 with the right code, then the connection ends: nothing enrolled.
    {
        let (mut ws, greeting) = connect(g.rig.ctx_with(g.door())).await;
        let psk = pairing_psk(&secret);
        let mut hs = initiator("pair", &keypair().private, &g.rig.s.public, &prologue(&greeting), Some(&psk));
        send_m1(&mut ws, "pair", &mut hs, &id).await;
        finish(&mut ws, hs).await.unwrap();
        drop(ws);
    }
    assert!(g.gate.db.with(|s| s.devices()).unwrap().is_empty(), "nothing enrolled before a confirmation");
    // Still usable once, until it expires.
    g.clock.store(T0 + CODE_SECS, Ordering::SeqCst);
    assert!(pair(&g, &keypair(), &id, &secret).await.is_err(), "expired at 10 minutes");
    assert!(g.gate.db.with(|s| s.devices()).unwrap().is_empty());
}

#[tokio::test]
async fn pairing_is_refused_when_the_keys_are_not_persisted_at_mint_and_at_confirmation() {
    let g = gate();
    g.persisted.store(false, Ordering::SeqCst);
    let err = g.rpc("devices_pair", json!({ "name": "phone" }), &Who::Local).unwrap_err();
    assert!(err.contains("keys made for this start"), "{err}");
    g.persisted.store(true, Ordering::SeqCst);
    let (id, secret) = g.mint("phone");
    g.persisted.store(false, Ordering::SeqCst);
    assert!(pair(&g, &keypair(), &id, &secret).await.is_err(), "refused at the confirmation");
    assert!(g.gate.db.with(|s| s.devices()).unwrap().is_empty());
    g.persisted.store(true, Ordering::SeqCst);
    assert!(pair(&g, &keypair(), &id, &secret).await.is_err(), "and the code was dropped");
}

#[test]
fn a_changed_static_key_stops_pairing_until_revoke_all_which_also_replaces_k() {
    let g = gate();
    // A live device paired to ANOTHER S (a restored config.toml, a rotate-key).
    let other = static_fingerprint(&public(&keypair()));
    g.gate.db.with(|s| s.enrol_device("old", "old", false, "pair", HOST, &public(&keypair()), &other, T0)).unwrap();
    let err = g.rpc("devices_pair", json!({ "name": "p" }), &Who::Local).unwrap_err();
    assert!(err.contains("not the one its devices were paired to"), "{err}");
    let err = g.rpc("devices_enrol", json!({ "key": hex::encode(public(&keypair())), "name": "p" }), &Who::Token { sealed: true }).unwrap_err();
    assert!(err.contains("not the one its devices were paired to"), "{err}");
    let r = g.rpc("devices_revoke", json!({ "all": true }), &Who::Local).unwrap();
    assert_eq!(r["revoked"], json!(["old"]));
    assert_eq!(r["url_key_replaced"], true);
    assert_eq!(g.k_rotations.load(Ordering::SeqCst), 1, "--all replaced K once");
    g.mint("after revoke --all");
}

#[tokio::test]
async fn at_most_thirty_two_codes_are_pending() {
    let g = gate();
    for i in 0..MAX_PENDING_CODES {
        g.mint(&format!("d{i}"));
    }
    let err = g.rpc("devices_pair", json!({ "name": "one more" }), &Who::Local).unwrap_err();
    assert!(err.contains("already 32 pairing codes pending"), "{err}");
    g.clock.store(T0 + CODE_SECS, Ordering::SeqCst);
    g.mint("after they expired");
}

#[tokio::test]
async fn a_revoke_ends_the_devices_live_connection_at_once() {
    let g = gate();
    let (id, secret) = g.mint("phone");
    let d = keypair();
    pair(&g, &d, &id, &secret).await.unwrap();
    let (mut ws, a) = login(&g, &d).await.unwrap();
    let device = a["result"]["device"].as_str().unwrap().to_string();
    // The connection's watcher is the gateway's own; the revoke goes through the RPC.
    let r = g.rpc("devices_revoke", json!({ "id": device }), &Who::Local).unwrap();
    assert_eq!(r["revoked"], json!([device]));
    closed(&mut ws).await;
    // And a revoked device is refused at message 1.
    assert!(login(&g, &d).await.is_err());
}

#[tokio::test]
async fn two_confirmed_logins_with_the_current_and_the_pending_key_at_once_both_log_in() {
    let g = gate();
    let (id, secret) = g.mint("phone");
    let d0 = keypair();
    let a = pair(&g, &d0, &id, &secret).await.unwrap();
    let device = a["result"]["device"].as_str().unwrap().to_string();
    let d1 = keypair();
    let who = Who::Device { id: device.clone(), key: public(&d0) };
    assert_eq!(g.rpc("devices_announce", json!({ "key": hex::encode(public(&d1)) }), &who).unwrap()["pending"], true);
    let (r0, r1) = tokio::join!(login(&g, &d0), login(&g, &d1));
    assert_eq!(r0.unwrap().1["result"]["device"], device.as_str(), "the old key: current or in its overlap");
    assert_eq!(r1.unwrap().1["result"]["device"], device.as_str(), "the successor: promoted");
    let row = g.gate.db.with(|s| s.device(&device)).unwrap().unwrap();
    assert_eq!(row.state(T0), "live", "not revoked");
    let roles = g.gate.db.with(|s| Ok((s.device_role(&public(&d0), T0)?.unwrap().1, s.device_role(&public(&d1), T0)?.unwrap().1))).unwrap();
    assert_eq!(roles, (crate::projects::store::devices::Role::Overlap, crate::projects::store::devices::Role::Current));
    g.clock.store(T0 + OVERLAP_SECS, Ordering::SeqCst);
    assert!(login(&g, &d0).await.is_err(), "past the overlap the old key is a reuse");
    assert_eq!(g.gate.db.with(|s| s.device(&device)).unwrap().unwrap().revoked_why.as_deref(), Some("reuse"));
}

#[test]
fn only_the_host_or_an_admin_device_admits_or_revokes_and_dismiss_skips_the_subject() {
    let g = gate();
    let fp = g.gate.static_fp;
    let (admin, plain) = (public(&keypair()), public(&keypair()));
    g.gate.db.with(|s| s.enrol_device("adm", "admin", true, "pair", HOST, &admin, &fp, T0)).unwrap();
    g.gate.db.with(|s| s.enrol_device("pln", "plain", false, "pair", "adm", &plain, &fp, T0)).unwrap();
    let adm = Who::Device { id: "adm".into(), key: admin };
    let pln = Who::Device { id: "pln".into(), key: plain };
    for who in [&pln, &Who::Token { sealed: true }, &Who::Token { sealed: false }] {
        for (m, p) in [("devices_pair", json!({ "name": "x" })), ("devices_revoke", json!({ "id": "adm" })), ("devices_dismiss", json!({ "upto": 99 }))] {
            let err = g.rpc(m, p, who).unwrap_err();
            assert!(err.contains("only the host's tmm or a device marked admin"), "{m} by {who:?}: {err}");
        }
    }
    assert!(g.rpc("devices_pair", json!({ "name": "x" }), &adm).is_ok(), "an admin device mints");
    assert!(g.rpc("devices_pair", json!({ "name": "x", "admin": true }), &adm).unwrap_err().contains("only the host's tmm pairs a device as admin"));
    assert!(g.rpc("devices_admin", json!({ "id": "pln", "admin": true }), &adm).unwrap_err().contains("only the host's tmm marks"));
    g.rpc("devices_admin", json!({ "id": "pln", "admin": true }), &Who::Local).unwrap();
    // pln is now admin, and still never dismisses the notice about itself.
    let top = g.rpc("devices_list", json!({}), &Who::Local).unwrap()["notices"][0]["id"].as_i64().unwrap();
    assert_eq!(g.rpc("devices_dismiss", json!({ "upto": top }), &pln).unwrap()["dismissed"], 1);
    let list = g.rpc("devices_list", json!({}), &Who::Local).unwrap();
    let about_pln = list["notices"].as_array().unwrap().iter().find(|n| n["device"] == "pln").unwrap().clone();
    assert!(about_pln["dismissed_at"].is_null(), "{about_pln}");
    // A plain connection is refused every devices RPC.
    assert!(g.gate.dispatch("devices_list", &json!({}), &Who::Local, false).is_err());
}

#[test]
fn the_pairing_code_is_returned_once_and_no_other_answer_carries_it() {
    let g = gate();
    let r = g.rpc("devices_pair", json!({ "name": "phone" }), &Who::Local).unwrap();
    let code = r["code"].as_str().unwrap().to_string();
    let parts = b64(&code);
    let (id_hex, secret_hex) = (hex::encode(&parts[..8]), hex::encode(&parts[8..]));
    let mut answers = vec![];
    answers.push(g.rpc("devices_list", json!({}), &Who::Local).unwrap().to_string());
    answers.push(g.rpc("devices_pair", json!({ "name": "other" }), &Who::Local).unwrap().to_string());
    answers.push(g.rpc("devices_dismiss", json!({ "upto": 99 }), &Who::Local).unwrap().to_string());
    for a in &answers {
        for secret in [&code, &id_hex, &secret_hex, &code[..11].to_string()] {
            assert!(!a.contains(secret.as_str()), "an answer carries the code: {a}");
        }
    }
    // The RPC's answer names only code, sk and expires_at.
    let mut keys: Vec<&str> = r.as_object().unwrap().keys().map(|k| k.as_str()).collect();
    keys.sort();
    assert_eq!(keys, ["code", "expires_at", "sk"]);
    assert_eq!(b64(r["sk"].as_str().unwrap()), g.rig.s.public, "sk is S's public key");
}

#[test]
fn the_rpcs_refuse_their_wrong_shapes_by_name() {
    let g = gate();
    let cases = [
        ("devices_pair", json!({}), "a device needs a name"),
        ("devices_pair", json!({ "name": "x".repeat(65) }), "at most 64 characters"),
        ("devices_pair", json!({ "name": "a\u{7}b" }), "no control or format character"),
        ("devices_pair", json!({ "name": "x", "extra": 1 }), "takes only name, admin"),
        ("devices_revoke", json!({}), "give a device id, or all"),
        ("devices_revoke", json!({ "id": "x", "all": true }), "not both"),
        ("devices_revoke", json!({ "all": true, "with_admitted": true }), "with_admitted goes with an id"),
        ("devices_revoke", json!({ "id": "nope" }), "no device nope"),
        ("devices_admin", json!({ "id": "nope", "admin": true }), "no device nope"),
        ("devices_announce", json!({ "key": "00" }), "only a device announces"),
        ("devices_enrol", json!({ "key": "00", "name": "x" }), "only inside the encrypted token login"),
    ];
    for (m, p, want) in cases {
        let err = g.rpc(m, p.clone(), &Who::Local).unwrap_err();
        assert!(err.contains(want), "{m} {p}: {err}");
    }
}

#[test]
fn a_token_session_enrols_over_e2e_only_never_as_admin() {
    let g = gate();
    let k = public(&keypair());
    let err = g.rpc("devices_enrol", json!({ "key": hex::encode(k), "name": "phone" }), &Who::Token { sealed: false }).unwrap_err();
    assert!(err.contains("only inside the encrypted token login"), "{err}");
    let r = g.rpc("devices_enrol", json!({ "key": hex::encode(k), "name": "phone" }), &Who::Token { sealed: true }).unwrap();
    assert_eq!(b64(r["sk"].as_str().unwrap()), g.rig.s.public);
    let row = g.gate.db.with(|s| s.device(r["id"].as_str().unwrap())).unwrap().unwrap();
    assert_eq!((row.how.as_str(), row.admin, row.admitted_by.as_str()), ("token", false, "token"));
}

#[tokio::test]
async fn an_unconfirmed_device_message_one_changes_nothing() {
    let g = gate();
    let (id, secret) = g.mint("phone");
    let d = keypair();
    pair(&g, &d, &id, &secret).await.unwrap();
    let before = g.rpc("devices_list", json!({}), &Who::Local).unwrap();
    g.clock.store(T0 + 5, Ordering::SeqCst);
    let (mut ws, greeting) = connect(g.rig.ctx_with(g.door())).await;
    let mut hs = initiator("device", &d.private, &g.rig.s.public, &prologue(&greeting), None);
    send_m1(&mut ws, "device", &mut hs, &[]).await;
    let t = next_text(&mut ws).await;
    assert!(t.contains("noise"), "{t}");
    drop(ws);
    assert_eq!(g.rpc("devices_list", json!({}), &Who::Local).unwrap(), before, "last_seen did not move");
}

/// Review P2-1 on #237: a code an admin device minted dies with that device's revoke.
#[tokio::test]
async fn a_revoked_admin_devices_pending_codes_no_longer_pair() {
    let g = gate();
    let fp = g.gate.static_fp;
    let admin = public(&keypair());
    g.gate.db.with(|s| s.enrol_device("adm", "admin", true, "pair", HOST, &admin, &fp, T0)).unwrap();
    let adm = Who::Device { id: "adm".into(), key: admin };
    let codes: Vec<Vec<u8>> = (0..2).map(|i| b64(g.rpc("devices_pair", json!({ "name": format!("by adm {i}") }), &adm).unwrap()["code"].as_str().unwrap())).collect();
    g.rpc("devices_revoke", json!({ "id": "adm" }), &Who::Local).unwrap();
    for code in &codes {
        assert!(pair(&g, &keypair(), &code[..8], &code[8..]).await.is_err(), "a code of a revoked minter does not pair");
    }
    assert_eq!(g.rig.fails(), 2, "each refused at message 1 (the code is gone) and counted");
    // A code still in the map whose minter is no longer live is refused at the confirmation too.
    let admin2 = public(&keypair());
    g.gate.db.with(|s| s.enrol_device("ad2", "admin2", true, "pair", HOST, &admin2, &fp, T0)).unwrap();
    let ad2 = Who::Device { id: "ad2".into(), key: admin2 };
    let code = b64(g.rpc("devices_pair", json!({ "name": "by ad2" }), &ad2).unwrap()["code"].as_str().unwrap());
    g.gate.db.with(|s| s.revoke_device("ad2", false, HOST, T0).map(|_| ())).unwrap();
    assert!(pair(&g, &keypair(), &code[..8], &code[8..]).await.is_err(), "refused at the confirmation");
    let mut names: Vec<String> = g.gate.db.with(|s| s.devices()).unwrap().into_iter().map(|d| d.name).collect();
    names.sort();
    assert_eq!(names, ["admin", "admin2"], "nothing enrolled");
}

/// Ruling 237-3 (1): --with-admitted takes the codes of an admitted admin too, and a single revoke
/// leaves the host's own codes alone.
#[tokio::test]
async fn with_admitted_takes_an_admitted_admins_codes_and_the_hosts_codes_stay() {
    let g = gate();
    let fp = g.gate.static_fp;
    let (top, below) = (public(&keypair()), public(&keypair()));
    g.gate.db.with(|s| s.enrol_device("top", "top", true, "pair", HOST, &top, &fp, T0)).unwrap();
    g.gate.db.with(|s| s.enrol_device("low", "low", true, "pair", "top", &below, &fp, T0)).unwrap();
    let low = Who::Device { id: "low".into(), key: below };
    let by_low = b64(g.rpc("devices_pair", json!({ "name": "by low" }), &low).unwrap()["code"].as_str().unwrap());
    let (host_id, host_secret) = g.mint("by the host");
    let r = g.rpc("devices_revoke", json!({ "id": "top", "with_admitted": true }), &Who::Local).unwrap();
    assert_eq!(r["revoked"], json!(["top", "low"]));
    assert!(pair(&g, &keypair(), &by_low[..8], &by_low[8..]).await.is_err(), "the admitted admin's code went with it");
    assert_eq!(g.rig.fails(), 1, "refused and counted");
    let ok = pair(&g, &keypair(), &host_id, &host_secret).await.unwrap();
    assert_eq!(ok["result"]["authenticated"], true, "the host's code is untouched by a single revoke");
}

/// Review P2-2 on #237: revoke --all whose K write fails still ends the live connections and answers
/// the revoke as done, saying K was not replaced.
#[tokio::test]
async fn revoke_all_ends_the_connections_even_when_k_cannot_be_written() {
    let g = gate();
    let rig = Rig::new();
    let public_s: [u8; 32] = rig.s.public.clone().try_into().unwrap();
    let gate = Arc::new(Gate::new(Db::Own(Mutex::new(Store::open_memory().unwrap())), public_s, Box::new(|| true), Box::new(|| T0))
        .rotating_k_with(Box::new(|| Err("config.toml is read-only".into()))));
    let g = G { rig, gate, ..g };
    let (id, secret) = g.mint("phone");
    let d = keypair();
    pair(&g, &d, &id, &secret).await.unwrap();
    let (mut ws, _) = login(&g, &d).await.unwrap();
    let r = g.rpc("devices_revoke", json!({ "all": true }), &Who::Local).unwrap();
    assert_eq!(r["revoked"].as_array().unwrap().len(), 1, "{r}");
    assert_eq!(r["url_key_replaced"], false);
    assert!(r["url_key_error"].as_str().unwrap().contains("read-only"), "{r}");
    closed(&mut ws).await;
}

/// Ruling 237-4: a name refuses every character of the categories Cc, Cf, Co, Cn, Zl, Zp, from the
/// regex crate's Unicode tables (Cs cannot occur in a Rust string), and names the rule, never the
/// character; ordinary names in any script pass. U+200C ZERO WIDTH NON-JOINER (Persian, Indic
/// spelling) is Cf and is refused too: the named cost of the rule.
#[test]
fn a_device_name_refuses_every_control_or_format_character_by_category() {
    let refused = [
        // validator-2's six (note 26): U+200E, U+202E, U+2067, U+206A, U+206E, U+FFF9 (all Cf).
        '\u{200e}', '\u{202e}', '\u{2067}', '\u{206a}', '\u{206e}', '\u{fff9}',
        // one per category: Cc, Cf, Co, Cn (unassigned in Unicode 16.0.0), Zl, Zp.
        '\u{9f}', '\u{ad}', '\u{e000}', '\u{378}', '\u{2028}', '\u{2029}',
    ];
    for c in refused {
        let err = valid_name(&format!("phone{c}x")).unwrap_err();
        assert_eq!(err, NAME_HIDDEN, "U+{:04X}", c as u32);
        assert!(!err.contains(c), "the refusal never carries the character");
    }
    // An emoji sequence joined by U+200D ZERO WIDTH JOINER holds a format character: refused (intended).
    assert!(valid_name("family \u{1f468}\u{200d}\u{1f469}").is_err());
    assert!(valid_name("\u{645}\u{6cc}\u{200c}\u{62e}\u{648}\u{627}\u{647}\u{645}").is_err(), "ZWNJ is Cf: refused, the named cost");
    for ok in ["Pixel 8", "办公室的 Mac", "هاتف أحمد", "phone \u{1f4f1}", "Zoë's tablet"] {
        assert_eq!(valid_name(ok).as_deref(), Ok(ok), "{ok}");
    }
}

/// Ruling 237-5: the table sees the name as given: a refused character at either end refuses it; only
/// plain spaces at the ends are removed.
#[test]
fn a_refused_character_at_either_end_refuses_the_name_and_only_plain_spaces_are_trimmed() {
    for c in ['\u{2028}', '\u{2029}', '\u{a}', '\u{85}'] {
        for name in [format!("{c}phone"), format!("phone{c}"), format!(" {c} phone ")] {
            assert_eq!(valid_name(&name).unwrap_err(), NAME_HIDDEN, "U+{:04X} in {:?}", c as u32, name.escape_unicode().to_string());
        }
    }
    assert_eq!(valid_name("  my phone  ").as_deref(), Ok("my phone"), "ordinary spaces at the ends go");
    assert_eq!(valid_name("   ").unwrap_err(), "a device needs a name: --name <name>", "only spaces is empty");
}

/// Ruling 237-6: a name of white space only, of any kind, is empty; spaces inside a name stay.
#[test]
fn a_name_of_white_space_only_is_empty_and_inner_spaces_stay() {
    for blank in ["\u{a0}", "\u{3000}\u{3000}", " \u{a0}\u{3000} "] {
        assert_eq!(valid_name(blank).unwrap_err(), "a device needs a name: --name <name>", "{:?}", blank.escape_unicode().to_string());
    }
    assert_eq!(valid_name("my\u{3000}phone").as_deref(), Ok("my\u{3000}phone"));
}

/// Board #250 (ruling 250-1 decision 3): `devices_list` says who asks, so a shell decides from the
/// server's answer whether it may dismiss: the host's tmm is an admin with no device; a token session
/// is not an admin; a device is itself, an admin only when marked.
#[tokio::test]
async fn the_list_says_who_asks_and_whether_it_is_an_admin() {
    let g = gate();
    let (id, secret) = g.mint("phone");
    let answer = pair(&g, &keypair(), &id, &secret).await.unwrap();
    let device = answer["result"]["device"].as_str().unwrap().to_string();
    let you = |who: &Who| g.rpc("devices_list", json!({}), who).unwrap()["you"].clone();
    assert_eq!(you(&Who::Local), json!({ "admin": true, "device": null }));
    assert_eq!(you(&Who::Token { sealed: true }), json!({ "admin": false, "device": null }));
    let me = Who::Device { id: device.clone(), key: [0u8; 32] };
    assert_eq!(you(&me), json!({ "admin": false, "device": device }));
    g.rpc("devices_admin", json!({ "id": device, "admin": true }), &Who::Local).unwrap();
    assert_eq!(you(&me)["admin"], true, "marked admin: re-read at the call");
}
