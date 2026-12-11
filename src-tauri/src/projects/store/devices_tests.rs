//! The devices family's rows (board #237). The rotation rule is ONE generated table (ruling 237-1
//! (c)): every family state × every event, with the expected outcome and next family written as
//! literals from plan § 4's table, and the invariants asserted in every cell. Keys are made at run
//! time (the owner's NOLIT rule, 2026-12-10).
use super::*;

const T: i64 = 1_000_000_000;

fn key() -> [u8; 32] {
    use rand::RngCore;
    let mut k = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut k);
    k
}

struct Fam {
    s: Store,
    fp: [u8; 32],
    /// K0, K1, K2 (never stored unless an event stores it), Kx (never stored), Ke (device e's).
    k: [[u8; 32]; 5],
}

const LABELS: [&str; 5] = ["K0", "K1", "K2", "Kx", "Ke"];

/// One family state of device `d` (and a live device `e` beside it) at `T`.
fn state(name: &str) -> Fam {
    let s = Store::open_memory().unwrap();
    let fp = key();
    let k = [key(), key(), key(), key(), key()];
    s.enrol_device("e", "other", false, "pair", HOST, &k[4], &fp, T - 50).unwrap();
    s.enrol_device("d", "phone", false, "pair", HOST, &k[0], &fp, T - 50).unwrap();
    let ex = |q: &str| s.conn.execute_batch(q).unwrap();
    match name {
        "current" => {}
        "pending" => assert_eq!(s.device_announce("d", &k[0], &k[1], T - 40).unwrap(), AnnounceOutcome::Pending),
        "overlap" | "dead" => {
            s.device_announce("d", &k[0], &k[1], T - 40).unwrap();
            let used = if name == "overlap" { T - 10 } else { T - 100 };
            assert_eq!(s.device_login("d", &k[1], used).unwrap(), LoginOutcome::Ok { rotate: false });
        }
        "revoked" => {
            s.revoke_device("d", false, HOST, T - 30).unwrap();
        }
        "expired" => ex(&format!("UPDATE devices SET last_seen = {} WHERE id = 'd'", T - IDLE_SECS)),
        other => panic!("no state {other}"),
    }
    Fam { s, fp, k }
}

/// Device d's family as text: its state, then each stored key's label and state.
fn family(f: &Fam) -> String {
    let row = f.s.device("d").unwrap().unwrap();
    let mut out = vec![row.state(T).to_string()];
    for (i, label) in LABELS.iter().enumerate().take(4) {
        let st: Option<String> = f.s.conn.query_row("SELECT state FROM device_keys WHERE key = ?1 AND device = 'd'", params![&f.k[i][..]], |r| r.get(0)).optional().unwrap();
        if let Some(st) = st {
            out.push(format!("{label}:{st}"));
        }
    }
    out.join(" ")
}

/// Everything the gateway holds, for 'nothing changed'.
fn dump(s: &Store) -> String {
    let mut out = String::new();
    for q in ["SELECT * FROM devices ORDER BY id", "SELECT hex(key), device, state, announced_at, current_at, retired_at FROM device_keys ORDER BY 1", "SELECT * FROM device_notices ORDER BY id", "SELECT hex(static_fp) FROM gateway_identity"] {
        let mut st = s.conn.prepare(q).unwrap();
        let n = st.column_count();
        let rows = st.query_map([], |r| Ok((0..n).map(|i| format!("{:?}", r.get_ref(i).unwrap())).collect::<Vec<_>>().join("|"))).unwrap();
        for r in rows {
            out.push_str(&r.unwrap());
            out.push('\n');
        }
    }
    out
}

fn idx(label: &str) -> usize {
    LABELS.iter().position(|l| *l == label).unwrap()
}

/// Run `event` on `f`; its outcome as text.
fn run(f: &Fam, event: &str) -> String {
    let (verb, a) = event.split_once(' ').unwrap();
    match verb {
        "login" => match f.s.device_login("d", &f.k[idx(a)], T).unwrap() {
            LoginOutcome::Ok { .. } => "ok".into(),
            LoginOutcome::Reuse => "reuse".into(),
            LoginOutcome::Refused => "refused".into(),
        },
        "announce" => {
            let (session, new) = a.split_once('>').unwrap();
            match f.s.device_announce("d", &f.k[idx(session)], &f.k[idx(new)], T).unwrap() {
                AnnounceOutcome::Pending => "pending".into(),
                AnnounceOutcome::Reuse => "reuse".into(),
                AnnounceOutcome::Refused(_) => "refused".into(),
            }
        }
        "message1" => match f.s.device_role(&f.k[idx(a)], T).unwrap() {
            Some((row, role)) => format!("{}:{role:?}", row.id),
            None => "none".into(),
        },
        other => panic!("no event {other}"),
    }
}

