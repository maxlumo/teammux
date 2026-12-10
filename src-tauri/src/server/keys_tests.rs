//! Board #234 (plan § 4 "Keys", rulings 218-3, 234-1): the gateway's keys in config.toml.
use super::*;
use std::path::{Path, PathBuf};

fn dir(tag: &str) -> PathBuf {
    let d = crate::config::test_scratch(&format!("tmm-234-{tag}"));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A fixed key maker: 0x11…, then 0x22…, … so a row can name what it wrote.
fn maker() -> impl FnMut() -> [u8; 32] {
    let mut n = 0u8;
    move || { n += 0x11; [n; 32] }
}

fn mode(p: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).unwrap().permissions().mode() & 0o777
}

/// The hex text `maker()`'s first two keys are written as: K = 32 × 0x11, S = 32 × 0x22, made from
/// their byte (board #251: no long literal in a test).
fn k1() -> String { "11".repeat(32) }
fn s2() -> String { "22".repeat(32) }

/// A first start with no config.toml: exactly the two keys, 0600; the next start reads them.
#[test]
fn a_first_start_writes_the_two_keys_and_the_next_reads_them() {
    let (k1, s2) = (k1(), s2());
    let p = dir("fresh").join("config.toml");
    let (keys, how) = load_or_create_at(&p, &mut maker()).unwrap();
    assert!(matches!(how, Origin::Created));
    assert_eq!(std::fs::read_to_string(&p).unwrap(), format!("url_signing_key = \"{k1}\"\nnoise_static_key = \"{s2}\"\n"));
    assert_eq!(mode(&p), 0o600);
    assert_eq!(keys.url, [0x11; 32]);
    assert_eq!(keys.noise, [0x22; 32]);
    let (again, how) = load_or_create_at(&p, &mut || panic!("no key is made when both are there")).unwrap();
    assert!(matches!(how, Origin::File));
    assert_eq!((again.url, again.noise), ([0x11; 32], [0x22; 32]));
    assert!(persisted_at(&p));
}

/// A person's file (comments, odd spacing, a trailing table): the two keys are inserted as
/// TOP-LEVEL keys before the table, and every other byte is as it was (ruling 234-1 (3)).
#[test]
fn a_persons_file_gains_the_two_keys_and_nothing_else() {
    let (k1, s2) = (k1(), s2());
    let p = dir("person").join("config.toml");
    let before = "# my gateway\nport   = 9899 # the usual\nhost = \"0.0.0.0\"\ntoken = \"t-1\"\n\n# a table of my own\n[extra]\nnote = \"keep me\"\n";
    std::fs::write(&p, before).unwrap();
    load_or_create_at(&p, &mut maker()).unwrap();
    let after = std::fs::read_to_string(&p).unwrap();
    let expected = format!("# my gateway\nport   = 9899 # the usual\nhost = \"0.0.0.0\"\ntoken = \"t-1\"\nurl_signing_key = \"{k1}\"\nnoise_static_key = \"{s2}\"\n\n# a table of my own\n[extra]\nnote = \"keep me\"\n");
    assert_eq!(after, expected);
    let root: toml::Table = after.parse().unwrap();
    assert_eq!(root.get("url_signing_key").and_then(|v| v.as_str()), Some(k1.as_str()), "top-level, not inside [extra]");
    assert_eq!(root.get("noise_static_key").and_then(|v| v.as_str()), Some(s2.as_str()));
    assert_eq!(crate::config::validate_file(&after), Ok(()));
}

/// One key already there (a person's): kept; only the other is made.
#[test]
fn only_the_missing_key_is_made() {
    let k1 = k1();
    let p = dir("half").join("config.toml");
    std::fs::write(&p, format!("noise_static_key = \"{}\"\n", "ab".repeat(32))).unwrap();
    let (keys, _) = load_or_create_at(&p, &mut maker()).unwrap();
    assert_eq!(keys.noise, [0xab; 32]);
    assert_eq!(keys.url, [0x11; 32]);
    assert_eq!(std::fs::read_to_string(&p).unwrap(), format!("noise_static_key = \"{}\"\nurl_signing_key = \"{k1}\"\n", "ab".repeat(32)));
}

