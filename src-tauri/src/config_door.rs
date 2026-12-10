//! config.toml's ONE editing door (board #234, ruling 234-2 (2)). Every writer of config.toml goes
//! through `edit`: the gateway's keys at its first start and `tmm gateway rotate-key`
//! (`server::keys`), `tmm setup` (`gateway::setup::apply`), `tmm setup --host`
//! (`gateway::setup::host_edit`) and `config::save_token`. The door takes the FILE's lock (on its
//! canonical path), reads the file as it is now, hands that text to the writer's own pure edit,
//! and writes what it returns atomically, mode 0600, back to the canonical path (a symlinked
//! config.toml stays a link). Writers are therefore serialised and each edits the CURRENT text: a
//! writer never puts back text from before another writer's change (the stale write the review of
//! #234 found: `tmm setup --host --replace` wrote while the keys' own lock was held, measured).
//! What each writer writes is its own; how it reaches the file is the door's, and how it changes the TEXT is
//! `set_keys` (board #246): every writer hands it its changes, so no writer re-serialises the file. The lock is
//! waited for, never refused: a holder holds it for one read-edit-write (no writer asks a person
//! anything while it holds it), so the wait is short, and refusing would fail a person's command
//! for nothing.
use std::io::Write;
use std::path::{Path, PathBuf};

