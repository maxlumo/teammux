//! Board #288 (ruling 288-1): a held `/command` whose write fails, through the real delivery door on the `Lifetime`
//! rig's private tmux and an inert raw sink in the agent's pane (no CLI, no key of a person). The write BEGAN and
//! failed when its text went in and its Enter then failed: the process's tmux socket is pointed at a path that does
//! not exist for that one command, at the door's existing seam between the text and the Enter (`tmux::BEFORE_ENTER`).
//! It failed BEFORE any key when the pane is in copy mode (`PANE_IN_MODE`). The rule, as for lines (ruling 261-4):
//! retried only when nothing was written; a write that began is never typed again, and is reported once in the
//! unconfirmed line's own forms (no effect) or left to the effect road (an effect). Measured first in the design
//! note (#288 note 6): before the fix, the begun write was typed a second time and submitted, "/X/X\r".
//! A child of `lifetime`, for its rig.
use super::super::tests::{busy, end, held, pending, warns};
use super::super::when_idle::{command_when_idle, WhenIdle};
use super::super::{flush, unconfirmed_line, unconfirmed_line_without_source};
use super::tests::Lifetime;

fn rig(server: &crate::tmux::test_support::PrivateTmux, tag: &str, backend: &str) -> Lifetime {
    Lifetime::with_backend(server, tag, backend, "queue").unwrap_or_else(|| panic!("no private tmux session for {tag}"))
}

/// The `dev` pane respawned as a raw sink into a file, still named as the rig's stand-in (too_long_tests' form): no
/// echo and no line discipline, so the file holds exactly the bytes the pane received, an Enter as `\r`.
fn raw_sink(t: &Lifetime) -> std::path::PathBuf {
    let file = crate::config::test_scratch(&format!("tmm-288-{}-dev", t.s));
    let cmd = format!("bash -c 'stty raw -echo; exec -a kiro-cli cat > {}'", file.display());
    let at = format!("={}:dev", t.s);
    crate::tmux::run_tmux(&["respawn-pane", "-k", "-t", &at, &cmd]).expect("respawned");
    crate::test_wait::until("the raw sink runs", std::time::Duration::from_secs(10), || {
        crate::tmux::run_tmux(&["display-message", "-p", "-t", &at, "#{pane_current_command}"]).is_ok_and(|c| c.trim() == "kiro-cli")
    });
    file
}

/// The bytes the door typed into the pane so far: a fence typed last and waited for, every fence cut out.
fn received(t: &Lifetime, file: &std::path::Path) -> String {
    let fence = format!("FENCE-{}", uuid::Uuid::new_v4().simple());
    crate::tmux::run_tmux(&["send-keys", "-t", &format!("={}:dev", t.s), "-l", &fence]).unwrap();
    crate::test_wait::until("the fence arrived", std::time::Duration::from_secs(10), || std::fs::read_to_string(file).is_ok_and(|f| f.contains(&fence)));
    let all = std::fs::read_to_string(file).unwrap_or_default();
    all.split("FENCE-").enumerate().map(|(i, part)| if i == 0 { part } else { part.get(32..).unwrap_or("") }).collect()
}

/// The command's own room message, from `lead`: its id, and its time as the room line says it.
fn sent_by_lead(t: &Lifetime, command: &str) -> (String, String) {
    let room = crate::projects::rooms::session_room(&t.s).unwrap();
    let id = format!("m288-{}", uuid::Uuid::new_v4().simple());
    let m = crate::projects::rooms::post_routed_as(&room, &id, "lead", &format!("@dev {command}"), &[]).unwrap();
    (id, chrono::DateTime::from_timestamp_millis(m["ts"].as_i64().unwrap()).unwrap().with_timezone(&chrono::Local).format("%H:%M").to_string())
}

