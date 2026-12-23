//! What a restart tells the room about the conversation it resumes (board
//! #46 S3, #74): the room line, and why a CLI will not resume an agent's
//! chat. Kept out of `spawn.rs` and `hub_rpc.rs`, which are over the
//! 2000-line limit (code-quality.md).

#[cfg(not(any(target_os = "android", target_os = "ios")))]
/// A restart's room line (board #46 S3): the recipe's backend before the
/// start and after its re-render. A changed one starts FRESH (a conversation
/// id never crosses backends), and the room says so. So does a conversation
/// its CLI will not resume (`notice`, board #74: a codex chat from another
/// provider; board #177: an omp conversation not in its home, which resumes
/// its newest instead): the notice is the whole clause; otherwise as before.
pub(crate) fn restart_line(agent: &str, before: Option<crate::backends::Backend>, after: Option<crate::backends::Backend>, notice: Option<&str>) -> String {
    match (before, after, notice) {
        (Some(b), Some(a), _) if b != a => format!("[tmm] restarted {agent} on {}, fresh conversation", a.name()),
        (_, _, Some(clause)) => format!("[tmm] restarted {agent}, {clause}"),
        _ => format!("[tmm] restarted {agent}"),
    }
}

/// Why `relaunch_line` for the same arguments starts fresh instead of
/// resuming (board #74), for the room; `None` when it resumes, when the
/// recipe cannot be read, or when a backend switch already starts it fresh
/// (`relaunch_line`'s `observed` rule, said by its own room line).
pub fn resume_notice(project_path: &str, window_name: &str, session_id: Option<&str>, observed: Option<&str>) -> Option<String> {
    let (_, backend, _, home) = super::recipe_parts(project_path, window_name).ok()??;
    if observed.is_some_and(|o| o != backend) {
        return None;
    }
    crate::backends::Backend::parse(&backend)?.resume_notice(session_id.filter(|s| !s.is_empty()), &home)
}

/// `resume_notice` for the managed agent `agent` in `session`, from its
/// slot's recorded conversation and backend; `None` when it resumes, or
/// when nothing can be read. Read before a start, which writes the new
/// thread (board #74).
pub fn resume_notice_for(session: &str, agent: &str) -> Option<String> {
    let project = crate::projects::project_for_session(session).ok()??;
    let (project, slots) = crate::projects::capture::to_start(&project.id).ok()?;
    let slot = slots.iter().find(|s| s.kind == crate::projects::store::SlotKind::Agent && s.window_name == agent)?;
    resume_notice(&project.path, agent, slot.agent_session_id.as_deref(), slot.command.as_deref())
}

#[cfg(test)]
mod tests {
    use crate::projects::spawn::{agent_home, relaunch_line, LaunchRecipe};
    use super::*;

    /// Board #46 S3: a restart that applied a new backend says so, because
    /// the conversation it had is not resumed (non-negotiable: an id never
    /// crosses backends); the same backend reads as before.
    #[test]
    fn a_restart_onto_another_backend_says_it_starts_a_fresh_conversation() {
        use crate::backends::Backend;
        assert_eq!(restart_line("val", Some(Backend::Omp), Some(Backend::Codex), None), "[tmm] restarted val on codex, fresh conversation");
        assert_eq!(restart_line("val", Some(Backend::Codex), Some(Backend::Codex), None), "[tmm] restarted val");
        assert_eq!(restart_line("val", None, Some(Backend::Codex), None), "[tmm] restarted val", "no recipe before: nothing to compare");
        // Board #74: a chat its CLI will not resume is said, with the reason.
        let why = "its chat was started on amazon-bedrock-runtime and codex is now on ust, which codex will not resume";
        assert_eq!(restart_line("val", Some(Backend::Codex), Some(Backend::Codex), Some(&format!("fresh conversation: {why}"))), format!("[tmm] restarted val, fresh conversation: {why}"));
        // Board #177: the clause is the notice's own, so omp's resume of its newest is not called fresh.
        assert_eq!(restart_line("ex", Some(Backend::Omp), Some(Backend::Omp), Some("resumed its newest conversation 01a1b6ad: 01a206c6 is not in its home")),
            "[tmm] restarted ex, resumed its newest conversation 01a1b6ad: 01a206c6 is not in its home");
    }

