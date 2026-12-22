//! Board #311: a team restart gives the forks of its members the team's current definition, and leaves every
//! other slotless agent as it is, with the true reason. The plan, pure; the live restart is hub_rpc's row.

use super::*;

fn home(window: &str, team: &str, member: &str, from_member: &str) -> RecipeHome {
    RecipeHome { window: window.into(), team: team.into(), member: member.into(), from_member: from_member.into() }
}

fn plan(root: &str, live: &[&str]) -> TeamPlan {
    let homes = [
        home("dev", "squad", "dev", ""),
        home("dev-2", "squad", "", "squad/dev"),
        home("dev-2-2", "squad", "", "squad/dev"), // a fork of the fork records the same member
        home("dev-3", "squad", "", "squad/dev"),   // no window: planned, its Stop mark decides at its turn
        home("gone-2", "squad", "", "squad/gone"),
        home("helper", "squad", "", ""),
        home("moved", "ops", "", "squad/dev"),
        home("left", "", "", "squad/dev"),
        home("guest", "squad", "", "ops/run"),
        home("rev-2", "squad", "", "squad/review/rev"),
        home("solo", "", "", ""),
        home("runner", "ops", "run", ""),
    ];
    let current: Vec<(String, String)> = match root {
        "squad" => vec![("squad".into(), "dev".into()), ("squad/review".into(), "rev".into())],
        _ => vec![("ops".into(), "run".into())],
    };
    let live: Vec<String> = live.iter().map(|s| s.to_string()).collect();
    add_slotless(TeamPlan::default(), &homes, root, &current, &live)
}

const LIVE: &[&str] = &["dev", "dev-2", "dev-2-2", "gone-2", "helper", "moved", "left", "guest", "rev-2", "solo", "runner"];

#[test]
fn a_team_restart_plans_the_forks_of_its_members_whatever_their_window_and_says_why_it_keeps_the_rest() {
    let p = plan("squad", LIVE);
    assert_eq!(p.forks, ["dev-2", "dev-2-2", "dev-3", "rev-2"], "forks of members it has, a fork's fork, a sub-team's and one with no window included");
    assert_eq!(p.kept, [
        ("gone-2".to_string(), Kept::MemberGone("squad/gone".into())),
        ("helper".into(), Kept::Joined),
        ("moved".into(), Kept::Moved { member: "squad/dev".into(), now: "ops".into() }),
        ("left".into(), Kept::Moved { member: "squad/dev".into(), now: String::new() }),
        ("guest".into(), Kept::OtherTeam("ops/run".into())),
    ]);
    let few = plan("squad", &["dev"]);
    assert_eq!((few.forks, few.kept), (p.forks.clone(), vec![]), "no window: the forks are planned all the same, the kept need no word");
    assert!(p.restart.is_empty() && p.stop.is_empty() && p.spawn.is_empty(), "a fork is never stopped because its member is gone, and holds no slot");
    let other = plan("ops", LIVE);
    assert_eq!(other.forks, Vec::<String>::new(), "a fork moved into a team is not restarted by it: that team does not define it");
    assert_eq!(other.kept, [("moved".to_string(), Kept::OtherTeam("squad/dev".into())), ("guest".into(), Kept::Moved { member: "ops/run".into(), now: "squad".into() })]);
}

#[test]
fn only_names_a_fork_and_a_narrowed_restart_says_nothing_of_the_kept() {
    let p = only_names(plan("squad", LIVE), &["dev-2-2".to_string(), "helper".to_string(), "dev-3".to_string()]);
    assert_eq!(p, TeamPlan { forks: vec!["dev-2-2".into(), "dev-3".into()], ..Default::default() }, "a kept agent is named in vain");
}
