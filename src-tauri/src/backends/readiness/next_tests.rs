//! Board #202: THE state rule, one row per row of the design's table (§2.1), on the audit's MEASURED inputs (§2.2,
//! docs/exec-plans/2026-12-07-backends-setup.md) as literals. Expected values are the design's, written out.
use super::*;
use serde_json::json;

fn row(name: &str, installed: Value, set_up: Value) -> Value {
    json!({ "name": name, "program": name, "installed": installed, "set_up": set_up, "answers": { "state": "unknown", "count": null, "reason": "first_run" } })
}
fn present(v: &str) -> Value {
    json!({ "state": "present", "version": v, "path": "/usr/local/bin/x", "reason": null })
}
fn missing() -> Value {
    json!({ "state": "missing", "version": null, "path": null, "reason": "not_found" })
}
fn up(state: &str, reason: Option<&str>, via: Option<&str>, basis: &str, missing: &[&str]) -> Value {
    json!({ "state": state, "reason": reason, "via": via, "basis": basis, "missing": missing })
}
fn decided(mut r: Value, b: Backend, last: Option<&LastAnswer>) -> Value {
    annotate_row(&mut r, b, last);
    r
}
fn four(r: &Value) -> (String, bool, Value, String) {
    (r["state"].as_str().unwrap().to_string(), r["counted"].as_bool().unwrap(), r["basis"].clone(), r["next"]["action"].as_str().unwrap().to_string())
}
fn last(at: i64, agent: &str) -> LastAnswer {
    LastAnswer { at, agent: agent.into() }
}

/// Row 1: the check could not say whether it is installed (synthetic, labelled: readiness.rs's own reason code).
#[test]
fn row_1_a_check_that_could_not_run_is_check_refresh() {
    let r = decided(row("codex", json!({ "state": "unknown", "reason": "check_timeout" }), up("unknown", Some("check_timeout"), None, "presence", &[])), Backend::Codex, None);
    assert_eq!(four(&r), ("check".into(), false, json!({ "kind": "reason", "code": "check_timeout" }), "refresh".into()));
}

/// Row 2 (empty server, codex, measured): not installed comes before its missing key.
#[test]
fn row_2_not_installed_is_install_with_the_measured_line() {
    let r = decided(row("codex", missing(), up("missing", Some("env_unset"), None, "presence", &["OPENAI_API_KEY"])), Backend::Codex, None);
    assert_eq!(four(&r), ("install".into(), false, json!({ "kind": "reason", "code": "not_found" }), "install".into()));
    assert_eq!(r["next"]["line"], "curl -fsSL https://chatgpt.com/codex/install.sh | sh");
    assert_eq!(r["next"]["install"]["measured"], json!({ "os": "linux", "arch": "x86_64", "distro": "debian trixie", "date": "2026-12-07", "version": "0.174.0" }));
    // dsh without zsh: the program it needs is zsh, not dsh's own line.
    let z = decided(row("dsh", json!({ "state": "missing", "reason": "needs_zsh" }), up("missing", Some("env_unset"), None, "presence", &["DEEPSEEK_API_KEY"])), Backend::Dsh, None);
    assert_eq!((z["state"].as_str(), z["next"]["line"].clone(), z["next"]["steps"].clone()), (Some("install"), Value::Null, json!([{ "step": "install_zsh" }, { "step": "return" }])));
    // kiro not installed (half server) is install, so no Test is offered for it.
    let k = decided(row("kiro", missing(), up("unknown", Some("test_only"), None, "presence", &[])), Backend::Kiro, None);
    assert_eq!(k["state"], "install");
}

/// The install line says where it was measured; a server on another OS or arch gets no landing directory.
#[test]
fn an_install_line_names_its_directory_only_where_it_was_measured() {
    let linux = Measured { os: "linux", arch: "x86_64", distro: "", date: "", version: "" };
    let mac = Measured { os: "macos", arch: "aarch64", distro: "", date: "", version: "" };
    assert_eq!(measured_here(&linux), cfg!(all(target_os = "linux", target_arch = "x86_64")));
    assert!(!measured_here(&mac) || cfg!(all(target_os = "macos", target_arch = "aarch64")));
    let g = decided(row("grok", missing(), up("missing", Some("no_auth"), None, "presence", &[])), Backend::Grok, None);
    let here = g["next"]["install"]["here"].as_bool().unwrap();
    assert_eq!(g["next"]["install"]["dir"], if here { json!("~/.grok/bin") } else { Value::Null });
}

