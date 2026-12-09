//! `tmm teams`' own logic, kept in the library so the CLI binary stays a thin caller (board #155:
//! tmm.rs is over the size limit). Moved here from tmm.rs unchanged: `teams_text`. New: the
//! one-field write `tmm teams set` and the whole-definition `tmm teams save`'s request.
use serde_json::{json, Value};

/// The one field a `tmm teams set` changes (board #155): an agent never re-sends what it did
/// not mean to change, so it cannot write back a member model or a description it read earlier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TeamSet {
    Description(String),
    /// A member, by its name (its identity in a definition), and only the fields given.
    Member { name: String, role: Option<String>, model: Option<String>, effort: Option<String> },
}

/// `tmm teams set <team> --description <text>` or `--member <name> [--role R] [--model M]
/// [--effort E]`: exactly one of the two, and a member change names at least one field.
pub fn parse_set(description: Option<String>, member: Option<String>, role: Option<String>, model: Option<String>, effort: Option<String>) -> Result<TeamSet, String> {
    match (description, member) {
        (Some(d), None) if role.is_none() && model.is_none() && effort.is_none() => Ok(TeamSet::Description(d)),
        (None, Some(name)) if !name.trim().is_empty() && (role.is_some() || model.is_some() || effort.is_some()) =>
            Ok(TeamSet::Member { name: name.trim().to_string(), role, model, effort }),
        (None, Some(_)) => Err("teams set --member <name> needs --role, --model or --effort".into()),
        _ => Err("teams set needs ONE of --description <text> or --member <name> [--role R] [--model M] [--effort E]".into()),
    }
}

fn members_of(team: &Value) -> Result<Vec<Value>, String> {
    serde_json::from_str(team.get("members").and_then(Value::as_str).unwrap_or("[]")).map_err(|e| format!("its members are not readable: {e}"))
}

/// Where a member keeps a field: `role` on the member; `model`/`effort` on the member for a
/// custom agent (an override of its base), in its inline `agent` for a bare one; a sub-team
/// member has neither.
fn slot<'a>(m: &'a mut Value, field: &str) -> Result<&'a mut Value, String> {
    let s = |m: &Value, k: &str| m.get(k).and_then(Value::as_str).unwrap_or("").trim().to_string();
    if field == "role" { return Ok(&mut m[field]); }
    if !s(m, "team").is_empty() { return Err(format!("member '{}' is a sub-team: it has no {field}", s(m, "name"))); }
    if s(m, "base").is_empty() && m.get("agent").is_some_and(Value::is_object) { return Ok(&mut m["agent"][field]); }
    Ok(&mut m[field])
}

fn fields(set: &TeamSet) -> Vec<(&'static str, &String)> {
    match set {
        TeamSet::Description(_) => vec![],
        TeamSet::Member { role, model, effort, .. } => [("role", role), ("model", model), ("effort", effort)].into_iter().filter_map(|(k, v)| v.as_ref().map(|v| (k, v))).collect(),
    }
}

/// The value(s) the change sets, as `team` (a listed row) holds them: the description, or the
/// named member's fields that the change sets. The re-apply after a refusal compares these.
pub fn current_of(team: &Value, set: &TeamSet) -> Result<Value, String> {
    match set {
        TeamSet::Description(_) => Ok(team.get("description").cloned().unwrap_or(json!(""))),
        TeamSet::Member { name, .. } => {
            let mut members = members_of(team)?;
            let m = members.iter_mut().find(|m| m.get("name").and_then(Value::as_str).map(str::trim) == Some(name)).ok_or_else(|| format!("team has no member '{name}'"))?;
            let mut now = serde_json::Map::new();
            for (k, _) in fields(set) { now.insert(k.into(), slot(m, k)?.clone()); }
            Ok(Value::Object(now))
        }
    }
}

/// The definition to save: `team` (a listed row) with the one change, on `team`'s rev as base.
pub fn applied(team: &Value, set: &TeamSet) -> Result<Value, String> {
    let name = team.get("name").cloned().unwrap_or(Value::Null);
    let mut def = json!({ "name": name, "description": team.get("description").cloned().unwrap_or(json!("")), "members": team.get("members").cloned().unwrap_or(json!("[]")), "base": team.get("rev").cloned().unwrap_or(Value::Null) });
    match set {
        TeamSet::Description(d) => def["description"] = json!(d),
        TeamSet::Member { name, .. } => {
            let mut members = members_of(team)?;
            let m = members.iter_mut().find(|m| m.get("name").and_then(Value::as_str).map(str::trim) == Some(name)).ok_or_else(|| format!("team has no member '{name}'"))?;
            for (k, v) in fields(set) { *slot(m, k)? = json!(v); }
            def["members"] = json!(serde_json::to_string(&members).map_err(|e| e.to_string())?);
        }
    }
    Ok(def)
}

