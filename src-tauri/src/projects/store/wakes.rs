//! Scheduled wakes (board #275): a room message that does not exist yet.
//!
//! One family of the store (board #147). A row is a DECLARATION — "at
//! `due_at`, post `body` as `sender` into this project's room" — so it lives
//! in state.db and survives a server restart (tenet 7); the one sleeper that
//! fires it is a disposable projection. It is not a `deliveries` row: that is
//! one line already typed (or held) for one window, waiting for its echo,
//! while a wake's recipients are resolved only when it fires.
//!
//! A REPEATING wake (board #297, state.db v48) is the same row with an
//! interval: it is never marked fired, and each occurrence moves its `due_at`
//! to the next time on its grid, guarded on the due time that was read, in
//! the transaction that writes the occurrence's room line.

use super::*;

/// One pending (or settled) wake.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wake {
    pub id: i64,
    pub session: String,
    pub sender: String,
    pub body: String,
    /// Unix seconds.
    pub due_at: i64,
    pub created_at: i64,
    /// Board #297: a repeating wake's interval in seconds; None for a one-shot.
    pub every_secs: Option<i64>,
    /// The due time of its last occurrence, posted or skipped.
    pub last_due: Option<i64>,
    /// What happened at `last_due`: `posted` or a skip word (`projects::wakes`).
    pub last_word: Option<String>,
    /// The room message id of its last POSTED occurrence, kept across skips (the store's, not the list's).
    #[serde(skip_serializing, default)]
    pub last_msg: Option<String>,
    /// Board #297b (v49): a repeating COMMAND's argument list as JSON; present is the one fact that a row is a command.
    /// The lists show it from `list_answer`'s `argv`; the three are the store's.
    #[serde(skip_serializing, default)]
    pub argv_json: Option<String>,
    /// Its validated working directory.
    #[serde(skip_serializing, default)]
    pub cwd: Option<String>,
    /// Its starter's identity pairs as JSON, only the five names the door allows; never listed or shown.
    #[serde(skip_serializing, default)]
    pub pairs_json: Option<String>,
}

fn wake_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Wake> {
    Ok(Wake {
        id: r.get(0)?,
        session: r.get(1)?,
        sender: r.get(2)?,
        body: r.get(3)?,
        due_at: r.get(4)?,
        created_at: r.get(5)?,
        every_secs: r.get(6)?,
        last_due: r.get(7)?,
        last_word: r.get(8)?,
        last_msg: r.get(9)?,
        argv_json: r.get(10)?,
        cwd: r.get(11)?,
        pairs_json: r.get(12)?,
    })
}

const COLS: &str = "id, session, sender, body, due_at, created_at, every_secs, last_due, last_word, last_msg, argv_json, cwd, pairs_json";

/// A repeating COMMAND's row as it is inserted (board #297b; one structure, code-quality.md).
#[derive(Clone, Copy)]
pub struct NewTask<'a> {
    pub session: &'a str,
    pub sender: &'a str,
    pub argv_json: &'a str,
    pub cwd: &'a str,
    pub pairs_json: &'a str,
    pub due_at: i64,
    pub every_secs: i64,
}

/// The word a repeating command's claim stores until its start's result is written (board #297b).
pub const STARTING_WORD: &str = "starting";

/// The first time on a repeating wake's grid (`due` plus whole intervals of `every`) that is after `now`: an
/// occurrence read at `due` moves there, so a gateway that was down fires once, late, and never stacks (board #297).
pub fn next_on_grid(due: i64, every: i64, now: i64) -> i64 {
    let every = every.max(1);
    if now < due {
        return due + every;
    }
    due + ((now - due) / every + 1) * every
}

/// What one occurrence of a repeating wake does, as its fire decided it (board #297): post its line `(room, to_json,
/// body)`, or skip it with `word`, recording the first skip of a run as one room line (`line`, None for a later one).
pub enum Occurrence {
    Posted { room: String, to_json: String, body: String },
    Skipped { word: String, line: Option<(String, String, String)> },
}

/// A committed occurrence: the row as it was read, the decider's extra, its word, and the room line it wrote (the
/// posted line, or the first-skip line), if any.
#[derive(Debug)]
pub struct Occurred<T> {
    pub wake: Wake,
    pub extra: T,
    pub word: String,
    pub msg: Option<super::HubMsg>,
}
const PENDING: &str = "fired_at IS NULL AND cancelled_at IS NULL";
/// The word of a repeating wake's occurrence that posted its line (board #297); the skip words are `projects::wakes`'.
pub const POSTED_WORD: &str = "posted";

