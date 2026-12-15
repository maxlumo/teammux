//! Board #286 through the real delivery door (ruling 286-1 (3), (4), the batch rows of (6)/(7)): a line too long for
//! one tmux command, on both roads, against the `Lifetime` rig's real private tmux and its `cat` stand-in (a kiro
//! queue agent: typed by keys). A child of `lifetime`, for its rig.
use super::super::tests::{busy, end, held, pending, warns};
use super::super::when_idle::{command_when_idle, WhenIdle};
use super::super::{deliver, flush};
use super::tests::Lifetime;
use super::super::BEFORE_FINAL;
use super::REPLACED_REASON;

/// The `Lifetime` rig; a private tmux that cannot give it a session FAILS the row by name (ruling 286-2 (5)).
fn rig(server: &crate::tmux::test_support::PrivateTmux, tag: &str) -> Lifetime {
    Lifetime::new(server, tag).unwrap_or_else(|| panic!("no private tmux session for {tag}"))
}

/// The `dev` pane respawned as a raw sink into a file (no line discipline: a canonical tty keeps 4,095 bytes of a
/// line, and a screen cannot show the head of a 16 KB one), still named as the rig's stand-in.
fn raw_sink(t: &Lifetime) -> std::path::PathBuf {
    // The ONE test temp mechanism (testing.md § the scratch rule), never the bare temp root (#303).
    let file = crate::config::test_scratch(&format!("tmm-286-{}-dev", t.s));
    let cmd = format!("bash -c 'stty raw -echo; exec -a kiro-cli cat > {}'", file.display());
    let at = format!("={}:dev", t.s);
    crate::tmux::run_tmux(&["respawn-pane", "-k", "-t", &at, &cmd]).expect("respawned");
    crate::test_wait::until("the raw sink runs", std::time::Duration::from_secs(10), || {
        crate::tmux::run_tmux(&["display-message", "-p", "-t", &at, "#{pane_current_command}"]).is_ok_and(|c| c.trim() == "kiro-cli")
    });
    file
}

/// A line whose text alone is past tmux's message size (16,384 bytes): no command can carry it.
fn long(tag: &str) -> String {
    format!("{tag} {}", "a".repeat(16_384))
}

/// The feed's warns that say a line was refused by its size.
fn too_long(t: &Lifetime) -> Vec<String> {
    warns(&t.s).into_iter().filter(|w| w.starts_with("undelivered (too long to type as one line: ")).collect()
}

/// An idle agent: the line is refused when the door would type it, said undelivered once, and nothing is owed.
#[test]
fn a_line_too_long_for_an_idle_agent_is_undelivered_at_once() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "lt-a_line_too_lon");
    let t = rig(&server, "long-idle");
    let ok = deliver(&t.s, "dev", &t.target(), &format!("[tmm chat 03:00] lead: @dev {}", long("IDLE-286")), 0, "");
    t.settle();
    assert!(!ok, "not delivered");
    assert_eq!((held(&t.s, "dev"), pending(&t.s, "dev")), (0, 0), "nothing owed");
    assert_eq!(too_long(&t).len(), 1, "said once, in the door's words: {:?}", warns(&t.s));
    assert!(!t.shown().contains("IDLE-286"), "nothing typed");
}

/// A line held behind a busy turn and typed ALONE at its end: refused by its size at the flush, retired undelivered
/// through the one retire, never held again and never left pending to be swept 'unconfirmed'.
#[test]
fn a_held_line_too_long_is_retired_undelivered_at_the_turns_end() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "lt-a_held_line_to");
    let t = rig(&server, "long-held");
    t.hold(&long("HELD-286"));
    end(&t.s, "dev");
    flush(&t.s, "dev");
    flush(&t.s, "dev");
    t.settle();
    assert_eq!((held(&t.s, "dev"), pending(&t.s, "dev")), (0, 0), "retired, not re-held, not pending");
    assert_eq!(too_long(&t).len(), 1, "said once: {:?}", warns(&t.s));
    assert!(!t.shown().contains("HELD-286"), "nothing typed");
}

/// The control: a held line just under the bound is typed and owed its echo, and nothing is refused.
#[test]
fn a_held_line_just_under_the_bound_is_typed() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "lt-a_held_line_ju");
    let t = rig(&server, "long-under");
    t.hold(&format!("UNDER-286 {}", "a".repeat(16_000)));
    end(&t.s, "dev");
    flush(&t.s, "dev");
    t.settle();
    assert_eq!((held(&t.s, "dev"), pending(&t.s, "dev")), (0, 1), "typed, its echo owed");
    assert!(too_long(&t).is_empty(), "{:?}", warns(&t.s));
}

