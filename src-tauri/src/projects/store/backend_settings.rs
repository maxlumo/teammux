//! Backend settings (board #207, design docs/exec-plans/2026-12-07-backend-settings.md §2).
//!
//! One family of the store (board #147). Per backend: the values a person set
//! in the app, each bound to the destination it was typed for, and ONE
//! revision that every write bumps in the same transaction. Values are
//! write-only: `backend_settings_list` says names and set / not set, and the
//! one reader of a value is `backend_settings_for_exec`, which only the launch
//! helper (`tmm secret-exec`) calls, for the revision its recipe names.

use super::*;

/// One stored setting, without its value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SettingRow {
    pub name: String,
    /// The destination the value was typed for (the provider and its URL).
    pub bound_to: String,
    /// Unix seconds of the write that set it.
    pub set_at: i64,
}

/// One change of a save: a value for a name, or its removal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingChange {
    Set { name: String, value: String },
    Remove { name: String },
}

impl SettingChange {
    pub fn name(&self) -> &str {
        match self {
            SettingChange::Set { name, .. } | SettingChange::Remove { name } => name,
        }
    }
}

/// Why a save was refused. Never carries a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveRefused {
    /// The dialog was opened on another revision (`expect`), the store is at `now`.
    Stale { now: i64 },
    /// The write was typed for another destination than the name is bound to now.
    Destination { name: String },
    /// A name the backend does not declare.
    Undeclared { name: String },
    /// A name twice in one save, or no change at all.
    Shape(String),
    Store(String),
}

impl std::fmt::Display for SaveRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SaveRefused::Stale { .. } => f.write_str("the settings changed since you opened this; enter the key again"),
            SaveRefused::Destination { name } => write!(f, "{name} is now bound to another destination; enter the key again"),
            SaveRefused::Undeclared { name } => write!(f, "{name} is not a setting this backend declares"),
            SaveRefused::Shape(why) | SaveRefused::Store(why) => f.write_str(why),
        }
    }
}