/// state | event | outcome | family after ('=' : unchanged, byte for byte).
const TABLE: &[(&str, &str, &str, &str)] = &[
    ("current", "login K0", "ok", "live K0:current"),
    ("current", "login K1", "refused", "="),
    ("current", "login Kx", "refused", "="),
    ("current", "login Ke", "refused", "="),
    ("current", "announce K0>K1", "pending", "live K0:current K1:pending"),
    ("current", "announce K0>K2", "pending", "live K0:current K2:pending"),
    ("current", "announce K0>Ke", "refused", "="),
    ("current", "announce K1>K2", "refused", "="),
    ("current", "message1 K0", "d:Current", "="),
    ("pending", "login K0", "ok", "live K0:current K1:pending"),
    ("pending", "login K1", "ok", "live K0:dead K1:current"),
    ("pending", "login Kx", "refused", "="),
    ("pending", "login Ke", "refused", "="),
    ("pending", "announce K0>K1", "pending", "="),
    ("pending", "announce K0>K2", "reuse", "revoked K0:current K1:pending"),
    ("pending", "announce K0>Ke", "refused", "="),
    ("pending", "announce K1>K2", "refused", "="),
    ("pending", "message1 K1", "d:Pending", "="),
    ("overlap", "login K0", "ok", "live K0:dead K1:current"),
    ("overlap", "login K1", "ok", "live K0:dead K1:current"),
    ("overlap", "login Kx", "refused", "="),
    ("overlap", "login Ke", "refused", "="),
    ("overlap", "announce K0>K1", "refused", "="),
    ("overlap", "announce K0>K2", "refused", "="),
    ("overlap", "announce K0>Ke", "refused", "="),
    ("overlap", "announce K1>K2", "pending", "live K0:dead K1:current K2:pending"),
    ("overlap", "message1 K0", "d:Overlap", "="),
    ("dead", "login K0", "reuse", "revoked K0:dead K1:current"),
    ("dead", "login K1", "ok", "live K0:dead K1:current"),
    ("dead", "login Kx", "refused", "="),
    ("dead", "login Ke", "refused", "="),
    ("dead", "announce K0>K1", "refused", "="),
    ("dead", "announce K0>K2", "refused", "="),
    ("dead", "announce K0>Ke", "refused", "="),
    ("dead", "announce K1>K2", "pending", "live K0:dead K1:current K2:pending"),
    ("dead", "message1 K0", "d:Dead", "="),
    ("revoked", "login K0", "refused", "="),
    ("revoked", "login K1", "refused", "="),
    ("revoked", "login Kx", "refused", "="),
    ("revoked", "login Ke", "refused", "="),
    ("revoked", "announce K0>K1", "refused", "="),
    ("revoked", "announce K0>K2", "refused", "="),
    ("revoked", "announce K0>Ke", "refused", "="),
    ("revoked", "announce K1>K2", "refused", "="),
    ("revoked", "message1 K0", "d:Current", "="),
    ("expired", "login K0", "refused", "="),
    ("expired", "login K1", "refused", "="),
    ("expired", "login Kx", "refused", "="),
    ("expired", "login Ke", "refused", "="),
    ("expired", "announce K0>K1", "refused", "="),
    ("expired", "announce K0>K2", "refused", "="),
    ("expired", "announce K0>Ke", "refused", "="),
    ("expired", "announce K1>K2", "refused", "="),
    ("expired", "message1 K0", "d:Current", "="),
];

const STATES: [&str; 6] = ["current", "pending", "overlap", "dead", "revoked", "expired"];
const EVENTS: [&str; 8] = ["login K0", "login K1", "login Kx", "login Ke", "announce K0>K1", "announce K0>K2", "announce K0>Ke", "announce K1>K2"];