impl Store {
    /// The v29 shape (also a heal floor): the `wakes` table.
    pub(super) fn ensure_wakes(&self) -> Result<(), String> {
        self.conn
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS wakes (
                   id           INTEGER PRIMARY KEY AUTOINCREMENT,
                   session      TEXT NOT NULL,
                   sender       TEXT NOT NULL,
                   body         TEXT NOT NULL,
                   due_at       INTEGER NOT NULL,
                   created_at   INTEGER NOT NULL,
                   fired_at     INTEGER,
                   cancelled_at INTEGER
                 );
                 CREATE INDEX IF NOT EXISTS wakes_due ON wakes(due_at) WHERE fired_at IS NULL AND cancelled_at IS NULL;",
            )
            .map_err(|e| format!("ensure wakes: {e}"))
    }

    /// The v48 shape (also a heal floor, board #297): a repeating wake's four columns, each added only when absent,
    /// on a table made first when a stamped store lacks it.
    pub(super) fn ensure_wakes_v48(&self) -> Result<(), String> {
        self.ensure_wakes()?;
        for (col, ty) in [("every_secs", "INTEGER"), ("last_due", "INTEGER"), ("last_word", "TEXT"), ("last_msg", "TEXT")] {
            let has: bool = self
                .conn
                .query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info('wakes') WHERE name = ?1)", params![col], |r| r.get(0))
                .map_err(|e| format!("inspect wakes.{col}: {e}"))?;
            if !has {
                self.conn.execute_batch(&format!("ALTER TABLE wakes ADD COLUMN {col} {ty};")).map_err(|e| format!("add wakes.{col}: {e}"))?;
            }
        }
        Ok(())
    }

    /// The v49 shape (also a heal floor, board #297b): a repeating command's three columns, each added only when absent.
    pub(super) fn ensure_wakes_v49(&self) -> Result<(), String> {
        self.ensure_wakes_v48()?;
        for col in ["argv_json", "cwd", "pairs_json"] {
            let has: bool = self
                .conn
                .query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info('wakes') WHERE name = ?1)", params![col], |r| r.get(0))
                .map_err(|e| format!("inspect wakes.{col}: {e}"))?;
            if !has {
                self.conn.execute_batch(&format!("ALTER TABLE wakes ADD COLUMN {col} TEXT;")).map_err(|e| format!("add wakes.{col}: {e}"))?;
            }
        }
        Ok(())
    }

    /// A repeating COMMAND (board #297b), in one transaction: inserted, its task's name derived from the id actually
    /// allocated (`name_of`), and refused (rolled back) when `taken` says a task of that name exists, read before the
    /// store's lock by the caller. Its body is "task <name>": no address, and never the argument list.
    pub fn insert_wake_task(&self, row: &NewTask<'_>, now: i64, name_of: impl Fn(i64) -> String, taken: impl Fn(&str) -> bool) -> Result<i64, String> {
        let NewTask { session, sender, argv_json, cwd, pairs_json, due_at, every_secs } = *row;
        self.in_transaction("insert repeating command", || {
            self.conn
                .execute(
                    "INSERT INTO wakes (session, sender, body, due_at, created_at, every_secs, argv_json, cwd, pairs_json) VALUES (?1, ?2, '', ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![session, sender, due_at, now, every_secs, argv_json, cwd, pairs_json],
                )
                .map_err(|e| format!("insert wake: {e}"))?;
            let id = self.conn.last_insert_rowid();
            let name = name_of(id);
            if taken(&name) {
                return Err(format!("a task named {name} already exists; nothing was set (tmm task stop {name} first)"));
            }
            self.conn.execute("UPDATE wakes SET body = ?2 WHERE id = ?1", params![id, format!("task {name}")]).map_err(|e| format!("name wake: {e}"))?;
            Ok(id)
        })
    }

    /// A repeating command's CLAIM (board #297b, step a), one transaction guarded as `wake_occur` (pending, a command,
    /// due at `read_due`, that time come): the row moves to its next time with last_due = `read_due` and last_word
    /// 'starting'. The row as read and the word it replaced, for the result step; None when this occurrence was won by
    /// another firing or a cancel, or its time has not come.
    pub fn task_claim(&self, id: i64, read_due: i64, now: i64) -> Result<Option<(Wake, Option<String>)>, String> {
        self.in_transaction("claim repeating command", || {
            let Some(w) = self.wake(id)? else { return Ok(None) };
            let Some(every) = w.every_secs.filter(|_| w.argv_json.is_some()) else { return Ok(None) };
            if w.due_at != read_due || read_due > now {
                return Ok(None);
            }
            let moved = self
                .conn
                .execute(
                    &format!("UPDATE wakes SET due_at = ?3, last_due = ?2, last_word = ?4 WHERE id = ?1 AND due_at = ?2 AND {PENDING}"),
                    params![id, read_due, next_on_grid(read_due, every, now), STARTING_WORD],
                )
                .map_err(|e| format!("claim wake: {e}"))?;
            if moved != 1 {
                return Err(format!("wake #{id} moved while it was claimed; kept due"));
            }
            let prior = w.last_word.clone();
            Ok(Some((w, prior)))
        })
    }

    /// A repeating command's RESULT (board #297b, step c), one transaction guarded on last_due == `read_due` AND
    /// last_word == 'starting' (a cancel in between does not stop the result of a start that was made): `word`, and
    /// `line` `(room, to_json, body)` when it is the first of a run. None when the guard no longer holds.
    pub fn task_result(&self, id: i64, read_due: i64, word: &str, line: Option<(&str, &str, &str)>, ts: i64) -> Result<Option<Option<super::HubMsg>>, String> {
        self.in_transaction("record repeating command's result", || {
            let n = self
                .conn
                .execute("UPDATE wakes SET last_word = ?3 WHERE id = ?1 AND last_due = ?2 AND last_word = ?4", params![id, read_due, word, STARTING_WORD])
                .map_err(|e| format!("record result: {e}"))?;
            if n != 1 {
                return Ok(None);
            }
            match line {
                Some((room, to_json, body)) => Ok(Some(Some(self.hub_append(room, &uuid::Uuid::new_v4().to_string(), ts, "tmm", to_json, "msg", body)?))),
                None => Ok(Some(None)),
            }
        })
    }

    /// A repeating wake (board #297): first due at `due_at`, then every `every_secs`.
    pub fn insert_wake_every(&self, session: &str, sender: &str, body: &str, due_at: i64, every_secs: i64, now: i64) -> Result<i64, String> {
        self.conn
            .execute(
                "INSERT INTO wakes (session, sender, body, due_at, created_at, every_secs) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![session, sender, body, due_at, now, every_secs],
            )
            .map_err(|e| format!("insert wake: {e}"))?;
        Ok(self.conn.last_insert_rowid())
    }

    /// How many repeating wakes are pending in `session` (board #297's bound).
    pub fn repeating_wakes(&self, session: &str) -> Result<usize, String> {
        self.conn
            .query_row(&format!("SELECT COUNT(*) FROM wakes WHERE session = ?1 AND every_secs IS NOT NULL AND {PENDING}"), params![session], |r| r.get::<_, i64>(0))
            .map(|n| n as usize)
            .map_err(|e| format!("count repeating wakes: {e}"))
    }

    /// ONE occurrence of repeating wake `id` (board #297), in one transaction: the row is read, and nothing is written
    /// unless it is still pending, still repeating, still due at `read_due` (another firing or a cancel won THIS
    /// occurrence: None) and that time has come (`read_due <= now`: a second fire of the same id after the first
    /// committed reads the MOVED row, whose time has not come, and writes nothing; reviewer, #297). `decide` gives the occurrence (it may read the store, as the previous line's held read
    /// does); a posted line is appended with its recipients' held rows (`lines`), a first skip with its one room line;
    /// then the row moves to the next time on its grid after `now`, guarded on `read_due`, and must change one row.
    /// A failure anywhere rolls it all back: the occurrence stays due.
    pub fn wake_occur<T>(
        &self,
        id: i64,
        read_due: i64,
        now: i64,
        ts: i64,
        decide: impl FnOnce(&Store, &Wake) -> Result<(T, Occurrence), String>,
        lines: impl FnOnce(&Store, &super::HubMsg) -> Vec<super::post_requests::HeldLine>,
    ) -> Result<Option<Occurred<T>>, String> {
        self.in_transaction("fire repeating wake", || {
            let Some(w) = self.wake(id)? else { return Ok(None) };
            let Some(every) = w.every_secs else { return Ok(None) };
            if w.due_at != read_due || read_due > now {
                return Ok(None);
            }
            let (extra, occurrence) = decide(self, &w)?;
            let (word, msg, posted) = match occurrence {
                Occurrence::Posted { room, to_json, body } => {
                    let msg = self.hub_append(&room, &uuid::Uuid::new_v4().to_string(), ts, &w.sender, &to_json, "msg", &body)?;
                    self.insert_held_lines(&w.session, now.max(0) as u64, &msg, lines)?;
                    let id = msg.id.clone();
                    (POSTED_WORD.to_string(), Some(msg), Some(id))
                }
                Occurrence::Skipped { word, line } => {
                    let msg = match line {
                        Some((room, to_json, body)) => Some(self.hub_append(&room, &uuid::Uuid::new_v4().to_string(), ts, "tmm", &to_json, "msg", &body)?),
                        None => None,
                    };
                    (word, msg, None)
                }
            };
            let moved = self
                .conn
                .execute(
                    &format!("UPDATE wakes SET due_at = ?3, last_due = ?2, last_word = ?4, last_msg = COALESCE(?5, last_msg) WHERE id = ?1 AND due_at = ?2 AND {PENDING}"),
                    params![id, read_due, next_on_grid(read_due, every, now), word, posted],
                )
                .map_err(|e| format!("move wake: {e}"))?;
            if moved != 1 {
                return Err(format!("wake #{id} moved while it fired; kept due"));
            }
            Ok(Some(Occurred { wake: w, extra, word, msg }))
        })
    }

    /// Board #297 (ruling 297-1 (4)): the setter's repeating wakes in `session` end with its removal, each said by
    /// ONE room line in `room` typed to nobody, in one transaction. The lines, for the caller to push.
    pub fn end_repeating_of(&self, session: &str, sender: &str, room: &str, now: i64, ts: i64) -> Result<Vec<super::HubMsg>, String> {
        self.in_transaction("end a setter's repeating wakes", || {
            let ids: Vec<i64> = {
                let mut stmt = self
                    .conn
                    .prepare(&format!("SELECT id FROM wakes WHERE session = ?1 AND sender = ?2 AND every_secs IS NOT NULL AND {PENDING} ORDER BY id"))
                    .map_err(|e| format!("prepare wakes: {e}"))?;
                let rows = stmt.query_map(params![session, sender], |r| r.get(0)).map_err(|e| format!("read wakes: {e}"))?;
                rows.collect::<Result<_, _>>().map_err(|e| format!("read wakes: {e}"))?
            };
            let mut lines = Vec::new();
            for id in ids {
                if self.cancel_wake(id, now)? {
                    let body = format!("[tmm] the wake #{id} of {sender} ended with its setter");
                    lines.push(self.hub_append(room, &uuid::Uuid::new_v4().to_string(), ts, "tmm", "[]", "msg", &body)?);
                }
            }
            Ok(lines)
        })
    }

    /// Cancel pending wake `id` and record `line` `(room, to_json, body)` in one transaction (board #297: the person's
    /// cancel of an agent's repeating wake): the line only when this call cancelled it. None when it was not pending.
    pub fn cancel_wake_saying(&self, id: i64, now: i64, ts: i64, line: (&str, &str, &str)) -> Result<Option<super::HubMsg>, String> {
        self.in_transaction("cancel wake", || {
            if !self.cancel_wake(id, now)? {
                return Ok(None);
            }
            let (room, to_json, body) = line;
            self.hub_append(room, &uuid::Uuid::new_v4().to_string(), ts, "tmm", to_json, "msg", body).map(Some)
        })
    }

    pub fn insert_wake(&self, session: &str, sender: &str, body: &str, due_at: i64, now: i64) -> Result<i64, String> {
        self.conn
            .execute(
                "INSERT INTO wakes (session, sender, body, due_at, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![session, sender, body, due_at, now],
            )
            .map_err(|e| format!("insert wake: {e}"))?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn wake(&self, id: i64) -> Result<Option<Wake>, String> {
        self.conn
            .query_row(&format!("SELECT {COLS} FROM wakes WHERE id = ?1 AND {PENDING}"), params![id], wake_row)
            .optional()
            .map_err(|e| format!("read wake: {e}"))
    }

    /// Pending wakes, soonest first: one project's, or every project's.
    pub fn pending_wakes(&self, session: Option<&str>) -> Result<Vec<Wake>, String> {
        let (sql, arg) = match session {
            Some(s) => (format!("SELECT {COLS} FROM wakes WHERE session = ?1 AND {PENDING} ORDER BY due_at, id"), Some(s)),
            None => (format!("SELECT {COLS} FROM wakes WHERE {PENDING} ORDER BY due_at, id"), None),
        };
        let mut stmt = self.conn.prepare(&sql).map_err(|e| format!("prepare wakes: {e}"))?;
        let rows = match arg {
            Some(s) => stmt.query_map(params![s], wake_row),
            None => stmt.query_map([], wake_row),
        }
        .map_err(|e| format!("read wakes: {e}"))?;
        rows.collect::<Result<_, _>>().map_err(|e| format!("read wakes: {e}"))
    }

    /// Claim a pending wake for firing: true for exactly ONE caller, and only
    /// while it is neither fired nor cancelled. The claim is written BEFORE
    /// the post, so a wake fires at most once (orchestrator: never twice).
    /// A repeating wake is never claimed (board #297): it stays pending until cancelled.
    pub fn claim_wake(&self, id: i64, now: i64) -> Result<bool, String> {
        self.conn
            .execute(&format!("UPDATE wakes SET fired_at = ?2 WHERE id = ?1 AND every_secs IS NULL AND {PENDING}"), params![id, now])
            .map(|n| n == 1)
            .map_err(|e| format!("claim wake: {e}"))
    }

    /// FIRE wake `id` (board #122): in ONE transaction on this one connection, claim it, read
    /// it as it is now, let `compose` resolve its room and compose its line from that row
    /// (`(extra, room, to_json, body)`), and append the line (kind `msg`, at `ts` ms). The claim
    /// and the room line are both stored or neither is: a failure anywhere (the project read,
    /// the room INSERT) rolls the claim back, so the wake stays due and the sleeper retries it.
    /// None when it is no longer pending (cancelled, or fired by another).
    pub fn wake_fire<T>(
        &self,
        id: i64,
        now: i64,
        ts: i64,
        compose: impl FnOnce(&Store, &Wake) -> Result<(T, String, String, String), String>,
        lines: impl FnOnce(&Store, &super::HubMsg) -> Vec<super::post_requests::HeldLine>,
    ) -> Result<Option<(Wake, T, super::HubMsg)>, String> {
        self.in_transaction("fire wake", || {
            if !self.claim_wake(id, now)? {
                return Ok(None);
            }
            let Some(w) = self.wake_row(id)? else { return Ok(None) };
            let (extra, room, to_json, body) = compose(self, &w)?;
            let msg = self.hub_append(&room, &uuid::Uuid::new_v4().to_string(), ts, &w.sender, &to_json, "msg", &body)?;
            // Board #267: its recipients' held rows in the same transaction as the claim and the line.
            self.insert_held_lines(&w.session, now.max(0) as u64, &msg, lines)?;
            Ok(Some((w, extra, msg)))
        })
    }

    /// A wake by id whatever its state: the row a fire reads AFTER claiming
    /// it (#275), so it posts with the row's CURRENT session, never a
    /// snapshot a rename has since moved.
    pub fn wake_row(&self, id: i64) -> Result<Option<Wake>, String> {
        self.conn
            .query_row(&format!("SELECT {COLS} FROM wakes WHERE id = ?1"), params![id], wake_row)
            .optional()
            .map_err(|e| format!("read wake: {e}"))
    }

    /// Cancel a pending wake: true when this call cancelled it.
    pub fn cancel_wake(&self, id: i64, now: i64) -> Result<bool, String> {
        self.conn
            .execute(&format!("UPDATE wakes SET cancelled_at = ?2 WHERE id = ?1 AND {PENDING}"), params![id, now])
            .map(|n| n == 1)
            .map_err(|e| format!("cancel wake: {e}"))
    }
}

