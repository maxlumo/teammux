//! Turn facts as the record keeps them, apart from telemetry.rs's own tests (board #149: moved
//! verbatim, a move-only change that pays that file's growth, plus #149's millisecond row).
use super::*;

/// Review C3 and C1b, the attribution of one numbered envelope from
/// window A. Its acceptance is A's TURN FACTS alone: a delivery warning
/// for B written in the same call (an auto-post refused by B's pane) or a
/// prompt fact of B whose INSERT fails, or A's own warn row failing, never
/// refuses A; A's own notif failing does. And the fence is per window: A's
/// mark never fences B, across a restart (it is read back from meta).
#[test]
fn a_numbered_envelope_is_accepted_by_its_own_windows_turn_facts_only() {
    crate::projects::tests::use_test_store();
    PERSIST_IN_TEST.with(|p| p.set(true));
    let session = format!("tmm-404-attr-{}", uuid::Uuid::new_v4().simple());
    let sql = |q: String| crate::projects::with_store(|s| s.exec_test_sql(&q)).unwrap();
    sql(format!(
        "CREATE TEMP TRIGGER attr404 BEFORE INSERT ON activity WHEN NEW.session = '{session}' AND (NEW.win = 'B' OR NEW.kind = 'warn')
         BEGIN SELECT RAISE(ABORT, 'disk full'); END;"
    ));
    let failed = with_numbered(Some((&session, "A")), || {
        record_prompt(&session, "A", "[tmm chat 2026-10-16 16:00] lead: @A go");
        record_undelivered(&session, "B", "[tmm chat 2026-10-16 16:00] A: [reply] done", "pane in copy mode");
        record_prompt(&session, "B", "a prompt fact of another window");
        push_event(&session, "A", "warn", "a warn row of A itself".into());
        record_notification(&session, "A", "completed");
        numbered_write_failed()
    });
    sql("DROP TRIGGER attr404;".into());
    assert!(!failed, "only A's own turn facts decide A's acceptance");
    sql(format!(
        "CREATE TEMP TRIGGER attr404b BEFORE INSERT ON activity WHEN NEW.session = '{session}' AND NEW.win = 'A' AND NEW.kind = 'notif'
         BEGIN SELECT RAISE(ABORT, 'disk full'); END;"
    ));
    let failed = with_numbered(Some((&session, "A")), || {
        record_prompt(&session, "A", "[tmm chat 2026-10-16 16:01] lead: @A again");
        record_notification(&session, "A", "completed");
        numbered_write_failed()
    });
    sql("DROP TRIGGER attr404b;".into());
    assert!(failed, "A's own end fact did not reach the log: not accepted");
    assert!(!with_numbered(None, || {
        sql(format!("CREATE TEMP TRIGGER attr404c BEFORE INSERT ON activity WHEN NEW.session = '{session}' BEGIN SELECT RAISE(ABORT, 'disk full'); END;"));
        record_notification(&session, "A", "completed");
        sql("DROP TRIGGER attr404c;".into());
        numbered_write_failed()
    }), "an unnumbered consumption stays fail-soft");

    set_hook_mark(&session, "A", 1792000000000042).unwrap();
    // A restart reads the store, not this process's memory.
    assert_eq!(hook_mark(&session, "A"), Ok(1792000000000042));
    assert_eq!(hook_mark(&session, "B"), Ok(0), "A's sequence never fences B");
    // A stored value that is not a number is unknown, never a 0 fence.
    crate::projects::with_store(|s| s.meta_set(&hook_mark_key(&session, "C"), "junk")).unwrap();
    assert!(hook_mark(&session, "C").is_err());
    PERSIST_IN_TEST.with(|p| p.set(false));
}

