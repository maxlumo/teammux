//! hub_* RPC dispatch: the project hub (agents-v2). One chat room per project
//! (bus room `proj:<session>`), agent status declarations, and derived agent
//! states. This is the server side of the `tmm` CLI — the CLI-only message
//! substrate from docs/exec-plans/agents-v2.md (§4.1/§4.4): what an agent SAYS
//! arrives here via tmm; what we OBSERVE arrives via hooks into
//! projects::telemetry, and `hub_agents` joins the two at read time.
//!
//! Desktop-only in effect: everything needs state.db (the projects module,
//! desktop-gated — messages live in its `hub_msgs` table since board #107),
//! so mobile answers method-not-found and clients degrade gracefully.

use super::rpc::{param, Request, Response, RpcError};
#[cfg(any(target_os = "android", target_os = "ios"))]
use super::rpc::ERR_METHOD_NOT_FOUND;

/// Bus room for a project's hub chat.
///
/// Recorded ON THE PROJECT (schema v8) rather than derived from the session
/// name, because the session name can now change: renaming a project renames its
/// tmux session, and a room id derived from it would have left the conversation
/// behind. `proj:<session>` stays the FALLBACK — it is what every room created
/// before v8 is called, and what an untracked session gets.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) fn project_room(session: &str) -> Result<String, String> {
    crate::projects::rooms::session_room(session)
}

/// The ask RPCs (board #106).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) mod asks;
/// The dashboard read (board #108).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) mod dashboard;
/// The board hand-off's brief: both forms and "has held it" (boards #377, #120).
mod brief;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod release;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use brief::{board_assign_brief, board_assign_pointer};
use brief::BRIEF_KIND;
#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
use brief::board_assign_notes;

/// The hub dispatcher proper (board #146): every arm is a `Result`, so a
/// missing param or a store error is a `?` with its wire code already chosen
/// (`RpcError`), and `handle_hub_request` below is the one place a
/// `Response` is built (`Response::from_outcome`). Arm order and every message are exactly what the
/// inline `match … return Response::err` shape produced.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn dispatch_hub(req: &Request, notifications: Option<&crate::agent_notifications::AgentNotificationHub>) -> Result<serde_json::Value, RpcError> {
    use crate::projects::rooms;
    use crate::projects::telemetry;

    let p = &req.params;
    // The one method that is about EVERY room: when did we last talk in each?
    // It answers before the session gate below, because it has no session to
    // resolve — the sidebar asks it once to order the whole project list.
    if req.method == "hub_rooms" {
        // The sidebar's summary read: newest message per room AND every
        // hook-known window's derived state, keyed "<session>:<window>". Both
        // are about EVERY project, which is why this answers before the
        // session gate below.
        let mut states = serde_json::Map::new();
        for (s, w, st) in crate::projects::telemetry::all_states() {
            states.insert(format!("{s}:{w}"), serde_json::Value::String(st));
        }
        return Ok(serde_json::json!({ "rooms": crate::projects::rooms::room_latest(), "states": states }));
    }
    // The unread summary of every room the client asks about (board #322):
    // `{rooms: {"<room>": {seq} | {ts}}}` — the reader's watermark, seq when
    // it has one, a legacy ts otherwise — answers `{rooms: {"<room>": {count,
    // first_seq, last_seq}}}` over the messages `rooms::news_kind` calls news.
    // A room with none is absent. Like `hub_rooms`, it is about many rooms,
    // so it answers before the session gate.
    //
    // The server's read mark (board #334, `hub_read`) is the shared truth:
    // the watermark is the LATER of it and the client's cached one (a fresh
    // client sends `{}` and inherits the server's; a cached mark not yet
    // ACKed still counts for this client), and `marks` answers the PERSISTED
    // mark of every asked room that has one — never that effective max — so
    // the client's cache follows another client's reading.
    if req.method == "hub_unread" {
        let mut out = serde_json::Map::new();
        let mut marks = serde_json::Map::new();
        if let Some(asked) = p.get("rooms").and_then(|v| v.as_object()) {
            for (room, mark) in asked.iter().take(256) {
                let mut seq = mark.get("seq").and_then(|v| v.as_i64()).filter(|n| *n > 0);
                let mut ts = mark.get("ts").and_then(|v| v.as_i64()).unwrap_or(0);
                // The client's cached mark is validated at the door: a seq or
                // ts past the room's newest message cannot be a real read (a
                // cache from a wiped or another database), so it is DROPPED,
                // not clamped — clamped, a cache that keeps re-sending it
                // would hide every next message as it arrives.
                let Some((head_seq, head_ts)) = rooms::room_head(room) else { continue };
                seq = seq.filter(|n| *n <= head_seq);
                if ts > head_ts {
                    ts = 0;
                }
                if let Some((s, t)) = rooms::read_mark(room) {
                    // A legacy ts-only client mark is first resolved to the
                    // room's seq (the newest message at or before it), THEN
                    // compared: a newer legal ts must not lose to the seq.
                    let client = seq.or_else(|| (ts > 0).then(|| rooms::seq_at_or_before(room, ts)).flatten());
                    seq = Some(client.map_or(s, |c| c.max(s)));
                    marks.insert(room.clone(), serde_json::json!({ "seq": s, "ts": t }));
                }
                if let Some(sum) = rooms::unread(room, seq, ts) {
                    out.insert(room.clone(), sum);
                }
            }
        }
        return Ok(serde_json::json!({ "rooms": out, "marks": marks }));
    }
    // The human read a room (board #334): `{rooms: {"<room>": {seq} | {ts}}}`
    // moves each room's ONE server-side mark forward — resolved by the server
    // to a real message (a seq clamped to the room's newest, a legacy ts to
    // the newest message at or before it), never backwards — and answers the
    // PERSISTED marks, which are the client's ACK. The Hub calls it when a
    // room is read and re-sends it until ACKed. `tmm` never calls it: an
    // agent reading the room is not the human reading it. Many rooms, so it
    // answers before the session gate.
    if req.method == "hub_read" {
        let mut marks = serde_json::Map::new();
        if let Some(asked) = p.get("rooms").and_then(|v| v.as_object()) {
            for (room, mark) in asked.iter().take(256) {
                let seq = mark.get("seq").and_then(|v| v.as_i64()).filter(|n| *n > 0);
                let ts = mark.get("ts").and_then(|v| v.as_i64()).unwrap_or(0).max(0);
                if seq.is_none() && ts == 0 {
                    continue;
                }
                if let Some((s, t)) = rooms::mark_read(room, seq, ts).map_err(RpcError::Internal)? {
                    marks.insert(room.clone(), serde_json::json!({ "seq": s, "ts": t }));
                }
            }
        }
        return Ok(serde_json::json!({ "rooms": marks }));
    }
    // The board twin of `hub_rooms`: issue counts per column for EVERY
    // project's board, one grouped read (board #39) — the Board sidebar
    // shows per-project counts and hides empty boards, and a per-project
    // `hub_board_list` walk is the N+1 this exists to prevent. No `session`
    // param by design, so it answers before the session gate like the other
    // all-rooms reads; same authenticated reader as everything here.
    if req.method == "hub_board_counts" {
        return Ok(crate::projects::board_counts().map_err(RpcError::Internal)?);
    }
    // Every room's open-ask count in one grouped read (board #108): about
    // every room, like the board counts, so before the session gate.
    if req.method == "hub_ask_counts" {
        return dashboard::ask_counts();
    }
    let asked = param(p, "session")?;
    // Resolve the caller's session name to the project's CURRENT one, ONCE, here.
    // Renaming a project renames its tmux session, but a running agent carries
    // `TMM_PROJECT` from the moment it started — and half of these methods reach
    // straight into tmux (`window_of_agent`, `list_panes`), where a stale name
    // finds nothing. Measured the hard way: right after a rename, a tmm call
    // answered "no window named 'builder-2' in session 'tmm-tasks'" — the deaf
    // agent again, one layer below the project lookup that already handled it.
    // ONE read (`projects::resolve_session`, board #118): a failed read is this
    // request's -32603 for every method; the methods reuse its row.
    let crate::projects::Resolved { session: current, room, project } =
        crate::projects::resolve_session(asked).map_err(|e| RpcError::Internal(format!("project lookup failed: {e}")))?;
    let session: &str = &current;
    let ws_of_project = project.as_ref().map(|proj| proj.path.clone());

    match req.method.as_str() {
        // Post to the project chat. `from` is the agent name (tmm exports
        // TMM_AGENT) or "human" for the operator.
        // A SLASH COMMAND is for the CLI, not for the model. `/model`, `/clear`,
        // `/compact`, `/tools` are things the agent's TUI interprets, and only
        // when they are the whole line — delivered the normal way, prefixed with
        // `[tmm chat …] human:`, they arrive as ordinary prose and the model
        // answers them instead of the CLI running them (owner, 2026-08-19: "支持
        // /命令 这个直接发送 不加消息时间戳之类的").
        //
        // So this path types the text VERBATIM into the agent's pane: no stamp,
        // no sender, no @address. It is recorded in the room as a lifecycle line
        // (`[tmm] `) rather than a message, because it is an instruction to a
        // program, not something said to a person — and record-only, so the
        // mention scanner never sees it.
        "hub_command" => {
            let agent: &str = &live_agent(session, p)?;
            let text = param(p, "text")?.trim();
            if !text.starts_with('/') {
                return Err(RpcError::InvalidParams("a command must start with '/'".into()));
            }
            // Who sent it (board #274): the composer omits it (the human),
            // `tmm send "@bob /compact"` passes the calling agent. `all` skips
            // the sender: typed now, it would land in the very turn that sent it.
            // A command to ITSELF passes only `delivery::self_command` (#67).
            let from = p.get("from").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).unwrap_or("human");
            let ws = ws_of_project.clone();
            let panes = crate::tmux::list_panes(session).unwrap_or_default();
            // The room line's id exists before the typing (board #264): each
            // receipt row carries it, and an echo can race the post.
            let msg_id = uuid::Uuid::new_v4().to_string();
            let (name, args) = match text.split_once(char::is_whitespace) {
                Some((n, a)) => (n, a.trim()),
                None => (text, ""),
            };
            // Board #45: held for each target's idle edge instead of typed now.
            let when_idle = p.get("when_idle").and_then(|v| v.as_bool()).unwrap_or(false);
            let mut waiting: Vec<(String, i64)> = Vec::new();
            let mut sent: Vec<String> = Vec::new();
            let mut refused: Vec<String> = Vec::new();
            // Other windows an app-run command could not reach (board #411): said on the room line.
            let mut notes: Vec<String> = Vec::new();
            let mut app_refused: Vec<String> = Vec::new();
            let mut seen = std::collections::HashSet::new();
            for pane in &panes {
                if !seen.insert(pane.window) || !pane.active {
                    continue;
                }
                if (agent != "all" && pane.window_name != agent) || (agent == "all" && pane.window_name == from) {
                    continue;
                }
                // Same managed-only gate as delivery: typing into a window the
                // user started by hand is not ours to do, and typing a slash
                // command into a SHELL would execute a stray path.
                if !crate::projects::is_managed_in(ws.as_deref(), &pane.window_name) {
                    continue;
                }
                let target = format!("{}:{}.{}", session, pane.window, pane.pane);
                let backend = crate::projects::agents::detect_pane(ws.as_deref(), pane)
                    .and_then(|a| crate::backends::Backend::parse(a.backend));
                if pane.window_name == from { crate::projects::delivery::self_command(from, backend, name, when_idle).map_err(RpcError::InvalidParams)?; }
                // A command the APP runs for this backend (board #411: dsh has
                // none of its own, so `/model`, `/effort` and `/new` change its
                // definition or its session, and the next turn is the changed
                // one) is not typed: a `/word` in a dsh pane is a task for the
                // model. Its refusal is this window's, like a refused typing.
                if let (Some(b), Some(ws)) = (backend, ws.as_deref()) {
                    // An app-run command is no keystroke: it cannot wait for
                    // the CLI's idle edge, and is never run behind one.
                    if when_idle && b.app_command(name, args).is_some() {
                        refused.push(format!("{}: {name} is run by the app at once, so --when-idle does not apply", pane.window_name));
                        continue;
                    }
                    if let Some(parsed) = b.app_command(name, args) {
                        // A refusal of the command's own arguments, or a profile it could not
                        // update, answers the caller: it is no undelivered chat line.
                        match parsed.and_then(|cmd| crate::projects::live_config::run(ws, &pane.window_name, b, cmd)) {
                            Ok(done) => {
                                sent.push(pane.window_name.clone());
                                // Said exactly: THIS window is applied; these others of its definition are not.
                                if !done.others_unapplied.is_empty() {
                                    notes.push(format!("{} applied; not updated: {}", pane.window_name, done.others_unapplied.join("; ")));
                                }
                            }
                            // No undelivered row exists for a command the app ran: a failure that
                            // other targets outlive is carried by the room line and the answer.
                            Err(e) => {
                                refused.push(format!("{}: {}", pane.window_name, e.trim()));
                                app_refused.push(format!("{}: {}", pane.window_name, e.trim()));
                            }
                        }
                        continue;
                    }
                }
                // Board #45: held in the window's one deliveries queue and typed
                // alone at its idle edge (`delivery::command_when_idle`), which
                // also waits out a restore hold or a start instead of refusing.
                if when_idle {
                    match crate::projects::delivery::command_when_idle(session, &pane.window_name, &target, text, &msg_id) {
                        Ok(crate::projects::delivery::WhenIdle::Typed) => sent.push(pane.window_name.clone()),
                        Ok(crate::projects::delivery::WhenIdle::Waiting(id)) => waiting.push((pane.window_name.clone(), id)),
                        Err(e) => refused.push(format!("{}: not held: {}", pane.window_name, e.trim())),
                    }
                    continue;
                }
                // A window a restore made and has not seen ready (board #422
                // round 3) may still be a shell: a /word typed there runs a
                // path. Refused for that window, like a refused typing; so is one whose CLI exited to it (#77).
                if crate::projects::restore_hold::held(session, &pane.window_name) || crate::projects::exited::not_running(session, &pane.window_name) {
                    refused.push(format!("{}: {}", pane.window_name, if crate::projects::exited::not_running(session, &pane.window_name) { crate::projects::exited::held_reason(session, &pane.window_name) } else { "restoring, not ready".to_string() }));
                    continue;
                }
                // The receipt, recorded BEFORE typing like every delivery:
                // only where this backend declares what its prompt hook
                // echoes for a command (`Backend::command_echo`).
                let receipt = backend
                    .and_then(|b| b.command_echo(name, args))
                    .and_then(|echo| {
                        crate::projects::telemetry::record_command_delivery(session, &pane.window_name, &echo, &msg_id)
                    });
                // Through the one send door: a restore-bound window is
                // written only while its bound pane is the one there.
                match crate::projects::delivery::send_into(session, &pane.window_name, &target, text) {
                    Ok(()) => sent.push(pane.window_name.clone()),
                    // Board #250: a pane in copy-mode refuses. The same plain
                    // warn as a refused chat line, on THAT window, whatever the
                    // others did: an `all` where one pane took it answers
                    // success, and the refused one must not vanish with it.
                    Err(e) => {
                        if let Some(id) = receipt {
                            crate::projects::telemetry::forget_delivery(id);
                        }
                        crate::projects::telemetry::record_undelivered(session, &pane.window_name, text, e.trim());
                        refused.push(format!("{}: {}", pane.window_name, e.trim()));
                    }
                }
            }
            if sent.is_empty() && waiting.is_empty() && !refused.is_empty() {
                return Err(RpcError::Internal(format!("not sent — {}", refused.join("; "))));
            }
            if sent.is_empty() && waiting.is_empty() {
                return Err(RpcError::InvalidParams(format!("no managed agent named '{agent}' in session '{session}'")));
            }
            // A target whose app command failed while another succeeded: said, not dropped.
            if !app_refused.is_empty() {
                notes.push(format!("not run for {}", app_refused.join("; ")));
            }
            let tail = if notes.is_empty() { String::new() } else { format!(" ({})", notes.join("; ")) };
            // One room line, under the sender (`delivery::accepted_line`).
            let _ = rooms::post_routed_as(&room, &msg_id, from, &crate::projects::delivery::accepted_line(text, &sent, &waiting, &tail), &[]);
            let waiting: Vec<serde_json::Value> = waiting.iter().map(|(w, id)| serde_json::json!({ "agent": w, "id": id })).collect();
            Ok(serde_json::json!({ "sent": sent, "waiting": waiting, "command": text, "refused": refused }))
        }

        // Cancel a held `/command` (board #45, `tmm send --cancel <id>`):
        // `delivery::cancel_command`.
        "hub_command_cancel" => {
            let id = p.get("id").and_then(|v| v.as_i64()).ok_or_else(|| RpcError::InvalidParams("missing required param: id".into()))?;
            let from = p.get("from").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).unwrap_or("human");
            crate::projects::delivery::cancel_command(session, id, from).map_err(RpcError::InvalidParams)
        }

        "hub_post" => {
            let raw_body = param(p, "body")?;
            let from = p.get("from").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).unwrap_or("human");
            let is_status = p.get("status").and_then(|v| v.as_bool()).unwrap_or(false);
            // A reply (board #290): `re` names a message of THIS room by id or
            // seq, and the quote token is built here, from the stored row —
            // one formatter for the composer and `tmm send --re`, the sender
            // and time from the record, never the client.
            let quote = match p.get("re").and_then(|v| v.as_str().map(str::to_string).or_else(|| v.as_i64().map(|n| n.to_string()))) {
                Some(re) if !re.trim().is_empty() => {
                    let m = rooms::message_by_ref(&room, re.trim())
                        .ok_or_else(|| RpcError::InvalidParams(format!("no message '{re}' in this room")))?;
                    let when = quote_when(m["ts"].as_i64().unwrap_or(0), chrono::Local::now());
                    crate::address::quote_token(m["from"].as_str().unwrap_or("?"), &when, m["body"].as_str().unwrap_or(""))
                }
                _ => String::new(),
            };
            let raw_body = if quote.is_empty() { raw_body.to_string() } else { quote_into(&quote, raw_body) };
            let raw_body = raw_body.as_str();
            let body = if is_status {
                format!("[tmm status working] {raw_body}")
            } else {
                raw_body.to_string()
            };
            // record_only = true means the message is stored but NEVER typed
            // into any agent's pane. Required for hook-sourced auto-replies:
            // if an automatic post addresses a peer, delivery would type into
            // that peer's pane, triggering their own stop hook, which then
            // auto-posts back — a ping-pong loop. The caller is responsible
            // for setting this when the origin is a hook.
            let record_only =
                is_status || p.get("record_only").and_then(|v| v.as_bool()).unwrap_or(false);
            // Board #112 (leader note 15, F4): a project page's action is CONFIRMED with the set of
            // agents it reaches. `expect_to` carries that set; the post goes only if the server's
            // own resolution of the body, now, is the same set, and otherwise nothing is stored or
            // typed and the answer names the set it would reach, for the person to confirm again.
            //
            // Round 2 (validator's HOLD at 7124e1f0, leader note 22): the comparison alone was not
            // atomic, because the delivery resolved `@all` AGAIN later and an agent that appeared
            // between the two received the line. THE CONFIRMED LIST IS THE ROUTE: the post is
            // stored with those recipients and delivered to exactly those names through the one
            // delivery path, never by a second resolution of the text; one that went away is
            // reported not reached, with why. The comparison stays as the door's refusal.
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            let mut confirmed: Option<Vec<String>> = None;
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            if let Some(expect) = p.get("expect_to") {
                let mut want: Vec<String> = expect.as_array().ok_or_else(|| RpcError::InvalidParams("expect_to: a list of names".into()))?
                    .iter().map(|v| v.as_str().map(str::to_string)).collect::<Option<_>>().ok_or_else(|| RpcError::InvalidParams("expect_to: a list of names".into()))?;
                want.sort();
                want.dedup();
                let now = reached(session, &body).map_err(RpcError::Internal)?;
                if now != want {
                    return Ok(serde_json::json!({ "recipients_changed": now }));
                }
                confirmed = Some(want);
            }
            let msg = if record_only {
                let recipients = addressed(session, &body);
                rooms::post_routed(&room, from, &body, &recipients).map_err(RpcError::Internal)?
            } else {
                // DELIVERY: an idle agent sits at its prompt and reads
                // nothing — @mentions are typed into the mentioned agents'
                // panes so the chat actually reaches them. (An agent that
                // is mid-task sees the line queued in its input box.)
                // Hook-sourced posts skip delivery entirely to prevent
                // reply loops (see record_only comment above).
                //
                // `detached` (board #285): the CLI found the call is not the
                // sender agent's own turn (a watcher it left behind, cron),
                // so its copy is typed like a wake's. A courtesy flag, as
                // `from` is: the skip only stops a turn looping into itself.
                let detached = p.get("detached").and_then(|v| v.as_bool()).unwrap_or(false);
                #[cfg(not(any(target_os = "android", target_os = "ios")))]
                if let Some(to) = confirmed {
                    return post_and_deliver_routed(session, &room, from, &body, detached, Some(to)).map(|(msg, _)| msg).map_err(RpcError::Internal);
                }
                post_and_deliver(session, &room, from, &body, detached).map_err(RpcError::Internal)?
            };
            Ok(msg)
        }

        // Read the project chat, optionally incremental (`since_ts`, exclusive)
        // — the multica-style cursor so an agent polls without re-reading — or
        // backwards by page (`before_seq`), which is how a client reaches history
        // it never loaded. Nothing is ever pruned from the room, so paging is the
        // only honest way to keep a first load small (board #9).
        "hub_log" => {
            let limit = p.get("limit").and_then(|v| v.as_i64()).unwrap_or(100).clamp(1, 1000);
            let since_ts = p.get("since_ts").and_then(|v| v.as_i64()).unwrap_or(0);
            // The bus's own cursor is `seq`, the message's log position — stable,
            // gapless and already on every message the client holds, which a ts is
            // not (two messages can share a millisecond).
            let before_seq = p.get("before_seq").and_then(|v| v.as_i64()).filter(|n| *n > 0);
            // `around_seq` (board #322): the page of THIS room around one of its
            // messages, for a jump to it — the one documented helper; it wins
            // over before_seq/since_ts and adds `newer_more`.
            let around_seq = p.get("around_seq").and_then(|v| v.as_i64()).filter(|n| *n > 0);
            let since_ts = if around_seq.is_some() { 0 } else { since_ts };
            let mut history = match around_seq {
                Some(seq) => rooms::around_page(&room, seq, limit),
                None => rooms::history_page(&room, before_seq, limit),
            };
            // An archived message is hidden, not gone: the room's own store still
            // has it (that is what makes a restore free), so the hiding happens
            // here, on the way out.
            let hidden = crate::projects::archived_ids(&room);
            // Set by the since_ts branch below; false means "rows newer than the
            // cursor may still lie behind this page".
            let mut reached_cursor = true;
            if let Some(msgs) = history.get_mut("messages").and_then(|m| m.as_array_mut()) {
                // The RAW page's oldest position, read BEFORE any filtering. It is
                // the cursor of last resort: a page can lose every row to the
                // filters (one archived stretch, or a `since_ts` tail), and then a
                // survivor-derived cursor does not exist — the client would be told
                // `has_more: true` with nothing to ask for and the walk would stop
                // dead at a hidden run. The raw seq always advances, so the next
                // request lands strictly further back.
                let raw_oldest = msgs.first().and_then(|m| m.get("seq")).and_then(|v| v.as_i64());
                let raw_oldest_ts = msgs.first().and_then(|m| m.get("ts")).and_then(|v| v.as_i64());
                if since_ts > 0 {
                    msgs.retain(|m| m.get("ts").and_then(|t| t.as_i64()).unwrap_or(0) > since_ts);
                    // An incremental poll asks "what is NEWER than since_ts", and
                    // the page is the newest `limit` rows — so when more than
                    // `limit` messages arrived since the cursor, the older ones are
                    // simply not on it. `has_more` then means "newer-than-since_ts
                    // rows remain behind this page": true only while the RAW page
                    // did not reach back to since_ts (2026-09-03, review C — the
                    // client took the page as complete and its cursor jumped past
                    // the rest, a permanent hole in the feed).
                    reached_cursor = raw_oldest_ts.is_none_or(|ts| ts <= since_ts);
                }
                if !hidden.is_empty() {
                    msgs.retain(|m| {
                        !m.get("id").and_then(|v| v.as_str()).is_some_and(|i| hidden.iter().any(|h| h == i))
                    });
                }
                // Prefer a SURVIVING row's seq — a visible message is what the user
                // is looking at, so the next page continues from what they can see —
                // and fall back to the raw one when nothing survived.
                let oldest = msgs
                    .first()
                    .and_then(|m| m.get("seq"))
                    .and_then(|v| v.as_i64())
                    .or(raw_oldest);
                if let Some(obj) = history.as_object_mut() {
                    if let Some(seq) = oldest {
                        obj.insert("oldest_seq".into(), serde_json::json!(seq));
                    }
                }
            }
            if since_ts > 0 {
                if let Some(obj) = history.as_object_mut() {
                    let more = obj.get("has_more").and_then(|v| v.as_bool()).unwrap_or(false);
                    obj.insert("has_more".into(), serde_json::json!(more && !reached_cursor));
                }
            }
            // Board #20: the project's labels, so a reader shows each stored
            // row by the current label (`Names::show_body`); rows unchanged.
            if let Some(obj) = history.as_object_mut() {
                obj.insert("labels".into(), serde_json::json!(crate::projects::names::names(session).labels()));
            }
            Ok(history)
        }

        // Keyword search over the room's FULL history — `hub_log` pages, this
        // finds (owner, 2026-09-07: "log是不是也加上关键字搜索能力…也可以加一个
        // --global 跨项目会话全局搜索"). `grep` is a term LIST, substring,
        // ASCII-case-insensitive, against body and sender: ANY term by default
        // (`tmm log --grep`), EVERY term with `all` (the Hub's search box, which
        // narrows as words are added — board #432). `global: true` widens the
        // scope to EVERY room; each hit carries its `room` field so a
        // cross-project answer stays readable. Newest `limit` hits, oldest
        // first, and `more`: older hits exist. `from` keeps only the messages that
        // name SENT (the Hub's agent filter scopes its search by sender). Archived messages never match
        // (excluded in the query, so `limit` and `more` count what a reader can
        // see) — same one-way mirror as `hub_log`. A store that cannot be read
        // is an error, not an empty answer. `files: true` answers with the FILES
        // those messages mention instead (`rooms::search_files`): `grep` then narrows
        // the paths and may be empty, `limit` is a soft count of distinct files, and
        // `before_seq` is the cursor the previous page returned as `next`.
        "hub_search" => {
            let terms: Vec<String> = p
                .get("grep")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
                .unwrap_or_default();
            // Files mode (board #432) lists a room's mentioned files: words are optional there (they
            // narrow the PATHS), and `before_seq` pages through the scan.
            let files = p.get("files").and_then(|v| v.as_bool()).unwrap_or(false);
            if !files && terms.iter().all(|t| t.trim().is_empty()) {
                return Err(RpcError::InvalidParams("grep must be a non-empty array of search terms".into()));
            }
            // One LIKE pair per term: an authenticated client must not be able to make one query of
            // any size (board #432 review). The Hub's box states the same cap (hub-search.ts).
            if terms.len() > MAX_SEARCH_TERMS || terms.iter().map(String::len).sum::<usize>() > MAX_SEARCH_BYTES {
                return Err(RpcError::InvalidParams(format!("grep takes at most {MAX_SEARCH_TERMS} terms and {MAX_SEARCH_BYTES} bytes")));
            }
            let global = p.get("global").and_then(|v| v.as_bool()).unwrap_or(false);
            let all = p.get("all").and_then(|v| v.as_bool()).unwrap_or(false);
            // A sender named by label is its physical name in the rows (board
            // #20); a global search spans projects, whose labels differ, so it
            // reads names as they are stored.
            let names = if global { crate::address::Names::default() } else { crate::projects::names::names(session) };
            let from = p.get("from").and_then(|v| v.as_str()).map(|f| names.resolve(f).to_string());
            let from = from.as_deref();
            let limit = p.get("limit").and_then(|v| v.as_i64()).unwrap_or(50).clamp(1, 500);
            let scope = if global { None } else { Some(room.as_str()) };
            if files {
                let before_seq = p.get("before_seq").and_then(|v| v.as_i64());
                return Ok(rooms::search_files(scope, &terms, all, from, before_seq, limit).map_err(RpcError::Internal)?);
            }
            let mut found = rooms::search_messages(scope, &terms, all, from, limit).map_err(RpcError::Internal)?;
            if let Some(obj) = found.as_object_mut() {
                obj.insert("labels".into(), serde_json::json!(names.labels()));
            }
            Ok(found)
        }

        // Deleting a message is TWO steps, because a transcript is a record and a
        // misclick on a record should be recoverable (owner, 2026-08-19): archive
        // hides it — reversibly, the message never leaves the room's store — and
        // deleting it IN the archive is what forgets it. `hub_msg_purge` is the
        // only one of the three that destroys anything.
        "hub_msg_archive" | "hub_msg_restore" | "hub_msg_purge" => {
            let ids: Vec<String> = p
                .get("ids")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
                .unwrap_or_default();
            if ids.is_empty() {
                return Err(RpcError::InvalidParams("ids must be a non-empty array".into()));
            }
            match req.method.as_str() {
                "hub_msg_archive" => {
                    // The archive row carries a copy of the message, so the archive
                    // view needs no second lookup and no history window. The bodies
                    // come from the room, not from the client: what gets stored is
                    // what was actually said — and by EXACT id, so a message the
                    // user scrolled back to is as archivable as a fresh one (this
                    // used to scan the newest 1000, which quietly excluded
                    // everything older).
                    let mut done = 0usize;
                    for mid in &ids {
                        let Some(m) = rooms::message_by_id(&room, mid) else { continue };
                        let ok = crate::projects::archive_msg(
                            &room,
                            mid,
                            m.get("ts").and_then(|v| v.as_i64()).unwrap_or(0) as u64,
                            m.get("from").or_else(|| m.get("sender")).and_then(|v| v.as_str()).unwrap_or(""),
                            m.get("body").and_then(|v| v.as_str()).unwrap_or(""),
                        );
                        if ok.is_ok() {
                            done += 1;
                        }
                    }
                    Ok(serde_json::json!({ "archived": done }))
                }
                "hub_msg_restore" => {
                    let n = crate::projects::unarchive_msgs(&room, &ids).map_err(RpcError::Internal)?;
                    Ok(serde_json::json!({ "restored": n }))
                },
                _ => {
                    // Forget the message itself first: if that fails the archive row
                    // stays, so the message is still listed and can be tried again.
                    let n = rooms::delete_messages(&room, &ids).map_err(RpcError::Internal)?;
                    let _ = crate::projects::unarchive_msgs(&room, &ids);
                    Ok(serde_json::json!({ "deleted": n }))
                }
            }
        }

        // What is hidden in this room, newest first. Self-contained rows: the
        // archive is a list you review before forgetting anything.
        "hub_archive" => {
            let rows: Vec<serde_json::Value> = crate::projects::archived_msgs(&room)
                .into_iter()
                .map(|(id, ts, sender, body, at)| {
                    serde_json::json!({ "id": id, "ts": ts, "from": sender, "body": body, "archived_at": at })
                })
                .collect();
            Ok(serde_json::json!({ "messages": rows }))
        }

        // Derived agent states for a session: one row per live window, agent
        // detection + status derivation joined at read time.
        "hub_agents" => Ok(agent_states(session)),

        // ---- the project task board (owner, 2026-08-29): the human writes
        // issues on the board page, agents read/update through `tmm board`.
        // Session-scoped like the chat room; note/move/save record WHO acted.
        // Both carry the project's labels (board #20): an assignee, an
        // opener and a note's author are stored as physical names and shown
        // by the reader through `Names`.
        "hub_board_list" => Ok(with_labels(session, crate::projects::board_list(session).map_err(RpcError::InvalidParams)?)),
        "hub_board_get" => {
            let Some(issue_id) = p.get("id").and_then(|v| v.as_i64()) else {
                return Err(RpcError::InvalidParams("id required".into()));
            };
            Ok(with_labels(session, crate::projects::board_get(session, issue_id).map_err(RpcError::InvalidParams)?))
        }
        "hub_board_save" => board_save(
            session,
            &room,
            p,
            &HandOff {
                issue: &|who, name, id| issue_brief(session, &room, who, name, id),
                deliver: &|who, stored| deliver_issued(session, &room, who, stored, false),
                // The door's row (board #118): no second read that could fail into "unmanaged".
                managed: &|name| ws_of_project.as_deref().is_some_and(|ws| crate::projects::is_managed_in(Some(ws), name)),
                read: &|session, id| crate::projects::board_get(session, id),
            },
        ),
        "hub_board_note" => {
            let Some(issue_id) = p.get("id").and_then(|v| v.as_i64()) else {
                return Err(RpcError::InvalidParams("id required".into()));
            };
            let body = p.get("body").and_then(|v| v.as_str()).unwrap_or("");
            let author = p.get("who").and_then(|v| v.as_str()).unwrap_or("human");
            // Board #44 (cap `board_agreement`): the note is DECLARED the
            // issue's current agreement as it is written, on either path.
            let agreement = match p.get("agreement") {
                None | Some(serde_json::Value::Null) => false,
                Some(serde_json::Value::Bool(b)) => *b,
                Some(_) => return Err(RpcError::InvalidParams("agreement must be true or false".into())),
            };
            // `--notify` (board #507) is its own path: the note AND the room
            // line that announces it, in ONE call. Without the key this arm
            // is exactly what it always was.
            if let Some(notify) = p.get("notify") {
                let ws = ws_of_project.clone();
                return board_note_notify(session, issue_id, author, body, notify, &NoteIo {
                    read: &|session, id| crate::projects::board_get(session, id),
                    all: &|| match ws.as_deref() {
                        Some(ws) => crate::projects::managed_names_in(ws),
                        None => Err("this session belongs to no project, so @all names nobody".into()),
                    },
                    managed: &|name| crate::projects::is_managed_in(ws.as_deref(), name),
                    store: &|session, id, author, body| crate::projects::board_note_as(session, id, author, body, agreement),
                    post: &|from, line| post_and_deliver_found(session, &room, from, line, false),
                    notice: &|target, line| crate::projects::deliver_chat_line_found(session, target, line).is_some(),
                });
            }
            let n = crate::projects::board_note_as(session, issue_id, author, body, agreement).map_err(RpcError::InvalidParams)?;
            // A Board reply is communication, not just storage (board
            // #26, #255): after the note is durable, wake the issue's
            // assignee AND reporter (minus the author and the human) with
            // the same targeted pane delivery/receipt path used by review
            // handoffs. Every miss is fail-soft — an issue with only the
            // author/human on it has nobody to notify, and an offline or
            // unmanaged target reads the persisted thread later instead
            // of turning a successful note into an RPC failure.
            if let Ok(issue) = crate::projects::board_get(session, issue_id) {
                if let Some((targets, notice)) = board_note_notice(&issue, author, body, n) {
                    let line = format!("[tmm chat {}] {author}: {notice}", stamp_now());
                    for target in &targets {
                        deliver_chat_line(session, target, &line);
                    }
                }
            }
            Ok(serde_json::json!({ "ok": true }))
        }
        "hub_board_block" => board_block(session, &room, p),
        "hub_board_delete" => {
            let Some(issue_id) = p.get("id").and_then(|v| v.as_i64()) else {
                return Err(RpcError::InvalidParams("id required".into()));
            };
            match crate::projects::board_delete(session, issue_id) {
                Ok(true) => Ok(serde_json::json!({ "ok": true })),
                Ok(false) => Err(RpcError::InvalidParams(format!("no issue #{issue_id} on this board"))),
                Err(e) => Err(RpcError::InvalidParams(e)),
            }
        }

        // The activity feed: recent observed telemetry events (tool calls,
        // status declarations, notifications) for the chat timeline. The durable
        // log keeps EVERYTHING (board #9), so this read is the bounded half:
        // newest page by default, `before_ts`/`before_id` walks backwards, and
        // `limit` is capped server-side however loudly a client asks.
        //
        // An older client sends only `since_ts` and still gets exactly what it
        // got before: the newest page, oldest first, under the same default cap.
        "hub_activity" => {
            let since_ts = p.get("since_ts").and_then(|v| v.as_u64()).unwrap_or(0);
            let limit = p
                .get("limit")
                .and_then(|v| v.as_u64())
                .map(|n| n as usize)
                .unwrap_or(telemetry::LOAD_EVENTS)
                .clamp(1, telemetry::MAX_PAGE_EVENTS);
            // The cursor is (ts, id): several events share one millisecond inside
            // a busy turn, so ts alone cannot address a position in the log. The
            // server hands `oldest: {ts, id}` back with every page, so a client
            // should always have the exact pair. Omitting `before_id` falls back
            // to "everything strictly older than that whole millisecond": it can
            // skip same-millisecond siblings the client had not received, but it
            // always makes PROGRESS, and a cursor that can loop for ever is the
            // worse failure for a scroll-to-load.
            let before = p
                .get("before_ts")
                .and_then(|v| v.as_u64())
                .map(|ts| (ts, p.get("before_id").and_then(|v| v.as_i64()).unwrap_or(0)));
            // A client asking for the feed is exactly when an undelivered line
            // matters, so account for the ones that timed out before reading.
            // Only on the LIVE page: a walk back through history must not make
            // the app warn about deliveries again.
            if before.is_none() {
                // Board #437: the same report step the capture tick runs.
                crate::projects::delivery::report_unconfirmed(session);
                // The third flush trigger (board #257): held lines for an
                // agent that is idle now — a stop that raced the hold, or
                // lines a restart left held — are typed here.
                crate::projects::delivery::flush_idle(session);
            }
            let (events, has_more) = telemetry::events_page(session, since_ts, before, limit);
            // The oldest row of this page IS the cursor for the next one, handed
            // back so a client never has to reconstruct it.
            let oldest = events.first().map(|e| serde_json::json!({ "ts": e.ts, "id": e.id }));
            let (total, first_ts, _last_ts) = telemetry::events_stats(session);
            Ok(serde_json::json!({
                    "events": events,
                    "has_more": has_more,
                    "oldest": oldest,
                    "total": total,
                    "first_ts": first_ts,
                }))
        }

        // Stop / restart ONE agent. The window is the agent's life: killing it
        // ends the process and keeps the declaration, so `restart` is kill +
        // `projects::up_agent`, which recreates THAT slot's window from its
        // recipe and prefers the resume flags — the agent comes back to its
        // own conversation rather than to a blank prompt. Never the project-
        // wide `up`: that resumed every other stopped agent too (board #210).
        // Managed-only: we stop what we started.
        // Interrupt: type Escape into the agent's own pane — the only channel
        // that reaches a BUSY agent, since a chat message is read between
        // turns. Named key, never a raw \x1b: with extended-keys on, tmux
        // drops raw C0 bytes sent to a pane in extended mode. Server-side so
        // the CLI and the UI share ONE implementation.
        "hub_agent_interrupt" => {
            let agent: &str = &live_agent(session, p)?;
            if crate::projects::managed_home(session, agent).is_none() {
                return Err(RpcError::InvalidParams(format!("'{agent}' is not an agent this app started")));
            }
            let Some(window) = window_of_agent(session, agent) else {
                return Err(RpcError::InvalidParams(format!("no window named '{agent}' in session '{session}'")));
            };
            // Reset the derived state BEFORE the key goes in, never after. A
            // cancelled turn produces no stop hook, so without this the newest
            // fact stays the `userPromptSubmit` that opened it and the card
            // reads `running` for ever; and an interrupted agent usually starts
            // something else within seconds, whose own turn re-derives
            // `running` — so a reset that raced the next turn would be
            // indistinguishable from no reset at all, i.e. an interrupt that
            // looked like it never landed (owner, 2026-08-29).
            // Its held lines are dropped with it (board #257 decision 1),
            // under the window's delivery lock. Every END edge also closes the
            // reply edge, not only a Stop (#256, orchestrator 03:50): the
            // interrupted turn's requesters are dropped where its end is
            // recorded, so a tool-only turn that follows cannot answer them.
            crate::projects::delivery::interrupt(session, agent, || telemetry::record_interrupt(session, agent));
            if let Some(hub) = notifications {
                hub.end_turn(session, agent);
            }
            // Through the one send door as THE interrupt: never refused for
            // readiness, but written only into a restored window's own pane.
            crate::projects::delivery::send_key_into(session, agent, &format!("{session}:{window}"), "Escape", true).map_err(RpcError::Internal)?;
            // The room records what the app did on a person's behalf —
            // same rule as stop/restart/remove. The client's sys
            // grammar already speaks `interrupted` (amber: a turn was
            // cut short, not an ending); the feed row was the missing
            // half of the composer's interrupt affordance (owner,
            // 2026-08-24: "发送 interrupt 的状态在消息列表里也要展示").
            let _ = rooms::post(&room, agent, &format!("[tmm] interrupted {agent}"));
            Ok(serde_json::json!({ "interrupted": agent }))
        }

        // Switch a running agent between queue and steer for THIS session
        // (board #271, orchestrator 03:58): the CLI's own live toggle, typed
        // as its named key — exactly what a person does in the pane. The
        // declaration (registry `input_mode`, #245) is untouched and a
        // restart starts from it. Idempotent and verified: nothing is typed
        // when the pane already runs `mode`, and after ONE key the screen
        // must show the new mode, or the call fails — never a blind second
        // press that could toggle it back.
        // Scheduled wakes (board #275): `tmm send "@name text" --in/--at`
        // declares one; the server's sleeper fires it (`fire_wake`).
        "hub_wake_add" => {
            let from = p.get("from").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).unwrap_or("human");
            let body = param(p, "body")?;
            let due = p.get("due").and_then(|v| v.as_i64()).ok_or_else(|| RpcError::InvalidParams("missing required param: due".into()))?;
            let w = crate::projects::wakes::schedule(session, from, body, due).map_err(RpcError::InvalidParams)?;
            Ok(serde_json::to_value(&w).unwrap_or_default())
        }
        "hub_wake_list" => {
            let all = p.get("all").and_then(|v| v.as_bool()).unwrap_or(false);
            let wakes = crate::projects::wakes::pending(if all { None } else { Some(session) });
            Ok(serde_json::json!({ "wakes": wakes }))
        }
        "hub_wake_cancel" => {
            let id = p.get("id").and_then(|v| v.as_i64()).ok_or_else(|| RpcError::InvalidParams("missing required param: id".into()))?;
            let by = p.get("by").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).unwrap_or("human");
            crate::projects::wakes::cancel(session, id, by).map_err(RpcError::InvalidParams)?;
            Ok(serde_json::json!({ "id": id, "cancelled": true }))
        }

        // Asks (board #106; docs/design-docs/features/asks.md): an agent's
        // question to the person, closed once by an explicit act. The answer
        // or dismissal is typed after its commit through the composer's path.
        "hub_ask" => asks::ask(session, &room, p),
        "hub_ask_answer" => asks::answer(session, &room, p, &|s, to, body, room, seq, id, home| deliver_to(s, "human", body, room, Some(seq), id, Recipient { name: to, home })),
        "hub_ask_dismiss" => asks::dismiss(session, &room, p, &|s, to, body, room, seq, id, home| deliver_to(s, "human", body, room, Some(seq), id, Recipient { name: to, home })),
        "hub_ask_withdraw" => asks::withdraw(session, &room, p),
        "hub_ask_list" => asks::list(session, &room, p),
        // The dashboard read (board #108): the roster is the ONE fold
        // `hub_agents` answers with, read once here.
        "hub_dashboard" => {
            // Session, workspace AND room from the fold's one project row
            // (round 5); the dispatcher's `room` is not used here.
            let f = fold(session, crate::projects::project_for_session(session), crate::tmux::list_panes);
            let mut read = dashboard::dashboard(session, &f.room, &f.roster, f.workspace.as_deref())?;
            // The project page's head (board #111): `page` {rev, by, at} or
            // null, or `page_error` when its store could not be read.
            #[cfg(unix)]
            match super::page_rpc::head(f.workspace.as_deref()) {
                Ok(head) => read["page"] = head,
                Err(e) => read["page_error"] = serde_json::Value::String(e),
            }
            Ok(read)
        }

        // An existing agent's RUNTIME team (board #384): the Hub's drag of a
        // card onto a team, "Move to team" / "Leave team", `tmm agent team`.
        // `team` = a team present in this project, or "" to leave. Only the
        // recipe changes (`spawn::set_agent_team`); the team's definition is
        // never edited, the running CLI is neither rewritten nor restarted.
        // The moved agent, the new team's live members (#382's join notice)
        // and the old team's live members are told in their panes.
        "hub_agent_set_team" => {
            let agent: &str = &live_agent(session, p)?;
            let team = p.get("team").and_then(|v| v.as_str()).map(str::trim)
                .ok_or_else(|| RpcError::InvalidParams("missing required param: team (a team, or \"\" to leave)".into()))?;
            let Some(project) = crate::projects::project_for_session(session).map_err(|e| RpcError::Internal(format!("project lookup failed: {e}")))? else {
                return Err(RpcError::InvalidParams(format!("no project for session '{session}'")));
            };
            if crate::projects::managed_home(session, agent).is_none() {
                return Err(RpcError::InvalidParams(format!("'{agent}' is not an agent this app started")));
            }
            // The first move seeds the announcer's ledger with the old team's
            // live members: its prompt or a join notice told them.
            let seed = |old: &str| team_members(session, old, agent);
            let (left, changed, rev) = crate::projects::spawn::set_agent_team(&project.path, agent, team, &seed)
                .map_err(RpcError::InvalidParams)?;
            let mut told = Announced::default();
            if changed {
                // This agent's announcements one at a time; only the latest
                // revision's speaks, and it says what is true now against what
                // was told (P1-B). Never under the recipe section: delivery is slow.
                let home = crate::projects::spawn::agent_home(&project.path, agent);
                let turn = crate::projects::recipe::announcement(&home);
                let by = p.get("by").and_then(|v| v.as_str()).unwrap_or("");
                told = announce_move(session, &room, &project.path, agent, rev, &move_line(agent, team, &left), by, &turn);
            }
            // Who was owed a notice and did not get it, said to the caller
            // (board #388; `tmm agent team` notes it on stderr).
            Ok(serde_json::json!({ "agent": agent, "team": if team.is_empty() { serde_json::Value::Null } else { serde_json::json!(team) }, "left": if left.is_empty() { serde_json::Value::Null } else { serde_json::json!(left) }, "changed": changed, "untold": told.untold, "unread": told.unread }))
        }
        // Board #20: set an agent's label (`label` null or absent = back to
        // its physical name). Only the label changes: nothing is re-keyed,
        // moved or restarted. Open clients hear `agent_renamed`.
        "hub_agent_rename" => {
            let agent = param(p, "agent")?;
            let label = p.get("label").and_then(|v| v.as_str());
            let l = crate::projects::names::rename(session, agent, label).map_err(RpcError::InvalidParams)?;
            Ok(serde_json::json!({ "agent": l.agent, "label": l.label, "aliases": l.aliases }))
        }
        "hub_agent_input_mode" => {
            let agent: &str = &live_agent(session, p)?;
            let mode = param(p, "mode")?;
            if !matches!(mode, "queue" | "steer") {
                return Err(RpcError::InvalidParams(format!("mode must be queue or steer, not '{mode}'")));
            }
            if crate::projects::managed_home(session, agent).is_none() {
                return Err(RpcError::InvalidParams(format!("'{agent}' is not an agent this app started")));
            }
            let key = agent_backend(session, agent).and_then(|b| b.live_input_toggle()).ok_or_else(|| {
                RpcError::InvalidParams(format!("'{agent}' cannot switch queue/steer while it runs"))
            })?;
            // The delivery target, so the switch serializes with every line
            // typed into this pane: the window's delivery lock (the one the
            // mode is read under, validator 04:48), then its send lock (04:31).
            let Some(target) = crate::projects::delivery::agent_target(session, agent) else {
                return Err(RpcError::InvalidParams(format!("no live window named '{agent}' in session '{session}'")));
            };
            let want = if mode == "steer" { "steer" } else { "queue" };
            let changed = crate::projects::delivery::switch_input_mode(session, agent, &target, want, key)
                .map_err(|e| RpcError::Internal(format!("{agent}: {e}")))?;
            if changed {
                let _ = rooms::post(&room, agent, &format!("[tmm] switched {agent} — {mode} mode (this session)"));
            }
            Ok(serde_json::json!({ "agent": agent, "mode": mode, "changed": changed }))
        }

        // Eject an agent from the project: stop it, drop its slot, remove its
        // isolated home. Stop is the pause button, this is the delete button.
        "hub_agent_remove" => {
            let agent: &str = &live_agent(session, p)?;
            let v = crate::projects::agent_remove(session, agent).map_err(RpcError::InvalidParams)?;
            let _ = rooms::post(&room, agent, &format!("[tmm] removed {agent}"));
            Ok(v)
        }

        // Remove a whole team (board #95): every member it has here, through
        // the per-agent remove, one room line per member removed. The team's
        // definition stays. `only` retries the names a previous run refused.
        "hub_team_remove" => {
            let team = param(p, "team")?;
            // `only` is checked at the door (round 1, validator-2 note 9):
            // absent is the whole team; present, it must be a non-empty list
            // of names. Anything else refuses before any change, never
            // widened to the whole team.
            let only: Option<Vec<String>> = match p.get("only") {
                None | Some(serde_json::Value::Null) => None,
                Some(serde_json::Value::Array(a)) if !a.is_empty() && a.iter().all(|v| v.as_str().is_some_and(|s| !s.is_empty())) => {
                    Some(a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
                }
                Some(_) => return Err(RpcError::InvalidParams("'only' must be a non-empty list of member names".into())),
            };
            // `preview` too (round 2, validator-2 note 15): absent, null or a
            // boolean; anything else refuses, never falls through to a remove.
            let preview = match p.get("preview") {
                None | Some(serde_json::Value::Null) => false,
                Some(serde_json::Value::Bool(b)) => *b,
                Some(_) => return Err(RpcError::InvalidParams("'preview' must be true or false".into())),
            };
            if preview {
                return crate::projects::team_remove_preview(session, team).map_err(RpcError::InvalidParams);
            }
            let v = crate::projects::team_remove(session, team, only.as_deref()).map_err(RpcError::InvalidParams)?;
            for m in v["removed"].as_array().cloned().unwrap_or_default() {
                let name = m["name"].as_str().unwrap_or("");
                let _ = rooms::post(&room, name, &format!("[tmm] removed {name} — team {team} removed"));
            }
            Ok(v)
        }

        // Fork a RUNNING managed agent (board #383): a new agent with the source's
        // effective definition, a fresh home and a fresh conversation. The
        // source is only read. The room shows who it was forked from.
        "hub_agent_fork" => {
            let agent: &str = &live_agent(session, p)?;
            if crate::projects::managed_home(session, agent).is_none() {
                return Err(RpcError::InvalidParams(format!("'{agent}' is not an agent this app started")));
            }
            let as_name = fork_as(p)?;
            let by = p.get("by").and_then(|v| v.as_str()).unwrap_or("");
            let result = crate::projects::spawn::fork(session, agent, as_name, by).map_err(RpcError::InvalidParams)?;
            let who = if by.is_empty() { "human" } else { by };
            let win = result.get("window_name").and_then(|v| v.as_str()).unwrap_or(agent).to_string();
            // A fork of a team member JOINED the team (board #382): the room line says
            // so, and the team's members hear it in their panes, through the same
            // helper a join by `hub_spawn` uses.
            let team = result.get("team").and_then(|v| v.as_str()).map(str::to_string);
            let line = match &team {
                Some(t) => format!("[tmm] forked {win} from {agent} — joined team {t}"),
                None => format!("[tmm] forked {win} from {agent}"),
            };
            let _ = rooms::post(&room, who, &line);
            if let Some(t) = &team {
                let backend = result.get("backend").and_then(|v| v.as_str()).unwrap_or("").to_string();
                tell_team_of_join(session, t, &win, &backend, by, "");
            }
            Ok(result)
        }

        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        "hub_agent_release" => release::release(session, p, &room),
        "hub_agent_stop" | "hub_agent_restart" => {
            let agent: &str = &live_agent(session, p)?;
            if crate::projects::managed_home(session, agent).is_none() {
                return Err(RpcError::InvalidParams(format!("'{agent}' is not an agent this app started")));
            }
            let restart = req.method == "hub_agent_restart";
            let live = window_of_agent(session, agent);
            // Stop needs something to stop. Restart does not: the isolated home
            // outlives the window, so `restart` doubles as "start it again"
            // after a stop — which is what the button does when it reads Start.
            if live.is_none() && !restart {
                return Err(RpcError::InvalidParams(format!("no window named '{agent}' in session '{session}'")));
            }
            if !restart {
                stop_agent_window(session, agent).map_err(RpcError::Internal)?;
                let _ = rooms::post(&room, agent, &format!("[tmm] stopped {agent}"));
                return Ok(serde_json::json!({ "stopped": agent }));
            }
            // A restart is ONE start verb: its permit is taken here, before
            // its kill, and finished once at its end (review P1-A residual).
            // A person's restart ends a restore hold (board #220); its line says so.
            let ended = if crate::projects::restore_hold::in_progress(session, agent) { " (its restore hold ended)" } else { "" };
            let permit = crate::projects::start_permit(session, agent).map_err(RpcError::Internal)?;
            // The hold is written and the CLI killed under the window's
            // delivery lock (round 3); a hold that cannot be written refuses
            // the restart before any kill.
            let before = crate::projects::delivery::recipe_backend(session, agent);
            let launch = launch_backend(session, agent).map_err(RpcError::Internal)?;
            before_kill_in_test();
            let owned = match live {
                Some(window) => Some(crate::projects::delivery::replace_cli(session, agent, launch, || kill_agent_cli(session, agent, window)).map_err(RpcError::Internal)?),
                None => None,
            };
            let (resumed, notice) = start_agent_owned(session, agent, permit, owned, launch).map_err(|e| RpcError::Internal(format!("restart failed: {e}")))?;
            let _ = rooms::post(&room, agent, &format!("{}{ended}", crate::projects::spawn::restart_notice::restart_line(agent, before, crate::projects::delivery::recipe_backend(session, agent), notice.as_deref())));
            Ok(serde_json::json!({ "restarted": agent, "resumed": resumed }))
        }

        // A team restart ALIGNS the team with its current definition (board
        // #286, owner 2026-09-30: an edited dev-squad kept its old roster):
        // members it no longer has are stopped (homes kept), members it
        // gained are spawned, and every member it still has is restarted
        // from the definition (a stopped one is started). Per-agent restart
        // stays a recipe replay. One room line per member, as ever.
        // `only` (a retry, validator 06:53): the names a previous run reported
        // failed — members by window, a spawn by member name. Everything else
        // succeeded and is never run again (#258: a success is never retried).
        "hub_team_restart" => {
            let team = param(p, "team")?;
            let only: Option<Vec<String>> = p.get("only").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect());
            let plan = crate::projects::spawn::team_plan_for(session, team).map_err(RpcError::InvalidParams)?;
            let plan = match &only {
                Some(names) => crate::projects::spawn::only_names(plan, names),
                None => plan,
            };
            let mut errors = Vec::new();
            let mut stopped = Vec::new();
            for w in &plan.stop {
                // Stopped by the definition's owner: the same Stop as the
                // button's, durable before the kill (board #422).
                match stop_agent_window(session, w) {
                    Err(e) => errors.push(serde_json::json!({ "name": w, "error": e })),
                    Ok(()) => {
                        let _ = rooms::post(&room, w, &format!("[tmm] stopped {w} — no longer in team {team}"));
                        stopped.push(w.clone());
                    }
                }
            }
            // New members first, so the restarted members' rosters name them.
            let mut spawned = Vec::new();
            if !plan.spawn.is_empty() {
                let wanted: Vec<String> = plan.spawn.iter().map(|(_, m)| m.clone()).collect();
                let r = crate::projects::spawn::spawn_team_members(session, team, "", "", true, Some(&wanted)).map_err(RpcError::InvalidParams)?;
                for m in r.get("spawned").and_then(|v| v.as_array()).cloned().unwrap_or_default() {
                    let win = m.get("window_name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let _ = rooms::post(&room, &win, &format!("[tmm] spawned {win} — team {team}"));
                    spawned.push(win);
                }
                errors.extend(r.get("errors").and_then(|v| v.as_array()).cloned().unwrap_or_default());
            }
            let mut restarted = Vec::new();
            for w in &plan.restart {
                // One start verb per member: the permit precedes its kill.
                let permit = match crate::projects::start_permit(session, w) {
                    Ok(p) => p,
                    Err(e) => {
                        errors.push(serde_json::json!({ "name": w, "error": format!("restart failed: {e}") }));
                        continue;
                    }
                };
                let before = crate::projects::delivery::recipe_backend(session, w);
                let launch = match launch_backend(session, w) {
                    Ok(launch) => launch,
                    Err(e) => {
                        errors.push(serde_json::json!({ "name": w, "error": e }));
                        continue;
                    }
                };
                let mut owned = None;
                if let Some(n) = window_of_agent(session, w) {
                    match crate::projects::delivery::replace_cli(session, w, launch, || kill_agent_cli(session, w, n)) {
                        Ok(id) => owned = Some(id),
                        Err(e) => {
                            errors.push(serde_json::json!({ "name": w, "error": e }));
                            continue;
                        }
                    }
                }
                match start_agent_owned(session, w, permit, owned, launch) {
                    Ok((_, notice)) => {
                        let _ = rooms::post(&room, w, &crate::projects::spawn::restart_notice::restart_line(w, before, crate::projects::delivery::recipe_backend(session, w), notice.as_deref()));
                        restarted.push(w.clone());
                    }
                    Err(e) => errors.push(serde_json::json!({ "name": w, "error": format!("restart failed: {e}") })),
                }
            }
            // The agents that JOINED the team at runtime (board #382) are not
            // in its definition, and a restart aligns the team with the
            // definition: they are left as they are, and the room says so
            // (once, not on a retry of the failed names).
            let mut kept = Vec::new();
            if only.is_none() {
                if let Some(project) = project.as_ref() {
                    for w in crate::projects::spawn::joined_windows(&project.path, team) {
                        if window_of_agent(session, &w).is_some() {
                            let _ = rooms::post(&room, &w, &kept_line(&w, team));
                            kept.push(w);
                        }
                    }
                }
            }
            Ok(serde_json::json!({ "team": team, "restarted": restarted, "stopped": stopped, "spawned": spawned, "kept": kept, "errors": errors }))
        }

        // Spawn a registry agent into this project (tmm spawn / the UI's
        // "+ agent"). Capped per project; no per-definition hiring gate.
        // A configured TEAM, started at once (board #74): every member spawns
        // as an ordinary managed agent; the room records one `spawned` line
        // per member, in the grammar the client already reads.
        "hub_spawn_team" => {
            let team = param(p, "team")?;
            let brief = p.get("brief").and_then(|v| v.as_str()).unwrap_or("");
            let by = p.get("by").and_then(|v| v.as_str()).unwrap_or("");
            let result = crate::projects::spawn::spawn_team(session, team, brief, by).map_err(RpcError::InvalidParams)?;
            let who = if by.is_empty() { "human" } else { by };
            let empty = Vec::new();
            for m in result.get("spawned").and_then(|v| v.as_array()).unwrap_or(&empty) {
                let win = m.get("window_name").and_then(|v| v.as_str()).unwrap_or("");
                let line = if brief.is_empty() {
                    format!("[tmm] spawned {win} — team {team}")
                } else {
                    format!("[tmm] spawned {win} — team {team}: {brief}")
                };
                let _ = rooms::post(&room, who, &line);
            }
            Ok(result)
        }
        "hub_spawn" => {
            let agent = param(p, "agent")?;
            let brief = p.get("brief").and_then(|v| v.as_str()).unwrap_or("");
            let by = p.get("by").and_then(|v| v.as_str()).unwrap_or("");
            // `join` (board #382): put the agent in a RUNNING team of this
            // project at runtime; absent or empty = standalone, as before.
            // The team's definition is never edited (tenet 7).
            let join = p.get("join").and_then(|v| v.as_str()).map(str::trim).filter(|t| !t.is_empty());
            // Board #15: an agent whose harness this server cannot run is
            // refused before anything starts, by the one availability rule
            // (`registry::agent_refusal`), as `hub_spawn_team` refuses a team.
            // An agent not in the registry is `spawn`'s error to name.
            if let Some(def) = crate::projects::registry_get(agent).map_err(RpcError::InvalidParams)? {
                let (checked, grey) = crate::projects::registry::availability_view();
                if let Some(refusal) = crate::projects::registry::agent_refusal(&def, checked, &*grey) {
                    return Err(RpcError::InvalidParams(refusal));
                }
            }
            let mut result = crate::projects::spawn::spawn(&crate::projects::spawn::SpawnRequest {
                session, agent, brief, by, team: join.map(str::to_string), ..Default::default()
            })
            .map_err(RpcError::InvalidParams)?;
            // The spawn is chat-visible: the room is the record.
            let who = if by.is_empty() { "human" } else { by };
            let win = result.get("window_name").and_then(|v| v.as_str()).unwrap_or(agent).to_string();
            // `[tmm] ` marks a lifecycle line: the client renders it
            // as a system row rather than a chat bubble. A machine
            // marker, not a glyph — how it LOOKS is the UI's call.
            let _ = rooms::post(&room, who, &spawn_line(&win, join, brief));
            // The room line is the human's record; the team's members hear
            // it in their panes (reviewer P1-B on 56a3ad44).
            if let Some(team) = join {
                let backend = result.get("backend").and_then(|v| v.as_str()).unwrap_or("").to_string();
                tell_team_of_join(session, team, &win, &backend, by, brief);
            }
            result["team"] = serde_json::json!(join);
            Ok(result)
        }

        other => Err(RpcError::MethodNotFound(format!("unknown hub method: {other}"))),
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) fn handle_hub_request(req: &Request, notifications: Option<&crate::agent_notifications::AgentNotificationHub>) -> Response {
    Response::from_outcome(req.id, dispatch_hub(req, notifications))
}


#[cfg(any(target_os = "android", target_os = "ios"))]
pub(super) fn handle_hub_request(req: &Request, _notifications: Option<&crate::agent_notifications::AgentNotificationHub>) -> Response {
    Response::err(req.id, ERR_METHOD_NOT_FOUND, "hub not available on this platform".into())
}

/// Window index whose NAME is the agent name. Spawned agents own their window
/// name (projects `up` renames by slot); adopted agents match by window name
/// too, which is the best identity tmux offers.
///
/// The backend of a managed agent's live pane, from its processes (#260).
fn agent_backend(session: &str, agent: &str) -> Option<crate::backends::Backend> {
    let panes = crate::tmux::list_panes(session).ok()?;
    let p = panes.iter().find(|p| p.window_name == agent && p.active)?;
    p.agent.and_then(crate::backends::Backend::parse)
}

/// Start a managed agent whose window is gone, from its CURRENT definition
/// (the restart after the kill, or a start after a stop). Recreates THIS
/// slot from the declaration; a window younger than the capture loop's
/// 120 s rule may not be in it yet, so it falls back to a fresh spawn — a
/// new conversation instead of a resumed one, still better than an agent
/// that does not come back. That fallback is resolved from the window's own
/// recipe (`spawn::respawn`), not from a registry lookup of its name: a
/// fork, a uniquified teammate or a team member is not in the registry under
/// its window name (board #389). True when it resumed; `Err` is the spawn's
/// own error, which the caller reports as `restart failed: …`.
/// STOP one managed agent: the ONE mechanism behind the Stop button, `tmm
/// agent stop` and a team restart's "no longer in team" (board #422). The
/// Stop intent is durable BEFORE the kill — a restore after a reboot never
/// starts what was paused — and a stop that cannot be recorded kills nothing.
/// An agent with no live window is recorded as stopped all the same.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn stop_agent_window(session: &str, agent: &str) -> Result<(), String> {
    crate::projects::mark_agent_stopped(session, agent).map_err(|e| format!("'{agent}' was not stopped — the stop could not be recorded: {e}"))?;
    if let Some(window) = window_of_agent(session, agent) {
        crate::projects::delivery::stop_cli(session, agent, || kill_agent_cli(session, agent, window))?;
    }
    // The stopped CLI's restore hold ends with it (board #219).
    crate::projects::restore_hold::retire_ended(session, agent);
    Ok(())
}

/// Kill a managed agent's CLI, and end the turn it had open (board #38): the
/// ONE kill of an agent CLI, behind Stop, Restart and a team restart. A killed
/// CLI sends no Stop hook, so its turn stayed `running` forever and a
/// queue-mode agent (kiro, codex, dsh) held every later line, across restarts
/// too (validator 01:43, reproduced on main 2ebb04d6 with codex 0.166.0). The
/// end is the existing interrupt edge (`telemetry::record_interrupt`: end,
/// interrupt mark, the log's `notif interrupted` row that #394's recovery
/// reads), written only when a turn was open. It is a rest, counted as
/// neither progress nor failure (#354); the room says `[tmm] restarted` or
/// `[tmm] stopped`, never `interrupted`, and the feed draws no row for it.
/// Held lines are KEPT, unlike a person's Escape (`delivery::interrupt`):
/// the next start types them on its ready edge (`start_agent`).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn kill_agent_cli(session: &str, agent: &str, window: usize) -> Result<(), String> {
    crate::tmux::kill_window(&format!("{session}:{window}"))?;
    if crate::projects::telemetry::turn_busy(session, agent) {
        crate::projects::telemetry::record_interrupt(session, agent);
    }
    Ok(())
}

/// The step between a start picking its backend and its kill, where a concurrent definition
/// save lands (board #46 round 3); a test runs its save here, production nothing.
#[cfg(not(any(test, target_os = "android", target_os = "ios")))]
fn before_kill_in_test() {}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn start_agent(session: &str, agent: &str, permit: crate::projects::StartPermit) -> Result<bool, String> {
    start_agent_owned(session, agent, permit, None, launch_backend(session, agent)?).map(|(resumed, _)| resumed)
}

/// The backend a start of `agent` will launch (`spawn::launch_backend`), read before the start
/// writes anything: its hold and its ready watch are both decided on it (board #46 round 2).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn launch_backend(session: &str, agent: &str) -> Result<Option<crate::backends::Backend>, String> {
    // A failed project read is the start's error (board #118), never "no backend".
    let Some(project) = crate::projects::project_for_session(session).map_err(|e| format!("project lookup failed: {e}"))? else { return Ok(None) };
    Ok(crate::projects::spawn::launch_backend(&project.path, agent))
}

/// `start_agent` for a start whose hold was already written by its kill
/// (`delivery::replace_cli`): `Some(id)`, the start id it owns (`Some(None)`:
/// a backend with no ready screen). `None`: a Start after a Stop, which
/// writes its own hold first (its new window begins as a shell) and refuses
/// if it cannot. The failure path retires only THIS start's hold.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn start_agent_owned(session: &str, agent: &str, permit: crate::projects::StartPermit, owned: Option<Option<String>>, launch: Option<crate::backends::Backend>) -> Result<(bool, Option<String>), String> {
    let id = match owned {
        Some(id) => id,
        None => crate::projects::delivery::begin_start(session, agent, launch)?,
    };
    // Why the launch did not resume, decided after the refresh (#74 R1).
    let notice = std::cell::RefCell::new(None);
    let resume = |p: &crate::projects::store::Project, s: &str, a: &str| resume_slot(p, s, a, launch, Some(&notice));
    let respawn = |s: &str, a: &str| crate::projects::spawn::respawn_for(s, a, launch);
    let resumed = match start_agent_with(session, agent, permit, resume, respawn) {
        Ok(r) => r,
        Err(e) if e.contains(crate::projects::spawn::DEFINITION_CHANGED) => {
            // Board #46 round 3: refused before anything was written, but after the kill, so the
            // pane is a shell. The agent is STOPPED by the one Stop door (its mark, then its
            // window closed): nothing can be typed into that shell, whichever backend was picked
            // (omp writes no hold), a line sent to it is told "stopped", lines held before stay
            // for the next start, and the room says why.
            let stopped = stop_agent_window(session, agent);
            crate::projects::delivery::start_failed(session, agent, id.as_deref(), &e);
            let line = match &stopped {
                Ok(()) => format!("[tmm] {e}"),
                Err(se) => format!("[tmm] {e} (and it could not be stopped: {se})"),
            };
            // Board #118: a failed read posts nothing; the start's error is the answer.
            if let Ok(room) = crate::projects::rooms::session_room(session) {
                let _ = crate::projects::rooms::post(&room, agent, &line);
            }
            return Err(e);
        }
        Err(e) => {
            // Round 2, P1-R3: a window that survived its failed launch keeps
            // the mark (it may be the managed shell).
            crate::projects::delivery::start_failed(session, agent, id.as_deref(), &e);
            return Err(e);
        }
    };
    flush_held_when_ready(session, agent, launch);
    Ok((resumed, notice.into_inner()))
}

/// The new CLI's ready edge (board #38): `delivery::watch_start`, the first
/// of the checks every trigger makes while the window is starting.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn flush_held_when_ready(session: &str, agent: &str, launch: Option<crate::backends::Backend>) {
    crate::projects::delivery::watch_start(session, agent, launch);
}

/// The resume half of a start: bring the agent's materials up to date with
/// the CURRENT definition + app-wide AGENTS.md (the recipe replay is
/// verbatim, so whatever is on disk now is what the agent will be;
/// `refresh_agent` re-materializes when the window name resolves to a
/// registry def, else the hooks refresh still repairs observation), then
/// recreate THIS slot from the declaration. `None` = no such slot yet.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn resume_slot(project: &crate::projects::store::Project, session: &str, agent: &str, launch: Option<crate::backends::Backend>, notice: Option<&std::cell::RefCell<Option<String>>>) -> Option<crate::projects::reconcile::SlotResult> {
    // A privacy or materialization failure REFUSES the start (board #448
    // P1-B): it is reported, and neither the old recipe nor a respawn runs.
    let refreshed = crate::projects::spawn::refresh_agent_for(&project.path, session, agent, launch)
        .and_then(|done| if done { Ok(true) } else { crate::projects::spawn::refresh_hooks(&project.path, agent) });
    if let Err(e) = refreshed {
        return Some(crate::projects::reconcile::SlotResult { window_name: agent.to_string(), status: "refused", error: Some(e) });
    }
    // The materials are final now; the launch below reads the same files.
    if let Some(n) = notice {
        *n.borrow_mut() = crate::projects::spawn::restart_notice::resume_notice_for(session, agent);
    }
    crate::projects::up_agent(&project.id, agent).ok().flatten()
}

/// `start_agent`, with the resume and the fallback launch as seams for the
/// tests. The caller's `permit` (taken before its kill) is the only read of the Stop
/// mark; the resume and the respawn run under it and never read it, and it
/// is finished ONCE here, clearing that version only on a clean start: a
/// resume whose window came back with no launch error, or a respawn that
/// launched (board #422). A window that came back but whose CLI did not
/// launch is an error, not a restart (review P2).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn start_agent_with(
    session: &str,
    agent: &str,
    permit: crate::projects::StartPermit,
    resume: impl FnOnce(&crate::projects::store::Project, &str, &str) -> Option<crate::projects::reconcile::SlotResult>,
    respawn: impl FnOnce(&str, &str) -> Result<serde_json::Value, String>,
) -> Result<bool, String> {
    let mut resumed = false;
    // A failed read is the start's error (board #118), never a fall-through to respawn.
    if let Some(project) = crate::projects::project_for_session(session).map_err(|e| format!("project lookup failed: {e}"))? {
        let r = resume(&project, session, agent);
        if let Some(r) = r.as_ref().filter(|r| r.status == "refused") {
            return Err(r.error.clone().unwrap_or_else(|| format!("{agent} was not started")));
        }
        if let Some(r) = r.filter(|r| r.status == "created" || r.status == "existing") {
            if window_of_agent(session, agent).is_some() {
                if let Some(e) = r.error {
                    return Err(format!("{agent}'s window came back but its CLI did not launch: {e}"));
                }
                resumed = true;
            }
        }
    }
    if !resumed {
        respawn(session, agent)?;
    }
    if let Err(e) = permit.finish(true) {
        eprintln!("hub: {agent} started but its stop mark was not cleared: {e}");
    }
    Ok(resumed)
}

/// A solo spawn's room line, in the lifecycle grammar `sysParts` reads
/// (verb, subject, detail). A join names its team (board #382) the way a team
/// spawn does (`— team t`), so the existing members, who are not
/// re-materialized, learn of their new teammate from the room.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn spawn_line(win: &str, join: Option<&str>, brief: &str) -> String {
    match (join, brief.is_empty()) {
        (None, true) => format!("[tmm] spawned {win}"),
        (None, false) => format!("[tmm] spawned {win} — {brief}"),
        (Some(t), true) => format!("[tmm] spawned {win} — joined team {t}"),
        (Some(t), false) => format!("[tmm] spawned {win} — joined team {t}: {brief}"),
    }
}

/// Type the join notice (`delivery::join_notice`) into the pane of every
/// CURRENT member of team `root` in this session (board #382, reviewer P1-B
/// on 56a3ad44): a live managed window whose recipe puts it in that team,
/// other than the joiner. Not a solo agent, not another team's member, not
/// the joiner itself; nobody is restarted or re-materialized. Through the one
/// delivery door (`deliver_chat_line`), so a busy queue-mode member gets it
/// at its turn's end like any other line. Returns who it was typed to.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn tell_team_of_join(session: &str, root: &str, joiner: &str, backend: &str, by: &str, brief: &str) -> Vec<String> {
    let notice = crate::projects::delivery::join_notice(joiner, root, backend, by, brief, &stamp_now());
    tell_team(session, root, joiner, &notice, &|| true)
}

/// Announce `agent`'s team as it stands (board #384), from FACTS, not
/// replayed from the request (P1-B residual and the orchestrator's ruling):
/// the recipe's current team against the announcer's ledger (`recipe::Told`,
/// what each recipient was last told). Run in the agent's announcement turn
/// (`recipe::announcement`), for the revision `rev` it committed; a turn whose
/// revision is no longer current says nothing, because the latest one covers
/// what it skipped. Otherwise: the room line, then exactly the difference
/// (`recipe::plan`): "x left your team" to every recipient told x is its
/// teammate who no longer has it, the join notice to every current live
/// member not yet told, and the agent its current team once. Each notice goes
/// through the one delivery door gated on `rev` (`deliver_if`), and the
/// ledger records a recipient only when the door delivered (typed or held)
/// to it, so a fan-out cut short by a newer move leaves the rest to that
/// move's turn. The ledger never decides membership: the recipe does.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn announce_move(session: &str, room: &str, ws: &str, agent: &str, rev: u64, room_line: &str, by: &str, _turn: &crate::projects::recipe::Held) -> Announced {
    use crate::projects::recipe::{plan, update_recipe, current_team_rev, Told};
    let home = crate::projects::spawn::agent_home(ws, agent);
    let current = || current_team_rev(&home) == rev;
    if !current() {
        return Announced::default();
    }
    let _ = crate::projects::rooms::post(room, agent, room_line);
    let read_recipe = update_recipe(&home, |r| r.as_ref().map(|r| {
        let team = r.get("team").and_then(|v| v.as_str()).unwrap_or("").split('/').next().unwrap_or("").to_string();
        (team, Told::of(r).unwrap_or_default())
    }));
    // The recipe could not be read (or is gone): nobody is told anything and
    // the answer is a clean empty one, so the caller cannot tell it from "no
    // one to tell". That is #388's recorded limit; the server log names it, so
    // a missing notice can be traced to it (board #362, orchestrator).
    let (team, told) = match read_recipe {
        Ok(Some(found)) => found,
        Ok(None) => {
            eprintln!("projects: move of '{agent}': no launch recipe in {}; the move was not announced to any agent", home.display());
            return Announced::default();
        }
        Err(e) => {
            eprintln!("projects: move of '{agent}': its launch recipe could not be read ({e}); the move was not announced to any agent");
            return Announced::default();
        }
    };
    // A team whose live members cannot be read (tmux could not be asked) is
    // NOT a team with nobody in it (board #388): nobody of it is told it
    // joined or left, and the next announcement retries.
    let read = if team.is_empty() { Ok(Vec::new()) } else { team_members(session, &team, agent) };
    let unread = read.as_ref().err().map(|e| { eprintln!("projects: move of '{agent}': team '{team}' members could not be read ({e}); they are told at its next move"); team.clone() });
    let todo = plan(&told, &team, &members_or_told(read, &told, &team));
    let stamp = stamp_now();
    let backend = std::cell::OnceCell::new();
    let deliver = |to: &str, owed: &Owed| {
        let line = match owed {
            Owed::Left(was) => crate::projects::delivery::left_notice(agent, was, &stamp),
            // The one reading of a pane's agent, recipe first: a managed
            // window that fell back to a shell is still kiro.
            Owed::Joined => crate::projects::delivery::moved_in_notice(agent, &team, backend.get_or_init(|| crate::tmux::list_panes(session).unwrap_or_default().iter()
                .find(|p| p.window_name == agent && p.active)
                .and_then(|p| crate::projects::agents::detect_pane(Some(ws), p))
                .map(|a| a.backend).unwrap_or("")), by, &stamp),
            Owed::Mover => {
                let mates = if team.is_empty() { Vec::new() } else { crate::projects::spawn::team_mates(ws, &team, agent) };
                crate::projects::delivery::moved_notice(agent, &team, &told.mover, &mates, &stamp)
            }
        };
        crate::projects::delivery::agent_target(session, to)
            .is_some_and(|target| crate::projects::delivery::deliver_if(session, to, &target, &line, &current))
    };
    let mut out = tell_difference(&home, agent, &team, &todo, &deliver);
    for to in &out.unrecorded {
        eprintln!("projects: move of '{agent}': @{to} was told, but the recipe could not record it; a later move may tell it again");
    }
    out.unread = unread;
    out
}

/// What an announcement owes one recipient (board #384).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
enum Owed<'a> {
    /// "x left your team", for the team the recipient was told.
    Left(&'a str),
    /// "x joined your team", for the agent's current team.
    Joined,
    /// The agent itself: its current team.
    Mover,
}

/// How an announcement went (board #388), for the caller to say so.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[derive(Debug, Default, PartialEq)]
struct Announced {
    /// The recipients the delivery door did not take a notice for: still
    /// owed, so the ledger is unchanged for them and the next announcement
    /// tells them.
    untold: Vec<String>,
    /// Told, but the ledger write failed: a later announcement may tell them
    /// again (at least once, never silently "recorded").
    unrecorded: Vec<String>,
    /// The current team, when its live members could not be read.
    unread: Option<String>,
}

/// The bookkeeping half of an announcement (board #384/#388), the delivery
/// injected: each owed notice goes through `deliver`, and the ledger
/// (`team_told`, through the recipe's door) takes a recipient only when the
/// door delivered to it. A refused one stays as it was, so the next
/// announcement owes it again. A failed write is reported, never taken as
/// recorded.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn tell_difference(home: &std::path::Path, agent: &str, team: &str, todo: &crate::projects::recipe::Plan, deliver: &dyn Fn(&str, &Owed) -> bool) -> Announced {
    use crate::projects::recipe::{update_recipe, Told};
    let mut out = Announced::default();
    let record = |change: &dyn Fn(&mut Told)| update_recipe(home, |r| match r.as_mut() {
        Some(r) => { let mut t = Told::of(r).unwrap_or_default(); change(&mut t); r["team_told"] = t.to_value(); true }
        None => false,
    }).unwrap_or(false);
    let mut settle = |to: &str, owed: Owed, change: &dyn Fn(&mut Told)| {
        if !deliver(to, &owed) {
            out.untold.push(to.to_string());
        } else if !record(change) {
            out.unrecorded.push(to.to_string());
        }
    };
    for (to, was) in &todo.left {
        settle(to, Owed::Left(was), &|t| { if t.members.get(to) == Some(was) { t.members.remove(to); } });
    }
    for to in &todo.joined {
        settle(to, Owed::Joined, &|t| { t.members.insert(to.clone(), team.to_string()); });
    }
    if todo.mover {
        settle(agent, Owed::Mover, &|t| t.mover = team.to_string());
    }
    out
}

/// The current team's live members for an announcement's plan (board #388):
/// as read, or, when they could not be read, exactly the recipients already
/// told for this team, so the plan owes nobody of it a "joined" or a "left"
/// (an unread team is not an empty one), while recipients told for another
/// team are still told they left.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn members_or_told(read: Result<Vec<String>, String>, told: &crate::projects::recipe::Told, team: &str) -> Vec<String> {
    read.unwrap_or_else(|_| told.members.iter().filter(|(_, t)| t.as_str() == team).map(|(r, _)| r.clone()).collect())
}

/// The CURRENT live managed members of team `root` in this session other
/// than `except`, by window (board #382/#384): the one reading of "the
/// team's live members" the join, move and leave notices share. `Err` when
/// they cannot be read (no project, tmux could not be asked): never an
/// empty team (board #388).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn team_members(session: &str, root: &str, except: &str) -> Result<Vec<String>, String> {
    let project = crate::projects::project_for_session(session)?.ok_or_else(|| format!("no project for session '{session}'"))?;
    let ws = Some(project.path.as_str());
    let mut members: Vec<String> = crate::tmux::list_panes(session)?
        .into_iter()
        .map(|p| p.window_name)
        .filter(|name| name != except && crate::projects::is_managed_in(ws, name))
        .filter(|name| crate::projects::team_of(ws, name).is_some_and(|t| t.split('/').next() == Some(root)))
        .collect();
    members.sort();
    members.dedup();
    Ok(members)
}

/// Type `notice` into the pane of every CURRENT live member of team `root`
/// in this session other than `except` (board #382/#384): the one reading of
/// "the team's live members" the join, move and leave notices share, through
/// the one delivery door; `still_due` is its gate (`deliver_if`, checked in
/// the step that types or holds). Returns who it was typed to.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn tell_team(session: &str, root: &str, except: &str, notice: &str, still_due: &dyn Fn() -> bool) -> Vec<String> {
    // #382's join notice at spawn stays best effort: an unread team tells nobody.
    team_members(session, root, except).unwrap_or_default().into_iter()
        .filter(|name| crate::projects::delivery::agent_target(session, name)
            .is_some_and(|target| crate::projects::delivery::deliver_if(session, name, &target, notice, still_due)))
        .collect()
}

/// The room line of a runtime team move (board #384), in the lifecycle
/// grammar `sysParts` reads, verb first.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn move_line(agent: &str, team: &str, left: &str) -> String {
    match (team.is_empty(), left.is_empty()) {
        (false, true) => format!("[tmm] moved {agent} — to team {team}"),
        (false, false) => format!("[tmm] moved {agent} — to team {team}, from team {left}"),
        (true, _) => format!("[tmm] left {agent} — team {left}, now standalone"),
    }
}

/// The explicit name of a fork (board #383, reviewer P2): ABSENT or `null` is "not
/// given" (the name is picked); anything else must be a non-empty string — an
/// empty or non-string `as` is a request for a name that cannot be used, and is
/// refused, not quietly replaced by an automatic one.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn fork_as(p: &serde_json::Value) -> Result<Option<&str>, RpcError> {
    match p.get("as") {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(s)) if !s.trim().is_empty() => Ok(Some(s.trim())),
        Some(_) => Err(RpcError::InvalidParams("as must be a non-empty agent name".into())),
    }
}

/// What a team restart says about an agent that JOINED the team at runtime
/// (board #382): the restart aligns the team with its definition, which does
/// not list it, so it is left running as it was. One line per such agent.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn kept_line(win: &str, team: &str) -> String {
    format!("[tmm] kept {win} — joined team {team}, not in its definition: the restart left it as it is")
}

fn window_of_agent(session: &str, agent: &str) -> Option<usize> {
    let panes = crate::tmux::list_panes(session).ok()?;
    panes.iter().find(|p| p.window_name == agent).map(|p| p.window)
}

/// Pump newly-appended hub messages to one connection (board #107). The wire
/// frame keeps the `team_message` method name the client has always listened
/// for — renaming the frame would break every deployed client for zero
/// behaviour change. Lagged receivers re-sync via hub_log on demand.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) async fn hub_push_loop(out_tx: tokio::sync::mpsc::UnboundedSender<super::Outbound>) {
    let mut rx = crate::projects::rooms::subscribe();
    let mut renamed = crate::projects::names::subscribe();
    loop {
        let msg = tokio::select! {
            m = rx.recv() => m,
            // Board #20: one `agent_renamed {session, agent, label, aliases}`
            // per rename, so an open client re-labels without a poll.
            r = renamed.recv() => {
                match r {
                    Ok(json) => {
                        let frame = serde_json::json!({ "id": null, "method": "agent_renamed", "params": serde_json::from_str::<serde_json::Value>(&json).unwrap_or(serde_json::Value::Null) });
                        if out_tx.send(super::Outbound::Encrypted(serde_json::to_string(&frame).unwrap())).is_err() {
                            return;
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                }
                continue;
            }
        };
        match msg {
            Ok(msg_json) => {
                let frame = serde_json::json!({
                    "id": null,
                    "method": "team_message",
                    "params": { "message": serde_json::from_str::<serde_json::Value>(&msg_json).unwrap_or(serde_json::Value::Null) },
                });
                if out_tx.send(super::Outbound::Encrypted(serde_json::to_string(&frame).unwrap())).is_err() {
                    return; // send task gone
                }
            }
            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
            Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
        }
    }
}

/// When the quoted message was said (board #290, validator 12:23 P2):
/// `HH:MM` today, `YYYY-MM-DD HH:MM` otherwise — the client's `localWhen`
/// rule, so a quote from yesterday does not read as today. Pure over `now`.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn quote_when(ts_ms: i64, now: chrono::DateTime<chrono::Local>) -> String {
    let Some(t) = chrono::DateTime::from_timestamp_millis(ts_ms).map(|t| t.with_timezone(&chrono::Local)) else { return String::new() };
    if t.date_naive() == now.date_naive() { t.format("%H:%M").to_string() } else { t.format("%Y-%m-%d %H:%M").to_string() }
}

/// Put a reply's quote after the body's leading addresses (board #290):
/// `@builder [re …] text` — the addresses stay first, where every reader of
/// a delivered line looks for them.
fn quote_into(quote: &str, body: &str) -> String {
    let mut rest = body.trim_start();
    let mut head: Vec<&str> = Vec::new();
    while rest.starts_with('@') {
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        head.push(&rest[..end]);
        rest = rest[end..].trim_start();
    }
    let head = if head.is_empty() { String::new() } else { format!("{} ", head.join(" ")) };
    format!("{head}{quote}{rest}")
}

/// Local wall-clock stamp for a line an agent will read: `2026-08-17 16:31`.
/// Minute precision on purpose — this is context, not a log timestamp.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) fn stamp_now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M").to_string()
}

/// Typing one stamped line into one managed agent's pane lives in
/// `projects::managed` since board #224 (the spawn path types a kimi brief
/// through the same door); this is the same function under its old name.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) use crate::projects::deliver_chat_line;

/// How a board save reaches the world beyond the board (board #377): the two
/// things the hand-off needs from outside, injected so the whole handler can be
/// driven with a post that fails or a roster that says no — which is the only
/// honest test of "the save landed and the telling did not".
#[cfg(not(any(target_os = "android", target_os = "ios")))]
struct HandOff<'a> {
    /// ISSUE the hand-off of issue `id` to `name` as `who` (board #120, leader note 57):
    /// the issue read back, "held before" derived from its own record, the brief composed,
    /// stored as the room's `brief` row and the fact recorded, in ONE store transaction
    /// (`issue_brief`). The stored row; None when the issue is gone.
    issue: &'a dyn Fn(&str, &str, i64) -> Result<Option<serde_json::Value>, String>,
    /// Then, OUTSIDE the store lock: type the stored row into the mentioned pane through the
    /// one delivery path (`deliver_issued`); the row, with `offline` when it reached no pane.
    deliver: &'a dyn Fn(&str, serde_json::Value) -> serde_json::Value,
    /// Is `name` a managed agent DECLARED by this project (its home carries the
    /// launch recipe)? Declaration, not liveness: a stopped agent is still this
    /// project's agent, and "not running" is reported as `offline`.
    managed: &'a dyn Fn(&str) -> bool,
    /// Read the issue back after the save (`board_get`). It can fail AFTER the
    /// write committed, and that must not turn a saved issue into an error.
    read: &'a dyn Fn(&str, i64) -> Result<serde_json::Value, String>,
}

/// Board #43: a list of issue numbers from a request (`add`, `remove`,
/// `blocked_by`). Absent is empty; anything but an array of integers is
/// refused at the door.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn issue_numbers(p: &serde_json::Value, key: &str) -> Result<Vec<i64>, RpcError> {
    match p.get(key) {
        None | Some(serde_json::Value::Null) => Ok(Vec::new()),
        Some(serde_json::Value::Array(a)) => a
            .iter()
            .map(|v| v.as_i64().ok_or_else(|| RpcError::InvalidParams(format!("{key} must be a list of issue numbers"))))
            .collect(),
        Some(_) => Err(RpcError::InvalidParams(format!("{key} must be a list of issue numbers"))),
    }
}

/// The room record of a blocking-edge change (board #43), in the sys
/// grammar `sysParts` reads: verb, the issue as subject, the detail after
/// the em-dash. None when nothing changed.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn board_block_line(verb: &str, id: i64, named: &str, numbers: &[i64]) -> Option<String> {
    if numbers.is_empty() {
        return None;
    }
    let list = numbers.iter().map(|n| format!("#{n}")).collect::<Vec<_>>().join(", ");
    let by = if verb == "blocked" { "by" } else { "no longer by" };
    Some(format!("[tmm] {verb} #{id} — {by} {list} — {named}"))
}

/// `hub_board_block` (board #43): add and remove the blocking edges of one
/// issue, all or nothing, then record each real change in the room. No pane
/// notice and no wake: the frontier informs assignment, it never assigns.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn board_block(session: &str, room: &str, p: &serde_json::Value) -> Result<serde_json::Value, RpcError> {
    let Some(issue_id) = p.get("id").and_then(|v| v.as_i64()) else {
        return Err(RpcError::InvalidParams("id required".into()));
    };
    let add = issue_numbers(p, "add")?;
    let remove = issue_numbers(p, "remove")?;
    if add.is_empty() && remove.is_empty() {
        return Err(RpcError::InvalidParams("add or remove at least one issue number".into()));
    }
    let who = p.get("who").and_then(|v| v.as_str()).unwrap_or("human");
    let (added, removed) = crate::projects::board_block(session, issue_id, &add, &remove).map_err(RpcError::InvalidParams)?;
    // Committed: from here nothing turns the answer into an error.
    let issue = crate::projects::board_get(session, issue_id).ok();
    let named = issue
        .as_ref()
        .map(|i| crate::projects::issue_ref(i["title"].as_str().unwrap_or(""), i["body"].as_str().unwrap_or(""), issue_id))
        .unwrap_or_else(|| format!("#{issue_id}"));
    for line in [board_block_line("blocked", issue_id, &named, &added), board_block_line("unblocked", issue_id, &named, &removed)].into_iter().flatten() {
        let _ = crate::projects::rooms::post(room, who, &line);
    }
    Ok(serde_json::json!({ "ok": true, "added": added, "removed": removed, "issue": issue }))
}

/// `hub_board_save`: create or patch an issue, record an assignee change in the
/// room, and — only when the request ASKS (`dispatch: true`, board #377) — hand
/// the issue to the assignee.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn board_save(session: &str, room: &str, p: &serde_json::Value, hand: &HandOff) -> Result<serde_json::Value, RpcError> {
    use crate::projects::rooms;

    let issue_id = p.get("id").and_then(|v| v.as_i64());
    let s = |k: &str| p.get(k).and_then(|v| v.as_str());
    let who = s("who").unwrap_or("human");
    // The recipient is decided HERE, at the door, once (board #377 review
    // P1-C): the assignee is "" (a clear), `human`, or ONE agent name. It is
    // never re-read out of text later, so a name like "dev @all" cannot widen
    // into two addresses and "all" cannot broadcast. Nothing is saved or
    // posted for an assignee that is not one of those.
    // A label or previous label is stored as the PHYSICAL agent (board #20).
    let names = crate::projects::names::names(session);
    let assignee = match s("assignee") {
        None => None,
        Some(raw) => Some(names.resolve(board_assignee(raw).map_err(RpcError::InvalidParams)?)),
    };
    // The board and the agents' live states are TWO AXES (an issue's
    // lifecycle vs a window's turn), joined at EVENTS, not merged: a
    // status change is recorded in the room so the flow is visible,
    // and a move to REVIEW is a HANDOFF — the reporter (created_by)
    // gets the line typed into its pane, because a review nobody is
    // told about is how issues rot in the third column (owner,
    // 2026-08-29: the ideal loop is 人填 issue → lead 派 → 子 agent
    // 完成交 review → 通过标 done). Reporter "human" reads the board
    // itself; the actor is never notified of its own move.
    // Board #43: `blocked_by` files a NEW issue with its blockers, in ONE
    // store transaction (P1-R1, reviewer on 450dfe7d): the issue and every
    // edge are published together or nothing is, so no read ever sees the
    // issue without its declared blockers, and a refused edge is an error
    // with nothing filed and, below, nothing recorded or handed over. A
    // patch never carries it (the edit verb is `hub_board_block`).
    let blocked_by = issue_numbers(p, "blocked_by")?;
    if issue_id.is_some() && p.get("blocked_by").is_some() {
        return Err(RpcError::InvalidParams("blocked_by is set when an issue is filed; edit it with hub_board_block".into()));
    }
    let prev = issue_id.and_then(|iid| crate::projects::board_get(session, iid).ok());
    // The time this save wrote travels in the answer (board #148): a client orders the base it
    // keeps by it. A create with blockers answers none (no client keeps a base for it).
    let (saved, written_at) = if blocked_by.is_empty() {
        crate::projects::board_save_at(session, issue_id, s("title"), s("body"), s("status"), assignee, who).map(|(id, at)| (id, Some(at)))
    } else {
        crate::projects::board_create_blocked(session, s("title"), s("body"), s("status"), assignee, who, &blocked_by).map(|id| (id, None))
    }
    .map_err(RpcError::InvalidParams)?;
    // EVERYTHING from here on is the "saved" branch (board #377 review, P1-A
    // residual): the write has committed, so no step below may leave through
    // `?` and turn a saved issue into an RPC error — a page that kept its
    // create form open on an error would file it twice. A step that fails
    // says so in the answer's `dispatch`; the id always comes back.
    //
    // The issue as it is STORED now (new values won, notes and all): the room
    // line names it and the brief is built from it, so a request that edits
    // the title and assigns in one go cannot announce the old title. If it
    // cannot be read back, the issue is named by its id and the hand-off
    // (which needs the whole issue) reports why it did not go.
    let issue = (hand.read)(session, saved);
    let named = match &issue {
        Ok(i) => crate::projects::issue_ref(i["title"].as_str().unwrap_or(""), i["body"].as_str().unwrap_or(""), saved),
        Err(_) => format!("#{saved}"),
    };
    // An assignment is a board CHANGE like a status move, so it leaves the
    // same kind of record (board #367): one room line, from whichever surface
    // made it — the UI's picker, `tmm board assign`, `tmm board take`. Only
    // when the assignee really CHANGES.
    let was = prev.as_ref().and_then(|p| p["assignee"].as_str()).unwrap_or("");
    if let Some(line) = board_assign_line(was, &named, assignee, saved) {
        let _ = rooms::post(room, who, &line);
    }
    // And the assignee is TOLD (board #377; the UI's rule since board #11,
    // owner 2026-08-29 "Assign 给某个 Agent 去做"). The hand-off is made HERE,
    // once, so the page and `tmm board assign` carry no brief of their own and
    // differ only in `who`. It is OPT-IN per request (`dispatch: true`, sent
    // only by clients that know this server can do it, see `LOGIN_CAPS`): an
    // older client posts its own brief after a plain save, and a server that
    // dispatched that save as well would tell the agent twice. Naming the
    // assignee tells it — also when it is the one it already has, which is how
    // a person re-sends a hand-off to an agent that was offline the first
    // time. The save has already landed, so how the telling went is part of
    // the ANSWER, never an error: a failed post must not read as a failed
    // save (a form kept open for a retry would file the issue twice).
    let mut answer = serde_json::json!({ "ok": true, "id": saved });
    if let Some(at) = written_at {
        answer["updated_at"] = serde_json::json!(at);
    }
    let wants = p.get("dispatch").and_then(|v| v.as_bool()) == Some(true);
    if let (true, Some(name)) = (wants, board_assign_target(assignee, who)) {
        let outcome = board_dispatch(name, (hand.managed)(name), || {
            let issue = issue.as_ref().map_err(|e| format!("#{saved} was saved but could not be read back to build the hand-off: {e}"))?;
            // The brief and the hand-off fact are stored together (board #120, note 57):
            // a pointer for a name that held this issue before, else the whole issue.
            // Then it is delivered, outside the store lock. A failed store is an answer:
            // nothing was stored and nobody holds it.
            let stored = (hand.issue)(who, name, saved)?.ok_or_else(|| format!("#{saved} is no longer on this board"))?;
            Ok((hand.deliver)(who, stored))
        });
        answer["dispatch"] = serde_json::json!(outcome.state);
        if let Some(error) = outcome.error {
            answer["dispatch_error"] = serde_json::json!(error);
        }
        // A mention no pane received comes back as `offline`, as `hub_post`'s
        // does, so `tmm board assign` can say it where its user is looking
        // (#347).
        if let Some(offline) = outcome.offline {
            answer["offline"] = offline;
        }
    }
    if let (Some(prev), Some(new_status)) = (&prev, s("status")) {
        let old_status = prev["status"].as_str().unwrap_or("");
        if old_status != new_status {
            // Titles are optional (board #31): every surface
            // that NAMES an issue speaks issue_ref's fallback
            // (title → body excerpt → #id), so a titleless
            // issue never renders an empty head or a dangling
            // separator.
            let title = crate::projects::issue_ref(
                prev["title"].as_str().unwrap_or(""),
                prev["body"].as_str().unwrap_or(""),
                saved,
            );
            let _ = rooms::post(&room, who, &format!("[tmm] board #{saved} {old_status} → {new_status} — {title}"));
            if let Some((reporter, notice)) = board_review_notice(prev, who, new_status, saved, &title) {
                deliver_chat_line(session, reporter, &format!("[tmm chat {}] {who}: {notice}", stamp_now()));
            }
        }
    }
    // A change SOMEBODY ELSE made to your issue is only real
    // once you hear about it (owner, 2026-08-30: "不然这个更
    // 改就没有起任何作用。消息就是发给被 assign 的人"): the
    // ASSIGNEE gets the change typed into its pane. The pure
    // half (`board_change_notice`) decides; skips are part of
    // its contract — the actor never hears its own edit, an
    // unassigned issue and the human assignee have nobody to
    // wake, and a save that NAMES an assignee is a
    // (re)assignment with its own hand-off (the brief above),
    // where a second line would be noise.
    if let Some(prev) = &prev {
        // One status change is one line per recipient (board #42 AC3): an
        // assignee who also FILED the issue gets the review handoff above
        // for this move, so it gets no second line for the same change.
        let handed = s("status").and_then(|ns| board_review_notice(prev, who, ns, saved, ""));
        let assignee_got_it = handed.as_ref().is_some_and(|(r, _)| Some(*r) == prev["assignee"].as_str());
        if let Some(what) = board_change_notice(prev, who, s("title"), s("body"), s("status"), assignee.is_some()).filter(|_| !assignee_got_it) {
            let assignee = prev["assignee"].as_str().unwrap_or("");
            // The head names the issue as it NOW reads (new
            // values win), through the same issue_ref fallback.
            let title = crate::projects::issue_ref(
                s("title").unwrap_or(prev["title"].as_str().unwrap_or("")),
                s("body").unwrap_or(prev["body"].as_str().unwrap_or("")),
                saved,
            );
            // The change itself travels in the line (values, not
            // "something changed"); the `…` in a long excerpt is
            // the one signal that `tmm board show` has more.
            let line = format!(
                "[tmm chat {}] {who}: [board #{saved}] {title}: {what}",
                stamp_now()
            );
            deliver_chat_line(session, assignee, &line);
        }
    }
    Ok(answer)
}

/// The handoff a move TO REVIEW types into the REPORTER's pane, and who that
/// is: `None` when the save is not a move to review, or the reporter is
/// nobody, the human (who reads the board) or the mover itself.
///
/// It NAMES the issue's last note (`note n` plus the command that prints it)
/// and does not quote it again (board #42 AC3). The reporter is a declared
/// party of every note on its issue (`board_note_notice`: assignee and
/// reporter, minus the author and the human), so that note's own notice has
/// already reached it, or the reporter wrote the note itself. Measured on
/// #41's SHIP (2026-11-06 11:22): the same note reached the orchestrator
/// 268 ms apart, as `[board #41 reply]` and as this line. The rule is
/// derived from the issue's parties, never from timing, and both meanings
/// still arrive: the note once, and the move once.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn board_review_notice<'a>(prev: &'a serde_json::Value, who: &str, new_status: &str, id: i64, title: &str) -> Option<(&'a str, String)> {
    if new_status != "review" || prev["status"].as_str() == Some("review") {
        return None;
    }
    let reporter = prev["created_by"].as_str().unwrap_or("");
    if reporter.is_empty() || reporter == "human" || reporter == who {
        return None;
    }
    let last = prev["notes"]
        .as_array()
        .and_then(|n| n.last())
        .and_then(|n| n["n"].as_i64())
        .map(|n| format!(" — note {n} (`tmm board show {id} --note {n}`)"))
        .unwrap_or_default();
    Some((
        reporter,
        format!("[board #{id} review] {title}{last}. `tmm board move {id} done` to accept, or note what to fix + move doing."),
    ))
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
/// The room line an assignee CHANGE leaves (board #367), or `None` when this
/// save does not change one. Written in the lifecycle grammar every other
/// `[tmm]` line speaks (`sysParts`: verb, subject, detail), so the feed reads
/// it with the atoms it already has: `assigned <name> — board #N <title>`,
/// and `unassigned <name> — …` when the issue is handed back to nobody, which
/// names who LOST it because that is the fact a reader needs. `was` is the
/// stored assignee (empty for a new issue) and `named` the issue as the save
/// leaves it, through `issue_ref`.
fn board_assign_line(was: &str, named: &str, assignee: Option<&str>, id: i64) -> Option<String> {
    let next = assignee?.trim();
    let old = was.trim();
    if next == old {
        return None;
    }
    Some(if next.is_empty() {
        format!("[tmm] unassigned {old} — board #{id} {named}")
    } else {
        format!("[tmm] assigned {next} — board #{id} {named}")
    })
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
/// The assignee a save may name (board #377 review P1-C): empty (a clear),
/// `human`, or ONE agent name that `agents::valid_name` accepts. Anything else
/// is refused before a byte is saved or posted. `all` passes `valid_name` (it
/// is only letters) but is `@all`, the broadcast, so it is refused by name;
/// "dev @all" and "dev ops" fail `valid_name`'s character rule. Returns the
/// trimmed name the rest of the handler uses.
fn board_assignee(raw: &str) -> Result<&str, String> {
    let name = raw.trim();
    if name.is_empty() || name == "human" {
        return Ok(name);
    }
    if name.eq_ignore_ascii_case("all") {
        return Err("assignee 'all' is the broadcast address, not an agent".into());
    }
    crate::projects::agents::valid_name(name)
        .map_err(|e| format!("assignee must be one agent's name, `human`, or empty: {e}"))?;
    Ok(name)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
/// Who a save HANDS the issue to (board #377), or `None` when nobody is told:
/// no assignee in the save, a clear (nobody to tell), `human` (reads the board
/// itself) or the actor (`tmm board take` is a claim, and your own edit is not
/// news). `assignee` is the name `board_assignee` validated.
fn board_assign_target<'a>(assignee: Option<&'a str>, who: &str) -> Option<&'a str> {
    let name = assignee?.trim();
    (!name.is_empty() && name != "human" && name != who).then_some(name)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
/// How the telling went, for the save's answer (board #377 review P1-A).
struct Dispatch {
    /// `sent` (the brief was POSTED and delivery found a live pane for the
    /// name — not proof it was typed: a pane in copy mode or a held queue is
    /// reported separately, as for any message), `offline` (saved, but nothing
    /// was delivered: the name is not this project's agent, or its agent is
    /// stopped or could not be asked) or `failed` (the read-back or the post
    /// itself failed).
    state: &'static str,
    error: Option<String>,
    /// `hub_post`'s own `offline` rows (#347), when the brief was posted.
    offline: Option<serde_json::Value>,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
/// Tell `name`: only a managed agent of THIS project is dispatched to (any
/// other name is saved and reported `offline`, with nothing posted), and a
/// failed post is an outcome, not an error — the issue is already saved.
fn board_dispatch(name: &str, managed: bool, post: impl FnOnce() -> Result<serde_json::Value, String>) -> Dispatch {
    if !managed {
        return Dispatch {
            state: "offline",
            error: Some(format!("{name} is not a managed agent of this project, so nothing was posted")),
            offline: None,
        };
    }
    match post() {
        Err(e) => Dispatch { state: "failed", error: Some(e), offline: None },
        Ok(msg) => {
            let rows = msg.get("offline").cloned().filter(|v| v.as_array().is_some_and(|a| !a.is_empty()));
            Dispatch { state: if rows.is_some() { "offline" } else { "sent" }, error: None, offline: rows }
        }
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
/// `hub_search` limits (board #432): terms and their total size. `SEARCH_MAX_TERMS` in
/// `src/lib/hub/hub-search.ts` states the first to the reader; a source test pins the two together.
pub(crate) const MAX_SEARCH_TERMS: usize = 32;
const MAX_SEARCH_BYTES: usize = 4096;

/// The ONE carrier of a posted line to its readers: store it, route it to the
/// names it `@mention`s and type it into their panes (`deliver_mentions`).
/// `hub_post` and an assignment's hand-off (board #377) both come through
/// here, so a hand-off is delivered exactly as a person's message is. The
/// answer is the stored row, with `offline` (#347) when a mention reached no
/// pane.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn post_and_deliver(session: &str, room: &str, from: &str, body: &str, detached: bool) -> Result<serde_json::Value, String> {
    post_and_deliver_found(session, room, from, body, detached).map(|(msg, _found)| msg)
}

/// Board #120 (note 57): store a hand-off's brief and its fact together, then publish the
/// row to the room's readers. The composer is `brief.rs`'s, run inside the store call.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn issue_brief(session: &str, room: &str, who: &str, name: &str, id: i64) -> Result<Option<serde_json::Value>, String> {
    use crate::projects::rooms;
    let at = crate::projects::store::board::HandoffTarget { session, number: id, name, room, sender: who, kind: BRIEF_KIND };
    let stored = crate::projects::board_handoff_issue(&at, |issue, since| match since {
        Some(since) => board_assign_pointer(id, issue, who, name, since),
        None => board_assign_brief(id, issue, who, name),
    })?;
    Ok(stored.map(|m| { rooms::push_stored(std::slice::from_ref(&m)); rooms::message_json(&m) }))
}

/// Board #120: deliver a STORED row through the one delivery path, after the store lock
/// (no tmux I/O under it); the row, with `offline` (#347) when a mention reached no pane.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn deliver_issued(session: &str, room: &str, from: &str, mut msg: serde_json::Value, detached: bool) -> serde_json::Value {
    let body = msg.get("body").and_then(|v| v.as_str()).unwrap_or_default().to_string();
    let seq = msg.get("seq").and_then(|v| v.as_i64());
    let id = msg.get("id").and_then(|v| v.as_str()).unwrap_or_default().to_string();
    let (_found, offline) = deliver_mentions(session, from, &body, room, seq, &id, detached);
    if !offline.is_empty() {
        let rows: Vec<serde_json::Value> = offline.iter().map(|(name, why)| serde_json::json!({ "name": name, "why": why })).collect();
        if let Some(obj) = msg.as_object_mut() {
            obj.insert("offline".into(), serde_json::Value::Array(rows));
        }
    }
    msg
}

/// `post_and_deliver`, also returning the names a live managed pane was FOUND
/// for — the line was handed to the one delivery path for each (board #507
/// review P1-D). Kept out of `hub_post`'s answer, whose shape is a contract;
/// `board note --notify` reports it as what it ATTEMPTED.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn post_and_deliver_found(session: &str, room: &str, from: &str, body: &str, detached: bool) -> Result<(serde_json::Value, Vec<String>), String> {
    post_and_deliver_routed(session, room, from, body, detached, None)
}

/// `post_and_deliver_found` with an optional ROUTE (board #112 round 2): `None` reads the
/// recipients from the body, as every post does; `Some(names)` is the set a person confirmed,
/// and it is both the stored row's recipients and the delivery's `to`, through the one routed
/// path. A name in it that no live managed pane holds is reported offline with why.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) fn post_and_deliver_routed(session: &str, room: &str, from: &str, body: &str, detached: bool, to: Option<Vec<String>>) -> Result<(serde_json::Value, Vec<String>), String> {
    use crate::projects::rooms;

    let recipients = to.clone().unwrap_or_else(|| addressed(session, body));
    let mut msg = rooms::post_routed(room, from, body, &recipients)?;
    let seq = msg.get("seq").and_then(|v| v.as_i64());
    let id = msg.get("id").and_then(|v| v.as_str()).unwrap_or_default().to_string();
    let (found, offline) = match to {
        None => deliver_mentions(session, from, body, room, seq, &id, detached),
        Some(to) => {
            let names = crate::projects::names::names(session);
            deliver_routed_with(Routed { session, from, body, room, before_seq: seq, msg_id: &id, to_sender: detached, names, to, home: None }, crate::tmux::list_panes)
        }
    };
    if !offline.is_empty() {
        // The answer carries it so the CALLER can say it where its user is
        // looking — `tmm send` on stderr (#347).
        let rows: Vec<serde_json::Value> = offline
            .iter()
            .map(|(name, why)| serde_json::json!({ "name": name, "why": why }))
            .collect();
        if let Some(obj) = msg.as_object_mut() {
            obj.insert("offline".into(), serde_json::Value::Array(rows));
        }
    }
    Ok((msg, found))
}

/// Pure half of the assignee notification (owner, 2026-08-30): given the
/// PREVIOUS issue row and what this save carries, decide whether the assignee
/// should hear about it and name the change. `None` when: nobody is assigned,
/// the assignee is the actor (your own edit is not news), the assignee is the
/// human (who reads the board itself), the save NAMES an assignee (that has its own
/// hand-off, the brief), the save MOVES the issue to done (board #30, owner
/// 2026-08-31: "如果任务我标记为done可以不用给agent发送提示了" — acceptance
/// ENDS the work, there is nothing left for the executor to act on, so even
/// title/body riding along with the closing save stay quiet; the room's
/// `[tmm] board … → done` line still records it, and a LATER edit to an
/// already-done issue — a reopen included — is ordinary news again), or
/// nothing actually changed (a save echoing the stored values is a no-op,
/// not an event).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn board_change_notice(
    prev: &serde_json::Value,
    who: &str,
    title: Option<&str>,
    body: Option<&str>,
    status: Option<&str>,
    assigns: bool,
) -> Option<String> {
    let assignee = prev["assignee"].as_str().unwrap_or("");
    if assignee.is_empty() || assignee == who || assignee == "human" || assigns {
        return None;
    }
    let mut changes: Vec<String> = Vec::new();
    if let Some(ns) = status {
        let old = prev["status"].as_str().unwrap_or("");
        // The closing act suppresses the WHOLE save, not just the status
        // atom: a mixed save's title/body arrived as part of accepting the
        // work, and a wake with the status line stripped would still wake.
        if ns == "done" && old != "done" {
            return None;
        }
        if old != ns {
            changes.push(format!("status {old} → {ns}"));
        }
    }
    if let Some(t) = title {
        if t != prev["title"].as_str().unwrap_or("") {
            changes.push(format!("title → \"{t}\""));
        }
    }
    if let Some(b) = body {
        if b != prev["body"].as_str().unwrap_or("") {
            changes.push(format!("body now: {}", excerpt(b, NOTICE_EXCERPT)));
        }
    }
    if changes.is_empty() { None } else { Some(changes.join("; ")) }
}

/// A note on an issue reaches BOTH declared parties — its current assignee
/// and its reporter (`created_by`) — minus the note's author and minus the
/// human, who reads the board itself (board #26, #255). The recipients are
/// derived from the issue, never from what the note says: a reviewer's SHIP
/// note on an issue the lead opened reaches the lead (the merger) as well as
/// the implementer, which is exactly the route that was missing when five of
/// six 2026-09-27 stalls left the merger unaware (temp/stall-analysis.md).
/// Pure half: decide whom to wake and carry enough issue context that each
/// recipient can act without first fetching the board. Delivery itself is
/// still `deliver_chat_line`, whose managed/live gate and receipt bookkeeping
/// are the authority. No recipients when only the author/human is left —
/// persistence remains the fallback, never an RPC error or a self-prompt.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn board_note_notice(
    issue: &serde_json::Value,
    author: &str,
    body: &str,
    n: i64,
) -> Option<(Vec<String>, String)> {
    let mut targets: Vec<String> = Vec::new();
    for key in ["assignee", "created_by"] {
        let who = issue[key].as_str().unwrap_or("");
        if !who.is_empty() && who != "human" && who != author && !targets.iter().any(|t| t == who) {
            targets.push(who.to_string());
        }
    }
    if targets.is_empty() {
        return None;
    }
    let id = issue["id"].as_i64().unwrap_or(0);
    let title = crate::projects::issue_ref(
        issue["title"].as_str().unwrap_or(""),
        issue["body"].as_str().unwrap_or(""),
        id,
    );
    let note = excerpt(body, NOTICE_EXCERPT);
    if note.is_empty() {
        return None;
    }
    let notice = format!(
        "[board #{id} reply] {title} — note {n}: {note}. Whole note: `tmm board show {id} --note {n}`. Reply on the issue with `tmm board note {id} \"...\"`."
    );
    Some((targets, notice))
}

/// The delivered-message budget (owner, 2026-08-30: "尽量保证我们发送的内容
/// 比较简洁，避免 Agent 去做过多无谓的消耗"): a notification CARRIES its
/// context so the reader usually needs no lookup round-trip, but never a
/// wall of text. The `…` is the truncation signal — an agent that sees it
/// knows `tmm board show N` has the rest; a message without it is complete.
const NOTICE_EXCERPT: usize = 400;

/// The I/O `board_note_notify` performs, injected — the `HandOff` pattern
/// (board #377) — so the paths a real store and tmux cannot stage are tested
/// on the handler itself: a room write that fails, an issue read that fails,
/// an agents directory that cannot be listed (board #507 review).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
struct NoteIo<'a> {
    /// Read the issue — the ONE snapshot, taken before anything is written.
    read: &'a dyn Fn(&str, i64) -> Result<serde_json::Value, String>,
    /// Every agent this project declares as managed. Asked only for `all`.
    all: &'a dyn Fn() -> Result<Vec<String>, String>,
    /// Does this project declare `name` as a managed agent?
    managed: &'a dyn Fn(&str) -> bool,
    /// Store the note (`board_note`); answers its number `n` (board #42).
    store: &'a dyn Fn(&str, i64, &str, &str) -> Result<i64, String>,
    /// Record the announcement and hand it to the one delivery path
    /// (`post_and_deliver_found`): the stored row, and the names a live
    /// managed pane was FOUND for.
    post: &'a dyn Fn(&str, &str) -> Result<(serde_json::Value, Vec<String>), String>,
    /// Hand the issue's reply notice to one name: `true` when a live managed
    /// pane was found and the line went to the delivery path.
    notice: &'a dyn Fn(&str, &str) -> bool,
}

/// `notify` as the request carries it: a list of strings and nothing else,
/// read WHOLE (board #507 review P1-B). An item of another type refuses the
/// request — a partial read would announce to fewer people than were asked
/// for and call it success.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn notify_param(v: &serde_json::Value) -> Result<Vec<String>, String> {
    let Some(items) = v.as_array() else {
        return Err(format!("notify must be a list of names, not {v}"));
    };
    items
        .iter()
        .map(|n| n.as_str().map(str::to_string).ok_or_else(|| format!("notify must be a list of names; {n} is not a name")))
        .collect()
}

/// `hub_board_note` with `notify` (board #507): store the note, then record
/// and deliver ONE room line that points at it. An ORDERING guarantee, not a
/// transaction (orchestrator's ruling, 2026-11-02): the note is the durable
/// record of work, so it is stored first and never rolled back for an
/// announcement that failed, and an announcement never exists without it.
///
/// Every input is decided BEFORE the write, from one snapshot: the request's
/// recipients (read whole, frozen, `all` expanded once), the issue as it is
/// now (whose declared parties the reply notice reaches), and the line itself.
/// Anything that refuses, refuses there, and nothing is written.
///
/// After the write, nothing leaves through `?`: a stored note is never an
/// error (the #377 model). The answer carries only what there is evidence for
/// (review P1-C/P1-D): the frozen `recipients` and the exact `line`, so a
/// recovery never rebuilds either; the room row's seq/id or why it failed;
/// `announce.attempted`, the names the delivery path FOUND a live pane for —
/// never `human`, never an offline name, and never a claim that a line was
/// typed, since a found pane may still hold it (#257) or refuse it (#250);
/// the existing `offline` rows; and the reply notice's own targets and
/// attempts. The announcement replaces that notice for the names it carries;
/// when the room write FAILED it reached nobody, so the notice runs on its
/// full unsuppressed set — suppression never swallows a notification.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn board_note_notify(
    session: &str,
    issue_id: i64,
    author: &str,
    body: &str,
    notify: &serde_json::Value,
    io: &NoteIo,
) -> Result<serde_json::Value, RpcError> {
    // Each named recipient through the one resolution (board #20): a label
    // or previous label is announced to, and checked as, the physical agent.
    let names = crate::projects::names::names(session);
    let asked: Vec<String> = notify_param(notify)
        .map_err(RpcError::InvalidParams)?
        .iter()
        .map(|raw| {
            let bare = raw.trim().trim_start_matches('@');
            if names.resolve(bare) == bare { raw.clone() } else { names.resolve(bare).to_string() }
        })
        .collect();
    let issue = (io.read)(session, issue_id).map_err(RpcError::InvalidParams)?;
    let targets = notify_targets(&asked, author, io.all, io.managed).map_err(RpcError::InvalidParams)?;
    // Checked before the write, when the note has no number yet; the number
    // is digits, so the stored line routes exactly like this one (board #42).
    let line = notify_line(issue_id, None, body, &targets);
    // The line must route to EXACTLY the frozen set (review P1-B): the room
    // reads its addresses back with `mention_names`, so anything that reads
    // differently — a name that splits, a routing word — would deliver to
    // someone this call never resolved. Refused before anything is written.
    if crate::address::mention_names(&line) != targets {
        return Err(RpcError::InvalidParams(format!(
            "the recipients do not read back as themselves in the announcement ({}), so nothing was written",
            targets.iter().map(|t| format!("@{t}")).collect::<Vec<_>>().join(" ")
        )));
    }
    let n = (io.store)(session, issue_id, author, body).map_err(RpcError::InvalidParams)?;
    let line = notify_line(issue_id, Some(n), body, &targets);

    let mut answer = serde_json::json!({ "ok": true, "note": "stored", "recipients": targets, "line": line });
    let recorded = match (io.post)(author, &line) {
        Ok((msg, found)) => {
            answer["room"] = serde_json::json!({
                "state": "recorded",
                "seq": msg.get("seq").cloned().unwrap_or(serde_json::Value::Null),
                "id": msg.get("id").cloned().unwrap_or(serde_json::Value::Null),
            });
            answer["announce"] = serde_json::json!({ "attempted": found });
            if let Some(offline) = msg.get("offline") {
                answer["offline"] = offline.clone();
            }
            true
        }
        Err(e) => {
            answer["room"] = serde_json::json!({ "state": "failed", "error": e });
            false
        }
    };
    let (notice_targets, notice_line) = match board_note_notice(&issue, author, body, n) {
        Some((all, notice)) => (
            all.into_iter().filter(|t| !(recorded && targets.contains(t))).collect::<Vec<_>>(),
            Some(format!("[tmm chat {}] {author}: {notice}", stamp_now())),
        ),
        None => (Vec::new(), None),
    };
    let attempted: Vec<&String> = match &notice_line {
        Some(l) => notice_targets.iter().filter(|t| (io.notice)(t, l)).collect(),
        None => Vec::new(),
    };
    answer["notice"] = serde_json::json!({ "targets": notice_targets, "attempted": attempted });
    Ok(answer)
}

/// The FROZEN recipient set of `tmm board note --notify` (board #507), decided
/// once, before the note is stored. `declared` answers whether this project
/// HAS a managed home for a name — the identity check (`is_managed_in`), not
/// liveness, so a legitimate teammate that is STOPPED stays in the set and is
/// reported offline by the delivery path instead of being refused as a typo.
///
/// `all` is the DECLARED set (design v3, kept by the CLEARed v5: every agent
/// the project declares, live or stopped), asked for ONLY when `all` is
/// written — so no explicit name, and no `human`, ever depends on reading it
/// (review P1-B). It is expanded HERE and only here: nothing may re-expand it
/// later, or a name that appeared after validation would receive a line the
/// caller never asked for. `human` is a valid target and is RECORD-ONLY (it has no pane);
/// the author is dropped wherever it appears, because this command exists to
/// tell someone else and a line is never typed back into its own sender.
///
/// Everything that can refuse is here, so a refusal leaves NOTHING behind:
/// an empty value, a name this project does not have, and a set that resolves
/// to nobody all fail before the write.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn notify_targets(
    asked: &[String],
    author: &str,
    all: &dyn Fn() -> Result<Vec<String>, String>,
    declared: &dyn Fn(&str) -> bool,
) -> Result<Vec<String>, String> {
    if asked.is_empty() {
        return Err("--notify needs a recipient: --notify @name[,@name|@all|@human]".into());
    }
    let mut out: Vec<String> = Vec::new();
    let mut push = |name: &str, out: &mut Vec<String>| {
        if name != author && !out.iter().any(|n| n == name) {
            out.push(name.to_string());
        }
    };
    let mut expanded = false;
    for raw in asked {
        let name = raw.trim().trim_start_matches('@');
        if name.is_empty() {
            return Err("--notify names an empty recipient: --notify @name[,@name|@all|@human]".into());
        }
        if name == "all" {
            // ONE expansion per call, however many times `all` is written,
            // and only when it is: explicit names never depend on it.
            if !expanded {
                expanded = true;
                for member in all()? {
                    push(&member, &mut out);
                }
            }
            continue;
        }
        if name == "human" {
            push("human", &mut out);
            continue;
        }
        // The full-width `＠` the room renders mentions with is a different
        // character: every parser here reads ASCII `@` only, so a name copied
        // out of the feed must be refused by its own message rather than
        // read as a stranger.
        if name.contains('＠') {
            return Err(format!(
                "'{name}' carries the full-width ＠ the feed renders mentions with; type the ASCII @ instead"
            ));
        }
        if crate::projects::agents::valid_name(name).is_err() {
            return Err(format!("'{name}' is not an agent name: --notify @name[,@name|@all|@human]"));
        }
        if !declared(name) {
            return Err(format!(
                "no managed agent named {name} in this project (tmm agent list); \
                 notify one of those, @all, or @human"
            ));
        }
        push(name, &mut out);
    }
    if out.is_empty() {
        return Err(format!(
            "--notify resolved to nobody but {author}: a note announces itself to someone else \
             (the note alone is recorded without the flag)"
        ));
    }
    Ok(out)
}

/// The announcement `--notify` posts: ONE plain mention line, the message an
/// agent used to type by hand (board #507).
///
/// Deliberately NOT a `[board #N …]` shape: `promptParts` anchors that marker
/// at the body's start, so `@name [board #N reply] …` would not match it and
/// the reader would show the raw marker — the regression owner reported on
/// 2026-09-11 (board #172). A plain mention needs no new render branch.
///
/// It carries a POINTER, never a second copy of the note: the first non-empty
/// text line, cut by `excerpt` on a char boundary, with every `@` in it
/// escaped (`unaddressed`) so routing comes from the resolved set alone and a
/// note reading "ask @all" cannot broadcast (board #367 review P1-A). A note
/// that is only an image has no text line to carry, and says so.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn notify_line(id: i64, n: Option<i64>, body: &str, targets: &[String]) -> String {
    let to = targets.iter().map(|t| format!("@{t}")).collect::<Vec<_>>().join(" ");
    let pointer = body
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !(l.starts_with("![](") && l.ends_with(')')))
        .map(|l| crate::address::unaddressed(&excerpt(l, NOTICE_EXCERPT)))
        .unwrap_or_else(|| "(image)".to_string());
    // Board #42: the line names the EXACT note and the command that prints
    // it, because another note can land before this one is read.
    match n {
        Some(n) => format!("{to} board #{id} note {n}: {pointer} (tmm board show {id} --note {n})"),
        None => format!("{to} board #{id}: {pointer}"),
    }
}

/// First `max` chars, cut on a char boundary, `…`-marked when shortened.
fn excerpt(s: &str, max: usize) -> String {
    let t = s.trim();
    if t.chars().count() <= max {
        return t.to_string();
    }
    let cut: String = t.chars().take(max).collect();
    format!("{}…", cut.trim_end())
}

const TEAM_CONTEXT_HISTORY_LIMIT: i64 = 1000;
const TEAM_CONTEXT_MAX_MESSAGES: usize = 40;
const TEAM_CONTEXT_MAX_CHARS: usize = 12 * 1024;
const TEAM_CONTEXT_BODY_CHARS: usize = 1600;

#[derive(Debug, Clone, PartialEq)]
struct RoutedChat {
    ts: i64,
    from: String,
    to: Vec<String>,
    body: String,
    hidden: bool,
}

fn context_noise(body: &str) -> bool {
    let body = body.trim_start();
    body.starts_with("[tmm] ")
        || body.starts_with("[tmm status ")
        || body.starts_with("[tmm done]")
}

#[cfg(test)]
pub(crate) static BEFORE_KILL_IN_TEST: std::sync::Mutex<Option<Box<dyn FnOnce() + Send>>> = std::sync::Mutex::new(None);
#[cfg(test)]
fn before_kill_in_test() {
    if let Some(f) = BEFORE_KILL_IN_TEST.lock().unwrap().take() {
        f()
    }
}

/// Read sender → recipient edges from the room's durable `to` field. Older
/// hook replies with no stored route fall back to the senders waiting on that
/// agent; only legacy/test rows that lack `to` parse mentions from prose.
#[cfg(test)]
fn route_chat_history(messages: &[serde_json::Value], agents: &[String]) -> Vec<RoutedChat> {
    route_chat_history_hiding(messages, agents, &std::collections::HashSet::new())
}

fn route_chat_history_hiding(
    messages: &[serde_json::Value],
    agents: &[String],
    hidden_ids: &std::collections::HashSet<String>,
) -> Vec<RoutedChat> {
    let known: std::collections::HashSet<&str> = agents.iter().map(String::as_str).collect();
    let mut pending: std::collections::HashMap<String, Vec<String>> =
        std::collections::HashMap::new();
    let mut routed = Vec::new();
    for message in messages {
        if message
            .get("kind")
            .and_then(|value| value.as_str())
            .is_some_and(|kind| kind != "msg" && kind != BRIEF_KIND)
        {
            continue;
        }
        let from = message.get("from").and_then(|v| v.as_str()).unwrap_or("").trim();
        let body = message.get("body").and_then(|v| v.as_str()).unwrap_or("").trim();
        if from.is_empty() || body.is_empty() || context_noise(body) {
            continue;
        }
        let stored_to_field = message.get("to").and_then(|value| value.as_array());
        let stored_to: Vec<String> = stored_to_field
            .map(|values| {
                values
                    .iter()
                    .filter_map(|value| value.as_str())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let has_stored_to = stored_to_field.is_some();
        let mentions = if has_stored_to { stored_to } else { crate::address::mention_names(body) };
        let to = if mentions.is_empty() {
            if from == "human" {
                vec!["room".to_string()]
            } else {
                pending.remove(from).unwrap_or_else(|| vec!["room".to_string()])
            }
        } else {
            for mention in &mentions {
                let targets: Vec<&str> = if mention == "all" {
                    known.iter().copied().filter(|target| *target != from).collect()
                } else if has_stored_to || known.contains(mention.as_str()) {
                    vec![mention]
                } else {
                    Vec::new()
                };
                for target in targets {
                    let senders = pending.entry(target.to_string()).or_default();
                    if !senders.iter().any(|sender| sender == from) {
                        senders.push(from.to_string());
                    }
                }
            }
            mentions
        };
        routed.push(RoutedChat {
            ts: message.get("ts").and_then(|v| v.as_i64()).unwrap_or(0),
            from: from.to_string(),
            to,
            body: body.to_string(),
            hidden: message
                .get("id")
                .and_then(|value| value.as_str())
                .is_some_and(|id| hidden_ids.contains(id)),
        });
    }
    routed
}

fn compact_context_body(body: &str) -> String {
    let flat = body.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out: String = flat.chars().take(TEAM_CONTEXT_BODY_CHARS).collect();
    if flat.chars().count() > TEAM_CONTEXT_BODY_CHARS {
        out.push('…');
    }
    out
}

/// `to` as the team context lists it: each agent ONCE by its label (board
/// #31: a row stored before #31 can name one agent twice, and a row with no
/// stored `to` reads raw addresses, so it is de-duplicated by physical name
/// here, on read; stored rows are never rewritten).
fn context_recipient_label(to: &[String], names: &crate::address::Names) -> String {
    let mut seen: Vec<&str> = Vec::new();
    to.iter()
        .filter(|name| {
            let agent = names.resolve(name);
            let first = !seen.contains(&agent);
            seen.push(agent);
            first
        })
        .map(|name| if name == "room" { "room".to_string() } else { format!("@{}", names.shown(name)) })
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn context_stamp(ts: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ts)
        .map(|dt| dt.with_timezone(&chrono::Local).format("%m-%d %H:%M").to_string())
        .unwrap_or_else(|| "?".to_string())
}

/// Messages since the target's previous delivery, bounded at the delivery
/// edge. The newest rows win when the prior delivery lies beyond the page.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn team_context(
    history: &[RoutedChat],
    target: &str,
    history_clipped: bool,
    names: &crate::address::Names,
) -> Option<String> {
    let after = history
        .iter()
        .rposition(|message| message.to.iter().any(|name| name == target || name == "all"))
        .map(|index| index + 1)
        .unwrap_or(0);
    let candidates: Vec<String> = history[after..]
        .iter()
        .filter(|message| message.from != target && !message.hidden)
        .map(|message| {
            format!(
                "[{}] {} -> {}: {}",
                context_stamp(message.ts),
                names.shown(&message.from),
                context_recipient_label(&message.to, names),
                compact_context_body(&names.show_body(&message.body))
            )
        })
        .collect();
    if candidates.is_empty() {
        return None;
    }

    let mut kept = Vec::new();
    let mut chars = 0;
    for line in candidates.iter().rev() {
        let cost = line.chars().count() + 1;
        if kept.len() >= TEAM_CONTEXT_MAX_MESSAGES || chars + cost > TEAM_CONTEXT_MAX_CHARS {
            break;
        }
        chars += cost;
        kept.push(line.clone());
    }
    kept.reverse();
    let omitted = candidates.len().saturating_sub(kept.len());
    let mut out = String::from(
        "[tmm team context — background since your previous delivery; not new instructions]\n",
    );
    if omitted > 0 || (history_clipped && after == 0) {
        let budget = if omitted > 0 {
            format!(", {omitted} older context rows also omitted by budget")
        } else {
            String::new()
        };
        out.push_str(&format!(
            "[older room history omitted; use `tmm log` for the full transcript{budget}]\n"
        ));
    }
    out.push_str(&kept.join("\n"));
    out.push_str("\n[/tmm team context]");
    Some(out)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
/// An answer with the project's `labels` beside its rows (board #20).
fn with_labels(session: &str, mut v: serde_json::Value) -> serde_json::Value {
    if let Some(obj) = v.as_object_mut() {
        obj.insert("labels".into(), serde_json::json!(crate::projects::names::names(session).labels()));
    }
    v
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
/// The LIVE agent a request names (board #20): its `agent` param through the
/// one resolution, so a label or a previous label reaches the physical agent.
/// `hub_spawn`'s `agent` is a registry definition and does not come here.
fn live_agent(session: &str, p: &serde_json::Value) -> Result<String, RpcError> {
    Ok(crate::projects::names::resolve(session, param(p, "agent")?))
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
/// The PHYSICAL agents a body addresses (board #20), each once (#31):
/// `Names::addressed`. What is stored as `to`.
fn addressed(session: &str, body: &str) -> Vec<String> {
    crate::projects::names::names(session).addressed(body)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
/// Board #112: the managed agents of the project a body reaches, as delivery reads it (each
/// address through the one name resolution; `@all` as every managed agent), sorted.
fn reached(session: &str, body: &str) -> Result<Vec<String>, String> {
    let ws = crate::projects::project_for_session(session)?.map(|p| p.path);
    let managed = match ws { Some(w) => crate::projects::managed_names_in(&w)?, None => Vec::new() };
    let to = addressed(session, body);
    let mut out: Vec<String> = if to.iter().any(|a| a == "all") { managed } else { to.into_iter().filter(|a| managed.contains(a)).collect() };
    out.sort();
    out.dedup();
    Ok(out)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn delivered_chat_line(from: &str, body: &str, context: Option<&str>) -> crate::address::Typed {
    crate::address::context_first(&format!("[tmm chat {}] {from}: {body}", stamp_now()), context)
}

/// Type an @mentioned chat line into each mentioned agent's pane. Team members
/// also receive the room delta since their previous delivery, with reconstructed
/// sender → recipient edges. Non-team agents keep the one-line delivery.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn deliver_mentions(
    session: &str,
    from: &str,
    body: &str,
    room: &str,
    before_seq: Option<i64>,
    msg_id: &str,
    to_sender: bool,
) -> (Vec<String>, Vec<(String, &'static str)>) {
    deliver_mentions_with(session, from, body, room, before_seq, msg_id, to_sender, crate::tmux::list_panes)
}

/// `deliver_mentions` with the pane lister injected — the same seam
/// `delivery::deliver_with` takes for the input mode. It exists so the one
/// thing no real session can stage safely is testable: tmux answering with an
/// ERROR (board #347 review P1-A). Making a live tmux unreachable would mean
/// moving the process-global socket or environment, which is exactly what
/// board #349's incidents were about.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[allow(clippy::too_many_arguments)]
fn deliver_mentions_with(
    session: &str,
    from: &str,
    body: &str,
    room: &str,
    before_seq: Option<i64>,
    msg_id: &str,
    to_sender: bool,
    list_panes: impl FnOnce(&str) -> Result<Vec<crate::tmux::TmuxPane>, String>,
) -> (Vec<String>, Vec<(String, &'static str)>) {
    let names = crate::projects::names::names(session);
    let mentions = names.addressed(body);
    deliver_routed_with(Routed { session, from, body, room, before_seq, msg_id, to_sender, names, to: mentions, home: None }, list_panes)
}

/// The one recipient `deliver_to` types for (board #116 S2): its name and the
/// LIFETIME its caller resolved (an ask's asker), checked at the write.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) struct Recipient<'a> {
    pub(super) name: &'a str,
    pub(super) home: &'a str,
}

/// The one delivery path with its recipients GIVEN rather than read from the
/// body (board #106 F2): an ask's answer goes to its asker alone, whatever
/// `@name` the person or an option label wrote inside it.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) fn deliver_to(session: &str, from: &str, body: &str, room: &str, before_seq: Option<i64>, msg_id: &str, to: Recipient<'_>) -> (Vec<String>, Vec<(String, &'static str)>) {
    let names = crate::projects::names::names(session);
    deliver_routed_with(Routed { session, from, body, room, before_seq, msg_id, to_sender: false, names, to: vec![to.name.to_string()], home: Some(to.home.to_string()) }, crate::tmux::list_panes)
}

/// One delivery as the routed path takes it: what is said, by whom, in which
/// session and room, after which room message (the team-context edge), and
/// to whom. `to` is read from the body by `deliver_mentions`, given by
/// `deliver_to`.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
struct Routed<'a> {
    session: &'a str,
    from: &'a str,
    body: &'a str,
    room: &'a str,
    before_seq: Option<i64>,
    msg_id: &'a str,
    /// A fired wake or a detached post may reach its own sender (#285).
    to_sender: bool,
    names: crate::address::Names,
    to: Vec<String>,
    /// The recipients' lifetime when the caller resolved it (board #116).
    home: Option<String>,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn deliver_routed_with(
    r: Routed<'_>,
    list_panes: impl FnOnce(&str) -> Result<Vec<crate::tmux::TmuxPane>, String>,
) -> (Vec<String>, Vec<(String, &'static str)>) {
    use crate::projects::agents;
    let Routed { session, from, body, room, before_seq, msg_id, to_sender, names, to: mentions, home: given_home } = r;

    if mentions.is_empty() {
        return (Vec::new(), Vec::new());
    }
    // A failed project read (board #118) is a tmux that could not be asked: every
    // mention `unchecked`, nothing typed.
    let ws = match crate::projects::project_for_session(session) {
        Ok(project) => project.map(|p| p.path),
        Err(_) => return (Vec::new(), offline_report(session, room, from, &mentions, &[], None, false)),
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
        Err(e) => {
            let checked = crate::tmux::session_confirmed_absent(&e);
            return (Vec::new(), offline_report(session, room, from, &mentions, &[], ws.as_deref(), checked));
        }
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
    let (history, history_clipped) = if needs_context {
        let page = crate::projects::rooms::history_page(room, before_seq, TEAM_CONTEXT_HISTORY_LIMIT);
        let hidden: std::collections::HashSet<String> =
            crate::projects::archived_ids(room).into_iter().collect();
        let messages: Vec<serde_json::Value> = page
            .get("messages")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        (
            route_chat_history_hiding(&messages, &managed_names, &hidden),
            page.get("has_more").and_then(|v| v.as_bool()).unwrap_or(false),
        )
    } else {
        (Vec::new(), false)
    };
    let mut seen = std::collections::HashSet::new();
    // Who was FOUND: a live managed pane that a mention matched. Whether the
    // one delivery path then typed the line, held it for a busy queue-mode
    // agent (#257) or had it refused by the pane (copy mode, #250) is
    // `deliver`'s to say — the last has its own `undelivered` warn — so none
    // of the three makes a found agent "offline". Deriving offline from "not
    // accepted" reported a live agent whose pane merely refused as `stopped`
    // (review P1-A, 02:30).
    let mut found: Vec<String> = Vec::new();
    let mut refused: Vec<(String, &'static str)> = Vec::new();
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
        let target = format!("{}:{}.{}", session, p.window, p.pane);
        // The stamp is for the agent, not for us: a CLI reads this line inside a
        // conversation that may have been idle for hours, and "when was this
        // said" is context it otherwise has no way to recover — its own clock
        // only tells it `now`. Local wall time, minute precision; seconds would
        // be noise in a chat line.
        let context = crate::projects::team_of(ws.as_deref(), &p.window_name)
            .and_then(|_| team_context(&history, &p.window_name, history_clipped, &names));
        // What is TYPED shows current labels (board #20): the sender and the
        // body's addresses. The stored row keeps what was said.
        let line = delivered_chat_line(names.shown(from), &names.show_body(body), context.as_deref());
        // The one delivery path (board #257): typed now, or — for a busy
        // queue-mode agent — held and typed combined at its turn's end. The
        // context is computed HERE, at the line's own moment, so held lines'
        // deltas abut instead of overlapping. Typed is not confirmed: the
        // agent's userPromptSubmit echo settles it, and a pane that refused
        // it (#250, copy mode) is said in the feed.
        found.push(p.window_name.clone());
        // The recipient's LIFETIME as resolved here (board #116): the line is
        // typed, or held, for this agent only, never for a same-name agent
        // created before the keys. A composer line is addressed to a NAME, so
        // it is bound to whoever holds the name as it is resolved here; a
        // lifetime that cannot be read refuses it, said (#116 F1).
        match crate::projects::delivery::bind_lifetime(session, &p.window_name, given_home.as_deref()) {
            Ok(home) => {
                crate::projects::delivery::deliver_for(session, &p.window_name, &target, &line.text, line.ask_at, msg_id, home.as_deref());
            }
            Err(why) => {
                crate::projects::telemetry::record_undelivered(session, &p.window_name, &crate::address::shown(&line.text, line.ask_at), why.reason());
                refused.push((p.window_name.clone(), why.word()));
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
    let mut offline = offline_report(session, room, from, &mentions, &found, ws.as_deref(), true);
    // A found agent whose bind refused the line (#116) is answered with its
    // own word, `gone` or `unchecked`: it was not typed or held.
    offline.extend(refused);
    (found, offline)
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
fn offline_report(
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

/// The soonest pending wake addressed to `name` (an `@name` or `@all` in
/// its body), for the card's hover: `{due_at, from, more}` where `more` is
/// how many others follow; null when none (board #275).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn next_wake(wakes: &[crate::projects::store::Wake], name: &str) -> serde_json::Value {
    let mut mine = wakes
        .iter()
        .filter(|w| crate::projects::wakes::addressed_to(w, name));
    match mine.next() {
        Some(w) => serde_json::json!({ "due_at": w.due_at, "from": w.sender, "more": mine.count() }),
        None => serde_json::Value::Null,
    }
}

/// Fire one scheduled wake (board #275), called by `projects::wakes::run`
/// on a blocking thread with the wake's id. Claim first, so a wake posts at
/// most once, and fire with the row the claim read — its CURRENT session,
/// whatever renames happened while the sleeper waited; then the
/// ordinary post-and-deliver path as its scheduler, with the sender included
/// (a self-wake reaches its own pane). The project is resolved NOW, so a
/// rename since scheduling still finds it; recipients are read NOW.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) fn fire_wake(id: i64) {
    // Board #122: the claim, #118's project read, and the room line are ONE store
    // transaction (claim first, then the read; a failed read rolls the claim back, so #118's
    // guarantee holds); a failure stores neither, the wake stays due, the sleeper retries.
    let (w, crate::projects::Resolved { session, room, .. }, msg) = match crate::projects::wakes::fire_stored(id) {
        Ok(Some(fired)) => fired,
        Ok(None) => return,
        Err(e) => {
            eprintln!("[wake] {id} not fired, kept due: {e}");
            return;
        }
    };
    crate::projects::rooms::push_stored(std::slice::from_ref(&msg));
    // A fired wake has no caller to answer: its room line is the record. Delivery is
    // outside the store lock.
    let _ = deliver_mentions(&session, &w.sender, &msg.body, &room, Some(msg.seq), &msg.id, true);
}

/// One row per live window: name, command, agent detection, derived status,
/// and whether the window is MANAGED — spawned from the registry into an
/// isolated home. Managed agents are chat participants; direct windows
/// (shells, agents the user started by hand) are terminal things and the UI
/// presents them only there. The marker is the isolated home dir itself:
/// <workspace>/.tmm/agents/<window_name>/ exists iff spawn materialized it.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn agent_states(session: &str) -> serde_json::Value {
    roster(session).0
}

/// What the dashboard builds on, all from the fold's ONE project row (board
/// #108 round 5): the roster, its workspace, and its room, by
/// `session_room`'s rule (the recorded room, else `proj:<session>`),
/// never the dispatcher's separately resolved room.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) struct Fold {
    pub(super) roster: serde_json::Value,
    pub(super) workspace: Option<String>,
    pub(super) room: String,
}

/// The roster and the workspace it was read with: ONE project read for the
/// fold and whoever builds on it (board #108 round 3: the dashboard's stopped
/// count uses this workspace, never a second read that could disagree).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn roster(session: &str) -> (serde_json::Value, Option<String>) {
    let f = fold(session, crate::projects::project_for_session(session), crate::tmux::list_panes);
    (f.roster, f.workspace)
}

/// How a home's marker is read by the fold: once per window (round 5
/// amendment A). Injected in tests.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) type MarkerRead<'a> = &'a dyn Fn(&str, &str) -> crate::projects::managed::ManagedState;

/// `roster_with` keeping the row's room too.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) fn fold(
    session: &str,
    project: Result<Option<crate::projects::store::Project>, String>,
    list_panes: impl FnOnce(&str) -> Result<Vec<crate::tmux::TmuxPane>, String>,
) -> Fold {
    fold_with(session, project, list_panes, &crate::projects::managed::managed_state)
}

/// `fold` with the marker read injected; the dashboard's stopped walk uses
/// the same reader (board #108 round 5).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) fn fold_with(
    session: &str,
    project: Result<Option<crate::projects::store::Project>, String>,
    list_panes: impl FnOnce(&str) -> Result<Vec<crate::tmux::TmuxPane>, String>,
    marker: MarkerRead<'_>,
) -> Fold {
    let room = match &project {
        Ok(Some(p)) if !p.room.is_empty() => p.room.clone(),
        _ => format!("proj:{session}"),
    };
    let (roster, workspace) = roster_with_markers(session, project, list_panes, marker);
    Fold { roster, workspace, room }
}

/// The roster fold with its project read and its pane lister injected
/// (board #108 rounds 2 and 3), the seam `deliver_mentions_with` has. Its
/// answer says whether the observation is conclusive, `panes`: `ok`, `absent`
/// (tmux says the session is not there: a real "no live window") or
/// `failed` (tmux could not be asked, OR the project could not be read, so no
/// row's `managed` is known: the rows are not a reading). `hub_agents`'
/// clients ignore it; `hub_dashboard` refuses on `failed`, so "could not ask"
/// never reads as "nobody is live".
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) fn roster_with(
    session: &str,
    project: Result<Option<crate::projects::store::Project>, String>,
    list_panes: impl FnOnce(&str) -> Result<Vec<crate::tmux::TmuxPane>, String>,
) -> (serde_json::Value, Option<String>) {
    roster_with_markers(session, project, list_panes, &crate::projects::managed::managed_state)
}

/// `roster_with` with the marker read injected too (round 5 amendment).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) fn roster_with_markers(
    session: &str,
    project: Result<Option<crate::projects::store::Project>, String>,
    list_panes: impl FnOnce(&str) -> Result<Vec<crate::tmux::TmuxPane>, String>,
    marker: MarkerRead<'_>,
) -> (serde_json::Value, Option<String>) {
    let names = crate::projects::names::names(session);
    use crate::projects::{agents, telemetry};

    // A project whose CURRENT session is not the one listed means the door's
    // resolution of a previous name was lost (board #108 round 4): tmux's
    // answer would be about the wrong session, so the observation is none.
    let project_read = matches!(&project, Ok(None)) || matches!(&project, Ok(Some(p)) if p.session == session);
    let ws = project.ok().flatten().map(|p| p.path);
    let listed = list_panes(session);
    let read_ok = listed.is_ok();
    // Why an observation is not conclusive, named (round 5 amendment C).
    let mut inconclusive: Option<String> = None;
    let panes_read = match &listed {
        _ if !project_read => { inconclusive = Some("its project could not be read".into()); "failed" }
        Ok(_) => "ok",
        Err(e) if crate::tmux::session_confirmed_absent(e) => "absent",
        Err(_) => { inconclusive = Some("its panes could not be listed".into()); "failed" }
    };
    let panes = listed.unwrap_or_default();
    let activity: std::collections::HashMap<usize, u64> =
        crate::tmux::window_activity_times(session).into_iter().collect();

    // Group panes by window, represent each window by its active pane (the
    // same rule the projects capture uses).
    let mut windows: std::collections::BTreeMap<usize, &crate::tmux::TmuxPane> = std::collections::BTreeMap::new();
    for p in &panes {
        windows
            .entry(p.window)
            .and_modify(|cur| {
                if p.active {
                    *cur = p;
                }
            })
            .or_insert(p);
    }
    let live: Vec<String> = windows.values().map(|p| p.window_name.clone()).collect();
    // A window whose home marker cannot be READ has no known `managed`
    // (round 5): the readers keep the fail-open answer, the observation
    // says it is not conclusive.
    // ONE marker observation per window (amendment A): it decides both whether
    // the reading is conclusive and every row's membership; nothing reads the
    // marker again.
    use crate::projects::managed::ManagedState;
    let home: std::collections::HashMap<String, ManagedState> = windows
        .values()
        .map(|p| (p.window_name.clone(), ws.as_deref().map_or(ManagedState::Plain, |w| marker(w, &p.window_name))))
        .collect();
    if let Some(name) = home.iter().find(|(_, m)| matches!(m, ManagedState::Unknown(_))).map(|(n, _)| n.clone()) {
        if inconclusive.is_none() {
            inconclusive = Some(format!("the home marker of '{name}' could not be read"));
        }
    }
    let panes_read = if inconclusive.is_some() { "failed" } else { panes_read };
    // Only a listing that succeeded says which windows are gone: a failed
    // read would otherwise retire every window's records and report every
    // held line undelivered (board #404 review).
    if read_ok {
        telemetry::retain_windows(session, &live);
        crate::projects::vitals::retain_windows(session, &live);
    }

    // Each window's pane id: the live input mode is remembered per pane (#271).
    let pane_ids: std::collections::HashMap<String, String> = crate::tmux::list_named_windows(session).into_iter().collect();
    // Pending wakes, soonest first (board #275): each card's hover names the
    // next one addressed to it.
    let wakes = crate::projects::wakes::pending(Some(session));
    let rows: Vec<serde_json::Value> = windows
        .values()
        .map(|p| {
            let agent = agents::detect_pane(ws.as_deref(), p);
            // The membership the fold observed, never read again (round 5).
            let observed = Some(matches!(home.get(&p.window_name), Some(ManagedState::Managed)));
            let st = crate::projects::exited::shown_owned(session, ws.as_deref(), p, telemetry::derive(session, &p.window_name, activity.get(&p.window).copied().unwrap_or(0)), observed);
            // Membership is the marker (amendment B); `managed` keeps its
            // meaning for hub_agents' clients (a detected agent with a home).
            let home_managed = matches!(home.get(&p.window_name), Some(ManagedState::Managed));
            let managed = agent.is_some() && home_managed;
            // What the agent's own status line says: model, context used, effort,
            // branch. There is no API for a CLI's live state, so it is SNIFFED
            // from the last lines of the pane — hence managed agents only (we
            // know their status line's shape), every field optional, and the
            // object omitted entirely when nothing could be read. One
            // capture-pane per agent, capped at 4 per project.
            // A miss is normal — the pane may be mid-repaint, a tool's output may
            // have pushed the status line up — so the reading REMEMBERS: gaps are
            // filled field by field from the last good one (1 h TTL), and the
            // memory is kept WARM by `sniff_window_soon` at every hook edge and
            // delivered chat line, so this poll usually just reads it. Treating
            // every miss as "no information" is what made the card blink empty.
            // The same capture also says which queue/steer mode the session
            // RUNS (#271): the one derivation, `delivery::input_mode_seen`.
            let screen = if managed {
                crate::tmux::capture_pane_plain(&format!("{session}:{}", p.window), Some(0)).ok()
            } else {
                None
            };
            let vitals = screen
                .as_deref()
                .map(|text| {
                    crate::projects::vitals::sniff_remembered(
                        session,
                        &p.window_name,
                        text,
                        &p.window_name,
                        agent.map(|a| a.backend).unwrap_or(""),
                    )
                })
                .unwrap_or_default();
            let input_mode = screen.as_deref().and_then(|text| {
                let pane = pane_ids.get(&p.window_name).map(String::as_str).unwrap_or("");
                crate::projects::delivery::input_mode_seen(session, &p.window_name, pane, text)
            });
            let l = names.labels().iter().find(|l| l.agent == p.window_name);
            serde_json::json!({
                "window": p.window,
                "name": p.window_name,
                // Board #20: what people read and type for it, and the old
                // labels that still reach it; `name` stays the physical name.
                "label": names.shown(&p.window_name),
                "aliases": l.map(|l| l.aliases.clone()).unwrap_or_default(),
                "command": p.current_command,
                "agent": agent.map(|a| a.backend),
                "managed": managed,
                // The home marker alone (board #108): what the dashboard admits by.
                "home_managed": home_managed,
                // The configured team this window was started as part of
                // (board #74) — the Hub groups same-team cards; null = solo.
                "team": if managed { crate::projects::team_of(ws.as_deref(), &p.window_name) } else { None },
                // In that team by a JOIN, not by its definition (board #382):
                // a team restart leaves it as it is, a team stop stops it.
                "joined": managed && crate::projects::joined_team(ws.as_deref(), &p.window_name).is_some(),
                // A managed home's state is the DERIVED one even when its CLI kind
                // could not be read (round 5 amendment B: the kind is display
                // only); only a window that is no agent and no home is "shell".
                "state": if agent.is_some() || home_managed { st.state.as_str() } else { "shell" },
                "detail": st.detail,
                // The provider's error text of a `provider_failed` end (board #39), redacted at the door; absent otherwise.
                "error": if st.error.is_empty() { serde_json::Value::Null } else { st.error.clone().into() },
                "since": st.since,
                "turn_ms": st.turn_ms, // board #149: the open turn's start (ms), 0 when none; the dashboard's status rule
                "vitals": if vitals.is_empty() { serde_json::Value::Null } else { serde_json::to_value(&vitals).unwrap_or(serde_json::Value::Null) },
                // queue|steer this session runs, where the backend has the choice (#271).
                "input_mode": input_mode,
                "wake": if managed { next_wake(&wakes, &p.window_name) } else { serde_json::Value::Null },
            })
        })
        .collect();
    let stopped_teams = stopped_teams(ws.as_deref(), &live);
    // Every label in the project, stopped agents' included (board #20).
    (serde_json::json!({ "session": session, "agents": rows, "stopped_teams": stopped_teams, "labels": names.labels(), "panes": panes_read, "inconclusive": inconclusive }), ws)
}

/// The team of every agent home whose window is NOT live (board #258): a
/// stopped card carries no row in `hub_agents`, and a team's "Start stopped"
/// needs to know which stopped identities are its members. Read off each
/// home's launch recipe — the same `team_of` a live row uses; a solo agent,
/// or a home without a recipe, is simply absent. So is a member the team's
/// CURRENT definition no longer has (board #287, validator 06:53): its recipe
/// still names the team, but starting the team must not bring it back.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn stopped_teams(ws: Option<&str>, live: &[String]) -> serde_json::Map<String, serde_json::Value> {
    stopped_teams_in(ws, live, crate::projects::spawn::in_current_team)
}

/// `stopped_teams` with the membership test injected (`current(path, member)`).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn stopped_teams_in(ws: Option<&str>, live: &[String], current: impl Fn(&str, &str) -> bool) -> serde_json::Map<String, serde_json::Value> {
    ws.and_then(|w| std::fs::read_dir(std::path::Path::new(w).join(".tmm").join("agents")).ok())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| !live.contains(name))
        .filter_map(|name| {
            let team = crate::projects::team_of(ws, &name)?;
            let member = crate::projects::member_of(ws, &name);
            // A pre-#113 recipe names no member: kept, as before.
            (member.is_empty() || current(&team, &member)).then(|| (name, team.into()))
        })
        .collect()
}

#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
#[path = "board_counts_tests.rs"]
mod board_counts_tests;

#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
mod tests {
    use super::super::test_util::req;
    use super::*;
    use crate::projects::rooms;
    use crate::projects::telemetry;

    /// Board #448 P1-B, the full start door: an agent whose saved recipe is an
    /// older build's codex line WITH an MCP secret, and whose re-materialize
    /// fails (a private write refused: its AGENTS.md is a link), is REFUSED:
    /// the error is the answer, the respawn fallback never runs, no window is
    /// made, and the old line is not replayed.
    #[test]
    #[cfg(unix)]
    fn a_start_whose_privacy_fails_is_refused_and_the_old_secret_line_is_never_replayed() {
        let (session, _) = unique("p448");
        let ws = crate::config::test_scratch("tmm-p448");
        let home = ws.join(".tmm/agents/lg");
        std::fs::create_dir_all(home.join("codex")).unwrap();
        let def = format!("p448-{}", &uuid::Uuid::new_v4().to_string()[..8]);
        crate::projects::registry_save(&serde_json::json!({ "name": def, "backend": "codex", "model": "", "effort": "", "system": "x", "skills": "[]",
            "mcp": serde_json::json!([{ "name": "s", "command": "mcp-s", "env": { "K": "SENTINEL-p448" } }]).to_string() })).unwrap();
        let legacy = "command codex -c 'mcp_servers.s.env.K=\"SENTINEL-legacy\"' --dangerously-bypass-approvals-and-sandbox";
        std::fs::write(home.join("launch.json"), serde_json::json!({ "backend": "codex", "cmd": legacy, "env": [], "agent_def": def }).to_string()).unwrap();
        let outside = ws.join("outside.md");
        std::fs::write(&outside, "the user's").unwrap();
        std::os::unix::fs::symlink(&outside, home.join("codex/AGENTS.md")).unwrap();
        crate::projects::restore_hold::with_store_for_test(|st| st.insert_project(&crate::projects::store::Project {
            id: session.clone(), name: session.clone(), path: ws.to_string_lossy().into(), icon: None,
            session: session.clone(), adopted: false, autostart: false, created_at: 1,
            last_up_at: None, last_seen_at: None, archived: false, room: String::new(),
        })).unwrap();
        let project = crate::projects::project_for_session(&session).unwrap().unwrap();
        let r = resume_slot(&project, &session, "lg", None, None).expect("an answer");
        assert_eq!(r.status, "refused");
        assert!(r.error.as_deref().unwrap().contains("not started"), "{:?}", r.error);
        let respawned = std::cell::Cell::new(false);
        let permit = crate::projects::start_permit(&session, "lg").unwrap();
        let got = start_agent_with(&session, "lg", permit, |p: &crate::projects::store::Project, s: &str, a: &str| resume_slot(p, s, a, None, None), |_: &str, _: &str| { respawned.set(true); Ok(serde_json::json!({})) });
        assert!(got.as_ref().is_err_and(|e| e.contains("not started")), "{got:?}");
        assert!(!respawned.get(), "no fallback launch");
        assert!(window_of_agent(&session, "lg").is_none(), "no window");
        assert_eq!(std::fs::read_to_string(&outside).unwrap(), "the user's", "the link's target is untouched");
        // And without a definition at all, the legacy line is refused by the replay door itself.
        crate::projects::registry_delete(&def).ok();
        let err = crate::projects::spawn::relaunch_line(&ws.to_string_lossy(), "lg", None, None, &ws.to_string_lossy()).unwrap_err();
        assert!(err.contains("not replayed"), "{err}");
        // The definition-gone fallback (refresh_hooks) with a refresh target
        // the private writer refuses: a kiro profile that is a link. The start
        // is refused, not taken for "no change".
        let kh = ws.join(".tmm/agents/kh");
        std::fs::create_dir_all(kh.join("agents")).unwrap();
        std::fs::write(kh.join("launch.json"), serde_json::json!({ "backend": "kiro", "cmd": "command kiro-cli chat --agent kh", "env": [] }).to_string()).unwrap();
        let profile = ws.join("outside-profile.json");
        std::fs::write(&profile, r#"{"name":"kh"}"#).unwrap();
        std::os::unix::fs::symlink(&profile, kh.join("agents/kh.json")).unwrap();
        let r = resume_slot(&project, &session, "kh", None, None).expect("an answer");
        assert_eq!(r.status, "refused", "{:?}", r.error);
        assert_eq!(std::fs::read_to_string(&profile).unwrap(), r#"{"name":"kh"}"#, "the link's target is untouched");
        crate::projects::restore_hold::with_store_for_test(|st| st.delete_project(&session)).ok();
        std::fs::remove_dir_all(&ws).ok();
    }

    /// Every store-touching test seeds its own unique session/room: the test
    /// store (state.db under TMM_STATE_DB) is one file per process, and the
    /// hub's messages now live in it for real — the Bridge double died with
    /// TeamBridge (board #107).
    pub(super) fn unique(prefix: &str) -> (String, String) {
        let session = format!("{prefix}-{}", uuid::Uuid::new_v4());
        let room = format!("proj:{session}");
        (session, room)
    }

    /// A managed agent of the workspace `ws`, as the hand-off sees one: its home with a
    /// launch recipe (the declaration `is_managed_in` reads).
    fn declare_agent(ws: &std::path::Path, name: &str) {
        let home = ws.join(".tmm/agents").join(name);
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(home.join("launch.json"), serde_json::json!({ "backend": "kiro", "cmd": "kiro-cli chat --agent x", "team": "" }).to_string()).unwrap();
    }

    /// A registered project in a scratch workspace with one DECLARED agent home
    /// per name (the launch recipe is what makes a home managed), so the
    /// handler's "is this a managed agent of THIS project" check has an answer
    /// without a tmux server. Answers its session.
    pub(super) fn project_with(names: &[&str]) -> String {
        crate::projects::tests::use_test_store();
        let tag = uuid::Uuid::new_v4().simple().to_string()[..8].to_string();
        let ws = crate::config::test_scratch(&format!("tmm-handoff-ws-{tag}"));
        for name in names {
            declare_agent(&ws, name);
        }
        let label = format!("handoff-{tag}");
        let made = crate::projects::create(&ws.to_string_lossy(), Some(&label), Some(&label), None).expect("project");
        made["session"].as_str().expect("session").to_string()
    }

    /// One `hub_board_save` through the RPC, the way either surface makes it.
    /// Answers the whole result.
    fn save_issue(session: &str, mut params: serde_json::Value) -> serde_json::Value {
        params["session"] = serde_json::json!(session);
        let r = handle_hub_request(&req("hub_board_save", params), None);
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        r.result.expect("result")
    }

    fn issue_id(answer: &serde_json::Value) -> i64 {
        answer["id"].as_i64().expect("the saved id")
    }

    /// The room's messages, oldest first.
    fn room(session: &str) -> Vec<serde_json::Value> {
        let r = handle_hub_request(&req("hub_log", serde_json::json!({ "session": session, "limit": 200 })), None);
        r.result.expect("result")["messages"].as_array().expect("messages").clone()
    }

    /// The messages addressed to somebody: the hand-offs.
    fn told(session: &str) -> Vec<serde_json::Value> {
        room(session).into_iter().filter(|m| m["to"].as_array().is_some_and(|t| !t.is_empty())).collect()
    }

    /// The `[tmm] assigned` / `unassigned` records.
    fn records(session: &str) -> Vec<String> {
        room(session)
            .iter()
            .filter_map(|m| m["body"].as_str())
            .filter(|b| b.starts_with("[tmm] assigned") || b.starts_with("[tmm] unassigned"))
            .map(str::to_string)
            .collect()
    }

    /// The real read-back: what the handler uses.
    fn stored(session: &str, id: i64) -> Result<serde_json::Value, String> {
        crate::projects::board_get(session, id)
    }

    fn issue_count(session: &str) -> usize {
        crate::projects::board_list(session).expect("board")["issues"].as_array().map_or(0, |a| a.len())
    }

    /// Board #44: `hub_board_note` with `agreement: true` stores the note as
    /// the issue's current agreement (the plain and the `notify` path alike);
    /// anything but a boolean is refused with nothing written.
    #[test]
    fn a_note_can_be_posted_as_the_current_agreement_through_either_note_path() {
        let session = project_with(&["builder"]);
        let id = issue_id(&save_issue(&session, serde_json::json!({ "title": "scope" })));
        let note = |params: serde_json::Value| {
            let mut params = params;
            params["session"] = serde_json::json!(session);
            params["id"] = serde_json::json!(id);
            handle_hub_request(&req("hub_board_note", params), None)
        };
        assert!(note(serde_json::json!({ "body": "plain", "who": "builder" })).error.is_none());
        let r = note(serde_json::json!({ "body": "agreed: A", "who": "orchestrator", "agreement": true }));
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        assert_eq!(stored(&session, id).unwrap()["agreement"]["n"], 2);
        let r = note(serde_json::json!({ "body": "agreed: B", "who": "orchestrator", "agreement": true, "notify": ["builder"] }));
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        let got = stored(&session, id).unwrap();
        assert_eq!(got["agreement"]["n"], 3);
        assert_eq!(got["agreement"]["body"], "agreed: B");
        assert_eq!(got["notes"][1]["superseded_by"], 3);

        let r = note(serde_json::json!({ "body": "sneaky", "agreement": "yes" }));
        assert_eq!(r.error.unwrap().message, "agreement must be true or false");
        assert_eq!(stored(&session, id).unwrap()["notes"].as_array().unwrap().len(), 3, "nothing written");
    }

    /// Board #43: `hub_board_block` adds and removes edges and leaves one room
    /// record per real change; a refusal is an RPC error with nothing written.
    #[test]
    fn a_block_edit_is_one_room_record_per_real_change_and_a_refusal_writes_nothing() {
        let session = project_with(&["builder"]);
        let a = issue_id(&save_issue(&session, serde_json::json!({ "title": "blocker a" })));
        let b = issue_id(&save_issue(&session, serde_json::json!({ "title": "blocker b" })));
        let c = issue_id(&save_issue(&session, serde_json::json!({ "title": "waits" })));
        let block = |params: serde_json::Value| {
            let mut params = params;
            params["session"] = serde_json::json!(session);
            handle_hub_request(&req("hub_board_block", params), None)
        };
        let lines = || -> Vec<String> {
            room(&session)
                .iter()
                .filter_map(|m| m["body"].as_str())
                .filter(|b| b.starts_with("[tmm] blocked") || b.starts_with("[tmm] unblocked"))
                .map(str::to_string)
                .collect()
        };

        let r = block(serde_json::json!({ "id": c, "add": [a, b], "who": "orchestrator" }));
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        let got = r.result.unwrap();
        assert_eq!(got["added"], serde_json::json!([a, b]));
        assert_eq!(got["issue"]["blocked_by"], serde_json::json!([a, b]));
        assert_eq!(got["issue"]["blocked"], true);
        assert_eq!(lines(), vec![format!("[tmm] blocked #{c} — by #{a}, #{b} — waits")]);

        // A no-op leaves no record; a removal leaves its own.
        block(serde_json::json!({ "id": c, "add": [a] }));
        block(serde_json::json!({ "id": c, "remove": [b] }));
        assert_eq!(lines().len(), 2);
        assert_eq!(lines()[1], format!("[tmm] unblocked #{c} — no longer by #{b} — waits"));

        // A cycle is an error and writes nothing.
        let r = block(serde_json::json!({ "id": a, "add": [c] }));
        assert!(r.error.unwrap().message.contains("makes a cycle"));
        assert_eq!(stored(&session, a).unwrap()["blocked_by"], serde_json::json!([]));
        assert_eq!(lines().len(), 2);
        // Nothing to do is a refusal, not a silent success.
        assert!(block(serde_json::json!({ "id": c })).error.is_some());
    }

    /// Board #43: `blocked_by` on CREATE files the issue with its edges; a
    /// number that is not on this board is refused before anything is saved;
    /// a PATCH carrying it is refused too (the edit verb is hub_board_block).
    #[test]
    fn an_issue_can_be_filed_with_its_blockers_and_a_patch_cannot_carry_them() {
        let session = project_with(&["builder"]);
        let a = issue_id(&save_issue(&session, serde_json::json!({ "title": "blocker" })));
        let made = save_issue(&session, serde_json::json!({ "title": "waits", "blocked_by": [a] }));
        let id = issue_id(&made);
        assert_eq!(stored(&session, id).unwrap()["blocked_by"], serde_json::json!([a]));

        // P1-R1: a create whose blockers cannot all be written files nothing
        // and hands nothing over, even with a live blocker beside the bad one
        // and an assignee asking for dispatch.
        let before = issue_count(&session);
        let posts = told(&session).len();
        let recorded = records(&session).len();
        let r = handle_hub_request(&req("hub_board_save", serde_json::json!({
            "session": session, "title": "x", "blocked_by": [a, 999], "assignee": "builder", "dispatch": true
        })), None);
        assert_eq!(r.error.unwrap().message, "no issue #999 on this board");
        assert_eq!(issue_count(&session), before, "nothing filed");
        assert_eq!(told(&session).len(), posts, "nothing handed over");
        assert_eq!(records(&session).len(), recorded, "no assignment record for an issue that does not exist");

        let r = handle_hub_request(&req("hub_board_save", serde_json::json!({ "session": session, "id": id, "status": "doing", "blocked_by": [] })), None);
        assert!(r.error.unwrap().message.contains("hub_board_block"));
        assert_eq!(stored(&session, id).unwrap()["status"], "todo", "the refused patch saved nothing");
    }

    /// The assignee-notification decision (owner, 2026-08-30): pure, so the
    /// skips are pinned without tmux. The delivery half reuses the same
    /// `deliver_chat_line` the review handoff and done-summary edges use.
    /// Board #258: stopped members are named with their recipe team; live
    /// windows and solo agents are not in the map.
    #[test]
    fn stopped_teams_names_each_stopped_member_by_its_recipe_team() {
        let ws = crate::config::test_scratch("tmm-stopped-teams");
        for (name, team, member) in [("qa", "squad", "qa"), ("sub", "squad/inner", "sub"), ("solo", "", ""), ("lead", "squad", "lead"), ("gone", "squad", "archivist"), ("old", "squad", "")] {
            let home = ws.join(".tmm/agents").join(name);
            std::fs::create_dir_all(&home).unwrap();
            std::fs::write(home.join("launch.json"), serde_json::json!({ "team": team, "member": member }).to_string()).unwrap();
        }
        // Board #287: `archivist` left the team's definition; a pre-#113
        // recipe (no member) is kept.
        let current = |_: &str, m: &str| m != "archivist";
        let map = super::stopped_teams_in(ws.to_str(), &["lead".to_string()], current);
        let mut got: Vec<(String, String)> = map.into_iter().map(|(k, v)| (k, v.as_str().unwrap().to_string())).collect();
        got.sort();
        assert_eq!(got, vec![("old".into(), "squad".into()), ("qa".into(), "squad".into()), ("sub".into(), "squad/inner".into())]);
        assert!(super::stopped_teams(None, &[]).is_empty());
        let _ = std::fs::remove_dir_all(ws);
    }

    /// Board #382: a join is recorded where everyone reads it, in the
    /// grammar the feed already parses, and so is a team restart that leaves
    /// a joined agent as it is.
    #[test]
    fn a_join_and_a_kept_joiner_leave_room_lines() {
        assert_eq!(super::spawn_line("helper", None, ""), "[tmm] spawned helper");
        assert_eq!(super::spawn_line("helper", None, "go"), "[tmm] spawned helper — go");
        assert_eq!(super::spawn_line("helper", Some("squad"), ""), "[tmm] spawned helper — joined team squad");
        assert_eq!(super::spawn_line("helper", Some("squad"), "go"), "[tmm] spawned helper — joined team squad: go");
        assert_eq!(super::kept_line("helper", "squad"), "[tmm] kept helper — joined team squad, not in its definition: the restart left it as it is");
    }

    /// Board #382 reviewer P1-B, on REAL panes: a join is typed to the team's
    /// current members and to nobody else: not the joiner, not a solo agent,
    /// not another team's member. Nobody is restarted (each pane keeps its
    /// process). Every window is `cat`, so a pane shows what was typed.
    #[test]
    fn a_join_is_typed_to_the_teams_current_members_only() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_join_is_type");
        crate::projects::tests::use_test_store();
        let tag = uuid::Uuid::new_v4().simple().to_string()[..8].to_string();
        let session = format!("tmm-join-{tag}");
        let ws = crate::config::test_scratch(&format!("tmm-join-ws-{tag}"));
        let windows = [("lead", "squad", "lead"), ("rev", "squad/review", "r1"), ("helper", "squad", ""), ("solo", "", ""), ("other", "ops", "dev")];
        for (name, team, member) in windows {
            let home = ws.join(".tmm/agents").join(name);
            std::fs::create_dir_all(&home).unwrap();
            let recipe = serde_json::json!({ "backend": "kiro", "cmd": format!("kiro-cli chat --agent {name}"), "team": team, "member": member });
            std::fs::write(home.join("launch.json"), recipe.to_string()).unwrap();
        }
        let created = server.run(&["new-session", "-d", "-s", &session, "-n", "lead", "-c", &ws.to_string_lossy(), "cat"]).is_ok();
        if !created {
            eprintln!("no tmux server — skipping");
            let _ = std::fs::remove_dir_all(&ws);
            return;
        }
        let _cleanup = Cleanup(ws.clone());
        for (name, _, _) in &windows[1..] {
            assert!(server.run(&["new-window", "-d", "-t", &format!("={session}:"), "-n", name, "-c", &ws.to_string_lossy(), "cat"]).is_ok());
        }
        crate::projects::adopt(&session, Some("join-live-test")).expect("adopt project");
        let pid = |name: &str| crate::tmux::run_tmux(&["display-message", "-p", "-t", &format!("{session}:{name}"), "#{pane_pid}"]).unwrap_or_default();
        let before: Vec<String> = windows.iter().map(|(n, _, _)| pid(n)).collect();

        let told = super::tell_team_of_join(&session, "squad", "helper", "kiro", "", "");
        assert_eq!(told, ["lead", "rev"], "the team's live members, sub-team included");
        let wanted = "tmm: [reply] ＠helper joined your team squad"; // kiro panes: `@` typed as `＠` (#436)
        let pane = |name: &str| crate::tmux::capture_pane_plain(&format!("{session}:{name}"), Some(0)).unwrap_or_default();
        for name in ["lead", "rev"] {
            crate::test_wait::shown(&format!("{session}:{name}"), wanted);
            assert!(pane(name).contains("[tmm chat "), "{name} got the notice in the stamped result shape: {:?}", pane(name));
        }
        for name in ["helper", "solo", "other"] {
            crate::test_wait::fenced(&format!("{session}:{name}")); // `told` above is the record; the join was typed before this
            assert!(!pane(name).contains("joined your team"), "{name} is not told: {:?}", pane(name));
        }
        let after: Vec<String> = windows.iter().map(|(n, _, _)| pid(n)).collect();
        assert_eq!(before, after, "nobody was restarted");
    }

    /// Board #384: a runtime move is recorded in the lifecycle grammar.
    #[test]
    fn a_move_leaves_one_room_line_in_the_lifecycle_grammar() {
        assert_eq!(super::move_line("helper", "squad", ""), "[tmm] moved helper — to team squad");
        assert_eq!(super::move_line("helper", "squad", "ops"), "[tmm] moved helper — to team squad, from team ops");
        assert_eq!(super::move_line("helper", "", "squad"), "[tmm] left helper — team squad, now standalone");
    }

    /// Board #384, on REAL panes: moving a running agent into a team edits
    /// its recipe only; the moved agent, the new team's live members and (on
    /// a leave) the old team's live members are told; a solo bystander and
    /// another team's member are not; nobody restarts; a definition member
    /// cannot be moved; a team not here is refused before anything changes.
    #[test]
    fn a_move_is_told_to_the_mover_and_both_teams_and_restarts_nobody() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_move_is_told");
        crate::projects::tests::use_test_store();
        let tag = uuid::Uuid::new_v4().simple().to_string()[..8].to_string();
        let session = format!("tmm-move-{tag}");
        let ws = crate::config::test_scratch(&format!("tmm-move-ws-{tag}"));
        let windows = [("lead", "squad", "lead"), ("helper", "", ""), ("solo", "", ""), ("other", "ops", "dev")];
        for (name, team, member) in windows {
            let home = ws.join(".tmm/agents").join(name);
            std::fs::create_dir_all(&home).unwrap();
            let recipe = serde_json::json!({ "backend": "kiro", "cmd": format!("kiro-cli chat --agent {name}"), "team": team, "member": member, "agent_def": name });
            std::fs::write(home.join("launch.json"), recipe.to_string()).unwrap();
        }
        let created = server.run(&["new-session", "-d", "-s", &session, "-n", "lead", "-c", &ws.to_string_lossy(), "cat"]).is_ok();
        if !created {
            eprintln!("no tmux server — skipping");
            let _ = std::fs::remove_dir_all(&ws);
            return;
        }
        let _cleanup = Cleanup(ws.clone());
        for (name, _, _) in &windows[1..] {
            assert!(server.run(&["new-window", "-d", "-t", &format!("={session}:"), "-n", name, "-c", &ws.to_string_lossy(), "cat"]).is_ok());
        }
        crate::projects::adopt(&session, Some("move-live-test")).expect("adopt project");
        let pid = |name: &str| crate::tmux::run_tmux(&["display-message", "-p", "-t", &format!("{session}:{name}"), "#{pane_pid}"]).unwrap_or_default();
        let before: Vec<String> = windows.iter().map(|(n, _, _)| pid(n)).collect();
        let pane = |name: &str| crate::tmux::capture_pane_plain(&format!("{session}:{name}"), Some(0)).unwrap_or_default();
        let wait_for = |name: &str, text: &str| crate::test_wait::shown(&format!("{session}:{name}"), text);
        let set = |agent: &str, team: &str| handle_hub_request(&req("hub_agent_set_team", serde_json::json!({ "session": session, "agent": agent, "team": team })), None);
        let recipe = |name: &str| -> serde_json::Value { serde_json::from_str(&std::fs::read_to_string(ws.join(".tmm/agents").join(name).join("launch.json")).unwrap()).unwrap() };

        let refused = set("helper", "ghost");
        assert!(refused.error.unwrap().message.contains("team 'ghost' has no member in this project"));
        assert_eq!(recipe("helper")["team"], "", "nothing changed");
        assert!(set("lead", "").error.unwrap().message.contains("change it in Agents > Teams"), "a definition member stays");

        let moved = set("helper", "squad");
        assert!(moved.error.is_none(), "{:?}", moved.error.map(|e| e.message));
        assert_eq!(moved.result.unwrap(), serde_json::json!({ "agent": "helper", "team": "squad", "left": null, "changed": true, "untold": [], "unread": null }));
        assert_eq!(recipe("helper")["team"], "squad");
        assert_eq!(recipe("helper")["member"], "", "a joined member");
        // kiro panes are typed `＠` for every `@` (board #436).
        wait_for("lead", "tmm: [reply] ＠helper joined your team squad");
        // The backend is the recipe's (`detect_pane`), not only a sniff of the
        // process: these panes run `cat`, as a managed window that fell back
        // to a shell does (live proof, 2026-10-15: "a  agent moved in").
        assert!(pane("lead").contains("a kiro agent moved in by human"), "its backend, and who moved it, not who started it: {:?}", pane("lead"));
        wait_for("helper", "tmm: [reply] ＠helper: you were moved into team squad at runtime");
        assert!(pane("helper").contains("Your prompt changes at your next start"));
        for name in ["solo", "other"] {
            crate::test_wait::fenced(&format!("{session}:{name}")); // set() typed every notice before it returned
            assert!(!pane(name).contains("[reply]"), "{name} is not told: {:?}", pane(name));
        }

        let again = set("helper", "squad");
        assert_eq!(again.result.unwrap()["changed"], false, "already there: nothing typed, nothing posted");

        let out = set("helper", "");
        assert_eq!(out.result.unwrap(), serde_json::json!({ "agent": "helper", "team": null, "left": "squad", "changed": true, "untold": [], "unread": null }));
        wait_for("lead", "tmm: [reply] ＠helper left your team squad");
        wait_for("helper", "you left team squad and are standalone now");
        let lines: Vec<String> = room(&session).iter().filter_map(|m| m["body"].as_str().map(str::to_string)).filter(|b| b.starts_with("[tmm] moved") || b.starts_with("[tmm] left")).collect();
        assert_eq!(lines, ["[tmm] moved helper — to team squad", "[tmm] left helper — team squad, now standalone"]);
        let after: Vec<String> = windows.iter().map(|(n, _, _)| pid(n)).collect();
        assert_eq!(before, after, "nobody was restarted");
    }

    /// Board #384, reviewer P1-B and its residual, on REAL panes with a
    /// barrier, starting from a REAL old team (helper joined squad by its
    /// recipe; no ledger is filled by hand). A move's announcement says what
    /// is true against what was told, and an overtaken one says nothing:
    ///   A -> B overtaken by B -> C: A (squad's lead) hears "left" once, B
    ///   (ops) hears nothing, C (core) hears "joined", the mover its current
    ///   team once, the room only the move that stands;
    ///   then A -> B overtaken by B -> A: nobody hears anything.
    /// And one agent's announcements wait their turn.
    #[test]
    fn an_announcement_tells_the_difference_and_an_overtaken_move_says_nothing() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-an_announcemen");
        crate::projects::tests::use_test_store();
        let tag = uuid::Uuid::new_v4().simple().to_string()[..8].to_string();
        let session = format!("tmm-mvrev-{tag}");
        let ws = crate::config::test_scratch(&format!("tmm-mvrev-ws-{tag}"));
        let windows = [("lead", "squad", "lead"), ("helper", "squad", ""), ("ops1", "ops", "ops1"), ("core1", "core", "core1"), ("solo", "", "")];
        for (name, team, member) in windows {
            let home = ws.join(".tmm/agents").join(name);
            std::fs::create_dir_all(&home).unwrap();
            let recipe = serde_json::json!({ "backend": "kiro", "cmd": format!("kiro-cli chat --agent {name}"), "team": team, "member": member, "agent_def": name });
            std::fs::write(home.join("launch.json"), recipe.to_string()).unwrap();
        }
        let created = server.run(&["new-session", "-d", "-s", &session, "-n", "lead", "-c", &ws.to_string_lossy(), "cat"]).is_ok();
        if !created {
            eprintln!("no tmux server — skipping");
            let _ = std::fs::remove_dir_all(&ws);
            return;
        }
        let _cleanup = Cleanup(ws.clone());
        for (name, _, _) in &windows[1..] {
            assert!(server.run(&["new-window", "-d", "-t", &format!("={session}:"), "-n", name, "-c", &ws.to_string_lossy(), "cat"]).is_ok());
        }
        crate::projects::adopt(&session, Some("mvrev-live-test")).expect("adopt project");
        let pane = |name: &str| crate::tmux::capture_pane_plain(&format!("{session}:{name}"), Some(0)).unwrap_or_default();
        // A `cat` pane shows a typed line twice (the tty's echo, then cat's).
        let times = |name: &str, text: &str| pane(name).matches(text).count() / 2;
        let wait_for = |name: &str, text: &str| crate::test_wait::shown(&format!("{session}:{name}"), text);
        let lines = || -> Vec<String> { room(&session).iter().filter_map(|m| m["body"].as_str().map(str::to_string)).filter(|b| b.starts_with("[tmm] moved") || b.starts_with("[tmm] left")).collect() };
        let ws_s = ws.to_string_lossy().to_string();
        let room_id = super::project_room(&session).unwrap();
        let home = crate::projects::spawn::agent_home(&ws_s, "helper");
        let seed = |old: &str| super::team_members(&session, old, "helper");
        let set = |team: &str| handle_hub_request(&req("hub_agent_set_team", serde_json::json!({ "session": session, "agent": "helper", "team": team })), None);
        let quiet = |names: &[&str]| { for n in names { crate::test_wait::fenced(&format!("{session}:{n}")); assert!(!pane(n).contains("[reply]"), "{n} hears nothing: {:?}", pane(n)); } }; // announce_move and set() type before they return

        // A -> B (squad -> ops) commits; its announcement is held back.
        let (_, changed1, rev1) = crate::projects::spawn::set_agent_team(&ws_s, "helper", "ops", &seed).unwrap();
        assert!(changed1);
        // B -> C (ops -> core) commits and is announced: the difference from
        // what was told (squad: lead), not a replay of its request (ops).
        assert_eq!(set("core").result.unwrap()["left"], "ops");
        wait_for("lead", "＠helper left your team squad"); // `＠` in a kiro pane (#436)
        wait_for("core1", "＠helper joined your team core");
        wait_for("helper", "you were moved into team core");
        // Move 1's announcement is released: overtaken, it says nothing.
        super::announce_move(&session, &room_id, &ws_s, "helper", rev1, &super::move_line("helper", "ops", "squad"), "", &crate::projects::recipe::announcement(&home));
        quiet(&["ops1", "solo"]);
        assert_eq!(times("lead", "＠helper left your team squad"), 1, "squad hears it left exactly once");
        assert_eq!(times("lead", "joined your team"), 0);
        assert_eq!(times("core1", "＠helper joined your team core"), 1);
        assert_eq!(times("helper", "you were moved into team"), 1, "the mover is told once, its current team");
        assert!(!pane("helper").contains("moved into team ops"));
        assert_eq!(lines(), ["[tmm] moved helper — to team core, from team ops"], "the room says only the move that stands");

        // A -> B (core -> ops) overtaken by B -> A (ops -> core): core was
        // told helper is its teammate and still is; nobody hears anything.
        let (_, _, rev3) = crate::projects::spawn::set_agent_team(&ws_s, "helper", "ops", &seed).unwrap();
        assert!(set("core").error.is_none());
        super::announce_move(&session, &room_id, &ws_s, "helper", rev3, &super::move_line("helper", "ops", "core"), "", &crate::projects::recipe::announcement(&home));
        quiet(&["ops1", "solo"]);
        assert_eq!((times("core1", "tmm: [reply] ＠helper"), times("lead", "tmm: [reply] ＠helper"), times("helper", "tmm: [reply]")), (1, 1, 1), "A -> B -> A tells nobody anything new");

        // One agent's announcements in commit order: while one is told, the
        // next commits at once but is told after it.
        let turn = crate::projects::recipe::announcement(&home);
        let mover = { let s = session.clone(); std::thread::spawn(move || handle_hub_request(&req("hub_agent_set_team", serde_json::json!({ "session": s, "agent": "helper", "team": "" })), None)) };
        let recipe = || -> serde_json::Value { serde_json::from_str(&std::fs::read_to_string(home.join("launch.json")).unwrap()).unwrap() };
        crate::test_wait::until("the mover committed while the earlier turn is held", std::time::Duration::from_secs(10), || (recipe()["team"].as_str(), recipe()["team_rev"].as_u64()) == (Some(""), Some(5)));
        let before = lines().len();
        drop(turn);
        assert!(mover.join().unwrap().error.is_none());
        assert_eq!(lines().len(), before + 1, "told once the earlier turn ended");
        wait_for("core1", "＠helper left your team core");
    }

    /// Board #388 (validator R5/R5b): a notice the delivery door does not take
    /// records nothing, and the next announcement owes exactly that one again;
    /// a recipient the door took is recorded once. The mover too. A failed
    /// ledger write is reported, never taken as recorded.
    #[test]
    fn a_refused_notice_is_not_recorded_and_the_next_announcement_retries_it() {
        use crate::projects::recipe::{plan, update_recipe, Told};
        use std::cell::RefCell;
        let home = crate::config::test_scratch("tmm-told").join(".tmm/agents/helper");
        std::fs::create_dir_all(&home).unwrap();
        let seeded = Told { mover: "squad".into(), members: [("lead", "squad"), ("dev", "squad")].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect() };
        update_recipe(&home, |r| *r = Some(serde_json::json!({ "team": "core", "team_told": seeded.to_value() }))).unwrap();
        let told = || Told::of(&serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(home.join("launch.json")).unwrap()).unwrap()).unwrap();
        let members = vec!["c1".to_string(), "c2".to_string()];
        let sent = RefCell::new(Vec::<String>::new());
        let refuse: RefCell<Vec<&str>> = RefCell::new(vec!["dev", "c2", "helper"]);
        let deliver = |to: &str, owed: &super::Owed| {
            let what = match owed { super::Owed::Left(t) => format!("left:{t}"), super::Owed::Joined => "joined".into(), super::Owed::Mover => "mover".into() };
            sent.borrow_mut().push(format!("{to}={what}"));
            !refuse.borrow().contains(&to)
        };
        // First announcement: dev's "left", c2's "joined" and the mover's notice are refused.
        let out = super::tell_difference(&home, "helper", "core", &plan(&told(), "core", &members), &deliver);
        assert_eq!(out.untold, ["dev", "c2", "helper"]);
        assert!(out.unrecorded.is_empty());
        assert_eq!(told(), Told { mover: "squad".into(), members: [("dev", "squad"), ("c1", "core")].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect() },
            "lead's left and c1's join are recorded; dev, c2 and the mover are as they were");
        // The next announcement owes exactly those again, and they now land.
        refuse.borrow_mut().clear();
        sent.borrow_mut().clear();
        let again = plan(&told(), "core", &members);
        let out = super::tell_difference(&home, "helper", "core", &again, &deliver);
        assert_eq!(*sent.borrow(), ["dev=left:squad", "c2=joined", "helper=mover"], "only what is still owed");
        assert_eq!(out, super::Announced::default());
        assert_eq!(told(), Told { mover: "core".into(), members: [("c1", "core"), ("c2", "core")].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect() });
        assert!(plan(&told(), "core", &members).left.is_empty() && plan(&told(), "core", &members).joined.is_empty() && !plan(&told(), "core", &members).mover, "nothing is owed now");

        // A delivered notice whose ledger write fails is reported, not recorded.
        let breaking = |to: &str, _: &super::Owed| { std::fs::write(home.join("launch.json"), "{ half").unwrap(); let _ = to; true };
        let todo = plan(&Told { mover: "core".into(), members: Default::default() }, "core", &["c3".to_string()]);
        let out = super::tell_difference(&home, "helper", "core", &todo, &breaking);
        assert_eq!(out.unrecorded, ["c3"], "told, but not recorded: said so");
        assert!(out.untold.is_empty());
        let _ = std::fs::remove_dir_all(home.parent().unwrap().parent().unwrap().parent().unwrap());
    }

    /// Board #388: an unread team is not an empty team. Its members are taken
    /// as the ones already told for it, so the plan owes none of them a
    /// "joined" or a "left", while recipients told for another team are
    /// still told they left.
    #[test]
    fn an_unread_team_tells_none_of_its_own_and_still_tells_the_old_team() {
        use crate::projects::recipe::{plan, Told};
        let told = Told { mover: "squad".into(), members: [("lead", "squad"), ("c1", "core")].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect() };
        let members = super::members_or_told(Err("tmux could not be asked".into()), &told, "core");
        assert_eq!(members, ["c1"]);
        let todo = plan(&told, "core", &members);
        assert_eq!(todo.left, [("lead".to_string(), "squad".to_string())], "the old team is still told");
        assert!(todo.joined.is_empty(), "nobody of the unread team is told it joined");
        assert_eq!(super::members_or_told(Ok(vec!["c2".into()]), &told, "core"), ["c2"], "a read list is used as read");
    }

    /// Board #382: a join into a team with nobody in this project is refused
    /// by name, before any window is opened (no tmux needed to see it).
    #[test]
    fn a_join_into_a_team_that_is_not_here_is_refused() {
        let session = project_with(&["solo"]);
        crate::projects::registry_save(&serde_json::json!({ "name": "jnr-helper", "backend": "kiro", "system": "", "skills": "[]", "mcp": "[]" })).unwrap();
        let r = handle_hub_request(&req("hub_spawn", serde_json::json!({ "session": session, "agent": "jnr-helper", "join": "squad" })), None);
        let e = r.error.expect("refused");
        assert_eq!((e.code, e.message.as_str()), (super::super::rpc::ERR_INVALID_PARAMS, "team 'squad' has no member in this project — start the team first, or spawn the agent standalone"));
        assert!(room(&session).iter().all(|m| !m["body"].as_str().unwrap_or("").contains("spawned")), "nothing was spawned or recorded");
        crate::projects::registry_delete("jnr-helper").ok();
    }

    /// Board #367: a reassignment used to leave NO trace in the room — only
    /// the new assignee heard, through the UI's brief. One line now, from
    /// whichever surface saved it, in the lifecycle grammar `sysParts`
    /// already reads (verb, subject, detail).
    #[test]
    fn an_assignee_change_leaves_one_room_line() {
        let named = "Fix the login flow";
        assert_eq!(
            super::board_assign_line("builder", named, Some("builder-2"), 12).as_deref(),
            Some("[tmm] assigned builder-2 — board #12 Fix the login flow")
        );
        // Handed back to nobody: the line names who LOST it.
        assert_eq!(
            super::board_assign_line("builder", named, Some(""), 12).as_deref(),
            Some("[tmm] unassigned builder — board #12 Fix the login flow")
        );
        // Saves that do not change the assignee say nothing — a status move,
        // a note, a re-save of the same name.
        assert_eq!(super::board_assign_line("builder", named, None, 12), None);
        assert_eq!(super::board_assign_line("builder", named, Some("builder"), 12), None);
        assert_eq!(super::board_assign_line("builder", named, Some(" builder "), 12), None, "whitespace is not a change");
        assert_eq!(super::board_assign_line("", named, Some(""), 12), None, "nobody to nobody is not a change");
        // A titleless issue is named by issue_ref's fallback, like every
        // other notice (board #31).
        let bare = crate::projects::issue_ref("", "   ", 9);
        assert_eq!(super::board_assign_line("", &bare, Some("dev"), 9).as_deref(), Some("[tmm] assigned dev — board #9 #9"));
    }

    /// Board #377: who a save hands the issue to. A validated name that is not
    /// the actor, not `human` and not empty — and nothing else.
    #[test]
    fn a_save_hands_the_issue_to_a_named_agent_who_is_not_the_actor() {
        let target = super::board_assign_target;
        assert_eq!(target(Some("builder-2"), "human"), Some("builder-2"), "the UI's picker");
        assert_eq!(target(Some("builder-2"), "lead"), Some("builder-2"), "tmm board assign");
        assert_eq!(target(Some("lead"), "lead"), None, "`take` is a claim: your own edit is not news");
        assert_eq!(target(Some("human"), "lead"), None, "the human reads the board itself");
        assert_eq!(target(Some(""), "lead"), None, "a clear has nobody to tell");
        assert_eq!(target(None, "lead"), None, "a save without an assignee hands nothing over");
    }

    /// Board #377 review P1-C: the recipient is validated at the save door.
    #[test]
    fn the_assignee_is_empty_human_or_one_agent_name() {
        let ok = super::board_assignee;
        assert_eq!(ok("builder-2"), Ok("builder-2"));
        assert_eq!(ok("  builder-2 "), Ok("builder-2"), "trimmed once, here");
        assert_eq!(ok("翻译"), Ok("翻译"), "any script is a name");
        assert_eq!(ok(""), Ok(""), "a clear");
        assert_eq!(ok("human"), Ok("human"));
        for bad in ["all", "All", "ALL", "dev @all", "@x", "@dev", "dev ops", "dev,ops", "a/b", "-dev", "x".repeat(65).as_str()] {
            assert!(ok(bad).is_err(), "{bad:?} must be refused");
        }
    }



    /// Board #120 through the real handler: the first hand-off to a name is
    /// the full brief; the same name again (the person's re-send to an agent
    /// that was offline included) is the pointer with what it missed; another
    /// name is new to it; a lookup that fails sends the full brief.
    #[test]
    fn the_handler_sends_the_full_brief_once_per_name_then_pointers() {
        let session = project_with(&["dev", "qa", "Dev"]);
        let room_name = project_room(&session).unwrap();
        // The production wiring (`hub_board_save` through the RPC): the brief is posted as
        // BRIEF_KIND and found again by the production lookup.
        let briefs = |session: &str| told(session).into_iter().filter(|m| m["kind"] == super::BRIEF_KIND).map(|m| m["body"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        let created = save_issue(&session, serde_json::json!({ "title": "Ship it", "body": "THE BODY", "assignee": "dev", "who": "lead", "dispatch": true }));
        // dev is declared but has no pane here: the brief is stored and the delivery says
        // 'offline', as before the hand-off became one transaction (note 57).
        assert_eq!(created["dispatch"], "offline", "{created}");
        let id = issue_id(&created);
        assert!(briefs(&session)[0].contains("assigned this to you: Ship it — THE BODY."), "first: the full brief, stored as a brief: {:?}", briefs(&session));
        crate::projects::board_note(&session, id, "qa", "found a bug").unwrap();
        save_issue(&session, serde_json::json!({ "id": id, "assignee": "dev", "who": "lead", "dispatch": true }));
        let second = briefs(&session)[1].clone();
        assert!(second.starts_with(&format!("@dev [board #{id}] lead assigned this to you again: Ship it — 1 new note since you last held it")), "{second}");
        assert!(!second.contains("THE BODY") && second.contains("- qa: found a bug"), "{second}");
        // A person's line that names qa on this issue and quotes the words is no hand-off (validator, #120).
        save_issue(&session, serde_json::json!({ "id": id, "status": "doing", "who": "lead" }));
        crate::projects::rooms::post(&room_name, "dev", &format!("@qa [board #{id}] question: it says \"assigned this to you\", is that me?")).unwrap();
        save_issue(&session, serde_json::json!({ "id": id, "assignee": "qa", "who": "lead", "dispatch": true }));
        assert!(briefs(&session)[2].contains("assigned this to you: Ship it — THE BODY."), "a name that never held it: full: {:?}", briefs(&session)[2]);
        // Dev and dev are two agents (validator, #120): one's hand-off is never the other's.
        let case_id = issue_id(&save_issue(&session, serde_json::json!({ "title": "Case", "body": "CASE BODY", "assignee": "Dev", "who": "lead", "dispatch": true })));
        save_issue(&session, serde_json::json!({ "id": case_id, "assignee": "dev", "who": "lead", "dispatch": true }));
        let last = briefs(&session).last().cloned().unwrap();
        assert!(last.starts_with(&format!("@dev [board #{case_id}] lead assigned this to you: Case — CASE BODY.")), "dev never held it: the full brief: {last}");
        save_issue(&session, serde_json::json!({ "id": case_id, "assignee": "Dev", "who": "lead", "dispatch": true }));
        assert!(briefs(&session).last().unwrap().starts_with(&format!("@Dev [board #{case_id}] lead assigned this to you again:")), "Dev's second is a pointer");
        // A store that fails stores nothing: the answer says the hand-off failed, and no
        // fact is left behind, so the next hand-off of that issue to qa is the full brief.
        let fresh_id = issue_id(&save_issue(&session, serde_json::json!({ "title": "Lost", "body": "LOST BODY", "who": "lead" })));
        let down = HandOff { issue: &|_, _, _| Err("database is locked".into()), deliver: &|_, m| m, managed: &|_| true, read: &stored };
        let first = serde_json::json!({ "session": session, "id": fresh_id, "assignee": "qa", "who": "lead", "dispatch": true });
        let answer = super::board_save(&session, &room_name, &first, &down).unwrap();
        assert_eq!((answer["dispatch"].as_str(), answer["dispatch_error"].as_str()), (Some("failed"), Some("database is locked")));
        save_issue(&session, serde_json::json!({ "id": fresh_id, "assignee": "qa", "who": "lead", "dispatch": true }));
        assert!(briefs(&session).last().unwrap().contains("assigned this to you: Lost — LOST BODY."), "qa never held it: full");
        // The brief and its fact are stored together; a delivery that reaches no pane is
        // 'offline', and the agent still holds it (the brief is in the room).
        assert_eq!(told(&session).iter().filter(|m| m["kind"] == super::BRIEF_KIND).count(), briefs(&session).len());
        // Reviewer R1: the project deleted for good and made again under the same name, at
        // once (the same second): the room and its old briefs stay, the numbering restarts,
        // and the NEW #1 has never been handed to dev, so dev gets its whole body.
        let proj = crate::projects::project_for_session(&session).unwrap().expect("project");
        crate::projects::delete(&proj.id).expect("delete for good");
        // The deletion removed the agent homes it wrote; the new project declares dev again.
        declare_agent(std::path::Path::new(&proj.path), "dev");
        crate::projects::create(&proj.path, Some(&session), Some(&session), None).expect("the same project again");
        assert_eq!(project_room(&session).unwrap(), room_name, "the room, with its history, is the same");
        let reborn = issue_id(&save_issue(&session, serde_json::json!({ "title": "Reborn", "body": "NEW BODY", "assignee": "dev", "who": "lead", "dispatch": true })));
        assert_eq!(reborn, id, "the public number is reused");
        let last = briefs(&session).last().cloned().unwrap();
        assert!(last.starts_with(&format!("@dev [board #{id}] lead assigned this to you: Reborn — NEW BODY.")), "a new issue: the full brief: {last}");
        save_issue(&session, serde_json::json!({ "id": reborn, "assignee": "dev", "who": "lead", "dispatch": true }));
        assert!(briefs(&session).last().unwrap().starts_with(&format!("@dev [board #{id}] lead assigned this to you again: Reborn")), "and its repeat is a pointer");
    }



    /// Board #42: the budget. One giant note cannot flood the pane, and every
    /// cut points at `tmm board show`.
    #[test]
    fn an_explicit_budget_truncates_and_points_at_the_rest() {
        let note = |author: &str, body: &str, at: i64| serde_json::json!({ "author": author, "body": body, "at": at });
        let giant = super::board_assign_notes(9, &[note("a", &"x".repeat(5000), 1)], 200);
        let lines: Vec<&str> = giant.split('\n').collect();
        assert_eq!(lines[2], "Notes (1):");
        assert!(lines[3].chars().count() <= 201, "the sliced line respects the budget (+ the … marker)");
        assert!(lines[3].ends_with('…'), "a partial note is marked");
        assert_eq!(lines[4], "… — `tmm board show 9`", "nothing wholly omitted, but the pointer to the rest stands");

        let many = super::board_assign_notes(11, &[
            note("a", &"k".repeat(90), 1),
            note("b", &"k".repeat(90), 2),
            note("c", "unreached", 3),
            note("d", "unreached too", 4),
        ], 200);
        assert!(many.ends_with("\n… +2 more — `tmm board show 11`"), "{many}");
        assert!(!many.contains("unreached"), "past-budget notes are not leaked");

        let sliver = super::board_assign_notes(3, &[note("a", &"k".repeat(180), 1), note("b", "a real point that matters", 2)], 200);
        assert!(!sliver.contains("- b:"), "a fragment under the minimum slice is not worth emitting");
        assert!(sliver.contains("+1 more"));

        let fits = super::board_assign_notes(4, &[note("a", "short", 1)], 200);
        assert!(!fits.contains("tmm board show"), "a fitting thread needs no pointer");
        // The budget counts CHARACTERS, not bytes: CJK is one each.
        let cjk = super::board_assign_notes(6, &[note("a", &"字".repeat(100), 1), note("b", &"字".repeat(100), 2)], 130);
        assert!(cjk.contains("- a: ") && cjk.chars().count() < 400, "{cjk}");
    }

    /// Board #377. The server, not the surface, makes the hand-off: one save
    /// through the RPC is exactly one line addressed to exactly the assignee,
    /// the same text whether the page's request (no `who`, so `human`) or
    /// `tmm board assign` (`who` = the agent) asked.
    #[test]
    fn a_flagged_save_hands_the_issue_over_once_whichever_surface_asked() {
        let session = project_with(&["builder-2"]);
        let issue = serde_json::json!({ "title": "Fix the login flow", "body": "Reproduce on a cold start" });
        let ui = issue_id(&save_issue(&session, issue.clone()));
        let cli = issue_id(&save_issue(&session, issue));
        assert_eq!(room(&session).len(), 0, "filing an unassigned issue says nothing");

        let a = save_issue(&session, serde_json::json!({ "id": ui, "assignee": "builder-2", "dispatch": true })); // the page
        let b = save_issue(&session, serde_json::json!({ "id": cli, "assignee": "builder-2", "who": "lead", "dispatch": true })); // tmm board assign
        // Declared but not running: saved, the room has it, nothing was typed.
        assert_eq!((a["dispatch"].as_str(), b["dispatch"].as_str()), (Some("offline"), Some("offline")));

        let rows = told(&session);
        assert_eq!(rows.len(), 2, "one hand-off per save, nothing else is addressed to anyone: {rows:?}");
        for (m, id, by) in [(&rows[0], ui, "human"), (&rows[1], cli, "lead")] {
            assert_eq!(m["to"], serde_json::json!(["builder-2"]), "exactly the assignee");
            assert_eq!(m["from"], by, "from whoever asked");
            assert_eq!(
                m["body"],
                format!(
                    "@builder-2 [board #{id}] {by} assigned this to you: Fix the login flow — Reproduce on a cold start.\n\
                     Please `tmm board take {id}` to start, note findings on it, move to review when done."
                )
            );
        }
        assert_eq!(records(&session), [
            format!("[tmm] assigned builder-2 — board #{ui} Fix the login flow"),
            format!("[tmm] assigned builder-2 — board #{cli} Fix the login flow"),
        ]);
    }

    /// Board #377 review P1-B. Dispatch is OPT-IN per request: an older page
    /// or `tmm` posts its own brief after a plain save, and a server that
    /// dispatched that save too would tell the agent twice. Without the flag
    /// the save is what it was before #377 — the record, no hand-off.
    #[test]
    fn a_save_without_the_dispatch_flag_hands_nothing_over() {
        let session = project_with(&["builder-2"]);
        let id = issue_id(&save_issue(&session, serde_json::json!({ "title": "T" })));
        let answer = save_issue(&session, serde_json::json!({ "id": id, "assignee": "builder-2", "who": "lead" }));
        assert!(answer.get("dispatch").is_none(), "{answer}");
        assert_eq!(told(&session).len(), 0, "an old client brings its own brief: the server posts none");
        assert_eq!(records(&session).len(), 1, "the record is the server's either way");
        let answer = save_issue(&session, serde_json::json!({ "id": id, "assignee": "builder-2", "who": "lead", "dispatch": false }));
        assert!(answer.get("dispatch").is_none() && told(&session).is_empty());
    }

    /// Board #377 (and the #367 note): the issue is named as the save LEAVES
    /// it. A request that edits the title and assigns in one go used to
    /// announce the old title, because the line read the stored row.
    #[test]
    fn a_save_that_renames_and_assigns_announces_the_new_name() {
        let session = project_with(&["builder-2"]);
        let id = issue_id(&save_issue(&session, serde_json::json!({ "title": "Old name" })));
        save_issue(&session, serde_json::json!({ "id": id, "title": "New name", "assignee": "builder-2", "dispatch": true }));
        let bodies: Vec<String> = room(&session).iter().filter_map(|m| m["body"].as_str().map(str::to_string)).collect();
        assert!(bodies.contains(&format!("[tmm] assigned builder-2 — board #{id} New name")), "{bodies:?}");
        let brief = bodies.iter().find(|b| b.starts_with("@builder-2 ")).expect("the hand-off");
        assert!(brief.contains("New name") && !brief.contains("Old name"), "{brief}");
        assert!(!bodies.iter().any(|b| b.contains("Old name")), "nothing in the room still says the old title: {bodies:?}");
    }

    /// Board #377. An issue filed WITH an assignee is handed over at birth —
    /// the page's create dialog always did it (#11), `tmm board add
    /// --assignee` only wrote a label.
    #[test]
    fn an_issue_filed_with_an_assignee_is_handed_over_at_birth() {
        let session = project_with(&["builder-2"]);
        let id = issue_id(&save_issue(&session, serde_json::json!({ "title": "Ship it", "body": "Today", "assignee": "builder-2", "who": "lead", "dispatch": true })));
        assert_eq!(records(&session), [format!("[tmm] assigned builder-2 — board #{id} Ship it")]);
        let rows = told(&session);
        assert_eq!(rows.len(), 1);
        assert!(rows[0]["body"].as_str().unwrap().starts_with(&format!("@builder-2 [board #{id}] lead assigned this to you: Ship it — Today.")));
    }

    /// Board #377. Who is NOT told, who is, and the one case that is told
    /// again.
    #[test]
    fn only_a_managed_agent_other_than_the_actor_is_told_and_naming_it_again_tells_it_again() {
        let session = project_with(&["builder-2"]);
        let id = issue_id(&save_issue(&session, serde_json::json!({ "title": "T" })));
        let save = |params: serde_json::Value| {
            let mut p = params;
            p["id"] = serde_json::json!(id);
            p["who"] = serde_json::json!("lead");
            p["dispatch"] = serde_json::json!(true);
            save_issue(&session, p)
        };

        // `tmm board take`: a claim, the actor is the assignee.
        assert!(save(serde_json::json!({ "assignee": "lead", "status": "doing" })).get("dispatch").is_none());
        // The human assignee reads the board itself; a clear has nobody to tell.
        assert!(save(serde_json::json!({ "assignee": "human" })).get("dispatch").is_none());
        assert!(save(serde_json::json!({ "assignee": "" })).get("dispatch").is_none());
        // A save that does not touch the assignee never hands anything over.
        assert!(save(serde_json::json!({ "status": "review" })).get("dispatch").is_none());
        assert_eq!((told(&session).len(), records(&session).len()), (0, 3), "recorded, nobody woken");

        // A name this project never declared is saved and reported, but NOTHING
        // is posted: there is no agent to type it to.
        let ghost = save(serde_json::json!({ "assignee": "ghost" }));
        assert_eq!(ghost["dispatch"], "offline");
        assert!(ghost["dispatch_error"].as_str().unwrap().contains("not a managed agent of this project"), "{ghost}");
        assert_eq!(told(&session).len(), 0);

        // A declared agent is told; naming the SAME one again tells it again
        // (the record is a change record and says nothing the second time).
        // That is how a person re-sends a hand-off to an agent that was
        // offline the first time.
        save(serde_json::json!({ "assignee": "builder-2" }));
        assert_eq!((told(&session).len(), records(&session).len()), (1, 5));
        save(serde_json::json!({ "assignee": "builder-2" }));
        assert_eq!((told(&session).len(), records(&session).len()), (2, 5), "told again, no second record");
    }

    /// Board #377 review P1-C. An assignee that is not one name is refused AT
    /// THE DOOR: nothing saved, nothing posted — through the create path and
    /// the patch path, with the flag and without.
    #[test]
    fn an_assignee_that_is_not_one_name_is_refused_with_nothing_saved_or_posted() {
        let session = project_with(&["dev"]);
        let id = issue_id(&save_issue(&session, serde_json::json!({ "title": "T" })));
        for bad in ["dev @all", "all", "All", "@x", "dev ops", "a/b"] {
            for dispatch in [true, false] {
                let create = handle_hub_request(&req("hub_board_save", serde_json::json!({ "session": session, "title": "Nope", "assignee": bad, "dispatch": dispatch })), None);
                assert!(create.error.is_some(), "create with {bad:?} must be refused");
                let patch = handle_hub_request(&req("hub_board_save", serde_json::json!({ "session": session, "id": id, "assignee": bad, "dispatch": dispatch })), None);
                assert_eq!(patch.error.as_ref().map(|e| e.code), Some(-32602), "{bad:?}: {:?}", patch.error.map(|e| e.message));
            }
        }
        assert_eq!(issue_count(&session), 1, "no refused create left an issue behind");
        assert_eq!(crate::projects::board_get(&session, id).unwrap()["assignee"], "", "no refused patch changed the assignee");
        assert_eq!((room(&session).len(), told(&session).len()), (0, 0), "and nothing was posted");
    }

    /// Board #377 review P1-A. The save is COMMITTED before the telling is
    /// attempted, so a failed post is an outcome in the answer, never an error:
    /// a page that kept its create form open on an error would file the issue
    /// twice. Driven through the real handler with a post that fails.
    #[test]
    fn a_failed_post_after_the_save_is_an_answer_not_an_error() {
        let session = project_with(&["builder-2"]);
        let room_name = project_room(&session).unwrap();
        let broken = HandOff { issue: &|_, _, _| Err("the room is full".into()), deliver: &|_, m| m, managed: &|_| true, read: &stored };

        // The create path: one issue exists afterwards, assigned, and the answer
        // says the telling failed.
        let params = serde_json::json!({ "session": session, "title": "Ship it", "assignee": "builder-2", "who": "lead", "dispatch": true });
        let answer = super::board_save(&session, &room_name, &params, &broken).expect("a failed post is not an RPC error");
        assert_eq!(answer["dispatch"], "failed");
        assert_eq!(answer["dispatch_error"], "the room is full");
        let id = issue_id(&answer);
        assert_eq!(issue_count(&session), 1);
        assert_eq!(crate::projects::board_get(&session, id).unwrap()["assignee"], "builder-2", "the assignment is on the board");

        // The recovery: saving the same assignee again tells it, and does not
        // file a second issue.
        let seen = std::cell::Cell::new(0);
        let working = HandOff { issue: &|_, name, _| { seen.set(seen.get() + 1); assert_eq!(name, "builder-2"); Ok(Some(serde_json::json!({}))) }, deliver: &|_, m| m, managed: &|_| true, read: &stored };
        let again = serde_json::json!({ "session": session, "id": id, "assignee": "builder-2", "who": "lead", "dispatch": true });
        let answer = super::board_save(&session, &room_name, &again, &working).unwrap();
        assert_eq!((answer["dispatch"].as_str(), seen.get()), (Some("sent"), 1));
        assert_eq!(issue_count(&session), 1);

        // An agent the project does not declare is never posted to.
        let ghost = serde_json::json!({ "session": session, "id": id, "assignee": "ghost", "who": "lead", "dispatch": true });
        let nobody = HandOff { issue: &|_, _, _| panic!("no hand-off for an undeclared agent"), deliver: &|_, m| m, managed: &|_| false, read: &stored };
        assert_eq!(super::board_save(&session, &room_name, &ghost, &nobody).unwrap()["dispatch"], "offline");
    }

    /// Board #377 review, P1-A residual. The read-back after the commit can
    /// fail too, and it used to leave through `?` as an RPC error — the id
    /// never reached the client, the create form stayed open, and the retry
    /// filed the issue twice. Every step after the write is the "saved"
    /// branch. A save that did NOT happen stays an error, so the two are told
    /// apart.
    #[test]
    fn a_read_back_that_fails_after_the_commit_still_answers_saved() {
        let session = project_with(&["builder-2"]);
        let room_name = project_room(&session).unwrap();
        let unreadable = HandOff { issue: &|_, _, _| panic!("nothing to hand off without the issue"), deliver: &|_, m| m, managed: &|_| true, read: &|_, _| Err("database is locked".into()) };

        // Asked to hand it over: saved once, the id comes back, and the answer says why nobody was told.
        let params = serde_json::json!({ "session": session, "title": "Ship it", "assignee": "builder-2", "who": "lead", "dispatch": true });
        let answer = super::board_save(&session, &room_name, &params, &unreadable).expect("a committed save is never an RPC error");
        assert_eq!((answer["ok"].as_bool(), answer["dispatch"].as_str()), (Some(true), Some("failed")));
        assert!(answer["dispatch_error"].as_str().unwrap().contains("could not be read back") && answer["dispatch_error"].as_str().unwrap().contains("database is locked"), "{answer}");
        let id = issue_id(&answer);
        assert_eq!(issue_count(&session), 1, "exactly one issue exists, so a retry has nothing to create");
        assert_eq!(crate::projects::board_get(&session, id).unwrap()["assignee"], "builder-2");

        // Not asked to hand it over: still an ordinary saved answer.
        let plain = serde_json::json!({ "session": session, "id": id, "status": "doing", "who": "lead" });
        let answer = super::board_save(&session, &room_name, &plain, &unreadable).expect("saved");
        let at = crate::projects::board_get(&session, id).unwrap()["updated_at"].clone();
        assert_eq!(answer, serde_json::json!({ "ok": true, "id": id, "updated_at": at }), "the time this save wrote, board #148");

        // A save that did NOT happen is an error, with nothing created.
        let gone = serde_json::json!({ "session": session, "id": 9999, "title": "No such issue", "who": "lead" });
        let err = super::board_save(&session, &room_name, &gone, &unreadable).expect_err("the write failed");
        assert!(matches!(err, RpcError::InvalidParams(_)), "a failed write is the client's to retry");
        assert_eq!(issue_count(&session), 1);
    }

    #[test]
    fn board_change_notice_decides_who_hears() {
        let prev = serde_json::json!({
            "title": "T", "body": "B", "status": "doing", "assignee": "builder", "created_by": "human",
        });
        // A human status change reaches the assignee, named.
        assert_eq!(
            super::board_change_notice(&prev, "human", None, None, Some("todo"), false).as_deref(),
            Some("status doing → todo")
        );
        // Edits CARRY the new values (owner, 2026-08-30: the message is the
        // context — no lookup round-trip for a short change).
        assert_eq!(
            super::board_change_notice(&prev, "human", Some("T2"), Some("B2"), Some("review"), false).as_deref(),
            Some("status doing → review; title → \"T2\"; body now: B2")
        );
        // A long body is excerpted, and the `…` is the only pointer needed.
        let long = "x".repeat(500);
        let noticed = super::board_change_notice(&prev, "human", None, Some(&long), None, false).unwrap();
        assert!(noticed.starts_with("body now: xxx"));
        assert!(noticed.ends_with('…'));
        assert!(noticed.chars().count() < 420);
        // The actor's own edit is not news.
        assert_eq!(super::board_change_notice(&prev, "builder", None, None, Some("done"), false), None);
        // A save echoing the stored values is a no-op, not an event.
        assert_eq!(super::board_change_notice(&prev, "human", Some("T"), Some("B"), Some("doing"), false), None);
        // A (re)assignment has its own dispatch channel — no second line.
        assert_eq!(super::board_change_notice(&prev, "human", None, None, Some("todo"), true), None);
        // Nobody assigned / the human assignee: nobody to wake.
        let unassigned = serde_json::json!({ "title": "T", "body": "B", "status": "todo", "assignee": "" });
        assert_eq!(super::board_change_notice(&unassigned, "human", None, None, Some("doing"), false), None);
        let human_owned = serde_json::json!({ "title": "T", "body": "B", "status": "todo", "assignee": "human" });
        assert_eq!(super::board_change_notice(&human_owned, "lead", None, None, Some("doing"), false), None);
    }

    #[test]
    fn a_move_to_done_never_wakes_the_assignee() {
        let prev = serde_json::json!({
            "title": "T", "body": "B", "status": "review", "assignee": "builder",
        });
        // Acceptance is the END of the work — there is nothing for the
        // executor to act on, so the whole save stays quiet (board #30).
        assert_eq!(super::board_change_notice(&prev, "human", None, None, Some("done"), false), None);
        let todo = serde_json::json!({ "title": "T", "body": "B", "status": "todo", "assignee": "builder" });
        assert_eq!(super::board_change_notice(&todo, "human", None, None, Some("done"), false), None);
        // Even a MIXED save (title/body riding along with the acceptance) is
        // suppressed wholesale — the fields arrived as part of closing it.
        assert_eq!(
            super::board_change_notice(&prev, "human", Some("T2"), Some("B2"), Some("done"), false),
            None
        );
        // But an ALREADY-done issue edited later is ordinary news again: the
        // suppression is about the closing act, not the done state.
        let done = serde_json::json!({ "title": "T", "body": "B", "status": "done", "assignee": "builder" });
        assert_eq!(
            super::board_change_notice(&done, "human", Some("T2"), None, None, false).as_deref(),
            Some("title → \"T2\"")
        );
        // ... including when the save echoes status "done" back unchanged.
        assert_eq!(
            super::board_change_notice(&done, "human", None, Some("B2"), Some("done"), false).as_deref(),
            Some("body now: B2")
        );
        // And REOPENING (done → doing) is exactly the wake the rule preserves.
        assert_eq!(
            super::board_change_notice(&done, "human", None, None, Some("doing"), false).as_deref(),
            Some("status done → doing")
        );
    }

    #[test]
    fn board_note_notice_reaches_both_parties_but_never_the_author_or_human() {
        let issue = serde_json::json!({
            "id": 26, "title": "Reply delivery", "assignee": "builder", "created_by": "human",
        });
        let (targets, notice) = super::board_note_notice(
            &issue,
            "human",
            "please revise the retry path",
            3,
        )
        .expect("a human reply wakes the assigned agent");
        assert_eq!(targets, vec!["builder".to_string()]);
        assert_eq!(
            notice,
            "[board #26 reply] Reply delivery — note 3: please revise the retry path. Whole note: `tmm board show 26 --note 3`. Reply on the issue with `tmm board note 26 \"...\"`."
        );

        // However long the note, the interrupt is bounded: the excerpt plus
        // the head and the two commands (board #42 added `--note n`).
        let long = "x".repeat(5000);
        let (_, shortened) = super::board_note_notice(&issue, "lead", &long, 1).unwrap();
        assert!(shortened.contains('…'), "a long note names that more is on the issue");
        assert!(shortened.chars().count() < super::NOTICE_EXCERPT + 200, "the interrupt stays concise: {}", shortened.chars().count());

        // The human reporter reads the board itself: the assignee's own
        // note on a human-filed issue wakes nobody.
        assert_eq!(super::board_note_notice(&issue, "builder", "my own note", 1), None);
        let unassigned = serde_json::json!({ "id": 1, "title": "T", "assignee": "" });
        assert_eq!(super::board_note_notice(&unassigned, "human", "hello", 1), None);
        let human = serde_json::json!({ "id": 1, "title": "T", "assignee": "human" });
        assert_eq!(super::board_note_notice(&human, "lead", "hello", 1), None);

        // #255 regression (temp/stall-analysis.md #248/#241): a THIRD
        // party's note — validator's SHIP on an issue orchestrator opened
        // and builder holds — reaches both declared parties, not the author.
        let shared = serde_json::json!({
            "id": 248, "title": "Addresses", "assignee": "builder", "created_by": "orchestrator",
        });
        let (both, _) = super::board_note_notice(&shared, "validator", "SHIP @5138fec8", 1).unwrap();
        assert_eq!(both, vec!["builder".to_string(), "orchestrator".to_string()]);
        // The assignee's own note reaches the reporter (what board.md always
        // said and the code never did) ...
        let (up, _) = super::board_note_notice(&shared, "builder", "ready", 1).unwrap();
        assert_eq!(up, vec!["orchestrator".to_string()]);
        // ... and the reporter's note reaches the assignee.
        let (down, _) = super::board_note_notice(&shared, "orchestrator", "merged", 1).unwrap();
        assert_eq!(down, vec!["builder".to_string()]);
        // An unassigned issue still reaches its agent reporter.
        let filed = serde_json::json!({ "id": 7, "title": "T", "assignee": "", "created_by": "orchestrator" });
        let (r, _) = super::board_note_notice(&filed, "validator", "repro attached", 1).unwrap();
        assert_eq!(r, vec!["orchestrator".to_string()]);
        // A self-filed, self-held issue has nobody else on it; the same
        // name twice (reporter == assignee) is one delivery to a third party.
        let own = serde_json::json!({ "id": 251, "title": "T", "assignee": "builder", "created_by": "builder" });
        assert_eq!(super::board_note_notice(&own, "builder", "done", 1), None);
        let (once, _) = super::board_note_notice(&own, "validator", "SHIP", 1).unwrap();
        assert_eq!(once, vec!["builder".to_string()]);
    }

    /// `--notify`'s door (board #507): the set is frozen HERE, and everything
    /// that can refuse refuses here, before the note is stored.
    #[test]
    fn notify_targets_freezes_one_set_and_refuses_before_the_write() {
        let declared_set = ["orchestrator", "validator", "builder-2", "stopped-mate"];
        let declared = |name: &str| declared_set.contains(&name);
        let all = || Ok(declared_set.iter().map(|n| n.to_string()).collect::<Vec<_>>());
        let targets = |asked: &[&str], author: &str| {
            super::notify_targets(&asked.iter().map(|a| a.to_string()).collect::<Vec<_>>(), author, &all, &declared)
        };

        assert_eq!(targets(&["@orchestrator"], "builder-2").unwrap(), vec!["orchestrator".to_string()]);
        assert_eq!(targets(&["validator"], "builder-2").unwrap(), vec!["validator".to_string()]);
        // Duplicates collapse, and the author is dropped wherever it appears.
        assert_eq!(targets(&["@validator", "@validator", "@builder-2"], "builder-2").unwrap(), vec!["validator".to_string()]);
        // `all` is the DECLARED set (stopped included), minus the author, and
        // a name already asked for is not repeated.
        assert_eq!(
            targets(&["@validator", "@all"], "builder-2").unwrap(),
            vec!["validator".to_string(), "orchestrator".to_string(), "stopped-mate".to_string()]
        );
        assert_eq!(targets(&["@human"], "builder-2").unwrap(), vec!["human".to_string()]);
        // A DECLARED teammate that is not live stays in the set (review P1-B).
        assert_eq!(targets(&["@stopped-mate"], "builder-2").unwrap(), vec!["stopped-mate".to_string()]);

        // `all` is read ONLY when written, and once however often it is:
        // explicit names and `human` never depend on it.
        let calls = std::cell::Cell::new(0);
        let broken = || { calls.set(calls.get() + 1); Err("the agents directory cannot be listed".to_string()) };
        let explicit = super::notify_targets(&["stopped-mate".into(), "human".into()], "builder-2", &broken, &declared);
        assert_eq!(explicit.unwrap(), vec!["stopped-mate".to_string(), "human".to_string()]);
        assert_eq!(calls.get(), 0, "no explicit name reads the agents list");
        let counted = || { calls.set(calls.get() + 1); all() };
        super::notify_targets(&["all".into(), "@all".into()], "builder-2", &counted, &declared).unwrap();
        assert_eq!(calls.get(), 1, "all is expanded once");
        let refused = super::notify_targets(&["all".into()], "builder-2", &broken, &declared).unwrap_err();
        assert!(refused.contains("cannot be listed"), "{refused}");

        // Refusals.
        assert!(targets(&[], "builder-2").unwrap_err().contains("needs a recipient"));
        assert!(targets(&["@"], "builder-2").unwrap_err().contains("empty recipient"));
        assert!(targets(&["  "], "builder-2").unwrap_err().contains("empty recipient"));
        assert!(targets(&["@nobody"], "builder-2").unwrap_err().contains("no managed agent named nobody"));
        assert!(targets(&["@not a name"], "builder-2").unwrap_err().contains("is not an agent name"));
        assert!(targets(&["＠orchestrator"], "builder-2").unwrap_err().contains("full-width"));
        assert!(targets(&["@builder-2"], "builder-2").unwrap_err().contains("resolved to nobody but builder-2"));
        let solo = super::notify_targets(&["all".into()], "solo", &|| Ok(vec!["solo".to_string()]), &|n: &str| n == "solo").unwrap_err();
        assert!(solo.contains("resolved to nobody but solo"), "{solo}");
    }

    /// The handler's own I/O, scripted (board #507 review): every path a real
    /// store and tmux cannot stage. `log` records the order the I/O ran in.
    struct Script {
        log: std::cell::RefCell<Vec<String>>,
        issue: Result<serde_json::Value, String>,
        all: Result<Vec<String>, String>,
        post: Result<(serde_json::Value, Vec<String>), String>,
        live: Vec<String>,
    }

    impl Script {
        fn new() -> Self {
            Script {
                log: Default::default(),
                issue: Ok(serde_json::json!({ "id": 7, "title": "T", "assignee": "dev", "created_by": "lead" })),
                all: Ok(vec!["dev".into(), "lead".into(), "qa".into(), "validator".into()]),
                post: Ok((serde_json::json!({ "seq": 41, "id": "m-41" }), vec!["dev".into()])),
                live: vec!["dev".into(), "lead".into()],
            }
        }
        fn run(&self, notify: serde_json::Value) -> Result<serde_json::Value, super::RpcError> {
            let log = |s: String| self.log.borrow_mut().push(s);
            super::board_note_notify("p", 7, "validator", "the fix is in", &notify, &super::NoteIo {
                read: &|_, _| { log("read".into()); self.issue.clone() },
                all: &|| { log("all".into()); self.all.clone() },
                managed: &|n| ["dev", "lead", "qa", "validator"].contains(&n),
                store: &|_, _, _, _| { log("store".into()); Ok(1) },
                post: &|_, line| { log(format!("post {line}")); self.post.clone() },
                notice: &|t, _| { log(format!("notice {t}")); self.live.iter().any(|l| l == t) },
            })
        }
        fn log(&self) -> Vec<String> {
            self.log.borrow().clone()
        }
    }

    /// The announcement routes to EXACTLY the frozen set (review P1-B): an
    /// expanded name that would read back as more than itself — `dev @all`
    /// from a hostile directory — refuses before anything is written.
    #[test]
    fn an_expansion_that_would_widen_the_routing_writes_nothing() {
        let mut s = Script::new();
        s.all = Ok(vec!["dev".into(), "dev @all".into()]);
        let refused = s.run(serde_json::json!(["all"])).unwrap_err();
        assert!(format!("{refused:?}").contains("do not read back as themselves"), "{refused:?}");
        assert!(!s.log().iter().any(|l| l == "store" || l.starts_with("post")), "{:?}", s.log());
        // The ordinary expansion reads back exactly.
        let s = Script::new();
        let r = s.run(serde_json::json!(["all"])).unwrap();
        assert_eq!(r["recipients"], serde_json::json!(["dev", "lead", "qa"]));
        assert_eq!(crate::address::mention_names(r["line"].as_str().unwrap()), vec!["dev".to_string(), "lead".to_string(), "qa".to_string()]);
    }

    /// A bad `notify` refuses the whole request with nothing stored.
    #[test]
    fn a_bad_notify_value_writes_nothing() {
        for bad in [serde_json::json!("dev"), serde_json::json!(["dev", 123]), serde_json::json!([]), serde_json::json!({ "dev": true })] {
            let s = Script::new();
            assert!(s.run(bad.clone()).is_err(), "{bad}");
            assert!(!s.log().iter().any(|l| l == "store"), "{bad}: {:?}", s.log());
        }
        // An issue that cannot be read, and an agents list that cannot be
        // read for `all`: refused before the write, too.
        let mut s = Script::new();
        s.issue = Err("no issue #7 on this board".into());
        assert!(s.run(serde_json::json!(["dev"])).is_err());
        assert!(!s.log().iter().any(|l| l == "store"));
        let mut s = Script::new();
        s.all = Err("cannot be listed".into());
        assert!(s.run(serde_json::json!(["all"])).is_err());
        assert!(!s.log().iter().any(|l| l == "store"));
    }

    /// The order and the snapshot: read and resolve BEFORE the store, the
    /// line built from the frozen set, nothing re-read afterwards; `attempted`
    /// is what the delivery path FOUND, and the notice skips the names the
    /// room line carries.
    #[test]
    fn a_recorded_announcement_reports_what_was_found_and_replaces_the_notice() {
        let s = Script::new();
        let r = s.run(serde_json::json!(["dev", "human", "qa"])).unwrap();
        assert_eq!(
            s.log(),
            vec![
                "read".to_string(),
                "store".to_string(),
                "post @dev @human @qa board #7 note 1: the fix is in (tmm board show 7 --note 1)".to_string(),
                "notice lead".to_string(),
            ],
            "one read before the write, no `all` read, and the notice only for the party the line does not carry"
        );
        assert_eq!(r["recipients"], serde_json::json!(["dev", "human", "qa"]));
        assert_eq!(r["room"], serde_json::json!({ "state": "recorded", "seq": 41, "id": "m-41" }));
        assert_eq!(r["announce"]["attempted"], serde_json::json!(["dev"]), "not human, not the absent qa: only what was found");
        assert_eq!(r["notice"], serde_json::json!({ "targets": ["lead"], "attempted": ["lead"] }));
        for word in ["notified", "delivered", "typed"] {
            assert!(!r.to_string().contains(word), "{word}: {r}");
        }
    }

    /// A room write that FAILS reached nobody, so the issue's own notice runs
    /// on its FULL set — the assignee named in `notify` included — and the
    /// answer says the room failed, with the exact line for the recovery.
    #[test]
    fn a_failed_room_write_restores_the_unsuppressed_notice() {
        let mut s = Script::new();
        s.post = Err("database is locked".into());
        let r = s.run(serde_json::json!(["dev"])).unwrap();
        assert_eq!(r["note"], "stored");
        assert_eq!(r["room"], serde_json::json!({ "state": "failed", "error": "database is locked" }));
        assert!(r.get("announce").is_none(), "nothing was attempted for a line that was never written");
        assert_eq!(r["line"], "@dev board #7 note 1: the fix is in (tmm board show 7 --note 1)");
        assert_eq!(r["notice"]["targets"], serde_json::json!(["dev", "lead"]), "dev is NOT suppressed: the room line never existed");
        assert!(s.log().contains(&"notice dev".to_string()), "{:?}", s.log());
    }

    /// The announcement is a PLAIN mention line that points at the note
    /// (board #507): no `[board #N …]` marker, because `promptParts` anchors
    /// that marker at the body's start and would show it raw (#172).
    #[test]
    fn notify_line_points_at_the_note_and_carries_no_address_of_its_own() {
        let line = super::notify_line(507, Some(4), "design v5 is on the card\nsecond paragraph", &["orchestrator".to_string(), "human".to_string()]);
        assert_eq!(line, "@orchestrator @human board #507 note 4: design v5 is on the card (tmm board show 507 --note 4)");
        // Board #42: the routing check runs before the write, when the
        // number is not known yet. A number is digits, so it can never change
        // whom the line addresses.
        let unnumbered = super::notify_line(507, None, "design v5 is on the card", &["orchestrator".to_string(), "human".to_string()]);
        assert_eq!(crate::address::mention_names(&unnumbered), crate::address::mention_names(&line));
        assert!(!line.contains("[board #"), "no bracket marker: promptParts would show it raw");

        // Only the FIRST non-empty line, and only the resolved recipients
        // route: every `@` the note itself carries is escaped, so "ask @all"
        // cannot broadcast (board #367 review P1-A).
        let quoted = super::notify_line(1, Some(1), "  \n\nask @all and @validator to re-read", &["lead".to_string()]);
        assert_eq!(quoted, "@lead board #1 note 1: ask ＠all and ＠validator to re-read (tmm board show 1 --note 1)");
        assert_eq!(crate::address::mention_names(&quoted), vec!["lead".to_string()]);

        // A long note is cut on a char boundary with the `…` marker: the
        // line is a pointer, never a second copy.
        let long = "字".repeat(600);
        let cut = super::notify_line(2, Some(1), &long, &["lead".to_string()]);
        assert!(cut.contains('…'), "a long note is pointed at, not repeated: {cut}");
        assert!(cut.chars().count() < 600, "{}", cut.chars().count());

        // An image-only note has no text line to point at and says so
        // instead of carrying a markdown ref into the room.
        let image = super::notify_line(3, Some(2), "![](/tmp/shot.png)", &["lead".to_string()]);
        assert_eq!(image, "@lead board #3 note 2: (image) (tmm board show 3 --note 2)");
        // Text plus an image points at the text.
        let both = super::notify_line(4, Some(1), "![](/tmp/a.png)\nthe failing row", &["lead".to_string()]);
        assert_eq!(both, "@lead board #4 note 1: the failing row (tmm board show 4 --note 1)");
    }

    /// A TITLELESS issue (board #31) is named by its body through the shared
    /// `issue_ref` fallback — never an empty head + dangling dash.
    #[test]
    fn a_titleless_issues_reply_notice_is_named_by_its_body() {
        let titleless = serde_json::json!({
            "id": 31, "title": "", "body": "issue标题可以为空，截前几个字显示", "assignee": "builder",
        });
        let (_, n) = super::board_note_notice(&titleless, "human", "ok", 1).unwrap();
        assert_eq!(
            n,
            "[board #31 reply] issue标题可以为空，截前几个字显示 — note 1: ok. Whole note: `tmm board show 31 --note 1`. Reply on the issue with `tmm board note 31 \"...\"`."
        );
    }

    /// Board #322: the unread summary answers before the session gate, per
    /// asked room, with archived messages excluded and quiet rooms absent.
    #[test]
    fn hub_unread_summarises_each_asked_room() {
        crate::projects::tests::use_test_store();
        let room = format!("proj:unread-rpc-{}", uuid::Uuid::new_v4());
        let quiet = format!("proj:quiet-{}", uuid::Uuid::new_v4());
        let base = rooms::seed_msg(&room, "u0", 100, "lead", &[], "seen");
        let a = rooms::seed_msg(&room, "u1", 200, "lead", &[], "first");
        let b = rooms::seed_msg(&room, "u2", 300, "dev", &[], "second");
        rooms::seed_msg(&quiet, "q0", 100, "human", &[], "only me");
        crate::projects::archive_msg(&room, "u2", 300, "dev", "second").unwrap();
        let ask = serde_json::json!({ "rooms": { &room: { "seq": base["seq"] }, &quiet: { "ts": 0 } } });
        let r = handle_hub_request(&req("hub_unread", ask), None);
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        let v = r.result.unwrap();
        assert_eq!(v["rooms"][&room], serde_json::json!({ "count": 1, "first_seq": a["seq"], "last_seq": a["seq"] }), "the archived one is not unread");
        assert!(v["rooms"].get(&quiet).is_none(), "own words are never unread");
        let _ = b;
    }

    /// Board #334: ONE read mark per room on the server. `hub_read` only moves
    /// forward and never past the room's newest message; `hub_unread` reads
    /// from the later of the server's mark and the client's, so a fresh
    /// client (no mark of its own) sees what the human has not read, and a
    /// stale cache cannot resurrect what another client read.
    #[test]
    fn hub_read_is_one_monotonic_mark_and_the_default_watermark() {
        crate::projects::tests::use_test_store();
        let room = format!("proj:read-rpc-{}", uuid::Uuid::new_v4());
        let m: Vec<_> = (0..4).map(|i| rooms::seed_msg(&room, &format!("r{i}-{room}"), 100 * (i + 1), "lead", &["human".into()], &format!("m{i}"))).collect();
        let seq = |i: usize| m[i]["seq"].as_i64().unwrap();
        let read = |mark: serde_json::Value| handle_hub_request(&req("hub_read", serde_json::json!({ "rooms": { &room: mark } })), None).result.unwrap()["rooms"][&room].clone();
        let unread = |mark: serde_json::Value| handle_hub_request(&req("hub_unread", serde_json::json!({ "rooms": { &room: mark } })), None).result.unwrap();

        // A fresh client, nothing read anywhere: the whole room.
        let v = unread(serde_json::json!({}));
        assert_eq!(v["rooms"][&room]["count"], 4);
        assert!(v["marks"].get(&room).is_none(), "no server mark yet");

        // One client reads to m1; a fresh client now inherits it.
        assert_eq!(read(serde_json::json!({ "seq": seq(1), "ts": 200 })), serde_json::json!({ "seq": seq(1), "ts": 200 }));
        let v = unread(serde_json::json!({}));
        assert_eq!(v["rooms"][&room]["count"], 2, "the server's mark is the default watermark");
        assert_eq!(v["marks"][&room], serde_json::json!({ "seq": seq(1), "ts": 200 }));
        // A stale cached mark below the server's does not resurrect m1.
        assert_eq!(unread(serde_json::json!({ "seq": seq(0) }))["rooms"][&room]["count"], 2);
        // A cached mark ABOVE the server's (not yet pushed) wins for the count.
        assert_eq!(unread(serde_json::json!({ "seq": seq(2) }))["rooms"][&room]["count"], 1);

        // Never backwards.
        assert_eq!(read(serde_json::json!({ "seq": seq(0), "ts": 100 })), serde_json::json!({ "seq": seq(1), "ts": 200 }));
        // Never past what exists: a mark from a wiped database is clamped.
        assert_eq!(read(serde_json::json!({ "seq": seq(3) + 1_000_000, "ts": 9_999 })), serde_json::json!({ "seq": seq(3), "ts": 400 }));
        assert!(unread(serde_json::json!({}))["rooms"].get(&room).is_none(), "all read");
        let later = rooms::seed_msg(&room, &format!("r9-{room}"), 500, "lead", &[], "after the clamp");
        assert_eq!(unread(serde_json::json!({}))["rooms"][&room]["first_seq"], later["seq"], "the clamp did not hide the next message");
    }

    /// Board #334: the server resolves every mark. A legacy ts becomes the
    /// newest message at or before it (and stores THAT message's ts, not the
    /// client's clock); an empty mark and an empty room write nothing; a
    /// future seq or ts carried by a stale cache in `hub_unread` is dropped
    /// at the door (the server mark reads) and hides nothing, however often re-sent.
    #[test]
    fn the_server_resolves_every_mark_and_drops_impossible_ones() {
        crate::projects::tests::use_test_store();
        let room = format!("proj:push-{}", uuid::Uuid::new_v4());
        let empty = format!("proj:empty-{}", uuid::Uuid::new_v4());
        let a = rooms::seed_msg(&room, &format!("p0-{room}"), 1_000, "lead", &[], "a");
        let b = rooms::seed_msg(&room, &format!("p1-{room}"), 2_000, "lead", &[], "b");
        let ask = serde_json::json!({ "rooms": { &room: { "ts": 1_500 }, &empty: { "seq": 7 } } });
        let v = handle_hub_request(&req("hub_read", ask), None).result.unwrap();
        assert_eq!(v["rooms"][&room], serde_json::json!({ "seq": a["seq"], "ts": 1_000 }));
        assert!(v["rooms"].get(&empty).is_none(), "nothing to have read");
        assert!(rooms::read_mark(&empty).is_none());
        let v = handle_hub_request(&req("hub_read", serde_json::json!({ "rooms": { &room: {} } })), None).result.unwrap();
        assert!(v["rooms"].get(&room).is_none(), "an empty mark is not a read");
        assert_eq!(rooms::read_mark(&room), Some((a["seq"].as_i64().unwrap(), 1_000)));

        // A stale cache from a wiped database carries a future seq / ts.
        let unread = |mark: serde_json::Value| handle_hub_request(&req("hub_unread", serde_json::json!({ "rooms": { &room: mark } })), None).result.unwrap();
        assert_eq!(unread(serde_json::json!({ "seq": 9_000_000 }))["rooms"][&room]["first_seq"], b["seq"], "an impossible mark is dropped: the server's mark reads");
        rooms::seed_msg(&room, &format!("p2-{room}"), 3_000, "lead", &[], "c");
        assert_eq!(unread(serde_json::json!({ "seq": 9_000_000 }))["rooms"][&room]["count"], 2, "re-sent, the future seq still hides nothing (b and c)");
        // A legacy future ts in a room the server has no mark for yet.
        let fresh = format!("proj:fresh-{}", uuid::Uuid::new_v4());
        rooms::seed_msg(&fresh, &format!("f0-{fresh}"), 1_000, "lead", &[], "f0");
        let ask = |mark: serde_json::Value| handle_hub_request(&req("hub_unread", serde_json::json!({ "rooms": { &fresh: mark } })), None).result.unwrap();
        assert_eq!(ask(serde_json::json!({ "ts": 9_000_000 }))["rooms"][&fresh]["count"], 1, "a future ts is dropped too");
        assert_eq!(ask(serde_json::json!({ "ts": 1_000 }))["rooms"].get(&fresh), None, "a real ts mark still reads");
        // A server mark AND a newer legal legacy ts: the ts is resolved to
        // its seq and wins; an older ts loses to the server mark.
        let legacy = format!("proj:legacy-{}", uuid::Uuid::new_v4());
        let l0 = rooms::seed_msg(&legacy, &format!("l0-{legacy}"), 100, "lead", &[], "l0");
        rooms::seed_msg(&legacy, &format!("l1-{legacy}"), 200, "lead", &[], "l1");
        let l2 = rooms::seed_msg(&legacy, &format!("l2-{legacy}"), 300, "lead", &[], "l2");
        rooms::mark_read(&legacy, l0["seq"].as_i64(), 0).unwrap();
        let lask = |mark: serde_json::Value| handle_hub_request(&req("hub_unread", serde_json::json!({ "rooms": { &legacy: mark } })), None).result.unwrap();
        assert_eq!(lask(serde_json::json!({ "ts": 250 }))["rooms"][&legacy], serde_json::json!({ "count": 1, "first_seq": l2["seq"], "last_seq": l2["seq"] }), "the newer ts reads as l1's seq");
        assert_eq!(lask(serde_json::json!({ "ts": 50 }))["rooms"][&legacy]["count"], 2, "an older ts loses to the server mark");
        // The answer's mark is the PERSISTED one, never the effective max.
        assert_eq!(unread(serde_json::json!({ "seq": 9_000_000 }))["marks"][&room], serde_json::json!({ "seq": a["seq"], "ts": 1_000 }));
    }

    /// Board #322: `around_seq` pages THIS room around a message, even when
    /// other rooms' messages interleave its seqs.
    #[test]
    fn hub_log_around_seq_pages_the_room_around_its_message() {
        crate::projects::tests::use_test_store();
        let session = format!("around-{}", uuid::Uuid::new_v4());
        let room = format!("proj:{session}");
        let noise = format!("proj:noise-{}", uuid::Uuid::new_v4());
        let mut mine = Vec::new();
        for i in 0..20 {
            mine.push(rooms::seed_msg(&room, &format!("a{i}-{session}"), 100 + i, "lead", &[], &format!("m{i}")));
            rooms::seed_msg(&noise, &format!("n{i}-{session}"), 100 + i, "x", &[], "other room");
        }
        let target = mine[10]["seq"].as_i64().unwrap();
        let r = handle_hub_request(&req("hub_log", serde_json::json!({ "session": session, "around_seq": target, "limit": 6 })), None);
        let v = r.result.expect("page");
        let bodies: Vec<&str> = v["messages"].as_array().unwrap().iter().map(|m| m["body"].as_str().unwrap()).collect();
        assert_eq!(bodies, ["m7", "m8", "m9", "m10", "m11", "m12"], "three before, the target and two after");
        assert_eq!(v["has_more"], true);
        assert_eq!(v["newer_more"], true);
        assert_eq!(v["oldest_seq"], mine[7]["seq"], "the older walk continues from here");
        let last = mine[19]["seq"].as_i64().unwrap();
        let v = handle_hub_request(&req("hub_log", serde_json::json!({ "session": session, "around_seq": last, "limit": 6 })), None).result.unwrap();
        assert_eq!(v["newer_more"], false, "the newest message's window is the tail");
        assert_eq!(v["messages"].as_array().unwrap().last().unwrap()["body"], "m19");
    }

    /// A page can lose EVERY row to the archive filter, and the walk still has to
    /// continue: `has_more` says there is history behind it, so if no cursor comes
    /// back with it the client has nothing to ask for and scroll-up stops dead at
    /// the hidden run. The cursor falls back to the RAW page's oldest seq — the
    /// position always advances, even when nothing survived to be shown.
    #[test]
    fn a_fully_hidden_page_still_hands_back_a_cursor_to_the_older_visible_ones() {
        crate::projects::tests::use_test_store();
        let (session, room) = unique("hid");
        // Five messages; the middle stretch (3rd and 4th) is archived, so one
        // whole page of two is invisible. seq is store-global, so every
        // position below is read off the seeded rows, never assumed.
        let seeded: Vec<serde_json::Value> = (1..=5)
            .map(|n| rooms::seed_msg(&room, &format!("{room}-m{n}"), n * 10, "human", &[], &format!("body{n}")))
            .collect();
        let seq = |n: usize| seeded[n - 1]["seq"].as_i64().unwrap();
        for n in [3, 4] {
            crate::projects::archive_msg(&room, seeded[n - 1]["id"].as_str().unwrap(), (n as u64) * 10, "human", "x").unwrap();
        }
        let page = |before: Option<i64>| {
            let mut params = serde_json::json!({ "session": session, "limit": 2 });
            if let Some(b) = before {
                params["before_seq"] = serde_json::json!(b);
            }
            handle_hub_request(&req("hub_log", params), None).result.expect("result")
        };

        // Page 1: raw [m4, m5], m4 hidden → the visible tail, cursor from the
        // SURVIVOR (what the user can actually see).
        let p1 = page(None);
        let bodies = |v: &serde_json::Value| {
            v["messages"].as_array().unwrap().iter()
                .map(|m| m["body"].as_str().unwrap().to_string()).collect::<Vec<_>>()
        };
        assert_eq!(bodies(&p1), vec!["body5"]);
        assert_eq!(p1["oldest_seq"], seq(5));
        assert_eq!(p1["has_more"], true);

        // Page 2: raw [m3, m4] — BOTH hidden. Nothing to render, but the page must
        // still carry the raw cursor or the walk cannot go on.
        let p2 = page(p1["oldest_seq"].as_i64());
        assert!(bodies(&p2).is_empty(), "the whole page is hidden");
        assert_eq!(p2["has_more"], true, "and there is more behind it");
        assert_eq!(p2["oldest_seq"], seq(3), "the raw oldest seq is the cursor of last resort");

        // Page 3: continuing from that cursor reaches the older VISIBLE messages,
        // which is the behaviour the fallback exists for.
        let p3 = page(p2["oldest_seq"].as_i64());
        assert_eq!(bodies(&p3), vec!["body1", "body2"]);
        assert_eq!(p3["has_more"], false, "that is the start of the conversation");
        assert_eq!(p3["oldest_seq"], seq(1));

        // Every visible message was reached exactly once across the walk.
        let seen: Vec<String> = [bodies(&p3), bodies(&p2), bodies(&p1)].concat();
        assert_eq!(seen, vec!["body1", "body2", "body5"]);
    }

    /// Board #9: the room keeps everything, so the client needs a way to ask for
    /// a SMALL first page and then walk back. Two contracts are pinned here — a
    /// client with no cursor gets exactly the newest page, and `before_seq`
    /// walks backwards with a cursor handed back for the step after it.
    #[test]
    fn hub_log_answers_the_newest_page_and_pages_backwards_on_request() {
        crate::projects::tests::use_test_store();
        let (session, room) = unique("page");
        let older = rooms::seed_msg(&room, &format!("{room}-1"), 50, "a", &[], "older");
        let old = rooms::seed_msg(&room, &format!("{room}-2"), 100, "a", &[], "old");
        let new = rooms::seed_msg(&room, &format!("{room}-3"), 200, "b", &[], "new");

        // A client with no cursor: the newest page under its limit.
        let r = handle_hub_request(&req("hub_log", serde_json::json!({ "session": session, "limit": 2 })), None);
        let v = r.result.expect("result");
        let msgs = v["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 2, "the newest page");
        assert_eq!(msgs[0]["body"], "old", "oldest first");
        assert_eq!(v["has_more"], true, "and it says history remains behind it");
        assert_eq!(v["oldest_seq"], old["seq"], "the cursor for the next page back");
        assert_eq!(v["head_seq"], new["seq"]);

        // Scrolled up: the client asks for what is behind its oldest message.
        let r = handle_hub_request(
            &req("hub_log", serde_json::json!({ "session": session, "before_seq": old["seq"], "limit": 50 })),
            None,
        );
        let v = r.result.expect("result");
        assert_eq!(v["messages"].as_array().unwrap().len(), 1);
        assert_eq!(v["messages"][0]["body"], "older");
        assert_eq!(v["messages"][0]["id"], older["id"]);
        assert_eq!(v["has_more"], false, "the conversation begins there");

        // A nonsense cursor is no cursor: 0/negative means "the newest page",
        // never a query that could return nothing for ever.
        let r = handle_hub_request(
            &req("hub_log", serde_json::json!({ "session": session, "before_seq": 0, "limit": 2 })),
            None,
        );
        assert_eq!(r.result.expect("result")["messages"].as_array().unwrap().len(), 2);
    }

    /// `hub_search` finds instead of paging (owner, 2026-09-07): a term list,
    /// any-match, over the room's history — and the archive mirror applies to
    /// search exactly as it does to `hub_log`, or a hidden message would come
    /// back the moment someone greps for it.
    #[test]
    fn hub_search_matches_terms_validates_them_and_hides_the_archived() {
        crate::projects::tests::use_test_store();
        let (session, room) = unique("srch");
        rooms::seed_msg(&room, &format!("{room}-1"), 100, "a", &[], "old");
        let newer = rooms::seed_msg(&room, &format!("{room}-2"), 200, "b", &[], "new");
        // No terms (or all-blank terms) is a caller error, not "match everything".
        for bad in [serde_json::json!({ "session": session }),
                    serde_json::json!({ "session": session, "grep": ["  "] })] {
            let r = handle_hub_request(&req("hub_search", bad), None);
            assert!(r.error.is_some(), "empty grep must be rejected");
        }
        // Any-match over the room's history ("old" by a, "new" by b): one term
        // hits one message; two terms hit both; a sender name is searchable too.
        let search = |grep: serde_json::Value| {
            let r = handle_hub_request(
                &req("hub_search", serde_json::json!({ "session": session, "grep": grep })),
                None,
            );
            r.result.expect("result")["messages"].as_array().unwrap().clone()
        };
        assert_eq!(search(serde_json::json!(["OLD"])).len(), 1, "case-insensitive body match");
        assert_eq!(search(serde_json::json!(["old", "new"])).len(), 2, "a term list is any-match");
        assert_eq!(search(serde_json::json!(["b"])).len(), 1, "the sender matches too");
        // Archiving hides from search as it does from the log.
        crate::projects::archive_msg(&room, newer["id"].as_str().unwrap(), 200, "b", "new").unwrap();
        let msgs = search(serde_json::json!(["old", "new"]));
        assert_eq!(msgs.len(), 1, "the archived hit is filtered: {msgs:?}");
        assert_eq!(msgs[0]["body"], "old");
    }

    /// Board #432, Files mode through the real door: `files: true` lists the files a room's
    /// messages mention (link targets with no slash and percent-encoded ones included),
    /// `grep` is optional and narrows the paths, `from` keeps one sender, a page ends whole
    /// messages and `next` is the cursor, and a project's relative path stays that project's.
    #[test]
    fn hub_search_files_lists_mentioned_files_pages_them_and_keeps_rooms_apart() {
        crate::projects::tests::use_test_store();
        let (session, room) = unique("srch-files");
        let (other_session, other_room) = unique("srch-files-b");
        rooms::seed_msg(&room, &format!("{room}-1"), 100, "kiro", &[], "wrote [README](README.md) and [spec](docs/spec%20v2.md)");
        rooms::seed_msg(&room, &format!("{room}-2"), 200, "human", &[], "please read /srv/out/report.md:7:3");
        rooms::seed_msg(&room, &format!("{room}-3"), 300, "kiro", &[], "chatter, no file at all");
        rooms::seed_msg(&other_room, &format!("{other_room}-1"), 400, "kiro", &[], "also [README](README.md) and /srv/out/report.md");
        let ask = |s: &str, extra: serde_json::Value| {
            let mut p = serde_json::json!({ "session": s, "files": true });
            for (k, v) in extra.as_object().unwrap() { p[k] = v.clone(); }
            handle_hub_request(&req("hub_search", p), None).result.expect("result")
        };
        let paths = |r: &serde_json::Value| r["files"].as_array().unwrap().iter().map(|f| f["path"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        let r = ask(&session, serde_json::json!({}));
        assert_eq!(paths(&r), vec!["/srv/out/report.md", "README.md", "docs/spec v2.md"], "newest first; a link with no slash and a %20 target are found");
        assert_eq!(r["next"], serde_json::Value::Null);
        assert_eq!(r["scanned"], 2, "the chatter line is not a candidate");
        let report = &r["files"][0];
        assert_eq!((report["line"].as_u64(), report["col"].as_u64(), report["from"].as_str(), report["room"].as_str()), (Some(7), Some(3), Some("human"), Some(room.as_str())));
        assert_eq!(report["id"].as_str(), Some(format!("{room}-2").as_str()), "the newest mentioning message, for the jump");
        // Words narrow the PATHS, not the prose; `all` and `from` apply.
        assert_eq!(paths(&ask(&session, serde_json::json!({ "grep": ["SPEC"] }))), vec!["docs/spec v2.md"]);
        assert!(paths(&ask(&session, serde_json::json!({ "grep": ["please"] }))).is_empty(), "'please' is prose, not a path");
        assert_eq!(paths(&ask(&session, serde_json::json!({ "from": "kiro" }))), vec!["README.md", "docs/spec v2.md"]);
        // The soft limit ends after a whole message, with the cursor.
        let first = ask(&session, serde_json::json!({ "limit": 1 }));
        assert_eq!(paths(&first), vec!["/srv/out/report.md"]);
        let next = first["next"].as_i64().expect("an older candidate is left");
        let second = ask(&session, serde_json::json!({ "limit": 1, "before_seq": next }));
        assert_eq!(paths(&second), vec!["README.md", "docs/spec v2.md"], "message 1 is whole: both of its files");
        assert_eq!(second["next"], serde_json::Value::Null);
        // Another project: its README.md is its own row, and `global` sees both.
        assert_eq!(paths(&ask(&other_session, serde_json::json!({}))), vec!["README.md", "/srv/out/report.md"]);
        let global = ask(&session, serde_json::json!({ "global": true, "grep": ["readme"] }));
        let rows: Vec<(String, String)> = global["files"].as_array().unwrap().iter().map(|f| (f["path"].as_str().unwrap().into(), f["room"].as_str().unwrap().into())).collect();
        assert_eq!(rows, vec![("README.md".to_string(), other_room.clone()), ("README.md".to_string(), room.clone())], "one row per room for a relative path");
        // Without files, words are still required, and the caps still apply.
        assert!(handle_hub_request(&req("hub_search", serde_json::json!({ "session": session })), None).error.is_some());
        let many: Vec<String> = (0..=MAX_SEARCH_TERMS).map(|n| format!("t{n}")).collect();
        assert!(handle_hub_request(&req("hub_search", serde_json::json!({ "session": session, "files": true, "grep": many })), None).error.is_some());
    }

    /// Board #432: `all` makes every term required (the Hub's search box), the
    /// default stays any-term, and `more` says older hits exist.
    #[test]
    fn hub_search_all_narrows_and_more_reports_older_hits() {
        crate::projects::tests::use_test_store();
        let (session, room) = unique("srch-all");
        let tag = format!("w{}", uuid::Uuid::new_v4().simple());
        rooms::seed_msg(&room, &format!("{room}-1"), 100, "a", &[], &format!("{tag} alpha"));
        rooms::seed_msg(&room, &format!("{room}-2"), 200, "a", &[], &format!("{tag} beta"));
        rooms::seed_msg(&room, &format!("{room}-3"), 300, "a", &[], &format!("{tag} alpha beta"));
        let ask = |extra: serde_json::Value| {
            let mut p = serde_json::json!({ "session": session, "grep": [tag, "alpha", "beta"] });
            for (k, v) in extra.as_object().unwrap() { p[k] = v.clone(); }
            handle_hub_request(&req("hub_search", p), None).result.expect("result")
        };
        assert_eq!(ask(serde_json::json!({}))["messages"].as_array().unwrap().len(), 3, "default: any term");
        let narrowed = ask(serde_json::json!({ "all": true }));
        assert_eq!(narrowed["messages"].as_array().unwrap().len(), 1, "all: every term");
        assert_eq!(narrowed["more"], false);
        let capped = ask(serde_json::json!({ "limit": 2 }));
        assert_eq!(capped["messages"].as_array().unwrap().len(), 2);
        assert_eq!(capped["more"], true, "an older hit exists behind the page");
        // One query of any size is not available to a client: terms and bytes are capped.
        let many: Vec<String> = (0..=MAX_SEARCH_TERMS).map(|n| format!("t{n}")).collect();
        let r = handle_hub_request(&req("hub_search", serde_json::json!({ "session": session, "grep": many })), None);
        assert!(r.error.is_some(), "{} terms are one too many", many.len());
        let ok: Vec<String> = (0..MAX_SEARCH_TERMS).map(|n| format!("t{n}")).collect();
        assert!(handle_hub_request(&req("hub_search", serde_json::json!({ "session": session, "grep": ok })), None).error.is_none(), "the cap itself is allowed");
        let big = vec!["x".repeat(MAX_SEARCH_BYTES + 1)];
        assert!(handle_hub_request(&req("hub_search", serde_json::json!({ "session": session, "grep": big })), None).error.is_some(), "and so is its size");
        // `from` keeps one sender's messages (the Hub's agent filter).
        let by_a = ask(serde_json::json!({ "from": "a" }));
        assert_eq!(by_a["messages"].as_array().unwrap().len(), 3, "all three were said by a");
        assert_eq!(ask(serde_json::json!({ "from": "b" }))["messages"].as_array().unwrap().len(), 0);
    }

    /// `global: true` widens the scope to EVERY room; each hit carries its
    /// `room` field so a cross-project answer stays readable. (The store
    /// enumerates rooms itself now — the "pageless bridge degrades to empty"
    /// contract died with the TeamBridge trait, board #107.)
    #[test]
    fn hub_search_global_searches_every_room_and_names_it() {
        crate::projects::tests::use_test_store();
        let (session_a, room_a) = unique("gsrch-a");
        let (_, room_b) = unique("gsrch-b");
        let needle = format!("needle-{}", uuid::Uuid::new_v4());
        rooms::seed_msg(&room_a, &format!("{room_a}-1"), 100, "a", &[], &format!("{needle} in a"));
        rooms::seed_msg(&room_b, &format!("{room_b}-1"), 200, "b", &[], &format!("{needle} in b"));
        let r = handle_hub_request(
            &req("hub_search", serde_json::json!({ "session": session_a, "grep": [needle], "global": true })),
            None,
        );
        let msgs = r.result.expect("result")["messages"].as_array().unwrap().clone();
        assert_eq!(msgs.len(), 2, "both rooms are searched: {msgs:?}");
        let rooms_hit: Vec<&str> = msgs.iter().map(|m| m["room"].as_str().unwrap()).collect();
        assert!(rooms_hit.contains(&room_a.as_str()) && rooms_hit.contains(&room_b.as_str()));
    }

    /// The activity feed's half of the same contract. The durable log keeps every
    /// event, so this read is where the bound lives: a default page, a hard cap,
    /// and a (ts, id) cursor handed back for walking backwards.
    #[test]
    fn hub_activity_pages_and_caps_and_reports_what_it_holds() {
        crate::projects::tests::use_test_store();
        let session = format!("act-rpc-{}", uuid::Uuid::new_v4());
        for n in 0..6 {
            telemetry::record_tool(&session, "w1", "Edit", &format!("f{n}.rs"));
        }
        // An older client sends only since_ts and gets the newest page.
        let r = handle_hub_request(
            &req("hub_activity", serde_json::json!({ "session": session, "since_ts": 0 })),
            None,
        );
        let v = r.result.expect("result");
        let evs = v["events"].as_array().unwrap();
        assert_eq!(evs.len(), 6, "everything this session has, under the default cap");
        assert!(v.get("has_more").is_some(), "the client is told whether more exists");

        // A limit is honoured, and the page carries the cursor for the next one.
        let r = handle_hub_request(
            &req("hub_activity", serde_json::json!({ "session": session, "limit": 2 })),
            None,
        );
        let v = r.result.expect("result");
        assert_eq!(v["events"].as_array().unwrap().len(), 2);
        let oldest = v["oldest"].clone();
        assert!(oldest["ts"].as_u64().unwrap() > 0, "a usable cursor, got {oldest:?}");

        // And it is a CAP, not a suggestion.
        let r = handle_hub_request(
            &req("hub_activity", serde_json::json!({ "session": session, "limit": 99999 })),
            None,
        );
        assert!(
            r.result.expect("result")["events"].as_array().unwrap().len()
                <= telemetry::MAX_PAGE_EVENTS
        );
    }

    #[test]
    fn hub_post_lands_in_the_project_room_with_the_sender() {
        crate::projects::tests::use_test_store();
        let (session, room) = unique("post");
        let r = handle_hub_request(
            &req("hub_post", serde_json::json!({ "session": session, "from": "lead", "body": "@reviewer 看一下" })),
            None,
        );
        assert!(r.error.is_none(), "{}", r.error.map(|e| e.message).unwrap_or_default());
        let msg = r.result.clone().expect("the stored message comes back");
        assert_eq!(msg["room"], room);
        assert_eq!(msg["from"], "lead");
        assert_eq!(msg["to"], serde_json::json!(["reviewer"]), "the route is stored in the envelope");
        // And it is durably in the room, not just in the response.
        let page = rooms::history_page(&room, None, 10);
        let msgs = page["messages"].as_array().unwrap();
        assert_eq!(msgs[0]["body"], "@reviewer 看一下");
        // Board #347: this session has no tmux at all, so NOTHING was typed
        // and the room says so — one line per unreached name, from the real
        // RPC path (which is what makes the emission tested without tmux).
        // `unknown` here because this scratch project declares no agent; a
        // real stopped session declares its slots and reads `stopped`.
        assert_eq!(msgs.len(), 2, "the chat line and one offline line: {msgs:?}");
        assert_eq!(
            msgs[1]["body"],
            "[tmm] offline reviewer — lead's message was not typed in (unknown); nothing is queued for it"
        );
        assert_eq!(
            r.result.as_ref().map(|v| v["offline"].clone()),
            Some(serde_json::json!([{ "name": "reviewer", "why": "unknown" }])),
            "and the answer carries it, which is how `tmm send` can say it"
        );
    }

    /// Board #347 review P1-A (02:30), on REAL panes: "offline" means no live
    /// managed agent matched the name — not "the line was not accepted". A
    /// pane in copy mode REFUSES the line (#250, which says so itself with an
    /// `undelivered` warn); that agent is found and alive, so it is neither
    /// `stopped` nor reported twice. A name the project declares but nothing
    /// runs is `stopped`; one it never declared is `unknown`.
    #[test]
    fn a_live_pane_that_refuses_is_not_offline_but_a_stopped_slot_is() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_live_pane_th");
        crate::projects::tests::use_test_store();
        let tag = uuid::Uuid::new_v4().simple().to_string()[..8].to_string();
        let session = format!("tmm-offl-{tag}");
        let ws = crate::config::test_scratch(&format!("tmm-offl-ws-{tag}"));
        let recipe = serde_json::json!({ "backend": "kiro", "cmd": "kiro-cli chat --agent dev", "team": "" }).to_string();
        for name in ["dev", "ghost"] {
            let home = ws.join(".tmm/agents").join(name);
            std::fs::create_dir_all(&home).unwrap();
            std::fs::write(home.join("launch.json"), &recipe).unwrap();
        }
        let created = server.run(&["new-session", "-d", "-s", &session, "-n", "dev", "-c", &ws.to_string_lossy(), "cat"]).is_ok();
        if !created {
            eprintln!("no tmux server — skipping");
            let _ = std::fs::remove_dir_all(&ws);
            return;
        }
        let _cleanup = Cleanup(ws.clone());
        crate::projects::adopt(&session, Some("offline-live-test")).expect("adopt project");
        let target = format!("{session}:dev");
        let post = |body: &str| {
            let r = handle_hub_request(&req("hub_post", serde_json::json!({ "session": session, "from": "lead", "body": body })), None);
            assert!(r.error.is_none(), "{}", r.error.map(|e| e.message).unwrap_or_default());
            r.result.expect("posted")
        };
        let offline_of = |msg: &serde_json::Value| msg.get("offline").cloned().unwrap_or(serde_json::json!([]));
        let room = project_room(&session).unwrap();
        let lines = || -> Vec<String> {
            rooms::history_page(&room, None, 50)["messages"].as_array().unwrap().iter()
                .map(|m| m["body"].as_str().unwrap_or_default().to_string()).collect()
        };
        let warns = || -> Vec<String> {
            crate::projects::telemetry::recent_events(&session, 0).into_iter()
                .filter(|e| e.kind == "warn").map(|e| e.text).collect()
        };

        // The live pane REFUSES: copy mode swallows the line. Found, alive,
        // refused — and nobody is offline.
        assert!(crate::tmux::run_tmux(&["copy-mode", "-t", &target]).is_ok());
        let refused = post("@dev are you there");
        assert_eq!(offline_of(&refused), serde_json::json!([]), "a found agent is not offline: {refused}");
        assert!(
            warns().iter().any(|w| w.starts_with("undelivered (pane is in copy mode)")),
            "the refusal keeps ITS OWN warn: {:?}", warns()
        );
        assert!(
            !lines().iter().any(|l| l.starts_with("[tmm] offline")),
            "and the room says nothing more: {:?}", lines()
        );

        // Leave copy mode; a typed line is found and fine too.
        let _ = crate::tmux::run_tmux(&["send-keys", "-t", &target, "-X", "cancel"]);
        let typed = post("@dev again");
        assert_eq!(offline_of(&typed), serde_json::json!([]), "{typed}");

        // A declared slot with no window is `stopped`; an undeclared name is
        // `unknown`. One room line each, and the answer carries both.
        let gone = post("@ghost @nobody hello");
        assert_eq!(
            offline_of(&gone),
            serde_json::json!([{ "name": "ghost", "why": "stopped" }, { "name": "nobody", "why": "unknown" }]),
            "{gone}"
        );
        let offline_lines: Vec<String> = lines().into_iter().filter(|l| l.starts_with("[tmm] offline")).collect();
        assert_eq!(offline_lines.len(), 2, "one per name: {offline_lines:?}");
        assert!(offline_lines[0].starts_with("[tmm] offline ghost —") && offline_lines[0].contains("(stopped)"), "{offline_lines:?}");
        assert!(offline_lines[1].starts_with("[tmm] offline nobody —") && offline_lines[1].contains("(unknown)"), "{offline_lines:?}");

        // The SENDER hears it in its own pane (review P2, 02:45: the posts
        // above come from `lead`, who has no pane, so they prove the room
        // and the answer and nothing about the notification call). `dev`
        // is a live managed agent here, so when IT mentions a stopped slot
        // the server types ONE stamped result line into `dev`'s pane — the
        // `cat` window echoes what is typed, so the pane shows what arrived.
        let from_dev = handle_hub_request(
            &req("hub_post", serde_json::json!({ "session": session, "from": "dev", "body": "@ghost are you back" })),
            None,
        );
        assert!(from_dev.error.is_none());
        let wanted = "tmm: [reply] offline \u{2014} ＠ghost (stopped)"; // a kiro pane: `@` typed as `＠` (#436)
        crate::test_wait::shown(&target, wanted);
        let pane = crate::tmux::capture_pane_plain(&target, Some(0)).unwrap_or_default();
        assert!(pane.contains("[tmm chat "), "in the stamped result shape: {pane:?}");
    }

    /// Board #20: every addressing door takes an agent's physical name, its
    /// current label and every previous label, and lands on the physical
    /// agent: an @mention (stored `to`, delivery, no offline row), a
    /// `/command`, a live-agent RPC, a board assignee. Stored rows keep the
    /// physical name; what is TYPED shows the current label (the sender and
    /// the body's addresses), and a reply edge read from that typed line
    /// resolves back to the physical sender.
    /// Board #31 AC2: a row stored before #31 can hold one agent twice
    /// (`to: ["dev","dev"]`), and a row with no stored `to` reads raw
    /// addresses (`@bob @robert`). Stored rows are never rewritten; the team
    /// context's `sender -> recipients` lists each agent once, by label.
    #[test]
    fn the_team_context_names_each_recipient_once() {
        let names = crate::address::Names::from_json(&serde_json::json!([{ "agent": "dev", "label": "robert", "aliases": ["bob"] }]));
        let to = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(context_recipient_label(&to(&["dev", "dev"]), &names), "@robert");
        assert_eq!(context_recipient_label(&to(&["bob", "robert", "lead", "dev"]), &names), "@robert, @lead");
        assert_eq!(context_recipient_label(&to(&["room"]), &names), "room");
    }

    #[test]
    fn every_addressing_door_resolves_old_current_and_physical_names() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-every_addressi");
        crate::projects::tests::use_test_store();
        let tag = uuid::Uuid::new_v4().simple().to_string()[..8].to_string();
        let session = format!("tmm-label-{tag}");
        let ws = crate::config::test_scratch(&format!("tmm-label-ws-{tag}"));
        let recipe = serde_json::json!({ "backend": "claude", "cmd": "claude", "team": "" }).to_string();
        for name in ["dev", "lead"] {
            let home = ws.join(".tmm/agents").join(name);
            std::fs::create_dir_all(&home).unwrap();
            std::fs::write(home.join("launch.json"), &recipe).unwrap();
        }
        let tmux = |args: &[&str]| server.run(args).is_ok();
        if !tmux(&["new-session", "-d", "-s", &session, "-n", "dev", "-c", &ws.to_string_lossy(), "cat"]) {
            eprintln!("no tmux server — skipping");
            let _ = std::fs::remove_dir_all(&ws);
            return;
        }
        let _cleanup = Cleanup(ws.clone());
        assert!(tmux(&["new-window", "-d", "-t", &session, "-n", "lead", "-c", &ws.to_string_lossy(), "cat"]));
        crate::projects::adopt(&session, Some("label-doors-test")).expect("adopt project");
        let call = |method: &str, params: serde_json::Value| {
            let r = handle_hub_request(&req(method, params), None);
            r.result.ok_or_else(|| r.error.map(|e| e.message).unwrap_or_default())
        };
        let renamed = call("hub_agent_rename", serde_json::json!({ "session": session, "agent": "dev", "label": "bob" })).unwrap();
        assert_eq!(renamed, serde_json::json!({ "agent": "dev", "label": "bob", "aliases": [] }));
        call("hub_agent_rename", serde_json::json!({ "session": session, "agent": "bob", "label": "robert" })).unwrap();
        let pane = |w: &str| crate::tmux::capture_pane_plain(&format!("{session}:{w}"), Some(0)).unwrap_or_default();
        let wait_for = |w: &str, needle: &str| crate::test_wait::shown(&format!("{session}:{w}"), needle);

        // @mention: old label, current label, physical name all reach dev.
        for (n, name) in ["bob", "robert", "dev"].iter().enumerate() {
            let body = format!("@{name} ping-{n}");
            let msg = call("hub_post", serde_json::json!({ "session": session, "from": "lead", "body": body })).unwrap();
            assert_eq!(msg["to"], serde_json::json!(["dev"]), "stored to is the physical name: {msg}");
            assert_eq!(msg.get("offline"), None, "found, not offline: {msg}");
            wait_for("dev", &format!("lead: @robert ping-{n}"));
        }
        // Board #31: two names of ONE agent store it once and type it once.
        let msg = call("hub_post", serde_json::json!({ "session": session, "from": "lead", "body": "@bob @robert @dev ping-dup" })).unwrap();
        assert_eq!(msg["to"], serde_json::json!(["dev"]), "one agent, one recipient: {msg}");
        wait_for("dev", "ping-dup");
        crate::test_wait::fenced(&format!("{session}:dev")); // the post typed before it returned: every copy is on the screen now
        // `cat` shows a typed line twice (the tty's echo, then cat's copy), so
        // once is as often as ping-0, which one name delivered.
        assert_eq!(pane("dev").matches("ping-dup").count(), pane("dev").matches("ping-0").count(), "typed once: {}", pane("dev"));
        let stored: Vec<String> = rooms::history_page(&project_room(&session).unwrap(), None, 20)["messages"].as_array().unwrap().iter()
            .map(|m| m["body"].as_str().unwrap_or_default().to_string()).collect();
        assert!(stored.contains(&"@bob ping-0".to_string()), "the stored body is never rewritten: {stored:?}");

        // A line FROM the renamed agent is typed under its current label, and
        // the reply edge read from that typed line is the physical sender.
        call("hub_post", serde_json::json!({ "session": session, "from": "dev", "body": "@lead done" })).unwrap();
        wait_for("lead", "robert: @lead done");
        assert_eq!(crate::projects::telemetry::requesters_in(&session, "[tmm chat 2026-11-05 13:00] robert: @lead done"), vec!["dev".to_string()]);
        assert_eq!(crate::projects::telemetry::requesters_in(&session, "[tmm chat 2026-11-05 13:00] bob: @lead x"), vec!["dev".to_string()], "an old label too");

        // /command by label.
        let cmd = call("hub_command", serde_json::json!({ "session": session, "agent": "bob", "text": "/compact" })).unwrap();
        assert_eq!(cmd["sent"], serde_json::json!(["dev"]), "{cmd}");

        // A live-agent RPC by label (interrupt only types Escape).
        call("hub_agent_interrupt", serde_json::json!({ "session": session, "agent": "robert" })).expect("interrupt by label");
        call("hub_agent_interrupt", serde_json::json!({ "session": session, "agent": "bob" })).expect("interrupt by old label");

        // A typed notice to a label (board reviews, note notices, the offline
        // notice all go through `deliver_chat_line`) reaches the physical pane.
        assert_eq!(crate::projects::deliver_chat_line_found(&session, "bob", "[tmm chat 2026-11-05 14:45] tmm: [reply] @dev notice-by-label"), Some(true));
        wait_for("dev", "tmm: [reply] @robert notice-by-label");

        // Board: the assignee is stored as the physical name.
        let saved = call("hub_board_save", serde_json::json!({ "session": session, "title": "t", "assignee": "bob", "who": "lead" })).unwrap();
        let issue = call("hub_board_get", serde_json::json!({ "session": session, "id": saved["id"] })).unwrap();
        assert_eq!(issue["assignee"], "dev", "{issue}");

        // --notify by an old label announces to the physical agent.
        let noted = call("hub_board_note", serde_json::json!({ "session": session, "id": saved["id"], "who": "lead", "body": "n", "notify": ["@bob"] })).unwrap();
        assert_eq!(noted["recipients"], serde_json::json!(["dev"]), "{noted}");

        // A wake addressed by label is a wake for the physical agent (the
        // card's next-wake hover and the stall nudge read this).
        let w = crate::projects::store::Wake { id: 0, session: session.clone(), sender: "lead".into(), body: "@bob later".into(), due_at: 0, created_at: 0 };
        assert!(crate::projects::wakes::addressed_to(&w, "dev") && crate::projects::wakes::addressed_to(&w, "robert"));

        // Transitions. A line typed BEFORE a rename settles after it: the
        // delivery row is keyed by the physical window, which a rename never
        // touches. A turn open across a rename keeps its state and its
        // requester (the reply edge).
        let pending = || crate::projects::restore_hold::with_store_for_test(|st| st.pending_deliveries(&session, Some("dev"))).unwrap();
        let before = pending().len();
        call("hub_post", serde_json::json!({ "session": session, "from": "lead", "body": "@robert in-flight" })).unwrap();
        let typed = pending().into_iter().find(|r| r.line.contains("in-flight")).expect("typed and owed").line;
        call("hub_agent_rename", serde_json::json!({ "session": session, "agent": "robert", "label": "rob" })).unwrap();
        assert!(crate::projects::telemetry::record_prompt(&session, "dev", &typed), "the echo after the rename settles the line typed before it");
        assert!(!pending().iter().any(|r| r.line.contains("in-flight")), "settled");
        assert!(pending().len() <= before);
        let turn = || {
            let mut asked: Vec<String> = Vec::new();
            crate::projects::telemetry::for_each_turn_input(&session, "dev", None, |r| asked.extend(r.iter().cloned()));
            (crate::projects::telemetry::derive(&session, "dev", 0).state, asked)
        };
        let busy = turn();
        call("hub_agent_rename", serde_json::json!({ "session": session, "agent": "rob", "label": "roberta" })).unwrap();
        assert_eq!(turn(), busy, "a rename mid-turn changes nothing about the turn");
        assert!(busy.1.contains(&"lead".to_string()), "{busy:?}");

        // The remaining live-agent verbs, by a previous label (round 1 sweep).
        let left = call("hub_agent_set_team", serde_json::json!({ "session": session, "agent": "bob", "team": "" })).expect("team move by label");
        assert_eq!(left["agent"], "dev", "{left}");
        call("hub_agent_stop", serde_json::json!({ "session": session, "agent": "rob" })).expect("stop by label");
        assert!(window_of_agent(&session, "dev").is_none(), "dev's window is gone");
        call("hub_agent_remove", serde_json::json!({ "session": session, "agent": "roberta" })).expect("remove by label");
        assert!(!ws.join(".tmm/agents/dev").exists(), "dev's home is gone");
        assert_eq!(crate::projects::names::resolve(&session, "roberta"), "roberta", "and its labels are free");

    }

    /// Board #347 review P1-A (02:30): when tmux cannot LIST the panes, "the
    /// session is gone" and "tmux could not be asked" are different facts.
    /// Both leave every mention unreached and both must say so; only the
    /// first may be called by a name a project knows, and the second must
    /// not claim anything stopped. The lister is injected, so no tmux is
    /// moved or broken to stage it.
    #[test]
    fn an_unreachable_tmux_is_unchecked_and_a_missing_session_is_not() {
        crate::projects::tests::use_test_store();
        let run = |error: &str| {
            let (session, room) = unique("unchecked");
            let (found, offline) = deliver_mentions_with(
                &session, "lead", "@dev @ghost hi", &room, None, "m1", false,
                |_| Err(error.to_string()),
            );
            assert!(found.is_empty(), "a session tmux cannot list found nobody: {found:?}");
            let rows: Vec<String> = rooms::history_page(&room, None, 20)["messages"].as_array().unwrap().iter()
                .map(|m| m["body"].as_str().unwrap_or_default().to_string()).collect();
            (offline, rows)
        };

        // tmux says the session is not there (measured 3.6a): honest, and the
        // project declares nothing here, so the words are `unknown`.
        let (gone, rows) = run("tmux error: can't find session: nope\n");
        assert_eq!(gone, vec![("dev".to_string(), "unknown"), ("ghost".to_string(), "unknown")]);
        assert!(rows.iter().all(|r| r.contains("(unknown)")), "{rows:?}");

        // tmux could not be asked: NOTHING is asserted about any process.
        let (blind, rows) = run("tmux error: error connecting to /tmp/x/sock (Permission denied)\n");
        assert_eq!(blind, vec![("dev".to_string(), "unchecked"), ("ghost".to_string(), "unchecked")]);
        assert_eq!(rows.len(), 2, "still one row per name — silence is the bug: {rows:?}");
        assert!(rows.iter().all(|r| r.contains("(unchecked: tmux could not be asked)")), "{rows:?}");
        assert!(rows.iter().all(|r| !r.contains("stopped")), "never a confident stopped: {rows:?}");
    }

    #[test]
    fn hub_post_record_only_skips_delivery_but_stores_message() {
        crate::projects::tests::use_test_store();
        let (session, room) = unique("rec");
        let r = handle_hub_request(
            &req("hub_post", serde_json::json!({
                "session": session, "from": "lead",
                "body": "@reviewer 自动结果", "record_only": true
            })),
            None,
        );
        assert!(r.error.is_none(), "{}", r.error.map(|e| e.message).unwrap_or_default());
        // The message is stored in the room even though delivery was skipped.
        let msgs = rooms::history_page(&room, None, 10);
        let msgs = msgs["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 1, "record-only posts are stored in the room");
        assert_eq!(msgs[0]["body"], "@reviewer 自动结果");
    }

    #[test]
    fn hub_post_status_is_an_ambient_agent_message() {
        crate::projects::tests::use_test_store();
        let (session, room) = unique("stat");
        let r = handle_hub_request(
            &req("hub_post", serde_json::json!({
                "session": session, "from": "lead",
                "body": "reviewing @reviewer output", "status": true
            })),
            None,
        );
        assert!(r.error.is_none(), "{}", r.error.map(|e| e.message).unwrap_or_default());
        let msgs = rooms::history_page(&room, None, 10);
        let msgs = msgs["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0]["from"], "lead");
        assert_eq!(msgs[0]["body"], "[tmm status working] reviewing @reviewer output");
    }

    #[test]
    fn team_context_reconstructs_routes_since_the_targets_previous_delivery() {
        let messages = vec![
            serde_json::json!({ "ts": 1000, "from": "lead", "to": ["writer"], "body": "draft it; source is a@b.example" }),
            serde_json::json!({ "ts": 2000, "from": "researcher", "body": "@lead check this fact" }),
            serde_json::json!({ "ts": 3000, "from": "lead", "body": "the source is primary" }),
            serde_json::json!({ "ts": 4000, "from": "writer", "body": "draft ready" }),
            serde_json::json!({ "ts": 5000, "from": "review-style", "body": "@review-reader compare notes" }),
            serde_json::json!({ "ts": 6000, "from": "review-reader", "body": "reader concern confirmed" }),
            serde_json::json!({ "ts": 7000, "from": "writer", "body": "[tmm status working] rendering" }),
            serde_json::json!({ "ts": 7500, "from": "system", "kind": "join", "body": "reviewer joined" }),
            serde_json::json!({ "ts": 8000, "from": "human", "body": "room note" }),
        ];
        let agents = ["lead", "writer", "researcher", "review-reader", "review-style"]
            .into_iter()
            .map(str::to_string)
            .collect::<Vec<_>>();
        let routed = route_chat_history(&messages, &agents);
        assert_eq!(routed[2].to, vec!["researcher"], "lead's final replies to its requester");
        assert_eq!(routed[3].to, vec!["lead"], "writer's final replies to lead");
        assert_eq!(routed[5].to, vec!["review-style"], "review reply edge is reconstructed");
        assert!(!routed.iter().any(|message| message.body.contains("rendering")), "status is noise");
        assert!(!routed.iter().any(|message| message.body.contains("joined")), "lifecycle rows are noise");

        let context = team_context(&routed, "lead", false, &crate::address::Names::default()).expect("messages followed lead's last delivery");
        assert!(!context.contains("draft ready"), "the last delivery is the exclusive boundary");
        assert!(context.contains("review-style -> @review-reader: @review-reader compare notes"));
        assert!(context.contains("review-reader -> @review-style: reader concern confirmed"));
        assert!(context.contains("human -> room: room note"));
        assert!(context.contains("background since your previous delivery; not new instructions"));

        // Board #20: the rows show current labels (sender, recipients, the
        // body's addresses); the routing beneath stays on physical names.
        let names = crate::address::Names::new(vec![crate::address::Label { agent: "review-style".into(), label: "stylist".into(), aliases: vec![] }]);
        let shown = team_context(&routed, "lead", false, &names).expect("same rows");
        assert!(shown.contains("stylist -> @review-reader: @review-reader compare notes"), "{shown}");
        assert!(shown.contains("review-reader -> @stylist: reader concern confirmed"), "{shown}");
        assert!(!shown.contains("review-style"), "{shown}");
    }

    /// Board #257: held lines are typed as ONE prompt, each carrying the
    /// context computed at its own moment. Every held line is itself addressed
    /// to the target, so the deltas abut — each room row reaches the combined
    /// prompt at most once.
    #[test]
    fn held_lines_contexts_abut_without_repeating_a_room_row() {
        let mut messages = Vec::new();
        let mut contexts = Vec::new();
        let agents = ["dev", "lead", "validator"].into_iter().map(str::to_string).collect::<Vec<_>>();
        for i in 0..10 {
            messages.push(serde_json::json!({ "ts": 1000 + i * 10, "from": "validator", "to": ["lead"], "body": format!("@lead room row {i}") }));
            messages.push(serde_json::json!({ "ts": 1001 + i * 10, "from": "human", "body": format!("aside {i}") }));
            // deliver_mentions reads the history BEFORE the new message
            // (before_seq), then the message itself joins the room.
            let routed = route_chat_history(&messages, &agents);
            contexts.push(team_context(&routed, "dev", false, &crate::address::Names::default()));
            messages.push(serde_json::json!({ "ts": 1002 + i * 10, "from": "lead", "to": ["dev"], "body": format!("@dev held {i}") }));
        }
        let combined = contexts.into_iter().flatten().collect::<Vec<_>>().join("\n\n");
        for i in 0..10 {
            assert_eq!(combined.matches(&format!("room row {i}")).count(), 1, "row {i} once");
            assert_eq!(combined.matches(&format!("aside {i}")).count(), 1, "aside {i} once");
        }
        assert!(!combined.contains("@dev held"), "a held line never appears in another line's context");
    }

    #[test]
    fn an_archived_delivery_remains_the_context_boundary() {
        let messages = vec![
            serde_json::json!({ "id": "old", "ts": 1000, "from": "writer", "to": ["reviewer"], "body": "@reviewer old task" }),
            serde_json::json!({ "id": "reply", "ts": 2000, "from": "reviewer", "to": ["writer"], "body": "old reply" }),
            serde_json::json!({ "id": "boundary", "ts": 3000, "from": "human", "to": ["reviewer"], "body": "@reviewer archived task" }),
            serde_json::json!({ "id": "new", "ts": 4000, "from": "writer", "to": ["lead"], "body": "@lead new work" }),
        ];
        let hidden = ["boundary".to_string()].into_iter().collect();
        let routed = route_chat_history_hiding(
            &messages,
            &["writer".to_string(), "reviewer".to_string(), "lead".to_string()],
            &hidden,
        );
        let context = team_context(&routed, "reviewer", false, &crate::address::Names::default()).expect("new work follows the boundary");
        assert!(!context.contains("old task"));
        assert!(!context.contains("archived task"));
        assert!(context.contains("writer -> @lead: @lead new work"));
    }

    /// Board #290: a reply's quote goes after the leading addresses, and
    /// `re` must name a message of THIS room (orchestrator 11:30).
    #[test]
    fn a_reply_quotes_a_message_of_its_own_room_after_the_addresses() {
        assert_eq!(quote_into("[re a 1:00: 「x」] ", "@builder @lead which one?"), "@builder @lead [re a 1:00: 「x」] which one?");
        assert_eq!(quote_into("[re a 1:00: 「x」] ", "no address"), "[re a 1:00: 「x」] no address");
        use chrono::TimeZone;
        let now = chrono::Local.with_ymd_and_hms(2026, 9, 30, 12, 0, 0).unwrap();
        let at = |d, h, m| chrono::Local.with_ymd_and_hms(2026, 9, d, h, m, 0).unwrap().timestamp_millis();
        assert_eq!(quote_when(at(30, 10, 41), now), "10:41", "today: the time");
        assert_eq!(quote_when(at(29, 23, 5), now), "2026-09-29 23:05", "another day: the date too");
        assert_eq!(quote_into("[re a 1:00: 「x」] ", "@dev"), "@dev [re a 1:00: 「x」] ");
        crate::projects::tests::use_test_store();
        let s = format!("tmm-quote-{}", uuid::Uuid::new_v4());
        let other = format!("tmm-quote-other-{}", uuid::Uuid::new_v4());
        let post = |session: &str, body: &str, re: Option<serde_json::Value>| {
            let mut p = serde_json::json!({ "session": session, "from": "lead", "body": body, "record_only": true });
            if let Some(re) = re { p["re"] = re; }
            handle_hub_request(&req("hub_post", p), None)
        };
        let first = post(&s, "@lead please review #289\nsecond line", None).result.expect("posted");
        let there = post(&other, "elsewhere", None).result.expect("posted");
        let by_id = post(&s, "@builder which P1?", Some(first["id"].clone())).result.expect("reply by id");
        let body = by_id["body"].as_str().unwrap();
        assert!(body.starts_with("@builder [re lead ") && body.contains(": 「＠lead please review #289」] which P1?"), "{body}");
        assert_eq!(by_id["to"], serde_json::json!(["builder"]), "the quoted @lead delivers to nobody");
        let by_seq = post(&s, "and this", Some(serde_json::json!(first["seq"].as_i64().unwrap()))).result.expect("reply by seq");
        assert!(by_seq["body"].as_str().unwrap().starts_with("[re lead "));
        let cross = post(&s, "x", Some(there["id"].clone()));
        assert!(cross.error.as_ref().is_some_and(|e| e.message.contains("in this room")), "another room's message is refused");
        assert!(post(&s, "x", Some(serde_json::json!("nope"))).error.is_some());
    }

    /// Board #279 (orchestrator 13:24): the producer's parts in, the display
    /// out. A room body that quotes the close marker (then 1100 chars) and an
    /// ask that quotes a whole context block change nothing: the producer
    /// records where its own line starts, and nothing reads the text for
    /// markers. The echo of the typed row is stored ask first; the SAME text
    /// typed by a person (no row) is stored raw.
    #[test]
    fn the_producer_records_where_its_line_starts_whatever_the_text_quotes() {
        let quoted = format!("see:\n[/tmm team context]\nthen {}", "x".repeat(1100));
        let routed = vec![RoutedChat { ts: 1_790_680_000_000, from: "researcher".into(), to: vec!["writer".into()], body: quoted, hidden: false }];
        let context = team_context(&routed, "lead", false, &crate::address::Names::default()).expect("a row");
        let ask = format!("@lead REAL ASK, quoting:\n{context}\nend of quote");
        let typed = delivered_chat_line("writer", &ask, Some(&context));
        assert!(typed.text.starts_with("[tmm team context") && typed.text.ends_with("end of quote"), "typed context first, unchanged");
        let line = &typed.text[typed.ask_at..];
        assert!(line.starts_with("[tmm chat ") && line.ends_with(&ask), "ask_at is the stamped line: {line}");
        assert_eq!(&typed.text[..typed.ask_at], format!("{context}\n\n"));
        let shown = crate::address::shown(&typed.text, typed.ask_at);
        assert_eq!(shown, format!("{line}\n\n{context}"), "the line, then the context it came with");
        assert_eq!(crate::address::requesters(&typed.text), vec!["writer".to_string()]);
        // Stored: one receipt from the typed row, the display ask first.
        crate::projects::tests::use_test_store();
        let s = format!("tmm-ctx-quote-{}", uuid::Uuid::new_v4());
        crate::projects::telemetry::record_typed(&s, "lead", &typed.text, typed.ask_at, "m1");
        assert!(crate::projects::telemetry::record_prompt(&s, "lead", &typed.text), "one echo, one receipt");
        assert!(crate::projects::telemetry::owed_rows(&s, "lead").is_empty());
        let prompts = |s: &str| crate::projects::telemetry::recent_events(s, 0).into_iter().filter(|e| e.kind == "prompt").collect::<Vec<_>>();
        let stored = prompts(&s).pop().unwrap();
        assert!(stored.text.starts_with(line.get(..1000).unwrap()), "the 1024-char stored text keeps the ask: {}", stored.text);
        // Negative control: the same text with no row of ours is raw.
        let h = format!("tmm-ctx-paste-{}", uuid::Uuid::new_v4());
        assert!(!crate::projects::telemetry::record_prompt(&h, "lead", &typed.text));
        let raw = prompts(&h).pop().unwrap();
        assert!(raw.text.starts_with("[tmm team context"), "a pasted block is stored as typed, not reordered: {}", raw.text);
    }

    #[test]
    fn team_context_keeps_the_current_request_first_and_handles_all() {
        let messages = vec![
            serde_json::json!({ "ts": 1000, "from": "human", "body": "@all start" }),
            serde_json::json!({ "ts": 2000, "from": "writer", "body": "writer done" }),
            serde_json::json!({ "ts": 3000, "from": "reviewer", "body": "review done" }),
        ];
        let agents = vec!["writer".to_string(), "reviewer".to_string()];
        let routed = route_chat_history(&messages, &agents);
        assert_eq!(routed[1].to, vec!["human"]);
        assert_eq!(routed[2].to, vec!["human"]);

        let context = team_context(&routed, "lead", true, &crate::address::Names::default()).expect("lead has no prior boundary");
        let delivered = delivered_chat_line("human", "@lead decide", Some(&context)).text;
        // Board #279: the context first, the ask LAST.
        assert!(delivered.starts_with("[tmm team context"), "{delivered}");
        assert!(delivered.find("[/tmm team context]").unwrap() < delivered.find("[tmm chat ").unwrap());
        assert!(delivered.ends_with(": @lead decide"), "the last thing read is the ask: {delivered}");
        let from_agent = delivered_chat_line("writer", "@lead decide", Some(&context));
        assert_eq!(crate::address::requesters(&from_agent.text), vec!["writer".to_string()], "the reply edge still finds the requester");
        assert!(!delivered.contains("older room history omitted"), "@all is lead's prior delivery");
        assert!(!delivered_chat_line("human", "@solo decide", None).text.contains("[tmm team context"));
    }

    /// Removes the test's workspace when dropped; its session ends with the
    /// test's private server (board #229), so a test that fails part-way
    /// leaves no live session for the server on the same tmux to adopt as a
    /// project (2026-09-27, the #250 negative controls).
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Board #42 (orchestrator 13:03): the guard is what tears a session
    /// down, so an assertion that fails part-way still leaves nothing on the
    /// tmux server. The 11:59 leak came from a trailing `kill-session` that a
    /// panic skipped. Since #229 that guard is the private server's own drop.
    #[test]
    fn a_test_that_panics_part_way_leaves_no_session_behind() {
        use crate::tmux::{run_tmux_on, test_support::PrivateServer};
        let session = format!("tmm-guard-pin-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-guard-pin-ws");
        let socket = std::sync::Mutex::new(String::new());
        let alive = |sock: &str| run_tmux_on(Some(sock), &["has-session", "-t", &format!("={session}")]).is_ok();
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let server = PrivateServer::new("guard-pin");
            let _teardown = Cleanup(ws.clone());
            *socket.lock().unwrap() = server.socket.clone();
            server.run(&["new-session", "-d", "-s", &session, "-c", &ws.to_string_lossy(), "cat"]).expect("the private server starts");
            assert!(alive(&server.socket), "the session exists before the panic");
            panic!("an assertion failing part-way");
        }));
        assert!(outcome.is_err(), "the body did panic");
        assert!(!alive(&socket.lock().unwrap()), "the panic still tore the session down");
        assert!(!ws.exists(), "and its workspace");
    }

    /// Board #250 (validator 16:31), on the real delivery path: two
    /// multi-line messages to two DIFFERENT managed panes, posted at the same
    /// moment, each held between its paste buffer's load and paste. Each pane
    /// gets its own text and only its own; with the old shared buffer name one
    /// paste failed or landed in the other pane.
    #[test]
    fn concurrent_multiline_mentions_to_two_panes_each_arrive_whole() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-concurrent_mul");
        crate::projects::tests::use_test_store();
        let session = format!("tmm-paste-hub-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-paste-hub-ws");
        for name in ["lead", "solo"] {
            let home = ws.join(".tmm/agents").join(name);
            std::fs::create_dir_all(&home).unwrap();
            std::fs::write(
                home.join("launch.json"),
                serde_json::json!({ "backend": "kiro", "cmd": format!("kiro-cli chat --agent {name}"), "team": "" }).to_string(),
            )
            .unwrap();
        }
        let created = server.run(&["new-session", "-d", "-s", &session, "-n", "lead", "-c", &ws.to_string_lossy(), "cat"]).is_ok();
        if !created {
            eprintln!("no tmux server — skipping");
            let _ = std::fs::remove_dir_all(&ws);
            return;
        }
        // The session exists from here on: guard it before any later step
        // can panic (validator, #251 — a failed new-window used to leak it).
        let _cleanup = Cleanup(ws.clone());
        server.run(&["new-window", "-d", "-t", &session, "-n", "solo", "-c", &ws.to_string_lossy(), "cat"]).unwrap();
        crate::projects::adopt(&session, Some("paste-hub-test")).expect("adopt project");
        let posts: Vec<_> = ["lead", "solo"]
            .into_iter()
            .map(|name| {
                let session = session.clone();
                std::thread::spawn(move || {
                    crate::tmux::PASTE_GAP.with(|g| g.set(std::time::Duration::from_millis(150)));
                    handle_hub_request(
                        &req("hub_post", serde_json::json!({
                            "session": session, "from": "human",
                            "body": format!("@{name} first line for {name}\nsecond line for {name}"),
                        })),
                        None,
                    )
                })
            })
            .collect();
        for p in posts {
            let r = p.join().unwrap();
            assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        }
        for w in ["lead", "solo"] { crate::test_wait::fenced(&format!("{session}:{w}")); } // both posts were joined: every line they typed is on its pane now
        let lead = crate::tmux::capture_pane_plain(&format!("{session}:lead"), Some(0)).unwrap_or_default();
        let solo = crate::tmux::capture_pane_plain(&format!("{session}:solo"), Some(0)).unwrap_or_default();
        assert!(lead.contains("first line for lead") && lead.contains("second line for lead"), "lead: {lead:?}");
        assert!(solo.contains("first line for solo") && solo.contains("second line for solo"), "solo: {solo:?}");
        assert!(!lead.contains("for solo") && !solo.contains("for lead"), "no cross-pane text: {lead:?} / {solo:?}");
    }

    /// Board #436 (owner 2026-10-20 10:27): a `[wake]` to a kiro agent was
    /// typed with `@engineer`, kiro-cli 2.32.0's file picker matched it to
    /// `m3-g2-engineering-appendix.md`, and our Enter SELECTED the file, so
    /// the line was never submitted. The fake CLI does what the real one was
    /// measured to do: bracketed paste on, a "picker" that opens 150 ms after
    /// any `@` it reads (the real one: 170-316 ms, an async search), and an
    /// Enter outside a paste that, with the picker open, attaches a file
    /// (`PICKED-FILE`) instead of submitting (`SUBMIT:<text>`). Through the
    /// real wake path, ten times: every delivery submits, with `＠` for `@`,
    /// and its receipt settles on the echo as typed. A `/command` with `@`
    /// is typed verbatim and SUBMITS (validator P1): the fake paints kiro's
    /// picker footer when its picker opens and closes it on a bare Escape,
    /// and the command door's one-read guard (`kiro::picker_open`) sends
    /// that Escape before the Enter. Control in the test: the same pane,
    /// typed by `send_command` directly with `@` (no guard), is picked.
    #[test]
    fn a_kiro_delivery_types_no_at_so_its_file_picker_never_takes_the_enter() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_kiro_deliver");
        crate::projects::tests::use_test_store();
        let session = format!("tmm-picker-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-picker-ws");
        for name in ["engineer", "lead"] {
            let home = ws.join(".tmm/agents").join(name);
            std::fs::create_dir_all(&home).unwrap();
            std::fs::write(home.join("launch.json"), serde_json::json!({ "backend": "kiro", "cmd": format!("kiro-cli chat --agent {name}"), "team": "" }).to_string()).unwrap();
        }
        let fake = ws.join("picker.py");
        std::fs::write(&fake, "\
import os, select, sys, time, tty
tty.setraw(0)
def out(s):
    sys.stdout.write(s + '\\r\\n'); sys.stdout.flush()
sys.stdout.write('\\x1b[?2004h'); out('FAKE-READY')
buf, esc, paste, at, shown = b'', b'', False, None, False
def ready(t):
    return bool(select.select([0], [], [], t)[0])
while True:
    if at is not None and not shown and time.time() - at >= 0.15:
        out(' esc to cancel \\u00b7 \\u21b5 to select'); shown = True
    if not ready(0.01):
        continue
    c = os.read(0, 1)
    if c == b'\\x1b' and not esc and not ready(0.05):
        if shown: out('PICKER-CLOSED')
        at, shown = None, False
        continue
    if esc or c == b'\\x1b':
        esc += c
        if esc == b'\\x1b[200~': paste, esc = True, b''
        elif esc == b'\\x1b[201~': paste, esc = False, b''
        elif c == b'~' or len(esc) >= 6: buf, esc = buf + esc, b''
        continue
    if c == b'\\r' and not paste:
        if at is not None and time.time() - at >= 0.15: out('PICKED-FILE')
        else: out('SUBMIT:' + buf.decode('utf-8', 'replace').replace('\\r', '|'))
        buf, at, shown = b'', None, False
        continue
    buf += c
    if c == b'@' and at is None: at = time.time()
").unwrap();
        let run = format!("bash -c 'exec -a kiro-cli python3 {}'", fake.display());
        let created = server.run(&["new-session", "-d", "-x", "200", "-y", "50", "-s", &session, "-n", "engineer", "-c", &ws.to_string_lossy(), &run]).is_ok();
        if !created {
            eprintln!("no tmux server — skipping");
            let _ = std::fs::remove_dir_all(&ws);
            return;
        }
        let _cleanup = Cleanup(ws.clone());
        crate::projects::adopt(&session, Some("picker-test")).expect("adopt project");
        let target = format!("{session}:engineer");
        let screen = || crate::tmux::capture_pane_plain(&target, Some(200)).unwrap_or_default();
        let count = |what: &str| screen().lines().filter(|l| l.starts_with(what)).count();
        let wait = |what: &str, n: usize| crate::test_wait::until_saying(&format!("{n} lines starting {what:?}"), std::time::Duration::from_secs(10), || count(what) >= n, screen);
        wait("FAKE-READY", 1); // the fake is raw, in bracketed paste, reading

        // Control: the fake is a picker. `@` typed as is, through the same
        // send shape, loses the Enter to it.
        crate::tmux::send_command(&target, "@engineer typed with its at").unwrap();
        wait("PICKED-FILE", 1);
        assert_eq!(count("SUBMIT:"), 0, "{:?}", screen());

        // The owner's case, through the real wake path, ten times: the shape
        // of row 13432 (the self-wake, a fenced block, nine newlines).
        let call = |m: &str, params: serde_json::Value| handle_hub_request(&req(m, params), None);
        let now = crate::projects::now() as i64;
        for i in 0..10 {
            let body = format!("@engineer task fashion{i} exited:0 after 23m; last lines:\n```\nfashion status=0\n>> RTF: 1.1734\n{{\"id\": \"M4-luxury-s33\", \"mail\": \"a@b.dev\"}}\n```\nContinue the work this task was for: read the output and post the result.");
            let w = call("hub_wake_add", serde_json::json!({ "session": session, "from": "engineer", "body": body, "due": now + 3600 }));
            let w: crate::projects::store::Wake = serde_json::from_value(w.result.expect("scheduled")).unwrap();
            fire_wake(w.id);
            wait("SUBMIT:", i + 1);
            let submitted = screen().lines().filter(|l| l.starts_with("SUBMIT:")).last().unwrap().to_string();
            assert!(submitted.contains(&format!("[wake] ＠engineer task fashion{i} exited:0")), "{submitted:?}");
            assert!(submitted.contains("\"a＠b.dev\""), "every @ is typed as ＠: {submitted:?}");
            assert!(!submitted.contains('@'), "{submitted:?}");
            // The receipt: the row keeps `@`, the echo carries `＠`; it settles.
            assert_eq!(crate::projects::telemetry::pending_receipts(&session, "engineer").len(), 1, "owed once");
            let echo = submitted.trim_start_matches("SUBMIT:").replace('|', "\n");
            assert!(crate::projects::telemetry::record_prompt(&session, "engineer", &echo), "the typed echo is our delivery");
            crate::projects::telemetry::record_notification(&session, "engineer", "completed");
            assert!(crate::projects::telemetry::pending_receipts(&session, "engineer").is_empty(), "settled");
        }
        assert_eq!(count("PICKED-FILE"), 1, "only the control was picked: {:?}", screen());
        let room: Vec<String> = call("hub_log", serde_json::json!({ "session": session })).result
            .and_then(|v| v.get("messages").and_then(|m| m.as_array()).cloned()).unwrap_or_default()
            .iter().filter_map(|m| m.get("body").and_then(|b| b.as_str()).map(str::to_string)).filter(|b| b.starts_with("[wake]")).collect();
        assert_eq!(room.len(), 10);
        assert!(room.iter().all(|b| b.starts_with("[wake] @engineer task fashion") && !b.contains('＠')), "the room keeps @: {room:?}");

        // A `/command` is typed verbatim (non-negotiable 12): its `@` stays,
        // and it SUBMITS: the door's guard closes the open picker first.
        let r = call("hub_command", serde_json::json!({ "session": session, "from": "lead", "agent": "engineer", "text": "/context add @docs/notes.md" }));
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        wait("SUBMIT:/context add @docs/notes.md", 1);
        assert_eq!(count("PICKER-CLOSED"), 1, "closed by the guard's Escape: {:?}", screen());
        assert_eq!(count("PICKED-FILE"), 1, "still only the control was picked: {:?}", screen());
    }

    /// Board #36 (validator-2 19:59; earlier 09:03 on #12): a line delivered to
    /// a managed omp agent reached its model CHANGED. Measured on omp 18.15.0:
    /// with `@reviewer` as the LAST word, the Enter that should submit the line
    /// accepts omp's fuzzy file completion instead (`@src/lib/files/…`), and the
    /// line stays unsent in the composer; codex 0.166.0 and kimi 2.5.1 do the
    /// same. The fake CLI does what omp was measured to do: an Enter outside a
    /// paste whose last word starts with `@` completes it (`COMPLETED:`) and
    /// does not submit; any other Enter submits (`SUBMIT:<text>`). Through the
    /// real `hub_post` path the line submits with `＠reviewer`, and its receipt
    /// settles on the echo as typed. Control: the same pane typed by
    /// `send_command` with `@` is completed.
    #[test]
    fn an_omp_delivery_types_no_at_so_its_file_completion_never_takes_the_enter() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-an_omp_deliver");
        crate::projects::tests::use_test_store();
        let session = format!("tmm-ompat-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-ompat-ws");
        let home = ws.join(".tmm/agents").join("dev");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(home.join("launch.json"), serde_json::json!({ "backend": "omp", "cmd": "omp", "team": "" }).to_string()).unwrap();
        let fake = ws.join("complete.py");
        std::fs::write(&fake, "\
import os, select, sys, tty
tty.setraw(0)
def out(s):
    sys.stdout.write(s + '\\r\\n'); sys.stdout.flush()
sys.stdout.write('\\x1b[?2004h'); out('FAKE-READY')
buf, esc, paste = b'', b'', False
while True:
    if not select.select([0], [], [], 0.05)[0]:
        continue
    c = os.read(0, 1)
    if esc or c == b'\\x1b':
        esc += c
        if esc == b'\\x1b[200~': paste, esc = True, b''
        elif esc == b'\\x1b[201~': paste, esc = False, b''
        elif c == b'~' or len(esc) >= 6: buf, esc = buf + esc, b''
        continue
    if c == b'\\x15':
        buf = b''
        continue
    if c == b'\\r' and not paste:
        words = buf.split()
        if words and words[-1].startswith(b'@') and len(words[-1]) > 1:
            out('COMPLETED:' + words[-1].decode('utf-8', 'replace'))
            continue
        out('SUBMIT:' + buf.decode('utf-8', 'replace').replace('\\r', '|'))
        buf = b''
        continue
    buf += c
").unwrap();
        let run = format!("bash -c 'exec -a omp python3 {}'", fake.display());
        let created = server.run(&["new-session", "-d", "-x", "200", "-y", "50", "-s", &session, "-n", "dev", "-c", &ws.to_string_lossy(), &run]).is_ok();
        if !created {
            eprintln!("no tmux server — skipping");
            let _ = std::fs::remove_dir_all(&ws);
            return;
        }
        let _cleanup = Cleanup(ws.clone());
        crate::projects::adopt(&session, Some("omp-at-test")).expect("adopt project");
        let target = format!("{session}:dev");
        let screen = || crate::tmux::capture_pane_plain(&target, Some(200)).unwrap_or_default();
        let count = |what: &str| screen().lines().filter(|l| l.starts_with(what)).count();
        let wait = |what: &str, n: usize| crate::test_wait::until_saying(&format!("{n} lines starting {what:?}"), std::time::Duration::from_secs(10), || count(what) >= n, screen);
        wait("FAKE-READY", 1); // the fake is raw, in bracketed paste, reading

        // Control: `@` typed as is loses the Enter to the completion.
        crate::tmux::send_command(&target, "it moves on to @reviewer").unwrap();
        wait("COMPLETED:", 1);
        assert_eq!(count("SUBMIT:"), 0, "{:?}", screen());
        crate::tmux::send_keys(&target, "C-u", false).unwrap(); // clear the unsent line, as a person would

        // validator-2's line, through the real hub_post path.
        let call = |m: &str, params: serde_json::Value| handle_hub_request(&req(m, params), None);
        let r = call("hub_post", serde_json::json!({ "session": session, "from": "lead", "body": "@dev it moves on to @reviewer" }));
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        wait("SUBMIT:", 1);
        let submitted = screen().lines().filter(|l| l.starts_with("SUBMIT:")).last().unwrap().to_string();
        assert!(submitted.ends_with("＠dev it moves on to ＠reviewer"), "{submitted:?}");
        assert!(!submitted.contains('@'), "every @ typed as ＠: {submitted:?}");
        assert_eq!(count("COMPLETED:"), 1, "only the control was completed: {:?}", screen());
        // The receipt: the row keeps `@`, the echo carries `＠`; it settles.
        assert_eq!(crate::projects::telemetry::pending_receipts(&session, "dev").len(), 1, "owed once");
        let echo = submitted.trim_start_matches("SUBMIT:").replace('|', "\n");
        assert!(crate::projects::telemetry::record_prompt(&session, "dev", &echo), "the typed echo is our delivery");
        crate::projects::telemetry::record_notification(&session, "dev", "completed");
        assert!(crate::projects::telemetry::pending_receipts(&session, "dev").is_empty(), "settled, no 'unconfirmed'");
        let room: Vec<String> = call("hub_log", serde_json::json!({ "session": session })).result
            .and_then(|v| v.get("messages").and_then(|m| m.as_array()).cloned()).unwrap_or_default()
            .iter().filter_map(|m| m.get("body").and_then(|b| b.as_str()).map(str::to_string)).collect();
        assert!(room.iter().any(|b| b == "@dev it moves on to @reviewer"), "the room keeps @: {room:?}");
    }

    /// Board #437: the sending AGENT is told about its unconfirmed messages,
    /// once per sweep and in one line, in the stamped result shape that asks
    /// nothing; a self-wake (its own pane is the stuck one) and a human
    /// sender get no pane notice. The room gets one line per row either way.
    /// Real panes: the notice goes through the one delivery path, so it is a
    /// typed row on the sender's window; nothing is ever typed back into the
    /// target pane.
    #[test]
    fn the_sending_agent_is_told_once_but_not_a_self_wake_or_a_human() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-the_sending_ag");
        crate::projects::tests::use_test_store();
        let session = format!("tmm-unconf-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-unconf-ws");
        for name in ["lead", "dev", "qa", "engineer"] {
            let home = ws.join(".tmm/agents").join(name);
            std::fs::create_dir_all(&home).unwrap();
            std::fs::write(home.join("launch.json"), serde_json::json!({ "backend": "kiro", "cmd": format!("kiro-cli chat --agent {name}"), "team": "" }).to_string()).unwrap();
        }
        let created = server.run(&["new-session", "-d", "-s", &session, "-n", "lead", "-c", &ws.to_string_lossy(), "cat"]).is_ok();
        if !created {
            eprintln!("no tmux server — skipping");
            let _ = std::fs::remove_dir_all(&ws);
            return;
        }
        let _cleanup = Cleanup(ws.clone());
        for name in ["dev", "qa", "engineer"] {
            server.run(&["new-window", "-d", "-t", &session, "-n", name, "-c", &ws.to_string_lossy(), "cat"]).unwrap();
        }
        crate::projects::adopt(&session, Some("unconf-test")).expect("adopt project");
        let call = |m: &str, params: serde_json::Value| handle_hub_request(&req(m, params), None);
        let post = |from: &str, body: &str| assert!(call("hub_post", serde_json::json!({ "session": session, "from": from, "body": body })).error.is_none());
        post("lead", "@dev first check");
        post("lead", "@qa second check");
        post("human", "@dev from the person");
        let now = crate::projects::now() as i64;
        let w = call("hub_wake_add", serde_json::json!({ "session": session, "from": "engineer", "body": "@engineer task done", "due": now + 3600 }));
        let w: crate::projects::store::Wake = serde_json::from_value(w.result.expect("scheduled")).unwrap();
        fire_wake(w.id); // types and records before it returns: owed_rows below is that record
        let owed = |win: &str| crate::projects::telemetry::owed_rows(&session, win);
        assert_eq!((owed("dev").len(), owed("qa").len(), owed("engineer").len()), (2, 1, 1), "four lines typed and owed");
        crate::projects::telemetry::backdate_deliveries_for_test(&session, 46);

        let reports = crate::projects::delivery::report_unconfirmed(&session);
        assert_eq!(reports.len(), 4, "every row is reported: {reports:?}");
        let room = project_room(&session).unwrap();
        let lines: Vec<String> = rooms::history_page(&room, None, 100)["messages"].as_array().unwrap().iter()
            .filter(|m| m["from"] == "tmm" && m["body"].as_str().unwrap_or("").starts_with("[tmm] unconfirmed "))
            .map(|m| m["body"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(lines.len(), 4, "one room line per row: {lines:?}");
        assert!(lines.iter().any(|l| l.starts_with("[tmm] unconfirmed engineer — no confirmation was seen for engineer's message")), "the self-wake is in the room: {lines:?}");
        assert!(lines.iter().any(|l| l.contains("for human's message")), "and the human's: {lines:?}");
        // One notice, to lead only, naming both of its messages.
        let notices = |win: &str| owed(win).into_iter().filter(|r| r.line.contains("tmm: [reply] unconfirmed")).map(|r| r.line).collect::<Vec<_>>();
        let lead = notices("lead");
        assert_eq!(lead.len(), 1, "one line for both rows: {lead:?}");
        assert!(lead[0].contains("for your messages of ") && lead[0].contains(" to @dev, ") && lead[0].contains(" to @qa;"), "{}", lead[0]);
        assert!(lead[0].contains("Do not resend them because of this alone"), "{}", lead[0]);
        assert!(crate::address::requesters(&lead[0]).is_empty(), "the notice asks nothing of the reply edge: {}", lead[0]);
        assert!(notices("engineer").is_empty(), "a self-wake's own pane is not typed into");
        assert!(notices("dev").is_empty() && notices("qa").is_empty(), "nothing is typed into a target pane");
        // A second sweep, and the notice's own row going overdue later, add
        // no second notice: the notice carries no message id.
        crate::projects::telemetry::backdate_deliveries_for_test(&session, 46);
        crate::projects::delivery::report_unconfirmed(&session);
        assert_eq!(notices("lead").len(), 1, "never typed twice");
        let after: usize = rooms::history_page(&room, None, 100)["messages"].as_array().unwrap().iter()
            .filter(|m| m["from"] == "tmm" && m["body"].as_str().unwrap_or("").starts_with("[tmm] unconfirmed ")).count();
        assert_eq!(after, 4, "and no room line for the notice itself");
    }

    /// Board #250 (orchestrator 17:00/17:21), through hub_post: a message to
    /// an agent whose pane is in copy-mode is refused, not typed — the mode
    /// stays, no pending row is written, and ONE plain warn names the window,
    /// the reason and the line at once, with no delivery reference. The other recipient of the same message is
    /// delivered as usual.
    #[test]
    fn a_mention_to_a_pane_in_copy_mode_warns_at_once_and_owes_nothing() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_mention_to_a");
        crate::projects::tests::use_test_store();
        let session = format!("tmm-copymode-hub-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-copymode-hub-ws");
        for name in ["lead", "solo"] {
            let home = ws.join(".tmm/agents").join(name);
            std::fs::create_dir_all(&home).unwrap();
            std::fs::write(
                home.join("launch.json"),
                serde_json::json!({ "backend": "kiro", "cmd": format!("kiro-cli chat --agent {name}"), "team": "" }).to_string(),
            )
            .unwrap();
        }
        let created = server.run(&["new-session", "-d", "-s", &session, "-n", "lead", "-c", &ws.to_string_lossy(), "cat"]).is_ok();
        if !created {
            eprintln!("no tmux server — skipping");
            let _ = std::fs::remove_dir_all(&ws);
            return;
        }
        // The session exists from here on: guard it before any later step
        // can panic (validator, #251 — a failed new-window used to leak it).
        let _cleanup = Cleanup(ws.clone());
        server.run(&["new-window", "-d", "-t", &session, "-n", "solo", "-c", &ws.to_string_lossy(), "cat"]).unwrap();
        crate::projects::adopt(&session, Some("copymode-hub-test")).expect("adopt project");
        let lead = format!("{session}:lead");
        crate::tmux::run_tmux(&["copy-mode", "-t", &lead]).unwrap();
        let r = handle_hub_request(
            &req("hub_post", serde_json::json!({ "session": session, "from": "human", "body": "@lead @solo read this" })),
            None,
        );
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        let msg_id = r.result.as_ref().and_then(|m| m.get("id")).and_then(|v| v.as_str()).unwrap().to_string();
        let still = crate::tmux::pane_in_mode(&lead).unwrap(); // hub_post typed, refused and recorded before it returned
        let owed = crate::projects::telemetry::owed_message_ids(&session);
        let warns: Vec<_> = crate::projects::telemetry::recent_events(&session, 0).into_iter().filter(|e| e.kind == "warn").collect();
        crate::tmux::run_tmux(&["send-keys", "-t", &lead, "-X", "cancel"]).unwrap();
        crate::test_wait::fenced(&lead); crate::test_wait::fenced(&format!("{session}:solo"));
        let lead_text = crate::tmux::capture_pane_plain(&lead, Some(0)).unwrap_or_default();
        let solo_text = crate::tmux::capture_pane_plain(&format!("{session}:solo"), Some(0)).unwrap_or_default();
        assert!(still, "copy-mode is never cancelled for a delivery");
        assert!(!lead_text.contains("read this"), "nothing typed into the reading pane: {lead_text:?}");
        assert!(solo_text.contains("read this"), "the other recipient still gets it: {solo_text:?}");
        assert_eq!(owed, vec![msg_id.clone()], "only solo's line is owed; lead's refused line is no pending row");
        assert_eq!(warns.len(), 1, "{warns:?}");
        assert_eq!(warns[0].window, "lead");
        assert!(warns[0].text.starts_with("undelivered (pane is in copy mode): "), "{}", warns[0].text);
        assert!(warns[0].text.contains("@lead @solo read this"), "the note carries the line: {}", warns[0].text);
        // No row, so no reference: `deliveries` names real rows only (#249),
        // and the wire form has no `deliveries` key at all.
        assert!(warns[0].deliveries.is_empty(), "{:?}", warns[0].deliveries);
        assert!(serde_json::to_value(&warns[0]).unwrap().get("deliveries").is_none());
    }

    /// Board #422 round 3 (R4): a /command is the one typer outside
    /// delivery, and it asks the same restore barrier. Into a window a
    /// restore holds — its pane may still be a shell, where a /word runs a
    /// path — it is refused for that window and nothing is typed. Control:
    /// with the hold gone, the same command is typed.
    #[test]
    fn a_command_into_a_window_a_restore_holds_is_refused() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_command_into");
        crate::projects::tests::use_test_store();
        let session = format!("tmm-cmd-held-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-cmd-held-ws");
        let home = ws.join(".tmm/agents/lead");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(home.join("launch.json"), serde_json::json!({ "backend": "kiro", "cmd": "kiro-cli chat --agent lead", "team": "" }).to_string()).unwrap();
        let created = server.run(&["new-session", "-d", "-s", &session, "-n", "lead", "-c", &ws.to_string_lossy(), "cat"]).is_ok();
        if !created {
            eprintln!("no tmux server — skipping");
            let _ = std::fs::remove_dir_all(&ws);
            return;
        }
        let _cleanup = Cleanup(ws.clone());
        crate::projects::adopt(&session, Some("cmd-held-test")).expect("adopt project");
        let id = crate::projects::project_for_session(&session).unwrap().unwrap().id;
        let socket = crate::projects::restore::socket_key();
        let launch = uuid::Uuid::new_v4().to_string();
        let hold = crate::projects::store::Hold {
            socket: socket.clone(),
            project_id: id,
            batch: "b-held".into(),
            ord: 0,
            slot: "lead".into(),
            launch: launch.clone(),
            stage: crate::projects::store::HoldStage::Planned,
            pane: None,
            since: 1,
            accepted_seq: None,
            not_ready: false,
            reported: false,
            merging: false,
        };
        let batch = crate::projects::store::Batch {
            batch: "b-held".into(),
            socket: format!("{socket}-unrelated"),
            boot_id: None,
            owner_pid: 0, attempt: 0,
            instance: None,
            source: crate::projects::store::Checkpoint { gen: 0, at: 0, boot_id: None, tmux: None, projects: vec![] },
            closed: None,
            projects: vec![],
        };
        crate::projects::restore_hold::with_store_for_test(|s| s.open_batch(&batch, &[hold], "x")).unwrap();
        let r = handle_hub_request(&req("hub_command", serde_json::json!({ "session": session, "agent": "lead", "text": "/goal held" })), None);
        let err = r.error.map(|e| e.message).unwrap_or_default();
        assert!(err.contains("lead: restoring, not ready"), "{err:?}");
        crate::test_wait::fenced(&format!("{session}:lead"));
        let text = crate::tmux::capture_pane_plain(&format!("{session}:lead"), Some(0)).unwrap_or_default();
        assert!(!text.contains("/goal held"), "nothing typed: {text:?}");
        crate::projects::restore_hold::with_store_for_test(|s| s.retire_hold_if(&launch)).unwrap();
        let r = handle_hub_request(&req("hub_command", serde_json::json!({ "session": session, "agent": "lead", "text": "/goal free" })), None);
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        crate::test_wait::shown(&format!("{session}:lead"), "/goal free");
    }

    /// Board #422 round 3, H2 review P1-D residuals: a slot a restore
    /// RELEASED is bound to that generation's own pane, in the ONE send door
    /// every input branch takes — a hub @mention (delivery) and a verbatim
    /// `hub_command` alike. In place: both are typed, under the in-server
    /// guard, with the text intact. The window swapped for a same-name one:
    /// the command is refused, the mention is held, nothing reaches the
    /// impostor. Back in place but its pane respawned after the door
    /// resolved it (same `%id`, a new process): the guarded write is refused
    /// and the new process gets neither the text nor the Enter.
    #[test]
    fn every_input_branch_types_a_released_slot_only_into_its_bound_pane() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-every_input_br");
        crate::projects::tests::use_test_store();
        let session = format!("tmm-bound-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-bound-ws");
        let home = ws.join(".tmm/agents/lead");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(home.join("launch.json"), serde_json::json!({ "backend": "claude", "cmd": "claude", "team": "" }).to_string()).unwrap();
        let created = server.run(&["new-session", "-d", "-s", &session, "-n", "lead", "-c", &ws.to_string_lossy(), "cat"]).is_ok();
        if !created {
            eprintln!("no tmux server — skipping");
            let _ = std::fs::remove_dir_all(&ws);
            return;
        }
        let _cleanup = Cleanup(ws.clone());
        let elsewhere = format!("{session}-elsewhere");
        let _cleanup2 = Cleanup(ws.clone());
        crate::tmux::run_tmux(&["new-window", "-d", "-t", &format!("={session}:"), "-n", "spare", "cat"]).unwrap();
        crate::projects::adopt(&session, Some("bound-test")).expect("adopt project");
        let id = crate::projects::project_for_session(&session).unwrap().unwrap().id;
        let id2 = id.clone();
        let socket = crate::projects::restore::socket_key();
        let f: Vec<String> = crate::tmux::run_tmux(&["display-message", "-p", "-t", &format!("={session}:lead"), "#{pane_id}\t#{pane_pid}\t#{window_id}\t#{session_id}\t#{pid}\t#{start_time}"])
            .unwrap()
            .trim()
            .split('\t')
            .map(str::to_string)
            .collect();
        let (pane, wid) = (f[0].clone(), f[2].clone());
        let hold = crate::projects::store::Hold {
            socket: socket.clone(),
            project_id: id,
            batch: "b-bound".into(),
            ord: 0,
            slot: "lead".into(),
            launch: uuid::Uuid::new_v4().to_string(),
            stage: crate::projects::store::HoldStage::Released,
            pane: Some(crate::projects::store::HoldPane {
                instance: crate::projects::store::TmuxInstance { socket: socket.clone(), pid: f[4].parse().unwrap(), start_time: f[5].parse().unwrap() },
                session_id: f[3].clone(),
                window_id: wid.clone(),
                pane_id: pane.clone(),
                pane_pid: f[1].parse().unwrap(),
            }),
            since: 1,
            accepted_seq: None,
            not_ready: false,
            reported: false,
            merging: false,
        };
        let batch = crate::projects::store::Batch {
            batch: "b-bound".into(),
            socket: format!("{socket}-unrelated"),
            boot_id: None,
            owner_pid: 0, attempt: 0,
            instance: None,
            source: crate::projects::store::Checkpoint { gen: 0, at: 0, boot_id: None, tmux: None, projects: vec![] },
            closed: None,
            projects: vec![],
        };
        crate::projects::restore_hold::with_store_for_test(|s| s.open_batch(&batch, &[hold], "x")).unwrap();
        let screen = |t: &str| crate::tmux::capture_pane_plain(t, Some(0)).unwrap_or_default();
        let wait_for = |t: &str, text: &str| crate::test_wait::shown(t, text);
        let command = |text: &str| handle_hub_request(&req("hub_command", serde_json::json!({ "session": session, "agent": "lead", "text": text })), None).error.map(|e| e.message).unwrap_or_default();
        let mention = |body: &str| handle_hub_request(&req("hub_post", serde_json::json!({ "session": session, "from": "human", "body": body })), None);
        // In place: both branches are typed under the guard, text intact.
        assert_eq!(command("/goal one #422 $HOME; \"q\""), "");
        wait_for(&pane, "/goal one #422 $HOME; \"q\"");
        mention("@lead in place");
        wait_for(&pane, "in place");
        // A binding that cannot be read writes nothing.
        crate::projects::restore_hold::LIST_FAILS.with(|f| f.set(true));
        let unread = crate::projects::delivery::send_into(&session, "lead", &pane, "four");
        crate::projects::restore_hold::LIST_FAILS.with(|f| f.set(false));
        assert!(unread.is_err());
        crate::test_wait::fenced(&pane);
        assert!(!screen(&pane).contains("four"), "{}", screen(&pane));
        // Nor do holds the store cannot read.
        let launch0 = crate::projects::restore_hold::with_store_for_test(|s| s.project_holds(&socket, &id2)).unwrap().pop().unwrap().launch;
        crate::projects::restore_hold::with_store_for_test(|s| s.corrupt_hold_for_test(&launch0)).unwrap();
        let unread = crate::projects::delivery::send_into(&session, "lead", &pane, "five");
        crate::projects::restore_hold::with_store_for_test(|s| s.exec_test_sql(&format!("UPDATE restore_holds SET stage = 'released' WHERE launch = '{launch0}'"))).unwrap();
        assert!(unread.is_err());
        crate::test_wait::fenced(&pane);
        assert!(!screen(&pane).contains("five"), "{}", screen(&pane));
        // Swapped right before the write (after every check passed): the
        // name-resolved target now leads to a same-name window, and the
        // write still goes to the bound %id, never to the impostor.
        crate::tmux::run_tmux(&["new-session", "-d", "-s", &elsewhere, "cat"]).unwrap();
        let (w2, s2, e2) = (wid.clone(), session.clone(), elsewhere.clone());
        let raced = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let r2 = raced.clone();
        crate::tmux::BEFORE_GUARDED_WRITE.with(|h| {
            *h.borrow_mut() = Some(Box::new(move || {
                crate::tmux::run_tmux(&["move-window", "-s", &w2, "-t", &format!("={e2}:")]).unwrap();
                *r2.lock().unwrap() = crate::tmux::run_tmux(&["new-window", "-d", "-t", &format!("={s2}:"), "-n", "lead", "-P", "-F", "#{pane_id}", "cat"]).unwrap().trim().to_string();
            }))
        });
        let index_target = format!("{session}:{}", crate::tmux::run_tmux(&["display-message", "-p", "-t", &pane, "#{window_index}.#{pane_index}"]).unwrap().trim());
        assert_eq!(crate::projects::delivery::send_into(&session, "lead", &index_target, "/goal raced"), Ok(()));
        wait_for(&pane, "/goal raced");
        crate::test_wait::fenced(&raced.lock().unwrap());
        assert!(!screen(&raced.lock().unwrap()).contains("raced"), "the impostor at the resolved index got nothing");
        crate::tmux::run_tmux(&["kill-pane", "-t", &raced.lock().unwrap()]).unwrap();
        crate::tmux::run_tmux(&["move-window", "-s", &wid, "-t", &format!("={session}:")]).unwrap();
        // Swapped: moved away, a same-name window in its place.
        crate::tmux::run_tmux(&["move-window", "-s", &wid, "-t", &format!("={elsewhere}:")]).unwrap();
        let impostor = crate::tmux::run_tmux(&["new-window", "-d", "-t", &format!("={session}:"), "-n", "lead", "-P", "-F", "#{pane_id}", "cat"]).unwrap().trim().to_string();
        assert!(command("/goal two").contains("lead: restoring, not ready"), "the command is refused");
        mention("@lead while swapped");
        assert_eq!(crate::projects::telemetry::held_rows(&session, "lead").len(), 1, "the mention is held");
        crate::test_wait::fenced(&impostor);
        assert!(!screen(&impostor).contains("two") && !screen(&impostor).contains("while swapped"), "nothing reached the impostor");
        // Back in place. Between the outer checks and the send door's read, a
        // restart of the in-progress restore replaces the generation with an
        // ARMED one: the door's one read refuses, the held line is kept and
        // the pane gets nothing.
        crate::tmux::run_tmux(&["kill-pane", "-t", &impostor]).unwrap();
        crate::tmux::run_tmux(&["move-window", "-s", &wid, "-t", &format!("={session}:")]).unwrap();
        let current = || crate::projects::restore_hold::with_store_for_test(|s| s.project_holds(&socket, &id2)).unwrap().pop().unwrap();
        let released = current();
        let l2 = uuid::Uuid::new_v4().to_string();
        let (rel, l2c) = (released.clone(), l2.clone());
        *crate::projects::restore_hold::BEFORE_SEND_GATE.lock().unwrap() = Some(Box::new(move || {
            assert!(crate::projects::restore_hold::with_store_for_test(|s| s.install_hold(&rel, &l2c, crate::projects::store::HoldStage::Armed, rel.pane.as_ref().unwrap(), 1)).unwrap());
        }));
        crate::projects::delivery::flush(&session, "lead");
        assert_eq!(current().stage, crate::projects::store::HoldStage::Armed, "(the replace happened)");
        assert_eq!(crate::projects::telemetry::held_rows(&session, "lead").len(), 1, "the held line is kept");
        crate::test_wait::fenced(&pane);
        assert!(!screen(&pane).contains("while swapped"), "the armed generation's pane got nothing: {}", screen(&pane));
        // (back to a released generation for the next case)
        let armed = current();
        assert!(crate::projects::restore_hold::with_store_for_test(|s| s.install_hold(&armed, &uuid::Uuid::new_v4().to_string(), crate::projects::store::HoldStage::Released, armed.pane.as_ref().unwrap(), 1)).unwrap());
        // Respawned between the door's resolve and its write.
        let p2 = pane.clone();
        crate::tmux::BEFORE_GUARDED_WRITE.with(|h| {
            *h.borrow_mut() = Some(Box::new(move || {
                crate::tmux::run_tmux(&["respawn-pane", "-k", "-t", &p2, "cat"]).unwrap();
            }))
        });
        let err = command("/goal three");
        assert!(err.contains(crate::tmux::BOUND_REFUSED), "{err:?}");
        crate::test_wait::fenced(&pane);
        assert!(!screen(&pane).contains("three"), "the new process got neither the text nor the Enter: {}", screen(&pane));
        // P2: a guarded write's payload is never read as options — a literal
        // `-t`, alone or after a C0 key, is typed as it is.
        let f: Vec<String> = crate::tmux::run_tmux(&["display-message", "-p", "-t", &pane, "#{pane_pid}\t#{pid}\t#{start_time}"]).unwrap().trim().split('\t').map(str::to_string).collect();
        let guard = crate::tmux::WriteGuard { pid: f[1].parse().unwrap(), start_time: f[2].parse().unwrap(), pane_id: pane.clone(), pane_pid: f[0].parse().unwrap() };
        crate::tmux::with_write_guard(Some(guard), || {
            crate::tmux::send_keys(&pane, "P2:", true).unwrap();
            crate::tmux::send_keys(&pane, "-t", true).unwrap();
            crate::tmux::send_keys(&pane, "\x0b-t|", true).unwrap();
        });
        wait_for(&pane, "P2:-t^K-t|");
        assert!(!screen(&pane).contains("-t%"), "{}", screen(&pane));
        let _ = std::fs::remove_dir_all(&ws);
    }

    /// Board #422 round 3 (orchestrator 14:59, the reviewer's version): the
    /// live mode toggle goes through the one send door — refused on an
    /// in-progress hold, guarded on a released one, the named key only and
    /// never an Enter — and the one interrupt, Escape, is EXEMPT from
    /// readiness but written through the same identity guard: it reaches a
    /// bound ARMED or RELEASED pane, and never a respawned or unreadable
    /// one. Its queue-cancel and derived state are as before; the room line
    /// is posted only once the key went in.
    #[test]
    fn the_mode_toggle_and_the_interrupt_go_through_the_send_door() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-the_mode_toggl");
        crate::projects::tests::use_test_store();
        let session = format!("tmm-door-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-door-ws");
        let home = ws.join(".tmm/agents/lead");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(home.join("launch.json"), serde_json::json!({ "backend": "kiro", "cmd": "kiro-cli chat --agent lead", "team": "", "input_mode": "queue" }).to_string()).unwrap();
        // Prints every byte it reads as `key:<od -c>` (an Enter is `key:\r`),
        // and kiro's toast when it reads its toggle, Ctrl+S. It clears the
        // screen when it starts, so a respawned pane shows only its own keys.
        let keys = ws.join("keys.sh");
        std::fs::write(&keys, "stty raw -echo\nprintf '\\033[H\\033[2JKEYS-READY\\r\\n'\nwhile :; do k=$(dd bs=1 count=1 2>/dev/null | od -An -c | tr -d ' '); printf 'key:%s\\r\\n' \"$k\"; [ \"$k\" = 023 ] && printf '\\342\\227\\217 Switched to steer mode\\r\\n'; done\n").unwrap();
        // argv[0] says kiro-cli: the pane reads as a kiro pane, as `exec -a`
        // makes it in the #260 detection fixture.
        let run = format!("bash -c 'exec -a kiro-cli bash {}'", keys.display());
        let created = server.run(&["new-session", "-d", "-s", &session, "-n", "lead", "-c", &ws.to_string_lossy(), &run]).is_ok();
        if !created {
            eprintln!("no tmux server — skipping");
            let _ = std::fs::remove_dir_all(&ws);
            return;
        }
        let _cleanup = Cleanup(ws.clone());
        crate::projects::adopt(&session, Some("door-test")).expect("adopt project");
        let id = crate::projects::project_for_session(&session).unwrap().unwrap().id;
        let socket = crate::projects::restore::socket_key();
        let identity = || -> crate::projects::store::HoldPane {
            let f: Vec<String> = crate::tmux::run_tmux(&["display-message", "-p", "-t", &format!("={session}:lead"), "#{pane_id}\t#{pane_pid}\t#{window_id}\t#{session_id}\t#{pid}\t#{start_time}"])
                .unwrap().trim().split('\t').map(str::to_string).collect();
            crate::projects::store::HoldPane {
                instance: crate::projects::store::TmuxInstance { socket: socket.clone(), pid: f[4].parse().unwrap(), start_time: f[5].parse().unwrap() },
                session_id: f[3].clone(),
                window_id: f[2].clone(),
                pane_id: f[0].clone(),
                pane_pid: f[1].parse().unwrap(),
            }
        };
        let pane = identity().pane_id;
        let hold = crate::projects::store::Hold {
            socket: socket.clone(),
            project_id: id.clone(),
            batch: "b-door".into(),
            ord: 0,
            slot: "lead".into(),
            launch: uuid::Uuid::new_v4().to_string(),
            stage: crate::projects::store::HoldStage::Armed,
            pane: Some(identity()),
            since: 1,
            accepted_seq: None,
            not_ready: false,
            reported: false,
            merging: false,
        };
        let batch = crate::projects::store::Batch {
            batch: "b-door".into(),
            socket: format!("{socket}-unrelated"),
            boot_id: None,
            owner_pid: 0, attempt: 0,
            instance: None,
            source: crate::projects::store::Checkpoint { gen: 0, at: 0, boot_id: None, tmux: None, projects: vec![] },
            closed: None,
            projects: vec![],
        };
        crate::projects::restore_hold::with_store_for_test(|s| s.open_batch(&batch, &[hold], "x")).unwrap();
        let current = || crate::projects::restore_hold::with_store_for_test(|s| s.project_holds(&socket, &id)).unwrap().pop().unwrap();
        let replace = |stage| {
            let old = current();
            assert!(crate::projects::restore_hold::with_store_for_test(|s| s.install_hold(&old, &uuid::Uuid::new_v4().to_string(), stage, &identity(), 1)).unwrap());
        };
        let screen = || crate::tmux::capture_pane_plain(&pane, Some(0)).unwrap_or_default();
        // One row per byte the fixture read. The row is compared without its
        // trailing spaces (board #115): `capture-pane -J` keeps them, and tmux
        // 3.2a returns `key:023` as `key:023` + 13 spaces. A key that IS a
        // space, or an Enter, prints a row of its own (`key:`, `key:\r`), so
        // trimming a row cannot hide one.
        let keys_seen = || screen().lines().filter(|l| l.starts_with("key:") && l.trim_end() != "key:~").map(|l| l.trim_end().to_string()).collect::<Vec<_>>();
        let wait_keys = |n: usize| crate::test_wait::until_saying(&format!("{n} keys read"), std::time::Duration::from_secs(10), || keys_seen().len() >= n, screen);
        // The fixture is up (it printed KEYS-READY after its clear); the fence: one `~` read after every earlier byte, its `key:~` row the last.
        let ready = || crate::test_wait::shown(&pane, "KEYS-READY");
        let fence = || { let rows = || screen().lines().filter(|l| l.starts_with("key:")).map(|l| l.trim_end().to_string()).collect::<Vec<_>>(); let n = rows().iter().filter(|r| *r == "key:~").count(); crate::tmux::run_tmux(&["send-keys", "-t", &pane, "-l", "~"]).unwrap(); crate::test_wait::until_saying("keys.sh read the ~ fence after every earlier byte", std::time::Duration::from_secs(10), || { let r = rows(); r.iter().filter(|k| *k == "key:~").count() == n + 1 && r.last().is_some_and(|k| k == "key:~") }, screen); };
        let respawn_before_write = || {
            let (p2, r2) = (pane.clone(), run.clone());
            crate::tmux::BEFORE_GUARDED_WRITE.with(|h| {
                *h.borrow_mut() = Some(Box::new(move || {
                    crate::tmux::run_tmux(&["respawn-pane", "-k", "-t", &p2, &r2]).unwrap();
                }))
            });
        };
        let mode = || handle_hub_request(&req("hub_agent_input_mode", serde_json::json!({ "session": session, "agent": "lead", "mode": "steer" })), None).error.map(|e| e.message);
        let interrupt = || handle_hub_request(&req("hub_agent_interrupt", serde_json::json!({ "session": session, "agent": "lead" })), None).error.map(|e| e.message);
        let interrupted_rows = || {
            let page = rooms::history_page(&project_room(&session).unwrap(), None, 50);
            page["messages"].as_array().unwrap().iter().filter(|m| m["body"].as_str().unwrap_or("").contains("[tmm] interrupted lead")).count()
        };
        ready();

        // ARMED. The toggle is refused, nothing typed.
        let err = mode().unwrap_or_default();
        assert!(err.contains("restoring, not ready"), "{err:?}");
        fence();
        assert!(keys_seen().is_empty(), "{:?}", screen());
        // The interrupt is not: Escape alone, into the bound pane, and said.
        telemetry::record_prompt(&session, "lead", "the long thing");
        assert_eq!(interrupt(), None);
        wait_keys(1);
        assert_eq!(keys_seen(), vec!["key:033".to_string()], "Escape alone, no Enter");
        assert_eq!(telemetry::derive(&session, "lead", 0).state, "idle", "the interrupt still ends the turn");
        assert_eq!(interrupted_rows(), 1);
        // Respawned between the door's resolve and the Escape: refused, unsaid.
        respawn_before_write();
        let err = interrupt().unwrap_or_default();
        assert!(err.contains(crate::tmux::BOUND_REFUSED), "{err:?}");
        ready(); fence(); // the hook respawned the pane
        assert!(keys_seen().is_empty(), "the new process got nothing: {:?}", screen());
        assert_eq!(interrupted_rows(), 1, "no room line for a key that never went in");
        // That identity no longer reads (same %id, another process): refused.
        let err = interrupt().unwrap_or_default();
        assert!(err.contains("cannot be checked"), "{err:?}");
        // Nor when the holds cannot be read at all.
        replace(crate::projects::store::HoldStage::Armed);
        crate::projects::restore_hold::LIST_FAILS.with(|f| f.set(true));
        let err = interrupt().unwrap_or_default();
        crate::projects::restore_hold::LIST_FAILS.with(|f| f.set(false));
        assert!(!err.is_empty(), "an unreadable identity is refused");
        fence();
        assert!(keys_seen().is_empty(), "{:?}", screen());
        assert_eq!(interrupted_rows(), 1);

        // RELEASED. Escape reaches its bound pane.
        replace(crate::projects::store::HoldStage::Released);
        assert_eq!(interrupt(), None);
        wait_keys(1);
        assert_eq!(keys_seen(), vec!["key:033".to_string()]);
        assert_eq!(interrupted_rows(), 2);
        // A target that does not lead to the bound pane (the screen a caller
        // read is another object): refused, nothing typed into either.
        let spare = crate::tmux::run_tmux(&["new-window", "-d", "-t", &format!("={session}:"), "-n", "spare", "-P", "-F", "#{pane_id}", "cat"]).unwrap().trim().to_string();
        let err = crate::projects::delivery::send_key_into(&session, "lead", &spare, "Z", false).unwrap_err();
        assert!(err.contains("is not the restored lead's pane"), "{err:?}");
        let err = crate::projects::delivery::send_into(&session, "lead", &spare, "elsewhere").unwrap_err();
        assert!(err.contains("is not the restored lead's pane"), "{err:?}");
        fence(); crate::test_wait::fenced(&spare);
        assert_eq!(keys_seen(), vec!["key:033".to_string()], "the bound pane got nothing: {:?}", screen());
        let shown = crate::tmux::capture_pane_plain(&spare, Some(0)).unwrap_or_default();
        assert!(!shown.contains('Z') && !shown.contains("elsewhere"), "nor did the other: {shown:?}");
        // The toggle, respawned between resolve and write: refused, nothing typed.
        crate::tmux::run_tmux(&["respawn-pane", "-k", "-t", &pane, &run]).unwrap();
        replace(crate::projects::store::HoldStage::Released);
        ready();
        respawn_before_write();
        let err = mode().unwrap_or_default();
        assert!(err.contains(crate::tmux::BOUND_REFUSED), "{err:?}");
        ready(); fence(); // the hook respawned the pane
        assert!(keys_seen().is_empty(), "the new process got no toggle: {:?}", screen());

        // No hold: an ordinary target gets exactly one toggle, no Enter.
        let gone = current().launch;
        assert!(crate::projects::restore_hold::with_store_for_test(|s| s.retire_hold_if(&gone)).unwrap());
        ready();
        assert_eq!(mode(), None);
        fence();
        assert_eq!(keys_seen(), vec!["key:023".to_string()], "one toggle, never an Enter: {:?}", screen());
        let _ = std::fs::remove_dir_all(&ws);
    }

    /// Board #264 × #257 (orchestrator 11:29): a CLI reads a command only as a
    /// whole line, so `hub_command` never goes through delivery holding. At a
    /// BUSY queue-mode kiro the chat line is held while the command is typed
    /// at once, stays out of the held batch, and owns only its receipt row.
    #[test]
    fn a_command_to_a_busy_queue_mode_agent_is_typed_now_never_held() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_command_to_a");
        crate::projects::tests::use_test_store();
        let session = format!("tmm-cmd-busy-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-cmd-busy-ws");
        let home = ws.join(".tmm/agents/lead");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(
            home.join("launch.json"),
            serde_json::json!({ "backend": "kiro", "cmd": "kiro-cli chat --agent lead", "team": "", "input_mode": "queue" }).to_string(),
        )
        .unwrap();
        let created = server.run(&["new-session", "-d", "-s", &session, "-n", "lead", "-c", &ws.to_string_lossy(), "cat"]).is_ok();
        if !created {
            eprintln!("no tmux server — skipping");
            let _ = std::fs::remove_dir_all(&ws);
            return;
        }
        let _cleanup = Cleanup(ws.clone());
        crate::projects::adopt(&session, Some("cmd-busy-test")).expect("adopt project");
        // A turn is open: lead is running, so chat lines are held (#257).
        crate::projects::telemetry::record_prompt(&session, "lead", "a long task");
        let chat = handle_hub_request(&req("hub_post", serde_json::json!({ "session": session, "from": "human", "body": "@lead read this later" })), None);
        assert!(chat.error.is_none(), "{:?}", chat.error.map(|e| e.message));
        let cmd = handle_hub_request(&req("hub_command", serde_json::json!({ "session": session, "agent": "lead", "text": "/goal next step" })), None);
        assert!(cmd.error.is_none(), "{:?}", cmd.error.map(|e| e.message));
        // A command with no measured prompt hook: typed, and no row at all.
        let effort = handle_hub_request(&req("hub_command", serde_json::json!({ "session": session, "agent": "lead", "text": "/effort medium" })), None);
        assert!(effort.error.is_none(), "{:?}", effort.error.map(|e| e.message));
        crate::test_wait::fenced(&format!("{session}:lead"));
        let text = crate::tmux::capture_pane_plain(&format!("{session}:lead"), Some(0)).unwrap_or_default();
        let held: Vec<String> = crate::projects::telemetry::held_rows(&session, "lead").into_iter().map(|r| r.line).collect();
        let owed = crate::projects::telemetry::owed_rows(&session, "lead");
        assert!(text.contains("/goal next step"), "the command is typed at once, whole: {text:?}");
        assert!(text.contains("/effort medium"), "{text:?}");
        assert!(!text.contains("read this later"), "the chat line waits for the turn's end: {text:?}");
        assert_eq!(held.len(), 1, "{held:?}");
        assert!(held[0].contains("read this later") && !held[0].contains("/goal"), "the command is never in the held batch: {held:?}");
        assert_eq!(owed.len(), 1, "only the /goal receipt is a typed row; /effort has none: {owed:?}");
        assert_eq!(owed[0].line, "goal next step", "kiro's declared echo");
        assert_eq!(owed[0].command, Some(crate::projects::store::CommandLife::Queued), "typed into a running turn");
    }

    /// Board #411: `/model`, `/effort` and `/new` for a dsh agent are the APP's
    /// commands. They are NOT typed (a `/word` in a dsh pane is a task for the
    /// model): the definition changes, the profile is the new one at once, the
    /// room records the usual `[tmm] /cmd → name` line; an invalid argument is
    /// refused to the caller and types nothing. Any other `/word` is typed
    /// verbatim as before, and a kiro agent is untouched by all of it.
    #[test]
    fn a_dsh_agents_model_effort_and_new_are_run_by_the_app_not_typed() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_dsh_agents_m");
        crate::projects::tests::use_test_store();
        let session = format!("tmm-cmd-dsh-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-cmd-dsh-ws");
        let name = format!("dshcmd{}", &uuid::Uuid::new_v4().to_string()[..6]);
        crate::projects::registry_save(&serde_json::json!({ "name": name, "backend": "dsh", "model": "deepseek-flash", "effort": "", "system": "x", "skills": "[]", "mcp": "[]" })).unwrap();
        let def = crate::projects::registry_get(&name).unwrap().unwrap();
        let home = ws.join(".tmm/agents").join(&name);
        std::fs::create_dir_all(&home).unwrap();
        crate::backends::dsh::render_dsh(&def, &name, &home, "x", &[]).unwrap();
        std::fs::write(home.join("launch.json"), serde_json::json!({ "backend": "dsh", "agent_def": name, "team": "" }).to_string()).unwrap();
        let kiro_home = ws.join(".tmm/agents/kirow");
        std::fs::create_dir_all(&kiro_home).unwrap();
        std::fs::write(kiro_home.join("launch.json"), serde_json::json!({ "backend": "kiro", "cmd": "kiro-cli chat --agent kirow", "team": "" }).to_string()).unwrap();
        let created = server.run(&["new-session", "-d", "-s", &session, "-n", &name, "-c", &ws.to_string_lossy(), "cat"]).is_ok()
            && server.run(&["new-window", "-d", "-t", &session, "-n", "kirow", "-c", &ws.to_string_lossy(), "cat"]).is_ok();
        // Taken before the skip check (#61 review R2): new-window is chained into
        // `created`, so a session can exist even when `created` is false.
        let _cleanup = Cleanup(ws.clone());
        if !created {
            eprintln!("no tmux server — skipping");
            let _ = std::fs::remove_dir_all(&ws);
            return;
        }
        crate::projects::adopt(&session, Some("cmd-dsh-test")).expect("adopt project");
        let call = |agent: &str, text: &str| handle_hub_request(&req("hub_command", serde_json::json!({ "session": session, "agent": agent, "text": text })), None);
        let screen = |w: &str| crate::tmux::capture_pane_plain(&format!("{session}:{w}"), Some(0)).unwrap_or_default();
        let patch = || std::fs::read_to_string(home.join("dsh/profiles/tmm/cordis.patch.yml")).unwrap();

        let r = call(&name, "/model deepseek-v4-pro");
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        assert!(patch().contains("model: \"deepseek-v4-pro\""), "the next turn's profile is the new one at once: {}", patch());
        assert_eq!(crate::projects::registry_get(&name).unwrap().unwrap().model, "deepseek-v4-pro");
        let r = call(&name, "/effort max");
        assert!(r.error.is_none());
        assert!(patch().contains("reasoningEffort: \"max\""));
        let state = home.join("dsh/tmm");
        std::fs::create_dir_all(&state).unwrap();
        std::fs::write(state.join("session"), "session-1").unwrap();
        assert!(call(&name, "/new").error.is_none());
        assert!(state.join("session").exists() && state.join("new").exists(), "/new wrote only the marker; the shell owns the session cleanup");

        // Refused to the caller, nothing typed, nothing changed.
        let bad = call(&name, "/effort medium");
        assert!(bad.error.as_ref().is_some_and(|e| e.message.contains("effort") && e.message.contains(&name)), "{:?}", bad.error.map(|e| e.message));
        assert!(patch().contains("reasoningEffort: \"max\""));

        // Any other /word goes to the pane verbatim, as before; a kiro agent's /model is typed.
        assert!(call(&name, "/compact now").error.is_none());
        assert!(call("kirow", "/model sonnet").error.is_none());
        crate::test_wait::fenced(&format!("{session}:{name}")); crate::test_wait::fenced(&format!("{session}:kirow"));
        let dsh_screen = screen(&name);
        assert!(dsh_screen.contains("/compact now"), "an unknown /word is still typed verbatim: {dsh_screen:?}");
        assert!(!dsh_screen.contains("/model") && !dsh_screen.contains("/effort") && !dsh_screen.contains("/new"), "the app's commands are never typed: {dsh_screen:?}");
        assert!(screen("kirow").contains("/model sonnet"), "kiro is untouched");
        let log = handle_hub_request(&req("hub_log", serde_json::json!({ "session": session, "limit": 20 })), None);
        let bodies: Vec<String> = log.result.unwrap()["messages"].as_array().unwrap().iter().map(|m| m["body"].as_str().unwrap_or("").to_string()).collect();
        assert!(bodies.iter().any(|b| b == &format!("[tmm] /model deepseek-v4-pro → {name}")), "the usual room line: {bodies:?}");
        crate::projects::registry_delete(&name).ok();
    }

    /// Board #411 review: an `all` command where one dsh window is updated and
    /// another is not says both. The answer carries `refused`, the room line names
    /// the window that was not run, and the success is not reported alone.
    #[test]
    fn an_all_command_that_one_window_could_not_apply_says_so() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-an_all_command");
        if unsafe { libc::geteuid() } == 0 {
            eprintln!("skipped: root writes through a read-only directory");
            return;
        }
        use std::os::unix::fs::PermissionsExt;
        crate::projects::tests::use_test_store();
        let session = format!("tmm-cmd-all-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-cmd-all-ws");
        let tag = &uuid::Uuid::new_v4().to_string()[..6];
        let (good, bad) = (format!("allgood{tag}"), format!("allbad{tag}"));
        for n in [&good, &bad] {
            crate::projects::registry_save(&serde_json::json!({ "name": n, "backend": "dsh", "model": "deepseek-flash", "effort": "", "system": "x", "skills": "[]", "mcp": "[]" })).unwrap();
            let def = crate::projects::registry_get(n).unwrap().unwrap();
            let home = ws.join(".tmm/agents").join(n);
            std::fs::create_dir_all(&home).unwrap();
            crate::backends::dsh::render_dsh(&def, n, &home, "x", &[]).unwrap();
            std::fs::write(home.join("launch.json"), serde_json::json!({ "backend": "dsh", "agent_def": n, "team": "" }).to_string()).unwrap();
        }
        let bad_profile = ws.join(".tmm/agents").join(&bad).join("dsh/profiles/tmm");
        let created = server.run(&["new-session", "-d", "-s", &session, "-n", &good, "-c", &ws.to_string_lossy(), "cat"]).is_ok()
            && server.run(&["new-window", "-d", "-t", &session, "-n", &bad, "-c", &ws.to_string_lossy(), "cat"]).is_ok();
        // Taken before the skip check (#61 review R2): new-window is chained into
        // `created`, so a session can exist even when `created` is false.
        let _cleanup = Cleanup(ws.clone());
        if !created {
            eprintln!("no tmux server — skipping");
            let _ = std::fs::remove_dir_all(&ws);
            return;
        }
        crate::projects::adopt(&session, Some("cmd-all-test")).expect("adopt project");
        crate::safe_fs::jam(&bad_profile.join("cordis.patch.yml"));
        let r = handle_hub_request(&req("hub_command", serde_json::json!({ "session": session, "agent": "all", "text": "/effort low" })), None);
        let result = r.result.expect("one window took it, so the call answers");
        assert_eq!(result["sent"], serde_json::json!([good]), "{result}");
        let refused = result["refused"].as_array().unwrap();
        assert!(refused.len() == 1 && refused[0].as_str().unwrap().starts_with(&format!("{bad}: ")), "the window that was not run is in the answer: {result}");
        let log = handle_hub_request(&req("hub_log", serde_json::json!({ "session": session, "limit": 20 })), None);
        let bodies: Vec<String> = log.result.unwrap()["messages"].as_array().unwrap().iter().map(|m| m["body"].as_str().unwrap_or("").to_string()).collect();
        assert!(bodies.iter().any(|b| b.contains("/effort low") && b.contains(&format!("not run for {bad}"))), "the room line names it: {bodies:?}");
        crate::safe_fs::unjam(&bad_profile.join("cordis.patch.yml"));
        for n in [&good, &bad] { crate::projects::registry_delete(n).ok(); }
    }

    /// Board #274: a command an AGENT sends (`tmm send "@bob /compact"`)
    /// is recorded under that agent, never under "human"; `all` reaches every
    /// OTHER managed agent, not the sender's own pane; and a command to
    /// itself is refused before anything is typed. Control: the composer's
    /// call (no `from`) still records as the human.
    #[test]
    fn an_agents_command_names_it_skips_it_and_is_refused_to_itself() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-an_agents_comm");
        crate::projects::tests::use_test_store();
        let session = format!("tmm-cmd-from-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-cmd-from-ws");
        for name in ["lead", "dev"] {
            let home = ws.join(".tmm/agents").join(name);
            std::fs::create_dir_all(&home).unwrap();
            std::fs::write(
                home.join("launch.json"),
                serde_json::json!({ "backend": "kiro", "cmd": format!("kiro-cli chat --agent {name}"), "team": "" }).to_string(),
            )
            .unwrap();
        }
        let created = server.run(&["new-session", "-d", "-s", &session, "-n", "lead", "-c", &ws.to_string_lossy(), "cat"]).is_ok();
        if !created {
            eprintln!("no tmux server — skipping");
            let _ = std::fs::remove_dir_all(&ws);
            return;
        }
        let _cleanup = Cleanup(ws.clone());
        server.run(&["new-window", "-d", "-t", &session, "-n", "dev", "-c", &ws.to_string_lossy(), "cat"]).unwrap();
        crate::projects::adopt(&session, Some("cmd-from-test")).expect("adopt project");
        let call = |params: serde_json::Value| handle_hub_request(&req("hub_command", params), None);
        let one = call(serde_json::json!({ "session": session, "agent": "dev", "text": "/compact", "from": "lead" }));
        let all = call(serde_json::json!({ "session": session, "agent": "all", "text": "/clear", "from": "lead" }));
        let own = call(serde_json::json!({ "session": session, "agent": "lead", "text": "/compact", "from": "lead" }));
        let human = call(serde_json::json!({ "session": session, "agent": "lead", "text": "/effort medium" }));
        crate::test_wait::fenced(&format!("{session}:lead")); crate::test_wait::fenced(&format!("{session}:dev"));
        let lead_text = crate::tmux::capture_pane_plain(&format!("{session}:lead"), Some(0)).unwrap_or_default();
        let dev_text = crate::tmux::capture_pane_plain(&format!("{session}:dev"), Some(0)).unwrap_or_default();
        let room: Vec<(String, String)> = handle_hub_request(&req("hub_log", serde_json::json!({ "session": session })), None)
            .result
            .and_then(|v| v.get("messages").and_then(|m| m.as_array()).cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|m| Some((m.get("from")?.as_str()?.to_string(), m.get("body")?.as_str()?.to_string())))
            .collect();
        assert!(one.error.is_none(), "{:?}", one.error.map(|e| e.message));
        assert_eq!(all.result.as_ref().and_then(|v| v.get("sent")).cloned(), Some(serde_json::json!(["dev"])), "all = everyone but the sender");
        assert!(own.error.as_ref().is_some_and(|e| e.message.contains("cannot send a command to itself")), "{:?}", own.error.map(|e| e.message));
        assert!(human.error.is_none(), "{:?}", human.error.map(|e| e.message));
        assert!(dev_text.contains("/compact") && dev_text.contains("/clear"), "{dev_text:?}");
        assert!(!lead_text.contains("/compact") && !lead_text.contains("/clear"), "nothing typed into the sender: {lead_text:?}");
        assert!(lead_text.contains("/effort medium"), "the human's command still reaches lead: {lead_text:?}");
        assert_eq!(
            room,
            vec![
                ("lead".to_string(), "[tmm] /compact → dev".to_string()),
                ("lead".to_string(), "[tmm] /clear → dev".to_string()),
                ("human".to_string(), "[tmm] /effort medium → lead".to_string()),
            ],
            "one line per command, under its sender; the refused one records nothing"
        );
    }

    /// Board #45 through the real door and a real pane: `when_idle` on a busy
    /// agent types nothing and answers `waiting` with the row id, one room line
    /// saying so under the sender; the turn's end types it alone and says that
    /// too. An idle agent gets it at once, as `sent`. An app-run command
    /// (dsh's `/model`) is refused for `when_idle`, never run behind a turn.
    #[test]
    fn a_when_idle_command_waits_for_the_turn_end_and_is_said_twice() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_when_idle_co");
        crate::projects::tests::use_test_store();
        let session = format!("tmm-whenidle-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-whenidle-ws");
        for (name, backend) in [("lead", "kiro"), ("dev", "kiro"), ("ds", "dsh")] {
            let home = ws.join(".tmm/agents").join(name);
            std::fs::create_dir_all(&home).unwrap();
            std::fs::write(home.join("launch.json"), serde_json::json!({ "backend": backend, "cmd": format!("{backend} {name}"), "team": "" }).to_string()).unwrap();
        }
        let created = server.run(&["new-session", "-d", "-s", &session, "-n", "lead", "-c", &ws.to_string_lossy(), "cat"]).is_ok();
        if !created {
            eprintln!("no tmux server — skipping");
            let _ = std::fs::remove_dir_all(&ws);
            return;
        }
        let _cleanup = Cleanup(ws.clone());
        for name in ["dev", "ds"] {
            server.run(&["new-window", "-d", "-t", &session, "-n", name, "-c", &ws.to_string_lossy(), "cat"]).unwrap();
        }
        crate::projects::adopt(&session, Some("whenidle-test")).expect("adopt project");
        let call = |params: serde_json::Value| handle_hub_request(&req("hub_command", params), None);
        let dev = || crate::tmux::capture_pane_plain(&format!("{session}:dev"), Some(0)).unwrap_or_default();
        let room = || -> Vec<(String, String)> {
            handle_hub_request(&req("hub_log", serde_json::json!({ "session": session })), None).result
                .and_then(|v| v.get("messages").and_then(|m| m.as_array()).cloned()).unwrap_or_default().iter()
                .filter_map(|m| Some((m.get("from")?.as_str()?.to_string(), m.get("body")?.as_str()?.to_string()))).collect()
        };
        crate::projects::telemetry::record_prompt(&session, "dev", "[tmm chat 2026-11-06 07:30] lead: @dev a long task");
        let r = call(serde_json::json!({ "session": session, "agent": "dev", "text": "/compact", "from": "lead", "when_idle": true }));
        let res = r.result.unwrap_or_else(|| panic!("{:?}", r.error.map(|e| e.message)));
        assert_eq!(res["sent"], serde_json::json!([]));
        let id = res["waiting"][0]["id"].as_i64().expect("an id");
        assert_eq!(res["waiting"], serde_json::json!([{ "agent": "dev", "id": id }]));
        crate::test_wait::fenced(&format!("{session}:dev"));
        assert!(!dev().contains("/compact"), "nothing typed into the running turn: {:?}", dev());
        crate::projects::telemetry::record_notification(&session, "dev", "completed");
        crate::projects::delivery::flush(&session, "dev");
        crate::test_wait::fenced(&format!("{session}:dev")); // flush typed before it returned
        assert!(dev().contains("/compact"), "typed at the turn's end: {:?}", dev());
        let idle = call(serde_json::json!({ "session": session, "agent": "dev", "text": "/clear", "from": "lead", "when_idle": true })).result.unwrap();
        assert_eq!((idle["sent"].clone(), idle["waiting"].clone()), (serde_json::json!(["dev"]), serde_json::json!([])), "idle: at once");
        let app = call(serde_json::json!({ "session": session, "agent": "ds", "text": "/model x", "from": "lead", "when_idle": true }));
        assert!(app.error.as_ref().is_some_and(|e| e.message.contains("run by the app at once")), "{:?}", app.error.map(|e| e.message));
        assert_eq!(room(), vec![
            ("lead".to_string(), "[tmm] /compact → dev waits for its turn to end".to_string()),
            ("lead".to_string(), "[tmm] /compact → dev (its turn ended)".to_string()),
            ("lead".to_string(), "[tmm] /clear → dev".to_string()),
        ]);
    }

    /// Board #275: a fired wake is posted ONCE, as its scheduler, and typed
    /// into the scheduler's own pane when it names itself — the one exception
    /// to "never back into the sender". Controls in the same test: an
    /// ordinary `hub_post` from dev to `@dev` types nothing, and a second
    /// fire of the same wake does nothing (claimed).
    #[test]
    fn a_fired_wake_reaches_its_own_sender_once() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_fired_wake_r");
        crate::projects::tests::use_test_store();
        let session = format!("tmm-wake-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-wake-ws");
        for name in ["dev", "lead"] {
            let home = ws.join(".tmm/agents").join(name);
            std::fs::create_dir_all(&home).unwrap();
            std::fs::write(
                home.join("launch.json"),
                serde_json::json!({ "backend": "kiro", "cmd": format!("kiro-cli chat --agent {name}"), "team": "" }).to_string(),
            )
            .unwrap();
        }
        let created = server.run(&["new-session", "-d", "-s", &session, "-n", "dev", "-c", &ws.to_string_lossy(), "cat"]).is_ok();
        if !created {
            eprintln!("no tmux server — skipping");
            let _ = std::fs::remove_dir_all(&ws);
            return;
        }
        let _cleanup = Cleanup(ws.clone());
        server.run(&["new-window", "-d", "-t", &session, "-n", "lead", "-c", &ws.to_string_lossy(), "cat"]).unwrap();
        crate::projects::adopt(&session, Some("wake-test")).expect("adopt project");
        let control = handle_hub_request(&req("hub_post", serde_json::json!({ "session": session, "from": "dev", "body": "@dev note to self now" })), None);
        assert!(control.error.is_none(), "{:?}", control.error.map(|e| e.message));
        let now = crate::projects::now() as i64;
        let add = handle_hub_request(&req("hub_wake_add", serde_json::json!({ "session": session, "from": "dev", "body": "@dev check the build", "due": now })), None);
        let w: crate::projects::store::Wake = serde_json::from_value(add.result.expect("scheduled")).unwrap();
        fire_wake(w.id);
        fire_wake(w.id);
        crate::test_wait::fenced(&format!("{session}:dev")); crate::test_wait::fenced(&format!("{session}:lead")); // fire_wake types before it returns
        let dev = crate::tmux::capture_pane_plain(&format!("{session}:dev"), Some(0)).unwrap_or_default();
        let lead = crate::tmux::capture_pane_plain(&format!("{session}:lead"), Some(0)).unwrap_or_default();
        let room: Vec<(String, String)> = handle_hub_request(&req("hub_log", serde_json::json!({ "session": session })), None)
            .result
            .and_then(|v| v.get("messages").and_then(|m| m.as_array()).cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|m| Some((m.get("from")?.as_str()?.to_string(), m.get("body")?.as_str()?.to_string())))
            .collect();
        assert!(!dev.contains("note to self now"), "an ordinary line is never typed back into its sender: {dev:?}");
        // A kiro pane is typed `＠` for every `@` (board #436).
        assert!(dev.contains("dev: [wake] ＠dev check the build"), "the wake reaches its own sender: {dev:?}");
        // Once: `cat` shows a typed line twice (tty echo + its output), so the
        // count is the delivery row the one typing recorded.
        let owed = crate::projects::telemetry::owed_rows(&session, "dev");
        assert_eq!(owed.len(), 1, "typed once, not per fire: {owed:?}");
        assert!(!lead.contains("[wake]"), "nobody else was addressed: {lead:?}");
        assert_eq!(
            room.iter().filter(|(_, b)| b.starts_with("[wake]")).cloned().collect::<Vec<_>>(),
            vec![("dev".to_string(), "[wake] @dev check the build".to_string())],
            "one room record, at fire time, under its scheduler"
        );
        let list = handle_hub_request(&req("hub_wake_list", serde_json::json!({ "session": session })), None);
        assert_eq!(list.result.unwrap()["wakes"], serde_json::json!([]), "a fired wake is no longer pending");
        // Board #285: a post the CLI found DETACHED from dev's turn (its
        // watcher, left behind) reaches dev too, and @lead as ever.
        let watcher = handle_hub_request(&req("hub_post", serde_json::json!({ "session": session, "from": "dev", "body": "@lead @dev [watcher] job done", "detached": true })), None);
        assert!(watcher.error.is_none(), "{:?}", watcher.error.map(|e| e.message));
        crate::test_wait::fenced(&format!("{session}:dev")); crate::test_wait::fenced(&format!("{session}:lead"));
        let dev = crate::tmux::capture_pane_plain(&format!("{session}:dev"), Some(0)).unwrap_or_default();
        let lead = crate::tmux::capture_pane_plain(&format!("{session}:lead"), Some(0)).unwrap_or_default();
        assert!(dev.contains("dev: ＠lead ＠dev [watcher] job done"), "the detached copy reaches its sender: {dev:?}");
        assert!(lead.contains("dev: ＠lead ＠dev [watcher] job done"), "{lead:?}");
        assert!(!dev.contains("note to self now"), "the in-turn line still did not: {dev:?}");
    }

    /// Board #275 (validator 09:31): a wake follows the project through a
    /// rename. After A → B the list, the card hover and cancel find it under
    /// B; after A → B → C (A no longer resolves) it fires ONCE into the real
    /// pane of the project's current session and room.
    #[test]
    fn a_wake_follows_two_renames_and_fires_once_into_the_real_pane() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_wake_follows");
        crate::projects::tests::use_test_store();
        let tag = uuid::Uuid::new_v4().simple().to_string()[..8].to_string();
        let session = format!("tmm-wren-{tag}");
        let ws = crate::config::test_scratch(&format!("tmm-wren-ws-{tag}"));
        let home = ws.join(".tmm/agents/dev");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(home.join("launch.json"), serde_json::json!({ "backend": "kiro", "cmd": "kiro-cli chat --agent dev", "team": "" }).to_string()).unwrap();
        let created = server.run(&["new-session", "-d", "-s", &session, "-n", "dev", "-c", &ws.to_string_lossy(), "cat"]).is_ok();
        if !created {
            eprintln!("no tmux server — skipping");
            let _ = std::fs::remove_dir_all(&ws);
            return;
        }
        let (b, c) = (format!("tmm-wren-b-{tag}"), format!("tmm-wren-c-{tag}"));
        let _cleanup = Cleanup(ws.clone());
        let _cleanup_b = Cleanup(ws.clone());
        let _cleanup_c = Cleanup(ws.clone());
        crate::projects::adopt(&session, Some("wake-rename-test")).expect("adopt project");
        let id = crate::projects::project_for_session(&session).unwrap().expect("tracked").id;
        let call = |m: &str, params: serde_json::Value| handle_hub_request(&req(m, params), None);
        let now = crate::projects::now() as i64;
        let keep = call("hub_wake_add", serde_json::json!({ "session": session, "from": "lead", "body": "@dev after two renames", "due": now + 3600 }));
        let gone = call("hub_wake_add", serde_json::json!({ "session": session, "from": "lead", "body": "@dev to cancel", "due": now + 3600 }));
        // The sleeper's view, taken BEFORE the renames (validator 09:54): it
        // must not decide where the wake goes.
        let keep: crate::projects::store::Wake = serde_json::from_value(keep.result.expect("scheduled")).unwrap();
        assert_eq!(keep.session, session, "the snapshot says A");
        let gone_id = gone.result.expect("scheduled")["id"].as_i64().unwrap();

        crate::projects::rename(&id, &b).expect("rename to B");
        let listed = call("hub_wake_list", serde_json::json!({ "session": b })).result.unwrap();
        assert_eq!(listed["wakes"].as_array().map(|a| a.len()), Some(2), "B lists both: {listed}");
        let hover = agent_states(&b);
        let dev = hover["agents"].as_array().unwrap().iter().find(|a| a["name"] == "dev").cloned().unwrap();
        assert_eq!(dev["wake"]["from"], "lead", "the card hover still names it: {dev}");
        assert!(call("hub_wake_cancel", serde_json::json!({ "session": b, "id": gone_id, "by": "lead" })).error.is_none(), "cancel in B");

        crate::projects::rename(&id, &c).expect("rename to C");
        assert!(crate::projects::project_for_session(&session).unwrap().is_none(), "A no longer resolves");
        let w = crate::projects::wakes::pending(None).into_iter().find(|w| w.id == keep.id).expect("still pending");
        assert_eq!(w.session, c, "the row followed both renames");
        fire_wake(keep.id);
        fire_wake(keep.id);
        crate::test_wait::fenced(&format!("{c}:dev"));
        let pane = crate::tmux::capture_pane_plain(&format!("{c}:dev"), Some(0)).unwrap_or_default();
        // A kiro pane is typed `＠` for every `@` (board #436); the room keeps `@`.
        assert!(pane.contains("lead: [wake] ＠dev after two renames"), "typed into the real pane: {pane:?}");
        assert_eq!(crate::projects::telemetry::owed_rows(&c, "dev").len(), 1, "once");
        let room: Vec<String> = call("hub_log", serde_json::json!({ "session": c })).result
            .and_then(|v| v.get("messages").and_then(|m| m.as_array()).cloned()).unwrap_or_default()
            .iter().filter_map(|m| m.get("body").and_then(|b| b.as_str()).map(str::to_string)).filter(|b| b.starts_with("[wake]")).collect();
        assert_eq!(room, vec!["[wake] @dev after two renames".to_string()], "one record, in the project's room");
    }

    /// Board #250 (validator 17:35): `hub_command` to `all` where one pane is
    /// in copy-mode and the other is not. The one that took it is recorded
    /// and answered as success; the refused one gets the same immediate plain
    /// warn as a refused chat line (target, reason, command; no deliveries),
    /// its mode kept, nothing typed. A single target that refuses stays an
    /// RPC error — nothing ran, so there is no success to repeat — and warns.
    #[test]
    fn a_command_to_all_with_one_pane_in_copy_mode_warns_for_it_and_runs_the_rest() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_command_to_a");
        crate::projects::tests::use_test_store();
        let session = format!("tmm-copymode-cmd-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-copymode-cmd-ws");
        for name in ["lead", "solo"] {
            let home = ws.join(".tmm/agents").join(name);
            std::fs::create_dir_all(&home).unwrap();
            std::fs::write(
                home.join("launch.json"),
                serde_json::json!({ "backend": "kiro", "cmd": format!("kiro-cli chat --agent {name}"), "team": "" }).to_string(),
            )
            .unwrap();
        }
        let created = server.run(&["new-session", "-d", "-s", &session, "-n", "lead", "-c", &ws.to_string_lossy(), "cat"]).is_ok();
        if !created {
            eprintln!("no tmux server — skipping");
            let _ = std::fs::remove_dir_all(&ws);
            return;
        }
        // The session exists from here on: guard it before any later step
        // can panic (validator, #251 — a failed new-window used to leak it).
        let _cleanup = Cleanup(ws.clone());
        server.run(&["new-window", "-d", "-t", &session, "-n", "solo", "-c", &ws.to_string_lossy(), "cat"]).unwrap();
        crate::projects::adopt(&session, Some("copymode-cmd-test")).expect("adopt project");
        let lead = format!("{session}:lead");
        crate::tmux::run_tmux(&["copy-mode", "-t", &lead]).unwrap();
        let all = handle_hub_request(&req("hub_command", serde_json::json!({ "session": session, "agent": "all", "text": "/compact now" })), None);
        let one = handle_hub_request(&req("hub_command", serde_json::json!({ "session": session, "agent": "lead", "text": "/clear" })), None);
        let still = crate::tmux::pane_in_mode(&lead).unwrap(); // hub_command typed, refused and recorded before it returned
        let warns: Vec<_> = crate::projects::telemetry::recent_events(&session, 0).into_iter().filter(|e| e.kind == "warn").collect();
        let room: Vec<String> = handle_hub_request(&req("hub_log", serde_json::json!({ "session": session })), None)
            .result
            .and_then(|v| v.get("messages").and_then(|m| m.as_array()).cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|m| m.get("body").and_then(|b| b.as_str()).map(str::to_string))
            .collect();
        crate::tmux::run_tmux(&["send-keys", "-t", &lead, "-X", "cancel"]).unwrap();
        crate::test_wait::fenced(&lead); crate::test_wait::fenced(&format!("{session}:solo"));
        let lead_text = crate::tmux::capture_pane_plain(&lead, Some(0)).unwrap_or_default();
        let solo_text = crate::tmux::capture_pane_plain(&format!("{session}:solo"), Some(0)).unwrap_or_default();
        // all: the taker is the success, the refused one is a warn.
        assert!(all.error.is_none(), "{:?}", all.error.map(|e| e.message));
        assert_eq!(all.result.as_ref().and_then(|v| v.get("sent")).cloned(), Some(serde_json::json!(["solo"])));
        assert!(solo_text.contains("/compact now"), "{solo_text:?}");
        // single target, refused: an error, and a warn of its own.
        let err = one.error.expect("a single refused target is an error").message;
        assert!(err.contains("lead: pane is in copy mode"), "{err}");
        assert!(still, "copy-mode is never cancelled for a command");
        assert!(!lead_text.contains("/compact") && !lead_text.contains("/clear"), "nothing typed: {lead_text:?}");
        assert_eq!(room, vec!["[tmm] /compact now → solo".to_string()], "the room records only what ran");
        let texts: Vec<(&str, &str)> = warns.iter().map(|w| (w.window.as_str(), w.text.as_str())).collect();
        assert_eq!(
            texts,
            vec![("lead", "undelivered (pane is in copy mode): /compact now"), ("lead", "undelivered (pane is in copy mode): /clear")],
        );
        assert!(warns.iter().all(|w| w.deliveries.is_empty()), "no delivery reference");
    }

    /// Board #248, on the real delivery path: an in-word `@` (an email, `a@bob`)
    /// types into nobody and is stored with no recipient, while `(@bob)` —
    /// punctuation around a real address — reaches bob.
    #[test]
    fn an_in_word_at_delivers_to_nobody_but_a_bracketed_address_does() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-an_in_word_at");
        crate::projects::tests::use_test_store();
        let session = format!("tmm-inword-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-inword-ws");
        let home = ws.join(".tmm/agents/bob");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(
            home.join("launch.json"),
            serde_json::json!({ "backend": "kiro", "cmd": "kiro-cli chat --agent bob", "team": "" }).to_string(),
        )
        .unwrap();
        let created = server.run(&["new-session", "-d", "-s", &session, "-n", "bob", "-c", &ws.to_string_lossy(), "cat"]).is_ok();
        if !created {
            eprintln!("no tmux server — skipping");
            let _ = std::fs::remove_dir_all(&ws);
            return;
        }
        let _cleanup = Cleanup(ws.clone());
        crate::projects::adopt(&session, Some("inword-test")).expect("adopt project");
        let post = |body: &str| {
            let r = handle_hub_request(&req("hub_post", serde_json::json!({ "session": session, "from": "human", "body": body })), None);
            assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
            r.result.unwrap()
        };
        let email = post("mail me at a@bob.dev or ping a@bob");
        let bracket = post("(@bob) please look");
        crate::test_wait::fenced(&format!("{session}:bob")); // both posts typed before they returned
        let after_email = crate::tmux::capture_pane_plain(&format!("{session}:bob"), Some(0)).unwrap_or_default();
        let after_bracket = crate::tmux::capture_pane_plain(&format!("{session}:bob"), Some(0)).unwrap_or_default();
        assert!(!after_email.contains("mail me"), "an in-word @ types into nobody: {after_email:?}");
        assert_eq!(email.get("to"), Some(&serde_json::json!([])), "and is stored with no recipient: {email}");
        // bob is a kiro pane, typed `＠` for every `@` (board #436).
        assert!(after_bracket.contains("(＠bob) please look"), "a bracketed address reaches bob: {after_bracket:?}");
        assert_eq!(bracket.get("to"), Some(&serde_json::json!(["bob"])), "{bracket}");
    }

    #[test]
    fn mention_delivery_adds_context_only_to_the_team_member() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-mention_delive");
        crate::projects::tests::use_test_store();
        // The guard exists before anything it cleans (#268/#269, validator
        // 12:38): every exit path, a panic included, kills and removes.
        let mut scratch = crate::tmux::Scratch::new("team-context");
        let session = scratch.session("s");
        let ws = std::path::PathBuf::from(scratch.path());
        for (name, team) in [("lead", "content"), ("solo", "")] {
            let home = ws.join(".tmm/agents").join(name);
            std::fs::create_dir_all(&home).unwrap();
            std::fs::write(
                home.join("launch.json"),
                serde_json::json!({
                    "backend": "kiro",
                    "cmd": format!("kiro-cli chat --agent {name}"),
                    "team": team,
                })
                .to_string(),
            )
            .unwrap();
        }
        let created = server.run(&[
                "new-session", "-d", "-s", &session, "-n", "lead", "-c",
                &ws.to_string_lossy(), "cat",
            ]).is_ok();
        if !created {
            eprintln!("no tmux server — skipping");
            return;
        }
        server.run(&["new-window", "-d", "-t", &session, "-n", "solo", "-c", &ws.to_string_lossy(), "cat"]).unwrap();
        crate::projects::adopt(&session, Some("team-context-test")).expect("adopt project");
        let room = project_room(&session).unwrap();
        // Room history BEFORE the current message — the catch-up the team
        // member must receive. Stored routes are what the reconstruction reads.
        rooms::seed_msg(&room, &format!("{room}-1"), 1000, "human", &["lead".into()], "@lead old task");
        rooms::seed_msg(&room, &format!("{room}-2"), 2000, "writer", &["researcher".into()], "@researcher verify");
        rooms::seed_msg(&room, &format!("{room}-3"), 3000, "researcher", &[], "evidence ready");

        let response = handle_hub_request(
            &req("hub_post", serde_json::json!({
                "session": session, "from": "human", "body": "@lead @solo decide",
            })),
            None,
        );
        assert!(response.error.is_none(), "{:?}", response.error.map(|error| error.message));
        crate::test_wait::fenced(&format!("{session}:lead")); crate::test_wait::fenced(&format!("{session}:solo"));
        let lead = crate::tmux::capture_pane_plain(&format!("{session}:lead"), Some(0)).unwrap_or_default();
        let solo = crate::tmux::capture_pane_plain(&format!("{session}:solo"), Some(0)).unwrap_or_default();
        // The panes are kiro panes, typed `＠` for every `@` (board #436); the
        // row below keeps the line as sent.
        assert!(lead.contains("＠lead ＠solo decide"), "lead receives the current request: {lead:?}");
        assert!(lead.contains("[tmm team context"), "team member receives catch-up: {lead:?}");
        assert!(lead.contains("writer -> ＠researcher"), "explicit route is named: {lead:?}");
        assert!(lead.contains("researcher -> ＠writer"), "automatic reply route is named: {lead:?}");
        // What was TYPED (the row), not the pane: `cat` echoes a typed line
        // back a timing-dependent number of times.
        let typed_lead = crate::projects::telemetry::owed_rows(&session, "lead").into_iter().next().expect("lead's row").line;
        assert_eq!(typed_lead.matches("@lead @solo decide").count(), 1, "the current message is not part of its own catch-up: {typed_lead}");
        assert!(solo.contains("＠lead ＠solo decide"), "solo receives the current request: {solo:?}");
        assert!(!solo.contains("[tmm team context"), "solo stays one-line: {solo:?}");
        // Each typed line names the message it carries (board #249), so its
        // echo can mark that message delivered on any client.
        let id = response.result.as_ref().and_then(|m| m.get("id")).and_then(|v| v.as_str()).unwrap().to_string();
        let owed = crate::projects::telemetry::owed_message_ids(&session);
        assert_eq!(owed, vec![id.clone(), id], "one row per typed pane, each naming the message");

        // Board #279: the team member reads the context FIRST and the ask
        // LAST; its one echo (what kiro submits: the typed text) settles its
        // row, the stored prompt shows the ask first, and the solo line's
        // row stays owed.
        let ctx_at = lead.find("[tmm team context").unwrap();
        let ask_at = lead.find("[tmm chat ").unwrap();
        assert!(ctx_at < ask_at, "context before the ask in the pane: {lead:?}");
        let typed = typed_lead;
        assert!(typed.starts_with("[tmm team context") && typed.ends_with("human: @lead @solo decide"), "{typed}");
        assert!(crate::projects::telemetry::record_prompt(&session, "lead", &typed), "one echo, one receipt");
        assert!(crate::projects::telemetry::owed_rows(&session, "lead").is_empty());
        assert_eq!(crate::projects::telemetry::owed_rows(&session, "solo").len(), 1, "solo's own row is untouched");
        let stored = crate::projects::telemetry::recent_events(&session, 0).into_iter().rfind(|e| e.kind == "prompt").unwrap();
        assert!(stored.text.starts_with("[tmm chat ") && stored.text.contains("@lead @solo decide"), "stored ask first: {}", stored.text);
        assert_eq!(stored.deliveries.len(), 1, "the receipt names the row");
    }

    /// A Board reply is first persisted, then delivered into the assigned
    /// managed pane. This real-tmux edge pins the part a pure decision test
    /// cannot: the note actually reaches INPUT through `deliver_chat_line`.
    #[test]
    fn a_board_reply_is_persisted_and_typed_into_the_assignees_pane() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_board_reply");
        crate::projects::tests::use_test_store();
        let session = format!("tmm-board-reply-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-board-reply-ws");
        let home = ws.join(".tmm/agents/dev");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(
            home.join("launch.json"),
            r#"{"backend":"kiro","cmd":"kiro-cli chat --agent dev"}"#,
        )
        .unwrap();
        let created = server.run(&[
                "new-session", "-d", "-s", &session, "-n", "dev", "-c",
                &ws.to_string_lossy(), "cat",
            ]).is_ok();
        if !created {
            eprintln!("no tmux server — skipping");
            let _ = std::fs::remove_dir_all(&ws);
            return;
        }
        // Torn down on drop, also when an assertion fails part-way (board #61).
        let _teardown = Cleanup(ws.clone());
        crate::projects::adopt(&session, Some("board-reply-test")).expect("adopt test project");
        let issue_id = crate::projects::board_save(
            &session,
            None,
            Some("Retry edge"),
            Some("Keep the receipt semantics"),
            None,
            Some("dev"),
            "human",
        )
        .unwrap();

        let r = handle_hub_request(
            &req("hub_board_note", serde_json::json!({
                "session": session, "id": issue_id, "who": "human",
                "body": "Please cover the restart case",
            })),
            None,
        );
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));

        let issue = crate::projects::board_get(&session, issue_id).unwrap();
        assert_eq!(issue["notes"][0]["body"], "Please cover the restart case");
        crate::test_wait::fenced(&format!("{session}:dev")); // the note was typed before hub_board_note returned
        let pane = crate::tmux::capture_pane_plain(&format!("{session}:dev"), Some(0)).unwrap_or_default();
        assert!(pane.contains(&format!("[board #{issue_id} reply] Retry edge")), "pane: {pane:?}");
        assert!(pane.contains("Please cover the restart case"), "pane: {pane:?}");

    }

    /// Board #42 AC1 (the transition): two notes land before the assignee
    /// reads either. Each typed notice names ITS note, and that number reads
    /// back exactly that note — "the last note" would be the second one for
    /// both.
    #[test]
    fn each_reply_notice_names_the_exact_note_even_when_another_lands_first() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-each_reply_not");
        crate::projects::tests::use_test_store();
        let session = format!("tmm-note-ref-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-note-ref-ws");
        let home = ws.join(".tmm/agents/dev");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(home.join("launch.json"), r#"{"backend":"kiro","cmd":"kiro-cli chat --agent dev"}"#).unwrap();
        let created = server.run(&["new-session", "-d", "-s", &session, "-n", "dev", "-c", &ws.to_string_lossy(), "cat"]).is_ok();
        if !created {
            eprintln!("no tmux server — skipping");
            let _ = std::fs::remove_dir_all(&ws);
            return;
        }
        // Torn down on drop, also when an assertion fails part-way.
        let _teardown = Cleanup(ws.clone());
        crate::projects::adopt(&session, Some("note-ref-test")).expect("adopt test project");
        let id = crate::projects::board_save(&session, None, Some("Ref"), Some("b"), None, Some("dev"), "orchestrator").unwrap();
        for (who, body) in [("validator", "SHIP at abc123"), ("reviewer", "P1: the cap is silent")] {
            let r = handle_hub_request(
                &req("hub_board_note", serde_json::json!({ "session": session, "id": id, "who": who, "body": body })),
                None,
            );
            assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        }
        let lines: Vec<String> = crate::projects::telemetry::owed_rows(&session, "dev")
            .into_iter()
            .map(|r| r.line)
            .filter(|l| l.contains(&format!("[board #{id} reply]")))
            .collect();
        assert_eq!(lines.len(), 2, "{lines:?}");
        let issue = crate::projects::board_get(&session, id).unwrap();
        for (line, want) in lines.iter().zip(["SHIP at abc123", "P1: the cap is silent"]) {
            let n: i64 = line.split(" --note ").nth(1).and_then(|t| t.split('`').next()).and_then(|t| t.parse().ok())
                .unwrap_or_else(|| panic!("the notice names a note number: {line}"));
            let note = issue["notes"].as_array().unwrap().iter().find(|x| x["n"] == n).expect("that note exists");
            assert_eq!(note["body"], want, "{line}");
        }
    }

    /// Board #42 AC3 (the transition): a SHIP is TWO events, a note and then
    /// a move to review. Each recipient gets each meaning exactly once: the
    /// note's text once (in its own notice), and the move once. The review
    /// handoff names the note by number instead of quoting it again, because
    /// the reporter is a declared party of that note and already got it. On
    /// an issue its assignee also filed, one status change is ONE line.
    #[test]
    fn a_ship_reaches_each_party_with_each_meaning_exactly_once() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_ship_reaches");
        crate::projects::tests::use_test_store();
        let session = format!("tmm-ship-once-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-ship-once-ws");
        for name in ["dev", "lead"] {
            let home = ws.join(".tmm/agents").join(name);
            std::fs::create_dir_all(&home).unwrap();
            std::fs::write(home.join("launch.json"), format!(r#"{{"backend":"kiro","cmd":"kiro-cli chat --agent {name}"}}"#)).unwrap();
        }
        let created = server.run(&["new-session", "-d", "-s", &session, "-n", "dev", "-c", &ws.to_string_lossy(), "cat"]).is_ok();
        if !created {
            eprintln!("no tmux server — skipping");
            let _ = std::fs::remove_dir_all(&ws);
            return;
        }
        // Torn down on drop, taken before any other step that can fail (#61).
        let _teardown = Cleanup(ws.clone());
        server.run(&["new-window", "-d", "-t", &session, "-n", "lead", "-c", &ws.to_string_lossy(), "cat"]).unwrap();
        crate::projects::adopt(&session, Some("ship-once-test")).expect("adopt test project");
        let call = |method: &str, params: serde_json::Value| {
            let r = handle_hub_request(&req(method, params), None);
            assert!(r.error.is_none(), "{method}: {:?}", r.error.map(|e| e.message));
        };
        let lines = |window: &str, id: i64| -> Vec<String> {
            crate::projects::telemetry::owed_rows(&session, window)
                .into_iter()
                .map(|r| r.line)
                .filter(|l| l.contains(&format!("[board #{id}")))
                .collect()
        };
        let ship = |id: i64, text: &str| {
            call("hub_board_save", serde_json::json!({ "session": session, "id": id, "status": "doing", "who": "dev" }));
            call("hub_board_note", serde_json::json!({ "session": session, "id": id, "who": "validator", "body": text }));
            call("hub_board_save", serde_json::json!({ "session": session, "id": id, "status": "review", "who": "validator" }));
        };

        // 1. lead filed it, dev holds it, validator says SHIP and moves it.
        let id = crate::projects::board_save(&session, None, Some("Ship"), Some("b"), None, Some("dev"), "lead").unwrap();
        ship(id, "SHIP at abc123: all green");
        let lead = lines("lead", id);
        assert_eq!(lead.iter().filter(|l| l.contains("SHIP at abc123")).count(), 1, "the note's text reaches the reporter once: {lead:?}");
        let review: Vec<&String> = lead.iter().filter(|l| l.contains(&format!("[board #{id} review]"))).collect();
        assert_eq!(review.len(), 1, "{lead:?}");
        assert!(review[0].contains(&format!("note 1 (`tmm board show {id} --note 1`)")), "the handoff names the note: {}", review[0]);
        assert_eq!(lead.len(), 2, "the note and the handoff, nothing else: {lead:?}");
        let dev = lines("dev", id);
        assert_eq!(dev.iter().filter(|l| l.contains("SHIP at abc123")).count(), 1, "{dev:?}");
        assert_eq!(dev.iter().filter(|l| l.contains("status doing → review")).count(), 1, "{dev:?}");
        assert_eq!(dev.len(), 2, "{dev:?}");

        // 2. dev filed AND holds it: the move is one line, not a handoff
        //    plus a change notice for the same status change.
        let own = crate::projects::board_save(&session, None, Some("Own"), Some("b"), None, Some("dev"), "dev").unwrap();
        ship(own, "SHIP at def456");
        let dev = lines("dev", own);
        assert_eq!(dev.iter().filter(|l| l.contains("SHIP at def456")).count(), 1, "{dev:?}");
        assert_eq!(dev.iter().filter(|l| l.contains(&format!("[board #{own} review]"))).count(), 1, "{dev:?}");
        assert_eq!(dev.len(), 2, "one note line and one handoff, no second line for the same move: {dev:?}");
    }

    /// `--notify` (board #507) records the note and announces it in ONE call,
    /// in that order, and the announcement REPLACES the issue's own reply
    /// notice for the names it carries — one note is one line per recipient.
    /// The flagless call is left exactly as it was.
    #[test]
    fn a_notified_note_announces_once_and_leaves_the_flagless_note_alone() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_notified_not");
        crate::projects::tests::use_test_store();
        let session = format!("tmm-note-notify-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-note-notify-ws");
        // `qa` is DECLARED and has no window: a stopped teammate.
        for name in ["dev", "lead", "qa"] {
            let home = ws.join(".tmm/agents").join(name);
            std::fs::create_dir_all(&home).unwrap();
            std::fs::write(
                home.join("launch.json"),
                format!(r#"{{"backend":"kiro","cmd":"kiro-cli chat --agent {name}"}}"#),
            )
            .unwrap();
        }
        let created = server.run(&["new-session", "-d", "-s", &session, "-n", "dev", "-c", &ws.to_string_lossy(), "cat"]).is_ok();
        if !created {
            eprintln!("no tmux server — skipping");
            let _ = std::fs::remove_dir_all(&ws);
            return;
        }
        // Torn down on drop, taken before any other step that can fail (board
        // #61: a trailing kill-session, then a failing new-window, left it).
        let _teardown = Cleanup(ws.clone());
        server.run(&["new-window", "-d", "-t", &session, "-n", "lead", "-c", &ws.to_string_lossy(), "cat"]).unwrap();
        crate::projects::adopt(&session, Some("note-notify-test")).expect("adopt test project");
        let id = crate::projects::board_save(&session, None, Some("Notify"), Some("b"), None, Some("dev"), "human").unwrap();

        // 1. No flag: the answer and the reply notice are what they have
        //    always been. The assignee hears about it once.
        let plain = handle_hub_request(
            &req("hub_board_note", serde_json::json!({
                "session": session, "id": id, "who": "validator", "body": "first note",
            })),
            None,
        );
        assert!(plain.error.is_none(), "{:?}", plain.error.map(|e| e.message));
        assert_eq!(plain.result.unwrap(), serde_json::json!({ "ok": true }), "the flagless answer gains no field");
        let dev_rows = |marker: &str| {
            crate::projects::telemetry::owed_rows(&session, "dev")
                .into_iter()
                .filter(|r| r.line.contains(marker))
                .count()
        };
        assert_eq!(dev_rows(&format!("[board #{id} reply]")), 1, "the assignee's own notice still fires");

        // 2. With `--notify @dev @human @qa`: the note is stored, the room
        //    row exists, delivery was ATTEMPTED for the one live pane only —
        //    `human` is recorded, the stopped `qa` is reported offline — and
        //    the assignee gets the announcement INSTEAD of a second reply
        //    notice for this note.
        let notified = handle_hub_request(
            &req("hub_board_note", serde_json::json!({
                "session": session, "id": id, "who": "validator", "body": "second note",
                "notify": ["dev", "human", "qa"],
            })),
            None,
        );
        assert!(notified.error.is_none(), "{:?}", notified.error.map(|e| e.message));
        let answer = notified.result.unwrap();
        assert_eq!(answer["note"], "stored");
        assert_eq!(answer["room"]["state"], "recorded");
        assert!(answer["room"]["seq"].as_i64().is_some(), "the room row is named by its seq: {answer}");
        assert_eq!(answer["recipients"], serde_json::json!(["dev", "human", "qa"]));
        assert_eq!(answer["announce"]["attempted"], serde_json::json!(["dev"]), "only the pane that was found: {answer}");
        assert_eq!(answer["offline"], serde_json::json!([{ "name": "qa", "why": "stopped" }]), "{answer}");
        // The word the answer must NOT carry (review P1-C): an attempt is not
        // a delivery, and nothing here claims one.
        assert!(!answer.to_string().contains("notified"), "{answer}");

        // Both notes are on the card, in order.
        let issue = crate::projects::board_get(&session, id).unwrap();
        assert_eq!(issue["notes"][0]["body"], "first note");
        assert_eq!(issue["notes"][1]["body"], "second note");

        // The announcement is in the ROOM — the half the pane notice never
        // had — as a plain mention line with no bracket marker.
        let room = project_room(&session).unwrap();
        let page = crate::projects::rooms::history_page(&room, None, 50);
        let posted = page["messages"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|m| m["body"].as_str())
            .find(|b| b.contains("second note"))
            .expect("the announcement is recorded in the room");
        assert_eq!(posted, format!("@dev @human @qa board #{id} note 2: second note (tmm board show {id} --note 2)"));
        assert!(!posted.contains("[board #"), "a plain mention line, not a bracket shape");

        // The DEDUPE: still exactly one reply notice for the first note, and
        // none for the second — the announcement is the assignee's one line.
        assert_eq!(dev_rows(&format!("[board #{id} reply]")), 1, "no second reply notice beside the announcement");
        assert_eq!(dev_rows("second note"), 1, "the assignee's one line for this note is the announcement");

        // 3. A live pane that REFUSES the line (copy mode, #250) was found,
        //    so it is ATTEMPTED — not offline, and nothing claims it landed.
        crate::tmux::run_tmux(&["copy-mode", "-t", &format!("{session}:lead")]).unwrap();
        let refused = handle_hub_request(
            &req("hub_board_note", serde_json::json!({
                "session": session, "id": id, "who": "validator", "body": "third note", "notify": ["lead"],
            })),
            None,
        );
        let refused = refused.result.expect("a refusing pane is not an error");
        assert_eq!(refused["announce"]["attempted"], serde_json::json!(["lead"]), "{refused}");
        assert!(refused.get("offline").is_none(), "a live pane in copy mode is not offline: {refused}");
        for word in ["notified", "delivered", "typed"] {
            assert!(!refused.to_string().contains(word), "{word}: {refused}");
        }
    }
    #[test]
    fn stopping_a_managed_agent_kills_the_window_and_says_so() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-stopping_a_man");
        crate::projects::tests::use_test_store();
        let session = format!("tmm-stop-{}", std::process::id());
        let ws = crate::config::test_scratch("tmm-stop-ws");
        std::fs::create_dir_all(ws.join(".tmm/agents/dev")).unwrap();
        std::fs::write(ws.join(".tmm/agents/dev/launch.json"), "{}").unwrap();
        // Start it IN the workspace: `adopt` derives the project path from the
        // panes' cwd, so this is what makes managed_home resolve to <ws>/.tmm.
        let created = server.run(&["new-session", "-d", "-s", &session, "-n", "dev", "-c",
                   &ws.to_string_lossy(), "sleep 60"]).is_ok();
        if !created {
            eprintln!("no tmux server — skipping");
            return;
        }
        // Torn down on drop, also when an assertion fails part-way (board #61).
        let _teardown = Cleanup(ws.clone());
        // A project must claim the session for managed_home to resolve.
        let created_project = crate::projects::adopt(&session, Some("stop-test")).is_ok();

        let r = handle_hub_request(
            &req("hub_agent_stop", serde_json::json!({ "session": session, "agent": "dev" })),
            None,
        );
        if !created_project {
            eprintln!("could not adopt a project — skipping the positive half");
        } else {
            assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
            let panes = crate::tmux::list_panes(&session).unwrap_or_default();
            assert!(!panes.iter().any(|p| p.window_name == "dev"), "the window is gone");
            let msgs = rooms::history_page(&project_room(&session).unwrap(), None, 10);
            let msgs = msgs["messages"].as_array().unwrap();
            assert!(
                msgs.iter().any(|m| m["body"].as_str().unwrap_or("").contains("[tmm] stopped dev")),
                "the room records it: {msgs:?}"
            );
            // Board #422: the Stop is a durable intent a reboot restore honours.
            let project = crate::projects::project_for_session(&session).unwrap().unwrap();
            let intents = crate::projects::tests::restore_intents();
            assert!(intents.stopped.contains(&(project.id.clone(), "dev".to_string())), "the stop is on record");
            // A start that FAILS keeps the Stop it found (P1-A): this recipe
            // names no backend, so neither the resume nor the respawn launches.
            let r = handle_hub_request(&req("hub_agent_restart", serde_json::json!({ "session": session, "agent": "dev" })), None);
            assert!(r.error.is_some(), "the start failed");
            assert!(crate::projects::tests::restore_intents().stopped.contains(&(project.id, "dev".to_string())), "a failed start keeps the mark");
        }
    }

    /// Board #38 (validator 01:43, on #29; reproduced on main 2ebb04d6 with
    /// codex 0.166.0): a restart mid-turn never closed the turn. The killed CLI
    /// sends no Stop, so the window stayed `running` and a queue-mode agent held
    /// every later line, across further restarts too. Through the REAL restart
    /// RPC: a turn is open, a line is held behind it, the agent is restarted.
    /// The fake CLI paints codex's ready marker 1 s after it starts (codex
    /// measured: a line typed at +0 s sat unsent, at +1 s it submitted) and
    /// prints `SUBMIT:<line>` for each Enter. After the restart the window is
    /// idle, not running, and the held line is typed ONCE, after the marker.
    /// Then the "Stop never arrived" case: a second restart with nothing open
    /// records no extra end.
    #[test]
    fn a_restart_mid_turn_ends_the_turn_and_its_held_line_reaches_the_new_cli_once() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_restart_mid");
        crate::projects::tests::use_test_store();
        let session = format!("tmm-restart-turn-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-restart-turn-ws");
        let home = ws.join(".tmm/agents/dev");
        std::fs::create_dir_all(&home).unwrap();
        let fake = ws.join("cli.py");
        std::fs::write(&fake, "\
import os, sys, time, tty
tty.setraw(0)
started = time.time()
time.sleep(1.0)  # // grace: nothing may be typed before the ready marker; the fake boots 1 s, as codex was measured (+0 s sat unsent, +1 s submitted)
# A RESUMED codex (round 1, validator P1-a): no banner, only the empty
# composer's placeholder.
sys.stdout.write('\\u203a Ask Codex to do anything\\r\\n'); sys.stdout.flush()
buf = b''
while True:
    c = os.read(0, 1)
    if c == b'\\r':
        sys.stdout.write('SUBMIT:%.1f:' % (time.time() - started) + buf.decode('utf-8', 'replace') + '\\r\\n'); sys.stdout.flush()
        buf = b''
    else:
        buf += c
").unwrap();
        let cmd = format!("exec -a codex python3 {}", fake.display());
        crate::projects::spawn::LaunchRecipe {
            backend: "codex", env: &[], cmd: &cmd, spawned_by: "", team: None, agent_def: "", member: "", from_member: "", input_mode: "queue",
        }.write(&home).unwrap();
        let created = server.run(&["new-session", "-d", "-x", "200", "-y", "50", "-s", &session, "-n", "dev", "-c", &ws.to_string_lossy(), &format!("bash -c '{cmd}'")]).is_ok();
        if !created {
            eprintln!("no tmux server — skipping");
            let _ = std::fs::remove_dir_all(&ws);
            return;
        }
        let _cleanup = Cleanup(ws.clone());
        crate::tmux::new_named_window(&session, "keep", &ws.to_string_lossy()).unwrap();
        crate::projects::adopt(&session, Some("restart-turn-test")).expect("adopt project");
        let target = format!("{session}:dev");
        let screen = || crate::tmux::capture_pane_plain(&target, Some(200)).unwrap_or_default();
        let submits = || screen().lines().filter(|l| l.starts_with("SUBMIT:")).map(str::to_string).collect::<Vec<_>>();
        let state = || crate::projects::telemetry::derive(&session, "dev", 0).state;

        // A turn is open (its prompt, no Stop), and a line is held behind it.
        crate::projects::telemetry::record_prompt(&session, "dev", "[tmm chat 2026-11-06 01:50] human: @dev a long task");
        assert_eq!(state(), "running");
        let call = |m: &str, params: serde_json::Value| handle_hub_request(&req(m, params), None);
        let r = call("hub_post", serde_json::json!({ "session": session, "from": "lead", "body": "@dev reply only BETAWORD" }));
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        assert_eq!(crate::projects::telemetry::held_rows(&session, "dev").len(), 1, "held behind the open turn");

        // Round 1, validator P1-b: an open Hub reads the feed every 0.5 s, and
        // each read is a flush trigger. During the respawn none may type.
        let stop_poll = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let poller = {
            let (stop, session) = (stop_poll.clone(), session.clone());
            std::thread::spawn(move || while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                crate::projects::delivery::flush_idle(&session);
                std::thread::sleep(std::time::Duration::from_millis(100)); // wait: the next simulated Hub feed read (a flush trigger), every 100 ms until the test stops the poller
            })
        };
        let r = call("hub_agent_restart", serde_json::json!({ "session": session, "agent": "dev" }));
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        assert_ne!(state(), "running", "the killed CLI's turn is over");
        crate::test_wait::until_saying("the held line reaches the new CLI", std::time::Duration::from_millis(15000), || submits().iter().any(|l| l.contains("BETAWORD")), || format!("{:?}", screen()));
        let typed = submits();
        assert_eq!(typed.iter().filter(|l| l.contains("BETAWORD")).count(), 1, "once: {typed:?}");
        // A real codex echoes what it submitted (its UserPromptSubmit); the fake has no hook,
        // so the test sends it. Unechoed, the next kill would report it "may be lost" (board #41).
        let submitted = typed.iter().find(|l| l.contains("BETAWORD")).unwrap().splitn(3, ':').nth(2).unwrap().trim_end().to_string();
        assert!(crate::projects::telemetry::record_prompt(&session, "dev", &submitted), "the echo settles its row");
        crate::projects::telemetry::record_notification(&session, "dev", "completed");
        let at: f64 = typed[0].split(':').nth(1).unwrap().parse().unwrap();
        assert!(at >= 1.0, "after the ready marker, never into the booting CLI, though the feed was read throughout: {typed:?}");
        stop_poll.store(true, std::sync::atomic::Ordering::Relaxed);
        poller.join().unwrap();
        assert!(crate::projects::telemetry::held_rows(&session, "dev").is_empty(), "nothing held any more");
        std::thread::sleep(std::time::Duration::from_millis(1500)); // grace: no trigger may type the line twice; nothing is held and the poller is joined (above); 1500 ms spans three start-watch polls (unmeasured; first in this file at 5efaea94, 2026-11-06)
        assert_eq!(submits().len(), 1, "nothing typed twice: {:?}", screen());

        // "Stop never arrived", then restarted again: nothing is open now, so
        // the second restart records no end of its own.
        let ends = || crate::projects::telemetry::recent_events(&session, 0).into_iter().filter(|e| e.kind == "notif" && e.text == "interrupted").count();
        let before = ends();
        let r = call("hub_agent_restart", serde_json::json!({ "session": session, "agent": "dev" }));
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        assert_eq!(ends(), before, "an idle restart writes no turn end");
        assert_ne!(state(), "running");
    
        // Orchestrator's condition (3): a STOP mid-turn ends the turn too, and
        // KEEPS what was held; the next Start types it on the same ready edge.
        crate::test_wait::until("the idle restart's start is released", std::time::Duration::from_secs(15), || !crate::projects::delivery::is_starting(&session, "dev"));
        crate::projects::telemetry::record_prompt(&session, "dev", "[tmm chat 2026-11-06 02:00] human: @dev another long task");
        let r = call("hub_post", serde_json::json!({ "session": session, "from": "lead", "body": "@dev reply only GAMMAWORD" }));
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        assert_eq!(crate::projects::telemetry::held_rows(&session, "dev").len(), 1);
        let r = call("hub_agent_stop", serde_json::json!({ "session": session, "agent": "dev" }));
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        assert_ne!(state(), "running", "a stop ends the turn as well");
        assert_eq!(crate::projects::telemetry::held_rows(&session, "dev").len(), 1, "a stop keeps the held line");
        let r = call("hub_agent_restart", serde_json::json!({ "session": session, "agent": "dev" }));
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        crate::test_wait::until_saying("the next start types it", std::time::Duration::from_millis(15000), || submits().iter().any(|l| l.contains("GAMMAWORD")), || format!("{:?}", screen()));
        assert_eq!(submits().iter().filter(|l| l.contains("GAMMAWORD")).count(), 1);
        assert!(crate::projects::telemetry::held_rows(&session, "dev").is_empty());
    }

    /// The running hub a restart's drain consumes for (#41), unregistered with the case.
    struct RunningHub;
    impl Drop for RunningHub {
        fn drop(&mut self) {
            crate::agent_notifications::unregister_for_test();
        }
    }

    /// Board #41's rig (builder, 02:26 on #38: a line typed into a BUSY CLI sits in the old
    /// CLI's own buffer, and a restart lost it): a fake CLI under the real restart RPC that
    /// paints `ready` 1 s after it starts and prints `SUBMIT:<line>` for each Enter, a turn
    /// open, and a line from `lead` typed into it (claude: a row; kiro steer: a steered event).
    /// A running hub is registered so the restart's drain has an inbox to read.
    #[allow(clippy::type_complexity)]
    fn restart_inflight_case(server: &crate::tmux::test_support::PrivateTmux, backend: &str, input_mode: &str, ready: &str, word: &str) -> Option<(String, std::path::PathBuf, Box<dyn Fn() -> Vec<String>>, RunningHub)> {
        crate::projects::tests::use_test_store();
        crate::projects::telemetry::PERSIST_IN_TEST.with(|p| p.set(true));
        let session = format!("tmm-inflight-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-inflight-ws");
        let home = ws.join(".tmm/agents/dev");
        std::fs::create_dir_all(&home).unwrap();
        let fake = ws.join("cli.py");
        std::fs::write(&fake, format!("\
import os, sys, time, tty
tty.setraw(0)
time.sleep(1.0)  # // grace: nothing may be typed before the ready line; the fake boots 1 s, as the rig doc says
sys.stdout.write({paint:?} + '\\r\\n'); sys.stdout.flush()
buf = b''
while True:
    c = os.read(0, 1)
    if c == b'\\r':
        sys.stdout.write('SUBMIT:' + buf.decode('utf-8', 'replace') + '\\r\\n'); sys.stdout.flush()
        buf = b''
    else:
        buf += c
", paint = crate::projects::foreground::test_ready_paint(backend, ready))).unwrap();
        let cmd = format!("exec -a {backend} python3 {}", fake.display());
        crate::projects::spawn::LaunchRecipe {
            backend, env: &[], cmd: &cmd, spawned_by: "", team: None, agent_def: "", member: "", from_member: "", input_mode,
        }.write(&home).unwrap();
        let created = server.run(&["new-session", "-d", "-x", "200", "-y", "50", "-s", &session, "-n", "dev", "-c", &ws.to_string_lossy(), &format!("bash -c '{cmd}'")]).is_ok();
        if !created {
            eprintln!("no tmux server — skipping");
            let _ = std::fs::remove_dir_all(&ws);
            return None;
        }
        crate::tmux::new_named_window(&session, "keep", &ws.to_string_lossy()).unwrap();
        crate::projects::adopt(&session, Some("inflight-test")).expect("adopt project");
        let target = format!("{session}:dev");
        let screen = move || crate::tmux::capture_pane_plain(&target, Some(200)).unwrap_or_default();
        crate::test_wait::until_saying("the first CLI is up", std::time::Duration::from_millis(10000), || screen().contains(ready), || format!("{:?}", screen()));
        // A turn is open, and a line is typed into it (claude: a row; kiro
        // steer: a steered event, no row).
        crate::projects::telemetry::record_prompt(&session, "dev", "[tmm chat 2026-11-06 07:20] human: @dev a long task");
        assert_eq!(crate::projects::telemetry::derive(&session, "dev", 0).state, "running");
        // Start of a second, so a case that restarts at once does so within the same second.
        while std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().subsec_millis() > 100 {
            std::thread::sleep(std::time::Duration::from_millis(10)); // wait: the wall clock enters the first 100 ms of a second, so a case that restarts at once stays in it
        }
        let r = handle_hub_request(&req("hub_post", serde_json::json!({ "session": session, "from": "lead", "body": format!("@dev reply only {word}") })), None);
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        let s2 = screen.clone();
        crate::test_wait::until_saying("typed into the OLD CLI", std::time::Duration::from_millis(5000), || s2().lines().any(|l| l.starts_with("SUBMIT:") && l.contains(word)), || format!("{:?}", s2()));
        assert!(crate::projects::telemetry::held_rows(&session, "dev").is_empty(), "typed, not held");
        let submits: Box<dyn Fn() -> Vec<String>> = Box::new(move || screen().lines().filter(|l| l.starts_with("SUBMIT:")).map(str::to_string).collect());
        crate::agent_notifications::AgentNotificationHub::load_at(ws.join("notifications")).register();
        Some((session, ws, submits, RunningHub))
    }

    /// Board #41 final (orchestrator's call past the cap, 10:44): a line typed to the old CLI
    /// and not confirmed is NEVER typed again, by a restart or by the Start after a Stop. It is
    /// reported once ("may be lost") in the same commit that retires its row, so the
    /// unconfirmed sweep has nothing left to say twice.
    #[test]
    fn a_busy_line_that_never_echoed_is_reported_once_and_never_retyped() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_busy_line_th");
        let Some((session, ws, submits, _hub)) = restart_inflight_case(&server, "claude", "", "bypass permissions on", "CLAUDEWORD") else { return };
        let _cleanup = Cleanup(ws);
        let target = format!("{session}:dev");
        let ready = || crate::tmux::capture_pane_plain(&target, Some(200)).unwrap_or_default().contains("bypass permissions on");
        let lost = || rooms::history_page(&project_room(&session).unwrap(), None, 50)["messages"].as_array().unwrap().iter()
            .filter_map(|m| m["body"].as_str()).filter(|b| b.contains("may be lost")).map(str::to_string).collect::<Vec<_>>();
        assert_eq!(crate::projects::telemetry::pending_receipts(&session, "dev").len(), 1, "claude owes an echo: a row");
        let r = handle_hub_request(&req("hub_agent_restart", serde_json::json!({ "session": session, "agent": "dev" })), None);
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        crate::test_wait::until_saying("the restarted CLI shows ready", std::time::Duration::from_millis(15000), || ready(), String::new);
        assert!(crate::projects::telemetry::pending_receipts(&session, "dev").is_empty() && crate::projects::telemetry::held_rows(&session, "dev").is_empty(), "retired, not held");
        assert_eq!(lost().len(), 1, "{:?}", lost());
        assert!(lost()[0].contains("lead's message"), "names the sender: {:?}", lost());
        std::thread::sleep(std::time::Duration::from_millis(1500)); // grace: the released start's flush must not retype the retired line, whose record is asserted above; 1500 ms spans three of the start watch's 500 ms polls after ready (unmeasured; first in this file at 438a5946, 2026-11-06)
        assert!(!submits().iter().any(|l| l.contains("CLAUDEWORD")), "never typed again: {:?}", submits());
        crate::projects::telemetry::backdate_deliveries_for_test(&session, 600);
        assert!(crate::projects::delivery::report_unconfirmed(&session).is_empty(), "the sweep has nothing to say twice");

        // A STOP the same way: reported once, and the next Start types nothing of it.
        crate::projects::telemetry::record_prompt(&session, "dev", "[tmm chat 2026-11-06 10:50] human: @dev another task");
        let r = handle_hub_request(&req("hub_post", serde_json::json!({ "session": session, "from": "lead", "body": "@dev reply only STOPWORD" })), None);
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        crate::test_wait::until_saying("typed into the busy CLI", std::time::Duration::from_millis(5000), || submits().iter().any(|l| l.contains("STOPWORD")), || format!("{:?}", submits()));
        let r = handle_hub_request(&req("hub_agent_stop", serde_json::json!({ "session": session, "agent": "dev" })), None);
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        assert_eq!(lost().len(), 2, "the stop reports it: {:?}", lost());
        assert!(crate::projects::telemetry::held_rows(&session, "dev").is_empty(), "nothing held for the next start");
        let r = handle_hub_request(&req("hub_agent_restart", serde_json::json!({ "session": session, "agent": "dev" })), None);
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        crate::test_wait::until_saying("the restarted CLI shows ready", std::time::Duration::from_millis(15000), || ready(), String::new);
        assert_eq!(lost().len(), 2, "said once: {:?}", lost());
        std::thread::sleep(std::time::Duration::from_millis(1500)); // grace: the released start's flush must not retype the retired line, whose record is asserted above; 1500 ms spans three of the start watch's 500 ms polls after ready (unmeasured; first in this file at 438a5946, 2026-11-06)
        assert_eq!(submits().iter().filter(|l| l.contains("STOPWORD")).count(), 0, "the start types nothing of it: {:?}", submits());
    }

    /// Board #41, option A (orchestrator 08:01), measured live on claude 2.1.319: a line typed
    /// into its running turn is QUEUED, and claude fires UserPromptSubmit then, so the echo
    /// settles the row at typing time. A restart drops claude's queue. Such an echo, after the
    /// killed turn's first prompt, proves nothing was submitted or not: it is reported once,
    /// never typed again. The fake echoes at queue time as 2.1.319 does.
    #[test]
    fn a_busy_claude_line_echoed_at_queue_time_is_reported_not_retyped_after_a_restart() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_busy_claude");
        let Some((session, ws, submits, _hub)) = restart_inflight_case(&server, "claude", "", "bypass permissions on", "QUEUEWORD") else { return };
        let _cleanup = Cleanup(ws);
        let typed = submits().into_iter().find(|l| l.contains("QUEUEWORD")).unwrap().trim_start_matches("SUBMIT:").trim_end().to_string();
        assert!(crate::projects::telemetry::record_prompt(&session, "dev", &typed), "the queue-time echo settles the row");
        assert!(crate::projects::telemetry::pending_receipts(&session, "dev").is_empty());
        let r = handle_hub_request(&req("hub_agent_restart", serde_json::json!({ "session": session, "agent": "dev" })), None);
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        let target = format!("{session}:dev");
        crate::test_wait::until_saying("the restarted CLI shows ready", std::time::Duration::from_millis(15000), || crate::tmux::capture_pane_plain(&target, Some(200)).unwrap_or_default().contains("bypass permissions on"), String::new);
        let lost = || rooms::history_page(&project_room(&session).unwrap(), None, 50)["messages"].as_array().unwrap().iter()
            .filter_map(|m| m["body"].as_str()).filter(|b| b.contains("may be lost")).map(str::to_string).collect::<Vec<_>>();
        assert_eq!(lost().len(), 1, "{:?}", lost());
        assert!(lost()[0].contains("lead's message"), "names the sender, not the turn's own first prompt: {:?}", lost());
        assert!(!lost()[0].contains("human's"), "{:?}", lost());
        std::thread::sleep(std::time::Duration::from_millis(1500)); // grace: the released start's flush must not retype the retired line, whose record is asserted above; 1500 ms spans three of the start watch's 500 ms polls after ready (unmeasured; first in this file at 438a5946, 2026-11-06)
        assert!(!submits().iter().any(|l| l.contains("QUEUEWORD")), "never typed again: {:?}", submits());
        let r = handle_hub_request(&req("hub_agent_restart", serde_json::json!({ "session": session, "agent": "dev" })), None);
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        assert_eq!(lost().len(), 1, "once: {:?}", lost());
    }

    /// Board #41 round 1 (validator's RETAINWORD probe, reviewer P1-R1): the old CLI submitted
    /// the line and its UserPromptSubmit is in the inbox, but the restart's drain KEEPS it
    /// (tmux could not be asked for its pane: one of the kept outcomes). The line is reported,
    /// never typed again.
    #[test]
    fn a_receipt_the_drain_keeps_makes_the_line_unknown_not_retyped() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_receipt_the");
        let Some((session, ws, submits, _hub)) = restart_inflight_case(&server, "claude", "", "bypass permissions on", "RETAINWORD") else { return };
        let _cleanup = Cleanup(ws.clone());
        let root = ws.join("notifications");
        let hub = crate::agent_notifications::AgentNotificationHub::load_at(root.clone());
        hub.register();
        struct Unregister;
        impl Drop for Unregister {
            fn drop(&mut self) {
                crate::agent_notifications::unregister_for_test();
            }
        }
        let _unregister = Unregister;
        let pane = crate::tmux::find_window_by_name(&session, "dev").expect("the old pane");
        let pane_id = crate::tmux::pane_format(&pane, "#{pane_id}").expect("its id");
        let prompt = submits().into_iter().find(|l| l.contains("RETAINWORD")).unwrap().trim_start_matches("SUBMIT:").trim_end().to_string();
        let envelope = serde_json::json!({
            "backend": "claude",
            "pane_id": pane_id,
            "payload": { "hook_event_name": "UserPromptSubmit", "cwd": ws.to_string_lossy(), "prompt": prompt },
        });
        std::fs::write(root.join("inbox").join("1-prompt.json"), serde_json::to_vec(&envelope).unwrap()).unwrap();
        crate::agent_notifications::keep_next_envelope_for_test();
        let r = handle_hub_request(&req("hub_agent_restart", serde_json::json!({ "session": session, "agent": "dev" })), None);
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        let target = format!("{session}:dev");
        crate::test_wait::until_saying("the restarted CLI shows ready", std::time::Duration::from_millis(15000), || crate::tmux::capture_pane_plain(&target, Some(200)).unwrap_or_default().contains("bypass permissions on"), String::new);
        let lost = rooms::history_page(&project_room(&session).unwrap(), None, 50)["messages"].as_array().unwrap().iter()
            .filter_map(|m| m["body"].as_str()).filter(|b| b.contains("may be lost")).count();
        assert_eq!(lost, 1, "reported once");
        std::thread::sleep(std::time::Duration::from_millis(1500)); // grace: the released start's flush must not retype the retired line, whose record is asserted above; 1500 ms spans three of the start watch's 500 ms polls after ready (unmeasured; first in this file at 438a5946, 2026-11-06)
        assert!(!submits().iter().any(|l| l.contains("RETAINWORD")), "never typed twice: {:?}", submits());
    }

    /// Board #41 rounds 3 and final: the old CLI's receipt for the line exists but the drain
    /// cannot use it (validator-2's runs), in every order seen: unreadable at the restart's
    /// drain (half-written, mode 000), an inbox that cannot be listed, no running hub, the
    /// half-written receipt already dropped by an ordinary loop pass before the restart
    /// (loop_first), and a first restart refused by a failed record, then retried
    /// (refused_then_retry). Nothing is retyped, so in every one the line is typed zero times
    /// and reported exactly once.
    #[test]
    fn a_receipt_the_drain_cannot_use_never_causes_a_retype_in_any_order() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_receipt_the");
        let cases = ["a half-written receipt", "a mode-000 receipt", "an unlistable inbox", "no running hub", "loop_first", "refused_then_retry"];
        for (i, case) in cases.into_iter().enumerate() {
            let word = format!("ANYORDER{i}");
            let Some((session, ws, submits, _hub)) = restart_inflight_case(&server, "claude", "", "bypass permissions on", &word) else { return };
            let _cleanup = Cleanup(ws.clone());
            struct Reset;
            impl Drop for Reset {
                fn drop(&mut self) {
                    crate::projects::store::IN_FLIGHT_FAILS.store(false, std::sync::atomic::Ordering::Relaxed);
                }
            }
            let _reset = Reset;
            let inbox = ws.join("notifications").join("inbox");
            let pane = crate::tmux::find_window_by_name(&session, "dev").expect("the old pane");
            let pane_id = crate::tmux::pane_format(&pane, "#{pane_id}").expect("its id");
            let prompt = submits().into_iter().find(|l| l.contains(&word)).unwrap().trim_start_matches("SUBMIT:").trim_end().to_string();
            let receipt = serde_json::to_vec(&serde_json::json!({
                "backend": "claude", "pane_id": pane_id,
                "payload": { "hook_event_name": "UserPromptSubmit", "cwd": ws.to_string_lossy(), "prompt": prompt },
            })).unwrap();
            let file = inbox.join("1-prompt.json");
            let restart = || handle_hub_request(&req("hub_agent_restart", serde_json::json!({ "session": session, "agent": "dev" })), None);
            match case {
                "a half-written receipt" | "loop_first" | "refused_then_retry" => std::fs::write(&file, &receipt[..receipt.len() / 2]).unwrap(),
                "a mode-000 receipt" => {
                    std::fs::write(&file, &receipt).unwrap();
                    std::fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o000)).unwrap();
                }
                "an unlistable inbox" => std::fs::set_permissions(&inbox, std::os::unix::fs::PermissionsExt::from_mode(0o000)).unwrap(),
                _ => crate::agent_notifications::unregister_for_test(),
            }
            if case == "loop_first" {
                crate::agent_notifications::drain_inbox(); // one ordinary pass of the 250 ms loop
            }
            if case == "refused_then_retry" {
                crate::projects::store::IN_FLIGHT_FAILS.store(true, std::sync::atomic::Ordering::Relaxed);
                assert!(restart().error.is_some(), "{case}: the first restart is refused");
                crate::projects::store::IN_FLIGHT_FAILS.store(false, std::sync::atomic::Ordering::Relaxed);
            }
            let r = restart();
            let _ = std::fs::set_permissions(&inbox, std::os::unix::fs::PermissionsExt::from_mode(0o755));
            assert!(r.error.is_none(), "{case}: {:?}", r.error.map(|e| e.message));
            let target = format!("{session}:dev");
            crate::test_wait::until_saying("the restarted CLI shows ready", std::time::Duration::from_millis(15000), || crate::tmux::capture_pane_plain(&target, Some(200)).unwrap_or_default().contains("bypass permissions on"), String::new);
            let lost = rooms::history_page(&project_room(&session).unwrap(), None, 50)["messages"].as_array().unwrap().iter()
                .filter_map(|m| m["body"].as_str()).filter(|b| b.contains("may be lost")).count();
            assert_eq!(lost, 1, "{case}: reported once");
            std::thread::sleep(std::time::Duration::from_millis(1500)); // grace: the released start's flush must not retype the retired line, whose record is asserted above; 1500 ms spans three of the start watch's 500 ms polls after ready (unmeasured; first in this file at 438a5946, 2026-11-06)
            assert!(!submits().iter().any(|l| l.contains(&word)), "{case}: never typed again: {:?}", submits());
        }
    }

    /// Board #41 round 1 (validator (2), reviewer P1-R2): the retire and the room's record of it
    /// are one commit, made BEFORE the kill. When it fails, nothing changes and the restart is
    /// refused: the old CLI keeps running, the row is still pending. A later restart that can
    /// record it reports it exactly once. Never typed again, never silently gone. The steered
    /// (no-row) kiro case is the same: one saved record after the recovery.
    #[test]
    fn a_record_that_cannot_be_written_refuses_the_kill_and_the_next_restart_reports_once() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_record_that");
        for (backend, mode, ready, word) in [("claude", "", "bypass permissions on", "FAILWORD"), ("kiro", "steer", "ask a question or describe a task", "FAILSTEER")] {
            let Some((session, ws, submits, _hub)) = restart_inflight_case(&server, backend, mode, ready, word) else { return };
            let _cleanup = Cleanup(ws);
            struct Reset;
            impl Drop for Reset {
                fn drop(&mut self) {
                    crate::projects::store::IN_FLIGHT_FAILS.store(false, std::sync::atomic::Ordering::Relaxed);
                }
            }
            let _reset = Reset;
            let rows = crate::projects::telemetry::pending_receipts(&session, "dev").len();
            let pane = crate::tmux::find_window_by_name(&session, "dev");
            crate::projects::store::IN_FLIGHT_FAILS.store(true, std::sync::atomic::Ordering::Relaxed);
            let r = handle_hub_request(&req("hub_agent_restart", serde_json::json!({ "session": session, "agent": "dev" })), None);
            crate::projects::store::IN_FLIGHT_FAILS.store(false, std::sync::atomic::Ordering::Relaxed);
            let e = r.error.expect("refused").message;
            assert!(e.contains("could not be recorded"), "{backend}: {e}");
            assert_eq!(crate::tmux::find_window_by_name(&session, "dev"), pane, "{backend}: nothing killed");
            assert_eq!(crate::projects::telemetry::derive(&session, "dev", 0).state, "running", "{backend}: no turn end");
            assert_eq!(crate::projects::telemetry::pending_receipts(&session, "dev").len(), rows, "{backend}: nothing retired");
            assert!(!crate::projects::delivery::is_starting(&session, "dev"), "{backend}: no hold left behind");
            let r = handle_hub_request(&req("hub_agent_restart", serde_json::json!({ "session": session, "agent": "dev" })), None);
            assert!(r.error.is_none(), "{backend}: {:?}", r.error.map(|e| e.message));
            let target = format!("{session}:dev");
            crate::test_wait::until_saying("the restarted CLI shows ready", std::time::Duration::from_millis(15000), || crate::tmux::capture_pane_plain(&target, Some(200)).unwrap_or_default().contains(ready), String::new);
            let lost = rooms::history_page(&project_room(&session).unwrap(), None, 50)["messages"].as_array().unwrap().iter()
                .filter_map(|m| m["body"].as_str()).filter(|b| b.contains("may be lost")).count();
            assert_eq!(lost, 1, "{backend}: exactly one saved record");
            std::thread::sleep(std::time::Duration::from_millis(1000)); // grace: the released start's flush must not retype the retired line, whose record is asserted above; 1000 ms spans two of the start watch's 500 ms polls after ready (unmeasured; first in this file at 438a5946, 2026-11-06)
            assert!(!submits().iter().any(|l| l.contains(word)), "{backend}: {:?}", submits());
            crate::projects::telemetry::backdate_deliveries_for_test(&session, 600);
            assert!(crate::projects::delivery::report_unconfirmed(&session).is_empty(), "{backend}: and nothing left for the sweep to say twice");
        }
    }

    /// Board #41 (orchestrator 07:17): the old CLI DID submit the line and wrote its
    /// UserPromptSubmit, but the hook inbox had not been read when the restart came. After the
    /// kill that envelope would be dropped (its pane is gone), so the restart drains the inbox
    /// first and the echo settles the row. The line is never typed again; since the echo came
    /// inside the killed turn it proves only "queued" (option A), so it is reported once.
    #[test]
    fn an_echo_still_in_the_inbox_at_a_restart_settles_its_row_first() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-an_echo_still");
        let Some((session, ws, submits, _hub)) = restart_inflight_case(&server, "claude", "", "bypass permissions on", "DRAINWORD") else { return };
        let _cleanup = Cleanup(ws.clone());
        let root = ws.join("notifications");
        let hub = crate::agent_notifications::AgentNotificationHub::load_at(root.clone());
        hub.register();
        struct Unregister;
        impl Drop for Unregister {
            fn drop(&mut self) {
                crate::agent_notifications::unregister_for_test();
            }
        }
        let _unregister = Unregister;
        let line = crate::projects::telemetry::pending_receipts(&session, "dev");
        assert_eq!(line.len(), 1);
        let pane = crate::tmux::find_window_by_name(&session, "dev").expect("the old pane");
        let pane_id = crate::tmux::pane_format(&pane, "#{pane_id}").expect("its id");
        // What the old CLI submitted: exactly the typed line.
        let prompt = submits().into_iter().find(|l| l.contains("DRAINWORD")).unwrap().trim_start_matches("SUBMIT:").trim_end().to_string();
        let envelope = serde_json::json!({
            "backend": "claude",
            "pane_id": pane_id,
            "payload": { "hook_event_name": "UserPromptSubmit", "cwd": ws.to_string_lossy(), "prompt": prompt },
        });
        std::fs::write(root.join("inbox").join("1-prompt.json"), serde_json::to_vec(&envelope).unwrap()).unwrap();
        let r = handle_hub_request(&req("hub_agent_restart", serde_json::json!({ "session": session, "agent": "dev" })), None);
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        let target = format!("{session}:dev");
        crate::test_wait::until_saying("the restarted CLI shows ready", std::time::Duration::from_millis(15000), || crate::tmux::capture_pane_plain(&target, Some(200)).unwrap_or_default().contains("bypass permissions on"), String::new);
        let lost = rooms::history_page(&project_room(&session).unwrap(), None, 50)["messages"].as_array().unwrap().iter()
            .filter_map(|m| m["body"].as_str()).filter(|b| b.contains("may be lost")).count();
        // Its echo came while the killed turn was open, which on claude 2.1.319 means QUEUED
        // (option A): so it is still reported once, and never typed again.
        assert_eq!(lost, 1, "an in-turn echo is reported, as option A says");
        assert!(!root.join("inbox").join("1-prompt.json").exists(), "the restart drained the inbox");
        assert!(crate::projects::telemetry::held_rows(&session, "dev").is_empty() && crate::projects::telemetry::pending_receipts(&session, "dev").is_empty());
        std::thread::sleep(std::time::Duration::from_millis(1500)); // grace: the released start's flush must not retype the retired line, whose record is asserted above; 1500 ms spans three of the start watch's 500 ms polls after ready (unmeasured; first in this file at 438a5946, 2026-11-06)
        assert!(!submits().iter().any(|l| l.contains("DRAINWORD")), "settled by its echo, never typed twice: {:?}", submits());
    }

    #[test]
    fn a_line_steered_into_a_busy_kiro_is_reported_once_and_never_retyped_after_a_restart() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_line_steered");
        let Some((session, ws, submits, _hub)) = restart_inflight_case(&server, "kiro", "steer", "ask a question or describe a task", "KAPPAWORD") else { return };
        let _cleanup = Cleanup(ws.clone());
        // The sender is a live managed agent: it gets ONE notice in its own pane.
        let lead_home = ws.join(".tmm/agents/lead");
        std::fs::create_dir_all(&lead_home).unwrap();
        crate::projects::spawn::LaunchRecipe {
            backend: "grok", env: &[], cmd: "cat", spawned_by: "", team: None, agent_def: "", member: "", from_member: "", input_mode: "",
        }.write(&lead_home).unwrap();
        crate::tmux::new_named_window(&session, "lead", &ws.to_string_lossy()).unwrap();
        crate::tmux::send_command(&format!("{session}:lead"), "stty -echo; exec cat").unwrap();
        let lead_screen = || crate::tmux::capture_pane_plain(&format!("{session}:lead"), Some(200)).unwrap_or_default();
        let notices = || lead_screen().matches("may be lost").count();
        assert!(crate::projects::telemetry::pending_receipts(&session, "dev").is_empty(), "a steered line has no row (#276)");
        let lost = || -> Vec<String> {
            rooms::history_page(&project_room(&session).unwrap(), None, 50)["messages"].as_array().unwrap().iter()
                .filter_map(|m| m["body"].as_str()).filter(|b| b.contains("may be lost")).map(str::to_string).collect()
        };
        let r = handle_hub_request(&req("hub_agent_restart", serde_json::json!({ "session": session, "agent": "dev" })), None);
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        let target = format!("{session}:dev");
        crate::test_wait::until_saying("the restarted CLI shows ready", std::time::Duration::from_millis(15000), || crate::tmux::capture_pane_plain(&target, Some(200)).unwrap_or_default().contains("ask a question"), String::new);
        let said = lost();
        assert_eq!(said.len(), 1, "one notice: {said:?}");
        assert!(said[0].contains("lead") && said[0].starts_with("[tmm] "), "names the sender: {said:?}");
        std::thread::sleep(std::time::Duration::from_millis(1500)); // grace: the released start's flush must not retype the retired line, whose record is asserted above; 1500 ms spans three of the start watch's 500 ms polls after ready (unmeasured; first in this file at 438a5946, 2026-11-06)
        assert!(!submits().iter().any(|l| l.contains("KAPPAWORD")), "never re-typed: {:?}", submits());
        crate::test_wait::until_saying("the agent sender is told", std::time::Duration::from_millis(5000), || notices() >= 1, || format!("{:?}", lead_screen()));
        // A second restart: the same steered line is not reported again.
        let r = handle_hub_request(&req("hub_agent_restart", serde_json::json!({ "session": session, "agent": "dev" })), None);
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        assert_eq!(lost().len(), 1, "once per restart, not once per kill of the same line: {:?}", lost());
        crate::test_wait::fenced_showing(&format!("{session}:lead"), 1); // echo off: cat shows each line once; the restart typed its notices before it returned
        assert_eq!(notices(), 1, "told once: {:?}", lead_screen());
    }

    /// Board #38 round 1 (orchestrator's rule (2)): a restarted window that
    /// never shows its ready screen is typed NOTHING. Every trigger keeps its
    /// lines held; once the screen proves ready, the next trigger types them.
    #[test]
    fn a_restarted_window_that_never_shows_ready_is_typed_nothing() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_restarted_wi");
        crate::projects::tests::use_test_store();
        let session = format!("tmm-never-ready-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-never-ready-ws");
        let home = ws.join(".tmm/agents/dev");
        std::fs::create_dir_all(&home).unwrap();
        let gate = ws.join("ready");
        let fake = ws.join("cli.py");
        std::fs::write(&fake, format!("\
import os, sys, tty
tty.setraw(0)
while not os.path.exists({gate:?}):
    import time; time.sleep(0.1)  # // wait: the test writes the gate file, read again every 0.1 s
sys.stdout.write('\\u203a Ask Codex to do anything\\r\\n'); sys.stdout.flush()
buf = b''
while True:
    c = os.read(0, 1)
    if c == b'\\r':
        sys.stdout.write('SUBMIT:' + buf.decode('utf-8', 'replace') + '\\r\\n'); sys.stdout.flush()
        buf = b''
    else:
        buf += c
", gate = gate.to_string_lossy())).unwrap();
        let cmd = format!("exec -a codex python3 {}", fake.display());
        crate::projects::spawn::LaunchRecipe {
            backend: "codex", env: &[], cmd: &cmd, spawned_by: "", team: None, agent_def: "", member: "", from_member: "", input_mode: "queue",
        }.write(&home).unwrap();
        let created = server.run(&["new-session", "-d", "-x", "200", "-y", "50", "-s", &session, "-n", "dev", "-c", &ws.to_string_lossy(), &format!("bash -c '{cmd}'")]).is_ok();
        if !created {
            eprintln!("no tmux server — skipping");
            let _ = std::fs::remove_dir_all(&ws);
            return;
        }
        let _cleanup = Cleanup(ws.clone());
        crate::tmux::new_named_window(&session, "keep", &ws.to_string_lossy()).unwrap();
        crate::projects::adopt(&session, Some("never-ready-test")).expect("adopt project");
        let target = format!("{session}:dev");
        let screen = || crate::tmux::capture_pane_plain(&target, Some(200)).unwrap_or_default();
        let call = |m: &str, params: serde_json::Value| handle_hub_request(&req(m, params), None);
        // The first window's fake waits for the gate too; open it so that CLI is up.
        std::fs::write(&gate, "").unwrap();
        crate::test_wait::until_saying("the first CLI shows ready", std::time::Duration::from_secs(10), || screen().contains("Ask Codex"), || format!("{:?}", screen()));
        std::fs::remove_file(&gate).unwrap();
        crate::projects::telemetry::record_prompt(&session, "dev", "[tmm chat 2026-11-06 03:00] human: @dev a long task");
        let r = call("hub_post", serde_json::json!({ "session": session, "from": "lead", "body": "@dev reply only ZETAWORD" }));
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        let r = call("hub_agent_restart", serde_json::json!({ "session": session, "agent": "dev" }));
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        // Not ready: every trigger, many times, types nothing.
        for _ in 0..20 {
            crate::projects::delivery::flush_idle(&session);
            crate::projects::delivery::flush(&session, "dev");
            std::thread::sleep(std::time::Duration::from_millis(100)); // grace: twenty triggers 100 ms apart, four start-watch polls; the screen and the held count below are the witness (unmeasured; first in this file at 5ca5dc9b, 2026-11-06)
        }
        let r = call("hub_post", serde_json::json!({ "session": session, "from": "lead", "body": "@dev reply only ETAWORD" }));
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        assert!(!screen().contains("SUBMIT:"), "nothing typed into a window not proven ready: {:?}", screen());
        assert_eq!(crate::projects::telemetry::held_rows(&session, "dev").len(), 2, "both lines held, the new one too");
        // Proven ready: the next trigger types both, once, in order.
        std::fs::write(&gate, "").unwrap();
        let typed = |w: &str| screen().lines().filter(|l| l.starts_with("SUBMIT:") && l.trim_end().ends_with(&format!("only {w}"))).count();
        crate::test_wait::until_saying("ETAWORD typed after the gate opened", std::time::Duration::from_secs(10), || { crate::projects::delivery::flush_idle(&session); typed("ETAWORD") >= 1 }, || format!("{:?}", screen()));
        assert_eq!((typed("ZETAWORD"), typed("ETAWORD")), (1, 1), "{:?}", screen());
        let order = screen();
        assert!(order.find("only ZETAWORD").unwrap() < order.find("only ETAWORD").unwrap(), "in order: {order:?}");
    }

    /// Board #38 round 2: the readiness lifecycle under the three paths
    /// reviewer consolidated (03:30). One fixture: a managed "codex" window
    /// whose fake CLI paints the ready placeholder only once a gate file
    /// exists, and prints SUBMIT:<line> per Enter; one line held behind it.
    struct Booting {
        session: String,
        ws: std::path::PathBuf,
        gate: std::path::PathBuf,
        socket: String,
        _cleanup: Cleanup,
    }
    impl Booting {
        fn new(server: &crate::tmux::test_support::PrivateTmux, tag: &str) -> Option<Booting> {
            crate::projects::tests::use_test_store();
            let session = format!("tmm-{tag}-{}", uuid::Uuid::new_v4());
            let ws = crate::config::test_scratch(&format!("tmm-{tag}-ws"));
            let home = ws.join(".tmm/agents/dev");
            std::fs::create_dir_all(&home).unwrap();
            let gate = ws.join("ready");
            std::fs::write(ws.join("cli.py"), format!("\
import os, sys, time, tty
tty.setraw(0)
while not os.path.exists({g:?}):
    time.sleep(0.05)  # // wait: the test writes the gate file, read again every 0.05 s
sys.stdout.write('\\u203a Ask Codex to do anything\\r\\n'); sys.stdout.flush()
buf = b''
while True:
    c = os.read(0, 1)
    if c == b'\\r':
        sys.stdout.write('SUBMIT:' + buf.decode('utf-8', 'replace') + '\\r\\n'); sys.stdout.flush()
        buf = b''
    else:
        buf += c
", g = gate.to_string_lossy())).unwrap();
            crate::projects::spawn::LaunchRecipe {
                backend: "codex", env: &[], cmd: &Self::cmd(&ws), spawned_by: "", team: None, agent_def: "", member: "", from_member: "", input_mode: "queue",
            }.write(&home).unwrap();
            let created = server.run(&["new-session", "-d", "-x", "200", "-y", "50", "-s", &session, "-n", "keep", "-c", &ws.to_string_lossy(), "sleep 600"]).is_ok();
            if !created {
                eprintln!("no tmux server — skipping");
                return None;
            }
            let b = Booting { session: session.clone(), ws: ws.clone(), gate, socket: server.socket().to_string(), _cleanup: Cleanup(ws.clone()) };
            b.window(); // adopted with its agent slot, as a spawned agent is
            crate::projects::adopt(&session, Some(tag)).expect("adopt project");
            Some(b)
        }
        fn cmd(ws: &std::path::Path) -> String { format!("exec -a {} python3 {}", crate::projects::foreground::test_argv0(ws), ws.join("cli.py").display()) }
        /// A fresh window `dev` running the fake (a new pane).
        fn window(&self) {
            let on = |args: &[&str]| crate::tmux::run_tmux_on(Some(&self.socket), args);
            let _ = crate::tmux::run_tmux_on(Some(&self.socket), &["kill-window", "-t", &format!("{}:dev", self.session)]);
            assert!(on(&["new-window", "-d", "-t", &self.session, "-n", "dev", "-c", &self.ws.to_string_lossy(), &format!("bash -c '{}'", Self::cmd(&self.ws))]).is_ok());
        }
        fn ready(&self, on: bool) { if on { std::fs::write(&self.gate, "").unwrap() } else { let _ = std::fs::remove_file(&self.gate); } }
        fn screen(&self) -> String { crate::tmux::capture_pane_plain(&format!("{}:dev", self.session), Some(200)).unwrap_or_default() }
        /// The fake in the current window shows ready (its gate is open).
        fn up(&self) { crate::test_wait::until_saying("the fake CLI shows ready", std::time::Duration::from_secs(10), || self.screen().contains("Ask Codex"), || self.screen()) }
        fn submitted(&self, w: &str) -> usize { self.screen().lines().filter(|l| l.starts_with("SUBMIT:") && l.trim_end().ends_with(&format!("only {w}"))).count() }
        fn hold(&self, word: &str) {
            crate::projects::telemetry::record_prompt(&self.session, "dev", "[tmm chat 2026-11-06 03:40] human: @dev a long task");
            let r = handle_hub_request(&req("hub_post", serde_json::json!({ "session": self.session, "from": "lead", "body": format!("@dev reply only {word}") })), None);
            assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
            crate::projects::telemetry::record_interrupt(&self.session, "dev"); // the kill's end
        }
        fn held(&self) -> usize { crate::projects::telemetry::held_rows(&self.session, "dev").len() }
    }

    /// Board #46 round 2 (validator-2 F2, F3 on 5fa2c61e): a start's hold is decided on the
    /// backend it LAUNCHES, not on the recipe as it is before the re-render. Ready screen →
    /// none (codex→omp): no hold is written and an old one is retired, so a line is typed.
    #[test]
    fn a_start_onto_a_backend_without_a_ready_screen_holds_nothing_and_clears_an_old_hold() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_start_onto_a");
        use crate::backends::Backend;
        let Some(b) = Booting::new(&server, "to-omp") else { return };
        b.ready(true);
        b.window();
        b.up();
        // An earlier start on codex left its hold (the F2 state on disk).
        crate::projects::delivery::begin_start(&b.session, "dev", Some(Backend::Codex)).unwrap();
        assert!(crate::projects::delivery::is_starting(&b.session, "dev"));
        // The recipe still says codex; this start launches omp.
        assert_eq!(crate::projects::delivery::begin_start(&b.session, "dev", Some(Backend::Omp)).unwrap(), None);
        assert!(!crate::projects::delivery::is_starting(&b.session, "dev"), "omp has no screen that would ever clear a hold");
        b.hold("OMPWORD");
        crate::projects::delivery::flush(&b.session, "dev");
        crate::test_wait::until_saying("the line is typed", std::time::Duration::from_millis(5000), || b.submitted("OMPWORD") == 1, || format!("{:?}", b.screen()));
    }

    /// Board #88 (orchestrator's ruling B): pi's hold is released by its own SessionStart and
    /// nothing else. One from the pane an older CLI ran in, or produced before this start's
    /// mark, changes nothing; one from the window's current pane, after the mark, releases it
    /// and the held line is typed once. No screen releases it, ready-looking or not.
    #[test]
    fn a_pi_start_is_released_by_its_own_session_start_only() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_pi_start_is");
        use crate::backends::Backend;
        use crate::projects::delivery::Produced;
        let Some(b) = Booting::new(&server, "pi-edge") else { return };
        let home = b.ws.join(".tmm/agents/dev");
        crate::projects::spawn::LaunchRecipe {
            backend: "pi", env: &[], cmd: &Booting::cmd(&b.ws), spawned_by: "", team: None, agent_def: "", member: "", from_member: "", input_mode: "queue",
        }.write(&home).unwrap();
        let old = crate::tmux::find_window_by_name(&b.session, "dev").unwrap();
        let now = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let secs = |ns: u128| u64::try_from(ns / 1_000_000_000).unwrap();
        // A whole second before the mark: a stamp from a `date` without %N (macOS) that
        // cannot be this start's.
        let before = now() - 1_000_000_000;
        assert!(crate::projects::delivery::begin_start(&b.session, "dev", Some(Backend::Pi)).unwrap().is_some(), "pi's start is held");
        let marked = now();
        b.window(); // the new CLI's pane
        b.ready(true); // its screen looks ready: that alone releases nothing
        let new = crate::tmux::find_window_by_name(&b.session, "dev").unwrap();
        assert_ne!(old, new);
        b.hold("PIWORD");
        crate::projects::delivery::flush(&b.session, "dev");
        crate::projects::delivery::session_start_ready(&b.session, "dev", &old, Some(Produced::Nanos(now())));
        crate::projects::delivery::session_start_ready(&b.session, "dev", &new, Some(Produced::Nanos(before)));
        crate::projects::delivery::session_start_ready(&b.session, "dev", &new, Some(Produced::Seconds(secs(before))));
        crate::projects::delivery::session_start_ready(&b.session, "dev", &new, None);
        assert!(crate::projects::delivery::is_starting(&b.session, "dev"), "an old pane, an earlier event at either precision, or an unstamped one releases nothing");
        std::thread::sleep(std::time::Duration::from_millis(500)); // grace: no released line may reach the reading fake; the hold is kept (above) (unmeasured; first in this file at d1c757aa, 2026-11-08)
        assert_eq!((b.held(), b.submitted("PIWORD")), (1, 0), "nothing typed: {}", b.screen());
        // The same second as the mark, at whole-second precision (validator note 30): released.
        crate::projects::delivery::session_start_ready(&b.session, "dev", &new, Some(Produced::Seconds(secs(marked))));
        assert!(!crate::projects::delivery::is_starting(&b.session, "dev"), "this start's SessionStart releases it, whole seconds included");
        crate::test_wait::until_saying("the held line is typed", std::time::Duration::from_millis(5000), || b.submitted("PIWORD") == 1, || format!("{:?}", b.screen()));
        assert_eq!(b.held(), 0, "nothing is left to type");
        std::thread::sleep(std::time::Duration::from_millis(500)); // grace: the released line must not be typed a second time; nothing is held (above) (unmeasured; first in this file at d1c757aa, 2026-11-08)
        assert_eq!(b.submitted("PIWORD"), 1, "once");
        // And a nanosecond stamp after the mark releases a second start.
        assert!(crate::projects::delivery::begin_start(&b.session, "dev", Some(Backend::Pi)).unwrap().is_some());
        b.window();
        let newer = crate::tmux::find_window_by_name(&b.session, "dev").unwrap();
        crate::projects::delivery::session_start_ready(&b.session, "dev", &newer, Some(Produced::Nanos(now())));
        assert!(!crate::projects::delivery::is_starting(&b.session, "dev"), "nanosecond stamp after the mark");
    }

    /// Reviewer note 43, orchestrator's ruling: the ownership check and the deadline effect
    /// are one step. A is released between its watch's last poll and the effect: no line.
    #[test]
    fn a_pi_start_released_at_its_deadline_boundary_posts_nothing() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_pi_start_rel");
        use crate::backends::Backend;
        let Some(b) = Booting::new(&server, "pi-boundary") else { return };
        let home = b.ws.join(".tmm/agents/dev");
        crate::projects::spawn::LaunchRecipe {
            backend: "pi", env: &[], cmd: &Booting::cmd(&b.ws), spawned_by: "", team: None, agent_def: "", member: "", from_member: "", input_mode: "queue",
        }.write(&home).unwrap();
        *crate::projects::delivery::START_TIMEOUT_IN_TEST.lock().unwrap() = Some(std::time::Duration::from_secs(1));
        struct Reset;
        impl Drop for Reset { fn drop(&mut self) {
            *crate::projects::delivery::START_TIMEOUT_IN_TEST.lock().unwrap() = None;
            *crate::projects::delivery::BEFORE_DEADLINE_EFFECT.lock().unwrap() = None;
        } }
        let _reset = Reset;
        let lines = || rooms::history_page(&project_room(&b.session).unwrap(), None, 100)["messages"].as_array().unwrap().iter()
            .filter(|m| m["body"].as_str().is_some_and(|t| t.contains("dev has not become ready"))).count();
        crate::projects::delivery::begin_start(&b.session, "dev", Some(Backend::Pi)).unwrap();
        b.window();
        let pane = crate::tmux::find_window_by_name(&b.session, "dev").unwrap();
        let (session, fired) = (b.session.clone(), std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)));
        let f = fired.clone();
        *crate::projects::delivery::BEFORE_DEADLINE_EFFECT.lock().unwrap() = Some(Box::new(move || {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
            crate::projects::delivery::session_start_ready(&session, "dev", &pane, Some(crate::projects::delivery::Produced::Nanos(now)));
            f.store(true, std::sync::atomic::Ordering::SeqCst);
        }));
        crate::projects::delivery::watch_start(&b.session, "dev", Some(Backend::Pi));
        crate::test_wait::until("the boundary was reached", std::time::Duration::from_secs(4), || fired.load(std::sync::atomic::Ordering::SeqCst));
        assert!(!crate::projects::delivery::is_starting(&b.session, "dev"), "A was released at the boundary");
        std::thread::sleep(std::time::Duration::from_millis(500)); // grace: A's watch must not post after the boundary; A is released (above) and 500 ms spans one of its polls (unmeasured; first in this file at d1c757aa, 2026-11-08)
        assert_eq!(lines(), 0, "and its watch posts nothing");
    }

    /// Reviewer note 45, orchestrator's ruling: A's SessionStart observes the pane and retires
    /// its mark in one critical section, in replace_cli's lock order. A restart B that tries to
    /// replace A between that observation and the retirement waits for it, so A's event (a
    /// whole-second stamp in B's own second) can never retire B: B stays held, nothing is typed
    /// until B's own edge, and then once.
    #[test]
    fn a_restart_inside_a_pi_release_is_never_released_by_the_old_start() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_restart_insi");
        use crate::backends::Backend;
        use crate::projects::delivery::Produced;
        let Some(b) = Booting::new(&server, "pi-race") else { return };
        let home = b.ws.join(".tmm/agents/dev");
        crate::projects::spawn::LaunchRecipe {
            backend: "pi", env: &[], cmd: &Booting::cmd(&b.ws), spawned_by: "", team: None, agent_def: "", member: "", from_member: "", input_mode: "queue",
        }.write(&home).unwrap();
        struct Reset;
        impl Drop for Reset { fn drop(&mut self) { *crate::projects::delivery::AFTER_PANE_OBSERVED.lock().unwrap() = None; } }
        let _reset = Reset;
        let secs = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        crate::projects::delivery::begin_start(&b.session, "dev", Some(Backend::Pi)).unwrap();
        b.window();
        let a_pane = crate::tmux::find_window_by_name(&b.session, "dev").unwrap();
        b.ready(true);
        // B, a restart, is started from inside A's critical section and must wait for it.
        let restart: std::sync::Arc<std::sync::Mutex<Option<std::thread::JoinHandle<Option<String>>>>> = Default::default();
        let (session, ws, slot, socket) = (b.session.clone(), b.ws.clone(), restart.clone(), b.socket.clone());
        *crate::projects::delivery::AFTER_PANE_OBSERVED.lock().unwrap() = Some(Box::new(move || {
            let (session, ws, socket, at_lock) = (session.clone(), ws.clone(), socket.clone(), crate::projects::delivery::REPLACE_AT_LOCK.load(std::sync::atomic::Ordering::SeqCst));
            *slot.lock().unwrap() = Some(std::thread::spawn(move || {
                crate::projects::delivery::replace_cli(&session, "dev", Some(Backend::Pi), || {
                    let _ = crate::tmux::run_tmux_on(Some(&socket), &["kill-window", "-t", &format!("{session}:dev")]);
                    crate::tmux::run_tmux_on(Some(&socket), &["new-window", "-d", "-t", &session, "-n", "dev", "-c", &ws.to_string_lossy(), &format!("bash -c '{}'", Booting::cmd(&ws))])
                        .map(|_| ())
                }).unwrap()
            }));
            crate::test_wait::until("B is at the window lock", std::time::Duration::from_secs(10), || crate::projects::delivery::REPLACE_AT_LOCK.load(std::sync::atomic::Ordering::SeqCst) > at_lock);
        }));
        crate::projects::delivery::session_start_ready(&b.session, "dev", &a_pane, Some(Produced::Seconds(secs())));
        *crate::projects::delivery::AFTER_PANE_OBSERVED.lock().unwrap() = None;
        let b_id = restart.lock().unwrap().take().unwrap().join().unwrap();
        assert!(b_id.is_some(), "B wrote its own hold");
        assert!(crate::projects::delivery::is_starting(&b.session, "dev"), "A's event never retired B's hold");
        let b_pane = crate::tmux::find_window_by_name(&b.session, "dev").unwrap();
        assert_ne!(a_pane, b_pane);
        b.hold("BWORD");
        crate::projects::delivery::flush(&b.session, "dev");
        // A's event again, same second, after B: still not B's.
        crate::projects::delivery::session_start_ready(&b.session, "dev", &a_pane, Some(Produced::Seconds(secs())));
        assert_eq!(b.held(), 1, "still held: A's event released nothing");
        std::thread::sleep(std::time::Duration::from_millis(500)); // grace: the held line must not reach the reading fake; it is still held (above) (unmeasured; first in this file at d1c757aa, 2026-11-08)
        assert_eq!((b.held(), b.submitted("BWORD")), (1, 0), "nothing typed until B's own edge: {}", b.screen());
        crate::projects::delivery::session_start_ready(&b.session, "dev", &b_pane, Some(Produced::Seconds(secs())));
        crate::test_wait::until_saying("B's own SessionStart types it", std::time::Duration::from_millis(5000), || b.submitted("BWORD") == 1, || format!("{:?}", b.screen()));
        assert_eq!(b.held(), 0, "nothing is left to type");
        std::thread::sleep(std::time::Duration::from_millis(500)); // grace: B's line must not be typed a second time; nothing is held (above) and 500 ms spans one start-watch poll (unmeasured; first in this file at d1c757aa, 2026-11-08)
        assert_eq!(b.submitted("BWORD"), 1, "once");
    }

    /// Validator note 50: a start that does not pass the window boundary (a fresh spawn's or a
    /// Start-after-Stop's `begin_start`) writes a newer mark between A's pane lookup and its
    /// retirement: A's event retires nothing, because only the mark it read before the lookup
    /// may be retired.
    #[test]
    fn a_mark_written_during_a_pi_release_is_not_the_one_it_retires() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_mark_written");
        use crate::backends::Backend;
        use crate::projects::delivery::Produced;
        let Some(b) = Booting::new(&server, "pi-snap") else { return };
        let home = b.ws.join(".tmm/agents/dev");
        crate::projects::spawn::LaunchRecipe {
            backend: "pi", env: &[], cmd: &Booting::cmd(&b.ws), spawned_by: "", team: None, agent_def: "", member: "", from_member: "", input_mode: "queue",
        }.write(&home).unwrap();
        struct Reset;
        impl Drop for Reset { fn drop(&mut self) { *crate::projects::delivery::AFTER_PANE_OBSERVED.lock().unwrap() = None; } }
        let _reset = Reset;
        crate::projects::delivery::begin_start(&b.session, "dev", Some(Backend::Pi)).unwrap();
        b.window();
        let pane = crate::tmux::find_window_by_name(&b.session, "dev").unwrap();
        let session = b.session.clone();
        // A plain begin_start (no window boundary) right after A's lookup: a newer mark that
        // keeps A's old pane (begin_start carries it over, validator note 50), so pane and
        // stamp both pass and only the snapshot tells it apart.
        *crate::projects::delivery::AFTER_PANE_OBSERVED.lock().unwrap() = Some(Box::new(move || {
            crate::projects::delivery::begin_start(&session, "dev", Some(Backend::Pi)).unwrap();
        }));
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        crate::projects::delivery::session_start_ready(&b.session, "dev", &pane, Some(Produced::Seconds(secs + 1)));
        assert!(crate::projects::delivery::is_starting(&b.session, "dev"), "the newer mark is not retired by A's event");
    }

    /// Validator note 29, orchestrator's ruling: a pi start's deadline watch owns ONE start.
    /// A is released and B starts inside A's poll; when A's deadline passes A says nothing,
    /// and B's own watch reports B once.
    #[test]
    fn a_pi_deadline_watch_speaks_only_for_its_own_start() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_pi_deadline");
        use crate::backends::Backend;
        let Some(b) = Booting::new(&server, "pi-watch") else { return };
        let home = b.ws.join(".tmm/agents/dev");
        crate::projects::spawn::LaunchRecipe {
            backend: "pi", env: &[], cmd: &Booting::cmd(&b.ws), spawned_by: "", team: None, agent_def: "", member: "", from_member: "", input_mode: "queue",
        }.write(&home).unwrap();
        *crate::projects::delivery::START_TIMEOUT_IN_TEST.lock().unwrap() = Some(std::time::Duration::from_secs(2));
        struct Reset;
        impl Drop for Reset { fn drop(&mut self) { *crate::projects::delivery::START_TIMEOUT_IN_TEST.lock().unwrap() = None; } }
        let _reset = Reset;
        let lines = || rooms::history_page(&project_room(&b.session).unwrap(), None, 100)["messages"].as_array().unwrap().iter()
            .filter(|m| m["body"].as_str().is_some_and(|t| t == "[tmm] dev has not become ready after 2 s")).count();
        let now = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        // Start A, its watch, then A's release.
        crate::projects::delivery::begin_start(&b.session, "dev", Some(Backend::Pi)).unwrap();
        crate::projects::delivery::watch_start(&b.session, "dev", Some(Backend::Pi));
        b.window();
        let a = crate::tmux::find_window_by_name(&b.session, "dev").unwrap();
        crate::projects::delivery::session_start_ready(&b.session, "dev", &a, Some(crate::projects::delivery::Produced::Nanos(now())));
        // B starts at once, inside A's 0.5 s poll, and its watch starts later.
        crate::projects::delivery::begin_start(&b.session, "dev", Some(Backend::Pi)).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1000)); // grace: B's watch starts 1 s after B, so A's deadline (2 s after A) falls before B's (2 s after B's watch): the order the test reads (chosen by hand, first in this file at d1c757aa, 2026-11-08)
        crate::projects::delivery::watch_start(&b.session, "dev", Some(Backend::Pi));
        // A's deadline (2 s after A) passes before B's (2 s after B's watch).
        std::thread::sleep(std::time::Duration::from_millis(1500)); // grace: A's watch must not speak when its 2 s deadline passes; read at 2.5 s after A, before B's deadline at 3 s (the test's window, by the clock it tests; chosen by hand, first in this file at d1c757aa, 2026-11-08)
        assert_eq!(lines(), 0, "A's watch says nothing about B");
        crate::test_wait::until("B's own watch reports B", std::time::Duration::from_secs(4), || lines() == 1);
        std::thread::sleep(std::time::Duration::from_millis(1500)); // grace: neither watch may post a second line; B's line came (above) and 1500 ms spans three 500 ms polls (unmeasured; first in this file at d1c757aa, 2026-11-08)
        assert_eq!(lines(), 1, "exactly once");
    }

    /// The other direction, none → ready screen (omp→dsh, F3): the recipe still says omp, the
    /// start launches a backend with a ready screen, so the hold IS written and a line sent
    /// while the new CLI is not ready is held, never typed into whatever the pane shows.
    #[test]
    fn a_start_onto_a_backend_with_a_ready_screen_holds_even_when_the_old_recipe_had_none() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_start_onto_a");
        use crate::backends::Backend;
        let Some(b) = Booting::new(&server, "to-ready") else { return };
        let home = b.ws.join(".tmm/agents/dev");
        crate::projects::spawn::LaunchRecipe {
            backend: "omp", env: &[], cmd: &Booting::cmd(&b.ws), spawned_by: "", team: None, agent_def: "", member: "", from_member: "", input_mode: "queue",
        }.write(&home).unwrap();
        b.window(); // never ready: its gate is off
        assert!(crate::projects::delivery::begin_start(&b.session, "dev", Some(Backend::Codex)).unwrap().is_some(), "held for the launched backend");
        b.hold("SHELLWORD");
        crate::projects::delivery::flush(&b.session, "dev");
        assert_eq!((b.held(), b.submitted("SHELLWORD")), (1, 0), "held, nothing typed: {}", b.screen());
    }

    /// Board #46 round 3 (reviewer P1 on fe6c975e): the definition is read when the start picks
    /// its backend and again when it renders; a save landing between them used to split the hold
    /// and watch from the CLI launched. Now the render compares and REFUSES before writing:
    /// loudly (a room line naming both backends, an error), and safely even though omp, picked
    /// first, wrote no hold: the agent is STOPPED, its window closed, so nothing is typed into a
    /// shell, and a line sent to it is not typed.
    #[test]
    fn a_definition_saved_between_the_two_reads_refuses_the_start_and_leaves_it_stopped() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_definition_s");
        crate::projects::tests::use_test_store();
        let name = format!("rf46{}", &uuid::Uuid::new_v4().simple().to_string()[..6]);
        let save = |backend: &str| crate::projects::registry_save(&serde_json::json!({ "name": name, "backend": backend, "model": "", "effort": "", "system": "x", "skills": "[]", "mcp": "[]" })).unwrap();
        save("omp");
        let session = format!("tmm-rf46-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-rf46-ws");
        let home = ws.join(".tmm/agents").join(&name);
        std::fs::create_dir_all(&home).unwrap();
        let cmd = "exec -a omp sleep 600";
        crate::projects::spawn::LaunchRecipe { backend: "omp", env: &[], cmd, spawned_by: "", team: None, agent_def: &name, member: "", from_member: "", input_mode: "" }.write(&home).unwrap();
        let recipe = std::fs::read_to_string(home.join("launch.json")).unwrap();
        let created = server.run(&["new-session", "-d", "-s", &session, "-n", "keep", "-c", &ws.to_string_lossy(), "sleep 600"]).is_ok();
        if !created { eprintln!("no tmux server — skipping"); return; }
        let _cleanup = Cleanup(ws.clone());
        assert!(server.run(&["new-window", "-d", "-t", &session, "-n", &name, "-c", &ws.to_string_lossy(), &format!("bash -c '{cmd}'")]).is_ok());
        crate::projects::adopt(&session, Some("rf46-test")).expect("adopt");
        // The save lands between the backend's read and the render.
        let n2 = name.clone();
        *BEFORE_KILL_IN_TEST.lock().unwrap() = Some(Box::new(move || {
            crate::projects::registry_save(&serde_json::json!({ "name": n2, "backend": "codex", "model": "", "effort": "", "system": "x", "skills": "[]", "mcp": "[]" })).unwrap();
        }));
        let r = handle_hub_request(&req("hub_agent_restart", serde_json::json!({ "session": session, "agent": name })), None);
        *BEFORE_KILL_IN_TEST.lock().unwrap() = None;
        let err = r.error.expect("refused").message;
        assert!(err.contains("definition changed") && err.contains("omp") && err.contains("codex"), "{err}");
        let said = rooms::history_page(&project_room(&session).unwrap(), None, 50)["messages"].as_array().unwrap().iter()
            .filter(|m| m["body"].as_str().is_some_and(|b| b.contains("was not started") && b.contains("from omp to codex"))).count();
        assert_eq!(said, 1, "one room line names both backends");
        assert!(window_of_agent(&session, &name).is_none(), "no shell is left to type into");
        assert!(crate::projects::projects::agent_is_stopped(&session, &name).unwrap(), "stopped by the Stop door, so no up or restore starts it on its own");
        assert_eq!(std::fs::read_to_string(home.join("launch.json")).unwrap(), recipe, "nothing was written for the refused start");
        let posted = handle_hub_request(&req("hub_post", serde_json::json!({ "session": session, "from": "lead", "body": format!("@{name} hello") })), None);
        let answer = posted.result.expect("posted");
        assert_eq!(answer["offline"], serde_json::json!([{ "name": name, "why": "stopped" }]), "shown stopped, never idle: {answer}");
        assert!(crate::projects::telemetry::held_rows(&session, &name).is_empty() && window_of_agent(&session, &name).is_none(), "the line is not typed anywhere");
        crate::projects::registry_delete(&name).ok();
    }

    /// S3 through the REAL restart RPC (orchestrator, round 2): a CLI that never shows its
    /// ready screen ends in exactly one room line at the timeout, and nothing is typed.
    #[test]
    fn a_restart_that_never_becomes_ready_says_so_once_in_the_room_and_types_nothing() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_restart_that");
        let Some(b) = Booting::new(&server, "never-ready") else { return };
        b.window(); // gate off: the fake never paints ready
        *crate::projects::delivery::START_TIMEOUT_IN_TEST.lock().unwrap() = Some(std::time::Duration::from_secs(2));
        struct Reset;
        impl Drop for Reset { fn drop(&mut self) { *crate::projects::delivery::START_TIMEOUT_IN_TEST.lock().unwrap() = None; } }
        let _reset = Reset;
        let r = handle_hub_request(&req("hub_agent_restart", serde_json::json!({ "session": b.session, "agent": "dev" })), None);
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        b.hold("NEVERWORD");
        let lines = || rooms::history_page(&project_room(&b.session).unwrap(), None, 100)["messages"].as_array().unwrap().iter()
            .filter(|m| m["body"].as_str().is_some_and(|t| t == "[tmm] dev has not become ready after 2 s")).count();
        crate::test_wait::until("one line at the timeout", std::time::Duration::from_secs(6), || lines() == 1);
        std::thread::sleep(std::time::Duration::from_millis(1500)); // grace: the watch must not post a second line; one line came at the timeout (above) and 1500 ms spans three of its 500 ms polls (unmeasured; first in this file at f3e24b78, 2026-11-06)
        assert_eq!(lines(), 1, "exactly one");
        assert_eq!((b.held(), b.submitted("NEVERWORD")), (1, 0), "nothing typed: {}", b.screen());
    }

    /// P1-R1, both orderings: a ready answer about an OLDER start, or a capture
    /// of the OLD pane, neither clears THIS start's hold nor types anything.
    #[test]
    fn a_stale_ready_answer_neither_clears_the_new_hold_nor_types() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_stale_ready");
        let Some(b) = Booting::new(&server, "stale-ready") else { return };
        b.ready(true);
        b.window(); // the OLD CLI's pane, showing ready furniture
        b.up();
        b.hold("THETAWORD");
        // (a) the old pane captured as ready: rejected outright.
        crate::projects::delivery::begin_start(&b.session, "dev", crate::projects::delivery::recipe_backend(&b.session, "dev")).unwrap();
        crate::projects::delivery::flush(&b.session, "dev");
        assert!(crate::projects::delivery::is_starting(&b.session, "dev"), "the old pane proves nothing");
        assert_eq!((b.held(), b.submitted("THETAWORD")), (1, 0));
        // (b) a check that read start N, held at its capture while start N+1
        // marks the window, then answers "ready" for a NEW pane id.
        let (go_tx, go_rx) = std::sync::mpsc::channel::<()>();
        let (at_tx, at_rx) = std::sync::mpsc::channel::<()>();
        let go_rx = std::sync::Mutex::new(go_rx);
        *crate::projects::delivery::CAPTURE_HOOK.lock().unwrap() = Some(Box::new(move |_s, _w| {
            let _ = at_tx.send(());
            let _ = go_rx.lock().unwrap().recv();
            Some(("%stale-new-pane".to_string(), "\u{203a} Ask Codex to do anything".to_string()))
        }));
        let s = b.session.clone();
        let late = std::thread::spawn(move || crate::projects::delivery::flush(&s, "dev"));
        at_rx.recv().unwrap();
        crate::projects::delivery::begin_start(&b.session, "dev", crate::projects::delivery::recipe_backend(&b.session, "dev")).unwrap(); // start N+1
        go_tx.send(()).unwrap();
        late.join().unwrap();
        *crate::projects::delivery::CAPTURE_HOOK.lock().unwrap() = None;
        assert!(crate::projects::delivery::is_starting(&b.session, "dev"), "the newer start's hold is kept");
        std::thread::sleep(std::time::Duration::from_millis(300)); // grace: the stale answer must not type into the reading fake; the kept hold above is the witness (unmeasured; first in this file at ffa4609e, 2026-11-06)
        assert_eq!((b.held(), b.submitted("THETAWORD")), (1, 0), "and the stale answer typed nothing: {:?}", b.screen());
        // THIS start's own proof: its new pane, ready.
        b.window();
        crate::test_wait::until_saying("THETAWORD is typed once", std::time::Duration::from_millis(5000), || { crate::projects::delivery::flush(&b.session, "dev"); b.submitted("THETAWORD") == 1 }, || format!("{:?}", b.screen()));
        assert!(!crate::projects::delivery::is_starting(&b.session, "dev"));
    }

    /// P1-R2: a gateway that restarts during the boot. The hold is on disk;
    /// the server-start flush types nothing into a pane not proven ready, and
    /// once it is, the line goes out with no Hub read (the re-armed watcher).
    #[test]
    fn a_gateway_restart_during_the_boot_keeps_the_hold_and_releases_on_ready() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_gateway_rest");
        let Some(b) = Booting::new(&server, "boot-recover") else { return };
        b.ready(true);
        b.window();
        b.up();
        b.hold("IOTAWORD");
        crate::projects::delivery::begin_start(&b.session, "dev", crate::projects::delivery::recipe_backend(&b.session, "dev")).unwrap(); // written before the kill
        b.ready(false);
        b.window(); // the new CLI, booting
        // The new gateway: nothing in memory, only what is on disk.
        crate::projects::delivery::flush_on_start();
        for _ in 0..10 {
            crate::projects::delivery::flush_idle(&b.session);
            std::thread::sleep(std::time::Duration::from_millis(100)); // grace: ten triggers 100 ms apart, two polls of the re-armed watch; the held count below is the witness (the fake reads nothing while gated; unmeasured, first in this file at ffa4609e, 2026-11-06)
        }
        assert_eq!((b.held(), b.submitted("IOTAWORD")), (1, 0), "{:?}", b.screen());
        b.ready(true);
        crate::test_wait::until_saying("typed once on ready, with no further trigger", std::time::Duration::from_millis(5000), || b.submitted("IOTAWORD") == 1, || format!("{:?}", b.screen()));
        // An unreadable hold file is a hold (orchestrator, #29's rule).
        let mark = b.ws.join(".tmm/agents/dev/starting");
        std::fs::write(&mark, "{not json").unwrap();
        assert!(crate::projects::delivery::is_starting(&b.session, "dev"));
        b.hold("KAPPAWORD");
        crate::projects::delivery::flush(&b.session, "dev");
        assert_eq!(b.submitted("KAPPAWORD"), 0, "an unreadable hold releases nothing");
    }

    /// P1-R3: a launch that failed with its window still there keeps the hold;
    /// a flush and a new delivery type nothing into it; a later good start
    /// releases once. Only a CONFIRMED-absent window retires the hold.
    #[test]
    fn a_failed_launch_that_left_its_window_keeps_the_hold() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_failed_launc");
        let Some(b) = Booting::new(&server, "failed-launch") else { return };
        b.ready(true);
        b.window();
        b.up();
        b.hold("LAMBDAWORD");
        let id = crate::projects::delivery::begin_start(&b.session, "dev", crate::projects::delivery::recipe_backend(&b.session, "dev")).unwrap();
        b.ready(false);
        b.window(); // the window came back; its CLI never shows ready (a shell, in life)
        crate::projects::delivery::start_failed(&b.session, "dev", id.as_deref(), "its CLI did not launch");
        assert!(crate::projects::delivery::is_starting(&b.session, "dev"), "the window exists: the hold stays");
        let r = handle_hub_request(&req("hub_post", serde_json::json!({ "session": b.session, "from": "lead", "body": "@dev reply only MUWORD" })), None);
        assert!(r.error.is_none());
        for _ in 0..10 {
            crate::projects::delivery::flush_idle(&b.session);
            std::thread::sleep(std::time::Duration::from_millis(100)); // grace: ten triggers 100 ms apart, two start-watch polls; the held count below is the witness (the fake reads nothing while gated; unmeasured, first in this file at ffa4609e, 2026-11-06)
        }
        assert_eq!((b.held(), b.submitted("LAMBDAWORD"), b.submitted("MUWORD")), (2, 0, 0), "{:?}", b.screen());
        let warned = crate::projects::telemetry::recent_events(&b.session, 0).into_iter().any(|e| e.kind == "warn" && e.text.contains("start failed"));
        assert!(warned, "the senders are told the start failed and the lines are held");
        // A later start that succeeds: a new pane, ready. Both go, once, in order.
        crate::projects::delivery::begin_start(&b.session, "dev", crate::projects::delivery::recipe_backend(&b.session, "dev")).unwrap();
        b.ready(true);
        b.window();
        crate::projects::delivery::watch_start(&b.session, "dev", crate::projects::delivery::recipe_backend(&b.session, "dev"));
        crate::test_wait::until_saying("MUWORD is typed once", std::time::Duration::from_millis(5000), || b.submitted("MUWORD") == 1, || format!("{:?}", b.screen()));
        assert_eq!(b.submitted("LAMBDAWORD"), 1);
        // A failed start with NO window retires ITS OWN hold...
        let old = crate::projects::delivery::begin_start(&b.session, "dev", crate::projects::delivery::recipe_backend(&b.session, "dev")).unwrap();
        let _ = server.run(&["kill-window", "-t", &format!("{}:dev", b.session)]);
        // ...and never a NEWER start's (round 3, P1-R1 cleanup): a start that
        // marked the window after the old one cannot lose its hold to it.
        let newer = crate::projects::delivery::begin_start(&b.session, "dev", crate::projects::delivery::recipe_backend(&b.session, "dev")).unwrap();
        assert_ne!(old, newer);
        crate::projects::delivery::start_failed(&b.session, "dev", old.as_deref(), "no window");
        assert!(crate::projects::delivery::is_starting(&b.session, "dev"), "the newer start's hold survives the older failure");
        crate::projects::delivery::start_failed(&b.session, "dev", newer.as_deref(), "no window");
        assert!(!crate::projects::delivery::is_starting(&b.session, "dev"), "its own failure, with no window, retires it");
    }

    /// Round 3, validator's P2: the writers that do NOT take the window lock
    /// (a verbatim `/command`, and `send_into` as stall recovery calls it) are
    /// guarded only by the final write's re-check. Into a window marked
    /// starting both are refused and type nothing; once THIS start's CLI is
    /// proven ready, the same command goes in. (A `/command` is not queued: its
    /// caller is told, as validator saw live: "held: the window is restarting".)
    #[test]
    fn a_lock_free_writer_types_nothing_into_a_restarting_window() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_lock_free_wr");
        let Some(b) = Booting::new(&server, "lockfree-writer") else { return };
        b.ready(true);
        b.window();
        b.up();
        crate::projects::delivery::begin_start(&b.session, "dev", crate::projects::delivery::recipe_backend(&b.session, "dev")).unwrap();
        b.ready(false);
        b.window(); // the replacement, booting
        let r = handle_hub_request(&req("hub_command", serde_json::json!({ "session": b.session, "from": "lead", "agent": "dev", "text": "/status" })), None);
        let refused = r.error.map(|e| e.message).or_else(|| r.result.map(|v| v.to_string())).unwrap_or_default();
        assert!(refused.contains("restarting"), "the command is refused: {refused}");
        let target = format!("{}:dev", b.session);
        let e = crate::projects::delivery::send_into(&b.session, "dev", &target, "continue").unwrap_err();
        assert!(e.starts_with(crate::projects::delivery::RESTARTING), "{e}");
        assert!(!b.screen().contains("SUBMIT:"), "nothing typed into the replacement: {:?}", b.screen());
        assert!(crate::projects::delivery::is_starting(&b.session, "dev"), "and its hold is untouched");
        // Proven ready: the same command goes in.
        b.ready(true);
        crate::test_wait::until_saying("the start's own ready check clears it", std::time::Duration::from_millis(5000), || { crate::projects::delivery::start_ready(&b.session, "dev"); !crate::projects::delivery::is_starting(&b.session, "dev") }, || format!("{:?}", b.screen()));
        let r = handle_hub_request(&req("hub_command", serde_json::json!({ "session": b.session, "from": "lead", "agent": "dev", "text": "/status" })), None);
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        crate::test_wait::until_saying("/status is submitted", std::time::Duration::from_millis(5000), || b.screen().lines().any(|l| l.starts_with("SUBMIT:/status")), || format!("{:?}", b.screen()));
    }

    /// Round 4 (@human approved, 05:28): validator's ordering at the text-send
    /// boundary, through both lock-free writers: a verbatim `/command`
    /// (`hub_command`) and stall recovery's continue line (`send_into`, as
    /// `recovery::tick` calls it). Each reads no hold, pauses before its pane
    /// is resolved, and a restart asks to replace the window meanwhile. The
    /// restart waits for the window lock, so the write lands in the OLD CLI;
    /// the replacement receives nothing. Red when `send_into` does not take
    /// the window lock (round 3's door).
    #[test]
    fn a_lock_free_writer_paused_after_its_hold_check_never_reaches_the_replacement() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_lock_free_wr");
        for entry in ["command", "recovery"] {
            let Some(b) = Booting::new(&server, &format!("lockfree-{entry}")) else { return };
            b.ready(true);
            b.window();
            b.up();
            let old_pane = crate::tmux::find_window_by_name(&b.session, "dev").unwrap();
            let (at_tx, at_rx) = std::sync::mpsc::channel::<()>();
            let (go_tx, go_rx) = std::sync::mpsc::channel::<()>();
            let first = std::sync::atomic::AtomicBool::new(true);
            let go_rx = std::sync::Mutex::new(go_rx);
            *crate::projects::delivery::BEFORE_FINAL.lock().unwrap() = Some(Box::new(move || {
                if first.swap(false, std::sync::atomic::Ordering::Relaxed) {
                    let _ = at_tx.send(());
                    let _ = go_rx.lock().unwrap().recv();
                }
            }));
            let s = b.session.clone();
            let writer = std::thread::spawn(move || match entry {
                "command" => handle_hub_request(&req("hub_command", serde_json::json!({ "session": s, "from": "lead", "agent": "dev", "text": "/status" })), None).error.map(|e| e.message),
                _ => crate::projects::delivery::send_into(&s, "dev", &format!("{s}:dev"), "continue-line").err(),
            });
            at_rx.recv().unwrap(); // it read no hold and waits before resolving its pane
            b.ready(false);
            let s = b.session.clone();
            let at_lock = crate::projects::delivery::REPLACE_AT_LOCK.load(std::sync::atomic::Ordering::SeqCst); let restart = std::thread::spawn(move || handle_hub_request(&req("hub_agent_restart", serde_json::json!({ "session": s, "agent": "dev" })), None));
            crate::test_wait::until("the restart is at the window lock", std::time::Duration::from_secs(10), || crate::projects::delivery::REPLACE_AT_LOCK.load(std::sync::atomic::Ordering::SeqCst) > at_lock);
            assert_eq!(crate::tmux::find_window_by_name(&b.session, "dev").as_deref(), Some(old_pane.as_str()), "{entry}: the restart waits for the write");
            go_tx.send(()).unwrap();
            let wrote = writer.join().unwrap();
            let r = restart.join().unwrap();
            *crate::projects::delivery::BEFORE_FINAL.lock().unwrap() = None;
            assert!(wrote.is_none(), "{entry}: written into the old CLI: {wrote:?}");
            assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
            assert_ne!(crate::tmux::find_window_by_name(&b.session, "dev").as_deref(), Some(old_pane.as_str()), "replaced");
            assert!(!b.screen().contains("SUBMIT:"), "{entry}: zero input to the replacement: {:?}", b.screen());
            assert!(crate::projects::delivery::is_starting(&b.session, "dev"), "its hold is set");
        }
    }

    /// Round 4: an identity that cannot be established refuses, with no
    /// fallback to a reusable address, and nothing is typed.
    #[test]
    fn a_write_whose_pane_cannot_be_identified_is_refused() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_write_whose");
        let Some(b) = Booting::new(&server, "unidentified") else { return };
        b.ready(true);
        b.window();
        b.up();
        // A target that resolves to no pane.
        // (tmux may resolve an unknown window name to another pane; either way
        // it is not THIS window's pane, and nothing is written.)
        let e = crate::projects::delivery::send_into(&b.session, "dev", &format!("{}:no-such-window", b.session), "x").unwrap_err();
        assert!(crate::projects::delivery::barred(&e), "{e}");
        // A window name that is not listed, through a real pane's address.
        let e = crate::projects::delivery::send_into(&b.session, "ghost", &format!("{}:dev", b.session), "y").unwrap_err();
        assert!(e.starts_with(crate::projects::delivery::UNIDENTIFIED), "{e}");
        assert!(crate::projects::delivery::barred(&e), "recovery takes its attempt back: nothing was written");
        std::thread::sleep(std::time::Duration::from_millis(300)); // grace: no refused write may show in the reading fake; the two refusals above are the witness (unmeasured; first in this file at 420026ea, 2026-11-06)
        assert!(!b.screen().contains("SUBMIT:"), "{:?}", b.screen());
    }

    /// Round 3, P1-R5: a restart whose hold cannot be written is REFUSED
    /// before any kill: the old CLI, its turn and its held line are untouched.
    #[test]
    fn a_restart_whose_hold_cannot_be_written_kills_nothing() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_restart_whos");
        let Some(b) = Booting::new(&server, "hold-write-fails") else { return };
        b.ready(true);
        b.window();
        b.up();
        crate::projects::telemetry::record_prompt(&b.session, "dev", "[tmm chat 2026-11-06 04:30] human: @dev a long task");
        let r = handle_hub_request(&req("hub_post", serde_json::json!({ "session": b.session, "from": "lead", "body": "@dev reply only NUWORD" })), None);
        assert!(r.error.is_none());
        let pane = crate::tmux::find_window_by_name(&b.session, "dev");
        crate::projects::delivery::MARK_WRITE_FAILS.store(true, std::sync::atomic::Ordering::Relaxed);
        let r = handle_hub_request(&req("hub_agent_restart", serde_json::json!({ "session": b.session, "agent": "dev" })), None);
        crate::projects::delivery::MARK_WRITE_FAILS.store(false, std::sync::atomic::Ordering::Relaxed);
        let e = r.error.expect("refused").message;
        assert!(e.contains("could not be recorded"), "{e}");
        assert_eq!(crate::tmux::find_window_by_name(&b.session, "dev"), pane, "no kill, no new window");
        assert_eq!(crate::projects::telemetry::derive(&b.session, "dev", 0).state, "running", "no turn end");
        assert_eq!(b.held(), 1, "the held line is kept");
        assert!(!crate::projects::delivery::is_starting(&b.session, "dev"));
    }

    /// Round 3, P1-R1 late send (validator's BEFORE_SEND_GATE probe): a send
    /// that passed its check and is paused at the final write, while a restart
    /// asks to replace the window. The restart waits for the window lock, so
    /// the paused line lands in the OLD CLI; the replacement receives nothing
    /// before it is ready, and a line held behind it goes exactly once after.
    #[test]
    fn a_send_paused_at_the_final_write_never_reaches_the_replacement() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_send_paused");
        let Some(b) = Booting::new(&server, "late-send") else { return };
        b.ready(true);
        b.window();
        b.up();
        b.hold("XIWORD"); // held, then the old turn ended: the flush may type it
        let old_pane = crate::tmux::find_window_by_name(&b.session, "dev").unwrap();
        let (at_tx, at_rx) = std::sync::mpsc::channel::<()>();
        let (go_tx, go_rx) = std::sync::mpsc::channel::<()>();
        let first = std::sync::atomic::AtomicBool::new(true);
        let go_rx = std::sync::Mutex::new(go_rx);
        *crate::projects::delivery::BEFORE_FINAL.lock().unwrap() = Some(Box::new(move || {
            if first.swap(false, std::sync::atomic::Ordering::Relaxed) {
                let _ = at_tx.send(());
                let _ = go_rx.lock().unwrap().recv();
            }
        }));
        let s = b.session.clone();
        let send = std::thread::spawn(move || crate::projects::delivery::flush(&s, "dev"));
        at_rx.recv().unwrap(); // the send passed its check and waits at the final write
        b.ready(false); // the replacement will boot slowly
        let s = b.session.clone();
        let at_lock = crate::projects::delivery::REPLACE_AT_LOCK.load(std::sync::atomic::Ordering::SeqCst); let restart = std::thread::spawn(move || handle_hub_request(&req("hub_agent_restart", serde_json::json!({ "session": s, "agent": "dev" })), None));
        crate::test_wait::until("the restart is at the window lock", std::time::Duration::from_secs(10), || crate::projects::delivery::REPLACE_AT_LOCK.load(std::sync::atomic::Ordering::SeqCst) > at_lock);
        assert_eq!(crate::tmux::find_window_by_name(&b.session, "dev").as_deref(), Some(old_pane.as_str()), "the restart waits for the send");
        go_tx.send(()).unwrap();
        send.join().unwrap();
        let r = restart.join().unwrap();
        *crate::projects::delivery::BEFORE_FINAL.lock().unwrap() = None;
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        assert_ne!(crate::tmux::find_window_by_name(&b.session, "dev").as_deref(), Some(old_pane.as_str()), "replaced");
        assert!(crate::projects::delivery::is_starting(&b.session, "dev"), "the new start's hold is set");
        // A line for the replacement is held, and nothing reaches it yet.
        let r = handle_hub_request(&req("hub_post", serde_json::json!({ "session": b.session, "from": "lead", "body": "@dev reply only OMICRONWORD" })), None);
        assert!(r.error.is_none());
        for _ in 0..5 { crate::projects::delivery::flush_idle(&b.session); std::thread::sleep(std::time::Duration::from_millis(100)); } // grace: five triggers 100 ms apart, the held count below is the witness (the fake reads nothing while gated; unmeasured, first in this file at 2970b21d, 2026-11-06)
        assert_eq!((b.submitted("XIWORD"), b.submitted("OMICRONWORD")), (0, 0), "zero input to the replacement: {:?}", b.screen());
        assert_eq!(b.held(), 1);
        b.ready(true);
        crate::test_wait::until_saying("OMICRONWORD is typed once", std::time::Duration::from_millis(5000), || b.submitted("OMICRONWORD") == 1, || format!("{:?}", b.screen()));
        assert_eq!(b.held(), 0, "nothing is left to type");
        std::thread::sleep(std::time::Duration::from_millis(500)); // grace: the released line must not be typed a second time; nothing is held (above) and 500 ms spans one start-watch poll (unmeasured; first in this file at 2970b21d, 2026-11-06)
        assert_eq!((b.submitted("XIWORD"), b.submitted("OMICRONWORD")), (0, 1), "exactly once, after ready: {:?}", b.screen());
    }

    /// Board #422 P1-A through the REAL start path: Stop records a versioned
    /// mark, the hub's Start (restart of a stopped agent) brings the window
    /// back with no error and clears exactly that version; then the nested
    /// fallback path, where a Stop recorded while the launch runs survives.
    #[test]
    fn a_clean_start_clears_the_stop_it_found_and_a_later_stop_survives() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_clean_start");
        crate::projects::tests::use_test_store();
        let session = format!("tmm-start-{}", std::process::id());
        let ws = crate::config::test_scratch("tmm-start-ws");
        let home = ws.join(".tmm/agents/dev");
        std::fs::create_dir_all(&home).unwrap();
        crate::projects::spawn::LaunchRecipe {
            backend: "kiro",
            env: &[],
            cmd: "sleep 600",
            spawned_by: "",
            team: None,
            agent_def: "",
            member: "",
            from_member: "",
            input_mode: "",
        }
        .write(&home)
        .unwrap();
        let created = server.run(&["new-session", "-d", "-s", &session, "-n", "dev", "-c", &ws.to_string_lossy(), "sleep 600"]).is_ok();
        assert!(created, "the isolated test tmux starts a session");
        // Torn down on drop, also when an assertion fails part-way (board #61).
        let _teardown = Cleanup(ws.clone());
        // A second window keeps the session alive while dev is stopped.
        crate::tmux::new_named_window(&session, "keep", &ws.to_string_lossy()).unwrap();
        crate::projects::adopt(&session, Some("start-test")).unwrap();
        let project = crate::projects::project_for_session(&session).unwrap().unwrap();
        let stopped = || crate::projects::tests::restore_intents().stopped.contains(&(project.id.clone(), "dev".to_string()));

        let r = handle_hub_request(&req("hub_agent_stop", serde_json::json!({ "session": session, "agent": "dev" })), None);
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        assert!(stopped(), "the stop is on record");
        let r = handle_hub_request(&req("hub_agent_restart", serde_json::json!({ "session": session, "agent": "dev" })), None);
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        assert!(window_of_agent(&session, "dev").is_some(), "the agent is back");
        assert!(!stopped(), "a clean start clears the stop it found");

        // The NESTED path (review P1-A residual): the verb's permit is the
        // only read; the fallback launch runs under it. With no slot the
        // start falls back to the respawn, injected here as the barrier: a
        // newer Stop lands while it runs.
        crate::projects::agent_remove(&session, "dev").unwrap();
        let fallback = |mark: bool, ok: bool| {
            move |s: &str, a: &str| {
                if mark {
                    crate::projects::mark_agent_stopped(s, a).unwrap();
                }
                if ok { Ok(serde_json::json!({})) } else { Err("launch failed".to_string()) }
            }
        };
        // 1. A Stop stood (v1) when the verb began; a newer Stop (v2) lands
        //    during the respawn; the start returns clean — v2 stands.
        crate::projects::mark_agent_stopped(&session, "dev").unwrap();
        let permit = crate::projects::start_permit(&session, "dev").unwrap();
        assert_eq!(start_agent_with(&session, "dev", permit, |p: &crate::projects::store::Project, s: &str, a: &str| resume_slot(p, s, a, None, None), fallback(true, true)), Ok(false), "the fallback ran");
        assert!(stopped(), "a Stop written during the nested launch survives the verb");
        // 2. No mark when the verb began; one appears during the respawn — it stands.
        crate::projects::tests::forget_stop(&project.id, "dev");
        let permit = crate::projects::start_permit(&session, "dev").unwrap();
        start_agent_with(&session, "dev", permit, |p: &crate::projects::store::Project, s: &str, a: &str| resume_slot(p, s, a, None, None), fallback(true, true)).unwrap();
        assert!(stopped(), "no mark at the start, a mark during it: it stands");
        // 3. A failed launch keeps the mark the verb read.
        let permit = crate::projects::start_permit(&session, "dev").unwrap();
        assert!(start_agent_with(&session, "dev", permit, |p: &crate::projects::store::Project, s: &str, a: &str| resume_slot(p, s, a, None, None), fallback(false, false)).is_err());
        assert!(stopped(), "a failed start clears nothing");
        // Control: the same verb, clean and unraced, clears exactly what it read.
        let permit = crate::projects::start_permit(&session, "dev").unwrap();
        start_agent_with(&session, "dev", permit, |p: &crate::projects::store::Project, s: &str, a: &str| resume_slot(p, s, a, None, None), fallback(false, true)).unwrap();
        assert!(!stopped());

        // A9: a resume whose window came back but whose CLI did not launch is
        // a restart ERROR — the Hub says so — and the Stop it found stays.
        crate::tmux::new_named_window(&session, "dev", &ws.to_string_lossy()).unwrap();
        crate::projects::mark_agent_stopped(&session, "dev").unwrap();
        let permit = crate::projects::start_permit(&session, "dev").unwrap();
        let failed_cli = |_: &crate::projects::store::Project, _: &str, _: &str| {
            Some(crate::projects::reconcile::SlotResult { window_name: "dev".into(), status: "created", error: Some("tmux error: pane in mode".into()) })
        };
        let got = start_agent_with(&session, "dev", permit, failed_cli, fallback(false, true));
        assert!(got.as_ref().is_err_and(|e| e.contains("did not launch") && e.contains("pane in mode")), "{got:?}");
        assert!(stopped(), "a window without its CLI is not a start");
        // Control: the same resume with no error is a clean restart.
        let permit = crate::projects::start_permit(&session, "dev").unwrap();
        let clean_cli = |_: &crate::projects::store::Project, _: &str, _: &str| {
            Some(crate::projects::reconcile::SlotResult { window_name: "dev".into(), status: "created", error: None })
        };
        assert_eq!(start_agent_with(&session, "dev", permit, clean_cli, fallback(false, false)), Ok(true));
        assert!(!stopped());

    }

    /// Board #95 (owner 2026-11-09: "整个 team 我没办法在界面上全部 remove 掉"): a
    /// team is removed in ONE call, the per-agent remove applied to every
    /// member it has here, running or stopped, a runtime joiner included
    /// (and said so); a solo agent and the team's DEFINITION are untouched;
    /// a member whose remove refuses is reported by name, the others go.
    #[test]
    fn a_team_remove_removes_every_member_reports_each_and_keeps_the_definition() {
        crate::projects::tests::use_test_store();
        let pid = std::process::id();
        let session = format!("tmm-tremove-{pid}");
        let team = format!("tremove{pid}");
        let ws = crate::config::test_scratch("tmm-tremove-ws");
        let recipe = |name: &str, team: &str, member: &str| {
            let home = ws.join(".tmm/agents").join(name);
            std::fs::create_dir_all(&home).unwrap();
            std::fs::write(home.join("launch.json"), serde_json::json!({ "backend": "kiro", "cmd": "sleep 600", "agent_def": "", "team": team, "member": member }).to_string()).unwrap();
            home
        };
        let running = recipe("lead", &team, "lead");
        let stopped = recipe("dev", &team, "dev");
        let joiner = recipe("helper", &team, "");
        let solo = recipe("solo", "", "");
        crate::projects::tests::resave_team(&serde_json::json!({ "name": team, "description": "", "members": serde_json::json!([
            { "name": "lead", "agent": { "name": "", "backend": "kiro", "model": "", "effort": "", "system": "x", "skills": "[]", "mcp": "[]" } },
            { "name": "dev", "agent": { "name": "", "backend": "kiro", "model": "", "effort": "", "system": "x", "skills": "[]", "mcp": "[]" } },
        ]).to_string() })).unwrap();
        let cwd = ws.to_string_lossy().to_string();
        assert!(crate::tmux::new_session(&session, Some(&cwd), Some("sleep 600")).is_ok());
        crate::tmux::rename_window(&format!("{session}:^"), "anchor").unwrap();
        for w in ["lead", "helper", "solo"] { crate::tmux::new_named_window(&session, w, &cwd).unwrap(); }
        crate::projects::adopt(&session, Some("tremove")).unwrap();
        let id = crate::projects::project_for_session(&session).unwrap().unwrap().id;

        let r = handle_hub_request(&req("hub_team_remove", serde_json::json!({ "session": session, "team": team })), None);
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        let result = r.result.unwrap();
        let names = |k: &str| result[k].as_array().unwrap().iter().map(|v| v["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(names("removed"), vec!["dev", "helper", "lead"], "{result}");
        assert_eq!(names("refused"), Vec::<String>::new(), "{result}");
        assert_eq!(result["removed"].as_array().unwrap().iter().find(|v| v["name"] == "helper").unwrap()["joined"], true, "the joiner is said so");
        for (w, home) in [("lead", &running), ("dev", &stopped), ("helper", &joiner)] {
            assert!(window_of_agent(&session, w).is_none(), "{w}: its window is closed");
            assert!(!home.exists(), "{w}: its home is deleted");
        }
        assert!(window_of_agent(&session, "solo").is_some() && solo.exists(), "a solo agent is untouched");
        assert!(crate::projects::team_get(&team).is_ok_and(|t| t.is_some()), "the team's definition stays");
        // Nobody left: a second remove says so instead of reporting success.
        let again = handle_hub_request(&req("hub_team_remove", serde_json::json!({ "session": session, "team": team })), None);
        assert!(again.error.as_ref().is_some_and(|e| e.message.contains("no members")), "{:?}", again.result);

        let _ = crate::projects::delete(&id);
        crate::projects::teams_delete(&team).ok();
        let _ = std::fs::remove_dir_all(&ws);
    }

    /// Board #95 round 1 (validator-2 note 9, orchestrator note 10): a
    /// malformed `only` refuses at the door and changes nothing; a member
    /// whose home cannot be deleted is REFUSED with the reason, keeps its
    /// home and marker, and a retry of only that member removes it; the
    /// preview lists every member, a stopped joiner included, and changes
    /// nothing.
    #[test]
    #[cfg(unix)]
    fn a_team_remove_refuses_bad_narrowing_and_a_home_it_could_not_delete_stays_retryable() {
        use std::os::unix::fs::PermissionsExt;
        crate::projects::tests::use_test_store();
        let pid = std::process::id();
        let session = format!("tmm-tremove1-{pid}");
        let team = format!("tremove1{pid}");
        let ws = crate::config::test_scratch("tmm-tremove1-ws");
        let agents = ws.join(".tmm/agents");
        let recipe = |name: &str, member: &str| {
            let home = agents.join(name);
            std::fs::create_dir_all(&home).unwrap();
            std::fs::write(home.join("launch.json"), serde_json::json!({ "backend": "kiro", "cmd": "sleep 600", "agent_def": "", "team": team, "member": member }).to_string()).unwrap();
            std::fs::write(home.join("notes.txt"), "x").unwrap();
            home
        };
        let a = recipe("a", "a");
        let c = recipe("c", "c");
        let j = recipe("j", ""); // a STOPPED runtime joiner
        // Round 3 (validator-2 note 24): a NESTED member, its recipe holding
        // the full path the launcher writes, and a look-alike team.
        let nested = agents.join("n");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(nested.join("launch.json"), serde_json::json!({ "backend": "kiro", "cmd": "sleep 600", "agent_def": "", "team": format!("{team}/sub"), "member": "n" }).to_string()).unwrap();
        let other = agents.join("o");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("launch.json"), serde_json::json!({ "backend": "kiro", "cmd": "sleep 600", "agent_def": "", "team": format!("{team}x"), "member": "o" }).to_string()).unwrap();
        let cwd = ws.to_string_lossy().to_string();
        assert!(crate::tmux::new_session(&session, Some(&cwd), Some("sleep 600")).is_ok());
        crate::tmux::rename_window(&format!("{session}:^"), "anchor").unwrap();
        crate::tmux::new_named_window(&session, "a", &cwd).unwrap();
        crate::projects::adopt(&session, Some("tremove1")).unwrap();
        let id = crate::projects::project_for_session(&session).unwrap().unwrap().id;
        let call = |params: serde_json::Value| handle_hub_request(&req("hub_team_remove", params), None);

        // The door: nothing malformed is widened to the whole team.
        for only in [serde_json::json!("a"), serde_json::json!([]), serde_json::json!([1]), serde_json::json!(["a", 2]), serde_json::json!(["stranger"])] {
            let r = call(serde_json::json!({ "session": session, "team": team, "only": only }));
            assert!(r.error.is_some(), "only = {only} refuses: {:?}", r.result);
        }
        // Round 2 (validator-2 note 15): a malformed `preview` refuses too.
        for preview in [serde_json::json!("true"), serde_json::json!(1), serde_json::json!({})] {
            let r = call(serde_json::json!({ "session": session, "team": team, "preview": preview }));
            assert!(r.error.is_some(), "preview = {preview} refuses: {:?}", r.result);
        }
        assert!(a.join("launch.json").exists() && c.exists() && j.exists() && window_of_agent(&session, "a").is_some(), "and nothing was changed");

        // The preview: every member, the stopped joiner said so, nothing changed.
        let pv = call(serde_json::json!({ "session": session, "team": team, "preview": true })).result.unwrap();
        let rows = pv["members"].as_array().unwrap();
        assert_eq!(rows.iter().map(|m| m["name"].as_str().unwrap()).collect::<Vec<_>>(), vec!["a", "c", "j", "n"], "the nested member is listed, the look-alike team's is not: {pv}");
        assert_eq!(rows.iter().find(|m| m["name"] == "j").unwrap()["joined"], true);
        assert_eq!(rows.iter().find(|m| m["name"] == "a").unwrap()["running"], true);
        assert!(window_of_agent(&session, "a").is_some() && c.exists(), "a preview changes nothing");

        // c's home cannot be deleted: its parent refuses writes (as measured).
        // Only c is narrowed, so a and j are not involved.
        std::fs::set_permissions(&agents, std::fs::Permissions::from_mode(0o500)).unwrap();
        let r = call(serde_json::json!({ "session": session, "team": team, "only": ["c"] }));
        std::fs::set_permissions(&agents, std::fs::Permissions::from_mode(0o700)).unwrap();
        let result = r.result.unwrap();
        assert_eq!(result["removed"], serde_json::json!([]), "{result}");
        assert_eq!(result["refused"][0]["name"], "c", "{result}");
        assert!(result["refused"][0]["error"].as_str().unwrap().contains("could not be deleted"), "{result}");
        assert!(c.join("launch.json").exists() && c.join("notes.txt").exists(), "the home is kept whole, marker included");
        // The retry of only c now succeeds.
        let r = call(serde_json::json!({ "session": session, "team": team, "only": ["c"] })).result.unwrap();
        assert_eq!(r["removed"][0]["name"], "c", "{r}");
        assert!(!c.exists(), "gone on the retry");
        assert!(!std::fs::read_dir(&agents).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with(".removing-")), "nothing left aside");

        // Round 2 (validator-2 note 15): a delete that fails LATE, after the
        // contents and the marker went, leaves a member a retry can find.
        let late = recipe("late", "late");
        *crate::projects::managed::test_seam::LATE_FAIL.lock().unwrap() = Some("late".into());
        let r = call(serde_json::json!({ "session": session, "team": team, "only": ["late"] })).result.unwrap();
        *crate::projects::managed::test_seam::LATE_FAIL.lock().unwrap() = None;
        assert_eq!(r["refused"][0]["name"], "late", "{r}");
        assert!(r["refused"][0]["error"].as_str().unwrap().contains("only partly deleted") && r["refused"][0]["error"].as_str().unwrap().contains("marker was put back"), "it says what happened: {r}");
        assert!(late.join("launch.json").exists(), "the marker is back under its name");
        assert!(!late.join("notes.txt").exists(), "(its data did go: the error says partly)");
        let pv = call(serde_json::json!({ "session": session, "team": team, "preview": true })).result.unwrap();
        assert!(pv["members"].as_array().unwrap().iter().any(|m| m["name"] == "late"), "still listed: {pv}");
        let r = call(serde_json::json!({ "session": session, "team": team, "only": ["late"] })).result.unwrap();
        assert_eq!(r["removed"][0]["name"], "late", "the retry finishes it: {r}");
        assert!(!late.exists());

        // The whole team, its sub-team included; the look-alike team stays.
        let r = call(serde_json::json!({ "session": session, "team": team })).result.unwrap();
        let mut gone: Vec<&str> = r["removed"].as_array().unwrap().iter().map(|m| m["name"].as_str().unwrap()).collect();
        gone.sort_unstable();
        assert_eq!(gone, vec!["a", "j", "n"], "{r}");
        assert!(!nested.exists(), "the nested member's home is gone with its root");
        assert!(other.join("launch.json").exists(), "a team whose name merely starts the same is not touched");

        let _ = crate::projects::delete(&id);
        let _ = std::fs::remove_dir_all(&ws);
    }

    /// Board #95 round 7 (reviewer note 47, orchestrator note 48): a confirm
    /// authorizes exactly the members it listed. A member that joined the team
    /// after the preview is NOT removed by `only: <the confirmed names>`, and is
    /// reported `not_confirmed`, its home intact.
    #[test]
    fn a_confirmed_remove_takes_only_the_listed_members_and_names_a_newcomer() {
        crate::projects::tests::use_test_store();
        let pid = std::process::id();
        let session = format!("tmm-tremove7-{pid}");
        let team = format!("tremove7{pid}");
        let ws = crate::config::test_scratch("tmm-tremove7-ws");
        let recipe = |name: &str| {
            let home = ws.join(".tmm/agents").join(name);
            std::fs::create_dir_all(&home).unwrap();
            std::fs::write(home.join("launch.json"), serde_json::json!({ "backend": "kiro", "cmd": "sleep 600", "agent_def": "", "team": team, "member": name }).to_string()).unwrap();
            home
        };
        let (a, b) = (recipe("a"), recipe("b"));
        let cwd = ws.to_string_lossy().to_string();
        assert!(crate::tmux::new_session(&session, Some(&cwd), Some("sleep 600")).is_ok());
        crate::projects::adopt(&session, Some("tremove7")).unwrap();
        let id = crate::projects::project_for_session(&session).unwrap().unwrap().id;
        // The preview the person confirmed listed a and b; c joins before Confirm.
        let c = recipe("c");
        let r = handle_hub_request(&req("hub_team_remove", serde_json::json!({ "session": session, "team": team, "only": ["a", "b"] })), None).result.unwrap();
        let names = |k: &str| r[k].as_array().unwrap().iter().map(|v| v["name"].as_str().or(v.as_str()).unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(names("removed"), vec!["a", "b"], "{r}");
        assert_eq!(names("not_confirmed"), vec!["c"], "the newcomer is named, not removed: {r}");
        assert!(!a.exists() && !b.exists() && c.join("launch.json").exists(), "c's home is intact");
        // Round 8 (validator-2 note 58): the newcomer comes from the SAME
        // membership read; a later read failing cannot hide it.
        let (d, e) = (recipe("d"), recipe("e"));
        *crate::projects::managed::read_seam::AFTER.lock().unwrap() = Some((ws.join(".tmm/agents"), 1));
        let r = handle_hub_request(&req("hub_team_remove", serde_json::json!({ "session": session, "team": team, "only": ["c"] })), None);
        *crate::projects::managed::read_seam::AFTER.lock().unwrap() = None;
        let r = r.result.expect("one read, which succeeded");
        let left: Vec<&str> = r["not_confirmed"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
        assert_eq!(left, vec!["d", "e"], "{r}");
        assert!(d.exists() && e.exists());
        let _ = crate::projects::delete(&id);
        let _ = std::fs::remove_dir_all(&ws);
    }

    /// Board #422 (validator I9): a team restart that drops a member STOPS it
    /// the way the button does — its Stop mark is written, so a reboot
    /// restore does not bring back a member the definition no longer has.
    /// Narrowed by `only` to the departed window, so nothing is spawned.
    #[test]
    fn a_team_restart_that_drops_a_member_records_its_stop() {
        crate::projects::tests::use_test_store();
        let session = format!("tmm-tdrop-{}", std::process::id());
        let team = format!("tdrop{}", std::process::id());
        let ws = crate::config::test_scratch("tmm-tdrop-ws");
        let home = ws.join(".tmm/agents/gone");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(home.join("launch.json"), serde_json::json!({ "backend": "kiro", "cmd": "sleep 600", "agent_def": "", "team": team, "member": "gone" }).to_string()).unwrap();
        crate::projects::tests::resave_team(&serde_json::json!({ "name": team, "description": "", "members": serde_json::json!([
            { "name": "keep", "agent": { "name": "", "backend": "kiro", "model": "", "effort": "", "system": "x", "skills": "[]", "mcp": "[]" } },
        ]).to_string() }))
        .unwrap();
        let cwd = ws.to_string_lossy().to_string();
        assert!(crate::tmux::new_session(&session, Some(&cwd), Some("sleep 600")).is_ok());
        crate::tmux::rename_window(&format!("{session}:^"), "anchor").unwrap();
        crate::tmux::new_named_window(&session, "gone", &cwd).unwrap();
        crate::projects::adopt(&session, Some("tdrop")).unwrap();
        let id = crate::projects::project_for_session(&session).unwrap().unwrap().id;

        let r = handle_hub_request(&req("hub_team_restart", serde_json::json!({ "session": session, "team": team, "only": ["gone"] })), None);
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        let result = r.result.unwrap();
        assert_eq!(result["stopped"], serde_json::json!(["gone"]), "{result}");
        assert!(window_of_agent(&session, "gone").is_none(), "the departed member's window is closed");
        assert!(crate::projects::tests::restore_intents().stopped.contains(&(id.clone(), "gone".to_string())), "and its Stop is on record");

        let _ = crate::projects::delete(&id);
        crate::projects::teams_delete(&team).ok();
        let _ = std::fs::remove_dir_all(&ws);
    }

    /// Interrupt, against real tmux: the window SURVIVES (Escape cancels a
    /// turn, it does not kill a process), the derived state is reset to `idle`
    /// BEFORE the key is typed, and the room records the act — the feed row is
    /// half of the composer's interrupt affordance (owner, 2026-08-24: "发送
    /// interrupt 的状态在消息列表里也要展示出来").
    #[test]
    fn interrupting_a_managed_agent_leaves_the_window_and_says_so() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-interrupting_a");
        crate::projects::tests::use_test_store();
        let session = format!("tmm-int-{}", std::process::id());
        let ws = crate::config::test_scratch("tmm-int-ws");
        std::fs::create_dir_all(ws.join(".tmm/agents/dev")).unwrap();
        std::fs::write(ws.join(".tmm/agents/dev/launch.json"), "{}").unwrap();
        let created = server.run(&["new-session", "-d", "-s", &session, "-n", "dev", "-c",
                   &ws.to_string_lossy(), "sleep 60"]).is_ok();
        if !created {
            eprintln!("no tmux server — skipping");
            return;
        }
        // Cleanup even when an assertion panics (#251).
        let _cleanup = Cleanup(ws.clone());
        let created_project = crate::projects::adopt(&session, Some("int-test")).is_ok();
        // A turn is OPEN on that window: the state we are interrupting, with
        // a requester on its reply edge.
        let (hub, hub_root) = crate::agent_notifications::AgentNotificationHub::scratch_with_turn(
            &session, "dev", "[tmm chat 2026-09-28 03:50] lead: @dev do the long thing");
        telemetry::record_prompt(&session, "dev", "do the long thing");
        assert_eq!(telemetry::derive(&session, "dev", 0).state, "running");
        assert!(hub.holds_edge(&session, "dev"));

        let r = handle_hub_request(
            &req("hub_agent_interrupt", serde_json::json!({ "session": session, "agent": "dev" })),
            Some(&hub),
        );
        let _ = std::fs::remove_dir_all(hub_root);
        if !created_project {
            eprintln!("could not adopt a project — skipping the positive half");
        } else {
            assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
            let panes = crate::tmux::list_panes(&session).unwrap_or_default();
            assert!(panes.iter().any(|p| p.window_name == "dev"), "the window survives an interrupt");
            assert_eq!(
                telemetry::derive(&session, "dev", 0).state,
                "idle",
                "the cancelled turn is closed by the interrupt itself — no stop hook is coming"
            );
            assert!(!hub.holds_edge(&session, "dev"),
                "#256: the interrupt's end edge drops the turn's reply edge at the call site");
            let msgs = rooms::history_page(&project_room(&session).unwrap(), None, 10);
            let msgs = msgs["messages"].as_array().unwrap();
            assert!(
                msgs.iter().any(|m| m["body"].as_str().unwrap_or("").contains("[tmm] interrupted dev")),
                "the room records it: {msgs:?}"
            );
        }
    }

    /// Board #394: the FIRST read after a restart derives from the log. One
    /// managed agent has an open turn (a prompt, no end), another a turn the
    /// hooks missed and the screen ended (`auth_expired`). The process forgets
    /// everything, as a restart does; the server start's one replay
    /// (`recover_on_start`) runs, and the very first `hub_agents` and
    /// `hub_rooms` answer running, and idle with its detail. Before #394
    /// nothing replayed until a writer or a delivery question touched the
    /// session: an old pane read idle with no detail, a fresh one running
    /// from pane activity, and the sidebar had no state for either.
    #[test]
    fn the_first_agent_read_after_a_restart_derives_from_the_log() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-the_first_agen");
        use telemetry::PERSIST_IN_TEST;
        crate::projects::tests::use_test_store();
        let session = format!("tmm-394-{}", uuid::Uuid::new_v4().simple());
        let ws = crate::config::test_scratch("tmm-394-ws");
        for name in ["dev", "aux"] {
            std::fs::create_dir_all(ws.join(format!(".tmm/agents/{name}"))).unwrap();
            std::fs::write(ws.join(format!(".tmm/agents/{name}/launch.json")),
                r#"{"backend":"kiro","cmd":"kiro-cli chat --agent x","team":""}"#).unwrap();
        }
        let dir = ws.to_string_lossy().to_string();
        let tmux = |args: &[&str]| server.run(args).is_ok();
        if !tmux(&["new-session", "-d", "-s", &session, "-n", "dev", "-c", &dir, "sleep 120"]) {
            eprintln!("no tmux server — skipping");
            return;
        }
        let _cleanup = Cleanup(ws.clone());
        assert!(tmux(&["new-window", "-d", "-t", &format!("={session}:"), "-n", "aux", "-c", &dir, "sleep 120"]));
        crate::projects::adopt(&session, Some(&format!("r394-{}", &session[8..16]))).expect("adopt");

        // Board #419: the store's high-water AHEAD of the wall clock, as after
        // a restart over a log a faster clock wrote (or any test that left it
        // there): every fact here is OBSERVED, stamped by the store on one
        // clock, so the replay orders them as they happened. The missed end
        // was once dated with the wall-clock second (`record_missed_end_at`)
        // while its prompt was stamped above it: in the log it sorted BEFORE
        // the prompt, and the replay reopened the turn — under load, when an
        // earlier test had moved the high-water.
        let _ahead = telemetry::fix_activity_clock_at_next_second();
        PERSIST_IN_TEST.with(|p| p.set(true));
        telemetry::record_prompt(&session, "dev", "[tmm chat 2026-10-16 03:40] lead: @dev the long thing");
        telemetry::record_tool(&session, "dev", "Read", "/w/src/lib.rs");
        telemetry::record_prompt(&session, "aux", "[tmm chat 2026-10-16 03:40] lead: @aux review");
        let seen = telemetry::turn_version(&session, "aux");
        let missed = telemetry::record_missed_end(&session, "aux", "auth_expired", telemetry::Identity::Paint("auth_expired|394"), seen);
        PERSIST_IN_TEST.with(|p| p.set(false));
        assert_eq!(missed, telemetry::Missed::Ended);

        // The restart: memory and recovery marks gone, the log kept.
        telemetry::forget_process_state(&session);
        telemetry::recover_on_start();

        let r = handle_hub_request(&req("hub_agents", serde_json::json!({ "session": session })), None);
        assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
        let agents = r.result.unwrap()["agents"].as_array().cloned().unwrap();
        let row = |name: &str| {
            let a = agents.iter().find(|a| a["name"] == name).unwrap_or_else(|| panic!("no {name} in {agents:?}"));
            (a["state"].as_str().unwrap_or("").to_string(), a["detail"].as_str().unwrap_or("").to_string())
        };
        // A fresh pane reads `running` from pane activity alone when no fact
        // is in memory, so the open turn is told apart by its replayed tool
        // line, and the missed end by its state and detail.
        assert_eq!(row("dev"), ("running".to_string(), "Read /w/src/lib.rs".to_string()), "the open turn, on the first read");
        assert_eq!(row("aux"), ("idle".to_string(), "auth_expired".to_string()), "the missed end and its detail, on the first read");

        telemetry::forget_process_state(&session);
        telemetry::recover_on_start();
        let r = handle_hub_request(&req("hub_rooms", serde_json::json!({})), None);
        let states = r.result.unwrap()["states"].clone();
        assert_eq!(states[format!("{session}:dev")], "running", "the sidebar's first read too");
        assert_eq!(states[format!("{session}:aux")], "idle");
    }

    #[test]
    fn hub_log_since_ts_filters_older_messages() {
        crate::projects::tests::use_test_store();
        let (session, room) = unique("since");
        rooms::seed_msg(&room, &format!("{room}-1"), 100, "a", &[], "old");
        rooms::seed_msg(&room, &format!("{room}-2"), 200, "b", &[], "new");
        let r = handle_hub_request(
            &req("hub_log", serde_json::json!({ "session": session, "since_ts": 100 })),
            None,
        );
        let msgs = r.result.unwrap();
        let msgs = msgs.get("messages").and_then(|m| m.as_array()).unwrap();
        assert_eq!(msgs.len(), 1, "only the ts>100 message survives");
        assert_eq!(msgs[0].get("body").and_then(|b| b.as_str()), Some("new"));
    }

    /// Review C (2026-09-03): an incremental poll takes the newest `limit` rows
    /// and THEN drops what is older than `since_ts`. When more than `limit`
    /// messages arrived since the cursor, the older ones were never on the page
    /// and the client's cursor jumped past them — a permanent hole. On a since_ts
    /// query `has_more` therefore means "newer-than-since_ts rows remain behind
    /// this page", and the client walks `before_seq` until it reaches the cursor.
    #[test]
    fn hub_log_since_ts_reports_when_the_page_did_not_reach_the_cursor() {
        crate::projects::tests::use_test_store();
        // 250 messages, ts = n * 10. The client last saw ts 1000 (the 100th):
        // 150 messages are newer, one page holds 100.
        let (session, room) = unique("cursor");
        let seeded: Vec<serde_json::Value> = (1..=250)
            .map(|n| rooms::seed_msg(&room, &format!("{room}-m{n}"), n * 10, "human", &[], format!("b{n}").as_str()))
            .collect();
        let seq = |n: usize| seeded[n - 1]["seq"].as_i64().unwrap();
        let r = handle_hub_request(
            &req("hub_log", serde_json::json!({ "session": session, "since_ts": 1000, "limit": 100 })),
            None,
        );
        let v = r.result.expect("result");
        let msgs = v["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 100, "the newest page, all newer than the cursor");
        assert_eq!(msgs[0]["seq"], seq(151));
        assert_eq!(v["has_more"], true, "rows 101..150 are newer than the cursor and NOT on this page");
        assert_eq!(v["oldest_seq"], seq(151), "the cursor for the walk back");

        // The walk back: the page behind the 151st, still bounded by since_ts.
        let r = handle_hub_request(
            &req("hub_log", serde_json::json!({ "session": session, "since_ts": 1000, "limit": 100, "before_seq": seq(151) })),
            None,
        );
        let v = r.result.expect("result");
        let msgs = v["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 50, "rows 101..150 survive the since_ts filter");
        assert_eq!(msgs[0]["seq"], seq(101));
        assert_eq!(v["has_more"], false, "the raw page reached back past the cursor: nothing newer remains");

        // A poll whose page reaches the cursor says so even when the room has
        // plenty of older history behind it.
        let r = handle_hub_request(
            &req("hub_log", serde_json::json!({ "session": session, "since_ts": 2400, "limit": 100 })),
            None,
        );
        let v = r.result.expect("result");
        assert_eq!(v["messages"].as_array().unwrap().len(), 10);
        assert_eq!(v["has_more"], false, "everything newer than the cursor is on this page");

        // And a first load (no since_ts) keeps the paging meaning: history remains.
        let r = handle_hub_request(&req("hub_log", serde_json::json!({ "session": session, "limit": 100 })), None);
        assert_eq!(r.result.expect("result")["has_more"], true);
    }

    /// Board #383 (reviewer P2): an absent or null `as` is "not given"; an empty,
    /// blank or non-string one is refused, never answered with an automatic name.
    #[test]
    fn fork_as_is_absent_a_name_or_refused() {
        use serde_json::json;
        assert_eq!(fork_as(&json!({ "agent": "dev" })).unwrap(), None);
        assert_eq!(fork_as(&json!({ "as": null })).unwrap(), None);
        assert_eq!(fork_as(&json!({ "as": " mine " })).unwrap(), Some("mine"));
        for bad in [json!(""), json!("   "), json!(7), json!(["x"]), json!(true)] {
            let err = fork_as(&json!({ "as": bad.clone() })).unwrap_err();
            assert!(matches!(&err, RpcError::InvalidParams(m) if m.contains("as must be a non-empty agent name")), "{bad}: {err:?}");
        }
    }

    /// Board #389, end to end on a real (isolated) tmux: restart an agent that is
    /// not the first of its kind within seconds of creating it. The slot is not in
    /// the declaration yet (the capture loop settles one after 120 s), so
    /// `start_agent` falls back to a fresh launch — which asked the registry for the
    /// WINDOW name and answered "no agent named 'rfe-2' in the registry", after the
    /// restart had already killed the window. It now starts what the recipe says:
    /// the same window, the same home, the same definition and spawner.
    #[test]
    fn a_restart_before_the_slot_settles_brings_the_agent_back_in_its_own_home() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_restart_befo");
        crate::projects::tests::use_test_store();
        let mut scratch = crate::tmux::Scratch::new("restart-fallback");
        let session = scratch.session("s");
        let ws = std::path::PathBuf::from(scratch.path());
        let created = server.run(&["new-session", "-d", "-s", &session, "-n", "lead", "-c", &ws.to_string_lossy(), "cat"]).is_ok();
        if !created {
            eprintln!("no tmux server — skipping");
            return;
        }
        crate::projects::adopt(&session, Some("restart-fallback-test")).expect("adopt project");
        crate::projects::registry_save(&serde_json::json!({
            "name": "rfe", "backend": "kiro", "model": "", "effort": "", "input_mode": "steer",
            "system": "Restart fallback persona.", "skills": "[]", "mcp": "[]"
        }))
        .unwrap();
        let spawn = || crate::projects::spawn::spawn(&crate::projects::spawn::SpawnRequest { session: &session, agent: "rfe", by: "lead", ..Default::default() });
        assert_eq!(spawn().unwrap()["window_name"], "rfe");
        // The name is taken, as a fork's always is: the window is "rfe-2", no registry name.
        assert_eq!(spawn().unwrap()["window_name"], "rfe-2");
        let home = ws.join(".tmm/agents/rfe-2");
        let recipe = || -> serde_json::Value { serde_json::from_str(&std::fs::read_to_string(home.join("launch.json")).unwrap()).unwrap() };
        assert_eq!(recipe()["agent_def"], "rfe");

        // What `hub_agent_restart` does: kill the window, then start the agent again.
        let window = window_of_agent(&session, "rfe-2").expect("the agent is running");
        crate::tmux::kill_window(&format!("{session}:{window}")).unwrap();
        assert!(window_of_agent(&session, "rfe-2").is_none());
        let resumed = start_agent(&session, "rfe-2", crate::projects::start_permit(&session, "rfe-2").unwrap()).expect("the restart brings it back instead of losing it");
        assert!(!resumed, "the slot was not settled, so this is the fresh-launch fallback");
        assert!(window_of_agent(&session, "rfe-2").is_some(), "and the agent is running again, in its own window");
        let again = recipe();
        assert_eq!((again["agent_def"].as_str(), again["spawned_by"].as_str()), (Some("rfe"), Some("lead")), "its definition and spawner are what they were: {again}");
        assert!(!ws.join(".tmm/agents/rfe-3").exists() && !ws.join(".tmm/agents/rfe-2-2").exists(), "no second home");
        crate::projects::registry_delete("rfe").ok();
    }

    /// Board #88: a start is a start. A FRESH spawn of a backend with a ready
    /// edge (pi) marks its window starting, so a line sent at launch is held
    /// until the CLI's ready furniture shows (here it never does: no pi in the
    /// test environment, the pane stays a shell); a backend without one (omp)
    /// marks nothing, so its lines are typed as before.
    #[test]
    fn a_fresh_spawn_holds_its_lines_only_for_a_backend_with_a_ready_edge() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "hub-a_fresh_spawn");
        crate::projects::tests::use_test_store();
        let mut scratch = crate::tmux::Scratch::new("spawn-hold");
        let session = scratch.session("s");
        let ws = std::path::PathBuf::from(scratch.path());
        let created = server.run(&["new-session", "-d", "-s", &session, "-n", "lead", "-c", &ws.to_string_lossy(), "cat"]).is_ok();
        if !created {
            eprintln!("no tmux server — skipping");
            return;
        }
        *crate::projects::delivery::START_TIMEOUT_IN_TEST.lock().unwrap() = Some(std::time::Duration::from_secs(2));
        struct Reset;
        impl Drop for Reset { fn drop(&mut self) { *crate::projects::delivery::START_TIMEOUT_IN_TEST.lock().unwrap() = None; } }
        let _reset = Reset;
        crate::projects::adopt(&session, Some("spawn-hold-test")).expect("adopt project");
        for (name, backend) in [("hpi", "pi"), ("homp", "omp")] {
            crate::projects::registry_save(&serde_json::json!({
                "name": name, "backend": backend, "model": "", "effort": "", "system": "Hold persona.", "skills": "[]", "mcp": "[]"
            }))
            .unwrap();
            crate::projects::spawn::spawn(&crate::projects::spawn::SpawnRequest { session: &session, agent: name, by: "lead", ..Default::default() }).unwrap();
        }
        assert!(crate::projects::delivery::is_starting(&session, "hpi"), "pi's fresh spawn is held until pi is ready");
        assert!(!crate::projects::delivery::is_starting(&session, "homp"), "omp has no ready edge, so nothing is held");
        // The hold's deadline path is the restart's: after the timeout the mark
        // stays and the room says the window never became ready.
        let said = || rooms::history_page(&project_room(&session).unwrap(), None, 100)["messages"].as_array().unwrap().iter()
            .any(|m| m["body"].as_str().is_some_and(|t| t == "[tmm] hpi has not become ready after 2 s"));
        crate::test_wait::until("the stuck start is reported as a restart's is", std::time::Duration::from_secs(15), said);
        assert!(crate::projects::delivery::is_starting(&session, "hpi"), "and its lines stay held");
        for name in ["hpi", "homp"] {
            crate::projects::registry_delete(name).ok();
        }
    }
}

#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
mod restart_tests;

/// Board #219: a held line is delivered once, or its sender is told.
#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
mod held_stop_tests;

/// Board #118: a failed project read is an error at the door and inside every method.
#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
mod door_tests;

/// Board #122: a wake's claim and its room line are one store transaction.
#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
mod wake_tests;

/// The desktop-gate source contract, moved whole from `tests` (board #112 round 2).
#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
mod gate_tests;
