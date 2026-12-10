//! Board #250 (rulings 250-1 (b), 250-3 (i), 250-4): tmm's device key file, through its public seam.
//! Keys are made at run time (NOLIT).
use super::*;
use std::os::unix::fs::PermissionsExt;

fn scratch(tag: &str) -> PathBuf {
    let d = crate::config::test_scratch(&format!("device-file-{tag}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn random32() -> [u8; 32] {
    use rand::RngCore;
    let mut k = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut k);
    k
}

fn held(address: &str, device: &str) -> Held {
    Held { address: address.into(), device: device.into(), device_private: random32(), gateway_public: random32() }
}

fn pair(cfg: &Path, address: &str, replace: bool, device: &str) -> Result<(Held, Option<String>), String> {
    let (mut a, old) = Attempt::begin(cfg, address, replace)?;
    let h = held(address, "");
    a.store_pending(&h)?;
    let h = Held { device: device.into(), ..h };
    assert!(a.install(&h)?, "durable");
    Ok((h, old))
}

fn names(cfg: &Path) -> Vec<String> {
    let mut n: Vec<String> = std::fs::read_dir(dir(cfg)).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    n.sort();
    n
}

const A: &str = "ws://192.168.1.5:9899";

#[test]
fn a_paired_address_reads_back_its_key_and_the_file_is_private() {
    let cfg = scratch("roundtrip");
    assert!(matches!(lookup(&cfg, A), Lookup::Absent), "no directory: absent");
    let (h, old) = pair(&cfg, A, false, "dev1").unwrap();
    assert_eq!(old, None);
    let Lookup::Key(got) = lookup(&cfg, A) else { panic!("the key is read back") };
    assert!((got.address.as_str(), got.device.as_str(), got.device_private, got.gateway_public) == (A, "dev1", h.device_private, h.gateway_public), "the key file does not read back what was installed (the keys are not shown)");
    assert_eq!(names(&cfg), ["192.168.1.5_9899.key", "192.168.1.5_9899.lock"], "no pending file is left");
    let mode = |p: PathBuf| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(dir(&cfg)), 0o700);
    assert_eq!(mode(dir(&cfg).join("192.168.1.5_9899.key")), 0o600);
    // The field names say what they hold, and the format is versioned.
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir(&cfg).join("192.168.1.5_9899.key")).unwrap()).unwrap();
    let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort();
    assert_eq!(keys, ["address", "device", "device_private_key", "format", "gateway_public_key"]);
    assert_eq!(v["format"], 1);
}

#[test]
fn the_name_is_the_host_and_port_so_another_scheme_or_spelling_of_that_host_refuses() {
    let cfg = scratch("spelling");
    pair(&cfg, A, false, "dev1").unwrap();
    for other in ["wss://192.168.1.5:9899", "ws://192.168.1.5:9899/ws"] {
        let Lookup::Refused(why) = lookup(&cfg, other) else { panic!("{other}: a present file for that host and port refuses") };
        assert!(why.contains(A) && why.contains(other), "{other}: the refusal does not name both addresses");
    }
    assert!(matches!(lookup(&cfg, "ws://192.168.1.5:9900"), Lookup::Absent), "another port is another gateway");
    // Upper case: the URL standard reads the host in lower case, so the file is found, and the
    // spelling (not the canonical one) is refused, never the token road.
    let cfg = scratch("upper");
    pair(&cfg, "ws://gw.example:9899", false, "dev1").unwrap();
    assert!(matches!(lookup(&cfg, "ws://gw.example:9899"), Lookup::Key(_)));
    assert!(matches!(lookup(&cfg, "ws://GW.Example:9899"), Lookup::Refused(_)), "upper case finds the file and refuses");
    // IPv6 literal.
    let cfg = scratch("v6");
    pair(&cfg, "ws://[fd00::5]:9899", false, "dev1").unwrap();
    assert_eq!(names(&cfg)[0], "v6-fd00..5_9899.key");
    assert!(matches!(lookup(&cfg, "ws://[fd00::5]:9899"), Lookup::Key(_)));
    assert!(matches!(lookup(&cfg, "ws://[fd00:0::5]:9899"), Lookup::Refused(_)), "another spelling of the same IPv6 address refuses");
}

#[test]
fn a_present_but_unusable_file_refuses_by_name() {
    let cfg = scratch("unusable");
    pair(&cfg, A, false, "dev1").unwrap();
    let file = dir(&cfg).join("192.168.1.5_9899.key");
    let good = std::fs::read_to_string(&file).unwrap();
    let mut v: serde_json::Value = serde_json::from_str(&good).unwrap();
    v["format"] = 2.into();
    let other_format = v.to_string();
    for (text, words) in [("{not json", "does not parse"), (other_format.as_str(), "has format 2"), ("{\"format\":1}", "no usable address")] {
        std::fs::write(&file, text).unwrap();
        let Lookup::Refused(why) = lookup(&cfg, A) else { panic!("{words}: refused") };
        assert!(why.contains(words) && why.contains("192.168.1.5_9899.key"), "{words}: the refusal does not name the file and its fault");
    }
    std::fs::write(&file, &good).unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    let Lookup::Refused(why) = lookup(&cfg, A) else { panic!("a readable-by-others file refuses") };
    assert!(why.contains("0600"), "a readable-by-others file's refusal does not say 0600");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
    // Root reads a 0000 file, so this shape is asserted only where it is unreadable.
    if std::fs::read(&file).is_err() {
        assert!(matches!(lookup(&cfg, A), Lookup::Refused(_)), "an unreadable file refuses");
    }
}