/// Row 3 (half server, measured): a definite negative. claude says signed out; codex has a login, so a missing
/// key is a sign-in too; dsh has none, so it is set_key. A current negative beats a past answer.
#[test]
fn row_3_a_definite_negative_is_sign_in_or_set_key_and_beats_a_past_answer() {
    let claude = row("claude", present("2.1.319"), up("missing", Some("not_signed_in"), None, "cli", &[]));
    let c = decided(claude.clone(), Backend::Claude, None);
    assert_eq!(four(&c), ("sign_in".into(), false, json!({ "kind": "signed_out", "code": "not_signed_in" }), "sign_in".into()));
    assert_eq!((c["next"]["line"].as_str(), c["next"]["steps"].clone()), (Some("claude auth login"), Value::Null));
    let old = last(1_796_638_020, "dev");
    assert_eq!(decided(claude, Backend::Claude, Some(&old))["state"], "sign_in", "a current negative beats any past success");
    let dsh = decided(row("dsh", present("0.2.0-rc.2"), up("missing", Some("env_unset"), None, "presence", &["DEEPSEEK_API_KEY"])), Backend::Dsh, None);
    assert_eq!(four(&dsh), ("set_key".into(), false, json!({ "kind": "env_missing", "names": ["DEEPSEEK_API_KEY"] }), "set_key".into()));
    assert_eq!(dsh["next"]["steps"], json!([{ "step": "add_to_login_shell", "name": "DEEPSEEK_API_KEY" }, { "step": "return" }]));
    assert_eq!(dsh["next"]["line"], Value::Null);
}

/// Row 4 (this host, pi, measured facts; its last answer from this room): answered, counted, dated.
#[test]
fn row_4_a_recorded_answer_is_answered_and_counted() {
    let r = decided(row("pi", present("1.7.0"), up("unknown", Some("credential_store_unverified"), Some("provider config present"), "presence", &[])), Backend::Pi, Some(&last(1_796_638_020, "leader")));
    assert_eq!(four(&r), ("answered".into(), true, json!({ "kind": "answered", "at": 1_796_638_020, "agent": "leader" }), "new_agent".into()));
}

/// Row 5 (this host, measured): signed in per the CLI, or a credential found.
#[test]
fn row_5_a_found_credential_or_the_clis_answer_is_ready() {
    let c = decided(row("claude", present("2.1.319"), up("present", None, Some("other/first_party"), "cli", &[])), Backend::Claude, None);
    assert_eq!(four(&c), ("ready".into(), true, json!({ "kind": "cli", "via": "other/first_party" }), "new_agent".into()));
    let x = decided(row("codex", present("0.166.0"), up("present", None, Some("env UST_API_KEY"), "presence", &[])), Backend::Codex, None);
    assert_eq!(four(&x), ("ready".into(), true, json!({ "kind": "credential", "via": "env UST_API_KEY" }), "new_agent".into()));
}

/// Row 6 (this host, kiro, measured): only a Test can tell.
#[test]
fn row_6_kiro_installed_is_test() {
    forget_tests();
    let r = decided(row("kiro", present("3.8.1"), up("unknown", Some("test_only"), None, "presence", &[])), Backend::Kiro, None);
    assert_eq!(four(&r), ("test".into(), false, json!({ "kind": "reason", "code": "test_only" }), "test".into()));
}

/// Row 7: the check could not decide the sign-in (a probe that timed out).
#[test]
fn row_7_a_sign_in_the_check_could_not_decide_is_check() {
    let r = decided(row("claude", present("2.1.319"), up("unknown", Some("cli_timeout"), None, "cli", &[])), Backend::Claude, None);
    assert_eq!(four(&r), ("check".into(), false, json!({ "kind": "reason", "code": "cli_timeout" }), "refresh".into()));
}

