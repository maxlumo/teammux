//! `tmm secret-exec <backend> --rev N --home <home> -- <program> <args…>`: the ONE door a stored key takes
//! into a process (design §2, ruling 207-1, reviewer note 4 on #207).
//!
//! It runs only the launch the app itself assembled for that home, and refuses, naming why and injecting
//! nothing, unless ALL of these hold:
//! - the home is a managed home whose recipe names this backend and this revision;
//! - the store is at that revision (read in one transaction with the values: never "latest");
//! - the environment's home variables are exactly that home's;
//! - the arguments are the recipe's managed invocation, with only the backend's resume words and a first
//!   prompt added (dsh: exactly `zsh -i`, an interpreter, so nothing else);
//! - the plan, computed on THIS environment and the home's files, does not route the CLI elsewhere.
//!
//! Then it sets the plan's names and `TMM_SETTINGS_REV=<backend>:<N>` and `exec`s the program resolved to
//! an absolute path on the PATH it was given. No value is printed, logged or put in an argument. This is a
//! hygiene boundary, not one against the same user (design §2, the trust boundary).

use super::super::Backend;
use std::path::{Path, PathBuf};

/// A launch the helper would run: the program's absolute path, its arguments, and the environment to add.
#[derive(Debug)]
pub struct Launch {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub set: Vec<(String, String)>,
}

/// The home's variables the managed launch sets, as (name, path under the home).
fn home_vars(b: Backend) -> &'static [(&'static str, &'static str)] {
    match b {
        Backend::Dsh => &[("ZDOTDIR", "zsh"), ("DSH_HOME", "dsh")],
        Backend::Kiro => &[("KIRO_HOME", "")],
        _ => &[],
    }
}

/// Whether `argv` (program first) is the recipe's managed invocation `recipe` with only what this backend's
/// launch adds to it: kiro's `--resume` / `--resume-id <id>` at the end and one trailing first prompt (a word
/// not starting with `-`). dsh: exactly `zsh -i`, an interpreter, so nothing else.
pub fn managed_shape(b: Backend, recipe: &[String], argv: &[String]) -> bool {
    if argv.first() != recipe.first() || recipe.is_empty() {
        return false;
    }
    let prompt_ok = |extra: &[String]| extra.is_empty() || (extra.len() == 1 && !extra[0].starts_with('-'));
    match b {
        Backend::Dsh => argv == recipe && argv == ["zsh", "-i"],
        Backend::Kiro => {
            if argv.len() < recipe.len() || argv[..recipe.len()] != *recipe {
                return false;
            }
            let extra = &argv[recipe.len()..];
            match extra.first().map(String::as_str) {
                Some("--resume") => prompt_ok(&extra[1..]),
                Some("--resume-id") if extra.len() >= 2 => prompt_ok(&extra[2..]),
                _ => prompt_ok(extra),
            }
        }
        _ => false,
    }
}

/// The program's word as the recipe runs it: `command kiro-cli …`, `exec zsh -i`.
fn recipe_argv(cmd: &str) -> Option<Vec<String>> {
    let mut words = crate::shell::split(cmd)?;
    if matches!(words.first().map(String::as_str), Some("command" | "exec")) {
        words.remove(0);
    }
    Some(words)
}

/// Resolve a bare program name on `path` to an absolute, executable file.
pub fn resolve(program: &str, path: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    if program.contains('/') || program.is_empty() {
        return None;
    }
    path.split(':').filter(|d| d.starts_with('/')).map(|d| Path::new(d).join(program)).find(|p| {
        std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    })
}

