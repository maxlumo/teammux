//! Board #231 (rulings 231-2 (3), (4) with note 39 (b) to (e)): no NEW printed skip lands in
//! src-tauri. Rust's summary has no skipped count, so a test that prints a skip line and returns
//! reads as a pass (testing.md § A row that did not run does not pass). This is the sleep pin's
//! RATCHET for that print: per file, the number of LINES of the raw text that hold a print macro
//! (`print!(`, `println!(`, `eprint!(`, `eprintln!(`) and one of the STEMS below, comments and
//! strings included, counted against BASELINE (paths relative to src-tauri, by the sleep pin's
//! walker). A file whose number rises fails; a file whose number falls fails until its row is
//! lowered, so the baseline only shrinks: it falls when a guard is turned into a failure by name.
//! `node scripts/baseline-contract.mjs <base>` compares this table across two versions, as it
//! does the sleep pin's. NAMED LIMITS: a test that returns early and prints nothing; a skip
//! printed with words outside STEMS; a macro whose stem sits on another line than the macro; and
//! THE BASELINE ITSELF: a counted tmux guard whose server failed to start passes in silence in that
//! run (none of the baseline's guards fired in the measured whole-suite run on 31b3a762).
//! The second row makes a missing tool loud: every tool a BASELINE label names after `tools:` is
//! found on the run's PATH by the crate's resolver (`tmux::find_on_path`, an executable file; the
//! tool is not started), or the row is red by the tool's name. It says a tool is found, not that
//! it works.
use crate::sleep_pin_tests::rs_files;
use std::collections::BTreeMap;
use std::path::Path;

/// The words a counted line holds, built from pieces so this file's own text does not match.
fn stems() -> [String; 3] {
    [["skip", "ping"].concat(), ["skip", "ped"].concat(), ["SKIP", "PED"].concat()]
}

/// The print macros a counted line opens.
const MACROS: [&str; 4] = ["eprintln!(", "println!(", "eprint!(", "print!("];

/// file (relative to src-tauri) → (lines that print a skip today, their class; `tools:` the tools
/// their guards look for). Lower a row when a guard becomes a failure by name; never raise one.
const BASELINE: &[(&str, usize, &str)] = &[
    ("src/agent_notifications.rs", 37, "tmux guards 13, tmux-or-tool guards 20, a project that could not be adopted 4; tools: tmux, zsh, node"),
    ("src/agent_notifications/final_read_tests.rs", 1, "a tmux guard; tools: tmux"),
    ("src/agent_notifications/payload.rs", 2, "tmux guards; tools: tmux"),
    ("src/backends/dsh/dsh_tests.rs", 23, "tool guards (node 9, zsh 1), tmux guards 3, tmux-or-zsh guards 10; tools: tmux, zsh, node"),
    ("src/backends/omp.rs", 5, "tool guards; tools: node"),
    ("src/bin/tmm.rs", 1, "product: a line of tmm's own output; tools: none"),
    ("src/gateway/probe.rs", 1, "a tool guard; tools: openssl"),
    ("src/projects/delivery.rs", 1, "a tmux guard; tools: tmux"),
    ("src/projects/exited.rs", 1, "a tmux guard; tools: tmux"),
    ("src/projects/live_config.rs", 4, "the root case: root writes through a read-only directory; tools: none"),
    ("src/projects/recovery.rs", 15, "tmux guards; tools: tmux"),
    ("src/projects/scratch.rs", 8, "tmux guards; tools: tmux"),
    ("src/projects/skills.rs", 1, "the root case: root reads a 0000 directory; tools: none"),
    ("src/projects/telemetry.rs", 1, "a tmux guard; tools: tmux"),
    ("src/server/hub_rpc.rs", 37, "tmux guards 34, a project that could not be adopted 2, the root case 1; tools: tmux"),
    ("src/server/hub_rpc/bound_pane_tests.rs", 1, "a tmux guard; tools: tmux"),
    ("src/server/page_rpc_tests.rs", 1, "a tmux guard; tools: tmux"),
    ("src/tmux.rs", 3, "tmux guards; tools: tmux"),
    ("tests/setup_cli.rs", 3, "tool guards; tools: openssl, script"),
];

/// The counted lines of one text.
fn count(text: &str) -> usize {
    let stems = stems();
    text.lines().filter(|l| MACROS.iter().any(|m| l.contains(m)) && stems.iter().any(|s| l.contains(s.as_str()))).count()
}