/// After a save refused as stale (the team's rev moved since `first` was read): re-apply ONCE on
/// `now` only if the field being set is the same in both reads, so the other change was
/// elsewhere and nothing is lost; if THAT field changed underneath, refuse with its value now,
/// and the agent decides (the leader's ruling on board #155, condition 2).
pub fn after_stale(first: &Value, now: &Value, set: &TeamSet) -> Result<Value, String> {
    let (was, is) = (current_of(first, set)?, current_of(now, set)?);
    if was != is {
        return Err(format!("not saved: the field you are setting changed since you read it, from {was} to {is}; nothing was written — read it (tmm teams list) and decide"));
    }
    applied(now, set)
}

/// `tmm teams save`'s inputs, (name, members JSON, description), from its flags: `--name` and `--def`
/// (`--description` optional), or `--file <team.json>` (board #232): a team file read by tmm itself, its
/// `name`, `description` and `members` (the format of assets/teams/dev.json), `--name` overriding the
/// file's. `--file` with `--def` or `--description` is refused: one source for each field.
pub fn save_inputs(name: Option<String>, def: Option<String>, description: Option<String>, file: Option<String>) -> Result<(String, String, Option<String>), String> {
    let Some(path) = file else {
        let name = name.ok_or("teams save needs --name <team> --def '<members json>' (or --file <team.json>)")?;
        let def = def.ok_or("teams save needs --def '<members json>' (an array of {name, base, role} / {name, role, agent})")?;
        serde_json::from_str::<Value>(&def).map_err(|_| "--def must be valid JSON".to_string())?;
        return Ok((name, def, description));
    };
    if def.is_some() || description.is_some() {
        return Err("--file gives the members and the description: do not add --def or --description".into());
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("cannot read {path}: {e}"))?;
    let team: Value = serde_json::from_str(&text).map_err(|e| format!("{path} is not a team file (JSON): {e}"))?;
    let members = team.get("members").filter(|m| m.is_array()).ok_or(format!("{path}: \"members\" must be a list of members"))?;
    let name = name.or_else(|| team.get("name").and_then(Value::as_str).map(str::to_string)).ok_or(format!("{path} names no team: give --name"))?;
    Ok((name, members.to_string(), team.get("description").and_then(Value::as_str).map(str::to_string)))
}

/// `tmm teams save`'s request: an omitted `--description` is absent (the server keeps the stored
/// one: before #155 it was sent as "" and wiped it), an explicit empty one clears; `--base` is
/// the rev the definition was read at (`tmm teams list`), needed to overwrite an existing team.
pub fn save_def(name: &str, members: &str, description: Option<String>, base: Option<String>) -> Value {
    let mut def = json!({ "name": name, "members": members });
    if let Some(d) = description { def["description"] = json!(d); }
    if let Some(b) = base { def["base"] = json!(b); }
    def
}

