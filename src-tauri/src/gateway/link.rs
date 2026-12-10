//! A connection link for this gateway, and its QR in a terminal (board #243, ruling 243-1): what
//! `tmm gateway rotate-token` prints, and what S3b's `tmm gateway pair` will print. ONE address rule,
//! ONE link builder, ONE renderer.
//!
//! The link is the app's own form (`src/lib/core/connection-link.ts` `buildConnectionLink`, a shared
//! vector file pins the two to the same text): the gateway's web page, then
//! `#?addr=<ws address>&token=<token>&socket=<tmux socket>`, the parameters form-encoded as the
//! browser's URLSearchParams writes them. It carries the login: it is printed only to a terminal.

/// Where the devices reach this gateway: `--address` when given (a `ws(s)://` address, or the
/// `http(s)://` page the person opens, which the app turns into `<page dir>ws`), else the config's
/// host and port, `wss` with TLS; `0.0.0.0` or `::` → one address per non-loopback IPv4 of this
/// machine (`ipv4s`); a loopback-only host → refused: the person names the address the devices use.
pub fn addresses(given: Option<&str>, host: &str, port: u16, tls: bool, ipv4s: &[std::net::Ipv4Addr]) -> Result<Vec<String>, String> {
    let found = found_addresses(given, host, port, tls, ipv4s)?;
    // Both roads, given and derived, end at the ONE check (rulings 243-6 (1), 243-7 (1)).
    for a in &found {
        usable(a).map_err(|rule| format!("the address {rule}: write it as {FORM}, or give --address <the URL your devices use>"))?;
    }
    Ok(found)
}

/// The accepted form, said by every refusal (ruling 243-7 (1)(c)).
const FORM: &str = "ws://host:port or wss://host[:port][/path], lower case, path segments of letters, digits, '-', '.', '_', '~'";

/// The ONE check of a final address (ruling 243-7 (1)): accepted only in its CANONICAL spelling, from a CLOSED set
/// of parts, so no reader has anything left to repair or read differently. (a) The text is byte for byte what the
/// WHATWG serialiser (`url`, what the app's `new URL` implements) writes for it, but the `/` it adds after a bare
/// host: a spelling it would repair (surplus slashes, a backslash, an empty user info, upper case, `127.1`, a
/// default port) is refused, never normalised. (b) The parts: `ws` or `wss`; a host that is an IP address or a
/// name of lower-case letters, digits, `-`, `_` in non-empty dot-separated labels; no user info, query or fragment;
/// a port absent or 1-65535; path segments of unreserved characters only, none empty but a final one. That set is
/// an allow-list of what every reader reads alike, not a copy of the app's rules. A link must then be made of it.
/// The refusal names the rule, never the text.
fn usable(address: &str) -> Result<(), &'static str> {
    let u = url::Url::parse(address).map_err(|_| "is not a URL")?;
    let written = u.as_str();
    if written != address && !(u.path() == "/" && written.strip_suffix('/') == Some(address)) {
        return Err("is not written as the URL standard writes it");
    }
    if !matches!(u.scheme(), "ws" | "wss") {
        return Err("has a scheme other than ws or wss");
    }
    match u.host() {
        Some(url::Host::Ipv4(_) | url::Host::Ipv6(_)) => {}
        Some(url::Host::Domain(d)) if d.split('.').all(|l| !l.is_empty() && l.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')) => {}
        _ => return Err("names no host of letters, digits, '-' and '_'"),
    }
    if !u.username().is_empty() || u.password().is_some() {
        return Err("has user info");
    }
    if u.query().is_some() || u.fragment().is_some() {
        return Err("has a query or a fragment");
    }
    if u.port() == Some(0) {
        return Err("has port 0");
    }
    let segments: Vec<&str> = u.path().strip_prefix('/').unwrap_or_default().split('/').collect();
    let unreserved = |s: &str| s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~'));
    if !segments.iter().enumerate().all(|(i, s)| unreserved(s) && (i + 1 == segments.len() || !s.is_empty())) {
        return Err("has a path with other characters or an empty segment");
    }
    connection_link(address, "t", "").map(|_| ()).ok_or("cannot be carried by a link")
}

