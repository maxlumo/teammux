//! The gateway's two keys (board #234, plan docs/exec-plans/2026-12-08-per-device-login.md § 4
//! "Keys", § 2.5; rulings 218-3, 234-1).
//!
//! `K` (`url_signing_key`) signs the gateway's short-lived HTTP doors through labelled subkeys
//! (`DoorKeys`: `/dl` and its motion window, `/up`, the scope/page door), so a door signature
//! and any other use of `K` never share a key. `S` (`noise_static_key`) is the gateway's static
//! X25519 private key for the Noise login (board #236; not used before it).
//!
//! Both are 32 random bytes from the OS, written as 64 hex characters, TOP-LEVEL keys of
//! config.toml (0600), where the token already lives: state.db is the file this team copies
//! before every migration and deploy, so it holds nothing that derives a credential (review
//! P1-J on #218). They are made at the gateway's first start through config.toml's ONE editing
//! door (`config_door::edit`: the file's lock, the file edited in place with `toml_edit`): only the
//! missing keys are inserted, every other key and comment stays, under one lock, and the write
//! is atomic on the file's canonical path (a symlinked config.toml keeps its link).
//!
//! Never returned by an RPC, shown by a command or written to a log; no environment variable is
//! read for either; the types have no Debug, Clone or Serialize (`tests::the_keys_are_never_shown`,
//! the sentinel row). A config.toml that does not parse is NOT written: the gateway then runs on
//! keys made for this start and says so (ruling 234-1 (1)); `persisted` (the RUNNING gateway's state, ruling 234-2) tells the slices that
//! must refuse in that case (#237: no pairing, no enrolment).
use hmac::{Hmac, Mac};
use sha2::Sha256;

/// config.toml's key for `K`.
pub const URL_SIGNING_KEY: &str = "url_signing_key";
/// config.toml's key for `S`.
pub const NOISE_STATIC_KEY: &str = "noise_static_key";

/// The labels of the door subkeys (`subkey`). `tmm-upload-v1` and `tmm-dl-scope-v1` are the
/// labels the upload and scope doors used under the token before #234.
const DL_LABEL: &[u8] = b"tmm-dl-v1";
const UPLOAD_LABEL: &[u8] = b"tmm-upload-v1";
const SCOPE_LABEL: &[u8] = b"tmm-dl-scope-v1";

/// `K` and `S`. No Debug, Clone or Serialize, on purpose.
pub struct ServerKeys {
    url: [u8; 32],
    noise: [u8; 32],
}

/// The door subkeys, derived once at the gateway's start and shared by every connection.
/// No Debug, Clone or Serialize, on purpose.
pub struct DoorKeys {
    /// `/dl` (download and stream) and its motion window.
    pub dl: [u8; 32],
    /// `/up`.
    pub upload: [u8; 32],
    /// The scope door (`/dl/s/…`, the file preview and the project page).
    pub scope: [u8; 32],
}

/// HMAC-SHA256(`key`, `label`): a labelled subkey, as `wire.rs` does for the E2E keys.
pub fn subkey(key: &[u8], label: &[u8]) -> [u8; 32] {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("HMAC takes a key of any length");
    mac.update(label);
    mac.finalize().into_bytes().into()
}

impl ServerKeys {
    /// SHA-256 over both keys: compared inside the process only (`running_state`).
    fn fingerprint(&self) -> [u8; 32] {
        use sha2::Digest;
        let mut h = Sha256::new();
        h.update(b"tmm-keys-fp-v1\0");
        h.update(self.url);
        h.update(self.noise);
        h.finalize().into()
    }

    /// The door subkeys of `K`.
    pub fn doors(&self) -> DoorKeys {
        DoorKeys::from_key(&self.url)
    }

    /// The device road's door under `S` (board #236): `S` goes from here to the door and nowhere
    /// else. With the books of S3b (#237) on the desktop gateway; without them the door refuses
    /// `device` and `pair`.
    pub(crate) fn noise_door(&self, books: Option<super::noise::Books>) -> super::noise::NoiseDoor {
        match books {
            Some(b) => super::noise::NoiseDoor::with_books(&self.noise, b),
            None => super::noise::NoiseDoor::production(&self.noise),
        }
    }

