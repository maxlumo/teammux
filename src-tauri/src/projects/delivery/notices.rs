//! The notices a team's members are typed when its roster changes at runtime (boards #382, #384), moved verbatim
//! out of delivery.rs (board #261: a move-only commit, so that file does not grow); and the texts of the notices a
//! sender is typed about an unconfirmed line (boards #437, #41), moved verbatim the same way (board #276).
use super::NOTICE_SENDER;

/// What a team's CURRENT members are told when an agent JOINS their team at
/// runtime (board #382, reviewer P1-B on 56a3ad44). They are not
/// re-materialized (their prompts keep the roster they were started with),
/// and the room's `[tmm] spawned … — joined team` line never reaches them:
/// `context_noise` drops every `[tmm]` row from the team context. So the
/// join is TYPED to each of them, once, in the stamped RESULT shape the
/// offline notice uses (`[tmm chat <stamp>] tmm: [reply] …`, see
/// `offline_notice`): it asks nothing, so it opens no reply edge, and the
/// agent's answer to it is not taken for an answer to anyone. Names the
/// joiner, its backend, who started it, that the team's definition does not
/// list it, and how to address it; its brief, if any, on one line.
pub fn join_notice(joiner: &str, team: &str, backend: &str, by: &str, brief: &str, stamp: &str) -> String {
    joined_notice(joiner, team, backend, "started", by, brief, stamp)
}

/// `join_notice` for an agent that was already running and was MOVED into
/// the team (board #384): the same line, saying who moved it, not who
/// started it (it may have been started long before, by someone else).
pub fn moved_in_notice(joiner: &str, team: &str, backend: &str, by: &str, stamp: &str) -> String {
    joined_notice(joiner, team, backend, "moved in", by, "", stamp)
}

fn joined_notice(joiner: &str, team: &str, backend: &str, how: &str, by: &str, brief: &str, stamp: &str) -> String {
    let who = if by.trim().is_empty() { "human" } else { by.trim() };
    // An agent whose backend is not known (a stopped one moved by the CLI has
    // no pane to read) is "an agent", never "a  agent".
    let what = if backend.trim().is_empty() { "an agent".to_string() } else { format!("a {} agent", backend.trim()) };
    let mut line = format!(
        "[tmm chat {stamp}] {NOTICE_SENDER}: [reply] @{joiner} joined your team {team}: {what} {how} by {who}; the team's definition does not list it (a team restart leaves it running). Address it with tmm send \"@{joiner} …\"."
    );
    let flat = brief.split_whitespace().collect::<Vec<_>>().join(" ");
    if !flat.is_empty() {
        let cut: String = flat.chars().take(120).collect();
        let more = if flat.chars().count() > 120 { "…" } else { "" };
        line += &format!(" Its brief: {cut}{more}");
    }
    line
}

/// What the MOVED agent is told when its runtime team changes (board #384,
/// the Hub's drag / "Move to team" / `tmm agent team`): where it is now, who
/// its teammates are (each with its role in the team's definition, if any),
/// and, plainly, that its prompt changes at its next start, not now (its
/// running CLI is neither rewritten nor restarted). The stamped result shape
/// of `join_notice`: it asks nothing. `team` "" = it left `left` and is
/// standalone; `mates` are (window, role).
pub fn moved_notice(agent: &str, team: &str, left: &str, mates: &[(String, String)], stamp: &str) -> String {
    let head = format!("[tmm chat {stamp}] {NOTICE_SENDER}: [reply]");
    if team.is_empty() {
        return format!(
            "{head} @{agent}: you left team {left} and are standalone now. Your prompt still describes the team until your next start, when its team section is dropped."
        );
    }
    let list = if mates.is_empty() {
        "nobody else yet".to_string()
    } else {
        mates.iter().map(|(w, r)| {
            let r = r.split_whitespace().collect::<Vec<_>>().join(" ");
            if r.is_empty() { format!("@{w}") } else { format!("@{w} ({})", r.chars().take(60).collect::<String>()) }
        }).collect::<Vec<_>>().join(", ")
    };
    format!(
        "{head} @{agent}: you were moved into team {team} at runtime (its definition does not list you). Your teammates: {list}. Your prompt changes at your next start; until then this is how you know the team."
    )
}

/// What a team's CURRENT members are told when an agent LEAVES their team at
/// runtime (board #384): the counterpart of `join_notice`, same shape.
pub fn left_notice(agent: &str, team: &str, stamp: &str) -> String {
    format!("[tmm chat {stamp}] {NOTICE_SENDER}: [reply] @{agent} left your team {team}; it is no longer your teammate.")
}