/// A symlinked config.toml is written through its link: the link stays a link.
#[test]
fn a_symlinked_config_keeps_its_link() {
    let (k1, s2) = (k1(), s2());
    let d = dir("link");
    let real = d.join("real.toml");
    std::fs::write(&real, "port = 1\n").unwrap();
    let p = d.join("config.toml");
    std::os::unix::fs::symlink(&real, &p).unwrap();
    load_or_create_at(&p, &mut maker()).unwrap();
    assert!(std::fs::symlink_metadata(&p).unwrap().file_type().is_symlink(), "still a link");
    assert_eq!(std::fs::read_to_string(&real).unwrap(), format!("port = 1\nurl_signing_key = \"{k1}\"\nnoise_static_key = \"{s2}\"\n"));
    assert!(persisted_at(&p));
}

/// A file that does not parse, or a malformed key: nothing is written, the reason names the file
/// and never quotes it; not persisted (ruling 234-1 (1)).
#[test]
fn a_file_that_cannot_hold_the_keys_is_never_written() {
    for (tag, text) in [
        ("torn", "token = \"SENTINEL-SECRET\nport = 1\n".to_string()),
        ("schema", "port = \"not a number\"\ntoken = \"SENTINEL-SECRET\"\n".to_string()),
        ("short", format!("url_signing_key = \"{}\"\ntoken = \"SENTINEL-SECRET\"\n", "ab".repeat(8))),
        ("nothex", format!("url_signing_key = \"{}\"\n", "zz".repeat(32))),
    ] {
        let p = dir(tag).join("config.toml");
        std::fs::write(&p, &text).unwrap();
        let why = load_or_create_at(&p, &mut maker()).err().unwrap_or_else(|| panic!("{tag}: refused"));
        assert!(why.contains("was not written") && !why.contains("SENTINEL"), "{tag}: {why}");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), text, "{tag}: unchanged");
        assert!(!persisted_at(&p), "{tag}");
        assert!(rotate_static_at(&p, &mut maker()).is_err() || tag == "short" || tag == "nothex", "{tag}: rotate refuses a file that does not parse");
    }
}

/// Two starts racing on a fresh file end with the SAME keys: the second takes the lock after the
/// first wrote, re-reads, and adopts them.
#[test]
fn two_racing_starts_end_with_the_same_keys() {
    let p = dir("race").join("config.toml");
    let a = { let p = p.clone(); std::thread::spawn(move || { let (k, _) = load_or_create_at(&p, &mut || [0xaa; 32]).unwrap(); (k.url, k.noise) }) };
    let b = { let p = p.clone(); std::thread::spawn(move || { let (k, _) = load_or_create_at(&p, &mut || [0xbb; 32]).unwrap(); (k.url, k.noise) }) };
    let (a, b) = (a.join().unwrap(), b.join().unwrap());
    assert_eq!(a, b);
    let (k, _) = load_or_create_at(&p, &mut || panic!("made")).unwrap();
    assert_eq!((k.url, k.noise), a);
}

/// `rotate-key`: a new S, K and every other byte kept.
#[test]
fn rotate_key_replaces_s_only() {
    let k1 = k1();
    let p = dir("rotate").join("config.toml");
    std::fs::write(&p, "# mine\nport = 2\n").unwrap();
    load_or_create_at(&p, &mut maker()).unwrap();
    rotate_static_at(&p, &mut || [0x77; 32]).unwrap();
    assert_eq!(std::fs::read_to_string(&p).unwrap(), format!("# mine\nport = 2\nurl_signing_key = \"{k1}\"\nnoise_static_key = \"{}\"\n", "77".repeat(32)));
    assert_eq!(mode(&p), 0o600);
}

/// HMAC-SHA256 written out from RFC 2104 § 2 over sha2's digest alone: an implementation independent
/// of the `hmac` crate the product uses (board #251: the expectation is made at run time, never by the
/// function under test). A key of at most 64 bytes is zero-padded to the block.
fn rfc2104_hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    assert!(key.len() <= 64);
    let mut k = [0u8; 64];
    k[..key.len()].copy_from_slice(key);
    let inner = Sha256::new().chain_update(k.map(|b| b ^ 0x36)).chain_update(msg).finalize();
    Sha256::new().chain_update(k.map(|b| b ^ 0x5c)).chain_update(inner).finalize().into()
}

