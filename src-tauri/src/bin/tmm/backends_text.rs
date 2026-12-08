//! What `tmm agent backends` and `--models` print, moved verbatim from tmm.rs (board #202: a move-only commit
//! that makes room in that file).
use serde_json::Value;

/// What `tmm agent list` prints after an agent's state: ` — <detail>`, and
/// for a detail that needs a person its remedy too (board #362 c).
/// What `tmm agent backends --models` prints (board #511 P3): one line per
/// backend — its list and its kind, or why it has none, then its baseline
/// default — in the words the reasons mean. An answer without a `kind` key is
/// an older server that knows only `models`.
pub(super) fn models_text(answers: &[Value]) -> String {
    let reason = |r: &str| -> &'static str {
        match r {
            "not_listed" => "nothing to list",
            "not_derivable" => "not derivable from its config",
            "unreadable" => "its config could not be read",
            "invalid" => "its config or list is invalid",
            "too_large" => "its config is larger than 1 MiB",
            "overflow" => "larger than the list budget",
            "cli_failed" => "its CLI gave no list",
            _ => "unknown reason",
        }
    };
    let mut out = String::new();
    for a in answers {
        let name = a.get("backend").and_then(|v| v.as_str()).unwrap_or("?");
        let ids = a.get("models").and_then(|v| v.as_array()).map(|v| v.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>());
        if a.get("kind").is_none() {
            let list = ids.map_or_else(|| "none".to_string(), |v| v.join(", "));
            out.push_str(&format!("{name:<7} models: {list} (an older server: kind and default unknown)\n"));
            continue;
        }
        let list = match (ids, a.get("kind").and_then(|v| v.as_str())) {
            (Some(v), Some(kind)) => {
                let cut = if a.get("complete").and_then(|v| v.as_bool()) == Some(false) { ", incomplete" } else { "" };
                format!("models ({kind}{cut}, {}): {}", v.len(), v.join(", "))
            }
            _ => format!("models: none ({})", reason(a.get("list_reason").and_then(|v| v.as_str()).unwrap_or(""))),
        };
        let default = match (a.get("default").and_then(|v| v.as_str()), a.get("default_reason").and_then(|v| v.as_str())) {
            (Some(id), _) => format!("default: {id}"),
            (None, Some(r)) => format!("default: unknown ({})", reason(r)),
            (None, None) => "default: none declared".to_string(),
        };
        out.push_str(&format!("{name:<7} {list} · {default}\n"));
    }
    out.push_str("Kind: authoritative = an id outside it is refused at save; suggestions = any id may be typed. \
                  Default = what a NEW agent with no model starts on, not a project's or a resumed session's.\n");
    out
}

