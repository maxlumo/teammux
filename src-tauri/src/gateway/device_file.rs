//! tmm's device key files (board #250, rulings 250-1 (b), 250-3): what makes this machine's tmm a
//! paired device of ONE gateway. `<config>/devices/<host>_<port>.key`, 0600 in a 0700 directory, JSON:
//! `{format, address, device, device_private_key, gateway_public_key}` (keys base64url, no padding).
//!
//! - The file's NAME is the address's host and port only, so a dial of the same host by another
//!   scheme or path FINDS the file and refuses (its `address` is another), never the token road.
//! - ONLY AN ABSENT file is the token road ([`lookup`]); a present one is used, or refused by name.
//! - [`Attempt`] is one `tmm setup --pair`: it holds `<name>.lock` (flock) from before the
//!   existing-file check to the install, writes its OWN pending file (`<name>.key.pending-<random>`,
//!   created exclusively), and only it renames or removes that file. A pending file found while holding
//!   the lock is a dead attempt's: swept, never read as a key.
//! - Nothing here prints, logs or returns the private key.
use std::path::{Path, PathBuf};

/// The key file's format version.
pub const FORMAT: u64 = 1;

/// A usable key file.
pub struct Held {
    pub address: String,
    /// The device id the gateway answered at the pairing.
    pub device: String,
    pub device_private: [u8; 32],
    pub gateway_public: [u8; 32],
}

/// What a dial of an address finds here.
pub enum Lookup {
    /// No key file for its host and port: the token road.
    Absent,
    Key(Held),
    /// A key file is there but cannot be used: the command refuses with these words.
    Refused(String),
}

/// Where the key files live.
pub fn dir(config_dir: &Path) -> PathBuf {
    config_dir.join("devices")
}

/// The file stem for `address`: `<host>_<port>` (an IPv6 host as `v6-` and its groups joined by `.`),
/// read by the URL standard's parser, as `link::usable` reads it. `None`: not a ws(s) URL with a host.
fn stem(address: &str) -> Option<String> {
    let u = url::Url::parse(address).ok()?;
    if !matches!(u.scheme(), "ws" | "wss") {
        return None;
    }
    let host = match u.host()? {
        url::Host::Domain(d) => d.to_string(),
        url::Host::Ipv4(a) => a.to_string(),
        url::Host::Ipv6(a) => format!("v6-{}", a.to_string().replace(':', ".")),
    };
    Some(format!("{host}_{}", u.port_or_known_default()?))
}