/// Row 8 (half server, measured): nothing to sign in with found; pi's sign-in is two human steps after its line.
#[test]
fn row_8_no_sign_in_found_is_sign_in_with_numbered_steps() {
    let pi = decided(row("pi", present("1.5.0"), up("unknown", Some("credential_store_unverified"), Some("no provider config"), "presence", &[])), Backend::Pi, None);
    assert_eq!(four(&pi), ("sign_in".into(), false, json!({ "kind": "none_found", "via": "no provider config" }), "sign_in".into()));
    assert_eq!(pi["next"]["line"], "pi");
    assert_eq!(pi["next"]["steps"], json!([{ "step": "run_line" }, { "step": "type", "text": "/login" }, { "step": "return" }]));
    let omp = decided(row("omp", present("18.15.0"), up("unknown", Some("credential_store_unverified"), Some("no credential store"), "presence", &[])), Backend::Omp, None);
    assert_eq!((omp["state"].as_str(), omp["next"]["steps"].clone()), (Some("sign_in"), json!([{ "step": "run_line" }, { "step": "follow_setup" }, { "step": "return" }])));
    let kimi = decided(row("kimi", present("2.5.1"), up("unknown", Some("config_absent"), None, "presence", &[])), Backend::Kimi, None);
    assert_eq!(four(&kimi), ("sign_in".into(), false, json!({ "kind": "none_found", "via": null }), "sign_in".into()));
}

/// Row 9 (this host, omp, measured): a store that nobody read is not verified, and not counted.
#[test]
fn row_9_a_store_nobody_read_is_unverified() {
    let r = decided(row("omp", present("18.22.2"), up("unknown", Some("credential_store_unverified"), Some("credential store present"), "presence", &[])), Backend::Omp, None);
    assert_eq!(four(&r), ("unverified".into(), false, json!({ "kind": "unverified", "via": "credential store present", "code": "credential_store_unverified" }), "new_agent".into()));
}

/// Board #208 (codex-cli 0.166.0, measured): on the built-in openai provider codex reads a key only from auth.json,
/// so a codex without one is NOT signed in, whatever OPENAI_API_KEY says: its one line is the device sign-in,
/// and no variable is offered.
#[test]
fn codex_without_auth_json_is_signed_out_with_its_one_sign_in_line() {
    let no_auth = row("codex", present("0.166.0"), up("missing", Some("no_auth_json"), None, "presence", &[]));
    let c = decided(no_auth.clone(), Backend::Codex, None);
    assert_eq!(four(&c), ("sign_in".into(), false, json!({ "kind": "signed_out", "code": "no_auth_json" }), "sign_in".into()));
    // A definite negative: it beats a past answer (review on d3fd2f84: as unknown it read Ready / New agent).
    assert_eq!(decided(no_auth, Backend::Codex, Some(&last(1_796_638_020, "dev")))["state"], "sign_in");
    assert_eq!(c["next"]["line"], "codex login --device-auth");
    assert_eq!(c["next"]["steps"], Value::Null, "one line, no new step code (ruling 208-1)");
    // A keyring store (cli_auth_credentials_store = keyring | auto) can hold a sign-in with no auth.json: not verified.
    let k = decided(row("codex", present("0.166.0"), up("unknown", Some("credential_store_unverified"), Some("keyring store"), "presence", &[])), Backend::Codex, None);
    assert_eq!(four(&k), ("unverified".into(), false, json!({ "kind": "unverified", "via": "keyring store", "code": "credential_store_unverified" }), "new_agent".into()));
    assert_eq!(Backend::Codex.setup().vars, &[] as &[&str], "OPENAI_API_KEY is not one of codex's variables");
    let ready = decided(row("codex", present("0.166.0"), up("present", None, Some("auth.json"), "presence", &[])), Backend::Codex, None);
    assert_eq!(four(&ready), ("ready".into(), true, json!({ "kind": "credential", "via": "auth.json" }), "new_agent".into()), "auth.json: ready as before");
}