#[test]
fn the_rotation_rule_holds_in_every_cell_of_state_by_event() {
    // The table covers the whole product: every state with every event, and a message 1 in each.
    for st in STATES {
        for ev in EVENTS {
            assert!(TABLE.iter().any(|(s, e, ..)| *s == st && *e == ev), "no cell for {st} × {ev}");
        }
        assert!(TABLE.iter().any(|(s, e, ..)| *s == st && e.starts_with("message1")), "no message 1 for {st}");
    }
    for (st, ev, want, after) in TABLE {
        let f = state(st);
        let before = dump(&f.s);
        let was = f.s.device("d").unwrap().unwrap();
        let other = dump_device(&f.s, "e");
        let got = run(&f, ev);
        let cell = format!("{st} × {ev}");
        assert_eq!(got, *want, "{cell}: outcome");
        if *after == "=" {
            assert_eq!(dump(&f.s), before, "{cell}: nothing changes");
        } else {
            assert_eq!(family(&f), *after, "{cell}: family");
        }
        // Invariants, per cell.
        let now = f.s.device("d").unwrap().unwrap();
        if now.revoked_at.is_some() && was.revoked_at.is_none() {
            assert_eq!(got, "reuse", "{cell}: revoked only by a reuse");
            assert!(ev.starts_with("login") && *st == "dead" || ev.starts_with("announce") && *st == "pending", "{cell}: a reuse is a dead key past its overlap or a second successor");
            let n: Vec<_> = f.s.device_notices(10).unwrap().into_iter().filter(|n| n.kind == "reuse" && n.device.as_deref() == Some("d")).collect();
            assert_eq!(n.len(), 1, "{cell}: one reuse notice");
        }
        if now.state(T) == "live" {
            let cur: i64 = f.s.conn.query_row("SELECT COUNT(*) FROM device_keys WHERE device = 'd' AND state = 'current'", [], |r| r.get(0)).unwrap();
            assert_eq!(cur, 1, "{cell}: one current key");
        }
        if was.state(T) != "live" {
            assert_ne!(got, "ok", "{cell}: a revoked or expired device never logs in");
        }
        if ev.starts_with("message1") {
            assert_eq!(dump(&f.s), before, "{cell}: an unconfirmed message 1 changes nothing");
        }
        assert_eq!(dump_device(&f.s, "e"), other, "{cell}: the other device is untouched");
    }
}

fn dump_device(s: &Store, id: &str) -> String {
    format!("{:?}", s.device(id).unwrap())
}

#[test]
fn a_confirmed_login_moves_the_idle_clock_and_thirty_days_without_one_expires() {
    let f = state("current");
    assert_eq!(f.s.device_login("d", &f.k[0], T).unwrap(), LoginOutcome::Ok { rotate: false });
    assert_eq!(f.s.device("d").unwrap().unwrap().last_seen, T);
    assert_eq!(f.s.device("d").unwrap().unwrap().state(T + IDLE_SECS - 1), "live");
    assert_eq!(f.s.device_login("d", &f.k[0], T + IDLE_SECS).unwrap(), LoginOutcome::Refused, "expired at 30 days");
}

#[test]
fn rotation_is_offered_on_a_day_old_current_key_with_nothing_pending() {
    let f = state("current");
    assert_eq!(f.s.device_login("d", &f.k[0], T - 50 + ROTATE_SECS - 1).unwrap(), LoginOutcome::Ok { rotate: false });
    assert_eq!(f.s.device_login("d", &f.k[0], T - 50 + ROTATE_SECS).unwrap(), LoginOutcome::Ok { rotate: true });
    f.s.device_announce("d", &f.k[0], &f.k[1], T - 50 + ROTATE_SECS).unwrap();
    assert_eq!(f.s.device_login("d", &f.k[0], T - 50 + ROTATE_SECS + 1).unwrap(), LoginOutcome::Ok { rotate: false }, "a successor is pending");
}

#[test]
fn the_overlap_ends_sixty_seconds_after_the_successors_first_use() {
    let f = state("pending");
    f.s.device_login("d", &f.k[1], T).unwrap();
    assert_eq!(f.s.device_login("d", &f.k[0], T + OVERLAP_SECS - 1).unwrap(), LoginOutcome::Ok { rotate: false });
    assert_eq!(f.s.device_login("d", &f.k[0], T + OVERLAP_SECS).unwrap(), LoginOutcome::Reuse);
}

