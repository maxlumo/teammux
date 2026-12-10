//! Board #234 (ruling 234-2 (2)): config.toml's ONE editing door, with the file's lock, for every
//! writer. The rows drive the PRODUCT's writers (the keys' first start, `tmm setup --host`, the
//! token a start generates) against each other on the process's own config.toml.
use super::*;
use crate::server::keys;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::mpsc;

fn config() -> std::path::PathBuf {
    crate::config::config_file()
}

fn write(text: &str) {
    let p = config();
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    let _ = std::fs::remove_file(&p);
    std::fs::write(&p, text).unwrap();
}

/// Arm the pause before the NEXT door write to config.toml; answers (edited, go).
fn arm() -> (mpsc::Receiver<()>, mpsc::Sender<()>) {
    let (said_tx, said_rx) = mpsc::channel();
    let (go_tx, go_rx) = mpsc::channel();
    *test_seam::PAUSE.lock().unwrap() = Some((canonical(&config()), said_tx, go_rx));
    (said_rx, go_tx)
}

/// Wait until `n` callers wait at a flock (the witness that a writer is held at the door).
fn waiting(n: usize) {
    crate::test_wait::until("a second writer waits at the file's lock", std::time::Duration::from_secs(10), || crate::flock::WAITING.load(SeqCst) >= n);
}

fn root() -> toml::Table {
    std::fs::read_to_string(config()).unwrap().parse().unwrap()
}

/// THE STALE-WRITE ROW, keys versus setup: `tmm setup --host --replace` has read the file and made
/// its edit; a gateway's first start then wants to add its keys. With the door the start waits,
/// re-reads after setup's write, and BOTH changes are in the file (before the door, setup wrote
/// its old text back over the keys).
#[test]
fn a_setup_and_a_first_start_never_undo_each_other() {
    write("port = 19891\nhost = \"127.0.0.1\"\ntoken = \"t-d1\"\n");
    let base = crate::flock::WAITING.load(SeqCst);
    let (edited, go) = arm();
    let setup = std::thread::spawn(|| crate::gateway::setup::run_host("0.0.0.0", true).unwrap());
    edited.recv().unwrap();
    let start = std::thread::spawn(|| { let _ = keys::load_or_create_at(&config(), &mut || [0x44; 32]).unwrap(); });
    waiting(base + 1);
    go.send(()).unwrap();
    assert!(setup.join().unwrap());
    start.join().unwrap();
    let r = root();
    assert_eq!(r.get("host").and_then(|v| v.as_str()), Some("0.0.0.0"), "setup's change");
    assert_eq!(r.get("url_signing_key").and_then(|v| v.as_str()), Some("44".repeat(32).as_str()), "the start's keys");
    assert_eq!(r.get("token").and_then(|v| v.as_str()), Some("t-d1"));
}

/// The other order: the start has made its keys and pauses before its write; setup waits and then
/// edits the file WITH the keys in it.
#[test]
fn a_first_start_and_a_setup_never_undo_each_other() {
    write("port = 19892\nhost = \"127.0.0.1\"\ntoken = \"t-d2\"\n");
    let base = crate::flock::WAITING.load(SeqCst);
    let (edited, go) = arm();
    let start = std::thread::spawn(|| { let _ = keys::load_or_create_at(&config(), &mut || [0x55; 32]).unwrap(); });
    edited.recv().unwrap();
    let setup = std::thread::spawn(|| crate::gateway::setup::run_host("0.0.0.0", true).unwrap());
    waiting(base + 1);
    go.send(()).unwrap();
    start.join().unwrap();
    assert!(setup.join().unwrap());
    let r = root();
    assert_eq!(r.get("host").and_then(|v| v.as_str()), Some("0.0.0.0"));
    assert_eq!(r.get("noise_static_key").and_then(|v| v.as_str()), Some("55".repeat(32).as_str()));
}

/// Keys versus the token a start generates (`config::save_token`): both land, and the start that
/// generated the token runs on the one in the file.
#[test]
fn a_token_and_the_keys_never_undo_each_other() {
    write("port = 19893\nhost = \"127.0.0.1\"\n");
    let base = crate::flock::WAITING.load(SeqCst);
    let (edited, go) = arm();
    let load = std::thread::spawn(|| crate::config::Config::load_service().token);
    edited.recv().unwrap();
    let start = std::thread::spawn(|| { let _ = keys::load_or_create_at(&config(), &mut || [0x66; 32]).unwrap(); });
    waiting(base + 1);
    go.send(()).unwrap();
    let token = load.join().unwrap();
    start.join().unwrap();
    let r = root();
    assert_eq!(r.get("token").and_then(|v| v.as_str()), Some(token.as_str()), "the generated token, top-level, and the one this start runs on");
    assert_eq!(r.get("url_signing_key").and_then(|v| v.as_str()), Some("66".repeat(32).as_str()));
}

/// validator-2's lock control (note 18): with config.toml's lock held, `tmm setup --host --replace`
/// WAITS (it does not refuse: a holder holds it for one read-edit-write) and writes once it is free.
#[test]
fn setup_waits_for_the_files_lock() {
    write("port = 19894\nhost = \"127.0.0.1\"\ntoken = \"t-d4\"\n");
    let before = std::fs::read_to_string(config()).unwrap();
    let base = crate::flock::WAITING.load(SeqCst);
    let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(lock_path(&config())).unwrap();
    let held = crate::flock::Flock::exclusive(lock).unwrap();
    let setup = std::thread::spawn(|| crate::gateway::setup::run_host("0.0.0.0", true).unwrap());
    waiting(base + 1);
    assert_eq!(std::fs::read_to_string(config()).unwrap(), before, "nothing written while the lock is held");
    drop(held);
    assert!(setup.join().unwrap());
    assert_eq!(root().get("host").and_then(|v| v.as_str()), Some("0.0.0.0"));
}