/// WHO IS TOLD (board #271, ruling 271-3 (1)): the sender a pane notice about `msg` goes to, when one of its lines
/// was not confirmed, not delivered, or may be lost: none for a final reply's RETURN (`when_idle::is_return`, by
/// the ids only the server makes: its sender is the agent that just ended its turn, and a notice would open
/// another), for the person (no pane: the room is where they read) and for a message with no sender. The ONE place:
/// the sweep, #219's retire and a kill's in-flight take build their notice items only through it, while their room
/// lines name every message as before (pinned by `notice_pin_tests`).
pub(crate) fn told(msg: &crate::projects::store::HubMsg) -> Option<&str> {
    let sender = msg.sender.as_str();
    (!super::when_idle::is_return(msg) && sender != crate::address::HUMAN && !sender.is_empty()).then_some(sender)
}

/// The messages a kill's in-flight take read (board #41), as its room line names them, `all`, and as `told` sends
/// their senders a notice, `told`: each `(sender, when)`.
#[derive(Default)]
pub(crate) struct Named {
    pub(crate) all: Vec<(String, String)>,
    pub(crate) told: Vec<(String, String)>,
}

/// Read each of `ids` in `room` (`Err` on a failed read, a message no longer there left out) into `Named`.
pub(crate) fn named(room: &str, ids: &[String], when: impl Fn(&crate::projects::store::HubMsg) -> String) -> Result<Named, String> {
    let mut out = Named::default();
    for id in ids {
        if let Some(m) = super::super::with_store(|s| s.hub_message_by_id(room, id))? {
            out.all.push((m.sender.clone(), when(&m)));
            if let Some(sender) = told(&m) {
                out.told.push((sender.to_string(), when(&m)));
            }
        }
    }
    Ok(out)
}

/// The ONE line a sending agent's pane gets for its unconfirmed messages
/// (board #437), in the stamped RESULT shape that asks nothing of the reply
/// edge (`address::requesters`, as #347's offline notice). The same facts as
/// the room line, and no remedy that could do harm: no resend on its own,
/// and a person is the one who looks at the pane.
pub fn unconfirmed_notice(items: &[(&str, &str)], stamp: &str) -> String {
    let what: Vec<String> = items.iter().map(|(to, when)| format!("{when} to @{to}")).collect();
    let (msgs, they, it) = if items.len() == 1 { ("message", "it may be waiting in its composer", "it") } else { ("messages", "they may be waiting in their composers", "them") };
    format!(
        "[tmm chat {stamp}] {NOTICE_SENDER}: [reply] unconfirmed — no confirmation was seen for your {msgs} of {}; {they}, or the confirmation is late. Do not resend {it} because of this alone; if it matters, ask @human to look.",
        what.join(", "),
    )
}

/// The one line an agent sender's pane gets for it (board #41), in the stamped RESULT shape
/// that asks nothing of the reply edge (#347, #437).
pub fn may_be_lost_notice(recipient: &str, why: &str, whens: &[String], stamp: &str) -> String {
    let (msgs, it) = if whens.len() == 1 { ("message", "it") } else { ("messages", "them") };
    format!(
        "[tmm chat {stamp}] {NOTICE_SENDER}: [reply] unconfirmed — your {msgs} of {} to @{recipient} may be lost: @{recipient} was {why} mid-turn, and nothing can confirm {it} reached it, so {it} was not typed again. Resend {it} if it still matters.",
        whens.join(", "),
    )
}

/// The one line a repeating wake's SETTER is typed at the first skip of a run (board #297, ruling 297-1 (6) form
/// (a)), only when it is not a recipient of the wake: the room line's words, in the stamped RESULT shape that asks
/// nothing of the reply edge. `what` is `#N (every 30m: first line)`, `word` the skip word.
pub fn wake_skipped_notice(what: &str, word: &str, id: i64, stamp: &str) -> String {
    format!("[tmm chat {stamp}] {NOTICE_SENDER}: [reply] your repeating wake {what} {word}. It stays set and comes again at its next time; later skips in a row are not said again (tmm wake list; cancel: tmm wake cancel {id}).")
}

/// The one line an agent is typed when the PERSON cancels its repeating wake (board #297, ruling 297-1 (7)).
pub fn wake_cancelled_notice(what: &str, stamp: &str) -> String {
    format!("[tmm chat {stamp}] {NOTICE_SENDER}: [reply] your repeating wake {what} was cancelled by the person; it will not come again.")
}
