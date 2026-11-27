//! Board #142 (reviewer's #136 retro; leader's ruling note 3): no NEW unexplained sleep lands in
//! src-tauri. testing.md § Rules says a wait observes the same fact the next assertion reads; a
//! fixed sleep standing in for "the fork, the spawn, the thread has happened" passed on unfixed
//! code twice (#136, #140). The pin is a TEXT scan that FAILS CLOSED, with no lexer. It reads each
//! .rs file under src-tauri (production included, so a misread test helper can never hide one) as
//! ONE text, not line by line (#142 round 2, ruling 19): a call is the WORD, then any run of
//! whitespace over any number of lines, then an opening parenthesis; its line, for the message and
//! the marker, is computed from the match's offset. Each call's line either carries a marker, on
//! it or on a comment line just above, `// wait: <the fact it waits for>` or `// grace: <what must
//! not happen meanwhile>`, the reason at least three words, or is counted in BASELINE, one row per
//! file. An import that renames the function (the word, whitespace, `as`, whitespace) is refused
//! outright, so a call under another name cannot exist (ruling 13). Accepted limits, none writable
//! by accident: a comment between the word and the parenthesis or the `as`, a function pointer to
//! it, and a macro that hides the call. A new unmarked call fails with its file and line; a file
//! whose count rises fails; a file whose count falls fails until its row is lowered, so the
//! baseline only shrinks (the follow-up batches replace or mark the rest). A comment that merely
//! names a sleep is counted too: a mistake of this scan is a visible red, never a hidden sleep.
//! Also outside its grammar (reviewer's confirming review, #142 note 44): a timed primitive not
//! spelled with the word (`sleep_until`, `park_timeout`). The pin compares the source with THIS
//! table, so a change that edits both passes it; `node scripts/baseline-contract.mjs <base>`
//! compares the table across two versions (board #159).
//! The one bounded wait is `crate::test_wait::until`. What the pin IS: a syntactic count ratchet
//! inside the grammar above. What it is NOT (reviewer, #142 note 31): proof that a marker's reason
//! is true, or that the calls a row counts are the same ones it counted before.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// file (relative to src-tauri) → (unmarked sleep lines today, where they are). Lower a row when a
/// sleep is replaced by `test_wait::until` or marked; never raise one.
const BASELINE: &[(&str, usize, &str)] = &[
    ("src/agent_notifications.rs", 42, "test 41, production 1"),
    ("src/backends/dsh.rs", 10, "test 1, production 9"),
    ("src/backends/kiro.rs", 1, "test"),
    ("src/backends/readiness.rs", 8, "test"),
    ("src/backends/shared.rs", 2, "production"),
    ("src/bin/tmm.rs", 1, "production"),
    ("src/config.rs", 3, "test 2, production 1"),
    ("src/gateway/probe.rs", 5, "test"),
    ("src/main.rs", 9, "test"),
    ("src/probe.rs", 3, "test 2, production 1"),
    ("src/projects/capture.rs", 2, "test 1, production 1"),
    ("src/projects/delivery.rs", 8, "test 5, production 3"),
    ("src/projects/delivery/lifetime.rs", 3, "test"),
    ("src/projects/delivery/when_idle.rs", 1, "test"),
    ("src/projects/exited.rs", 2, "test"),
    ("src/projects/managed.rs", 7, "test 6, production 1"),
    ("src/projects/mod.rs", 1, "test"),
    ("src/projects/page_tests.rs", 1, "test"),
    ("src/projects/projects.rs", 1, "test"),
    ("src/projects/recipe.rs", 4, "test"),
    ("src/projects/recovery.rs", 38, "test 36, production 2"),
    ("src/projects/restore_run.rs", 16, "test 15, production 1"),
    ("src/projects/review.rs", 1, "test"),
    ("src/projects/scratch.rs", 6, "test 5, production 1"),
    ("src/projects/spawn.rs", 3, "test"),
    ("src/projects/stalls.rs", 5, "test 4, production 1"),
    ("src/projects/telemetry.rs", 3, "test 2, production 1"),
    ("src/projects/vitals.rs", 1, "production"),
    ("src/projects/wakes.rs", 4, "test 2, production 2"),
    ("src/server/ask_tests.rs", 11, "test"),
    ("src/server/connection.rs", 6, "test 4, production 2"),
    ("src/server/dashboard_tests.rs", 2, "test"),
    ("src/server/dispatch.rs", 1, "test"),
    ("src/server/exited_hold_tests.rs", 7, "test"),
    ("src/server/hub_rpc.rs", 115, "test"),
    ("src/server/picker_hold_tests.rs", 9, "test"),
    ("src/tasks.rs", 16, "test 15, production 1"),
    ("src/tmux.rs", 11, "test 8, production 3"),
    ("tests/backend_readiness_cli.rs", 3, "test"),
    ("tests/local_socket_cli.rs", 1, "test"),
    ("tests/setup_cli.rs", 1, "test"),
];

