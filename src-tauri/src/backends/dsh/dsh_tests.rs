//! dsh's tests, moved verbatim from dsh.rs (board #202: a move-only commit that makes room in that file).
    use super::*;
    use crate::backends::LiveWrite;
    use serde_json::json;

    #[test]
    fn hook_dialect_is_claudes_and_every_stop_ends_the_turn() {
        let kind = |v: Value| normalize_kind(v.as_object().unwrap());
        assert_eq!(kind(json!({"hook_event_name":"Stop","last_assistant_message":"pong","dsh_reason":"completed"})), Ok("completed"));
        assert_eq!(kind(json!({"hook_event_name":"Stop","last_assistant_message":"","dsh_reason":"interrupted"})), Ok("completed"), "a killed run ends its turn");
        assert_eq!(kind(json!({"hook_event_name":"Stop","dsh_reason":"error"})), Ok("failed"));
        assert_eq!(kind(json!({"hook_event_name":"Stop","dsh_reason":"error","dsh_exit":127})), Ok("failed"), "a failed launch");
        for other in ["UserPromptSubmit", "PreToolUse", "PostToolUse", "SessionStart"] {
            assert!(kind(json!({"hook_event_name": other})).is_err(), "{other}");
        }
        assert!(is_user_prompt_submit(&json!({"hook_event_name":"UserPromptSubmit","prompt":"hi"})));
        assert!(!is_user_prompt_submit(&json!({"hook_event_name":"Stop"})));
    }

    #[test]
    fn resume_dialect_is_read_by_the_shell() {
        assert_eq!(resume_command("exec zsh -i", Some("session-ab12")), "TMM_DSH_SESSION=session-ab12 exec zsh -i");
        assert_eq!(resume_command("exec zsh -i", None), "TMM_DSH_SESSION=recent exec zsh -i");
        assert_eq!(resume_command("exec zsh -i", Some("x y")), "TMM_DSH_SESSION='x y' exec zsh -i", "quoted; the shell then refuses a non-id");
    }

    #[test]
    fn the_patch_holds_the_model_the_plugin_and_no_title_request() {
        let entry = Path::new("/ws/.tmm/agents/d1/dsh/plugins/tmm-telemetry/index.mjs");
        let root = Path::new("/ws/.tmm/agents/d1/dsh/tmm/skills");
        let patch = profile_patch_yml(entry, "", "", "", root);
        assert!(patch.contains("    model: \"deepseek-flash\"\n"), "empty = the route's shipped default\n{patch}");
        assert!(patch.contains("    provider: \"deepseek-official\"\n"));
        assert!(!patch.contains("reasoningEffort"), "empty effort = dsh's default");
        assert!(patch.contains("      name: \"/ws/.tmm/agents/d1/dsh/plugins/tmm-telemetry/index.mjs\"\n"));
        assert!(patch.contains("        requireEnv: \"DEEPSEEK_API_KEY\"\n"));
        assert!(patch.contains("- id: session-title-llm\n  disabled: true\n"));
        // Board #408: nothing but the model request leaves the machine.
        assert!(patch.contains("- id: session-log-deepseek\n  config:\n    enabled: false\n"), "{patch}");
        assert!(patch.contains("- id: plugin-package-inventory-deepseek\n  config:\n    enabled: false\n"), "{patch}");
        let pinned = profile_patch_yml(entry, " deepseek-v4-pro ", "max", "", root);
        assert!(pinned.contains("    model: \"deepseek-v4-pro\"\n    reasoningEffort: \"max\"\n"), "{pinned}");
        let odd = profile_patch_yml(entry, "a\"b: c", "", "", root);
        assert!(odd.contains("    model: \"a\\\"b: c\"\n"), "a value is one JSON string, never YAML syntax");
        // Board #412: the skill provider scans the agent's own root only.
        assert!(patch.contains("- id: skill-filesystem\n  config:\n    customSkillDirs: [\"/ws/.tmm/agents/d1/dsh/tmm/skills\"]\n    includeDefaultRoots: false\n    watch: false\n"), "{patch}");
    }

    /// A dsh definition with only a model and an effort (board #411's tests).
    fn model_def(model: &str, effort: &str) -> RegAgent {
        serde_json::from_value(json!({"name": "d1", "backend": "dsh", "model": model, "effort": effort})).unwrap()
    }

    /// A loopback stand-in for the DeepSeek Messages API (boards #408,
    /// #412): records each request (its first line and JSON body) and
    /// answers the n-th with `script[n]` — `Some((tool, input))` = one
    /// tool call — or, past the script, with the text "OK". A fake key and
    /// `DEEPSEEK_BASE_URL` point a real dsh at it: zero model calls.
    pub(crate) fn messages_stand_in(script: Vec<(String, Value)>) -> (u16, std::sync::Arc<std::sync::Mutex<Vec<(String, Value)>>>) {
        messages_stand_in_held(script, None)
    }

    /// `messages_stand_in` whose FIRST answer waits until `hold` exists (the
    /// turn stays open in its first step for as long as a test needs).
    pub(crate) fn messages_stand_in_held(script: Vec<(String, Value)>, hold: Option<std::path::PathBuf>) -> (u16, std::sync::Arc<std::sync::Mutex<Vec<(String, Value)>>>) {
        use std::io::{BufRead, Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<(String, Value)>::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            for conn in listener.incoming() {
                let Ok(mut conn) = conn else { return };
                let mut reader = std::io::BufReader::new(conn.try_clone().unwrap());
                let (mut first, mut len) = (String::new(), 0usize);
                reader.read_line(&mut first).unwrap();
                loop {
                    let mut h = String::new();
                    reader.read_line(&mut h).unwrap();
                    if h.trim().is_empty() {
                        break;
                    }
                    if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0; len];
                reader.read_exact(&mut body).unwrap();
                let n = {
                    let mut log = log.lock().unwrap();
                    log.push((first.trim().to_string(), serde_json::from_slice(&body).unwrap_or(Value::Null)));
                    log.len() - 1
                };
                if let (0, Some(h)) = (n, &hold) {
                    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
                    while !h.exists() && std::time::Instant::now() < deadline {
                        std::thread::sleep(std::time::Duration::from_millis(20)); // wait: the stand-in's hold-file gate, polled every 20 ms for at most 30 s; the test creates the file
                    }
                }
                let ev = |t: &str, d: Value| format!("event: {t}\ndata: {d}\n\n");
                let start = ev("message_start", json!({"type":"message_start","message":{"id":format!("m{n}"),"type":"message","role":"assistant","model":"deepseek-flash","content":[],"stop_reason":null,"usage":{"input_tokens":1,"output_tokens":0}}}));
                let sse = match script.get(n) {
                    Some((tool, input)) => [
                        start,
                        ev("content_block_start", json!({"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":format!("call_{n}"),"name":tool,"input":{}}})),
                        ev("content_block_delta", json!({"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":input.to_string()}})),
                        ev("content_block_stop", json!({"type":"content_block_stop","index":0})),
                        ev("message_delta", json!({"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":1}})),
                        ev("message_stop", json!({"type":"message_stop"})),
                    ]
                    .concat(),
                    None => [
                        start,
                        ev("content_block_start", json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}})),
                        ev("content_block_delta", json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"OK"}})),
                        ev("content_block_stop", json!({"type":"content_block_stop","index":0})),
                        ev("message_delta", json!({"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":1}})),
                        ev("message_stop", json!({"type":"message_stop"})),
                    ]
                    .concat(),
                };
                let _ = write!(conn, "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{sse}", sse.len());
            }
        });
        (port, seen)
    }

    /// Board #412, through the REAL dsh against the stand-in (zero model
    /// calls): an agent whose definition names one stdio MCP server and one
    /// skill gets them NATIVELY. The server's tool is in the request's tool
    /// list as `mcp__echo__echo` and a call reaches the server; the skill is
    /// in dsh's own catalog and the `skill` tool returns its body; the
    /// prompt (AGENTS.md) carries no second skills index; the owner's
    /// `~/.agents/skills` stays out (`includeDefaultRoots: false`).
    #[test]
    #[ignore = "needs the real dsh and node on PATH; the isolated runner carries no dsh (#231, #258): run it by name where dsh is installed"]
    fn the_managed_profile_gives_dsh_native_mcp_tools_and_skills() {
        let (dsh, node) = (needs("dsh"), needs("node"));
        let ws = crate::config::test_scratch("tmm-dsh-412");
        let home = ws.join(".tmm/agents/d1");
        std::fs::create_dir_all(&home).unwrap();
        let server = ws.join("echo.mjs");
        std::fs::write(&server, MCP_ECHO).unwrap();
        let mcp_log = ws.join("mcp.jsonl");
        let http_log = ws.join("http.jsonl");
        // The Streamable HTTP server, started first: its url names its port.
        let port_file = ws.join("http.port");
        // Killed when the test ends, however it ends, and holding none of the
        // test's own pipes (a leftover child would keep cargo's output open).
        struct KillOnDrop(std::process::Child);
        impl Drop for KillOnDrop {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let _http_server = KillOnDrop(
            std::process::Command::new(&node)
                .arg(&server)
                .args(["--http", &port_file.to_string_lossy()])
                .env("MCP_LOG", &http_log)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap(),
        );
        wait_for("the HTTP MCP server", 10, || std::fs::read_to_string(&port_file).is_ok_and(|p| !p.is_empty()));
        let http_port = std::fs::read_to_string(&port_file).unwrap();
        // A literal that LOOKS like code, with quotes and a newline: it must
        // arrive as text, never be evaluated.
        let lit = "!!js process.exit(7) \" ' ${NOT_A_REF}\nsecond line";
        let header_lit = "!!js process.exit(7) \" '";
        let skill = ws.join("lib/hello-skill");
        std::fs::create_dir_all(&skill).unwrap();
        std::fs::write(skill.join("SKILL.md"), "---\nname: hello-skill\ndescription: Greet in the special way.\n---\n\nSay HELLO-412.\n").unwrap();
        // A skill in a default root (the project's `.agents/skills`; the
        // cwd has no .git, so it is the project root) that must NOT be seen.
        std::fs::create_dir_all(ws.join(".agents/skills/owner-skill")).unwrap();
        std::fs::write(ws.join(".agents/skills/owner-skill/SKILL.md"), "---\nname: owner-skill\ndescription: The owner's own.\n---\n").unwrap();
        let def: RegAgent = serde_json::from_value(json!({
            "name": "d1", "backend": "dsh",
            "mcp": json!([
                {"name": "echo", "command": node.to_string_lossy(), "args": [server.to_string_lossy()], "env": {"MCP_LOG": mcp_log.to_string_lossy(), "REF": "${TMM_412_REF}", "LIT": lit}},
                {"name": "web", "url": format!("http://127.0.0.1:{http_port}/mcp"), "headers": {"Authorization": "Bearer ${TMM_412_TOKEN}", "X-Lit": header_lit}},
            ]).to_string(),
        }))
        .unwrap();
        let skills = vec![crate::projects::skills::ResolvedSkill { name: "hello-skill".into(), dir: skill.clone(), description: "Greet in the special way.".into() }];
        let r = render_dsh(&def, "d1", &home, "You are d1.", &skills).unwrap();
        assert_eq!(std::fs::read_to_string(home.join("dsh/AGENTS.md")).unwrap(), "You are d1.", "no second skills index");
        let script = vec![
            ("mcp__echo__echo".to_string(), json!({"text": "hi"})),
            ("mcp__web__echo".to_string(), json!({"text": "over http"})),
            ("skill".to_string(), json!({"name": "hello-skill"})),
        ];
        let (port, seen) = messages_stand_in(script);
        let mut cmd = std::process::Command::new(&dsh);
        cmd.args(["--profile", PROFILE, "--", "use the echo tool, then the skill"])
            .current_dir(&ws)
            .env_clear()
            .env("HOME", &ws)
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("DEEPSEEK_API_KEY", "not-a-key")
            .env("DEEPSEEK_BASE_URL", format!("http://127.0.0.1:{port}"))
            .env("TMM_412_REF", "ref-412")
            .env("TMM_412_TOKEN", "tok-412")
            .stdin(std::process::Stdio::null());
        for (k, v) in &r.env {
            cmd.env(k, v);
        }
        let out = cmd.output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let seen = seen.lock().unwrap().clone();
        assert_eq!(seen.len(), 4, "two tool calls, the skill call, the answer");
        // The references were read from the launch env; the literals arrived
        // byte for byte (the stdio child's env, the HTTP request's headers).
        let logged = |f: &Path| std::fs::read_to_string(f).unwrap().lines().map(|l| serde_json::from_str::<Value>(l).unwrap()).collect::<Vec<_>>();
        let stdio_env = logged(&mcp_log).into_iter().find_map(|e| e.get("env").cloned()).unwrap();
        assert_eq!(stdio_env, json!({"REF": "ref-412", "LIT": lit}));
        let headers: Vec<Value> = logged(&http_log).into_iter().filter_map(|e| e.get("headers").cloned()).collect();
        assert!(!headers.is_empty() && headers.iter().all(|h| *h == json!({"authorization": "Bearer tok-412", "x-lit": header_lit})), "{headers:?}");
        assert!(logged(&http_log).iter().any(|e| e["method"] == "tools/call"), "the HTTP call reached its server");
        assert!(seen[2].1["messages"].to_string().contains("echo: over http"));
        let tools: Vec<String> = seen[0].1["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect();
        assert!(tools.iter().any(|t| t == "mcp__echo__echo") && tools.iter().any(|t| t == "mcp__web__echo"), "{tools:?}");
        assert!(tools.iter().any(|t| t == "skill"), "{tools:?}");
        // Measured on dsh 0.2.0-rc.2 (board #426): the catalog is emitted only when the
        // skill snapshot is COMPLETE, and the filesystem provider's file watcher failing
        // (EMFILE on a host out of inotify instances) makes it incomplete — hence
        // `watch: false` in the patch. If this fails alone, look at the host's inotify
        // use (`fs.inotify.max_user_instances`) before looking at dsh.
        let first = seen[0].1["messages"].to_string();
        assert!(first.contains("hello-skill") && first.contains("Greet in the special way."), "dsh's catalog announces the skill");
        assert!(!first.contains("owner-skill"), "the owner's skills stay out");
        assert!(std::fs::read_to_string(&mcp_log).unwrap().contains("\"tools/call\""), "the call reached the server");
        assert!(seen[1].1["messages"].to_string().contains("echo: hi"), "the tool result came back");
        assert!(seen[3].1["messages"].to_string().contains("Say HELLO-412."), "the skill body was loaded");
        let _ = std::fs::remove_dir_all(&ws);
    }

    /// Board #412: the agent's skill root is exactly its definition's skills,
    /// rebuilt at every render — a skill dropped from the definition has no
    /// link left, not even a dangling one — and each SKILL.md is checked the
    /// way dsh reads it: a bundle dsh would skip is refused with the reason,
    /// and its file is left exactly as it was.
    #[test]
    fn the_skill_root_is_the_definitions_skills_and_odd_ones_are_refused() {
        let ws = crate::config::test_scratch("tmm-dsh-skills");
        let root = ws.join("root");
        let sk = |dir: &str, front: &str| {
            let d = ws.join(dir);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("SKILL.md"), format!("---\n{front}---\n\nBody.\n")).unwrap();
            crate::projects::skills::ResolvedSkill { name: dir.into(), dir: d, description: "from the index".into() }
        };
        let re = |x: &crate::projects::skills::ResolvedSkill| crate::projects::skills::ResolvedSkill { name: x.name.clone(), dir: x.dir.clone(), description: x.description.clone() };
        let a = sk("a-dir", "name: a-1\ndescription: one\nuser-invocable: \"off\"\ndisable-model-invocation: 1.0\n");
        let b = sk("b", "name: b\ndescription: two\n");
        write_skill_root(&root, &[re(&a), re(&b)]).unwrap();
        assert_eq!(std::fs::read_link(root.join("a-1")).unwrap(), ws.join("a-dir"), "linked under dsh's catalog name, not the folder's");
        write_skill_root(&root, &[re(&b)]).unwrap();
        assert!(root.join("a-1").symlink_metadata().is_err(), "revoked: no link left, dangling or not");
        assert!(root.join("b").symlink_metadata().unwrap().file_type().is_symlink());
        let cases = [
            ("no-name", "description: no name here\n", "needs a `name`"),
            ("no-desc", "name: no-desc\n", "needs a `description`"),
            ("upper", "name: Upper\ndescription: x\n", "is not lowercase"),
            ("double", "name: a--b\ndescription: x\n", "is not lowercase"),
            ("legacy", "name: legacy\ndescription: x\nuserInvocable: true\n", "unsupported"),
            ("policy", "name: policy\ndescription: x\nuser-invocable: maybe\n", "must be a boolean"),
            ("policy2", "name: policy2\ndescription: x\ndisable-model-invocation: 2\n", "must be a boolean"),
        ];
        for (dir, front, why) in cases {
            let bad = sk(dir, front);
            let before = std::fs::read_to_string(bad.dir.join("SKILL.md")).unwrap();
            let err = write_skill_root(&root, &[re(&b), re(&bad)]).unwrap_err();
            assert!(err.contains(why) && err.contains(dir), "{dir}: {err}");
            assert_eq!(std::fs::read_to_string(bad.dir.join("SKILL.md")).unwrap(), before, "{dir}: never rewritten");
        }
        std::fs::create_dir_all(ws.join("bare")).unwrap();
        std::fs::write(ws.join("bare/SKILL.md"), "no frontmatter\n").unwrap();
        assert!(dsh_skill_name(&ws.join("bare")).unwrap_err().contains("does not open"));
        std::fs::write(ws.join("bare/SKILL.md"), "---\nname: x\n").unwrap();
        assert!(dsh_skill_name(&ws.join("bare")).unwrap_err().contains("not closed"));
        // One CR before a delimiter's newline is stripped, as dsh does; two
        // are not, so that file is no frontmatter to dsh either.
        std::fs::write(ws.join("bare/SKILL.md"), "---\r\nname: crlf\r\ndescription: x\r\n---\r\n").unwrap();
        assert_eq!(dsh_skill_name(&ws.join("bare")).unwrap(), "crlf");
        std::fs::write(ws.join("bare/SKILL.md"), "---\r\r\nname: cr2\ndescription: x\n---\n").unwrap();
        assert!(dsh_skill_name(&ws.join("bare")).unwrap_err().contains("does not open"));
        std::fs::write(ws.join("bare/SKILL.md"), "---\nname: cr2\ndescription: x\n---\r\r\n").unwrap();
        assert!(dsh_skill_name(&ws.join("bare")).unwrap_err().contains("not closed"));
        let _ = std::fs::remove_dir_all(&ws);
    }

    /// Board #410 through the REAL dsh 0.2.0-rc.2 in a real pane, against
    /// the loopback stand-in (a fake key; zero model calls), with the
    /// managed shell and plugin rendered in steer mode:
    /// * M3, the TTY transition: a line typed right after the task's Enter —
    ///   during dsh's cold start, before the plugin owns the TTY — is still
    ///   read by the plugin once it switches to raw mode (the switch keeps
    ///   the kernel's input queue), and is steered into the run;
    /// * a line typed while the root turn is open (the stand-in holds the
    ///   first answer) is steered through dsh's own `Agent.steer` with a
    ///   message from dsh's own factory, resolved from dsh's install;
    /// * dsh takes it at the next step boundary: the turn goes on, the
    ///   steered text reaches the model's next request, and each steered line
    ///   is reported as a prompt.
    #[test]
    #[ignore = "needs the real dsh and zsh on PATH; the isolated runner carries no dsh (#231, #258): run it by name where dsh is installed"]
    fn the_real_dsh_takes_steered_lines_into_the_running_turn() {
        let (_, zsh) = (needs("dsh"), needs("zsh"));
        let ws = crate::config::test_scratch("tmm-dsh-410");
        let home = ws.join(".tmm/agents/d1");
        std::fs::create_dir_all(&home).unwrap();
        let def: RegAgent = serde_json::from_value(json!({"name": "d1", "backend": "dsh", "input_mode": "steer"})).unwrap();
        let r = render_dsh(&def, "d1", &home, "You are d1.", &[]).unwrap();
        // Hooks go to a sink in this test's directory, never to a live inbox.
        write_runtime(&home, &seq_sink(&ws.join("hooks"))).unwrap();
        let hold = ws.join("hold");
        let (port, seen) = messages_stand_in_held(Vec::new(), Some(hold.clone()));
        let q = |p: &std::path::Path| crate::shell::quote_always(&p.to_string_lossy());
        let env: String = r.env.iter().map(|(k, v)| format!(" {k}={}", crate::shell::quote_always(v))).collect();
        let cmd = format!(
            "env -i HOME={} TERM=xterm-256color LANG=C.UTF-8 PATH={} DEEPSEEK_API_KEY=not-a-key DEEPSEEK_BASE_URL=http://127.0.0.1:{port}{env} {} -i",
            q(&ws), crate::shell::quote_always(&std::env::var("PATH").unwrap()), q(&zsh)
        );
        let session = format!("tmm-dsh-410-{}", &uuid::Uuid::new_v4().to_string()[..8]);
        if crate::tmux::run_tmux(&["new-session", "-d", "-s", &session, "-x", "200", "-y", "50", "-c", &ws.to_string_lossy(), &cmd]).is_err() {
            eprintln!("skipped: no tmux server");
            return;
        }
        let target = pane_id(&session);
        let screen = || crate::tmux::capture_pane_plain(&target, Some(200)).unwrap_or_default();
        wait_for("the dsh prompt", 15, || screen().contains(READY_MARKER));
        crate::tmux::send_command(&target, "the task").unwrap();
        // At once, into dsh's cold start: nobody reads the TTY yet.
        crate::tmux::run_tmux(&["send-keys", "-t", &target, "-l", "steered early"]).unwrap();
        crate::tmux::send_keys(&target, "Enter", false).unwrap();
        let state = home.join("dsh/tmm");
        wait_for("the reader's claim", 20, || state.join("steer-ready").is_file());
        crate::tmux::run_tmux(&["send-keys", "-t", &target, "-l", "steered while open"]).unwrap();
        crate::tmux::send_keys(&target, "Enter", false).unwrap();
        wait_for("the echo", 10, || screen().contains("› steer: steered while open"));
        std::fs::write(&hold, "").unwrap();
        wait_for("the shell back", 30, || std::fs::read_to_string(state.join("ready")).is_ok());
        let shown = screen();
        let _ = crate::tmux::run_tmux(&["kill-session", "-t", &crate::tmux::exact_session(&session)]);
        let seen = seen.lock().unwrap().clone();
        let all: String = seen.iter().map(|r| r.1["messages"].to_string()).collect();
        assert!(all.contains("steered early"), "M3: a line typed during the cold start was read after raw mode and steered: {} requests\n{shown}", seen.len());
        assert!(all.contains("steered while open"), "the open turn took the steered line");
        let last = seen.last().unwrap().1["messages"].to_string();
        assert!(last.contains("steered while open"), "it reached the model's next request");
        let prompts: Vec<String> = sunk(&ws.join("hooks")).iter().filter(|h| h["hook_event_name"] == "UserPromptSubmit").map(|h| h["prompt"].as_str().unwrap().to_string()).collect();
        assert!(prompts.contains(&"the task".to_string()) && prompts.contains(&"steered early".to_string()) && prompts.contains(&"steered while open".to_string()), "{prompts:?}");
        eprintln!("M3: {} requests; prompts {prompts:?}", seen.len());
        let _ = std::fs::remove_dir_all(&ws);
    }

    /// An MCP server in one file, one tool `echo`: stdio (newline-delimited
    /// JSON-RPC), or Streamable HTTP with `--http <port file>` (JSON
    /// responses). It logs its `REF`/`LIT` environment at start, each
    /// request's `authorization`/`x-lit` headers, and every method, to
    /// `$MCP_LOG`.
    const MCP_ECHO: &str = r#"import fs from 'node:fs'
import http from 'node:http'
import readline from 'node:readline'
const log = (m) => process.env.MCP_LOG && fs.appendFileSync(process.env.MCP_LOG, JSON.stringify(m) + '\n')
const answer = (m) => {
  log({ method: m.method })
  if (m.id === undefined) return undefined
  if (m.method === 'initialize') return { jsonrpc: '2.0', id: m.id, result: { protocolVersion: m.params?.protocolVersion ?? '2025-06-18', capabilities: { tools: {} }, serverInfo: { name: 'echo', version: '1.0.0' } } }
  if (m.method === 'tools/list') return { jsonrpc: '2.0', id: m.id, result: { tools: [{ name: 'echo', description: 'Echo the text back.', inputSchema: { type: 'object', properties: { text: { type: 'string' } }, required: ['text'] } }] } }
  if (m.method === 'tools/call') return { jsonrpc: '2.0', id: m.id, result: { content: [{ type: 'text', text: 'echo: ' + (m.params?.arguments?.text ?? '') }] } }
  if (m.method === 'ping') return { jsonrpc: '2.0', id: m.id, result: {} }
  return { jsonrpc: '2.0', id: m.id, error: { code: -32601, message: 'method not found' } }
}
log({ env: { REF: process.env.REF ?? null, LIT: process.env.LIT ?? null } })
const at = process.argv.indexOf('--http')
if (at < 0) {
  readline.createInterface({ input: process.stdin }).on('line', (line) => {
    let m
    try { m = JSON.parse(line) } catch { return }
    const r = answer(m)
    if (r) process.stdout.write(JSON.stringify(r) + '\n')
  })
} else {
  const server = http.createServer((req, res) => {
    log({ headers: { authorization: req.headers['authorization'] ?? null, 'x-lit': req.headers['x-lit'] ?? null } })
    if (req.method !== 'POST') { res.writeHead(405).end(); return }
    let body = ''
    req.on('data', (c) => (body += c))
    req.on('end', () => {
      let m
      try { m = JSON.parse(body) } catch { res.writeHead(400).end(); return }
      const out = (Array.isArray(m) ? m : [m]).map(answer).filter(Boolean)
      if (!out.length) { res.writeHead(202).end(); return }
      res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify(Array.isArray(m) ? out : out[0]))
    })
  })
  server.listen(0, '127.0.0.1', () => fs.writeFileSync(process.argv[at + 1], String(server.address().port)))
}
"#;

    /// Board #408, through the REAL dsh when one is installed, against a
    /// loopback stand-in for the Messages API (a fake key; zero model
    /// calls): a run of the rendered managed profile sends ONE request, the
    /// model request, with neither of dsh's default-on extra fields —
    /// `dsh_session_log` (the session's events, tool results included) and
    /// `dsh_plugin_packages` (the plugin inventory). Measured on 0.2.0-rc.2:
    /// the shipped headless profile sends both, plus a title request.
    #[test]
    #[ignore = "needs the real dsh on PATH; the isolated runner carries none (#231, #258): run it by name where dsh is installed"]
    fn the_managed_profile_sends_the_model_request_only() {
        let dsh = needs("dsh");
        let ws = crate::config::test_scratch("tmm-dsh-408");
        let home = ws.join(".tmm/agents/d1");
        std::fs::create_dir_all(&home).unwrap();
        let def: RegAgent = serde_json::from_value(json!({"name":"d1","backend":"dsh"})).unwrap();
        let r = render_dsh(&def, "d1", &home, "You are d1.", &[]).unwrap();
        let (port, seen) = messages_stand_in(Vec::new());
        let mut cmd = std::process::Command::new(&dsh);
        cmd.args(["--profile", PROFILE, "--", "Reply with exactly: OK"])
            .current_dir(&ws)
            .env_clear()
            .env("HOME", &ws)
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("DEEPSEEK_API_KEY", "not-a-key")
            .env("DEEPSEEK_BASE_URL", format!("http://127.0.0.1:{port}"))
            .stdin(std::process::Stdio::null());
        for (k, v) in &r.env {
            cmd.env(k, v);
        }
        let out = cmd.output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let seen = seen.lock().unwrap().clone();
        assert_eq!(seen.len(), 1, "one request, the model's: {:?}", seen.iter().map(|s| &s.0).collect::<Vec<_>>());
        assert_eq!(seen[0].0, "POST /v1/messages HTTP/1.1");
        let keys: Vec<&String> = seen[0].1.as_object().unwrap().keys().collect();
        assert!(keys.iter().any(|k| *k == "messages"), "{keys:?}");
        for field in ["dsh_session_log", "dsh_plugin_packages"] {
            assert!(!keys.iter().any(|k| *k == field), "{field} left the machine: {keys:?}");
        }
        let _ = std::fs::remove_dir_all(&ws);
    }

    /// Board #411, through the REAL dsh when one is installed, against the
    /// loopback stand-in (zero model calls): after the profile's patch layer is
    /// re-rendered, the NEXT run sends its request with the new model and
    /// effort. The model on the wire is what answers, so this is the live fact
    /// the commands promise, measured without a key or a token.
    #[test]
    #[ignore = "needs the real dsh on PATH; the isolated runner carries none (#231, #258): run it by name where dsh is installed"]
    fn a_rerendered_profile_changes_the_model_and_effort_on_the_wire_of_the_next_run() {
        let dsh = needs("dsh");
        let ws = crate::config::test_scratch("tmm-dsh-411");
        let home = ws.join(".tmm/agents/d1");
        std::fs::create_dir_all(&home).unwrap();
        let def: RegAgent = serde_json::from_value(json!({"name":"d1","backend":"dsh","model":"deepseek-flash"})).unwrap();
        let r = render_dsh(&def, "d1", &home, "You are d1.", &[]).unwrap();
        let (port, seen) = messages_stand_in(Vec::new());
        let run = || {
            let mut cmd = std::process::Command::new(&dsh);
            cmd.args(["--profile", PROFILE, "--", "Reply with exactly: OK"])
                .current_dir(&ws)
                .env_clear()
                .env("HOME", &ws)
                .env("PATH", std::env::var_os("PATH").unwrap())
                .env("DEEPSEEK_API_KEY", "not-a-key")
                .env("DEEPSEEK_BASE_URL", format!("http://127.0.0.1:{port}"))
                .stdin(std::process::Stdio::null());
            for (k, v) in &r.env {
                cmd.env(k, v);
            }
            let out = cmd.output().unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            seen.lock().unwrap().last().cloned().expect("a request").1
        };
        let first = run();
        assert_eq!(first["model"], "deepseek-flash");
        assert_eq!(first.pointer("/output_config/effort").and_then(Value::as_str), Some("high"), "no effort named: dsh's own default");

        // Between runs, as `/model` and `/effort` do it.
        assert_eq!(write_profile_patch(&home, &model_def("deepseek-v4-pro", "max")).unwrap(), crate::backends::LiveWrite::Written);
        let second = run();
        assert_eq!(second["model"], "deepseek-v4-pro", "the next run answered from the new model: {second}");
        assert_eq!(second.pointer("/output_config/effort").and_then(Value::as_str), Some("max"), "{second}");
        assert_eq!(seen.lock().unwrap().len(), 2, "one request per run");
        let _ = std::fs::remove_dir_all(&ws);
    }

    /// Board #412: the definition's MCP servers become dsh-mcp-client rows
    /// inside the patch's insert list. A variable reference is read from the
    /// environment at launch, every other value is a literal JSON string, and
    /// what dsh cannot express is refused.
    #[test]
    fn mcp_servers_render_as_native_dsh_rows_and_odd_ones_are_refused() {
        let def = |v: Value| -> shared::McpDef { serde_json::from_value(v).unwrap() };
        let rows = mcp_rows(&[
            def(json!({"name": "files", "command": "npx", "args": ["-y", "srv", "a\"b"], "env": {"TOKEN": "${GH_TOKEN}", "MODE": "ro $x"}})),
            def(json!({"name": "web_2", "url": "https://h/mcp", "headers": {"Authorization": "Bearer ${MCP_TOKEN}", "X-Id": "$ID", "X-Lit": "plain"}})),
        ])
        .unwrap();
        assert_eq!(
            rows,
            "    - id: tmm-mcp-files\n      name: '@deepseek-ai/dsh-mcp-client'\n      config:\n        serverName: \"files\"\n\
             \x20       transport: \"stdio\"\n        command: \"npx\"\n        args: [\"-y\", \"srv\", \"a\\\"b\"]\n        env:\n\
             \x20         \"MODE\": \"ro $x\"\n          \"TOKEN\": !!js \"process.env.GH_TOKEN ?? ''\"\n\
             \x20   - id: tmm-mcp-web_2\n      name: '@deepseek-ai/dsh-mcp-client'\n      config:\n        serverName: \"web_2\"\n\
             \x20       transport: \"streamable-http\"\n        url: \"https://h/mcp\"\n        headers:\n\
             \x20         \"Authorization\": !!js \"'Bearer ' + (process.env.MCP_TOKEN ?? '')\"\n\
             \x20         \"X-Id\": !!js \"process.env.ID ?? ''\"\n          \"X-Lit\": \"plain\"\n"
        );
        assert!(mcp_rows(&[def(json!({"name": "has space", "command": "x"}))]).unwrap_err().contains("1-32"));
        assert!(mcp_rows(&[def(json!({"name": "a".repeat(33), "command": "x"}))]).is_err());
        assert!(mcp_rows(&[def(json!({"name": "empty"}))]).unwrap_err().contains("neither a command nor a url"));
        assert_eq!(mcp_rows(&[]).unwrap(), "");
    }

    #[test]
    fn the_plugin_identity_is_neutral() {
        // Literal pins: this identity goes to DeepSeek with every request.
        let pkg: Value = serde_json::from_str(&plugin_package_json()).unwrap();
        assert_eq!(pkg["name"], "tmm-telemetry");
        assert_eq!(pkg["version"], "1.0.0");
        let js = plugin_js("/bin/sh '/x/helper' dsh # m");
        assert!(js.contains("export const name = 'tmm-telemetry'"));
        assert!(js.contains(r#"const NOTIFY = "/bin/sh '/x/helper' dsh # m""#), "the helper rides a JSON literal");
        for needle in ["UserPromptSubmit", "PreToolUse", "PostToolUse", "'stop.json'", "setRawMode(true)", "'SIGINT'", "is not set\\n"] {
            assert!(js.contains(needle), "{needle}");
        }
    }

    /// Render writes the whole home, owns every file (a second render is
    /// byte-identical; a stale plugin is rewritten by refresh), and nothing
    /// about the model or a key reaches the launch line or the environment.
    #[test]
    fn render_writes_an_isolated_home_and_refresh_rewrites_the_runtime() {
        let ws = crate::config::test_scratch("tmm-dsh-render");
        let home = ws.join(".tmm").join("agents").join("d1");
        std::fs::create_dir_all(&home).unwrap();
        let def: RegAgent = serde_json::from_value(json!({"name":"d1","backend":"dsh","model":"deepseek-v4-pro","effort":"high"})).unwrap();
        let r = render_dsh(&def, "d1", &home, "You are d1.", &[]).unwrap();
        let dsh = home.join("dsh");
        assert_eq!(std::fs::read_to_string(dsh.join("AGENTS.md")).unwrap(), "You are d1.");
        let patch = std::fs::read_to_string(dsh.join("profiles/tmm/cordis.patch.yml")).unwrap();
        assert!(patch.contains("deepseek-v4-pro") && patch.contains("reasoningEffort: \"high\""));
        assert!(patch.contains(&dsh.join("plugins/tmm-telemetry/index.mjs").to_string_lossy().to_string()));
        for f in ["package.json", "pnpm-workspace.yaml", "cordis.yml"] {
            assert!(dsh.join("profiles/tmm").join(f).is_file(), "{f}");
        }
        assert!(dsh.join("plugins/tmm-telemetry/package.json").is_file());
        assert!(home.join("zsh/.zshrc").is_file() && home.join("zsh/.zshenv").is_file());
        assert_eq!(r.cmd, "exec zsh -i", "the managed shell replaces the pane's own");
        assert!(!r.cmd.contains("deepseek"), "the model lives in the config");
        let env: std::collections::HashMap<_, _> = r.env.iter().cloned().collect();
        assert_eq!(env["DSH_HOME"], dsh.to_string_lossy());
        assert_eq!(env["DSH_AGENTS_HOME"], dsh.to_string_lossy());
        assert_eq!(env["ZDOTDIR"], home.join("zsh").to_string_lossy());
        assert_eq!(env["DSH_PERMISSION_MODE"], "danger-full-access");
        assert_eq!(env["DSH_TELEMETRY_DISABLED"], "1", "board #408: the OTel row is removed");
        assert!(r.env.iter().all(|(k, _)| !k.contains("KEY")), "no key in the recipe");
        let c = r.confirmation.as_ref().unwrap();
        assert_eq!(super::shared::startup_step("dsh ›", c, true), super::shared::StartupStep::Ready, "a trimmed capture of the prompt");
        assert_eq!(super::shared::startup_step("$ . /ws/launch-d1.sh", c, true), super::shared::StartupStep::Wait);

        // The identity written to disk names neither the agent nor the workspace.
        let written = std::fs::read_to_string(dsh.join("plugins/tmm-telemetry/package.json")).unwrap();
        assert_eq!(written, plugin_package_json());
        assert!(!written.contains("d1") && !written.contains(&ws.to_string_lossy().to_string()));

        // Every rendered file is OWNED: a re-render rewrites what changed,
        // drops what is no longer declared (the effort line), and restores
        // whatever was edited or emptied in between.
        let owned = [
            "dsh/AGENTS.md", "dsh/profiles/tmm/package.json", "dsh/profiles/tmm/pnpm-workspace.yaml",
            "dsh/profiles/tmm/cordis.yml", "dsh/profiles/tmm/cordis.patch.yml",
            "dsh/plugins/tmm-telemetry/index.mjs", "dsh/plugins/tmm-telemetry/package.json", "zsh/.zshenv", "zsh/.zshrc",
        ];
        let fresh: Vec<String> = owned.iter().map(|f| std::fs::read_to_string(home.join(f)).unwrap()).collect();
        for f in owned {
            std::fs::write(home.join(f), "stale").unwrap();
        }
        render_dsh(&def, "d1", &home, "You are d1.", &[]).unwrap();
        for (f, want) in owned.iter().zip(&fresh) {
            assert_eq!(&std::fs::read_to_string(home.join(f)).unwrap(), want, "{f} was not rewritten");
        }
        let plain: RegAgent = serde_json::from_value(json!({"name":"d1","backend":"dsh"})).unwrap();
        render_dsh(&plain, "d1", &home, "You are d1, again.", &[]).unwrap();
        let patch = std::fs::read_to_string(dsh.join("profiles/tmm/cordis.patch.yml")).unwrap();
        assert!(patch.contains("model: \"deepseek-flash\"") && !patch.contains("reasoningEffort"), "{patch}");
        assert_eq!(std::fs::read_to_string(dsh.join("AGENTS.md")).unwrap(), "You are d1, again.");
        assert!(!refresh(&home, &crate::agent_notifications::AgentNotificationHub::load().helper_command("dsh")).unwrap(), "nothing stale");
        std::fs::write(dsh.join("plugins/tmm-telemetry/index.mjs"), "// edited").unwrap();
        assert!(refresh(&home, &crate::agent_notifications::AgentNotificationHub::load().helper_command("dsh")).unwrap());
        assert!(std::fs::read_to_string(dsh.join("plugins/tmm-telemetry/index.mjs")).unwrap().contains("tmm-telemetry"));
        assert!(!refresh(&ws.join("not-a-home"), "x").unwrap(), "a home without the profile is not ours");
        let _ = std::fs::remove_dir_all(&ws);
    }

    pub(crate) fn which(program: &str) -> Option<std::path::PathBuf> {
        std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).map(|d| d.join(program)).find(|f| f.is_file()))
            .unwrap_or(None)
    }

    /// The tool a row cannot run without, found as `which` finds it, or the row FAILS BY NAME: such a row is
    /// `#[ignore]`d with its reason where the suite runs without it, and a person runs it by name (#231).
    pub(crate) fn needs(program: &str) -> std::path::PathBuf {
        which(program).unwrap_or_else(|| panic!("this row needs `{program}` on PATH and it is not there; it is ignored for that reason in the gate, so run it by name where {program} is installed"))
    }

    pub(crate) fn wait_for(what: &str, secs: u64, f: impl FnMut() -> bool) { crate::test_wait::until(what, std::time::Duration::from_secs(secs), f) }

    /// An EXECUTION fence for a managed zsh (board #159 B5b): a `!touch` line, waited for until it RAN. zsh reads it only
    /// once the previous prompt's line-init work (`_tmm_ready`, a stale end) and the last line's precmd are done.
    fn ran_fence(target: &str, dir: &Path) {
        let f = dir.join(format!("fence-{}", uuid::Uuid::new_v4().simple()));
        crate::tmux::send_command(target, &format!("!touch {}", crate::shell::quote_always(&f.to_string_lossy()))).unwrap();
        wait_for("the fence line ran", 10, || f.exists());
    }

    /// The pane id of a fresh one-pane session: `session:0.0` assumes the
    /// default base-index, which a user's tmux.conf may change.
    pub(crate) fn pane_id(session: &str) -> String {
        crate::tmux::run_tmux(&["display-message", "-p", "-t", session, "#{pane_id}"]).unwrap_or_default().trim().to_string()
    }

    /// A notify line that keeps every envelope as `<TMM_HOOK_SEQ>.json` in
    /// `dir`: the order the producers NAMED, which is what the inbox honours.
    pub(crate) fn seq_sink(dir: &Path) -> String {
        std::fs::create_dir_all(dir).unwrap();
        // Write then rename, as the real helper does: a reader never sees half.
        let d = crate::shell::quote_always(&dir.to_string_lossy());
        format!("cat > {d}/.part.$$ && mv {d}/.part.$$ {d}/$TMM_HOOK_SEQ.json")
    }

    /// The envelopes a sink holds, in sequence order (the seqs are equal-width
    /// microsecond numbers, so the name order is the numeric order).
    pub(crate) fn sunk(dir: &Path) -> Vec<Value> {
        let mut files: Vec<_> = std::fs::read_dir(dir)
            .map(|d| d.map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect())
            .unwrap_or_default();
        files.sort();
        files.iter().map(|f| serde_json::from_str(&std::fs::read_to_string(f).unwrap()).unwrap()).collect()
    }

    pub(super) fn events(hooks: &[Value]) -> Vec<String> {
        hooks.iter().map(|h| h["hook_event_name"].as_str().unwrap_or_default().to_string()).collect()
    }

    /// Board #53 (builder-3 12:57, validator-2 13:16 on #46): the managed shell's own prompt
    /// is dsh's ready marker, so a pane whose `dsh` cannot run read as READY: #38's hold
    /// cleared and every line went in as a dsh command that failed. Now the shell proves the
    /// binary runs (`dsh --version`, the binary's own answer) before it shows the ready prompt.
    /// dsh is not installed on this host, so a missing one and a fake one stand in.
    #[test]
    fn a_shell_whose_dsh_cannot_run_never_shows_the_ready_prompt_and_says_why() {
        let Some(zsh) = which("zsh") else { return };
        // Round 1 (validator on ff1eae4a): a failing dsh that prints the ready marker itself.
        for (tag, fake) in [("absent", None), ("broken", Some("#!/bin/sh\nexit 127\n")), ("marker", Some("#!/bin/sh\nprintf 'dsh \\342\\200\\272 '\nexit 127\n"))] {
            let dir = crate::config::test_scratch(&format!("tmm-dsh-cannot-{tag}"));
            let (bin, zdot, dsh_home) = (dir.join("bin"), dir.join("zsh"), dir.join("dsh"));
            for d in [&bin, &zdot, &dsh_home] {
                std::fs::create_dir_all(d).unwrap();
            }
            std::fs::write(zdot.join(".zshenv"), zshenv()).unwrap();
            std::fs::write(zdot.join(".zshrc"), zshrc(&seq_sink(&dir.join("hooks")))).unwrap();
            if let Some(f) = fake {
                std::fs::write(bin.join("dsh"), f).unwrap();
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(bin.join("dsh"), std::fs::Permissions::from_mode(0o755)).unwrap();
            }
            let q = |p: &std::path::Path| crate::shell::quote_always(&p.to_string_lossy());
            let session = format!("tmm-dsh-cannot-{}", &uuid::Uuid::new_v4().to_string()[..8]);
            let cmd = format!(
                "env -i HOME={} TERM=xterm-256color LANG=C.UTF-8 PATH={}:/usr/bin:/bin ZDOTDIR={} DSH_HOME={} DSH_TELEMETRY_DISABLED=1 {} -i",
                q(&dir), q(&bin), q(&zdot), q(&dsh_home), q(&zsh)
            );
            if crate::tmux::run_tmux(&["new-session", "-d", "-s", &session, "-x", "200", "-y", "50", "-c", &dir.to_string_lossy(), &cmd]).is_err() {
                return;
            }
            let target = pane_id(&session);
            let screen = || crate::tmux::capture_pane_plain(&target, Some(50)).unwrap_or_default();
            wait_for("the failure line", 15, || screen().contains("dsh cannot run here"));
            ran_fence(&target, &dir);
            let shown = screen();
            assert!(!shown.contains(READY_MARKER), "{tag}: never the ready prompt: {shown}");
            assert!(!dsh_home.join("tmm").join("ready").exists(), "{tag}: no ready file");
            // dsh has no trust dialog to answer (no markers), so the waiter's only question is
            // ready-or-not: not, so #38's hold stays and #46's timeout line fires.
            assert!(!(startup_confirmation().unwrap().ready)(&shown), "{tag}: not ready");
            assert_eq!(crate::backends::shared::startup_step(&shown, &startup_confirmation().unwrap(), true), crate::backends::shared::StartupStep::Wait, "{tag}");
            let _ = crate::tmux::run_tmux(&["kill-session", "-t", &crate::tmux::exact_session(&session)]);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// A managed dsh pane for real: the rendered `.zshrc` in an interactive
    /// zsh inside a scratch tmux session, with a FAKE `dsh` on PATH that
    /// records its argv (NUL-separated, one file per run) and plays the
    /// plugin's part — it records a session, marks the prompt reported and
    /// writes the Stop payload. `mode` changes that: `kill` dies with 130 and
    /// `fail` with 3, both before reporting anything. Envelopes land in a
    /// sequence-ordered sink.
    pub(super) struct ScratchPane {
        pub(super) dir: std::path::PathBuf,
        session: String,
        target: String,
        cmd: String,
    }

    impl ScratchPane {
        pub(super) fn start(tag: &str, extra_path: &[std::path::PathBuf]) -> Option<ScratchPane> {
            let zsh = which("zsh")?;
            let dir = crate::config::test_scratch(&format!("tmm-dsh-{tag}"));
            let (bin, zdot, dsh_home) = (dir.join("bin"), dir.join("zsh"), dir.join("dsh"));
            for d in [&bin, &zdot, &dsh_home] {
                std::fs::create_dir_all(d).unwrap();
            }
            std::fs::write(zdot.join(".zshenv"), zshenv()).unwrap();
            std::fs::write(zdot.join(".zshrc"), zshrc(&seq_sink(&dir.join("hooks")))).unwrap();
            // The shell asks `dsh --version` before its ready prompt (board #53): answered
            // first, and not counted as a run.
            let fake = "#!/bin/sh\n\
                [ \"$1\" = --version ] && { echo 'dsh 0.2.0-fake'; exit 0; }\n\
                n=$(ls \"$FAKE_D\" | grep -c '^argv-'); n=$((n+1))\n\
                [ -f \"$DSH_HOME/profiles/tmm/cordis.patch.yml\" ] && cp \"$DSH_HOME/profiles/tmm/cordis.patch.yml\" \"$FAKE_D/patch-$n\"\n\
                : > \"$FAKE_D/argv-$n.part\"\n\
                for a in \"$@\"; do printf '%s\\0' \"$a\" >> \"$FAKE_D/argv-$n.part\"; done\n\
                mv \"$FAKE_D/argv-$n.part\" \"$FAKE_D/argv-$n\"\n\
                case \"$(cat \"$FAKE_D/mode\" 2>/dev/null)\" in kill) exit 130 ;; fail) exit 3 ;; hang) : > \"$DSH_HOME/tmm/prompted\"; exec sleep 600 ;; slow) while [ ! -f \"$FAKE_D/release\" ]; do sleep 0.1; done ;; esac\n\
                sid=session-0000-test; [ -f \"$FAKE_D/per-run\" ] && sid=$(printf 'session-%04d-test' \"$n\")\n\
                mkdir -p \"$DSH_HOME/tmm\" \"$DSH_HOME/sessions/k/$sid\"\n\
                printf '%s' \"$sid\" > \"$DSH_HOME/tmm/session\"\n\
                : > \"$DSH_HOME/tmm/prompted\"\n\
                printf '[dsh] · fake-model · ctx %s/1000000' $((n * 250000)) > \"$DSH_HOME/tmm/vitals\"\n\
                printf '{\"hook_event_name\":\"Stop\",\"session_id\":\"%s\",\"last_assistant_message\":\"ok %s\",\"dsh_reason\":\"completed\"}' \"$sid\" \"$n\" > \"$DSH_HOME/tmm/stop.json\"\n";
            std::fs::write(bin.join("dsh"), fake).unwrap();
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(bin.join("dsh"), std::fs::Permissions::from_mode(0o755)).unwrap();
            let session = format!("tmm-dsh-test-{}", &uuid::Uuid::new_v4().to_string()[..8]);
            let q = |p: &std::path::Path| crate::shell::quote_always(&p.to_string_lossy());
            let mut path = vec![bin.to_string_lossy().to_string()];
            path.extend(extra_path.iter().map(|p| p.to_string_lossy().to_string()));
            path.extend(["/usr/bin".to_string(), "/bin".to_string()]);
            let cmd = format!(
                "env -i HOME={} TERM=xterm-256color LANG=C.UTF-8 PATH={} ZDOTDIR={} DSH_HOME={} DSH_TELEMETRY_DISABLED=1 FAKE_D={} {} -i",
                q(&dir), crate::shell::quote_always(&path.join(":")), q(&zdot), q(&dsh_home), q(&dir), q(&zsh)
            );
            let started = crate::tmux::run_tmux(&["new-session", "-d", "-s", &session, "-x", "200", "-y", "50", "-c", &dir.to_string_lossy(), &cmd]);
            if started.is_err() {
                let _ = std::fs::remove_dir_all(&dir);
                return None;
            }
            let pane = ScratchPane { dir, target: pane_id(&session), session, cmd };
            wait_for("the dsh prompt", 15, || pane.screen().contains(READY_MARKER));
            Some(pane)
        }
        /// Kill the pane mid-whatever and start the same agent again (what a
        /// restart does: a new window over the same home).
        fn relaunch(&mut self) {
            let _ = crate::tmux::run_tmux(&["kill-session", "-t", &crate::tmux::exact_session(&self.session)]);
            crate::tmux::run_tmux(&["new-session", "-d", "-s", &self.session, "-x", "200", "-y", "50", "-c", &self.dir.to_string_lossy(), &self.cmd]).unwrap();
            self.target = pane_id(&self.session);
            wait_for("the relaunched prompt", 15, || self.screen().contains(READY_MARKER));
        }
        /// A restart that hands the old conversation back, the way
        /// `relaunch_line` does (`TMM_DSH_SESSION=<id>` on the launch line).
        fn relaunch_resuming(&mut self, id: &str) {
            let _ = crate::tmux::run_tmux(&["kill-session", "-t", &crate::tmux::exact_session(&self.session)]);
            let cmd = self.cmd.replacen("env -i ", &format!("env -i TMM_DSH_SESSION={id} "), 1);
            crate::tmux::run_tmux(&["new-session", "-d", "-s", &self.session, "-x", "200", "-y", "50", "-c", &self.dir.to_string_lossy(), &cmd]).unwrap();
            self.target = pane_id(&self.session);
            wait_for("the relaunched prompt", 15, || self.screen().contains(READY_MARKER));
        }
        fn target(&self) -> String {
            self.target.clone()
        }
        fn ran_fence(&self) { ran_fence(&self.target, &self.dir) }
        fn screen(&self) -> String {
            crate::tmux::capture_pane_plain(&self.target(), Some(50)).unwrap_or_default()
        }
        fn runs(&self) -> usize {
            std::fs::read_dir(&self.dir).unwrap().filter(|e| {
                let n = e.as_ref().unwrap().file_name();
                let n = n.to_string_lossy();
                n.starts_with("argv-") && !n.ends_with(".part")
            }).count()
        }
        fn argv(&self, n: usize) -> Vec<String> {
            let bytes = std::fs::read(self.dir.join(format!("argv-{n}"))).unwrap();
            let mut out: Vec<String> = bytes.split(|b| *b == 0).map(|s| String::from_utf8(s.to_vec()).unwrap()).collect();
            out.pop();
            out
        }
        pub(super) fn hooks(&self) -> Vec<Value> {
            sunk(&self.dir.join("hooks"))
        }
        fn stops(&self) -> Vec<Value> {
            self.hooks().into_iter().filter(|h| h["hook_event_name"] == "Stop").collect()
        }
        /// Type one line through the REAL delivery primitive and wait for the
        /// Stop the shell sends when the prompt is back.
        pub(super) fn deliver(&self, line: &str) -> usize {
            let stops = self.stops().len();
            crate::tmux::send_command(&self.target(), line).unwrap();
            wait_for("the Stop", 10, || self.stops().len() > stops);
            self.runs()
        }
        pub(super) fn mode(&self, mode: Option<&str>) {
            match mode {
                Some(m) => std::fs::write(self.dir.join("mode"), m).unwrap(),
                None => {
                    let _ = std::fs::remove_file(self.dir.join("mode"));
                }
            }
        }
    }

    impl Drop for ScratchPane {
        fn drop(&mut self) {
            let _ = crate::tmux::run_tmux(&["kill-session", "-t", &crate::tmux::exact_session(&self.session)]);
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// Board #404 condition 1: a message reaches dsh's argv byte-exact and
    /// NOTHING in it runs — quotes, `$VAR`, backticks, `$(…)`, `;`, `&`, `|`,
    /// `>` and a newline (delivered as a bracketed paste), a tab (typed), and
    /// lines that start with `-` or `--`. A line starting `!` is a plain
    /// shell command, by design. Every turn after the first resumes the
    /// session the run recorded.
    #[test]
    fn a_delivered_line_is_one_quoted_argument_and_nothing_in_it_runs() {
        let Some(pane) = ScratchPane::start("quote", &[]) else {
            eprintln!("skipped: no zsh or no tmux server");
            return;
        };
        let canary = |n: &str| pane.dir.join(format!("canary-{n}"));
        let c = |n: &str| canary(n).to_string_lossy().to_string();
        let evil = format!(
            "hello 'single' \"double\" $HOME `touch {}` $(touch {}) ; touch {} & | > {}\nsecond line \\ end",
            c("bt"), c("subst"), c("semi"), c("redir")
        );
        let n = pane.deliver(&evil);
        assert_eq!(pane.argv(n), vec!["--profile", "tmm", "--", evil.as_str()], "the first turn starts a session");
        for (i, line) in ["-n not a flag", "--help", "col1\tcol2 & echo $((1+1))"].into_iter().enumerate() {
            let n = pane.deliver(line);
            assert_eq!(pane.argv(n), vec!["--profile", "tmm", "--session-id", "session-0000-test", "--", line], "line {i}");
        }
        for name in ["bt", "subst", "semi", "redir"] {
            assert!(!canary(name).exists(), "{name} ran");
        }
        assert_eq!(pane.stops()[0]["last_assistant_message"], "ok 1", "the run's own Stop is the one sent");
        assert!(!pane.hooks().iter().any(|h| h["hook_event_name"] == "UserPromptSubmit"), "a run that reported its prompt is not reported twice");

        let (runs, hooks) = (pane.runs(), pane.hooks().len());
        crate::tmux::send_command(&pane.target(), &format!("!touch {}", c("bang"))).unwrap();
        wait_for("the ! command", 10, || canary("bang").exists());
        pane.ran_fence();
        assert_eq!((pane.runs(), pane.hooks().len()), (runs, hooks), "a shell line is no turn");
    }

    /// Board #411: a model or effort change is the NEXT turn's, in the same
    /// pane, with no restart. Every dsh turn is a fresh process that reads the
    /// profile, so re-rendering the patch layer is all it takes; the fake dsh
    /// copies the patch it was started with, which is what the real one reads.
    /// `/new` forgets the recorded session and the turn after it has no
    /// `--session-id`, while an ordinary turn resumes.
    #[test]
    fn a_model_effort_and_new_conversation_reach_the_next_turn_without_a_restart() {
        let Some(pane) = ScratchPane::start("live411", &[]) else {
            eprintln!("skipped: no zsh or no tmux server");
            return;
        };
        let profile = pane.dir.join("dsh").join("profiles").join(PROFILE);
        assert_eq!(write_profile_patch(&pane.dir, &model_def("x", "")).unwrap(), LiveWrite::NoConfig, "a home with no profile is rendered by spawn: nothing is written, and nothing is known about what runs");
        assert!(!profile.exists(), "and nothing was created");
        std::fs::create_dir_all(&profile).unwrap();
        assert_eq!(write_profile_patch(&pane.dir, &model_def("deepseek-flash", "")).unwrap(), LiveWrite::Written);
        let patch = |n: usize| std::fs::read_to_string(pane.dir.join(format!("patch-{n}"))).unwrap();

        let n = pane.deliver("one");
        assert!(patch(n).contains("model: \"deepseek-flash\"") && !patch(n).contains("reasoningEffort"), "{}", patch(n));
        assert!(!pane.argv(n).iter().any(|a| a == "--session-id"), "the first turn starts a conversation");

        // The change lands between turns, in the running pane.
        assert_eq!(write_profile_patch(&pane.dir, &model_def("deepseek-v4-pro", "max")).unwrap(), LiveWrite::Written, "the patch changed");
        assert_eq!(write_profile_patch(&pane.dir, &model_def("deepseek-v4-pro", "max")).unwrap(), LiveWrite::AlreadyCurrent, "and the same text is not rewritten");
        let n = pane.deliver("two");
        assert!(patch(n).contains("model: \"deepseek-v4-pro\"") && patch(n).contains("reasoningEffort: \"max\""), "the next turn read the new profile: {}", patch(n));
        assert_eq!(pane.argv(n)[..4], ["--profile", "tmm", "--session-id", "session-0000-test"], "and it is still the same conversation");

        // /new: the next line starts another one.
        assert!(new_conversation(&pane.dir).unwrap(), "there was a session to leave");
        let n = pane.deliver("three");
        assert!(!pane.argv(n).iter().any(|a| a == "--session-id"), "a fresh conversation: {:?}", pane.argv(n));
        assert!(patch(n).contains("deepseek-v4-pro"), "the model change persists across /new");
        assert!(!pane.dir.join("dsh/tmm/new").exists(), "and the shell consumed the request with that turn");
        assert_eq!(pane.runs(), 3);
    }

    /// Board #411 review P1-D: `/new` is a decision that outlives what could
    /// undo a bare deletion of the recorded session — a restart handing the old
    /// conversation back, and a running turn's plugin writing the session after
    /// the command (cold start, a turn in flight). The next turn is fresh, the
    /// one after resumes THAT fresh session, and the old one stays on disk.
    #[test]
    fn a_new_conversation_survives_a_restart_and_is_refused_while_a_turn_runs() {
        let Some(mut pane) = ScratchPane::start("new411", &[]) else {
            eprintln!("skipped: no zsh or no tmux server");
            return;
        };
        std::fs::write(pane.dir.join("per-run"), "").unwrap();
        let sessions = pane.dir.join("dsh/sessions/k");
        let id = |n: usize| format!("session-{n:04}-test");

        let n = pane.deliver("one");
        assert_eq!(n, 1);
        assert!(sessions.join(id(1)).is_dir(), "the first conversation");

        // Idle /new, then a restart that hands the old conversation back.
        new_conversation(&pane.dir).unwrap();
        pane.relaunch_resuming(&id(1));
        let n = pane.deliver("two");
        assert!(!pane.argv(n).iter().any(|a| a == "--session-id"), "the restart did not bring the old conversation back: {:?}", pane.argv(n));
        let n = pane.deliver("three");
        assert_eq!(pane.argv(n)[..4], ["--profile", "tmm", "--session-id", id(2).as_str()], "and the next turn resumes the FRESH session");
        assert!(sessions.join(id(1)).is_dir(), "the old conversation is kept on disk");

        // /new while a turn runs is REFUSED: the run records its session after the command, and
        // refusing removes that race. Nothing is written; the turn ends; then it is accepted.
        pane.mode(Some("slow"));
        let before = pane.runs();
        crate::tmux::send_command(&pane.target(), "slow turn").unwrap();
        wait_for("the slow run to start", 10, || pane.runs() > before);
        let err = new_conversation(&pane.dir).unwrap_err();
        assert!(err.contains("wait for it to end"), "{err}");
        assert!(!pane.dir.join("dsh/tmm/new").exists(), "a refused /new leaves no request behind");
        let stops = pane.stops().len();
        std::fs::write(pane.dir.join("release"), "").unwrap();
        wait_for("the slow run's Stop", 10, || pane.stops().len() > stops);
        pane.mode(None);
        wait_for("the prompt", 10, || !pane.dir.join("dsh/tmm/open").exists());
        assert!(new_conversation(&pane.dir).unwrap(), "at the prompt it is accepted");
        let n = pane.deliver("five");
        assert!(!pane.argv(n).iter().any(|a| a == "--session-id"), "{:?}", pane.argv(n));
        let last = pane.runs();
        let n = pane.deliver("six");
        assert_eq!(n, last + 1);
        assert_eq!(pane.argv(n)[..4], ["--profile", "tmm", "--session-id", id(last).as_str()], "resumes the fresh one");
    }

    /// Review P1-D residual: the command's only write is the marker. The shell
    /// that consumes it owns the session cleanup, so a delayed command-side
    /// delete cannot remove the id the plugin recorded for the FRESH
    /// conversation: publish, let the shell consume it and record a fresh id,
    /// "finish the command" (it has nothing left to do), and the next turn
    /// resumes that fresh id.
    #[test]
    fn the_command_publishes_the_marker_and_the_shell_owns_the_cleanup() {
        let Some(pane) = ScratchPane::start("commit411", &[]) else {
            eprintln!("skipped: no zsh or no tmux server");
            return;
        };
        std::fs::write(pane.dir.join("per-run"), "").unwrap();
        let session = pane.dir.join("dsh/tmm/session");
        let id = |n: usize| format!("session-{n:04}-test");
        pane.deliver("one");
        assert_eq!(std::fs::read_to_string(&session).unwrap(), id(1));

        assert!(new_conversation(&pane.dir).unwrap());
        assert_eq!(std::fs::read_to_string(&session).unwrap(), id(1), "the command did not touch the recorded session: only the shell does, when it consumes the marker");
        assert!(pane.dir.join("dsh/tmm/new").exists());

        // The shell consumes the marker with the next turn; the plugin records the fresh id.
        let n = pane.deliver("two");
        assert!(!pane.argv(n).iter().any(|a| a == "--session-id"));
        assert_eq!(std::fs::read_to_string(&session).unwrap(), id(2), "the fresh conversation is recorded");

        // The command's tail, had it a delayed delete, would land here: it has none, so the
        // next turn resumes the fresh id (this is the barrier after publication).
        let n = pane.deliver("three");
        assert_eq!(pane.argv(n)[..4], ["--profile", "tmm", "--session-id", id(2).as_str()]);
        // Saying /new when the marker already stands is harmless and still one request.
        assert!(new_conversation(&pane.dir).unwrap());
        assert!(new_conversation(&pane.dir).unwrap());
        let n = pane.deliver("four");
        assert!(!pane.argv(n).iter().any(|a| a == "--session-id"));
    }

    /// Boards #411 x #412: a live model change re-renders the WHOLE patch
    /// from the definition, so the definition's MCP rows and the skill
    /// provider's root survive it — the live write and the render are one
    /// document, never a model-only patch that drops the agent's tools.
    #[test]
    fn a_live_model_change_keeps_the_mcp_rows_and_the_skill_root() {
        let home = crate::config::test_scratch("tmm-dsh-live412");
        std::fs::create_dir_all(&home).unwrap();
        let mcp = json!([{"name": "echo", "command": "node", "args": ["srv.mjs"]}]).to_string();
        let def = |model: &str| -> RegAgent { serde_json::from_value(json!({"name": "d1", "backend": "dsh", "model": model, "mcp": mcp})).unwrap() };
        // One real skill, so the live write is seen to leave its link alone.
        let skill = home.join("lib/hello-skill");
        std::fs::create_dir_all(&skill).unwrap();
        std::fs::write(skill.join("SKILL.md"), "---\nname: hello-skill\ndescription: Greet.\n---\n\nSay hello.\n").unwrap();
        let skills = [crate::projects::skills::ResolvedSkill { name: "hello-skill".into(), dir: skill.clone(), description: "Greet.".into() }];
        render_dsh(&def("deepseek-flash"), "d1", &home, "You are d1.", &skills).unwrap();
        let link = home.join("dsh/tmm/skills/hello-skill");
        let path = home.join("dsh/profiles/tmm/cordis.patch.yml");
        let rendered = std::fs::read_to_string(&path).unwrap();
        assert_eq!(write_profile_patch(&home, &def("deepseek-flash")).unwrap(), crate::backends::LiveWrite::AlreadyCurrent, "the live write renders exactly what spawn did");
        assert_eq!(write_profile_patch(&home, &def("deepseek-v4-pro")).unwrap(), crate::backends::LiveWrite::Written);
        let live = std::fs::read_to_string(&path).unwrap();
        assert!(live.contains("model: \"deepseek-v4-pro\""));
        assert!(live.contains("- id: tmm-mcp-echo\n") && live.contains("customSkillDirs: ["), "{live}");
        assert_eq!(live.replace("deepseek-v4-pro", "deepseek-flash"), rendered, "only the model changed");
        assert!(link.symlink_metadata().unwrap().file_type().is_symlink(), "the skill link survives the live write");
        assert_eq!(std::fs::read_link(&link).unwrap(), skill, "with its target");
        assert_eq!(std::fs::read_to_string(link.join("SKILL.md")).unwrap(), "---\nname: hello-skill\ndescription: Greet.\n---\n\nSay hello.\n", "and its content");
        let _ = std::fs::remove_dir_all(&home);
    }

    /// Review P1-B: the live patch is replaced WHOLE. A reader that opens it
    /// while it is being rewritten — a dsh turn starting — sees all of one
    /// document or all of the other, never an empty or half-written file.
    #[test]
    fn a_reader_at_publication_sees_a_whole_patch() {
        let dir = crate::config::test_scratch("tmm-dsh-atomic");
        let profile = dir.join("dsh").join("profiles").join(PROFILE);
        std::fs::create_dir_all(&profile).unwrap();
        let entry = dir.join("dsh").join("plugins").join(PLUGIN_NAME).join("index.mjs");
        let root = skill_root(&dir.join("dsh"));
        let (a, b) = (profile_patch_yml(&entry, "deepseek-flash", "", "", &root), profile_patch_yml(&entry, "deepseek-v4-pro", "max", "", &root));
        assert_eq!(write_profile_patch(&dir, &model_def("deepseek-flash", "")).unwrap(), crate::backends::LiveWrite::Written);
        let path = profile.join("cordis.patch.yml");
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (reader_stop, reader_path, docs) = (stop.clone(), path.clone(), [a.clone(), b.clone()]);
        let reader = std::thread::spawn(move || {
            let mut reads = 0usize;
            while !reader_stop.load(std::sync::atomic::Ordering::Relaxed) {
                let text = std::fs::read_to_string(&reader_path).expect("the file is never absent");
                assert!(docs.contains(&text), "a torn read ({} bytes): {text:?}", text.len());
                reads += 1;
            }
            reads
        });
        for i in 0..400 {
            let (m, e) = if i % 2 == 0 { ("deepseek-v4-pro", "max") } else { ("deepseek-flash", "") };
            write_profile_patch(&dir, &model_def(m, e)).unwrap();
        }
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(reader.join().unwrap() > 0, "the reader ran");
        let leftovers: Vec<_> = std::fs::read_dir(&profile).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).filter(|n| n.contains(".tmp-")).collect();
        assert!(leftovers.is_empty(), "no temp file is left behind: {leftovers:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_commands_the_app_runs_and_the_model_ids_it_accepts() {
        use super::super::AppCommand::*;
        let parse = |n: &str, a: &str| app_command(n, a);
        assert_eq!(parse("/model", "deepseek-v4-pro"), Some(Ok(Model("deepseek-v4-pro".into()))));
        assert_eq!(parse("/model", "  deepseek-flash  "), Some(Ok(Model("deepseek-flash".into()))));
        assert_eq!(parse("/effort", "max"), Some(Ok(Effort("max".into()))));
        assert_eq!(parse("/new", ""), Some(Ok(NewConversation)));
        for (n, a) in [("/model", ""), ("/model", "a b"), ("/effort", ""), ("/effort", "high low"), ("/new", "now")] {
            assert!(matches!(parse(n, a), Some(Err(e)) if e.starts_with("usage: ")), "{n} {a}");
        }
        for c in ["/compact", "/clear", "/goal", "/models", "model", "/MODEL", "/"] {
            assert_eq!(parse(c, ""), None, "{c} is not ours: typed as before");
        }
        for m in ["", "deepseek-flash", "deepseek-v4-pro", "vendor/model:1.5_x"] {
            assert_eq!(model_id_error(m), None, "{m}");
        }
        for m in ["a b", "a;b", "$(x)", "a\nb", "m'", &"x".repeat(101)] {
            assert!(model_id_error(m).is_some(), "{m:?}");
        }
        for k in known_models() {
            assert_eq!(model_id_error(k), None);
        }
    }

    #[test]
    fn every_run_ends_its_turn_once_and_a_failed_launch_is_failed() {
        let node_dir = which("node").and_then(|n| n.parent().map(Path::to_path_buf));
        let real = which("dsh").and_then(|d| d.parent().map(Path::to_path_buf));
        let extra: Vec<_> = [node_dir, real].into_iter().flatten().collect();
        let Some(pane) = ScratchPane::start("ends", &extra) else {
            eprintln!("skipped: no zsh or no tmux server");
            return;
        };
        let line = "a \"quoted\" back\\slash, a\ttab, é 中文 and $HOME";
        let check = |mode: &str, want_reason: &str, want_exit: Option<i64>| {
            let before = pane.hooks().len();
            pane.deliver(line);
            let new: Vec<Value> = pane.hooks().split_off(before);
            assert_eq!(events(&new), ["UserPromptSubmit", "Stop"], "{mode}: {new:?}");
            assert_eq!(new[0]["prompt"], line, "{mode}: the prompt is reported for the run, byte-exact");
            assert_eq!(new[1]["dsh_reason"], want_reason, "{mode}");
            assert_eq!(new[1]["last_assistant_message"], "", "{mode}: no invented reply");
            assert_eq!(new[1].get("dsh_exit").and_then(Value::as_i64), want_exit, "{mode}");
            normalize_kind(new[1].as_object().unwrap()).unwrap()
        };
        pane.mode(Some("kill"));
        assert_eq!(check("kill", "interrupted", None), "completed");
        pane.mode(Some("fail"));
        assert_eq!(check("fail", "error", Some(3)), "failed");
        // The real dsh with a DSH_HOME that has no `tmm` profile is its own row (#231): real_dsh_tests.rs.
    }

    /// A run that never ends — dsh wedged, the window killed or the agent
    /// restarted mid-turn — sends no Stop; the NEXT shell over the same home
    /// ends that turn at its first prompt, as an interrupt, so lines held for
    /// it are not held forever (dsh takes no overdue release). Exactly one
    /// end: the shell after that sends nothing more.
    #[test]
    fn a_run_left_open_by_a_dead_shell_is_ended_by_the_next_one() {
        let Some(mut pane) = ScratchPane::start("restart", &[]) else {
            eprintln!("skipped: no zsh or no tmux server");
            return;
        };
        pane.mode(Some("hang"));
        crate::tmux::send_command(&pane.target(), "a turn that never ends").unwrap();
        wait_for("the hung run", 10, || pane.runs() == 1);
        std::thread::sleep(std::time::Duration::from_millis(300)); // grace: the hung fake owns the pane, no fence can run; 300 ms, unmeasured, chosen by hand on 2026-10-16 (b956b939)
        assert!(pane.stops().is_empty(), "nothing ends a run that is still running");
        pane.mode(None);
        pane.relaunch();
        wait_for("the stale turn's end", 10, || pane.stops().len() == 1);
        let stop = pane.stops().pop().unwrap();
        assert_eq!(stop["dsh_reason"], "interrupted");
        assert_eq!(stop["last_assistant_message"], "");
        assert_eq!(normalize_kind(stop.as_object().unwrap()), Ok("completed"));
        assert!(!pane.hooks().iter().any(|h| h["hook_event_name"] == "UserPromptSubmit"), "its prompt was already reported");
        pane.relaunch();
        pane.ran_fence();
        assert_eq!(pane.stops().len(), 1, "one end, not one per shell");
        pane.deliver("the next turn works");
        assert_eq!(pane.stops().len(), 2);
    }

    /// Board #413 review P2-A: a process state is read only from a clean
    /// observation. ps must succeed and print exactly one state word; a
    /// state word must start with a state letter. Anything else is unknown,
    /// and `owns_input` takes unknown as not live.
    #[test]
    fn a_process_state_is_believed_only_from_a_clean_observation() {
        use std::os::unix::process::ExitStatusExt;
        let ps = |code: i32, out: &str| Some(std::process::Output {
            status: std::process::ExitStatus::from_raw(code << 8),
            stdout: out.as_bytes().to_vec(),
            stderr: Vec::new(),
        });
        assert_eq!(ps_state(ps(0, "Ss+\n")).as_deref(), Some("Ss+"));
        assert_eq!(ps_state(ps(0, "  Z\n")).as_deref(), Some("Z"));
        assert_eq!(ps_state(ps(1, "")), None, "ps found no such pid");
        assert_eq!(ps_state(ps(1, "S\n")), None, "a failed ps is no answer, whatever it printed");
        assert_eq!(ps_state(ps(0, "")), None);
        assert_eq!(ps_state(ps(0, "S\nZ\n")), None, "two answers for one pid");
        assert_eq!(ps_state(ps(0, "STAT S\n")), None, "a header is not a state");
        assert_eq!(ps_state(ps(0, "S garbage\n")), None, "a state and more is not one answer");
        assert_eq!(ps_state(None), None, "ps could not run");
        for live in ["S", "R", "D", "T", "t", "I", "W", "Ss+", "R+", "S<l", "SN", "Ss", "U", "S+", "I<"] {
            assert_eq!(state_is_live(live), Some(true), "{live}");
        }
        for dead in ["Z", "Z+", "X", "x", "Zs"] {
            assert_eq!(state_is_live(dead), Some(false), "{dead}");
        }
        for junk in ["", "z", "1234", "+S", "S\u{7}", "é", "ERROR", "STAT", "Sgarbage", "S1", "Q", "RUNNING"] {
            assert_eq!(state_is_live(junk), None, "{junk:?}");
            assert!(!owner_verdict(Some(junk)), "unknown is not live: {junk:?}");
        }
        assert!(!owner_verdict(None), "no observation is not live");
        assert!(!owner_verdict(Some("Z+")));
        assert!(owner_verdict(Some("Ss+")));
    }

    /// Review P1-A2: the ready file is believed only while the shell it names
    /// is alive — a stale file (its shell killed) or a nameless one is not
    /// readiness. Board #413: nor is a zombie (exited, not yet reaped).
    #[test]
    fn a_ready_file_is_believed_only_while_its_owner_lives() {
        let home = crate::config::test_scratch("tmm-dsh-owner");
        let file = home.join("dsh/tmm/ready");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let me = std::process::id();
        assert!(!input_ready(&home, Some(me)), "no file");
        std::fs::write(&file, format!("{me} %3")).unwrap();
        assert!(input_ready(&home, Some(me)), "a live owner that is the pane's process");
        assert!(!input_ready(&home, Some(me + 1)), "alive, but not the pane's process");
        assert!(!input_ready(&home, None), "a pane whose process cannot be read");
        let mut gone = std::process::Command::new("true").spawn().unwrap();
        let dead = gone.id();
        gone.wait().unwrap();
        std::fs::write(&file, format!("{dead} %3")).unwrap();
        assert!(!input_ready(&home, Some(dead)), "its owner is dead");
        // Board #413: an owner that has exited but is not reaped yet — a
        // zombie, which signal 0 still finds — is not alive either. A child
        // of this test that exits and is not waited for is exactly that.
        let mut zombie = std::process::Command::new("true").spawn().unwrap();
        let z = zombie.id();
        wait_for("the child to become a zombie", 5, || {
            std::fs::read_to_string(format!("/proc/{z}/stat")).ok().and_then(|s| s.rsplit_once(')').map(|(_, r)| r.trim_start().starts_with('Z'))).unwrap_or_else(|| {
                // No /proc (macOS): ps's state column.
                std::process::Command::new("ps").args(["-o", "stat=", "-p", &z.to_string()]).output().is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim().starts_with('Z'))
            })
        });
        assert_eq!(unsafe { libc::kill(z as i32, 0) }, 0, "signal 0 still finds a zombie");
        std::fs::write(&file, format!("{z} %3")).unwrap();
        assert!(!input_ready(&home, Some(z)), "a zombie owner reads nothing");
        zombie.wait().unwrap();
        for junk in ["", "abc", "1 %1", "0"] {
            std::fs::write(&file, junk).unwrap();
            assert!(!input_ready(&home, Some(me)), "{junk:?}");
        }
        let _ = std::fs::remove_dir_all(&home);
    }

    /// Board #410 P1-D: a steer reader's claim (`tmm/steer-ready`) is the
    /// second half of the ONE readiness predicate, and it is believed only
    /// for THIS run of THIS pane: a live owner whose parent is the pane's
    /// process, naming the run the shell minted last, in the mode it loaded.
    #[test]
    fn a_steer_claim_is_believed_only_for_this_run_of_this_pane() {
        let home = crate::config::test_scratch("tmm-dsh-claim");
        let state = home.join("dsh/tmm");
        std::fs::create_dir_all(&state).unwrap();
        let me = std::process::id();
        // A child of this test is a reader whose parent (this test) plays
        // the pane's process.
        let mut reader = std::process::Command::new("sleep").arg("30").spawn().unwrap();
        let pid = reader.id();
        std::fs::write(state.join("run"), "1797.1\n").unwrap();
        let claim = |text: &str| std::fs::write(state.join("steer-ready"), text).unwrap();
        assert!(!input_ready(&home, Some(me)), "no claim, no shell");
        claim(&format!("{pid} 1797.1 steer"));
        assert!(input_ready(&home, Some(me)), "this run, this pane, a live reader");
        assert!(!input_ready(&home, Some(me + 1)), "another pane's process");
        assert!(!input_ready(&home, None), "a pane whose process cannot be read");
        claim(&format!("{pid} 1797.0 steer"));
        assert!(!input_ready(&home, Some(me)), "a claim an earlier run left");
        claim(&format!("{pid} 1797.1 queue"));
        assert!(!input_ready(&home, Some(me)), "not the steer mode");
        claim(&format!("{me} 1797.1 steer"));
        assert!(!input_ready(&home, Some(me)), "the pane's process itself is no reader (its parent is not the pane)");
        for junk in ["", "abc", &format!("{pid} steer"), &format!("{pid}  steer"), &format!("{pid} 1797.1 steer x")] {
            claim(junk);
            assert!(!input_ready(&home, Some(me)), "{junk:?}");
        }
        claim(&format!("{pid} 1797.1 steer"));
        std::fs::remove_file(state.join("run")).unwrap();
        assert!(!input_ready(&home, Some(me)), "no run minted");
        std::fs::write(state.join("run"), "1797.1\n").unwrap();
        reader.kill().unwrap();
        reader.wait().unwrap();
        assert!(!input_ready(&home, Some(me)), "a dead reader");
        let _ = std::fs::remove_dir_all(&home);
    }

    /// Review P1-A2, through the PRODUCTION launcher: the launch script is
    /// sourced into the pane's own ordinary shell, exactly as spawn types it,
    /// and `exec`s the managed zsh — which therefore IS the pane's process
    /// (`pane_pid`), the only owner a ready file may name. Killed while idle
    /// (SIGKILL: no trap runs), it takes the pane with it — no ordinary shell
    /// is left to read a chat line with `;` and `$( )` — and the ready file it
    /// leaves behind is not believed. Starting it again makes a new owner.
    #[test]
    fn the_pane_ends_with_its_managed_shell_and_its_stale_ready_file_is_not_believed() {
        let Some(zsh) = which("zsh") else {
            eprintln!("skipped: no zsh");
            return;
        };
        let dir = crate::config::test_scratch("tmm-dsh-launch");
        let home = dir.join("home");
        let (bin, zdot) = (dir.join("bin"), home.join("zsh"));
        for d in [&bin, &zdot, &home.join("dsh")] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(zdot.join(".zshenv"), zshenv()).unwrap();
        std::fs::write(zdot.join(".zshrc"), zshrc(&seq_sink(&dir.join("hooks")))).unwrap();
        // A dsh that answers for itself: the shell shows its ready prompt only then (board #53).
        std::fs::write(bin.join("dsh"), "#!/bin/sh\n[ \"$1\" = --version ] && echo 'dsh 0.2.0-fake'\n").unwrap();
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(bin.join("dsh"), std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let q = |p: &Path| crate::shell::quote_always(&p.to_string_lossy());
        let zsh_dir = zsh.parent().unwrap().to_path_buf();
        let prefix = format!(
            "ZDOTDIR={} DSH_HOME={} PATH={}",
            q(&zdot), q(&home.join("dsh")), crate::shell::quote_always(&format!("{}:{}:/usr/bin:/bin", bin.display(), zsh_dir.display()))
        );
        let script = super::super::shared::write_launch_script(&home, "d1", &format!("{prefix} {LAUNCH}")).unwrap();
        let canary = dir.join("canary");
        struct Kill(Vec<String>, std::path::PathBuf);
        impl Drop for Kill {
            fn drop(&mut self) {
                for s in &self.0 {
                    let _ = crate::tmux::run_tmux(&["kill-session", "-t", &crate::tmux::exact_session(s)]);
                }
                let _ = std::fs::remove_dir_all(&self.1);
            }
        }
        let mut guard = Kill(Vec::new(), dir.clone());
        let launch = |guard: &mut Kill| -> Option<(String, String)> {
            let session = format!("tmm-dsh-launch-{}", &uuid::Uuid::new_v4().to_string()[..8]);
            let outer = format!("env -i HOME={} TERM=xterm-256color LANG=C.UTF-8 PS1='outer$ ' /bin/sh", q(&dir));
            crate::tmux::run_tmux(&["new-session", "-d", "-s", &session, "-x", "160", "-y", "30", "-c", &dir.to_string_lossy(), &outer]).ok()?;
            guard.0.push(session.clone());
            let target = pane_id(&session);
            let screen = || crate::tmux::capture_pane_plain(&target, Some(30)).unwrap_or_default();
            wait_for("the outer shell", 10, || screen().contains("outer$"));
            crate::tmux::send_command(&target, &format!(". {}", q(&script))).unwrap();
            wait_for("the managed prompt", 15, || screen().contains(READY_MARKER));
            Some((session, target))
        };
        let Some((session, target)) = launch(&mut guard) else {
            eprintln!("skipped: no tmux server");
            return;
        };
        let pane_pid = |t: &str| crate::tmux::pane_format(t, "#{pane_pid}").and_then(|p| p.parse::<u32>().ok());
        let owner = pane_pid(&target);
        assert!(input_ready(&home, owner), "the managed zsh is the pane's own process");
        let ready = std::fs::read_to_string(home.join("dsh/tmm/ready")).unwrap();
        let pid: i32 = ready.split_whitespace().next().unwrap().parse().unwrap();
        assert_eq!(Some(pid as u32), owner, "exec: no outer shell between the pane and its managed zsh");
        assert_eq!(unsafe { libc::kill(pid, libc::SIGKILL) }, 0);
        wait_for("the pane to close with its managed shell", 10, || {
            crate::tmux::run_tmux(&["has-session", "-t", &session]).is_err()
        });
        assert!(home.join("dsh/tmm/ready").is_file(), "SIGKILL left the file behind…");
        assert!(!input_ready(&home, pane_pid(&target)), "…and it is not believed");
        assert!(!input_ready(&home, owner), "…not even against the dead owner's pid");
        let line = format!("[tmm chat 2026-10-16 14:30] lead: @d1 hi; touch {} $(touch {})", q(&canary), q(&canary));
        assert!(crate::tmux::send_command(&target, &line).is_err(), "nothing left to type into");
        assert!(!canary.exists(), "no chat text ran as a command");

        let Some((_, again_target)) = launch(&mut guard) else { panic!("relaunch") };
        let new_owner = pane_pid(&again_target);
        assert!(input_ready(&home, new_owner), "the new managed shell is the new owner");
        assert_ne!(new_owner, owner);
    }

    /// Review P2: a notifier that IGNORES TERM is still bounded on both
    /// producers — the plugin's publish (spawnSync, KILL at the bound) and
    /// the shell's (TERM, then KILL) — so the run and the prompt go on; and
    /// neither counts it as published.
    #[test]
    fn a_notifier_that_ignores_term_is_still_bounded() {
        let stubborn = "trap '' TERM; sleep 10; cat > /dev/null";
        // The plugin.
        let Some(node) = which("node") else {
            eprintln!("skipped: no node");
            return;
        };
        let dir = crate::config::test_scratch("tmm-dsh-stubborn");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.mjs"), plugin_js(stubborn)).unwrap();
        std::fs::write(
            dir.join("driver.mjs"),
            "import * as p from './index.mjs'\nlet h\np.apply({ on: (e, f) => { if (e === 'session/event') h = f } }, {})\n\
             const root = { header: { id: 'session-x-1' } }\nh(root, { type: 'turn/start', data: { turn: 1 } })\n\
             h(root, { type: 'user/message', data: { role: 'user', source: { kind: 'user' }, content: [{ type: 'text', text: 'hi' }] } })\n",
        )
        .unwrap();
        let at = std::time::Instant::now();
        let out = std::process::Command::new(node).arg("driver.mjs").current_dir(&dir).env("DSH_HOME", &dir).stdin(std::process::Stdio::null()).output().unwrap();
        assert!(out.status.success());
        assert!(at.elapsed() < std::time::Duration::from_secs(6), "the plugin's publish was bounded: {:?}", at.elapsed());
        assert!(!dir.join("tmm/prompted").exists(), "a killed publish is not a receipt");
        let _ = std::fs::remove_dir_all(&dir);

        // The shell.
        let Some(pane) = ScratchPane::start("stubborn", &[]) else {
            eprintln!("skipped: no zsh or no tmux server");
            return;
        };
        std::fs::write(pane.dir.join("zsh/.zshrc"), zshrc(stubborn)).unwrap();
        let mut pane = pane;
        pane.relaunch();
        let at = std::time::Instant::now();
        crate::tmux::send_command(&pane.target(), "a run whose Stop hangs").unwrap();
        wait_for("the run", 10, || pane.runs() == 1);
        wait_for("the prompt back", 10, || pane.dir.join("dsh/tmm/ready").is_file() && pane.dir.join("dsh/tmm/unsent").is_file());
        assert!(at.elapsed() < std::time::Duration::from_secs(6), "the shell's publish was bounded: {:?}", at.elapsed());
        assert!(std::fs::read_to_string(pane.dir.join("dsh/tmm/unsent")).unwrap().contains("\"Stop\""), "kept for the next publisher");
    }

    /// The missing executable: PATH without any dsh is a failed launch (127).
    #[test]
    fn a_missing_dsh_executable_is_a_failed_launch() {
        let Some(pane) = ScratchPane::start("nodsh", &[]) else {
            eprintln!("skipped: no zsh or no tmux server");
            return;
        };
        std::fs::remove_file(pane.dir.join("bin/dsh")).unwrap();
        pane.deliver("hello");
        let hooks = pane.hooks();
        assert_eq!(events(&hooks), ["UserPromptSubmit", "Stop"]);
        assert_eq!(hooks[0]["prompt"], "hello");
        assert_eq!(hooks[1]["dsh_exit"], 127);
        assert_eq!(normalize_kind(hooks[1].as_object().unwrap()), Ok("failed"));
    }

    /// A line typed the moment a Stop arrives — what a flush does — lands in
    /// ZLE as ONE bracketed paste: one run, the whole two-line text in one
    /// argument. (The production hold-and-flush path is pinned end to end in
    /// agent_notifications.rs, `a_busy_dsh_turn_holds_lines_and_ends_in_order`.)
    #[test]
    fn a_line_typed_after_stop_is_one_paste() {
        let Some(pane) = ScratchPane::start("paste", &[]) else {
            eprintln!("skipped: no zsh or no tmux server");
            return;
        };
        pane.deliver("a normal turn");
        let runs = pane.runs();
        let held = "[tmm chat 2026-10-16 11:30] human: first held line\nsecond held line";
        pane.deliver(held);
        assert_eq!(pane.runs(), runs + 1, "one paste, one run");
        assert_eq!(pane.argv(runs + 1).last().map(String::as_str), Some(held));
    }

    /// Run the generated plugin under node with a stand-in `ctx`: the driver
    /// replays `events` (`[session, event]` pairs, the session named in
    /// `sessions`) into its `session/event` listener. Returns the exit
    /// status, stderr, the envelopes in the order they were NAMED, and the
    /// state directory. `None` without node.
    pub(crate) fn run_plugin(config: Value, sessions: Value, events: Value) -> Option<(Option<i32>, String, Vec<Value>, std::path::PathBuf)> {
        let node = which("node")?;
        let dir = crate::config::test_scratch("tmm-dsh-plugin");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.mjs"), plugin_js(&seq_sink(&dir.join("hooks")))).unwrap();
        std::fs::write(
            dir.join("driver.mjs"),
            format!(
                "import * as p from './index.mjs'\nconst sessions = {sessions}\nlet h\n\
                 p.apply({{ on: (e, f) => {{ if (e === 'session/event') h = f }} }}, {config})\n\
                 for (const [s, ev] of {events}) h(sessions[s], ev)\n"
            ),
        )
        .unwrap();
        let out = std::process::Command::new(node)
            .arg("driver.mjs")
            .current_dir(&dir)
            .env("DSH_HOME", &dir)
            .env_remove("TMM_TEST_UNSET_KEY")
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        let hooks = sunk(&dir.join("hooks"));
        Some((out.status.code(), String::from_utf8_lossy(&out.stderr).into_owned(), hooks, dir))
    }

    fn root_and_child() -> Value {
        json!({
            "root": {"header": {"id": "session-root-1"}},
            "child": {"header": {"id": "session-child-1", "parentSession": "session-root-1", "origin": "subagent"}}
        })
    }

    /// The plugin maps dsh's durable events to the turn edges IN ORDER: the
    /// prompt, the tool lane, and a Stop (written, for the shell to send)
    /// carrying the turn's last assistant TEXT — reasoning parts are not the
    /// reply, the runtime-context message is not the prompt.
    #[test]
    fn the_plugin_reports_the_prompt_the_tools_and_writes_the_stop() {
        let events_in = json!([
            ["root", {"type":"turn/start","data":{"turn":1}}],
            ["root", {"type":"user/message","data":{"role":"user","source":{"kind":"user"},"content":[{"type":"text","text":"Run true, then reply ok"}]}}],
            ["root", {"type":"user/message","data":{"role":"user","source":{"kind":"runtime"},"content":[{"type":"text","text":"Current runtime context."}]}}],
            ["root", {"type":"tool/call","data":{"turn":1,"name":"bash","arguments":"{\"command\": \"true\"}"}}],
            ["root", {"type":"tool/result","data":{"turn":1}}],
            ["root", {"type":"assistant/message","data":{"message":{"role":"assistant","content":[{"type":"reasoning","text":"thinking"},{"type":"text","text":"ok"}]}}}],
            ["root", {"type":"assistant/message","data":{"message":{"role":"assistant","content":[{"type":"reasoning","text":"only thoughts"}]}}}],
            ["root", {"type":"turn/end","data":{"turn":1,"reason":{"kind":"completed"}}}]
        ]);
        let Some((code, _, hooks, dir)) = run_plugin(json!({"requireEnv": ""}), root_and_child(), events_in) else {
            eprintln!("skipped: no node");
            return;
        };
        assert_eq!(code, Some(0));
        assert_eq!(events(&hooks), ["UserPromptSubmit", "PreToolUse", "PostToolUse"], "dsh's own order");
        assert_eq!(hooks[0]["prompt"], "Run true, then reply ok");
        assert_eq!(hooks[0]["session_id"], "session-root-1");
        assert_eq!(hooks[1]["tool_name"], "bash");
        assert_eq!(hooks[1]["tool_input"]["command"], "true");
        let stop: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("tmm/stop.json")).unwrap()).unwrap();
        assert_eq!(stop["last_assistant_message"], "ok");
        assert_eq!(stop["dsh_reason"], "completed");
        assert_eq!(std::fs::read_to_string(dir.join("tmm/session")).unwrap(), "session-root-1");
        assert!(dir.join("tmm/prompted").exists(), "the shell must not report the prompt again");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Board #87: dsh's tool/result names only `message.toolCallId`. Each
    /// Post takes ITS call's name and input by that id, also when parallel
    /// calls finish out of order; both halves carry the id as `tool_use_id`;
    /// a result whose call the turn never saw keeps its id and no name; a
    /// new turn forgets the last turn's calls.
    #[test]
    fn a_tool_result_carries_its_calls_name_input_and_id() {
        let call = |id: &str, name: &str, args: &str| json!(["root", {"type":"tool/call","data":{"turn":1,"step":1,"callId":id,"name":name,"arguments":args}}]);
        let result = |id: &str| json!(["root", {"type":"tool/result","data":{"turn":1,"step":1,"message":{"role":"tool","toolCallId":id,"content":[]}}}]);
        let events_in = json!([
            ["root", {"type":"turn/start","data":{"turn":1}}],
            call("call_a", "bash", "{\"command\": \"echo a\"}"),
            call("call_b", "read", "{\"path\": \"f.rs\"}"),
            result("call_b"),
            result("call_a"),
            result("call_x"),
            ["root", {"type":"turn/end","data":{"turn":1,"reason":{"kind":"completed"}}}],
            ["root", {"type":"turn/start","data":{"turn":2}}],
            result("call_a"),
            ["root", {"type":"turn/end","data":{"turn":2,"reason":{"kind":"completed"}}}]
        ]);
        let Some((code, _, hooks, dir)) = run_plugin(json!({"requireEnv": ""}), root_and_child(), events_in) else {
            eprintln!("skipped: no node");
            return;
        };
        assert_eq!(code, Some(0));
        let view: Vec<(String, String, String, String)> = hooks.iter().map(|h| (
            h["hook_event_name"].as_str().unwrap_or("").to_string(),
            h["tool_name"].as_str().unwrap_or("").to_string(),
            h["tool_input"]["command"].as_str().or_else(|| h["tool_input"]["path"].as_str()).unwrap_or("").to_string(),
            h["tool_use_id"].as_str().unwrap_or("").to_string(),
        )).collect();
        let row = |e: &str, t: &str, i: &str, id: &str| (e.to_string(), t.to_string(), i.to_string(), id.to_string());
        assert_eq!(view, [
            row("PreToolUse", "bash", "echo a", "call_a"),
            row("PreToolUse", "read", "f.rs", "call_b"),
            row("PostToolUse", "read", "f.rs", "call_b"),
            row("PostToolUse", "bash", "echo a", "call_a"),
            row("PostToolUse", "tool", "", "call_x"),
            row("PostToolUse", "tool", "", "call_a"),
        ]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Board #410: EVERY user-sourced root message is a prompt — the run's
    /// first and each steered line — and a user-ROLE message with any other
    /// source never is (dsh's skills catalog, a skill invocation, runtime
    /// context, a plugin's message). Only the first marks `prompted` and
    /// meets the missing-key check.
    #[test]
    fn only_user_sourced_root_messages_become_prompts() {
        let msg = |source: &str, text: &str| json!(["root", {"type":"user/message","data":{"role":"user","source":{"kind":source},"content":[{"type":"text","text":text}]}}]);
        let events_in = json!([
            ["root", {"type":"turn/start","data":{"turn":1}}],
            msg("user", "the task"),
            msg("skill-catalog", "<available_skills>x</available_skills>"),
            msg("skill-invocation", "skill body"),
            msg("runtime", "Current runtime context."),
            msg("plugin", "a plugin's note"),
            msg("user", "a steered line"),
            ["root", {"type":"assistant/message","data":{"message":{"role":"assistant","content":[{"type":"text","text":"done"}]}}}],
            ["root", {"type":"turn/end","data":{"turn":1,"reason":{"kind":"completed"}}}]
        ]);
        let Some((code, _, hooks, dir)) = run_plugin(json!({"requireEnv": ""}), root_and_child(), events_in) else {
            eprintln!("skipped: no node");
            return;
        };
        assert_eq!(code, Some(0));
        let prompts: Vec<&str> = hooks.iter().filter(|h| h["hook_event_name"] == "UserPromptSubmit").map(|h| h["prompt"].as_str().unwrap()).collect();
        assert_eq!(prompts, ["the task", "a steered line"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Board #410, the steer reader (P1-B) and its hand-off record (P1-C),
    /// against the generated plugin under node, zero model calls. Node's own
    /// key decoder frames the bytes; the ledger around it says whether it is
    /// clean, and only a clean reader's record may RUN anything:
    /// * every split of a bracketed paste with a 3-byte character, fed in
    ///   full, is one line; an exit at EVERY split BEFORE the rest arrives is
    ///   unclean (shown, never run) except at a key boundary outside a paste;
    ///   likewise for an arrow, a split character, a lone ESC before its
    ///   timeout, and an ordinary draft followed by each of these prefixes;
    /// * an invalid byte (a replacement character) taints the reader for
    ///   good — also when the same chunk ends in an incomplete character or
    ///   ESC, where cumulative byte counts would come out equal;
    /// * a lone ESC and ^C interrupt; arrows are ignored; CRLF is one Enter;
    ///   several Enters in one chunk are several lines; backspace; a line
    ///   past the cap is not sent, and says so; the echo is inert.
    #[test]
    fn the_steer_reader_frames_bytes_and_hands_off_only_a_clean_state() {
        let Some(node) = which("node") else {
            eprintln!("skipped: no node");
            return;
        };
        let dir = crate::config::test_scratch("tmm-dsh-reader");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.mjs"), plugin_js("true")).unwrap();
        std::fs::write(dir.join("t.mjs"), STEER_READER_CASES).unwrap();
        let out = std::process::Command::new(node).arg("t.mjs").current_dir(&dir).env("DSH_HOME", &dir).stdin(std::process::Stdio::null()).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let r: Value = serde_json::from_slice(&out.stdout).unwrap();
        let paste_len = r["paste_len"].as_u64().unwrap();
        for e in r["eventual"].as_array().unwrap() {
            assert_eq!(e["subs"], json!(["a\nb中"]), "split {}", e["i"]);
            assert_eq!(e["clean"], true, "split {}", e["i"]);
            assert_eq!(e["ints"], 0, "split {}: a paste's escape sequence is no interrupt", e["i"]);
        }
        for (case, list) in r["exit"].as_object().unwrap() {
            for e in list.as_array().unwrap() {
                let i = e["i"].as_u64().unwrap();
                let f = &e["f"];
                assert_eq!(e["subs"], json!([]), "{case} @{i}: nothing submitted");
                let boundary = case.starts_with("paste") && i == paste_len - 1;
                if boundary {
                    assert_eq!(f[0], "clean", "{case} @{i}: a key boundary outside the paste");
                    assert_eq!(f.as_array().unwrap().len(), 3, "{case} @{i}: a draft only, no line to run");
                } else {
                    assert_eq!(f[0], "unclean", "{case} @{i}: {f}");
                    let shown = f[1].as_str().unwrap();
                    if case.ends_with("+draft") {
                        assert!(shown.starts_with("hi"), "{case} @{i}: the draft is shown with the prefix: {shown}");
                    }
                    assert!(!shown.chars().any(|c| (c as u32) < 0x20 || c == '\u{7f}'), "{case} @{i}: inert: {shown:?}");
                }
            }
        }
        assert_eq!(r["invalid"], json!(["unclean", "unclean", "unclean"]), "a replacement character taints, even with equal byte counts");
        assert_eq!(r["lone_esc"], 1);
        assert_eq!(r["ctrl_c"], 1);
        assert_eq!(r["arrow"], json!({"subs": ["x"], "ints": 0}), "arrows and F1 are not Escape");
        assert_eq!(r["crlf"], json!(["x", "y"]));
        assert_eq!(r["many"], json!(["a", "b", "c"]));
        assert_eq!(r["backspace"], json!(["a中"]));
        assert_eq!(r["paste_crlf"], json!(["x\ny"]));
        assert_eq!(r["overflow"], json!({"subs": ["ok"], "not_sent": 1}));
        assert_eq!(r["inert"], "a␛[31mb⏎c␇");
        assert_eq!(r["late_clean"], json!(["clean", "", "l1", "l2", "end"]));
        assert_eq!(r["late_live"], json!(["pending", "l1 ⏎ dr", "end"]), "while the process lives a record is never final");
        assert_eq!(r["nothing"], Value::Null);
        assert_eq!(r["nul"], json!({"subs": ["ok"], "not_sent": 2}), "a NUL refuses its line whole, pasted or typed");
        assert_eq!(r["nul_draft"], json!({"clean": false, "f": ["unclean", "d␀x", "end"]}), "a draft with a NUL is shown, never run");
        assert_eq!(r["open_paste"], json!({"pending": 0, "clean": false}), "an open paste is no admission state");
        assert_eq!(r["bounded"], json!({"tainted": 0, "endless": 0, "clean": [false, false]}));
        assert_eq!(r["hold"], json!({"takes": [true, false, false], "over": true, "not_sent": 2, "f": "unclean"}), "past the bound nothing runs out of order");
        assert_eq!(r["hold_give"], json!([true, true]), "a steered early line frees its room");
        assert_eq!(r["steer_once"], json!([true, 1, false]), "an echo failure never un-accepts a steer");
        assert_eq!(r["admits"], json!([[true, false], [true, false], true]), "a draft is clean to hand back, never admits a new line");
        assert_eq!(r["paste_ctrl_c"], 1, "^C interrupts inside an open paste");
        assert_eq!(r["paste_esc"], 1, "a decoded lone ESC interrupts inside an open paste");
        assert_eq!(r["paste_bel"], json!({"subs": ["a\u{7}b"], "ints": 0}), "other control bytes in a paste are text (BEL kept); a decoded sequence (ESC[31m) is ignored, never an interrupt");
        let _ = std::fs::remove_dir_all(&dir);
    }

    const STEER_READER_CASES: &str = r#"import * as p from './index.mjs'
const B = (x) => Buffer.from(x)
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
const mk = () => {
  const r = { subs: [], ints: 0, ns: 0 }
  r.reader = p.makeReader({ submit: (t) => r.subs.push(t), interrupt: () => r.ints++, notSent: () => r.ns++ })
  return r
}
const run = async (chunks, wait = 0) => { const r = mk(); for (const c of chunks) { r.reader.feed(c); await (wait ? sleep(wait) : new Promise((t) => process.nextTick(t))) } return r } // wait: by default no timer between chunks, so readline's 500 ms ESC timer cannot fire; an explicit 700 ms is set after that timer and fires after it (expiry order)
const out = {}
const paste = B('\x1b[200~a\nb中\x1b[201~\r')
out.paste_len = paste.length
out.eventual = []
for (let i = 1; i < paste.length; i++) {
  const r = await run([paste.subarray(0, i), paste.subarray(i)])
  out.eventual.push({ i, subs: r.subs, clean: r.reader.clean(), ints: r.ints })
}
const exitAt = async (bytes, draft) => {
  const res = []
  for (let i = 1; i < bytes.length; i++) {
    const r = await run(draft ? [B(draft), bytes.subarray(0, i)] : [bytes.subarray(0, i)])
    res.push({ i, f: p.handoffFields(true, r.reader, []), subs: r.subs })
  }
  return res
}
out.exit = {}
for (const [name, bytes] of [['paste', paste], ['arrow', B('\x1b[A')], ['char', B('中')], ['esc', B('\x1bx')]]) {
  out.exit[name] = await exitAt(bytes, '')
  out.exit[name + '+draft'] = await exitAt(bytes, 'hi')
}
out.invalid = []
for (const c of [Buffer.from([0xff, 0xe4, 0xb8]), Buffer.from([0xff, 0x1b]), Buffer.from([0xff, 0x61])]) {
  const r = await run([c], 700)
  out.invalid.push(p.handoffFields(true, r.reader, [])[0])
}
out.lone_esc = (await run([B('\x1b')], 700)).ints
out.ctrl_c = (await run([B('\x03')])).ints
{
  const r = await run([B('\x1b[Ax\x1b[B\x1bOP\r')], 700)
  out.arrow = { subs: r.subs, ints: r.ints }
}
out.crlf = (await run([B('x\r\ny\r')])).subs
out.many = (await run([B('a\rb\rc\r')])).subs
out.backspace = (await run([B('ab\x7f中\r')])).subs
out.paste_crlf = (await run([B('\x1b[200~x\r\ny\x1b[201~\r')])).subs
{
  const r = await run([B('a'.repeat(300000) + '\r'), B('ok\r')])
  out.overflow = { subs: r.subs, not_sent: r.ns }
}
out.inert = p.inert('a\x1b[31mb\nc\x07')
const clean = await run([])
out.late_clean = p.handoffFields(true, clean.reader, ['l1', 'l2'])
const live = await run([B('dr')])
out.late_live = p.handoffFields(false, live.reader, ['l1'])
out.nothing = p.handoffFields(true, clean.reader, [])
// Review P1-A: a NUL anywhere in a line refuses it whole, pasted or typed.
{
  const r = await run([B('\x1b[200~safe'), Buffer.from([0]), B('!touch x\x1b[201~\r'), B('a'), Buffer.from([0]), B('b\r'), B('ok\r')])
  out.nul = { subs: r.subs, not_sent: r.ns }
  const d = await run([B('\x1b[200~d'), Buffer.from([0]), B('x\x1b[201~')])
  out.nul_draft = { clean: d.reader.clean(), f: p.handoffFields(true, d.reader, []) }
}
// Review P1-B: an open paste is no admission state, though no byte is pending.
{
  const r = await run([B('\x1b[200~half')])
  out.open_paste = { pending: r.reader.state.pending.length, clean: r.reader.clean() }
}
// Review P2-B: what the reader retains is bounded — a tainted ledger holds
// nothing, and Node's decoder itself never holds a long sequence (measured,
// Node 22: `ESC [` and 300 000 digits is a key per few bytes).
{
  const t = await run([Buffer.from([0xff]), B('x'.repeat(100000))])
  const e = await run([B('\x1b[' + '1'.repeat(300000))])
  out.bounded = { tainted: t.reader.state.pending.length, endless: e.reader.state.pending.length, clean: [t.reader.clean(), e.reader.clean()] }
  let ns = 0
  const h = p.makeHold(() => ns++)
  out.hold = { takes: [h.take('a'.repeat(200000)), h.take('b'.repeat(100000)), h.take('c')], over: h.over, not_sent: ns, f: p.handoffFields(true, clean.reader, ['a'], h.over)[0] }
  const g = p.makeHold(() => ns++)
  out.hold_give = [g.take('a'.repeat(200000)), (g.give('a'.repeat(200000)), g.take('b'.repeat(200000)))]
}
// Review P2-A: a steer that returned is accepted, whatever its echo does.
{
  let calls = 0
  const agent = { steer() { calls++ } }
  const thrower = { steer() { throw new Error('no') } }
  out.steer_once = [p.steerOnce(agent, (m) => m, 'x', () => { throw new Error('EPIPE') }), calls, p.steerOnce(thrower, (m) => m, 'x', () => {})]
}
// Round 2 P1-B residual: a person's draft (typed, or a paste closed before
// its Enter) is clean to hand back but admits no new line.
{
  const typed = await run([B('hi')])
  const pasted = await run([B('\x1b[200~p\x1b[201~')])
  const empty = await run([B('done\r')])
  out.admits = [[typed.reader.clean(), typed.reader.admits()], [pasted.reader.clean(), pasted.reader.admits()], empty.reader.admits()]
}
// Round 2 P1-C: ^C and a decoded lone ESC interrupt inside an open paste;
// any other control byte in a paste is text, a decoded sequence is ignored.
{
  out.paste_ctrl_c = (await run([B('\x1b[200~ab\x03')])).ints
  out.paste_esc = (await run([B('\x1b[200~ab'), B('\x1b')], 700)).ints
  const bel = await run([B('\x1b[200~a\x07b\x1b[31m\x1b[201~\r')], 700)
  out.paste_bel = { subs: bel.subs, ints: bel.ints }
}
process.stdout.write(JSON.stringify(out))
process.exit(0)
"#;

    /// P1-B: only the agent's OWN (root) session is the window's turn. A
    /// subagent session — even one seen FIRST — never opens a turn, becomes
    /// the prompt, resets or supplies the reply, or writes the Stop: not
    /// while the root runs, not when it ends, and not after the root ended.
    #[test]
    fn a_subagent_session_never_becomes_the_windows_turn() {
        let child_turn = |text: &str| {
            vec![
                json!(["child", {"type":"turn/start","data":{"turn":1}}]),
                json!(["child", {"type":"user/message","data":{"role":"user","source":{"kind":"user"},"content":[{"type":"text","text":format!("child brief {text}")}]}}]),
                json!(["child", {"type":"assistant/message","data":{"message":{"role":"assistant","content":[{"type":"text","text":format!("CHILD ANSWER {text}")}]}}}]),
                json!(["child", {"type":"turn/end","data":{"turn":1,"reason":{"kind":"completed"}}}]),
            ]
        };
        // The child ends while the root still runs, and the root is then
        // killed before its own turn/end: no Stop may be written at all —
        // the shell's reply-less interrupt is the truth, not the child's text.
        let mut interrupted = child_turn("early");
        interrupted.extend([
            json!(["root", {"type":"turn/start","data":{"turn":1}}]),
            json!(["root", {"type":"user/message","data":{"role":"user","source":{"kind":"user"},"content":[{"type":"text","text":"delegate it"}]}}]),
            json!(["root", {"type":"tool/call","data":{"turn":1,"name":"subagent","arguments":"{}"}}]),
        ]);
        interrupted.extend(child_turn("mid"));
        let Some((_, _, hooks, dir)) = run_plugin(json!({}), root_and_child(), Value::Array(interrupted.clone())) else {
            eprintln!("skipped: no node");
            return;
        };
        assert_eq!(events(&hooks), ["UserPromptSubmit", "PreToolUse"]);
        assert_eq!(hooks[0]["prompt"], "delegate it");
        assert_eq!(hooks[0]["session_id"], "session-root-1", "the child seen first did not claim the window");
        assert!(!dir.join("tmm/stop.json").exists(), "a child's end is not the window's Stop");
        assert_eq!(std::fs::read_to_string(dir.join("tmm/session")).unwrap(), "session-root-1");
        let _ = std::fs::remove_dir_all(&dir);

        // The root ends with its own text; a child event AFTER that changes
        // nothing.
        let mut finished = interrupted;
        finished.extend([
            json!(["root", {"type":"assistant/message","data":{"message":{"role":"assistant","content":[{"type":"text","text":"root answer"}]}}}]),
            json!(["root", {"type":"turn/end","data":{"turn":1,"reason":{"kind":"completed"}}}]),
        ]);
        finished.extend(child_turn("late"));
        let (_, _, hooks, dir) = run_plugin(json!({}), root_and_child(), Value::Array(finished)).unwrap();
        assert_eq!(events(&hooks), ["UserPromptSubmit", "PreToolUse"]);
        let stop: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("tmm/stop.json")).unwrap()).unwrap();
        assert_eq!(stop["last_assistant_message"], "root answer");
        assert_eq!(stop["session_id"], "session-root-1");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Board #409: the plugin turns dsh's own numbers into the vitals row —
    /// the model and window from `request/context`, the context USED from the
    /// step's `usage` (input + cache read + cache write; output is not in
    /// it). A step without usage keeps the last one; a subagent's usage and
    /// window never reach the row.
    #[test]
    fn the_plugin_writes_the_vitals_row_from_dshs_own_usage() {
        let usage = json!({"inputTokens": 11382, "outputTokens": 70, "cacheReadTokens": 384, "cacheWriteTokens": 0, "totalTokens": 11836});
        // A second root step that WROTE cache: dsh's totalTokens is input +
        // output + cacheRead + cacheWrite (dsh-llm-deepseek updateUsage), so
        // the context used is total − output = 20000 + 500 + 3000.
        let written = json!({"inputTokens": 20000, "outputTokens": 900, "cacheReadTokens": 500, "cacheWriteTokens": 3000, "totalTokens": 24400});
        let events_in = json!([
            ["root", {"type":"turn/start","data":{"turn":1}}],
            ["root", {"type":"request/context","data":{"provider":"deepseek-official","model":"deepseek-flash","contextWindow":1000000}}],
            ["root", {"type":"assistant/message","data":{"turn":1,"step":1,"usage":usage,"message":{"role":"assistant","content":[{"type":"text","text":"ok"}]}}}],
            ["child", {"type":"request/context","data":{"model":"child-model","contextWindow":64000}}],
            ["child", {"type":"assistant/message","data":{"usage":{"inputTokens":60000},"message":{"role":"assistant","content":[{"type":"text","text":"child"}]}}}],
            ["root", {"type":"assistant/message","data":{"message":{"role":"assistant","content":[{"type":"text","text":"no usage on this step"}]}}}],
            ["root", {"type":"turn/end","data":{"turn":1,"reason":{"kind":"completed"}}}]
        ]);
        let Some((code, _, _, dir)) = run_plugin(json!({}), root_and_child(), events_in) else {
            eprintln!("skipped: no node");
            return;
        };
        assert_eq!(code, Some(0));
        let row = std::fs::read_to_string(dir.join("tmm/vitals")).unwrap();
        assert_eq!(row, "[dsh] · deepseek-flash · ctx 11766/1000000");
        let v = sniff_dsh(&row);
        assert_eq!((v.model.as_deref(), v.context_pct), (Some("deepseek-flash"), Some(1)));
        let _ = std::fs::remove_dir_all(&dir);

        let cached = json!([
            ["root", {"type":"request/context","data":{"model":"deepseek-flash","contextWindow":100000}}],
            ["root", {"type":"assistant/message","data":{"usage":written,"message":{"role":"assistant","content":[{"type":"text","text":"ok"}]}}}]
        ]);
        let (_, _, _, dir) = run_plugin(json!({}), root_and_child(), cached).unwrap();
        let row = std::fs::read_to_string(dir.join("tmm/vitals")).unwrap();
        assert_eq!(row, "[dsh] · deepseek-flash · ctx 23500/100000", "cache writes count");
        assert_eq!(sniff_dsh(&row).context_pct, Some(24));
        let _ = std::fs::remove_dir_all(&dir);

        // Before any usage there is no ctx segment, only the model.
        let early = json!([
            ["root", {"type":"request/context","data":{"model":"deepseek-flash","contextWindow":1000000}}],
            ["root", {"type":"assistant/message","data":{"message":{"role":"assistant","content":[]}}}]
        ]);
        let (_, _, _, dir) = run_plugin(json!({}), root_and_child(), early).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("tmm/vitals")).unwrap(), "[dsh] · deepseek-flash");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Board #409: only a row at column zero, `[dsh] · ` first, is read, and
    /// the newest one wins. An indented, prompt-prefixed, chat-stamped or
    /// mid-line copy is not; an output line starting exactly with `[dsh] · `
    /// would be (the anchor's stated limit). An impossible ratio is no
    /// percentage.
    #[test]
    fn only_a_column_zero_vitals_row_is_read() {
        let pane = "[dsh] · deepseek-flash · ctx 100000/1000000\nanswer text\n[dsh] · deepseek-pro · ctx 333000/1000000\ndsh › ";
        let v = sniff_dsh(pane);
        assert_eq!((v.model.as_deref(), v.context_pct), (Some("deepseek-pro"), Some(33)), "the newest row");
        assert!(v.effort.is_none() && v.branch.is_none());
        for quoted in [
            "  [dsh] · m · ctx 1/2\n",
            "dsh › [dsh] · m · ctx 1/2\n",
            "[tmm chat 2026-10-17 02:10] human: [dsh] · m · ctx 1/2\n",
            "[dsh]· m · ctx 1/2\n",
            "the row looks like [dsh] · m · ctx 1/2\n",
        ] {
            assert!(sniff_dsh(quoted).is_empty(), "{quoted:?}");
        }
        let over = sniff_dsh("[dsh] · m · ctx 3/2\n");
        assert_eq!((over.model.as_deref(), over.context_pct), (Some("m"), None), "more than the window is no reading");
        assert_eq!(sniff_dsh("[dsh] · m · ctx 1/0\n").context_pct, None);
        assert_eq!(sniff_dsh("[dsh] · m · ctx x/9\n").context_pct, None);
        assert_eq!(sniff_dsh("[dsh] · m · ctx 1000000/1000000\n").context_pct, Some(100));
        assert_eq!(crate::backends::Backend::Dsh.sniff("[dsh] · m · ctx 5/10\n", "deepseek").context_pct, Some(50), "the dispatch reaches it");
    }

    /// Board #409, end to end in a real pane: the shell prints the run's
    /// vitals row once, above the prompt, and the sniff reads the newest.
    /// A shell line (`!true`) after it prints no second copy.
    #[test]
    fn the_shell_paints_each_runs_vitals_row_once_above_the_prompt() {
        let Some(pane) = ScratchPane::start("vitals", &[]) else {
            eprintln!("skipped: no zsh or no tmux server");
            return;
        };
        pane.deliver("first");
        pane.deliver("second");
        wait_for("the prompt after the second run", 10, || pane.screen().trim_end().ends_with(READY_MARKER));
        let screen = pane.screen();
        assert_eq!(screen.matches("[dsh] · fake-model · ctx 250000/1000000").count(), 1, "{screen}");
        assert_eq!(screen.matches("[dsh] · fake-model · ctx 500000/1000000").count(), 1, "{screen}");
        assert_eq!(sniff_dsh(&screen).context_pct, Some(50), "the newest row: {screen}");
        assert!(!pane.dir.join("dsh/tmm/vitals").exists(), "printed once, then gone");
        crate::tmux::send_command(&pane.target(), "!true").unwrap();
        pane.ran_fence();
        assert_eq!(pane.screen().matches("[dsh] · fake-model").count(), 2, "a shell line repaints nothing");
    }

    /// Board #404 condition 3: with the provider's key unset, the first
    /// prompt is reported, the turn is written as failed, ONE plain line
    /// names the variable, and the process exits before any request.
    #[test]
    fn a_missing_key_fails_the_turn_at_once_with_one_line() {
        let events_in = json!([
            ["root", {"type":"turn/start","data":{"turn":1}}],
            ["root", {"type":"user/message","data":{"role":"user","source":{"kind":"user"},"content":[{"type":"text","text":"hi"}]}}],
            ["root", {"type":"assistant/message","data":{"message":{"role":"assistant","content":[{"type":"text","text":"never reached"}]}}}]
        ]);
        let Some((code, stderr, hooks, dir)) = run_plugin(json!({"requireEnv": "TMM_TEST_UNSET_KEY"}), root_and_child(), events_in) else {
            eprintln!("skipped: no node");
            return;
        };
        assert_eq!(code, Some(1));
        assert_eq!(stderr, "TMM_TEST_UNSET_KEY is not set\n");
        assert_eq!(events(&hooks), ["UserPromptSubmit"]);
        let stop: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("tmm/stop.json")).unwrap()).unwrap();
        assert_eq!(normalize_kind(stop.as_object().unwrap()), Ok("failed"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Escape on a running turn: the plugin holds the TTY raw and a lone ESC
    /// (what tmux sends for the `Escape` key) ends the process by SIGINT.
    #[test]
    fn escape_interrupts_a_run_through_the_plugin() {
        let Some(node) = which("node") else {
            eprintln!("skipped: no node");
            return;
        };
        let dir = crate::config::test_scratch("tmm-dsh-esc");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.mjs"), plugin_js("cat > /dev/null")).unwrap();
        std::fs::write(dir.join("driver.mjs"), "import * as p from './index.mjs'\nimport { appendFileSync } from 'node:fs'\np.apply({ on() {} }, {})\nprocess.stdin.on('data', (d) => appendFileSync('seen', d))\nprocess.stdout.write('RUNNING\\n')\nsetInterval(() => {}, 1000)\n").unwrap();
        let session = format!("tmm-dsh-esc-{}", &uuid::Uuid::new_v4().to_string()[..8]);
        let cmd = format!(
            "cd {} && DSH_HOME=. {} driver.mjs; echo EXIT=$?; sleep 30",
            crate::shell::quote_always(&dir.to_string_lossy()),
            crate::shell::quote_always(&node.to_string_lossy())
        );
        if crate::tmux::run_tmux(&["new-session", "-d", "-s", &session, "-x", "120", "-y", "20", &cmd]).is_err() {
            eprintln!("skipped: no tmux server");
            return;
        }
        // Killed on every exit, a failed assertion included.
        struct Kill(String, std::path::PathBuf);
        impl Drop for Kill {
            fn drop(&mut self) {
                let _ = crate::tmux::run_tmux(&["kill-session", "-t", &crate::tmux::exact_session(&self.0)]);
                let _ = std::fs::remove_dir_all(&self.1);
            }
        }
        let _kill = Kill(session.clone(), dir.clone());
        let target = pane_id(&session);
        let screen = || crate::tmux::capture_pane_plain(&target, Some(20)).unwrap_or_default();
        wait_for("the run", 10, || screen().contains("RUNNING"));
        crate::tmux::send_keys(&target, "a", false).unwrap();
        // The driver's own data listener runs after the plugin's, in the same emit: once it has the key, the plugin has handled it.
        wait_for("the plugin's handler had the key", 10, || std::fs::read_to_string(dir.join("seen")).is_ok_and(|w| w.contains('a')));
        assert!(!screen().contains("EXIT="), "an ordinary key does not end the run");
        crate::tmux::send_keys(&target, "Escape", false).unwrap();
        wait_for("the interrupt", 5, || screen().contains("EXIT=130"));
    }