#[test]
fn one_lock_per_address_serialises_attempts_and_a_finished_pairing_needs_replace() {
    let cfg = scratch("lock");
    let (first, _) = Attempt::begin(&cfg, A, false).unwrap();
    let Err(why) = Attempt::begin(&cfg, A, false) else { panic!("a second attempt refuses while the first holds the lock") };
    assert!(why.contains("another tmm setup --pair") && why.contains(A), "the lock's refusal does not name the running attempt and the address");
    assert!(Attempt::begin(&cfg, A, true).is_err(), "--replace too");
    drop(first);
    assert_eq!(names(&cfg), ["192.168.1.5_9899.lock"], "a given-up attempt leaves no key and no pending file");
    pair(&cfg, A, false, "dev1").unwrap();
    let Err(why) = Attempt::begin(&cfg, A, false) else { panic!("a second no-replace attempt refuses on the existing key") };
    assert!(why.contains("--replace"), "the existing key's refusal does not name --replace");
    let (h2, old) = pair(&cfg, A, true, "dev2").unwrap();
    assert_eq!(old.as_deref(), Some("dev1"), "--replace names the old device");
    let Lookup::Key(got) = lookup(&cfg, A) else { panic!() };
    assert!((got.device.as_str(), got.device_private) == ("dev2", h2.device_private), "--replace did not install the new device and key (the keys are not shown)");
    assert!(Attempt::begin(&cfg, "ws://192.168.1.6:9899", true).err().unwrap().contains("holds no device key"));
}

#[test]
fn a_crashed_attempts_pending_file_is_never_read_and_is_removed_under_the_lock() {
    let cfg = scratch("stale");
    pair(&cfg, "ws://192.168.1.6:9899", false, "other").unwrap();
    // What a crashed attempt leaves: its pending file (the kernel freed its lock with the process).
    let (mut a, _) = Attempt::begin(&cfg, A, false).unwrap();
    a.store_pending(&held(A, "")).unwrap();
    let leftover = a.pending.take().unwrap();
    drop(a);
    assert!(names(&cfg).contains(&leftover));
    assert!(matches!(lookup(&cfg, A), Lookup::Absent), "a pending file is never read as a key");
    let (_b, _) = Attempt::begin(&cfg, A, false).unwrap();
    assert!(!names(&cfg).contains(&leftover), "the next run removed it under the lock");
    assert!(matches!(lookup(&cfg, "ws://192.168.1.6:9899"), Lookup::Key(_)), "another address's files are not touched");
}

#[test]
fn a_failed_install_leaves_no_pending_file_and_no_key() {
    let cfg = scratch("install-fails");
    let (mut a, _) = Attempt::begin(&cfg, A, false).unwrap();
    a.store_pending(&held(A, "")).unwrap();
    // The key's place is taken by a directory: the rename into it fails.
    std::fs::create_dir(dir(&cfg).join("192.168.1.5_9899.key")).unwrap();
    assert!(a.install(&held(A, "dev1")).is_err());
    assert!(!names(&cfg).iter().any(|n| n.contains(".pending-")), "the failed attempt's pending file is gone: {:?}", names(&cfg));
}

#[test]
fn a_failed_sync_after_the_rename_is_still_an_installed_key() {
    let cfg = scratch("sync-fails");
    let (mut a, _) = Attempt::begin(&cfg, A, false).unwrap();
    let h = held(A, "dev1");
    a.store_pending(&h).unwrap();
    a.fail_sync = true;
    assert!(matches!(a.install(&h), Ok(false)), "installed, not durable: never refused");
    let Lookup::Key(got) = lookup(&cfg, A) else { panic!("the installed key reads back") };
    assert!(got.device_private == h.device_private, "the same key");
    assert!(!names(&cfg).iter().any(|n| n.contains(".pending-")), "no pending file");
}

/// Leader's rule on #250 (the class closed by a rule): the product types that hold a device private key, a
/// pairing secret or a parsed pairing link implement neither Debug nor Display, so no panic, log or format
/// can show the value. Counted by name, both ways: a type that is gone or gains a derive or an impl fails here.
const HOLDS_A_SECRET: &[(&str, &str, &str)] = &[
    ("gateway/device_file.rs", "Held", "the device's private key"),
    ("gateway/probe.rs", "DeviceKey", "the device's private key"),
    ("gateway/link.rs", "PairingLink", "the pairing code"),
    ("server/devices.rs", "Minted", "the pairing code"),
    ("server/devices.rs", "Code", "the pairing PSK"),
];

#[test]
fn the_types_that_hold_a_secret_implement_neither_debug_nor_display() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut all = String::new();
    let mut stack = vec![root.clone()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() { stack.push(p) } else if p.extension().is_some_and(|x| x == "rs") { all.push_str(&std::fs::read_to_string(&p).unwrap()) }
        }
    }
    for (file, name, what) in HOLDS_A_SECRET {
        let src = std::fs::read_to_string(root.join(file)).unwrap();
        let lines: Vec<&str> = src.lines().collect();
        let at = lines.iter().position(|l| l.trim_start().trim_start_matches("pub(crate) ").trim_start_matches("pub ").starts_with(&format!("struct {name} ")));
        let Some(at) = at else { panic!("{file}: struct {name} ({what}) is not found: the table names a type that is gone") };
        let attrs = lines[..at].iter().rev().take_while(|l| { let t = l.trim_start(); t.starts_with("#[") || t.starts_with("///") });
        assert!(attrs.into_iter().all(|l| !(l.contains("derive") && l.contains("Debug"))), "{file}: {name} holds {what} and derives Debug");
        for t in ["Debug", "Display"] {
            assert!(!all.contains(&format!("{t} for {name} ")) && !all.contains(&format!("{t} for {name}{{")), "{name} holds {what} and implements {t}");
        }
    }
}
