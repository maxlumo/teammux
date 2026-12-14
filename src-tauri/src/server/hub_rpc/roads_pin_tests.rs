//! Board #261 (rulings 261-1, 261-3): a posted message and its deliveries are recorded in ONE transaction on road
//! (1), `hub_post` (and `tmm send`, which posts through it): `posted::post`. Every OTHER road that records a room
//! message first and reaches a delivery door after it can lose its line in a stop between the two; #267 brings them
//! through the same function (`posted::prepare_held`, its rows held inside the road's own transaction). This row COUNTS them, so a new road, or one moved, is a diff: over every production
//! `.rs` file under `src/` (test files and standard test modules left out, by `spawn_pin_tests::production`, which
//! fails closed), each call or definition of a message-bearing delivery door is counted per file, and `TABLE` names
//! what each is. The words are a declaration read in review; the counts are the check.
//!
//! The doors: `posted::post` (road 1), `posted::post_found` (road 2), `prepare_held` (#267: every road that holds its
//! lines in its own transaction) and `prepare_return` (road 6's, #271); `post_final_with` (the final reply's return);
//! and, counted at zero so that bringing one back is a diff, the routed loop's doors that #267 removed with their
//! last road (`deliver_mentions`, `deliver_to`, `deliver_stored`, `deliver_routed_with`). NOT counted, named: the message-less typed lines, which keep `type_now` (ruling 261-2
//! (B): the undelivered, unconfirmed and may-be-lost notices, the offline notice to a sender, the board's change and
//! note notices, the move and team notices, the stall nudge, a spawn's typed brief, all through
//! `deliver_chat_line` / `deliver` / `deliver_if`); the record-only posts (a status or hook-sourced post, a
//! `/command`'s receipt row of #264, every `[tmm] …` lifecycle line, the queue's own report lines, the offline
//! report's room line).
use std::collections::BTreeMap;
use std::path::Path;

/// (file from src/, door, count, what they are).
const TABLE: &[(&str, &str, usize, &str)] = &[
    ("server/hub_rpc/post.rs", "posted::post", 1, "HELD ROAD 1: hub_post, and tmm send through it: the message, its request and its held rows in one transaction"),
    ("server/hub_rpc.rs", "posted::post_found", 1, "HELD ROAD 2: post_and_deliver_routed (board note --notify through post_and_deliver_found): the announcement and its held rows in one transaction (#267)"),
    ("server/hub_rpc/posted.rs", "prepare_held", 3, "(its generic definition is not a call) post_found, for HELD ROAD 1 and HELD ROAD 2; HELD ROAD 5: fire_wake (wakes::fire_stored: the claim, the line and its held rows in one transaction, #267) and fire_repeating, a repeating wake's occurrence on the same road (wakes::occur_stored: the guarded move, the line and its held rows in one transaction, #297); prepare_return resolves through prepare_in with exact names (#271)"),
    ("server/hub_rpc.rs", "prepare_held", 1, "HELD ROAD 3: issue_brief (the board hand-off's brief, its fact and its recipient's held row in one transaction, board_handoff_issue, #267)"),
    ("server/hub_rpc/asks.rs", "prepare_held", 1, "HELD ROAD 4: the ask's answer and its dismissal (asks::close_by_person: the closing message, the ask's state and the asker's held row in one transaction, #267)"),
    ("server/mod.rs", "post_final_with", 3, "HELD ROAD 6: the final reply's return (post_final: post_routed_discharging or post_held, with its requesters' held rows in one transaction, #271), 1 call site; 1 the definition; 1 post_final_for_test (a cfg(test) helper outside the standard test module)"),
    ("server/mod.rs", "prepare_return", 1, "HELD ROAD 6: post_final_with's requesters, resolved and bound before the store, quiet on a miss (#271)"),
];

const DOORS: [&str; 9] = ["posted::post", "posted::post_found", "prepare_held", "prepare_return", "deliver_stored", "deliver_mentions", "deliver_to", "deliver_routed_with", "post_final_with"];

