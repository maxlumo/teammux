//! A probe's scratch dir is private and gone on drop (moved verbatim from readiness.rs's tests,
//! board #142 round 2: a move-only commit that pays that file's growth).
use super::*;

#[test]
fn a_scratch_dir_is_private_and_gone_on_drop() {
    use std::os::unix::fs::PermissionsExt;
    let s = Scratch::new().unwrap();
    let dir = s.path().to_path_buf();
    let f = s.write("settings.json", "{}").unwrap();
    assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
    assert_eq!(std::fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o600);
    drop(s);
    assert!(!dir.exists());
}