impl Store {
    /// The v44 shape (also a heal floor): the settings and their revisions,
    /// and `activity.answered_revision` beside `answered_by`.
    pub(super) fn ensure_backend_settings(&self) -> Result<(), String> {
        self.conn
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS backend_settings (
                   backend  TEXT NOT NULL,
                   name     TEXT NOT NULL,
                   value    TEXT NOT NULL,
                   bound_to TEXT NOT NULL,
                   set_at   INTEGER NOT NULL,
                   PRIMARY KEY (backend, name)
                 );
                 CREATE TABLE IF NOT EXISTS backend_settings_rev (
                   backend  TEXT PRIMARY KEY,
                   revision INTEGER NOT NULL
                 );",
            )
            .map_err(|e| format!("ensure backend settings: {e}"))?;
        let has: bool = self
            .conn
            .query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info('activity') WHERE name = 'answered_revision')", [], |r| r.get(0))
            .map_err(|e| format!("inspect activity.answered_revision: {e}"))?;
        if !has {
            self.conn.execute_batch("ALTER TABLE activity ADD COLUMN answered_revision INTEGER;").map_err(|e| format!("add activity.answered_revision: {e}"))?;
        }
        Ok(())
    }

    /// The backend's current revision; 0 for one that never had a setting.
    pub fn backend_settings_revision(&self, backend: &str) -> Result<i64, String> {
        self.conn
            .query_row("SELECT revision FROM backend_settings_rev WHERE backend = ?1", params![backend], |r| r.get(0))
            .optional()
            .map(|r| r.unwrap_or(0))
            .map_err(|e| format!("read settings revision: {e}"))
    }

    /// The backend's revision and its set names, read together. No value.
    pub fn backend_settings_list(&self, backend: &str) -> Result<(i64, Vec<SettingRow>), String> {
        self.in_read("read backend settings", || {
            let rev = self.backend_settings_revision(backend)?;
            let mut stmt = self
                .conn
                .prepare("SELECT name, bound_to, set_at FROM backend_settings WHERE backend = ?1 ORDER BY name")
                .map_err(|e| format!("prepare settings list: {e}"))?;
            let rows = stmt
                .query_map(params![backend], |r| Ok(SettingRow { name: r.get(0)?, bound_to: r.get(1)?, set_at: r.get(2)? }))
                .map_err(|e| format!("query settings list: {e}"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| format!("read settings list: {e}"))?;
            Ok((rev, rows))
        })
    }

    /// Save `changes` for `backend` as ONE revision, or nothing. `declared` is
    /// the backend's own list of (name, destination); `expect` the revision the
    /// write was typed on and `destination` where it was typed for. Answers
    /// the new revision.
    pub fn backend_settings_save(
        &self, backend: &str, declared: &[(&str, &str)], expect: i64, destination: &str, changes: &[SettingChange], now: i64,
    ) -> Result<i64, SaveRefused> {
        if changes.is_empty() {
            return Err(SaveRefused::Shape("nothing to save".into()));
        }
        let mut seen = std::collections::BTreeSet::new();
        for c in changes {
            if !seen.insert(c.name()) {
                return Err(SaveRefused::Shape(format!("{} is named twice in one save", c.name())));
            }
            let Some((_, bound)) = declared.iter().find(|(n, _)| *n == c.name()) else {
                return Err(SaveRefused::Undeclared { name: c.name().to_string() });
            };
            if matches!(c, SettingChange::Set { .. }) && *bound != destination {
                return Err(SaveRefused::Destination { name: c.name().to_string() });
            }
        }
        let refused = std::cell::RefCell::new(None);
        let out = self.in_transaction("save backend settings", || {
            let now_rev = self.backend_settings_revision(backend)?;
            if now_rev != expect {
                *refused.borrow_mut() = Some(SaveRefused::Stale { now: now_rev });
                return Err("stale".into());
            }
            for c in changes {
                match c {
                    SettingChange::Set { name, value } => {
                        let bound = declared.iter().find(|(n, _)| n == name).map(|(_, b)| *b).unwrap_or_default();
                        self.conn
                            .execute(
                                "INSERT INTO backend_settings (backend, name, value, bound_to, set_at) VALUES (?1, ?2, ?3, ?4, ?5)
                                 ON CONFLICT(backend, name) DO UPDATE SET value = excluded.value, bound_to = excluded.bound_to, set_at = excluded.set_at",
                                params![backend, name, value, bound, now],
                            )
                            .map_err(|e| format!("write setting {name}: {e}"))?;
                    }
                    SettingChange::Remove { name } => {
                        self.conn
                            .execute("DELETE FROM backend_settings WHERE backend = ?1 AND name = ?2", params![backend, name])
                            .map_err(|e| format!("remove setting {name}: {e}"))?;
                    }
                }
            }
            let next = now_rev + 1;
            self.conn
                .execute(
                    "INSERT INTO backend_settings_rev (backend, revision) VALUES (?1, ?2)
                     ON CONFLICT(backend) DO UPDATE SET revision = excluded.revision",
                    params![backend, next],
                )
                .map_err(|e| format!("bump settings revision: {e}"))?;
            Ok(next)
        });
        out.map_err(|e| refused.into_inner().unwrap_or(SaveRefused::Store(e)))
    }

    /// THE value reader, for the launch helper only: the backend's stored
    /// (name, value, destination) at `revision`, read in one transaction with
    /// the revision. `Err` naming both numbers when the store is at another.
    pub(crate) fn backend_settings_for_exec(&self, backend: &str, revision: i64) -> Result<Vec<(String, String, String)>, String> {
        self.in_read("read settings for a launch", || {
            let now = self.backend_settings_revision(backend)?;
            if now != revision {
                return Err(format!("{backend}'s settings changed since this agent was prepared (revision {revision}, now {now}); restart it"));
            }
            let mut stmt = self
                .conn
                .prepare("SELECT name, value, bound_to FROM backend_settings WHERE backend = ?1 ORDER BY name")
                .map_err(|e| format!("prepare settings read: {e}"))?;
            let rows = stmt
                .query_map(params![backend], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .map_err(|e| format!("query settings: {e}"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| format!("read settings: {e}"));
            rows
        })
    }

    /// `f` inside one deferred read transaction: every SELECT in it sees one snapshot.
    fn in_read<T>(&self, what: &str, f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
        self.conn.execute_batch("BEGIN DEFERRED;").map_err(|e| format!("{what}: begin: {e}"))?;
        let out = f();
        let _ = self.conn.execute_batch("COMMIT;");
        out
    }
}

#[cfg(test)]
#[path = "backend_settings_tests.rs"]
mod tests;
