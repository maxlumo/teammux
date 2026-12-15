//! Board #282 (ruling 282-1 (9)): scripts/cargo-runner.sh refuses a test harness outside the isolated runner by ONE
//! fact of cargo's layout, that the harness's own executable sits in a directory named `deps`. If cargo ever puts it
//! elsewhere the guard would let every host run through in silence; this row turns red by name first.

#[test]
fn the_running_test_harness_sits_in_a_directory_named_deps() {
    let exe = std::env::current_exe().expect("the harness's own path");
    let parent = exe.parent().and_then(|p| p.file_name()).and_then(|n| n.to_str());
    assert_eq!(
        parent,
        Some("deps"),
        "cargo-runner.sh refuses a harness by its parent directory's name; {} sits elsewhere, so the guard would fail open",
        exe.display()
    );
}
