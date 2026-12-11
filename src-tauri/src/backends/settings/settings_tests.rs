//! Board #207: the launch line, the recipe's revision and the envelope's revision.
use super::*;
use serde_json::json;

#[test]
fn a_launched_revision_is_credited_only_from_its_own_backend_and_plain_digits() {
    assert_eq!(launched_revision(None, "kiro"), Some(0), "no stamp: a launch the helper did not wrap, revision 0");
    assert_eq!(launched_revision(Some("kiro:3"), "kiro"), Some(3));
    // A codex started inside a kiro agent's tools inherits kiro's value: never codex's revision.
    assert_eq!(launched_revision(Some("kiro:3"), "codex"), None);
    for bad in ["?", "kiro:", "kiro:3a", "kiro:-1", "3", ":3", "kiro:99999999999999999999"] {
        assert_eq!(launched_revision(Some(bad), "kiro"), None, "{bad}");
    }
}

#[test]
fn a_recipe_carries_the_revision_only_while_it_is_above_zero_and_an_old_one_is_removed() {
    let r = json!({ "backend": "dsh", "cmd": "exec zsh -i", "settings_revision": 4 });
    assert_eq!(stamp(r.clone(), Some(5))["settings_revision"], 5);
    assert!(stamp(r.clone(), Some(0)).get("settings_revision").is_none(), "revision 0: the key goes");
    assert_eq!(stamp(r.clone(), None), r, "a backend with no settings: untouched");
}

#[test]
fn the_helper_wraps_the_program_and_keeps_command_or_exec_in_front() {
    let home = Path::new("/w/.tmm/agents/dev");
    let tmm = Path::new("/opt/app/tmm");
    assert_eq!(
        wrap_with("command kiro-cli chat --agent dev --trust-all-tools", "kiro", home, 3, tmm),
        "command /opt/app/tmm secret-exec kiro --rev 3 --home /w/.tmm/agents/dev -- kiro-cli chat --agent dev --trust-all-tools"
    );
    assert_eq!(wrap_with("exec zsh -i", "dsh", home, 1, tmm), "exec /opt/app/tmm secret-exec dsh --rev 1 --home /w/.tmm/agents/dev -- zsh -i");
    assert_eq!(
        wrap_with("command kiro-cli chat --agent 'a b'", "kiro", Path::new("/w x/.tmm/agents/a b"), 2, Path::new("/o p/tmm")),
        "command '/o p/tmm' secret-exec kiro --rev 2 --home '/w x/.tmm/agents/a b' -- kiro-cli chat --agent 'a b'"
    );
}

/// A resume dialect's assignment words stay in front of the helper (rig run1, P7: dsh's restart line
/// `TMM_DSH_SESSION=<id> exec zsh -i` was wrapped with the assignment after `--` and refused).
#[test]
fn a_resume_assignment_stays_in_front_of_the_helper() {
    let home = Path::new("/w/.tmm/agents/dsh");
    let tmm = Path::new("/t/tmm");
    assert_eq!(
        wrap_with("TMM_DSH_SESSION=session-1a2b exec zsh -i", "dsh", home, 2, tmm),
        "TMM_DSH_SESSION=session-1a2b exec /t/tmm secret-exec dsh --rev 2 --home /w/.tmm/agents/dsh -- zsh -i"
    );
    assert_eq!(
        wrap_with("TMM_DSH_SESSION='a b' X=1 exec zsh -i", "dsh", home, 2, tmm),
        "TMM_DSH_SESSION='a b' X=1 exec /t/tmm secret-exec dsh --rev 2 --home /w/.tmm/agents/dsh -- zsh -i"
    );
    assert_eq!(wrap_with("TMM_DSH_SESSION=recent exec zsh -i", "dsh", home, 1, tmm), "TMM_DSH_SESSION=recent exec /t/tmm secret-exec dsh --rev 1 --home /w/.tmm/agents/dsh -- zsh -i");
    // Not an assignment: an `=` inside a later word, or a leading word with no name.
    assert_eq!(wrap_with("command codex -c a=b", "codex", home, 1, tmm), "command /t/tmm secret-exec codex --rev 1 --home /w/.tmm/agents/dsh -- codex -c a=b");
    assert_eq!(wrap_with("=x exec zsh -i", "dsh", home, 1, tmm), "/t/tmm secret-exec dsh --rev 1 --home /w/.tmm/agents/dsh -- =x exec zsh -i");
}