fn found_addresses(given: Option<&str>, host: &str, port: u16, tls: bool, ipv4s: &[std::net::Ipv4Addr]) -> Result<Vec<String>, String> {
    if let Some(g) = given {
        return given_address(g).map(|a| vec![a]);
    }
    let scheme = if tls { "wss" } else { "ws" };
    // The default port is not written, as the serialiser writes it (ruling 243-7 (1)(a)).
    let port = if port == if tls { 443 } else { 80 } { String::new() } else { format!(":{port}") };
    let ip: Option<std::net::IpAddr> = host.parse().ok();
    match ip {
        Some(ip) if ip.is_unspecified() => {
            let found: Vec<String> = ipv4s.iter().filter(|a| !a.is_loopback() && !a.is_unspecified()).map(|a| format!("{scheme}://{a}{port}")).collect();
            if found.is_empty() {
                return Err(format!("this gateway listens on every address ({host}) but this machine has no non-loopback IPv4: give --address <the URL your devices use>"));
            }
            Ok(found)
        }
        Some(ip) if ip.is_loopback() => Err(format!("this gateway listens on {host} only (this machine): give --address <the URL your devices use>, e.g. https://<your proxy>/<path>/")),
        Some(std::net::IpAddr::V6(v6)) => Ok(vec![format!("{scheme}://[{v6}]{port}")]),
        Some(std::net::IpAddr::V4(v4)) => Ok(vec![format!("{scheme}://{v4}{port}")]),
        None if host == "localhost" => Err("this gateway listens on localhost only (this machine): give --address <the URL your devices use>".into()),
        None => Ok(vec![format!("{scheme}://{host}{port}")]),
    }
}

/// `--address` as the app saves it: a `ws(s)://` address as given (no `/` after a bare host), or an `http(s)://`
/// page turned into `<page dir>ws`, the app's default address for a page. The page, too, must be in the
/// serialiser's own spelling (ruling 243-7 (1)(a)); `usable` then judges the address. The refusal never repeats
/// what was given (ruling 243-4 (E)).
fn given_address(g: &str) -> Result<String, String> {
    let bad = |rule: &str| format!("--address {rule}: write it as {FORM}, or as the page http(s)://host[:port]/[path/]");
    let (scheme, rest) = g.split_once("://").ok_or_else(|| bad("is not a URL"))?;
    match scheme {
        "ws" | "wss" => Ok(format!("{scheme}://{}", rest.strip_suffix('/').filter(|r| !r.contains('/')).unwrap_or(rest))),
        "http" | "https" => {
            let page = url::Url::parse(g).map_err(|_| bad("is not a URL"))?;
            if page.as_str() != g && page.as_str().strip_suffix('/') != Some(g) {
                return Err(bad("is not written as the URL standard writes it"));
            }
            if page.query().is_some() || page.fragment().is_some() {
                return Err(bad("has a query or a fragment"));
            }
            let (authority, path) = rest.split_once('/').map(|(a, p)| (a, format!("/{p}"))).unwrap_or((rest, "/".into()));
            Ok(format!("{}://{authority}{}ws", if scheme == "https" { "wss" } else { "ws" }, &path[..=path.rfind('/').unwrap_or(0)]))
        }
        _ => Err(bad("has a scheme other than ws, wss, http or https")),
    }
}

