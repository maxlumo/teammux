//! The held warning (board #257 decision 2), moved verbatim out of delivery.rs's tests (board #277: a move-only
//! commit, so that file does not grow).
use super::*;

/// Decision 2: copy mode at the flush keeps the lines held, says so ONCE,
/// and the next trigger types them.
#[test]
fn copy_mode_at_flush_keeps_lines_held_warns_once_and_retries() {
    let s = setup("copy");
    busy(&s, "dev");
    deliver_as(&s, "dev", "t", "[tmm chat 03:00] lead: @dev a", "", true);
    deliver_as(&s, "dev", "t", "[tmm chat 03:00] lead: @dev b", "", true);
    end(&s, "dev");
    refuse(Some(crate::tmux::PANE_IN_MODE));
    flush_at(&s, "dev", "t");
    flush_at(&s, "dev", "t");
    assert_eq!((held(&s, "dev"), pending(&s, "dev")), (2, 0), "still owed, not typed");
    assert_eq!(warns(&s), vec!["held (pane in copy mode): 2 lines will be typed when it clears".to_string()]);
    // A line arriving meanwhile queues behind them, still one warn.
    deliver_as(&s, "dev", "t", "[tmm chat 03:01] lead: @dev c", "", true);
    assert_eq!(held(&s, "dev"), 3);
    assert_eq!(warns(&s).len(), 2, "the new row gets its own single report");
    refuse(None);
    flush_at(&s, "dev", "t");
    assert_eq!(typed().len(), 1);
    assert_eq!((held(&s, "dev"), pending(&s, "dev")), (0, 3));
    // Released rows start fresh: their ack clock and report are the
    // ordinary delivery's (the held-time report does not suppress it).
    assert!(crate::projects::with_store(|st| st.pending_deliveries(&s, Some("dev"))).unwrap().iter().all(|r| !r.warned));
}

// ---- board #277: the held warning's mark lands only on a held row -----------------

/// A chat line `lead` → dev, held with its message: its message id.
fn held_line(s: &str, text: &str) -> String {
    let room = crate::projects::rooms::session_room(s).unwrap();
    let id = uuid::Uuid::new_v4().to_string();
    crate::projects::rooms::post_routed_as(&room, &id, "lead", &format!("@dev {text}"), &["dev".to_string()]).unwrap();
    telemetry::record_held(s, "dev", &format!("[tmm chat 2026-12-11 19:30] lead: @dev {text}"), 0, &id).unwrap();
    id
}

/// The room's `[tmm] unconfirmed` lines of `s`.
fn reported(s: &str) -> usize {
    let room = crate::projects::rooms::session_room(s).unwrap();
    crate::projects::rooms::history_page(&room, None, 100)["messages"].as_array().unwrap().iter().filter(|m| m["body"].as_str().unwrap().starts_with("[tmm] unconfirmed")).count()
}

/// Builder's measurement on #275 (note 2), the race's effect: a held-row snapshot taken before a release reaches
/// the held warning after it, so the warning is given a PENDING row. The row was typed and never echoes: the sweep
/// still reports it once.
#[test]
fn a_pending_row_given_the_held_warning_is_still_reported_unconfirmed_once() {
    let s = setup("held277-pending");
    held_line(&s, "typed");
    let snapshot = telemetry::held_rows(&s, "dev");
    flush_at(&s, "dev", "t");
    assert_eq!((typed().len(), held(&s, "dev"), pending(&s, "dev")), (1, 0, 1), "released and typed");
    telemetry::record_held_blocked(&s, "dev", &snapshot, "a stale snapshot");
    telemetry::backdate_deliveries_for_test(&s, 50);
    report_unconfirmed(&s);
    report_unconfirmed(&s);
    assert_eq!(reported(&s), 1, "reported once in the room");
}

/// The planted trigger stands for a real store failure at the rehold (a full disk, a locked or read-only state.db):
/// the batch's release committed, its typing was refused before any key, and putting it back on hold fails.
const NO_REHOLD: &str =
    concat!("CREATE TEMP TRIGGER no_rehold_277 BEFORE UPDATE OF held ON deliveries ", "WHEN NEW.held > OLD.held BEGIN SELECT RAISE(ABORT, 'no rehold'); END;");

