//! codex's tests, moved verbatim from codex.rs (board #220: a move-only commit that makes room in that file).

    /// Board #39 slice 2, orchestrator's condition 2: a rollout that exists
    /// but cannot be read, or a home with no thread, records nothing (the
    /// turn stays open for the screen reader); the readable one is read.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn a_rollout_that_cannot_be_read_names_nothing() {
        use std::os::unix::fs::PermissionsExt;
        let home = crate::config::test_scratch("codex-provider-end");
        let thread = "01a1aaeb-dde5-7df0-b10b-52bc2e068818";
        assert_eq!(super::failed_end(&home, "t1"), None, "no thread");
        std::fs::create_dir_all(home.join("codex/thread-writer-locks")).unwrap();
        std::fs::write(home.join(format!("codex/thread-writer-locks/{thread}.lock")), "").unwrap();
        std::fs::create_dir_all(home.join("codex/sessions/2026/11/05")).unwrap();
        let f = home.join(format!("codex/sessions/2026/11/05/rollout-x-{thread}.jsonl"));
        let end = serde_json::json!({"type":"event_msg","payload":{"type":"task_complete","turn_id":"t1","error":{"message":"unexpected status 402 Payment Required: insufficient credit"}}});
        std::fs::write(&f, end.to_string()).unwrap();
        assert_eq!(super::failed_end(&home, "t1").map(|(t, _)| t).as_deref(), Some("t1"), "readable: read");
        assert_eq!(super::failed_end(&home, "t2"), None, "readable, another turn's end: nothing");
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read(&f).is_err() {
            assert_eq!(super::failed_end(&home, "t1"), None, "unreadable: nothing");
        }
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o600)).unwrap();
        let _ = std::fs::remove_dir_all(&home);
    }

    /// Board #39 slice 2: codex 0.166.0 sends no end hook on a provider error;
    /// its rollout's `task_complete` carries it. The 413 line is reviewer's
    /// real one of 2026-11-05 15:59 (url host shortened); the 401 is
    /// builder-2's AC1 measurement on an invalid key. Round 1 (reviewer's
    /// P1, orchestrator's rule): the end must be the OPEN prompt's own turn,
    /// by the id codex's prompt hook carried, and a line that does not parse
    /// means unknown, never an older line.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn a_rollouts_newest_end_names_the_open_turns_failed_end() {
        let t413 = "01a1ac6d-ebed-78b2-ad24-34c670a9c990";
        let end = |turn: &str, error: serde_json::Value| serde_json::json!({"timestamp":"2026-11-05T15:59:21.324Z","type":"event_msg","payload":{"type":"task_complete","turn_id":turn,"last_agent_message":serde_json::Value::Null,"error":error}}).to_string();
        let ok = |turn: &str| serde_json::json!({"type":"event_msg","payload":{"type":"task_complete","turn_id":turn,"last_agent_message":"done"}}).to_string();
        let other = serde_json::json!({"type":"response_item","payload":{"type":"message","role":"assistant"}}).to_string();
        let e413 = end(t413, serde_json::json!({"message":"unexpected status 413 Payload Too Large: Failed to buffer the request body: length limit exceeded, url: https://gw.example/v1/responses","codex_error_info":{"http_connection_failed":{"http_status_code":413}}}));
        let e401 = end("t-401", serde_json::json!({"message":"unexpected status 401 Unauthorized: invalid API key, url: https://gw.example/v1/responses?key=SECRET, request id: req_0a1b","codex_error_info":{"http_connection_failed":{"http_status_code":401}}}));
        let e429 = end("t-429", serde_json::json!({"message":"unexpected status 429 Too Many Requests","codex_error_info":{"http_connection_failed":{"http_status_code":429}}}));
        // codex 0.166.0 writes a start's id under `turn_attribution` (measured).
        let start = |turn: &str| serde_json::json!({"type":"event_msg","payload":{"type":"task_started","turn_attribution":{"turn_id":turn,"turn_trigger":"user"}}}).to_string();
        let read = |open: &str, lines: &[&str]| super::rollout_failed_end(&lines.join("\n"), open);
        let text413 = "unexpected status 413 Payload Too Large: Failed to buffer the request body: length limit exceeded, url: https://gw.example/v1/responses";
        assert_eq!(read(t413, &[&start(t413), &e413]), Some((t413.to_string(), Some(text413.to_string()))), "the open turn's own end");
        assert_eq!(read(t413, &[&ok("t-old"), &e413, &other]).map(|(t, _)| t).as_deref(), Some(t413), "the newest end, records after it notwithstanding");
        assert_eq!(read("t-401", &[&e401]).and_then(|(_, t)| t).as_deref(), Some("unexpected status 401 Unauthorized: invalid API key, url: https://gw.example/v1/responses, request id: req_0a1b"), "redacted");
        // An older turn's error never ends the open prompt.
        assert_eq!(read("t-next", &[&start(t413), &e413]), None, "the new prompt's start is not written yet: the old error is not its own");
        assert_eq!(read("t-next", &[&start(t413), &e413, &start("t-next")]), None, "the new turn is open");
        assert_eq!(read("t-next", &[&e413, &format!("{{\"type\":\"event_msg\",\"payload\":{{\"type\":\"task_sta")]), None, "a half-written newest line is unknown: never read past it");
        assert_eq!(read(t413, &[&e413, "{\"type\":\"event_msg\",\"payl"]), None, "unknown, even when the line behind it is the open turn's own end");
        assert_eq!(read(t413, &[&e413, "not json", &other]), None, "any line that does not parse before the newest end: unknown");
        assert_eq!(read(t413, &[&e413, &ok(t413)]), None, "a later good end: nothing to say");
        // Board #52: an ORDINARY error on the open turn's own end is still its
        // end, with no provider text (reviewer's real max_output_tokens line).
        assert_eq!(read("t-429", &[&e429]), Some(("t-429".to_string(), None)), "an ordinary failure ends the turn, no person needed");
        let tokens = serde_json::json!({"timestamp":"2026-11-06T01:29:23.149Z","ordinal":1289,"type":"event_msg","payload":{"type":"task_complete","root_turn_id":"t-tok","turn_id":"t-tok","last_agent_message":null,"error":{"message":"Incomplete response returned, reason: max_output_tokens","codex_error_info":"other"},"started_at":1793928323,"completed_at":1793928563,"duration_ms":240062,"time_to_first_token_ms":6424}}).to_string();
        assert_eq!(read("t-tok", &[&start("t-tok"), &tokens]), Some(("t-tok".to_string(), None)), "max_output_tokens ends it");
        assert_eq!(read("t-other", &[&start("t-tok"), &tokens]), None, "another turn's ordinary error: nothing");
        // codex 0.166.0's own 429 after its retries (#52 live, a fake provider
        // answering 429 with request/stream retries at 0): the status sits
        // under another key, and the message says it.
        let retried = end("t-ret", serde_json::json!({"message":"exceeded retry limit, last status: 429 Too Many Requests","codex_error_info":{"response_too_many_failed_attempts":{"http_status_code":429}}}));
        assert_eq!(read("t-ret", &[&retried]), Some(("t-ret".to_string(), None)), "codex's real 429 after its retries is ordinary");
        let blank = end("t-blank", serde_json::json!({}));
        assert_eq!(read("t-blank", &[&blank]), Some(("t-blank".to_string(), None)), "an error object with no message is still an error");
        assert_eq!(read(t413, &[&other]), None, "no end yet");
        assert_eq!(read("", &[&end("", serde_json::json!({"message":"401 Unauthorized"}))]), None, "no turn id: no identity, nothing recorded");
        assert_eq!(read("t-null", &[&end("t-null", serde_json::Value::Null)]), None, "error null: an ordinary end, the Stop hook's");
    }

    /// Board #65 item 2, validator's real rollout of 2026-11-07 01:46 (codex
    /// 0.166.0, after the provider switch): the refused turn's `task_complete`
    /// error and the `turn_context` that names its model. The end is a
    /// person's, and its text names the model the provider rejected.
    #[test]
    fn a_rejected_model_id_ends_the_turn_and_names_the_model() {
        let turn = "01a1b3af-8f7e-7820-9bc1-e3c626f65be3";
        let context = serde_json::json!({"type":"turn_context","payload":{"turn_id":turn,"model":"gpt-6.1-sol","effort":"high"}}).to_string();
        let start = serde_json::json!({"type":"event_msg","payload":{"type":"task_started","turn_attribution":{"turn_id":turn,"turn_trigger":"user"}}}).to_string();
        let message = r#"{"error":{"message":"The provided model identifier is invalid.","type":"invalid_request_error","param":null,"code":"validation_error"}}"#;
        let end = serde_json::json!({"type":"event_msg","payload":{"type":"task_complete","root_turn_id":turn,"turn_id":turn,"last_agent_message":null,"error":{"message":message,"codex_error_info":"other"},"started_at":1794015989,"completed_at":1794015990,"duration_ms":824}}).to_string();
        let older = serde_json::json!({"type":"turn_context","payload":{"turn_id":"t-old","model":"gpt-old"}}).to_string();
        let read = |lines: &[&str]| super::rollout_failed_end(&lines.join("\n"), turn);
        assert_eq!(read(&[&older, &context, &start, &end]), Some((turn.to_string(), Some(format!("model gpt-6.1-sol: {message}")))));
        assert_eq!(read(&[&start, &end]), Some((turn.to_string(), Some(message.to_string()))), "no turn_context: the provider's words alone");
    }

    /// Board #47, frames captured on codex-cli 0.166.0 (scratch tmux, 120x40,
    /// 2026-11-06 08:2x, every distinct frame of two resumes). Blank runs are
    /// cut to one line; nothing else is changed.
    const RESUMING_LOADING: &str = "\n  >_ OpenAI Codex (v0.166.0)\n     loading\n  Resuming session\u{2026}\n\n\u{203a} Ask Codex to do anything\n\n  ? for shortcuts\n";
    const RESUMING_DIR: &str = "\n  >_ OpenAI Codex (v0.166.0)\n     ~/b47r1-ws\n  Resuming session\u{2026}\n\n\u{203a} Ask Codex to do anything\n\n  ? for shortcuts\n";
    /// The same resume once loaded: the restored transcript quotes the phrase
    /// in a user prompt, in a reply's first line, and as a reply line
    /// byte-identical to the native one (`  Resuming session…`).
    const RESUMED_QUOTING: &str = "\n  >_ OpenAI Codex (v0.166.0)\n     ~/b47r1-ws\n\n  To get started, describe a task or try one of these commands:\n\n  /init - create an AGENTS.md file with instructions for Codex\n  /status - show current session configuration\n  /permissions - choose what Codex is allowed to do\n  /model - choose what model and reasoning effort to use\n  /review - review any changes and find issues\n\n\n\u{203a} Reply with these three lines exactly, nothing else: line 1 \"Resuming session is just a phrase here\", line 2 \"Resuming\n  session\u{2026}\", line 3 \"  Resuming session\u{2026}\" with two leading spaces\n\n\n\u{2022} Resuming session is just a phrase here\n  Resuming session\u{2026}\n  Resuming session\u{2026}\n\n  Worked for 3s \u{2022} 8:24 AM\n\n\n\u{203a} Ask Codex to do anything\n\n  GPT-6.1-Sol medium \u{b7} ~/b47r1-ws \u{b7} Return three exact lines\n  ? for shortcuts                                                                             \u{26a0} 2 warnings \u{b7} f2 to view\n";
    /// A resume of a turn killed mid-run (validator's sequence), once loaded.
    const RESUMED_MIDTURN_TAIL: &str = "\u{2022} Resuming session is just a phrase here\n  Resuming session\u{2026}\n  Resuming session\u{2026}\n\n  Worked for 3s \u{2022} 8:24 AM\n\n\n\u{203a} Run the shell command `sleep 60` and then say DONE.\n\n\n\u{2022} I\u{2019}ll run sleep 60, then say DONE.\n\n\u{25a0} Conversation interrupted - use /feedback if something went wrong\n\n\n\u{203a} Ask Codex to do anything\n\n  GPT-6.1-Sol medium \u{b7} ~/b47r1-ws \u{b7} Return three exact lines\n  ? for shortcuts                                                                             \u{26a0} 2 warnings \u{b7} f2 to view\n";

    /// Board #113: a FRESH codex paints its composer placeholder before its
    /// session is configured, and in queue mode (Enter bound to `queue`) an
    /// Enter typed then is dropped: the line stays in the composer. Frames of
    /// codex-cli 0.166.0 in the live rig (`live-check codex-start`,
    /// 2026-11-11, blank lines removed): under load the pre-session composer
    /// showed for up to 4.6 s, and 6/6 queue-mode lines typed then were never
    /// submitted (2/2 steer-mode lines were).
    const FRESH_LOADING: &str = "  >_ OpenAI Codex (v0.166.0)\n     loading\n\u{203a} Ask Codex to do anything\n  ? for shortcuts\n";
    const FRESH_DIR: &str = "  >_ OpenAI Codex (v0.166.0)\n     /work/live\n\u{203a} Ask Codex to do anything\n  ? for shortcuts\n";
    const FRESH_CONFIGURED: &str = "  >_ OpenAI Codex (v0.166.0)\n     /work/live\n  permissions: YOLO mode\n\u{203a} Ask Codex to do anything\n  GPT-6.1-Sol default \u{b7} Context 0% used \u{b7} /work/live\n  ? for shortcuts\n";
    const FRESH_LOADED: &str = "  >_ OpenAI Codex (v0.166.0)\n     /work/live\n  permissions: YOLO mode\n\u{203a} Ask Codex to do anything\n  GPT-6.1-Sol high \u{b7} Context 0% used \u{b7} /work/live \u{b7} 01a1c9e3-ba63-7991-9de2-d6a\u{2026}\n  ? for shortcuts                                      \u{26a0} 1 warning \u{b7} f2 to view\n";

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn a_fresh_codex_is_not_ready_before_its_session_is_configured() {
        let c = super::startup_confirmation().unwrap();
        let ready = |screen: &str| crate::backends::shared::startup_already_ready(screen, &c);
        assert!(!ready(FRESH_LOADING), "the placeholder under a loading header is not ready");
        assert!(!ready(FRESH_DIR), "nor once the header shows the folder, with no status line yet");
        let after_shell = format!("tmm@rig:/work/live$ . /work/live/.tmm/agents/cs1/launch-cs1.sh\n{FRESH_DIR}");
        assert!(!ready(&after_shell), "the launch line above it changes nothing");
        assert!(ready(FRESH_CONFIGURED), "the status line under the composer: configured");
        assert!(ready(FRESH_LOADED), "loaded, thread title and warning shown");
        // A reply that reproduces the fresh header over a loaded composer is
        // loaded: the status line is under the composer.
        assert!(ready(&format!("\u{2022} here it is:\n{}{}", FRESH_DIR.replace("\u{203a} Ask Codex to do anything\n  ? for shortcuts\n", ""), FRESH_LOADED.lines().skip(3).collect::<Vec<_>>().join("\n"))), "a quoted header over a loaded composer");
        // Only the shape directly over the LAST composer counts.
        assert!(ready(&format!("{FRESH_DIR}\u{2022} later work\n\u{203a} Ask Codex to do anything\n  GPT-6.1-Sol high \u{b7} Context 0% used \u{b7} /w\n  ? for shortcuts\n")), "an old header above later work");
    }

    /// Board #47: a RESUMED codex paints its composer placeholder while it is
    /// still loading, and an Enter typed then is dropped (7/7 saved failures).
    /// It is not ready while its NATIVE loading block shows, matched by
    /// structure: the header, one line, `Resuming session…`, then the
    /// composer, with no status line under it. Words anywhere else never
    /// hold it (reviewer P1-R1 round 1, reproduced live by validator: a
    /// transcript quoting the phrase held every delivery).
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn a_resuming_codex_is_not_ready_only_while_its_native_loading_block_shows() {
        let c = super::startup_confirmation().unwrap();
        let ready = |screen: &str| crate::backends::shared::startup_already_ready(screen, &c);
        assert!(!ready(RESUMING_LOADING), "the placeholder while loading is not ready");
        assert!(!ready(RESUMING_DIR), "nor once the header shows the folder");
        let after_shell = format!("ubuntu in ~/b47r1-ws\n\u{276f} codex resume 01a1\n{RESUMING_LOADING}");
        assert!(!ready(&after_shell), "the capture's history above it changes nothing");
        assert!(ready(RESUMED_QUOTING), "a transcript that quotes the phrase, even byte for byte, is loaded");
        assert!(ready(&format!("{RESUMED_QUOTING}{RESUMED_MIDTURN_TAIL}")), "the mid-turn resume, loaded");
        // A reply that reproduces the whole native block above the composer
        // is still loaded: a loaded composer has its status line under it.
        let replayed = "\u{2022} here it is:\n  >_ OpenAI Codex (v0.166.0)\n     loading\n  Resuming session\u{2026}\n\n\u{203a} Ask Codex to do anything\n\n  GPT-6.1-Sol medium \u{b7} ~/b47r1-ws\n  ? for shortcuts\n";
        assert!(ready(replayed), "a quoted block over a loaded composer");
        // The block must be whole and directly over the LAST composer.
        assert!(ready(&RESUMING_LOADING.replace("     loading\n", "")), "no header line: not the native block");
        assert!(ready(&format!("{RESUMING_LOADING}\u{2022} later work\n\n\u{203a} Ask Codex to do anything\n  GPT-6.1-Sol medium \u{b7} ~/w\n  ? for shortcuts\n")), "an older block above later work");
        assert!(!ready("  >_ OpenAI Codex (v0.166.0)\n     loading\n  Resuming session\u{2026}\n"), "no composer yet: not ready either way");
    }

    /// Board #28, measured on codex-cli 0.166.0: `/new` fires no hook and
    /// writes no rollout; the new session opens at its first prompt, which
    /// fires SessionStart {source: "startup"} with the NEW session_id before
    /// UserPromptSubmit. Registering it moves the recorded id at that first
    /// prompt rather than at its Stop.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn the_new_sessions_start_is_registered() {
        assert!(codex_hooks("n")["SessionStart"].is_array());
    }
    /// Board #362 c, the SENTENCE alone (review P1-B: kept apart from the
    /// whole-screen evidence): codex-cli 0.154.0's expired-credential block,
    /// de-wrapped as `person_paint` joins it. Another status, another host,
    /// no request id, a message bullet or a stamp is not it.
    #[test]
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    fn the_401_is_exactly_codexs_bedrock_auth_block() {
        let real = "■ unexpected status 401 Unauthorized: Authentication failed: Please make sureyour API Key is valid., url:https://bedrock-runtime.us-west-2.amazonaws.com/openai/v1/responses, request id:389cc17d-bf5d-409b-ba80-102270246c79";
        assert!(super::bedrock_401(real));
        for bad in [
            real.replace("401 Unauthorized", "403 Forbidden"),
            real.replace("bedrock-runtime", "api.example"),
            real.replace("389cc17d-bf5d-409b-ba80-102270246c79", "pending"),
            real.replace('■', "•"),
            format!("[tmm chat 2026-10-14 11:27] orchestrator: {real}"),
        ] {
            assert!(!super::bedrock_401(&bad), "{bad}");
        }
    }

    use super::*;

    /// The catalog the user's config points at is the authoritative model
    /// list (board #231): its slugs are the list, any other spelling — the
    /// exact class the runtime endpoint rejects — fails at save time, and a
    /// home with no catalog degrades to accept-all. The home is the
    /// per-process test dir, never the developer's real `~/.codex`. Asserted
    /// on `model_list` directly: `models::list` caches per backend (600 s),
    /// and warming that cache here would couple test order.
    #[test]
    fn models_are_the_catalog_slugs_of_the_users_config() {
        let home = codex_user_home();
        assert_eq!(model_list(), Err(super::super::ModelReason::NotListed), "no config yet — no list");

        // A config with no catalog (board #70): codex's own catalogue for the
        // config (`codex debug models`) is offered as SUGGESTIONS — a custom
        // provider may serve more than codex lists, so it never refuses.
        std::fs::write(home.join("config.toml"), "model = \"gpt-6.1-sol\"\nmodel_provider = \"ust\"\n").unwrap();
        cli_stand_in::answer(Ok(vec!["gpt-6-astra".into(), "gpt-6.1-sol".into()]));
        assert_eq!(model_list(), Ok((vec!["gpt-6-astra".into(), "gpt-6.1-sol".into()], super::super::ModelKind::Suggestions)));
        assert_eq!(cli_stand_in::asked(), Some("model = \"gpt-6.1-sol\"\nmodel_provider = \"ust\"\n".to_string()), "codex is asked about the config as it is");
        // A CLI that cannot answer is a FAILURE the picker shows, never a
        // catalogue: typed ids stay accepted (AC3).
        cli_stand_in::answer(Err(super::super::ModelReason::CliFailed));
        assert_eq!(model_list(), Err(super::super::ModelReason::CliFailed));
        cli_stand_in::asked();
        // ...and its model IS the baseline default (board #511).
        assert_eq!(baseline_model(), Ok(Some("gpt-6.1-sol".to_string())));

        let catalog = home.join("models.json");
        std::fs::write(
            &catalog,
            r#"{"models":[{"slug":"global.openai.gpt-6-astra"},{"slug":"global.openai.gpt-5.6-sol"}]}"#,
        )
        .unwrap();
        std::fs::write(
            home.join("config.toml"),
            format!("model = \"global.openai.gpt-6-astra\"\nmodel_catalog_json = {:?}\n", catalog),
        )
        .unwrap();
        assert_eq!(
            model_list(),
            Ok((vec!["global.openai.gpt-6-astra".into(), "global.openai.gpt-5.6-sol".into()], super::super::ModelKind::Authoritative))
        );
        // A catalogue named but missing is a FAILURE, not stock codex.
        std::fs::write(home.join("config.toml"), format!("model_catalog_json = {:?}\n", home.join("gone.json"))).unwrap();
        assert_eq!(model_list(), Err(super::super::ModelReason::Unreadable));

        assert_eq!(cli_stand_in::asked(), None, "a named catalogue is read, codex is not run");

        // Authoritative, so read whole or not at all (board #511).
        assert_eq!(catalog_slugs_whole("not json"), None);
        assert_eq!(catalog_slugs_whole(r#"{"models":"nope"}"#), None);
        assert_eq!(catalog_slugs_whole(r#"{"models":[{"slug":"a"},{"name":"no slug"}]}"#), None, "one bad entry, no list");

        // Leave the home catalog-less: sibling tests share the per-process
        // dir and must keep seeing "no authoritative list".
        std::fs::remove_file(home.join("config.toml")).unwrap();
    }

    /// Board #70 S1 (validator): the cache keys a codex list on a DIGEST of
    /// the config, never its text: a config can carry credentials, and no
    /// config enters the cache (agents-overview.md § Model catalogue). The
    /// same text is the same stamp; any change is another.
    #[test]
    fn the_list_stamp_is_a_digest_never_the_config() {
        let home = codex_user_home();
        let a = "model_provider = \"ust\"\n# SENTINEL-c0ffee-secret\n";
        std::fs::write(home.join("config.toml"), a).unwrap();
        let stamp = model_list_stamp().expect("a readable config has a stamp");
        assert!(!stamp.contains("SENTINEL") && !stamp.contains("ust"), "the stamp holds no config text: {stamp}");
        assert_eq!(stamp.len(), 64, "a sha-256 hex digest");
        assert_eq!(model_list_stamp(), Some(stamp.clone()), "same text, same stamp");
        std::fs::write(home.join("config.toml"), "model_provider = \"amazon-bedrock-runtime\"\n").unwrap();
        assert_ne!(model_list_stamp(), Some(stamp), "a provider switch is another stamp");
        std::fs::remove_file(home.join("config.toml")).unwrap();
        assert_eq!(model_list_stamp(), None, "no config, no stamp");
    }

    /// Board #70 review R1, through the real config file: the stamp a list
    /// is stored under is the one of the text it was derived from. The
    /// config changes from UST to Bedrock WHILE codex is being asked; the
    /// answer is UST's and says so, and the Bedrock config now on disk has
    /// another stamp, so the cache cannot hand UST's list to it.
    #[test]
    fn the_stamp_and_the_list_come_from_one_read() {
        let home = codex_user_home();
        let ust = "model_provider = \"ust\"\n";
        let bedrock = "model_provider = \"amazon-bedrock-runtime\"\n";
        std::fs::write(home.join("config.toml"), ust).unwrap();
        cli_stand_in::answer(Ok(vec!["gpt-6.1-sol".into()]));
        cli_stand_in::rewrite_during_ask(bedrock);
        let (stamp, list) = model_list_stamped();
        assert_eq!(cli_stand_in::asked().as_deref(), Some(ust), "codex was asked about the text that was read");
        assert_eq!(std::fs::read_to_string(home.join("config.toml")).unwrap(), bedrock, "the file changed during the ask");
        assert_eq!(list, Ok((vec!["gpt-6.1-sol".to_string()], super::super::ModelKind::Suggestions)));
        assert_eq!(stamp, Some(stamp_of(ust)), "stored under the config it came from");
        assert_ne!(model_list_stamp(), stamp, "the config on disk now looks up another entry");
        cli_stand_in::answer(Err(super::super::ModelReason::CliFailed));
        std::fs::remove_file(home.join("config.toml")).unwrap();
    }

    /// `codex debug models` on codex-cli 0.166.0 (board #70): the ids codex
    /// offers are the `visibility: "list"` slugs, in its order; `hide` ones
    /// (internal reviewers, experiments) are not offered. Read whole: an
    /// entry without a string slug or visibility is an answer this parser
    /// does not know, so there is no list rather than a shorter one.
    #[test]
    fn debug_models_offers_the_listed_slugs_whole_or_nothing() {
        let measured = br#"{"models":[{"slug":"gpt-6-astra","visibility":"list","base_instructions":"..."},{"slug":"gpt-6.1-sol","visibility":"list"},{"slug":"codex-auto-review","visibility":"hide"},{"slug":"gpt-5.5","visibility":"list"}]}"#;
        assert_eq!(debug_model_ids(measured), Some(vec!["gpt-6-astra".to_string(), "gpt-6.1-sol".to_string(), "gpt-5.5".to_string()]));
        assert_eq!(debug_model_ids(b"not json"), None);
        assert_eq!(debug_model_ids(br#"{"models":[]}"#), None, "nothing to offer");
        assert_eq!(debug_model_ids(br#"{"models":[{"slug":"a","visibility":"hide"}]}"#), None, "nothing listed");
        assert_eq!(debug_model_ids(br#"{"models":[{"slug":"a","visibility":"list"},{"visibility":"list"}]}"#), None, "one entry without a slug");
        assert_eq!(debug_model_ids(br#"{"models":[{"slug":"a","visibility":"list"},{"slug":"b"}]}"#), None, "one entry without a visibility");
    }

    /// The measured 0.153.4 sub-agent shapes (board #169): a child's event is
    /// told apart by `agent_id`; the parent's identical-looking prompt has no
    /// such field; a child's end is `SubagentStop`, which is NOT a completion
    /// of the window's turn; the parent's `Stop` carries the reply body.
    #[test]
    fn subagent_threads_are_recognised_by_agent_id_and_never_end_the_turn() {
        let child = serde_json::json!({
            "session_id": "01a08e9b-b7d8-root", "turn_id": "01a08e9b-c9d1",
            "hook_event_name": "UserPromptSubmit",
            "agent_id": "01a08e9b-c9b0-7aa0-b09d-74139bb08191", "agent_type": "default",
            "prompt": "Reply with exactly the word PONG and nothing else."
        });
        assert_eq!(subagent_thread(&child), Some("01a08e9b-c9b0-7aa0-b09d-74139bb08191"));
        assert!(is_user_prompt_submit(&child), "still a prompt event — the door decides what to do with it");

        let parent = serde_json::json!({
            "session_id": "01a08e9b-b7d8-root", "turn_id": "01a08e9b-b801",
            "hook_event_name": "UserPromptSubmit",
            "prompt": "Use the spawn_agent tool …"
        });
        assert_eq!(subagent_thread(&parent), None);

        let stop = serde_json::json!({
            "session_id": "01a08e9b-b7d8-root", "hook_event_name": "SubagentStop",
            "agent_id": "01a08e9b-c9b0-7aa0-b09d-74139bb08191", "agent_type": "default",
            "agent_transcript_path": "/x/sessions/…/rollout-…-c9b0….jsonl", "stop_hook_active": false
        });
        assert_eq!(subagent_thread(&stop), Some("01a08e9b-c9b0-7aa0-b09d-74139bb08191"));
        assert!(normalize_kind(stop.as_object().unwrap()).is_err(), "a child's stop is not the window's turn end");

        let parent_stop = serde_json::json!({
            "session_id": "01a08e9b-b7d8-root", "hook_event_name": "Stop",
            "stop_hook_active": false, "last_assistant_message": "PONG"
        });
        assert_eq!(subagent_thread(&parent_stop), None);
        assert_eq!(normalize_kind(parent_stop.as_object().unwrap()), Ok("completed"));
    }
    #[test]
    fn a_picker_is_read_by_its_bottom_key_hints_and_a_composer_is_not() {
        // Screens captured on codex-cli 0.166.0 (live-check codex-picker, #66).
        let new = "  Worked for 2s • 23:43\n\n  Where should the new conversation run?\n\n\u{203a} 1. Use current Git worktree  Keep using the current working directory\n  2. Create new Git worktree   Create a separate checkout of this repository in\n                               another directory\n\n  enter select · esc back\n\n";
        let model = "  Select Model and Effort\n\u{203a} 1. GPT-6.1-Sol (current)  Latest workhorse model for coding and everyday work.\n\u{2193}\n  enter select · esc back\n";
        let resume = " Resume a previous session\n No sessions yet\n\u{2500}\u{2500}\u{2500}\n enter resume   esc exit   ^c exit   tab focus   \u{2190}/\u{2192} option\n ^o comfy   ^t preview   ^e exp   \u{2191}/\u{2193} browse\n";
        // Round 1 (validator's note 10): /experimental's footer leads with `space`.
        let experimental = "  Experimental features\n  Loading server experiments\u{2026}\n\n\n  space toggle \u{b7} enter save \u{b7} esc save/close\n";
        assert!(picker_open(new) && picker_open(model) && picker_open(resume) && picker_open(experimental));
        let idle = "\u{203a} Ask Codex to do anything\n\n  GPT-6.1-Sol high · Context 0% used · /work/live · 01a1\u{2026}\n  ? for shortcuts                                      \u{26a0} 1 warning · f2 to view\n";
        let after_escape = "\u{203a} Ask Codex to do anything\n\n  GPT-6.1-Sol high · Context 0% used · /work/live · Reply with picked\n  esc again to edit previous message\n";
        // The picker's own words quoted in the transcript, above a composer.
        let quoted = "\u{2022} codex paints `enter select · esc back` under a picker\n\n\u{203a} Ask Codex to do anything\n\n  GPT-6.1-Sol high · Context 0% used · /work/live\n  ? for shortcuts\n";
        // A running turn, with a queued line (validator's menu-guard capture).
        let busy = "\u{2022} Working (1s \u{2022} esc to interrupt)\n\n\u{2022} Queued follow-up inputs\n  \u{21b3} /auditguard @probe\n    shift+\u{2190} edit last queued message\n\n\u{203a} Ask Codex to do anything\n\n  GPT-6.1-Sol high \u{b7} Context 3% used \u{b7} /work/live\n  ? for shortcuts\n";
        let quoted_shape = "\u{2022} the footer reads: space toggle \u{b7} enter save \u{b7} esc save/close\n\n\u{203a} Ask Codex to do anything\n\n  GPT-6.1-Sol high \u{b7} Context 0% used \u{b7} /work/live\n  ? for shortcuts                                      \u{26a0} 1 warning \u{b7} f2 to view\n";
        assert!(!picker_open(idle) && !picker_open(after_escape) && !picker_open(quoted) && !picker_open(busy) && !picker_open(quoted_shape));
        // Round 2 (reviewer): the status line ends with the thread title, a
        // person's words; one that reads `esc back` is still a status line.
        let titled = "\u{203a} Ask Codex to do anything\n\n  GPT-6.1-Sol high \u{b7} Context 0% used \u{b7} /work/live \u{b7} esc back\n";
        let combined = "\u{203a} Ask Codex to do anything\n\n  GPT-6.1-Sol high \u{b7} Context 0% used \u{b7} /work/live\n  esc again to edit previous message                \u{26a0} 1 warning \u{b7} f2 to view\n";
        assert!(!picker_open(titled) && !picker_open(combined));
    }

    /// Board #220, ruling 220-15: `composer_ready` is codex's loaded composer
    /// by structure. False on validator-2's real codex 0.166.0 frames in a
    /// folder named after the marker (note 70: an UNKNOWN id's bootstrap edge,
    /// its loading block, its exit; note 69: the provider mismatch's edge and
    /// loading block) and on note 16's refusal shell; true on real resumed
    /// frames (a titled thread; an untitled one; 44 columns; a long folder).
    /// Red with the marker-anywhere rule: every shell frame below is "ready".
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn composer_ready_is_codexs_own_loaded_composer_never_a_shell_prompt() {
    const UNKNOWN_SHELL_EDGE: &str = "fixture:/work/v220-width.Rfrmfn/Ask Codex to do anything$ codex resume 12345678-2def-4abc-9f02-001122334455 --no-daemon -c 'model_provider=\"fixture\"' -c 'tui.status_line=[\"model-with-reasoning\", \"context-used\", \"current-dir\", \"thread-title\"]'; printf '\\nFIXTURE_CODEX_EXIT=%s\\n' \"$?\"\n";
    const UNKNOWN_LOADING: &str = "  >_ OpenAI Codex (v0.166.0)\n     /work/v220-width.Rfrmfn/Ask Codex to do anything\n  Resuming session…\n\n› Ask Codex to do anything\n\n  ? for shortcuts\n";
    const UNKNOWN_SHELL_EXIT: &str = "fixture:/work/v220-width.Rfrmfn/Ask Codex to do anything$ codex resume 12345678-2def-4abc-9f02-001122334455 --no-daemon -c 'model_provider=\"fixture\"' -c 'tui.status_line=[\"model-with-reasoning\", \"context-used\", \"current-dir\", \"thread-title\"]'; printf '\\nFIXTURE_CODEX_EXIT=%s\\n' \"$?\"\nERROR: No saved session found with ID 12345678-2def-4abc-9f02-001122334455. Run `codex resume` without an ID to choose from existing sessions.\n";
    const MISMATCH_SHELL_EDGE: &str = "fixture:/work/v220-width.G3A792/Ask Codex to do anything$ codex resume 01a25953-7ac3-7643-9ca1-76df5237ae65 --no-daemon -c 'model_provider=\"other\"' -c 'tui.status_line=[\"model-with-reasoning\", \"context-used\", \"current-dir\", \"thread-title\"]'; printf '\\nFIXTURE_CODEX_EXIT=%s\\n' \"$?\"\n";
    const MISMATCH_LOADING: &str = "  >_ OpenAI Codex (v0.166.0)\n     /work/v220-width.G3A792/Ask Codex to do anything\n  Resuming session…\n\n› Ask Codex to do anything\n\n  ? for shortcuts\n";
    const RESUMED_TITLED: &str = "  >_ OpenAI Codex (v0.166.0)\n     /work/v220-title.7fHyjq/project\n\n› Fixture prompt to record a local thread; no live model.\n\n■ {\"error\":{\"message\":\"local fixture completion intentionally refused\",\"type\":\"invalid_request_error\"}}\n\n› Ask Codex to do anything\n\n  gpt-5 default · /work/v220-title.7fHyjq/project · Fixture Thread Has A Title\n  ? for shortcuts                                                                                                                                         ⚠ 2 warnings · f2 to view\n";
    const RESUMED_UNTITLED: &str = "  >_ OpenAI Codex (v0.166.0)\n     /work/v220-title.v74uuh/project\n\n                                                                                     ⣀⣤⣤⣤⣀⣀\n                                                                                  ⣠⣶⣿⣿⣿⣿⣿⣿⣿⣿⣦⣤⣤⣤⣤⣤⣤⡀\n                                                                                ⢀⣾⣿⣿⠿⠋⠉⠉⢉⣭⣿⣿⣿⣿⣿⠿⣿⣿⣿⣿⣷⣄\n                                                                               ⣀⣾⣿⣿⠃ ⣀⣴⣾⣿⣿⡿⠟⠋ ⣀⡀ ⠈⠙⢿⣿⣿⣧\n                                                                            ⣀⣶⣿⣿⣿⣿⡇ ⢸⣿⣿⡿⠛⠉⢀⣠⣴⣿⣿⣿⣷⣦⣀⠈⢻⣿⣿⡇\n                                                                           ⣰⣿⣿⡿⢿⣿⣿⡇ ⢸⣿⣿⢀⣤⣶⣿⣿⣿⠟⠛⠻⣿⣿⣿⣿⣮⣿⣿⡷\n                                                                          ⢰⣿⣿⡟⠁⢸⣿⣿⡇ ⢸⣿⣿⣿⣿⠿⠿⣿⣿⣿⣦⣄⡀⠈⠛⠿⣿⣿⣿⣧⡀\n                                                                          ⣾⣿⣿⠃ ⢸⣿⣿⡇ ⢸⣿⣿⠋⠁  ⠈⠙⢻⣿⣿⣿⣶⣤⡀ ⠹⢿⣿⣷⡄\n                                                                          ⢸⣿⣿⣇ ⠸⣿⣿⣷⣦⣼⣿⣿      ⢸⣿⣿⠻⢿⣿⣿⡇ ⠘⣿⣿⣿\n                                                                          ⠈⢿⣿⣿⣦⡀⠈⠛⠿⣿⣿⣿⣿⣄⡀  ⢀⣠⣼⣿⣿  ⣿⣿⡇  ⣿⣿⣿⠇\n                                                                            ⢻⣿⣿⣿⣷⣦⣀⠈⠙⠻⣿⣿⣿⣶⣶⣿⣿⣿⣿⣿  ⣿⣿⡇ ⣠⣿⣿⣿\n                                                                            ⢸⣿⣿⡿⢿⣿⣿⣿⣦⣠⣴⣿⣿⣿⡿⠟⠋⢸⣿⣿  ⣿⣿⣷⣴⣿⣿⣿⠃\n                                                                            ⠘⣿⣿⣷ ⠈⠛⢿⣿⣿⣿⠿⠋⠉ ⣠⣴⣿⣿⣿  ⣿⣿⣿⣿⣿⠟⠁\n                                                                             ⠻⣿⣿⣿⣤⣀ ⠈⠉ ⢀⣤⣶⣿⣿⣿⠿⠟⠁ ⣰⣿⣿⡟⠋⠁\n                                                                              ⠈⠿⣿⣿⣿⣿⣶⣾⣿⣿⣿⣿⠟⠋⠁  ⣠⣼⣿⣿⡟\n                                                                                 ⠙⠛⠛⠛⠻⠛⢿⣿⣿⣿⣿⣷⣾⣿⣿⣿⡿⠏\n                                                                                        ⠈⠙⠛⠿⠿⠿⠿⠛⠉\n\n› Ask Codex to do anything\n\n  gpt-5 default · Context 0% used · 01a25869-097e-7a31-bf52-e97ca742c408 · /work/v220-title.v74uuh/project · 01a25869-097e-7a31-bf52-e97ca742c408\n  ? for shortcuts                                                                                                                                         ⚠ 2 warnings · f2 to view\n";
    const RESUMED_44: &str = "  >_ OpenAI Codex (v0.166.0)\n     /work/v220-title.v74uuh/project\n\n› Fixture prompt to record a local thread;\n  no live model.\n\n■ {\"error\":{\"message\":\"local fixture\ncompletion intentionally\nrefused\",\"type\":\"invalid_request_error\"}}\n\n› Ask Codex to do anything\n\n  gpt-5 default · 01a25869-097e-7a31-bf52-e…\n  ? for shortcuts                  ⚠ 2 · f2\n";
    const RESUMED_LONG_FOLDER: &str = "  >_ OpenAI Codex (v0.166.0)\n     /work/v220-title.P8NAtn/clients/acme-corporation/platform-services/teammux-gateway\n\n› Fixture prompt to record a local thread; no live model.\n\n■ {\"error\":{\"message\":\"local fixture completion intentionally refused\",\"type\":\"invalid_request_error\"}}\n\n› Ask Codex to do anything\n\n  gpt-5 default · 01a2586a-b239-76f2-8770-0f5377cc0979 · /work/v220-title.P8NAtn/clients/acme-corporation/platform-services/teammux-gateway…\n  ? for shortcuts                                                                                                 ⚠ 2 warnings · f2 to view\n";
        const NOTE16_SHELL: &str = "ERROR: No saved session found with ID 12345678-2def-4abc-9f02-001122334455. Run `codex resume` without an ID to choose from existing sessions.\n\nFIXTURE_CODEX_EXIT=1\nfixture:/tmp/v220.na6MzV/Ask Codex to do anything$\n";
        for (what, frame) in [("unknown id, shell edge", UNKNOWN_SHELL_EDGE), ("unknown id, loading", UNKNOWN_LOADING), ("unknown id, exit", UNKNOWN_SHELL_EXIT), ("provider mismatch, shell edge", MISMATCH_SHELL_EDGE), ("provider mismatch, loading", MISMATCH_LOADING), ("note 16 shell", NOTE16_SHELL)] {
            assert!(!super::composer_ready(frame), "{what}");
        }
        for (what, frame) in [("titled", RESUMED_TITLED), ("untitled", RESUMED_UNTITLED), ("44 columns", RESUMED_44), ("long folder", RESUMED_LONG_FOLDER)] {
            assert!(super::composer_ready(frame), "{what}");
        }
    }

