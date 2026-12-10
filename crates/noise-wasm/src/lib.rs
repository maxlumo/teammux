//! Board #236 (plan docs/exec-plans/2026-12-08-per-device-login.md § 2.3, § 3.2): a thin
//! wasm-bindgen wrapper around snow's handshake and transport calls, so the clients run the SAME
//! Noise as the gateway. No protocol code of ours: the wrapper only moves bytes in and out.
//!
//! What the shipped module contains (ruling 236-5 (4)): `Side` takes either role, because snow's
//! builder does; the clients use only the INITIATOR (`Side::new(.., true, ..)`). The responder role
//! and `remote_static` are there for the tests' gateway double (scripts/noise-double.mjs), which plays
//! the gateway in node and behind the browser rig's page. Neither holds a secret: a responder needs
//! a static private key passed in to do anything. The framing (`seal`/`open`) is crates/noise-frame,
//! the gateway's own.
use snow::{Builder, HandshakeState, TransportState};
use wasm_bindgen::prelude::*;

fn err(e: impl std::fmt::Debug) -> JsValue {
    JsValue::from_str(&format!("{e:?}"))
}

/// One side of a Noise session: a handshake, then its transport.
#[wasm_bindgen]
pub struct Side {
    hs: Option<HandshakeState>,
    ts: Option<TransportState>,
}

#[wasm_bindgen]
impl Side {
    /// `pattern` a Noise protocol name; `local` this side's static private key; `remote` the
    /// other side's static public key (empty: none); `psk` a 32-byte pre-shared key for psk2
    /// (empty: none); `prologue` the bytes both sides bind.
    #[wasm_bindgen(constructor)]
    pub fn new(pattern: &str, initiator: bool, local: &[u8], remote: &[u8], psk: &[u8], prologue: &[u8]) -> Result<Side, JsValue> {
        let params = pattern.parse().map_err(err)?;
        let mut b = Builder::new(params).prologue(prologue).map_err(err)?.local_private_key(local).map_err(err)?;
        if !remote.is_empty() {
            b = b.remote_public_key(remote).map_err(err)?;
        }
        let k: [u8; 32];
        if !psk.is_empty() {
            k = psk.try_into().map_err(|_| JsValue::from_str("a psk is 32 bytes"))?;
            b = b.psk(2, &k).map_err(err)?;
        }
        let hs = if initiator { b.build_initiator() } else { b.build_responder() }.map_err(err)?;
        Ok(Side { hs: Some(hs), ts: None })
    }

    /// The next message carrying `payload`.
    pub fn write(&mut self, payload: &[u8]) -> Result<Vec<u8>, JsValue> {
        let mut buf = vec![0u8; 65535];
        let n = match (&mut self.hs, &mut self.ts) {
            (Some(h), _) => h.write_message(payload, &mut buf),
            (None, Some(t)) => t.write_message(payload, &mut buf),
            _ => return Err(JsValue::from_str("no session")),
        }
        .map_err(err)?;
        self.settle()?;
        Ok(buf[..n].to_vec())
    }

    /// The payload of the next message `msg`.
    pub fn read(&mut self, msg: &[u8]) -> Result<Vec<u8>, JsValue> {
        let mut buf = vec![0u8; 65535];
        let n = match (&mut self.hs, &mut self.ts) {
            (Some(h), _) => h.read_message(msg, &mut buf),
            (None, Some(t)) => t.read_message(msg, &mut buf),
            _ => return Err(JsValue::from_str("no session")),
        }
        .map_err(err)?;
        self.settle()?;
        Ok(buf[..n].to_vec())
    }

    /// One wire payload as ONE framed WebSocket message of transport messages (`noise_frame`,
    /// ruling 236-3 (a)), after the handshake.
    pub fn seal(&mut self, payload: &[u8]) -> Result<Vec<u8>, JsValue> {
        let t = self.ts.as_mut().ok_or_else(|| JsValue::from_str("no session"))?;
        noise_frame::seal(payload, |p, out| t.write_message(p, out)).map_err(err)
    }

    /// The payload of one framed WebSocket message; any fault refuses the whole message.
    pub fn open(&mut self, message: &[u8]) -> Result<Vec<u8>, JsValue> {
        let t = self.ts.as_mut().ok_or_else(|| JsValue::from_str("no session"))?;
        noise_frame::open(message, |c, out| t.read_message(c, out)).map_err(err)
    }

    /// The other side's static public key, once the handshake has read it (empty before). A
    /// responder needs it to know who is logging in; the clients are initiators and pin the key
    /// themselves, so in the shipped module only the tests' gateway double calls it.
    pub fn remote_static(&self) -> Vec<u8> {
        match (&self.hs, &self.ts) {
            (Some(h), _) => h.get_remote_static().map(<[u8]>::to_vec).unwrap_or_default(),
            (None, Some(t)) => t.get_remote_static().map(<[u8]>::to_vec).unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    /// The handshake is complete: transport messages follow.
    pub fn transport(&self) -> bool {
        self.ts.is_some()
    }

    fn settle(&mut self) -> Result<(), JsValue> {
        if self.hs.as_ref().is_some_and(|h| h.is_handshake_finished()) {
            self.ts = Some(self.hs.take().unwrap().into_transport_mode().map_err(err)?);
        }
        Ok(())
    }
}

/// A fresh X25519 key pair from the browser's randomness: private ‖ public, 64 bytes.
#[wasm_bindgen]
pub fn keypair() -> Result<Vec<u8>, JsValue> {
    let k = Builder::new("Noise_IK_25519_ChaChaPoly_SHA256".parse().map_err(err)?).generate_keypair().map_err(err)?;
    Ok([k.private, k.public].concat())
}
