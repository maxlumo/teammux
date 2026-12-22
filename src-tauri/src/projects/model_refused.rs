//! A model id the provider rejects is said WITH that id (board #65 item 2).
//!
//! The id is the one the agent was LAUNCHED with, read from what its render
//! wrote, so a later edit of its definition never relabels a CLI still
//! running on the old one (validator note 14, orchestrator 20:20): codex's
//! managed profile (`<home>/codex/tmm-agent.config.toml`, `model`), and for
//! every other backend the `--model` / `-m` its recipe's launch line carries
//! (claude, kimi, omp) or, for pi, its launch environment. Named none: the backend's default. Not readable:
//! unknown, never the default. A reader that knows
//! better, codex's `turn_context` of that very turn (it follows a `/model`),
//! has already put `model <id>: ` in front, and that is kept.

use std::path::Path;

/// `text` with the model named, when it says the provider rejects the model.
pub fn named(session: &str, window: &str, text: &str) -> String {
    if !crate::backends::shared::model_rejected(text) || text.starts_with("model ") {
        return text.to_string();
    }
    match super::managed_home(session, window).ok_or(()).and_then(|home| launched(&home)) {
        Ok(Some(m)) => format!("model {m}: {text}"),
        Ok(None) => format!("model (its backend's default): {text}"),
        Err(()) => format!("model unknown (its launch config could not be read): {text}"),
    }
}

/// The model `home`'s CLI was launched with: `Ok(None)` when what the render
/// wrote names none (its backend's default), `Err` when it cannot be READ
/// (validator note 26: a failed read is unknown, never the default).
fn launched(home: &Path) -> Result<Option<String>, ()> {
    let recipe = super::recipe::recipe_section(home).read().ok().flatten().ok_or(())?;
    let backend = recipe.get("backend").and_then(|b| b.as_str()).and_then(crate::backends::Backend::parse);
    if backend == Some(crate::backends::Backend::Codex) {
        return crate::backends::codex::profile_model(home);
    }
    if let Some(model) = crate::backends::pi::launched_model(&recipe).filter(|_| backend == Some(crate::backends::Backend::Pi)) {
        return Ok((!model.is_empty()).then(|| model.to_string()));
    }
    flag_model(recipe.get("cmd").and_then(|c| c.as_str()).ok_or(())?)
}

/// The value of `--model` or `-m` on a launch line, unquoted: `Ok(None)` with
/// no such flag, `Err` for a flag with no value (note 31: present, unreadable).
fn flag_model(cmd: &str) -> Result<Option<String>, ()> {
    // Argument boundaries come from the shell reading of the line (review R1):
    // a quoted prompt path holding spaces or the text `--model` is one word.
    let words = crate::shell::split(cmd).ok_or(())?;
    let Some(at) = words.iter().position(|w| w == "--model" || w == "-m") else { return Ok(None) };
    let value = words.get(at + 1).ok_or(())?.trim();
    if value.is_empty() { Err(()) } else { Ok(Some(value.to_string())) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The launched id, per backend, from what the render wrote; and the
    /// default when it named none.
    #[test]
    fn a_rejected_model_is_named_by_what_the_agent_was_launched_with() {
        let text = r#"{"error":{"message":"The provided model identifier is invalid."}}"#;
        let home = crate::config::test_scratch("tmm-model-refused");
        let recipe = |backend: &str, cmd: &str| {
            crate::projects::spawn::LaunchRecipe { backend, env: &[], cmd, spawned_by: "", team: None, agent_def: "", member: "", from_member: "", input_mode: "" }.write(&home).unwrap();
        };
        recipe("claude", "claude --dangerously-skip-permissions --model 'claude-opus-5-5' --settings x");
        assert_eq!(launched(&home), Ok(Some("claude-opus-5-5".to_string())));
        recipe("kimi", "command kimi --auto -m 'kimi-k3'");
        assert_eq!(launched(&home), Ok(Some("kimi-k3".to_string())));
        recipe("kimi", "command kimi --auto");
        assert_eq!(launched(&home), Ok(None), "no flag: the backend's default");
        recipe("kimi", "command kimi --auto -m");
        assert!(launched(&home).is_err(), "a flag with no value: unknown");
        // Review R1: the line as render_omp writes it, through shell::quote. A
        // quoted prompt path holding spaces and the text `--model` is one word,
        // so the model is the real flag's value, never a token inside the path.
        let omp_line = format!("command omp --auto-approve --append-system-prompt {} --model {}", crate::shell::quote("/work/demo --model decoy/.tmm/agents/x/system-prompt.md"), crate::shell::quote("ust/right"));
        assert_eq!(flag_model(&omp_line), Ok(Some("ust/right".to_string())), "the real flag, not one inside a quoted path");
        assert_eq!(flag_model("command claude --model 'a b'"), Ok(Some("a b".to_string())), "a quoted value is read whole");
        assert!(flag_model("command omp --append-system-prompt '/work/demo --model x").is_err(), "a line that cannot be decoded: unknown");
        recipe("codex", "codex --profile tmm-agent --no-daemon");
        std::fs::create_dir_all(home.join("codex")).unwrap();
        std::fs::write(home.join("codex/tmm-agent.config.toml"), "model = \"gpt-6.1-sol\"\nmodel_reasoning_effort = \"high\"\n").unwrap();
        assert_eq!(launched(&home), Ok(Some("gpt-6.1-sol".to_string())), "codex: its managed profile");
        std::fs::write(home.join("codex/tmm-agent.config.toml"), "model_reasoning_effort = \"high\"\n").unwrap();
        assert_eq!(launched(&home), Ok(None), "read, and it names none: the backend's default");
        // Validator note 31: a `model` that is present but not a string is UNKNOWN.
        std::fs::write(home.join("codex/tmm-agent.config.toml"), "model = 3\n").unwrap();
        assert!(launched(&home).is_err(), "model = 3: unknown");
        std::fs::write(home.join("codex/tmm-agent.config.toml"), "model = \"  \"\n").unwrap();
        assert_eq!(launched(&home), Ok(None), "a string that trims to empty: the default");
        // Validator note 26: a profile that cannot be read is UNKNOWN, never the default.
        std::fs::write(home.join("codex/tmm-agent.config.toml"), "model = [not toml").unwrap();
        assert!(launched(&home).is_err(), "unparsable: unknown");
        std::fs::remove_file(home.join("codex/tmm-agent.config.toml")).unwrap();
        assert!(launched(&home).is_err(), "missing: unknown");
        std::fs::remove_file(home.join("launch.json")).unwrap();
        assert!(launched(&home).is_err(), "no recipe: unknown");
        // Text that is not a model rejection, or already names the model, is kept.
        assert_eq!(named("no-such-session", "w", "invalid API key"), "invalid API key");
        assert_eq!(named("no-such-session", "w", &format!("model gpt-x: {text}")), format!("model gpt-x: {text}"));
        assert_eq!(named("no-such-session", "w", text), format!("model unknown (its launch config could not be read): {text}"), "no home known: unknown, never the default");
        let _ = std::fs::remove_dir_all(&home);
    }
}