/// The batch rows (ruling 286-1 (6), (7)): a held batch of two lines is joined by a blank line and pasted, so the
/// same long line beside a short one is not refused; one long line with a break in it is pasted too. Asserted only
/// as far as it is known: pasted, every row pending.
#[test]
fn a_long_line_held_beside_another_or_with_a_break_is_pasted_not_refused() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "lt-a_long_line_he");
    let t = rig(&server, "long-batch");
    t.hold(&long("BESIDE-286"));
    assert!(deliver(&t.s, "dev", &t.target(), "[tmm chat 03:01] lead: @dev SHORT-286", 0, ""));
    end(&t.s, "dev");
    flush(&t.s, "dev");
    t.settle();
    assert_eq!((held(&t.s, "dev"), pending(&t.s, "dev")), (0, 2), "one pasted prompt, both owed");
    assert!(too_long(&t).is_empty(), "{:?}", warns(&t.s));

    t.hold(&format!("BREAK-286\n{}", long("TAIL-286")));
    end(&t.s, "dev");
    flush(&t.s, "dev");
    t.settle();
    assert_eq!((held(&t.s, "dev"), pending(&t.s, "dev")), (0, 3), "pasted, owed");
    assert!(too_long(&t).is_empty(), "{:?}", warns(&t.s));
}

/// The order of reasons (ruling 286-1 (3)): WHAT before WHEN. A held line too long, flushed into a pane in copy
/// mode, is refused by its size: it is not held for the person to leave scrollback.
#[test]
fn a_held_line_too_long_is_refused_by_its_size_before_copy_mode() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "lt-a_held_line_cm");
    let t = rig(&server, "long-mode");
    t.hold(&long("MODE-286"));
    crate::tmux::run_tmux(&["copy-mode", "-t", &t.target()]).unwrap();
    end(&t.s, "dev");
    flush(&t.s, "dev");
    assert_eq!((held(&t.s, "dev"), pending(&t.s, "dev")), (0, 0), "retired by its size, not re-held");
    assert_eq!(too_long(&t).len(), 1, "{:?}", warns(&t.s));
    assert!(!warns(&t.s).iter().any(|w| w.contains("copy mode")), "{:?}", warns(&t.s));
}

/// The order of reasons: WHO before WHAT. A held line too long for an agent replaced since is retired as not owed
/// to the new lifetime, in that reason's words: the size is never reached.
#[test]
fn a_held_line_too_long_for_a_replaced_agent_is_retired_as_not_owed() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "lt-a_held_line_rp");
    let t = rig(&server, "long-who");
    t.hold(&long("WHO-286"));
    t.replace();
    end(&t.s, "dev");
    flush(&t.s, "dev");
    t.settle();
    assert_eq!((held(&t.s, "dev"), pending(&t.s, "dev")), (0, 0));
    assert!(too_long(&t).is_empty(), "{:?}", warns(&t.s));
    assert!(warns(&t.s).iter().any(|w| w.starts_with(&format!("undelivered ({REPLACED_REASON})")) && w.contains("WHO-286")), "{:?}", warns(&t.s));
}

/// A held `/command` too long for one command (`when_idle::release_command`, reviewer's P2-a (i)), ruling 286-2's
/// case (b): released at the turn's end, long after its answer said queued, so retired once through the one retire
/// (its room line), never held to be tried again at every trigger.
#[test]
fn a_held_command_too_long_is_retired_once_and_not_held() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "lt-a_held_command");
    let t = rig(&server, "long-command");
    busy(&t.s, "dev");
    let command = format!("/CMD-286 {}", "a".repeat(16_384));
    assert!(matches!(command_when_idle(&t.s, "dev", &t.target(), &command, "", "human"), Ok(WhenIdle::Waiting(_))));
    end(&t.s, "dev");
    flush(&t.s, "dev");
    flush(&t.s, "dev");
    t.settle();
    assert_eq!((held(&t.s, "dev"), pending(&t.s, "dev")), (0, 0), "retired, not held");
    assert_eq!(too_long(&t).len(), 1, "said once: {:?}", warns(&t.s));
    let room = crate::projects::rooms::session_room(&t.s).unwrap();
    let lines = crate::projects::rooms::history_page(&room, None, 50)["messages"].as_array().unwrap().iter().filter(|m| m["body"].as_str().is_some_and(|b| b.starts_with("[tmm] not delivered to dev (too long"))).count();
    assert_eq!(lines, 1, "its room line");
    assert!(!t.shown().contains("CMD-286"), "nothing typed");
}

