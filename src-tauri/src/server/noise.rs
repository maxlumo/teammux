//! The device road's login on the gateway (board #236; plan docs/exec-plans/2026-12-08-per-device-login.md
//! § 2.3 and § 4 "When a handshake counts"; rulings 236-2, 236-3).
//!
//! Two auth kinds after the greeting, both snow's, both binding the greeting's bytes as the Noise
//! prologue (#235):
//! - `device`: `Noise_IK_25519_ChaChaPoly_SHA256`, the device's static key known to a [`DeviceBook`];
//! - `pair`: `Noise_IKpsk2_25519_ChaChaPoly_SHA256`, message 1's payload the pairing code's id, its PSK
//!   from a [`PairingBook`] set before message 2 is written.
//!
//! The client sends `{"method":"auth","params":{"kind":…,"noise":<hex message 1>}}`; [`respond`]
//! answers with message 2 (sent as ONE plain text frame `{"noise":<hex>}`) and a [`Pending`] login.
//! NOTHING changes state until the initiator's first transport message arrives and opens under the
//! session keys ([`Pending::confirm`]): only then is a pairing code consumed or a login recorded. A
//! first message that is never confirmed changes nothing and counts in the lockout like a failed
//! login (the caller counts it).
//!
//! The books' production implementation is `server::devices::Gate` (board #237, S3b): the desktop
//! gateway's door has it ([`NoiseDoor::with_books`]); a door without books ([`NoiseDoor::production`],
//! the phone's lib and the rows that need one) refuses both kinds outright (ruling 236-2 (d)).
use std::sync::Arc;

use snow::{Builder, StatelessTransportState};

use super::wire::{noise_pair, RecvHalf, SendHalf};

/// The device login's protocol (ruling 236-3 (b): ChaChaPoly, measured faster in WebAssembly).
pub const IK: &str = "Noise_IK_25519_ChaChaPoly_SHA256";
/// The pairing's protocol.
pub const IKPSK2: &str = "Noise_IKpsk2_25519_ChaChaPoly_SHA256";
/// A pairing code's id: 8 bytes (plan § 4 "Pairing").
pub const CODE_ID_LEN: usize = 8;

/// What a device's static public key is to the gateway.
pub enum Known {
    /// A device admitted under this id.
    Device(String),
    /// Revoked or unknown: refused at once.
    Refused,
}

/// Who the devices are (`devices::Gate`, over state.db). Read-only before confirmation.
pub trait DeviceBook: Send + Sync {
    /// Message 1's static key: a live device (any key of its family: whether that key may log in
    /// is decided only at the confirmation), or refused at once (revoked, expired, unknown).
    fn lookup(&self, key: &[u8; 32]) -> Known;
    /// A CONFIRMED login of `device` with `key`, by the rotation rule (plan § 4): `Some(rotate)`
    /// admits it (the idle clock moves; `rotate`: the gateway offers rotation), `None` refuses it
    /// (revoked or expired since message 1, or a reuse, which revokes the device).
    fn confirmed(&self, device: &str, key: &[u8; 32]) -> Option<bool>;
}

/// The pending pairing codes (`devices::Gate`, in memory only: plan § 4).
pub trait PairingBook: Send + Sync {
    /// The PSK of a pending code, NOT consuming it.
    fn psk(&self, id: &[u8]) -> Option<[u8; 32]>;
    /// A CONFIRMED pairing: consume the code and record `key` as a new device; its id, or `None`
    /// when the code was consumed or expired meanwhile.
    fn consume(&self, id: &[u8], key: &[u8; 32]) -> Option<String>;
}

/// The two books together.
pub struct Books {
    pub devices: Arc<dyn DeviceBook>,
    pub pairing: Arc<dyn PairingBook>,
}

/// What every connection needs for the device road: `S`'s private half and the books.
pub struct NoiseDoor {
    static_key: [u8; 32],
    books: Option<Books>,
}

impl NoiseDoor {
    /// The gateway's door before S3b: no books, so `device` and `pair` are refused.
    pub fn production(static_key: &[u8; 32]) -> Self {
        NoiseDoor { static_key: *static_key, books: None }
    }

    /// A door with books: the gateway's `devices::Gate` (S3b), or a row's own.
    pub fn with_books(static_key: &[u8; 32], books: Books) -> Self {
        NoiseDoor { static_key: *static_key, books: Some(books) }
    }
}

impl NoiseDoor {
    /// What this door accepts, as the greeting announces it: the token only without books.
    pub(crate) fn kinds(&self) -> &'static [&'static str] {
        if self.books.is_some() { super::wire::DEVICE_AUTH_KINDS } else { super::wire::AUTH_KINDS }
    }
}