/// The word this scan looks for, built so the scan's own source does not match it.
fn word() -> String { ["sle", "ep"].concat() }
fn ident(c: char) -> bool { c.is_ascii_alphanumeric() || c == '_' }

/// A marker with its reason: "// wait:" or "// grace:" and at least three words after it.
fn marked(line: &str) -> bool {
    ["// wait:", "// grace:"].iter().any(|m| line.find(m).is_some_and(|at| line[at + m.len()..].split_whitespace().count() >= 3))
}

/// What one occurrence of the word is: a call or a renaming import.
#[derive(PartialEq, Debug)]
enum Use { Call, Alias }

/// Every call and renaming import of the word in `text`, with its 1-based line: the word as a
/// whole identifier, then any whitespace (newlines included), then `(` for a call, or `as` and
/// whitespace for an import. Any other occurrence (a longer word, a mention) is nothing.
fn uses(text: &str) -> Vec<(usize, Use)> {
    let w = word();
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(k) = text[from..].find(&w) {
        let at = from + k;
        from = at + w.len();
        let before = text[..at].chars().next_back();
        let rest = &text[from..];
        if before.is_some_and(ident) || rest.chars().next().is_some_and(ident) {
            continue;
        }
        let after = rest.trim_start();
        let found = if after.starts_with('(') {
            Use::Call
        } else if after.strip_prefix("as").is_some_and(|r| r.starts_with(char::is_whitespace)) {
            Use::Alias
        } else {
            continue;
        };
        out.push((text[..at].matches('\n').count() + 1, found));
    }
    out
}

fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        if p.is_dir() { if name != "target" && !name.starts_with('.') { rs_files(&p, out); } }
        else if name.ends_with(".rs") { out.push(p); }
    }
}

/// A call on 1-based `line` is explained: a marker on that line, or on a comment line just above.
fn covered(lines: &[&str], line: usize) -> bool {
    let above = line.checked_sub(2).and_then(|i| lines.get(i)).map(|l| l.trim_start());
    lines.get(line - 1).is_some_and(|l| marked(l)) || above.is_some_and(|l| l.starts_with("//") && marked(l))
}

/// Every unmarked sleep line, per file (relative to src-tauri).
fn unmarked() -> BTreeMap<String, Vec<usize>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    rs_files(root, &mut files);
    assert!(files.len() > 100, "the scan found the tree: {}", files.len());
    let mut out: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let mut aliases = Vec::new();
    for f in files {
        let text = std::fs::read_to_string(&f).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        let rel = f.strip_prefix(root).unwrap().to_string_lossy().into_owned();
        for (line, found) in uses(&text) {
            if found == Use::Alias {
                aliases.push(format!("{rel}:{line}"));
                continue;
            }
            if covered(&lines, line) {
                continue;
            }
            let at = out.entry(rel.clone()).or_default();
            if at.last() != Some(&line) {
                at.push(line);
            }
        }
    }
    assert!(aliases.is_empty(), "an import renames the sleep function (a call under another name hides from this pin): {}", aliases.join(", "));
    out
}

/// The verdict for one tree: a list of problems (empty = green). Pure, so its own test drives it.
fn verdict(found: &BTreeMap<String, Vec<usize>>, baseline: &[(&str, usize, &str)]) -> Vec<String> {
    let mut problems = Vec::new();
    let rows: BTreeMap<&str, usize> = baseline.iter().map(|(f, n, _)| (*f, *n)).collect();
    for (file, lines) in found {
        let allowed = rows.get(file.as_str()).copied().unwrap_or(0);
        if lines.len() > allowed {
            let at: Vec<String> = lines.iter().map(|l| format!("{file}:{l}")).collect();
            problems.push(format!("{file}: {} unmarked sleeps, the baseline allows {allowed}; mark the new one (// wait: <fact> or // grace: <what must not happen>) or use test_wait::until: {}", lines.len(), at.join(", ")));
        } else if lines.len() < allowed {
            problems.push(format!("{file}: {} unmarked sleeps, the baseline still says {allowed}: lower its row to {}", lines.len(), lines.len()));
        }
    }
    for (file, n) in &rows {
        if !found.contains_key(*file) && *n > 0 {
            problems.push(format!("{file}: no unmarked sleep left, the baseline still says {n}: remove its row"));
        }
    }
    problems
}

