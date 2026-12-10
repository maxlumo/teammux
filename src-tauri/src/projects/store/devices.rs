//! The devices a gateway admits, and their key families (board #237, S3b of #218; plan
//! docs/exec-plans/2026-12-08-per-device-login.md § 4 'Rotation', 'Idle expiry', 'Lineage'; ruling
//! 237-1).
//!
//! PUBLIC keys only: a copy of state.db admits nobody. Every key ever announced for a device is
//! kept (its family): `current`, `pending`, `dead` (a dead key stays acceptable for
//! [`OVERLAP_SECS`] after its successor's first use). Rows are never deleted: a revoked device's
//! keys stay refused and its lineage stays readable. Expiry is DERIVED from `last_seen`, never
//! stored. Every change here happens in ONE transaction and only on a CONFIRMED event (a confirmed
//! login, an announce inside a confirmed session, a person's act): `device_role` is read-only.

use super::*;

/// The old key stays acceptable this long after the new one's first use (ruling 218-7 (ii)).
pub const OVERLAP_SECS: i64 = 60;
/// A device with no confirmed login for this long is expired (decision 1).
pub const IDLE_SECS: i64 = 30 * 24 * 3600;
/// Rotation is offered when the current key is this old and nothing is pending.
pub const ROTATE_SECS: i64 = 24 * 3600;

/// One device row, as the list shows it. No key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeviceRow {
    pub id: String,
    pub name: String,
    pub admin: bool,
    pub how: String,
    pub admitted_by: String,
    pub admitted_at: i64,
    pub last_seen: i64,
    pub revoked_at: Option<i64>,
    pub revoked_why: Option<String>,
}

impl DeviceRow {
    /// live, expired or revoked, at `now`.
    pub fn state(&self, now: i64) -> &'static str {
        if self.revoked_at.is_some() {
            "revoked"
        } else if now - self.last_seen >= IDLE_SECS {
            "expired"
        } else {
            "live"
        }
    }
}

/// A notice for the person (#211's standing kind): an enrolment, a revocation, a reuse, a changed key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NoticeRow {
    pub id: i64,
    pub at: i64,
    pub kind: String,
    pub device: Option<String>,
    pub by: Option<String>,
    pub dismissed_at: Option<i64>,
    pub dismissed_by: Option<String>,
}

/// What a key is to its device right now (read-only).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Current,
    Pending,
    /// Dead, inside its overlap.
    Overlap,
    /// Dead, past its overlap: a confirmed use is a reuse.
    Dead,
}

/// What a confirmed login did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoginOutcome {
    /// Admitted; `rotate`: the gateway offers rotation.
    Ok { rotate: bool },
    /// A reuse: the device is now revoked, the login refused.
    Reuse,
    /// Revoked, expired, or the key is not this device's: refused, nothing changed.
    Refused,
}

/// What an announce did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnnounceOutcome {
    /// Recorded as pending, or the same pending again (idempotent).
    Pending,
    /// A different successor while one is pending: the device is now revoked.
    Reuse,
    /// Refused, nothing changed (why).
    Refused(&'static str),
}

/// Who did a person's act: the host's tmm, or a device.
pub const HOST: &str = "host";

fn sql<E: std::fmt::Display>(what: &'static str) -> impl Fn(E) -> String {
    move |e| format!("{what}: {e}")
}