/// Every non-zero count under `root`, by the sleep pin's walker.
fn derive(root: &Path) -> BTreeMap<String, usize> {
    let mut files = Vec::new();
    rs_files(root, &mut files);
    let mut out = BTreeMap::new();
    for f in files {
        let n = count(&String::from_utf8_lossy(&std::fs::read(&f).unwrap()));
        if n > 0 {
            out.insert(f.strip_prefix(root).unwrap().to_string_lossy().into_owned(), n);
        }
    }
    out
}

/// What differs between the table and the tree, each line naming the file.
fn verdict(found: &BTreeMap<String, usize>, table: &[(&str, usize, &str)]) -> Vec<String> {
    let mut out = Vec::new();
    for (file, n, _) in table {
        let got = found.get(*file).copied().unwrap_or(0);
        if got > *n {
            out.push(format!("{file}: a new printed skip ({n} -> {got}); a row that did not run fails by name instead"));
        } else if got < *n {
            out.push(format!("{file}: {n} -> {got}; lower its row to {got} (the baseline only shrinks)"));
        }
    }
    for (file, n) in found {
        if !table.iter().any(|(f, ..)| f == file) {
            out.push(format!("{file}: {n} printed skip line(s) in a file the baseline does not hold"));
        }
    }
    out
}

/// The tools the table's labels name after `tools:`, each once.
fn tools(table: &[(&str, usize, &str)]) -> Vec<String> {
    let mut out: Vec<String> = table
        .iter()
        .filter_map(|(_, _, label)| label.split_once("tools: ").map(|(_, t)| t))
        .flat_map(|t| t.split(", ").map(str::to_string))
        .filter(|t| t != "none")
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Every tool not found as an executable file on `path`, by name.
fn missing(tools: &[String], path: &std::ffi::OsStr) -> Vec<String> {
    tools
        .iter()
        .filter(|t| !matches!(crate::tmux::find_on_path(t, path), Ok(Some(_))))
        .map(|t| format!("`{t}` is not on this run's PATH: the baseline's guards for it would pass without running"))
        .collect()
}

#[test]
fn no_new_printed_skip_lands_in_src_tauri() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let diff = verdict(&derive(root), BASELINE);
    assert!(diff.is_empty(), "the printed-skip baseline differs (testing.md § A row that did not run does not pass): {diff:#?}");
}

#[test]
fn every_tool_the_baseline_guards_look_for_is_on_this_runs_path() {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let gone = missing(&tools(BASELINE), &path);
    assert!(gone.is_empty(), "{gone:#?}");
}

/// The ratchet is red on a rise, on a fall and on a new file, each naming the path; a skip
/// printed with other words, or named on a line with no print macro, is not counted (the limit).
#[test]
fn the_ratchet_is_red_on_a_rise_and_a_fall_and_counts_only_its_stems_on_a_print_line() {
    let [ing, ed, _] = stems();
    let one = format!("eprintln!(\"no tmux server — {ing}\");\n");
    assert_eq!(count(&one), 1);
    assert_eq!(count(&format!("// a comment that says {ed}\nlet x = \"{ed}\";\n")), 0, "a stem on a line with no print macro");
    assert_eq!(count("eprintln!(\"no tmux: passing over this row\");\n"), 0, "the named limit: other words");
    let table = [("src/a.rs", 2, "tmux guards; tools: tmux")];
    let rise: BTreeMap<String, usize> = [("src/a.rs".to_string(), 3)].into();
    let fall: BTreeMap<String, usize> = [("src/a.rs".to_string(), 1)].into();
    let new: BTreeMap<String, usize> = [("src/a.rs".to_string(), 2), ("src/b.rs".to_string(), 1)].into();
    assert_eq!(verdict(&rise, &table), ["src/a.rs: a new printed skip (2 -> 3); a row that did not run fails by name instead"]);
    assert_eq!(verdict(&fall, &table), ["src/a.rs: 2 -> 1; lower its row to 1 (the baseline only shrinks)"]);
    assert_eq!(verdict(&new, &table), ["src/b.rs: 1 printed skip line(s) in a file the baseline does not hold"]);
}

/// The tools come from the table's labels, and a PATH without one is red by its name.
#[test]
fn a_tool_missing_from_the_path_is_red_by_its_name() {
    assert_eq!(tools(BASELINE), ["node", "openssl", "script", "tmux", "zsh"]);
    let dir = crate::config::test_scratch("tmm-231-tools");
    std::fs::create_dir_all(&dir).unwrap();
    let here = dir.join("here");
    std::fs::write(&here, "").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&here, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = std::env::join_paths([&dir]).unwrap();
    assert_eq!(missing(&["here".to_string(), "gone".to_string()], &path), ["`gone` is not on this run's PATH: the baseline's guards for it would pass without running"]);
    let _ = std::fs::remove_dir_all(&dir);
}