/// A writer's new text that does not parse is never written; the file stays as it was.
#[test]
fn the_door_never_writes_text_that_does_not_parse() {
    write("port = 19895\n");
    let e = edit(&config(), |_| Ok(((), vec![("port", Some("not a number".into()))]))).unwrap_err();
    assert!(e.contains("was not written"), "{e}");
    assert_eq!(std::fs::read_to_string(config()).unwrap(), "port = 19895\n");
}

/// validator-2's wizard control (ruling 234-4 (1)): an interactive `tmm setup` that saw NO token
/// (so it made one) while a gateway's first start persisted its own: the door decides again on
/// the file under its lock, the start's token stays, and setup says so. One token in the file, and
/// it is the one the start runs on.
#[test]
fn a_setup_that_made_a_token_keeps_the_one_a_start_wrote_meanwhile() {
    write("port = 19897\nhost = \"127.0.0.1\"\nrestore_on_start = false\n");
    let started = std::cell::RefCell::new(None);
    let mut out = Vec::new();
    let made = || {
        // The first start, between the wizard's read and its write.
        *started.borrow_mut() = Some(crate::config::Config::load_service().token);
        "wizard-made".to_string()
    };
    let r = crate::gateway::setup::setup_step(&config(), true, true, &mut "\n\n\n\n".as_bytes(), &mut out, None, "/w".into(), None, &made, &|| {}).unwrap();
    assert_eq!(r, crate::gateway::setup::FirstRun::Proceed);
    let start = started.borrow().clone().expect("the start ran");
    assert_eq!(root().get("token").and_then(|v| v.as_str()), Some(start.as_str()), "the start's token stays");
    assert_ne!(start, "wizard-made");
    assert_eq!(crate::config::Config::load_service().token, start, "the next start reads the same token");
    assert!(String::from_utf8(out).unwrap().contains("that token is kept"));
}

/// The same rule for an answer the person did not give: Enter on the host the wizard showed, while
/// `tmm setup --host --replace` set another meanwhile: the other stays. A typed answer is applied.
#[test]
fn a_setup_answer_taken_by_enter_never_undoes_another_writer() {
    write("port = 19898\ntoken = \"t-d8\"\n");
    let mut out = Vec::new();
    // The token is kept ("y"), so the wizard makes none: the other writer runs as the TLS question is answered.
    let mut input = Hook { lines: std::io::Cursor::new(b"\n\n\ny\n\n".to_vec()), at: 5, n: 0, hook: Some(Box::new(|| { assert!(crate::gateway::setup::run_host("10.0.0.7", true).unwrap()); })) };
    crate::gateway::setup::setup_step(&config(), true, true, &mut input, &mut out, None, "/w".into(), None, &|| "unused".into(), &|| {}).unwrap();
    let r = root();
    assert_eq!(r.get("host").and_then(|v| v.as_str()), Some("10.0.0.7"), "the other writer's host stays (the wizard showed 0.0.0.0, the default, and the person pressed Enter)");
    assert_eq!(r.get("token").and_then(|v| v.as_str()), Some("t-d8"));
    // A typed host is applied as given.
    write("port = 19898\nhost = \"0.0.0.0\"\ntoken = \"t-d8\"\n");
    crate::gateway::setup::setup_step(&config(), true, true, &mut "\n127.0.0.1\n\ny\n\n".as_bytes(), &mut Vec::new(), None, "/w".into(), None, &|| "unused".into(), &|| {}).unwrap();
    assert_eq!(root().get("host").and_then(|v| v.as_str()), Some("127.0.0.1"));
}

/// A reader that runs `hook` as the `at`-th answer is read (another writer, mid-questions).
struct Hook<'a> { lines: std::io::Cursor<Vec<u8>>, at: usize, n: usize, hook: Option<Box<dyn FnOnce() + 'a>> }
impl std::io::Read for Hook<'_> { fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> { self.lines.read(b) } }
impl std::io::BufRead for Hook<'_> {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> { self.lines.fill_buf() }
    fn consume(&mut self, k: usize) { self.lines.consume(k) }
    fn read_line(&mut self, buf: &mut String) -> std::io::Result<usize> {
        self.n += 1;
        if self.n == self.at { if let Some(h) = self.hook.take() { h(); } }
        std::io::BufRead::read_line(&mut self.lines, buf)
    }
}

