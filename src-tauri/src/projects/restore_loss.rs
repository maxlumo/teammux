//! A tmux server lost in the same boot is told, once, and restored only by a
//! person's act (board #211, incident #192; projects.md § A same-boot loss
//! is told, never restored by itself). The record is the capture tick's
//! (`store::restore_loss`); this module tells it, shows it and clears it.

use super::restore;
use super::store::{Loss, OnceLine, SlotKind};
use super::with_store;

/// The head every loss line starts with after `[tmm] `: the `alert` row of
/// `rooms::news_kind`'s case table (TS `newsKind`) is this head from the
/// notice sender, and nothing else rings.
pub const HEAD: &str = "tmux server lost at ";

/// One lost project as the person reads it: what a `--run` would start now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lost {
    pub id: String,
    pub name: String,
    pub room: String,
    pub windows: usize,
    pub agents: Vec<String>,
}

/// The checkpoints a restore reads (`show`, a run's admission): while a loss stands, its own kept
/// evidence and nothing after it, so a server that appeared since (a bare `tmux`, an `up` of one lost
/// project) cannot make what was lost unknown (ruling 211-7); otherwise the socket's own.
pub fn checkpoints(socket: &str) -> Result<(Option<super::store::Checkpoint>, Option<super::store::Checkpoint>), String> {
    if let Some(loss) = standing(socket)? {
        return Ok((Some(loss.evidence), None));
    }
    with_store(|s| Ok((s.checkpoint(socket)?, s.checkpoint_prev(socket)?)))
}

/// The loss that stands: recorded in THIS boot. After a reboot the reboot restore owns the
/// evidence (projects.md § After a host reboot), so a record of an earlier boot is not read.
pub fn standing(socket: &str) -> Result<Option<Loss>, String> {
    Ok(with_store(|s| s.loss(socket))?.filter(|l| restore::tick_boot().as_deref() == Some(l.boot_id.as_str())))
}

/// The sessions running now, from ONE listing (ruling 211-13, P2-F); `None` when it cannot be
/// read (an unknown answer is never "nothing runs": no notice ends on it).
fn live_sessions() -> Option<std::collections::HashSet<String>> {
    match crate::tmux::list_sessions() {
        Ok(v) => Some(v.into_iter().map(|s| s.name).collect()),
        Err(e) if crate::tmux::session_confirmed_absent(&e) => Some(Default::default()),
        Err(_) => None,
    }
}