/// Ruling 286-2 (1): a `--when-idle` command released at once to an idle agent answers what the release DID. Over the
/// bound it answers the door's own sentence as its error (never "typed"), and the row is retired once; the control
/// just under the bound answers typed and is typed once, whole.
#[test]
fn an_idle_when_idle_command_over_the_bound_answers_the_refusal_and_one_under_is_typed() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "lt-an_idle_when_i");
    let t = rig(&server, "long-when-idle");
    let file = raw_sink(&t);
    let over = format!("/CMD-OVER-286 {}", "a".repeat(16_384));
    let answer = command_when_idle(&t.s, "dev", &t.target(), &over, "", "human");
    assert!(answer.as_ref().is_err_and(|e| e.starts_with("too long to type as one line: its command is ")), "{answer:?}");
    assert_eq!((held(&t.s, "dev"), pending(&t.s, "dev")), (0, 0), "retired, nothing owed");
    assert_eq!(too_long(&t).len(), 1, "said once: {:?}", warns(&t.s));
    let under = format!("/CMD-UNDER-286 {}", "b".repeat(16_000));
    assert_eq!(command_when_idle(&t.s, "dev", &t.target(), &under, "", "human"), Ok(WhenIdle::Typed));
    crate::test_wait::until("the control arrived", std::time::Duration::from_secs(10), || std::fs::read_to_string(&file).is_ok_and(|f| f.contains(&under)));
    let typed = std::fs::read_to_string(&file).unwrap_or_default();
    let _ = std::fs::remove_file(&file);
    assert_eq!(typed.matches(&under).count(), 1, "typed once, whole");
    assert!(!typed.contains("CMD-OVER-286"), "the refused command typed nothing");
}

/// Ruling 286-3: the lifetime refusal inside the request has the plain road's ONE form, as the size refusal does. A
/// `--when-idle` command to an idle agent whose lifetime changes between the bind and the write's own read (a new
/// home id written at the final read's seam) answers the refusal, writes the feed's warn, and writes NO room line.
#[test]
fn an_idle_when_idle_command_for_a_changed_lifetime_answers_the_refusal_without_a_room_line() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "lt-an_idle_when_l");
    let t = rig(&server, "long-life-286");
    let id_file = t.home_dir().join(crate::projects::asks::HOME_ID_FILE);
    *BEFORE_FINAL.lock().unwrap() = Some(Box::new(move || std::fs::write(&id_file, "another-lifetime-286").unwrap()));
    let answer = command_when_idle(&t.s, "dev", &t.target(), "/LIFE-286", "", "human");
    *BEFORE_FINAL.lock().unwrap() = None;
    t.settle();
    assert_eq!(answer, Err(REPLACED_REASON.to_string()));
    assert_eq!((held(&t.s, "dev"), pending(&t.s, "dev")), (0, 0), "nothing owed");
    assert_eq!(warns(&t.s).iter().filter(|w| w.starts_with(&format!("undelivered ({REPLACED_REASON})"))).count(), 1, "{:?}", warns(&t.s));
    let room = crate::projects::rooms::session_room(&t.s).unwrap();
    let lines = crate::projects::rooms::history_page(&room, None, 50)["messages"].as_array().unwrap().iter().filter(|m| m["body"].as_str().is_some_and(|b| b.starts_with("[tmm] not delivered to dev"))).count();
    assert_eq!(lines, 0, "no room line inside the request");
    assert!(!t.shown().contains("LIFE-286"), "nothing typed");
}

/// The control of the row above: the same lifetime change at the turn's end, long after the answer said queued, is
/// the one retire with its room line.
#[test]
fn a_waiting_command_for_a_changed_lifetime_at_the_turns_end_is_the_one_retire() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "lt-a_waiting_comma");
    let t = rig(&server, "long-later-286");
    busy(&t.s, "dev");
    assert!(matches!(command_when_idle(&t.s, "dev", &t.target(), "/LATER-286", "", "human"), Ok(WhenIdle::Waiting(_))));
    let id_file = t.home_dir().join(crate::projects::asks::HOME_ID_FILE);
    *BEFORE_FINAL.lock().unwrap() = Some(Box::new(move || std::fs::write(&id_file, "another-lifetime-286").unwrap()));
    end(&t.s, "dev");
    flush(&t.s, "dev");
    *BEFORE_FINAL.lock().unwrap() = None;
    t.settle();
    assert_eq!((held(&t.s, "dev"), pending(&t.s, "dev")), (0, 0), "retired");
    assert_eq!(warns(&t.s).iter().filter(|w| w.starts_with(&format!("undelivered ({REPLACED_REASON})"))).count(), 1, "{:?}", warns(&t.s));
    let room = crate::projects::rooms::session_room(&t.s).unwrap();
    let lines = crate::projects::rooms::history_page(&room, None, 50)["messages"].as_array().unwrap().iter().filter(|m| m["body"].as_str().is_some_and(|b| b.starts_with("[tmm] not delivered to dev"))).count();
    assert_eq!(lines, 1, "its room line");
    assert!(!t.shown().contains("LATER-286"), "nothing typed");
}