/// validator-2's two-wizard control (ruling 234-5 (1)): wizard A takes the existing socket by
/// Enter and pauses; wizard B types '-' and removes it; A then finishes with Enter: the socket B
/// cleared stays cleared (Kept leaves the file's state as it is, present or absent).
#[test]
fn a_kept_answer_never_puts_back_what_another_wizard_cleared() {
    write("port = 19900\nhost = \"127.0.0.1\"\ntoken = \"t-d10\"\ntmux_socket = \"/tmp/s-234\"\n");
    let b = || {
        crate::gateway::setup::setup_step(&config(), true, true, &mut "\n\n-\ny\n\n".as_bytes(), &mut Vec::new(), None, "/w".into(), None, &|| "unused".into(), &|| {}).unwrap();
        assert!(root().get("tmux_socket").is_none(), "B cleared it");
    };
    // A: port, host, socket (Enter on /tmp/s-234), keep token; B runs as A's TLS answer is read.
    let mut a = Hook { lines: std::io::Cursor::new(b"\n\n\ny\n\n".to_vec()), at: 5, n: 0, hook: Some(Box::new(b)) };
    crate::gateway::setup::setup_step(&config(), true, true, &mut a, &mut Vec::new(), None, "/w".into(), None, &|| "unused".into(), &|| {}).unwrap();
    assert!(root().get("tmux_socket").is_none(), "A's Enter did not put back the socket B cleared");
    assert_eq!(root().get("host").and_then(|v| v.as_str()), Some("127.0.0.1"));
}

/// validator-2's TLS control (ruling 234-6): wizard A presses Enter on the certificate and pauses
/// at the key; wizard B types '-' for the certificate and clears both; A presses Enter on the key
/// and finishes: both stay cleared.
#[test]
fn a_kept_tls_pair_never_puts_back_what_another_wizard_cleared() {
    let d = config().parent().unwrap().to_path_buf();
    std::fs::create_dir_all(d.join("tls-234")).unwrap();
    std::fs::write(d.join("tls-234/c.pem"), "x").unwrap();
    std::fs::write(d.join("tls-234/k.pem"), "x").unwrap();
    write("port = 19903\nhost = \"127.0.0.1\"\ntoken = \"t-d13\"\ntls_cert = \"tls-234/c.pem\"\ntls_key = \"tls-234/k.pem\"\n");
    let cwd = d.clone();
    let b = move || {
        crate::gateway::setup::setup_step(&config(), true, true, &mut "\n\n\ny\n-\n".as_bytes(), &mut Vec::new(), None, cwd, None, &|| "unused".into(), &|| {}).unwrap();
        assert!(root().get("tls_cert").is_none() && root().get("tls_key").is_none(), "B cleared both");
    };
    // A: port, host, socket, keep token, Enter on the certificate; B runs as A's key answer is read.
    let mut a = Hook { lines: std::io::Cursor::new(b"\n\n\ny\n\n\n".to_vec()), at: 6, n: 0, hook: Some(Box::new(b)) };
    crate::gateway::setup::setup_step(&config(), true, true, &mut a, &mut Vec::new(), None, d.clone(), None, &|| "unused".into(), &|| {}).unwrap();
    assert!(root().get("tls_cert").is_none() && root().get("tls_key").is_none(), "A's Enter did not put back the TLS B cleared");
    let _ = std::fs::remove_dir_all(d.join("tls-234"));
}

/// Ruling 234-5 (2), the named third change: Enter on every question leaves the file BYTE FOR BYTE
/// as it is, a relative or '~' socket path included (on 12612e9b Enter rewrote a relative
/// tmux_socket to an absolute path, measured by validator-2); a TYPED path is still made absolute.
#[test]
fn enter_leaves_a_kept_path_as_written() {
    let text = "# mine\nport = 19901\nhost = \"127.0.0.1\"\ntoken = \"t-d11\"\ntmux_socket = \"subdir/s.sock\"\n";
    write(text);
    crate::gateway::setup::setup_step(&config(), true, true, &mut "\n\n\ny\n\n".as_bytes(), &mut Vec::new(), None, "/w".into(), None, &|| "unused".into(), &|| {}).unwrap();
    assert_eq!(std::fs::read_to_string(config()).unwrap(), text, "byte for byte");
    write("port = 19902\nhost = \"127.0.0.1\"\ntoken = \"t-d12\"\ntmux_socket = \"~/old.sock\"\n");
    crate::gateway::setup::setup_step(&config(), true, true, &mut "\n\nrel/new.sock\ny\n\n".as_bytes(), &mut Vec::new(), None, "/w".into(), Some("/home/u".into()), &|| "unused".into(), &|| {}).unwrap();
    assert_eq!(root().get("tmux_socket").and_then(|v| v.as_str()), Some("/w/rel/new.sock"), "a typed path is made absolute");
}

/// Ruling 234-4 (7): `tmm setup --host` writes THROUGH a symlinked config.toml (before #234 it
/// replaced the link with a regular file); the link stays a link.
#[test]
fn setup_writes_through_a_symlinked_config() {
    let p = config();
    let real = p.parent().unwrap().join("real-234.toml");
    let _ = std::fs::remove_file(&p);
    std::fs::write(&real, "port = 19899\ntoken = \"t-d9\"\n").unwrap();
    std::os::unix::fs::symlink(&real, &p).unwrap();
    assert!(crate::gateway::setup::run_host("0.0.0.0", true).unwrap());
    assert!(std::fs::symlink_metadata(&p).unwrap().file_type().is_symlink(), "still a link");
    assert_eq!(std::fs::read_to_string(&real).unwrap(), "port = 19899\ntoken = \"t-d9\"\nhost = \"0.0.0.0\"\n");
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_file(&real);
}

