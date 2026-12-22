//! Board #312 (owner, 2026-12-22): a managed pi's model and thinking level. A start loads the definition's, always;
//! what the person saves lasts across `/new` until the next start; neither is on the launch line.
#![cfg(not(any(target_os = "android", target_os = "ios")))]
use super::*;
use std::path::PathBuf;

/// pi's package as far as the extension uses it: `resolveCliModel` (an exact `provider/id`, else a custom id on a
/// known provider, as pi 1.11.0's), `SettingsManager` over the home's settings.json, `getAgentDir`.
const SDK: &str = r#"
import { readFileSync, writeFileSync } from "node:fs";
export const getAgentDir = () => process.env.PI_CODING_AGENT_DIR;
export function resolveCliModel({ cliModel, modelRuntime }) {
  const all = modelRuntime.getModels();
  const model = all.find((m) => `${m.provider}/${m.id}` === cliModel) ?? all.find((m) => m.id === cliModel);
  if (model) return { model };
  const [provider, id] = cliModel.split("/");
  const near = all.find((m) => m.provider === provider);
  return near ? { model: { ...near, id } } : { error: `Model "${cliModel}" not found.` };
}
export class SettingsManager {
  static create(_cwd, dir) { return new SettingsManager(`${dir}/settings.json`); }
  constructor(file) { this.file = file; this.set = {}; }
  getGlobalSettings() { return JSON.parse(readFileSync(this.file, "utf8")); }
  setDefaultModelAndProvider(p, m) { Object.assign(this.set, { defaultProvider: p, defaultModel: m }); }
  setDefaultThinkingLevel(l) { this.set.defaultThinkingLevel = l; }
  async flush() { writeFileSync(this.file, JSON.stringify({ ...this.getGlobalSettings(), ...this.set })); }
  drainErrors() { return []; }
}
"#;

/// One pi process around the generated extension. A step: `start:<model>:<level>` is a launch that RESUMED a session on
/// that pair; `fresh` a launch on the saved defaults; `new` pi's `/new` (the saved defaults, by pi's own reading, which
/// takes only a catalogue id); `pick:<model>` a session-only choice; anything else a typed line. After each step the
/// session's model and level, the saved ones, and what the extension said.
const DRIVER: &str = r#"
import hook from "./ext.ts";
import { readFileSync } from "node:fs";
const file = `${process.env.PI_CODING_AGENT_DIR}/settings.json`;
const saved = () => JSON.parse(readFileSync(file, "utf8"));
const catalogue = [["p", "a"], ["p", "b"], ["p", "c"], ["q", "b"], ["p", "plain"], ["nokey", "x"]].map(([provider, id]) => ({ provider, id }));
let model: any, level = "medium", said: string[] = [];
let on: Record<string, any[]> = {}, commands: Record<string, any> = {};
const pi = {
  on: (e: string, f: any) => { (on[e] ??= []).push(f); },
  registerCommand: (n: string, c: any) => { commands[n] = c; },
  setModel: async (m: any) => { if (m.provider === "nokey") return false; model = m; return true; },
  getThinkingLevel: () => level,
  setThinkingLevel: (l: string) => { level = model?.id === "plain" ? "off" : ["off", "low", "medium", "high"].includes(l) ? l : "high"; },
};
const ctx = {
  cwd: process.cwd(),
  get model() { return model; },
  sessionManager: { getSessionId: () => "s" },
  modelRegistry: { getAll: () => catalogue, getAvailable: () => catalogue.filter((m) => m.provider !== "nokey"), hasConfiguredAuth: (m: any) => m.provider !== "nokey" },
  ui: { notify: (t: string, k: string) => said.push(`${k}: ${t}`) },
};
const begin = async (reason: string) => { on = {}; commands = {}; hook(pi); for (const f of on.session_start) await f({ reason }, ctx); };
const defaults = () => { const s = saved(); model = catalogue.find((m) => m.provider === s.defaultProvider && m.id === s.defaultModel) ?? catalogue[2]; level = s.defaultThinkingLevel ?? "medium"; };
const out = [];
for (const step of JSON.parse(process.argv[2])) {
  said = [];
  if (step === "new") { defaults(); await begin("new"); }
  else if (step === "fresh") { defaults(); await begin("startup"); }
  else if (step.startsWith("start:")) { const [, id, l] = step.split(":"); model = catalogue.find((m) => m.id === id); level = l; await begin("startup"); }
  else if (step.startsWith("pick:")) model = catalogue.find((m) => m.id === step.slice(5));
  else { const at = step.indexOf(" "); await commands[step.slice(1, at)].handler(step.slice(at + 1), ctx); }
  const s = saved();
  out.push([`${model.provider}/${model.id} ${level}`, `${s.defaultProvider}/${s.defaultModel} ${s.defaultThinkingLevel}`, said.join("; "), process.env.TMM_PI_MODEL ?? "gone"]);
}
console.log(JSON.stringify(out));
"#;