/// The file a write goes to: a symlinked config.toml is written through its link.
pub fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// One writer's changes: top-level keys set to a value, or (`None`) removed (`set_keys`). Empty: nothing to
/// write.
pub type Changes = Vec<(&'static str, Option<toml_edit::Value>)>;

/// Read config.toml under its lock, hand its text (`None`: no file) to `f`, and apply the CHANGES `f` returns
/// (board #246, ruling 246-1 (2)): the door itself applies them to the file's own text with `set_keys`, which
/// checks its result, and writes atomically; no changes writes nothing, and no caller can hand the door a
/// text. Creating the file is the same changes applied to an empty text. A file that cannot be read, or is not
/// UTF-8, is an error before `f` runs; the writer decides what an unparseable file means for it. The new text
/// is checked against the one schema (`config::validate_file`) before it is written.
pub fn edit<T>(path: &Path, f: impl FnOnce(Option<&str>) -> Result<(T, Changes), String>) -> Result<T, String> {
    let path = canonical(path);
    let _lock = lock(&path)?;
    let text = match std::fs::read(&path) {
        Ok(b) => Some(String::from_utf8(b).map_err(|_| format!("{} is not UTF-8 text — nothing was written", path.display()))?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("{} cannot be read ({}) — nothing was written", path.display(), e.kind())),
    };
    let (out, changes) = f(text.as_deref())?;
    if !changes.is_empty() {
        let next = set_keys(text.as_deref().unwrap_or(""), &changes).map_err(|e| format!("{} was not written: {e}", path.display()))?;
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

/// THE way config.toml's text is changed (board #246), applied by `edit` only: each change sets a TOP-LEVEL key
/// to a value, or (`None`) removes it, in the file's own text, so every byte the change is not about stays (the
/// key's spelling, the spacing round `=`, an inline comment, every line ending, every other line).
/// - an existing key: only its value's text is replaced, at the span the parser gives it (#243's splice);
/// - a missing key: one line `key = value` goes where `toml_edit` puts a new key: after the line of the last
///   top-level STATEMENT (a plain or a dotted key, ruling 246-2 (1)), else at the top, after a byte-order mark;
///   it ends as the line before it ends (`\r\n` or `\n`), and at the end of a file with no final line ending
///   the line ending goes BEFORE it, so the file still ends as it did;
/// - a removed key: its own line goes (the key, its value, its inline comment, its line ending), nothing else;
///   comment lines above it stay, and then stand above the next line.
///
/// The result is then PROVED (ruling 246-1 (1)): read by the real parser, it must equal the old text with
/// exactly these keys set to these values or absent, every other key and table equal; else an error naming
/// the key, and nothing is returned. A key that is a table is refused.
pub fn set_keys(text: &str, changes: &[(&str, Option<toml_edit::Value>)]) -> Result<String, String> {
    let next = changes.iter().try_fold(text.to_string(), |t, (key, value)| set_key(&t, key, value.as_ref()))?;
    only_these_changed(text, changes, &next)?;
    Ok(next)
}

/// `next` must PARSE to `text` with exactly `changes` set or removed (ruling 246-1 (1)); the error names the
/// first key that differs (a key's name, never a value). Values are compared by their OWN SOURCE TEXT: the bytes
/// at the span the parser gives each value, in each text (rulings 246-4 (1), 246-5): a value nobody asked to
/// change is equal to itself whatever its kind (`nan` is not equal to itself as a float), and any byte of it that
/// changed is a difference (`-0.0` → `0.0`, `0x10` → `16`, `'a'` → `"a"`). Comment and blank lines are decor and
/// are the byte rows' business.
fn only_these_changed(text: &str, changes: &[(&str, Option<toml_edit::Value>)], next: &str) -> Result<(), String> {
    let parse = |t: &str| toml_edit::Document::parse(t.to_string());
    let old = parse(text).map_err(|_| "config.toml is not valid TOML".to_string())?;
    let new = parse(next).map_err(|_| "the edit of config.toml would not parse: nothing was written".to_string())?;
    let refuse = |key: &str| format!("the edit of config.toml would change {key:?} other than asked: nothing was written");
    let (a, b) = (Src { doc: old.as_table(), text }, Src { doc: new.as_table(), text: next });
    for (key, value) in changes {
        let got = b.doc.get(key).map(|i| i.as_value().and_then(|v| b.at(v)));
        if got != value.as_ref().map(|v| Some(v.to_string().trim().to_string())) {
            return Err(refuse(key));
        }
    }
    let asked = |k: &str| changes.iter().any(|(c, _)| *c == k);
    let rest = |t: &toml_edit::Table| t.iter().filter(|(k, _)| !asked(k)).map(|(k, _)| k.to_string()).collect::<std::collections::BTreeSet<_>>();
    if let Some(k) = rest(a.doc).symmetric_difference(&rest(b.doc)).next() {
        return Err(refuse(k));
    }
    match rest(a.doc).into_iter().find(|k| !same_item(&a, &a.doc[k.as_str()], &b, &b.doc[k.as_str()])) {
        Some(k) => Err(refuse(&k)),
        None => Ok(()),
    }
}

/// A parsed document's root and the text it was parsed from.
struct Src<'a> {
    doc: &'a toml_edit::Table,
    text: &'a str,
}

impl Src<'_> {
    /// A value's own source text: the bytes at its span in this text (`None` without a span: never equal).
    fn at(&self, v: &toml_edit::Value) -> Option<String> {
        v.span().and_then(|s| self.text.get(s)).map(str::to_string)
    }
}

/// Two items hold the same: values by their source text, tables key by key, arrays of tables table by table.
fn same_item(a: &Src, x: &toml_edit::Item, b: &Src, y: &toml_edit::Item) -> bool {
    let same_table = |x: &toml_edit::Table, y: &toml_edit::Table| x.len() == y.len() && x.iter().all(|(k, i)| y.get(k).is_some_and(|j| same_item(a, i, b, j)));
    match (x, y) {
        (toml_edit::Item::None, toml_edit::Item::None) => true,
        (toml_edit::Item::Value(x), toml_edit::Item::Value(y)) => a.at(x).is_some() && a.at(x) == b.at(y),
        (toml_edit::Item::Table(x), toml_edit::Item::Table(y)) => x.is_dotted() == y.is_dotted() && same_table(x, y),
        (toml_edit::Item::ArrayOfTables(x), toml_edit::Item::ArrayOfTables(y)) => x.len() == y.len() && x.iter().zip(y.iter()).all(|(x, y)| same_table(x, y)),
        _ => false,
    }
}

/// The end offset of every top-level statement's value, plain or dotted (a dotted key's values sit in implicit
/// tables under the root, `a.b.c = 1`), and not of anything under a `[table]` header.
fn statement_ends(t: &toml_edit::Table, out: &mut Vec<usize>) {
    for (_, item) in t.iter() {
        match item {
            toml_edit::Item::Value(v) => out.extend(v.span().map(|s| s.end)),
            toml_edit::Item::Table(sub) if sub.is_dotted() => statement_ends(sub, out),
            _ => {}
        }
    }
}

#[cfg(test)]
thread_local! {
    /// Test seam (ruling 246-1 (1)): shift a replaced value's span by this many bytes, so the check is seen to
    /// refuse a splice that lands wrong.
    pub(crate) static SHIFT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn set_key(text: &str, key: &str, value: Option<&toml_edit::Value>) -> Result<String, String> {
    let doc = toml_edit::Document::parse(text.to_string()).map_err(|_| "config.toml is not valid TOML".to_string())?;
    let root = doc.as_table();
    let new = value.map(|v| v.to_string().trim().to_string());
    let old = match root.get(key) {
        None => None,
        Some(item) => Some(item.as_value().ok_or_else(|| format!("config.toml's {key} is a table, not a value"))?),
    };
    let span = |v: &toml_edit::Value| v.span().ok_or_else(|| format!("config.toml's {key} has no place in the text"));
    // The end of the line a span ends on: after its line ending, or the end of the text. A byte-order mark stays
    // the file's first bytes, whatever is inserted or removed on the first line.
    let line_end = |at: usize| text[at..].find('\n').map_or(text.len(), |i| at + i + 1);
    let bom = if text.starts_with('\u{feff}') { '\u{feff}'.len_utf8() } else { 0 };
    Ok(match (old, new) {
        (Some(v), Some(new)) => {
            let at = span(v)?;
            #[cfg(test)]
            let at = { let d = SHIFT.with(std::cell::Cell::get); at.start + d..at.end + d };
            format!("{}{new}{}", &text[..at.start], &text[at.end..])
        }
        (Some(v), None) => {
            let start = root.key(key).and_then(|k| k.span()).map_or(span(v)?.start, |k| k.start);
            let from = text[..start].rfind('\n').map_or(bom, |i| i + 1);
            format!("{}{}", &text[..from], &text[line_end(span(v)?.end)..])
        }
        (None, Some(new)) => {
            let mut ends = Vec::new();
            statement_ends(root, &mut ends);
            let last = ends.into_iter().max();
            let ending = |before: &str| if before.ends_with("\r\n") { "\r\n" } else { "\n" };
            let crlf = if text.contains("\r\n") { "\r\n" } else { "\n" };
            let line = format!("{key} = {new}");
            match last.map(line_end) {
                Some(at) if at == text.len() && !text.ends_with('\n') => format!("{text}{crlf}{line}"),
                Some(at) => format!("{}{line}{}{}", &text[..at], ending(&text[..at]), &text[at..]),
                // No statement: at the top, after a byte-order mark (it stays the file's first bytes).
                None => {
                    format!("{}{line}{crlf}{}", &text[..bom], &text[bom..])
                }
            }
        }
        (None, None) => text.to_string(),
    })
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
