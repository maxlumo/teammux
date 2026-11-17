//! `hub_board_counts` answers before the session gate (moved verbatim from hub_rpc.rs's tests,
//! board #148: a move-only commit that keeps hub_rpc.rs no larger than before the ticket).
use super::super::test_util::req;
use super::*;

#[test]
fn board_counts_answers_without_a_session_like_hub_rooms() {
    crate::projects::tests::use_test_store();
    let session = format!("counts-rpc-{}", uuid::Uuid::new_v4());
    crate::projects::board_save(&session, None, Some("count me"), None, None, None, "human").unwrap();
    // NO `session` in params, by design: the method is about EVERY board,
    // so it must answer BEFORE the session gate — a "session required"
    // error here means it slid below the gate (the hub_rooms precedent).
    let r = handle_hub_request(&req("hub_board_counts", serde_json::json!({})), None);
    assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
    let v = r.result.expect("result");
    let counts = v["counts"].as_object().expect("counts object");
    let row = counts.get(&session).expect("the seeded board is present");
    assert_eq!(row["todo"], 1);
    assert_eq!(row["doing"], 0, "zero-filled vocabulary over the wire");
    assert_eq!(row["total"], 1, "emptiness is one explicit field");
}