/// The command waits behind a busy turn.
fn waiting(t: &Lifetime, command: &str, msg_id: &str) {
    busy(&t.s, "dev");
    assert!(matches!(command_when_idle(&t.s, "dev", &t.target(), command, msg_id, "human"), Ok(WhenIdle::Waiting(_))));
    assert_eq!(held(&t.s, "dev"), 1, "held behind the busy turn");
}

/// The next write's Enter fails after its text went in (`WriteFailed::Invoked`).
pub(super) fn fail_the_enter() {
    let gone = crate::config::test_scratch("no-such-dir-288").join("sock").display().to_string();
    crate::tmux::BEFORE_ENTER.with(|h| *h.borrow_mut() = Some(Box::new(move || crate::tmux::set_socket(Some(gone)))));
}

fn room(t: &Lifetime) -> Vec<String> {
    let room = crate::projects::rooms::session_room(&t.s).unwrap();
    crate::projects::rooms::history_page(&room, None, 50)["messages"].as_array().unwrap().iter().map(|m| m["body"].as_str().unwrap_or("").to_string()).collect()
}

/// The command's receipts still owed (a `/goal`'s echo).
fn receipts(t: &Lifetime) -> usize {
    crate::projects::with_store(|s| s.pending_deliveries(&t.s, Some("dev"))).unwrap().into_iter().filter(|r| r.command.is_some()).count()
}

/// A command with NO effect, released at its turn's end: its write began and failed. It is never typed again; it is
/// retired once through the one retire, in the unconfirmed line's forms (the room line naming its sender, the feed's
/// warn); the next triggers type and say nothing more.
#[test]
fn a_held_command_whose_write_began_and_failed_is_reported_once_and_not_typed_again() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hc-began-288");
    let t = rig(&server, "began-288", "kiro");
    let file = raw_sink(&t);
    let (msg, when) = sent_by_lead(&t, "/BEGAN-288");
    waiting(&t, "/BEGAN-288", &msg);
    fail_the_enter();
    end(&t.s, "dev");
    flush(&t.s, "dev");
    crate::tmux::BEFORE_ENTER.with(|h| *h.borrow_mut() = None);
    scope.set(Some(server.socket().to_string()));
    assert_eq!(received(&t, &file), "/BEGAN-288", "the text went in, and not its Enter");
    assert_eq!((held(&t.s, "dev"), pending(&t.s, "dev")), (0, 0), "retired");
    let said = format!("[tmm] unconfirmed dev — no confirmation was seen for lead's message of {when}; it may be waiting in its composer, or the confirmation is late. Look at its pane first; do not resend or press Enter because of this line alone.");
    assert_eq!(room(&t).iter().filter(|b| **b == said).count(), 1, "one room line, the unconfirmed line's own: {:?}", room(&t));
    assert_eq!(said, unconfirmed_line("dev", "lead", &when, &[]), "the same sentence as a line's");
    assert_eq!(warns(&t.s).iter().filter(|w| *w == "unconfirmed: /BEGAN-288").count(), 1, "{:?}", warns(&t.s));
    assert!(!warns(&t.s).iter().any(|w| w.contains("will be typed when it clears")), "no promise to type it again: {:?}", warns(&t.s));
    let (lines, warned) = (room(&t).len(), warns(&t.s).len());
    end(&t.s, "dev");
    flush(&t.s, "dev");
    flush(&t.s, "dev");
    assert_eq!(received(&t, &file), "/BEGAN-288", "never typed again after its write began");
    assert_eq!((room(&t).len(), warns(&t.s).len()), (lines, warned), "and nothing said again");
}