/// `application/x-www-form-urlencoded` as the browser's URLSearchParams serialises it.
fn form(v: &str) -> String {
    let mut out = String::new();
    for b in v.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// The app's link for `address` (`connection-link.ts` buildConnectionLink): the page (`ws`→`http`,
/// `wss`→`https`, the path up to its last `/`), then `#?addr=…&token=…&socket=…`.
pub fn connection_link(address: &str, token: &str, socket: &str) -> Option<String> {
    link_with(address, &[("token", token), ("socket", socket)])
}

/// A PAIRING link (board #237, plan § 4 'Pairing'): the same page and address, with `pair=<the code>`
/// and `sk=<S's public key>` (each base64url, no padding) in place of `token=`. It carries a secret
/// that works once for 10 minutes: printed only to a terminal.
pub fn pairing_link(address: &str, code: &str, sk: &str, socket: &str) -> Option<String> {
    link_with(address, &[("pair", code), ("sk", sk), ("socket", socket)])
}

/// What a pairing link carries (board #250): the gateway's address, the pairing code (8-byte id ++
/// 16-byte secret) and the gateway's static PUBLIC key. Secret: never printed, logged or compared in text.
pub struct PairingLink {
    pub address: String,
    pub code: [u8; 24],
    pub gateway_public: [u8; 32],
}

/// Read a pairing link (`pairing_link`'s form). The address must pass the ONE check (`usable`); `pair`
/// and `sk` must be base64url without padding of 24 and 32 bytes. The refusal names the part that is
/// wrong, never the text.
pub fn read_pairing_link(text: &str) -> Result<PairingLink, String> {
    use base64::Engine;
    let (_, fragment) = text.trim().split_once("#?").ok_or("the link has no #? part: copy the whole link 'tmm gateway pair' printed")?;
    let mut found: std::collections::HashMap<String, Vec<String>> = std::collections::HashMap::new();
    for (k, v) in url::form_urlencoded::parse(fragment.as_bytes()) {
        found.entry(k.into_owned()).or_default().push(v.into_owned());
    }
    let one = |k: &str| -> Result<String, String> {
        match found.get(k).map(Vec::as_slice) {
            Some([v]) if !v.is_empty() => Ok(v.clone()),
            Some([_, _, ..]) => Err(format!("the link names '{k}' more than once")),
            _ => Err(format!("the link has no '{k}': it is not a pairing link (a connection link carries 'token')")),
        }
    };
    let address = one("addr")?;
    usable(&address).map_err(|rule| format!("the link's address {rule}"))?;
    let bytes = |k: &str| -> Result<Vec<u8>, String> {
        base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(one(k)?).map_err(|_| format!("the link's '{k}' is not base64url"))
    };
    let code: [u8; 24] = bytes("pair")?.try_into().map_err(|_| "the link's 'pair' is not a pairing code (24 bytes)".to_string())?;
    let gateway_public: [u8; 32] = bytes("sk")?.try_into().map_err(|_| "the link's 'sk' is not a gateway key (32 bytes)".to_string())?;
    Ok(PairingLink { address, code, gateway_public })
}

/// The ONE link builder: the page of `address`, then `#?addr=<address>` and `params`, form-encoded.
fn link_with(address: &str, params: &[(&str, &str)]) -> Option<String> {
    let (scheme, rest) = address.split_once("://")?;
    let page_scheme = match scheme { "ws" => "http", "wss" => "https", _ => return None };
    let (authority, path) = rest.split_once('/').map(|(a, p)| (a, format!("/{p}"))).unwrap_or((rest, String::new()));
    let dir = path.rfind('/').map(|i| &path[..=i]).unwrap_or("/");
    // The page serialised by the WHATWG parser, as pageOf does with `new URL(...).href`: the host normalised
    // (lower case, an IPv4 in dotted form), a default port dropped.
    let page = url::Url::parse(&format!("{page_scheme}://{authority}{dir}")).ok()?;
    let tail: String = params.iter().map(|(k, v)| format!("&{k}={}", form(v))).collect();
    Some(format!("{}#?addr={}{tail}", page.as_str(), form(address)))
}

/// The QR of `text` for a terminal, two modules per character with Unicode half blocks, a quiet zone of
/// two modules, LIGHT modules drawn (`█`), dark ones blank, as `qrencode -t UTF8` does: on a terminal with a
/// dark background it reads as dark on light. Medium error correction.
pub fn qr_lines(text: &str) -> Result<Vec<String>, String> {
    let qr = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium).map_err(|e| format!("the link does not fit a QR code: {e:?}"))?;
    let (n, q) = (qr.size(), 2);
    let light = |x: i32, y: i32| !(0..n).contains(&x) || !(0..n).contains(&y) || !qr.get_module(x, y);
    let mut lines = Vec::new();
    let mut y = -q;
    while y < n + q {
        let mut line = String::new();
        for x in -q..n + q {
            line.push(match (light(x, y), light(x, y + 1)) { (true, true) => '█', (true, false) => '▀', (false, true) => '▄', (false, false) => ' ' });
        }
        lines.push(line);
        y += 2;
    }
    Ok(lines)
}

/// Is a token short enough to warn about (ruling 243-1 (3))? Only when it is NEITHER the generated form
/// (a uuid, 8-4-4-4-12 hex) NOR at least 32 characters: length is all the status can honestly judge.
pub fn token_is_short(token: &str) -> bool {
    let uuid = token.len() == 36 && token.split('-').map(str::len).eq([8, 4, 4, 4, 12]) && token.chars().all(|c| c == '-' || c.is_ascii_hexdigit());
    !uuid && token.chars().count() < 32
}

/// This machine's IPv4 addresses that are up (getifaddrs).
#[cfg(unix)]
pub fn ipv4s() -> Vec<std::net::Ipv4Addr> {
    let mut out = Vec::new();
    let mut head: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: getifaddrs fills `head` with a list we only read and then free with freeifaddrs.
    if unsafe { libc::getifaddrs(&mut head) } != 0 {
        return out;
    }
    let mut p = head;
    while !p.is_null() {
        // SAFETY: `p` is a node of the list getifaddrs returned, valid until freeifaddrs.
        let ifa = unsafe { &*p };
        if !ifa.ifa_addr.is_null() && (ifa.ifa_flags & libc::IFF_UP as u32) != 0 && unsafe { (*ifa.ifa_addr).sa_family } as i32 == libc::AF_INET {
            // SAFETY: an AF_INET address is a sockaddr_in.
            let sin = unsafe { &*(ifa.ifa_addr as *const libc::sockaddr_in) };
            let ip = std::net::Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr));
            if !out.contains(&ip) {
                out.push(ip);
            }
        }
        p = ifa.ifa_next;
    }
    // SAFETY: frees the list getifaddrs allocated, once.
    unsafe { libc::freeifaddrs(head) };
    out
}
#[cfg(not(unix))]
pub fn ipv4s() -> Vec<std::net::Ipv4Addr> {
    Vec::new()
}

#[cfg(test)]
#[path = "link_tests.rs"]
mod tests;