    /// `S`'s PUBLIC key (board #237): what a pairing link carries as `sk` and what the devices'
    /// fingerprint is taken of. The private half does not leave.
    pub fn static_public(&self) -> [u8; 32] {
        public_of(&self.noise)
    }

    fn fresh() -> Self {
        ServerKeys { url: random(), noise: random() }
    }
}

impl DoorKeys {
    /// The door subkeys of `k` (the gateway's `K`; a test's own key).
    pub fn from_key(k: &[u8]) -> Self {
        DoorKeys { dl: subkey(k, DL_LABEL), upload: subkey(k, UPLOAD_LABEL), scope: subkey(k, SCOPE_LABEL) }
    }
}

/// The door rows' keys: those of the test key `tok`.
#[cfg(test)]
pub(crate) fn test_doors() -> DoorKeys {
    DoorKeys::from_key(b"tok")
}

/// The X25519 public key of `private`, by snow's own resolver (no hand-written primitive).
pub(crate) fn public_of(private: &[u8; 32]) -> [u8; 32] {
    use snow::resolvers::CryptoResolver;
    let mut dh = snow::resolvers::DefaultResolver.resolve_dh(&snow::params::DHChoice::Curve25519).expect("snow resolves Curve25519");
    dh.set(private);
    dh.pubkey().try_into().expect("an X25519 public key is 32 bytes")
}

fn random() -> [u8; 32] {
    use rand::RngCore;
    let mut b = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut b);
    b
}

/// A key's value in the text: `Ok(None)` absent; `Err` present but not 64 hex characters (a
/// person's value is never overwritten: the caller runs on keys made for this start).
fn read_key(doc: &toml::Table, name: &str) -> Result<Option<[u8; 32]>, String> {
    let Some(item) = doc.get(name) else { return Ok(None) };
    let bad = || format!("{name} is not 64 hex characters");
    let s = item.as_str().ok_or_else(bad)?;
    let v = hex::decode(s).map_err(|_| bad())?;
    v.try_into().map(Some).map_err(|_| bad())
}

/// What one read of config.toml's text says about the keys.
enum Read {
    /// Both present and well formed.
    Both(ServerKeys),
    /// The changes that insert the missing keys, and the keys the file then holds.
    Missing(crate::config_door::Changes, ServerKeys),
}

/// The pure edit: parse `text`, keep what is there, insert only what is missing (top-level,
/// after the existing top-level keys, before any table: `toml_edit`'s placement), every other
/// byte as it was, line endings included (`config_door::set_keys`, board #246). `Err` when the text does not parse or a present key is malformed.
fn edit(text: &str, make: &mut dyn FnMut() -> [u8; 32]) -> Result<Read, String> {
    let doc: toml::Table = text.parse().map_err(|_| "it is not valid TOML".to_string())?;
    crate::config::validate_file(text)?;
    let url = read_key(&doc, URL_SIGNING_KEY)?;
    let noise = read_key(&doc, NOISE_STATIC_KEY)?;
    if let (Some(url), Some(noise)) = (url, noise) {
        return Ok(Read::Both(ServerKeys { url, noise }));
    }
    // Inserted by the door in the file's own text (config_door::set_keys, board #246): every existing byte kept.
    let mut changes: crate::config_door::Changes = Vec::new();
    let url = url.unwrap_or_else(|| { let k = make(); changes.push((URL_SIGNING_KEY, Some(hex::encode(k).into()))); k });
    let noise = noise.unwrap_or_else(|| { let k = make(); changes.push((NOISE_STATIC_KEY, Some(hex::encode(k).into()))); k });
    Ok(Read::Missing(changes, ServerKeys { url, noise }))
}