/// Board #297b: a repeating command's rows, in a file of their own.
#[cfg(test)]
#[path = "wakes_task_tests.rs"]
mod task_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// Board #122 (validator-2 note 8): a COMMIT that fails rolls the transaction back, so
    /// the claim is not left uncommitted and the connection is not left inside it: the next
    /// fire starts its own transaction and fires the wake once. A deferred foreign key makes
    /// the COMMIT itself fail.
    #[test]
    fn a_failed_commit_rolls_the_fire_back_and_the_next_fire_starts_clean() {
        let s = Store::open_memory().unwrap();
        s.exec_test_sql("CREATE TABLE p122 (id INTEGER PRIMARY KEY); CREATE TABLE c122 (pid INTEGER REFERENCES p122(id) DEFERRABLE INITIALLY DEFERRED);").unwrap();
        let w = s.insert_wake("proj", "lead", "@dev check", 100, 50).unwrap();
        let compose = |st: &Store, _: &Wake| -> Result<((), String, String, String), String> {
            st.exec_test_sql("INSERT INTO c122 VALUES (99);")?; // violates the deferred key: COMMIT fails
            Ok(((), "proj:proj".into(), "[]".into(), "[wake] @dev check".into()))
        };
        let err = s.wake_fire(w, 200, 200_000, compose, |_, _| Vec::new()).unwrap_err();
        assert!(err.contains("commit"), "{err}");
        let pending: i64 = s.conn.query_row("SELECT COUNT(*) FROM wakes WHERE id = ?1 AND fired_at IS NULL", [w], |r| r.get(0)).unwrap();
        assert_eq!(pending, 1, "the claim rolled back: still due");
        let rows: i64 = s.conn.query_row("SELECT COUNT(*) FROM hub_msgs WHERE room = 'proj:proj'", [], |r| r.get(0)).unwrap();
        assert_eq!(rows, 0, "and its line with it");
        let fired = s.wake_fire(w, 210, 210_000, |_, _| Ok(((), "proj:proj".into(), "[]".into(), "[wake] @dev check".into())), |_, _| Vec::new()).unwrap();
        assert!(fired.is_some(), "the next fire is not 'within a transaction': it fires");
        assert!(s.wake_fire(w, 220, 220_000, |_, _| Ok(((), "proj:proj".into(), "[]".into(), "x".into())), |_, _| Vec::new()).unwrap().is_none(), "once");
    }

    /// Board #297: the next due time is the first time on the grid (the first due time plus whole intervals) after
    /// now, whatever was missed: worked examples for a first due at 1000 and an interval of 600.
    #[test]
    fn the_next_due_time_is_the_first_on_the_grid_after_now() {
        for (now, next) in [(999, 1600), (1000, 1600), (1599, 1600), (1600, 2200), (3000, 3400)] {
            assert_eq!(next_on_grid(1000, 600, now), next, "now {now}");
        }
    }

    fn posted(s: &Store, w: &Wake) -> Result<((), Occurrence), String> {
        Ok(((), Occurrence::Posted { room: "proj:p".into(), to_json: "[\"dev\"]".into(), body: format!("[wake] {}", w.body) }))
    }

    fn skipped(word: &str, line: bool) -> impl FnOnce(&Store, &Wake) -> Result<((), Occurrence), String> + '_ {
        move |_, w| Ok(((), Occurrence::Skipped { word: word.into(), line: line.then(|| ("proj:p".into(), "[]".into(), format!("[tmm] wake #{} {word}", w.id))) }))
    }

    fn room_bodies(s: &Store) -> Vec<String> {
        let mut st = s.conn.prepare("SELECT body FROM hub_msgs WHERE room = 'proj:p' ORDER BY seq").unwrap();
        st.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
    }

    /// Board #297: an occurrence posts its line with its held rows and moves the row to its next time, guarded on the
    /// due time that was READ: a second firing of the same occurrence (the sleeper, its retry, the catch-up) writes
    /// nothing. A repeating row is never claimed as a one-shot, and stays pending.
    #[test]
    fn one_occurrence_fires_once_and_the_row_moves_to_its_next_time() {
        let s = Store::open_memory().unwrap();
        let id = s.insert_wake_every("p", "lead", "@dev check", 1000, 600, 400).unwrap();
        let held = |_: &Store, _: &crate::projects::store::HubMsg| vec![super::super::post_requests::HeldLine { window: "dev".into(), line: "[wake] @dev check".into(), ask_at: 0, home: None }];
        let o = s.wake_occur(id, 1000, 1010, 1_010_000, posted, held).unwrap().expect("fired");
        assert_eq!((o.word.as_str(), o.msg.as_ref().map(|m| m.body.as_str())), ("posted", Some("[wake] @dev check")));
        let w = s.wake(id).unwrap().expect("still pending");
        assert_eq!((w.due_at, w.last_due, w.last_word.as_deref()), (1600, Some(1000), Some("posted")));
        assert_eq!(w.last_msg.as_deref(), o.msg.as_ref().map(|m| m.id.as_str()), "the posted line's id");
        assert!(s.msg_held(w.last_msg.as_deref().unwrap()).unwrap(), "its held row is in the queue");
        assert!(s.wake_occur(id, 1000, 1011, 1_011_000, posted, |_, _| Vec::new()).unwrap().is_none(), "the same occurrence again: nothing");
        assert!(!s.claim_wake(id, 1012).unwrap(), "never claimed as a one-shot");
        assert_eq!(room_bodies(&s), vec!["[wake] @dev check"], "one line");
        // After downtime: read at 1600, fired at 3000; the next is on the grid after now, once.
        assert!(s.wake_occur(id, 1600, 3000, 3_000_000, posted, |_, _| Vec::new()).unwrap().is_some());
        assert_eq!(s.wake(id).unwrap().unwrap().due_at, 3400);
    }

    /// Board #297 (ruling 297-1 (1), per occurrence): a cancel committed before the occurrence's transaction prevents
    /// it; an occurrence committed first stands, and a later cancel still ends every later one.
    #[test]
    fn a_cancel_and_an_occurrence_each_win_by_which_commits_first() {
        let s = Store::open_memory().unwrap();
        let a = s.insert_wake_every("p", "lead", "@dev a", 1000, 600, 400).unwrap();
        assert!(s.cancel_wake(a, 999).unwrap());
        assert!(s.wake_occur(a, 1000, 1001, 1_001_000, posted, |_, _| Vec::new()).unwrap().is_none(), "cancelled first: no firing");
        assert!(room_bodies(&s).is_empty());
        let b = s.insert_wake_every("p", "lead", "@dev b", 1000, 600, 400).unwrap();
        assert!(s.wake_occur(b, 1000, 1001, 1_001_000, posted, |_, _| Vec::new()).unwrap().is_some(), "fired first");
        assert!(s.cancel_wake(b, 1002).unwrap(), "then cancelled");
        assert!(s.wake_occur(b, 1600, 1601, 1_601_000, posted, |_, _| Vec::new()).unwrap().is_none(), "no later firing");
        assert_eq!(room_bodies(&s), vec!["[wake] @dev b"]);
    }

    /// Board #297: a skip records its line only when the decider gives one (the first of a run), keeps the last posted
    /// line's id, and a commit that fails leaves the occurrence due with nothing written (the deferred-key control).
    #[test]
    fn a_skip_keeps_the_last_posted_line_and_a_failed_commit_keeps_the_occurrence_due() {
        let s = Store::open_memory().unwrap();
        let id = s.insert_wake_every("p", "lead", "@dev c", 1000, 600, 400).unwrap();
        let first = s.wake_occur(id, 1000, 1001, 1_001_000, posted, |_, _| Vec::new()).unwrap().unwrap().msg.unwrap().id;
        let o = s.wake_occur(id, 1600, 1601, 1_601_000, skipped("skipped: x", true), |_, _| Vec::new()).unwrap().unwrap();
        assert_eq!((o.word.as_str(), o.msg.map(|m| m.sender)), ("skipped: x", Some("tmm".to_string())));
        s.wake_occur(id, 2200, 2201, 2_201_000, skipped("skipped: x", false), |_, _| Vec::new()).unwrap().unwrap();
        let w = s.wake(id).unwrap().unwrap();
        assert_eq!((w.last_word.as_deref(), w.last_msg.as_deref(), w.due_at), (Some("skipped: x"), Some(first.as_str()), 2800));
        assert_eq!(room_bodies(&s), vec!["[wake] @dev c".to_string(), format!("[tmm] wake #{id} skipped: x")], "the later skip wrote no line");
        s.exec_test_sql("CREATE TABLE p297 (id INTEGER PRIMARY KEY); CREATE TABLE c297 (pid INTEGER REFERENCES p297(id) DEFERRABLE INITIALLY DEFERRED);").unwrap();
        let failing = |st: &Store, w: &Wake| {
            st.exec_test_sql("INSERT INTO c297 VALUES (9);")?; // violates the deferred key: COMMIT fails
            posted(st, w)
        };
        assert!(s.wake_occur(id, 2800, 2801, 2_801_000, failing, |_, _| Vec::new()).unwrap_err().contains("commit"));
        assert_eq!(s.wake(id).unwrap().unwrap().due_at, 2800, "still due at the same time");
        assert_eq!(room_bodies(&s).len(), 2, "and no line");
    }

    /// Board #297 (ruling 297-1 (4)): a setter's removal ends ITS repeating wakes in that project, one room line each,
    /// typed to nobody; its one-shot wakes, another setter's and another project's are left.
    #[test]
    fn a_setters_removal_ends_only_its_repeating_wakes_with_one_line_each() {
        let s = Store::open_memory().unwrap();
        let mine = [s.insert_wake_every("p", "lead", "@dev a", 1000, 600, 1).unwrap(), s.insert_wake_every("p", "lead", "@dev b", 1000, 600, 1).unwrap()];
        let kept = [s.insert_wake("p", "lead", "@dev once", 1000, 1).unwrap(), s.insert_wake_every("p", "dev", "@lead x", 1000, 600, 1).unwrap(), s.insert_wake_every("q", "lead", "@dev y", 1000, 600, 1).unwrap()];
        let lines = s.end_repeating_of("p", "lead", "proj:p", 500, 500_000).unwrap();
        let said: Vec<(&str, &str, &str)> = lines.iter().map(|m| (m.sender.as_str(), m.to_json.as_str(), m.body.as_str())).collect();
        assert_eq!(said, vec![("tmm", "[]", format!("[tmm] the wake #{} of lead ended with its setter", mine[0]).as_str()), ("tmm", "[]", format!("[tmm] the wake #{} of lead ended with its setter", mine[1]).as_str())]);
        assert!(mine.iter().all(|id| s.wake(*id).unwrap().is_none()), "its repeating wakes ended");
        assert!(kept.iter().all(|id| s.wake(*id).unwrap().is_some()), "the others are left");
    }

    /// Board #297 (ruling 297-2 (c)): a project's deletion removes ALL its wake rows, one-shot and repeating, in the
    /// deletion's transaction; another project's stay.
    #[test]
    fn a_projects_deletion_removes_every_one_of_its_wakes() {
        let mut s = Store::open_memory().unwrap();
        let (gone, other) = (super::super::test_support::project("gone297"), super::super::test_support::project("kept297"));
        s.insert_project(&gone).unwrap();
        s.insert_project(&other).unwrap();
        s.insert_wake(&gone.session, "lead", "@dev once", 1000, 1).unwrap();
        s.insert_wake_every(&gone.session, "lead", "@dev every", 1000, 600, 1).unwrap();
        let kept = s.insert_wake(&other.session, "lead", "@dev kept", 1000, 1).unwrap();
        assert!(s.delete_project(&gone.id).unwrap());
        assert!(s.pending_wakes(Some(&gone.session)).unwrap().is_empty(), "none of the deleted project's");
        let all: i64 = s.conn.query_row("SELECT COUNT(*) FROM wakes WHERE session = ?1", [&gone.session], |r| r.get(0)).unwrap();
        assert_eq!(all, 0, "no row at all, settled or pending");
        assert_eq!(s.pending_wakes(None).unwrap().iter().map(|w| w.id).collect::<Vec<_>>(), vec![kept]);
    }

    /// Board #297 (ruling 297-2 (b), validator-2's precision (1)): the held read says whether a line of the message is
    /// in the held queue AT THAT READ: released (flipped out before its keys) it reads false, held again on a refusal
    /// made before any key it reads true again.
    #[test]
    fn the_held_read_follows_a_release_and_a_hold_again() {
        let mut s = Store::open_memory().unwrap();
        s.insert_held_delivery("p", "dev", "[wake] @dev x", 0, 100, "m297").unwrap();
        assert!(s.msg_held("m297").unwrap());
        assert!(!s.msg_held("another").unwrap());
        let rows = s.held_deliveries("p", "dev").unwrap();
        s.set_deliveries_held(&rows.iter().map(|r| (r.id, 101, false)).collect::<Vec<_>>(), false).unwrap();
        assert!(!s.msg_held("m297").unwrap(), "released: not in the queue at this read");
        s.set_deliveries_held(&rows.iter().map(|r| (r.id, 100, false)).collect::<Vec<_>>(), true).unwrap();
        assert!(s.msg_held("m297").unwrap(), "held again");
    }

    /// Board #297: v47 -> v48 adds the four columns; every row is kept, a one-shot reads as one (no interval).
    #[test]
    fn v47_wakes_gain_the_repeating_columns_and_keep_every_row() {
        const V47: &str = "CREATE TABLE wakes (
                   id           INTEGER PRIMARY KEY AUTOINCREMENT,
                   session      TEXT NOT NULL,
                   sender       TEXT NOT NULL,
                   body         TEXT NOT NULL,
                   due_at       INTEGER NOT NULL,
                   created_at   INTEGER NOT NULL,
                   fired_at     INTEGER,
                   cancelled_at INTEGER
                 );";
        let scratch = crate::tmux::Scratch::new("store-wakes-v48");
        let path = std::path::Path::new(&scratch.path()).join("state.db");
        {
            let s = Store::open(&path).unwrap();
            s.conn.execute_batch(&format!("DROP TABLE wakes; {V47} INSERT INTO wakes (session, sender, body, due_at, created_at) VALUES ('p', 'lead', '@dev kept', 1000, 1); PRAGMA user_version = 47;")).unwrap();
        }
        let s = Store::open(&path).unwrap();
        let v: i64 = s.conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, crate::projects::store::schema::SCHEMA_VERSION, "migrated");
        let rows = s.pending_wakes(None).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].body.as_str(), rows[0].every_secs, rows[0].last_word.as_deref()), ("@dev kept", None, None));
        let every = s.insert_wake_every("p", "lead", "@dev every", 2000, 600, 1).unwrap();
        assert_eq!(s.wake(every).unwrap().unwrap().every_secs, Some(600));
    }

    #[test]
    fn a_wake_is_claimed_once_and_a_cancel_beats_a_later_claim() {
        let s = Store::open_memory().unwrap();
        let a = s.insert_wake("p", "lead", "@dev a", 200, 100).unwrap();
        let b = s.insert_wake("p", "dev", "@dev b", 150, 100).unwrap();
        let c = s.insert_wake("q", "x", "@y c", 300, 100).unwrap();
        let ids = |v: Vec<Wake>| v.into_iter().map(|w| w.id).collect::<Vec<_>>();
        assert_eq!(ids(s.pending_wakes(Some("p")).unwrap()), vec![b, a], "soonest first, one project");
        assert_eq!(ids(s.pending_wakes(None).unwrap()), vec![b, a, c], "every project");
        assert!(s.claim_wake(a, 201).unwrap());
        assert!(!s.claim_wake(a, 202).unwrap(), "a second claim changes nothing");
        assert!(!s.cancel_wake(a, 203).unwrap(), "a fired wake cannot be cancelled");
        assert!(s.cancel_wake(b, 140).unwrap());
        assert!(!s.claim_wake(b, 151).unwrap(), "a cancelled wake never fires");
        assert_eq!(s.wake(b).unwrap(), None);
        assert_eq!(ids(s.pending_wakes(None).unwrap()), vec![c]);
    }
}