impl Store {
    /// The v45 shape (also a heal floor).
    pub(super) fn ensure_devices(&self) -> Result<(), String> {
        self.conn
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS devices (
                   id          TEXT PRIMARY KEY,
                   name        TEXT NOT NULL,
                   admin       INTEGER NOT NULL DEFAULT 0,
                   how         TEXT NOT NULL CHECK (how IN ('pair', 'token')),
                   admitted_by TEXT NOT NULL,
                   admitted_at INTEGER NOT NULL,
                   last_seen   INTEGER NOT NULL,
                   revoked_at  INTEGER,
                   revoked_why TEXT CHECK (revoked_why IN ('person', 'reuse', 'all', 'admitter'))
                 );
                 CREATE TABLE IF NOT EXISTS device_keys (
                   key          BLOB PRIMARY KEY CHECK (length(key) = 32),
                   device       TEXT NOT NULL REFERENCES devices(id) ON DELETE CASCADE,
                   state        TEXT NOT NULL CHECK (state IN ('current', 'pending', 'dead')),
                   announced_at INTEGER NOT NULL,
                   current_at   INTEGER,
                   retired_at   INTEGER
                 );
                 CREATE UNIQUE INDEX IF NOT EXISTS device_keys_one_current ON device_keys(device) WHERE state = 'current';
                 CREATE UNIQUE INDEX IF NOT EXISTS device_keys_one_pending ON device_keys(device) WHERE state = 'pending';
                 CREATE TABLE IF NOT EXISTS gateway_identity (
                   id        INTEGER PRIMARY KEY CHECK (id = 1),
                   static_fp BLOB NOT NULL CHECK (length(static_fp) = 32)
                 );
                 CREATE TABLE IF NOT EXISTS device_notices (
                   id           INTEGER PRIMARY KEY AUTOINCREMENT,
                   at           INTEGER NOT NULL,
                   kind         TEXT NOT NULL CHECK (kind IN ('enrolled', 'revoked', 'reuse', 'key_changed')),
                   device       TEXT,
                   by           TEXT,
                   dismissed_at INTEGER,
                   dismissed_by TEXT
                 );",
            )
            .map_err(sql("ensure devices"))
    }

    fn device_row(&self, id: &str) -> Result<Option<DeviceRow>, String> {
        self.conn
            .query_row(
                "SELECT id, name, admin, how, admitted_by, admitted_at, last_seen, revoked_at, revoked_why FROM devices WHERE id = ?1",
                params![id],
                read_device,
            )
            .optional()
            .map_err(sql("read device"))
    }

    /// Every device, oldest first.
    pub fn devices(&self) -> Result<Vec<DeviceRow>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, name, admin, how, admitted_by, admitted_at, last_seen, revoked_at, revoked_why FROM devices ORDER BY admitted_at, id")
            .map_err(sql("prepare devices"))?;
        let rows = stmt.query_map([], read_device).map_err(sql("query devices"))?.collect::<Result<Vec<_>, _>>().map_err(sql("read devices"))?;
        Ok(rows)
    }

    /// One device, if any.
    pub fn device(&self, id: &str) -> Result<Option<DeviceRow>, String> {
        self.device_row(id)
    }

    /// Whose key `key` is, and what it is to that device at `now`; `None` for a key no family holds.
    /// Read-only: an unconfirmed message 1 changes nothing.
    pub fn device_role(&self, key: &[u8; 32], now: i64) -> Result<Option<(DeviceRow, Role)>, String> {
        let found: Option<(String, String, Option<i64>)> = self
            .conn
            .query_row("SELECT device, state, retired_at FROM device_keys WHERE key = ?1", params![&key[..]], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional()
            .map_err(sql("read device key"))?;
        let Some((id, state, retired)) = found else { return Ok(None) };
        let Some(row) = self.device_row(&id)? else { return Ok(None) };
        let role = match state.as_str() {
            "current" => Role::Current,
            "pending" => Role::Pending,
            _ if retired.is_some_and(|r| now - r < OVERLAP_SECS) => Role::Overlap,
            _ => Role::Dead,
        };
        Ok(Some((row, role)))
    }

    /// The live devices (neither revoked nor expired) at `now`.
    pub fn live_devices(&self, now: i64) -> Result<usize, String> {
        Ok(self.devices()?.iter().filter(|d| d.state(now) == "live").count())
    }

    /// The fingerprint of `S`'s public key the devices were paired to, if recorded.
    pub fn static_fp(&self) -> Result<Option<[u8; 32]>, String> {
        let v: Option<Vec<u8>> = self.conn.query_row("SELECT static_fp FROM gateway_identity WHERE id = 1", [], |r| r.get(0)).optional().map_err(sql("read gateway identity"))?;
        Ok(v.and_then(|v| v.try_into().ok()))
    }

    /// Does `fp` stop pairing: another fingerprint is recorded while a live device exists?
    pub fn static_fp_blocks(&self, fp: &[u8; 32], now: i64) -> Result<bool, String> {
        Ok(self.static_fp()?.is_some_and(|had| &had != fp) && self.live_devices(now)? > 0)
    }

    /// At the gateway's start: a mismatch that blocks pairing posts ONE `key_changed` notice (not
    /// again while the same one stands undismissed). Answers whether pairing is blocked.
    pub fn check_static_fp(&self, fp: &[u8; 32], now: i64) -> Result<bool, String> {
        self.in_transaction("check gateway identity", || {
            if !self.static_fp_blocks(fp, now)? {
                return Ok(false);
            }
            let standing: bool = self
                .conn
                .query_row("SELECT EXISTS(SELECT 1 FROM device_notices WHERE kind = 'key_changed' AND dismissed_at IS NULL)", [], |r| r.get(0))
                .map_err(sql("read key notice"))?;
            if !standing {
                self.notice(now, "key_changed", None, None)?;
            }
            Ok(true)
        })
    }

    fn set_static_fp(&self, fp: &[u8; 32]) -> Result<(), String> {
        self.conn
            .execute("INSERT INTO gateway_identity (id, static_fp) VALUES (1, ?1) ON CONFLICT(id) DO UPDATE SET static_fp = excluded.static_fp", params![&fp[..]])
            .map(|_| ())
            .map_err(sql("write gateway identity"))
    }

    fn notice(&self, now: i64, kind: &str, device: Option<&str>, by: Option<&str>) -> Result<(), String> {
        self.conn
            .execute("INSERT INTO device_notices (at, kind, device, by) VALUES (?1, ?2, ?3, ?4)", params![now, kind, device, by])
            .map(|_| ())
            .map_err(sql("write device notice"))
    }

    /// Admit a device in ONE transaction: its row, its first key (current), `S`'s fingerprint when
    /// none is recorded or no live device holds the old one, and the `enrolled` notice. Refused,
    /// with nothing written, when `fp` is blocked or the key is in any family.
    #[allow(clippy::too_many_arguments)]
    pub fn enrol_device(&self, id: &str, name: &str, admin: bool, how: &str, by: &str, key: &[u8; 32], fp: &[u8; 32], now: i64) -> Result<(), String> {
        self.in_transaction("enrol device", || {
            if self.static_fp_blocks(fp, now)? {
                return Err("this gateway's static key is not the one its devices were paired to".into());
            }
            let known: bool = self.conn.query_row("SELECT EXISTS(SELECT 1 FROM device_keys WHERE key = ?1)", params![&key[..]], |r| r.get(0)).map_err(sql("read device key"))?;
            if known {
                return Err("this device key is already known".into());
            }
            self.set_static_fp(fp)?;
            self.conn
                .execute(
                    "INSERT INTO devices (id, name, admin, how, admitted_by, admitted_at, last_seen) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
                    params![id, name, admin, how, by, now],
                )
                .map_err(sql("write device"))?;
            self.conn
                .execute("INSERT INTO device_keys (key, device, state, announced_at, current_at) VALUES (?1, ?2, 'current', ?3, ?3)", params![&key[..], id, now])
                .map_err(sql("write device key"))?;
            self.notice(now, "enrolled", Some(id), Some(by))
        })
    }

    fn revoke_in(&self, id: &str, why: &str, by: Option<&str>, now: i64) -> Result<bool, String> {
        let n = self
            .conn
            .execute("UPDATE devices SET revoked_at = ?2, revoked_why = ?3 WHERE id = ?1 AND revoked_at IS NULL", params![id, now, why])
            .map_err(sql("revoke device"))?;
        if n > 0 {
            self.notice(now, if why == "reuse" { "reuse" } else { "revoked" }, Some(id), by)?;
        }
        Ok(n > 0)
    }

    /// A CONFIRMED login of `id` with `key` at `now`, by the rotation rule (plan § 4), in one
    /// transaction. Re-reads the device: a revoke or an expiry since message 1 refuses.
    pub fn device_login(&self, id: &str, key: &[u8; 32], now: i64) -> Result<LoginOutcome, String> {
        self.in_transaction("device login", || {
            let Some((row, role)) = self.device_role(key, now)? else { return Ok(LoginOutcome::Refused) };
            if row.id != id || row.state(now) != "live" {
                return Ok(LoginOutcome::Refused);
            }
            match role {
                Role::Current | Role::Overlap => {}
                Role::Pending => {
                    self.conn
                        .execute("UPDATE device_keys SET state = 'dead', retired_at = ?2 WHERE device = ?1 AND state = 'current'", params![id, now])
                        .map_err(sql("retire device key"))?;
                    self.conn
                        .execute("UPDATE device_keys SET state = 'current', current_at = ?2 WHERE key = ?1", params![&key[..], now])
                        .map_err(sql("promote device key"))?;
                }
                Role::Dead => {
                    self.revoke_in(id, "reuse", None, now)?;
                    return Ok(LoginOutcome::Reuse);
                }
            }
            self.conn.execute("UPDATE devices SET last_seen = ?2 WHERE id = ?1", params![id, now]).map_err(sql("touch device"))?;
            let rotate = role != Role::Overlap && self.rotation_due(id, now)?;
            Ok(LoginOutcome::Ok { rotate })
        })
    }

    fn rotation_due(&self, id: &str, now: i64) -> Result<bool, String> {
        let (since, pending): (Option<i64>, bool) = self
            .conn
            .query_row(
                "SELECT (SELECT current_at FROM device_keys WHERE device = ?1 AND state = 'current'),
                        EXISTS(SELECT 1 FROM device_keys WHERE device = ?1 AND state = 'pending')",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(sql("read rotation"))?;
        Ok(!pending && since.is_some_and(|s| now - s >= ROTATE_SECS))
    }

    /// An announce of `new` inside a confirmed session of `id` logged in with `session_key`.
    pub fn device_announce(&self, id: &str, session_key: &[u8; 32], new: &[u8; 32], now: i64) -> Result<AnnounceOutcome, String> {
        self.in_transaction("announce device key", || {
            let Some((row, role)) = self.device_role(session_key, now)? else { return Ok(AnnounceOutcome::Refused("this session's key is not known")) };
            if row.id != id || row.state(now) != "live" {
                return Ok(AnnounceOutcome::Refused("this device is not live"));
            }
            if role != Role::Current {
                return Ok(AnnounceOutcome::Refused("this session's key is no longer current: log in again"));
            }
            let pending: Option<Vec<u8>> = self
                .conn
                .query_row("SELECT key FROM device_keys WHERE device = ?1 AND state = 'pending'", params![id], |r| r.get(0))
                .optional()
                .map_err(sql("read pending key"))?;
            if pending.as_deref() == Some(&new[..]) {
                return Ok(AnnounceOutcome::Pending);
            }
            let known: bool = self.conn.query_row("SELECT EXISTS(SELECT 1 FROM device_keys WHERE key = ?1)", params![&new[..]], |r| r.get(0)).map_err(sql("read device key"))?;
            if known {
                return Ok(AnnounceOutcome::Refused("that key is already known"));
            }
            if pending.is_some() {
                self.revoke_in(id, "reuse", None, now)?;
                return Ok(AnnounceOutcome::Reuse);
            }
            self.conn
                .execute("INSERT INTO device_keys (key, device, state, announced_at) VALUES (?1, ?2, 'pending', ?3)", params![&new[..], id, now])
                .map_err(sql("write pending key"))?;
            Ok(AnnounceOutcome::Pending)
        })
    }

    /// A person's revoke of `id` (`with_admitted`: and, transitively, every live device it
    /// admitted). Answers the ids revoked now; refused when `id` is unknown or already revoked.
    pub fn revoke_device(&self, id: &str, with_admitted: bool, by: &str, now: i64) -> Result<Vec<String>, String> {
        self.in_transaction("revoke device", || {
            let row = self.device_row(id)?.ok_or_else(|| format!("no device {id}"))?;
            if let Some(at) = row.revoked_at {
                return Err(format!("device {id} was already revoked at {at}"));
            }
            self.revoke_in(id, "person", Some(by), now)?;
            let mut done = vec![id.to_string()];
            if with_admitted {
                let all = self.devices()?;
                let mut i = 0;
                while i < done.len() {
                    let parent = done[i].clone();
                    for d in all.iter().filter(|d| d.admitted_by == parent && d.revoked_at.is_none()) {
                        if !done.contains(&d.id) && self.revoke_in(&d.id, "admitter", Some(by), now)? {
                            done.push(d.id.clone());
                        }
                    }
                    i += 1;
                }
            }
            Ok(done)
        })
    }

    /// Revoke every device not yet revoked, and record `fp` as the key devices now pair to.
    pub fn revoke_all_devices(&self, by: &str, fp: &[u8; 32], now: i64) -> Result<Vec<String>, String> {
        self.in_transaction("revoke every device", || {
            let mut done = vec![];
            for d in self.devices()?.into_iter().filter(|d| d.revoked_at.is_none()) {
                self.conn.execute("UPDATE devices SET revoked_at = ?2, revoked_why = 'all' WHERE id = ?1", params![d.id, now]).map_err(sql("revoke device"))?;
                done.push(d.id);
            }
            self.set_static_fp(fp)?;
            if !done.is_empty() {
                self.notice(now, "revoked", None, Some(by))?;
            }
            Ok(done)
        })
    }

    /// Mark `id` admin or not. Refused for an unknown or revoked device.
    pub fn set_device_admin(&self, id: &str, admin: bool) -> Result<(), String> {
        let row = self.device_row(id)?.ok_or_else(|| format!("no device {id}"))?;
        if row.revoked_at.is_some() {
            return Err(format!("device {id} is revoked"));
        }
        self.conn.execute("UPDATE devices SET admin = ?2 WHERE id = ?1", params![id, admin]).map(|_| ()).map_err(sql("mark device admin"))
    }

    /// The latest notices, newest first (at most `limit`).
    pub fn device_notices(&self, limit: i64) -> Result<Vec<NoticeRow>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, at, kind, device, by, dismissed_at, dismissed_by FROM device_notices ORDER BY id DESC LIMIT ?1")
            .map_err(sql("prepare notices"))?;
        let rows = stmt
            .query_map(params![limit], |r| Ok(NoticeRow { id: r.get(0)?, at: r.get(1)?, kind: r.get(2)?, device: r.get(3)?, by: r.get(4)?, dismissed_at: r.get(5)?, dismissed_by: r.get(6)? }))
            .map_err(sql("query notices"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(sql("read notices"))?;
        Ok(rows)
    }

    /// Dismiss every undismissed notice up to `upto` by `by`, except those about `by` itself (a
    /// device never silences a notice about itself, ruling 237-1 (a)). Answers how many.
    pub fn dismiss_device_notices(&self, upto: i64, by: &str, now: i64) -> Result<usize, String> {
        self.conn
            .execute(
                "UPDATE device_notices SET dismissed_at = ?2, dismissed_by = ?3
                  WHERE id <= ?1 AND dismissed_at IS NULL AND (device IS NULL OR device <> ?3)",
                params![upto, now, by],
            )
            .map_err(sql("dismiss notices"))
    }
}

fn read_device(r: &rusqlite::Row<'_>) -> rusqlite::Result<DeviceRow> {
    Ok(DeviceRow {
        id: r.get(0)?,
        name: r.get(1)?,
        admin: r.get(2)?,
        how: r.get(3)?,
        admitted_by: r.get(4)?,
        admitted_at: r.get(5)?,
        last_seen: r.get(6)?,
        revoked_at: r.get(7)?,
        revoked_why: r.get(8)?,
    })
}

#[cfg(test)]
#[path = "devices_tests.rs"]
mod tests;
