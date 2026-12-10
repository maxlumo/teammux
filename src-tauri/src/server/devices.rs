//! The devices a gateway admits, behind S3a's door (board #237, S3b of #218; plan
//! docs/exec-plans/2026-12-08-per-device-login.md § 4; design notes 5–8 and ruling 237-1 on #237).
//!
//! [`Gate`] is the ONE production implementation of both books: [`DeviceBook`] over state.db's
//! devices family (`projects::store::devices`) and [`PairingBook`] over pending pairing codes held
//! in MEMORY only (never written anywhere: a restart drops them). It also answers the `devices_*`
//! RPCs. Nothing changes before a confirmation: `lookup` and `psk` only read.
//!
//! Refused before anything is minted or enrolled (§ E): keys not persisted by the RUNNING gateway
//! (ruling 234-1/234-2 (1)); `S`'s public fingerprint differing from the one the live devices were
//! paired to (234-2 (3)); a caller that is neither the host's tmm nor an admin device (decision 8).
//!
//! A pairing code is a SECRET shown ONCE, to its minter (ruling 237-1, decision 1): `devices_pair`
//! returns it to the host's tmm or an admin device on the device road, and nothing else (no list,
//! no log line, no other answer) ever carries it. The map keeps the code's id and its PSK, never
//! the secret.
//!
//! Locks (ruling 237-1 (b)): every store call runs on the blocking pool (the connection wraps the
//! books in `spawn_blocking`). The code map's lock is taken only here, and `consume` holds it across
//! exactly ONE store transaction; no store caller takes the code map, so the order is always code
//! map → store and cannot deadlock.
use std::sync::{Arc, Mutex, OnceLock};

use serde_json::Value;

use super::rpc::RpcError;

/// At most this many pairing codes pending at once (ruling 237-1 (d)).
pub const MAX_PENDING_CODES: usize = 32;
/// A pairing code lives this long (decision 1).
pub const CODE_SECS: i64 = 600;
/// A pairing code's secret: 16 random bytes (128 bits).
pub const SECRET_LEN: usize = 16;
const CODE_ID_LEN: usize = super::noise::CODE_ID_LEN;
/// The PSK's HKDF info (plan § 4 'Pairing', review P2-3).
const PSK_INFO: &[u8] = b"tmm-pair-psk-v1";
/// The longest device name.
pub const NAME_MAX: usize = 64;

/// Who a connection is, for the `devices_*` RPCs: set once, at its login.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Who {
    /// The local socket (this uid, SO_PEERCRED): the host's tmm.
    Local,
    /// A token login; `sealed` when it is the E2E login.
    Token { sealed: bool },
    /// The device road, logged in with `key`.
    Device { id: String, key: [u8; 32] },
}

/// What the gateway's device channel carries: one broadcast, as `projects::rooms` has.
#[derive(Clone, Debug)]
pub enum Event {
    /// Something in the devices family changed: a shell reads again (`devices_changed`).
    Changed,
    /// These devices were revoked: their live connections end.
    Revoked(Vec<String>),
}

fn channel() -> &'static tokio::sync::broadcast::Sender<Event> {
    static TX: OnceLock<tokio::sync::broadcast::Sender<Event>> = OnceLock::new();
    TX.get_or_init(|| tokio::sync::broadcast::channel(64).0)
}

/// A receiver of the device channel.
pub fn subscribe() -> tokio::sync::broadcast::Receiver<Event> {
    channel().subscribe()
}

fn tell(revoked: Vec<String>) {
    if !revoked.is_empty() {
        let _ = channel().send(Event::Revoked(revoked));
    }
    let _ = channel().send(Event::Changed);
}

