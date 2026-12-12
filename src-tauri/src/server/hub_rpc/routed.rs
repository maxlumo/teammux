//! Who a message reaches (`resolve`), the line each is typed (`typed_line`) and the report of those it did not
//! reach (`offline_report`; boards #347, #112, #116), moved out of hub_rpc.rs (board #261, so that file does not
//! grow). One reading for every road that records a message: each holds its rows in its own transaction through
//! `posted` (board #267), and the routed loop that delivered a message recorded first is gone with its last road.
use super::*;

/// Who a message reaches, resolved from tmux and the project BEFORE anything is typed (board #261: and before a
/// post's transaction, which may hold no tmux call): the live managed agent panes its mentions match, each once, in
/// pane order.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) enum Reach {
    /// Nobody could be looked for: the project read failed (`ws` None, not `checked`), or tmux could not list the
    /// session (`checked`: it said the session is not there).
    Unreached { ws: Option<String>, checked: bool },
    Found(Resolved),
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) struct Resolved {
    pub(super) ws: Option<String>,
    /// The session's managed windows, which the team context's history is routed against.
    pub(super) managed_names: Vec<String>,
    /// Whether a recipient is a Team agent, so its line carries the room's context.
    pub(super) needs_context: bool,
    pub(super) targets: Vec<Target>,
}

/// One recipient found: its window, its pane, and whether it is in a team.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) struct Target {
    pub(super) window: String,
    pub(super) target: String,
    team: bool,
}

/// How `resolve` reads its names: as a message's MENTIONS (`all` is everyone), or as EXACT agent names, each a
/// window of that name and nothing else (a final reply's requesters, board #271: an element of the reply edge is
/// never routing syntax).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Expand {
    Mentions,
    Exact,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) fn resolve(
    session: &str,
    from: &str,
    mentions: &[String],
    to_sender: bool,
    expand: Expand,
    list_panes: impl FnOnce(&str) -> Result<Vec<crate::tmux::TmuxPane>, String>,
) -> Reach {
    let everyone = |name: &str| expand == Expand::Mentions && name == "all";
    use crate::projects::agents;
    // A failed project read (board #118) is a tmux that could not be asked: every
    // mention `unchecked`, nothing typed.
    let ws = match crate::projects::project_for_session(session) {
        Ok(project) => project.map(|p| p.path),
        Err(_) => return Reach::Unreached { ws: None, checked: false },
    };
    // A session we cannot list is a session that typed NOTHING, so every
    // mention is unreachable and the sender must still hear it (board #347
    // review P1-B: the whole session being stopped was the one case that
    // stayed silent). `offline_report` runs with no panes and no deliveries.
    let panes = match list_panes(session) {
        Ok(panes) => panes,
        // Two different facts (review P1-A, 02:30): tmux SAYS the session is
        // not there — then every declared name is honestly `stopped` — or
        // tmux could not be asked at all, and then we cannot call anyone
        // stopped, only `unchecked`.
        Err(e) => return Reach::Unreached { checked: crate::tmux::session_confirmed_absent(&e), ws },
    };
    let managed_names: Vec<String> = panes
        .iter()
        .filter(|pane| crate::projects::is_managed_in(ws.as_deref(), &pane.window_name))
        .map(|pane| pane.window_name.clone())
        .collect::<std::collections::HashSet<_>>()
        .into_iter()
        .collect();
    let needs_context = panes.iter().any(|pane| {
        mentions.iter().any(|name| name == &pane.window_name || everyone(name))
            && crate::projects::team_of(ws.as_deref(), &pane.window_name).is_some()
    });
    let mut seen = std::collections::HashSet::new();
    let mut targets = Vec::new();
    for p in &panes {
        if !seen.insert(p.window) || !p.active {
            continue;
        }
        let is_agent = agents::detect_pane(ws.as_deref(), p).is_some();
        // The sender is skipped: a line is never typed back into the pane
        // that sent it. A fired wake is the one exception (`to_sender`,
        // board #275): an agent that scheduled "@me later" must be woken;
        // so is a post the CLI found detached from the sender's turn (#285).
        if !is_agent || (p.window_name == from && !to_sender) {
            continue;
        }
        // MANAGED windows only. `@all` would otherwise type into a kiro the user
        // started by hand in this directory — the app does not own that session,
        // and injecting a chat line into it is not ours to do. Same gate as
        // hub_agents' participant list and the stop-hook auto-post.
        if !crate::projects::is_managed_in(ws.as_deref(), &p.window_name) {
            continue;
        }
        let matched = mentions.iter().any(|m| m == &p.window_name || everyone(m));
        if !matched {
            continue;
        }
        let team = crate::projects::team_of(ws.as_deref(), &p.window_name).is_some();
        targets.push(Target { window: p.window_name.clone(), target: format!("{}:{}.{}", session, p.window, p.pane), team });
    }
    Reach::Found(Resolved { ws, managed_names, needs_context, targets })
}