/// Ruling 207-1 (3): a backend that never had a setting launches with today's line, byte for byte; so does
/// every backend that takes none, whatever its recipe says.
#[test]
fn revision_zero_and_a_backend_without_settings_keep_the_line_byte_for_byte() {
    let home = crate::config::test_scratch("settings-wrap-zero");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("launch.json"), json!({ "backend": "claude", "cmd": "x", "settings_revision": 3 }).to_string()).unwrap();
    assert_eq!(wrap("command claude --x", "claude", &home).unwrap(), "command claude --x", "claude takes no settings");
    assert_eq!(wrap("command codex --profile tmm-agent", "codex", &home).unwrap(), "command codex --profile tmm-agent", "nor codex (ruling 207-2)");
    assert_eq!(recipe_revision_in(&home).unwrap(), 3, "and its recipe is not touched");
    // A settings backend at revision 0: the line as it always was.
    assert_eq!(stamp(json!({ "cmd": "x", "settings_revision": 2 }), Some(0)).get("settings_revision"), None);
}

/// Ruling 207-3: every launch prepares at the CURRENT revision (the relaunch line `up` and the restore type
/// included), and a save between that stamp and the exec is refused by name; the next start succeeds.
#[test]
fn a_relaunch_starts_on_the_current_revision_and_a_save_in_flight_is_refused_then_the_next_start_works() {
    use crate::projects::backend_settings as bs;
    use crate::projects::store::SettingChange;
    let ws = crate::config::test_scratch("settings-prepare");
    let home = ws.join(".tmm/agents/dev");
    let bin = ws.join("bin");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(bin.join("zsh"), "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(bin.join("zsh"), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let set = |v: &str| {
        let rev = bs::revision("dsh").unwrap();
        bs::save("dsh", rev, "deepseek-official (built-in endpoint)", vec![SettingChange::Set { name: "DEEPSEEK_API_KEY".into(), value: v.into() }]).unwrap();
        rev + 1
    };
    let a = set("sk-SENTINEL-207-prep-A");
    // The recipe of an agent prepared before that save (an older revision, or none).
    std::fs::write(home.join("launch.json"), json!({ "backend": "dsh", "cmd": "exec zsh -i" }).to_string()).unwrap();
    let line = wrap("exec zsh -i", "dsh", &home).unwrap();
    assert!(line.contains(&format!(" secret-exec dsh --rev {a} --home ")), "{line}");
    assert_eq!(recipe_revision_in(&home).unwrap(), a, "the recipe is stamped at the current revision");
    let exec = |rev: i64| {
        let args: Vec<String> = ["dsh", "--rev", &rev.to_string(), "--home", &home.to_string_lossy(), "--", "zsh", "-i"].iter().map(|s| s.to_string()).collect();
        let env = |n: &str| match n {
            "PATH" => Some(bin.to_string_lossy().to_string()),
            "ZDOTDIR" => Some(home.join("zsh").to_string_lossy().to_string()),
            "DSH_HOME" => Some(home.join("dsh").to_string_lossy().to_string()),
            _ => None,
        };
        exec::prepare(&args, &env, &|b, r| bs::for_exec(b, r))
    };
    // A save lands between the stamp and the exec: refused by name, nothing given.
    let b = set("sk-SENTINEL-207-prep-B");
    let e = exec(a).unwrap_err();
    assert!(e.contains(&format!("revision {a}, now {b}")) && e.contains("restart it") && !e.contains("SENTINEL"), "{e}");
    // The next start prepares again, at B, and gets B.
    let line = wrap("exec zsh -i", "dsh", &home).unwrap();
    assert!(line.contains(&format!(" --rev {b} ")), "{line}");
    let l = exec(b).unwrap();
    assert_eq!(l.set[0], ("DEEPSEEK_API_KEY".to_string(), "sk-SENTINEL-207-prep-B".to_string()));
    assert_eq!(l.set[1], (REV_ENV.to_string(), format!("dsh:{b}")));
    // The same line again: the recipe is already current, so it is not rewritten.
    let ino = |p: &std::path::Path| { use std::os::unix::fs::MetadataExt; std::fs::metadata(p).unwrap().ino() };
    let before = ino(&home.join("launch.json"));
    wrap("exec zsh -i", "dsh", &home).unwrap();
    assert_eq!(ino(&home.join("launch.json")), before, "an atomic rewrite would be a new inode");
}