/// The store-backed half: desktop only, where the gateway and state.db's projects live.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod gate {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, OnceLock};

    use serde_json::{json, Value};

    use super::super::noise::{DeviceBook, Known, PairingBook};
    use super::super::rpc::RpcError;
    use super::*;
    use crate::projects::store::devices::{AnnounceOutcome, LoginOutcome, HOST};
    use crate::projects::store::Store;

    /// Where the devices family lives: the process's state.db, or a row's own store.
    pub enum Db {
        Process,
        #[cfg(test)]
        Own(Mutex<Store>),
    }

    impl Db {
        pub(super) fn with<T>(&self, f: impl FnOnce(&Store) -> Result<T, String>) -> Result<T, String> {
            match self {
                Db::Process => crate::projects::devices::with_store(f),
                #[cfg(test)]
                Db::Own(s) => {
                    let guard = s.lock().map_err(|_| "store lock poisoned".to_string())?;
                    f(&guard)
                }
            }
        }
    }

    struct Code {
        psk: [u8; 32],
        name: String,
        admin: bool,
        by: String,
        expires: i64,
    }

    /// The gateway's devices: both books and the RPCs' state.
    pub struct Gate {
        pub(super) db: Db,
        codes: Mutex<HashMap<[u8; CODE_ID_LEN], Code>>,
        /// SHA-256 of `S`'s PUBLIC key: compared inside the process, never returned.
        pub(super) static_fp: [u8; 32],
        /// The RUNNING gateway's keys are config.toml's (`keys::persisted`).
        persisted: Box<dyn Fn() -> bool + Send + Sync>,
        /// `S`'s public key, as the pairing link carries it (`sk`).
        static_public: [u8; 32],
        clock: Box<dyn Fn() -> i64 + Send + Sync>,
        /// Replaces `K` in config.toml (`revoke --all`, decision 4): `keys::rotate_url_key`.
        rotate_k: Box<dyn Fn() -> Result<(), String> + Send + Sync>,
    }

    /// A minted pairing code: shown once.
    pub struct Minted {
        pub code: [u8; CODE_ID_LEN + SECRET_LEN],
        pub expires: i64,
    }

    fn now_secs() -> i64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
    }

    fn random<const N: usize>() -> [u8; N] {
        use rand::RngCore;
        let mut b = [0u8; N];
        rand::rngs::OsRng.fill_bytes(&mut b);
        b
    }

    /// The pairing PSK of `secret` (plan § 4: HKDF-SHA256, info `tmm-pair-psk-v1`, 32 bytes).
    pub fn pairing_psk(secret: &[u8]) -> [u8; 32] {
        let mut out = [0u8; 32];
        hkdf::Hkdf::<sha2::Sha256>::new(None, secret).expand(PSK_INFO, &mut out).expect("32 bytes is a valid HKDF length");
        out
    }

    /// SHA-256 of `S`'s public key: the fingerprint kept beside the devices.
    pub fn static_fingerprint(public: &[u8; 32]) -> [u8; 32] {
        use sha2::Digest;
        sha2::Sha256::digest(public).into()
    }

    const NOT_PERSISTED: &str = "this gateway runs on keys made for this start (config.toml could not hold them): a device paired now would be locked out at the next restart; repair config.toml and restart the gateway";
    const KEY_CHANGED: &str = "this gateway's static key is not the one its devices were paired to: restore the config.toml that holds it, or revoke every device (tmm gateway devices revoke --all), which records the current key";
    const MINTER_GONE: &str = "the device that minted this pairing code is no longer a live admin device";
    const NOT_ADMIN: &str = "only the host's tmm or a device marked admin may admit or revoke devices";

    impl Gate {
        /// The gateway's gate at its start: the process's state.db, `S`'s public key, the running
        /// keys' state, the wall clock. A mismatch of `S`'s fingerprint is checked (and told once) here.
        pub fn start(static_public: [u8; 32], persisted: Box<dyn Fn() -> bool + Send + Sync>) -> Arc<Self> {
            let g = Arc::new(Gate::new(Db::Process, static_public, persisted, Box::new(now_secs)));
            match g.db.with(|s| s.check_static_fp(&g.static_fp, (g.clock)())) {
                Ok(true) => {
                    eprintln!("⚠️ {KEY_CHANGED}; pairing is stopped");
                    tell(vec![]);
                }
                Ok(false) => {}
                Err(e) => eprintln!("⚠️ devices: {e}"),
            }
            g
        }

        pub fn new(db: Db, static_public: [u8; 32], persisted: Box<dyn Fn() -> bool + Send + Sync>, clock: Box<dyn Fn() -> i64 + Send + Sync>) -> Self {
            Gate { db, codes: Mutex::new(HashMap::new()), static_fp: static_fingerprint(&static_public), persisted, static_public, clock, rotate_k: Box::new(super::super::keys::rotate_url_key) }
        }

        /// The same gate with another way to replace `K` (a row's counter).
        #[cfg(test)]
        pub fn rotating_k_with(mut self, f: Box<dyn Fn() -> Result<(), String> + Send + Sync>) -> Self {
            self.rotate_k = f;
            self
        }

        fn now(&self) -> i64 {
            (self.clock)()
        }

        fn codes(&self) -> std::sync::MutexGuard<'_, HashMap<[u8; CODE_ID_LEN], Code>> {
            self.codes.lock().unwrap_or_else(|e| e.into_inner())
        }

        /// Refused unless pairing may happen now (§ E 1 and 2).
        fn may_enrol(&self, s: &Store, now: i64) -> Result<(), String> {
            if !(self.persisted)() {
                return Err(NOT_PERSISTED.into());
            }
            if s.static_fp_blocks(&self.static_fp, now)? {
                return Err(KEY_CHANGED.into());
            }
            Ok(())
        }

        /// Mint a pairing code (the caller is already known to be allowed).
        pub fn mint(&self, name: &str, admin: bool, by: &str) -> Result<Minted, String> {
            let now = self.now();
            self.db.with(|s| self.may_enrol(s, now))?;
            let mut codes = self.codes();
            codes.retain(|_, c| c.expires > now);
            if codes.len() >= MAX_PENDING_CODES {
                return Err(format!("already {MAX_PENDING_CODES} pairing codes pending: use one or wait for them to expire ({} min)", CODE_SECS / 60));
            }
            let id: [u8; CODE_ID_LEN] = random();
            let secret: [u8; SECRET_LEN] = random();
            let expires = now + CODE_SECS;
            codes.insert(id, Code { psk: pairing_psk(&secret), name: name.to_string(), admin, by: by.to_string(), expires });
            let mut code = [0u8; CODE_ID_LEN + SECRET_LEN];
            code[..CODE_ID_LEN].copy_from_slice(&id);
            code[CODE_ID_LEN..].copy_from_slice(&secret);
            Ok(Minted { code, expires })
        }

        /// A token session's enrolment of `key` (decision 3: over E2E only, `how = token`, never admin).
        pub fn enrol_by_token(&self, key: &[u8; 32], name: &str) -> Result<String, String> {
            let now = self.now();
            let id = new_device_id();
            self.db.with(|s| {
                self.may_enrol(s, now)?;
                s.enrol_device(&id, name, false, "token", "token", key, &self.static_fp, now)
            })?;
            tell(vec![]);
            Ok(id)
        }

        /// Is `id` a live device now (neither revoked nor expired)?
        pub fn is_live(&self, id: &str) -> bool {
            let now = self.now();
            self.db.with(|s| s.device(id)).ok().flatten().is_some_and(|d| d.state(now) == "live")
        }

        /// Drop the pending codes minted by `minters` (every code for `None`).
    fn drop_codes(&self, minters: Option<&[String]>) {
        let mut codes = self.codes();
        match minters {
            None => codes.clear(),
            Some(ids) => codes.retain(|_, c| !ids.contains(&c.by)),
        }
    }

    /// May a code minted by `by` still admit a device now (the host, or a live admin device)?
    fn minter_stands(s: &Store, by: &str, now: i64) -> Result<bool, String> {
        if by == HOST {
            return Ok(true);
        }
        Ok(s.device(by)?.is_some_and(|d| d.admin && d.state(now) == "live"))
    }

    fn is_admin(&self, who: &Who) -> Result<bool, String> {
            match who {
                Who::Local => Ok(true),
                Who::Device { id, .. } => {
                    let now = self.now();
                    Ok(self.db.with(|s| s.device(id))?.is_some_and(|d| d.admin && d.state(now) == "live"))
                }
                Who::Token { .. } => Ok(false),
            }
        }

        fn by(who: &Who) -> String {
            match who {
                Who::Device { id, .. } => id.clone(),
                _ => HOST.to_string(),
            }
        }

        /// The `devices_*` RPCs. `confidential`: E2E, the device road or the local socket.
        pub(super) fn dispatch(&self, method: &str, p: &Value, who: &Who, confidential: bool) -> Result<Value, RpcError> {
            let bad = RpcError::InvalidParams;
            if !confidential {
                return Err(bad("the devices are read and changed only over an encrypted connection or this server's local socket".into()));
            }
            let admin = || -> Result<(), RpcError> {
                match self.is_admin(who) {
                    Ok(true) => Ok(()),
                    Ok(false) => Err(bad(NOT_ADMIN.into())),
                    Err(e) => Err(RpcError::Internal(e)),
                }
            };
            let only = |allowed: &[&str]| -> Result<(), RpcError> {
                match p.as_object() {
                    Some(o) if o.keys().all(|k| allowed.contains(&k.as_str())) => Ok(()),
                    None if p.is_null() => Ok(()),
                    _ => Err(bad(format!("{method} takes only {}", if allowed.is_empty() { "no parameter".to_string() } else { allowed.join(", ") }))),
                }
            };
            let str_of = |k: &str| p.get(k).and_then(Value::as_str);
            let bool_of = |k: &str| -> Result<bool, RpcError> {
                match p.get(k) {
                    None => Ok(false),
                    Some(Value::Bool(b)) => Ok(*b),
                    Some(_) => Err(bad(format!("{k}: true or false"))),
                }
            };
            let key_of = |k: &str| -> Result<[u8; 32], RpcError> {
                str_of(k).and_then(|h| hex::decode(h).ok()).and_then(|v| v.try_into().ok()).ok_or_else(|| bad(format!("{k}: 32 bytes as hex")))
            };
            let internal = RpcError::Internal;
            let now = self.now();
            match method {
                "devices_list" => {
                    only(&[])?;
                    let (devices, notices) = self.db.with(|s| Ok((s.devices()?, s.device_notices(50)?))).map_err(internal)?;
                    let devices: Vec<Value> = devices
                        .iter()
                        .map(|d| json!({ "id": d.id, "name": d.name, "state": d.state(now), "why": d.revoked_why, "admin": d.admin, "how": d.how, "admitted_by": d.admitted_by, "admitted_at": d.admitted_at, "last_seen": d.last_seen, "revoked_at": d.revoked_at }))
                        .collect();
                    // Board #250 (ruling 250-1 decision 3): who asks, so a shell decides from this answer
                    // whether it may dismiss (an admin, never the device a notice is about).
                    let me = match who { Who::Device { id, .. } => json!(id), _ => Value::Null };
                    let you = json!({ "admin": self.is_admin(who).map_err(internal)?, "device": me });
                    Ok(json!({ "devices": devices, "notices": notices, "you": you }))
                }
                "devices_pair" => {
                    only(&["name", "admin"])?;
                    admin()?;
                    let name = valid_name(str_of("name").unwrap_or("")).map_err(bad)?;
                    let as_admin = bool_of("admin")?;
                    if as_admin && *who != Who::Local {
                        return Err(bad("only the host's tmm pairs a device as admin".into()));
                    }
                    let m = self.mint(&name, as_admin, &Self::by(who)).map_err(bad)?;
                    use base64::Engine;
                    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
                    Ok(json!({ "code": b64.encode(m.code), "sk": b64.encode(self.static_public), "expires_at": m.expires }))
                }
                "devices_revoke" => {
                    only(&["id", "all", "with_admitted"])?;
                    admin()?;
                    let all = bool_of("all")?;
                    let with_admitted = bool_of("with_admitted")?;
                    let revoked = match (str_of("id"), all) {
                        (Some(_), true) => return Err(bad("give a device id or all, not both".into())),
                        (None, false) => return Err(bad("give a device id, or all".into())),
                        (None, true) if with_admitted => return Err(bad("all already takes every device; with_admitted goes with an id".into())),
                        (None, true) => self.db.with(|s| s.revoke_all_devices(&Self::by(who), &self.static_fp, now)).map_err(internal)?,
                        (Some(id), false) => self.db.with(|s| s.revoke_device(id, with_admitted, &Self::by(who), now)).map_err(bad)?,
                    };
                    // Ruling 237-3 (1): the revoke takes the codes its devices minted. `all` takes every
                    // code, the host's too: K is replaced, so no device can pair before the restart, and
                    // the restart drops every code anyway; a code left would only wait to fail.
                    self.drop_codes(if all { None } else { Some(&revoked) });
                    // Ruling 237-3 (2): told right after the store's transaction (connections end, shells
                    // read again), whatever happens to K next.
                    tell(revoked.clone());
                    let mut answer = json!({ "revoked": revoked, "url_key_replaced": false });
                    if all {
                        // Decision 4: --all also replaces K, effective at the next restart.
                        match (self.rotate_k)() {
                            Ok(()) => answer["url_key_replaced"] = json!(true),
                            Err(e) => answer["url_key_error"] = json!(e),
                        }
                    }
                    Ok(answer)
                }
                "devices_admin" => {
                    only(&["id", "admin"])?;
                    if *who != Who::Local {
                        return Err(bad("only the host's tmm marks a device admin".into()));
                    }
                    let id = str_of("id").ok_or_else(|| bad("missing required param: id".into()))?;
                    let on = match p.get("admin") {
                        Some(Value::Bool(b)) => *b,
                        _ => return Err(bad("admin: true or false".into())),
                    };
                    self.db.with(|s| s.set_device_admin(id, on)).map_err(bad)?;
                    tell(vec![]);
                    Ok(json!({ "id": id, "admin": on }))
                }
                "devices_dismiss" => {
                    only(&["upto"])?;
                    admin()?;
                    let upto = p.get("upto").and_then(Value::as_i64).ok_or_else(|| bad("missing required param: upto (the newest notice shown)".into()))?;
                    let n = self.db.with(|s| s.dismiss_device_notices(upto, &Self::by(who), now)).map_err(internal)?;
                    tell(vec![]);
                    Ok(json!({ "dismissed": n }))
                }
                "devices_announce" => {
                    only(&["key"])?;
                    let Who::Device { id, key } = who else { return Err(bad("only a device announces its next key".into())) };
                    let new = key_of("key")?;
                    match self.db.with(|s| s.device_announce(id, key, &new, now)).map_err(internal)? {
                        AnnounceOutcome::Pending => Ok(json!({ "pending": true })),
                        AnnounceOutcome::Reuse => {
                            eprintln!("🚨 device {id}: a second successor was announced: its key has two holders; revoked");
                            self.drop_codes(Some(std::slice::from_ref(id)));
                            tell(vec![id.clone()]);
                            Err(bad("this device is revoked: its key was used out of turn".into()))
                        }
                        AnnounceOutcome::Refused(why) => Err(bad(why.into())),
                    }
                }
                "devices_enrol" => {
                    only(&["key", "name"])?;
                    if *who != (Who::Token { sealed: true }) {
                        return Err(bad("a device enrols with the token only inside the encrypted token login".into()));
                    }
                    let name = valid_name(str_of("name").unwrap_or("")).map_err(bad)?;
                    let id = self.enrol_by_token(&key_of("key")?, &name).map_err(bad)?;
                    use base64::Engine;
                    Ok(json!({ "id": id, "sk": base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(self.static_public) }))
                }
                _ => Err(RpcError::MethodNotFound(method.to_string())),
            }
        }
    }

    /// What a refused name is told: the rule and what to do, never the character.
    pub const NAME_HIDDEN: &str = "a device name holds no control or format character: use letters, digits, spaces and punctuation";

    /// The characters a device name refuses (ruling 237-4), compiled once.
    fn hidden_char() -> &'static regex::Regex {
        static RE: OnceLock<regex::Regex> = OnceLock::new();
        RE.get_or_init(|| regex::Regex::new(r"[\p{Cc}\p{Cf}\p{Co}\p{Cn}\p{Zl}\p{Zp}]").expect("the general categories parse"))
    }

    /// A device's name, validated at the door: 1–64 characters after trimming, no control character.
    pub fn valid_name(name: &str) -> Result<String, String> {
        // Ruling 237-5: the table sees the text AS GIVEN, so a refused character at an end refuses
        // the name too; only then are plain spaces (U+0020) at the two ends removed, nothing else.
        if hidden_char().is_match(name) {
            return Err(NAME_HIDDEN.into());
        }
        let n = name.trim_matches(' ');
        // Ruling 237-6: a name of white space only (a no-break or full-width space) prints blank: empty.
        if n.chars().all(char::is_whitespace) {
            return Err("a device needs a name: --name <name>".into());
        }
        if n.chars().count() > NAME_MAX {
            return Err(format!("a device name is at most {NAME_MAX} characters"));
        }
        // Ruling 237-4: ANY character of general category Cc, Cf, Cs, Co, Cn, Zl or Zp (controls, format
        // characters, surrogates, private use, unassigned, line and paragraph separators), from the
        // regex crate's Unicode tables (regex-syntax 0.8.10: Unicode 16.0.0), never a list of our own.
        // A Rust string holds no surrogate, so Cs can never occur (regex-syntax has no Cs table, built
        // with --exclude surrogate, and refuses the class). An
        // emoji sequence joined by U+200D ZERO WIDTH JOINER holds a format character: refused, as intended.
        // The refusal names the rule, never the character. (The check is above, before the trim.)
        Ok(n.to_string())
    }

    fn new_device_id() -> String {
        hex::encode(random::<6>())
    }

    impl DeviceBook for Gate {
        fn lookup(&self, key: &[u8; 32]) -> Known {
            let now = self.now();
            match self.db.with(|s| s.device_role(key, now)) {
                Ok(Some((row, _))) if row.state(now) == "live" => Known::Device(row.id),
                _ => Known::Refused,
            }
        }

        fn confirmed(&self, device: &str, key: &[u8; 32]) -> Option<bool> {
            let now = self.now();
            match self.db.with(|s| s.device_login(device, key, now)) {
                Ok(LoginOutcome::Ok { rotate }) => Some(rotate),
                Ok(LoginOutcome::Reuse) => {
                    eprintln!("🚨 device {device}: a key past its turn logged in: revoked");
                    self.drop_codes(Some(&[device.to_string()]));
                    tell(vec![device.to_string()]);
                    None
                }
                Ok(LoginOutcome::Refused) => None,
                Err(e) => {
                    eprintln!("⚠️ devices: {e}");
                    None
                }
            }
        }
    }

    impl PairingBook for Gate {
        fn psk(&self, id: &[u8]) -> Option<[u8; 32]> {
            let id: [u8; CODE_ID_LEN] = id.try_into().ok()?;
            let now = self.now();
            self.codes().get(&id).filter(|c| c.expires > now).map(|c| c.psk)
        }

        fn consume(&self, id: &[u8], key: &[u8; 32]) -> Option<String> {
            let id: [u8; CODE_ID_LEN] = id.try_into().ok()?;
            let now = self.now();
            let mut codes = self.codes();
            let code = codes.get(&id).filter(|c| c.expires > now)?;
            let device = new_device_id();
            // ONE transaction, the map's lock held across it; the code goes only once it is written.
            let written = self.db.with(|s| {
                self.may_enrol(s, now)?;
                // Ruling 237-3 (1): re-checked at the confirmation, as the keys' state is.
                if !Self::minter_stands(s, &code.by, now)? {
                    return Err(MINTER_GONE.into());
                }
                s.enrol_device(&device, &code.name, code.admin, "pair", &code.by, key, &self.static_fp, now)
            });
            match written {
                Ok(()) => {
                    codes.remove(&id);
                    drop(codes);
                    tell(vec![]);
                    Some(device)
                }
                Err(e) => {
                    eprintln!("⚠️ pairing refused at confirmation: {e}");
                    if e == NOT_PERSISTED || e == KEY_CHANGED || e == MINTER_GONE {
                        codes.remove(&id);
                    }
                    None
                }
            }
        }
    }

    /// The gateway's gate, set once at its start (desktop only); `None` before or without one.
    pub(super) static GATE: OnceLock<Arc<Gate>> = OnceLock::new();

    /// Make `g` the gateway's gate (its start).
    pub fn install(g: Arc<Gate>) {
        let _ = GATE.set(g);
    }

}
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub use gate::*;

