//! Board #231 (ruling 231-2 (2)): the real dsh's case of `every_run_ends_its_turn_once_and_a_failed_launch_is_failed`,
//! which that test used to drop with a printed line when no real dsh was on PATH. It is a row of its own now,
//! ignored with its reason where the suite runs without dsh, and failing by name when run without it.
use super::normalize_kind;
use super::tests::{events, needs, ScratchPane};
use serde_json::Value;
use std::path::Path;

/// The real dsh, with a DSH_HOME that has no `tmm` profile: the run ends its turn once, as an error with dsh's
/// exit 1, and the Stop reads as failed.
#[test]
#[ignore = "needs the real dsh (and node) on PATH; the isolated runner carries no dsh (#231, #258): run it by name where dsh is installed"]
fn the_real_dsh_with_no_tmm_profile_ends_its_turn_once_as_failed() {
    let real = needs("dsh").parent().map(Path::to_path_buf).unwrap();
    let node_dir = needs("node").parent().map(Path::to_path_buf).unwrap();
    let pane = ScratchPane::start("ends-real", &[node_dir, real]).expect("a scratch dsh pane (zsh and a private tmux session)");
    std::fs::remove_file(pane.dir.join("bin/dsh")).unwrap();
    pane.mode(None);
    let line = "a \"quoted\" back\\slash, a\ttab, é 中文 and $HOME";
    let before = pane.hooks().len();
    pane.deliver(line);
    let new: Vec<Value> = pane.hooks().split_off(before);
    assert_eq!(events(&new), ["UserPromptSubmit", "Stop"], "{new:?}");
    assert_eq!(new[0]["prompt"], line, "the prompt is reported for the run, byte-exact");
    assert_eq!(new[1]["dsh_reason"], "error");
    assert_eq!(new[1]["last_assistant_message"], "", "no invented reply");
    assert_eq!(new[1].get("dsh_exit").and_then(Value::as_i64), Some(1));
    assert_eq!(normalize_kind(new[1].as_object().unwrap()).unwrap(), "failed");
}