/// Board #422 round 3: a restore releases a held window on a prompt only
/// when that prompt reached the log. `persisted` is that fact, apart
/// from the receipt answer: a person's own prompt wins no row of ours
/// (not acked) and is persisted; a refused INSERT is not, on the plain
/// and the numbered path alike.
#[test]
fn a_prompt_outcome_says_whether_the_prompt_reached_the_log_apart_from_its_receipt() {
    crate::projects::tests::use_test_store();
    PERSIST_IN_TEST.with(|p| p.set(true));
    let session = format!("tmm-422-outcome-{}", uuid::Uuid::new_v4().simple());
    let sql = |q: String| crate::projects::with_store(|s| s.exec_test_sql(&q)).unwrap();
    let lost = PromptOutcome { acked: false, row: None };
    let plain = record_prompt_outcome(&session, "A", "a person typed this", None, None);
    assert!(!plain.acked && plain.persisted(), "{plain:?}");
    let numbered = with_numbered(Some((&session, "A")), || record_prompt_outcome(&session, "A", "numbered", None, None));
    assert!(!numbered.acked && numbered.persisted(), "{numbered:?}");
    let rows = crate::projects::with_store(|s| s.activity_page(&session, 0, None, 10)).unwrap().0;
    assert_eq!(rows.iter().map(|r| Some(r.id)).collect::<Vec<_>>(), vec![plain.row, numbered.row], "each names its own durable row");
    sql(format!(
        "CREATE TEMP TRIGGER outcome422 BEFORE INSERT ON activity WHEN NEW.session = '{session}' AND NEW.kind = 'prompt'
         BEGIN SELECT RAISE(ABORT, 'disk full'); END;"
    ));
    let plain = record_prompt_outcome(&session, "A", "lost on the plain path", None, None);
    let numbered = with_numbered(Some((&session, "A")), || record_prompt_outcome(&session, "A", "lost numbered", None, None));
    sql("DROP TRIGGER outcome422;".into());
    assert_eq!(plain, lost, "a refused INSERT is not persisted");
    assert_eq!(numbered, lost, "nor on the numbered path");
    PERSIST_IN_TEST.with(|p| p.set(false));
}

/// Board #149 (validator's boundary): `turn_ms` is the open turn's start to the MILLISECOND, the
/// prompt row's own time, live (a plain prompt and one that settles a delivery, the numbered
/// path) and after a restart replays the row; while waiting it stays the prompt's; `since`
/// stays seconds.
#[test]
fn the_open_turn_is_known_to_the_millisecond_live_and_replayed() {
    crate::projects::tests::use_test_store();
    let prompt_ts = |session: &str| recent_events(session, 0).into_iter().filter(|e| e.kind == "prompt").last().unwrap().ts;
    // Live, a plain prompt.
    let plain = format!("turn-ms-plain-{}", uuid::Uuid::new_v4());
    record_prompt(&plain, "w1", "do it");
    let st = derive(&plain, "w1", 0);
    assert_eq!((st.state.as_str(), st.turn_ms), ("running", prompt_ts(&plain)), "the prompt row's own ms");
    assert_eq!(st.since, prompt_ts(&plain) / 1000, "since stays seconds");
    record_notification(&plain, "w1", "permission_required");
    let st = derive(&plain, "w1", 0);
    assert_eq!((st.state.as_str(), st.turn_ms), ("waiting", prompt_ts(&plain)), "waiting: the turn's start, not the ask's");
    // Live, the numbered path: the prompt settles a line this app typed.
    let numbered = format!("turn-ms-numbered-{}", uuid::Uuid::new_v4());
    record_delivery(&numbered, "w1", "[tmm chat 2026-11-25 14:00] human: @dev build it", "");
    assert!(record_prompt(&numbered, "w1", "[tmm chat 2026-11-25 14:00] human: @dev build it"), "control: it settled the delivery");
    assert_eq!(derive(&numbered, "w1", 0).turn_ms, prompt_ts(&numbered), "the numbered prompt's row ms");
    // Replayed: a dated prompt at .630 and an ask after it, then a restart.
    let replay = format!("turn-ms-replay-{}", uuid::Uuid::new_v4());
    let at = (now() - 60) * 1000 + 630;
    crate::projects::with_store(|s| {
        s.insert_dated_activity(&replay, "w1", at, "prompt", "do it", "", "", "", "")?;
        s.insert_dated_activity(&replay, "w1", at + 5, "notif", "permission_required", "", "", "", "")
    })
    .unwrap();
    forget_process_state(&replay);
    recovery_mark(&replay);
    let st = derive(&replay, "w1", 0);
    assert_eq!((st.state.as_str(), st.turn_ms, st.since), ("waiting", at, (at + 5) / 1000), "the replayed prompt's ms; since is the ask's second");
}