/// How the keys were had at this start.
pub enum Origin {
    /// Read from config.toml.
    File,
    /// Made now and written to config.toml.
    Created,
    /// Made for this start only, with the reason (never a quote of the file).
    Memory(String),
}

/// The gateway's keys: config.toml's, made and written there at the first start; keys for this
/// start only when the file cannot hold them (said by the caller, ruling 234-1 (1)). Records what
/// this process runs on, for `running_state` (ruling 234-2 (1)).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn load_or_create() -> (ServerKeys, Origin) {
    start_at(&crate::config::config_file(), &mut random)
}

/// `load_or_create` at `path`, recording the running keys (the rows' entry).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn start_at(path: &std::path::Path, make: &mut dyn FnMut() -> [u8; 32]) -> (ServerKeys, Origin) {
    let (keys, origin) = match load_or_create_at(path, make) {
        Ok(got) => got,
        Err(why) => (ServerKeys::fresh(), Origin::Memory(why)),
    };
    *RUNNING.lock().unwrap_or_else(|e| e.into_inner()) = Some(Running {
        memory: matches!(origin, Origin::Memory(_)),
        held: keys.fingerprint(),
        path: path.to_path_buf(),
    });
    (keys, origin)
}

/// What THIS process runs on (ruling 234-2 (1)): set at the gateway's start. The fingerprint is a
/// SHA-256 of both keys, computed and compared inside the process, never sent or shown. `path` is
/// the CONFIGURED path, resolved again at every question (ruling 234-4 (2)): a config.toml symlink
/// retargeted to another file is compared with that file.
struct Running {
    memory: bool,
    held: [u8; 32],
    path: std::path::PathBuf,
}

static RUNNING: std::sync::Mutex<Option<Running>> = std::sync::Mutex::new(None);

/// The running gateway's keys state, the only thing about the keys it tells (in its authenticated
/// login answers, as `keys`).
#[derive(PartialEq, Eq)]
pub enum State {
    /// It runs on config.toml's keys.
    File,
    /// It made keys of its own: the file could not hold them.
    ThisStart,
    /// The file's keys are no longer the ones it runs on (repaired on disk, rotated, or remade by
    /// another start, since it started): a restart applies the file's.
    Changed,
}

impl State {
    pub fn word(&self) -> &'static str {
        match self {
            State::File => "file",
            State::ThisStart => "this_start",
            State::Changed => "changed",
        }
    }
}

/// This process's keys state, `None` when no gateway started in it. Reads the file now and
/// compares fingerprints; nothing about the keys leaves.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn running_state() -> Option<State> {
    let g = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    let r = g.as_ref()?;
    if r.memory {
        return Some(State::ThisStart);
    }
    let now = std::fs::read_to_string(crate::config_door::canonical(&r.path)).ok().and_then(|t| match edit(&t, &mut || [0; 32]) {
        Ok(Read::Both(k)) => Some(k.fingerprint()),
        _ => None,
    });
    Some(if now == Some(r.held) { State::File } else { State::Changed })
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn running_state() -> Option<State> {
    None
}

/// No gateway runs on the phone; this only keeps the server code building there.
#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn load_or_create() -> (ServerKeys, Origin) {
    (ServerKeys::fresh(), Origin::Memory("no gateway on this platform".into()))
}

/// `load_or_create` at `path`, with `make` for a new key: through config.toml's one door
/// (`config_door::edit`: the file's lock, the file as it is now, an atomic write), so two starts
/// racing on a fresh file end with the same keys and no other writer's text is lost.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn load_or_create_at(path: &std::path::Path, make: &mut dyn FnMut() -> [u8; 32]) -> Result<(ServerKeys, Origin), String> {
    let shown = crate::config_door::canonical(path);
    crate::config_door::edit(path, |now| match edit(now.unwrap_or(""), make).map_err(|e| format!("{} was not written: {e}", shown.display()))? {
        Read::Both(keys) => Ok(((keys, Origin::File), vec![])),
        Read::Missing(changes, keys) => Ok(((keys, Origin::Created), changes)),
    })
}