/// Ruling 234-5 (3), THE COUNTED PIN: every file under src (but `*_tests.rs`) that names TeamMux's
/// OWN config path, with how many times, and what it does there. The token is the functions that
/// return our path and the two expressions that build it from our config directory, counted on
/// the raw text exactly as this grep counts them:
///
///   grep -o -E 'config_(file|path)\(\)|(config_dir|dirs_next)\(\)\.join\("config\.toml"\)' <file> | wc -l
///
/// The bare string "config.toml" is NOT the token: it also names other programs' files (the codex
/// and kimi backends' homes). A new reader or writer of our path changes a number and fails here
/// by name; the words are a declaration read in review. Writes go through the door only: its
/// `write_0600` is private (the half the compiler holds). Not counted: a path built from a
/// directory PARAMETER (`Config::peek_at(dir)`, which reads `dir/config.toml`).
const OUR_CONFIG_PATH: &[(&str, usize, &str)] = &[
    ("bin/tmm.rs", 1, "names it: the environment note"),
    ("bin/tmm/gateway_rotate.rs", 2, "names it: rotate-key's answer (moved out of tmm.rs) and rotate-token's (board #243)"),
    ("bin/tmm/gateway_status.rs", 1, "reads: does it parse (the keys line)"),
    ("config.rs", 16, "defines config_path and config_file (4); reads (6: the restore switch twice, the kiro engine, the agent cap, load, file_token); save_token's and set_token's paths for the door (2); harden_path_0600 (1); its own tests (3)"),
    ("gateway/setup.rs", 3, "names it in the wizard's title (1); the path the interactive setup and setup --host hand to the door (2)"),
    ("projects/restore_run.rs", 1, "its tests' ConfigFor (writes a test config)"),
    ("projects/rooms.rs", 1, "reads: the legacy team.db keys"),
    ("server/keys.rs", 4, "the door: first start, rotate-key, revoke --all's new K (#237); reads: the file's keys state"),
    ("server/mod.rs", 2, "names it in two startup lines"),
];

#[test]
fn every_file_that_names_our_config_path_is_counted() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let door = std::fs::read_to_string(root.join("config_door.rs")).unwrap();
    assert!(door.contains("\nfn write_0600(") && !door.contains("pub fn write_0600") && !door.contains("pub(crate) fn write_0600"), "write_0600 is private");
    let token = |t: &str| {
        let fns = t.matches("config_file()").count() + t.matches("config_path()").count();
        let built = t.matches("config_dir().join(\"config.toml\")").count() + t.matches("dirs_next().join(\"config.toml\")").count();
        fns + built
    };
    let mut found: Vec<(String, usize)> = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() { stack.push(p); continue; }
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            if !name.ends_with(".rs") || name.ends_with("_tests.rs") { continue; }
            let n = token(&std::fs::read_to_string(&p).unwrap());
            if n > 0 { found.push((p.strip_prefix(&root).unwrap().to_string_lossy().into_owned(), n)); }
        }
    }
    found.sort();
    let table: Vec<(String, usize)> = OUR_CONFIG_PATH.iter().map(|(f, n, _)| (f.to_string(), *n)).collect();
    assert_eq!(found, table, "a file that names TeamMux's config path is counted, and every count is the grep's");
}