/// Refused before any key (the pane in copy mode): kept, said held, and typed ONCE, whole, at the next trigger after
/// the mode is left (as before #288).
#[test]
fn a_held_command_refused_before_any_key_is_typed_once_at_the_next_trigger() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hc-before-288");
    let t = rig(&server, "before-288", "kiro");
    let file = raw_sink(&t);
    waiting(&t, "/BEFORE-288", "");
    let at = format!("={}:dev", t.s);
    crate::tmux::run_tmux(&["copy-mode", "-t", &at]).expect("copy mode");
    end(&t.s, "dev");
    flush(&t.s, "dev");
    assert_eq!(held(&t.s, "dev"), 1, "kept: nothing was written");
    assert_eq!(warns(&t.s), vec!["held (pane is in copy mode): 1 line will be typed when it clears".to_string()]);
    crate::tmux::run_tmux(&["send-keys", "-t", &at, "-X", "cancel"]).expect("copy mode left");
    flush(&t.s, "dev");
    assert_eq!(received(&t, &file), "/BEFORE-288\r", "typed once, whole, with its Enter");
    assert_eq!(held(&t.s, "dev"), 0);
}

/// A `/goal` (an ECHO receipt, no effect: kiro declares it): its write began and failed. The held row is retired as
/// above; its RECEIPT is kept, so a late echo of the command still settles it.
#[test]
fn a_goal_whose_write_began_and_failed_keeps_its_receipt_for_a_late_echo() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hc-goal-288");
    let t = rig(&server, "goal-288", "kiro");
    let file = raw_sink(&t);
    waiting(&t, "/goal GOAL-288", "");
    fail_the_enter();
    end(&t.s, "dev");
    flush(&t.s, "dev");
    crate::tmux::BEFORE_ENTER.with(|h| *h.borrow_mut() = None);
    scope.set(Some(server.socket().to_string()));
    assert_eq!(received(&t, &file), "/goal GOAL-288");
    assert_eq!((held(&t.s, "dev"), receipts(&t)), (0, 1), "the held row retired, its receipt kept");
    assert_eq!(room(&t).iter().filter(|b| **b == unconfirmed_line_without_source("dev", &[])).count(), 1, "{:?}", room(&t));
    assert!(crate::projects::telemetry::record_prompt(&t.s, "dev", "goal GOAL-288"), "a late echo (kiro shows /goal as goal <args>) settles the receipt");
    assert_eq!(receipts(&t), 0);
}

/// A command WITH an effect (codex `/new`): its write began and failed. The row stays TYPED for the effect road: it
/// is never typed again, the line behind it stays held, and the effect road says once that it has not taken effect.
#[test]
fn an_effect_command_whose_write_began_and_failed_stays_typed_for_the_effect_road() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hc-effect-288");
    let t = rig(&server, "effect-288", "codex");
    let file = raw_sink(&t);
    waiting(&t, "/new", "");
    fail_the_enter();
    end(&t.s, "dev");
    flush(&t.s, "dev");
    crate::tmux::BEFORE_ENTER.with(|h| *h.borrow_mut() = None);
    scope.set(Some(server.socket().to_string()));
    let rows = crate::projects::telemetry::held_rows(&t.s, "dev");
    assert_eq!(rows.iter().map(|r| r.verbatim).collect::<Vec<_>>(), vec![Some(crate::projects::store::CommandHold::Typed)], "left typed");
    busy(&t.s, "dev");
    assert!(super::super::deliver(&t.s, "dev", &t.target(), "[tmm chat 03:00] lead: @dev BEHIND-288", 0, ""));
    end(&t.s, "dev");
    flush(&t.s, "dev");
    assert_eq!(received(&t, &file), "/new", "never typed again, and the line behind it not typed");
    assert_eq!(held(&t.s, "dev"), 2, "the line behind it stays held");
    *crate::projects::delivery::START_TIMEOUT_IN_TEST.lock().unwrap() = Some(std::time::Duration::ZERO);
    super::super::when_idle::check_command_effects();
    super::super::when_idle::check_command_effects();
    *crate::projects::delivery::START_TIMEOUT_IN_TEST.lock().unwrap() = None;
    let said = room(&t).into_iter().filter(|b| b.starts_with("[tmm] /new → dev has not taken effect after 0 s")).count();
    assert_eq!(said, 1, "said once by the effect road: {:?}", room(&t));
}