/// Decide the launch, or why not. `env` is the environment the helper was started with; `read` reads the
/// store's values for (backend, revision). Pure apart from reading the home's files and `read`.
pub fn prepare(
    args: &[String], env: &dyn Fn(&str) -> Option<String>,
    read: &dyn Fn(&str, i64) -> Result<Vec<(String, String, String)>, String>,
) -> Result<Launch, String> {
    let usage = || "usage: tmm secret-exec <backend> --rev <n> --home <managed home> -- <program> <args…>".to_string();
    let (head, argv) = match args.iter().position(|a| a == "--") {
        Some(i) => (&args[..i], &args[i + 1..]),
        None => return Err(usage()),
    };
    let [backend, rev_flag, rev, home_flag, home] = head else { return Err(usage()) };
    if rev_flag != "--rev" || home_flag != "--home" {
        return Err(usage());
    }
    let b = Backend::parse(backend).ok_or_else(|| format!("'{backend}' is not a backend"))?;
    let d = super::decl(b).ok_or_else(|| format!("{backend} takes no settings, so nothing is started through this door"))?;
    let rev: i64 = rev.parse().ok().filter(|r| *r > 0).ok_or_else(usage)?;
    let home = PathBuf::from(home);
    let name = home.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let under_agents = home.is_absolute() && home.parent().is_some_and(|p| p.ends_with(".tmm/agents"));
    if !under_agents || name.is_empty() {
        return Err(format!("{} is not a managed agent's home", home.display()));
    }
    // The recipe of that home: same backend, same revision, and the invocation it names.
    let recipe: serde_json::Value = std::fs::read_to_string(home.join("launch.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .ok_or_else(|| format!("{name}: its launch recipe cannot be read, so it is not started"))?;
    if recipe.get("backend").and_then(|v| v.as_str()) != Some(b.name()) {
        return Err(format!("{name}: its recipe is not a {backend} launch, so it is not started"));
    }
    if recipe.get("settings_revision").and_then(|v| v.as_i64()) != Some(rev) {
        return Err(format!("{name}: its recipe was not prepared with {backend}'s settings revision {rev}; restart it"));
    }
    for (var, sub) in home_vars(b) {
        let want = if sub.is_empty() { home.clone() } else { home.join(sub) };
        if env(var).as_deref() != Some(want.to_string_lossy().as_ref()) {
            return Err(format!("{name}: {var} is not this agent's home, so it is not started"));
        }
    }
    let managed = recipe.get("cmd").and_then(|v| v.as_str()).and_then(recipe_argv).ok_or_else(|| format!("{name}: its recipe's line cannot be read"))?;
    if argv.first().map(String::as_str) != Some(d.program) || !managed_shape(b, &managed, argv) {
        return Err(format!("{name}: not its managed {backend} launch, so nothing is started and no key is given"));
    }
    let path = env("PATH").unwrap_or_default();
    let program = resolve(d.program, &path).ok_or_else(|| format!("{name}: {} is not on its PATH", d.program))?;
    // The values of THIS revision, or a refusal naming both numbers.
    let stored = read(b.name(), rev)?;
    let mut facts = super::plan::Facts { stored: stored.iter().map(|(n, _, _)| n.clone()).collect(), ..Default::default() };
    for n in super::plan::env_names(b) {
        facts.env_set.insert(n.to_string(), env(n).is_some_and(|v| !v.is_empty()));
    }
    let plan = super::plan::effective(b, &facts).expect("declared");
    let mut set: Vec<(String, String)> = stored
        .into_iter()
        .filter(|(n, _, bound)| plan.inject.contains(n) && bound == d.destination)
        .map(|(n, v, _)| (n, v))
        .collect();
    set.push((super::REV_ENV.to_string(), format!("{}:{rev}", b.name())));
    Ok(Launch { program, args: argv[1..].to_vec(), set })
}

/// The `tmm secret-exec` entry: prepare, then `exec`, or say why not on stderr and exit 126.
#[cfg(unix)]
pub fn exec_main(args: &[String]) -> i32 {
    use std::os::unix::process::CommandExt;
    let env = |n: &str| std::env::var(n).ok();
    let read = |b: &str, rev: i64| crate::projects::backend_settings::for_exec(b, rev);
    match prepare(args, &env, &read) {
        Ok(l) => {
            let mut cmd = std::process::Command::new(&l.program);
            cmd.args(&l.args);
            if let Some(w) = l.program.file_name() {
                cmd.arg0(w);
            }
            for (k, v) in &l.set {
                cmd.env(k, v);
            }
            let err = cmd.exec();
            eprintln!("tmm secret-exec: {} did not start: {err}", l.program.display());
            126
        }
        Err(why) => {
            eprintln!("tmm secret-exec: {why}");
            126
        }
    }
}

#[cfg(test)]
#[path = "exec_tests.rs"]
mod tests;
