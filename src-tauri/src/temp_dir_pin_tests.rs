//! Board #303 (rulings 303-1 and 303-2): nothing under src-tauri takes temp space from the bare
//! temp directory outside a MARKED call, test code and production alike. Test code takes
//! `config::test_scratch` or `config::fresh_process_dir` (board #500: a bare join left ~180
//! per-test directories in the temp dir on every full run). Before #303 the pin read test code
//! from cfg(test) items and missed a file mounted under cfg(test) by a `#[path]` in its parent;
//! now there is no test-or-production reading at all.
//!
//! The reader is the sleep pin's (`sleep_pin_tests`: `uses`, `covered`, `rs_files`), for another
//! word: every `.rs` file under src-tauri but `target/` and dot directories, read as ONE text with
//! no lexer; a call is the word as a whole identifier, any whitespace, then `(`; a renaming import
//! is REFUSED by name and can never be marked (a marked alias would hide every call made through
//! it), in the reader's spelling: the word, whitespace, `as`, whitespace. A call is explained by
//! `// temp-dir: allow` and a reason of at least three words, on its line or on a comment line just
//! above. The number of marked calls is held exactly, one per call, so two calls on one line are
//! two. That reader's limits are this pin's: a function taken as a value or a pointer and called
//! later; a macro that hides the call; the grammar reads no comment inside a spelling (a comment
//! between the word and the parenthesis, or on either side of an import's `as`, hides that
//! occurrence); marker text inside a string on the call's own line; the word's boundary is ASCII,
//! so a non-ASCII letter next to the word does not join it and such an identifier is counted (a
//! false red, visible). A mention in call form inside a comment or a string is counted: a visible
//! red, never a hidden call. The word and every fixture here are assembled at run time, so this
//! file holds no call of the word; the marker's text appears only in doc comments and in the
//! verdict's advice, where no call sits on or under it. The marker is `// temp-dir: allow` and then a SPACE: `allowance` is not it
//! (validator-2, #303).
use crate::sleep_pin_tests::{covered, rs_files, uses, Use};
use std::path::Path;

/// The marked calls on this tree, exactly. A new marked call, or one removed, changes it in review.
const MARKED: usize = 5;

/// The word, and this pin's marker with its delimiting space (the reason after it: at least three
/// words), each built from pieces, so no line of this file is a call.
fn word() -> String { ["temp", "_dir"].concat() }
fn marker() -> String { ["// temp-dir", ": allow "].concat() }

/// What one tree holds: bare calls (`<file>:<line>: <the line>`), marked calls and renaming
/// imports (`<file>:<line>`).
#[derive(Default, Debug)]
struct Sites { bare: Vec<String>, marked: Vec<String>, aliases: Vec<String> }

fn sites(label: &str, text: &str, out: &mut Sites) {
    let lines: Vec<&str> = text.lines().collect();
    let m = marker();
    for (line, found) in uses(text, &word()) {
        let at = format!("{label}:{line}");
        match found {
            Use::Alias => out.aliases.push(at),
            Use::Call if covered(&lines, line, &[m.as_str()]) => out.marked.push(at),
            Use::Call => out.bare.push(format!("{at}: {}", lines.get(line - 1).map_or("", |l| l.trim()))),
        }
    }
}

/// Every `.rs` file under `root` by the sleep pin's walker: (files read, what they hold).
fn report(root: &Path) -> (usize, Sites) {
    let mut files = Vec::new();
    rs_files(root, &mut files);
    files.sort();
    let mut out = Sites::default();
    for f in &files {
        let label = f.strip_prefix(root).unwrap().to_string_lossy().into_owned();
        sites(&label, &std::fs::read_to_string(f).unwrap(), &mut out);
    }
    (files.len(), out)
}