/// The lost projects still DOWN, by name: the plan over the loss's own evidence (a person's down or
/// Stop is already out of it), less every project whose session runs again; and whether that was
/// known (the session listing answered).
pub fn lost_now(socket: &str) -> Result<(Vec<Lost>, bool), String> {
    let Some(loss) = standing(socket)? else { return Ok((Vec::new(), true)) };
    let plan = restore::plan(&loss.evidence, &super::restore_run::declared()?, &with_store(|s| s.restore_intents())?, true, &restore::LiveFacts);
    let live = live_sessions();
    let mut out: Vec<Lost> = plan
        .projects
        .iter()
        .filter(|p| !p.windows.is_empty() && !live.as_ref().is_some_and(|l| l.contains(&p.session)))
        .map(|p| Lost {
            id: p.id.clone(),
            name: p.name.clone(),
            room: room_of(&p.id, &p.session),
            windows: p.windows.len(),
            agents: p.windows.iter().filter(|w| w.kind == SlotKind::Agent).map(|w| w.name.clone()).collect(),
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok((out, live.is_some()))
}

/// `lost_now`'s projects.
pub fn lost_projects(socket: &str) -> Result<Vec<Lost>, String> {
    Ok(lost_now(socket)?.0)
}

fn room_of(id: &str, session: &str) -> String {
    with_store(|s| s.project(id)).ok().flatten().map(|r| if r.room.is_empty() { format!("proj:{}", r.session) } else { r.room }).unwrap_or_else(|| format!("proj:{session}"))
}

fn clock(at: u64) -> String {
    chrono::DateTime::from_timestamp(at as i64, 0).map(|t| t.with_timezone(&chrono::Local).format("%H:%M").to_string()).unwrap_or_default()
}

fn count(n: usize, one: &str, many: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {many}") }
}

fn what(p: &Lost) -> String {
    let mut s = format!("{} ({}", p.name, count(p.windows, "window", "windows"));
    if !p.agents.is_empty() {
        s.push_str(&format!(", {}: {}", count(p.agents.len(), "agent", "agents"), p.agents.join(", ")));
    }
    s.push(')');
    s
}

/// The lines of one loss: ONE ringing `alert` line, in the first lost
/// project's room, naming every lost project; a non-ringing `[tmm]` record in
/// each other lost room. Facts and the person's act only, never an
/// imperative: restored agents read them as room background (tmm-cli.md #507).
pub fn lines(socket: &str, loss: &Loss, lost: &[Lost]) -> Vec<OnceLine> {
    let Some(first) = lost.first() else { return Vec::new() };
    let when = clock(loss.at);
    let id = |p: &Lost| format!("loss:{socket}:{}:{}", loss.lost_gen, p.id);
    let all = lost.iter().map(what).collect::<Vec<_>>().join("; ");
    let mut out = vec![OnceLine {
        room: first.room.clone(),
        id: id(first),
        sender: super::delivery::NOTICE_SENDER.into(),
        body: format!("[tmm] {HEAD}{when} (this boot): {all}. Nothing was restarted; nothing is restored until a person asks, with Restore on the app's notice bar or `tmm project restore --run`."),
    }];
    for p in &lost[1..] {
        out.push(OnceLine {
            room: p.room.clone(),
            id: id(p),
            sender: super::delivery::NOTICE_SENDER.into(),
            body: format!("[tmm] the tmux server was lost at {when} (this boot); this project was not restarted (the notice is in {}'s room)", first.name),
        });
    }
    out
}

/// After each capture tick: tell a recorded, untold loss. Idempotent, so a
/// gateway that died between the record and the lines finishes here at its
/// next tick, and a line already written is never written again.
pub fn tell_if_due(socket: &str) {
    let Ok(Some(loss)) = standing(socket) else { return };
    let (lost, known) = match lost_now(socket) {
        Ok(l) => l,
        Err(e) => return eprintln!("projects: a lost tmux server cannot be told yet: {e}"),
    };
    if loss.told {
        // The loss ends when nothing lost is still down (each brought back by its own `up`), and
        // says so with a record line, so every connected shell re-reads (ruling 211-12 (2)).
        if lost.is_empty() && known {
            let first = loss.evidence.projects.first().map(|p| room_of(&p.id, &p.session));
            if with_store(|s| s.clear_loss(socket)).unwrap_or(false) {
                record_line(first, "[tmm] nothing the lost tmux server held is left to restore; the loss notice ended");
            }
        }
        return;
    }
    let lines = lines(socket, &loss, &lost);
    if lines.is_empty() {
        // Nothing a run would bring back (a person's down or Stop): no notice, and no standing loss.
        let _ = with_store(|s| s.clear_loss(socket));
        return;
    }
    let ts = chrono::Utc::now().timestamp_millis();
    match with_store(|s| s.tell_loss(socket, loss.lost_gen, &lines, ts)) {
        Ok(pushed) => super::rooms::push_stored(&pushed),
        Err(e) => eprintln!("projects: a lost tmux server cannot be told yet: {e}"),
    }
}

/// A non-ringing record line from the notice sender, written once (a dismiss, an end).
fn record_line(room: Option<String>, body: &str) {
    let Some(room) = room else { return };
    let line = OnceLine { room, id: format!("loss-record:{}", uuid::Uuid::new_v4()), sender: super::delivery::NOTICE_SENDER.into(), body: body.into() };
    if let Ok(pushed) = with_store(|s| s.append_once(&line)) {
        super::rooms::push_stored(&pushed);
    }
}

/// The loss as `project_restore` show carries it (with `dismissed`); the app shell's one bar
/// reads it only while it is not dismissed (board #211).
pub fn loss_view(socket: &str) -> Option<serde_json::Value> {
    let loss = standing(socket).ok().flatten()?;
    let lost = lost_projects(socket).unwrap_or_default();
    Some(serde_json::json!({
        "at": loss.at,
        "gen": loss.lost_gen,
        "dismissed": loss.dismissed,
        "projects": lost.iter().map(|p| serde_json::json!({ "name": p.name, "windows": p.windows, "agents": p.agents })).collect::<Vec<_>>(),
    }))
}

/// `show` with the standing loss.
pub fn shown(show: Result<serde_json::Value, String>, socket: &str) -> Result<serde_json::Value, String> {
    let mut v = show?;
    if let Some(l) = loss_view(socket) {
        v["loss"] = l;
    }
    Ok(v)
}

/// A restore run's admission clears the standing loss: the person acted.
pub fn admitted<T>(a: T, socket: &str) -> T {
    let _ = with_store(|s| s.clear_loss(socket));
    a
}

/// `project_restore` as the RPC receives it (ruling 211-11): a run that names the loss it was
/// confirmed for (`loss_gen`, from the confirm the person saw) runs only while that loss still
/// stands; another or none is refused and nothing is run. A run without one is the CLI's.
/// A run that also names the projects its confirm showed (`loss_names`) runs only while exactly
/// those are still down (validator-2 on 2b1e4659: alpha was brought up under an open confirm that
/// still said 'alpha, beta', and the run went out under that label).
pub fn pinned_rpc(action: &str, loss_gen: Option<u64>, loss_names: Option<Vec<String>>) -> Result<serde_json::Value, String> {
    if let (Some(gen), "run" | "dismiss") = (loss_gen, action) {
        let socket = restore::socket_key();
        if standing(&socket)?.map(|l| l.lost_gen) != Some(gen) {
            return Err(format!("the loss this {action} was confirmed for no longer stands; nothing was run"));
        }
        if let Some(mut confirmed) = loss_names {
            let mut now: Vec<String> = lost_projects(&socket)?.into_iter().map(|p| p.name).collect();
            confirmed.sort();
            now.sort();
            if confirmed != now {
                return Err(format!("what is still down changed since the confirm ({}); nothing was run", now.join(", ")));
            }
        }
    }
    super::restore_run::restore_rpc(action)
}

/// The actions `project_restore` routes here: `dismiss` clears the notice
/// and keeps the evidence, and answers as `show` does.
pub fn rpc(action: &str, socket: &str, show: impl FnOnce() -> Result<serde_json::Value, String>) -> Result<serde_json::Value, String> {
    match action {
        // The bar's read (ruling 211-9 (C)): the record's one row first, the plan only when a
        // loss stands, so a healthy server answers from one meta read.
        "loss" => Ok(serde_json::json!({ "loss": loss_view(socket).filter(|v| v["dismissed"] != true) })),
        "dismiss" => {
            // Ruling 211-13 (C): marks the loss dismissed and deletes nothing; a run still restores it.
            let first = lost_projects(socket).unwrap_or_default().first().map(|p| p.room.clone());
            let dismissed = with_store(|s| s.dismiss_loss(socket))?;
            if dismissed {
                record_line(first, "[tmm] the notice of the lost tmux server was dismissed; what was lost is still restorable with `tmm project restore --run`");
            }
            let mut v = show()?;
            v["dismissed"] = dismissed.into();
            Ok(v)
        }
        other => Err(format!("unknown restore action '{other}' (show, run, abandon, dismiss or loss)")),
    }
}

#[cfg(test)]
#[path = "restore_loss_tests.rs"]
mod tests;