/// Ruling 207-1 (1), reviewer note 4: the notify helper copies `TMM_SETTINGS_REV` as the producing process had
/// it, plain `<backend>:<digits>` as is and anything else as `?`; unset, no field. Through /bin/sh, no tmux.
#[test]
fn the_notify_helper_stamps_the_producing_process_s_revision() {
    let root = crate::config::test_scratch("settings-rev-helper");
    let hub = crate::agent_notifications::AgentNotificationHub::load_at(root.clone());
    hub.ensure_helper().unwrap();
    let run = |rev: Option<&str>| {
        let mut cmd = std::process::Command::new("/bin/sh");
        cmd.arg("-c").arg(hub.helper_command("dsh")).env_clear().env("PATH", "/usr/bin:/bin").env("TMUX_PANE", "%0");
        if let Some(r) = rev {
            cmd.env(REV_ENV, r);
        }
        let mut child = cmd.stdin(std::process::Stdio::piped()).spawn().unwrap();
        use std::io::Write;
        child.stdin.take().unwrap().write_all(b"{\"hook_event_name\":\"Stop\"}\n").unwrap();
        assert!(child.wait().unwrap().success());
        let mut files: Vec<_> = std::fs::read_dir(root.join("inbox")).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
        files.sort();
        let last = files.pop().expect("an envelope");
        let v: Value = serde_json::from_slice(&std::fs::read(&last).unwrap()).unwrap();
        std::fs::remove_file(last).unwrap();
        v
    };
    assert!(run(None).get("settings_rev").is_none(), "unset: no field");
    assert_eq!(run(Some("dsh:7"))["settings_rev"], "dsh:7");
    assert_eq!(run(Some("kiro:2"))["settings_rev"], "kiro:2", "copied as is; the consumer compares the backend");
    for bad in ["7", "dsh:", "dsh:7x", "DSH:7", "dsh:7\"", "", "d$h:1"] {
        assert_eq!(run(Some(bad))["settings_rev"], "?", "{bad:?}");
    }
    let _ = std::fs::remove_dir_all(root);
}

/// §2b: an answer is kept per revision, so an old incarnation's late answer stays credited to the OLD
/// revision, never the new one; an unknown stamp is never credited.
#[test]
fn a_late_answer_of_the_old_incarnation_credits_the_old_revision() {
    use crate::projects::store::Store;
    let store = Store::open_memory().unwrap();
    let end = |ts: u64, rev: Option<i64>| {
        store.insert_dated_activity("s", "a", ts, "prompt", "go", "", "local", "", "").unwrap();
        let e = store.insert_dated_activity("s", "a", ts + 100, "notif", "completed", "", crate::projects::telemetry::OWES_REPLY, "", "").unwrap();
        assert_eq!(store.mark_answered_by("s", "a", e, "dsh", rev), Ok(true));
        store.hub_append_discharging("proj:s", &format!("r-{e}"), 1, "a", "[]", "msg", "done", e, "s", |_, _| Vec::new()).unwrap();
    };
    end(1_000_000, Some(2)); // B's first answer
    end(2_000_000, Some(1)); // A's late answer, after the save and B's start
    end(3_000_000, None); // an unknown stamp
    let rows = store.last_answers().unwrap();
    assert_eq!(rows, vec![
        ("dsh".to_string(), 1000, "a".to_string(), 2),
        ("dsh".to_string(), 2000, "a".to_string(), 1),
        ("dsh".to_string(), 3000, "a".to_string(), -1),
    ]);
    // What readiness counts at revision 2: B's own answer, not A's newer one.
    let at_two: Vec<_> = rows.iter().filter(|r| r.3 == 2).collect();
    assert_eq!(at_two.len(), 1);
    assert_eq!(at_two[0].1, 1000);
    // And the envelope's stamp decides the revision, not the backend it is read under.
    assert_eq!(launched_revision(Some("dsh:1"), "dsh"), Some(1));
}

/// Ruling 207-5: a kiro Test keeps its result only if the settings revision it started under is still the
/// revision when it ends, and a kept Test is read only under its own revision.
#[test]
fn a_test_across_a_save_keeps_nothing_and_a_kept_test_is_read_only_under_its_revision() {
    use crate::backends::readiness::next::{current_revision, identity, keep_test, kept_test};
    use crate::projects::backend_settings as bs;
    use crate::projects::store::SettingChange;
    let dir = crate::config::test_scratch("settings-kept-test");
    std::fs::create_dir_all(&dir).unwrap();
    let prog = dir.join("kiro-cli");
    std::fs::write(&prog, "#!/bin/sh\n").unwrap();
    let installed = json!({ "state": "present", "path": prog.to_string_lossy() });
    let signed_in = json!({ "state": "present", "basis": "cli", "via": "builder_id", "missing": [], "reason": null });
    let save = || {
        let rev = bs::revision("kiro").unwrap();
        bs::save("kiro", rev, "kiro (built-in)", vec![SettingChange::Set { name: "KIRO_API_KEY".into(), value: "sk-SENTINEL-207-kept".into() }]).unwrap();
    };
    let started = current_revision("kiro");
    save(); // a save lands while the Test runs
    keep_test("kiro", Some(&prog), identity(&prog), &signed_in, &json!({}), 1, started);
    assert!(kept_test("kiro", &installed).is_none(), "a Test across a save keeps nothing");
    keep_test("kiro", Some(&prog), identity(&prog), &signed_in, &json!({}), 2, current_revision("kiro"));
    assert_eq!(kept_test("kiro", &installed).map(|t| t.at), Some(2), "a Test under one revision is kept");
    save();
    assert!(kept_test("kiro", &installed).is_none(), "and read only under that revision");
}
