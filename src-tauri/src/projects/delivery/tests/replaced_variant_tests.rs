//! Board #288 (ruling 288-1): the lifetime refusal is decided by its TYPED outcome (`WriteFailed::Replaced`), never by
//! its words, at each of its two consumers. Through the faked typing seam, a refusal BEFORE any key that carries the
//! very words of `REPLACED` is an ordinary `Before`: the held line and the held command are KEPT for the next trigger,
//! never retired as not owed. (The variant itself refusing is held by the lifetime rows and #286's rows on a private
//! tmux: `lifetime.rs`, `too_long_tests.rs`.) A child of `when_idle`.
use super::super::tests::{agent_with_recipe, busy, end, fake, held, typed, warns};
use super::super::{deliver, flush_at, REFUSE, REPLACED_REASON};
use super::{command_when_idle, WhenIdle};

/// A kiro agent in queue mode (a line for its busy turn is held), typing through the faked seam.
fn queued(tag: &str) -> (crate::tmux::Scratch, String) {
    let mut scratch = crate::tmux::Scratch::new(tag);
    let s = scratch.session("s");
    agent_with_recipe(&scratch, &s, "dev", "kiro", "queue");
    fake();
    (scratch, s)
}

#[test]
fn a_held_line_refused_with_the_lifetime_words_as_before_is_kept_not_retired() {
    let (_scratch, s) = queued("r288-line");
    busy(&s, "dev");
    assert!(deliver(&s, "dev", "t", "[tmm chat 2026-12-14 19:30] lead: @dev LINE-288", 0, ""));
    assert_eq!(held(&s, "dev"), 1, "held behind the busy turn");
    REFUSE.with(|r| *r.borrow_mut() = Some(REPLACED_REASON.to_string()));
    end(&s, "dev");
    flush_at(&s, "dev", "t");
    REFUSE.with(|r| *r.borrow_mut() = None);
    assert_eq!(held(&s, "dev"), 1, "kept for the next trigger: typed {:?} warns {:?}", typed(), warns(&s));
    assert!(!warns(&s).iter().any(|w| w.starts_with("undelivered (")), "not retired: {:?}", warns(&s));
    flush_at(&s, "dev", "t");
    assert_eq!(typed(), ["[tmm chat 2026-12-14 19:30] lead: ＠dev LINE-288"], "typed once at the next trigger (kiro: @ as ＠)");
}

#[test]
fn a_held_command_refused_with_the_lifetime_words_as_before_is_kept_not_refused() {
    let (_scratch, s) = queued("r288-command");
    busy(&s, "dev");
    assert!(matches!(command_when_idle(&s, "dev", "t", "/clear", "m1", "human"), Ok(WhenIdle::Waiting(_))));
    REFUSE.with(|r| *r.borrow_mut() = Some(REPLACED_REASON.to_string()));
    end(&s, "dev");
    flush_at(&s, "dev", "t");
    REFUSE.with(|r| *r.borrow_mut() = None);
    assert_eq!(held(&s, "dev"), 1, "kept for the next trigger");
    assert!(!warns(&s).iter().any(|w| w.starts_with("undelivered (")), "not refused: {:?}", warns(&s));
    flush_at(&s, "dev", "t");
    assert_eq!(typed(), ["/clear"], "typed once at the next trigger");
}