/// What `tmm agent backends` prints (board #492): one line per backend, the
/// three facts in words, then the scope. A Test's answer is its own block,
/// with what the Test wrote.
pub(super) fn backends_text(r: &Value) -> String {
    use tmux_mobile::backends::readiness::reason_text;
    let s = |v: &Value, k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let reason = |v: &Value| v.get("reason").and_then(|x| x.as_str()).map(reason_text).unwrap_or("");
    let set_up = |u: &Value| {
        let via = s(u, "via");
        match s(u, "state").as_str() {
            "present" if s(u, "basis") == "cli" => format!("signed in per the CLI ({via})"),
            "present" => format!("present ({via})"),
            "missing" => {
                let names = u.get("missing").and_then(|m| m.as_array()).map(|a| a.iter().filter_map(|n| n.as_str()).collect::<Vec<_>>().join(" or ")).unwrap_or_default();
                if names.is_empty() { format!("missing ({})", reason(u)) } else { format!("missing {names} ({})", reason(u)) }
            }
            _ if via.is_empty() => format!("unknown ({})", reason(u)),
            _ => format!("unknown ({}; {via})", reason(u)),
        }
    };
    let answers = |a: &Value| match (s(a, "state").as_str(), s(a, "reason").as_str()) {
        ("yes", _) => format!("yes ({} models)", a.get("count").and_then(|c| c.as_u64()).unwrap_or(0)),
        ("no", _) => format!("no ({})", reason(a)),
        (_, "test_only") => "not tested".to_string(),
        _ => reason(a).to_string(),
    };
    let mut out = String::new();
    if let Some(t) = r.get("test") {
        out.push_str(&format!("{}  set up: {} · answers: {}\n", s(t, "name"), set_up(&t["set_up"]), answers(&t["answers"])));
        out.push_str("This Test ran kiro-cli whoami and its model list; both write kiro's own state (~/.local/share/kiro-cli).\n");
        if let Some(row) = t.get("row").filter(|row| row.get("state").is_some()) {
            out.push_str(&format!("Now: {}", state_line(row)));
        }
        return out;
    }
    let empty = Vec::new();
    // A server with #202's states: the summary, then one line per backend with its one next step.
    if let Some(sum) = r.get("summary") {
        out.push_str(&summary_line(sum));
        for b in r.get("backends").and_then(|v| v.as_array()).unwrap_or(&empty) {
            out.push_str(&state_line(b));
        }
        if let Some(why) = r.get("baseline").and_then(|v| v.as_str()) {
            out.push_str(&format!("The login-shell check could not run: {}.\n", reason_text(why)));
        }
        out.push_str("Scope: a NEW agent on each CLI's default provider and model. Ready means a stated basis: the CLI's own answer, a credential found, a Test, or an answer on this server.\n");
        return out;
    }
    // An older server: the three facts in words.
    for b in r.get("backends").and_then(|v| v.as_array()).unwrap_or(&empty) {
        let i = &b["installed"];
        let installed = match (s(i, "state").as_str(), i.get("version").and_then(|v| v.as_str())) {
            ("present", Some(v)) => format!("installed {v}"),
            ("present", None) => format!("installed, version unknown ({})", reason(i)),
            ("missing", _) => format!("{} not found on the managed PATH", s(b, "program")),
            // unknown, or a field this reply lacks: never said to be absent
            _ if reason(i).is_empty() => "install state unknown".to_string(),
            _ => format!("install state unknown ({})", reason(i)),
        };
        out.push_str(&format!("{:<7} {installed} · set up: {} · answers: {}\n", s(b, "name"), set_up(&b["set_up"]), answers(&b["answers"])));
    }
    if let Some(why) = r.get("baseline").and_then(|v| v.as_str()) {
        out.push_str(&format!("The login-shell check could not run: {}.\n", reason_text(why)));
    }
    out.push_str("Scope: a NEW agent on each CLI's default provider and model. Whether it can run a task is known at its first run.\n");
    out
}

fn st<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

fn names(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|n| n.as_str().map(String::from)).collect()).unwrap_or_default()
}

