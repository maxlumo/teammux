//! tmm as a paired device (board #250): the pairing (`tmm setup --pair`) and one call over the device
//! road to an explicit TCP address. Every TCP login of tmm takes its key through
//! [`super::device_file::lookup`] (ruling 250-1 (a)); with a key nothing here sends the token, and a
//! refusal never falls back to it.
use std::path::Path;

use tokio::net::TcpStream;

use super::device_file::{Attempt, Held};
use super::probe::{self, DeviceKey};

/// Why a call on the device road failed, classified for tmm's exit codes.
#[derive(Debug, PartialEq)]
pub enum Failed {
    /// The address could not be reached, or the session ended.
    Net(String),
    /// The gateway refused this device.
    Auth(String),
    /// The gateway does not announce this capability.
    Missing(String),
}

fn key_of(h: &Held) -> DeviceKey {
    DeviceKey { key: h.device_private, pinned: h.gateway_public }
}

/// `host:port` to dial for a `ws://` address; `wss://` is not dialled by tmm (as on the token road).
fn authority(address: &str) -> Result<(String, u16), Failed> {
    let u = url::Url::parse(address).map_err(|_| Failed::Net(format!("{address} is not a URL")))?;
    if u.scheme() != "ws" {
        return Err(Failed::Net(format!("{address}: tmm dials ws:// addresses only")));
    }
    let host = u.host_str().ok_or_else(|| Failed::Net(format!("{address} names no host")))?.trim_matches(['[', ']']).to_string();
    Ok((host, u.port_or_known_default().unwrap_or(80)))
}

async fn dial(address: &str, deadline: tokio::time::Instant) -> Result<TcpStream, Failed> {
    let (host, port) = authority(address)?;
    tokio::time::timeout_at(deadline, TcpStream::connect((host.as_str(), port)))
        .await
        .map_err(|_| Failed::Net(format!("server not reachable at {address} (timeout)")))?
        .map_err(|e| Failed::Net(format!("server not reachable at {address}: {e}")))
}

/// One call over the device road with the key `held`: the login, the `need` capabilities (comma
/// separated, as tmm's token road checks them), then the call. Returns the reply frame
/// (`{id, result}` or `{id, error}`); tmm reads it as it reads the token road's.
pub async fn call(held: &Held, method: &str, params: serde_json::Value, need: Option<&str>, connect: std::time::Duration, reply: std::time::Duration) -> Result<serde_json::Value, Failed> {
    let address = held.address.as_str();
    let stream = dial(address, tokio::time::Instant::now() + connect).await?;
    let (answer, mut sess) = tokio::time::timeout(connect, probe::login(stream, address, "", Some(&key_of(held))))
        .await
        .map_err(|_| Failed::Net(format!("{address} did not finish the login in time")))?
        .map_err(|r| match r {
            probe::Refusal::DeviceRefused => Failed::Auth(format!(
                "{address} refused this device: it was revoked, idled out, or never enrolled there; pair again with tmm setup --pair <link> --replace"
            )),
            r => Failed::Auth(r.say(address)),
        })?;
    if let Some(need) = need {
        let caps = answer.pointer("/result/caps").and_then(|c| c.as_array());
        if let Some(missing) = need.split(',').find(|n| !caps.is_some_and(|c| c.iter().any(|v| v.as_str() == Some(*n)))) {
            sess.close().await;
            return Err(Failed::Missing(missing.to_string()));
        }
    }
    let got = tokio::time::timeout(reply, sess.request_frame(method, params)).await.map_err(|_| Failed::Net("rpc timeout".into()))?;
    sess.close().await;
    got.map_err(Failed::Net)
}

/// What a finished pairing tells the person.
pub struct Paired {
    pub address: String,
    pub device: String,
    /// The device a `--replace` left enrolled on the gateway ("" when the old file was unreadable).
    pub old: Option<String>,
    /// The key file's directory was synced after the rename (false: installed, maybe not durable).
    pub durable: bool,
}