/// The verdict on one tree (empty = green): each bare call and each renaming import by name, and
/// the number of marked calls against `held`, a rise and a fall each.
fn verdict(s: &Sites, held: usize) -> Vec<String> {
    let mut problems: Vec<String> = s.bare.iter().map(|b| format!("{b}  <- a bare temp-dir call: take config::test_scratch or config::fresh_process_dir; where the LOCATION is the point, mark it `// temp-dir: allow <a reason of three words or more>` on its line or on a comment line above")).collect();
    problems.extend(s.aliases.iter().map(|a| format!("{a}: an import renames the temp-dir function (a call under another name hides from this pin): refused, never marked")));
    if s.marked.len() != held {
        let how = if s.marked.len() > held { "rose" } else { "fell" };
        problems.push(format!("the marked temp-dir calls {how} to {} (the pin holds {held}): {}", s.marked.len(), s.marked.join(", ")));
    }
    problems
}

/// The pin's body. It runs as `config::tests::test_code_takes_temp_space_from_the_one_mechanism`,
/// the path focused runs type (a filter that matches nothing passes in silence).
pub(crate) fn the_tree_takes_the_temp_dir_only_at_marked_calls() {
    let (files, s) = report(Path::new(env!("CARGO_MANIFEST_DIR")));
    assert!(files > 100, "the walk found the tree: {files} files");
    for m in &s.marked { println!("[temp-dir pin] marked {m}"); }
    let problems = verdict(&s, MARKED);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

fn on(label: &str, text: &str) -> Sites {
    let mut s = Sites::default();
    sites(label, text, &mut s);
    s
}

#[test]
fn a_bare_call_is_red_by_file_and_line_in_test_code_and_in_production() {
    let w = word();
    for label in ["src/projects/x/tests/y_tests.rs", "src/backends/prod.rs"] {
        let s = on(label, &format!("fn f() {{\n    let d = std::env::{w}();\n}}\n"));
        assert_eq!(s.bare, vec![format!("{label}:2: let d = std::env::{w}();")]);
        let p = verdict(&s, 0);
        assert!(p.len() == 1 && p[0].starts_with(&format!("{label}:2: ")) && p[0].contains("a bare temp-dir call"), "{p:?}");
    }
}

#[test]
fn a_marked_call_is_green_and_counted_and_a_marker_needs_a_comment_line_and_three_words() {
    let (w, m) = (word(), marker());
    let text = format!("let a = std::env::{w}(); {m} (the guard defines it)\n{m} (the mechanism's own root)\nlet b = std::env::{w}();\n");
    let s = on("src/m.rs", &text);
    assert!(s.bare.is_empty(), "{s:?}");
    assert_eq!(s.marked, vec!["src/m.rs:1".to_string(), "src/m.rs:3".to_string()]);
    assert!(verdict(&s, 2).is_empty());
    let typo = ["// temp-dir", " allow"].concat();
    let suffixed = ["// temp-dir", ": allowance these words follow"].concat();
    for above in [format!("let x = 1; {m}(three good words)"), format!("{m}(why)"), m.clone(), format!("{typo} (a reason of words)"), suffixed] {
        let s = on("src/m.rs", &format!("{above}\nlet b = std::env::{w}();\n"));
        assert_eq!(s.bare, vec![format!("src/m.rs:2: let b = std::env::{w}();")], "not a marker: {above:?}");
    }
}

#[test]
fn a_renaming_import_is_refused_by_name_even_under_a_marker() {
    let (w, m) = (word(), marker());
    for text in [format!("use std::env::{w} as scratch;\n"), format!("{m}(a reason of words)\nuse std::env::{w}\n    as scratch;\n")] {
        let s = on("src/r.rs", &text);
        assert!(s.marked.is_empty() && s.bare.is_empty(), "{s:?}");
        let line = if text.starts_with("use") { 1 } else { 2 };
        assert_eq!(s.aliases, vec![format!("src/r.rs:{line}")]);
        let p = verdict(&s, 0);
        assert!(p.len() == 1 && p[0].starts_with(&format!("src/r.rs:{line}: an import renames")), "{p:?}");
    }
}

#[test]
fn a_call_is_the_whole_word_then_whitespace_then_a_parenthesis_one_site_per_call() {
    let (w, m) = (word(), marker());
    let calls = |t: String| { let s = on("src/c.rs", &t); s.bare.len() + s.marked.len() };
    assert_eq!(calls(format!("std::env::{w} ();")), 1, "a space before the parenthesis");
    assert_eq!(calls(format!("std::env::{w}\n    ();")), 1, "a newline before the parenthesis");
    assert_eq!(calls(format!("fn my_{w}() {{}}\nfn {w}s() {{}}\n")), 0, "a longer identifier is nothing");
    assert_eq!(calls(format!("// the {w} is the root\nconst S: &str = \"{w}\";\n")), 0, "a mention not in call form is nothing");
    // No lexer: a mention IN CALL FORM in a comment or a string is counted (fails closed, a visible red).
    assert_eq!(calls(format!("/// a doctest: std::env::{w}()\nconst S: &str = \"{w}()\";\n")), 2, "a call form in a comment or a string is counted");
    // A named limit, pinned so a change to it is seen: a function taken as a value is not a call.
    assert_eq!(calls(format!("let f = std::env::{w};\n")), 0, "a function value is the reader's named limit");
    let two = on("src/c.rs", &format!("{m} (both name the root)\nlet (a, b) = (std::env::{w}(), std::env::{w}());\n"));
    assert_eq!(two.marked, vec!["src/c.rs:2".to_string(), "src/c.rs:2".to_string()], "two calls on one line are two");
    assert_eq!(verdict(&two, 1), vec!["the marked temp-dir calls rose to 2 (the pin holds 1): src/c.rs:2, src/c.rs:2".to_string()]);
    let crlf = on("src/c.rs", &format!("a();\r\n{m} (a reason of words)\r\nstd::env::{w}();\r\n"));
    assert_eq!(crlf.marked, vec!["src/c.rs:3".to_string()], "CRLF: the marker's line and the call's line from one index");
}

#[test]
fn the_swap_is_red_and_the_count_is_exact_both_ways() {
    let (w, m) = (word(), marker());
    let before = format!("{m} (the guard defines it)\nlet a = std::env::{w}();\n// the {w} is named here\n");
    let after = format!("{m} (the guard defines it)\nlet a = std::env::{w}();\nlet b = std::env::{w}();\n");
    assert!(verdict(&on("src/s.rs", &before), 1).is_empty());
    let p = verdict(&on("src/s.rs", &after), 1);
    assert!(p.len() == 1 && p[0].starts_with("src/s.rs:3: ") && p[0].contains("a bare temp-dir call"), "a mention dropped and a bare call added: {p:?}");
    let marked = |n: usize| Sites { marked: (1..=n).map(|l| format!("src/s.rs:{l}")).collect(), ..Sites::default() };
    assert_eq!(verdict(&marked(3), 2), vec!["the marked temp-dir calls rose to 3 (the pin holds 2): src/s.rs:1, src/s.rs:2, src/s.rs:3".to_string()]);
    assert_eq!(verdict(&marked(1), 2), vec!["the marked temp-dir calls fell to 1 (the pin holds 2): src/s.rs:1".to_string()]);
    assert!(verdict(&marked(2), 2).is_empty());
}

/// The walk itself, on the real tree: a file named `*_tests.rs` (the cfg(test) path-mounted file
/// #303 found), an integration test and build.rs are each read.
#[test]
fn the_walker_reads_mounted_test_files_integration_tests_and_build_rs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    rs_files(root, &mut files);
    for want in ["src/projects/delivery/tests/too_long_tests.rs", "tests/codex_models_path.rs", "build.rs"] {
        assert!(files.iter().any(|f| f.strip_prefix(root).is_ok_and(|r| r == Path::new(want))), "the walk does not return {want}");
    }
}