/// Board #246, rulings 246-1 (1) and 246-2 (1): a GENERATED set of files (statements of every TOML kind in every
/// order, plain and dotted keys, multi-line strings, inline tables and arrays, comments and blank lines, tables
/// and arrays of tables after, a trailing comment, with and without a byte-order mark, LF and CRLF, with and
/// without a final newline, the empty file). For each: inserting a key gives the ORDER toml_edit's own assignment
/// gives (compared on the LF, mark-less, newline-terminated form, which toml_edit keeps verbatim) and keeps every
/// other byte; replacing each top-level value changes only that value's text; removing each takes only its own
/// lines. set_keys's own check runs on every one.
#[test]
fn the_generated_files_keep_their_bytes_and_toml_edits_placement() {
    let pieces = ["port = 1", "host = \"h\" # c", "a.b = 1", "x.y.z = \"s\"", "m = \"\"\"\nl1\nl2\n\"\"\"", "it = { a = 1, b = [1, 2] }", "arr = [\n  1,\n  2,\n]", "# c", "", "fl = nan # f",
        "odd = [+nan, -nan, inf, -inf, -0.0, 9223372036854775807, -9223372036854775808, [1.0, nan], 0x1F, 0o17, 0b101, 1_000, 1e3, 1E3, 'lit', \"esc\\tx\", '''ml lit''', \"\"\"ml basic\"\"\"]",
        "when = { o = 1979-05-27T07:32:00Z, l = 1979-05-27T07:32:00, d = 1979-05-27, t = 07:32:00, f = +inf }"];
    let tails = ["", "[t]\nk = 1\n", "# above\n[t]\nk = 1\n[[aot]]\nq = 1\n", "\n# trailing comment\n"];
    let mut seqs: Vec<Vec<&str>> = vec![vec![]];
    for _ in 0..3 {
        let longer: Vec<Vec<&str>> = seqs.iter().filter(|s| s.len() == seqs.last().unwrap().len()).flat_map(|s| pieces.iter().filter(|p| !s.contains(p)).map(move |p| [s.clone(), vec![*p]].concat())).collect();
        seqs.extend(longer);
    }
    let lf_form = |t: &str| { let t = t.trim_start_matches('\u{feff}').replace("\r\n", "\n"); if t.is_empty() || t.ends_with('\n') { t } else { t + "\n" } };
    let (mut files, mut inserts, mut replaces, mut removes) = (0, 0, 0, 0);
    for seq in &seqs {
        for tail in tails {
            let base = if seq.is_empty() { tail.to_string() } else { format!("{}\n{tail}", seq.join("\n")) };
            for (bom, crlf, unterminated) in (0..8).map(|i| (i & 1 == 1, i & 2 == 2, i & 4 == 4)) {
                let mut text = base.replace('\n', if crlf { "\r\n" } else { "\n" });
                if unterminated { while text.ends_with('\n') { text.pop(); if text.ends_with('\r') { text.pop(); } } }
                if bom { text.insert(0, '\u{feff}'); }
                let Ok(doc) = toml_edit::Document::parse(text.clone()) else { continue };
                files += 1;
                let what = format!("file {files}");
                // Insert: toml_edit's order, and nothing else changed.
                let out = set_keys(&text, &[("token", Some("T".into()))]).unwrap_or_else(|e| panic!("{what}: {e}"));
                let lf = lf_form(&text);
                let mut theirs: toml_edit::DocumentMut = lf.parse().unwrap();
                assert_eq!(theirs.to_string(), lf, "{what}: toml_edit keeps the LF form verbatim");
                theirs["token"] = toml_edit::value("T");
                assert_eq!(lf_form(&out), theirs.to_string(), "{what}: the order is toml_edit's");
                assert!(!bom || out.starts_with('\u{feff}'), "{what}: the mark stays first");
                let at = out.find("token = \"T\"").unwrap();
                let end = at + "token = \"T\"".len();
                let back = if out[end..].starts_with("\r\n") { format!("{}{}", &out[..at], &out[end + 2..]) }
                    else if out[end..].starts_with('\n') { format!("{}{}", &out[..at], &out[end + 1..]) }
                    else { let cut = if out[..at].ends_with("\r\n") { 2 } else { 1 }; out[..at - cut].to_string() };
                assert_eq!(back, text, "{what}: removing the inserted bytes gives the file back");
                inserts += 1;
                for (key, item) in doc.as_table().iter() {
                    let Some(v) = item.as_value() else { continue };
                    let span = v.span().unwrap();
                    // Replace: exactly the value's text.
                    let out = set_keys(&text, &[(key, Some("R".into()))]).unwrap_or_else(|e| panic!("{what} {key}: {e}"));
                    assert_eq!(out, format!("{}\"R\"{}", &text[..span.start], &text[span.end..]), "{what} {key}");
                    replaces += 1;
                    // Remove: one contiguous run of whole lines holding the key, nothing else.
                    let out = set_keys(&text, &[(key, None)]).unwrap_or_else(|e| panic!("{what} {key}: {e}"));
                    // The first differing byte, taken back to its line's start (the next line may begin like it).
                    let p = text.bytes().zip(out.bytes()).take_while(|(a, b)| a == b).count().min(span.start);
                    let p = text[..p].rfind('\n').map_or(if text.starts_with('\u{feff}') { 3 } else { 0 }, |i| i + 1);
                    let gone = &text[p..p + text.len() - out.len()];
                    assert_eq!(format!("{}{}", &text[..p], &text[p + gone.len()..]), out, "{what} {key}: one run removed");
                    assert!(p == 0 || text[..p].ends_with('\n') || &text[..p] == "\u{feff}", "{what} {key}: from a line's start");
                    assert!(gone.contains(key) && (gone.ends_with('\n') || p + gone.len() == text.len()), "{what} {key}: whole lines");
                    removes += 1;
                }
            }
        }
    }
    eprintln!("[set-keys-property] {files} files: {inserts} insertions, {replaces} replacements, {removes} removals");
    assert!(files > 40_000 && replaces > 40_000, "the set was generated ({files} files)");
}

/// Validator's #246 note 9 fixtures, as fixed cases: a dotted key after the last plain one, a file of dotted keys
/// only, a dotted key with a comment and a table after, a byte-order mark with a table (refused at 908d38b7).
#[test]
fn dotted_keys_and_a_mark_get_main_s_placement() {
    let host = |t: &str| set_keys(t, &[("host", Some("x".into()))]).unwrap();
    assert_eq!(host("port = 1\na.b = 2\n"), "port = 1\na.b = 2\nhost = \"x\"\n");
    assert_eq!(host("a.b = 2\n"), "a.b = 2\nhost = \"x\"\n");
    assert_eq!(host("a.b = 2\n# about t\n[t]\nk = 1\n"), "a.b = 2\nhost = \"x\"\n# about t\n[t]\nk = 1\n");
    assert_eq!(host("\u{feff}[t]\nk = 1\n"), "\u{feff}host = \"x\"\n[t]\nk = 1\n");
    assert_eq!(host("\u{feff}port = 1\r\n"), "\u{feff}port = 1\r\nhost = \"x\"\r\n");
    // Removing the first line of a marked file keeps the mark (found by the generated set).
    assert_eq!(set_keys("\u{feff}port = 1\n", &[("port", None)]).unwrap(), "\u{feff}");
}