/// Ruling 277-1 (5): a failed rehold with a held TAIL. The first prompt's worth (one long line) was released and is
/// now pending, never typed; the two lines behind it are still held. The held warning counts the tail only, so the
/// feed never says the batch "will be typed"; the batch is swept and reported instead.
#[test]
fn a_failed_rehold_with_a_held_tail_warns_for_the_tail_only() {
    let s = setup("held277-tail");
    let long = "x".repeat(FLUSH_MAX_CHARS / 2 + 10);
    for n in 0..3 {
        held_line(&s, &format!("{n} {long}"));
    }
    telemetry::test_exec_sql(NO_REHOLD);
    refuse(Some(crate::tmux::PANE_IN_MODE));
    flush_at(&s, "dev", "t");
    telemetry::test_exec_sql("DROP TRIGGER IF EXISTS no_rehold_277;");
    refuse(None);
    assert_eq!((typed().len(), held(&s, "dev"), pending(&s, "dev")), (0, 2, 1), "the batch neither typed nor held");
    assert_eq!(warns(&s), vec!["held (pane in copy mode): 2 lines will be typed when it clears".to_string()]);
    telemetry::backdate_deliveries_for_test(&s, 50);
    report_unconfirmed(&s);
    assert_eq!(reported(&s), 1, "the batch's line is reported");
}

/// The reviewer's check (ii), carried to #277: a held command refused at its write stays HELD
/// (`set_command_typed(false)` flips it back under `held = 1`), so it keeps its once-only held warning under the
/// guard, and the next trigger types it.
#[test]
fn a_held_command_refused_at_its_write_is_warned_once_and_typed_later() {
    let s = setup("held277-command");
    busy(&s, "dev");
    assert!(matches!(command_when_idle(&s, "dev", "t", "/clear", "m1", "human"), Ok(WhenIdle::Waiting(_))));
    end(&s, "dev");
    refuse(Some(crate::tmux::PANE_IN_MODE));
    flush_at(&s, "dev", "t");
    flush_at(&s, "dev", "t");
    assert_eq!((typed().len(), held(&s, "dev")), (0, 1), "still held, not typed");
    assert_eq!(warns(&s).iter().filter(|w| w.starts_with("held (")).count(), 1, "warned once: {:?}", warns(&s));
    refuse(None);
    flush_at(&s, "dev", "t");
    assert_eq!(typed(), ["/clear"]);
}

/// Review blocker 2: the release is ONE transaction. A failure on the
/// second row's UPDATE leaves the WHOLE batch held and types nothing;
/// after recovery the batch is typed exactly once.
#[test]
fn a_release_that_fails_mid_batch_types_nothing_and_keeps_all_held() {
    let s = setup("release-fault");
    busy(&s, "dev");
    for tag in ["a", "release-fault-b", "c"] {
        deliver_as(&s, "dev", "t", &format!("[tmm chat 03:00] lead: @dev {tag}"), "", true);
    }
    end(&s, "dev");
    sql("CREATE TEMP TRIGGER release_fault BEFORE UPDATE ON deliveries
         WHEN OLD.line LIKE '%release-fault-b%' AND NEW.held = 0
         BEGIN SELECT RAISE(ABORT, 'locked'); END;");
    flush_at(&s, "dev", "t");
    assert!(typed().is_empty(), "nothing is typed when the release fails");
    assert_eq!((held(&s, "dev"), pending(&s, "dev")), (3, 0), "the first row's UPDATE was rolled back too");
    flush_at(&s, "dev", "t");
    assert!(typed().is_empty(), "still failing: still nothing");
    sql("DROP TRIGGER release_fault;");
    flush_at(&s, "dev", "t");
    assert_eq!(typed().len(), 1, "recovered: one prompt");
    assert!(typed()[0].contains("@dev a") && typed()[0].contains("release-fault-b") && typed()[0].contains("@dev c"));
    assert_eq!((held(&s, "dev"), pending(&s, "dev")), (0, 3));
    flush_at(&s, "dev", "t");
    assert_eq!(typed().len(), 1, "exactly once");
}
