//! The routed delivery of one stored message to the live managed agents it names, and the report of those it did
//! not reach (boards #347, #112, #116), moved out of hub_rpc.rs (board #261, so that file does not grow). Who a
//! message reaches (`resolve`) and the line each is typed (`typed_line`) are one reading, shared by the roads that
//! record a message first and deliver it after (`deliver_routed_with`) and by a post that holds its rows in its own
//! transaction (`posted`).
use super::*;

/// One delivery as the routed path takes it: what is said, by whom, in which
/// session and room, after which room message (the team-context edge), and
/// to whom. `to` is read from the body by `deliver_mentions`, given by
/// `deliver_to`.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) struct Routed<'a> {
    pub(super) session: &'a str,
    pub(super) from: &'a str,
    pub(super) body: &'a str,
    pub(super) room: &'a str,
    pub(super) before_seq: Option<i64>,
    pub(super) msg_id: &'a str,
    /// A fired wake or a detached post may reach its own sender (#285).
    pub(super) to_sender: bool,
    pub(super) names: crate::address::Names,
    pub(super) to: Vec<String>,
    /// The recipients' lifetime when the caller resolved it (board #116).
    pub(super) home: Option<String>,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) fn deliver_routed_with(
    r: Routed<'_>,
    list_panes: impl FnOnce(&str) -> Result<Vec<crate::tmux::TmuxPane>, String>,
) -> (Vec<String>, Vec<(String, &'static str)>) {
    let Routed { session, from, body, room, before_seq, msg_id, to_sender, names, to: mentions, home: given_home } = r;

    if mentions.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let reach = match resolve(session, from, &mentions, to_sender, list_panes) {
        Reach::Found(reach) => reach,
        Reach::Unreached { ws, checked } => return (Vec::new(), offline_report(session, room, from, &mentions, &[], ws.as_deref(), checked)),
    };
    let (history, history_clipped) = if reach.needs_context {
        let page = crate::projects::rooms::history_page(room, before_seq, TEAM_CONTEXT_HISTORY_LIMIT);
        let hidden: std::collections::HashSet<String> =
            crate::projects::archived_ids(room).into_iter().collect();
        let messages: Vec<serde_json::Value> = page
            .get("messages")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        (
            route_chat_history_hiding(&messages, &reach.managed_names, &hidden),
            page.get("has_more").and_then(|v| v.as_bool()).unwrap_or(false),
        )
    } else {
        (Vec::new(), false)
    };
    // Who was FOUND: a live managed pane that a mention matched. Whether the
    // one delivery path then typed the line, held it for a busy queue-mode
    // agent (#257) or had it refused by the pane (copy mode, #250) is
    // `deliver`'s to say — the last has its own `undelivered` warn — so none
    // of the three makes a found agent "offline". Deriving offline from "not
    // accepted" reported a live agent whose pane merely refused as `stopped`
    // (review P1-A, 02:30).
    let mut found: Vec<String> = Vec::new();
    let mut refused: Vec<(String, &'static str)> = Vec::new();
    for t in &reach.targets {
        let line = typed_line(&names, from, body, t, &history, history_clipped);
        // The one delivery path (board #257): typed now, or — for a busy
        // queue-mode agent — held and typed combined at its turn's end. The
        // context is computed HERE, at the line's own moment, so held lines'
        // deltas abut instead of overlapping. Typed is not confirmed: the
        // agent's userPromptSubmit echo settles it, and a pane that refused
        // it (#250, copy mode) is said in the feed.
        found.push(t.window.clone());
        // The recipient's LIFETIME as resolved here (board #116): the line is
        // typed, or held, for this agent only, never for a same-name agent
        // created before the keys. A composer line is addressed to a NAME, so
        // it is bound to whoever holds the name as it is resolved here; a
        // lifetime that cannot be read refuses it, said (#116 F1).
        match crate::projects::delivery::bind_lifetime(session, &t.window, given_home.as_deref()) {
            Ok(home) => {
                crate::projects::delivery::deliver_for(session, &t.window, &t.target, &line.text, line.ask_at, msg_id, home.as_deref());
            }
            Err(why) => {
                crate::projects::telemetry::record_undelivered(session, &t.window, &crate::address::shown(&line.text, line.ask_at), why.reason());
                refused.push((t.window.clone(), why.word()));
            }
        }
    }
    // A mention that matched no live managed agent is SAID (board #347,
    // owner: "当这个 agent 不在会话，或者停止什么的时候要返回一个 warning，提示
    // agent 不在线"). It used to be dropped in silence, which reads exactly
    // like a delivery that landed — the sender waits for an answer that
    // cannot come. `offline_report` writes the record and tells the sender's
    // pane; `tmm send` prints the same words on stderr from the list this
    // returns. The `declared` half inside it — which of these names this
    // project HAS a managed home for — is what separates a stopped teammate
    // from a name that was never here.
    let mut offline = offline_report(session, room, from, &mentions, &found, reach.ws.as_deref(), true);
    // A found agent whose bind refused the line (#116) is answered with its
    // own word, `gone` or `unchecked`: it was not typed or held.
    offline.extend(refused);
    (found, offline)
}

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

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) fn resolve(
    session: &str,
    from: &str,
    mentions: &[String],
    to_sender: bool,
    list_panes: impl FnOnce(&str) -> Result<Vec<crate::tmux::TmuxPane>, String>,
) -> Reach {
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
        mentions.iter().any(|name| name == &pane.window_name || name == "all")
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
        let matched = mentions.iter().any(|m| m == &p.window_name || m == "all");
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
/// `undelivered` warn and nothing is retried.
///
/// `checked` is whether tmux could answer at all. When it could not, no
/// name is called stopped: `declared` is withheld and every name reads
/// `unchecked`.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) fn offline_report(
    session: &str, room: &str, from: &str, mentions: &[String], found: &[String],
    ws: Option<&str>, checked: bool,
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
    crate::projects::deliver_chat_line(session, from, &notice);
    offline.into_iter().map(|(name, why)| (name.to_string(), why)).collect()
}

/// Deliver a STORED row through the one delivery path (`deliver_mentions`, or the routed path when a person
/// confirmed the set, board #112): the row, with `offline` (#347) when a mention reached no pane, and the names a
/// live managed pane was found for. Moved out of `post_and_deliver_routed` (board #257); since board #261 a post
/// holds its rows in its own transaction (`posted`), and this delivers the roads that record first (board note
/// --notify).
pub(super) fn deliver_stored(session: &str, room: &str, from: &str, body: &str, detached: bool, to: Option<Vec<String>>, mut msg: serde_json::Value) -> (serde_json::Value, Vec<String>) {
    let seq = msg.get("seq").and_then(|v| v.as_i64());
    let id = msg.get("id").and_then(|v| v.as_str()).unwrap_or_default().to_string();
    let (found, offline) = match to {
        None => deliver_mentions(session, from, body, room, seq, &id, detached),
        Some(to) => {
            let names = crate::projects::names::names(session);
            deliver_routed_with(Routed { session, from, body, room, before_seq: seq, msg_id: &id, to_sender: detached, names, to, home: None }, crate::tmux::list_panes)
        }
    };
    with_offline(&mut msg, &offline);
    (msg, found)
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