/// The steps through node, launched with `env` and the settings `saved`: per step [session, saved, said, env].
fn run(env: Option<(&str, &str)>, saved: Value, steps: &[&str]) -> Vec<[String; 4]> {
    let node = crate::backends::dsh::tests::which("node").expect("node is on PATH (skip_pin_tests holds the runner to it)");
    let dir = crate::config::test_scratch("tmm-pi-model");
    let sdk = dir.join("node_modules/@earendil-works/pi-coding-agent");
    std::fs::create_dir_all(&sdk).unwrap();
    std::fs::write(sdk.join("package.json"), r#"{"type":"module","main":"index.js"}"#).unwrap();
    std::fs::write(sdk.join("index.js"), SDK).unwrap();
    std::fs::write(dir.join("ext.ts"), telemetry_extension("cat > /dev/null")).unwrap();
    std::fs::write(dir.join("driver.ts"), DRIVER).unwrap();
    std::fs::write(dir.join("settings.json"), saved.to_string()).unwrap();
    let mut cmd = std::process::Command::new(node);
    cmd.arg("driver.ts").arg(serde_json::to_string(steps).unwrap()).current_dir(&dir).env("PI_CODING_AGENT_DIR", &dir).env_remove(ENV_MODEL).env_remove(ENV_THINKING);
    if let Some((model, level)) = env {
        cmd.env(ENV_MODEL, model).env(ENV_THINKING, level);
    }
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "driver failed: {}", String::from_utf8_lossy(&out.stderr));
    let _ = std::fs::remove_dir_all(&dir);
    serde_json::from_slice(&out.stdout).unwrap()
}

fn on(model: &str, level: &str) -> Value {
    let (p, m) = model.split_once('/').unwrap();
    json!({ "defaultProvider": p, "defaultModel": m, "defaultThinkingLevel": level })
}

/// The owner's report and his rule: a start puts a resumed session on the definition; a sent choice is saved and
/// `/new` keeps it; the next start is the definition again, in the session and in the default.
#[test]
fn a_sent_choice_lasts_across_new_until_the_next_start() {
    let r = run(Some(("p/a", "low")), on("p/a", "low"), &["start:c:high", "/tmm-model p/b", "/tmm-thinking high", "new"]);
    assert_eq!((r[0][0].as_str(), r[0][1].as_str()), ("p/a low", "p/a low"), "a start: the definition over the session's own");
    assert_eq!((r[1][0].as_str(), r[1][1].as_str(), r[1][2].as_str()), ("p/b low", "p/b low", "info: Default model: p/b"));
    assert_eq!((r[2][1].as_str(), r[2][2].as_str()), ("p/b high", "info: Default thinking level: high"));
    assert_eq!(r[3][0], "p/b high", "/new keeps both");
    // A start whose home was not rendered again (its definition is gone) still finds the choice saved: undone.
    let r = run(Some(("p/a", "low")), on("p/b", "high"), &["start:b:high", "new"]);
    assert_eq!((r[0][0].as_str(), r[0][1].as_str(), r[1][0].as_str()), ("p/a low", "p/a low", "p/a low"));
}

