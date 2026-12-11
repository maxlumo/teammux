//! A kill's in-flight take (board #41): what it NAMES, from the window's pending rows and its activity since its last
//! end, moved out of telemetry.rs, which is over code-quality.md's 2000-line limit.

use super::delivery_refs;
use crate::projects::store::DeliveryRow;
use std::collections::HashSet;

/// What a kill's take names, once a line is reported once (board #275, ruling 275-1).
pub(super) struct Left {
    /// The messages its room line names (each once), its notices built from them.
    pub(super) msgs: Vec<String>,
    /// The newest event that still owes a report, 0 for none.
    pub(super) newest_unknown: i64,
    /// Anything owes a report: else the rows are retired with no line, no warn and no notice.
    pub(super) any: bool,
}

/// Of `ids`, the rows whose sweep line is in the session's room (`Store::unconfirmed_lines`). A row is reported only
/// by its line in THAT room (ruling 275-2): a room that cannot be read is an `Err`, refusing the take, whenever there
/// is a row to judge; with none, nothing is read. A take that names an event with no row needs the room for its
/// line too (`take_in_flight`'s `room?`), so it is refused in every branch that judges anything.
pub(super) fn lined(room: &Result<&str, String>, ids: &[i64]) -> Result<HashSet<i64>, String> {
    if ids.is_empty() {
        return Ok(HashSet::new());
    }
    let room = room.as_ref().map_err(|e| e.clone())?;
    super::queue(|s| s.unconfirmed_lines(room, ids)).map_err(|e| format!("its reported lines could not be read: {e}"))
}

/// A pending row is REPORTED when it carries its own `warned` mark AND the room holds its sweep line
/// (`lined`: the ids whose `unconfirmed:<row id>` message exists); the sweep writes the two in one transaction.
/// Every doubt over-reports: a mark without the line (the sweep's feed-only report, the held warning's mark) or a line
/// without the mark (an id met again after a rebuild of the table) is named. A reported row is still retired.
pub(super) fn left_to_name(rows: &[DeliveryRow], lined: &HashSet<i64>, events: &[(i64, String, String, String)]) -> Result<Left, String> {
    let reported: HashSet<i64> = rows.iter().filter(|r| r.warned && lined.contains(&r.id)).map(|r| r.id).collect();
    let unreported = rows.iter().filter(|r| !reported.contains(&r.id)).count();
    let mut msgs: Vec<String> = rows.iter().filter(|r| !reported.contains(&r.id)).map(|r| r.msg_id.clone()).filter(|m| !m.is_empty()).collect();
    let newest_unknown = since_end_refs(events, &reported, &mut msgs)?;
    let mut seen = HashSet::new();
    msgs.retain(|m| seen.insert(m.clone()));
    Ok(Left { msgs, newest_unknown, any: unreported > 0 || newest_unknown != 0 })
}

/// What reached the killed turn with no receipt, from `since_end`'s events (id, kind, via,
/// deliveries JSON): every `steered` event and every app echo after the killed turn's first
/// prompt. Their messages are added to `msgs`; the newest such event's id is returned (0: none).
/// A ref is COVERED when it names a message and is steered behind a `reported` row: that row's sweep line named it
/// (#442). An event whose every ref is covered is left out; any other keeps its report, its covered refs unnamed.
fn since_end_refs(events: &[(i64, String, String, String)], reported: &HashSet<i64>, msgs: &mut Vec<String>) -> Result<i64, String> {
    let mut newest_unknown = 0;
    let mut opened = false;
    for (id, kind, via, json) in events {
        if kind == "prompt" && !opened {
            opened = true; // the killed turn's own first prompt
            continue;
        }
        if kind == "prompt" && via != "app" {
            continue;
        }
        let refs = delivery_refs(json).map_err(|e| format!("activity {id} does not decode: {e}"))?;
        let owed: Vec<String> = refs.iter().filter(|r| r.msg.is_empty() || !reported.contains(&r.behind)).map(|r| r.msg.clone()).collect();
        if !refs.is_empty() && owed.is_empty() {
            continue;
        }
        newest_unknown = *id;
        msgs.extend(owed.into_iter().filter(|m| !m.is_empty()));
    }
    Ok(newest_unknown)
}

