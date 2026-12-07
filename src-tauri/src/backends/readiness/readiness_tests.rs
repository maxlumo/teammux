//! readiness's tests, moved verbatim from readiness.rs (board #202: a move-only commit that makes room in that file).
    use super::*;

    /// Board #7: THE availability rule, over this host's rows of 2026-11-05
    /// (`tmm agent backends`). Only a DEFINITE missing greys: installed
    /// first, then set up; unknown and absent facts never do.
    #[test]
    fn an_agent_is_unavailable_only_on_a_definite_missing_fact() {
        let r = |installed: Value, set_up: Value| json!({ "name": "x", "installed": installed, "set_up": set_up, "answers": { "state": "unknown", "reason": "first_run" } });
        let grok = r(json!({ "state": "missing", "reason": "not_found" }), json!({ "state": "missing", "reason": "no_auth", "missing": [] }));
        assert_eq!(unavailable(&grok), Some(json!({ "reason": "not_found", "missing": [] })), "the CLI is the first fact");
        let dsh = r(json!({ "state": "missing", "reason": "needs_zsh" }), json!({ "state": "missing", "reason": "env_unset", "missing": ["DEEPSEEK_API_KEY"] }));
        assert_eq!(unavailable(&dsh), Some(json!({ "reason": "needs_zsh", "missing": [] })));
        let unset = r(json!({ "state": "present" }), json!({ "state": "missing", "reason": "env_unset", "missing": ["DEEPSEEK_API_KEY"] }));
        assert_eq!(unavailable(&unset), Some(json!({ "reason": "env_unset", "missing": ["DEEPSEEK_API_KEY"] })), "set up definitively missing");
        for (reason, state) in [("test_only", "unknown"), ("credential_store_unverified", "unknown"), ("config_absent", "unknown"), ("check_timeout", "unknown")] {
            let row = r(json!({ "state": "present" }), json!({ "state": state, "reason": reason, "missing": [] }));
            assert_eq!(unavailable(&row), None, "{reason}: unknown is not unavailable");
        }
        let timed_out = r(json!({ "state": "unknown", "reason": "check_timeout" }), json!({ "state": "unknown", "reason": "check_timeout", "missing": [] }));
        assert_eq!(unavailable(&timed_out), None, "a failed check greys nothing");
        assert_eq!(unavailable(&json!({ "name": "x" })), None, "absent facts grey nothing");
        assert_eq!(unavailable(&r(json!({ "state": "present" }), json!({ "state": "present" }))), None);
    }

    /// Board #7 round 2 (reviewer 08:57): `first` waits for the report an
    /// open page needs and never probes twice. With a report it answers at
    /// once and runs nothing; without one it runs (joins) the one Refresh.
    #[test]
    fn first_answers_from_the_report_or_runs_the_one_refresh() {
        let last = LastReport::default();
        let runs = std::cell::Cell::new(0);
        let found = json!({ "backends": [{ "name": "grok", "installed": { "state": "missing", "reason": "not_found" } }] });
        let run = || { runs.set(runs.get() + 1); last.remember(&found); found.clone() };
        let auto = std::sync::OnceLock::new();
        assert_eq!(first_with(&last, &auto, run), found, "no report yet: the Refresh's own answer");
        assert_eq!(runs.get(), 1);
        assert_eq!(first_with(&last, &std::sync::OnceLock::new(), || { runs.set(runs.get() + 1); json!({}) }), json!({ "checked": true }), "a report exists: answered at once");
        assert_eq!(runs.get(), 1, "and nothing probed");
    }

    /// Board #7 round 3 (reviewer 10:23 P2): the automatic check is ONE per
    /// process. After one that found nothing, a later page's `first` gets
    /// that same outcome and probes nothing; only an explicit Refresh (here,
    /// a remembered report) changes the answer.
    #[test]
    fn a_first_check_that_found_nothing_is_not_run_again_by_the_next_page() {
        let last = LastReport::default();
        let auto = std::sync::OnceLock::new();
        let runs = std::cell::Cell::new(0);
        let run = || { runs.set(runs.get() + 1); refresh_timed_out() };
        assert_eq!(first_with(&last, &auto, run), refresh_timed_out(), "the first page waits for the one check");
        assert_eq!(first_with(&last, &auto, run), refresh_timed_out(), "the next page gets that outcome");
        assert_eq!(runs.get(), 1, "and no second probe");
        last.remember(&json!({ "backends": [{ "name": "grok", "installed": { "state": "missing", "reason": "not_found" } }] }));
        assert_eq!(first_with(&last, &auto, run), json!({ "checked": true }), "a Refresh that found facts answers at once");
        assert_eq!(runs.get(), 1);
    }

    /// Board #7: the server keeps its last Refresh that FOUND something; one
    /// that found nothing (every fact not decided) keeps the one before.
    #[test]
    fn the_last_report_is_the_last_refresh_that_found_a_fact() {
        let found = |s: &str| json!({ "backends": [{ "name": "grok", "installed": { "state": s, "reason": null }, "set_up": { "state": "unknown", "reason": "first_run" } }], "baseline": null });
        let last = LastReport::default();
        assert!(!last.checked(), "nothing is known before the first Refresh");
        assert_eq!(last.unavailable("grok"), None, "no report greys nothing");
        last.remember(&refresh_timed_out());
        assert!(!last.checked(), "a Refresh that found nothing is not a report");
        last.remember(&found("missing"));
        assert!(last.checked());
        assert_eq!(last.unavailable("grok"), Some(json!({ "reason": null, "missing": [] })));
        last.remember(&refresh_timed_out());
        assert_eq!(last.unavailable("grok"), Some(json!({ "reason": null, "missing": [] })), "a timed-out Refresh keeps the last facts");
        last.remember(&json!({ "error": "check_failed" }));
        assert!(last.unavailable("grok").is_some(), "an error answer keeps them too");
        last.remember(&found("present"));
        assert_eq!(last.unavailable("grok"), None);
        assert_eq!(last.unavailable("nope"), None, "a backend the report does not name greys nothing");
    }

    /// Board #511: dsh's pane IS zsh, so dsh present without zsh on the
    /// managed PATH is not a usable install; every other backend is as found.
    #[test]
    fn dsh_without_zsh_on_the_managed_path_is_missing() {
        use std::os::unix::fs::PermissionsExt;
        let present = || Installed { state: State::Present, path: Some("/x/dsh".into()), version: Some("0.2.0".into()), reason: None };
        let empty = crate::config::fresh_process_dir("tmm-rdy-nozsh");
        let path = empty.to_string_lossy().to_string();
        let got = needs_programs(Backend::Dsh, present(), &path);
        assert_eq!((got.state, got.reason.as_deref()), (State::Missing, Some("needs_zsh")));
        assert_eq!(got.version.as_deref(), Some("0.2.0"), "what was found is kept");
        assert_eq!(needs_programs(Backend::Kiro, present(), &path), present(), "only dsh needs zsh");
        let with = crate::config::fresh_process_dir("tmm-rdy-zsh");
        let zsh = with.join("zsh");
        std::fs::write(&zsh, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&zsh, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(needs_programs(Backend::Dsh, present(), &with.to_string_lossy()), present());
        let missing = Installed { state: State::Missing, path: None, version: None, reason: Some("not_found".into()) };
        assert_eq!(needs_programs(Backend::Dsh, missing.clone(), &path), missing, "a missing dsh stays not_found");
    }

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn a_variable_name_is_validated_before_it_reaches_anything() {
        for ok in ["A", "_x", "KIMI_API_KEY", "a1_B2"] {
            assert!(env_name_ok(ok), "{ok}");
        }
        for bad in ["", "1A", "A-B", "A B", "$(touch X)", "a;b", "A=B", "Ä", &"A".repeat(129)] {
            assert!(!env_name_ok(bad), "{bad:?}");
        }
        assert_eq!(Need::env(s(&["$(touch X)"])), Need::Found(SetUp::unknown("invalid_env_name")));
        assert_eq!(Need::env(Vec::new()), Need::Found(SetUp::unknown("invalid_env_name")));
        assert_eq!(Need::env(s(&["OK"])), Need::Env { any_of: s(&["OK"]) });
    }

    #[test]
    fn a_dotenv_gives_names_only() {
        let dir = crate::config::fresh_process_dir("tmm-rdy-fixture-dotenv");
        let f = dir.join(".env");
        std::fs::write(&f, "# c\nOPENAI_API_KEY=sk-SENTINEL\nexport  AWS_X = v\nbad-name=1\n=x\nplain\n").unwrap();
        assert_eq!(dotenv_names(&f).unwrap(), s(&["OPENAI_API_KEY", "AWS_X"]));
        assert_eq!(dotenv_names(&dir.join("absent")).unwrap(), Vec::<String>::new());
    }

    #[test]
    fn the_tmux_environment_drops_removed_and_malformed_rows() {
        let env = parse_tmux_env("HOME=/h\n-DISPLAY\nPATH=/a:/b\nbad name=x\nX=a=b\n");
        let keys: Vec<_> = env.iter().map(|(k, v)| format!("{}={}", k.to_string_lossy(), v.to_string_lossy())).collect();
        assert_eq!(keys, ["HOME=/h", "PATH=/a:/b", "X=a=b"]);
    }

    #[test]
    fn only_a_listed_absolute_executable_shell_is_run() {
        assert!(shell_ok(Path::new("/bin/sh")));
        assert!(!shell_ok(Path::new("sh")), "relative");
        assert!(!shell_ok(Path::new("/usr/bin/env")), "not a listed shell");
        assert!(!shell_ok(Path::new("/nonexistent/zsh")), "absent");
    }

    #[test]
    fn installed_is_not_found_only_when_the_program_is_absent() {
        let dir = crate::config::fresh_process_dir("tmm-rdy-fixture-installed");
        let write = |name: &str, body: &str| {
            use std::os::unix::fs::PermissionsExt;
            let p = dir.join(name);
            std::fs::write(&p, body).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        write("good", "#!/bin/sh\necho 'good 1.2.3'\n");
        write("hang", "#!/bin/sh\nsleep 30\n");
        write("fails", "#!/bin/sh\nexit 4\n");
        write("words", "#!/bin/sh\necho no version here\n");
        // The fixtures' own dir first, then the system's: a fixture script
        // needs `sleep`, and the child gets this PATH like a pane does.
        let path = format!("{}:/usr/bin:/bin", dir.to_string_lossy());
        let limit = Duration::from_millis(800);
        assert_eq!(installed("tmm-absent-cli", &path, Instant::now() + limit), Installed { state: State::Missing, path: None, version: None, reason: Some("not_found".into()) });
        let good = installed("good", &path, Instant::now() + limit);
        assert_eq!((good.version.as_deref(), good.reason), (Some("1.2.3"), None));
        assert_eq!(installed("hang", &path, Instant::now() + limit).reason.as_deref(), Some("version_timeout"));
        assert_eq!(installed("fails", &path, Instant::now() + limit).reason.as_deref(), Some("version_exit"));
        assert_eq!(installed("words", &path, Instant::now() + limit).reason.as_deref(), Some("version_unreadable"));
        for p in ["hang", "fails", "words"] {
            assert!(installed(p, &path, Instant::now() + limit).path.is_some(), "{p}: installed, version unknown");
        }
        assert_eq!(installed("good", &path, Instant::now() + limit).to_json()["state"], "present");
        assert_eq!(installed("tmm-absent-cli", &path, Instant::now() + limit).to_json()["state"], "missing");
        // A PATH directory that cannot be looked at: unknown, never missing.
        {
            use std::os::unix::fs::PermissionsExt;
            let locked = dir.join("locked");
            std::fs::create_dir_all(&locked).unwrap();
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
            let got = installed("tmm-absent-cli", &format!("{}:/usr/bin", locked.display()), Instant::now() + limit);
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!((got.state, got.reason.as_deref()), (State::Unknown, Some("path_unreadable")));
        }
    }

    #[test]
    fn a_version_is_a_word_from_the_measured_shapes_and_nothing_else() {
        for (out, want) in [
            ("kiro-cli 2.34.0\n", Some("2.34.0")),
            ("2.1.304 (Claude Code)\n", Some("2.1.304")),
            ("codex-cli 0.162.1\n", Some("0.162.1")),
            ("grok 1.0.52 (0920c8169e27) [alpha]\n", Some("1.0.52")),
            ("omp/18.2.10\n", Some("18.2.10")),
            ("2.1.1\n", Some("2.1.1")),
            ("0.2.0-rc.2\n", Some("0.2.0-rc.2")),
            ("no version here\n", None),
            ("", None),
            ("tool 12\n", None),
            ("x 1.2.3;rm\n", None),
        ] {
            assert_eq!(version_word(out).as_deref(), want, "{out:?}");
        }
    }

    fn nonce() -> String {
        "0123456789abcdef0123456789abcdef".into()
    }

    #[test]
    fn a_frame_is_one_line_with_the_asked_fields_and_words_only() {
        let ask = Ask::Refresh { names: s(&["A", "B"]), claude_dir: None };
        let ok = format!("{} {{\"mode\":\"refresh\",\"env\":{{\"A\":true,\"B\":false}},\"claude\":null}}\n", nonce());
        assert!(parse_frame(&ok, &nonce(), &ask).is_ok());
        let bad = [
            ok.trim_end().to_string(),                                       // no newline
            format!("{ok}{ok}"),                                              // two frames
            ok.replace(&nonce(), "ffffffffffffffffffffffffffffffff"),         // wrong nonce
            ok.replace("\"B\":false", "\"B\":false,\"C\":true"),              // a name not asked
            ok.replace(",\"B\":false", ""),                                   // a name missing
            ok.replace("\"claude\":null", "\"claude\":null,\"extra\":1"),     // an unknown field
            ok.replace("true", "\"sk-SENTINEL\""),                            // a value, not a boolean
            format!("noise\n{ok}"),                                           // stray output first
        ];
        for b in &bad {
            assert_eq!(parse_frame(b, &nonce(), &ask), Err("probe_protocol"), "{b:?}");
        }
        let with_claude = Ask::Refresh { names: Vec::new(), claude_dir: Some(PathBuf::from("/x")) };
        let c = |m: &str| format!("{} {{\"mode\":\"refresh\",\"env\":{{}},\"claude\":{{\"signed_in\":true,\"method\":\"{m}\",\"provider\":\"bedrock\",\"fail\":null}}}}\n", nonce());
        assert!(parse_frame(&c("third_party"), &nonce(), &with_claude).is_ok());
        assert_eq!(parse_frame(&c("alice@example.com"), &nonce(), &with_claude), Err("probe_protocol"), "a word outside the list");
        assert_eq!(parse_frame(&ok, &nonce(), &Ask::KiroTest { program: PathBuf::from("/x/kiro-cli") }), Err("probe_protocol"), "another mode's frame");
    }

    #[test]
    fn the_helper_refuses_arguments_the_gateway_never_sends() {
        let set = |n: &str| n == "SET";
        let far = (std::time::SystemTime::now() + Duration::from_secs(60)).duration_since(std::time::UNIX_EPOCH).unwrap().as_millis().to_string();
        let args = |rest: &[&str]| -> Vec<String> { [nonce().as_str(), far.as_str(), "/p"].iter().chain(rest).map(|x| x.to_string()).collect() };
        let line = helper_frame(&args(&["refresh", "-", "SET", "UNSET"]), &set).expect("a well-formed ask");
        let ask = Ask::Refresh { names: s(&["SET", "UNSET"]), claude_dir: None };
        let Ok(Frame::Refresh { env, claude }) = parse_frame(&line, &nonce(), &ask) else { panic!("{line}") };
        assert_eq!((env.get("SET"), env.get("UNSET"), claude), (Some(&true), Some(&false), None));
        for bad in [
            args(&["refresh", "-", "$(touch X)"]),
            args(&["refresh", "relative/dir"]),
            args(&["other", "-"]),
            args(&["kiro-test", "-"]),
            args(&["kiro-test", "kiro-cli"]),
            args(&["kiro-test", "/x/kiro-cli", "NAME"]),
            vec!["short".into(), far.clone(), "/p".into(), "refresh".into(), "-".into()],
        ] {
            assert_eq!(helper_frame(&bad, &set), None, "{bad:?}");
        }
        let many: Vec<String> = (0..=MAX_NAMES).map(|i| format!("N{i}")).collect();
        let mut too_many = args(&["refresh", "-"]);
        too_many.extend(many);
        assert_eq!(helper_frame(&too_many, &set), None);
    }

    #[test]
    fn env_and_claude_needs_are_decided_from_the_frame_never_guessed() {
        let frame = |env: &[(&str, bool)], claude: Option<ClaudeAnswer>| -> Result<Frame, &'static str> {
            Ok(Frame::Refresh { env: env.iter().map(|(k, v)| (k.to_string(), *v)).collect(), claude })
        };
        let need = Need::env(s(&["A", "B"]));
        assert_eq!(decide(&need, &frame(&[("A", false), ("B", true)], None)), SetUp::present("env B"));
        assert_eq!(decide(&need, &frame(&[("A", false), ("B", false)], None)), SetUp::missing(s(&["A", "B"]), "env_unset"));
        assert_eq!(decide(&need, &Err("no_tmux")), SetUp::unknown("no_tmux"), "no baseline is unknown, never missing");
        let c = |signed_in, fail: Option<&str>| ClaudeAnswer { signed_in, method: Some("third_party".into()), provider: Some("bedrock".into()), fail: fail.map(String::from) };
        assert_eq!(decide(&Need::ClaudeAuth, &frame(&[], Some(c(Some(true), None)))).via.as_deref(), Some("third_party/bedrock"));
        assert_eq!(decide(&Need::ClaudeAuth, &frame(&[], Some(c(Some(true), None)))).basis, Basis::Cli);
        assert_eq!(decide(&Need::ClaudeAuth, &frame(&[], Some(c(Some(false), None)))).reason, Some("not_signed_in"));
        assert_eq!(decide(&Need::ClaudeAuth, &frame(&[], Some(c(None, Some("timeout"))))), SetUp::unknown("cli_timeout").by_cli(), "the class is kept");
        assert_eq!(decide(&Need::ClaudeAuth, &frame(&[], Some(c(None, Some("exit"))))).reason, Some("cli_exit"));
        assert_eq!(decide(&Need::TestOnly, &frame(&[], None)), SetUp::unknown("test_only"));
    }

    #[test]
    fn a_test_is_never_joined_with_a_refresh_and_a_joiner_gets_the_same_answer() {
        static F: Flight = Flight::new();
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
        static RUNS: AtomicUsize = AtomicUsize::new(0);
        static GO: AtomicBool = AtomicBool::new(false);
        let go = || {
            std::thread::spawn(|| {
                F.run(Duration::from_secs(5), || json!({ "timed_out": true }), |_| {
                    RUNS.fetch_add(1, SeqCst);
                    crate::test_wait::until("the test lets the flight end", Duration::from_secs(10), || GO.load(SeqCst));
                    json!({ "n": 1 })
                })
            })
        };
        let a = go();
        crate::test_wait::until("the first caller is inside its flight", Duration::from_secs(10), || RUNS.load(SeqCst) >= 1);
        let b = go();
        // B has joined once the flight's Shared has FOUR holders: the slot, the worker, A's and B's `shared`.
        crate::test_wait::until("the second caller holds the flight", Duration::from_secs(10), || F.slot.lock().unwrap().as_ref().is_some_and(|s| std::sync::Arc::strong_count(s) == 4));
        GO.store(true, SeqCst);
        assert_eq!(a.join().unwrap(), json!({ "n": 1 }));
        assert_eq!(b.join().unwrap(), json!({ "n": 1 }));
        assert_eq!(RUNS.load(SeqCst), 1, "the second caller joined");
        assert!(!std::ptr::eq(&REFRESH, &KIRO_TEST), "a Refresh and a Test are separate flights");
        assert_eq!(check(Some("claude")), Err("no Test for claude in this phase".into()));
        assert_eq!(check(Some("nope")), Err("unknown backend 'nope'".into()));
    }

    /// Reviewer P1-B residual: the reply is bounded even when the WORK
    /// (preparation included) is not. The caller that started it answers
    /// timed-out at the flight's deadline; a caller while it is still stuck
    /// answers at once and starts nothing; once it ends, a new call runs.
    #[test]
    fn a_stuck_flight_answers_timed_out_by_its_deadline_and_starts_no_second_worker() {
        static F: Flight = Flight::new();
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
        static RUNS: AtomicUsize = AtomicUsize::new(0);
        static GO: AtomicBool = AtomicBool::new(false);
        let call = || {
            F.run(Duration::from_millis(200), || json!({ "timed_out": true }), |_| {
                RUNS.fetch_add(1, SeqCst);
                crate::test_wait::until("the test lets the stuck work end", Duration::from_secs(10), || GO.load(SeqCst));
                json!({ "n": 1 })
            })
        };
        let t0 = Instant::now();
        // a joiner that comes BEFORE the deadline answers at that same deadline, not 200 ms after it came
        let early = std::thread::spawn(move || {
            crate::test_wait::until("the starter is inside its flight", Duration::from_secs(10), || RUNS.load(SeqCst) >= 1);
            std::thread::sleep(Duration::from_millis(100)); // wait: the joiner comes at 100 ms or later, so a budget of its own would end at 300 ms or later, past the 280 ms bound
            let came = t0.elapsed();
            (call(), came, t0.elapsed())
        });
        assert_eq!(call(), json!({ "timed_out": true }));
        let took = t0.elapsed();
        let (v, came, joined_took) = early.join().unwrap();
        assert!(came < Duration::from_millis(200), "the joiner came before the deadline: {came:?}");
        assert_eq!(v, json!({ "timed_out": true }));
        assert!(joined_took < Duration::from_millis(280), "the early joiner shared the flight's deadline: {joined_took:?}");
        assert!(took >= Duration::from_millis(190) && took < Duration::from_millis(500), "the starter answered at the deadline: {took:?}");
        let t1 = Instant::now();
        assert_eq!(call(), json!({ "timed_out": true }));
        assert!(t1.elapsed() < Duration::from_millis(100), "past its deadline, a joiner answers at once: {:?}", t1.elapsed());
        assert_eq!(RUNS.load(SeqCst), 1, "no second worker while the first is stuck");
        GO.store(true, SeqCst);
        crate::test_wait::until("the stuck work ended and cleared its flight", Duration::from_secs(10), || F.slot.lock().unwrap().is_none());
        // The stuck work ended and cleared its flight: the next call runs.
        let next = F.run(Duration::from_secs(2), || json!({ "timed_out": true }), |_| json!({ "n": 2 }));
        assert_eq!(next, json!({ "n": 2 }));
        assert_eq!(RUNS.load(SeqCst), 1);
        // the work is handed a deadline inside the flight's, from the one budget
        static G: Flight = Flight::new();
        let t = Instant::now();
        let got = G.run(Duration::from_secs(10), || json!(null), move |d| json!(d.saturating_duration_since(t).as_millis() as u64));
        let ms = got.as_u64().unwrap();
        assert!((9000..=9100).contains(&ms), "work deadline at nine tenths of the budget: {ms} ms");
        // and the timed-out Refresh has a normal reply's shape
        let t = refresh_timed_out();
        assert_eq!(t["backends"].as_array().map(Vec::len), Some(Backend::ALL.len()));
        assert_eq!(t["backends"][0]["installed"]["state"], "unknown");
        assert_eq!(t["backends"][0]["set_up"]["reason"], "check_timeout");
    }

    #[test]
    fn each_backend_reads_its_own_files_and_says_unknown_rather_than_guess() {
        let home = |tag: &str, files: &[(&str, &str)]| {
            let d = crate::config::fresh_process_dir(&format!("tmm-rdy-fixture-{tag}"));
            for (name, body) in files {
                std::fs::write(d.join(name), body).unwrap();
            }
            d
        };
        use crate::backends::{codex, grok, kimi, omp};
        // codex
        // Board #208, measured on codex-cli 0.166.0: the built-in openai provider reads its key only from
        // auth.json; OPENAI_API_KEY in the environment or in .env is never sent, so it is no credential.
        // Confirmed absent is a definite negative (review on d3fd2f84: as unknown, a past answer outranked it).
        let none_found = Need::Found(SetUp::missing(Vec::new(), "no_auth_json"));
        assert_eq!(codex::set_up_need_in(&home("cx0", &[])), none_found, "no config: openai, not signed in (no key asked)");
        assert_eq!(codex::set_up_need_in(&home("cx1", &[("auth.json", "{}")])), Need::Found(SetUp::present("auth.json")));
        assert_eq!(codex::set_up_need_in(&home("cx2", &[(".env", "OPENAI_API_KEY=sk-SENTINEL\n")])), none_found, "OPENAI_API_KEY in .env is not read by the built-in provider");
        // cli_auth_credentials_store = keyring | auto can hold a sign-in with no auth.json (measured headless: keyring
        // fails with no secret service, auto falls back to auth.json; a desktop keyring was not measured).
        for store in ["keyring", "auto"] {
            let cfg = format!("cli_auth_credentials_store = \"{store}\"\n");
            assert_eq!(codex::set_up_need_in(&home(&format!("cx11{store}"), &[("config.toml", &cfg)])), Need::Found(SetUp::unknown("credential_store_unverified").with_via("keyring store")), "{store}");
        }
        assert_eq!(codex::set_up_need_in(&home("cx12", &[("config.toml", "cli_auth_credentials_store = \"file\"\n")])), none_found);
        // .env is not read for the built-in provider: an unreadable one never hides auth.json (review on d3fd2f84).
        let unreadable_env = home("cx13", &[("auth.json", "{}")]);
        std::fs::create_dir_all(unreadable_env.join(".env")).unwrap();
        assert_eq!(codex::set_up_need_in(&unreadable_env), Need::Found(SetUp::present("auth.json")));
        // auth.json that is not a regular file is unknown, never absent.
        let odd_auth = home("cx14", &[]);
        std::fs::create_dir_all(odd_auth.join("auth.json")).unwrap();
        assert_eq!(codex::set_up_need_in(&odd_auth), Need::Found(SetUp::unknown("config_not_regular")));
        // auth.json that cannot be looked at (a symlink loop: a real stat error, even for root) is the check's own
        // failure, never absent (review on 0b9ed328).
        let looped = home("cx15", &[]);
        std::os::unix::fs::symlink(looped.join("auth.json"), looped.join("auth.json")).unwrap();
        assert_eq!(codex::set_up_need_in(&looped), Need::Found(SetUp::unknown("auth_unreadable")));
        // A custom provider's env_key IS read, from the environment or .env (measured, #208).
        let x = "model_provider = \"x\"\n[model_providers.x]\nenv_key = \"X_KEY\"\n";
        assert_eq!(codex::set_up_need_in(&home("cx10", &[("config.toml", x), (".env", "X_KEY=sk-SENTINEL\n")])), Need::Found(SetUp::present(".env X_KEY")));
        let aws = "model_provider = \"br\"\n[model_providers.br]\nname = \"b\"\n[model_providers.br.aws]\nprofile = \"p\"\n";
        assert_eq!(codex::set_up_need_in(&home("cx3", &[("config.toml", aws)])), Need::Found(SetUp::unknown("aws_chain").with_via("provider br")));
        let keyed = "model_provider = \"x\"\n[model_providers.x]\nenv_key = \"X_KEY\"\n";
        assert_eq!(codex::set_up_need_in(&home("cx4", &[("config.toml", keyed)])), Need::env(s(&["X_KEY"])));
        assert_eq!(codex::set_up_need_in(&home("cx5", &[("config.toml", "model_provider = \"gone\"\n")])), Need::Found(SetUp::unknown("unrecognised_provider")));
        assert_eq!(codex::set_up_need_in(&home("cx6", &[("config.toml", "not = = toml")])), Need::Found(SetUp::unknown("config_invalid")));
        let evil = "model_provider = \"x\"\n[model_providers.x]\nenv_key = \"$(touch X)\"\n";
        assert_eq!(codex::set_up_need_in(&home("cx7", &[("config.toml", evil)])), Need::Found(SetUp::unknown("invalid_env_name")));
        let odd = "model_provider = \"a b\\nc\"\n[model_providers.\"a b\\nc\"]\n[model_providers.\"a b\\nc\".aws]\nprofile = \"p\"\n";
        assert_eq!(codex::set_up_need_in(&home("cx9", &[("config.toml", odd)])), Need::Found(SetUp::unknown("aws_chain")), "an id outside the plain shape is not carried");
        // grok
        assert_eq!(grok::set_up_need_in(&home("gk0", &[])), Need::Found(SetUp::missing(Vec::new(), "no_auth")));
        assert_eq!(grok::set_up_need_in(&home("gk1", &[("auth.json", "{}")])), Need::Found(SetUp::present("auth.json")));
        let g = "[models]\ndefault = \"m\"\n[model.m]\nenv_key = \"AWS_BEARER_TOKEN_BEDROCK\"\n";
        assert_eq!(grok::set_up_need_in(&home("gk2", &[("config.toml", g)])), Need::env(s(&["AWS_BEARER_TOKEN_BEDROCK"])));
        assert_eq!(grok::set_up_need_in(&home("gk3", &[("config.toml", "[models]\ndefault = \"m\"\n")])), Need::Found(SetUp::unknown("unrecognised_provider")));
        // kimi
        assert_eq!(kimi::set_up_need_in(&home("km0", &[])), Need::Found(SetUp::unknown("config_absent")));
        let k = |p: &str| format!("default_model = \"d\"\n[models.d]\nprovider = \"p\"\n[providers.p]\n{p}\n");
        assert_eq!(kimi::set_up_need_in(&home("km1", &[("config.toml", &k("api_key_env = \"KIMI_API_KEY\""))])), Need::env(s(&["KIMI_API_KEY"])));
        assert_eq!(kimi::set_up_need_in(&home("km2", &[("config.toml", &k("api_key = \"sk-SENTINEL\""))])), Need::Found(SetUp::present("config api_key")));
        assert_eq!(kimi::set_up_need_in(&home("km3", &[("config.toml", "default_model = \"nope\"\n")])), Need::Found(SetUp::unknown("unrecognised_provider")));
        // omp: always unknown, the store only stat'ed
        assert_eq!(omp::set_up_need_in(&home("op0", &[])), Need::Found(SetUp::unknown("credential_store_unverified").with_via("no credential store")));
        assert_eq!(omp::set_up_need_in(&home("op1", &[("agent.db", "not even sqlite")])), Need::Found(SetUp::unknown("credential_store_unverified").with_via("credential store present")));
        // no value from a file ever reaches a need
        for n in [codex::set_up_need_in(&home("cx8", &[(".env", "OPENAI_API_KEY=sk-SENTINEL\n")])), kimi::set_up_need_in(&home("km4", &[("config.toml", &k("api_key = \"sk-SENTINEL\""))]))] {
            assert!(!format!("{n:?}").contains("SENTINEL"), "{n:?}");
        }
        // the launch programs
        let programs: Vec<_> = Backend::ALL.iter().map(|b| b.launch_program()).collect();
        assert_eq!(programs, ["kiro-cli", "claude", "codex", "grok", "omp", "kimi", "dsh", "pi"]);
    }

    /// Reviewer P1-B: a config file cannot hold the check. A FIFO is refused
    /// at once (the open does not wait for a writer), as is a directory, a
    /// file over 1 MiB and text that is not UTF-8.
    #[test]
    fn a_config_read_is_bounded_and_regular_files_only() {
        let dir = crate::config::fresh_process_dir("tmm-rdy-fixture-read");
        let fifo = dir.join("config.toml");
        let c = std::ffi::CString::new(fifo.to_string_lossy().as_bytes()).unwrap();
        // SAFETY: a plain syscall on a path this test owns.
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
        let t0 = Instant::now();
        assert_eq!(read_small(&fifo), Err("config_not_regular"));
        assert_eq!(read_toml(&fifo), Err("config_not_regular"));
        assert!(t0.elapsed() < Duration::from_secs(1), "no wait on the FIFO: {:?}", t0.elapsed());
        assert_eq!(read_small(&dir), Err("config_not_regular"), "a directory");
        let big = dir.join("big");
        std::fs::write(&big, vec![b'#'; CONFIG_CAP as usize + 1]).unwrap();
        assert_eq!(read_small(&big), Err("config_too_large"));
        let exact = dir.join("exact");
        std::fs::write(&exact, vec![b'#'; CONFIG_CAP as usize]).unwrap();
        assert_eq!(read_small(&exact).map(|t| t.map(|t| t.len())), Ok(Some(CONFIG_CAP as usize)));
        let bin = dir.join("bin");
        std::fs::write(&bin, [0xff, 0xfe, 0x00]).unwrap();
        assert_eq!(read_small(&bin), Err("config_invalid"));
        assert_eq!(read_small(&dir.join("absent")), Ok(None));
        // the claude carry: absent is the empty carry, unreadable is a reason
        assert_eq!(claude_carry(&dir.join("absent")), Ok(json!({ "env": {} })));
        let bad = dir.join("settings.json");
        std::fs::write(&bad, "{ not json").unwrap();
        assert_eq!(claude_carry(&bad), Err("config_invalid"));
        // the probe's home carries what render does: env + credential commands
        // (board #2), never a preference
        std::fs::write(&bad, r#"{"env":{"CLAUDE_CODE_USE_BEDROCK":"1"},"apiKeyHelper":"print-key","theme":"dark"}"#).unwrap();
        assert_eq!(claude_carry(&bad), Ok(json!({ "env": { "CLAUDE_CODE_USE_BEDROCK": "1" }, "apiKeyHelper": "print-key" })));
        assert_eq!(claude_carry(&fifo), Err("config_not_regular"));
    }

    /// Reviewer P1-D: Claude's sign-in is read only from the measured pairs
    /// (2.1.304: exit 0 + loggedIn true, exit 1 + loggedIn false); kiro's
    /// failing whoami is no answer, never "signed out".
    #[test]
    fn a_cli_answer_counts_only_in_its_measured_shape() {
        use std::os::unix::fs::PermissionsExt;
        let dir = crate::config::fresh_process_dir("tmm-rdy-fixture-cli");
        let cc = dir.join("cc");
        std::fs::create_dir_all(&cc).unwrap();
        let far = (std::time::SystemTime::now() + Duration::from_secs(60)).duration_since(std::time::UNIX_EPOCH).unwrap().as_millis().to_string();
        let overlay = format!("{}:/usr/bin:/bin", dir.display());
        let fake = |name: &str, body: &str| {
            let p = dir.join(name);
            std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        let claude = |body: &str| {
            fake("claude", body);
            let args: Vec<String> = [nonce().as_str(), far.as_str(), overlay.as_str(), "refresh", &cc.to_string_lossy()].iter().map(|x| x.to_string()).collect();
            let line = helper_frame(&args, &|_| false).unwrap();
            let ask = Ask::Refresh { names: Vec::new(), claude_dir: Some(cc.clone()) };
            match parse_frame(&line, &nonce(), &ask) {
                Ok(Frame::Refresh { claude: Some(c), .. }) => (c.signed_in, c.fail),
                other => panic!("{other:?}"),
            }
        };
        let json = |b: bool| format!("echo '{{\"loggedIn\":{b},\"authMethod\":\"api_key\",\"apiProvider\":\"firstParty\"}}'");
        assert_eq!(claude(&json(true)), (Some(true), None));
        assert_eq!(claude(&format!("{}; exit 1", json(false))), (Some(false), None));
        assert_eq!(claude(&format!("{}; exit 1", json(true))), (None, Some("exit".into())), "a failing exit never says signed in");
        assert_eq!(claude(&json(false)), (None, Some("bad_answer".into())), "a pair never measured");
        assert_eq!(claude(&format!("{}; exit 2", json(false))), (None, Some("exit".into())));
        assert_eq!(claude("echo not json"), (None, Some("bad_answer".into())));
        fake("kiro-cli", "[ \"$1\" = whoami ] && { echo 'Not logged in'; exit 1; }; echo '{\"models\":[{\"model_id\":\"a\"}]}'");
        let program = dir.join("kiro-cli").to_string_lossy().into_owned();
        let args: Vec<String> = [nonce().as_str(), far.as_str(), overlay.as_str(), "kiro-test", program.as_str()].iter().map(|x| x.to_string()).collect();
        let line = helper_frame(&args, &|_| false).unwrap();
        let Ok(Frame::KiroTest { whoami, models }) = parse_frame(&line, &nonce(), &Ask::KiroTest { program: PathBuf::from("/x/kiro-cli") }) else { panic!("{line}") };
        // #202: the measured signed-out shape (kiro-cli 3.8.2: exit 1, stdout exactly "Not logged in") is signed out.
        assert_eq!((whoami.signed_in, whoami.fail.as_deref()), (Some(false), None), "the measured signed-out shape");
        assert_eq!((models.answers, models.count), (Some(true), Some(1)));
        let (set_up, answers) = decide_test(&Ok(Frame::KiroTest { whoami, models }));
        assert_eq!(set_up, SetUp::missing(Vec::new(), "not_signed_in").by_cli());
        assert_eq!(answers["state"], "yes");
        // Any other failure stays no answer: exit 1 with other text, and exit 2 with the same text.
        for script in ["{ echo 'Not logged in yet?'; exit 1; }", "{ echo 'Not logged in'; exit 2; }"] {
            fake("kiro-cli", &format!("[ \"$1\" = whoami ] && {script}; echo '{{\"models\":[]}}'"));
            let line = helper_frame(&args, &|_| false).unwrap();
            let Ok(Frame::KiroTest { whoami, .. }) = parse_frame(&line, &nonce(), &Ask::KiroTest { program: PathBuf::from("/x/kiro-cli") }) else { panic!("{line}") };
            assert_eq!((whoami.signed_in, whoami.fail.as_deref()), (None, Some("exit")), "{script}");
        }
    }

    /// Ruling 202-10 (validator's shadow case): the Test runs the FILE it identified, by its absolute path. A
    /// kiro-cli placed EARLIER on the PATH (a shadow that says signed in) is not the one that answers.
    #[test]
    fn the_kiro_test_runs_the_program_it_identified_not_the_name() {
        use std::os::unix::fs::PermissionsExt;
        let dir = crate::config::fresh_process_dir("tmm-rdy-kiro-shadow");
        let shadow = dir.join("shadow");
        std::fs::create_dir_all(&shadow).unwrap();
        let write = |p: &std::path::Path, body: &str| {
            std::fs::write(p, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        let identified = dir.join("kiro-cli");
        write(&identified, "[ \"$1\" = whoami ] && { echo 'Not logged in'; exit 1; }; echo '{\"models\":[]}'");
        write(&shadow.join("kiro-cli"), "[ \"$1\" = whoami ] && { echo 'Logged in with Builder ID'; exit 0; }; echo '{\"models\":[{\"model_id\":\"m\"}]}'");
        let far = (std::time::SystemTime::now() + Duration::from_secs(60)).duration_since(std::time::UNIX_EPOCH).unwrap().as_millis().to_string();
        let overlay = format!("{}:{}:/usr/bin:/bin", shadow.display(), dir.display());
        let program = identified.to_string_lossy().into_owned();
        let args: Vec<String> = [nonce().as_str(), far.as_str(), overlay.as_str(), "kiro-test", program.as_str()].iter().map(|x| x.to_string()).collect();
        let line = helper_frame(&args, &|_| false).unwrap();
        let Ok(Frame::KiroTest { whoami, models }) = parse_frame(&line, &nonce(), &Ask::KiroTest { program: identified.clone() }) else { panic!("{line}") };
        assert_eq!(whoami.signed_in, Some(false), "the identified file answered, not the shadow");
        assert_eq!(models.answers, Some(false), "its catalogue too");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Board #70: the helper's `codex-models` mode runs `codex debug models`
    /// with `CODEX_HOME` = the dir it was given, and answers the offered ids
    /// or a failure word: a failing exit, an unknown shape, a relative dir.
    #[test]
    fn codex_models_mode_runs_debug_models_in_the_given_home() {
        use std::os::unix::fs::PermissionsExt;
        let dir = crate::config::fresh_process_dir("tmm-rdy-codex-models");
        let home = dir.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let cli = dir.join("codex");
        let run = |script: &str, home: &str| {
            std::fs::write(&cli, script).unwrap();
            std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o755)).unwrap();
            let far = (std::time::SystemTime::now() + Duration::from_secs(20)).duration_since(std::time::UNIX_EPOCH).unwrap().as_millis().to_string();
            let overlay = format!("{}:/usr/bin:/bin", dir.display());
            let args: Vec<String> = [nonce().as_str(), far.as_str(), overlay.as_str(), "codex-models", home].iter().map(|x| x.to_string()).collect();
            helper_frame(&args, &|_| false).map(|line| parse_frame(&line, &nonce(), &Ask::CodexModels { home: PathBuf::from(home) }))
        };
        let h = home.to_str().unwrap();
        let ok = run(&format!("#!/bin/sh\n[ \"$*\" = 'debug models' ] && [ \"$CODEX_HOME\" = '{h}' ] || exit 2\necho '{{\"models\":[{{\"slug\":\"gpt-6-astra\",\"visibility\":\"list\"}},{{\"slug\":\"codex-auto-review\",\"visibility\":\"hide\"}},{{\"slug\":\"gpt-6.1-sol\",\"visibility\":\"list\"}}]}}'\n"), h);
        assert_eq!(ok, Some(Ok(Frame::CodexModels { ids: Some(vec!["gpt-6-astra".into(), "gpt-6.1-sol".into()]), fail: None })));
        // Review (2): the helper never trims. Over the id budget every id
        // reaches the gateway, whose `bounded` says the list was cut.
        let many: Vec<String> = (0..1100).map(|i| format!("m{i}")).collect();
        let json = format!("{{\"models\":[{}]}}", many.iter().map(|m| format!("{{\"slug\":\"{m}\",\"visibility\":\"list\"}}")).collect::<Vec<_>>().join(","));
        std::fs::write(dir.join("many.json"), &json).unwrap();
        let over = run(&format!("#!/bin/sh\ncat '{}'\n", dir.join("many.json").display()), h);
        assert_eq!(over, Some(Ok(Frame::CodexModels { ids: Some(many.clone()), fail: None })), "every id, untrimmed");
        let cut = crate::projects::models::bounded(many, crate::backends::ModelKind::Suggestions).unwrap();
        assert_eq!((cut.ids.len(), cut.complete), (crate::projects::models::MAX_IDS, false), "the gateway says it was cut");
        let unknown = run("#!/bin/sh\necho '{\"models\":[{\"slug\":\"a\"}]}'\n", h);
        assert_eq!(unknown, Some(Ok(Frame::CodexModels { ids: None, fail: Some("bad_answer".into()) })), "an unknown shape is no list");
        let failing = run("#!/bin/sh\necho 'error: unknown subcommand debug' >&2; exit 2\n", h);
        assert_eq!(failing, Some(Ok(Frame::CodexModels { ids: None, fail: Some("exit".into()) })));
        assert_eq!(run("#!/bin/sh\nexit 0\n", "relative/home"), None, "only an absolute home is asked");
        assert_eq!(run("#!/bin/sh\nexit 0\n", "-"), None, "the mode needs a home");
    }

    /// The `kiro-models` mode (2026-11-04): the helper runs `--list-models`
    /// with the overlay PATH and returns the ids, whole; a broken catalogue
    /// or a failing CLI is a word. The frame holds ids XOR a word, within
    /// the discovery budget.
    #[test]
    fn kiro_models_mode_returns_the_ids_whole_or_a_word() {
        use std::os::unix::fs::PermissionsExt;
        let dir = crate::config::fresh_process_dir("tmm-rdy-kiro-models");
        let cli = dir.join("kiro-cli");
        let run = |script: &str| {
            std::fs::write(&cli, script).unwrap();
            std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o755)).unwrap();
            let far = (std::time::SystemTime::now() + Duration::from_secs(20)).duration_since(std::time::UNIX_EPOCH).unwrap().as_millis().to_string();
            let overlay = format!("{}:/usr/bin:/bin", dir.display());
            let args: Vec<String> = [nonce().as_str(), far.as_str(), overlay.as_str(), "kiro-models", "-"].iter().map(|x| x.to_string()).collect();
            let line = helper_frame(&args, &|_| false).expect("a frame");
            parse_frame(&line, &nonce(), &Ask::KiroModels)
        };
        let ok = run("#!/bin/sh\n[ \"$*\" = 'chat --list-models -f json' ] || exit 2\necho '{\"models\":[{\"model_id\":\"auto\"},{\"model_id\":\"claude-opus-5.5\"}]}'\n");
        assert_eq!(ok, Ok(Frame::KiroModels { ids: Some(vec!["auto".into(), "claude-opus-5.5".into()]), fail: None }));
        let broken = run("#!/bin/sh\necho '{\"models\":[{\"model_id\":\"auto\"},{\"name\":\"no id\"}]}'\n");
        assert_eq!(broken, Ok(Frame::KiroModels { ids: None, fail: Some("bad_answer".into()) }), "read whole or not at all");
        let failing = run("#!/bin/sh\necho 'Failed to open browser for authentication.' >&2; exit 1\n");
        assert_eq!(failing, Ok(Frame::KiroModels { ids: None, fail: Some("exit".into()) }));

        let n = nonce();
        for body in [
            r#"{"mode":"kiro-models","ids":["a"],"fail":"exit"}"#,
            r#"{"mode":"kiro-models","ids":null,"fail":null}"#,
            r#"{"mode":"kiro-models","ids":[],"fail":null}"#,
            r#"{"mode":"kiro-models","ids":["a\u0007b"],"fail":null}"#,
            r#"{"mode":"kiro-models","ids":null,"fail":"a sentence"}"#,
        ] {
            assert_eq!(parse_frame(&format!("{n} {body}\n"), &n, &Ask::KiroModels), Err("probe_protocol"), "{body}");
        }
        let good = format!("{n} {}\n", r#"{"mode":"kiro-models","ids":["a"],"fail":null}"#);
        assert!(parse_frame(&good, &n, &Ask::KiroModels).is_ok());
        assert_eq!(parse_frame(&good, &n, &Ask::KiroTest { program: PathBuf::from("/x/kiro-cli") }), Err("probe_protocol"), "another mode's frame");
    }

    /// Orchestrator ruling on #492: a preparation that ran past the work's
    /// deadline starts no probe, and a `--version` starts nothing once the
    /// deadline has passed; the reply is the timed-out shape.
    #[test]
    fn a_refresh_past_its_deadline_starts_no_probe() {
        let t0 = Instant::now();
        let v = refresh(Instant::now() - Duration::from_millis(1));
        assert!(t0.elapsed() < Duration::from_secs(2), "nothing waited: {:?}", t0.elapsed());
        assert_eq!(v, refresh_timed_out());
        let dir = crate::config::fresh_process_dir("tmm-rdy-fixture-late");
        {
            use std::os::unix::fs::PermissionsExt;
            let p = dir.join("slow");
            std::fs::write(&p, "#!/bin/sh\necho started > \"$0.ran\"\necho 'slow 1.0'\n").unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let got = installed("slow", &dir.to_string_lossy(), Instant::now() - Duration::from_millis(1));
        assert_eq!((got.state, got.reason.as_deref()), (State::Present, Some("version_timeout")));
        assert!(!dir.join("slow.ran").exists(), "the --version was never started");
    }

    /// Reviewer P1-B, round 3: the Refresh's own threads. A preparation
    /// that overran starts no version work; while a PATH walk is stuck, a
    /// second Refresh joins the SAME flight and starts no thread; once it is
    /// released and the work has ended, a Refresh runs fresh. One test, as
    /// the seams are process-wide.
    #[test]
    fn a_refresh_owns_its_threads_and_a_stuck_one_is_never_piled_on() {
        use std::sync::atomic::Ordering;
        static F: Flight = Flight::new();
        let spawns = || test_seam::SPAWNS.load(Ordering::SeqCst);
        let base = spawns();
        // (1) preparation delayed past the budget: no version work starts
        test_seam::PREP_DELAY_MS.store(400, Ordering::SeqCst);
        let t0 = Instant::now();
        assert_eq!(F.run(Duration::from_millis(300), refresh_timed_out, refresh), refresh_timed_out());
        assert!(t0.elapsed() < Duration::from_millis(390), "the caller answered at the deadline: {:?}", t0.elapsed());
        // The whole overrun refresh ended and released its flight (board #142 round 3): the fact
        // the next phase needs, and the end after which no version thread can still start.
        crate::test_wait::until("the overrun refresh ended and cleared its flight", Duration::from_secs(10), || F.slot.lock().unwrap().is_none());
        assert_eq!(spawns(), base, "an overrun preparation started no version thread");
        test_seam::PREP_DELAY_MS.store(0, Ordering::SeqCst);
        // (2) a PATH walk held: the first call times out, the work keeps
        // its threads, a second call joins and starts nothing
        test_seam::close();
        let t1 = Instant::now();
        assert_eq!(F.run(Duration::from_millis(300), refresh_timed_out, refresh), refresh_timed_out());
        assert!(t1.elapsed() < Duration::from_millis(390), "{:?}", t1.elapsed());
        let first_batch = spawns();
        assert_eq!(first_batch, base + Backend::ALL.len(), "one batch of version threads");
        let (t2, stuck) = (Instant::now(), F.slot.lock().unwrap().clone().expect("the stuck flight"));
        assert_eq!(F.run(Duration::from_millis(300), refresh_timed_out, refresh), refresh_timed_out());
        assert!(t2.elapsed() < Duration::from_millis(100), "past its deadline the stuck flight answers at once: {:?}", t2.elapsed());
        assert!(F.slot.lock().unwrap().as_ref().is_some_and(|s| std::sync::Arc::ptr_eq(s, &stuck)), "it joined: the stuck work still holds its flight");
        std::thread::sleep(Duration::from_millis(200)); // grace: a wrong second batch would spawn on a worker; 200 ms, unmeasured, chosen by hand on 2026-11-02 (ab3ecf6a)
        assert_eq!(spawns(), first_batch, "no second batch while the first is stuck");
        // (3) released: the work ends, its flight clears, a Refresh runs fresh
        test_seam::open();
        crate::test_wait::until("the flight cleared when its work ended", Duration::from_secs(10), || F.slot.lock().unwrap().is_none());
        let fresh = F.run(Duration::from_secs(5), refresh_timed_out, refresh);
        assert_eq!(spawns(), first_batch + Backend::ALL.len(), "a fresh run");
        assert_ne!(fresh["baseline"], "check_timeout", "{fresh}");
    }

    /// Reviewer P2 on #492 phase 1: a PANIC after the version threads exist
    /// does not detach them. The work still holds its flight until every
    /// thread has ended, a second Refresh meanwhile starts none, and the
    /// panic surfaces as the flight's `check_failed` once they are done.
    #[test]
    fn a_panic_after_the_spawn_keeps_the_threads_owned() {
        use std::sync::atomic::Ordering;
        static F: Flight = Flight::new();
        let spawns = || test_seam::SPAWNS.load(Ordering::SeqCst);
        test_seam::close();
        test_seam::PANIC_AFTER_SPAWN.store(true, Ordering::SeqCst);
        let base = spawns();
        assert_eq!(F.run(Duration::from_millis(300), refresh_timed_out, refresh), refresh_timed_out());
        assert_eq!(spawns(), base + Backend::ALL.len());
        crate::test_wait::until("the work panicked", Duration::from_secs(10), || !test_seam::PANIC_AFTER_SPAWN.load(Ordering::SeqCst));
        std::thread::sleep(Duration::from_millis(150)); // grace: a detaching flight would clear its slot after the panic; 150 ms, unmeasured, chosen by hand on 2026-11-02 (8a01faad)
        assert!(F.slot.lock().unwrap().is_some(), "the panicked work still holds its flight while its threads run");
        assert_eq!(F.run(Duration::from_millis(300), refresh_timed_out, refresh), refresh_timed_out());
        assert_eq!(spawns(), base + Backend::ALL.len(), "no second batch");
        test_seam::open();
        crate::test_wait::until("the flight cleared once the threads ended", Duration::from_secs(10), || F.slot.lock().unwrap().is_none());
        assert_eq!(spawns(), base + Backend::ALL.len());
    }

    /// Control (b), made reachable without a production seam (reviewer,
    /// round 3): a flight whose answer was stored AFTER its deadline,
    /// joined through the real `Flight::run`, answers the caller's own
    /// timed-out value.
    #[test]
    fn a_late_answer_never_replaces_the_timed_out_reply() {
        static F: Flight = Flight::new();
        let deadline = Instant::now() - Duration::from_millis(10);
        let late = std::sync::Arc::new(Shared {
            deadline,
            done: std::sync::Mutex::new(Some((json!({ "late": true }), deadline + Duration::from_millis(5)))),
            ready: std::sync::Condvar::new(),
        });
        *F.slot.lock().unwrap() = Some(late);
        assert_eq!(F.run(Duration::from_secs(1), || json!({ "timed_out": true }), |_| json!({ "ran": true })), json!({ "timed_out": true }));
        let on_time = std::sync::Arc::new(Shared {
            deadline,
            done: std::sync::Mutex::new(Some((json!({ "on_time": true }), deadline))),
            ready: std::sync::Condvar::new(),
        });
        *F.slot.lock().unwrap() = Some(on_time);
        assert_eq!(F.run(Duration::from_secs(1), || json!({ "timed_out": true }), |_| json!({ "ran": true })), json!({ "on_time": true }));
        F.slot.lock().unwrap().take();
    }