/// Ruling 208-3, on the FINAL row from a real metadata failure: codex's auth.json a symlink loop (a stat error for
/// root too) is Can't check / Refresh, not counted, with or without a past answer; absence stays Sign in and a
/// keyring store Not verified: three distinct rows.
#[test]
fn codex_auth_json_that_cannot_be_looked_at_is_cant_check_even_after_an_answer() {
    use super::super::Need;
    let fact = |files: &dyn Fn(&std::path::Path)| {
        let d = crate::config::fresh_process_dir("tmm-208-codex-home");
        files(&d);
        match super::super::super::codex::set_up_need_in(&d) { Need::Found(s) => s.to_json(), other => panic!("{other:?}") }
    };
    let looped = fact(&|d| std::os::unix::fs::symlink(d.join("auth.json"), d.join("auth.json")).unwrap());
    let absent = fact(&|_| {});
    let keyring = fact(&|d| std::fs::write(d.join("config.toml"), "cli_auth_credentials_store = \"keyring\"\n").unwrap());
    let old = last(1_796_638_020, "dev");
    for prior in [None, Some(&old)] {
        let r = decided(row("codex", present("0.166.0"), looped.clone()), Backend::Codex, prior);
        assert_eq!(four(&r), ("check".into(), false, json!({ "kind": "reason", "code": "auth_unreadable" }), "refresh".into()), "past answer: {}", prior.is_some());
        assert_eq!(decided(row("codex", present("0.166.0"), absent.clone()), Backend::Codex, prior)["state"], "sign_in");
    }
    assert_eq!(decided(row("codex", present("0.166.0"), keyring.clone()), Backend::Codex, None)["state"], "unverified");
    assert_eq!(decided(row("codex", present("0.166.0"), keyring), Backend::Codex, Some(&old))["state"], "answered", "a keyring store is unverified, below a dated answer (§2.1 rows 4 > 9)");
}

/// The summary of the half server (§2.2): 0 of 8 ready, Next in the design's order.
#[test]
fn the_summary_counts_only_a_stated_basis_and_orders_the_next_steps() {
    forget_tests();
    let half = json!({ "backends": [
        row("kiro", missing(), up("unknown", Some("test_only"), None, "presence", &[])),
        row("claude", present("2.1.319"), up("missing", Some("not_signed_in"), None, "cli", &[])),
        row("codex", present("0.166.0"), up("missing", Some("no_auth_json"), None, "presence", &[])),
        row("grok", missing(), up("missing", Some("no_auth"), None, "presence", &[])),
        row("omp", present("18.15.0"), up("unknown", Some("credential_store_unverified"), Some("no credential store"), "presence", &[])),
        row("kimi", missing(), up("unknown", Some("config_absent"), None, "presence", &[])),
        row("dsh", present("0.2.0-rc.2"), up("missing", Some("env_unset"), None, "presence", &["DEEPSEEK_API_KEY"])),
        row("pi", present("1.5.0"), up("unknown", Some("credential_store_unverified"), Some("no provider config"), "presence", &[])),
    ] });
    let a = annotate(half, &BTreeMap::new());
    assert_eq!(a["summary"], json!({ "ready": 0, "total": 8, "unverified": [], "next": [
        { "state": "sign_in", "names": ["claude", "codex", "omp", "pi"] },
        { "state": "set_key", "names": ["dsh"] },
        { "state": "install", "names": ["kiro", "grok", "kimi"] },
    ] }));
    let host = json!({ "backends": [
        row("kiro", present("3.8.1"), up("unknown", Some("test_only"), None, "presence", &[])),
        row("claude", present("2.1.319"), up("present", None, Some("other/first_party"), "cli", &[])),
        row("codex", present("0.166.0"), up("present", None, Some("env UST_API_KEY"), "presence", &[])),
        row("grok", missing(), up("missing", Some("no_auth"), None, "presence", &[])),
        row("omp", present("18.22.2"), up("unknown", Some("credential_store_unverified"), Some("credential store present"), "presence", &[])),
        row("kimi", present("2.5.1"), up("present", None, Some("env UST_API_KEY"), "presence", &[])),
        row("dsh", missing(), up("missing", Some("env_unset"), None, "presence", &["DEEPSEEK_API_KEY"])),
        row("pi", present("1.7.0"), up("unknown", Some("credential_store_unverified"), Some("provider config present"), "presence", &[])),
    ] });
    let mut answers = BTreeMap::new();
    answers.insert("pi".to_string(), last(1_796_638_020, "leader"));
    let a = annotate(host, &answers);
    assert_eq!(a["summary"], json!({ "ready": 4, "total": 8, "unverified": ["omp"], "next": [
        { "state": "test", "names": ["kiro"] },
        { "state": "install", "names": ["grok", "dsh"] },
    ] }));
}