#[test]
fn a_changed_static_key_stops_enrolment_while_a_live_device_holds_the_old_one() {
    let f = state("current");
    let other = key();
    assert!(!f.s.check_static_fp(&f.fp, T).unwrap());
    assert!(f.s.check_static_fp(&other, T).unwrap());
    assert!(f.s.check_static_fp(&other, T + 1).unwrap(), "still blocked");
    let told = f.s.device_notices(10).unwrap().into_iter().filter(|n| n.kind == "key_changed").count();
    assert_eq!(told, 1, "told once while it stands");
    let err = f.s.enrol_device("n", "new", false, "pair", HOST, &key(), &other, T).unwrap_err();
    assert!(err.contains("static key"), "{err}");
    // revoke --all records the running key, and pairing resumes.
    assert_eq!(f.s.revoke_all_devices(HOST, &other, T).unwrap(), ["d", "e"]);
    f.s.enrol_device("n", "new", false, "pair", HOST, &key(), &other, T).unwrap();
}

#[test]
fn a_known_key_is_never_enrolled_twice() {
    let f = state("current");
    let err = f.s.enrol_device("n", "copy", false, "pair", HOST, &f.k[0], &f.fp, T).unwrap_err();
    assert!(err.contains("already known"), "{err}");
    assert!(f.s.device("n").unwrap().is_none());
}

#[test]
fn revoke_with_admitted_follows_the_lineage_and_refuses_twice() {
    let s = Store::open_memory().unwrap();
    let fp = key();
    s.enrol_device("a", "admin", true, "pair", HOST, &key(), &fp, T).unwrap();
    s.enrol_device("b", "by a", false, "pair", "a", &key(), &fp, T).unwrap();
    s.enrol_device("c", "by b", false, "pair", "b", &key(), &fp, T).unwrap();
    s.enrol_device("z", "host's", false, "pair", HOST, &key(), &fp, T).unwrap();
    assert_eq!(s.revoke_device("a", true, HOST, T).unwrap(), ["a", "b", "c"]);
    assert!(s.device("z").unwrap().unwrap().revoked_at.is_none());
    assert_eq!(s.device("b").unwrap().unwrap().revoked_why.as_deref(), Some("admitter"));
    assert!(s.revoke_device("a", false, HOST, T).unwrap_err().contains("already revoked"));
    assert!(s.revoke_device("nope", false, HOST, T).unwrap_err().contains("no device nope"));
}

#[test]
fn a_device_never_dismisses_a_notice_about_itself() {
    let s = Store::open_memory().unwrap();
    let fp = key();
    s.enrol_device("a", "admin", true, "pair", HOST, &key(), &fp, T).unwrap();
    s.enrol_device("b", "new", false, "pair", "a", &key(), &fp, T).unwrap();
    let top = s.device_notices(10).unwrap()[0].id;
    assert_eq!(s.dismiss_device_notices(top, "b", T).unwrap(), 1, "only the notice about a");
    let left: Vec<_> = s.device_notices(10).unwrap().into_iter().filter(|n| n.dismissed_at.is_none()).collect();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].device.as_deref(), Some("b"));
    assert_eq!(s.dismiss_device_notices(top, HOST, T).unwrap(), 1);
    assert!(s.device_notices(10).unwrap().iter().all(|n| n.dismissed_by.is_some()), "the record stays, with its dismissal");
}

/// Board #237 (ruling 237-1 (e)): a v44 database with rows migrates to v45 inside the ladder
/// (foreign keys off, non-negotiable 9), keeps its rows, and the new tables work.
#[test]
fn a_v44_database_migrates_to_the_devices_tables() {
    let s = Store::open_memory().unwrap();
    s.insert_project(&super::super::test_support::project("p")).unwrap();
    s.hub_append("proj:p", "m1", 1, "human", "[]", "msg", "hello").unwrap();
    s.conn
        .execute_batch("DROP TABLE device_notices; DROP TABLE gateway_identity; DROP TABLE device_keys; DROP TABLE devices; PRAGMA user_version = 44;")
        .unwrap();
    let s = Store::init(s.conn).unwrap();
    let v: i64 = s.conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
    assert_eq!(v, super::schema::SCHEMA_VERSION, "migrated to the current version");
    assert!(s.project("p").unwrap().is_some(), "existing rows kept");
    let n: i64 = s.conn.query_row("SELECT COUNT(*) FROM hub_msgs WHERE room = 'proj:p'", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1, "the room kept");
    s.enrol_device("d", "phone", false, "pair", HOST, &key(), &key(), T).unwrap();
    assert_eq!(s.devices().unwrap().len(), 1);
}
