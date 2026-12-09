//! config.toml's ONE editing door (board #234, ruling 234-2 (2)). Every writer of config.toml goes
//! through `edit`: the gateway's keys at its first start and `tmm gateway rotate-key`
//! (`server::keys`), `tmm setup` (`gateway::setup::apply`), `tmm setup --host`
//! (`gateway::setup::host_edit`) and `config::save_token`. The door takes the FILE's lock (on its
//! canonical path), reads the file as it is now, hands that text to the writer's own pure edit,
//! and writes what it returns atomically, mode 0600, back to the canonical path (a symlinked
//! config.toml stays a link). Writers are therefore serialised and each edits the CURRENT text: a
//! writer never puts back text from before another writer's change (the stale write the review of
//! #234 found: `tmm setup --host --replace` wrote while the keys' own lock was held, measured).
//! What each writer writes is its own; only how it reaches the file is the door's. The lock is
//! waited for, never refused: a holder holds it for one read-edit-write (no writer asks a person
//! anything while it holds it), so the wait is short, and refusing would fail a person's command
//! for nothing.
use std::io::Write;
use std::path::{Path, PathBuf};

/// The file a write goes to: a symlinked config.toml is written through its link.
pub fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Read config.toml under its lock, hand its text (`None`: no file) to `f`, and write `f`'s new text
/// (`Some`) atomically; `None` writes nothing. A file that cannot be read, or is not UTF-8, is an
/// error before `f` runs; the writer decides what an unparseable file means for it. The new text is
/// checked against the one schema (`config::validate_file`) before it is written.
pub fn edit<T>(path: &Path, f: impl FnOnce(Option<&str>) -> Result<(T, Option<String>), String>) -> Result<T, String> {
    let path = canonical(path);
    let _lock = lock(&path)?;
    let text = match std::fs::read(&path) {
        Ok(b) => Some(String::from_utf8(b).map_err(|_| format!("{} is not UTF-8 text — nothing was written", path.display()))?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("{} cannot be read ({}) — nothing was written", path.display(), e.kind())),
    };
    let (out, next) = f(text.as_deref())?;
    if let Some(next) = next {
        crate::config::validate_file(&next).map_err(|e| format!("{} was not written: the new text does not parse ({e})", path.display()))?;
        #[cfg(test)]
        test_seam::before_write(&path);
        write_0600(&path, &next)?;
    }
    Ok(out)
}

/// The file's lock: `.<name>.lock` beside the canonical file, held for one read-edit-write.
fn lock(path: &Path) -> Result<crate::flock::Flock, String> {
    let dir = path.parent().ok_or("config path has no directory")?;
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "config.toml".into());
    let at = dir.join(format!(".{name}.lock"));
    let f = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&at).map_err(|e| format!("{}: {e}", at.display()))?;
    crate::flock::Flock::exclusive(f).map_err(|e| format!("{}: {e}", at.display()))
}

/// The lock's path for `path` (the rows hold it to show a writer waits).
#[cfg(test)]
pub(crate) fn lock_path(path: &Path) -> PathBuf {
    let path = canonical(path);
    path.parent().unwrap().join(format!(".{}.lock", path.file_name().unwrap().to_string_lossy()))
}

/// Test seam: a pause between a writer's edit and its write (the stale-write rows).
#[cfg(test)]
pub(crate) mod test_seam {
    use std::path::{Path, PathBuf};
    pub static PAUSE: std::sync::Mutex<Option<(PathBuf, std::sync::mpsc::Sender<()>, std::sync::mpsc::Receiver<()>)>> = std::sync::Mutex::new(None);
    /// When a pause is armed for `path`: say "edited", then wait for "go".
    pub fn before_write(path: &Path) {
        let armed = PAUSE.lock().unwrap().take();
        match armed {
            Some((p, said, go)) if p == path => { let _ = said.send(()); let _ = go.recv(); }
            other => *PAUSE.lock().unwrap() = other,
        }
    }
}

/// Replace `path` with `text` atomically, mode 0600 from the first byte. Private: `edit` is the
/// only way to write config.toml (ruling 234-4 (6)).
fn write_0600(path: &Path, text: &str) -> Result<(), String> {
    let dir = path.parent().ok_or("config path has no directory")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = dir.join(format!(".config.toml.{}.tmp", std::process::id()));
    {
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            o.mode(0o600);
        }
        let mut f = o.open(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
        f.write_all(text.as_bytes()).and_then(|_| f.sync_all()).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            e.to_string()
        })?;
    }
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

#[cfg(test)]
#[path = "config_door_tests.rs"]
mod tests;