/// The roads that record a message and then type it OUTSIDE the one function, by their number in TABLE's words: #267's
/// until each is moved (5 before it, then 4, 3, 2 and 1 after roads 5, 4, 3 and 2, and 0 after #271's road 6).
const ROADS_OUTSIDE: [&str; 0] = [];
/// The roads that hold their lines in the transaction that records the message.
const ROADS_HELD: [&str; 6] = ["HELD ROAD 1", "HELD ROAD 2", "HELD ROAD 3", "HELD ROAD 4", "HELD ROAD 5", "HELD ROAD 6"];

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
    let outside = |w: &str, road: &str| w.match_indices(road).any(|(at, _)| !w[..at].ends_with("HELD "));
    for road in ROADS_OUTSIDE {
        assert!(TABLE.iter().any(|(_, _, _, w)| outside(w, road)), "{road} is named");
    }
    for road in ROADS_HELD {
        assert!(TABLE.iter().any(|(_, _, _, w)| w.contains(road)), "{road} is named");
        assert!(!TABLE.iter().any(|(_, _, _, w)| outside(w, &road["HELD ".len()..])), "{road} is no longer named as a road outside");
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

/// Board #271, ruling 271-3 (1): WHO IS TOLD is decided once, by `delivery/notices.rs`'s `told`. The three readers
/// that type a notice into a message's sender (the sweep, #219's retire, a kill's in-flight take) live in these
/// files; each read of a message's `.sender` and each call of `told` is counted per file and named in the table, so
/// a reader that builds a notice from a sender without `told` is a diff. The sweep's notices are decided in delivery.rs
/// (`sweep_unconfirmed`'s pairs) and typed from two places since board #276: at once by `report_unconfirmed` (the
/// capture tick) and owed by `posted::owe_live_read` (the live read), which reads no sender itself.
const NOTICE_TABLE: &[(&str, &str, usize, &str)] = &[
    ("projects/delivery.rs", ".sender", 6, "senders_to_tell's ReportItem (4: items already decided by told); unconfirmed_report's room line: the steered-behind names and the anchor's name (2)"),
    ("projects/delivery.rs", "told(", 1, "unconfirmed_report: the anchor's and the steered-behind messages' notice items"),
    ("projects/delivery/undelivered.rs", ".sender", 1, "retire's room line: each retired row's message named"),
    ("projects/delivery/undelivered.rs", "told(", 1, "retire's notices"),
    ("projects/delivery/notices.rs", ".sender", 2, "told itself; named()'s room-line list (all)"),
    ("projects/delivery/notices.rs", "told(", 2, "the definition; named()'s notice list (told), for a kill's in-flight take"),
];

#[test]
fn every_pane_notice_to_a_messages_sender_is_decided_by_told() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let field = |text: &str, tok: &str| {
        let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        text.match_indices(tok).filter(|(at, _)| if tok.ends_with('(') { !word(text[..*at].chars().next_back()) } else { !word(text[at + tok.len()..].chars().next()) }).count()
    };
    let mut found = BTreeMap::new();
    for file in ["projects/delivery.rs", "projects/delivery/undelivered.rs", "projects/delivery/notices.rs"] {
        let text = crate::tmux::spawn_pin_tests::production(&std::fs::read_to_string(root.join(file)).unwrap());
        let text: String = text.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
        for tok in [".sender", "told("] {
            found.insert((file.to_string(), tok.to_string()), field(&text, tok));
        }
    }
    let table: BTreeMap<(String, String), usize> = NOTICE_TABLE.iter().map(|(f, t, n, _)| ((f.to_string(), t.to_string()), *n)).collect();
    assert_eq!(found, table, "a message's sender was read, or told called, in a notice reader: say what it is in NOTICE_TABLE (board #271); a pane notice to a sender goes through notices::told");
}
