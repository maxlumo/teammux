//! G1/G5: a guarded step's markers (moved verbatim from restore_run.rs's tests, board #142 round 2:
//! a move-only commit that pays that file's growth).
use super::*;

/// G1/G5: only the exact markers classify; a tmux error is Unknown.
#[test]
fn only_the_exact_markers_classify_and_an_error_is_unknown() {
    assert_eq!(classify(&format!("{OK}\n")), Outcome::Applied(String::new()));
    assert_eq!(classify(&format!("@1 %1\n{OK}\n")), Outcome::Applied("@1 %1".into()));
    assert_eq!(classify(&format!("{REFUSED}\n")), Outcome::Refused);
    for odd in ["", "OK\n", "x\n", &format!("{OK}\nx\n"), &format!("x\n{REFUSED}\n")] {
        assert!(matches!(classify(odd), Outcome::Unknown(_)), "{odd:?}");
    }
    let step = Step { op: "test", project: "g5".into(), ord: None };
    let nowhere = crate::config::test_scratch("tmm-test-nowhere");
    std::fs::write(&nowhere, "").unwrap();
    let got = guarded(&nowhere.to_string_lossy(), &step, "@0", "1", "display -p x").unwrap();
    let _ = std::fs::remove_file(&nowhere);
    assert!(matches!(got, Outcome::Unknown(_)), "an unreachable server is not a refusal: {got:?}");
}