/// The values belong to the ONE start: they leave the environment, so a `pi` the agent runs from its own shell (the
/// same extension, reason `startup`, no values) keeps the model its flags named, and the home's default.
#[test]
fn a_pi_the_agent_runs_itself_keeps_its_own_model() {
    let r = run(Some(("p/a", "low")), on("p/a", "low"), &["fresh"]);
    assert_eq!(r[0][3], "gone");
    let r = run(None, on("p/b", "high"), &["start:c:off"]);
    assert_eq!((r[0][0].as_str(), r[0][1].as_str(), r[0][2].as_str()), ("p/c off", "p/b high", ""));
}

/// A choice made by hand keeps pi's rule: Enter is this session. A Hub `/model` for the model the session is ALREADY
/// on is saved all the same.
#[test]
fn a_hand_pick_is_the_sessions_and_the_same_model_sent_is_saved() {
    let r = run(Some(("p/a", "low")), on("p/a", "low"), &["fresh", "pick:b", "new", "pick:b", "/tmm-model P/B", "new"]);
    assert_eq!((r[1][1].as_str(), r[2][0].as_str()), ("p/a low", "p/a low"), "not saved");
    assert_eq!((r[4][1].as_str(), r[5][0].as_str()), ("p/b low", "p/b low"));
}

/// What pi refuses is not saved and changes nothing; it is said.
#[test]
fn a_refused_choice_is_not_saved() {
    for (line, why) in [("/tmm-model p/none", "no model \"p/none\""), ("/tmm-model b", "offered by p, q"), ("/tmm-model nokey/x", "no model"), ("/tmm-thinking ultra", "\"ultra\" is not a level of a")] {
        let r = run(Some(("p/a", "low")), on("p/a", "low"), &["fresh", line]);
        assert_eq!((r[1][0].as_str(), r[1][1].as_str()), ("p/a low", "p/a low"), "{line}");
        assert!(r[1][2].starts_with("error: /") && r[1][2].contains(why), "{line}: {}", r[1][2]);
    }
}

/// What `--model` took and settings.json does not: a bare id, and an id outside pi's catalogue, at the start and at
/// `/new`. A definition whose model cannot be used is said, and the start goes on.
#[test]
fn a_definition_names_the_model_it_named_on_the_line() {
    let r = run(Some(("a", "low")), json!({ "defaultModel": "a", "defaultThinkingLevel": "low" }), &["fresh", "new"]);
    assert_eq!((r[0][0].as_str(), r[0][1].as_str(), r[1][0].as_str()), ("p/a low", "p/a low", "p/a low"));
    let r = run(Some(("p/custom", "low")), on("p/custom", "low"), &["fresh", "new"]);
    assert_eq!((r[0][0].as_str(), r[1][0].as_str()), ("p/custom low", "p/custom low"));
    let r = run(Some(("nokey/x", "low")), on("nokey/x", "low"), &["start:c:high"]);
    assert_eq!((r[0][0].as_str(), r[0][2].as_str()), ("p/c high", "error: TeamMux: this agent's model was not applied: No API key for nokey/x"));
    // Nothing named anywhere: pi's own choice, and nothing said.
    let r = run(Some(("", "")), json!({}), &["start:c:high", "new"]);
    assert_eq!((r[0][0].as_str(), r[0][2].as_str(), r[1][2].as_str()), ("p/c high", "", ""));
}

/// The line a sent command is typed as, only for a pi launched with our environment.
#[test]
fn only_a_named_choice_to_a_pi_of_this_build_is_typed_as_ours() {
    let now = json!({ "backend": "pi", "env": [["TMM_PI_MODEL", ""], ["TMM_PI_THINKING", ""]] });
    let old = json!({ "backend": "pi", "cmd": "command pi --model p/a", "env": [["PI_TELEMETRY", "0"]] });
    assert_eq!(typed_command("/model p/b", &now).as_deref(), Some("/tmm-model p/b"));
    assert_eq!(typed_command("/thinking  high ", &now).as_deref(), Some("/tmm-thinking high"));
    for line in ["/model", "/thinking", "/models x", "/new", "/compact keep /model p/b"] {
        assert_eq!(typed_command(line, &now), None, "{line}");
    }
    assert_eq!(typed_command("/model p/b", &old), None, "its extension has no such command");
}