/// The door subkeys: HMAC-SHA256(K, label), each door its own label, for K = 32 × 0x01; the labels as
/// the contract names them (websocket-rpc.md § The door keys).
#[test]
fn each_door_has_its_own_labelled_subkey() {
    let d = DoorKeys::from_key(&[1; 32]);
    assert_eq!(d.dl, rfc2104_hmac_sha256(&[1; 32], b"tmm-dl-v1"));
    assert_eq!(d.upload, rfc2104_hmac_sha256(&[1; 32], b"tmm-upload-v1"));
    assert_eq!(d.scope, rfc2104_hmac_sha256(&[1; 32], b"tmm-dl-scope-v1"));
    // The written-out HMAC itself, against RFC 4231's test case 2 (key "Jefe"), its output's first bytes.
    assert_eq!(rfc2104_hmac_sha256(b"Jefe", b"what do ya want for nothing?")[..4], [0x5b, 0xdc, 0xc1, 0x46]);
    let keys = ServerKeys { url: [1; 32], noise: [2; 32] }.doors();
    assert_eq!((keys.dl, keys.upload, keys.scope), (d.dl, d.upload, d.scope));
}

/// THE SENTINEL ROW (ruling 218-3): the keys are never returned, shown or logged, and no
/// environment variable is read for them. Source facts, each a way a key could leave: the key
/// types derive nothing (no Debug, Clone, Serialize); this file reads no environment; the two
/// key names and the private fields are read nowhere else in src; nothing formats a key.
#[test]
fn the_keys_are_never_shown() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let own = std::fs::read_to_string(root.join("server/keys.rs")).unwrap();
    let code: String = own.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
    for ty in ["ServerKeys", "DoorKeys"] {
        let lines: Vec<&str> = own.lines().collect();
        let at = lines.iter().position(|l| l.starts_with(&format!("pub struct {ty} "))).expect(ty);
        let attrs = lines[..at].iter().rev().take_while(|l| l.starts_with("///") || l.starts_with("#[")).any(|l| l.starts_with("#["));
        assert!(!attrs, "{ty} has no attribute: no derive");
        for t in ["Debug", "Clone", "Serialize", "Display"] {
            assert!(!code.contains(&format!("{t} for {ty}")), "no {t} for {ty}");
        }
    }
    assert!(!code.contains("std::env") && !code.contains("env!(") && !code.contains("var("), "no environment read");
    for m in ["println!", "eprintln!", "print!", "log::", "tracing::", "{:?}", "dbg!"] {
        assert!(!code.contains(m), "keys.rs formats nothing: {m}");
    }
    let mut stack = vec![root.clone()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() { stack.push(p); continue; }
            if p.extension().and_then(|x| x.to_str()) != Some("rs") || p.ends_with("server/keys.rs") || p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.ends_with("_tests.rs")) { continue; }
            let t = std::fs::read_to_string(&p).unwrap();
            for name in ["url_signing_key", "noise_static_key", "noise_private("] {
                assert!(!t.contains(name), "{} names {name}: only server/keys.rs reads the keys", p.display());
            }
        }
    }
}

/// `get_config_json` (the desktop app's auto-fill) never carries a key: with sentinel keys in
/// the process's config.toml, their hex is in none of its values.
#[test]
fn the_config_json_carries_no_key() {
    let p = crate::config::config_file();
    let before = std::fs::read_to_string(&p).ok();
    let sentinel_k = "5e".repeat(32);
    let sentinel_s = "5f".repeat(32);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, format!("token = \"t-234\"\nurl_signing_key = \"{sentinel_k}\"\nnoise_static_key = \"{sentinel_s}\"\n")).unwrap();
    let json = crate::config::get_config_json().to_string();
    match before { Some(t) => std::fs::write(&p, t).unwrap(), None => { let _ = std::fs::remove_file(&p); } }
    assert!(json.contains("t-234"), "the row read this file: {json}");
    assert!(!json.contains(&sentinel_k) && !json.contains(&sentinel_s), "{json}");
}

