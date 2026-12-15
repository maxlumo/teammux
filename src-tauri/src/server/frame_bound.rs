//! The bound on any one outbound frame of the app's socket (board #265). One socket carries every answer in order, so
//! an answer waits behind the frame being written for that frame's bytes over the link's rate (measured on #264: an
//! 8 MiB preview's 11.2 MB frame held a post's answer to 10.86 s at 1 MiB/s, past the client's 6 s timer). The bound
//! is 1 MiB on the encoded JSON as written, before the sealed road's deflate (which does nothing for a picture or a
//! PDF): about 1 s at #264's profile, about 4 s of the 6 at 250 KiB/s (the owner's link is not measured).
//!
//! Two guards hold it: `frame_bound_tests` classifies every RPC method by whether its answer can pass the bound
//! (a new method fails until it is listed), and `note` LOGS an answer over the bound at the place it is written,
//! with its method and its byte count only, at most once a minute per method. Nothing is refused: the log is the
//! evidence of which answers are large in real use.
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const FRAME_BOUND: usize = 1 << 20;
const QUIET: Duration = Duration::from_secs(60);

/// The line written for an answer of `bytes` to `method` read by a peer of `kind` (`Peer::kind`: local, tcp,
/// forwarded; never an address, board #269 row 2), or None when it is within the bound or that method and kind
/// already said so within the last minute (so a local read cannot hide a remote one).
pub(super) fn over(method: &str, kind: &str, bytes: usize, now: Instant, last: &mut HashMap<String, Instant>) -> Option<String> {
    if bytes <= FRAME_BOUND {
        return None;
    }
    let key = format!("{method} {kind}");
    if last.get(&key).is_some_and(|t| now.duration_since(*t) < QUIET) {
        return None;
    }
    last.insert(key, now);
    Some(format!("⚠ outbound frame over the bound: {method} {bytes} B (bound {FRAME_BOUND} B) to a {kind} peer"))
}

/// Called with every answer as it is handed to the socket's writer.
pub(super) fn note(method: &str, kind: &str, bytes: usize) {
    static LAST: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);
    if bytes <= FRAME_BOUND {
        return;
    }
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(line) = over(method, kind, bytes, Instant::now(), last.get_or_insert_with(HashMap::new)) {
        eprintln!("{line}");
    }
}

/// Board #266, TEMPORARY (removed with the app's diagnostic): an answer that took at least this long to PRODUCE is
/// logged, so the owner's paste (a post's id, the app's clock) can be joined to the gateway's clock.
pub const SLOW: Duration = Duration::from_secs(1);

/// The client's post id of a `hub_post`, only when it has the client alphabet's form (8 to 64 of `[A-Za-z0-9_-]`):
/// what is logged is never raw text a client sent.
pub(super) fn post_id_of(method: &str, params: &serde_json::Value) -> Option<String> {
    let id = params.get("id")?.as_str()?;
    (method == "hub_post" && (8..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')).then(|| id.to_string())
}

/// The line for an answer that took `took` to produce, or None: under `SLOW`, or a method other than `hub_post` that
/// already said so within the last minute (`hub_post` says it every time). Content-free: the method, the
/// milliseconds, and for a post its id and its recipient count.
pub(super) fn slow_line(method: &str, took: Duration, post_id: Option<&str>, recipients: Option<usize>, now: Instant, last: &mut HashMap<String, Instant>) -> Option<String> {
    if took < SLOW {
        return None;
    }
    if method != "hub_post" {
        if last.get(method).is_some_and(|t| now.duration_since(*t) < QUIET) {
            return None;
        }
        if last.len() >= SLOW_LABELS {
            last.clear();
        }
        last.insert(method.to_string(), now);
    }
    let post = if method == "hub_post" { format!(" post {} to {}", post_id.unwrap_or("-"), recipients.map_or("-".into(), |n| n.to_string())) } else { String::new() };
    Some(format!("⏱ slow answer: {method} {} ms{post}", took.as_millis()))
}

/// The name a slow line gives a method, decided by its SHAPE (ruling 266-4 (2)): the method itself only when it is
/// 1 to 48 characters of lower-case letters, digits and `_`, and not one the dispatch answered as not found; else
/// `other`. So no client's text reaches the journal whichever door answered first.
pub(super) fn method_label<'a>(method: &'a str, response: &super::rpc::Response) -> &'a str {
    let shaped = (1..=48).contains(&method.len()) && method.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    if !shaped || response.error.as_ref().is_some_and(|e| e.code == super::rpc::ERR_METHOD_NOT_FOUND) { "other" } else { method }
}

/// The once-a-minute map holds at most this many labels, and is emptied when it reaches it (266-4 (2)).
pub(super) const SLOW_LABELS: usize = 64;

/// Called with every answer beside `note`.
pub(super) fn slow(method: &str, took: Duration, post_id: Option<&str>, response: &super::rpc::Response) {
    static LAST: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);
    if took < SLOW {
        return;
    }
    let recipients = response.result.as_ref().and_then(|r| r.get("to")).and_then(|t| t.as_array()).map(Vec::len);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(line) = slow_line(method_label(method, response), took, post_id, recipients, Instant::now(), last.get_or_insert_with(HashMap::new)) {
        eprintln!("{line}");
    }
}