fn b64(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn key32(v: &serde_json::Value, field: &str) -> Option<[u8; 32]> {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(v.get(field)?.as_str()?).ok()?.try_into().ok()
}

/// The file's text for `held`.
fn text(held: &Held) -> String {
    serde_json::json!({
        "format": FORMAT,
        "address": held.address,
        "device": held.device,
        "device_private_key": b64(&held.device_private),
        "gateway_public_key": b64(&held.gateway_public),
    })
    .to_string()
}

/// Read a key file's text; the refusal names what is wrong, never the text.
fn parse(text: &str, file: &str) -> Result<Held, String> {
    let v: serde_json::Value = serde_json::from_str(text).map_err(|_| format!("the device key file {file} does not parse"))?;
    match v.get("format").and_then(serde_json::Value::as_u64) {
        Some(FORMAT) => {}
        Some(n) => return Err(format!("the device key file {file} has format {n}, and this tmm reads format {FORMAT}: update tmm")),
        None => return Err(format!("the device key file {file} names no format")),
    }
    let bad = |what: &str| format!("the device key file {file} has no usable {what}");
    let address = v.get("address").and_then(serde_json::Value::as_str).ok_or_else(|| bad("address"))?.to_string();
    let device = v.get("device").and_then(serde_json::Value::as_str).filter(|d| !d.is_empty()).ok_or_else(|| bad("device"))?.to_string();
    let device_private = key32(&v, "device_private_key").ok_or_else(|| bad("device_private_key"))?;
    let gateway_public = key32(&v, "gateway_public_key").ok_or_else(|| bad("gateway_public_key"))?;
    Ok(Held { address, device, device_private, gateway_public })
}

/// THE ONE FUNCTION every tmm login to a TCP address takes its key through (ruling 250-1 (a)).
#[cfg(unix)]
pub fn lookup(config_dir: &Path, address: &str) -> Lookup {
    let Some(stem) = stem(address) else { return Lookup::Absent };
    let name = format!("{stem}.key");
    let shown = format!("{}/{name}", dir(config_dir).display());
    let d = match crate::safe_fs::Dir::open(&dir(config_dir)) {
        Ok(d) => d,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Lookup::Absent,
        Err(_) => return Lookup::Refused(format!("the device key directory {} cannot be opened", dir(config_dir).display())),
    };
    let read = || -> Result<Option<String>, String> {
        let Some(st) = d.stat_at(&name).map_err(|_| format!("the device key file {shown} cannot be read"))? else { return Ok(None) };
        if !crate::safe_fs::is_file(&st) || st.st_uid != crate::safe_fs::euid() {
            return Err(format!("the device key file {shown} is not a regular file of this user"));
        }
        if st.st_mode & 0o077 != 0 {
            return Err(format!("the device key file {shown} is readable by others: it must be 0600"));
        }
        let mut f = d.open_file(&name, libc::O_RDONLY, 0).map_err(|_| format!("the device key file {shown} cannot be read"))?;
        let mut s = String::new();
        std::io::Read::read_to_string(&mut f, &mut s).map_err(|_| format!("the device key file {shown} cannot be read"))?;
        Ok(Some(s))
    };
    match read() {
        Ok(None) => Lookup::Absent,
        Err(e) => Lookup::Refused(e),
        Ok(Some(t)) => match parse(&t, &shown) {
            Err(e) => Lookup::Refused(e),
            Ok(h) if h.address != address => Lookup::Refused(format!(
                "this tmm is paired with {} and was asked for {address}: the same host by another address; use --server {} (or pair this address with tmm setup --pair <link> --replace)",
                h.address, h.address
            )),
            Ok(h) => Lookup::Key(h),
        },
    }
}

#[cfg(not(unix))]
pub fn lookup(_config_dir: &Path, _address: &str) -> Lookup {
    Lookup::Absent
}

/// One `tmm setup --pair`, holding the per-address lock until it is dropped.
#[cfg(unix)]
pub struct Attempt {
    dir: crate::safe_fs::Dir,
    stem: String,
    pending: Option<String>,
    _lock: crate::flock::Flock,
    /// A row's fault: the directory's sync after the rename fails (ruling 250-5 (4)).
    #[cfg(test)]
    pub(crate) fail_sync: bool,
}

#[cfg(unix)]
impl Attempt {
    /// Take the lock for `address` (refused while another attempt holds it), sweep dead attempts'
    /// pending files, then the existing-file check: a key file without `replace` refuses; with
    /// `replace` there must be one. Returns the attempt and the device the old file names (for
    /// `--replace`'s sentence).
    pub fn begin(config_dir: &Path, address: &str, replace: bool) -> Result<(Attempt, Option<String>), String> {
        let stem = stem(address).ok_or("the link's address is not a ws or wss address")?;
        let d = crate::safe_fs::private_dir(&dir(config_dir)).map_err(|_| format!("the device key directory {} cannot be made private", dir(config_dir).display()))?;
        let file = d.open_file(&format!("{stem}.lock"), libc::O_RDWR | libc::O_CREAT, 0o600).map_err(|_| "the pairing lock cannot be opened".to_string())?;
        // The one flock guard (crate::flock): released explicitly, whatever a forked child still holds.
        let lock = crate::flock::Flock::try_exclusive(file)
            .map_err(|_| "the pairing lock cannot be taken".to_string())?
            .ok_or_else(|| format!("another tmm setup --pair for {address} is running: wait for it to end"))?;
        let prefix = format!("{stem}.key.pending-");
        for n in d.names().map_err(|_| "the device key directory cannot be listed".to_string())? {
            if n.starts_with(&prefix) {
                let _ = crate::safe_fs::remove(&d, &n);
            }
        }
        let old = match lookup(config_dir, address) {
            Lookup::Absent if replace => return Err(format!("--replace: this tmm holds no device key for {address}; pair without --replace")),
            Lookup::Absent => None,
            Lookup::Key(h) if replace => Some(h.device),
            Lookup::Key(_) => return Err(format!("this tmm is already paired with {address}: give --replace to pair it again")),
            Lookup::Refused(_) if replace => Some(String::new()),
            Lookup::Refused(why) => return Err(format!("{why}; give --replace to pair it again")),
        };
        Ok((Attempt { dir: d, stem, pending: None, _lock: lock, #[cfg(test)] fail_sync: false }, old))
    }

    /// Write the attempt's own pending file (before the confirmation is sent).
    pub fn store_pending(&mut self, held: &Held) -> Result<(), String> {
        use rand::RngCore;
        let mut r = [0u8; 8];
        rand::thread_rng().fill_bytes(&mut r);
        let name = format!("{}.key.pending-{}", self.stem, hex::encode(r));
        crate::safe_fs::publish(&self.dir, &name, text(held).as_bytes()).map_err(|_| "the device key cannot be written".to_string())?;
        self.pending = Some(name);
        Ok(())
    }

    /// The authenticated answer came: the pending file becomes the key file (rename, then the
    /// directory fsynced). `device` is the id the gateway answered; the pending file is rewritten
    /// with it first.
    /// On any failure before the rename the pending file stays the attempt's, so its Drop removes it
    /// (validator-2 on 58f90099). After the rename the key IS installed (ruling 250-5 (4)): `Ok(false)`
    /// says only that the directory's sync failed, so the install may not survive a crash.
    pub fn install(mut self, held: &Held) -> Result<bool, String> {
        let pending = self.pending.clone().ok_or("nothing was stored")?;
        let fail = |_| "the device key could not be put in place".to_string();
        crate::safe_fs::publish(&self.dir, &pending, text(held).as_bytes()).map_err(fail)?;
        self.dir.rename(&pending, &format!("{}.key", self.stem)).map_err(fail)?;
        // Renamed: there is no pending file left for Drop to remove.
        self.pending = None;
        #[cfg(test)]
        if self.fail_sync {
            return Ok(false);
        }
        Ok(self.dir.sync().is_ok())
    }
}

#[cfg(unix)]
impl Drop for Attempt {
    /// An attempt that did not install removes its own pending file.
    fn drop(&mut self) {
        if let Some(p) = self.pending.take() {
            let _ = crate::safe_fs::remove(&self.dir, &p);
        }
    }
}

#[cfg(test)]
#[path = "device_file_tests.rs"]
mod tests;