/// The line one recipient is typed. The stamp is for the agent, not for us: a CLI reads this line inside a
/// conversation that may have been idle for hours, and "when was this said" is context it otherwise has no way to
/// recover — its own clock only tells it `now`. Local wall time, minute precision; seconds would be noise in a chat
/// line. What is TYPED shows current labels (board #20): the sender and the body's addresses. The stored row keeps
/// what was said.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) fn typed_line(names: &crate::address::Names, from: &str, body: &str, t: &Target, history: &[RoutedChat], clipped: bool) -> crate::address::Typed {
    let context = if t.team { team_context(history, &t.window, clipped, names) } else { None };
    delivered_chat_line(names.shown(from), &names.show_body(body), context.as_deref())
}

/// Say which mentions matched no live managed agent, and return them for the
/// caller's own answer (board #347). Two channels, because they reach
/// different readers: one room line per name — the record, which the feed
/// and `tmm log` show — and ONE line typed into the SENDER's pane, which is
/// the only thing that reaches an agent sender (the team context drops every
/// `[tmm]` row and a Team agent's delta excludes its own messages: review
/// P1-A). A human or a UI sender has no pane, and `deliver_chat_line` is
/// quiet about that; a sender pane that refuses the notice gets the ordinary
/// `undelivered` warn and nothing is retried. The notice is the last step
/// of `typing` (board #263: typed after the rows, after the answer on a road
/// that answers first).
///
/// `checked` is whether tmux could answer at all. When it could not, no
/// name is called stopped: `declared` is withheld and every name reads
/// `unchecked`.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[allow(clippy::too_many_arguments)]
pub(super) fn offline_report(
    session: &str, room: &str, from: &str, mentions: &[String], found: &[String],
    ws: Option<&str>, checked: bool, typing: &mut super::posted::Typing,
) -> Vec<(String, &'static str)> {
    let declared: Vec<String> = mentions
        .iter()
        .filter(|name| crate::projects::is_managed_in(ws, name))
        .cloned()
        .collect();
    let offline = crate::projects::delivery::offline_mentions(
        mentions, found, checked.then_some(declared.as_slice()), from,
    );
    if offline.is_empty() {
        return Vec::new();
    }
    for (name, why) in &offline {
        // Posted under the SENDER's name with no recipients, which is what
        // the feed's `offline` row reads. Addressing it to the sender looked
        // like the way to reach them and is the way to hide it: `team_context`
        // takes the newest row whose `to` holds the target as that target's
        // delivery cursor, so the delta would start AFTER the warning (and
        // would drop a row whose `from` is the target anyway). The sender's
        // pane gets its own copy below instead.
        let _ = crate::projects::rooms::post(
            room,
            from,
            &crate::projects::delivery::offline_line(name, why, from),
        );
    }
    let notice = crate::projects::delivery::offline_notice(&offline, &stamp_now());
    let _ = typing.notice(session, from, notice);
    offline.into_iter().map(|(name, why)| (name.to_string(), why)).collect()
}

/// The answer carries the names a mention did not reach, so the CALLER can say it where its user is looking —
/// `tmm send` on stderr (#347).
pub(super) fn with_offline(msg: &mut serde_json::Value, offline: &[(String, &'static str)]) {
    if offline.is_empty() {
        return;
    }
    let rows: Vec<serde_json::Value> = offline.iter().map(|(name, why)| serde_json::json!({ "name": name, "why": why })).collect();
    if let Some(obj) = msg.as_object_mut() {
        obj.insert("offline".into(), serde_json::Value::Array(rows));
    }
}
