//! The record of a tmux server lost in the same boot (board #211, incident
//! #192): decided in the capture tick's own transaction from the checkpoint
//! it replaces, so no new polling and no tmux command; told once, by lines
//! whose message ids are their identity, so a gateway that dies between the
//! record and the lines finishes the telling at its next tick and never
//! repeats it.

use super::*;

/// `restore_loss:<socket>`: one per loss, until a restore run's admission, a
/// person's dismiss, or nothing lost still down clears it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Loss {
    /// Unix seconds of the tick that found the server gone or replaced.
    pub at: u64,
    pub boot_id: String,
    /// The gen of the checkpoint that last saw the lost server live: the
    /// loss's identity (its lines' ids carry it).
    pub lost_gen: u64,
    /// The lines were written (or there was nothing to tell).
    pub told: bool,
    /// The checkpoint that last saw the lost server live, kept WITH the loss (ruling 211-7): a
    /// server that appears later (a person's bare `tmux`, an `up` of one lost project) publishes
    /// checkpoints that would replace it, and what was lost must stay known while the loss stands.
    pub evidence: Checkpoint,
    /// The person dismissed the notice (ruling 211-13 (C)): no bar, and nothing deleted: the loss
    /// still stands, `show` says so, and a run still restores it.
    #[serde(default)]
    pub dismissed: bool,
}

const LOSS: &str = "restore_loss:";

/// In the tick's transaction, before `now` replaces `prev`: a loss is the
/// previous checkpoint of THIS boot having seen a server with at least one
/// project live, and this one seeing no server or another instance. A
/// further empty tick finds an empty previous checkpoint and records
/// nothing, so a loss is recorded once.
pub(super) fn record_if_lost(tx: &rusqlite::Transaction<'_>, socket: &str, prev: Option<&Checkpoint>, now: &Checkpoint) -> Result<(), String> {
    let Some(prev) = prev else { return Ok(()) };
    let same_boot = matches!((&prev.boot_id, &now.boot_id), (Some(a), Some(b)) if a == b);
    if !same_boot || prev.tmux.is_none() || prev.projects.is_empty() || now.tmux == prev.tmux {
        return Ok(());
    }
    // Ruling 211-13 (D): a loss while one of this boot stands ADDS to it: the standing evidence is
    // kept and the newly lost projects join it; it is told once more (a new gen, new line ids).
    // For a project in both, the NEWER entry wins (reviewer on 2b1e4659: a project that came back,
    // changed and was lost again must be restored as it was the second time, its agents' current
    // conversations, never the first loss's).
    let boot = now.boot_id.clone().unwrap_or_default();
    let mut evidence = prev.clone();
    let standing = loss_in(tx, socket)?.filter(|l| l.boot_id == boot);
    if let Some(standing) = &standing {
        let mut kept = standing.evidence.clone();
        kept.projects.retain(|k| !prev.projects.iter().any(|p| p.id == k.id));
        kept.projects.extend(prev.projects.iter().cloned());
        evidence = kept;
    }
    // A loss is NEW news only when a project it took was not the person's own down: the down of the
    // last project while a loss stands (tmux exits with it) merges and is not told again, and
    // keeps a dismiss.
    let fresh = prev.projects.iter().any(|p| !has_meta(tx, &format!("{}{}", super::restore::DOWN, p.id)));
    let (told, dismissed) = match &standing {
        Some(l) if !fresh => (l.told, l.dismissed),
        _ => (false, false),
    };
    let lost_gen = match &standing { Some(l) if !fresh => l.lost_gen, _ => prev.gen };
    let loss = Loss { at: now.at, boot_id: boot, lost_gen, told, evidence, dismissed };
    let value = serde_json::to_string(&loss).map_err(|e| format!("encode loss: {e}"))?;
    tx.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2",
        params![format!("{LOSS}{socket}"), value],
    )
    .map_err(|e| format!("record loss: {e}"))?;
    Ok(())
}

fn has_meta(conn: &rusqlite::Connection, key: &str) -> bool {
    conn.query_row("SELECT 1 FROM meta WHERE key = ?1", params![key], |_| Ok(())).optional().ok().flatten().is_some()
}

fn loss_in(conn: &rusqlite::Connection, socket: &str) -> Result<Option<Loss>, String> {
    let v: Option<String> = conn
        .query_row("SELECT value FROM meta WHERE key = ?1", params![format!("{LOSS}{socket}")], |r| r.get(0))
        .optional()
        .map_err(|e| format!("read loss: {e}"))?;
    v.map(|v| serde_json::from_str(&v).map_err(|e| format!("unreadable loss record for {socket}: {e}"))).transpose()
}

impl Store {
    /// The socket's standing loss, told or not.
    pub fn loss(&self, socket: &str) -> Result<Option<Loss>, String> {
        loss_in(&self.conn, socket)
    }

    /// Clear the standing loss (a restore run's admission, a person's
    /// dismiss); `true` if there was one. The checkpoints are not touched.
    pub fn clear_loss(&self, socket: &str) -> Result<bool, String> {
        let n = self
            .conn
            .execute("DELETE FROM meta WHERE key = ?1", params![format!("{LOSS}{socket}")])
            .map_err(|e| format!("clear loss: {e}"))?;
        Ok(n > 0)
    }

    /// Mark the standing loss dismissed; `true` if there was one to mark. Deletes nothing.
    pub fn dismiss_loss(&self, socket: &str) -> Result<bool, String> {
        let Some(mut loss) = loss_in(&self.conn, socket)?.filter(|l| !l.dismissed) else { return Ok(false) };
        loss.dismissed = true;
        let value = serde_json::to_string(&loss).map_err(|e| format!("encode loss: {e}"))?;
        self.conn.execute("UPDATE meta SET value = ?2 WHERE key = ?1", params![format!("{LOSS}{socket}"), value]).map_err(|e| format!("dismiss loss: {e}"))?;
        Ok(true)
    }

    /// One record line, written once by its id (a dismiss's).
    pub fn append_once(&mut self, line: &OnceLine) -> Result<Vec<HubMsg>, String> {
        let ts = chrono::Utc::now().timestamp_millis();
        Ok(super::rooms::hub_append_once_in(&self.conn, line, ts)?.into_iter().collect())
    }

    /// Tell the loss `lost_gen` once: in ONE transaction, and only while the
    /// record is still that loss and untold, append each line unless its id
    /// exists and mark the record told. The rows inserted now, for the caller
    /// to push after the commit.
    pub fn tell_loss(&mut self, socket: &str, lost_gen: u64, lines: &[OnceLine], ts: i64) -> Result<Vec<HubMsg>, String> {
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|e| format!("tell loss: {e}"))?;
        let Some(mut loss) = loss_in(&tx, socket)?.filter(|l| l.lost_gen == lost_gen && !l.told) else { return Ok(Vec::new()) };
        let mut pushed = Vec::new();
        for line in lines {
            pushed.extend(super::rooms::hub_append_once_in(&tx, line, ts)?);
        }
        loss.told = true;
        let value = serde_json::to_string(&loss).map_err(|e| format!("encode loss: {e}"))?;
        tx.execute("UPDATE meta SET value = ?2 WHERE key = ?1", params![format!("{LOSS}{socket}"), value]).map_err(|e| format!("mark loss told: {e}"))?;
        tx.commit().map_err(|e| format!("commit loss: {e}"))?;
        Ok(pushed)
    }
}