/// Ruling 246-1 (1): a splice that lands wrong is refused by set_keys's own check (the test seam shifts a
/// replaced value's span by one byte), and the error names the key, never a value.
#[test]
fn a_splice_that_lands_wrong_is_refused() {
    super::SHIFT.with(|s| s.set(1));
    let e = set_keys("port = 1\nhost = \"hh\" # mine\n", &[("host", Some("secret-x".into()))]);
    super::SHIFT.with(|s| s.set(0));
    let e = e.unwrap_err();
    assert!(e.contains("nothing was written") && !e.contains("secret-x"), "{e}");
    // Validator #246 note 29's control: the asked value is the value already there, and the shifted splice lands
    // on ANOTHER key's equal-valued literal; the result parses to the same values, and is still refused.
    super::SHIFT.with(|s| s.set(12));
    let e = set_keys("host = 'x'\nhost2 = 'x'\n", &[("host", Some("x".into()))]);
    super::SHIFT.with(|s| s.set(0));
    assert!(e.as_ref().unwrap_err().contains("\"host"), "{e:?}");
}

/// Board #246: every byte but the change's own stays: a replaced value keeps its line; an inserted line keeps
/// the file's line endings and, removed again, gives the file back; a removed key takes only its own line.
#[test]
fn set_keys_changes_only_what_it_is_about() {
    let v = |s: &str| Some(toml_edit::Value::from(s));
    // Replace: the key's spelling, the spacing, an inline comment, CRLF, a last line with no newline.
    for (before, after) in [
        ("host   =   \"a\"   # mine\r\nport = 1\r\n", "host   =   \"b\"   # mine\r\nport = 1\r\n"),
        ("port = 1\n\thost\t=\t'a'\t", "port = 1\n\thost\t=\t\"b\"\t"),
    ] {
        assert_eq!(set_keys(before, &[("host", v("b"))]).unwrap(), after, "{before:?}");
    }
    assert_eq!(set_keys("port = 9899 # the usual\n", &[("port", Some(1i64.into()))]).unwrap(), "port = 1 # the usual\n");
    // Insert: CRLF stays CRLF; a last line with no newline keeps the file ending without one.
    // Each with the bytes it inserts: taking exactly those out again gives the file back.
    for (before, after, inserted) in [
        ("port = 1\r\n\r\n[mine]\r\nnote = \"keep\"\r\n", "port = 1\r\ntoken = \"t\"\r\n\r\n[mine]\r\nnote = \"keep\"\r\n", "token = \"t\"\r\n"),
        ("port = 1", "port = 1\ntoken = \"t\"", "\ntoken = \"t\""),
        ("port = 1\r\nhost = \"h\"", "port = 1\r\nhost = \"h\"\r\ntoken = \"t\"", "\r\ntoken = \"t\""),
        ("# lead\r\n[mine]\r\n", "token = \"t\"\r\n# lead\r\n[mine]\r\n", "token = \"t\"\r\n"),
    ] {
        assert_eq!(set_keys(before, &[("token", v("t"))]).unwrap(), after, "{before:?}");
        assert_eq!(after.replacen(inserted, "", 1), before, "removing the inserted bytes gives the file back: {before:?}");
    }
    // Remove: the key's own line, comments above and every other line kept.
    assert_eq!(set_keys("port = 1\r\n# my socket\r\ntmux_socket = \"/s\" # mine\r\nhost = \"h\"\r\n", &[("tmux_socket", None)]).unwrap(), "port = 1\r\n# my socket\r\nhost = \"h\"\r\n");
    assert_eq!(set_keys("port = 1\ntls_key = \"k\"", &[("tls_key", None)]).unwrap(), "port = 1\n");
    assert_eq!(set_keys("port = 1\n", &[("absent", None)]).unwrap(), "port = 1\n");
    // A table under the key's name is refused, nothing made of it.
    assert!(set_keys("[token]\nx = 1\n", &[("token", v("t"))]).is_err());
}

/// Board #246 (acceptance 2), a SECOND LOOK beside the door's signature: since ruling 246-1 (2) `edit` takes key
/// changes, never a text, so a writer that goes through the door can write nothing but key changes. This row
/// also fails, by file and line, when a production file (every .rs under src but `*_tests.rs`) outside
/// config_door.rs names a form that builds or assigns an editable TOML document; reading uses `toml::Table`.
/// NAMED LIMIT (ruling 246-2 (2), #234's words): a piece of code that writes the config path WITHOUT the door,
/// through a path it got from elsewhere (a raw write through an already resolved path), is caught by neither
/// this row nor #234's two guards (`write_0600` private to the door; the counted table of files that name our
/// config path): validator measured it on #246 note 9.
#[test]
fn no_writer_edits_config_toml_but_through_set_keys() {
    let forms = ["DocumentMut", "toml_edit::value(", "toml_edit::Document", "toml_edit::Item", "toml_edit::Table", "toml_edit::InlineTable", "as_table_mut(", "toml_edit::ArrayOfTables"];
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let (mut found, mut stack, mut files) = (Vec::new(), vec![root.clone()], 0);
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() { stack.push(p); continue; }
            let name = p.strip_prefix(&root).unwrap().to_string_lossy().into_owned();
            if !name.ends_with(".rs") || name.ends_with("_tests.rs") || name == "config_door.rs" { continue; }
            files += 1;
            for (n, line) in std::fs::read_to_string(&p).unwrap().lines().enumerate() {
                if let Some(f) = forms.iter().find(|f| line.contains(**f)) {
                    found.push(format!("{name}:{}: {f}", n + 1));
                }
            }
        }
    }
    assert!(files > 100, "the scan read the source tree ({files} files)");
    assert!(found.is_empty(), "config.toml is edited only through config_door::set_keys: {found:?}");
}

