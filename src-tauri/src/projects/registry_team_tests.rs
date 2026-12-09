//! Board #155: a team save from a copy read BEFORE someone else changed that team must never
//! discard the other change silently. Tested at the one door every writer goes through
//! (`teams_list` -> `teams_save`, the editor's RPC and `tmm teams` alike), in the test store.
use super::*;

fn bare(role: &str) -> String {
    json!([{ "name": "m", "role": role, "agent": { "name": "", "backend": "kiro", "model": "", "effort": "", "system": "x", "skills": "[]", "mcp": "[]" } }]).to_string()
}
/// A copy as the editor and the CLI read it: the listed row, rev included, sent back as `base`.
fn listed(name: &str) -> Value {
    let mut row = teams_list().unwrap()["teams"].as_array().unwrap().iter().find(|t| t["name"] == name).unwrap().clone();
    row["base"] = row["rev"].clone();
    row
}
fn stored(name: &str) -> (String, String) {
    let t = team_get(name).unwrap().unwrap();
    let role = serde_json::from_str::<Value>(&t.members).unwrap()[0]["role"].as_str().unwrap_or("").to_string();
    (t.description, role)
}
fn fresh(name: &str, description: &str, role: &str) {
    teams_delete(name).ok();
    teams_save(&json!({ "name": name, "description": description, "members": bare(role) })).unwrap();
}

/// 08:56 on 2026-11-17: the editor's form was loaded; an agent then saved a new description
/// (`tmm teams save`); the form saved a member change and wrote back the description it had
/// loaded. The agent's description must survive: the stale save is refused, with the team now.
#[test]
fn a_form_loaded_before_an_agents_description_save_does_not_write_the_old_description_back() {
    crate::projects::tests::use_test_store();
    let name = "lu155a";
    fresh(name, "D1", "r1");
    let form = listed(name);
    let mut agent = form.clone();
    agent["description"] = json!("D2");
    teams_save(&agent).unwrap(); // the agent, on the same read
    let mut edited = form.clone();
    edited["members"] = json!(bare("r2"));
    let r = teams_save_based(&edited); // the form, with its old description, on its old base
    assert_eq!(stored(name), ("D2".into(), "r1".into()), "the agent's newer description survives (got {r:?})");
    let e = r.unwrap_err();
    assert!(e.stale && e.message.contains("changed since it was read"), "{e:?}");
    assert_eq!(e.current.as_ref().unwrap()["description"], "D2", "the refusal carries the team now");
    assert_eq!(e.current.as_ref().unwrap()["rev"], listed(name)["rev"]);
    teams_delete(name).ok();
}

/// 03:52 the same day, the other direction: an agent re-saved the whole definition it had read
/// earlier and wrote back member models the owner had just corrected in the editor.
#[test]
fn an_agents_whole_save_from_an_old_read_does_not_write_the_owners_member_change_back() {
    crate::projects::tests::use_test_store();
    let name = "lu155b";
    fresh(name, "D1", "r1");
    let agent_copy = listed(name);
    let mut owner = listed(name);
    owner["members"] = json!(bare("r2"));
    teams_save(&owner).unwrap(); // the owner, in the editor
    let mut agent = agent_copy.clone();
    agent["description"] = json!("D2");
    let r = teams_save_based(&agent); // the agent, from its old read
    assert_eq!(stored(name), ("D1".into(), "r2".into()), "the owner's newer member survives (got {r:?})");
    assert!(r.unwrap_err().stale);
    teams_delete(name).ok();
}

