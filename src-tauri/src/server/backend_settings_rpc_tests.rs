//! Board #207: the RPC's params, and that no answer carries a value.
use super::*;
use serde_json::json;

const KEY: &str = "sk-SENTINEL-207-rpc";

#[test]
fn a_save_answers_the_list_and_neither_carries_the_value() {
    let list = dispatch("backend_settings_list", &json!({ "backend": "kiro" })).unwrap();
    let rev = list["revision"].as_i64().unwrap();
    let saved = dispatch("backend_settings_save", &json!({ "backend": "kiro", "expect_revision": rev, "destination": "kiro (built-in)", "changes": [{ "name": "KIRO_API_KEY", "value": KEY }] })).unwrap();
    assert_eq!(saved["revision"].as_i64().unwrap(), rev + 1);
    assert_eq!(saved["names"][0]["set"], true);
    assert!(!saved.to_string().contains(KEY));
    let again = dispatch("backend_settings_list", &json!({ "backend": "kiro" })).unwrap();
    assert!(!again.to_string().contains(KEY));
    // A stale dialog: refused, nothing echoed, the revision unchanged.
    let e = dispatch("backend_settings_save", &json!({ "backend": "kiro", "expect_revision": rev, "destination": "kiro (built-in)", "changes": [{ "name": "KIRO_API_KEY", "value": "sk-SENTINEL-other" }] })).unwrap_err();
    assert!(format!("{e:?}").contains("enter the key again") && !format!("{e:?}").contains("SENTINEL"), "{e:?}");
    assert_eq!(dispatch("backend_settings_list", &json!({ "backend": "kiro" })).unwrap()["revision"].as_i64().unwrap(), rev + 1);
}

#[test]
fn codex_takes_no_settings_in_slice_one() {
    let e = dispatch("backend_settings_list", &json!({ "backend": "codex" })).unwrap_err();
    assert!(format!("{e:?}").contains("takes no settings"), "{e:?}");
}

#[test]
fn odd_params_are_refused_without_echoing_a_value() {
    for p in [
        json!({ "backend": "kiro", "extra": 1 }),
        json!({ "backend": "kiro", "expect_revision": 0, "destination": "x", "changes": [{ "name": "KIRO_API_KEY", "value": KEY, "remove": true }] }),
        json!({ "backend": "kiro", "expect_revision": 0, "destination": "x", "changes": [{ "name": "KIRO_API_KEY", "value": 7 }] }),
        json!({ "backend": "kiro", "destination": "x", "changes": [] }),
    ] {
        let m = if p.get("changes").is_some() { "backend_settings_save" } else { "backend_settings_list" };
        let e = dispatch(m, &p).unwrap_err();
        assert!(!format!("{e:?}").contains(KEY), "{e:?}");
    }
}