/// No value leaves: the files list carries a path and its presence, never content, and a variable its name.
#[test]
fn the_files_and_vars_carry_no_value() {
    const SENTINEL: &str = "SENTINEL-202-c0de";
    let home = super::super::super::codex::codex_user_home();
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("auth.json"), format!("{{\"token\":\"{SENTINEL}\"}}")).unwrap();
    let setup = Backend::Codex.setup();
    let files = files_json(&setup);
    assert!(!files.to_string().contains(SENTINEL), "{files}");
    let auth = files.as_array().unwrap().iter().find(|f| f["path"].as_str().unwrap().ends_with("auth.json")).unwrap();
    assert_eq!((auth["present"].clone(), auth["may_hold_secret"].clone()), (json!(true), json!(true)));
    let mut env = BTreeMap::new();
    env.insert("UST_API_KEY".to_string(), true);
    assert_eq!(vars_json(setup.vars, &["UST_API_KEY".into()], Some(&env)), json!([{ "name": "UST_API_KEY", "set": true }]));
    assert_eq!(vars_json(setup.vars, &["UST_API_KEY".into()], None), json!([{ "name": "UST_API_KEY", "set": null }]));
    let _ = std::fs::remove_file(home.join("auth.json"));
}

/// Every backend declares its setup in its own file; the declared files are all said to possibly hold a secret.
#[test]
fn every_backend_declares_its_setup() {
    for b in Backend::ALL {
        let s = b.setup();
        assert!(!s.install.line.is_empty() && !s.install.url.is_empty(), "{}", b.name());
        assert_eq!(s.install.measured.date, "2026-12-07", "{}", b.name());
        for f in files_json(&s).as_array().unwrap() {
            assert_eq!(f["may_hold_secret"], true, "{}", b.name());
        }
    }
    assert!(matches!(Backend::Dsh.setup().login, Login::None), "dsh signs in by a key");
    assert!(Backend::Pi.setup().install.line.contains("--prefix ~/.local") && Backend::Dsh.setup().install.line.contains("--prefix ~/.local"));
}