/// A workspace whose agent `name` has the recipe an OLD build wrote, with `who` its provenance.
fn old_agent(ws: &Path, name: &str, who: Value) -> PathBuf {
    let home = ws.join(".tmm/agents").join(name);
    std::fs::create_dir_all(home.join("extensions")).unwrap();
    std::fs::write(home.join("extensions").join(EXTENSION), "old").unwrap();
    let prompt = crate::shell::quote("/w s/--model decoy/system-prompt.md");
    let mut recipe = json!({ "backend": "pi", "cmd": format!("command pi --append-system-prompt {prompt} --model p/old --thinking off"), "env": [["PI_TELEMETRY", "0"]] });
    recipe.as_object_mut().unwrap().extend(who.as_object().unwrap().clone());
    std::fs::write(home.join("launch.json"), recipe.to_string()).unwrap();
    home
}

/// (the launch line, the environment's model and level, the home's saved pair).
fn launch(home: &Path) -> (String, String, String) {
    let read = |f: &str| -> Value { serde_json::from_str(&std::fs::read_to_string(home.join(f)).unwrap()).unwrap() };
    let (r, s) = (read("launch.json"), read("settings.json"));
    let env = |k: &str| recipe_env(&r, k).unwrap_or("absent").to_string();
    (r["cmd"].as_str().unwrap().to_string(), format!("{} {}", env(ENV_MODEL), env(ENV_THINKING)),
        format!("{} {}", default_model(&s).unwrap_or_default(), s["defaultThinkingLevel"].as_str().unwrap_or_default()))
}

/// Every start loads the current definition: a registry agent, a team member and a fork of that member, first from the
/// recipe of an older build, then after a choice saved in the pane, with the definition the same and changed; and an
/// empty definition after the user's own default changed. The user's file, the definition and the other homes are not
/// written by any of it.
#[test]
fn every_restart_loads_the_current_definition_and_nothing_is_on_the_line() {
    use crate::projects::{registry_delete, registry_save, spawn::refresh_agent, teams_delete};
    crate::projects::tests::use_test_store();
    let ws = crate::config::test_scratch("tmm-pi-312");
    let ws_str = ws.to_string_lossy().to_string();
    let tag = uuid::Uuid::new_v4().to_string()[..6].to_string();
    let (base, team) = (format!("pb-{tag}"), format!("pt-{tag}"));
    let save = |model: &str, level: &str| registry_save(&json!({ "name": base, "backend": "pi", "model": model, "effort": level, "system": "x", "skills": "[]", "mcp": "[]" })).unwrap();
    save("p/a", "low");
    crate::projects::tests::resave_team(&json!({ "name": team, "description": "", "members": json!([{ "name": "dev", "base": base }]).to_string() })).unwrap();
    let homes = [
        ("solo", old_agent(&ws, "solo", json!({ "agent_def": base }))),
        ("dev", old_agent(&ws, "dev", json!({ "team": team, "member": "dev" }))),
        ("dev-2", old_agent(&ws, "dev-2", json!({ "team": team, "from_member": format!("{team}/dev") }))),
    ];
    let user = pi_user_agent_dir().join("settings.json");
    let had = std::fs::read(&user).ok();
    let user_default = |m: &str| std::fs::write(&user, on(m, "medium").to_string()).unwrap();
    user_default("p/mine");
    for (model, level, want) in [("p/a", "low", "p/a low"), ("p/a", "low", "p/a low"), ("q/b", "high", "q/b high"), ("", "", "p/mine medium")] {
        save(model, level);
        for (name, home) in &homes {
            assert!(refresh_agent(&ws_str, "proj", name).unwrap(), "{name}");
            let (line, env, saved) = launch(home);
            assert!(line.starts_with("command pi --append-system-prompt ") && !line.contains("--model") && !line.contains("--thinking"), "{name}: {line}");
            assert_eq!((env.as_str(), saved.as_str()), (want, want), "{name}");
            // Ctrl+S in the pane, before the next restart.
            let mut s: Value = serde_json::from_str(&std::fs::read_to_string(home.join("settings.json")).unwrap()).unwrap();
            s["defaultModel"] = json!("picked");
            std::fs::write(home.join("settings.json"), s.to_string()).unwrap();
        }
    }
    user_default("p/newer");
    assert!(refresh_agent(&ws_str, "proj", "dev-2").unwrap());
    assert_eq!(launch(&homes[2].1).1, "p/newer medium", "an empty definition follows the user's own default");
    assert_eq!(launch(&homes[1].1).2, "p/picked medium", "another home is not written");
    assert_eq!(std::fs::read_to_string(&user).unwrap(), on("p/newer", "medium").to_string(), "the user's file is only read");
    match had { Some(b) => std::fs::write(&user, b).unwrap(), None => std::fs::remove_file(&user).unwrap() }
    teams_delete(&team).ok();
    registry_delete(&base).ok();
    std::fs::remove_dir_all(&ws).ok();
}

