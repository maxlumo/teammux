//! Board #231 (ruling 231-1 (5), amendments (b) and (h), note 32 and the clause after it): the
//! reaper (`tasks::` + the word below) lists every task window on the server it reaches and kills
//! the expired ones, so the places that call it are counted, exactly, per file. Over every `.rs`
//! file under src-tauri (the sleep pin's walker: not `target/` or a dot directory), the raw text
//! is counted for the whole word, as `grep -o -w 'reap_expired' <file> | wc -l` counts it. The
//! code builds the word from pieces, so this file holds it ONCE, in that grep line (its own
//! row in the table). A count that rises or falls, a file the table names that holds none, or a
//! file that holds one the table does not name, fails by name.
//! The count is a declaration read in review; it proves nothing about what a run did.
//!
//! THE TESTS THAT RUN THE tmm BINARY: tests/config_root_cli.rs runs `tmm task status`, which DOES
//! call the reaper (tmm.rs's reap_at_the_door), and its child is private by the fixture's own
//! cleared environment and its own TMUX_TMPDIR; tests/wake_every_cli.rs's task cases are
//! `task start --every`, which the dispatcher sends to the server's hub_wake_task method, so they
//! reach no local task door; tests/tmm_flags.rs's cases are refused before dispatch. NAMED
//! LIMITS: a future fixture that runs an ordinary `tmm task` verb in a child WITHOUT a private
//! TMUX_TMPDIR reaps on whatever default server that child resolves, and this count cannot see
//! it: such a fixture gives its child its own TMUX_TMPDIR, the one line tests/config_root_cli.rs
//! has; and a test that reaches the reaper through a product function on the test process's own
//! global is not seen either (none today). In the lib's tests every call goes through
//! `tasks::tests::reap_on`, which asserts the global IS the test's private server first.
use crate::sleep_pin_tests::rs_files;
use std::collections::BTreeMap;
use std::path::Path;

/// The counted word, from pieces.
fn word() -> String {
    ["reap", "_expired"].concat()
}

/// (file relative to src-tauri, count, what they are).
const TABLE: &[(&str, usize, &str)] = &[
    ("src/tasks.rs", 2, "the definition, and the one call inside the test helper tests::reap_on"),
    ("src/bin/tmm.rs", 1, "product: the one call, reap_at_the_door"),
    ("src/reaper_pin_tests.rs", 1, "data: the grep line in this file's header"),
];

/// Whole-word occurrences of `w` in `text`, as `grep -o -w` counts them.
fn count(text: &str, w: &str) -> usize {
    let part = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    text.match_indices(w).filter(|(at, _)| !part(text[..*at].chars().next_back()) && !part(text[at + w.len()..].chars().next())).count()
}

/// Every file under `root` (a src-tauri directory) that holds the word → its count.
fn derive(root: &Path) -> BTreeMap<String, usize> {
    let mut files = Vec::new();
    rs_files(root, &mut files);
    let w = word();
    files
        .iter()
        .filter_map(|f| {
            let n = count(&String::from_utf8_lossy(&std::fs::read(f).unwrap()), &w);
            (n > 0).then(|| (f.strip_prefix(root).unwrap().display().to_string(), n))
        })
        .collect()
}

/// What differs between the table and the tree, each line naming the file, expected and found.
fn differences(found: &BTreeMap<String, usize>, table: &[(&str, usize, &str)]) -> Vec<String> {
    let mut out: Vec<String> = table
        .iter()
        .filter_map(|(f, n, _)| {
            let got = found.get(*f).copied().unwrap_or(0);
            (got != *n).then(|| format!("{f}: the table says {n}, the file holds {got}"))
        })
        .collect();
    out.extend(found.iter().filter(|(f, _)| !table.iter().any(|(t, ..)| t == f)).map(|(f, n)| format!("{f}: not in the table, the file holds {n}")));
    out
}

#[test]
fn every_call_of_the_reaper_is_counted_in_the_table() {
    let diff = differences(&derive(Path::new(env!("CARGO_MANIFEST_DIR"))), TABLE);
    assert!(diff.is_empty(), "a call of the reaper entered or left a file uncounted; change the number and its words in TABLE in the same commit (testing.md § The run's default server, and the reaper): {diff:#?}");
}

/// The negative fixture: a staged tree where tasks.rs holds one more, tmm.rs and this file one
/// fewer, and a new file one, is red on each, by its path.
#[test]
fn the_reaper_count_is_red_on_a_rise_a_fall_and_a_new_file() {
    let root = crate::config::test_scratch("tmm-231-reaper-pin");
    let w = word();
    for (f, n) in [("src/tasks.rs", 3), ("src/bin/tmm.rs", 0), ("src/other.rs", 1)] {
        std::fs::create_dir_all(root.join(f).parent().unwrap()).unwrap();
        std::fs::write(root.join(f), format!("fn x() {{}}\n{}my_{w}(); {w}s();\n", format!("{w}(None);\n").repeat(n))).unwrap();
    }
    assert_eq!(
        differences(&derive(&root), TABLE),
        [
            "src/tasks.rs: the table says 2, the file holds 3",
            "src/bin/tmm.rs: the table says 1, the file holds 0",
            "src/reaper_pin_tests.rs: the table says 1, the file holds 0",
            "src/other.rs: not in the table, the file holds 1",
        ]
    );
    let _ = std::fs::remove_dir_all(&root);
}
