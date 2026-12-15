//! The retire door's neighbours in `delivery`'s unit fixtures (moved whole
//! from `delivery::tests`, board #219: delivery.rs is over 2000 lines).

use super::super::tests::{busy, held, setup, warns};
use super::super::{deliver_as, telemetry};

/// Board #404 review, every backend: lines HELD for a window that is gone
/// are said undelivered, once each, instead of vanishing — including a
/// window this process holds no turn record for (only its rows).
#[test]
fn held_lines_of_a_window_that_is_gone_are_reported_undelivered() {
    let s = setup("gone");
    busy(&s, "dev");
    deliver_as(&s, "dev", "t", "[tmm chat 03:40] lead: @dev one", "", true);
    deliver_as(&s, "dev", "t", "[tmm chat 03:41] lead: @dev two", "", true);
    crate::projects::with_store(|st| st.insert_dated_activity(&s, "ghost", crate::projects::now() * 1000, "prompt", "x", "", "app", "", "")).unwrap();
    telemetry::record_held(&s, "ghost", "[tmm chat 03:42] lead: @ghost three", 0, "").unwrap();
    assert_eq!((held(&s, "dev"), held(&s, "ghost")), (2, 1));
    // As after a server restart: this process holds no record for either
    // window — only their rows say they exist.
    telemetry::forget_process_state(&s);
    telemetry::retain_windows(&s, &["other".to_string()]);
    assert_eq!((held(&s, "dev"), held(&s, "ghost")), (0, 0));
    let gone: Vec<String> = warns(&s).into_iter().filter(|w| w.starts_with("undelivered (its window closed)")).collect();
    assert_eq!(gone.len(), 3, "{gone:?}");
    telemetry::retain_windows(&s, &["other".to_string()]);
    assert_eq!(warns(&s).iter().filter(|w| w.starts_with("undelivered (its window closed)")).count(), 3, "once");
}

/// Ruling 288-4 (1): `retire_as` reads each row's message ONCE, and that one read decides both the unconfirmed
/// refusal and the map the lines are built from. No seam fails a second read alone without a property that exists
/// only for tests (the failed-read row's stored time fails every read), so the one read is pinned in the source: one
/// call of the read, as the scrutinee of the loop's match, and no other store scope than it and the retirement's.
#[test]
fn retire_as_reads_each_message_once() {
    let src = include_str!("undelivered.rs");
    let body = src.split("pub(crate) fn retire_as(").nth(1).and_then(|b| b.split("\n}\n").next()).expect("retire_as is in undelivered.rs");
    assert_eq!(body.matches("hub_message_by_id").count(), 1, "one read of a message");
    assert_eq!(body.matches("match super::super::with_store(|s| s.hub_message_by_id(").count(), 1, "the read is the match's own scrutinee");
    assert_eq!(body.matches("with_store(").count(), 2, "the read and the retirement, no other store scope");
}