/// Board #275, in-process: what a kill's take NAMES once the sweep has reported a row (the stop's room line read
/// from the store; its pane notices are server/hub_rpc/return_tests.rs's, on a real stop).
#[cfg(test)]
mod tests {
    use super::super::{queue, record_delivery, record_steered, PERSIST_IN_TEST};
    use crate::projects::{delivery, rooms, store::DeliveryRow};

    /// A line `from` → `to` typed and not echoed: (room, its row).
    fn typed(session: &str, from: &str, to: &str, text: &str) -> (String, i64) {
        let room = rooms::session_room(session).unwrap();
        let id = uuid::Uuid::new_v4().to_string();
        rooms::post_routed_as(&room, &id, from, &format!("@{to} {text}"), &[to.to_string()]).unwrap();
        record_delivery(session, to, &format!("[tmm chat 2026-12-11 17:00] {from}: @{to} {text}"), &id);
        (room, pending(session, to).last().unwrap().id)
    }

    fn pending(session: &str, window: &str) -> Vec<DeliveryRow> {
        queue(|s| s.pending_deliveries(session, Some(window))).unwrap()
    }

    /// The sweep, every row typed past the ack window.
    fn sweep(session: &str) {
        super::super::backdate_deliveries_for_test(session, super::super::DELIVERY_ACK_SECS + 1);
        super::super::recovery_marks().lock().unwrap().insert(session.to_string(), (0, 0));
        delivery::report_unconfirmed(session);
    }

    /// The stop's take; its record is in the store at once (pushed later by `announce`).
    fn stop(session: &str, window: &str) -> Result<(), String> {
        delivery::take_in_flight(session, window, "stopped").map(|_| ())
    }

    /// The room's `[tmm] unconfirmed` lines: (the sweep's, the stop's).
    fn lines(room: &str) -> (Vec<String>, Vec<String>) {
        let bodies: Vec<String> = rooms::history_page(room, None, 100)["messages"].as_array().unwrap().iter().map(|m| m["body"].as_str().unwrap().to_string()).filter(|b| b.starts_with("[tmm] unconfirmed")).collect();
        bodies.into_iter().partition(|b| !b.contains("mid-turn"))
    }

    fn session(tag: &str) -> String {
        crate::projects::tests::use_test_store();
        format!("{tag}275-{}", uuid::Uuid::new_v4())
    }

    /// The mark without the line (ruling 275-1 (1)): the sweep's report of a row with no message to name is its feed
    /// warn alone, so the stop's line is that row's only room report: the generic one.
    #[test]
    fn a_row_swept_with_no_room_line_is_reported_by_the_stop() {
        let s = session("noline");
        let room = rooms::session_room(&s).unwrap();
        record_delivery(&s, "dev", "[tmm chat 2026-12-11 17:00] tmm: [reply] a board notice", "");
        sweep(&s);
        assert!(pending(&s, "dev")[0].warned, "the sweep marked it");
        assert_eq!(lines(&room), (vec![], vec![]), "and wrote no room line");
        stop(&s, "dev").unwrap();
        let (_, stopped) = lines(&room);
        assert_eq!(stopped.len(), 1);
        assert!(stopped[0].contains("lines typed into its running turn may be lost"), "{stopped:?}");
        assert!(pending(&s, "dev").is_empty(), "retired");
    }