/// The base's edges: a new name needs none and gets a rev; no base on a team that exists is
/// refused (an older app or CLI: visible, never a silent write), with the team now; a base on a
/// team that was deleted is refused with nothing to show; a save that changes nothing keeps the
/// rev, and a real change gives a new one.
#[test]
fn a_save_names_its_base_and_only_a_new_team_may_omit_it() {
    crate::projects::tests::use_test_store();
    let name = "lu155c";
    teams_delete(name).ok();
    let created = teams_save_based(&json!({ "name": name, "description": "D1", "members": bare("r1") })).unwrap();
    let rev = created["rev"].as_str().unwrap().to_string();
    assert_eq!(listed(name)["rev"], json!(rev), "the save answers the rev the list then shows");

    let e = teams_save_based(&json!({ "name": name, "description": "D9", "members": bare("r9") })).unwrap_err();
    assert!(e.stale && e.message.contains("names no base"), "{e:?}");
    assert_eq!(e.current.unwrap()["description"], "D1");
    assert_eq!(stored(name), ("D1".into(), "r1".into()), "nothing written");

    let same = teams_save_based(&listed(name)).unwrap();
    assert_eq!(same["rev"], json!(rev), "an unchanged definition keeps its rev");
    let mut changed = listed(name);
    changed["description"] = json!("D2");
    assert_ne!(teams_save_based(&changed).unwrap()["rev"], json!(rev));

    let gone = listed(name);
    teams_delete(name).unwrap();
    let e = teams_save_based(&gone).unwrap_err();
    assert!(e.stale && e.message.contains("no longer exists") && e.current.is_none(), "{e:?}");
    assert!(team_get(name).unwrap().is_none(), "a deleted team is not re-created by an old copy");
}

/// Masking (#451) and the rev: the rev is of the STORED row, so it does not depend on what the
/// list masks; a form holding the masked marker saves on its base and the secret is kept; and a
/// refusal's team is masked the same way as the list.
#[test]
fn the_rev_and_the_refusal_follow_the_stored_team_and_never_show_a_secret() {
    crate::projects::tests::use_test_store();
    let name = "lu155d";
    let secret = "s3cr3t-155";
    let with = |role: &str, value: &str| json!([{ "name": "m", "role": role, "agent": { "name": "", "backend": "kiro", "model": "", "effort": "", "system": "x", "skills": "[]",
        "mcp": json!([{ "name": "inl", "command": "c", "env": { "K": value } }]).to_string() } }]).to_string();
    teams_delete(name).ok();
    teams_save(&json!({ "name": name, "description": "D1", "members": with("r1", secret) })).unwrap();
    let form = listed(name);
    assert!(!form.to_string().contains(secret), "the list masks it");
    assert_eq!(form["rev"], json!(team_rev(&team_get(name).unwrap().unwrap())), "the listed rev is the stored row's");

    let mut edited = form.clone();
    edited["description"] = json!("D2");
    teams_save(&edited).unwrap(); // the masked marker travels back on the right base
    assert!(team_get(name).unwrap().unwrap().members.contains(secret), "the secret is kept");

    let e = teams_save_based(&form).unwrap_err(); // the old copy again: stale now
    let shown = e.current.unwrap();
    assert!(!shown.to_string().contains(secret), "the refusal's team is masked: {shown}");
    assert_eq!(shown["members"], listed(name)["members"], "masked exactly as the list masks it");
    teams_delete(name).ok();
}

/// Board #155 condition 3, at the door: a save that does not name a description keeps the stored
/// one (before, `tmm teams save` without --description sent "" and wiped it); "" clears it.
#[test]
fn a_save_without_a_description_keeps_the_stored_one() {
    crate::projects::tests::use_test_store();
    let name = "lu155e";
    fresh(name, "D1", "r1");
    let mut copy = listed(name);
    copy.as_object_mut().unwrap().remove("description");
    copy["members"] = json!(bare("r2"));
    teams_save(&copy).unwrap();
    assert_eq!(stored(name), ("D1".into(), "r2".into()), "the description is kept");
    let mut clear = listed(name);
    clear["description"] = json!("");
    teams_save(&clear).unwrap();
    assert_eq!(stored(name).0, "", "an explicit empty one clears");
    teams_delete(name).ok();
}