/// Ruling 202-3: the server keeps kiro's last Test, bound to the very program file it ran, so the next Refresh row
/// says what the Test found, dated. Another file at that path (the reviewer's two-stub control: A tested, B put in
/// its place before any Refresh), another path, not being installed, or a newer Test that decided nothing puts it
/// back to `test`; an unchanged program keeps it.
#[test]
fn a_kept_test_is_bound_to_the_program_it_ran() {
    forget_tests();
    let dir = crate::config::test_scratch("tmm-202-kept");
    std::fs::create_dir_all(&dir).unwrap();
    let prog = dir.join("kiro-cli");
    std::fs::write(&prog, "#!/bin/sh\n# stub A, signed in\n").unwrap();
    let at_path = |p: &Path| row("kiro", json!({ "state": "present", "version": "3.8.2", "path": p.display().to_string(), "reason": null }), up("unknown", Some("test_only"), None, "presence", &[]));
    let refresh = || at_path(&prog);
    assert_eq!(decided(refresh(), Backend::Kiro, None)["state"], "test", "no Test kept");
    // A Test of stub A: signed in per the CLI, 24 models.
    keep_test("kiro", Some(&prog), identity(&prog), &up("present", None, Some("builder_id"), "cli", &[]), &json!({ "state": "yes", "count": 24, "reason": null }), 1_796_640_000, Some(0));
    let r = decided(refresh(), Backend::Kiro, None);
    assert_eq!(four(&r), ("ready".into(), true, json!({ "kind": "tested", "at": 1_796_640_000, "signed_in": true, "via": "builder_id", "models": 24 }), "new_agent".into()));
    assert_eq!(decided(refresh(), Backend::Kiro, None)["state"], "ready", "an unchanged program keeps it");
    // Stub B in A's place (another file at the same path): A's result is not B's.
    std::fs::write(&prog, "#!/bin/sh\n# stub B, signed out, a different file\n").unwrap();
    assert_eq!(decided(refresh(), Backend::Kiro, None)["state"], "test", "replaced before the Refresh: forgotten");
    // A Test of the measured signed-out shape, then a row at ANOTHER path.
    keep_test("kiro", Some(&prog), identity(&prog), &up("missing", Some("not_signed_in"), None, "cli", &[]), &json!({ "state": "yes", "count": 1, "reason": null }), 1_796_640_100, Some(0));
    let r = decided(refresh(), Backend::Kiro, None);
    assert_eq!(four(&r), ("sign_in".into(), false, json!({ "kind": "tested", "at": 1_796_640_100, "signed_in": false, "code": "not_signed_in" }), "sign_in".into()));
    assert_eq!(r["next"]["line"], "kiro-cli login --use-device-flow");
    assert_eq!(decided(at_path(&dir.join("other-kiro-cli")), Backend::Kiro, None)["state"], "test", "another path: forgotten");
    // Not installed is install, whatever was kept.
    keep_test("kiro", Some(&prog), identity(&prog), &up("missing", Some("not_signed_in"), None, "cli", &[]), &json!({}), 3, Some(0));
    assert_eq!(decided(row("kiro", missing(), up("unknown", Some("test_only"), None, "presence", &[])), Backend::Kiro, None)["state"], "install");
    assert_eq!(decided(refresh(), Backend::Kiro, None)["state"], "test", "and the not-installed row forgot it");
    // A newer Test that decided nothing, or ran no program it could name, forgets the older one.
    keep_test("kiro", Some(&prog), identity(&prog), &up("present", None, Some("builder_id"), "cli", &[]), &json!({}), 4, Some(0));
    keep_test("kiro", Some(&prog), identity(&prog), &up("unknown", Some("cli_timeout"), None, "cli", &[]), &json!({}), 5, Some(0));
    assert_eq!(decided(refresh(), Backend::Kiro, None)["state"], "test");
    keep_test("kiro", Some(&prog), identity(&prog), &up("present", None, Some("builder_id"), "cli", &[]), &json!({}), 6, Some(0));
    keep_test("kiro", None, None, &up("present", None, Some("builder_id"), "cli", &[]), &json!({}), 7, Some(0));
    assert_eq!(decided(refresh(), Backend::Kiro, None)["state"], "test");
    // Replaced WHILE the Test ran (reviewer, b6a45f6c): the identity taken before the probe is A's, the file now
    // is B: nothing is kept, so A's answer is never B's.
    std::fs::write(&prog, "#!/bin/sh\n# stub A again\n").unwrap();
    let before_probe = identity(&prog);
    std::fs::write(&prog, "#!/bin/sh\n# stub B, written while A's whoami ran\n").unwrap();
    keep_test("kiro", Some(&prog), before_probe, &up("present", None, Some("builder_id"), "cli", &[]), &json!({}), 8, Some(0));
    assert_eq!(decided(refresh(), Backend::Kiro, None)["state"], "test", "replaced during the Test: nothing kept");
    // A program whose identity could not be read before the probe keeps nothing either.
    keep_test("kiro", Some(&prog), None, &up("present", None, Some("builder_id"), "cli", &[]), &json!({}), 9, Some(0));
    assert_eq!(decided(refresh(), Backend::Kiro, None)["state"], "test");
    forget_tests();
    let _ = std::fs::remove_dir_all(&dir);
}

/// The cache's lock is never held across a file-system call (reviewer, b6a45f6c): a reader that holds it while a
/// `stat` stalls would hold the timed-out Refresh's answer too. Pinned on the source, as the PATH pins are.
#[test]
fn the_kept_test_lock_is_never_held_across_a_stat() {
    let src = include_str!("next.rs");
    for f in ["pub fn keep_test(", "pub fn kept_test("] {
        let body = &src[src.find(f).unwrap()..];
        let body = &body[..body.find("\n}\n").unwrap()];
        let mut held = false;
        for line in body.lines() {
            if line.contains("KEPT.lock()") { held = true; }
            if held && line.contains("identity(") && !line.contains("e.identity") && !line.contains("identity: ") && !line.contains("Some((path, identity))") {
                panic!("{f}: a stat under the lock: {line}");
            }
            if line.trim() == "};" { held = false; }
        }
    }
}