    /// A mark with no room line on a pending row, as an older gateway's held warning left one before #277 (since then
    /// it marks only held rows): the stop names the message.
    #[test]
    fn a_pending_row_marked_by_an_older_gateway_is_named_by_the_stop() {
        let s = session("heldmark");
        let (room, row) = typed(&s, "lead", "dev", "marked");
        super::super::test_exec_sql(&format!("UPDATE deliveries SET warned = 1 WHERE id = {row}"));
        assert!(pending(&s, "dev")[0].warned, "marked, with no room line");
        stop(&s, "dev").unwrap();
        let (swept, stopped) = lines(&room);
        assert_eq!((swept.len(), stopped.len()), (0, 1));
        assert!(stopped[0].contains("lead's message of "), "{stopped:?}");
    }

    /// The line without the mark (ruling 275-1 (1), the reviewer's H1: an id met again after a rebuild of the table):
    /// named again, never hidden.
    #[test]
    fn a_line_whose_row_has_no_mark_is_named_again_by_the_stop() {
        let s = session("nomark");
        let (room, row) = typed(&s, "lead", "dev", "unmarked");
        sweep(&s);
        super::super::test_exec_sql(&format!("UPDATE deliveries SET warned = 0 WHERE id = {row}"));
        stop(&s, "dev").unwrap();
        let (swept, stopped) = lines(&room);
        assert_eq!((swept.len(), stopped.len()), (1, 1));
        assert!(stopped[0].contains("lead's message of "), "{stopped:?}");
    }

    /// Grouped lines (ruling 275-1 (2)): bob's line steered behind lead's reported row was named in that row's sweep
    /// line, so the stop leaves both out; kim's row typed after the sweep, and carol's line steered behind it, are
    /// named, once.
    #[test]
    fn a_line_steered_behind_a_reported_row_is_left_out_and_one_behind_an_unreported_row_is_named() {
        let s = session("group");
        PERSIST_IN_TEST.with(|p| p.set(true));
        let (room, anchor) = typed(&s, "lead", "dev", "anchor");
        let member = uuid::Uuid::new_v4().to_string();
        rooms::post_routed_as(&room, &member, "bob", "@dev member", &["dev".to_string()]).unwrap();
        record_steered(&s, "dev", "member", &[&member], anchor);
        sweep(&s);
        assert!(lines(&room).0[0].contains("followed it into the same prompt: bob "), "the sweep named bob");
        let (_, later) = typed(&s, "kim", "dev", "later");
        let behind = uuid::Uuid::new_v4().to_string();
        rooms::post_routed_as(&room, &behind, "carol", "@dev behind", &["dev".to_string()]).unwrap();
        record_steered(&s, "dev", "behind", &[&behind], later);
        stop(&s, "dev").unwrap();
        PERSIST_IN_TEST.with(|p| p.set(false));
        let (_, stopped) = lines(&room);
        assert_eq!(stopped.len(), 1);
        let named = |who: &str| stopped[0].matches(&format!("{who}'s message")).count();
        assert_eq!([named("lead"), named("bob"), named("kim"), named("carol")], [0, 0, 1, 1], "{stopped:?}");
        assert!(pending(&s, "dev").is_empty(), "both rows retired");
    }

    /// The reviewer's H3: a steered event naming NO message behind a reported row was never counted by the sweep's
    /// line, so it is not covered: the stop keeps its report (the generic line, since it has no message to name).
    #[test]
    fn a_steered_event_with_no_message_behind_a_reported_row_keeps_its_report() {
        let s = session("nomsg");
        PERSIST_IN_TEST.with(|p| p.set(true));
        let (room, anchor) = typed(&s, "lead", "dev", "anchor");
        sweep(&s);
        record_steered(&s, "dev", "a line with no message of ours", &[""], anchor);
        stop(&s, "dev").unwrap();
        PERSIST_IN_TEST.with(|p| p.set(false));
        let (_, stopped) = lines(&room);
        assert_eq!(stopped.len(), 1);
        assert!(stopped[0].contains("lines typed into its running turn may be lost") && !stopped[0].contains("lead's"), "{stopped:?}");
    }