/// The `devices_*` RPCs on the gateway's gate. `who`: the connection's login.
pub(super) fn dispatch(method: &str, p: &Value, who: Option<&Who>, confidential: bool) -> Result<Value, RpcError> {
    let Some(who) = who else { return Err(RpcError::InvalidParams("not logged in".into())) };
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    if let Some(g) = gate::GATE.get() {
        return g.dispatch(method, p, who, confidential);
    }
    let _ = (method, p, who, confidential);
    Err(RpcError::InvalidParams("this gateway keeps no devices".into()))
}

/// Is `id` still a live device (`None`: no gate to ask)?
fn still_live(id: &str) -> Option<bool> {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    return gate::GATE.get().map(|g| g.is_live(id));
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = id;
        None
    }
}

/// Ends a device-road connection when `device` is revoked (`shutdown`, the receive loop's own
/// stop). A lagged receiver reads the device again and ends it unless it is still live.
pub async fn watch_revoke(
    mut rx: tokio::sync::broadcast::Receiver<Event>,
    device: String,
    shutdown: Arc<tokio::sync::Notify>,
    torn_down_by: Arc<Mutex<Option<&'static str>>>,
) {
    use tokio::sync::broadcast::error::RecvError;
    loop {
        let gone = match rx.recv().await {
            Ok(Event::Revoked(ids)) => ids.contains(&device),
            Ok(Event::Changed) => false,
            Err(RecvError::Lagged(_)) => {
                let id = device.clone();
                let live = tokio::task::spawn_blocking(move || still_live(&id)).await.ok().flatten();
                live == Some(false)
            }
            Err(RecvError::Closed) => return,
        };
        if gone {
            eprintln!("🔒 device {device} was revoked: its connection ends");
            torn_down_by.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert("its device was revoked");
            // notify_one keeps the permit if the loop is between two waits.
            shutdown.notify_one();
            return;
        }
    }
}

#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
#[path = "devices_tests.rs"]
mod tests;
