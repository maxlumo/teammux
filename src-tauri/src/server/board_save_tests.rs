//! Board #148 (review P2-R1): a `hub_board_save` answer carries the `updated_at` that save wrote,
//! so a client orders the base it keeps by the server's time and a late answer of an older save
//! moves nothing. The stored row is the witness: the answer's time is the row's.

use super::hub_rpc::handle_hub_request;
use super::test_util::req;
use serde_json::json;

fn save(session: &str, mut params: serde_json::Value) -> serde_json::Value {
    params["session"] = json!(session);
    let r = handle_hub_request(&req("hub_board_save", params), None);
    assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
    r.result.expect("result")
}

#[test]
fn a_save_answers_the_updated_at_it_wrote() {
    crate::projects::tests::use_test_store();
    let tag = uuid::Uuid::new_v4().simple().to_string()[..8].to_string();
    let ws = crate::config::test_scratch(&format!("tmm-board-save-{tag}"));
    std::fs::create_dir_all(&ws).expect("the workspace");
    let label = format!("board-save-{tag}");
    let made = crate::projects::create(&ws.to_string_lossy(), Some(&label), Some(&label), None).expect("project");
    let session = made["session"].as_str().expect("session").to_string();
    let id = save(&session, json!({ "title": "first" }))["id"].as_i64().expect("the saved id");
    // Each save is read back before the next one, so the row still holds the time that save wrote.
    for params in [json!({ "id": id, "body": "patched" }), json!({ "id": id, "status": "doing" })] {
        let answer = save(&session, params);
        let stored = crate::projects::board_get(&session, id).expect("the issue");
        assert!(answer["updated_at"].as_i64().is_some(), "{answer}");
        assert_eq!(answer["updated_at"], stored["updated_at"], "the answer's time is the row's");
    }
}