    /// Ruling 275-1 (3): the read of which rows were reported fails, so the take is an error: nothing retired, no
    /// line (the kill is refused by its caller); once it reads, the stop goes on and names nothing twice.
    #[test]
    fn a_failed_read_of_the_reported_lines_refuses_the_take() {
        let s = session("readfail");
        let (room, _) = typed(&s, "lead", "dev", "unread");
        sweep(&s);
        crate::projects::store::REPORTED_READ_FAILS.store(true, std::sync::atomic::Ordering::Relaxed);
        let failed = stop(&s, "dev");
        crate::projects::store::REPORTED_READ_FAILS.store(false, std::sync::atomic::Ordering::Relaxed);
        assert!(failed.is_err(), "an error, never 'reported'");
        assert_eq!((pending(&s, "dev").len(), lines(&room).1.len()), (1, 0), "nothing changed");
        stop(&s, "dev").unwrap();
        assert_eq!((pending(&s, "dev").len(), lines(&room).1.len()), (0, 0), "retired, named once (by the sweep)");
    }

    /// Ruling 275-1 (5), the reviewer's H2: nothing is steered behind a row after its report, because the one anchor
    /// definition skips a marked row whatever its age. Its time made young again, it is still no anchor, while an
    /// unmarked young row is.
    #[test]
    fn a_row_the_sweep_reported_is_never_an_anchor() {
        let s = session("anchor");
        let (_, row) = typed(&s, "lead", "dev", "reported");
        sweep(&s);
        super::super::test_exec_sql(&format!("UPDATE deliveries SET ts = {} WHERE id = {row}", super::super::now()));
        assert_eq!(super::super::in_flight_row(&s, "dev"), None);
        let (_, young) = typed(&s, "kim", "dev", "young");
        assert_eq!(super::super::in_flight_row(&s, "dev"), Some(young), "the control");
    }

    /// Validator's finding on de08350e (#275 note 19): the proof is the line IN THE SESSION'S ROOM, so a room that
    /// cannot be read is an error of the take even when every row is reported (nothing retired, no line); once it
    /// reads, the stop retires the row unnamed.
    #[test]
    fn an_unreadable_room_refuses_the_take_of_reported_rows() {
        let s = session("noroom");
        let (room, _) = typed(&s, "lead", "dev", "unreadable");
        crate::projects::with_store(|st| st.insert_project(&crate::projects::Project {
            id: s.clone(), name: s.clone(), path: "/tmp".into(), icon: None, session: s.clone(), adopted: false,
            autostart: false, created_at: 1, last_up_at: None, last_seen_at: None, archived: false, room: room.clone(),
        })).unwrap();
        sweep(&s);
        assert_eq!(lines(&room).0.len(), 1, "reported");
        super::super::test_exec_sql(&format!("UPDATE projects SET created_at = 'unreadable' WHERE id = '{s}'"));
        assert!(rooms::session_room(&s).is_err(), "the fixture makes the room unreadable");
        let failed = stop(&s, "dev");
        super::super::test_exec_sql(&format!("UPDATE projects SET created_at = 1 WHERE id = '{s}'"));
        assert!(failed.is_err(), "refused");
        assert_eq!(pending(&s, "dev").len(), 1, "nothing retired");
        stop(&s, "dev").unwrap();
        assert_eq!((pending(&s, "dev").len(), lines(&room).1.len()), (0, 0), "retired, named once (by the sweep)");
    }

    /// The same finding's second half: a sweep line found only in ANOTHER room is not this row's report in its
    /// session's room, so the stop names the message there.
    #[test]
    fn a_sweep_line_in_another_room_is_not_a_report_in_this_one() {
        let s = session("otherroom");
        let (room, row) = typed(&s, "lead", "dev", "moved");
        sweep(&s);
        super::super::test_exec_sql(&format!("UPDATE hub_msgs SET room = 'elsewhere-275' WHERE id = 'unconfirmed:{row}'"));
        stop(&s, "dev").unwrap();
        let (swept, stopped) = lines(&room);
        assert_eq!((swept.len(), stopped.len()), (0, 1));
        assert!(stopped[0].contains("lead's message of "), "{stopped:?}");
    }
}