/// Inside the request (an idle agent, `--when-idle`): the write began and failed. The answer is the unconfirmed
/// sentence as its error, claiming neither typed nor waiting; the row is gone, the warn written, no room line.
#[test]
fn an_idle_command_whose_write_began_and_failed_answers_unconfirmed() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hc-idle-288");
    let t = rig(&server, "idle-288", "kiro");
    let file = raw_sink(&t);
    fail_the_enter();
    let clock = || chrono::Local::now().format("%H:%M").to_string();
    let before = clock();
    let answer = command_when_idle(&t.s, "dev", &t.target(), "/IDLE-288", "", "lead");
    let after = clock();
    crate::tmux::BEFORE_ENTER.with(|h| *h.borrow_mut() = None);
    scope.set(Some(server.socket().to_string()));
    // This command, from its sender, at this request's time (ruling 288-2 (1)); the minute read on either side of it.
    let said = |when: &str| Err(format!("[tmm] unconfirmed dev — no confirmation was seen for lead's message of {when}; it may be waiting in its composer, or the confirmation is late. Look at its pane first; do not resend or press Enter because of this line alone."));
    assert!(answer == said(&before) || answer == said(&after), "{answer:?}");
    assert_eq!(received(&t, &file), "/IDLE-288");
    assert_eq!((held(&t.s, "dev"), pending(&t.s, "dev")), (0, 0));
    assert_eq!(warns(&t.s), vec!["unconfirmed: /IDLE-288".to_string()]);
    assert!(room(&t).is_empty(), "no room line inside the request: {:?}", room(&t));
    flush(&t.s, "dev");
    assert_eq!(received(&t, &file), "/IDLE-288", "never typed again");
}

/// Ruling 288-2 (4): under the unconfirmed state a source read that FAILED retires nothing (never taken as "no
/// message"): the row stays typed and is never typed again, the named limit (b). The read is made to fail, and only
/// the read, by the command's stored message holding a time that is not a number (its row cannot be decoded; a new
/// room line can still be written), restored after.
#[test]
fn a_failed_source_read_retires_nothing_and_the_command_is_never_typed_again() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hc-unread-288");
    let t = rig(&server, "unread-288", "kiro");
    let file = raw_sink(&t);
    let (msg, _) = sent_by_lead(&t, "/UNREAD-288");
    waiting(&t, "/UNREAD-288", &msg);
    let sql = |q: &str| crate::projects::restore_hold::with_store_for_test(|s| s.exec_test_sql(q)).unwrap();
    let at = crate::projects::rooms::session_room(&t.s).unwrap();
    let ts: i64 = crate::projects::with_store(|s| s.hub_message_by_id(&at, &msg)).unwrap().unwrap().ts;
    sql(&format!("UPDATE hub_msgs SET ts = 'not-a-number' WHERE id = '{msg}'"));
    assert!(crate::projects::with_store(|s| s.hub_message_by_id(&at, &msg)).is_err(), "the read genuinely fails");
    fail_the_enter();
    end(&t.s, "dev");
    flush(&t.s, "dev");
    crate::tmux::BEFORE_ENTER.with(|h| *h.borrow_mut() = None);
    scope.set(Some(server.socket().to_string()));
    sql(&format!("UPDATE hub_msgs SET ts = {ts} WHERE id = '{msg}'"));
    let rows = crate::projects::telemetry::held_rows(&t.s, "dev");
    assert_eq!(rows.iter().map(|r| r.verbatim).collect::<Vec<_>>(), vec![Some(crate::projects::store::CommandHold::Typed)], "nothing retired: the row stays typed");
    assert!(!room(&t).iter().any(|b| b.starts_with("[tmm] unconfirmed dev")), "no line naming nobody: {:?}", room(&t));
    flush(&t.s, "dev");
    assert_eq!(received(&t, &file), "/UNREAD-288", "never typed again");
}