#[test]
fn no_new_unexplained_sleep_lands_in_src_tauri() {
    let problems = verdict(&unmarked(), BASELINE);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The three reds, on a fixture: a new unmarked sleep, a count that rose, a count that fell.
#[test]
fn the_pin_is_red_for_a_new_sleep_a_rise_and_a_fall_and_green_for_a_marked_one() {
    let found = |rows: &[(&str, &[usize])]| rows.iter().map(|(f, l)| (f.to_string(), l.to_vec())).collect::<BTreeMap<_, _>>();
    let base: &[(&str, usize, &str)] = &[("src/a.rs", 2, "test")];
    assert!(verdict(&found(&[("src/a.rs", &[3, 9])]), base).is_empty(), "as counted: green");
    let new = verdict(&found(&[("src/a.rs", &[3, 9]), ("src/b.rs", &[7])]), base);
    assert!(new.len() == 1 && new[0].contains("src/b.rs:7"), "a sleep in a new file names its line: {new:?}");
    let rose = verdict(&found(&[("src/a.rs", &[3, 9, 12])]), base);
    assert!(rose.len() == 1 && rose[0].contains("src/a.rs:12"), "a rise names every line of that file: {rose:?}");
    let fell = verdict(&found(&[("src/a.rs", &[3])]), base);
    assert!(fell.len() == 1 && fell[0].contains("lower its row to 1"), "a fall asks for the lower row: {fell:?}");
    let gone = verdict(&found(&[]), base);
    assert!(gone.len() == 1 && gone[0].contains("remove its row"), "{gone:?}");
    let w = word();
    assert!(marked(&format!("std::thread::{w}(d); // wait: the child said it is parked")));
    assert!(marked("x(); // grace: no second nudge may come"));
    assert!(!marked(&format!("std::thread::{w}(d); // the fork has happened")), "a free comment is not a marker");
    for m in ["// wait:", "// grace:", "// wait: it", "// grace: maybe so"] { assert!(!marked(&format!("x(); {m}")), "too short a reason: {m:?}"); }
}

/// The text door (rulings 13 and 19): the file is one text, so any whitespace over any lines before
/// the parenthesis is a call and any before or after the `as` is a renaming import; the line comes
/// from the offset; a word that only contains it, or a mention, is nothing. The fixtures are
/// assembled from `word()`, so this file's own text holds no call (its baseline row is gone).
#[test]
fn a_call_is_the_word_then_any_whitespace_then_a_parenthesis_and_a_renaming_import_is_refused() {
    let w = word();
    let kinds = |t: String| uses(&t).into_iter().map(|(_, u)| u).collect::<Vec<_>>();
    assert_eq!(kinds(format!("std::thread::{w}(d);")), vec![Use::Call]);
    assert_eq!(kinds(format!("std::thread::{w} (d);")), vec![Use::Call], "a space before the parenthesis");
    assert_eq!(kinds(format!("std::thread::{w}\n    (d);")), vec![Use::Call], "a newline before the parenthesis");
    assert_eq!(kinds(format!("std::thread::{w}\n\n \t\n(d);")), vec![Use::Call], "blank lines and tabs before the parenthesis");
    assert_eq!(kinds(format!("use std::thread::{w} as snooze;")), vec![Use::Alias]);
    assert_eq!(kinds(format!("use std::thread::{w}\n    as snooze;")), vec![Use::Alias], "an import broken before the as");
    assert_eq!(kinds(format!("use std::thread::{w} as\n    snooze;")), vec![Use::Alias], "an import broken after the as");
    assert_eq!(kinds(format!("fn {w}_until(x: u8) {{}}")), vec![], "a longer word is not it");
    assert_eq!(kinds(format!("// the shell runs {w} 3 here; {w} assures")), vec![], "a mention is not a call");
    let text = format!("fn a() {{\n    let x = 1;\n    std::thread::{w}\n\n    (d);\n    {w}(e);\n}}\n");
    assert_eq!(uses(&text), vec![(3, Use::Call), (6, Use::Call)], "the line is the word's, from the offset");
    // The marker: on the call's line or on a comment line just above, and only with its reason.
    for (above, ok) in [("// wait: the child said it is parked", true), ("// grace: no second nudge may come", true), ("// wait:", false), ("// grace: soon", false), ("let y = 2; // wait: the child said it is parked", false)] {
        let call = format!("std::thread::{w}(d);");
        assert_eq!(covered(&[above, call.as_str()], 2), ok, "{above:?}");
    }
    let marked_call = format!("{w}(d); // wait: the child said it is parked");
    assert!(covered(&[marked_call.as_str()], 1), "a marker on the call's own line");
}