/// An older agent whose definition is GONE is replayed from its recipe: its flags move to the environment, once, and
/// the words of its prompt path stay one argument. A model refusal still names what it was launched with.
#[test]
fn an_older_line_with_no_definition_loses_its_flags_to_the_environment() {
    let ws = crate::config::test_scratch("tmm-pi-312-old");
    let home = old_agent(&ws, "gone", json!({}));
    assert!(refresh(&home, "N").unwrap());
    let r: Value = serde_json::from_str(&std::fs::read_to_string(home.join("launch.json")).unwrap()).unwrap();
    assert_eq!(r["cmd"], "command pi --append-system-prompt '/w s/--model decoy/system-prompt.md'");
    assert_eq!(r["env"], json!([["PI_TELEMETRY", "0"], ["TMM_PI_MODEL", "p/old"], ["TMM_PI_THINKING", "off"]]));
    assert!(!refresh(&home, "N").unwrap(), "once");
    assert_eq!(resume_exact(r["cmd"].as_str().unwrap(), "s1").unwrap(), "command pi --append-system-prompt '/w s/--model decoy/system-prompt.md' --session-id s1");
    std::fs::remove_dir_all(&ws).ok();
}

/// Ruling note 4 (4): `project up` and a restore REPLAY the recipe, with no render. A definition changed since the last
/// one is not replayed with its old value, from this build's recipe and from an older one; gone, the recipe's stay.
#[test]
fn a_replayed_launch_carries_the_definition_as_it_is_now() {
    use crate::projects::{registry_delete, registry_save, spawn::{relaunch_line, relaunch_line_exact}};
    crate::projects::tests::use_test_store();
    let ws = crate::config::test_scratch("tmm-pi-312-up");
    let ws = ws.to_string_lossy().to_string();
    let name = format!("pu-{}", &uuid::Uuid::new_v4().to_string()[..6]);
    let save = |model: &str, level: &str| registry_save(&json!({ "name": name, "backend": "pi", "model": model, "effort": level, "system": "x", "skills": "[]", "mcp": "[]" })).unwrap();
    let home = old_agent(Path::new(&ws), &name, json!({ "agent_def": name }));
    let up = || relaunch_line(&ws, &name, Some("s1"), Some("pi"), &ws).unwrap().unwrap();
    let restore = || relaunch_line_exact(&ws, &name, "s1", Some("pi"), &ws).unwrap();
    for (model, level) in [("p/a", "low"), ("q/b", "high")] {
        save(model, level);
        for line in [up(), restore()] {
            assert!(line.contains(&format!("TMM_PI_MODEL={model} TMM_PI_THINKING={level} ")) && line.contains("--session-id s1"), "{line}");
            assert!(!line.contains("p/old") && !line.contains(" --thinking"), "{line}");
        }
    }
    assert_ne!(std::fs::read_to_string(home.join("extensions").join(EXTENSION)).unwrap(), "old", "and the extension that reads them");
    registry_delete(&name).unwrap();
    assert!(up().contains("TMM_PI_MODEL=q/b TMM_PI_THINKING=high "), "no definition: what it had");
    std::fs::remove_dir_all(&ws).ok();
}