/// Ruling 202-7 (validator's note 39, measured on b6a45f6c): a Refresh that could NOT look neither uses nor drops
/// the kept Test. Kept, then one timed-out Refresh (a `check` row), then a healthy Refresh of the same file: ready,
/// with the same dated basis. A file that cannot be stat'ed is the same: no use, no drop.
#[test]
fn a_check_that_could_not_look_neither_uses_nor_drops_the_kept_test() {
    forget_tests();
    let dir = crate::config::test_scratch("tmm-202-keep-timeout");
    std::fs::create_dir_all(&dir).unwrap();
    let prog = dir.join("kiro-cli");
    std::fs::write(&prog, "#!/bin/sh\n# signed in\n").unwrap();
    let healthy = || row("kiro", json!({ "state": "present", "version": "3.8.2", "path": prog.display().to_string(), "reason": null }), up("unknown", Some("test_only"), None, "presence", &[]));
    keep_test("kiro", Some(&prog), identity(&prog), &up("present", None, Some("builder_id"), "cli", &[]), &json!({ "state": "yes", "count": 1, "reason": null }), 1_796_650_561, Some(0));
    let basis = decided(healthy(), Backend::Kiro, None)["basis"].clone();
    assert_eq!(basis["kind"], "tested");
    let timed_out = decided(row("kiro", json!({ "state": "unknown", "reason": "check_timeout" }), up("unknown", Some("check_timeout"), None, "presence", &[])), Backend::Kiro, None);
    assert_eq!(timed_out["state"], "check", "the timed-out row is check");
    let again = decided(healthy(), Backend::Kiro, None);
    assert_eq!((again["state"].clone(), again["basis"].clone()), (json!("ready"), basis.clone()), "the healthy Refresh after it keeps the same dated basis");
    // The file cannot be looked at for a moment (its directory unreadable): no use, no drop.
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o000)).unwrap();
    let blind = decided(healthy(), Backend::Kiro, None)["state"].clone();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    // Not used while it could not look (a root run stats through 0o000, so it reads ready there).
    assert!(blind == "test" || unsafe { libc::geteuid() } == 0, "{blind}");
    assert_eq!(decided(healthy(), Backend::Kiro, None)["basis"], basis, "still kept after a stat that could not look");
    forget_tests();
    let _ = std::fs::remove_dir_all(&dir);
}

/// A Refresh that timed out still has the full row shape, with nothing looked at.
#[test]
fn a_row_no_check_reached_has_its_files_and_vars_unlooked() {
    let (files, vars) = unlooked(&Backend::Codex.setup());
    assert!(files.as_array().unwrap().iter().all(|f| f["present"].is_null() && f["may_hold_secret"] == true), "{files}");
    assert_eq!(vars, json!([]), "codex declares no variable of its own (#208); a custom provider's comes from its config");
}

