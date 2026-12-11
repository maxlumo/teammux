//! Board #257 (rulings 257-1 to 257-3): a post the CLIENT names. A post whose answer is lost (a timeout, a dropped
//! socket, a gateway restart) has an unknown outcome on the client; sending it again must not record it twice. The
//! client makes the message's id; the gateway stores the digest of the request AS IT ARRIVED beside that id, in
//! the same transaction as the message, and a second post under that id is answered from the stored row when the
//! digest is the same, refused by name when it is not. A repeat types nothing (257-3 (1)): what completes an
//! interrupted post is the delivery queue, never a retry.
use super::rooms::HubMsg;
use super::Store;

/// What a post under a client-made id found.
#[derive(Debug, PartialEq)]
pub enum Requested {
    /// The first post under this id: recorded now, with its request.
    Recorded(HubMsg),
    /// The same request again: the row the first post recorded. Nothing is recorded or typed.
    Again(HubMsg),
    /// Refused, with why (another request under this id, another room, a row that is gone, an id already used).
    Refused(String),
}

impl Store {
    /// What an earlier post under `id` left, if any, read by room, id and digest ONLY (validator-2 L3): `Again` with
    /// its row, `Refused` with why, `None` for an id no post used. Nothing of today's state (a quoted message, the
    /// roster) is read, so the same request again is recognised whatever changed since.
    pub fn hub_post_prior(&self, room: &str, id: &str, digest: &str) -> Result<Option<Requested>, String> {
        let prior: Option<(String, String)> = self
            .conn
            .query_row("SELECT room, digest FROM hub_post_requests WHERE msg_id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
            .map(Some)
            .or_else(|e| if e == rusqlite::Error::QueryReturnedNoRows { Ok(None) } else { Err(e) })
            .map_err(|e| format!("read post request: {e}"))?;
        let Some((at, was)) = prior else { return Ok(None) };
        if at != room {
            return Ok(Some(Requested::Refused(format!("message id {id} was posted in another room"))));
        }
        if was != digest {
            return Ok(Some(Requested::Refused(format!("message id {id} was posted with another request; a changed message needs a new id"))));
        }
        Ok(Some(match self.hub_message_by_id(room, id)? {
            Some(m) => Requested::Again(m),
            None => Requested::Refused(format!("message id {id} was posted and is no longer in the room")),
        }))
    }

    /// The v46 shape (also a heal floor): one row per post a client named, keyed by the message's id.
    pub(super) fn ensure_hub_post_requests(&self) -> Result<(), String> {
        self.conn
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS hub_post_requests (
                   msg_id TEXT PRIMARY KEY,
                   room   TEXT NOT NULL,
                   digest TEXT NOT NULL
                 );",
            )
            .map_err(|e| format!("create hub_post_requests: {e}"))
    }

    /// `hub_append` under the client's `id`, with the request's `digest`, in ONE transaction; or what an earlier
    /// post under that id left (`Requested`). The read and the write are one transaction, so two posts racing on
    /// one id record one row (and the table's key refuses a second writer outside this process).
    #[allow(clippy::too_many_arguments)]
    pub fn hub_append_requested(&self, room: &str, id: &str, ts: i64, sender: &str, to_json: &str, kind: &str, body: &str, digest: &str) -> Result<Requested, String> {
        let tx = self.conn.unchecked_transaction().map_err(|e| format!("begin: {e}"))?;
        if let Some(found) = self.hub_post_prior(room, id, digest)? {
            return Ok(found);
        }
        let taken: bool = self
            .conn
            .query_row("SELECT EXISTS(SELECT 1 FROM hub_msgs WHERE id = ?1)", [id], |r| r.get(0))
            .map_err(|e| format!("read message id: {e}"))?;
        if taken {
            return Ok(Requested::Refused(format!("message id {id} is already used")));
        }
        let msg = self.hub_append(room, id, ts, sender, to_json, kind, body)?;
        self.conn
            .execute("INSERT INTO hub_post_requests (msg_id, room, digest) VALUES (?1, ?2, ?3)", rusqlite::params![id, room, digest])
            .map_err(|e| format!("record post request: {e}"))?;
        tx.commit().map_err(|e| format!("commit: {e}"))?;
        Ok(Requested::Recorded(msg))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn append(s: &Store, room: &str, id: &str, body: &str, digest: &str) -> Requested {
        s.hub_append_requested(room, id, 1, "human", "[]", "msg", body, digest).unwrap()
    }

    #[test]
    fn a_second_post_under_one_id_is_the_first_row_or_refused_by_name() {
        let s = Store::open_memory().unwrap();
        let Requested::Recorded(first) = append(&s, "proj:p", "cid-0001", "hello", "d1") else { panic!("recorded") };
        assert_eq!(append(&s, "proj:p", "cid-0001", "hello", "d1"), Requested::Again(first.clone()), "the same request: the first row");
        let n: i64 = s.conn.query_row("SELECT COUNT(*) FROM hub_msgs", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1, "recorded once");
        let Requested::Refused(why) = append(&s, "proj:p", "cid-0001", "hello again", "d2") else { panic!("refused") };
        assert!(why.contains("another request"), "{why}");
        let Requested::Refused(why) = append(&s, "proj:q", "cid-0001", "hello", "d1") else { panic!("refused") };
        assert!(why.contains("another room"), "{why}");
        s.hub_append("proj:p", "server-made", 1, "human", "[]", "msg", "x").unwrap();
        let Requested::Refused(why) = append(&s, "proj:p", "server-made", "x", "d3") else { panic!("refused") };
        assert!(why.contains("already used"), "{why}");
        s.hub_delete("proj:p", &[first.id.clone()]).unwrap();
        let Requested::Refused(why) = append(&s, "proj:p", "cid-0001", "hello", "d1") else { panic!("refused") };
        assert!(why.contains("no longer in the room"), "{why}");
    }

    /// Ruling 257-1 (b): a v45 database with rows migrates to v46 inside the ladder (foreign keys off,
    /// non-negotiable 9), keeps its rows, and the new table works.
    #[test]
    fn a_v45_database_migrates_to_the_post_requests_table() {
        let s = Store::open_memory().unwrap();
        s.hub_append("proj:p", "m1", 1, "human", "[]", "msg", "hello").unwrap();
        s.conn.execute_batch("DROP TABLE hub_post_requests; PRAGMA user_version = 45;").unwrap();
        let s = Store::init(s.conn).unwrap();
        let v: i64 = s.conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, 46);
        let n: i64 = s.conn.query_row("SELECT COUNT(*) FROM hub_msgs WHERE room = 'proj:p'", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1, "the room kept");
        assert!(matches!(append(&s, "proj:p", "cid-0002", "hi", "d"), Requested::Recorded(_)));
    }
}
