//! Board #304: a held `/command` with an effect has two reports, each said once: the held warn while it WAITS
//! (`held (…): 1 line will be typed when it clears`) and, once it is left TYPED, the effect road's notice
//! (`… has not taken effect after N s; the lines behind it stay held — cancel: …`). Through the real delivery door on
//! the `Lifetime` rig's private tmux (a codex `/new`: its effect is a new thread, which the inert pane never makes),
//! the pane put in copy mode for the refusal before any key, and the effect road's existing timeout seam.
//! A child of `lifetime`, for its rig.
use super::super::tests::{busy, end, warns};
use super::super::when_idle::{check_command_effects, command_when_idle, WhenIdle};
use super::super::{flush, START_TIMEOUT_IN_TEST};
use super::held_command_write_tests::fail_the_enter;
use super::tests::Lifetime;

fn rig(server: &crate::tmux::test_support::PrivateTmux, tag: &str) -> Lifetime {
    Lifetime::with_backend(server, tag, "codex", "queue").unwrap_or_else(|| panic!("no private tmux session for {tag}"))
}

const HELD_WARN: &str = "held (pane is in copy mode): 1 line will be typed when it clears";

/// `/new` held behind a busy turn, then refused before any key at `refusals` turn ends (copy mode each time).
fn held_and_refused(t: &Lifetime, refusals: usize) {
    busy(&t.s, "dev");
    assert!(matches!(command_when_idle(&t.s, "dev", &t.target(), "/new", "", "lead"), Ok(WhenIdle::Waiting(_))));
    let at = format!("={}:dev", t.s);
    crate::tmux::run_tmux(&["copy-mode", "-t", &at]).expect("copy mode");
    for _ in 0..refusals {
        end(&t.s, "dev");
        flush(&t.s, "dev");
    }
    crate::tmux::run_tmux(&["send-keys", "-t", &at, "-X", "cancel"]).expect("copy mode left");
}

/// The effect road's notices said in the room so far.
fn notices(t: &Lifetime) -> usize {
    let room = crate::projects::rooms::session_room(&t.s).unwrap();
    crate::projects::rooms::history_page(&room, None, 50)["messages"].as_array().unwrap().iter()
        .filter(|m| m["body"].as_str().is_some_and(|b| b.starts_with("[tmm] /new → dev has not taken effect after 0 s"))).count()
}

/// Two effect passes past the backend's timeout (the seam set to zero).
fn effect_timeout_passes() {
    *START_TIMEOUT_IN_TEST.lock().unwrap() = Some(std::time::Duration::ZERO);
    check_command_effects();
    check_command_effects();
    *START_TIMEOUT_IN_TEST.lock().unwrap() = None;
}

/// Acceptance 1 and 2 (the good write): refused once with its held warn, then typed whole at the next trigger, its
/// effect never seen: the notice is said once, and the tail stays typed for the effect road.
#[test]
fn an_effect_command_warned_as_held_and_then_typed_gets_its_notice_once() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "en-good-304");
    let t = rig(&server, "good-304");
    held_and_refused(&t, 1);
    assert_eq!(warns(&t.s), vec![HELD_WARN.to_string()], "the held warn, once");
    flush(&t.s, "dev");
    let rows = crate::projects::telemetry::held_rows(&t.s, "dev");
    assert_eq!(rows.iter().map(|r| r.verbatim).collect::<Vec<_>>(), vec![Some(crate::projects::store::CommandHold::Typed)], "typed, for the effect road");
    effect_timeout_passes();
    assert_eq!(notices(&t), 1, "the effect road's notice, once");
}

/// Acceptance 2 (#288's arm): the same sequence where the second write BEGAN and failed (its Enter failed at the door's
/// `BEFORE_ENTER` seam): the command is left typed for the effect road, and its notice is said once.
#[test]
fn an_effect_command_warned_as_held_whose_next_write_began_and_failed_gets_its_notice_once() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "en-began-304");
    let t = rig(&server, "began-304");
    held_and_refused(&t, 1);
    assert_eq!(warns(&t.s), vec![HELD_WARN.to_string()], "the held warn, once");
    fail_the_enter();
    flush(&t.s, "dev");
    crate::tmux::BEFORE_ENTER.with(|h| *h.borrow_mut() = None);
    scope.set(Some(server.socket().to_string()));
    let rows = crate::projects::telemetry::held_rows(&t.s, "dev");
    assert_eq!(rows.iter().map(|r| r.verbatim).collect::<Vec<_>>(), vec![Some(crate::projects::store::CommandHold::Typed)], "left typed, for the effect road");
    effect_timeout_passes();
    assert_eq!(notices(&t), 1, "the effect road's notice, once");
}

/// Ruling 304-1's constraint: a typed row whose notice was already said gets no second one, at the next pass nor after
/// a restart's forgetting of this process's state (the mark is the store's, read again).
#[test]
fn a_notice_already_said_is_not_said_again_at_the_next_pass_or_after_a_restart() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "en-once-304");
    let t = rig(&server, "once-304");
    held_and_refused(&t, 0);
    end(&t.s, "dev");
    flush(&t.s, "dev");
    assert!(warns(&t.s).is_empty(), "never refused: no held warn");
    effect_timeout_passes();
    assert_eq!(notices(&t), 1);
    effect_timeout_passes();
    crate::projects::telemetry::forget_process_state(&t.s);
    effect_timeout_passes();
    assert_eq!(notices(&t), 1, "said once in all");
}

/// Acceptance 3: refused before any key three times in a row, the held warn is said ONCE (not once per trigger).
#[test]
fn a_command_refused_three_times_is_warned_as_held_once() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "en-thrice-304");
    let t = rig(&server, "thrice-304");
    held_and_refused(&t, 3);
    assert_eq!(warns(&t.s), vec![HELD_WARN.to_string()], "one held warn over three refusals");
}

/// Ruling 304-2 (1), by SOURCE, counted: the tick feeds no row read outside the window lock into the claim. No existing
/// seam can stage a row transiently typed (an attempt in progress) while the tick waits for the lock without a property
/// made for tests, so the one read is pinned: check_command_effects reads no head row itself, and the claim
/// (warn_command_once) is made once, in command_took_effect, after the lock is taken.
#[test]
fn the_tick_claims_its_notice_only_on_the_row_read_under_the_window_lock() {
    let src = include_str!("../when_idle.rs");
    let body = |head: &str| src.split(head).nth(1).and_then(|b| b.split("\n}\n").next()).unwrap_or_else(|| panic!("{head} is in when_idle.rs"));
    let tick = body("pub fn check_command_effects() {");
    assert_eq!((tick.matches("held_rows(").count(), tick.matches("warn_command_once").count(), tick.matches("command_took_effect(").count()), (0, 0, 1), "the tick reads no head row and claims nothing itself");
    let step = body("fn command_took_effect(");
    let (before, after) = step.split_once("lock.lock()").expect("the step takes the window lock");
    assert_eq!((before.matches("held_rows(").count(), before.matches("warn_command_once").count()), (0, 0), "nothing read or claimed before the lock");
    assert_eq!((after.matches("held_rows(").count(), after.matches("warn_command_once").count()), (1, 1), "one head read and one claim under it");
}