/// Ruling 234-2 (1): the keys' state is the RUNNING gateway's fact. validator-2's control (note
/// 13): a start on keys of its own stays `this_start` after the file is repaired on disk; a
/// `rotate-key` before the restart reads `changed`; keys remade by another start read `changed`;
/// `persisted()` is "the state is file".
#[test]
fn the_keys_state_is_what_this_process_runs_on() {
    let (k1, s2) = (k1(), s2());
    let p = dir("running").join("config.toml");
    std::fs::write(&p, "url_signing_key = \"short\"\n").unwrap();
    let (_k, how) = start_at(&p, &mut maker());
    assert!(matches!(how, Origin::Memory(_)));
    assert!(running_state() == Some(State::ThisStart));
    std::fs::write(&p, format!("url_signing_key = \"{k1}\"\nnoise_static_key = \"{s2}\"\n")).unwrap();
    assert!(running_state() == Some(State::ThisStart), "a repair on disk changes nothing this process runs on");
    assert!(!persisted());
    // A start on the file's keys.
    start_at(&p, &mut || panic!("no key is made"));
    assert!(running_state() == Some(State::File));
    assert!(persisted());
    rotate_static_at(&p, &mut || [0x77; 32]).unwrap();
    assert!(running_state() == Some(State::Changed), "a rotate-key before the restart");
    assert!(!persisted());
    start_at(&p, &mut || panic!("no key is made"));
    assert!(running_state() == Some(State::File), "the restart applies it");
    std::fs::write(&p, "").unwrap();
    load_or_create_at(&p, &mut || [0x99; 32]).unwrap();
    assert!(running_state() == Some(State::Changed), "keys remade by another start");
    std::fs::write(&p, "port = \"torn").unwrap();
    assert!(running_state() == Some(State::Changed), "a file that no longer holds them");
    assert_eq!([State::File.word(), State::ThisStart.word(), State::Changed.word()], ["file", "this_start", "changed"]);
}

/// The sentinel, for the state (ruling 234-2 (1)): the login answers carry the state's WORD and
/// nothing else about the keys; the fingerprint never leaves keys.rs.
#[test]
fn the_login_answers_carry_only_the_keys_word() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let conn = std::fs::read_to_string(root.join("server/connection.rs")).unwrap();
    let uses: Vec<&str> = conn.match_indices("keys::").map(|(i, _)| &conn[i..i + 48.min(conn.len() - i)]).filter(|u| !u.starts_with("keys::DoorKeys") && !u.starts_with("keys::test_doors")).collect();
    assert_eq!(uses.len(), 1, "one reader, keys_word, beside the door keys' type: {uses:?}");
    assert!(uses[0].starts_with("keys::running_state().map(|s| s.word())"), "{}", uses[0]);
    // The token road's two answers (E2E and plain) and the device road's (board #236).
    assert_eq!(conn.matches("\"keys\":keys_word().await").count() + conn.matches("\"keys\": keys_word().await").count(), 3, "the three login answers");
    let own = std::fs::read_to_string(root.join("server/keys.rs")).unwrap();
    assert!(!own.contains("pub fn fingerprint") && !own.contains("pub(crate) fn fingerprint") && !own.contains("pub held"), "the fingerprint is private");
}

/// validator-2's control (ruling 234-4 (2)): a config.toml symlink retargeted to ANOTHER valid file
/// with other keys reads `changed`: the state compares with the file the configured path resolves
/// to now, never a path pinned at start.
#[test]
fn a_retargeted_config_link_reads_changed() {
    let (k1, s2) = (k1(), s2());
    let d = dir("retarget");
    let (a, b, p) = (d.join("a.toml"), d.join("b.toml"), d.join("config.toml"));
    std::fs::write(&a, format!("url_signing_key = \"{k1}\"\nnoise_static_key = \"{s2}\"\n")).unwrap();
    std::fs::write(&b, format!("url_signing_key = \"{}\"\nnoise_static_key = \"{}\"\n", "ab".repeat(32), "cd".repeat(32))).unwrap();
    std::os::unix::fs::symlink(&a, &p).unwrap();
    start_at(&p, &mut || panic!("no key is made"));
    assert!(running_state() == Some(State::File));
    std::fs::remove_file(&p).unwrap();
    std::os::unix::fs::symlink(&b, &p).unwrap();
    assert!(running_state() == Some(State::Changed), "another file now");
    std::fs::remove_file(&p).unwrap();
    std::os::unix::fs::symlink(&a, &p).unwrap();
    assert!(running_state() == Some(State::File), "back to the file it runs on");
}
