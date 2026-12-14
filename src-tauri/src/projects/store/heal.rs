//! The store's heal on every open (moved here unchanged from store/mod.rs and then schema.rs,
//! board #211: the hub file's 200-line budget and the 2000-line rule).

use super::*;

impl Store {
    /// Tables that must simply EXIST, created idempotently on every open.
    ///
    /// A version step is the right home for a schema change with data to carry
    /// forward; `deliveries` has none — it holds only lines still waiting for
    /// their echo, seconds to minutes old. What it does need is to be there even
    /// when `user_version` LIES about it, which is not hypothetical: a binary
    /// built from a tree where the version bump had landed and its migration
    /// block had not stamps the database at the new version without the table,
    /// and every later build then skips the step for ever (measured on this dev
    /// host, 2026-08-29 — the watcher rebuilt in the seconds between the two
    /// edits). The v13 step below still creates it for a database coming from
    /// v12; this is the floor under both.
    pub(super) fn heal(&mut self) -> Result<(), String> {
        // Additive Board state gets the same partial-build protection as
        // deliveries below: never trust a version stamp more than the schema.
        self.ensure_board_shape()?;
        self.conn
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS deliveries (
                   id      INTEGER PRIMARY KEY AUTOINCREMENT,
                   session TEXT NOT NULL,
                   window  INTEGER NOT NULL,
                   line    TEXT NOT NULL,
                   ts      INTEGER NOT NULL,
                   UNIQUE (session, window, line)
                 );
                 CREATE INDEX IF NOT EXISTS deliveries_session ON deliveries(session, window);
                 CREATE TABLE IF NOT EXISTS hub_msgs (
                   seq     INTEGER PRIMARY KEY AUTOINCREMENT,
                   id      TEXT NOT NULL UNIQUE,
                   ts      INTEGER NOT NULL,
                   room    TEXT NOT NULL,
                   sender  TEXT NOT NULL,
                   to_json TEXT NOT NULL DEFAULT '[]',
                   kind    TEXT NOT NULL DEFAULT 'msg',
                   body    TEXT NOT NULL
                 );
                 CREATE INDEX IF NOT EXISTS hub_msgs_room_seq ON hub_msgs(room, seq);
                 CREATE TABLE IF NOT EXISTS meta (
                   key   TEXT PRIMARY KEY,
                   value TEXT NOT NULL
                 );",
            )
            .map_err(|e| format!("heal deliveries: {e}"))?;
        // Board #120: a binary built between the v20 stamp and its migration
        // block must still get the name columns (the v13 lesson, same floor).
        self.ensure_activity_names()?;
        self.ensure_delivery_names()?;
        self.ensure_delivery_duplicates()?;
        self.ensure_delivery_msg_ids()?;
        self.ensure_input_mode()?;
        self.ensure_delivery_held()?;
        self.ensure_activity_requesters()?;
        self.ensure_delivery_command()?;
        self.ensure_delivery_ask_at()?;
        self.ensure_delivery_verbatim()?; self.ensure_omp_tools()?; self.ensure_delivery_home()?; self.ensure_activity_answered_by()?;
        self.ensure_wakes()?;
        self.ensure_wakes_v48()?;
        self.ensure_wakes_v49()?;
        self.ensure_restore_holds()?;
        self.ensure_hub_read()?; self.ensure_hub_asks()?; self.ensure_agent_names()?; self.ensure_backend_settings()?; self.ensure_devices()?; self.ensure_hub_post_requests()?;
        // Board #437: the capture tick asks which sessions hold a typed chat
        // line not yet reported. Only those rows are in this index, so the
        // tick never rescans warned, held or command rows. An index, not a
        // shape: created idempotently on every open, no version step.
        self.conn
            .execute_batch(
                "CREATE INDEX IF NOT EXISTS deliveries_unreported ON deliveries(session)
                   WHERE warned = 0 AND held = 0 AND command = 0;",
            )
            .map_err(|e| format!("heal deliveries_unreported: {e}"))
    }
}