/// What plain-text `tmm teams list` prints: one line per team, and under a
/// team its availability makes unstartable, the member and the reason in the
/// words `tmm spawn --team` refuses with (board #15).
pub fn teams_text(r: &Value) -> String {
    use crate::backends::readiness::unusable_text;
    let mut out = String::new();
    let empty = Vec::new();
    for t in r.get("teams").and_then(|v| v.as_array()).unwrap_or(&empty) {
        let s = |k: &str| t.get(k).and_then(|v| v.as_str()).unwrap_or("");
        let members: Vec<serde_json::Value> = serde_json::from_str(s("members")).unwrap_or_default();
        let names: Vec<String> = members
            .iter()
            .map(|m| {
                let n = m.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let base = m.get("base").and_then(|v| v.as_str()).unwrap_or("");
                let model = m.get("model").and_then(|v| v.as_str()).unwrap_or("");
                let sub = m.get("team").and_then(|v| v.as_str()).unwrap_or("");
                if !sub.is_empty() { return format!("+{sub}"); }
                match (base.is_empty(), model.is_empty()) {
                    (true, _) => n.to_string(),
                    (false, true) => format!("{n}←{base}"),
                    (false, false) => format!("{n}←{base}({model})"),
                }
            })
            .collect();
        // Board #155: the rev a `tmm teams save --base` or an editor's save names; an older server has none.
        let rev = if s("rev").is_empty() { String::new() } else { format!(" rev {}", s("rev")) };
        out.push_str(&format!("{} — {} [{}]{rev}\n", s("name"), s("description"), names.join(", ")));
        let av = t.get("availability").cloned().unwrap_or(Value::Null);
        if av.get("state").and_then(|v| v.as_str()) == Some("unavailable") {
            let m = |k: &str| av.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
            out.push_str(&format!("  unavailable: member '{}' runs on {}, which is {}\n", m("member"), m("backend"), unusable_text(&av)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Board #232 (232-1 (A)): `tmm teams save --file` reads a team file itself (its name, description and
    /// members, the format of assets/teams/dev.json), so the install guide needs no Node to read one.
    #[test]
    fn a_team_file_gives_the_name_description_and_members() {
        let dir = crate::config::test_scratch("tmm-232-teamfile");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("dev.json");
        std::fs::write(&file, r#"{"name":"dev","description":"Four agents.\nTwo lines.","members":[{"name":"leader","base":"pi","role":"Leads."}]}"#).unwrap();
        let path = Some(file.display().to_string());
        let (name, members, description) = save_inputs(None, None, None, path.clone()).unwrap();
        assert_eq!((name.as_str(), description.as_deref()), ("dev", Some("Four agents.\nTwo lines.")));
        assert_eq!(serde_json::from_str::<Value>(&members).unwrap(), json!([{"name":"leader","base":"pi","role":"Leads."}]));
        assert_eq!(save_inputs(Some("team2".into()), None, None, path.clone()).unwrap().0, "team2", "--name wins over the file's name");
        let both = save_inputs(Some("dev".into()), Some("[]".into()), None, path.clone()).unwrap_err();
        assert!(both.contains("--file") && both.contains("--def"), "{both}");
        assert!(save_inputs(None, None, Some("x".into()), path).unwrap_err().contains("--description"));
        std::fs::write(&file, r#"{"name":"dev","members":"not a list"}"#).unwrap();
        assert!(save_inputs(None, None, None, Some(file.display().to_string())).unwrap_err().contains("members"));
        std::fs::write(&file, "{ not json").unwrap();
        assert!(save_inputs(None, None, None, Some(file.display().to_string())).unwrap_err().contains("not a team file"));
        assert!(save_inputs(None, None, None, Some(dir.join("none.json").display().to_string())).unwrap_err().contains("cannot read"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The flags as before: --name and --def, --def valid JSON, --description optional.
    #[test]
    fn without_a_file_the_flags_are_as_before() {
        assert_eq!(save_inputs(Some("t".into()), Some("[]".into()), Some("d".into()), None).unwrap(), ("t".to_string(), "[]".to_string(), Some("d".to_string())));
        assert_eq!(save_inputs(None, Some("[]".into()), None, None).unwrap_err(), "teams save needs --name <team> --def '<members json>' (or --file <team.json>)");
        assert!(save_inputs(Some("t".into()), None, None, None).unwrap_err().starts_with("teams save needs --def"));
        assert_eq!(save_inputs(Some("t".into()), Some("{".into()), None, None).unwrap_err(), "--def must be valid JSON");
    }

    /// Board #15: plain-text `tmm teams list` says a team is unavailable, with
    /// the member and the reason words its JSON carries and `tmm spawn --team`
    /// prints; available and unknown add nothing.
    #[test]
    fn teams_list_says_which_member_makes_a_team_unavailable() {
        let r = serde_json::json!({ "teams": [
            { "name": "squad", "description": "S", "members": r#"[{"name":"b","base":"builder"},{"name":"s","base":"scout"}]"#,
              "availability": { "state": "unavailable", "member": "s", "backend": "grok", "reason": "not_found", "missing": [] } },
            { "name": "deep", "description": "D", "members": r#"[{"name":"d"}]"#,
              "availability": { "state": "unavailable", "member": "d", "backend": "dsh", "reason": "env_unset", "missing": ["DEEPSEEK_API_KEY"] } },
            { "name": "ok", "description": "O", "members": r#"[{"name":"b","base":"builder","model":"m"}]"#, "availability": { "state": "available" } },
            { "name": "old", "description": "X", "members": "[]" },
            { "name": "revd", "description": "R", "members": "[]", "rev": "0123456789abcdef" },
        ] });
        assert_eq!(teams_text(&r), "\
squad — S [b←builder, s←scout]
  unavailable: member 's' runs on grok, which is not on the managed PATH
deep — D [d]
  unavailable: member 'd' runs on dsh, which is missing DEEPSEEK_API_KEY (not set in the login shell's environment)
ok — O [b←builder(m)]
old — X []
revd — R [] rev 0123456789abcdef
");
    }

    fn team() -> Value {
        json!({ "name": "t", "description": "D1", "rev": "r1", "members": json!([
            { "name": "c", "base": "builder", "role": "build", "model": "m1" },
            { "name": "b", "role": "bare", "agent": { "name": "", "backend": "kiro", "model": "k1", "effort": "" } },
            { "team": "review", "name": "sub", "role": "reviews" },
        ]).to_string() })
    }
    fn member(def: &Value, name: &str) -> Value {
        serde_json::from_str::<Vec<Value>>(def["members"].as_str().unwrap()).unwrap().into_iter().find(|m| m["name"] == name).unwrap()
    }
    fn flags(pairs: &[(&str, &str)]) -> Result<TeamSet, String> {
        let f = |k: &str| pairs.iter().find(|(f, _)| *f == k).map(|(_, v)| v.to_string());
        parse_set(f("description"), f("member"), f("role"), f("model"), f("effort"))
    }

    /// Board #155: ONE verb, two forms, and nothing else: a description, or one member's fields.
    #[test]
    fn teams_set_takes_a_description_or_one_members_fields() {
        assert_eq!(flags(&[("description", "new rules")]), Ok(TeamSet::Description("new rules".into())));
        assert_eq!(flags(&[("description", "")]), Ok(TeamSet::Description(String::new())), "an explicit empty text clears");
        assert_eq!(flags(&[("member", "c"), ("model", "m2")]), Ok(TeamSet::Member { name: "c".into(), role: None, model: Some("m2".into()), effort: None }));
        for bad in [&[][..], &[("description", "x"), ("member", "c")][..], &[("member", "c")][..], &[("description", "x"), ("role", "r")][..]] {
            assert!(flags(bad).is_err(), "{bad:?}");
        }
    }

    /// The saved definition is the read one with ONE change, on the read's rev: a custom member's
    /// model is its override, a bare member's is its inline agent's, a sub-team has no model.
    #[test]
    fn teams_set_changes_one_field_on_the_read_rev() {
        let t = team();
        let d = applied(&t, &TeamSet::Description("D2".into())).unwrap();
        assert_eq!((d["description"].as_str(), d["base"].as_str(), d["members"].clone()), (Some("D2"), Some("r1"), t["members"].clone()), "members untouched");
        let set = |name: &str, model: &str| TeamSet::Member { name: name.into(), role: None, model: Some(model.into()), effort: None };
        let c = applied(&t, &set("c", "m2")).unwrap();
        assert_eq!((c["description"].as_str(), member(&c, "c")["model"].as_str(), member(&c, "c")["role"].as_str()), (Some("D1"), Some("m2"), Some("build")));
        assert_eq!(member(&c, "b"), member(&applied(&t, &TeamSet::Description("D1".into())).unwrap(), "b"), "another member untouched");
        let b = applied(&t, &set("b", "k2")).unwrap();
        assert_eq!((member(&b, "b")["agent"]["model"].as_str(), member(&b, "b").get("model")), (Some("k2"), None));
        assert!(applied(&t, &set("sub", "x")).unwrap_err().contains("sub-team"));
        assert!(applied(&t, &set("nobody", "x")).unwrap_err().contains("no member 'nobody'"));
        let r = applied(&t, &TeamSet::Member { name: "sub".into(), role: Some("leads".into()), model: None, effort: None }).unwrap();
        assert_eq!(member(&r, "sub")["role"], "leads");
    }

    /// Condition 2: after a stale refusal the change is re-applied once on the newer read ONLY
    /// when the field it sets did not itself change; otherwise it refuses, saying the value now.
    #[test]
    fn teams_set_re_applies_only_over_a_change_elsewhere() {
        let first = team();
        let mut elsewhere = team();
        elsewhere["description"] = json!("D9"); // someone changed the description
        elsewhere["rev"] = json!("r2");
        let model = TeamSet::Member { name: "c".into(), role: None, model: Some("m2".into()), effort: None };
        let again = after_stale(&first, &elsewhere, &model).unwrap();
        assert_eq!((again["base"].as_str(), again["description"].as_str(), member(&again, "c")["model"].as_str()), (Some("r2"), Some("D9"), Some("m2")), "their description kept, my model set");
        let e = after_stale(&first, &elsewhere, &TeamSet::Description("D2".into())).unwrap_err();
        assert!(e.contains("changed since you read it") && e.contains("D9"), "{e}");
        let mut same_field = team();
        same_field["members"] = json!(json!([{ "name": "c", "base": "builder", "role": "build", "model": "m7" }]).to_string());
        let e = after_stale(&first, &same_field, &model).unwrap_err();
        assert!(e.contains("m7"), "the value now is printed: {e}");
    }

    /// Board #155 condition 3: `tmm teams save` without --description sent "" and wiped it.
    #[test]
    fn teams_save_omits_an_unset_description_and_sends_its_base() {
        let d = save_def("t", "[]", None, Some("r1".into()));
        assert_eq!(d, json!({ "name": "t", "members": "[]", "base": "r1" }), "no description key: the server keeps the stored one");
        assert_eq!(save_def("t", "[]", Some(String::new()), None)["description"], "", "an explicit empty one clears");
    }
}
