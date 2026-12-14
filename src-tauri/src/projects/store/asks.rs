//! Asks (board #106; design docs/design-docs/features/asks.md): an agent's
//! question to the person is ONE `hub_msgs` row (kind `ask`) plus a companion
//! `hub_asks` row that holds only its structure and its state.
//!
//! The state changes only through `ask_close`, ONE transaction that appends
//! the closing message under an id derived from the ask (`ask:<seq>:close`,
//! `hub_msgs.id` is UNIQUE) and moves `state` off `open` with one guarded
//! UPDATE. Whoever commits first wins; every later close, a retry of the same
//! one included, writes nothing and reads the winner back.

use super::*;

/// The states of an ask. `Open` is the only one that ends.
pub const ASK_OPEN: &str = "open";
pub const ASK_ANSWERED: &str = "answered";
pub const ASK_DISMISSED: &str = "dismissed";
/// The person closed it without a refusal (board #298): no answer was needed, or it was
/// already given in the conversation. Never an approval.
pub const ASK_SKIPPED: &str = "skipped";
pub const ASK_WITHDRAWN: &str = "withdrawn";

/// One ask: its message's place in the room and its companion row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskRow {
    pub seq: i64,
    pub room: String,
    pub ts: i64,
    /// The asker's window name, and the identity of the managed home that
    /// asked (`projects::asks::home_id`): a same-name replacement has another.
    pub asker: String,
    pub asker_home: String,
    pub question: String,
    /// `(key, label)`, in the asker's order.
    pub options: Vec<(String, String)>,
    pub recommend: Option<String>,
    pub issue: Option<i64>,
    pub state: String,
    /// The closing message (answer, dismissal or withdrawal) and its time.
    pub closed_seq: Option<i64>,
    pub closed_at: Option<i64>,
    /// The option the person chose, when the answer named one.
    pub answer_key: Option<String>,
    /// The closing act in its own words, without the quote of the ask:
    /// `B · beta — keep 24px`, `dismissed: …`, `withdrawn: why — citing …`
    /// (validator F3: a reader of a long question must still see the answer).
    pub said: Option<String>,
    /// What the one delivery path did with the closing line, recorded after
    /// the commit (`found`, `stopped`, `unknown`, `unchecked`, `gone`), or
    /// `None` when nothing was to be delivered (a withdrawal) or not yet.
    pub delivery: Option<String>,
}

/// What a new ask stores; validated by the caller (`projects::asks`).
pub struct NewAsk<'a> {
    pub room: &'a str,
    pub id: &'a str,
    pub asker: &'a str,
    pub asker_home: &'a str,
    pub question: &'a str,
    pub options: &'a [(String, String)],
    pub recommend: Option<&'a str>,
    pub issue: Option<i64>,
    /// The composed body old clients and `tmm log` print.
    pub body: &'a str,
}

/// One closing edge.
pub struct AskClose<'a> {
    pub seq: i64,
    /// `answered`, `dismissed` or `withdrawn`.
    pub state: &'a str,
    pub answer_key: Option<&'a str>,
    /// The act's own words (`AskRow::said`).
    pub said: &'a str,
    pub sender: &'a str,
    pub to_json: &'a str,
    pub body: &'a str,
}

/// The result of a close: `applied` only for the call that moved the state;
/// `message` is the closing row it wrote (push it after this returns), and
/// `ask` is the row as it now stands, the winner's when not applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskClosed {
    pub applied: bool,
    pub message: Option<HubMsg>,
    pub ask: AskRow,
}

/// The one id of an ask's closing message: one per ask, whatever closes it.
pub fn ask_close_id(seq: i64) -> String {
    format!("ask:{seq}:close")
}

const ASK_COLUMNS: &str = "a.seq, m.room, m.ts, a.asker, a.asker_home, a.question, a.options_json, a.recommend, a.issue,
                           a.state, a.closed_seq, a.closed_at, a.answer_key, a.delivery, a.said";