/// Why a device-road login was refused. Every one is counted in the lockout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refused {
    /// This door takes no device login (no books: the phone's lib, or a row's door).
    NotOffered,
    /// The kind is neither `device` nor `pair`, or `noise` is not hex.
    Malformed,
    /// Message 1 does not read under `S` and the prologue.
    Handshake,
    /// The device key is revoked or unknown, or the pairing code is.
    Unknown,
}

impl Refused {
    pub(crate) fn say(self) -> &'static str {
        match self {
            Refused::NotOffered => "this gateway does not offer the device login",
            Refused::Malformed => "malformed device login",
            Refused::Handshake | Refused::Unknown => "device login refused",
        }
    }
}

/// Who a pending login will be, once confirmed.
enum Who {
    Device(String),
    Pair { code: Vec<u8> },
}

/// A login between message 2 and its confirmation. Holds the session; changes nothing.
pub(super) struct Pending {
    ts: StatelessTransportState,
    who: Who,
    key: [u8; 32],
}

/// A confirmed device-road login.
pub(super) struct Confirmed {
    pub device: String,
    /// The static key it logged in with (public).
    pub key: [u8; 32],
    /// The gateway offers rotation (plan § 4, S5's clients act on it).
    pub rotate: bool,
}

/// Message 1 of `kind` under `door`'s `S` and `prologue`: message 2 and the pending login.
pub(super) fn respond(door: &NoiseDoor, kind: &str, m1_hex: &str, prologue: &[u8]) -> Result<(Vec<u8>, Pending), Refused> {
    let books = door.books.as_ref().ok_or(Refused::NotOffered)?;
    let pattern = match kind {
        "device" => IK,
        "pair" => IKPSK2,
        _ => return Err(Refused::Malformed),
    };
    let m1 = hex::decode(m1_hex).map_err(|_| Refused::Malformed)?;
    let mut hs = Builder::new(pattern.parse().map_err(|_| Refused::Malformed)?)
        .local_private_key(&door.static_key)
        .and_then(|b| b.prologue(prologue))
        .and_then(|b| b.build_responder())
        .map_err(|_| Refused::Handshake)?;
    let mut payload = vec![0u8; noise_frame::NOISE_MAX];
    let n = hs.read_message(&m1, &mut payload).map_err(|_| Refused::Handshake)?;
    let key: [u8; 32] = hs.get_remote_static().and_then(|k| k.try_into().ok()).ok_or(Refused::Handshake)?;
    let who = if kind == "device" {
        // IK's first message carries nothing that acts: the key itself is the lookup.
        if n != 0 {
            return Err(Refused::Malformed);
        }
        match books.devices.lookup(&key) {
            Known::Device(id) => Who::Device(id),
            Known::Refused => return Err(Refused::Unknown),
        }
    } else {
        // Its payload is the code's id, a lookup; the PSK is set before message 2 is written.
        if n != CODE_ID_LEN {
            return Err(Refused::Malformed);
        }
        let code = payload[..n].to_vec();
        let psk = books.pairing.psk(&code).ok_or(Refused::Unknown)?;
        hs.set_psk(2, &psk).map_err(|_| Refused::Handshake)?;
        Who::Pair { code }
    };
    let mut m2 = vec![0u8; noise_frame::NOISE_MAX];
    let n = hs.write_message(&[], &mut m2).map_err(|_| Refused::Handshake)?;
    m2.truncate(n);
    let ts = hs.into_stateless_transport_mode().map_err(|_| Refused::Handshake)?;
    Ok((m2, Pending { ts, who, key }))
}

impl Pending {
    /// The initiator's first transport message (`first`, one framed WebSocket message holding the
    /// empty payload) CONFIRMS the handshake: only now does state change. Returns the login and
    /// the session's two halves (receive, send); `None` refuses. A refusal by the rotation rule (a
    /// reuse) revokes the device: that is the one change a refused confirmation makes.
    pub(super) fn confirm(self, door: &NoiseDoor, first: &[u8]) -> Option<(Confirmed, RecvHalf, SendHalf)> {
        let books = door.books.as_ref()?;
        let (mut recv, send) = noise_pair(self.ts);
        let opened = recv.decrypt(first).ok()?;
        if !opened.is_empty() {
            return None;
        }
        let key = self.key;
        let (device, rotate) = match self.who {
            Who::Device(id) => {
                let rotate = books.devices.confirmed(&id, &key)?;
                (id, rotate)
            }
            // A new device's first key is current and fresh: nothing to rotate.
            Who::Pair { code } => (books.pairing.consume(&code, &key)?, false),
        };
        Some((Confirmed { device, key, rotate }, recv, send))
    }
}
