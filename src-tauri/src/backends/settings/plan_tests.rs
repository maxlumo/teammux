//! Board #207 §2b: the plan's rows, each a fact the launch and the check share.
use super::*;

fn facts(stored: &[&str]) -> Facts {
    Facts { stored: stored.iter().map(|s| s.to_string()).collect(), ..Default::default() }
}

#[test]
fn a_stored_key_reaches_the_launch_when_nothing_routes_the_cli_elsewhere() {
    let p = effective(Backend::Dsh, &facts(&["DEEPSEEK_API_KEY"])).unwrap();
    assert_eq!(p, Plan { inject: vec!["DEEPSEEK_API_KEY".into()], withheld: None, beside: None });
    assert_eq!(effective(Backend::Dsh, &facts(&[])).unwrap().inject, Vec::<String>::new(), "nothing stored, nothing injected");
    assert!(effective(Backend::Claude, &facts(&["ANTHROPIC_API_KEY"])).is_none(), "claude takes no settings in slice 1");
    // A name the backend does not declare is never injected.
    assert!(effective(Backend::Kiro, &facts(&["OPENAI_API_KEY"])).unwrap().inject.is_empty());
}

#[test]
fn a_person_s_own_endpoint_withholds_the_app_s_key_and_says_why() {
    let mut f = facts(&["DEEPSEEK_API_KEY"]);
    f.env_set.insert("DEEPSEEK_BASE_URL".into(), true);
    let p = effective(Backend::Dsh, &f).unwrap();
    assert!(p.inject.is_empty());
    assert_eq!(p.withheld, Some(Withheld { code: "env_base_url", detail: "DEEPSEEK_BASE_URL".into() }));

    // Nothing stored: nothing to withhold.
    let mut f = facts(&[]);
    f.env_set.insert("DEEPSEEK_BASE_URL".into(), true);
    assert_eq!(effective(Backend::Dsh, &f).unwrap().withheld, None);
}

#[test]
fn another_source_of_the_cli_s_own_sits_beside_the_app_s_key_unverified() {
    let mut f = facts(&["KIRO_API_KEY"]);
    f.kiro_signin = true;
    let p = effective(Backend::Kiro, &f).unwrap();
    assert_eq!(p.beside.as_deref(), Some("kiro-cli sign-in (data.sqlite3)"));
    assert_eq!(p.inject, vec!["KIRO_API_KEY".to_string()], "beside changes what the row may say, never what is injected");
    assert!(effective(Backend::Codex, &facts(&["OPENAI_API_KEY"])).is_none(), "codex takes no settings (ruling 207-2)");
}

#[test]
fn the_row_says_ready_set_in_the_app_or_not_verified_beside_the_cli_s_own() {
    use serde_json::json;
    let row = || json!({ "name": "dsh", "installed": { "state": "present" }, "set_up": { "state": "missing", "basis": "presence", "via": null, "missing": ["DEEPSEEK_API_KEY"], "reason": "env_unset" } });
    let mut r = row();
    apply_to_row(Backend::Dsh, &mut r, &facts(&["DEEPSEEK_API_KEY"]), 2);
    assert_eq!(r["set_up"]["state"], "present");
    assert_eq!(r["set_up"]["basis"], "app");
    assert_eq!(r["set_up"]["via"], "DEEPSEEK_API_KEY");
    assert_eq!(r["settings"]["revision"], 2);
    assert_eq!(r["settings"]["names"][0]["set"], true);
    let d = crate::backends::readiness::next::decide(&r, false, false, None, None);
    assert_eq!((d.state, d.basis.clone()), ("ready", json!({ "kind": "app", "via": "DEEPSEEK_API_KEY" })));

    // Withheld: the person's own facts stay, and the row says why.
    let mut f = facts(&["DEEPSEEK_API_KEY"]);
    f.env_set.insert("DEEPSEEK_BASE_URL".into(), true);
    let mut r = row();
    apply_to_row(Backend::Dsh, &mut r, &f, 2);
    assert_eq!(r["set_up"]["state"], "missing");
    assert_eq!(r["settings"]["withheld"]["code"], "env_base_url");

    // Beside kiro's own sign-in: not verified, naming it.
    let mut f = facts(&["KIRO_API_KEY"]);
    f.kiro_signin = true;
    let mut r = json!({ "name": "kiro", "installed": { "state": "present" }, "set_up": { "state": "unknown", "basis": "presence", "via": null, "missing": [], "reason": "test_only" } });
    apply_to_row(Backend::Kiro, &mut r, &f, 1);
    let d = crate::backends::readiness::next::decide(&r, true, true, None, None);
    assert_eq!(d.state, "unverified");
    assert_eq!(d.basis["via"], "kiro-cli sign-in (data.sqlite3)");
    assert_eq!(d.basis["code"], "app_beside_own");
    // Without the sign-in file, kiro's app key is ready, not "Test".
    let mut r = json!({ "name": "kiro", "installed": { "state": "present" }, "set_up": { "state": "unknown", "basis": "presence", "via": null, "missing": [], "reason": "test_only" } });
    apply_to_row(Backend::Kiro, &mut r, &facts(&["KIRO_API_KEY"]), 1);
    assert_eq!(crate::backends::readiness::next::decide(&r, true, true, None, None).state, "ready");

    // Nothing stored: the row is only annotated.
    let mut r = row();
    apply_to_row(Backend::Dsh, &mut r, &facts(&[]), 0);
    assert_eq!(r["set_up"]["state"], "missing");
    assert_eq!(r["settings"]["names"][0]["set"], false);
}