/// Board #246 (acceptance 1): every writer that REPLACES a value changes only that value's text. Each row runs
/// the product's writer on a file with an inline comment on the key, odd spacing, CRLF endings and a last line
/// with no newline, and compares the WHOLE file with a literal.
#[test]
fn every_replacing_writer_changes_only_the_values_text() {
    use crate::gateway::setup::{tests::{applied as apply, host_text as host_edit}, Answers, How, Hows};
    let before = "port   =   9899   # mine\r\nhost = \"0.0.0.0\" # lan\r\ntoken = \"t1\" # old\r\ntmux_socket = '/s1'\r\n\r\n# my tls\r\ntls_cert\t=\t\"/c1\"\r\ntls_key = \"/k1\"";
    let given = Answers { port: 1, host: "10.0.0.2".into(), tmux_socket: Some("/s2".into()), token: "t2".into(), tls: Some(("/c2".into(), "/k2".into())), how: Hows::default() };
    // tmm setup, every answer typed.
    assert_eq!(apply(before, &given).unwrap(), "port   =   1   # mine\r\nhost = \"10.0.0.2\" # lan\r\ntoken = \"t2\" # old\r\ntmux_socket = \"/s2\"\r\n\r\n# my tls\r\ntls_cert\t=\t\"/c2\"\r\ntls_key = \"/k2\"");
    // tmm setup, the socket and TLS cleared ('-'): only their own lines go, the comment above them stays.
    let cleared = Answers { tmux_socket: None, tls: None, ..given.clone() };
    assert_eq!(apply(before, &cleared).unwrap(), "port   =   1   # mine\r\nhost = \"10.0.0.2\" # lan\r\ntoken = \"t2\" # old\r\n\r\n# my tls\r\n");
    // Enter on every kept value: byte-identical.
    let kept = Answers { how: Hows { port: How::Kept, host: How::Kept, tmux_socket: How::Kept, token: How::Kept, tls: How::Kept }, ..given.clone() };
    assert_eq!(apply(before, &kept).unwrap(), before);
    // tmm setup --host --replace (validator's #243 note 25 measurement: the comment was lost).
    let (_, next) = host_edit(Some("port = 1\r\nhost\t=\t\"0.0.0.0\"\t# lan"), "127.0.0.1", true, &|| unreachable!()).unwrap();
    assert_eq!(next.unwrap(), "port = 1\r\nhost\t=\t\"127.0.0.1\"\t# lan");
    // tmm gateway rotate-key: S's value only; K and everything else byte for byte.
    let k = "aa".repeat(32);
    let text = format!("port = 1\r\nurl_signing_key = \"{k}\" # K\r\nnoise_static_key   = \"{}\"   # S, mine", "bb".repeat(32));
    write(&text);
    keys::rotate_static_at(&config(), &mut || [0x11; 32]).unwrap();
    assert_eq!(std::fs::read_to_string(config()).unwrap(), format!("port = 1\r\nurl_signing_key = \"{k}\" # K\r\nnoise_static_key   = \"{}\"   # S, mine", "11".repeat(32)));
    // tmm gateway rotate-token (#243's splice, now set_keys).
    write("port = 1\r\ntoken =  'old'  # mine");
    crate::config::set_token("new").unwrap();
    assert_eq!(std::fs::read_to_string(config()).unwrap(), "port = 1\r\ntoken =  \"new\"  # mine");
}

/// Board #246 (acceptance 4): every writer that INSERTS a key keeps every existing byte, the line endings
/// included: on a CRLF file and on a file whose last line has no newline, taking out exactly the inserted bytes
/// gives the original file back.
#[test]
fn every_inserting_writer_keeps_every_existing_byte() {
    use crate::gateway::setup::{tests::{applied as apply, host_text as host_edit}, Answers, How, Hows};
    let files = ["port = 19894\r\nhost = \"127.0.0.1\" # mine\r\n\r\n[mine]\r\nnote = \"keep\"\r\n", "port = 19894\nhost = \"127.0.0.1\" # mine"];
    // The inserted bytes: a line after `host`'s, ending as that line ends, or, at a file's unterminated end, a
    // line ending and then the line.
    let without = |after: &str, before: &str, keys: &[&str]| {
        let mut out = after.to_string();
        for k in keys {
            let at = out.find(&format!("{k} = ")).unwrap_or_else(|| panic!("{k} inserted"));
            let end = out[at..].find('\n').map_or(out.len(), |i| at + i + 1);
            let start = if end == out.len() && !out.ends_with('\n') { at - if before.contains("\r\n") { 2 } else { 1 } } else { at };
            out.replace_range(start..end, "");
        }
        out
    };
    for before in files {
        // The gateway's first start: its two keys.
        write(before);
        keys::load_or_create_at(&config(), &mut || [0x22; 32]).unwrap();
        let after = std::fs::read_to_string(config()).unwrap();
        assert_eq!(without(&after, before, &["url_signing_key", "noise_static_key"]), before, "the keys: {after:?}");
        assert_eq!(after.matches("\r\n").count() - before.matches("\r\n").count(), if before.contains("\r\n") { 2 } else { 0 }, "{after:?}");
        // The token a start generates (config::save_token, through Config::load_service).
        write(before);
        let token = crate::config::Config::load_service().token;
        let after = std::fs::read_to_string(config()).unwrap();
        assert!(after.contains(&format!("token = \"{token}\"")), "{after:?}");
        assert_eq!(without(&after, before, &["token"]), before, "the token: {after:?}");
        // rotate-key on a file with no K yet: S inserted and K inserted.
        write(before);
        keys::rotate_static_at(&config(), &mut || [0x33; 32]).unwrap();
        let after = std::fs::read_to_string(config()).unwrap();
        assert_eq!(without(&after, before, &["noise_static_key", "url_signing_key"]), before, "rotate-key: {after:?}");
        // tmm setup: a new token where the file has none (Default), a socket typed for a file without one.
        let a = Answers { port: 19894, host: "127.0.0.1".into(), tmux_socket: Some("/s".into()), token: "t".into(), tls: None,
            how: Hows { port: How::Kept, host: How::Kept, tmux_socket: How::Given, token: How::Default, tls: How::Kept } };
        let after = apply(before, &a).unwrap();
        assert_eq!(without(&after, before, &["token", "tmux_socket"]), before, "setup: {after:?}");
        // tmm setup --host on a file with no host.
        let no_host = before.replace("host = \"127.0.0.1\" # mine", "# no host");
        let (_, next) = host_edit(Some(&no_host), "0.0.0.0", true, &|| unreachable!()).unwrap();
        assert_eq!(without(&next.unwrap(), &no_host, &["host"]), no_host, "setup --host");
    }
    let _ = std::fs::remove_file(config());
}