/// Board #178: the save-time check reads the same cap as a spawn (`config::agent_cap`, read
/// per call): a team of nine saves under the default 16 and is refused, by the key's name, at 8.
#[test]
fn a_team_of_nine_saves_under_the_default_cap_and_is_refused_at_8() {
    crate::projects::tests::use_test_store();
    let one = |i: usize| json!({ "name": format!("m{i}"), "role": "r", "agent": { "name": "", "backend": "kiro", "model": "", "effort": "", "system": "x", "skills": "[]", "mcp": "[]" } });
    let nine = json!({ "name": "lu178", "description": "", "members": json!((0..9).map(one).collect::<Vec<_>>()).to_string() });
    teams_delete("lu178").ok();
    std::env::set_var("AGENT_CAP", "8");
    let refused = teams_save(&nine);
    std::env::remove_var("AGENT_CAP");
    assert_eq!(refused.unwrap_err(), "a team may have at most 8 members (agent_cap 8 in config.toml), got 9");
    teams_save(&nine).unwrap();
    // Reviewer P1: the cap guards the doors (a save, a spawn), never a READ. Lowered below
    // a saved team, the team is still the team, not 'left the definition' (#287).
    // AGENT_CAP is process-global: safe because the Rust suite runs sequentially (test:rust).
    std::env::set_var("AGENT_CAP", "8");
    let (read, kept) = (spawn::in_current_team("lu178", "m8"), teams::expand(&team_get("lu178").unwrap().unwrap(), &|n| team_get(n), None).map(|f| f.len()));
    std::env::remove_var("AGENT_CAP");
    assert_eq!((read, kept), (true, Ok(9)), "a saved team of nine reads whole under agent_cap 8");
    // Validator, #178 note 20: an invalid cap is said ONCE per save (the door reads it once).
    std::env::set_var("AGENT_CAP", "not-a-number");
    crate::config::AGENT_CAP_NOTES.with(|n| n.set(0));
    teams_delete("lu178").ok();
    let saved = teams_save(&nine);
    std::env::remove_var("AGENT_CAP");
    assert_eq!((saved.is_ok(), crate::config::AGENT_CAP_NOTES.with(|n| n.get())), (true, 1), "one note, and the save goes at 16");
    teams_delete("lu178").ok();
}

/// Board #216 (acceptance 3): the recommended team the repository ships (assets/teams/dev.json, which INSTALL.md
/// step 7 saves) passes the server's own team validation with each member's base set to any backend's default
/// agent, as the installing agent fills it in; with its base left empty it is refused, so a skipped pick never
/// saves a team that cannot start.
#[test]
fn the_shipped_recommended_team_saves_on_every_backends_default_agent() {
    crate::projects::tests::use_test_store();
    let file: Value = serde_json::from_str(include_str!("../../../assets/teams/dev.json")).expect("assets/teams/dev.json parses");
    assert_eq!(file["name"], "dev");
    let names: Vec<&str> = file["members"].as_array().unwrap().iter().map(|m| m["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["leader", "builder", "validator", "reviewer"]);
    for m in file["members"].as_array().unwrap() {
        assert_eq!((m["base"].as_str(), m["model"].as_str()), (Some(""), Some("")), "left for the installing agent: {}", m["name"]);
        assert!(!m["role"].as_str().unwrap().trim().is_empty(), "{} has its role", m["name"]);
    }
    let with_base = |base: &str| {
        let mut members = file["members"].clone();
        for m in members.as_array_mut().unwrap() { m["base"] = json!(base); }
        json!({ "name": "dev-216", "description": file["description"], "members": members.to_string() })
    };
    for backend in crate::backends::Backend::NAMES {
        // On a fresh install the base is the backend's seeded default agent, named after it (measured in the #216 rig
        // with `codex` and `pi`). The shared test store's seed may have been edited by another row, so each backend
        // gets a definition of its own here.
        let base = format!("tg216-{backend}");
        registry_save(&json!({ "name": base, "backend": backend, "system": "x", "skills": "[]", "mcp": "[]" })).unwrap();
        teams_delete("dev-216").ok();
        teams_save(&with_base(&base)).unwrap_or_else(|e| panic!("{backend}: {e}"));
        let saved = team_get("dev-216").unwrap().unwrap();
        assert_eq!(saved.description, file["description"].as_str().unwrap(), "{backend}");
    }
    teams_delete("dev-216").ok();
    assert!(teams_save(&with_base("")).is_err(), "an empty base is refused");
}
