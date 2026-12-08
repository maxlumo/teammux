//! The windows a roster read finds gone (board #404 review, #219), moved out
//! of telemetry.rs, which is over code-quality.md's 2000-line limit.

use super::{forget_unheld_deliveries, held_rows, held_windows, store};
use std::sync::{Mutex, OnceLock};

/// Drop records for windows that no longer exist (called opportunistically
/// with the live window set whenever someone lists a session's agents —
/// only from a pane listing that SUCCEEDED: a failed read is not proof that
/// a window is gone). Lines still HELD for a PLAIN window that is gone are
/// said `undelivered (its window closed)`, with their senders told, before
/// they go (board #404 review, #219) — including a window this process holds
/// no record for, found by its held rows. An agent's are kept (below).
pub fn retain_windows(session: &str, live: &[String]) {
    let mut dead: Vec<String> = {
        let mut map = store().lock().unwrap();
        let dead = map
            .iter()
            .filter(|((s, w), _)| s == session && !live.contains(w))
            .map(|((_, w), _)| w.clone())
            .collect();
        map.retain(|(s, w), _| s != session || live.contains(w));
        dead
    };
    // An agent's window already decided gone, its held lines kept (board
    // #219): decided ONCE, when it left the live set; a later poll reads no
    // home and writes nothing for it until it is live again.
    let decided = {
        let mut kept = kept_dead().lock().unwrap();
        kept.retain(|(s, w)| s != session || !live.contains(w));
        kept.iter().filter(|(s, _)| s == session).map(|(_, w)| w.clone()).collect::<Vec<_>>()
    };
    dead.retain(|w| !decided.contains(w));
    for w in held_windows(session) {
        if !live.contains(&w) && !dead.contains(&w) && !decided.contains(&w) {
            dead.push(w);
        }
    }
    if dead.is_empty() {
        return;
    }
    // A window that is gone can never echo, so its typed rows are dead
    // weight. A window gone while its agent's home lives (stopped, crashed)
    // is no lifetime end (board #219): its HELD lines wait for its next
    // start, as they do when nobody reads the roster; a home that cannot be
    // read keeps them too, and is asked again at the next poll. A plain
    // window's go through the one retire door (said, the senders told).
    for w in &dead {
        let home = super::super::asks::home_id(session, w);
        if matches!(home, Ok(None)) {
            super::super::delivery::retire_undelivered(session, w, &held_rows(session, w), super::super::delivery::WINDOW_CLOSED);
        }
        forget_unheld_deliveries(session, w);
        if matches!(home, Ok(Some(_))) {
            kept_dead().lock().unwrap().insert((session.to_string(), w.clone()));
        }
    }
}

/// A remove ends what a kept window was owed: the next poll decides it again.
pub(crate) fn forget_kept_dead(session: &str, window: &str) {
    kept_dead().lock().unwrap().remove(&(session.to_string(), window.to_string()));
}

/// The agents' windows `retain_windows` found gone and kept (board #219).
pub(super) fn kept_dead() -> &'static Mutex<std::collections::HashSet<(String, String)>> {
    static KEPT: OnceLock<Mutex<std::collections::HashSet<(String, String)>>> = OnceLock::new();
    KEPT.get_or_init(Default::default)
}