/// Where the keys stand in config.toml, read-only.
#[derive(PartialEq, Eq)]
pub enum Persisted {
    /// Both present and well formed in a file that parses.
    Yes,
    /// The file parses (or does not exist) and a key is missing: the next gateway start makes it.
    NotYet,
    /// The file cannot hold them (it does not parse, is not readable, or a key is malformed): a
    /// gateway runs on keys of its own for each start.
    No,
}

/// Does THIS gateway run on config.toml's keys (ruling 234-2 (1): the running process's fact,
/// never a fresh read of the file alone)? #237 refuses to pair or enrol when it does not.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn persisted() -> bool {
    running_state() == Some(State::File)
}

/// What config.toml holds, as the FILE's fact: `tmm gateway status` says it when no gateway of
/// ours answers.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn persisted_state() -> Persisted {
    persisted_state_at(&crate::config::config_file())
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn persisted_state_at(path: &std::path::Path) -> Persisted {
    let text = match std::fs::read_to_string(crate::config_door::canonical(path)) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Persisted::NotYet,
        Err(_) => return Persisted::No,
    };
    match edit(&text, &mut || [0; 32]) {
        Ok(Read::Both(_)) => Persisted::Yes,
        Ok(Read::Missing(..)) => Persisted::NotYet,
        Err(_) => Persisted::No,
    }
}

#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
pub(crate) fn persisted_at(path: &std::path::Path) -> bool {
    persisted_state_at(path) == Persisted::Yes
}

/// `tmm gateway rotate-key`: a new `S` through the same door; `K` and every other byte stay.
/// Takes effect at the gateway's next start.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn rotate_static() -> Result<(), String> {
    rotate_static_at(&crate::config::config_file(), &mut random)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn rotate_static_at(path: &std::path::Path, make: &mut dyn FnMut() -> [u8; 32]) -> Result<(), String> {
    let shown = crate::config_door::canonical(path);
    crate::config_door::edit(path, |now| {
        let text = now.unwrap_or("");
        let doc: toml::Table = text.parse().map_err(|_| format!("{} is not valid TOML; nothing was changed", shown.display()))?;
        crate::config::validate_file(text).map_err(|e| format!("{} does not parse ({e}); nothing was changed", shown.display()))?;
        // S's value replaced in its own line, K inserted if missing (config_door::set_keys, board #246).
        let mut changes: crate::config_door::Changes = vec![(NOISE_STATIC_KEY, Some(hex::encode(make()).into()))];
        if doc.get(URL_SIGNING_KEY).is_none() {
            changes.push((URL_SIGNING_KEY, Some(hex::encode(make()).into())));
        }
        Ok(((), changes))
    })
}

/// `tmm gateway devices revoke --all` (board #237, decision 4): a new `K` through the same door, so
/// every signed URL ends; `S` and every other byte stay. Takes effect at the gateway's next start.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn rotate_url_key() -> Result<(), String> {
    rotate_url_key_at(&crate::config::config_file(), &mut random)
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn rotate_url_key() -> Result<(), String> {
    Err("no gateway on this platform".into())
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn rotate_url_key_at(path: &std::path::Path, make: &mut dyn FnMut() -> [u8; 32]) -> Result<(), String> {
    let shown = crate::config_door::canonical(path);
    crate::config_door::edit(path, |now| {
        let text = now.unwrap_or("");
        let doc: toml::Table = text.parse().map_err(|_| format!("{} is not valid TOML; nothing was changed", shown.display()))?;
        crate::config::validate_file(text).map_err(|e| format!("{} does not parse ({e}); nothing was changed", shown.display()))?;
        let mut changes: crate::config_door::Changes = vec![(URL_SIGNING_KEY, Some(hex::encode(make()).into()))];
        if doc.get(NOISE_STATIC_KEY).is_none() {
            changes.push((NOISE_STATIC_KEY, Some(hex::encode(make()).into())));
        }
        Ok(((), changes))
    })
}

#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
#[path = "keys_tests.rs"]
mod tests;