/// `tmm setup --pair <link> [--replace]` (rulings 250-1 (c), 250-3, 250-4). Ends in exactly one of:
/// this tmm holds the key the gateway enrolled (`Ok`); nothing was enrolled from this attempt
/// (`Err`, no key file); or the confirmation was sent and no answer came (`Err` with the words that
/// say tmm cannot tell, and what to do).
pub async fn pair(config_dir: &Path, link: &str, replace: bool, timeout: std::time::Duration) -> Result<Paired, String> {
    let link = super::link::read_pairing_link(link)?;
    let address = link.address.clone();
    let (mut attempt, old) = Attempt::begin(config_dir, &address, replace)?;
    let pair = snow::Builder::new(crate::server::noise::IK.parse().map_err(|_| "the key cannot be made")?)
        .generate_keypair()
        .map_err(|_| "the key cannot be made")?;
    let device_private: [u8; 32] = pair.private.as_slice().try_into().map_err(|_| "the key cannot be made")?;
    let mut held = Held { address: address.clone(), device: "pending".into(), device_private, gateway_public: link.gateway_public };
    // Stored BEFORE the confirmation is sent (the reviewer's point on #237).
    attempt.store_pending(&held)?;
    let (id, secret) = link.code.split_at(8);
    let psk = crate::server::devices::pairing_psk(secret);
    let refused = |r: probe::Refusal| match r {
        probe::Refusal::DeviceRefused | probe::Refusal::OtherGateway => format!(
            "the gateway refused the pairing, and nothing was enrolled: the code was used, expired or never made there, or {address} is not the gateway that made the link; mint another with tmm gateway pair on its host"
        ),
        r => format!("{}; nothing was enrolled", r.say(&address)),
    };
    let cannot_tell = || format!(
        "the pairing's answer did not arrive: {address} may have enrolled this machine; on its host run tmm gateway devices and revoke the device paired just now if it is listed, then mint another code"
    );
    let deadline = tokio::time::Instant::now() + timeout;
    let stream = dial(&address, deadline).await.map_err(|f| match f { Failed::Net(m) | Failed::Auth(m) | Failed::Missing(m) => format!("{m}; nothing was enrolled") })?;
    // Set when the confirmation's write BEGINS: before it, the gateway has changed nothing (#236).
    let begun = std::sync::atomic::AtomicBool::new(false);
    let logged = tokio::time::timeout_at(deadline, probe::pair_login(stream, address.as_str(), &key_of(&held), id, psk, &begun)).await;
    let (answer, mut sess) = match logged {
        Ok(Ok(x)) => x,
        Ok(Err((r, false))) => return Err(refused(r)),
        Ok(Err((_, true))) => return Err(cannot_tell()),
        Err(_) if begun.load(std::sync::atomic::Ordering::SeqCst) => return Err(cannot_tell()),
        Err(_) => return Err(format!("{address} did not answer the pairing in time, and this tmm had not confirmed it: nothing was enrolled; try again, or mint another code if this one has expired")),
    };
    let device = answer.pointer("/result/device").and_then(|d| d.as_str()).filter(|d| !d.is_empty()).map(str::to_string).ok_or_else(cannot_tell)?;
    held.device = device.clone();
    // The answer came: the gateway DID enrol this key; a failed install is said as that (validator-2 on 58f90099).
    // Installed BEFORE the session is closed, so no wire wait stands between the answer and the key
    // (ruling 250-5 (5)).
    let installed = attempt.install(&held).map_err(|e| format!("{address} enrolled this machine as device {device}, but its key could not be installed here ({e}): on its host run tmm gateway devices revoke {device}, then pair again"));
    sess.close().await;
    Ok(Paired { address, device, old, durable: installed? })
}

#[cfg(test)]
#[path = "device_road_tests.rs"]
mod tests;
