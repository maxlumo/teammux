//! Board #207, reviewer note 4: the helper runs only the launch the app assembled for that home, and a
//! benign synthetic invocation of anything else is refused with nothing read or given.
use super::*;
use serde_json::json;
use std::collections::BTreeMap;

const KEY: &str = "sk-SENTINEL-207-exec";

struct Rig {
    home: PathBuf,
    bin: PathBuf,
}

/// A managed home under `<ws>/.tmm/agents/<name>`, its recipe, and a PATH dir holding fake programs.
fn rig(tag: &str, backend: &str, cmd: &str, rev: i64) -> Rig {
    let ws = crate::config::test_scratch(&format!("settings-exec-{tag}"));
    let home = ws.join(".tmm/agents/dev");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("launch.json"), json!({ "backend": backend, "cmd": cmd, "settings_revision": rev }).to_string()).unwrap();
    let bin = ws.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    for p in ["zsh", "kiro-cli", "codex", "env"] {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(bin.join(p), "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(bin.join(p), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    Rig { home, bin }
}

impl Rig {
    fn env(&self, extra: &[(&str, String)]) -> BTreeMap<String, String> {
        let mut e = BTreeMap::new();
        e.insert("PATH".to_string(), self.bin.to_string_lossy().to_string());
        e.insert("ZDOTDIR".into(), self.home.join("zsh").to_string_lossy().to_string());
        e.insert("DSH_HOME".into(), self.home.join("dsh").to_string_lossy().to_string());
        e.insert("KIRO_HOME".into(), self.home.to_string_lossy().to_string());
        for (k, v) in extra {
            e.insert(k.to_string(), v.clone());
        }
        e
    }
    fn run(&self, backend: &str, rev: i64, argv: &[&str], env: &BTreeMap<String, String>, store_rev: i64) -> Result<Launch, String> {
        let mut args: Vec<String> = vec![backend.into(), "--rev".into(), rev.to_string(), "--home".into(), self.home.to_string_lossy().to_string(), "--".into()];
        args.extend(argv.iter().map(|s| s.to_string()));
        let get = |n: &str| env.get(n).cloned();
        let name = crate::backends::settings::decl(Backend::parse(backend).unwrap()).map(|d| d.secrets[0]).unwrap_or("X");
        let dest = crate::backends::settings::decl(Backend::parse(backend).unwrap()).map(|d| d.destination).unwrap_or("");
        let read = move |_: &str, r: i64| if r == store_rev { Ok(vec![(name.to_string(), KEY.to_string(), dest.to_string())]) } else { Err(format!("revision {r}, now {store_rev}; restart it")) };
        prepare(&args, &get, &read)
    }
}

fn refused(r: Result<Launch, String>) -> String {
    let e = r.expect_err("refused");
    assert!(!e.contains(KEY), "a refusal never carries the value: {e}");
    e
}

#[test]
fn the_managed_dsh_shell_gets_the_key_and_the_revision_and_nothing_else_runs() {
    let r = rig("dsh", "dsh", "exec zsh -i", 2);
    let l = r.run("dsh", 2, &["zsh", "-i"], &r.env(&[]), 2).unwrap();
    assert_eq!(l.program, r.bin.join("zsh"), "resolved to an absolute path on its PATH");
    assert_eq!(l.args, vec!["-i".to_string()]);
    assert_eq!(l.set, vec![("DEEPSEEK_API_KEY".to_string(), KEY.to_string()), ("TMM_SETTINGS_REV".to_string(), "dsh:2".to_string())]);
    // zsh is an interpreter: any other invocation is refused (reviewer note 4).
    for argv in [&["zsh", "-c", "env"][..], &["zsh", "-i", "-c", "env"], &["zsh"], &["zsh", "-i", "/tmp/x.zsh"], &["env"], &["/bin/zsh", "-i"]] {
        assert!(refused(r.run("dsh", 2, argv, &r.env(&[]), 2)).contains("not its managed dsh launch"), "{argv:?}");
    }
    // Another ZDOTDIR (other startup files) or DSH_HOME.
    assert!(refused(r.run("dsh", 2, &["zsh", "-i"], &r.env(&[("ZDOTDIR", "/tmp/evil".into())]), 2)).contains("ZDOTDIR"));
    assert!(refused(r.run("dsh", 2, &["zsh", "-i"], &r.env(&[("DSH_HOME", "/tmp/evil".into())]), 2)).contains("DSH_HOME"));
}

#[test]
fn a_backend_without_settings_a_foreign_home_or_another_revision_is_refused() {
    let r = rig("refuse", "dsh", "exec zsh -i", 2);
    // `tmm secret-exec claude -- env` (design §7): claude takes no settings here.
    assert!(refused(r.run("claude", 2, &["env"], &r.env(&[]), 2)).contains("takes no settings"));
    // Nor codex (ruling 207-2: no measured door for an app-kept key on 0.166.0).
    assert!(refused(r.run("codex", 2, &["codex"], &r.env(&[]), 2)).contains("takes no settings"));
    // The recipe names another revision, or the store moved on (never "latest").
    assert!(refused(r.run("dsh", 1, &["zsh", "-i"], &r.env(&[]), 2)).contains("revision 1"));
    assert!(refused(r.run("dsh", 2, &["zsh", "-i"], &r.env(&[]), 3)).contains("restart it"));
    // The recipe is another backend's.
    assert!(refused(r.run("kiro", 2, &["kiro-cli", "chat"], &r.env(&[]), 2)).contains("not a kiro launch"));
    // A home that is not a managed one.
    let args: Vec<String> = ["dsh", "--rev", "2", "--home", "/tmp", "--", "zsh", "-i"].iter().map(|s| s.to_string()).collect();
    let e = prepare(&args, &|_| None, &|_, _| Ok(vec![("DEEPSEEK_API_KEY".into(), KEY.into(), String::new())])).unwrap_err();
    assert!(e.contains("not a managed agent's home"), "{e}");
    // The program is not on its PATH.
    let mut env = r.env(&[]);
    env.insert("PATH".into(), "/nonexistent".into());
    assert!(refused(r.run("dsh", 2, &["zsh", "-i"], &env, 2)).contains("not on its PATH"));
}

#[test]
fn kiro_runs_its_recipe_with_only_resume_words_and_a_first_prompt_added() {
    let cmd = "command kiro-cli chat --agent dev --trust-all-tools";
    let r = rig("kiro", "kiro", cmd, 1);
    let base = ["kiro-cli", "chat", "--agent", "dev", "--trust-all-tools"];
    let with = |extra: &[&'static str]| base.iter().chain(extra).copied().collect::<Vec<&'static str>>();
    for ok in [with(&[]), with(&["--resume"]), with(&["--resume-id", "abc"]), with(&["[tmm chat] lead: go"])] {
        let l = r.run("kiro", 1, &ok, &r.env(&[]), 1).unwrap();
        assert_eq!(l.set[0], ("KIRO_API_KEY".to_string(), KEY.to_string()), "{ok:?}");
        assert_eq!(l.set[1], ("TMM_SETTINGS_REV".to_string(), "kiro:1".to_string()));
    }
    for bad in [with(&["--agent", "other"]), with(&["--resume", "--x"]), vec!["kiro-cli", "chat", "--agent", "other", "--trust-all-tools"], vec!["kiro-cli", "whoami"]] {
        assert!(refused(r.run("kiro", 1, &bad, &r.env(&[]), 1)).contains("not its managed kiro launch"), "{bad:?}");
    }
    assert!(refused(r.run("kiro", 1, &base, &r.env(&[("KIRO_HOME", "/tmp".into())]), 1)).contains("KIRO_HOME"));
}

#[test]
fn a_dsh_shell_routed_elsewhere_by_its_own_environment_gets_no_key() {
    let r = rig("dsh-url", "dsh", "exec zsh -i", 2);
    let l = r.run("dsh", 2, &["zsh", "-i"], &r.env(&[("DEEPSEEK_BASE_URL", "http://127.0.0.1:9".into())]), 2).unwrap();
    assert_eq!(l.set, vec![("TMM_SETTINGS_REV".to_string(), "dsh:2".to_string())]);
}