    /// Board #74, measured on codex-cli 0.166.0: codex refuses `resume <id>`
    /// when the chat's rollout was started under another provider than the
    /// current one (`thread/resume failed: This chat uses
    /// amazon-bedrock-runtime, but your current provider is ust`) and leaves
    /// the pane at the shell. The restart starts fresh instead; the same
    /// provider, an unreadable rollout or another codex version resume as
    /// before.
    #[test]
    fn a_codex_chat_from_another_provider_restarts_fresh() {
        let ws = crate::config::test_scratch("tmm-relaunch-codex-provider");
        let wss = ws.to_str().unwrap();
        let home = agent_home(wss, "cx");
        let codex = home.join("codex");
        let day = codex.join("sessions/2026/11/07");
        std::fs::create_dir_all(&day).unwrap();
        let cmd = "command codex -c a=b --dangerously-bypass-approvals-and-sandbox";
        LaunchRecipe { backend: "codex", env: &[], cmd, spawned_by: "", team: None, agent_def: "", member: "", from_member: "", input_mode: "" }.write(&home).unwrap();
        let line = |id: &str| relaunch_line(wss, "cx", Some(id), None, wss).unwrap().unwrap();
        let resume = |id: &str| format!("command codex resume {id} -c a=b --dangerously-bypass-approvals-and-sandbox");
        let id = "01a1b6a1-7c52-7461-96ad-2b987988a3f6";
        let rollout = |first: &str| std::fs::write(day.join(format!("rollout-2026-11-07T15-29-58-{id}.jsonl")), format!("{first}\n{{\"type\":\"event_msg\"}}\n")).unwrap();
        let proj = ws.join("proj");
        std::fs::create_dir_all(proj.join("sub")).unwrap();
        let cwd = proj.join("sub");
        let meta_in = |provider: &str, cwd: &std::path::Path| format!(r#"{{"timestamp":"2026-11-07T15:29:58.000Z","type":"session_meta","payload":{{"id":"{id}","cwd":{},"cli_version":"0.166.0","model_provider":"{provider}","base_instructions":"..."}}}}"#, serde_json::json!(cwd.to_string_lossy()));
        let meta = |provider: &str| meta_in(provider, &cwd);
        crate::backends::codex::set_test_version(Some("0.166.0"));
        std::fs::write(codex.join("config.toml"), "model = \"gpt-6.1-sol\"\nmodel_provider = \"ust\"\n").unwrap();

        rollout(&meta("ust"));
        assert_eq!(line(id), resume(id), "same provider: the chat resumes");
        assert_eq!(crate::backends::codex::resume_refusal(&home, id), None);
        assert_eq!(resume_notice(wss, "cx", Some(id), None), None);

        rollout(&meta("amazon-bedrock-runtime"));
        assert_eq!(line(id), cmd, "a chat from another provider: fresh, never a dead resume");
        // Review R2: a project `.codex/config.toml` in the chat's cwd or an
        // ancestor that names a provider may outrank the home's layers, so
        // the effective provider is unknown and the chat resumes as today.
        // One that names none changes nothing; an unreadable one is unknown.
        std::fs::create_dir_all(proj.join(".codex")).unwrap();
        std::fs::write(proj.join(".codex/config.toml"), "model_provider = \"amazon-bedrock-runtime\"\n").unwrap();
        assert_eq!(line(id), resume(id), "a project config that names a provider: unknown, resume as today");
        assert_eq!(resume_notice(wss, "cx", Some(id), None), None);
        std::fs::write(proj.join(".codex/config.toml"), "[tui]\nstatus_line = []\n").unwrap();
        assert_eq!(line(id), cmd, "a project config that names no provider changes nothing");
        // Round 3 (orchestrator, #74 note 27): a project naming the SAME
        // provider as the home cannot change the outcome whichever layer
        // wins, so the mismatch stands: fresh, with the reason.
        std::fs::write(proj.join(".codex/config.toml"), "model_provider = \"ust\"\n").unwrap();
        assert_eq!(line(id), cmd, "a project agreeing with the home: the home's decision stands");
        assert!(resume_notice(wss, "cx", Some(id), None).is_some_and(|w| w.contains("amazon-bedrock-runtime") && w.contains("ust")));
        std::fs::write(proj.join(".codex/config.toml"), "not = [toml").unwrap();
        assert_eq!(line(id), resume(id), "an unreadable project config: unknown");
        std::fs::remove_dir_all(proj.join(".codex")).unwrap();
        // The home's own config met as an ancestor's `.codex` (the user's
        // ~/.codex under HOME, which the home links) is the layer already read.
        let linked = ws.join("linked");
        std::fs::create_dir_all(linked.join(".codex")).unwrap();
        std::os::unix::fs::symlink(codex.join("config.toml"), linked.join(".codex/config.toml")).unwrap();
        std::fs::create_dir_all(linked.join("w")).unwrap();
        rollout(&meta_in("amazon-bedrock-runtime", &linked.join("w")));
        assert_eq!(line(id), cmd, "the home's own config as an ancestor is not another layer");
        rollout(&r#"{"type":"session_meta","payload":{"model_provider":"amazon-bedrock-runtime"}}"#.to_string());
        assert_eq!(line(id), resume(id), "a session_meta without its cwd: unknown");
        rollout(&meta("amazon-bedrock-runtime"));
        let why = crate::backends::codex::resume_refusal(&home, id).expect("the reason");
        assert!(why.contains("amazon-bedrock-runtime") && why.contains("ust"), "{why}");
        // The room's reason comes from the same choice (board #74 AC1).
        assert_eq!(resume_notice(wss, "cx", Some(id), None), Some(format!("fresh conversation: {why}")));
        assert_eq!(resume_notice(wss, "cx", Some(id), Some("omp")), None, "a backend switch says its own line");

        // The managed profile can name the provider; it wins over config.toml.
        std::fs::write(codex.join(crate::backends::shared::codex_profile_file()), "model_provider = \"amazon-bedrock-runtime\"\n").unwrap();
        assert_eq!(line(id), resume(id), "the profile's provider is the current one");
        std::fs::remove_file(codex.join(crate::backends::shared::codex_profile_file())).unwrap();

        // No provider named anywhere: codex's default, openai.
        std::fs::write(codex.join("config.toml"), "model = \"gpt-6.1-sol\"\n").unwrap();
        rollout(&meta("openai"));
        assert_eq!(line(id), resume(id), "both on the default provider");
        std::fs::write(codex.join("config.toml"), "model_provider = \"ust\"\n").unwrap();

        // Cannot tell: resume as today (AC2).
        rollout("not json");
        assert_eq!(line(id), resume(id), "an unreadable session_meta resumes as before");
        rollout(r#"{"type":"session_meta","payload":{"id":"x"}}"#);
        assert_eq!(line(id), resume(id), "a session_meta without a provider resumes as before");
        std::fs::write(codex.join("config.toml"), "not = [toml").unwrap();
        rollout(&meta("amazon-bedrock-runtime"));
        assert_eq!(line(id), resume(id), "an unreadable config resumes as before");
        // Validator P1 on cbc93aac: a model_provider that is not a string is a
        // config codex itself refuses ("invalid type: integer 17, expected a
        // string"), not a provider: the current one cannot be told, so the
        // restart resumes as today and says nothing (AC2), in either layer.
        std::fs::write(codex.join("config.toml"), "model_provider = 17\n").unwrap();
        assert_eq!(line(id), resume(id), "a non-string provider in config.toml resumes as before");
        assert_eq!(resume_notice(wss, "cx", Some(id), None), None);
        std::fs::write(codex.join("config.toml"), "model_provider = \"ust\"\n").unwrap();
        std::fs::write(codex.join(crate::backends::shared::codex_profile_file()), "model_provider = [\"x\"]\n").unwrap();
        assert_eq!(line(id), resume(id), "a non-string provider in the profile resumes as before");
        std::fs::remove_file(codex.join(crate::backends::shared::codex_profile_file())).unwrap();
        std::fs::write(codex.join("config.toml"), "model_provider = \"ust\"\n").unwrap();

        // The rule is codex's, measured on one version only.
        crate::backends::codex::set_test_version(Some("0.167.0"));
        assert_eq!(line(id), resume(id), "an unmeasured codex resumes as before");
        crate::backends::codex::set_test_version(None);
        assert_eq!(line(id), resume(id), "an unknown codex version resumes as before");
        crate::backends::codex::set_test_version(Some("0.166.0"));
        assert_eq!(line(id), cmd);
        crate::backends::codex::set_test_version(None);
    }

    /// Board #177 (A2, R3; round 1 after validator-2's note 11), measured on
    /// omp 18.15.0 in the live rig and on sound-factory's explainer (18.22.2):
    /// `omp --resume <id>` of an id its home does not hold prints `Session
    /// "<id>" not found` and exits to the shell. A restart resumes, by its own
    /// id, the newest conversation whose header names the launch directory
    /// (the workspace), or starts fresh when there is none, and the room says
    /// which. Another directory's conversations do not count (a moved
    /// project folder leaves its old ones there); a DIRECTORY named like a
    /// conversation file is not one; a sub-agent's nested file is never one;
    /// the newest is by the name's start stamp. An id the home holds resumes
    /// as before. A strict restore refuses, naming the id and the home (#422).
    #[test]
    fn an_omp_conversation_not_in_its_home_resumes_the_newest_of_its_directory_or_starts_fresh() {
        let scratch = crate::config::test_scratch("tmm-relaunch-omp-missing");
        // A workspace whose name omp's directory encoding changes ('.', ' ').
        let ws = scratch.join("sound.factory v2");
        let wss = ws.to_str().unwrap();
        let home = agent_home(wss, "ex");
        std::fs::create_dir_all(&home).unwrap();
        LaunchRecipe { backend: "omp", env: &[], cmd: "omp --x", spawned_by: "", team: None, agent_def: "", member: "", from_member: "", input_mode: "" }.write(&home).unwrap();
        let own = "01a1b6ad-a3a9-707b-a614-b533f530c85d";
        let gone = "01a206c6-c8ae-7208-8e95-051215c0d80c";
        let line = |id: &str| relaunch_line(wss, "ex", Some(id), Some("omp"), wss).unwrap().unwrap();
        let notice = |id: &str| resume_notice(wss, "ex", Some(id), Some("omp"));
        let fresh = "fresh conversation: 01a206c6 is not in its home, which holds none for this directory";
        let conversation = |dir: &str, stamp: &str, id: &str, cwd: &std::path::Path| {
            let d = home.join("sessions").join(dir);
            std::fs::create_dir_all(&d).unwrap();
            let header = serde_json::json!({"type": "session", "version": 3, "id": id, "cwd": cwd.to_string_lossy()});
            std::fs::write(d.join(format!("{stamp}_{id}.jsonl")), format!("{{\"type\":\"title\",\"v\":1}}\n{header}\n")).unwrap();
        };

        // No conversation at all (no sessions/ yet): fresh.
        assert_eq!(line(gone), "omp --x");
        assert_eq!(notice(gone).as_deref(), Some(fresh));

        // Only another directory's conversation (the project folder moved):
        // fresh, and the line says 'for this directory'. Its own id still
        // resumes, since --resume opens any conversation of the home.
        let other = "01a1a000-0000-7000-8000-00000000e15e";
        conversation("-work-elsewhere", "2026-11-20T10-00-00-000Z", other, std::path::Path::new("/work/elsewhere"));
        assert_eq!(line(gone), "omp --x");
        assert_eq!(notice(gone).as_deref(), Some(fresh));
        assert_eq!(line(other), format!("omp --x --resume {other}"));

        // A directory named like a conversation file is not one.
        let cwd_dir = "-sound.factory-v2";
        std::fs::create_dir_all(home.join("sessions").join(cwd_dir).join(format!("2026-11-07T15-43-15-370Z_{gone}.jsonl"))).unwrap();
        assert_eq!(line(gone), "omp --x", "a directory is not the conversation");
        assert_eq!(notice(gone).as_deref(), Some(fresh));

        // A sub-agent's file, nested inside its parent's directory, never counts.
        let nested = home.join("sessions").join(cwd_dir).join(format!("2026-11-07T15-43-15-370Z_{own}"));
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(nested.join("Ascent8.jsonl"), format!("{{\"type\":\"session\",\"id\":\"{gone}\",\"cwd\":\"{wss}\"}}\n")).unwrap();
        assert_eq!(line(gone), "omp --x", "a sub-agent's file is never a conversation to resume");

        // This directory's conversation: resumed by its own id, never a dead --resume.
        conversation(cwd_dir, "2026-11-07T15-43-15-370Z", own, &ws);
        assert_eq!(line(gone), format!("omp --x --resume {own}"));
        assert_eq!(notice(gone).as_deref(), Some("resumed its newest conversation 01a1b6ad: 01a206c6 is not in its home"));
        assert_eq!(restart_line("ex", Some(crate::backends::Backend::Omp), Some(crate::backends::Backend::Omp), notice(gone).as_deref()),
            "[tmm] restarted ex, resumed its newest conversation 01a1b6ad: 01a206c6 is not in its home");

        // Two of this directory's conversations: the newest by its start
        // stamp, even when the older one was written last.
        let newer = "01a21000-0000-7000-8000-0000000000aa";
        conversation(cwd_dir, "2026-11-23T05-00-20-526Z", newer, &ws);
        conversation(cwd_dir, "2026-11-07T15-43-15-370Z", own, &ws);
        assert_eq!(line(gone), format!("omp --x --resume {newer}"));
        assert_eq!(notice(gone).as_deref(), Some("resumed its newest conversation 01a21000: 01a206c6 is not in its home"));

        // The id the home holds: unchanged, no line.
        assert_eq!(line(own), format!("omp --x --resume {own}"));
        assert_eq!(notice(own), None);
        // No id recorded: omp's own --continue, as before, and no line.
        assert_eq!(relaunch_line(wss, "ex", None, Some("omp"), wss).unwrap().unwrap(), "omp --x --continue");
        assert_eq!(resume_notice(wss, "ex", None, Some("omp")), None);

        // R3: the strict restore after a reboot refuses the missing id.
        let err = crate::projects::spawn::relaunch_line_exact(wss, "ex", gone, Some("omp"), wss).unwrap_err();
        assert!(err.contains(gone) && err.contains(&home.to_string_lossy().to_string()), "names the id and the home: {err}");
        assert_eq!(crate::projects::spawn::relaunch_line_exact(wss, "ex", own, Some("omp"), wss).unwrap(), format!("omp --x --resume {own}"));
        std::fs::remove_dir_all(&scratch).ok();
    }
}
