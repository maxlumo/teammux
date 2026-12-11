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

/// The line written for an answer of `bytes` to `method`, or None when it is within the bound or the method already
/// said so within the last minute.
pub(super) fn over(method: &str, bytes: usize, now: Instant, last: &mut HashMap<String, Instant>) -> Option<String> {
    if bytes <= FRAME_BOUND {
        return None;
    }
    if last.get(method).is_some_and(|t| now.duration_since(*t) < QUIET) {
        return None;
    }
    last.insert(method.to_string(), now);
    Some(format!("⚠ outbound frame over the bound: {method} {bytes} B (bound {FRAME_BOUND} B)"))
}

/// Called with every answer as it is handed to the socket's writer.
pub(super) fn note(method: &str, bytes: usize) {
    static LAST: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);
    if bytes <= FRAME_BOUND {
        return;
    }
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(line) = over(method, bytes, Instant::now(), last.get_or_insert_with(HashMap::new)) {
        eprintln!("{line}");
    }
}