/// Reviewer's P2 on #246: the splice is checked against what it was asked: a result that parses but changed
/// another key, dropped one, or set a different value is refused.
#[test]
fn a_result_that_changes_more_than_it_was_asked_is_refused() {
    let text = "port = 1\nhost = \"h\" # mine\n";
    let host = |v: &str| vec![("host", Some(toml_edit::Value::from(v)))];
    assert!(only_these_changed(text, &host("x"), "port = 1\nhost = \"x\" # mine\n").is_ok());
    for wrong in ["port = 2\nhost = \"x\"\n", "host = \"x\"\n", "port = 1\nhost = \"y\"\n", "port = 1\nhost = \"x\"\nextra = 1\n", "port = 1\n[t]\nhost = \"x\"\n"] {
        assert!(only_these_changed(text, &host("x"), wrong).unwrap_err().contains("nothing was written"), "{wrong:?}");
    }
    assert!(only_these_changed(text, &[("host", None)], "port = 1\n").is_ok());
    assert!(only_these_changed(text, &[("host", None)], "port = 1\nhost = \"h\"\n").is_err());
    // Ruling 246-3: values that are not equal to themselves, or equal while different, compare by their text.
    let odd = "port = 1\nx = nan\ny = -inf\nz = -0.0\nd = 1979-05-27T07:32:00Z\nn = 9223372036854775807\n";
    assert!(set_keys(odd, &[("token", Some("t".into()))]).is_ok(), "a file with nan stays editable");
    assert!(only_these_changed(odd, &[("token", Some("t".into()))], &format!("token = \"t\"\n{}", odd.replace("-0.0", "0.0"))).unwrap_err().contains("\"z\""));
    // Validator #246 note 29: an unasked value respelled with the same meaning is a change of its bytes, refused
    // (a hex integer, literal quoting, and both inside a table).
    for (before, after, key) in [("x = 0x10\n", "x = 16\n", "x"), ("x = 'a'\n", "x = \"a\"\n", "x"), ("[t]\nx = 0x10\ny = 'a'\n", "[t]\nx = 16\ny = 'a'\n", "t"), ("[t]\ny = 'a'\n", "[t]\ny = \"a\"\n", "t")] {
        let e = only_these_changed(&format!("port = 1\n{before}"), &[("port", Some(1i64.into()))], &format!("port = 1\n{after}")).unwrap_err();
        assert!(e.contains(&format!("{key:?}")) && e.contains("nothing was written"), "{before:?}: {e}");
    }
}

/// Ruling 246-4 (1): validator's #246 note 18 files through the REAL writers. A config holding a value nobody
/// asked to change that is not equal to itself (`nan`, alone or inside an array) stays editable: `tmm setup
/// --host --replace` writes, and a first start persists the token, K and S, and runs on the file's keys.
#[test]
fn a_file_holding_a_nan_stays_editable_by_every_writer() {
    for odd in ["measurement = nan\n", "series = [1.0, nan, 2.0]\n"] {
        write(&format!("port = 19897\nhost = \"127.0.0.1\"\n{odd}"));
        assert!(crate::gateway::setup::run_host("0.0.0.0", true).unwrap(), "{odd}");
        assert_eq!(std::fs::read_to_string(config()).unwrap(), format!("port = 19897\nhost = \"0.0.0.0\"\n{odd}"));
        // A first start: the token (Config::load_service's save_token) and the keys (keys::start_at).
        write(&format!("port = 19897\n{odd}"));
        let token = crate::config::Config::load_service().token;
        let (_, origin) = keys::start_at(&config(), &mut || [0x77; 32]);
        assert!(matches!(origin, keys::Origin::Created), "{odd}: the keys were written");
        let r = std::fs::read_to_string(config()).unwrap();
        assert_eq!(r, format!("port = 19897\n{odd}token = \"{token}\"\nurl_signing_key = \"{k}\"\nnoise_static_key = \"{k}\"\n", k = "77".repeat(32)));
        assert_eq!(keys::running_state().map(|s| s.word()), Some("file"), "{odd}");
    }
    let _ = std::fs::remove_file(config());
}
