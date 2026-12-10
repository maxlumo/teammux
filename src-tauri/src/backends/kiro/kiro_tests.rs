//! kiro's tests, moved verbatim from kiro.rs (board #202: a move-only commit that makes room in that file).
    /// kiro-cli screens as captured live: 2.18.1 (2026-09-03, board #10 in
    /// kirocrew) and 2.32.0 `--agent-engine v3` (the #436 rig,
    /// `capture-pane -p -J -S -8` 200 ms after the paste). The picker is
    /// recognised by its own footer, never by a running turn's "esc to
    /// cancel".
    #[test]
    fn the_picker_is_recognised_by_its_footer_only() {
        let v2_18 = "[tmm chat] human: @kiro [board #10] hello there\n\
                     @runtime/kirocrew-artifact.json\n\
                     ────────────────\n\
                      esc to cancel · ↵ to select\n";
        assert!(super::picker_open(v2_18));
        let v2_32 = "  post the result. \n\
                     @docs/m3-g2-engineering-appendix.md\n\
                     ──────────────────────────────────────────────────────────────\n \
                     esc to cancel · ↵ to select\n";
        assert!(super::picker_open(v2_32));
        let streaming = "⠹ Thinking... (esc to cancel)\n\
                         ● 8 MCP failures — see /mcp\n\
                          Kiro is working · Type to steer · Ctrl+S to queue\n";
        assert!(!super::picker_open(streaming), "a running turn is not a picker");
        assert!(!super::picker_open("[tmm chat] human: @zzqx hello there\n"), "no match, no picker");
        assert!(!super::picker_open(""));
    }
    use super::*;

    /// Owner, 2026-11-04: a new managed kiro ran `auto`, not the user's
    /// `chat.defaultModel`, and other user settings were not there. The home
    /// is the user's settings with ours on top; the engine is always the
    /// door's, so a user's `v3` cannot make a v2 line park on "Trust this
    /// workspace?" (measured on kiro-cli 2.37.1).
    #[test]
    fn a_home_forks_the_user_settings_and_ours_win() {
        let user: serde_json::Map<String, Value> = serde_json::from_value(json!({
            "chat.defaultModel": "claude-opus-5.5",
            "chat.agentEngine": "v3",
            "chat.disableTrustAllConfirmation": false,
            "chat.modelPicker.lastUsed": { "claude-opus-5.5": 1 },
            "chat.someUserPref": "kept",
        })).unwrap();
        let s = kiro_settings_from(Some(&user), "v2", "queue", "");
        assert_eq!(s[DEFAULT_MODEL_KEY], json!("claude-opus-5.5"), "unpinned = the user's default");
        assert_eq!(s[ENGINE_KEY], json!("v2"), "the engine is the door's, never the user's");
        assert_eq!(s["chat.disableTrustAllConfirmation"], json!(true), "a canonical key wins");
        assert_eq!(s["chat.someUserPref"], json!("kept"), "everything else is forked");
        assert_eq!(s["chat.modelPicker.lastUsed"], json!({ "claude-opus-5.5": 1 }));
        assert_eq!(s[INTERRUPT_KEY], json!("queue"));

        let s = kiro_settings_from(Some(&user), "v3", "steer", " claude-sonnet-5.5 ");
        assert_eq!(s[DEFAULT_MODEL_KEY], json!("claude-sonnet-5.5"), "a pin wins");
        assert_eq!(s[ENGINE_KEY], json!("v3"));
        assert_eq!(s[INTERRUPT_KEY], json!("steer"));

        let s = kiro_settings_from(None, "v2", "queue", "");
        assert!(s.get(DEFAULT_MODEL_KEY).is_none(), "no user default, no pin: kiro's own default");
        assert_eq!(s[ENGINE_KEY], json!("v2"));
    }

    /// The baseline default reads the same carry; the repair path at every
    /// start keeps the home's declared engine (board #226) and follows the user's default.
    #[test]
    fn the_baseline_and_the_repair_path_follow_the_user_default_and_keep_the_declared_engine() {
        let path = kiro_user_settings_path();
        std::fs::write(&path, r#"{"chat.defaultModel":"claude-opus-5.5","chat.agentEngine":"v3"}"#).unwrap();
        assert_eq!(baseline_model(), Ok(Some("claude-opus-5.5".into())));

        let home = crate::config::test_scratch("tmm-kiro-fork-repair");
        std::fs::create_dir_all(home.join("settings")).unwrap();
        std::fs::write(home.join("settings/cli.json"), r#"{"chat.agentEngine":"v3"}"#).unwrap();
        assert!(ensure_kiro_settings(&home, "").unwrap());
        let s: Value = serde_json::from_str(&std::fs::read_to_string(home.join("settings/cli.json")).unwrap()).unwrap();
        assert_eq!(s[ENGINE_KEY], json!("v3"), "a home's declared v3 is KEPT whatever the door says (board #226)");
        assert_eq!(s[DEFAULT_MODEL_KEY], json!("claude-opus-5.5"), "unpinned = the user's default");
        assert!(!ensure_kiro_settings(&home, "").unwrap(), "idempotent");

        std::fs::write(&path, "not json").unwrap();
        assert_eq!(baseline_model(), Err(crate::backends::ModelReason::Invalid));
        std::fs::remove_file(&path).unwrap();
        assert_eq!(baseline_model(), Ok(None), "no user file: kiro's own default");
        assert!(ensure_kiro_settings(&home, "").unwrap(), "the carried default goes with the user's");
        let s: Value = serde_json::from_str(&std::fs::read_to_string(home.join("settings/cli.json")).unwrap()).unwrap();
        assert!(s.get(DEFAULT_MODEL_KEY).is_none());
        std::fs::remove_dir_all(&home).ok();
    }

    /// Board #362 c, the SENTENCE alone (review P1-B: kept apart from the
    /// whole-screen evidence, `recovery::tests`): the image refusal is exactly
    /// kiro's sentence under a measured head glyph, the pixel limit as digits
    /// (2000 in the real paint, 3000 in kiro's own log), a Request ID uuid and
    /// the closing paren; a hard wrap is a space. A rewording, no id, a word
    /// for the number, prose around it or a quote stamp is not it.
    #[test]
    fn the_image_refusal_is_exactly_kiros_sentence() {
        let s = "At least one of the image dimensions exceed max allowed size for many-image requests";
        assert!(image_too_large(&format!("• {s}: 2000 pixels (Request ID: 1336b8d6-2439-48cc-baa1-958338597643)")));
        assert!(image_too_large(&format!("• {s}: 3000 pixels (Request ID: 3c60ad4b-3654-47c8-aeb0-146c2a910433)")));
        assert!(image_too_large(&format!("● {s}:\n  3000 pixels (Request ID:\n  3c60ad4b-3654-47c8-aeb0-146c2a910433)")), "the 2.22.1 glyph, wrapped");
        for bad in [
            format!("• {s}: 3000 pixels."),
            format!("• {s}: many pixels (Request ID: 3c60ad4b-3654-47c8-aeb0-146c2a910433)"),
            format!("• {s}: 3000 pixels (Request ID: not-a-uuid)"),
            format!("• {s}: 3000 pixels (Request ID: 3c60ad4b-3654-47c8-aeb0-146c2a910433) and more"),
            format!("• I saw: {s}: 3000 pixels (Request ID: 3c60ad4b-3654-47c8-aeb0-146c2a910433)"),
            format!("› [tmm chat 2026-10-15 14:15] orchestrator: {s}: 3000 pixels (Request ID: 3c60ad4b-3654-47c8-aeb0-146c2a910433)"),
            format!("{s}: 3000 pixels (Request ID: 3c60ad4b-3654-47c8-aeb0-146c2a910433)"),
        ] {
            assert!(!image_too_large(&bad), "{bad}");
        }
    }

    /// Board #384 (reviewer P1-C): kiro's two recipe migrations go through
    /// the recipe's one door, the read INSIDE the home's section. Each starts
    /// while a team move holds the section; the move lands; the migration's
    /// own change lands after it, and the move survives (a migration that read
    /// the recipe before the section would write the old team back).
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn a_recipe_migration_waits_for_a_team_move_and_keeps_it() {
        use crate::projects::recipe::{recipe_section, update_in};
        let home = crate::config::test_scratch("tmm-kiro-mig").join(".tmm/agents/dev");
        std::fs::create_dir_all(home.join("agents")).unwrap();
        let cfg = home.join("agents").join("dev.json");
        std::fs::write(&cfg, r#"{"name":"dev","prompt":"p","hooks":{}}"#).unwrap();
        let read = || -> Value { serde_json::from_str(&std::fs::read_to_string(home.join("launch.json")).unwrap()).unwrap() };
        let race = |cmd: &str, migrate: fn(&Path, &Path) -> bool| {
            std::fs::write(home.join("launch.json"), json!({ "backend": "kiro", "cmd": cmd, "team": "" }).to_string()).unwrap();
            let held = recipe_section(&home);
            let worker = { let (h, c) = (home.clone(), cfg.clone()); std::thread::spawn(move || migrate(&h, &c)) };
            crate::test_wait::until("the migration is blocked on the section", std::time::Duration::from_secs(10), || crate::projects::recipe::recipe_waiters(&home) == 1);
            assert!(!worker.is_finished(), "the migration waits for the section");
            update_in(&held, |r| r.as_mut().unwrap()["team"] = json!("squad")).unwrap();
            drop(held);
            assert!(worker.join().unwrap(), "and then migrates");
            read()
        };
        let after = race("command kiro-cli chat --agent dev --model claude-haiku-4.5 --trust-all-tools", |h, c| migrate_launch_model(h, c).unwrap());
        assert_eq!(after["team"], "squad", "the move survives the model migration");
        assert!(!after["cmd"].as_str().unwrap().contains("--model"), "{after}");
        // The engine line: the home DECLARES v3 (board #226: the agent's own settings key), so a line without the flag
        // has to change.
        std::fs::create_dir_all(home.join("settings")).unwrap();
        std::fs::write(home.join("settings").join("cli.json"), json!({ ENGINE_KEY: "v3" }).to_string()).unwrap();
        let flag = engine_flag(&home, None);
        let start = "command kiro-cli chat --agent dev --trust-all-tools";
        let after = race(start, |h, _| reconcile_recipe_engine(&crate::projects::recipe::recipe_section(h), h, None).unwrap());
        assert_eq!(after["team"], "squad", "the move survives the engine reconcile");
        assert_eq!(after["cmd"].as_str(), reconcile_engine_in(start, &flag).as_deref());
        let _ = std::fs::remove_dir_all(home.parent().unwrap().parent().unwrap().parent().unwrap());
    }

    /// Board #271: panes captured on kiro-cli 2.22.1 v3 (capture-pane -p).
    #[test]
    fn the_live_input_mode_is_read_off_the_screen() {
        let busy_queue = "● Shell sleep 40\n────\nkiro · Claude Opus 5.5 · high · ◔ 1% · Midway: expired   /tmp/steer/ws\n›  Kiro is working · Type to queue · Ctrl+S to steer\n";
        let busy_steer = "kiro · Claude Opus 5.5 · high · ◑ 35%\n›  Kiro is working · Type to steer · Ctrl+S to queue\n";
        let idle = "────\nkiro · Claude Opus 5.5 · high · ◔ 1%\n›  ask a question or describe a task ↵\n                                       /sessions to resume · /copy to clipboard\n";
        assert_eq!(live_input_mode(busy_queue), Some("queue"));
        assert_eq!(live_input_mode(busy_steer), Some("steer"));
        assert_eq!(live_input_mode(idle), None, "idle kiro paints no mode");
        // Older build (vitals.rs fixture): no `›`, one leading space.
        assert_eq!(live_input_mode(" Kiro is working · Type to queue · Ctrl+S to steer\n"), Some("queue"));
        // A Ctrl+S confirmation, idle; it outranks the footer.
        let switched = format!("● Switched to Steer mode\n\n{idle}");
        assert_eq!(live_input_mode(&switched), Some("steer"));
        assert_eq!(live_input_mode(&format!("● Switched to Queue mode\n{busy_steer}")), Some("queue"),
            "the confirmation is read first (orchestrator, #271)");
        // Only the bottom-most confirmation counts.
        assert_eq!(live_input_mode("● Switched to Steer mode\nx\n● Switched to Queue mode\n"), Some("queue"));
    }

    /// Board #346: the same screens on kiro-cli 2.28.0, captured on this host
    /// with `tmux capture-pane -p -J -S -0 | cat -A` (builder, 2026-10-12).
    /// The toast's bullet is U+2022 where 2.22.1 painted U+25CF, and the
    /// footer carries an elapsed segment the old prefix never allowed for —
    /// each one alone was enough to make `switch_input_mode` time out with
    /// "the pane did not confirm <mode> mode" while the pane had switched.
    #[test]
    fn kiro_2_28_toast_and_footer_are_read() {
        // Idle, the toast is the only evidence there is.
        let idle = "Default · claude-opus-5 · thinking · high · ◔ 2% · Midway: 6h 10m    /tmp\n\n›  ask a question or describe a task ↵\n                       /sessions to resume · /copy to clipboard\n";
        assert_eq!(live_input_mode(idle), None, "idle kiro still paints no mode");
        assert_eq!(live_input_mode(&format!("• Switched to Steer mode\n{idle}")), Some("steer"));
        assert_eq!(live_input_mode(&format!("• Switched to Queue mode\n{idle}")), Some("queue"));
        // Busy, the footer is — with the elapsed time between label and hints.
        assert_eq!(live_input_mode("›  Kiro is working · 1m 27s · Type to steer · Ctrl+S to queue\n"), Some("steer"));
        assert_eq!(live_input_mode("›  Kiro is working · 19s · Type to queue · Ctrl+S to steer\n"), Some("queue"));
        // The queued-count line kiro paints above that footer in queue mode
        // is not a mode: it counts messages, and its own word is "queued".
        assert_eq!(live_input_mode(" ◇ 1 message queued · ctrl+x expand\n"), None);
        assert_eq!(live_input_mode("◇ 2 messages queued · ctrl+x expand\n"), None);
        let queued = " ◇ 1 message queued · ctrl+x expand\n›  Kiro is working · 32s · Type to queue · Ctrl+S to steer\n";
        assert_eq!(live_input_mode(queued), Some("queue"), "the footer still answers");
        // The bullet set is closed (reviewer's P1 on the first tip): the two
        // measured glyphs and the four of kiro's own family, nothing else.
        assert_eq!(TOAST_BULLETS, ['●', '•', '○', '◦', '◆', '◇']);
        for bullet in TOAST_BULLETS {
            assert_eq!(live_input_mode(&format!("{bullet} Switched to Steer mode\n")), Some("steer"), "{bullet}");
        }
        for other in ['*', '-', '+', '#', '>', '›', '|', '"'] {
            assert_eq!(live_input_mode(&format!("{other} Switched to Queue mode\n")), None, "{other} is not a kiro bullet");
        }
    }

    #[test]
    fn a_quoted_mode_line_is_not_the_pane_mode() {
        // The owner's own words, delivered as chat, and tool output reading a pane.
        let chat = "  › [tmm chat 2026-09-29 03:47] human: @builder Switched to Steer mode 我观察到\n    ● Switched to Steer mode\n    Kiro is working · Type to steer · Ctrl+S to queue\n";
        assert_eq!(live_input_mode(chat), None);
        let tool = "● Shell tmux capture-pane -p -t x\n    ╰ output:\n        ● Switched to Queue mode\n        ›  Kiro is working · Type to queue · Ctrl+S to steer\n";
        assert_eq!(live_input_mode(tool), None);
        assert_eq!(live_input_mode("● Switched to Steer mode, then I pressed it again\n"), None, "prose around it");
        assert_eq!(live_input_mode("›  Kiro is working · Type to queue · Ctrl+S to queue\n"), None, "a self-contradiction");
        assert_eq!(live_input_mode("›Kiro is working · Type to steer · Ctrl+S to queue\n"), None);
        assert_eq!(live_input_mode(""), None);
        // Board #346: a bullet is matched by shape, so the two glyphs that
        // carry what was TYPED must stay out — otherwise a person or a
        // delivery saying the sentence would switch the mode by saying it.
        assert_eq!(live_input_mode("›  Switched to Steer mode\n"), None, "kiro's input stamp");
        assert_eq!(live_input_mode("> Switched to Queue mode\n"), None);
        assert_eq!(live_input_mode("  • Switched to Steer mode\n"), None, "indented: not column zero");
        // And the footer is still the footer, not any line that says the word.
        assert_eq!(live_input_mode("›  Type to steer · Ctrl+S to queue\n"), None, "no label");
        assert_eq!(live_input_mode("›  Kiro is working · 19s · press Ctrl+S to steer\n"), None, "one hint only");
    }

    /// v3's post-turn `memory` auto-capture is the housekeeping tool (board
    /// #227); every other tool, in either key spelling, is the agent's work.
    /// #361: the head glyph is a closed set of the two measured glyphs, and
    /// the model name is whatever kiro prints — never a list of models.
    #[test]
    fn high_traffic_takes_a_closed_set_of_head_glyphs_and_any_model_name() {
        assert_eq!(HEAD_GLYPHS, ['●', '•'], "a new glyph is added here ON A MEASUREMENT, with a fixture");
        let id = "ef8dd12f-668e-4cdb-a8a7-7ecc7baa4146";
        let sentence = |name: &str| format!("{name} is experiencing high traffic. Try again, or select another model. (Request ID: {id})");
        for name in ["claude-fable-5.1", "claude-opus-5.5", "Auto", "Claude Sonnet 4.6", "global.openai.gpt-6-astra", "Claude Opus 4.1 (1M context)"] {
            for head in ['●', '•'] {
                assert!(high_traffic(&format!("{head} {}", sentence(name))), "{head} {name}");
            }
        }
        // Names that are not a model name: six words, and a pipe or a slash
        // (a path or a shell line, not a model).
        for name in ["one two three four five six", "claude|opus", "anthropic/claude-opus-5.5", ""] {
            for head in ['●', '•'] {
                assert!(!high_traffic(&format!("{head} {}", sentence(name))), "{head} {name:?}");
            }
        }
        // Any glyph outside the set, no glyph, a glyph glued to the name.
        for head in ['›', '▸', '○', '◦', '◆', '◇', '·', '▪', '◉', '-', '>', '*'] {
            assert!(!high_traffic(&format!("{head} {}", sentence("Auto"))), "{head:?}");
        }
        assert!(!high_traffic(&sentence("Auto")));
        assert!(!high_traffic(&format!("•{}", sentence("Auto"))));
    }

    /// #370: the rate-limit shape is the sentence and nothing else, under the
    /// closed head set — no model name, no lead-in, no tail, a canonical uuid.
    #[test]
    fn too_many_requests_is_exactly_the_sentence_under_a_closed_head() {
        assert_eq!(HEAD_GLYPHS, ['●', '•']);
        let id = "319ae15c-f2d3-4ada-bafc-9b9b20927ea8";
        let sentence = format!("Too many requests, please wait before trying again. (Request ID: {id})");
        for head in HEAD_GLYPHS {
            assert!(too_many_requests(&format!("{head} {sentence}")), "{head}");
            // A hard wrap is a space: the block arrives joined with spaces.
            assert!(too_many_requests(&format!("{head} Too many requests, please wait before trying\n  again. (Request ID:\n  {id})")), "{head}: wrapped");
            for bad in [
                format!("{head} {sentence} "), // trailing space is whitespace: still the block
            ] {
                assert!(too_many_requests(&bad), "{head}: surrounding whitespace is collapsed");
            }
            for (bad, why) in [
                (format!("{head} Note: {sentence}"), "a lead-in"),
                (format!("{head} {sentence}."), "text after"),
                (format!("{head} {}", sentence.replace("Too many", "Too Many")), "capitalised differently"),
                (format!("{head} {}", sentence.replace(',', "")), "no comma"),
                (format!("{head} {}", sentence.replace("(Request ID: ", "(request_id: ")), "the other shape's id key"),
                (format!("{head} {}", sentence.replace(id, "not-a-uuid")), "not a uuid"),
                (format!("{head} {}", sentence.strip_suffix(')').unwrap()), "no close paren"),
                (format!("{head}{sentence}"), "glued to the head"),
            ] {
                assert!(!too_many_requests(&bad), "{head}: {why}");
            }
        }
        assert!(!too_many_requests(&sentence), "no head");
        for head in ['›', '▸', '○', '◦', '◆', '◇', '·', '-', '>'] {
            assert!(!too_many_requests(&format!("{head} {sentence}")), "{head:?}");
        }
        // It is not the high-traffic sentence, and that one is not this.
        assert!(!high_traffic(&format!("• {sentence}")));
        assert!(!too_many_requests(&format!("• Auto is experiencing high traffic. Try again, or select another model. (Request ID: {id})")));
        // transient_error is the one door: the glued form is canonicalised for
        // the older shapes, and this one reads the spaced form.
        assert_eq!(transient_shape(&format!("• {sentence}").replace(" ", ""), &format!("• {sentence}")), Some("too_many_requests"));
    }

    #[test]
    fn memory_is_the_housekeeping_tool() {
        assert!(is_housekeeping_tool(&json!({"hook_event_name":"postToolUse","tool_name":"memory","tool_input":{}})));
        assert!(is_housekeeping_tool(&json!({"hookEventName":"postToolUse","toolName":"memory"})));
        assert!(!is_housekeeping_tool(&json!({"hook_event_name":"postToolUse","tool_name":"execute_bash","tool_input":{"command":"ls"}})));
        assert!(!is_housekeeping_tool(&json!({"hook_event_name":"stop"})));
    }

    /// Board #215 (ruling 215-1 (1)): every managed launch line NAMES its harness on kiro-cli 3+, kiro's documented
    /// skip for its V3 notice ("Kiro CLI skips the prompt when the launch already names a harness",
    /// kiro.dev/docs/cli/agent-harness; cited, not measured: the notice cannot be reached here). '--v2'/'--v3' cannot be
    /// combined with --agent-engine, so every older spelling is replaced. Expected lines are literals.
    #[test]
    fn engine_segment_names_the_harness_and_every_older_line_is_brought_to_it() {
        let three = Some(3);
        assert_eq!(engine_segment_for("v2", three), " --v2", "the default door: V2, named");
        assert_eq!(engine_segment_for("v3", three), " --v3 --trust-workspace");
        assert_eq!(engine_segment_for("anything", three), " --v2", "an unknown engine is v2, named");
        assert_eq!(engine_segment_for("v2", Some(4)), " --v2", "a newer major too");
        let (v2, v3) = (engine_segment_for("v2", three), engine_segment_for("v3", three));
        let base = "command kiro-cli chat --agent dev --trust-all-tools";
        // A line from before #215 that names no harness (the leader's pane): gains it.
        assert_eq!(reconcile_engine_in(base, &v2).as_deref(), Some("command kiro-cli chat --agent dev --trust-all-tools --v2"));
        assert_eq!(reconcile_engine_in(&format!("{base} --effort high"), &v2).as_deref(), Some("command kiro-cli chat --agent dev --trust-all-tools --effort high --v2"));
        assert_eq!(reconcile_engine_in(&format!("{base} --v2"), &v2), None, "already named: idempotent");
        // A #207/#487 v3 line: the documented flag replaces --agent-engine.
        let old_v3 = "command kiro-cli chat --agent dev --trust-all-tools --agent-engine v3 --trust-workspace";
        assert_eq!(reconcile_engine_in(old_v3, &v3).as_deref(), Some("command kiro-cli chat --agent dev --trust-all-tools --v3 --trust-workspace"));
        assert_eq!(reconcile_engine_in("command kiro-cli chat --agent dev --trust-all-tools --agent-engine v3", &v3).as_deref(), Some("command kiro-cli chat --agent dev --trust-all-tools --v3 --trust-workspace"), "a pre-#487 v3 line");
        assert_eq!(reconcile_engine_in(old_v3, &v2).as_deref(), Some("command kiro-cli chat --agent dev --trust-all-tools --v2"), "back to v2: the trust flag goes too");
        assert_eq!(reconcile_engine_in("x --agent-engine v2", &v2).as_deref(), Some("x --v2"));
        // Before a trailing kick (the pre-recipe backfill's first input), both ways, and idempotent.
        let kick = "command kiro-cli chat --agent dev --trust-all-tools kick";
        let k2 = reconcile_engine_in(kick, &v2).unwrap();
        assert_eq!(k2, "command kiro-cli chat --agent dev --trust-all-tools --v2 kick");
        let k3 = reconcile_engine_in(&k2, &v3).unwrap();
        assert_eq!(k3, "command kiro-cli chat --agent dev --trust-all-tools --v3 --trust-workspace kick");
        assert_eq!(reconcile_engine_in(&k3, &v3), None);
        assert_eq!(reconcile_engine_in(&k3, &v2).as_deref(), Some(k2.as_str()));
        assert!(launch_engine_is_v3(&k3) && !launch_engine_is_v3(&k2));
    }

    /// Rulings 215-8, 215-9 (validator notes 33, 36): ONE reader, the system's own lookup on the pane's PATH, no memory.
    /// Stand-in scripts answer `--version`; nothing here runs the machine's kiro.
    #[test]
    fn the_version_is_the_one_the_panes_path_runs_and_is_never_remembered() {
        use std::os::unix::fs::PermissionsExt;
        let dir = crate::config::test_scratch("kiro-215-reader");
        let _ = std::fs::remove_dir_all(&dir);
        let (decoy, real, first) = (dir.join("decoy"), dir.join("real"), dir.join("first"));
        for d in [&decoy, &real, &first] {
            std::fs::create_dir_all(d).unwrap();
        }
        let script = |at: &std::path::Path, body: &str, mode: u32| {
            std::fs::write(at.join("kiro-cli"), format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(at.join("kiro-cli"), std::fs::Permissions::from_mode(mode)).unwrap();
        };
        let on = |dirs: &[&std::path::Path]| std::env::join_paths(dirs.iter().copied().chain([std::path::Path::new("/usr/bin"), std::path::Path::new("/bin")])).unwrap().to_string_lossy().to_string();
        // validator note 33 (1): a NON-executable kiro-cli earlier on the PATH is passed over, as the pane's shell does.
        script(&decoy, "echo 'kiro-cli 2.0.0'", 0o644);
        script(&real, "echo 'kiro-cli 3.8.1'", 0o755);
        assert_eq!(crate::backends::shared::installed_version_on("kiro-cli", &on(&[&decoy, &real]), None).as_deref(), Some("3.8.1"));
        // validator note 36: a kiro-cli earlier on the pane's PATH (beside tmm) is the one read, not a later one.
        script(&first, "echo 'kiro-cli 2.31.0'", 0o755);
        assert_eq!(crate::backends::shared::installed_version_on("kiro-cli", &on(&[&first, &real]), None).as_deref(), Some("2.31.0"));
        // validator note 33 (2): a first refusal is not remembered: the next read asks again and gets the answer.
        let count = dir.join("count");
        script(&first, &format!("n=$(cat '{0}' 2>/dev/null || echo 0); echo $((n+1)) > '{0}'; [ \"$n\" = 0 ] && exit 1; echo 'kiro-cli 3.8.1'", count.display()), 0o755);
        assert_eq!(crate::backends::shared::installed_version_on("kiro-cli", &on(&[&first]), None), None, "the first probe refuses");
        assert_eq!(crate::backends::shared::installed_version_on("kiro-cli", &on(&[&first]), None).as_deref(), Some("3.8.1"), "and the next asks again");
        // The pane's PATH: the launch path puts tmm's own directory before the managed bins and the inherited PATH.
        let lp = crate::backends::shared::launch_path("/usr/bin:/bin");
        let tmm = crate::projects::spawn::tmm_dir().unwrap();
        let parts: Vec<_> = std::env::split_paths(&lp).collect();
        let at = |p: &std::path::Path| parts.iter().position(|x| x == p);
        assert!(at(&tmm).is_some() && at(&tmm) < at(std::path::Path::new("/usr/bin")), "{lp}");
        // A stored line replays under ITS recorded PATH (the very PATH its pane runs with).
        let home = dir.join("home");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(home.join("launch.json"), serde_json::json!({ "backend": "kiro", "cmd": "kiro-cli chat", "env": [["KIRO_HOME", "/h"], ["PATH", on(&[&real])]] }).to_string()).unwrap();
        assert_eq!(replay_path(Some(&home)), on(&[&real]));
        assert_eq!(crate::backends::shared::installed_version_on("kiro-cli", &replay_path(Some(&home)), None).as_deref(), Some("3.8.1"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn fn_body<'a>(src: &'a str, name: &str) -> &'a str {
        let at = src.find(&format!("fn {name}(")).unwrap();
        let rest = &src[at..];
        &rest[..rest.find("\n}\n").unwrap()]
    }

    /// Rulings 215-10 (B), 215-12 (validator note 46): the probe runs in the directory the PANE starts in, so a relative
    /// PATH entry names the pane's own kiro; a stored line's major is read on its recipe's PATH in its workspace and
    /// handed to the pure replay. Stand-in scripts; the machine's kiro is never run.
    #[test]
    fn the_probe_runs_where_the_pane_starts_and_a_replay_is_spelled_for_that_kiro() {
        use std::os::unix::fs::PermissionsExt;
        let root = crate::config::test_scratch("kiro-215-cwd");
        let _ = std::fs::remove_dir_all(&root);
        let (ws, other) = (root.join("ws"), root.join("gatewaycwd"));
        let put = |dir: &std::path::Path, version: &str| {
            std::fs::create_dir_all(dir.join("relbin")).unwrap();
            let f = dir.join("relbin/kiro-cli");
            std::fs::write(&f, format!("#!/bin/sh\necho 'kiro-cli {version}'\n")).unwrap();
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        put(&ws, "2.31.0");
        put(&other, "3.8.1");
        // validator's fixture: one PATH string with a relative entry, two directories, two kiros.
        let path = "relbin:/usr/bin:/bin";
        assert_eq!(crate::backends::shared::installed_version_on("kiro-cli", path, Some(&ws)).as_deref(), Some("2.31.0"), "the pane's own kiro");
        assert_eq!(crate::backends::shared::installed_version_on("kiro-cli", path, Some(&other)).as_deref(), Some("3.8.1"), "another directory, another kiro");
        // A stored kiro line in that workspace, its recipe recording that PATH: read there, spelled for 2.31.0.
        let home = ws.join(".tmm/agents/dev");
        std::fs::create_dir_all(&home).unwrap();
        let v2_named = "command kiro-cli chat --agent dev --trust-all-tools --v2";
        std::fs::write(home.join("launch.json"), serde_json::json!({ "backend": "kiro", "cmd": v2_named, "env": [["PATH", path]] }).to_string()).unwrap();
        assert_eq!(home_major(&home, &ws), Some(2));
        assert_eq!(crate::backends::replayed(crate::backends::Backend::Kiro, v2_named, &home, &ws), "command kiro-cli chat --agent dev --trust-all-tools", "no --v2 for the 2.31.0 the pane runs");
        assert_eq!(crate::backends::relaunch_command("kiro", v2_named, None, &home, &ws, "dev", true), "command kiro-cli chat --agent dev --trust-all-tools", "project up's fresh start too");
        assert_eq!(crate::backends::relaunch_command("codex", v2_named, None, &home, &ws, "dev", true), v2_named, "only kiro is replayed");
        // The same recipe in the other directory names the 3.8.1 there.
        assert_eq!(home_major(&home, &other), Some(3));
        // A recipe of another backend is not probed at all.
        std::fs::write(home.join("launch.json"), r#"{"backend":"codex","cmd":"codex"}"#).unwrap();
        assert_eq!(home_major(&home, &ws), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Ruling 215-12 (validator note 47): the version is an INPUT of the render and of the replay, never fetched by
    /// them; the callers read it before the recipe's section. Literal lines, and the source of the roads.
    #[test]
    fn the_render_takes_the_major_as_an_argument_and_every_caller_reads_it_before_the_section() {
        let def = RegAgent { name: "t".into(), backend: "kiro".into(), model: String::new(), effort: String::new(), input_mode: "queue".into(), omp_tools: false, system: "p".into(), skills: "[]".into(), mcp: "[]".into() };
        let dir = crate::config::test_scratch("kiro-215-render");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // Board #226: a NEW agent takes the default door, V3; the render's own home then declares it.
        assert!(render_kiro(&def, "t", &dir, &dir, "p", &[], Some(3)).unwrap().cmd.ends_with("--trust-all-tools --v3 --trust-workspace"));
        assert!(render_kiro(&def, "t", &dir, &dir, "p", &[], Some(2)).unwrap().cmd.ends_with("--trust-all-tools --agent-engine v3 --trust-workspace"));
        let _ = std::fs::remove_dir_all(&dir);
        // Neither the render nor the pure halves observe anything.
        let kiro = include_str!("../kiro.rs");
        let render = &kiro[kiro.find("pub(crate) fn render_kiro(").unwrap()..];
        let render = &render[..render.find("\n}\n").unwrap()];
        let engine = include_str!("engine.rs");
        for (name, body) in [("render_kiro", render), ("engine_flag", fn_body(engine, "engine_flag")), ("replay_line_for", fn_body(engine, "replay_line_for")), ("reconcile_recipe_engine", fn_body(engine, "reconcile_recipe_engine"))] {
            assert!(!body.contains("installed_major(") && !body.contains("_major(home") && !body.contains("launch_major("), "{name} observes the version itself");
        }
        // Every materialize road reads the major BEFORE it takes the section.
        let spawn = include_str!("../../projects/spawn.rs");
        let spawn = &spawn[..spawn.find("#[cfg(test)]").unwrap()];
        let mut roads = 0;
        for (at, _) in spawn.match_indices("materialize(&section,") {
            let before = &spawn[..at];
            let section = before.rfind("recipe_section(").unwrap();
            let read = before[..section].rfind("let kiro_major = crate::backends::kiro::").expect("a read before the section");
            assert!(before[read..section].lines().count() <= 3, "the read sits right before the section");
            roads += 1;
        }
        assert_eq!(roads, 3, "spawn, refresh, respawn");
    }

    /// Ruling 215-4 (the reviewer's P2-4): the flags are named only on kiro-cli 3 or newer; an older or unreadable
    /// version keeps the line it had before #215, and a named line is brought back to it.
    #[test]
    fn an_older_or_unreadable_kiro_keeps_the_line_it_had() {
        for major in [None, Some(2)] {
            assert_eq!(engine_segment_for("v2", major), "", "{major:?}: no segment for v2, as before #215");
            assert_eq!(engine_segment_for("v3", major), " --agent-engine v3 --trust-workspace", "{major:?}: the #487 v3 spelling");
            let named = "command kiro-cli chat --agent dev --trust-all-tools --v2";
            assert_eq!(reconcile_engine_in(named, &engine_segment_for("v2", major)).as_deref(), Some("command kiro-cli chat --agent dev --trust-all-tools"), "{major:?}");
        }
    }

    /// Ruling 215-5 (validator note 16): a STORED line replayed by the restore's exact resume or by `project up`
    /// (`resume_exact`, `resume_command`) keeps the engine it recorded and is spelled for the installed kiro; the
    /// resume flags follow the named harness.
    #[test]
    fn a_replayed_stored_line_names_the_harness_it_recorded() {
        let v2_old = "command kiro-cli chat --agent dev --trust-all-tools";
        let v3_old = "command kiro-cli chat --agent dev --trust-all-tools --agent-engine v3 --trust-workspace";
        assert_eq!(replay_line_for(v2_old, Some(3)), "command kiro-cli chat --agent dev --trust-all-tools --v2", "a no-flag v2 recipe on kiro 3 gains --v2");
        assert_eq!(replay_line_for(v2_old, Some(2)), v2_old, "unchanged on an older kiro");
        assert_eq!(replay_line_for(v2_old, None), v2_old, "unchanged when the version is unknown");
        // Ruling 215-7 (a): a line THIS build named, replayed on a kiro known to be below 3 (a downgrade), goes back to
        // that kiro's spelling of the same engine; with the major unknown it is replayed as stored.
        let v2_named = "command kiro-cli chat --agent dev --trust-all-tools --v2";
        let v3_named = "command kiro-cli chat --agent dev --trust-all-tools --v3 --trust-workspace";
        assert_eq!(replay_line_for(v2_named, Some(2)), v2_old, "downgrade: --v2 goes");
        assert_eq!(replay_line_for(v3_named, Some(2)), "command kiro-cli chat --agent dev --trust-all-tools --agent-engine v3 --trust-workspace", "downgrade: v3 in the old spelling");
        assert_eq!(replay_line_for(&format!("{v2_named} --effort high kick"), Some(2)), "command kiro-cli chat --agent dev --trust-all-tools --effort high kick");
        assert_eq!(replay_line_for(v2_named, None), v2_named, "unknown: as stored");
        assert_eq!(replay_line_for(v3_named, None), v3_named, "unknown: as stored");
        assert_eq!(replay_line_for(v3_named, Some(3)), v3_named, "kiro 3: idempotent");
        assert_eq!(replay_line_for(v3_old, Some(3)), "command kiro-cli chat --agent dev --trust-all-tools --v3 --trust-workspace", "a v3 recipe stays v3, never crossed to today's door");
        assert_eq!(replay_line_for(v3_old, Some(2)), v3_old);
        assert_eq!(replay_line_for(&format!("{v2_old} kick"), Some(3)), "command kiro-cli chat --agent dev --trust-all-tools --v2 kick");
        // Both resume roads take the replayed line (kiro's resume is pure; the caller replays first, #215 215-12).
        let want = "command kiro-cli chat --agent dev --trust-all-tools --v2";
        assert_eq!(resume_command(&replay_line_for(v2_old, Some(3)), None, None, "dev"), format!("{want} --resume"));
        let home = crate::config::test_scratch("kiro-215-exact");
        std::fs::create_dir_all(home.join("sessions/cli")).unwrap();
        let id = "0d5e2b9c-6c1f-4c3e-9f7a-215215215215";
        std::fs::write(home.join(format!("sessions/cli/{id}.json")), format!(r#"{{"session_id":"{id}","session_state":{{"agent_name":"dev"}}}}"#)).unwrap();
        assert_eq!(resume_exact(&replay_line_for(v2_old, Some(3)), id, Some(&home), "dev"), Some(format!("{want} --resume-id {id}")));
        assert_eq!(resume_exact(v2_old, id, Some(&home), "dev"), Some(format!("{v2_old} --resume-id {id}")), "pure: no replay inside");
        let _ = std::fs::remove_dir_all(&home);
    }

    /// Board #207: v3 keeps the reply in the global session file. Real row
    /// shape from ~/.kiro/sessions/…/messages.jsonl (kiro-cli 2.22.1):
    /// {id, timestamp, payload:{type, content, …}}.
    #[test]
    fn v3_reply_is_the_last_assistant_entry_of_the_last_turn() {
        let row = |t: &str, extra: &str| format!(r#"{{"id":"x","timestamp":"2026-09-20T02:00:00Z","payload":{{"type":"{t}"{extra}}}}}"#);
        let jsonl = [
            row("user", r#","content":"first question""#),
            row("turn_start", r#","executionId":"e1""#),
            row("assistant", r#","content":"old answer""#),
            row("turn_end", r#","stopReason":"end_turn""#),
            row("user", r#","content":"Run the shell command: echo debug-probe""#),
            row("turn_start", r#","executionId":"e2""#),
            row("tool_call", r#","toolName":"execute_bash""#),
            row("assistant", r#","content":"Running it.""#),
            row("tool_result", r#","content":"Output:\ndebug-probe""#),
            "this line is not json".to_string(),
            row("assistant", r#","content":"```\ndebug-probe\n```\nExit code: 0""#),
            row("turn_end", r#","stopReason":"end_turn""#),
            row("session_start", r#","content":"You are a probe.""#),
        ].join("\n");
        assert_eq!(kiro_reply_from_session(&jsonl).as_deref(), Some("```\ndebug-probe\n```\nExit code: 0"));
        assert_eq!(kiro_reply_from_session(&row("user", r#","content":"q""#)), None, "no assistant yet");
        assert_eq!(kiro_reply_from_session(""), None);
        // Bare rows (no payload wrapper) are read too.
        assert_eq!(kiro_reply_from_session(r#"{"type":"assistant","content":"bare"}"#).as_deref(), Some("bare"));
    }

    #[test]
    fn session_reply_finds_the_session_under_any_cwd_hash() {
        let root = crate::config::test_scratch("tmm-kiro-sessions");
        let sess = root.join("1f1f982434702399").join("sess_abc");
        std::fs::create_dir_all(&sess).unwrap();
        std::fs::write(sess.join("messages.jsonl"), "{\"payload\":{\"type\":\"turn_start\"}}\n{\"payload\":{\"type\":\"assistant\",\"content\":\"done and verified\"}}\n{\"payload\":{\"type\":\"turn_end\"}}").unwrap();
        assert_eq!(session_reply(&root, "sess_abc").as_deref(), Some("done and verified"));
        assert_eq!(session_reply(&root, "sess_nope"), None);
        assert_eq!(session_reply(&root, "../etc"), None, "a path is not a session id");
        assert_eq!(session_reply(&root, ""), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Board #376 (owner, 2026-10-15: "luminar-log 这个项目，为啥 agent 返回
    /// 的结果界面上都看不到"). Four managed kiro agents finished turns in
    /// their panes while the room showed none of their replies, because this
    /// fallback ignored the isolated home it was handed and read the GLOBAL
    /// store — where a STALE copy of the same session id still sat from
    /// before that agent's home was isolated. Both files existed; the wrong
    /// one answered, every time, so no room line and no reply edge ever
    /// appeared and every `@editor` request was a dead end.
    ///
    /// The two texts are the real last assistant rows of that incident,
    /// trimmed: the live file under `KIRO_HOME` (mtime 01:39) and the stale
    /// global copy (mtime 00:03).
    #[test]
    fn the_isolated_home_answers_before_a_stale_global_copy() {
        let id = "sess_e2c9";
        let write = |root: &std::path::Path, text: &str| {
            let dir = root.join("297005da4b9f6bd1").join(id);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                dir.join("messages.jsonl"),
                format!(
                    "{{\"payload\":{{\"type\":\"turn_start\"}}}}\n{{\"payload\":{{\"type\":\"assistant\",\"content\":{}}}}}\n{{\"payload\":{{\"type\":\"turn_end\"}}}}",
                    serde_json::to_string(text).unwrap()
                ),
            )
            .unwrap();
        };
        let live = "Done. 用 Gemini 生成了封面。";
        let stale = "Team already saved; now restart…";
        // ONE call: `fresh_process_dir` clears its directory on every call,
        // so a second one would wipe the roots built above it.
        let root = crate::config::fresh_process_dir("tmm-kiro-376");
        let home = root.join("editor");
        write(&home.join("sessions"), live);
        // The global store under test is this process's own temp dir
        // (`legacy_sessions_root`), so the developer's `~/.kiro` is never
        // read and never written.
        let global = legacy_sessions_root().unwrap();
        write(&global, stale);

        let payload = serde_json::json!({ "session_id": id, "hook_event_name": "Stop" });
        let payload = payload.as_object().unwrap();
        assert_eq!(
            reply_fallback(payload, Some(home.as_path())).as_deref(),
            Some(live),
            "the running agent writes in its isolated home; the global copy is history"
        );
        // An agent we have no home for (unmanaged, or spawned before homes
        // were isolated) still gets the legacy answer — that is the only
        // source it has.
        assert_eq!(reply_fallback(payload, None).as_deref(), Some(stale));
        // A home that does not HOLD this session falls back rather than
        // going mute: the legacy store may be the only place it exists.
        let empty = root.join("fresh");
        std::fs::create_dir_all(empty.join("sessions")).unwrap();
        assert_eq!(reply_fallback(payload, Some(empty.as_path())).as_deref(), Some(stale));

        // But a home that DOES hold it and has nothing to say for this turn
        // is an ANSWER, not a miss (board #376 review P1). kiro's `"..."`
        // placeholder row is exactly that case (#213), and falling through
        // here would post the stale copy's old sentence as this turn's reply
        // and spend the turn's reply edge on it.
        let placeholder = root.join("quiet");
        let dir = placeholder.join("sessions").join("297005da4b9f6bd1").join(id);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("messages.jsonl"),
            "{\"payload\":{\"type\":\"assistant\",\"content\":\"earlier turn\"}}\n             {\"payload\":{\"type\":\"turn_end\"}}\n             {\"payload\":{\"type\":\"turn_start\"}}\n             {\"payload\":{\"type\":\"assistant\",\"content\":\"...\"}}",
        )
        .unwrap();
        assert_eq!(
            reply_fallback(payload, Some(placeholder.as_path())),
            None,
            "the authoritative source said nothing this turn: that is the answer"
        );
        // Same for a session directory whose file is not there yet (the turn
        // has only just started) or cannot be read.
        let unwritten = root.join("unwritten");
        std::fs::create_dir_all(unwritten.join("sessions").join("297005da4b9f6bd1").join(id)).unwrap();
        assert_eq!(reply_fallback(payload, Some(unwritten.as_path())), None);
        // The three outcomes are visible in `session_lookup` itself, which
        // is where the distinction is made.
        assert_eq!(session_lookup(&unwritten.join("sessions"), id), SessionSource::Found(None));
        assert_eq!(session_lookup(&empty.join("sessions"), id), SessionSource::Missing);
        assert_eq!(
            session_lookup(&home.join("sessions"), id),
            SessionSource::Found(Some(live.to_string()))
        );
        // A root we cannot READ is not an empty root (review P1 round 2): a
        // regular file where the sessions directory should be, a path whose
        // parent is a file, an unreadable directory. None of them may send
        // the hook to a stale copy — the reply goes missing instead, which
        // `sniff`-style memory does not paper over and a person can see.
        let not_a_dir = root.join("file-root");
        std::fs::write(&not_a_dir, b"not a directory").unwrap();
        assert_eq!(session_lookup(&not_a_dir, id), SessionSource::Unreadable);
        assert_eq!(reply_fallback(payload, Some(root.join("file-root").as_path())), None,
            "an unreadable isolated home must not fall through to the global copy");
        // A bucket we cannot enumerate: the session is NOT found, and we may
        // not conclude it is absent.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let locked = root.join("locked").join("sessions");
            std::fs::create_dir_all(locked.join("bucket")).unwrap();
            std::fs::set_permissions(locked.join("bucket"), std::fs::Permissions::from_mode(0o000)).unwrap();
            // Running as root defeats the permission bits; then there is
            // simply nothing to assert here.
            if std::fs::metadata(locked.join("bucket").join(id)).is_err()
                && std::fs::read_dir(locked.join("bucket")).is_err()
            {
                assert_eq!(session_lookup(&locked, id), SessionSource::Unreadable);
                assert_eq!(reply_fallback(payload, Some(root.join("locked").as_path())), None);
            }
            let _ = std::fs::set_permissions(locked.join("bucket"), std::fs::Permissions::from_mode(0o755));
        }
        // A path that is not a session id is Missing, not uncertain.
        assert_eq!(session_lookup(&home.join("sessions"), "../etc"), SessionSource::Missing);
        // And a payload with no session id reads nothing at all.
        let bare = serde_json::json!({ "hook_event_name": "Stop" });
        assert_eq!(reply_fallback(bare.as_object().unwrap(), Some(home.as_path())), None);
    }

    /// Board #207: the v3 status line prints the model's DISPLAY name.
    #[test]
    fn display_name_models_are_read_only_after_the_anchor() {
        assert!(looks_like_model_name("Claude Sonnet 5"));
        assert!(looks_like_model_name("GPT 5.1 Codex"));
        assert!(!looks_like_model_name("Midway: 19h 19m"), "a colon is not a model");
        assert!(!looks_like_model_name("◔ 4%"));
        assert!(!looks_like_model_name("/local/home/cfu/temp/kiro-v3-test/ws"));
        assert!(!looks_like_model_name("(probe-branch)"));
        let v3 = "probe · Claude Sonnet 5 · high · ◔ 4% · Midway: 19h 19m   /local/home/cfu/temp/kiro-v3-test/ws · (probe-branch)\n";
        let v = sniff_kiro(v3, "probe");
        assert_eq!(v.model.as_deref(), Some("Claude Sonnet 5"));
        assert_eq!(v.effort.as_deref(), Some("high"));
        assert_eq!(v.context_pct, Some(4));
        assert_eq!(v.branch.as_deref(), Some("probe-branch"));
        let v2 = "probe · claude-sonnet-5 · high · ◔ 1% · Midway: 19h 19m   /local/home/cfu/temp/kiro-v3-test/ws · (probe-branch)\n";
        let v = sniff_kiro(v2, "probe");
        assert_eq!(v.model.as_deref(), Some("claude-sonnet-5"));
        // Negative control: the same words on an UNANCHORED line are prose.
        let prose = "I switched to Claude Sonnet 5 · high · ◔ 4%\n";
        assert_eq!(sniff_kiro(prose, "probe").model, None);
    }

    /// Board #213, measured on a managed v3 spawn: the turn's last assistant
    /// row is a `"..."` placeholder AFTER the real text; a second turn after a
    /// `session_start` row must not fall back to the first turn's text.
    #[test]
    fn session_reply_skips_the_placeholder_row_and_stays_in_the_last_turn() {
        let rows = [
            r#"{"id":1,"timestamp":1,"payload":{"type":"user","content":"[tmm chat] human: say hi"}}"#,
            r#"{"id":2,"timestamp":2,"payload":{"type":"turn_start"}}"#,
            r#"{"id":3,"timestamp":3,"payload":{"type":"assistant","content":"v3 ready."}}"#,
            r#"{"id":4,"timestamp":4,"payload":{"type":"assistant","content":"..."}}"#,
            r#"{"id":5,"timestamp":5,"payload":{"type":"turn_end"}}"#,
        ];
        assert_eq!(kiro_reply_from_session(&rows.join("\n")).as_deref(), Some("v3 ready."));
        let second = [
            r#"{"id":6,"timestamp":6,"payload":{"type":"session_start","content":"prompt"}}"#,
            r#"{"id":7,"timestamp":7,"payload":{"type":"turn_start"}}"#,
            r#"{"id":8,"timestamp":8,"payload":{"type":"assistant","content":"…"}}"#,
            r#"{"id":9,"timestamp":9,"payload":{"type":"turn_end"}}"#,
        ];
        let all = format!("{}\n{}", rows.join("\n"), second.join("\n"));
        assert_eq!(kiro_reply_from_session(&all), None, "a turn with only placeholders has no reply");
    }

    /// Board #355. The placeholder is the CLI's whole sentence or it is not the
    /// placeholder: the decision types into an agent's pane, so a looser match
    /// would nudge an agent that had answered (reviewer P1-A).
    #[test]
    fn only_the_whole_placeholder_is_an_empty_turn() {
        let whole = EMPTY_TURN_PLACEHOLDER;
        assert!(is_empty_turn_reply(whole));
        assert!(is_empty_turn_reply(&format!("\n  {whole}\n")), "padding is not text");
        assert!(is_empty_turn_reply(&whole.replace(". This", ".\nThis")), "a wrapped line is the same words");
        // What it is NOT: each of these has been, or could be, a real reply.
        let cut = &whole[..whole.find(" This placeholder").unwrap()];
        assert!(!is_empty_turn_reply("(No assistant response was recorded for the preceding turn"), "half a sentence");
        assert!(!is_empty_turn_reply(cut), "the first sentence alone");
        assert!(!is_empty_turn_reply(&format!("{whole} Then the gate went green: 673 passed.")), "the placeholder followed by the real result");
        assert!(!is_empty_turn_reply(&format!("Result first. {whole}")), "text before it");
        assert!(!is_empty_turn_reply(&format!("The log says: \"{whole}\" — that was the validator's turn.")), "a reply that quotes it");
        assert!(!is_empty_turn_reply(&whole.replace("preceding", "previous")), "one word different is not the CLI's text");
        assert!(!is_empty_turn_reply(&whole.replace("No assistant", "no assistant")), "nor is a different case");
        assert!(!is_empty_turn_reply(""));
        assert!(!is_empty_turn_reply("Done."));
    }

    /// Board #355: the captured shape, replayed. Rows are the real ones of a
    /// stalled turn (kiro-cli v3 session store, `sess_aea970de…`, written
    /// 2026-10-13 23:58 UTC; ids shortened, the project's text dropped): a tool
    /// call and its result, then the CLI's own `Say` row, then the `steer` line
    /// that arrived after. The Stop hook for that turn carries NO text, so the
    /// reply comes from the isolated home's session file — the same lookup the
    /// live consumer runs. The store does not record the CLI version that wrote
    /// the row; the host's was 2.31.0.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn a_captured_stalled_turn_is_read_back_as_the_placeholder() {
        let rows = [
            r#"{"id":"b97e","timestamp":"2026-10-13T23:58:32.723Z","payload":{"type":"session_metadata","key":"contextUsage","value":{"usagePercentage":48.8},"executionId":"4a87"}}"#,
            r#"{"id":"run_command_toolu-call","timestamp":"2026-10-13T23:58:33.802Z","payload":{"type":"tool_call","toolCallId":"run_command_toolu","toolName":"execute_bash","args":{"command":"tmm board note 48 \"...\""}}}"#,
            r#"{"id":"run_command_toolu-result","timestamp":"2026-10-13T23:58:33.802Z","payload":{"type":"tool_result","toolCallId":"run_command_toolu","content":"Output:\n✓ #48\n✓ sent\n\n\nExit Code: 0","success":true,"executionId":"4a87"}}"#,
            r#"{"id":"515c-say","timestamp":"2026-10-13T23:58:45.402Z","payload":{"type":"assistant","content":"(No assistant response was recorded for the preceding turn. This placeholder was inserted automatically to preserve message alternation — it is not a reply the assistant produced.)","operationType":"Say","executionId":"4a87","_meta":{"kiro":{"agentMode":"writer"}}}}"#,
            r#"{"id":"steer-58ec","timestamp":"2026-10-13T23:58:45.427Z","payload":{"type":"user","content":"[tmm chat 2026-10-14 07:58] editor: [reply] ok","source":"steer"}}"#,
        ];
        let home = crate::config::test_scratch("tmm-kiro-empty");
        let dir = home.join("sessions").join("297005da4b9f6bd1").join("sess_aea9");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("messages.jsonl"), rows.join("\n")).unwrap();
        let stop = serde_json::json!({"hook_event_name": "stop", "session_id": "sess_aea9"});
        let reply = reply_fallback(stop.as_object().unwrap(), Some(&home)).expect("the Stop hook has no body: the session file answers");
        assert_eq!(reply, EMPTY_TURN_PLACEHOLDER, "the captured row is byte-for-byte the constant");
        assert!(is_empty_turn_reply(&reply));

        // The same turn when the agent DID say something after the tool call.
        let said = [rows[2], r#"{"id":"1","timestamp":"2026-10-13T23:59:00.000Z","payload":{"type":"assistant","content":"Posted #48; waiting on the critic.","operationType":"Say"}}"#];
        std::fs::write(dir.join("messages.jsonl"), said.join("\n")).unwrap();
        let reply = reply_fallback(stop.as_object().unwrap(), Some(&home)).unwrap();
        assert!(!is_empty_turn_reply(&reply), "{reply}");
        let _ = std::fs::remove_dir_all(&home);
    }

    /// Board #213: resume follows the engine on the launch line.
    #[test]
    fn resume_dialect_follows_the_engine_on_the_launch_line() {
        let v2 = "command kiro-cli chat --agent dev --trust-all-tools";
        assert_eq!(resume_command(v2, Some("0d1b8e2a-1111"), None, "dev"), format!("{v2} --resume-id 0d1b8e2a-1111"));
        assert_eq!(resume_command(v2, Some("sess_abc"), None, "dev"), format!("{v2} --resume"), "a v3 id never reaches the v2 engine: its own recent thread");
        assert_eq!(resume_command(v2, None, None, "dev"), format!("{v2} --resume"));

        let v3 = format!("{v2} --agent-engine v3");
        // An exact v3 id used to resume on its own. It resumes only when the
        // agent's OWN home holds it (board #379, `v3_session_resumable`, tested
        // below with real fixture homes); with no home to check, or nothing in
        // it, the answer is fresh.
        assert_eq!(resume_command(&v3, Some("sess_abc"), None, "dev"), v3, "no home to vouch for the id: fresh");
        assert_eq!(resume_command(&v3, Some("0d1b8e2a-1111"), None, "dev"), v3, "a v2 id never reaches the v3 engine: fresh");
        assert_eq!(resume_command(&v3, None, None, "dev"), v3, "no --resume under v3: the store is per directory, not per agent");
        assert!(launch_engine_is_v3("kiro-cli chat --v3"));
        assert!(!launch_engine_is_v3("kiro-cli chat --agent-engine v2"));
        // Flipping the door back (reconcile drops the segment) restores the v2 dialect untouched.
        let back = reconcile_engine_in(&v3, "").unwrap();
        assert_eq!(resume_command(&back, Some("0d1b8e2a-1111"), None, "dev"), format!("{v2} --resume-id 0d1b8e2a-1111"));
    }

    /// Board #379 (owner, 2026-10-15, learn-english and laminar-log: "agent 的
    /// 回复没有正确 hook，单独的 agent 好着，team 里的不行"). A restart handed
    /// kiro-cli v3 a recorded session id the agent's isolated home did not
    /// hold; v3 does not fail on that — it silently CREATES an empty session
    /// under the id with `agentMode: "vibe"` (the Default agent), ignoring
    /// `--agent`, and the Default agent carries none of our hooks. Solo agents
    /// worked (a fresh spawn has no id) and restarted team members did not.
    ///
    /// Real fixture homes, in kiro's own layout `<home>/sessions/<cwd-hash>/
    /// <id>/session.json`. Each case is a way the id can fail to be this
    /// agent's own session, and the answer must be FRESH (the bare launch line,
    /// no resume flag of any kind).
    #[test]
    fn a_v3_id_resumes_only_when_the_agents_own_home_holds_it() {
        let root = crate::config::fresh_process_dir("tmm-kiro-379");
        let v3 = "command kiro-cli chat --agent dev --trust-all-tools --agent-engine v3";
        let id = "sess_e58968b6-0000-4000-8000-000000000001";
        let resume = format!("{v3} --resume-id {id}");
        let session = |home: &std::path::Path, bucket: &str, id: &str, body: &str| {
            let dir = home.join("sessions").join(bucket).join(id);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("session.json"), body).unwrap();
        };
        let mode = |m: &str| format!(r#"{{"schemaVersion":"1.0.0","id":"{id}","agentMode":"{m}","createdAt":"2026-10-15T02:06:53Z"}}"#);

        // The session is in the agent's own home and is this agent's: resumes.
        let own = root.join("own");
        session(&own, "13c0722d7b097be1", id, &mode("dev"));
        assert_eq!(resume_command(v3, Some(id), Some(&own), "dev"), resume, "the agent's own session resumes");

        // The id lives ONLY in the global store (what the slots recorded): the
        // agent's home holds nothing, so FRESH. This is the incident.
        let empty = root.join("empty");
        std::fs::create_dir_all(empty.join("sessions")).unwrap();
        assert_eq!(resume_command(v3, Some(id), Some(&empty), "dev"), v3, "global-only copy: fresh, never ~/.kiro");

        // The home holds the id but kiro made the session up (`vibe`, the
        // Default agent): every later restart would resume it and stay
        // hookless for good. FRESH.
        let vibe = root.join("vibe");
        session(&vibe, "13c0722d7b097be1", id, &mode("vibe"));
        assert_eq!(resume_command(v3, Some(id), Some(&vibe), "dev"), v3, "a vibe session is the incident, not a conversation");

        // Another agent's session under the same id is not this agent's.
        let other = root.join("other");
        session(&other, "13c0722d7b097be1", id, &mode("reviewer"));
        assert_eq!(resume_command(v3, Some(id), Some(&other), "dev"), v3, "agentMode must equal the agent's window name");

        // Anything unreadable is "cannot vouch for it": fresh. A fresh agent
        // with hooks beats a resumed one without.
        let bad = root.join("bad");
        session(&bad, "13c0722d7b097be1", id, "{ this is not json");
        assert_eq!(resume_command(v3, Some(id), Some(&bad), "dev"), v3, "malformed session.json");
        let noagent = root.join("noagent");
        session(&noagent, "13c0722d7b097be1", id, r#"{"id":"x"}"#);
        assert_eq!(resume_command(v3, Some(id), Some(&noagent), "dev"), v3, "no agentMode at all");
        let notdir = root.join("notdir");
        std::fs::write(&notdir, "a file where the home should be").unwrap();
        assert_eq!(resume_command(v3, Some(id), Some(&notdir), "dev"), v3, "an unreadable store");
        assert_eq!(resume_command(v3, Some(id), None, "dev"), v3, "no home to check against");

        // (Which bucket holds the id, and an id that is a path, have their own
        // tests below: they need fixtures that cannot pass by luck.)
        // The name comes from the CALLER, not from the launch line: an empty
        // name vouches for nothing, and the line's own `--agent` is never read.
        assert_eq!(resume_command(v3, Some(id), Some(&own), ""), v3, "no agent name: fresh");
        assert_eq!(
            resume_command("command kiro-cli chat --agent-engine v3", Some(id), Some(&own), "dev"),
            "command kiro-cli chat --agent-engine v3 --resume-id sess_e58968b6-0000-4000-8000-000000000001",
            "a line with no --agent still resumes: the name is not parsed from it"
        );
        // And v2 is untouched by all of this: its store is per-home and its
        // ids are not `sess_…`.
        let v2 = "command kiro-cli chat --agent dev --trust-all-tools";
        assert_eq!(resume_command(v2, Some("0d1b8e2a-1111"), Some(&vibe), "dev"), format!("{v2} --resume-id 0d1b8e2a-1111"));
    }

    /// Board #379 (validator, negative control 5). The id is found under
    /// whichever cwd-hash bucket holds it, and a bucket that does not is
    /// skipped rather than ending the search. A real home always has a second
    /// bucket beside the hash one (`sessions/cli/`), so an empty bucket in
    /// front of the real one is the common case, not an edge.
    ///
    /// `read_dir` order belongs to the filesystem (tmpfs lists the newest
    /// entry first, ext4 by name hash), so ONE real bucket among empties
    /// proves nothing when it happens to list first: the first cut of this
    /// test passed with `continue` changed to `return false`. Every bucket
    /// therefore takes a turn as the real one, in homes created identically;
    /// whatever order the filesystem lists them in, all but one turn put an
    /// empty bucket in front.
    #[test]
    fn the_resume_search_goes_past_an_empty_bucket_in_any_listing_order() {
        let root = crate::config::fresh_process_dir("tmm-kiro-379-buckets");
        let id = "sess_e58968b6-0000-4000-8000-000000000001";
        let body = format!(r#"{{"id":"{id}","agentMode":"dev"}}"#);
        let buckets = ["cli", "13c0722d7b097be1", "aaaa", "mmmm", "zzzz"];
        for real in buckets {
            let home = root.join(format!("real-{real}"));
            for bucket in buckets {
                std::fs::create_dir_all(home.join("sessions").join(bucket)).unwrap();
            }
            let dir = home.join("sessions").join(real).join(id);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("session.json"), &body).unwrap();
            assert!(v3_session_resumable(&home, "dev", id), "the session is in `{real}`, past the empty buckets");
        }
    }

    /// Ids that are paths, planted so that each WOULD resolve to a readable
    /// session if nothing refused it: `../planted` out of a bucket into a
    /// sibling, `a/b` and `a\b` below it, a dot directory, and `""`, which
    /// makes the bucket itself the session. Board #379 (validator, negative
    /// control 6): the first cut asserted refusals for ids that resolved to
    /// nothing, so it passed with the guard removed. Returns the home and the
    /// ids; the fixture checks its own claim that every one resolves.
    fn plant_path_shaped_sessions(prefix: &str) -> (std::path::PathBuf, [&'static str; 5]) {
        let home = crate::config::fresh_process_dir(prefix);
        let sessions = home.join("sessions");
        let bucket = sessions.join("13c0722d7b097be1");
        let body = r#"{"id":"planted","agentMode":"dev"}"#;
        let ids = ["../planted", "a/b", "a\\b", ".hidden", ""];
        let plant = |dir: std::path::PathBuf| {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("session.json"), body).unwrap();
        };
        plant(sessions.join("planted"));
        plant(bucket.join("a").join("b"));
        plant(bucket.join("a\\b"));
        plant(bucket.join(".hidden"));
        plant(bucket.clone());
        for id in ids {
            assert!(bucket.join(id).join("session.json").is_file(), "{id:?} must resolve for this test to mean anything");
        }
        (home, ids)
    }

    #[test]
    fn a_path_shaped_id_never_resumes_even_where_it_would_resolve() {
        let (home, ids) = plant_path_shaped_sessions("tmm-kiro-379-guard-resume");
        for id in ids {
            assert!(!v3_session_resumable(&home, "dev", id), "{id:?} is a path, not a session id");
        }
    }

    /// The same guard in front of the #376 reply lookup.
    #[test]
    fn a_path_shaped_id_is_missing_to_the_reply_lookup_even_where_it_would_resolve() {
        let (home, ids) = plant_path_shaped_sessions("tmm-kiro-379-guard-lookup");
        for id in ids {
            assert_eq!(session_lookup(&home.join("sessions"), id), SessionSource::Missing, "{id:?} is a path, not a session id");
        }
    }

    /// Board #207: the exact 3.0 hooks we write — no `matcher` anywhere (the
    /// 2.0 glob "*" invalidates a 3.0 profile, measured), four named hooks.
    #[test]
    fn hooks_shape_is_the_3_0_array_without_matchers() {
        let hooks = kiro_hooks("/usr/bin/tmm-notify kiro");
        let list = hooks.as_array().expect("an array");
        assert_eq!(list.len(), 4);
        assert!(list.iter().all(|h| h.get("matcher").is_none()), "no matcher: {hooks}");
        assert!(list.iter().all(|h| h["action"]["type"] == "command" && h["action"]["command"] == "/usr/bin/tmm-notify kiro" && h["timeout"] == 10));
        let names: Vec<&str> = list.iter().map(|h| h["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["tmm-pre-tool", "tmm-post-tool", "tmm-prompt", "tmm-stop"]);
    }

    /// Board #207 option A: the v3 engine finds the agent through the
    /// WORKSPACE, so the door being open puts a symlink there and closing it
    /// takes the link away; a foreign file is never clobbered.
    #[test]
    fn workspace_entry_follows_the_engine_door_and_never_clobbers() {
        let root = crate::config::test_scratch("tmm-kiro-wsentry");
        let ws = root.join("ws");
        let home = ws.join(".tmm").join("agents").join("dev");
        std::fs::create_dir_all(home.join("agents")).unwrap();
        std::fs::create_dir_all(ws.join(".git").join("info")).unwrap();
        std::fs::write(home.join("agents").join("dev.json"), "{}").unwrap();
        let link = workspace_entry_path(&ws, "dev");

        // Door closed (v2; the default is v3 since board #226): zero change to the workspace.
        std::env::set_var("KIRO_ENGINE", "v2");
        assert!(!ensure_workspace_entry(&ws, &home, "dev").unwrap());
        assert!(!link.exists() && !ws.join(".kiro").exists(), "v2 leaves no trace");

        // Door open: the link, idempotent, and the git exclude.
        std::env::set_var("KIRO_ENGINE", "v3");
        assert!(ensure_workspace_entry(&ws, &home, "dev").unwrap());
        assert_eq!(std::fs::read_link(&link).unwrap(), home.join("agents").join("dev.json"));
        assert!(!ensure_workspace_entry(&ws, &home, "dev").unwrap(), "second start: nothing to do");
        let exclude = std::fs::read_to_string(ws.join(".git/info/exclude")).unwrap();
        assert!(exclude.lines().any(|l| l == "/.kiro/agents/dev.json"), "our file only, not the directory: {exclude}");
        assert!(!exclude.contains("/.kiro/agents/\n"), "the user's own agents stay visible to their git status");
        ensure_workspace_entry(&ws, &home, "dev").unwrap();
        assert_eq!(std::fs::read_to_string(ws.join(".git/info/exclude")).unwrap(), exclude, "exclude is written once");
        // A second agent adds its own line under the one mark.
        let home2 = ws.join(".tmm").join("agents").join("ops2");
        std::fs::create_dir_all(home2.join("agents")).unwrap();
        std::fs::write(home2.join("agents").join("ops2.json"), "{}").unwrap();
        ensure_workspace_entry(&ws, &home2, "ops2").unwrap();
        let exclude2 = std::fs::read_to_string(ws.join(".git/info/exclude")).unwrap();
        assert!(exclude2.lines().any(|l| l == "/.kiro/agents/ops2.json"));
        assert_eq!(exclude2.matches(GIT_EXCLUDE_MARK).count(), 1, "one mark: {exclude2}");
        remove_workspace_entry(&ws, "ops2");
        // Writing THROUGH the link lands in the home (what the CLI's upgrade does).
        std::fs::write(&link, "{\"name\":\"dev\"}").unwrap();
        assert_eq!(std::fs::read_to_string(home.join("agents/dev.json")).unwrap(), "{\"name\":\"dev\"}");
        assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink(), "still a link, no copy");

        // A foreign file in the way: fail loud, naming it, leave it alone.
        let other = workspace_entry_path(&ws, "ops");
        std::fs::write(&other, "{\"name\":\"ops\",\"mine\":true}").unwrap();
        let err = ensure_workspace_entry(&ws, &home, "ops").unwrap_err();
        assert!(err.contains("ops.json") && err.contains("not a TeamMux link"), "{err}");
        assert_eq!(std::fs::read_to_string(&other).unwrap(), "{\"name\":\"ops\",\"mine\":true}");
        assert!(!remove_workspace_entry(&ws, "ops"), "not ours to remove");

        // Door closed again: our link goes, the foreign file stays.
        std::env::set_var("KIRO_ENGINE", "v2");
        assert!(ensure_workspace_entry(&ws, &home, "dev").unwrap());
        assert!(!link.exists() && other.exists());
        // Removal helper: ours only.
        std::env::set_var("KIRO_ENGINE", "v3");
        ensure_workspace_entry(&ws, &home, "dev").unwrap();
        assert!(remove_workspace_entry(&ws, "dev") && !link.exists());
        std::env::remove_var("KIRO_ENGINE");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Board #207: the 3.0 profile is written once and never churned — a home
    /// the CLI already upgraded (array + permissions) is left byte-identical.
    #[test]
    fn patch_profile_is_idempotent_on_both_shapes() {
        let dir = crate::config::test_scratch("tmm-kiro-profile");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.json");
        std::fs::write(&path, serde_json::to_string_pretty(&json!({
            "name": "a", "prompt": "p", "hooks": { "stop": [ { "command": "old" } ] }
        })).unwrap()).unwrap();
        assert!(patch_profile(&path, kiro_hooks("n")).unwrap(), "2.0 object → 3.0 array + permissions");
        let once = std::fs::read_to_string(&path).unwrap();
        assert!(!patch_profile(&path, kiro_hooks("n")).unwrap(), "already 3.0: no write");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), once);
        let v: Value = serde_json::from_str(&once).unwrap();
        assert!(v["hooks"].is_array());
        assert_eq!(v["permissions"]["rules"][0]["capability"], "all");
        // A permissions block someone else wrote is theirs.
        std::fs::write(&path, serde_json::to_string_pretty(&json!({
            "name": "a", "hooks": kiro_hooks("n"), "permissions": { "rules": [ { "capability": "shell", "effect": "ask" } ] }
        })).unwrap()).unwrap();
        assert!(!patch_profile(&path, kiro_hooks("n")).unwrap());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Board #473, reviewer P1-A: a hard-wrapped turn line, rejoined, passes
    /// only in the forms measured on this host; a prompt, tool output or any
    /// other text in the wrap does not.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn a_wrapped_turn_line_passes_only_in_its_measured_forms() {
        for ok in [
            "▸ Time: 10s",
            "▸ Time: 2m 49s",
            "▸ Credits: turn 267.16 • session 2416.53 | Time: 123m 39s",
            "▸ Credits: turn 0.08 • session 0.08 | Time: 23s",
            "▸ Credits: turn 7.85 | Time: 29s",
            "▸ Credits: 121.98 • Time: 129m 30s",
        ] {
            assert!(super::wrapped_turn_line(ok), "{ok}");
        }
        for bad in [
            "▸ Time: 10s › continue",
            "▸ Time: soon",
            "▸ Time: 10",
            "▸ Time: 1h 2m 3s",
            "▸ Credits: turn x | Time: 3s",
            "▸ Credits: turn 1. | Time: 3s",
            "▸ Credits: turn 1 • session 2 Time: 3s",
            "▸ Note: Time: 3s",
            "Time: 3s",
            "▸ Credits: turn 1 | Time: 3s extra",
        ] {
            assert!(!super::wrapped_turn_line(bad), "{bad}");
        }
    }

    /// Board #226 (ruling 226-7 (A), 226-8 (1)): ONE declared engine per agent, read by `agent_engine`, with a
    /// fallback for each stored shape an agent spawned before #226 can have: the settings key; else its recipe's
    /// line through the one parser; else a line with NEITHER flag, read as v2 because that is what it ran: #215's
    /// replay rule (`replay_line_for`) spells such a line with `--v2` on kiro-cli 3 and later, where a bare
    /// `kiro-cli chat` starts V3 (its banner, captured on #226); no settings and no recipe: a new agent (None).
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn the_engine_is_one_declared_field_with_a_fallback_for_every_stored_shape() {
        let home = crate::config::test_scratch("tmm-kiro-226-shapes").join(".tmm/agents/dev");
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join("settings")).unwrap();
        assert_eq!(agent_engine(&home), None, "nothing stored: a new agent");
        let recipe = |cmd: &str| std::fs::write(home.join("launch.json"), json!({ "backend": "kiro", "cmd": cmd }).to_string()).unwrap();
        for (cmd, want) in [
            ("command kiro-cli chat --agent dev --trust-all-tools --v3 --trust-workspace", "v3"),
            ("command kiro-cli chat --agent dev --trust-all-tools --agent-engine v3 --trust-workspace", "v3"),
            ("command kiro-cli chat --agent dev --trust-all-tools --v2", "v2"),
            ("command kiro-cli chat --agent dev --trust-all-tools --agent-engine v2", "v2"),
            ("command kiro-cli chat --agent dev --trust-all-tools", "v2"),
            ("command kiro-cli chat --agent dev --trust-all-tools kick", "v2"),
        ] {
            recipe(cmd);
            assert_eq!(agent_engine(&home).as_deref(), Some(want), "{cmd}");
        }
        // The neither-flag reading is #215's: its replay on kiro-cli 3 names V2.
        assert!(replay_line_for("command kiro-cli chat --agent dev --trust-all-tools", Some(3)).ends_with("--trust-all-tools --v2"));
        // The settings key is the declaration and wins over the line (the line is its projection).
        recipe("command kiro-cli chat --agent dev --trust-all-tools --v2");
        for e in ["v3", "v2"] {
            std::fs::write(home.join("settings/cli.json"), json!({ ENGINE_KEY: e }).to_string()).unwrap();
            assert_eq!(agent_engine(&home).as_deref(), Some(e));
        }
        std::fs::write(home.join("settings/cli.json"), json!({ ENGINE_KEY: "kas" }).to_string()).unwrap();
        assert_eq!(agent_engine(&home).as_deref(), Some("v2"), "a key that is not an engine: the line's");
        let _ = std::fs::remove_dir_all(home.parent().unwrap().parent().unwrap().parent().unwrap());
    }

    /// Board #226 (ruling 226-7 (2)): changing the app-wide door moves NOBODY: an agent declared v2 keeps its V2 line
    /// and its settings at every start while the door says v3, and a NEW agent takes the door.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn the_door_moves_nobody_an_existing_agent_keeps_its_engine() {
        let ws = crate::config::test_scratch("tmm-kiro-226-door");
        let home = ws.join(".tmm/agents/dev");
        let _ = std::fs::remove_dir_all(&ws);
        std::fs::create_dir_all(home.join("settings")).unwrap();
        std::fs::create_dir_all(home.join("agents")).unwrap();
        std::fs::write(home.join("agents/dev.json"), "{}").unwrap();
        std::fs::write(home.join("settings/cli.json"), json!({ ENGINE_KEY: "v2" }).to_string()).unwrap();
        let line = "command kiro-cli chat --agent dev --trust-all-tools --v2";
        std::fs::write(home.join("launch.json"), json!({ "backend": "kiro", "cmd": line }).to_string()).unwrap();
        std::env::set_var("KIRO_ENGINE", "v3");
        assert!(!reconcile_recipe_engine(&crate::projects::recipe::recipe_section(&home), &home, Some(3)).unwrap(), "the line stays V2");
        ensure_kiro_settings(&home, "").unwrap();
        let s: Value = serde_json::from_str(&std::fs::read_to_string(home.join("settings/cli.json")).unwrap()).unwrap();
        assert_eq!(s[ENGINE_KEY], json!("v2"), "the declaration stays V2");
        assert!(!ensure_workspace_entry(&ws, &home, "dev").unwrap() && !workspace_entry_path(&ws, "dev").exists(), "no V3 workspace entry");
        let fresh = ws.join(".tmm/agents/new");
        assert_eq!(engine_of(&fresh), "v3", "a new agent takes the door");
        std::env::remove_var("KIRO_ENGINE");
        let _ = std::fs::remove_dir_all(&ws);
    }
    /// Board #226 (ruling 226-7 (B)): a person's move of ONE agent rewrites its declaration (and nothing else); the
    /// line follows at its next start; an unknown engine and a move to the engine it already runs change nothing.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn a_move_rewrites_the_declaration_and_the_line_follows_at_the_next_start() {
        let ws = crate::config::test_scratch("tmm-kiro-226-move");
        let home = ws.join(".tmm/agents/dev");
        let _ = std::fs::remove_dir_all(&ws);
        std::fs::create_dir_all(home.join("settings")).unwrap();
        std::fs::write(home.join("settings/cli.json"), json!({ ENGINE_KEY: "v2", "chat.enableTodoList": true }).to_string()).unwrap();
        let line = "command kiro-cli chat --agent dev --trust-all-tools --v2";
        std::fs::write(home.join("launch.json"), json!({ "backend": "kiro", "cmd": line }).to_string()).unwrap();
        assert_eq!(move_engine(&home, "dev", &ws, "v1").unwrap_err(), "the engine is v2 or v3, not 'v1'");
        // A settings file that is not a JSON object is refused, never replaced (validator, #226 note 32 (5)).
        let good = std::fs::read(home.join("settings/cli.json")).unwrap();
        std::fs::write(home.join("settings/cli.json"), "{ not json").unwrap();
        assert!(move_engine(&home, "dev", &ws, "v3").unwrap_err().contains("is not a JSON object; nothing was changed"));
        assert_eq!(std::fs::read_to_string(home.join("settings/cli.json")).unwrap(), "{ not json", "its bytes kept");
        std::fs::write(home.join("settings/cli.json"), good).unwrap();
        assert!(!move_engine(&home, "dev", &ws, "v2").unwrap(), "already V2: nothing changes");
        assert!(move_engine(&home, "dev", &ws, "v3").unwrap());
        // The stored line follows in the same operation (the reviewer's P2): a replay by 'project up' or the restore
        // runs the moved engine. (The major is unknown here, so the reconcile spells v3 as it does for kiro < 3.)
        let cmd: Value = serde_json::from_str(&std::fs::read_to_string(home.join("launch.json")).unwrap()).unwrap();
        assert_eq!(line_engine(cmd["cmd"].as_str().unwrap()), Some("v3"), "{cmd}");
        assert!(replay_line_for(cmd["cmd"].as_str().unwrap(), Some(3)).ends_with("--v3 --trust-workspace"), "the replay (project up, the restore) runs V3");
        let s: Value = serde_json::from_str(&std::fs::read_to_string(home.join("settings/cli.json")).unwrap()).unwrap();
        assert_eq!((s[ENGINE_KEY].as_str(), s["chat.enableTodoList"].as_bool()), (Some("v3"), Some(true)), "only the engine changed");
        assert_eq!(agent_engine(&home).as_deref(), Some("v3"));
        assert!(reconcile_recipe_engine(&crate::projects::recipe::recipe_section(&home), &home, Some(3)).unwrap(), "its next start spells it for kiro 3");
        let cmd: Value = serde_json::from_str(&std::fs::read_to_string(home.join("launch.json")).unwrap()).unwrap();
        assert_eq!(cmd["cmd"].as_str(), Some("command kiro-cli chat --agent dev --trust-all-tools --v3 --trust-workspace"));
        let _ = std::fs::remove_dir_all(&ws);
    }

    /// Board #226 (ruling 226-10 (C), validator note 41): a move changes the PAIR (declaration + stored line) or
    /// nothing. A recipe that is a symlink (the one writer refuses to write through it) leaves BOTH byte-identical
    /// with an error, and a retry is not "already runs it"; a pair that disagrees is brought into agreement, and only
    /// a pair that agrees answers unchanged.
    #[cfg(unix)]
    #[test]
    fn a_move_changes_the_pair_or_nothing() {
        let ws = crate::config::test_scratch("tmm-kiro-226-pair");
        let home = ws.join(".tmm/agents/dev");
        let _ = std::fs::remove_dir_all(&ws);
        std::fs::create_dir_all(home.join("settings")).unwrap();
        let (settings, recipe) = (home.join("settings/cli.json"), home.join("launch.json"));
        let v2 = json!({ "backend": "kiro", "cmd": "command kiro-cli chat --agent dev --trust-all-tools --v2" }).to_string();
        std::fs::write(&settings, json!({ ENGINE_KEY: "v2", "chat.enableTodoList": true }).to_string()).unwrap();
        std::fs::write(ws.join("elsewhere.json"), &v2).unwrap();
        std::os::unix::fs::symlink(ws.join("elsewhere.json"), &recipe).unwrap();
        let (s0, r0) = (std::fs::read(&settings).unwrap(), std::fs::read(&recipe).unwrap());
        for attempt in ["first", "retry"] {
            let err = move_engine(&home, "dev", &ws, "v3").unwrap_err();
            assert!(err.contains("nothing was changed"), "{attempt}: {err}");
            assert_eq!((std::fs::read(&settings).unwrap(), std::fs::read(&recipe).unwrap()), (s0.clone(), r0.clone()), "{attempt}: both byte-identical");
        }
        std::fs::remove_file(&recipe).unwrap();
        // The pair disagrees (declared v3, line v2): the move to v3 is NOT unchanged; it brings the line along.
        std::fs::write(&recipe, &v2).unwrap();
        std::fs::write(&settings, json!({ ENGINE_KEY: "v3" }).to_string()).unwrap();
        assert!(move_engine(&home, "dev", &ws, "v3").unwrap(), "a disagreeing pair is moved, not reported as done");
        let cmd: Value = serde_json::from_str(&std::fs::read_to_string(&recipe).unwrap()).unwrap();
        assert_eq!(line_engine(cmd["cmd"].as_str().unwrap()), Some("v3"), "{cmd}");
        let (s1, r1) = (std::fs::read(&settings).unwrap(), std::fs::read(&recipe).unwrap());
        assert!(!move_engine(&home, "dev", &ws, "v3").unwrap(), "both say v3: unchanged");
        assert_eq!((std::fs::read(&settings).unwrap(), std::fs::read(&recipe).unwrap()), (s1, r1), "and nothing was written");
        // A recipe with no usable line (ruling 226-11 (C), validator note 53): refused before either write, both
        // files byte-identical, and the retry is refused the same way (never "already runs it").
        let good = std::fs::read(&recipe).unwrap();
        for bad in [json!({ "backend": "kiro" }), json!({ "backend": "kiro", "cmd": 7 }), json!({ "backend": "kiro", "cmd": "  " })] {
            std::fs::write(&recipe, bad.to_string()).unwrap();
            std::fs::write(&settings, json!({ ENGINE_KEY: "v2" }).to_string()).unwrap();
            let (s0, r0) = (std::fs::read(&settings).unwrap(), std::fs::read(&recipe).unwrap());
            for attempt in ["first", "retry"] {
                let err = move_engine(&home, "dev", &ws, "v3").unwrap_err();
                assert!(err.contains("no usable line") && err.contains("nothing was changed"), "{bad} {attempt}: {err}");
                assert_eq!((std::fs::read(&settings).unwrap(), std::fs::read(&recipe).unwrap()), (s0.clone(), r0.clone()), "{bad} {attempt}: both byte-identical");
            }
        }
        std::fs::remove_file(&recipe).unwrap();
        assert!(move_engine(&home, "dev", &ws, "v3").unwrap_err().contains("does not exist"), "no recipe at all: refused");
        std::fs::write(&recipe, good).unwrap();
        // The other way round (declared v2, line v3): the move to v3 rewrites the declaration.
        std::fs::write(&settings, json!({ ENGINE_KEY: "v2" }).to_string()).unwrap();
        assert!(move_engine(&home, "dev", &ws, "v3").unwrap());
        assert_eq!(agent_engine(&home).as_deref(), Some("v3"));
        let _ = std::fs::remove_dir_all(&ws);
    }