/// `{r} of {n} ready. Next: …. Not verified: ….` (board #202), from the server's own summary.
pub(super) fn summary_line(sum: &Value) -> String {
    let n = |k: &str| sum.get(k).and_then(Value::as_u64).unwrap_or(0);
    let mut line = format!("{} of {} ready.", n("ready"), n("total"));
    let steps: Vec<String> = sum
        .get("next")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|g| {
                    let who = names(&g["names"]).join(", ");
                    match st(g, "state") {
                        "sign_in" => format!("sign in to {who}"),
                        "set_key" => format!("set a key for {who}"),
                        "test" => format!("test {who}"),
                        "install" => format!("install {who}"),
                        "check" => format!("check again: {who}"),
                        other => format!("{other} {who}"),
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    if !steps.is_empty() {
        line.push_str(&format!(" Next: {}.", steps.join("; ")));
    }
    let unverified = names(&sum["unverified"]);
    if !unverified.is_empty() {
        line.push_str(&format!(" Not verified: {}.", unverified.join(", ")));
    }
    line.push('\n');
    line
}

/// One backend: `name  state  · installed <v> · <basis or the one next step>` (design §2.2).
pub(super) fn state_line(b: &Value) -> String {
    use tmux_mobile::backends::readiness::reason_text;
    let state = st(b, "state");
    let word = match state {
        "answered" | "ready" => "ready",
        "sign_in" => "sign in",
        "set_key" => "set key",
        other => other,
    };
    let i = &b["installed"];
    let installed = match (st(i, "state"), i.get("version").and_then(Value::as_str)) {
        ("present", Some(v)) => format!("installed {v}"),
        ("present", None) => "installed (version unknown)".to_string(),
        ("missing", _) if st(i, "reason") == "needs_zsh" => "needs zsh, which is not on the managed PATH".to_string(),
        ("missing", _) => "not on the managed PATH".to_string(),
        _ => "install state unknown".to_string(),
    };
    let basis = &b["basis"];
    let next = &b["next"];
    let at = |v: &Value| v.get("at").and_then(Value::as_i64).map(super::local_time).unwrap_or_default();
    let line = st(next, "line");
    let tail = match state {
        "answered" => format!("last answered {} by {}", at(basis), st(basis, "agent")),
        "ready" if st(basis, "kind") == "tested" => {
            let models = basis.get("models").and_then(Value::as_u64).map(|n| format!(", {n} models")).unwrap_or_default();
            format!("tested {}: signed in per the CLI ({}){models}", at(basis), st(basis, "via"))
        }
        "ready" if st(basis, "kind") == "cli" => format!("signed in per the CLI ({})", st(basis, "via")),
        // Board #207: the app's key reaches the launch.
        "ready" if st(basis, "kind") == "app" => format!("credential: set in the app ({})", st(basis, "via")),
        "ready" => format!("credential: {}", st(basis, "via")),
        "unverified" if st(basis, "code") == "app_beside_own" => format!("sign-in not verified ({}: {})", st(basis, "via"), reason_text("app_beside_own")),
        "unverified" => {
            let why = if st(basis, "via").is_empty() { reason_text(st(basis, "code")).to_string() } else { st(basis, "via").to_string() };
            format!("sign-in not verified ({why})")
        }
        "sign_in" => {
            let steps = if next.get("steps").is_some_and(|s| s.is_array()) { ", then follow its steps" } else { "" };
            let tested = if st(basis, "kind") == "tested" { format!("tested {}: not signed in · ", at(basis)) } else { String::new() };
            // Board #214: a key the app can take leads; the CLI's own sign-in stays beside it.
            match next.pointer("/app/cli").and_then(Value::as_str) {
                Some(set) => format!("{tested}run: {set}, or: {line}{steps}"),
                None => format!("{tested}run: {line}{steps}"),
            }
        }
        "set_key" => {
            let wanted: Vec<String> = next["steps"].as_array().map(|a| a.iter().filter_map(|s| s.get("name").and_then(Value::as_str).map(String::from)).collect()).unwrap_or_default();
            let shell = format!("add {} to the server's login shell startup file", wanted.join(" or "));
            match next.pointer("/app/cli").and_then(Value::as_str) {
                Some(set) => format!("run: {set} (or {shell})"),
                None => shell,
            }
        }
        "install" if line.is_empty() => "install zsh on the server".to_string(),
        "install" => {
            let inst = &next["install"];
            if inst.get("here") == Some(&Value::Bool(false)) {
                let m = &inst["measured"];
                format!("run: {line}   (measured on {} {} only; see {})", st(m, "os"), st(m, "arch"), st(inst, "url"))
            } else {
                format!("run: {line}")
            }
        }
        "test" => format!("run: tmm agent backends --test {}", st(b, "name")),
        "check" => format!("{}: run tmm agent backends again", reason_text(st(basis, "code"))),
        _ => String::new(),
    };
    format!("{:<7} {word:<10} · {installed} · {tail}\n", st(b, "name"))
}

/// `tmm agent backends --files <backend>` (board #202): what it reads, by path and presence, and the variable names,
/// set or not. Nothing is opened: every listed file may hold a secret.
pub(super) fn files_text(r: &Value, name: &str) -> Option<String> {
    let row = r.get("backends")?.as_array()?.iter().find(|b| st(b, "name") == name)?;
    let files = row.get("files")?.as_array()?;
    let mut out = format!("{name} reads (paths and names only; nothing is opened):\n");
    for f in files {
        let there = match f.get("present") { Some(Value::Bool(true)) => "present", Some(Value::Bool(false)) => "absent", _ => "could not be looked at" };
        out.push_str(&format!("  {:<40} {there:<22} may hold a secret\n", st(f, "path")));
    }
    for v in row.get("vars").and_then(Value::as_array).unwrap_or(&Vec::new()) {
        let set = match v.get("set") { Some(Value::Bool(true)) => "set", Some(Value::Bool(false)) => "not set", _ => "not known" };
        out.push_str(&format!("  {:<40} {set}\n", st(v, "name")));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};
    use std::collections::BTreeMap;
    use tmux_mobile::backends::readiness::next::{annotate, LastAnswer};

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

    /// Board #202: the half server's measured rows, decided by the server's own `next`, print the design's §2.2 lines.
    #[test]
    fn the_half_server_prints_one_next_step_per_backend() {
        let half = json!({ "scope": "default", "baseline": null, "backends": [
            row("kiro", missing(), up("unknown", Some("test_only"), None, "presence", &[])),
            row("claude", present("2.1.319"), up("missing", Some("not_signed_in"), None, "cli", &[])),
            // codex's measured shape since #208: no auth.json is not signed in (OPENAI_API_KEY is no credential).
            row("codex", present("0.166.0"), up("missing", Some("no_auth_json"), None, "presence", &[])),
            row("grok", missing(), up("missing", Some("no_auth"), None, "presence", &[])),
            row("omp", present("18.15.0"), up("unknown", Some("credential_store_unverified"), Some("no credential store"), "presence", &[])),
            row("kimi", missing(), up("unknown", Some("config_absent"), None, "presence", &[])),
            row("dsh", present("0.2.0-rc.2"), up("missing", Some("env_unset"), None, "presence", &["DEEPSEEK_API_KEY"])),
            row("pi", present("1.5.0"), up("unknown", Some("credential_store_unverified"), Some("no provider config"), "presence", &[])),
        ] });
        let t = super::backends_text(&annotate(half, &BTreeMap::new()));
        let lines: Vec<&str> = t.lines().collect();
        assert_eq!(lines[..9], [
            "0 of 8 ready. Next: sign in to claude, codex, omp, pi; set a key for dsh; install kiro, grok, kimi.",
            "kiro    install    · not on the managed PATH · run: curl -fsSL https://cli.kiro.dev/install | bash",
            "claude  sign in    · installed 2.1.319 · run: claude auth login",
            "codex   sign in    · installed 0.166.0 · run: codex login --device-auth",
            "grok    install    · not on the managed PATH · run: curl -fsSL https://x.ai/cli/install.sh | bash",
            "omp     sign in    · installed 18.15.0 · run: omp, then follow its steps",
            "kimi    install    · not on the managed PATH · run: curl -fsSL https://code.kimi.com/kimi-code/install.sh | bash",
            "dsh     set key    · installed 0.2.0-rc.2 · add DEEPSEEK_API_KEY to the server's login shell startup file",
            "pi      sign in    · installed 1.5.0 · run: pi, then follow its steps",
        ], "{t}");
        assert!(t.ends_with("an answer on this server.\n"), "{t}");
    }

    /// This host's measured rows (pi's last answer from this room): 4 of 8 ready, omp named as not verified.
    #[test]
    fn the_host_prints_its_basis_for_each_ready_backend() {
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
        let mut last = BTreeMap::new();
        last.insert("pi".to_string(), LastAnswer { at: 1_796_638_020, agent: "leader".into() });
        let t = super::backends_text(&annotate(host, &last));
        assert!(t.starts_with("4 of 8 ready. Next: test kiro; install grok, dsh. Not verified: omp.\n"), "{t}");
        for l in [
            "kiro    test       · installed 3.8.1 · run: tmm agent backends --test kiro\n",
            "claude  ready      · installed 2.1.319 · signed in per the CLI (other/first_party)\n",
            "codex   ready      · installed 0.166.0 · credential: env UST_API_KEY\n",
            "omp     unverified · installed 18.22.2 · sign-in not verified (credential store present)\n",
            "dsh     install    · not on the managed PATH · run: npm install -g --prefix ~/.local @deepseek-ai/dsh@latest\n",
        ] {
            assert!(t.contains(l), "{l}{t}");
        }
        let pi = t.lines().find(|l| l.starts_with("pi ")).unwrap();
        assert!(pi.starts_with("pi      ready      · installed 1.7.0 · last answered 20") && pi.ends_with(" by leader"), "{pi}");
    }

    /// Board #207: a key set in the app is said as such, and one beside the CLI's own sign-in as not verified.
    #[test]
    fn a_key_set_in_the_app_is_named_as_the_credential() {
        let mut dsh = row("dsh", present("0.2.0-rc.2"), up("present", None, Some("DEEPSEEK_API_KEY"), "app", &[]));
        dsh["state"] = json!("ready");
        dsh["basis"] = json!({ "kind": "app", "via": "DEEPSEEK_API_KEY" });
        let mut kiro = row("kiro", present("3.8.2"), up("unknown", Some("app_beside_own"), Some("kiro-cli sign-in (data.sqlite3)"), "app", &[]));
        kiro["state"] = json!("unverified");
        kiro["basis"] = json!({ "kind": "unverified", "via": "kiro-cli sign-in (data.sqlite3)", "code": "app_beside_own" });
        let t = super::backends_text(&json!({ "backends": [dsh, kiro], "summary": { "ready": 1, "total": 2, "unverified": ["kiro"], "next": [] } }));
        assert!(t.contains("dsh     ready      · installed 0.2.0-rc.2 · credential: set in the app (DEEPSEEK_API_KEY)\n"), "{t}");
        assert!(t.contains("kiro    unverified · installed 3.8.2 · sign-in not verified (kiro-cli sign-in (data.sqlite3): a key is set in the app, and the CLI's own sign-in beside it may be used first; which one it uses was not measured)\n"), "{t}");
    }

    /// Board #214 (d): where the app can take the key, the run line is `tmm agent backends set`, and the other way
    /// stays on the line (the shell file for dsh, kiro's own login).
    #[test]
    fn a_key_the_app_can_take_leads_the_line() {
        let mut dsh = row("dsh", present("0.2.0-rc.2"), up("missing", Some("env_unset"), None, "presence", &["DEEPSEEK_API_KEY"]));
        dsh["state"] = json!("set_key");
        dsh["basis"] = json!({ "kind": "env_missing", "names": ["DEEPSEEK_API_KEY"] });
        dsh["next"] = json!({ "action": "set_key", "line": null, "install": null, "steps": [{ "step": "add_to_login_shell", "name": "DEEPSEEK_API_KEY" }, { "step": "return" }],
            "app": { "names": ["DEEPSEEK_API_KEY"], "cli": "tmm agent backends set dsh DEEPSEEK_API_KEY" } });
        let mut kiro = row("kiro", present("3.8.2"), up("unknown", Some("test_only"), None, "presence", &[]));
        kiro["state"] = json!("sign_in");
        kiro["basis"] = json!({ "kind": "signed_out", "code": "not_signed_in" });
        kiro["next"] = json!({ "action": "sign_in", "line": "kiro-cli login --use-device-flow", "steps": null, "install": null,
            "app": { "names": ["KIRO_API_KEY"], "cli": "tmm agent backends set kiro KIRO_API_KEY" } });
        let t = super::backends_text(&json!({ "backends": [dsh, kiro], "summary": { "ready": 0, "total": 2, "unverified": [], "next": [] } }));
        assert!(t.contains("dsh     set key    · installed 0.2.0-rc.2 · run: tmm agent backends set dsh DEEPSEEK_API_KEY (or add DEEPSEEK_API_KEY to the server's login shell startup file)\n"), "{t}");
        assert!(t.contains("kiro    sign in    · installed 3.8.2 · run: tmm agent backends set kiro KIRO_API_KEY, or: kiro-cli login --use-device-flow\n"), "{t}");
    }

    /// A check that could not run says so, a line measured elsewhere says where, and an older server keeps its words.
    #[test]
    fn a_failed_check_a_line_measured_elsewhere_and_an_older_server() {
        let failed = json!({ "backends": [row("codex", json!({ "state": "unknown", "reason": "check_timeout" }), up("unknown", Some("check_timeout"), None, "presence", &[]))] });
        let t = super::backends_text(&annotate(failed, &BTreeMap::new()));
        assert!(t.starts_with("0 of 1 ready. Next: check again: codex.\ncodex   check      · install state unknown · the check did not answer in time"), "{t}");
        let elsewhere = json!({ "name": "grok", "state": "install", "installed": missing(), "basis": { "kind": "reason", "code": "not_found" },
            "next": { "action": "install", "line": "curl -fsSL https://x.ai/cli/install.sh | bash", "steps": null,
                "install": { "dir": null, "url": "https://x.ai/cli/install.sh", "here": false, "measured": { "os": "linux", "arch": "x86_64", "distro": "debian trixie", "date": "2026-12-07", "version": "1.0.104" } } } });
        assert_eq!(super::state_line(&elsewhere), "grok    install    · not on the managed PATH · run: curl -fsSL https://x.ai/cli/install.sh | bash   (measured on linux x86_64 only; see https://x.ai/cli/install.sh)\n");
        let older = json!({ "backends": [row("codex", present("0.166.0"), up("present", None, Some("auth.json"), "presence", &[]))] });
        assert!(super::backends_text(&older).starts_with("codex   installed 0.166.0 · set up: present (auth.json)"), "no summary: the three facts as before");
    }

    /// `--files`: paths and presence, every file marked as one that may hold a secret, and names set or not.
    #[test]
    fn files_lists_paths_and_names_only() {
        let r = json!({ "backends": [{ "name": "codex", "files": [
            { "path": "~/.codex/config.toml", "present": true, "may_hold_secret": true },
            { "path": "~/.codex/auth.json", "present": false, "may_hold_secret": true } ],
            "vars": [{ "name": "UST_API_KEY", "set": false }] }] });
        let t = super::files_text(&r, "codex").unwrap();
        assert_eq!(t, "codex reads (paths and names only; nothing is opened):\n  ~/.codex/config.toml                     present                may hold a secret\n  ~/.codex/auth.json                       absent                 may hold a secret\n  UST_API_KEY                              not set\n");
        assert_eq!(super::files_text(&r, "pi"), None);
    }
}
