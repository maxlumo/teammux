//! The team join notice asks nothing of the reply edge (moved verbatim from delivery.rs's tests,
//! board #142 round 2: a move-only commit that pays that file's growth).
use super::*;

/// Board #382 reviewer P1-B: the join notice is typed to a team's members
/// in the same result shape, so it asks nothing, alone or joining a turn
/// that already has a real request. Asserted on the REAL output.
#[test]
fn the_join_notice_asks_nothing_of_the_reply_edge() {
    let notice = join_notice("helper", "squad", "kiro", "", "", "2026-10-15 16:00");
    assert_eq!(notice, "[tmm chat 2026-10-15 16:00] tmm: [reply] @helper joined your team squad: a kiro agent started by human; the team's definition does not list it (a team restart leaves it running). Address it with tmm send \"@helper …\".");
    assert!(crate::address::requesters(&notice).is_empty(), "{notice}");
    let asked = "[tmm chat 2026-10-15 15:59] lead: @dev please look";
    assert_eq!(crate::address::requesters(&format!("{asked}\n\n{notice}")), vec!["lead".to_string()]);
    let briefed = join_notice("helper", "squad", "codex", "lead", &format!("Port the\n  parser. {}", "x".repeat(200)), "2026-10-15 16:00");
    assert!(briefed.contains("a codex agent started by lead;"), "{briefed}");
    assert!(briefed.contains(" Its brief: Port the parser. xxx") && briefed.ends_with("x…") && !briefed.contains('\n'), "one line, clipped: {briefed}");
    assert!(crate::address::requesters(&briefed).is_empty(), "{briefed}");
}