fn ask_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<AskRow> {
    let options_json: String = r.get(6)?;
    let options = serde_json::from_str::<Vec<(String, String)>>(&options_json).unwrap_or_default();
    Ok(AskRow {
        seq: r.get(0)?,
        room: r.get(1)?,
        ts: r.get(2)?,
        asker: r.get(3)?,
        asker_home: r.get(4)?,
        question: r.get(5)?,
        options,
        recommend: r.get(7)?,
        issue: r.get(8)?,
        state: r.get(9)?,
        closed_seq: r.get(10)?,
        closed_at: r.get(11)?,
        answer_key: r.get(12)?,
        delivery: r.get(13)?,
        said: r.get(14)?,
    })
}

fn ask_get_in(conn: &rusqlite::Connection, seq: i64) -> Result<Option<AskRow>, String> {
    conn.query_row(
        &format!("SELECT {ASK_COLUMNS} FROM hub_asks a JOIN hub_msgs m ON m.seq = a.seq WHERE a.seq = ?1"),
        rusqlite::params![seq],
        ask_from_row,
    )
    .optional()
    .map_err(|e| format!("read ask: {e}"))
}

impl Store {
    /// The table's ONE text (board #298), for a fresh store and for the v47 rebuild alike: the
    /// reference to its message with the cascading delete, the five states, and the index.
    fn hub_asks_sql() -> &'static str {
        "CREATE TABLE IF NOT EXISTS hub_asks (
           seq          INTEGER PRIMARY KEY REFERENCES hub_msgs(seq) ON DELETE CASCADE,
           asker        TEXT NOT NULL,
           asker_home   TEXT NOT NULL,
           question     TEXT NOT NULL,
           options_json TEXT NOT NULL DEFAULT '[]',
           recommend    TEXT,
           issue        INTEGER,
           state        TEXT NOT NULL DEFAULT 'open'
                        CHECK (state IN ('open', 'answered', 'dismissed', 'skipped', 'withdrawn')),
           closed_seq   INTEGER,
           closed_at    INTEGER,
           answer_key   TEXT,
           delivery     TEXT,
           said         TEXT
         );
         CREATE INDEX IF NOT EXISTS hub_asks_state ON hub_asks(state);"
    }

    /// The v39 shape (v47 since #298), also a heal floor: created only when absent.
    pub(super) fn ensure_hub_asks(&self) -> Result<(), String> {
        self.conn.execute_batch(Self::hub_asks_sql()).map_err(|e| format!("ensure hub_asks: {e}"))
    }

    /// v46 -> v47 (board #298): the state's CHECK gains 'skipped'. SQLite cannot change a CHECK in
    /// place, so the table is rebuilt from its one text: the old one renamed aside, its index
    /// dropped (an index keeps its name when its table is renamed), the new one created, every row
    /// copied by column name, the old one dropped. Nothing references `hub_asks`, so no other
    /// table changes. Inside the ladder's one transaction.
    pub(super) fn migrate_hub_asks_v47(&self) -> Result<(), String> {
        // A store stamped past v39 whose table is gone (the heal floor's case; heal runs AFTER the
        // ladder) has nothing to rebuild: the table is made from its text, as heal would.
        let present: bool = self
            .conn
            .query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'hub_asks')", [], |r| r.get(0))
            .map_err(|e| format!("inspect hub_asks: {e}"))?;
        if !present {
            return self.ensure_hub_asks();
        }
        const COLS: &str = "seq, asker, asker_home, question, options_json, recommend, issue, state, closed_seq, closed_at, answer_key, delivery, said";
        self.conn
            .execute_batch(&format!(
                "ALTER TABLE hub_asks RENAME TO hub_asks_v46;
                 DROP INDEX IF EXISTS hub_asks_state;
                 {}
                 INSERT INTO hub_asks ({COLS}) SELECT {COLS} FROM hub_asks_v46;
                 DROP TABLE hub_asks_v46;",
                Self::hub_asks_sql()
            ))
            .map_err(|e| format!("migrate hub_asks to 47: {e}"))
    }

    /// Record a new ask: its message and its companion row, in one
    /// transaction. Returns both; the caller pushes the message.
    pub fn ask_open(&mut self, a: &NewAsk<'_>, ts: i64) -> Result<(HubMsg, AskRow), String> {
        let options_json = serde_json::to_string(a.options).map_err(|e| format!("ask options: {e}"))?;
        let tx = self.conn.transaction().map_err(|e| format!("ask transaction: {e}"))?;
        tx.execute(
            "INSERT INTO hub_msgs (id, ts, room, sender, to_json, kind, body) VALUES (?1, ?2, ?3, ?4, '[\"human\"]', 'ask', ?5)",
            rusqlite::params![a.id, ts, a.room, a.asker, a.body],
        )
        .map_err(|e| format!("append ask: {e}"))?;
        let seq = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO hub_asks (seq, asker, asker_home, question, options_json, recommend, issue)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            rusqlite::params![seq, a.asker, a.asker_home, a.question, options_json, a.recommend, a.issue],
        )
        .map_err(|e| format!("record ask: {e}"))?;
        let row = ask_get_in(&tx, seq)?.ok_or("the ask just written is not there")?;
        tx.commit().map_err(|e| format!("commit ask: {e}"))?;
        let msg = HubMsg {
            seq,
            id: a.id.to_string(),
            ts,
            room: a.room.to_string(),
            sender: a.asker.to_string(),
            to_json: "[\"human\"]".into(),
            kind: "ask".into(),
            body: a.body.to_string(),
        };
        Ok((msg, row))
    }

    pub fn ask_get(&self, seq: i64) -> Result<Option<AskRow>, String> {
        ask_get_in(&self.conn, seq)
    }

    /// A room's asks, oldest first; only the open ones unless `all`.
    pub fn ask_list(&self, room: &str, all: bool) -> Result<Vec<AskRow>, String> {
        let filter = if all { "" } else { " AND a.state = 'open'" };
        let mut stmt = self
            .conn
            .prepare(&format!("SELECT {ASK_COLUMNS} FROM hub_asks a JOIN hub_msgs m ON m.seq = a.seq WHERE m.room = ?1{filter} ORDER BY a.seq"))
            .map_err(|e| format!("prepare asks: {e}"))?;
        let rows = stmt.query_map(rusqlite::params![room], ask_from_row).map_err(|e| format!("query asks: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| format!("read asks: {e}"))
    }

    /// Every room's OPEN asks in one grouped read (board #108, the Board
    /// sidebar's chip): `(room, count)`, rooms with none absent.
    pub fn ask_open_counts(&self) -> Result<Vec<(String, i64)>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT m.room, COUNT(*) FROM hub_asks a JOIN hub_msgs m ON m.seq = a.seq WHERE a.state = 'open' GROUP BY m.room")
            .map_err(|e| format!("prepare ask counts: {e}"))?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map_err(|e| format!("query ask counts: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| format!("read ask counts: {e}"))
    }

    /// Close an ask: append the closing message under `ask_close_id` and move
    /// the state off `open`, both or neither. A close that finds the ask
    /// already closed (or its closing id taken) writes nothing and returns the
    /// row as the winner left it.
    ///
    /// Board #267: `lines` holds the closing message's lines (its asker's row) in the same transaction, on the
    /// applied branch only; a close that does not apply holds nothing.
    pub fn ask_close(&mut self, c: &AskClose<'_>, ts: i64, session: &str, lines: impl FnOnce(&Store, &HubMsg) -> Vec<super::post_requests::HeldLine>) -> Result<AskClosed, String> {
        let tx = rusqlite::Transaction::new_unchecked(&self.conn, rusqlite::TransactionBehavior::Immediate).map_err(|e| format!("ask close transaction: {e}"))?;
        let Some(ask) = ask_get_in(&tx, c.seq)? else {
            return Err(format!("no ask {}", c.seq));
        };
        if ask.state != ASK_OPEN {
            return Ok(AskClosed { applied: false, message: None, ask });
        }
        let id = ask_close_id(c.seq);
        let inserted = tx
            .execute(
                "INSERT INTO hub_msgs (id, ts, room, sender, to_json, kind, body) VALUES (?1, ?2, ?3, ?4, ?5, 'msg', ?6)
                 ON CONFLICT(id) DO NOTHING",
                rusqlite::params![id, ts, ask.room, c.sender, c.to_json, c.body],
            )
            .map_err(|e| format!("append ask close: {e}"))?;
        if inserted != 1 {
            // An open ask whose closing id is taken is a broken record, not a
            // race (the state and the message commit together): say so.
            return Err(format!("ask {}: its closing message exists but the ask is open", c.seq));
        }
        let closing = tx.last_insert_rowid();
        let moved = tx
            .execute(
                "UPDATE hub_asks SET state = ?2, closed_seq = ?3, closed_at = ?4, answer_key = ?5, said = ?6 WHERE seq = ?1 AND state = 'open'",
                rusqlite::params![c.seq, c.state, closing, ts, c.answer_key, c.said],
            )
            .map_err(|e| format!("close ask: {e}"))?;
        if moved != 1 {
            return Err(format!("ask {}: the state did not move", c.seq));
        }
        let row = ask_get_in(&tx, c.seq)?.ok_or("the ask just closed is not there")?;
        let message = HubMsg {
            seq: closing,
            id,
            ts,
            room: ask.room,
            sender: c.sender.to_string(),
            to_json: c.to_json.to_string(),
            kind: "msg".into(),
            body: c.body.to_string(),
        };
        self.insert_held_lines(session, (ts / 1000).max(0) as u64, &message, lines)?;
        tx.commit().map_err(|e| format!("commit ask close: {e}"))?;
        Ok(AskClosed { applied: true, message: Some(message), ask: row })
    }

    /// What the delivery path did with the closing line, recorded after it ran.
    pub fn ask_set_delivery(&self, seq: i64, delivery: &str) -> Result<(), String> {
        self.conn
            .execute("UPDATE hub_asks SET delivery = ?2 WHERE seq = ?1", rusqlite::params![seq, delivery])
            .map(|_| ())
            .map_err(|e| format!("record ask delivery: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs.iter().map(|(k, l)| (k.to_string(), l.to_string())).collect()
    }

    fn open_one(s: &mut Store, room: &str, id: &str) -> AskRow {
        let o = opts(&[("A", "own row"), ("B", "disk to the card")]);
        let (_, row) = s
            .ask_open(&NewAsk { room, id, asker: "leader", asker_home: "h-1", question: "which?", options: &o, recommend: Some("A"), issue: Some(103), body: "@human which?" }, 100)
            .unwrap();
        row
    }

    fn answer<'a>(seq: i64, key: Option<&'a str>, body: &'a str) -> AskClose<'a> {
        AskClose { seq, state: ASK_ANSWERED, answer_key: key, said: body, sender: "human", to_json: "[\"leader\"]", body }
    }

    #[test]
    fn an_ask_is_one_message_to_the_person_and_one_open_row() {
        let mut s = Store::open_memory().unwrap();
        let row = open_one(&mut s, "proj:a", "q1");
        assert_eq!((row.state.as_str(), row.asker.as_str(), row.asker_home.as_str()), (ASK_OPEN, "leader", "h-1"));
        assert_eq!(row.options, opts(&[("A", "own row"), ("B", "disk to the card")]));
        assert_eq!((row.recommend.as_deref(), row.issue, row.closed_seq, row.delivery.as_deref()), (Some("A"), Some(103), None, None));
        let (msgs, _, _) = s.hub_page("proj:a", None, 10).unwrap();
        assert_eq!(msgs.len(), 1);
        assert_eq!((msgs[0].seq, msgs[0].kind.as_str(), msgs[0].to_json.as_str(), msgs[0].sender.as_str()), (row.seq, "ask", "[\"human\"]", "leader"));
        assert_eq!(s.ask_list("proj:a", false).unwrap(), vec![row]);
    }

    /// D1-D4: each closing edge moves the state once and writes ONE closing
    /// message under the derived id, in the ask's room.
    #[test]
    fn each_closing_edge_writes_one_message_and_one_state() {
        for (state, key, sender, to) in [(ASK_ANSWERED, Some("A"), "human", "[\"leader\"]"), (ASK_ANSWERED, None, "human", "[\"leader\"]"), (ASK_DISMISSED, None, "human", "[\"leader\"]"), (ASK_SKIPPED, None, "human", "[\"leader\"]"), (ASK_WITHDRAWN, None, "leader", "[]")] {
            let mut s = Store::open_memory().unwrap();
            let row = open_one(&mut s, "proj:a", "q1");
            let out = s.ask_close(&AskClose { seq: row.seq, state, answer_key: key, said: "closing", sender, to_json: to, body: "closing" }, 200, "s", |_, _| Vec::new()).unwrap();
            assert!(out.applied, "{state}");
            let m = out.message.unwrap();
            assert_eq!((m.id.as_str(), m.room.as_str(), m.sender.as_str(), m.to_json.as_str(), m.kind.as_str()), ("ask:1:close", "proj:a", sender, to, "msg"));
            assert_eq!((out.ask.state.as_str(), out.ask.closed_seq, out.ask.closed_at, out.ask.answer_key.as_deref(), out.ask.said.as_deref()), (state, Some(m.seq), Some(200), key, Some("closing")));
            assert!(s.ask_list("proj:a", false).unwrap().is_empty(), "not open any more");
            assert_eq!(s.ask_list("proj:a", true).unwrap(), vec![out.ask.clone()]);
        }
    }

    /// D5 + I3: on a closed ask every close (a retry of the winner's included)
    /// writes nothing and reads the winner back.
    #[test]
    fn a_closed_ask_refuses_every_close_and_shows_the_winner() {
        let mut s = Store::open_memory().unwrap();
        let row = open_one(&mut s, "proj:a", "q1");
        let won = s.ask_close(&answer(row.seq, Some("A"), "A · own row"), 200, "s", |_, _| Vec::new()).unwrap();
        for (state, sender) in [(ASK_ANSWERED, "human"), (ASK_DISMISSED, "human"), (ASK_SKIPPED, "human"), (ASK_WITHDRAWN, "leader")] {
            let again = s.ask_close(&AskClose { seq: row.seq, state, answer_key: Some("B"), said: "late", sender, to_json: "[]", body: "late" }, 300, "s", |_, _| Vec::new()).unwrap();
            assert_eq!((again.applied, again.message.clone(), again.ask.clone()), (false, None, won.ask.clone()), "{state}");
        }
        let (msgs, _, _) = s.hub_page("proj:a", None, 10).unwrap();
        assert_eq!(msgs.iter().map(|m| m.body.as_str()).collect::<Vec<_>>(), vec!["@human which?", "A · own row"], "nothing added");
    }

    /// I1/I2: two connections close the same ask; the second, which never saw
    /// the first, is refused with the first's row. One closing message exists.
    #[test]
    fn two_connections_closing_one_ask_one_wins() {
        let scratch = crate::tmux::Scratch::new("store-asks-race");
        let path = std::path::Path::new(&scratch.path()).join("state.db");
        let mut a = Store::open(&path).unwrap();
        let seq = open_one(&mut a, "proj:a", "q1").seq;
        let mut b = Store::open(&path).unwrap();
        let first = a.ask_close(&answer(seq, Some("A"), "A from client 1"), 200, "s", |_, _| Vec::new()).unwrap();
        let second = b.ask_close(&AskClose { seq, state: ASK_WITHDRAWN, answer_key: None, said: "withdrawn", sender: "leader", to_json: "[]", body: "withdrawn" }, 201, "s", |_, _| Vec::new()).unwrap();
        assert!(first.applied && !second.applied);
        assert_eq!(second.ask, first.ask, "the loser reads the winner's answer");
        let n: i64 = b.conn.query_row("SELECT COUNT(*) FROM hub_msgs WHERE id = 'ask:1:close'", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
        // And truly at once: threads on two connections, both waiting on the
        // write lock; exactly one applies.
        let seq2 = open_one(&mut a, "proj:a", "q2").seq;
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let handles: Vec<_> = (0..2)
            .map(|i| {
                let (path, barrier) = (path.clone(), barrier.clone());
                std::thread::spawn(move || {
                    let mut s = Store::open(&path).unwrap();
                    s.conn.busy_timeout(std::time::Duration::from_secs(5)).unwrap();
                    barrier.wait();
                    let body = format!("client {i}");
                    s.ask_close(&answer(seq2, Some("A"), &body), 300 + i, "s", |_, _| Vec::new()).unwrap().applied
                })
            })
            .collect();
        let applied: Vec<bool> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        assert_eq!(applied.iter().filter(|x| **x).count(), 1, "{applied:?}");
    }

    /// Board #298, ORDERED (one close returns before the other starts), on two connections: a close
    /// after a skip, and a skip after a withdrawal, are refused and read the winner; one closing message.
    #[test]
    fn a_close_after_another_on_a_second_connection_is_refused_and_reads_the_winner() {
        let scratch = crate::tmux::Scratch::new("store-asks-skip-race");
        let path = std::path::Path::new(&scratch.path()).join("state.db");
        let mut a = Store::open(&path).unwrap();
        let mut b = Store::open(&path).unwrap();
        let skip = |seq| AskClose { seq, state: ASK_SKIPPED, answer_key: None, said: "skipped", sender: "human", to_json: "[\"leader\"]", body: "skipped" };
        let withdraw = |seq| AskClose { seq, state: ASK_WITHDRAWN, answer_key: None, said: "withdrawn", sender: "leader", to_json: "[]", body: "withdrawn" };
        let q1 = open_one(&mut a, "proj:a", "q1").seq;
        let first = a.ask_close(&skip(q1), 200, "s", |_, _| Vec::new()).unwrap();
        let second = b.ask_close(&answer(q1, Some("A"), "A"), 201, "s", |_, _| Vec::new()).unwrap();
        assert!(first.applied && !second.applied);
        assert_eq!((second.ask.state.as_str(), &second.ask), (ASK_SKIPPED, &first.ask), "the answer reads the skip that won");
        let q2 = open_one(&mut a, "proj:a", "q2").seq;
        let first = b.ask_close(&withdraw(q2), 300, "s", |_, _| Vec::new()).unwrap();
        let second = a.ask_close(&skip(q2), 301, "s", |_, _| Vec::new()).unwrap();
        assert!(first.applied && !second.applied);
        assert_eq!(second.ask.state, ASK_WITHDRAWN, "the skip reads the withdrawal that won");
        for seq in [q1, q2] {
            let n: i64 = a.conn.query_row("SELECT COUNT(*) FROM hub_msgs WHERE id = ?1", [ask_close_id(seq)], |r| r.get(0)).unwrap();
            assert_eq!(n, 1, "one closing message of ask {seq}");
        }
    }

    /// Board #298 (ruling 298-2 (3)): a skip RACING an answer, and a withdrawal racing a skip: two threads on two
    /// connections released together by a barrier, both waiting on the write lock. ONE applies, and both callers
    /// are shown the same winner; one closing message exists.
    #[test]
    fn a_skip_racing_an_answer_or_a_withdrawal_has_one_winner_both_callers_see() {
        let scratch = crate::tmux::Scratch::new("store-asks-skip-barrier");
        let path = std::path::Path::new(&scratch.path()).join("state.db");
        let mut a = Store::open(&path).unwrap();
        for (i, pair) in [[ASK_SKIPPED, ASK_ANSWERED], [ASK_WITHDRAWN, ASK_SKIPPED]].into_iter().enumerate() {
            let seq = open_one(&mut a, "proj:a", &format!("race{i}")).seq;
            let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
            let handles: Vec<_> = pair
                .into_iter()
                .map(|state| {
                    let (path, barrier) = (path.clone(), barrier.clone());
                    std::thread::spawn(move || {
                        let mut s = Store::open(&path).unwrap();
                        s.conn.busy_timeout(std::time::Duration::from_secs(5)).unwrap();
                        let (key, sender) = match state { ASK_ANSWERED => (Some("A"), "human"), ASK_WITHDRAWN => (None, "leader"), _ => (None, "human") };
                        barrier.wait();
                        s.ask_close(&AskClose { seq, state, answer_key: key, said: state, sender, to_json: "[]", body: state }, 300, "s", |_, _| Vec::new()).unwrap()
                    })
                })
                .collect();
            let outs: Vec<AskClosed> = handles.into_iter().map(|h| h.join().unwrap()).collect();
            assert_eq!(outs.iter().filter(|o| o.applied).count(), 1, "{pair:?}: one applies");
            assert_eq!(outs[0].ask, outs[1].ask, "{pair:?}: both callers are shown the same winner");
            assert!(pair.contains(&outs[0].ask.state.as_str()), "{pair:?}: the winner is one of the two: {}", outs[0].ask.state);
            let n: i64 = a.conn.query_row("SELECT COUNT(*) FROM hub_msgs WHERE id = ?1", [ask_close_id(seq)], |r| r.get(0)).unwrap();
            assert_eq!(n, 1, "{pair:?}: one closing message");
        }
    }

    /// Board #298: v46 -> v47 rebuilds `hub_asks` with 'skipped' in its CHECK. A fresh store and a
    /// migrated one hold the SAME table text and index list (the reference to the message with its
    /// cascading delete included); every row and seq is kept; 'skipped' is taken, an unknown word
    /// is refused; deleting an ask's message still removes the ask.
    #[test]
    fn v46_asks_are_rebuilt_with_the_skipped_state_and_keep_every_row() {
        // The v46 table, as main 9e70d1eb created it: the literal of that shape.
        const V46: &str = "CREATE TABLE hub_asks (
                   seq          INTEGER PRIMARY KEY REFERENCES hub_msgs(seq) ON DELETE CASCADE,
                   asker        TEXT NOT NULL,
                   asker_home   TEXT NOT NULL,
                   question     TEXT NOT NULL,
                   options_json TEXT NOT NULL DEFAULT '[]',
                   recommend    TEXT,
                   issue        INTEGER,
                   state        TEXT NOT NULL DEFAULT 'open'
                                CHECK (state IN ('open', 'answered', 'dismissed', 'withdrawn')),
                   closed_seq   INTEGER,
                   closed_at    INTEGER,
                   answer_key   TEXT,
                   delivery     TEXT,
                   said         TEXT
                 );
                 CREATE INDEX hub_asks_state ON hub_asks(state);";
        let shape = |s: &Store| -> (String, Vec<String>) {
            let sql: String = s.conn.query_row("SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'hub_asks'", [], |r| r.get(0)).unwrap();
            let mut st = s.conn.prepare("SELECT name || ':' || sql FROM sqlite_master WHERE type = 'index' AND tbl_name = 'hub_asks' AND sql IS NOT NULL ORDER BY name").unwrap();
            let idx = st.query_map([], |r| r.get::<_, String>(0)).unwrap().map(Result::unwrap).collect();
            (sql, idx)
        };
        let fresh = shape(&Store::open_memory().unwrap());
        assert!(fresh.0.contains("'skipped'") && fresh.0.contains("ON DELETE CASCADE"), "{}", fresh.0);
        let scratch = crate::tmux::Scratch::new("store-asks-v47");
        let path = std::path::Path::new(&scratch.path()).join("state.db");
        let before = {
            let mut s = Store::open(&path).unwrap();
            let rows: Vec<i64> = (1..=4).map(|i| open_one(&mut s, "proj:a", &format!("q{i}")).seq).collect();
            for (seq, state, sender) in [(rows[0], ASK_ANSWERED, "human"), (rows[1], ASK_DISMISSED, "human"), (rows[2], ASK_WITHDRAWN, "leader")] {
                assert!(s.ask_close(&AskClose { seq, state, answer_key: None, said: state, sender, to_json: "[]", body: state }, 200, "s", |_, _| Vec::new()).unwrap().applied);
            }
            s.ask_set_delivery(rows[0], "found").unwrap();
            let before = s.ask_list("proj:a", true).unwrap();
            s.conn.execute_batch(&format!("ALTER TABLE hub_asks RENAME TO t46; DROP INDEX hub_asks_state; {V46} INSERT INTO hub_asks SELECT * FROM t46; DROP TABLE t46; PRAGMA user_version = 46;")).unwrap();
            assert!(!shape(&s).0.contains("'skipped'"), "the v46 shape is planted");
            before
        };
        let mut s = Store::open(&path).unwrap();
        let v: i64 = s.conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, crate::projects::store::schema::SCHEMA_VERSION, "migrated");
        assert_eq!(shape(&s), fresh, "one table text and index list, fresh or migrated");
        assert_eq!(s.ask_list("proj:a", true).unwrap(), before, "every row and seq kept, each in its state");
        let open = before.iter().find(|a| a.state == ASK_OPEN).unwrap().seq;
        assert!(s.ask_close(&AskClose { seq: open, state: ASK_SKIPPED, answer_key: None, said: "skipped", sender: "human", to_json: "[]", body: "skipped" }, 300, "s", |_, _| Vec::new()).unwrap().applied);
        assert_eq!(s.ask_get(open).unwrap().unwrap().state, ASK_SKIPPED);
        let err = s.conn.execute("UPDATE hub_asks SET state = 'parked' WHERE seq = ?1", [open]).unwrap_err().to_string();
        assert!(err.contains("CHECK"), "{err}");
        assert_eq!(s.hub_delete("proj:a", &["q1".to_string()]).unwrap(), 1);
        assert!(s.ask_get(before[0].seq).unwrap().is_none(), "the cascade holds in the migrated table");
        drop(s);
        // Opened again: already v47, nothing rebuilt, the rows as they were.
        let again = Store::open(&path).unwrap();
        let v: i64 = again.conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, crate::projects::store::schema::SCHEMA_VERSION, "the second open");
        assert_eq!(shape(&again), fresh);
        assert_eq!(again.ask_get(open).unwrap().unwrap().state, ASK_SKIPPED);
        drop(again);
        // A v46 stamp whose table is GONE (the heal floor's case; the ladder runs before heal): the store
        // opens at v47 with the table made from its one text, never a failed open.
        rusqlite::Connection::open(&path).unwrap().execute_batch("DROP TABLE hub_asks; PRAGMA user_version = 46;").unwrap();
        let healed = Store::open(&path).unwrap();
        let v: i64 = healed.conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, crate::projects::store::schema::SCHEMA_VERSION, "the open whose table was missing");
        assert_eq!(shape(&healed), fresh, "the table made from its text");
        assert!(healed.ask_list("proj:a", true).unwrap().is_empty());
    }

    /// I4: an open ask whose closing id is already taken is a broken record:
    /// an error, and nothing changes.
    #[test]
    fn an_open_ask_with_a_taken_closing_id_is_an_error_and_changes_nothing() {
        let mut s = Store::open_memory().unwrap();
        let row = open_one(&mut s, "proj:a", "q1");
        s.hub_append("proj:a", &ask_close_id(row.seq), 150, "x", "[]", "msg", "squatter").unwrap();
        let err = s.ask_close(&answer(row.seq, Some("A"), "A"), 200, "s", |_, _| Vec::new()).unwrap_err();
        assert!(err.contains("closing message exists"), "{err}");
        assert_eq!(s.ask_get(row.seq).unwrap().unwrap().state, ASK_OPEN);
    }

    /// L3: purging the ask's message takes its row with it.
    #[test]
    fn a_purged_ask_message_takes_its_row() {
        let mut s = Store::open_memory().unwrap();
        // The store's REAL setting, as `init` leaves it (leader, note 4): the
        // cascade below fires because enforcement is on, not by a test pragma.
        let fk: i64 = s.conn.query_row("PRAGMA foreign_keys", [], |r| r.get(0)).unwrap();
        assert_eq!(fk, 1, "init leaves foreign keys on");
        open_one(&mut s, "proj:a", "q1");
        assert_eq!(s.hub_delete("proj:a", &["q1".to_string()]).unwrap(), 1);
        assert!(s.ask_list("proj:a", true).unwrap().is_empty());
    }

    /// Board #108: one grouped read of every room's open asks; closed ones
    /// do not count, a room with none is absent.
    #[test]
    fn open_asks_are_counted_per_room_in_one_read() {
        let mut s = Store::open_memory().unwrap();
        open_one(&mut s, "proj:a", "a1");
        let seq = open_one(&mut s, "proj:a", "a2").seq;
        open_one(&mut s, "proj:b", "b1");
        open_one(&mut s, "proj:c", "c1");
        s.ask_close(&answer(seq, None, "x"), 200, "s", |_, _| Vec::new()).unwrap();
        let c3 = s.ask_list("proj:c", false).unwrap()[0].seq;
        s.ask_close(&answer(c3, None, "y"), 201, "s", |_, _| Vec::new()).unwrap();
        let mut counts = s.ask_open_counts().unwrap();
        counts.sort();
        assert_eq!(counts, vec![("proj:a".to_string(), 1), ("proj:b".to_string(), 1)]);
    }

    #[test]
    fn delivery_is_recorded_beside_the_state() {
        let mut s = Store::open_memory().unwrap();
        let row = open_one(&mut s, "proj:a", "q1");
        s.ask_close(&answer(row.seq, None, "x"), 200, "s", |_, _| Vec::new()).unwrap();
        s.ask_set_delivery(row.seq, "stopped").unwrap();
        let r = s.ask_get(row.seq).unwrap().unwrap();
        assert_eq!((r.state.as_str(), r.delivery.as_deref()), (ASK_ANSWERED, Some("stopped")));
    }
}
