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
    let e = edit(&config(), |_| Ok(((), Some("port = \"not a number\"\n".to_string())))).unwrap_err();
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
    ("server/keys.rs", 3, "the door: first start, rotate-key; reads: the file's keys state"),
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