/// Ruling 202-8, the first-setup order: a Refresh says kiro is missing, it is installed, a Test signs in. The Test's
/// own row is built from what that Test saw, so the stale 'missing' row neither drops nor uses the result: the Test's
/// row is ready, and the next Refresh of that file is still ready with the same dated basis.
#[test]
fn a_test_right_after_an_install_is_kept_and_the_next_refresh_agrees() {
    forget_tests();
    let dir = crate::config::test_scratch("tmm-202-first-setup");
    std::fs::create_dir_all(&dir).unwrap();
    let prog = dir.join("kiro-cli");
    let stale = decided(row("kiro", missing(), up("unknown", Some("test_only"), None, "presence", &[])), Backend::Kiro, None);
    assert_eq!(stale["state"], "install", "the Refresh before the install");
    std::fs::write(&prog, "#!/bin/sh\n# installed now, signed in\n").unwrap();
    keep_test("kiro", Some(&prog), identity(&prog), &up("present", None, Some("builder_id"), "cli", &[]), &json!({ "state": "yes", "count": 3, "reason": null }), 1_796_660_000, Some(0));
    let t = test_row(Backend::Kiro, &prog, Some(&stale), None, &|_| {});
    assert_eq!((t["state"].clone(), t["basis"]["kind"].clone(), t["installed"]["state"].clone()), (json!("ready"), json!("tested"), json!("present")), "{t}");
    let next = decided(row("kiro", json!({ "state": "present", "version": "3.8.2", "path": prog.display().to_string(), "reason": null }), up("unknown", Some("test_only"), None, "presence", &[])), Backend::Kiro, None);
    assert_eq!((next["state"].clone(), next["basis"].clone()), (json!("ready"), t["basis"].clone()), "the next Refresh agrees");
    forget_tests();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Board #214 (ruling 214-1 (1)): `next.app` names the key a person can set IN THE APP, from the row's settings
/// plan, only when a declared name is unset, the store was read and the plan does not withhold it. Expected
/// values are the declared names written out.
#[test]
fn the_step_names_a_key_the_app_can_take_only_while_it_is_unset_and_not_withheld() {
    let settings = |name: &str, set: bool, revision: Value, withheld: Value| json!({ "revision": revision, "names": [{ "name": name, "set": set, "bound_to": "x" }], "withheld": withheld, "beside": null });
    let with = |mut r: Value, s: Value| { r["settings"] = s; r };
    let dsh_row = || row("dsh", present("0.2.0-rc.2"), up("missing", Some("env_unset"), None, "presence", &["DEEPSEEK_API_KEY"]));
    // dsh, no key anywhere: set_key, the app can take it; today's steps unchanged (208-1: an older app shows them).
    let d = decided(with(dsh_row(), settings("DEEPSEEK_API_KEY", false, json!(3), Value::Null)), Backend::Dsh, None);
    assert_eq!(d["state"], "set_key");
    assert_eq!(d["next"]["app"], json!({ "names": ["DEEPSEEK_API_KEY"], "cli": "tmm agent backends set dsh DEEPSEEK_API_KEY" }));
    assert_eq!(d["next"]["steps"], json!([{ "step": "add_to_login_shell", "name": "DEEPSEEK_API_KEY" }, { "step": "return" }]));
    // Withheld (the person's DEEPSEEK_BASE_URL): only a key the app holds is withheld (plan::effective), so the
    // name is set and no app step is offered; the person's environment leads.
    let w = decided(with(dsh_row(), settings("DEEPSEEK_API_KEY", true, json!(3), json!({ "code": "env_base_url", "detail": "DEEPSEEK_BASE_URL" }))), Backend::Dsh, None);
    assert_eq!((w["state"].as_str(), w["next"]["app"].clone()), (Some("set_key"), Value::Null));
    // The store could not be read: nothing to offer.
    let u = decided(with(dsh_row(), json!({ "revision": null, "reason": "store_unreadable" })), Backend::Dsh, None);
    assert_eq!(u["next"]["app"], Value::Null);
    // No settings on the row (an older server's shape): null.
    assert_eq!(decided(dsh_row(), Backend::Dsh, None)["next"]["app"], Value::Null);

    // kiro signed out by its kept Test, no key in the app: sign_in, its login line kept, and the app's key offered.
    forget_tests();
    let dir = crate::config::test_scratch("tmm-214-kiro");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("kiro-cli");
    std::fs::write(&p, "#!/bin/sh\n").unwrap();
    let kiro = |set: bool| with(row("kiro", json!({ "state": "present", "version": "3.8.1", "path": p.to_str().unwrap(), "reason": null }), up("unknown", Some("test_only"), None, "presence", &[])), settings("KIRO_API_KEY", set, json!(0), Value::Null));
    keep_test("kiro", Some(&p), identity(&p), &json!({ "state": "missing", "reason": "not_signed_in" }), &json!({ "state": "unknown" }), 1_796_700_000, Some(0));
    let k = decided(kiro(false), Backend::Kiro, None);
    assert_eq!((k["state"].as_str(), k["next"]["line"].as_str()), (Some("sign_in"), Some("kiro-cli login --use-device-flow")));
    assert_eq!(k["next"]["app"], json!({ "names": ["KIRO_API_KEY"], "cli": "tmm agent backends set kiro KIRO_API_KEY" }));
    // The Test's own row (what the page shows right after Test) carries the plan too, so it equals the next Refresh
    // (found in the #214 frames: without it kiro's card showed only its login until a Refresh).
    let t = test_row(Backend::Kiro, &p, None, None, &|r| r["settings"] = settings("KIRO_API_KEY", false, json!(0), Value::Null));
    assert_eq!((t["state"].as_str(), t["next"]["app"].clone()), (Some("sign_in"), k["next"]["app"].clone()), "{t}");
    // kiro with its key SET and a Test that still says signed out: the key was refused, so not "set it here".
    let ks = decided(kiro(true), Backend::Kiro, None);
    assert_eq!((ks["state"].as_str(), ks["next"]["app"].clone()), (Some("sign_in"), Value::Null));
    forget_tests();

    // A backend that takes no settings never offers one (codex keeps its own sign-in).
    let c = decided(row("codex", present("0.174.0"), up("missing", Some("not_signed_in"), None, "cli", &[])), Backend::Codex, None);
    assert_eq!((c["state"].as_str(), c["next"]["app"].clone()), (Some("sign_in"), Value::Null));
}
