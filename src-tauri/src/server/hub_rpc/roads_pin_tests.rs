//! Board #261 (rulings 261-1, 261-3): a posted message and its deliveries are recorded in ONE transaction on road
//! (1), `hub_post` (and `tmm send`, which posts through it): `posted::post`. Every OTHER road that records a room
//! message first and reaches a delivery door after it can lose its line in a stop between the two; #267 brings them
//! through the same function. This row COUNTS them, so a new road, or one moved, is a diff: over every production
//! `.rs` file under `src/` (test files and standard test modules left out, by `spawn_pin_tests::production`, which
//! fails closed), each call or definition of a message-bearing delivery door is counted per file, and `TABLE` names
//! what each is. The words are a declaration read in review; the counts are the check.
//!
//! The doors: `deliver_mentions`, `deliver_to`, `deliver_stored`, `deliver_routed_with` (the routed loop of a
//! message already recorded), `post_final_with` (the final reply's return, #193's own edge, road 6) and
//! `posted::post` (road 1). NOT counted, named: the message-less typed lines, which keep `type_now` (ruling 261-2
//! (B): the undelivered, unconfirmed and may-be-lost notices, the offline notice to a sender, the board's change and
//! note notices, the move and team notices, the stall nudge, a spawn's typed brief, all through
//! `deliver_chat_line` / `deliver` / `deliver_if`); the record-only posts (a status or hook-sourced post, a
//! `/command`'s receipt row of #264, every `[tmm] …` lifecycle line, the queue's own report lines, the offline
//! report's room line).
use std::collections::BTreeMap;
use std::path::Path;

/// (file from src/, door, count, what they are).
const TABLE: &[(&str, &str, usize, &str)] = &[
    ("server/hub_rpc/post.rs", "posted::post", 1, "ROAD 1: hub_post, and tmm send through it: the message, its request and its held rows in one transaction"),
    ("server/hub_rpc.rs", "deliver_stored", 1, "ROAD 2: post_and_deliver_routed (board note --notify through post_and_deliver_found): rooms::post_routed, then deliver_stored"),
    ("server/hub_rpc.rs", "deliver_mentions", 3, "ROAD 3: deliver_issued (the board hand-off's brief, after board_handoff_issue); ROAD 5: fire_wake (after wakes::fire_stored); 1 the definition"),
    ("server/hub_rpc.rs", "deliver_to", 3, "ROAD 4: the ask's answer and its dismissal (asks::close_by_person records the closing message, then this), 2 call sites; 1 the definition"),
    ("server/hub_rpc.rs", "deliver_routed_with", 2, "plumbing: deliver_mentions_with's and deliver_to's own call of the routed loop"),
    ("server/hub_rpc/routed.rs", "deliver_routed_with", 2, "1 the definition, 1 deliver_stored's confirmed route"),
    ("server/hub_rpc/routed.rs", "deliver_stored", 1, "the definition"),
    ("server/hub_rpc/routed.rs", "deliver_mentions", 1, "plumbing: deliver_stored's unconfirmed route"),
    ("server/mod.rs", "post_final_with", 3, "ROAD 6: the final reply's return (post_final: post_routed or post_routed_discharging, then the typed return), 1 call site; 1 the definition; 1 post_final_for_test (a cfg(test) helper outside the standard test module)"),
];

const DOORS: [&str; 6] = ["posted::post", "deliver_stored", "deliver_mentions", "deliver_to", "deliver_routed_with", "post_final_with"];

/// The roads that record a message and then type it OUTSIDE `posted::post`, by their number in TABLE's words: #267's.
const ROADS_OUTSIDE: [&str; 5] = ["ROAD 2", "ROAD 3", "ROAD 4", "ROAD 5", "ROAD 6"];

/// Occurrences of `door(` in `text`, the door not preceded by an identifier character (so `deliver_mentions_with(`
/// is not `deliver_mentions(`). A path or a method call of the same name counts: the count fails closed.
fn count(text: &str, door: &str) -> usize {
    let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    let call = format!("{door}(");
    text.match_indices(&call).filter(|(at, _)| !word(text[..*at].chars().next_back())).count()
}

fn scan(dir: &Path, root: &Path, out: &mut BTreeMap<(String, String), usize>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            scan(&p, root, out);
            continue;
        }
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        if !name.ends_with(".rs") || name.ends_with("_tests.rs") {
            continue;
        }
        let text = crate::tmux::spawn_pin_tests::production(&std::fs::read_to_string(&p).unwrap());
        let text: String = text.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
        for door in DOORS {
            let n = count(&text, door);
            if n > 0 {
                out.insert((p.strip_prefix(root).unwrap().to_string_lossy().to_string(), door.to_string()), n);
            }
        }
    }
}

#[test]
fn every_road_that_records_a_message_and_then_types_it_is_counted() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = BTreeMap::new();
    scan(&root, &root, &mut found);
    let table: BTreeMap<(String, String), usize> = TABLE.iter().map(|(f, d, n, _)| ((f.to_string(), d.to_string()), *n)).collect();
    assert_eq!(found, table, "a delivery door of a recorded message was added, moved or removed: say what it is in TABLE (board #261); a new road records its message through posted::post");
    for road in ROADS_OUTSIDE {
        assert!(TABLE.iter().any(|(_, _, _, w)| w.contains(road)), "{road} is named");
    }
    assert!(!TABLE.iter().any(|(_, _, _, w)| w.contains("ROAD 7")), "a sixth road outside posted::post is #267's to bring in, not a row to add silently");
}

/// The count's controls: a definition, a call, a path call and a method call of the name all count (fail closed); a
/// longer name does not.
#[test]
fn the_count_reads_calls_and_not_longer_names() {
    assert_eq!(count("fn deliver_to(a) { deliver_to(b); x.deliver_to(c); super::deliver_to(d) }", "deliver_to"), 4);
    assert_eq!(count("deliver_mentions_with(a); deliver_mentions(b)", "deliver_mentions"), 1);
    assert_eq!(count("posted::post(p); post(q); reposted::post(r)", "posted::post"), 1);
}
