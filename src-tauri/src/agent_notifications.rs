use crate::{config, tmux};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

mod payload;
pub(crate) mod replay;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod inbox_notes;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use inbox_notes::retain_note;
#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
mod final_read_tests;
#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
mod subagent_tests;
const MAX_INBOX_BYTES: u64 = 256 * 1024;
/// The ONE bound on a stored final reply (board #42 AC2): 256 KiB, the bound
/// every hook payload already has (`MAX_INBOX_BYTES`), so a hook-sourced
/// reply never meets it and only a runaway fallback read can. The largest
/// real reply measured on 2026-11-06 (4 772 claude and codex replies) was
/// 14 634 chars. It replaced a 6144-char cut that left the room record
/// ending in `…` (reviewer's 03:43 reply, 6145 chars); the TYPED `[reply]`
/// keeps that budget (`server::typed_reply`).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const MAX_STORED_REPLY_BYTES: usize = MAX_INBOX_BYTES as usize;
/// How much of a tool's argument is kept. It was 80 characters, which is shorter
/// than the paths this app's own agents work with: every row in the lane ended in
/// `…` after a third of a line, with the rest of a wide screen blank next to it —
/// and the argument is the half of a tool call worth reading (owner, 2026-08-20:
/// "工具调用的参数没有显示全，后边被压缩成 ... 了，屏幕的宽度没有有效利用"). 2 KB
/// covers every real path and command; beyond that it is a script, and its first
/// two thousand characters identify it. The lane pans, so length costs no layout,
/// and the durable log is capped by ROW COUNT, so it costs no unbounded storage.
const MAX_TOOL_DETAIL_CHARS: usize = 2048;
const OWNER_MARKER: &str = "tmux-mobile-agent-notify";

// ── Room poster ──────────────────────────────────────────────────────────────

/// Minimal posting interface injected into the hook consumer so final replies
/// can be recorded and delivered without naming the hub's message store.
pub trait RoomPoster: Send + Sync {
    /// Record `body` in the room, then deliver it once to each reply target.
    /// `[reply]` deliveries create no reverse edge, preventing ping-pong.
    /// `end`: the end row this is the final reply OF (board #67): its post discharges that end's obligation, in the
    /// room row's transaction; `None` (a notice) discharges nothing. `Err` = not written: the consumer retries.
    fn post_final(&self, session: &str, agent: &str, end: Option<i64>, body: &str, reply_to: &[String]) -> Result<(), String>;
}

#[derive(Debug, Deserialize)]
struct InboxEnvelope {
    backend: String,
    pane_id: String,
    payload: Value,
    /// The tmux server the producer was running under, `socket,pid,start_time`, written by the notify helper at
    /// production time (board #425). A pane id only means something to the server instance that issued it; this is
    /// what the consumer verifies it against. Absent from an older helper's envelope (the legacy path), and treated
    /// as absent if it is not plain path characters and digits.
    #[serde(default)]
    tmm_tmux: Option<String>,
    /// The settings revision of the incarnation that PRODUCED it (board #207, ruling 207-1): `TMM_SETTINGS_REV`
    /// as the helper found it (`<backend>:<digits>`, or `?`), absent when unset; `settings::launched_revision` reads it.
    #[serde(default)]
    settings_rev: Option<String>,
    /// The launch uuid (`TMM_LAUNCH`) of the window incarnation that produced it, written by the helper only when it
    /// is exactly a 36-character `[0-9a-f-]` uuid. Top level, next to `backend` and `pane_id`, never inside
    /// `payload`. Read against the pane's restore hold (board #422, `restore_hold::attribute`).
    #[serde(default)]
    #[cfg_attr(any(target_os = "android", target_os = "ios"), allow(dead_code))]
    launch: Option<String>,
    /// The launch of the restore hold this envelope was attributed to (board
    /// #422): its facts are the logical slot's (`resolved` names the slot),
    /// and its prompt or `SessionStart` may release that hold.
    #[serde(skip)]
    #[cfg_attr(any(target_os = "android", target_os = "ios"), allow(dead_code))]
    restore: Option<String>,
    /// The pane as ONE checked tmux response resolved it (`check_pane`, board #425):
    /// session, window, pane index. Set by `consume_file` before anything else
    /// reads the envelope, so the numbered mark, the turn fact and the reply edge
    /// all act on the pane that was verified — never on a second, unverified
    /// resolve of the same `%N` (the server may have been replaced in between).
    #[serde(skip)]
    resolved: Option<(String, String, usize)>,
    /// When the helper PUBLISHED it, in nanoseconds, from its inbox file name
    /// (`produced_ns`), set by `consume_file`: when the CLI's event happened,
    /// not when it was consumed (board #45: a reset's effect must be produced
    /// strictly after the reset was typed). `None` for an old-format name.
    #[serde(skip)]
    produced: Option<u128>,
    /// Its inbox file, set by `consume_file`: where a resolved reply body is kept with it (#193, `replay::keep_body`).
    #[serde(skip)]
    path: Option<PathBuf>,
    /// The same production time at the precision the helper stamped it,
    /// whole seconds included (board #88: macOS's stock date has no %N), set
    /// by `consume_file`; `None` only when the name holds no parseable stamp.
    #[serde(skip)]
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    stamp: Option<crate::projects::delivery::Produced>,
}

impl InboxEnvelope {
    /// The verified pane: the one answer `consume_file` checked. Only a unit test that builds an
    /// envelope by hand, and never went through `consume_file`, may ask tmux again; in the product an
    /// unchecked envelope is kept (an unreadable answer), never acted on and never dropped.
    fn pane(&self) -> Result<(String, String, usize), String> {
        match &self.resolved {
            Some(pane) => Ok(pane.clone()),
            #[cfg(test)]
            None => tmux::resolve_pane_id(&self.pane_id),
            #[cfg(not(test))]
            None => Err("invalid pane: this envelope was not checked against tmux".to_string()),
        }
    }
}

#[derive(Default)]
struct State {
    /// window key → the agent's own conversation id, from the last hook that
    /// carried one. In memory only: the durable copy is the project slot that
    /// the capturer stamps with it (`src-tauri/src/projects`), because that is
    /// what has to survive the reboot which loses tmux in the first place.
    /// The id is kept with the backend whose hook reported it (board #46
    /// round 1): a window that now runs another CLI has no conversation here.
    sessions: HashMap<String, (String, String)>,
    /// window key → senders of every addressed request the current turn
    /// carries, in arrival order (#256: a later input JOINS the edge, it
    /// never replaces it). Parsed from the stamped input at
    /// `userPromptSubmit`; `[reply]` and legacy `[done]` envelopes
    /// deliberately create no reverse edge. Stamped with the turn EPOCH it
    /// was built in (`telemetry::turn_epoch`, the window's last end fact):
    /// a memo from an earlier epoch belongs to a turn that has ended.
    reply_targets: HashMap<String, (u64, Vec<String>)>,
    /// window key → the highest `tmm_seq` ACCEPTED (board #404 P1-C), a
    /// cache of the durable mark (`telemetry::hook_mark`) that never runs
    /// ahead of it. A producer that numbers its envelopes (dsh's plugin and
    /// shell) can have one published late — a notifier that outlived its
    /// run, a helper past its bound; anything not above this mark belongs to
    /// a turn already ended and is dropped instead of reopening it.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    seq_marks: HashMap<String, u64>,
    /// Inbox files whose fact and effects all succeeded but whose durable
    /// mark could not be written (review round 5 P1-A): kept, and retried
    /// for the mark ALONE — a known failure never repeats a visible effect.
    /// In memory: a restart re-reads such a file whole, like a crash.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    effects_done: std::collections::HashSet<PathBuf>,
    /// Inbox files whose end fact is written but whose room post failed
    /// (board #404 round 6): kept, and the next pass retries the end's TAIL
    /// alone — the post, then the flush — never the end fact again. In
    /// memory: a restart re-reads such a file whole, like a crash.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    owed: HashMap<PathBuf, Box<EndTail>>,
    /// Injected by the server after the team bus is ready. `None` on mobile.
    /// Box'd pointer stored here so it shares the Mutex with the rest of state.
    poster: Option<Arc<dyn RoomPoster>>,
}

/// The hub whose inbox the server's loop consumes (`run` registers it), for `drain_inbox`.
static RUNNING: Mutex<Option<AgentNotificationHub>> = Mutex::new(None);
/// Serializes every consumption of the inbox (`consume_inbox`).
static CONSUMING: Mutex<()> = Mutex::new(());

/// Consume the hook inbox NOW, as one pass of the running loop (board #41). A kill of an
/// agent CLI calls it BEFORE it takes the window's lock and kills: an envelope from the old
/// pane that is still unread after the kill is dropped (`check_pane`: no such pane), so a
/// UserPromptSubmit written just before the kill must settle its row first, or the restart
/// would report a line the old CLI DID take as "may be lost" (a false warning; nothing is ever
/// typed again, #41 final). Best effort: a receipt this pass keeps, drops or cannot list is
/// simply not settled, and its line is reported. Not under the window lock: consuming
/// a Stop runs the end edge's flush, which takes that lock. Serialized with the loop, so each
/// envelope is consumed once. No running hub (a test, a mobile build): nothing to drain.
pub fn drain_inbox() {
    let hub = RUNNING.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(hub) = hub {
        hub.consume_inbox();
    }
}

/// Test seam: consumption on this thread "crashes" once at `point` (`crash_at`); #41's `tmux_unknown` KEEPS the envelope.
#[cfg(test)]
pub(crate) fn crash_next_for_test(point: &'static str) { CRASH.with(|c| *c.borrow_mut() = Some(point)); }
#[cfg(test)]
pub(crate) fn keep_next_envelope_for_test() { crash_next_for_test("tmux_unknown") }

/// Test seam: no hub is running any more.
#[cfg(test)]
pub(crate) fn unregister_for_test() {
    *RUNNING.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

#[derive(Clone)]
pub struct AgentNotificationHub {
    root: PathBuf,
    state: Arc<Mutex<State>>,
}

impl AgentNotificationHub {
    pub fn load() -> Self {
        Self::load_at(config::config_dir().join("agent-notifications"))
    }

    pub(crate) fn load_at(root: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(root.join("inbox"));
        // The unread-inbox UI retired 2026-09-01; nothing reads unread.json
        // any more, so a file left by an older build would sit on disk for
        // ever carrying stale reply summaries. Best-effort: a failure to
        // remove is not a failure to start.
        let _ = std::fs::remove_file(root.join("unread.json"));
        Self { root, state: Arc::new(Mutex::new(State::default())) }
    }

    /// Inject the room poster. Called once by the server after the team bus is
    /// ready. Desktop-only; mobile leaves this as `None`.
    pub fn set_room_poster(&self, poster: Arc<dyn RoomPoster>) {
        *NOTICE_POSTER.lock().unwrap() = Some(poster.clone());
        self.state.lock().unwrap().poster = Some(poster);
    }

    /// Record who should receive this turn's final reply. Human requests need
    /// no pane delivery; the Hub already shows the room.
    ///
    /// Called BEFORE the prompt is recorded, so the turn log answers whether
    /// this input opens a turn or joins an open one (codex steer, an input
    /// typed mid-turn). Joining ADDS its senders (#256): the edge used to be
    /// replaced by the newest input, so a `[reply]` landing mid-turn erased
    /// the real requester — 27 of 404 turns on 2026-09-27, among them the
    /// #248 SHIP orchestrator had asked for, which then reached nobody for
    /// 3h27m (temp/stall-analysis.md).
    ///
    /// Two questions, two sources (orchestrator, #256 review 03:07/03:14).
    /// Whether this input JOINS the previous edge has one answer:
    /// `telemetry::turn_busy` — `derive_from` running or waiting, the status
    /// rule — and nothing else. WHO the edge holds is the senders of the
    /// prompts since the last end edge. The in-memory edge memoises that fold
    /// (parsed from the FULL prompt; the log keeps a 1024-char copy) and is
    /// stamped with the turn epoch (`telemetry::turn_epoch`, the last end
    /// fact of the same record): a memo from an earlier epoch belongs to a
    /// turn that ended — e.g. one an interrupt closed, which takes no edge —
    /// so it is dropped and the members are re-folded from the log (a
    /// tool-only turn has none yet).
    /// A prompt arrived: classified ONCE here, at the door. A prompt the CLI
    /// submitted by itself (`Backend::cli_own_prompt`, board #13: Claude's
    /// background-task notification) is a real turn edge — it opens or joins
    /// the turn — but asks no one, and its row shows only what the backend
    /// says it is. Everything else asks the senders its stamps name.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    /// `cli_turn` is the CLI's own id for the turn (codex's `turn_id`, board
    /// #39 slice 2), part of the prompt fact.
    pub(crate) fn open_prompt(&self, session: &str, window: &str, backend: Option<crate::backends::Backend>, prompt: &str, cli_turn: Option<&str>) -> crate::projects::telemetry::PromptOutcome {
        let own = backend.and_then(|b| b.cli_own_prompt(prompt));
        self.start_turn(session, window, if own.is_some() { Vec::new() } else { reply_targets(session, prompt) });
        crate::projects::telemetry::record_prompt_outcome(session, window, prompt, own.as_deref(), cli_turn)
    }

    fn start_turn(&self, session: &str, window: &str, asks: Vec<String>) {
        let open = turn_is_open(session, window);
        let epoch = turn_epoch(session, window);
        let mut targets = if open { self.current_members(session, window, epoch) } else { Vec::new() };
        join_targets(&mut targets, asks);
        self.state.lock().unwrap().reply_targets.insert(window_key(session, window), (epoch, targets));
    }

    /// A turn ENDED without a stop hook (an interrupt, #256 orchestrator
    /// 03:50): its reply edge is dropped at the end edge itself, in the same
    /// place the end is recorded. The epoch stamp stays as the second line of
    /// defence for an end this call does not see (a persisted end replayed
    /// after a restart).
    pub fn end_turn(&self, session: &str, window: &str) {
        self.state.lock().unwrap().reply_targets.remove(&window_key(session, window));
    }

    /// Test-only: a hub in a scratch directory whose current turn on `window`
    /// was opened by `prompt` (the call-site test in hub_rpc).
    #[cfg(test)]
    pub(crate) fn scratch_with_turn(session: &str, window: &str, prompt: &str) -> (Self, PathBuf) {
        let root = crate::config::test_scratch("tmm-scratch-hub");
        let hub = Self::load_at(root.clone());
        hub.start_turn(session, window, reply_targets(session, prompt));
        (hub, root)
    }

    #[cfg(test)]
    pub(crate) fn holds_edge(&self, session: &str, window: &str) -> bool {
        self.state.lock().unwrap().reply_targets.contains_key(&window_key(session, window))
    }

    /// The reply edge's targets at the turn's end — never the agent itself
    /// (board #275): a self-wake's prompt names the agent as its own sender,
    /// and replying to it would type the answer back into the same pane, a
    /// loop. True in general, not a wake special case.
    fn take_reply_targets(&self, session: &str, window: &str) -> Vec<String> {
        let epoch = turn_epoch(session, window);
        let mut targets = self.current_members(session, window, epoch);
        targets.retain(|t| t != window);
        targets
    }

    /// The open turn's members: the memo when it was built in THIS epoch,
    /// else the fold of the prompts since the last end (a restart lost the
    /// memo, or the memo's turn ended). Consumes the memo.
    fn current_members(&self, session: &str, window: &str, epoch: u64) -> Vec<String> {
        match self.state.lock().unwrap().reply_targets.remove(&window_key(session, window)) {
            Some((built, targets)) if built == epoch => targets,
            _ => recovered_targets(session, window),
        }
    }

    /// The agent conversation id last reported by a hook in this tmux window,
    /// if any. Used by the project capturer to stamp the slot, so `up` can
    /// resume that conversation rather than open a fresh one. Only `backend`'s
    /// own: after a switch the window's last id is the OLD CLI's until the new
    /// one reports, and a capture in between stamped it under the new backend,
    /// so the next restart resumed it there (validator-2 F1 on 3ae66da7:
    /// `omp --resume <codex id>`, a bare shell).
    pub fn agent_session_for(&self, session: &str, window: &str, backend: &str) -> Option<String> {
        self.state
            .lock()
            .ok()?
            .sessions
            .get(&window_key(session, window))
            .filter(|(b, _)| b == backend)
            .map(|(_, id)| id.clone())
    }

    pub async fn run(self: Arc<Self>) {
        self.register();
        loop {
            // consume_inbox is synchronous end to end: directory scan, file
            // reads, tmux subprocesses, bus posts. On the runtime it would
            // stall every RPC sharing that worker for the duration.
            let hub = self.clone();
            let _ = tokio::task::spawn_blocking(move || hub.consume_inbox()).await;
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;  // wait: the next scan of the hook inbox, 250 ms after the previous scan finished (250 ms unmeasured, chosen by hand on 2026-07-15)
        }
    }

    /// Make this hub the one `drain_inbox` consumes for (board #41): the running consumer.
    pub(crate) fn register(&self) {
        *RUNNING.lock().unwrap_or_else(|e| e.into_inner()) = Some(self.clone());
    }

    pub(crate) fn consume_inbox(&self) {
        // ONE consumer at a time (board #41): the 250 ms loop and a restart's drain read the
        // same directory, and an envelope read by both would be consumed twice.
        let _one = CONSUMING.lock().unwrap_or_else(|e| e.into_inner());
        // Producers (panes) with an envelope not yet accepted in this pass:
        // their later envelopes wait behind it (review round 5 P1-B).
        let mut blocked = std::collections::HashSet::new();
        // Only a NEGATIVE answer is remembered for the pass (tmux could not be asked: the
        // next envelope does not spawn another doomed query). A positive one never
        // authorises anything beyond the envelope it was asked for (board #425).
        let mut unavailable: Option<String> = None;
        // Envelopes kept (tmux could not be asked, or retained for a retry), for the minute's summary.
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        let mut kept = inbox_notes::Kept::default();
        for path in inbox_files(&self.root.join("inbox")) {
            match self.consume_file(&path, &mut blocked, &mut unavailable) {
                Ok(()) => {}
                // A numbered envelope that is not yet ACCEPTED stays in the
                // inbox and is consumed again at the next pass (board #404).
                #[cfg(not(any(target_os = "android", target_os = "ios")))]
                Err(Consume::Retain(why)) => {
                    retain_note(&path, &why);
                    kept.retained(&path, &why);
                    continue;
                }
                #[cfg(not(any(target_os = "android", target_os = "ios")))]
                Err(Consume::Unavailable(why)) => {
                    retain_note(&path, &format!("kept, it will be tried again: {why}"));
                    kept.unavailable(&path);
                    continue;
                }
                #[cfg(not(any(target_os = "android", target_os = "ios")))]
                Err(Consume::Foreign(why)) => {
                    retain_note(&path, &format!("left in the inbox, not this gateway's: {why}"));
                    continue;
                }
                #[cfg(not(any(target_os = "android", target_os = "ios")))]
                Err(Consume::Defer) => continue,
                // Only a numbered consumption owes a tail, and it keeps it
                // (`consume_numbered`); never reached, kept all the same.
                #[cfg(not(any(target_os = "android", target_os = "ios")))]
                Err(Consume::Owed(_, why)) => {
                    retain_note(&path, &why);
                    continue;
                }
                Err(Consume::Drop(error)) => eprintln!(
                    "⚠️  agent notification ignored ({}): {}",
                    path.display(),
                    error
                ),
            }
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            {
                let mut state = self.state.lock().unwrap();
                state.effects_done.remove(&path);
                state.owed.remove(&path);
            }
            let _ = std::fs::remove_file(path);
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        inbox_notes::summary(&kept);
    }

    fn consume_file(
        &self,
        path: &Path,
        blocked: &mut std::collections::HashSet<String>,
        #[cfg_attr(any(target_os = "android", target_os = "ios"), allow(unused_variables))] unavailable: &mut Option<String>,
    ) -> Result<(), Consume> {
        let metadata = std::fs::metadata(path).map_err(|e| e.to_string())?;
        // Past the read ceiling only its head is read, and it is judged like any other (#65).
        let oversized = metadata.len() > payload::MAX_HOOK_PAYLOAD_BYTES;
        #[cfg_attr(any(target_os = "android", target_os = "ios"), allow(unused_mut))]
        let mut envelope: InboxEnvelope = if oversized { payload::head_envelope(path)? } else { payload::whole_envelope(path)? };
        (envelope.produced, envelope.path) = (produced_ns(path), Some(path.to_path_buf()));
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            envelope.stamp = produced_stamp(path);
        }
        // Whose pane is this, and does it exist THERE? (board #425) ONE tmux response answers
        // both for this envelope alone, and its result is what every later step uses.
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        match check_pane(&envelope, &metadata, unavailable) {
            // The pane's restore hold decides whose envelope it is (board
            // #422): this launch's is the logical slot's; another
            // incarnation's is dropped before any fact, ack or reply edge.
            // One that cannot be judged is kept (review P1-C).
            Ok(pane) => match crate::projects::restore_hold::attribute(&envelope.pane_id, envelope.launch.as_deref()) {
                crate::projects::restore_hold::Attribution::Normal => envelope.resolved = Some(pane),
                crate::projects::restore_hold::Attribution::Slot { session, slot, launch } => {
                    envelope.resolved = Some((session, slot, pane.2));
                    envelope.restore = Some(launch);
                }
                crate::projects::restore_hold::Attribution::Own { launch } => {
                    envelope.resolved = Some(pane);
                    envelope.restore = Some(launch);
                }
                crate::projects::restore_hold::Attribution::Drop(why) => return Err(Consume::Drop(why)),
                crate::projects::restore_hold::Attribution::Unknown(why) => {
                    blocked.insert(envelope.pane_id.clone());
                    return Err(Consume::Unavailable(why));
                }
            },
            Err(out) => {
                if matches!(out, Consume::Unavailable(_)) {
                    blocked.insert(envelope.pane_id.clone());
                }
                return Err(out);
            }
        }
        #[cfg(test)]
        if let Some(hook) = AFTER_ATTRIBUTED.with(|h| h.borrow_mut().take()) {
            hook();
        }
        if oversized { return Err(payload::refuse(self, &envelope, metadata.len())); }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if let Some(seq) = envelope.payload.get("tmm_seq").and_then(Value::as_u64) {
            let pane = envelope.pane_id.clone();
            if blocked.contains(&pane) {
                return Err(Consume::Defer);
            }
            let generation = generation_of(&envelope);
            let (out, went) = crate::projects::telemetry::with_generation(generation.as_ref().map(|(s, w, l)| (s.as_str(), w.as_str(), l.as_str())), || self.consume_numbered(path, envelope, seq));
            let out = generation_outcome(out, went);
            if matches!(out, Err(Consume::Retain(_))) {
                blocked.insert(pane);
            }
            return out;
        }
        // An UN-numbered producer's later envelope waits behind one kept for an unavailable
        // tmux too (the fence is set where that is decided, in `check_pane`'s caller above):
        // an END must not be recorded ahead of the prompt that opened its turn (board #425).
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            let pane = envelope.pane_id.clone();
            if blocked.contains(&pane) {
                return Err(Consume::Defer);
            }
            // (The pane was verified in `check_pane`; an unavailable tmux fenced it there.)
            // A restored window's facts are written only under its generation.
            let generation = generation_of(&envelope);
            let (out, went) = crate::projects::telemetry::with_generation(generation.as_ref().map(|(s, w, l)| (s.as_str(), w.as_str(), l.as_str())), || self.consume_owing(path, envelope));
            let out = generation_outcome(out, went);
            if matches!(out, Err(Consume::Retain(_))) {
                blocked.insert(pane);
            }
            return out;
        }
        #[cfg(any(target_os = "android", target_os = "ios"))]
        {
            let _ = blocked;
            self.consume_envelope(envelope)
        }
    }

    /// A numbered envelope (board #404: dsh's plugin and shell) is ACCEPTED,
    /// and leaves the inbox, only once its turn fact, its effects and its
    /// durable mark have all succeeded (orchestrator, round 5). Anything
    /// short of that keeps it (`Retain`), and the producer's later envelopes
    /// wait behind it (`consume_inbox`), so the fence never passes it:
    /// * the mark cannot be read (or holds no number) → nothing guessed;
    /// * a turn fact of its window did not reach the log → stopped BEFORE
    ///   the room post, the flush and the mark (`consume_envelope`), so a
    ///   retry repeats no visible effect;
    /// * the mark cannot be written → its effects are done
    ///   (`effects_done`): the retry writes the mark alone.
    /// Only a crash re-reads a file whose effects ran — the at-least-once
    /// window every backend has (agent-notifications.md).
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    fn consume_numbered(&self, path: &Path, envelope: InboxEnvelope, seq: u64) -> Result<(), Consume> {
        // The pane was resolved and checked in `consume_file` (one response, one instance).
        let (session, window, _) = envelope.pane().map_err(Consume::from)?;
        let key = window_key(&session, &window);
        let cached = self.state.lock().unwrap().seq_marks.get(&key).copied();
        let mark = match cached {
            Some(m) => m,
            None => {
                let m = crate::projects::telemetry::hook_mark(&session, &window).map_err(|e| Consume::Retain(format!("its window's mark cannot be read ({e})")))?;
                self.state.lock().unwrap().seq_marks.insert(key.clone(), m);
                m
            }
        };
        if seq <= mark {
            eprintln!("agent notification dropped: {} came after the edge it precedes (tmm_seq {seq} <= {mark})", path.display());
            return Ok(());
        }
        if !self.state.lock().unwrap().effects_done.contains(path) {
            // A turn fact that does not reach the log stops consume_envelope
            // itself, before any visible effect (`numbered_write_failed`).
            crate::projects::telemetry::with_numbered(Some((&session, &window)), || self.consume_owing(path, envelope))?;
            self.state.lock().unwrap().effects_done.insert(path.to_path_buf());
            #[cfg(test)]
            if crash_at("before_mark") {
                return Err(Consume::Retain("test: the gateway died before the mark".into()));
            }
        }
        crate::projects::telemetry::set_hook_mark(&session, &window, seq).map_err(|e| Consume::Retain(format!("its mark could not be written ({e})")))?;
        let mut state = self.state.lock().unwrap();
        state.effects_done.remove(path);
        state.seq_marks.insert(key, seq);
        Ok(())
    }

    /// The envelope, or only the end tail a pass still owes (its post failed, kept for a retry, any producer: #67).
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    fn consume_owing(&self, path: &Path, envelope: InboxEnvelope) -> Result<(), Consume> {
        let owed = self.state.lock().unwrap().owed.remove(path);
        match owed.map_or_else(|| self.consume_envelope(envelope), |tail| self.finish_end(*tail)) {
            Err(Consume::Owed(tail, why)) => {
                self.state.lock().unwrap().owed.insert(path.to_path_buf(), tail);
                Err(Consume::Retain(format!("its reply could not be posted ({why})")))
            }
            done => done,
        }
    }

    fn consume_envelope(&self, envelope: InboxEnvelope) -> Result<(), Consume> {
        // A CLI's `SessionStart` is never a turn fact. For a restored window
        // it may be its release evidence (board #422: claude's of any source,
        // kimi's `resume`; #220: pi's naming the asked id; `restore_hold::evidence_for`); otherwise nothing.
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if envelope.payload.get("hook_event_name").and_then(Value::as_str) == Some("SessionStart") {
            if let Some(launch) = &envelope.restore {
                let (source, id) = (envelope.payload.get("source").and_then(Value::as_str), envelope.payload.as_object().and_then(|p| string_field(p, &["session_id", "sessionId"])));
                // It writes no fact: a store failure keeps it for a retry.
                crate::projects::restore_hold::on_session_start(launch, &envelope.pane_id, source, id.as_deref()).map_err(|e| Consume::Retain(format!("its release could not be recorded ({e})")))?;
            }
            // A sub-agent's own SessionStart is never the window's (board #177).
            if crate::backends::Backend::parse(&envelope.backend).and_then(|b| b.subagent_thread(&envelope.payload)).is_none() {
                // Board #28: the conversation this window now runs. After `/clear` or
                // omp's `/new` this is the only edge before the turn's end: a restart
                // in between resumes the NEW conversation, never the cleared one.
                if let Some(id) = envelope.payload.as_object().and_then(|p| string_field(p, &["session_id", "sessionId"])).filter(|id| !id.trim().is_empty()) {
                    let (session, window, _) = envelope.pane()?;
                    self.remember_session(&session, &window, &envelope.backend, id);
                }
                // Board #45: the effect a typed `/clear` or `/compact` waits for, so the lines held behind it go now.
                #[cfg(not(any(target_os = "android", target_os = "ios")))]
                if let Ok((session, window, _)) = envelope.pane() {
                    crate::projects::delivery::command_session_started(&session, &window, envelope.payload.get("source").and_then(Value::as_str), envelope.produced);
                    // Board #88: pi's ready edge (a backend that declares it).
                    crate::projects::delivery::session_start_ready(&session, &window, &envelope.pane_id, envelope.stamp);
                }
            }
            return Ok(());
        }
        // A SUB-AGENT thread's event is the agent's own work, like a tool call
        // (board #169; codex 0.153.4 runs spawn_agent children in-process and
        // the managed hooks fire for every thread — see backends/codex.rs for
        // the measured payloads). Classified here, at the door: the child's
        // brief becomes a `Subagent` step in the tool lane; nothing from a
        // child ever opens or closes the WINDOW's turn, becomes its prompt,
        // auto-posts, or writes its conversation id. Read as keyboard input,
        // the brief rendered as an INPUT row nobody typed and — worse —
        // start_turn replaced the reply edge with nobody, so codex's real
        // final reply reached no one (owner 2026-09-11 03:46; `tmm log` held
        // not one codex `[reply]` line).
        if let Some((backend, child)) = crate::backends::Backend::parse(&envelope.backend)
            .and_then(|b| b.subagent_thread(&envelope.payload).map(|c| (b, c)))
        {
            // Board #29: a codex child's thread is never the pane's own, so
            // its lock never makes a restart start fresh. Recorded in the
            // agent's home, where the restart decision reads it.
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            if backend == crate::backends::Backend::Codex {
                if let Ok((session, window, _)) = envelope.pane() {
                    if let Some(home) = crate::projects::managed_home(&session, &window) {
                        if let Err(e) = crate::backends::codex::note_child_thread(&home, child) {
                            eprintln!("⚠  {session}:{window}: the codex sub-agent thread {child} was not recorded: {e}");
                        }
                    }
                }
            }
            // A child's ASK is the exception (board #170, measured on 0.153.4):
            // codex surfaces the child's approval modal in the PARENT's TUI
            // ("Would you like to run the following command? Thread: Agent
            // (…)") and blocks the pane until the human answers — so it is
            // this window's ask, and it falls through to the normal path
            // that derives `permission_required`. Everything else a child
            // sends is classified here.
            let child_ask = envelope
                .payload
                .as_object()
                .and_then(|p| backend.normalize_kind(p).ok())
                .is_some_and(|k| k == "permission_required");
            if tool_event_parts(&envelope).is_none() && !child_ask {
                #[cfg(not(any(target_os = "android", target_os = "ios")))]
                if is_user_prompt_submit(&envelope) {
                    if let Some(brief) = prompt_text(&envelope.payload) {
                        if !brief.trim().is_empty() {
                            let (session, window, _) = envelope.pane()?;
                            crate::projects::telemetry::record_tool(
                                &session,
                                &window,
                                "Subagent",
                                &truncate(&brief, MAX_TOOL_DETAIL_CHARS),
                            );
                        }
                    }
                }
                // SubagentStart/SubagentStop and any other child lifecycle
                // event: not a turn edge of this window — dropped.
                return Ok(());
            }
            // A child's own tool calls fall through to the tool lane below.
        }
        // Tool events (pre/postToolUse from isolated-home agents, Phase B+)
        // are TELEMETRY, not notifications: record the live activity line and
        // stop — no unread dot, no dedupe, no persistence.
        if let Some((tool, detail)) = tool_event_parts(&envelope) {
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            {
                let (session, window, _) = envelope.pane()?;
                // The CLI's own housekeeping (kiro v3's post-turn `memory`
                // auto-capture, board #227) counts as work only inside an
                // open turn; after the Stop it is dropped, or the finished
                // agent reads "working" until its next message.
                let housekeeping = crate::backends::Backend::parse(&envelope.backend)
                    .is_some_and(|b| b.is_housekeeping_tool(&envelope.payload));
                if housekeeping {
                    if !crate::projects::telemetry::record_housekeeping_tool(&session, &window, &tool, &detail) {
                        return Ok(());
                    }
                } else {
                    // (Under a restore generation, its row is the hold's acceptance too.)
                    let call = tool_call_of(&envelope);
                    let call = call.as_ref().map(|(id, post)| crate::projects::telemetry::ToolCall { id, post: *post });
                    let _ = crate::projects::telemetry::record_tool_call(&session, &window, &tool, &detail, call);
                }
                // The pane just painted a tool row — the freshest moment to
                // read its status furniture. Throttled + async inside.
                crate::projects::vitals::sniff_window_soon(&session, &window);
            }
            return Ok(());
        }
        // userPromptSubmit marks the start of a turn. Its stamped envelope
        // identifies who should receive the final reply; the prompt itself is
        // also the input half of the transcript and the delivery receipt.
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if is_user_prompt_submit(&envelope) {
            let (session, window, _) = envelope.pane()?;
            if let Some(prompt) = prompt_text(&envelope.payload) {
                if !prompt.trim().is_empty() {
                    // A restored window's prompt may not reach the log under its
                    // generation: its turn's reply edge is put back as it was.
                    let edge_before = envelope.restore.as_ref().and_then(|_| self.state.lock().unwrap().reply_targets.get(&window_key(&session, &window)).cloned());
                    // The CLI's own id for this turn (board #39 slice 2; codex
                    // 0.166.0 sends `turn_id`) is written WITH the prompt fact:
                    // the one id a rollout end must carry to end this turn, and
                    // a prompt without one clears the previous prompt's.
                    let cli_turn = envelope.payload.get("turn_id").and_then(Value::as_str);
                    let outcome = self.open_prompt(&session, &window, crate::backends::Backend::parse(&envelope.backend), &prompt, cli_turn);
                    if crate::projects::telemetry::generation_write_failed() {
                        let mut state = self.state.lock().unwrap();
                        match edge_before {
                            Some(edge) => state.reply_targets.insert(window_key(&session, &window), edge),
                            None => state.reply_targets.remove(&window_key(&session, &window)),
                        };
                        return Err(Consume::Retain("its prompt did not reach the log under its restore generation".into()));
                    }
                    // A numbered producer's prompt that did not reach the log
                    // stops here: not accepted, retried (round 5 P1-C).
                    if crate::projects::telemetry::numbered_write_failed() {
                        return Err(Consume::Retain("its prompt did not reach the log".into()));
                    }
                    // A person's prompt into a restored window: released once
                    // its fact is in the log, then merged and flushed (#422).
                    // Its row already marked the release pending: a release
                    // this cannot complete is completed by the capture tick.
                    if let Some(launch) = &envelope.restore {
                        if let Err(e) = crate::projects::restore_hold::on_prompt(launch, &envelope.pane_id, outcome.row) {
                            eprintln!("hooks: the restored {window}'s release is left to the capture tick: {e}");
                        }
                    }
                    // A prompt settled: for a CLI that loses typed text (dsh,
                    // board #410), its run is up, and a steer-mode reader may
                    // now claim the pane — lines held through the cold start
                    // (or behind the previous steer's echo) are typed now,
                    // by the one readiness predicate, outside the turn-fact
                    // lock. In queue mode the shell is not ready: nothing.
                    if crate::backends::Backend::parse(&envelope.backend).is_some_and(|b| b.loses_busy_input()) {
                        crate::projects::delivery::flush(&session, &window);
                    }
                }
            }
            // A turn just opened: sniff while the pane is fresh.
            crate::projects::vitals::sniff_window_soon(&session, &window);
            return Ok(());
        }
        // Claude's `idle_prompt` is a NUDGE, not an ask (board #75, measured
        // 2026-09-02: every one of the 7 `input_required` rows in state.db sat
        // exactly 60 s after that window's `completed`, nothing in between —
        // it is Claude Code's "you have been idle for a minute" reminder,
        // fired AFTER the turn ended). Read as an ask it flipped every
        // finished Claude agent from `idle` to amber `waiting for you` a
        // minute later and left a "waiting for input" row in the feed. It is
        // dropped here — silently, not as an error, so already-spawned agents
        // whose hooks still match it do not spam the log — and the matchers
        // no longer subscribe to it. `agent_needs_input` stays a real ask.
        if is_idle_nudge(&envelope) {
            return Ok(());
        }
        let (session, window, pane) = envelope.pane()?;
        // The agent's managed home, by NAME (pane → window → `managed_home`),
        // for a backend whose reply lives in its own session store: never
        // searched for by workspace, so two agents of one backend in one
        // project cannot read each other's turn (board #224).
        //
        // ONE project read for the whole end (board #121): a FAILED read is not
        // "unmanaged". It stops here, before the end is recorded or the mark moves,
        // and the envelope is kept for the next pass, which posts the final into
        // the project's own room with its reply edge.
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        let home = crate::projects::managed_home_checked(&session, &window).map_err(|e| Consume::Retain(format!("its project could not be read: {e}")))?;
        #[cfg(any(target_os = "android", target_os = "ios"))]
        let home: Option<PathBuf> = None;
        let normalized = normalize_in(&envelope, home.as_deref())?;
        // Resolve the reply edge BEFORE recording this stop. On a server
        // restart the in-memory edge is gone, so the durable activity log
        // recovers the prompt newer than the previous turn end.
        // A provider failure a person must clear closes the edge too: its
        // notice goes to the same requesters (board #39).
        let (owed, reply_to) = self.end_edge(&session, &window, normalized.kind == "completed" || normalized.provider_error.is_some())?;
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        let post = if normalized.kind == "completed" { self.auto_post_body(home.is_some(), &normalized) } else { self.provider_failure_notice(home.is_some(), &session, &window, &normalized) };
        // A body read from a mutable session file is kept with the Stop BEFORE its end can owe it (#193, ruling 193-4).
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if owed.is_none() && post.is_some() { replay::keep_body(&envelope, normalized.full_reply.as_deref())?; }
        // Feed the telemetry channel BEFORE dedupe: dedupe is a notification-UI
        // concern; status derivation wants every observed fact.
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        let row = {
            // How a completion ended (#355: the CLI's placeholder, real text, or nothing usable) is written WITH the end,
            // in one step, and so is whether it owes the room a reply (#67); under a restore generation, the hold's acceptance.
            let failure = normalized.provider_error.as_deref().map(|text| crate::projects::model_refused::named(&session, &window, text));
            let kind = if failure.is_some() { "failed" } else { normalized.kind.as_str() };
            let quality = if failure.is_some() { crate::backends::EndQuality::Unknown } else { normalized.quality };
            // An owing end is a REQUIRED write (#67): under the numbered scope a failed INSERT publishes nothing in
            // memory either (no end edge, no end_commands): the turn stays busy, kept for a retry.
            let record = || crate::projects::telemetry::record_owing_end_by(&session, &window, kind, quality, failure.as_deref(), post.is_some(), &envelope.backend, envelope.settings_rev.as_deref());
            // A replayed Stop for an end that still owes is THAT end's retry (#193): no second end; `retry_end` fences it.
            let retry = owed.map(|end| crate::projects::telemetry::retry_end(&session, &window, end, post.is_some())).transpose().map_err(|e| Consume::Retain(format!("its owed end could not be retried ({e})")))?;
            let row = if let Some(retried) = retry { retried } else if post.is_some() && crate::projects::telemetry::persists() { crate::projects::telemetry::with_numbered(Some((&session, &window)), record) } else { record() };
            if post.is_some() && row.is_none() && crate::projects::telemetry::persists() {
                return Err(Consume::Retain("its end, which owes the room its reply, could not be written".into()));
            }
            // A turn edge (stop, ask) means the CLI just repainted its footer —
            // the context-usage number is at its freshest right here.
            crate::projects::vitals::sniff_window_soon(&session, &window);
            row
        };
        // A numbered producer's end fact that did not reach the log stops
        // BEFORE the room post and the flush (round 5 P1-C): retrying a known
        // failure repeats no visible effect; only a crash may.
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if crate::projects::telemetry::numbered_write_failed() || crate::projects::telemetry::generation_write_failed() {
            return Err(Consume::Retain("its end fact did not reach the log".into()));
        }
        #[cfg(test)]
        if crash_at("after_end") {
            return Err(Consume::Retain("test: the gateway died between the end row and the reply".into()));
        }

        // A completion that said nothing may leave the agent in the middle of its
        // work; `stalls` answers it once (see there).
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if normalized.kind == "completed" && normalized.quality == crate::backends::EndQuality::Empty {
            crate::projects::stalls::on_empty_end(&session, &window);
        }

        let _ = pane;
        // The notice is for the person too, who reads the room (board #39).
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        let reply_to = if post.is_some() && normalized.kind == "failed" { with_human(reply_to) } else { reply_to };
        #[cfg(any(target_os = "android", target_os = "ios"))]
        let (post, row, _) = (None, None, owed);
        self.finish_end(EndTail {
            row,
            session,
            window,
            post,
            reply_to,
            flush: matches!(normalized.kind.as_str(), "completed" | "failed"),
            agent_session_id: normalized.agent_session_id.map(|id| (envelope.backend.clone(), id)),
        })
    }

    /// What an end does after its fact is written, in order, as ONE step a
    /// numbered consumer can retry alone (board #404 round 6):
    /// * Stop hook final: record the answer in the room and deliver it to
    ///   every sender whose addressed request this turn carried (`[reply]`
    ///   inputs create no reverse edge, so delivery is one hop). A room row
    ///   that was not written is a failed effect for a numbered producer:
    ///   `Consume::Owed`, nothing after it runs, and the next pass retries
    ///   from here. Anyone else logs it and goes on, as before.
    /// * the turn's end edge is the first flush trigger (board #257): lines
    ///   held for this busy queue-mode agent are typed now, as one prompt.
    /// * the agent's own conversation id is remembered (even across
    ///   duplicate events): this map is how a restored window resumes the
    ///   exact conversation instead of starting a blank one.
    fn finish_end(&self, tail: EndTail) -> Result<(), Consume> {
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if let Some(body) = &tail.post {
            // A reply with no poster to record it yet is OWED, never posted (#67: a start that replays a Stop).
            let Some(p) = self.state.lock().unwrap().poster.clone() else { return Err(Consume::Owed(Box::new(tail), "no room poster is installed yet".into())) };
            if let Err(e) = p.post_final(&tail.session, &tail.window, tail.row, body, &tail.reply_to) {
                return Err(Consume::Owed(Box::new(tail), e));
            }
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if tail.flush {
            crate::projects::delivery::flush(&tail.session, &tail.window);
        }
        let EndTail { session, window, agent_session_id, .. } = tail;
        if let Some((backend, id)) = agent_session_id {
            self.remember_session(&session, &window, &backend, id);
        }
        Ok(())
    }

    /// The ONE place a window's conversation id is recorded (board #28): a
    /// turn's end and a conversation's start. A restart resumes it.
    /// Kept with the backend whose hook reported it (board #46 round 1).
    fn remember_session(&self, session: &str, window: &str, backend: &str, id: String) {
        self.state.lock().unwrap().sessions.insert(window_key(session, window), (backend.to_string(), id));
    }

    /// The body a managed agent's final reply is posted with, if any: only
    /// managed windows (constraint 3: a .tmm/agents/<name> dir must exist,
    /// so direct or adopted agents never auto-post) and a reply worth
    /// posting, whole up to `MAX_STORED_REPLY_BYTES` (board #42).
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    fn auto_post_body(&self, managed: bool, normalized: &Normalized) -> Option<String> {
        // Nothing to post — skip.
        let reply = normalized.full_reply.as_deref().unwrap_or_default();
        if reply.is_empty() {
            return None;
        }
        // Constraint 3: managed-only gate. `projects::managed_home` is the ONE
        // definition of "an agent this app created" — shared with hub_agents'
        // participant list and with delivery, so the three cannot drift apart.
        // The resolved window IS the name now (board #120), so the old
        // index → list_panes → name round-trip (which lost the post when a
        // rename landed between hook fire and consume) is gone. `managed` is the
        // end's one project read (board #121), never a second one.
        managed.then(|| stored_reply(reply))
    }

    /// The ONE notice of a turn that ended on a provider error only a person
    /// can clear (board #39, the incident: 4 hours of plain idle): posted
    /// through the reply path, so the requesters get it typed and the room
    /// records it. Managed windows only, like a final reply. The text is
    /// already redacted (`shared::provider_failure`).
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    fn provider_failure_notice(&self, managed: bool, session: &str, window: &str, normalized: &Normalized) -> Option<String> {
        let text = crate::projects::model_refused::named(session, window, normalized.provider_error.as_deref()?);
        if !managed {
            return None;
        }
        Some(provider_notice_body(&text))
    }

    pub fn helper_command(&self, backend: &str) -> String {
        format!(
            "/bin/sh {} {} # {}",
            crate::shell::quote_always(&self.helper_path().to_string_lossy()),
            backend,
            OWNER_MARKER
        )
    }

    pub fn ensure_helper(&self) -> Result<(), String> {
        self.write_helper()
    }

    fn helper_path(&self) -> PathBuf {
        self.root.join(OWNER_MARKER)
    }

    fn write_helper(&self) -> Result<(), String> {
        std::fs::create_dir_all(self.root.join("inbox")).map_err(|e| e.to_string())?;
        let inbox = crate::shell::quote_always(&self.root.join("inbox").to_string_lossy());
        // The helper accepts exactly the spawnable backends — derived from the
        // enum, not spelled here: a hand list silently dropped every event of
        // a new backend (kimi, 2026-09-20 — the literal guard cannot see a
        // name inside a shell `case` pattern).
        let backends = crate::backends::Backend::NAMES.join("|");
        let script = format!(
            r#"#!/bin/sh
umask 077
exec 2>/dev/null
# Board #45: the production time, to the nanosecond (`<secs>.<9 digits>`, GNU
# date's %N), taken FIRST: it is what a reset's effect is ordered against, and
# the bounded tmux probe below can hold the helper for a second or more, so a
# stamp taken after it made an older hook look newer than a command typed
# meanwhile (validator's round-2 P1). A `date` without %N (it prints `N`
# literally) keeps whole seconds, which the consumer reads as an unknown
# production time. No other program is run (tmux stays the one external one).
now=$(date +%s.%N 2>/dev/null)
case "$now" in
  *[!0-9.]*|.*|*.|*.*.*|"") now=$(date +%s) ;;
esac
case "${{now#*.}}" in
  "$now"|[0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9]) ;;
  *) now=$(date +%s) ;;
esac
# A producer that numbers its envelopes (board #404: TMM_HOOK_SEQ, digits)
# gets a RECEIPT: exit 0 only once the envelope is in the inbox, 1 if it is
# not, so it can keep and resend it. Every other caller keeps the fail-soft
# contract: always 0, a hook never fails its CLI.
case "${{TMM_HOOK_SEQ:-}}" in ''|*[!0-9]*) fail=0 ;; *) fail=1 ;; esac
backend="${{1:-}}"
case "$backend" in {backends}) ;; *) exit $fail ;; esac
pane="${{TMUX_PANE:-}}"
case "$pane" in %*[!0-9]*|%|"") exit $fail ;; esac
inbox={inbox}
mkdir -p "$inbox" || exit $fail
# The inbox must be writable BEFORE the payload is read: a helper that cannot publish exits
# without reading (the receipt test holds stdin open and waits for that exit; board #428).
tmp=$(mktemp "$inbox/.tmp.XXXXXX") || exit $fail
payload=
IFS= read -r payload || true
[ -n "$payload" ] || {{ rm -f "$tmp"; exit $fail; }}
# Which tmux server this pane belongs to (board #425): $TMUX is `socket,pid,session`,
# and the server's start time is asked once from inside the pane. A pane id means
# something only to the server that issued it, and a new server reuses the path,
# the pid and `%0`; the consumer verifies this triple. Plain path characters and
# digits only, and any failure leaves the field out (the envelope is then an
# identity-less one, which the consumer treats as before).
tmm_tmux=
case "${{TMUX:-}}" in
  ?*,*,*)
    sock="${{TMUX%%,*}}"; rest="${{TMUX#*,}}"; spid="${{rest%%,*}}"
    case "$sock$spid" in
      *[!A-Za-z0-9/_.:+-]*|"") ;;
      *)
        case "$spid" in
          ''|*[!0-9]*) ;;
          *)
            # BOUNDED (board #425 review): the probe runs in the background with a one second
            # budget and is killed (KILL, TERM may be ignored) and reaped when it overruns;
            # on expiry the envelope is published without the field, as an identity-less one.
            # The publish below never waits on tmux. No coreutils `timeout` is assumed.
            probe="$tmp.probe"
            ( exec tmux -S "$sock" display-message -p '#{{start_time}}' </dev/null >"$probe" 2>/dev/null ) &
            tp=$!
            ( sleep 1; kill -9 "$tp" ) >/dev/null 2>&1 &
            wd=$!
            wait "$tp" 2>/dev/null; rc=$?
            kill "$wd" 2>/dev/null
            started=$(cat "$probe" 2>/dev/null)
            rm -f "$probe"
            # Only a probe that EXITED 0 has answered: one killed at the budget (137), signalled,
            # or failed after printing digits left a partial or stale number, and a wrong start
            # time makes the consumer drop a real envelope as an older server's.
            [ "$rc" = 0 ] || started=
            case "$started" in ''|*[!0-9]*) ;; *) tmm_tmux="$sock,$spid,$started" ;; esac
            ;;
        esac
        ;;
    esac
    ;;
esac
# The cleanup trap is set only now, after every background job is gone: bash (this `sh` on
# many hosts) lets a subshell killed with TERM run the EXIT trap it inherited, so a trap set
# earlier made the killed watchdog delete $tmp and $tmp.probe from under the helper (an
# envelope lost, or its start time). SIGKILL never ran the trap anyway.
trap 'rm -f "$tmp" "$tmp.probe"' EXIT
# The launch uuid of the window this hook runs in (board #422 H2): only a 36-character [0-9a-f-] uuid is written, so no escaping is ever needed; anything else leaves the field out.
launch=
case "${{TMM_LAUNCH:-}}" in
  *[!0-9a-f-]*|"") ;;
  *)
    case "${{#TMM_LAUNCH}}" in 36) launch="$TMM_LAUNCH" ;; esac
    ;;
esac
rev=; [ -n "${{TMM_SETTINGS_REV+x}}" ] && {{ rev='?'; case "$TMM_SETTINGS_REV" in [a-z]*:[0-9]*) case "${{TMM_SETTINGS_REV%%:*}}/${{TMM_SETTINGS_REV#*:}}" in *[!a-z]*/*|*/*[!0-9]*) ;; *) rev="$TMM_SETTINGS_REV" ;; esac ;; esac; }}  # board #207: the launch's settings revision, `<backend>:<digits>` as is, else `?`
extra=
[ -n "$tmm_tmux" ] && extra="$extra\"tmm_tmux\":\"$tmm_tmux\","
[ -n "$launch" ] && extra="$extra\"launch\":\"$launch\","
[ -n "$rev" ] && extra="$extra\"settings_rev\":\"$rev\","
printf '{{"backend":"%s","pane_id":"%s",%s"payload":%s}}\n' "$backend" "$pane" "$extra" "$payload" > "$tmp" || exit $fail
# The number also rides the file name, zero-padded, so two envelopes of one
# pane written in the same second are consumed in the order they were made.
# Without one the name keeps its old `<secs>-<pid>` shape.
case "${{TMM_HOOK_SEQ:-}}" in
  ''|*[!0-9]*) name="$now-$$" ;;
  *) name="$now-$(printf '%020d' "$TMM_HOOK_SEQ")-$$" ;;
esac
mv "$tmp" "$inbox/$name.json" || exit $fail
trap - EXIT
exit 0
"#
        );
        std::fs::write(self.helper_path(), script).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(self.helper_path(), std::fs::Permissions::from_mode(0o700))
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

/// Why an inbox file was not consumed: `Drop` = it never will be (invalid,
/// unknown pane) and the file goes; `Retain` = a numbered envelope not yet
/// accepted (its mark unreadable or unwritten, a fact not persisted) — the
/// file stays, is retried at the next pass, and its producer's later
/// envelopes wait behind it (board #404).
enum Consume {
    Drop(String),
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    Retain(String),
    /// tmux could not be asked, or answered something we cannot read (board #425,
    /// `tmux::Fact::{Unavailable, Unknown}`): what the envelope is about is not
    /// known to be gone. Kept for the next pass, however long it takes, and its
    /// pane's later envelopes wait behind it; never a drop.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    Unavailable(String),
    /// Not this gateway's to consume (board #425): written for another tmux
    /// server, or without an identity and from before this server started. Left
    /// untouched in the inbox for whoever it belongs to; never delivered, never
    /// dropped, and it does not fence this server's own panes (a pane id is only
    /// unique per server).
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    Foreign(String),
    /// Kept, silently: an earlier envelope of the same producer is not yet
    /// accepted, and this one waits behind it (round 5 P1-B).
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    Defer,
    /// A numbered end whose room post failed: its tail is owed and retried
    /// alone (round 6); turned into `Retain` by `consume_numbered`.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    Owed(Box<EndTail>, String),
}

/// The part of an end that runs after its fact (`finish_end`). Mobile
/// builds post and flush nothing.
#[cfg_attr(any(target_os = "android", target_os = "ios"), allow(dead_code))]
struct EndTail {
    session: String,
    window: String,
    post: Option<String>,
    /// The end's durable row (`None`: no durable log): its reply is posted as `delivery::reply_id(row)` (#67).
    row: Option<i64>,
    reply_to: Vec<String>,
    flush: bool,
    /// (backend, conversation id) of the hook that ended the turn.
    agent_session_id: Option<(String, String)>,
}

impl From<String> for Consume {
    fn from(e: String) -> Self {
        // What a failed tmux call says decides keep or remove (board #425): only an
        // envelope that is itself invalid, or whose object a server ANSWERED is
        // gone, is dropped; a tmux that could not be asked, or that answered
        // something we do not read, is not a verdict on the envelope.
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        match tmux::classify(&e) {
            tmux::Fact::Unavailable => return Consume::Unavailable(format!("tmux cannot be reached: {}", e.trim())),
            tmux::Fact::Unknown => return Consume::Unavailable(format!("tmux gave no answer we can read: {}", e.trim())),
            tmux::Fact::Missing | tmux::Fact::Invalid => {}
        }
        Consume::Drop(e)
    }
}

impl From<&str> for Consume {
    fn from(e: &str) -> Self {
        Consume::Drop(e.to_string())
    }
}


/// The restore generation an attributed envelope's facts are written under:
/// the window they are recorded as, and the hold's launch (board #422).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn generation_of(envelope: &InboxEnvelope) -> Option<(String, String, String)> {
    let (session, window, _) = envelope.resolved.clone()?;
    envelope.restore.clone().map(|launch| (session, window, launch))
}

/// How a consumption under a restore generation ends (H2 review P1-C): every
/// fenced write landed — as `out` says; the hold carries another launch now
/// — the envelope is another incarnation's and is dropped, having written
/// nothing; a write failed otherwise — kept and retried, having written
/// nothing.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn generation_outcome(out: Result<(), Consume>, went: crate::projects::telemetry::GenerationWrite) -> Result<(), Consume> {
    use crate::projects::telemetry::GenerationWrite;
    match went {
        GenerationWrite::Ok => out,
        GenerationWrite::Replaced => Err(Consume::Drop("its restore generation was replaced before its facts were written".into())),
        GenerationWrite::Failed => Err(Consume::Retain("a fact of its restore generation did not reach the log".into())),
    }
}

/// Whose pane is this, and does it exist there? (board #425, orchestrator and reviewer
/// ruling.) A pane id is meaningful only to the tmux server INCARNATION that issued it:
/// a new server reuses the path, the pid and `%0`, so none of them alone names one.
/// The notify helper writes the producing server's `socket,pid,start_time` into the
/// envelope (`tmm_tmux`). ONE tmux response (`tmux::resolve_pane_checked`) returns the
/// server's incarnation AND the pane's session/window/index; the envelope's expected
/// instance and pane are compared in that same response, and the verified pane is what
/// the numbered mark, the turn fact and the reply edge then use — there is no second
/// resolve to be attributed to the first. Through the one definition
/// (`tmux::Incarnation`, also `WindowIdentity`'s):
/// * same socket, same pid, same start → this server's: consume it;
/// * same socket, another pid or start → that server is gone, and its pane ids with it:
///   dropped, naming both;
/// * another socket → another gateway's envelope (a stray gateway that reads this inbox
///   while connected elsewhere): left untouched, not delivered, not dropped, and it does
///   not fence this server's panes;
/// * no identity (an older helper's envelope, or a field that is not plain path
///   characters and digits): a COMPATIBILITY DOWNGRADE, not a proof of the same
///   incarnation. It is consumed as before only when its file time is readable and not
///   before this server started; older than the server it is left untouched (it cannot
///   be this server's), and an unreadable time is Unknown: kept. Time only ever keeps.
/// Only after that is "the pane is not there" a verdict, and only about this instance.
/// A server that cannot be asked keeps the envelope (`Consume::from`); only that
/// negative answer is remembered for the pass.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn check_pane(
    envelope: &InboxEnvelope,
    metadata: &std::fs::Metadata,
    unavailable: &mut Option<String>,
) -> Result<(String, String, usize), Consume> {
    if let Some(error) = unavailable.as_ref() {
        return Err(Consume::from(error.clone()));
    }
    // (Test seam: tmux "flickers" for this one call, with tmux's own wording, so the
    // classification is what decides, not the seam.)
    #[cfg(test)]
    let checked = if crash_at("tmux_unreachable") || crash_at("tmux_unreachable_unnumbered") {
        Err("tmux error: error connecting to /tmp/flicker (No such file or directory)".to_string())
    } else if crash_at("tmux_unknown") {
        // A failed spawn: tmux was never asked, so nothing is known (and, unlike a
        // connection error, it is not remembered for the pass).
        Err("Failed to run tmux: No such file or directory (os error 2)".to_string())
    } else {
        tmux::resolve_pane_checked(&envelope.pane_id)
    };
    #[cfg(not(test))]
    let checked = tmux::resolve_pane_checked(&envelope.pane_id);
    let checked = match checked {
        Ok(checked) => checked,
        Err(e) => {
            if tmux::classify(&e) == tmux::Fact::Unavailable {
                *unavailable = Some(e.clone());
            }
            return Err(Consume::from(e));
        }
    };
    #[cfg(test)]
    if let Some(hook) = AFTER_CHECKED.with(|h| h.borrow_mut().take()) {
        hook();
    }
    let current = &checked.server;
    match envelope.tmm_tmux.as_deref().and_then(tmux::Incarnation::parse) {
        Some(made) if made.socket != current.socket => {
            return Err(Consume::Foreign(format!(
                "it was written for the tmux server at {} (pid {}), this gateway talks to {} (pid {})",
                made.socket, made.pid, current.socket, current.pid
            )))
        }
        Some(made) if made != *current => {
            return Err(Consume::Drop(format!(
                "stale: it was written by tmux server pid {} started at {}; this one is pid {} started at {}: that server is gone, and its pane ids with it",
                made.pid, made.start, current.pid, current.start
            )))
        }
        Some(_) => {}
        None => legacy_verdict(metadata.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()), current.start)?,
    }
    match checked.pane {
        Some(pane) => Ok((pane.session, pane.window, pane.index)),
        None => Err(Consume::Drop(format!("the tmux server that answered (pid {}, started at {}) has no pane {}", current.pid, current.start, envelope.pane_id))),
    }
}

/// An envelope with no identity (a compatibility downgrade, not a proof): consumed only
/// when its file time is readable and not before this server started.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn legacy_verdict(written: Option<u64>, server_start: u64) -> Result<(), Consume> {
    match written {
        Some(written) if written < server_start => Err(Consume::Foreign(format!(
            "it names no tmux server and was written at {written}, before this one started at {server_start}: it cannot be this server's"
        ))),
        Some(_) => Ok(()),
        None => Err(Consume::Unavailable("its file time cannot be read, so it cannot be told from an older server's".to_string())),
    }
}

#[cfg(test)]
thread_local! {
    /// Test seam (board #425): runs once, right after an envelope's checked tmux response and
    /// before it is acted on — where a test replaces the tmux server to prove nothing carries
    /// over from one envelope's check to the next.
    static AFTER_CHECKED: std::cell::RefCell<Option<Box<dyn FnOnce()>>> = std::cell::RefCell::new(None);
    /// Test seam (board #422): runs once between an envelope's attribution and its facts' writes.
    static AFTER_ATTRIBUTED: std::cell::RefCell<Option<Box<dyn FnOnce()>>> = std::cell::RefCell::new(None);
    /// Test seam: the named point at which consumption "crashes" once.
    static CRASH: std::cell::RefCell<Option<&'static str>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
fn crash_at(point: &str) -> bool {
    CRASH.with(|c| {
        let hit = c.borrow().is_some_and(|p| p == point);
        if hit {
            *c.borrow_mut() = None;
        }
        hit
    })
}

/// Bridge to the project capturer, which asks by (session, window) because that
/// is the granularity of a project slot. Implemented here so `projects` never
/// names the notification types — it only knows its own trait.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
impl crate::projects::capture::AgentSessions for AgentNotificationHub {
    fn agent_session_for(&self, session: &str, window: &str, backend: &str) -> Option<String> {
        AgentNotificationHub::agent_session_for(self, session, window, backend)
    }
}

/// Inbox files in the order the hooks WROTE them.
///
/// `read_dir` yields filesystem order, which is arbitrary. That mattered: every
/// event is timestamped when it is CONSUMED, so consuming a turn's `stop` before
/// its tool calls stamped the agent's reply earlier than the work that produced
/// it, and the chat rendered the tool calls after the answer (owner report,
/// 2026-08-16). The helper names files `<epoch_secs>-<pid>.json`, so the leading
/// number is the ordering key, with the whole name as the tie-break.
fn inbox_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("json"))
        .collect();
    files.sort_by_key(|p| inbox_order(p));
    files
}

/// The consume order of one inbox file (board #404): the second it was
/// published, then the producer's own sequence (`<secs>-<seq>-<pid>`; an
/// envelope without one — every other backend, and any written by an older
/// helper — counts as 0), then the name, exactly as before. One rule for a
/// directory that mixes both shapes; a backend that names no sequence keeps
/// today's order (`inbox_is_consumed_in_the_order_the_hooks_wrote_it`).
fn inbox_order(path: &Path) -> (u64, u64, String) {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
    let stem = name.strip_suffix(".json").unwrap_or(&name);
    let parts: Vec<&str> = stem.split('-').collect();
    // `<secs>` or, since board #45, `<secs>.<nanos>`: the second orders; the
    // name (zero-padded nanoseconds) breaks a tie within it.
    let secs = parts.first().and_then(|s| s.split('.').next()).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    let seq = if parts.len() == 3 { parts[1].parse::<u64>().unwrap_or(0) } else { 0 };
    (secs, seq, name)
}

/// The production stamp at its own precision (board #88): `<secs>.<9
/// digits>` is nanoseconds, a bare `<secs>` (the helper's fallback for a
/// `date` without %N) whole seconds; anything else is none.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn produced_stamp(path: &Path) -> Option<crate::projects::delivery::Produced> {
    if let Some(ns) = produced_ns(path) {
        return Some(crate::projects::delivery::Produced::Nanos(ns));
    }
    let head = path.file_name()?.to_str()?.split('-').next()?;
    (!head.is_empty() && head.bytes().all(|b| b.is_ascii_digit())).then(|| head.parse().ok()).flatten().map(crate::projects::delivery::Produced::Seconds)
}


/// When the helper PUBLISHED an inbox file, in nanoseconds since the epoch
/// (board #45), from its name's `<secs>.<9 digits>`; `None` for the older
/// whole-second shape or anything else: an unknown production time.
fn produced_ns(path: &Path) -> Option<u128> {
    let name = path.file_name()?.to_str()?;
    let (secs, frac) = name.split('-').next()?.split_once('.')?;
    if frac.len() != 9 || !frac.bytes().all(|b| b.is_ascii_digit()) || secs.is_empty() || !secs.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(secs.parse::<u128>().ok()? * 1_000_000_000 + frac.parse::<u128>().ok()?)
}

/// PreToolUse/PostToolUse across backends → `(tool name, detail)`
/// (`("Edit", "src/lib.rs")`), or None when this is a lifecycle notification.
/// The two parts stay SEPARATE all the way to the client: the tool name is the
/// scannable part of a step row, so it is rendered differently from its
/// argument, and joining them here would force the client to re-split a string
/// on a space that a Windows path or a shell command can contain.
fn tool_event_parts(envelope: &InboxEnvelope) -> Option<(String, String)> {
    let payload = envelope.payload.as_object()?;
    // kiro/claude/codex spell the key snake_case; grok camelCase with
    // snake_case VALUES ("pre_tool_use") — measured on grok 1.0.5.
    let event = payload
        .get("hook_event_name")
        .or_else(|| payload.get("hookEventName"))
        .and_then(Value::as_str)?;
    if !matches!(
        event,
        "PreToolUse" | "PostToolUse" | "preToolUse" | "postToolUse" | "pre_tool_use" | "post_tool_use"
    ) {
        return None;
    }
    let tool = payload
        .get("tool_name")
        .or_else(|| payload.get("toolName"))
        .or_else(|| payload.get("tool"))
        .and_then(Value::as_str)
        .unwrap_or("tool");
    // Best-effort one-arg detail: the file for edits, the command for shells.
    let detail = payload
        .get("tool_input")
        .or_else(|| payload.get("toolInput"))
        .and_then(Value::as_object)
        .and_then(|i| {
            i.get("file_path")
                .or_else(|| i.get("path"))
                .or_else(|| i.get("command"))
                .and_then(Value::as_str)
        })
        .unwrap_or("");
    Some((tool.to_string(), truncate(detail, MAX_TOOL_DETAIL_CHARS)))
}

/// The call a tool event names (board #87): its `tool_use_id` (claude's
/// hooks; dsh's bridge sends its `toolCallId` under that name) and whether
/// it is the Post half. `None` when it names none: the line rules apply.
fn tool_call_of(envelope: &InboxEnvelope) -> Option<(String, bool)> {
    let payload = envelope.payload.as_object()?;
    let event = payload.get("hook_event_name").or_else(|| payload.get("hookEventName")).and_then(Value::as_str)?;
    let id = payload.get("tool_use_id").or_else(|| payload.get("toolUseId")).and_then(Value::as_str).filter(|id| !id.is_empty())?;
    Some((id.to_string(), matches!(event, "PostToolUse" | "postToolUse" | "post_tool_use")))
}

struct Normalized {
    kind: String,
    agent_session_id: Option<String>,
    /// The full reply text from a stop event, before any truncation. `None`
    /// for non-stop events. Used by the auto-post path, which applies the
    /// `stored_reply` bound instead of the notification summary cap.
    full_reply: Option<String>,
    /// How a completion ended (board #355): its whole reply was the CLI's own
    /// placeholder (`Empty`), real text (`Said`), or nothing usable (`Unknown`:
    /// no body, blank, session file unreadable). Read by the desktop consumer
    /// only; the phone never consumes the inbox.
    #[cfg_attr(any(target_os = "android", target_os = "ios"), allow(dead_code))]
    quality: crate::backends::EndQuality,
    /// A failed end only a person can clear (board #39): the provider's
    /// error text, redacted and bounded (`Backend::provider_failure`).
    /// `None` for every other event and for an ordinary failure.
    provider_error: Option<String>,
}

/// The poster the hub was given, for a turn end recorded OUTSIDE the hook
/// consumer (board #39 slice 2: the capture tick's missed end of a codex
/// turn its provider refused). The same poster, never a second one.
static NOTICE_POSTER: Mutex<Option<Arc<dyn RoomPoster>>> = Mutex::new(None);

/// Who the open turn's notice goes to: its requesters (the reply edge's
/// members, from the turn log) and the human. Read BEFORE the end closes
/// the edge.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn provider_notice_targets(session: &str, window: &str) -> Vec<String> {
    let mut targets = recovered_targets(session, window);
    targets.retain(|t| t != window);
    with_human(targets)
}

/// The ONE provider-failure notice (board #39) for an end the hooks missed,
/// through the hub's own poster, in the words the hook path posts. Managed
/// windows only. Returns whether the room row was written.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn post_provider_notice(session: &str, window: &str, text: &str, targets: &[String]) -> bool {
    if crate::projects::managed_home(session, window).is_none() {
        return false;
    }
    let Some(poster) = NOTICE_POSTER.lock().unwrap().clone() else { return false };
    match poster.post_final(session, window, None, &provider_notice_body(text), targets) {
        Ok(()) => true,
        Err(e) => {
            eprintln!("⚠  the provider-failure notice of {session}:{window} was not recorded in the room: {e}");
            false
        }
    }
}

/// The notice's words, one definition for both producers.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn provider_notice_body(text: &str) -> String {
    format!("[tmm] stopped on a provider error a person must clear: {text}")
}

/// The reply edge plus the human, once (board #39): a provider failure's
/// notice is for the person who must clear it, whoever asked.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn with_human(mut to: Vec<String>) -> Vec<String> {
    if !to.iter().any(|t| t == crate::address::HUMAN) {
        to.push(crate::address::HUMAN.to_string());
    }
    to
}

/// `normalize_in` without a managed home — the shape every test and the
/// mobile path use; a backend that needs its home gets no fallback reply.
#[cfg(test)]
fn normalize(envelope: &InboxEnvelope) -> Result<Normalized, String> {
    normalize_in(envelope, None)
}

fn normalize_in(envelope: &InboxEnvelope, home: Option<&Path>) -> Result<Normalized, String> {
    let payload = envelope
        .payload
        .as_object()
        .ok_or("payload must be an object")?;
    // The kind decision is the backend's own dialect — each arm lives on the
    // backend's file (board #129); an unknown backend is rejected at the door
    // exactly as the old inline match did.
    let backend = crate::backends::Backend::parse(&envelope.backend)
        .ok_or_else(|| String::from("unsupported backend"))?;
    let kind = backend.normalize_kind(payload)?;
    // The raw reply text for the auto-post path (bounded by `stored_reply`
    // at the call site). A completion without text asks the backend for its
    // other source (kiro --v3 reads the session file, board #207).
    let raw_reply = string_field(payload, replay::INLINE_REPLY);
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let raw_reply = if kind == "completed" && raw_reply.is_none() { backend.reply_fallback(payload, home) } else { raw_reply };
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let _ = home;
    // Preserve the untruncated text for the auto-post path only when this is
    // a stop/completion event — other events have no reply body worth posting.
    let full_reply = if kind == "completed" { raw_reply } else { None };
    let quality = if kind == "completed" {
        backend.reply_quality(full_reply.as_deref())
    } else {
        crate::backends::EndQuality::Unknown
    };
    let provider_error = if kind == "failed" { backend.provider_failure(payload) } else { None };
    Ok(Normalized {
        kind: kind.into(),
        agent_session_id: string_field(payload, &["session_id", "sessionId"]),
        full_reply,
        quality,
        provider_error,
    })
}

/// Claude Code's idle reminder (`Notification` / `idle_prompt`): fires ~60 s
/// after a turn ended with nobody typing. Not an ask — see `consume_file`.
fn is_idle_nudge(envelope: &InboxEnvelope) -> bool {
    crate::backends::Backend::parse(&envelope.backend)
        .is_some_and(|b| b.is_idle_nudge(&envelope.payload))
}

/// Returns true when the envelope carries a `userPromptSubmit` event (kiro),
/// which marks the beginning of a new user turn. Used to reset the
/// `sent_this_turn` flag so the next stop can auto-post.
fn is_user_prompt_submit(envelope: &InboxEnvelope) -> bool {
    crate::backends::Backend::parse(&envelope.backend)
        .is_some_and(|b| b.is_user_prompt_submit(&envelope.payload))
}

/// The submitted prompt of a turn-start payload. Two shapes exist: a plain
/// string (kiro, claude, codex, grok, omp) and an array of content parts
/// (kimi 2.0.2: `[{type:"text",text}]`, the message shape its wire uses too).
/// Both are the same fact, so one reader; a payload with neither is `None`.
pub(crate) fn prompt_text(payload: &Value) -> Option<String> {
    let prompt = payload.get("prompt")?;
    match prompt {
        Value::String(s) => Some(s.clone()),
        Value::Array(_) => Some(content_text(prompt)).filter(|s| !s.is_empty()),
        _ => None,
    }
}

/// The text of a message `content`: a string as is, an array of parts as its
/// `text` parts joined by newlines (think/image parts contribute nothing).
pub(crate) fn content_text(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter(|p| p.get("type").and_then(Value::as_str).is_none_or(|t| t == "text"))
            .filter_map(|p| p.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

pub(crate) fn string_field(
    map: &serde_json::Map<String, Value>,
    keys: &[&str],
) -> Option<String> {
    keys.iter().find_map(|key| {
        map.get(*key)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    })
}

/// Is this window's turn open (`telemetry::turn_busy`, the one turn rule)?
/// Mobile has no telemetry store: every input opens a fresh edge there.
fn turn_is_open(session: &str, window: &str) -> bool {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        crate::projects::telemetry::turn_busy(session, window)
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = (session, window);
        false
    }
}

/// The window's turn epoch (`telemetry::turn_epoch`); 0 on mobile.
fn turn_epoch(session: &str, window: &str) -> u64 {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        crate::projects::telemetry::turn_epoch(session, window)
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = (session, window);
        0
    }
}

/// The turn's recorded inputs since its last end (see
/// `telemetry::for_each_turn_input`). Desktop-gated like every
/// `crate::projects` reader: mobile has no telemetry store, so every input
/// opens a fresh edge and a missing edge is empty — the same fail-soft
/// answer a missing turn gives on desktop.
fn turn_inputs(session: &str, window: &str, limit: Option<usize>, visit: impl FnMut(&[String])) -> usize {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        crate::projects::telemetry::for_each_turn_input(session, window, limit, visit)
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = (session, window, limit, visit);
        0
    }
}

/// The reply edge rebuilt from the log: every addressed sender of every
/// input of the open turn, once, in order. Memory is the distinct senders,
/// never the turn's inputs.
fn recovered_targets(session: &str, window: &str) -> Vec<String> {
    let mut targets = Vec::new();
    turn_inputs(session, window, None, |senders| join_targets(&mut targets, senders.to_vec()));
    targets
}

/// The most distinct requesters one turn's reply edge holds. Memory is
/// bounded by PEOPLE, never by inputs (orchestrator, #256 review: cap the
/// deduplicated requesters, not the prompts). A turn keeps its EARLIEST
/// requesters when it hits the cap, so the one who opened it is never the
/// one dropped; a project runs at most `config::agent_cap()` agents (16 by
/// default, 64 at most, board #178), so real turns sit below it.
const MAX_REPLY_TARGETS: usize = 32;

fn join_targets(targets: &mut Vec<String>, more: Vec<String>) {
    for sender in more {
        if targets.len() >= MAX_REPLY_TARGETS {
            return;
        }
        if !targets.contains(&sender) {
            targets.push(sender);
        }
    }
}

/// Senders of stamped chat requests in a submitted prompt, as PHYSICAL
/// agents: the one parser and the one resolution (`telemetry::requesters_in`,
/// board #20), shared with the activity log's stored column. A typed line
/// shows its sender's label, and the reply is typed to the physical window.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn reply_targets(session: &str, prompt: &str) -> Vec<String> {
    crate::projects::telemetry::requesters_in(session, prompt)
}

/// A final reply as the room stores it: whole, or, past the one bound, cut
/// on a char boundary with the cut SAID in words, never a bare `…`.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn stored_reply(reply: &str) -> String {
    // Idempotent (#193 ruling 193-6): a text this already bounded (a replay's kept body) is stored as it is.
    let bounded = reply.strip_suffix(&format!("\n\n[reply cut at {} KiB]", MAX_STORED_REPLY_BYTES / 1024)).is_some_and(|cut| cut.len() <= MAX_STORED_REPLY_BYTES);
    if reply.len() <= MAX_STORED_REPLY_BYTES || bounded {
        return reply.to_string();
    }
    let mut at = MAX_STORED_REPLY_BYTES;
    while !reply.is_char_boundary(at) {
        at -= 1;
    }
    format!("{}\n\n[reply cut at {} KiB]", &reply[..at], MAX_STORED_REPLY_BYTES / 1024)
}

fn truncate(input: &str, max: usize) -> String {
    let mut out: String = input.chars().take(max).collect();
    if input.chars().count() > max {
        out.push('…');
    }
    out
}

fn window_key(session: &str, window: &str) -> String {
    format!("{session}:{window}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Board #275: an agent is never its own reply target. A self-wake's
    /// prompt names the agent as its sender; replying would type the answer
    /// back into the same pane, a loop. Control: the same prompt from a
    /// teammate still returns the reply to it.
    #[test]
    fn an_agent_is_never_its_own_reply_target() {
        crate::projects::tests::use_test_store();
        let session = format!("tmm-self-reply-{}", uuid::Uuid::new_v4());
        let own = "[tmm chat 2026-09-29 08:50] dev: [wake] @dev check the build";
        let (hub, root) = AgentNotificationHub::scratch_with_turn(&session, "dev", own);
        assert!(hub.take_reply_targets(&session, "dev").is_empty(), "no edge back into itself");
        let _ = std::fs::remove_dir_all(root);
        let mixed = format!("{own}\n\n[tmm chat 2026-09-29 08:51] lead: @dev and then this");
        let (hub, root) = AgentNotificationHub::scratch_with_turn(&session, "dev", &mixed);
        assert_eq!(hub.take_reply_targets(&session, "dev"), vec!["lead".to_string()], "a teammate in the same turn still gets it");
        let _ = std::fs::remove_dir_all(root);
    }

    /// Board #362 c, condition c: a turn end the hooks missed (recorded from
    /// the screen) closes the requester's reply edge and returns NOTHING to
    /// it: no reply is posted, and the edge of the next turn starts after it,
    /// so a later real end cannot deliver the stale request's answer twice.
    #[test]
    fn a_missed_end_closes_the_reply_edge_with_no_reply() {
        crate::projects::tests::use_test_store();
        let session = format!("tmm-missed-edge-{}", uuid::Uuid::new_v4());
        let ask = "[tmm chat 2026-10-15 12:32] maker: @critic G3 review";
        crate::projects::telemetry::record_prompt(&session, "critic", ask);
        let (hub, root) = AgentNotificationHub::scratch_with_turn(&session, "critic", ask);
        use crate::projects::telemetry as tm;
        assert_eq!(tm::record_missed_end(&session, "critic", "auth_expired", tm::Identity::Paint("auth_expired|x"), tm::turn_version(&session, "critic")), tm::Missed::Ended);
        assert!(hub.take_reply_targets(&session, "critic").is_empty(), "the edge closed at the missed end");
        let posted: Vec<_> = tm::recent_events(&session, 0).into_iter().filter(|e| e.kind == "msg" || e.text.contains("[reply]")).collect();
        assert!(posted.is_empty(), "nothing was returned as the agent's answer: {posted:?}");
        let _ = std::fs::remove_dir_all(root);
        // Review P1-A: a paint read BEFORE a newer request's prompt is stale.
        // That request's edge, and its turn, are not touched by it.
        let session = format!("tmm-missed-stale-{}", uuid::Uuid::new_v4());
        tm::record_prompt(&session, "critic", ask);
        let seen = tm::turn_version(&session, "critic");
        let next = "[tmm chat 2026-10-15 23:10] human: @critic mwinit done, carry on";
        tm::record_prompt(&session, "critic", next);
        let (hub, root) = AgentNotificationHub::scratch_with_turn(&session, "critic", next);
        assert_eq!(tm::record_missed_end(&session, "critic", "auth_expired", tm::Identity::Paint("auth_expired|x"), seen), tm::Missed::Stale);
        assert_eq!(tm::derive(&session, "critic", 0).state, "running", "the newer turn is still open");
        assert_eq!(hub.take_reply_targets(&session, "critic"), vec!["maker".to_string(), "human".to_string()],
            "the open turn's edge is intact: both requests it carries, none closed by the stale paint");
        let _ = std::fs::remove_dir_all(root);
    }

    /// A legacy build's unread.json is REMOVED at load (the retired unread
    /// inbox must not leave stale reply summaries on disk for ever), and the
    /// hub stays functional: the inbox dir exists for the helper to write into.
    #[test]
    fn load_removes_the_legacy_unread_file_and_keeps_the_inbox() {
        let root = crate::config::test_scratch("tmm-legacy-unread");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("unread.json"), r#"[{"summary":"stale"}]"#).unwrap();
        let hub = AgentNotificationHub::load_at(root.clone());
        assert!(!root.join("unread.json").exists(), "legacy file removed at load");
        assert!(root.join("inbox").is_dir(), "the hook inbox is still provisioned");
        // The surviving surfaces still answer.
        assert!(hub.agent_session_for("none", "w0", "kiro").is_none());
        let _ = std::fs::remove_dir_all(root);
    }

    /// Consume order IS render order, because an event is stamped when it is
    /// consumed. Filesystem order is arbitrary, so the listing sorts by the
    /// epoch prefix the helper writes.
    #[test]
    fn inbox_is_consumed_in_the_order_the_hooks_wrote_it() {
        let dir = crate::config::test_scratch("tmm-inbox-order");
        std::fs::create_dir_all(&dir).unwrap();
        // Written out of order on purpose, including a second-boundary pair.
        for name in ["1755300010-42.json", "1755300002-7.json", "1755300002-3.json", "notes.txt"] {
            std::fs::write(dir.join(name), "{}").unwrap();
        }
        let got: Vec<String> = inbox_files(&dir)
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().to_string())
            .collect();
        assert_eq!(
            got,
            vec!["1755300002-3.json", "1755300002-7.json", "1755300010-42.json"],
            "oldest first, non-json ignored"
        );
        assert!(inbox_files(&dir.join("missing")).is_empty(), "no inbox yet is not an error");
        // Board #45: the nanosecond name orders within its second, and is the
        // production time; the old whole-second name is an unknown one.
        let ns = crate::config::test_scratch("tmm-inbox-ns");
        std::fs::create_dir_all(&ns).unwrap();
        for name in ["1755300002.500000000-3.json", "1755300002.100000000-9.json", "1755300001-4.json"] {
            std::fs::write(ns.join(name), "{}").unwrap();
        }
        let order: Vec<String> = inbox_files(&ns).iter().map(|p| p.file_name().unwrap().to_string_lossy().to_string()).collect();
        assert_eq!(order, ["1755300001-4.json", "1755300002.100000000-9.json", "1755300002.500000000-3.json"]);
        assert_eq!(produced_ns(std::path::Path::new("1755300002.100000000-9.json")), Some(1_755_300_002_100_000_000));
        assert_eq!(produced_ns(std::path::Path::new("1755300002.100000000-00000000000000000004-9.json")), Some(1_755_300_002_100_000_000), "with a hook sequence");
        assert_eq!(produced_ns(std::path::Path::new("1755300001-4.json")), None, "old format: unknown");
        assert_eq!(produced_ns(std::path::Path::new("1755300001.N-4.json")), None, "a date without %N: unknown");
        // Board #88: the stamp at the precision the helper gave, whole seconds included
        // (the helper's fallback for a `date` without %N, macOS's stock date).
        use crate::projects::delivery::Produced;
        assert_eq!(produced_stamp(std::path::Path::new("1755300002.100000000-9.json")), Some(Produced::Nanos(1_755_300_002_100_000_000)));
        assert_eq!(produced_stamp(std::path::Path::new("1755300001-4.json")), Some(Produced::Seconds(1_755_300_001)), "whole seconds");
        assert_eq!(produced_stamp(std::path::Path::new("1755300001-00000000000000000004-9.json")), Some(Produced::Seconds(1_755_300_001)), "whole seconds with a hook sequence");
        assert_eq!(produced_stamp(std::path::Path::new("1755300001.N-4.json")), None, "no parseable stamp");
        assert_eq!(produced_stamp(std::path::Path::new("x-4.json")), None);
        let _ = std::fs::remove_dir_all(&ns);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn normalizes_backend_events() {
        let envelope = |backend: &str, payload: Value| InboxEnvelope {
            backend: backend.into(),
            pane_id: "%1".into(),
            payload,
            tmm_tmux: None,
            launch: None, settings_rev: None,
            resolved: None,
            restore: None,
            produced: None, path: None,
            stamp: None,
        };
        assert_eq!(
            normalize(&envelope(
                "claude",
                json!({"hook_event_name":"Notification","notification_type":"permission_prompt"})
            ))
            .unwrap()
            .kind,
            "permission_required"
        );
        // board #75: a real question is an ask; the 60 s idle reminder is not
        // an event at all (consume_file drops it before normalize).
        assert_eq!(
            normalize(&envelope(
                "claude",
                json!({"hook_event_name":"Notification","notification_type":"agent_needs_input"})
            ))
            .unwrap()
            .kind,
            "input_required"
        );
        let nudge = envelope(
            "claude",
            json!({"hook_event_name":"Notification","notification_type":"idle_prompt"}),
        );
        assert!(is_idle_nudge(&nudge));
        assert!(normalize(&nudge).is_err(), "no ask kind is ever derived from the idle nudge");
        assert!(!is_idle_nudge(&envelope("claude", json!({"hook_event_name":"Notification","notification_type":"permission_prompt"}))));
        assert_eq!(
            normalize(&envelope("codex", json!({"hook_event_name":"Stop"})))
                .unwrap()
                .kind,
            "completed"
        );
        assert_eq!(
            normalize(&envelope("kiro", json!({"hook_event_name":"stop"})))
                .unwrap()
                .kind,
            "completed"
        );
        // A kiro completion whose WHOLE reply is the CLI's own placeholder (board
        // #355) said nothing: `empty`. The same words from another backend, or
        // inside a real reply, are not the CLI talking.
        let placeholder = "(No assistant response was recorded for the preceding turn. This placeholder was inserted automatically to preserve message alternation — it is not a reply the assistant produced.)";
        use crate::backends::EndQuality as Q;
        let stop = |backend: &str, text: &str| {
            let event = if backend == "claude" { "Stop" } else { "stop" };
            normalize(&envelope(backend, json!({"hook_event_name":event,"assistant_response":text}))).unwrap()
        };
        assert_eq!(stop("kiro", placeholder).quality, Q::Empty, "the CLI's stand-in is an empty turn");
        assert_eq!(stop("kiro", &format!("  {placeholder}")).quality, Q::Empty);
        assert_eq!(stop("kiro", "Done: the gate is green.").quality, Q::Said);
        assert_eq!(stop("kiro", &format!("I saw this line in the log: {placeholder}")).quality, Q::Said, "a real reply that quotes it is a reply");
        assert_eq!(stop("kiro", &format!("{placeholder} Then the result: green.")).quality, Q::Said, "the placeholder followed by real text is a reply");
        assert_eq!(stop("kiro", "(No assistant response was recorded for the preceding turn").quality, Q::Said, "half the sentence is not the CLI's text");
        assert_eq!(stop("claude", placeholder).quality, Q::Said, "only kiro-cli writes it");
        assert_eq!(normalize(&envelope("kiro", json!({"hook_event_name":"stop"}))).unwrap().quality, Q::Unknown, "no reply at all is neither the placeholder nor speech");
        assert_eq!(stop("kiro", "  \n ").quality, Q::Unknown, "a blank reply is not speech either");
        // grok (1.0.5, payloads measured live): camelCase keys, snake_case
        // event values. A turn's true end is stop + reason end_turn, and it
        // carries the reply in lastAssistantMessage.
        let done = normalize(&envelope(
            "grok",
            json!({"hookEventName":"stop","reason":"end_turn","lastAssistantMessage":"OK","sessionId":"01a0-abc"}),
        ))
        .unwrap();
        assert_eq!(done.kind, "completed");
        assert_eq!(done.full_reply.as_deref(), Some("OK"));
        assert_eq!(done.agent_session_id.as_deref(), Some("01a0-abc"));
        // The session-teardown stop ("shutdown"/"channel_closed") fires too and
        // must NOT read as a completion — it would double-post every reply.
        assert!(normalize(&envelope("grok", json!({"hookEventName":"stop","reason":"shutdown"}))).is_err());
        assert_eq!(
            normalize(&envelope("grok", json!({"hookEventName":"stop_failure","error":"rate_limit"})))
                .unwrap()
                .kind,
            "failed"
        );
        // The turn-start reset + tool telemetry recognize grok's spellings.
        assert!(is_user_prompt_submit(&envelope(
            "grok",
            json!({"hookEventName":"user_prompt_submit","prompt":"<user_query>\nhi\n</user_query>"})
        )));
        let (tool, detail) = tool_event_parts(&envelope(
            "grok",
            json!({"hookEventName":"pre_tool_use","toolName":"run_terminal_command","toolInput":{"command":"npm test"}}),
        ))
        .unwrap();
        assert_eq!((tool.as_str(), detail.as_str()), ("run_terminal_command", "npm test"));
    }

    /// claude and codex spell the turn start snake-key/Pascal-value
    /// ("hook_event_name":"UserPromptSubmit"). Codex measured on codex-cli
    /// 0.148.0 (payload carries prompt + session_id, arrives on hook stdin);
    /// claude's documented schema is the same family. Without these arms the
    /// dedup flag never reset for their windows — the first `tmm send`
    /// suppressed every later auto-post, and delivered lines were never acked.
    #[test]
    fn claude_and_codex_turn_starts_are_recognized() {
        let envelope = |backend: &str, payload: Value| InboxEnvelope {
            backend: backend.into(),
            pane_id: "%1".into(),
            payload,
            tmm_tmux: None,
            launch: None, settings_rev: None,
            resolved: None,
            restore: None,
            produced: None, path: None,
            stamp: None,
        };
        for backend in ["claude", "codex"] {
            assert!(
                is_user_prompt_submit(&envelope(
                    backend,
                    json!({"hook_event_name":"UserPromptSubmit","prompt":"hi","session_id":"01a0-abc"})
                )),
                "{backend} turn start must be recognized"
            );
            // Tool events keep routing to telemetry, never to the reset path.
            assert!(!is_user_prompt_submit(&envelope(
                backend,
                json!({"hook_event_name":"PreToolUse","tool_name":"Read"})
            )));
        }
    }

    /// omp payloads come from our OWN telemetry extension
    /// (backends::omp::omp_telemetry_extension), which speaks claude's dialect by
    /// construction: UserPromptSubmit resets the turn flag, Stop is the
    /// completion carrying the reply and the session id.
    #[test]
    fn omp_events_ride_the_claude_dialect() {
        let envelope = |payload: Value| InboxEnvelope {
            backend: "omp".into(),
            pane_id: "%1".into(),
            payload,
            tmm_tmux: None,
            launch: None, settings_rev: None,
            resolved: None,
            restore: None,
            produced: None, path: None,
            stamp: None,
        };
        assert!(is_user_prompt_submit(&envelope(
            json!({"hook_event_name":"UserPromptSubmit","prompt":"hi","session_id":"0199-abc"})
        )));
        let n = normalize(&envelope(
            json!({"hook_event_name":"Stop","last_assistant_message":"done and verified","session_id":"0199-abc"}),
        ))
        .unwrap();
        assert_eq!(n.kind, "completed");
        assert_eq!(n.full_reply.as_deref(), Some("done and verified"));
        assert_eq!(n.agent_session_id.as_deref(), Some("0199-abc"));
        // Tool events route to telemetry, and unknown events are errors.
        let (tool, detail) = tool_event_parts(&envelope(
            json!({"hook_event_name":"PreToolUse","tool_name":"bash","tool_input":{"command":"npm test"}}),
        ))
        .unwrap();
        assert_eq!((tool.as_str(), detail.as_str()), ("bash", "npm test"));
        assert!(normalize(&envelope(json!({"hook_event_name":"SessionStart"}))).is_err());
    }

    /// Board #87: a tool event that names its call carries the id and its
    /// half to `record_tool_call`: dsh's bridge sends `tool_use_id` (its
    /// `toolCallId`), claude's own hooks spell it the same; an event with no
    /// id, or an empty one, names no call.
    #[test]
    fn a_tool_event_names_its_call_by_tool_use_id() {
        let envelope = |backend: &str, payload: Value| InboxEnvelope {
            backend: backend.into(), pane_id: "%1".into(), payload, tmm_tmux: None, launch: None, settings_rev: None, resolved: None, restore: None, produced: None, path: None, stamp: None,
        };
        let pre = envelope("dsh", json!({"hook_event_name":"PreToolUse","tool_name":"bash","tool_input":{"command":"ls"},"tool_use_id":"call_1"}));
        let post = envelope("dsh", json!({"hook_event_name":"PostToolUse","tool_name":"bash","tool_input":{"command":"ls"},"tool_use_id":"call_1"}));
        let claude = envelope("claude", json!({"hook_event_name":"PostToolUse","tool_name":"Bash","tool_input":{"command":"ls"},"tool_use_id":"toolu_01A","tool_response":{}}));
        assert_eq!(tool_call_of(&pre), Some(("call_1".to_string(), false)));
        assert_eq!(tool_call_of(&post), Some(("call_1".to_string(), true)));
        assert_eq!(tool_call_of(&claude), Some(("toolu_01A".to_string(), true)));
        assert_eq!(tool_call_of(&envelope("pi", json!({"hook_event_name":"PostToolUse","tool_name":"bash"}))), None);
        assert_eq!(tool_call_of(&envelope("dsh", json!({"hook_event_name":"PostToolUse","tool_name":"bash","tool_use_id":""}))), None);
    }

    /// Board #440: a hook's envelope never touches the network, so no auth
    /// refusal or lockout can drop a turn fact. The helper is a shell script
    /// that writes the inbox and nothing else: it names no network tool, no
    /// URL, no `tmm`, no `/dev/tcp`. Its one external call is `tmux` (the
    /// server's start time, over the pane's own socket).
    #[cfg(unix)]
    #[test]
    fn the_hook_helper_never_opens_a_network_connection() {
        let root = crate::config::test_scratch("tmm-agent-helper-net");
        let hub = AgentNotificationHub::load_at(root.clone());
        hub.write_helper().unwrap();
        let script = std::fs::read_to_string(hub.helper_path()).unwrap();
        for word in ["curl", "wget", "nc ", "ncat", "socat", "/dev/tcp", "/dev/udp", "ws://", "wss://", "http://", "https://", "tmm ", "ssh ", "python", "perl"] {
            assert!(!script.contains(word), "the helper names {word:?}");
        }
        let commands: Vec<&str> = script.lines().map(str::trim).filter(|l| l.starts_with("( exec ")).collect();
        assert_eq!(commands, vec![r#"( exec tmux -S "$sock" display-message -p '#{start_time}' </dev/null >"$probe" 2>/dev/null ) &"#], "its one external program is tmux");
        assert!(script.contains(r#"mv "$tmp" "$inbox/$name.json""#), "and it publishes by renaming into the inbox");
        let _ = std::fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[test]
    fn helper_is_tmux_scoped_and_best_effort_without_server() {
        use std::io::Write;
        use std::process::{Command, Stdio};

        let root = crate::config::test_scratch("tmm-agent-helper");
        let hub = AgentNotificationHub::load_at(root.clone());
        hub.write_helper().unwrap();
        let helper = hub.helper_path();

        let run = |pane: Option<&str>| {
            let mut command = Command::new(&helper);
            command
                .arg("codex")
                .env_remove("TMUX_PANE")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            if let Some(pane) = pane {
                command.env("TMUX_PANE", pane);
            }
            let mut child = command.spawn().unwrap();
            let write = child
                .stdin
                .take()
                .unwrap()
                .write_all(br#"{"hook_event_name":"Stop"}"#);
            // With no TMUX_PANE the helper is REQUIRED to exit immediately,
            // before reading stdin. It may therefore close the pipe before
            // this parent write wins the race; BrokenPipe is the expected
            // shape of that successful early exit. With a pane, the payload
            // is load-bearing and must be accepted.
            if pane.is_some() {
                write.unwrap();
            }
            child.wait_with_output().unwrap()
        };

        let outside_tmux = run(None);
        assert!(outside_tmux.status.success());
        assert!(std::fs::read_dir(root.join("inbox"))
            .unwrap()
            .next()
            .is_none());

        // No server or inbox consumer is running for this isolated root. Keep
        // stdin open after one JSON line to model CLIs that wait for the hook
        // before closing their pipe; the helper must still exit promptly.
        let mut command = Command::new(&helper);
        command
            .arg("codex")
            .env("TMUX_PANE", "%42")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn().unwrap();
        let mut stdin = child.stdin.take().unwrap();
        stdin
            .write_all(b"{\"hook_event_name\":\"Stop\"}\n")
            .unwrap();
        let mut status = None;
        crate::test_wait::until("the helper exits without waiting for stdin EOF", std::time::Duration::from_secs(1), || { status = child.try_wait().unwrap(); status.is_some() });
        let status = status.unwrap();
        assert!(status.success());
        drop(stdin);

        let event = std::fs::read_dir(root.join("inbox"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let envelope: InboxEnvelope =
            serde_json::from_slice(&std::fs::read(event).unwrap()).unwrap();
        assert_eq!(envelope.backend, "codex");
        assert_eq!(envelope.pane_id, "%42");

        // Even a local delivery failure must never surface as an Agent hook
        // failure; notifications are advisory.
        std::fs::remove_dir_all(root.join("inbox")).unwrap();
        std::fs::write(root.join("inbox"), "not a directory").unwrap();
        let unavailable_inbox = run(Some("%42"));
        assert!(unavailable_inbox.status.success());
        assert!(unavailable_inbox.stderr.is_empty());

        let _ = std::fs::remove_dir_all(root);
    }

    /// End-to-end over the real inbox and a real tmux pane: a
    /// `userPromptSubmit` envelope must land in telemetry as the input half of
    /// the transcript AND acknowledge a line we typed. The payload shape here
    /// is the one measured from kiro-cli 2.16.2 — `{hook_event_name, cwd,
    /// prompt}` — so the field name this depends on is pinned by a test rather
    /// than by a comment.
    #[test]
    fn a_prompt_envelope_becomes_input_telemetry_and_a_delivery_receipt() {
        let session = format!("tmm-prompt-{}", std::process::id());
        let created = std::process::Command::new("tmux")
            .args(["new-session", "-d", "-s", &session, "sleep 30"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !created {
            eprintln!("no tmux server — skipping");
            return;
        }
        let panes = crate::tmux::list_panes(&session).unwrap_or_default();
        let pane = panes.first().expect("the new session has a pane").clone();
        // resolve_pane_id wants tmux's own `%N` id, which TmuxPane doesn't carry.
        let pane_id = String::from_utf8(
            std::process::Command::new("tmux")
                .args(["display-message", "-p", "-t", &session, "#{pane_id}"])
                .output()
                .unwrap()
                .stdout,
        )
        .unwrap()
        .trim()
        .to_string();

        let root = crate::config::test_scratch("tmm-prompt-hub");
        let hub = AgentNotificationHub::load_at(root.clone());
        // What deliver_mentions types into the pane.
        let line = "[tmm chat] human: @dev ship it";
        crate::projects::telemetry::record_delivery(&session, &pane.window_name, line, "");

        std::fs::create_dir_all(root.join("inbox")).unwrap();
        let envelope = json!({
            "backend": "kiro",
            "pane_id": pane_id,
            "payload": {
                "hook_event_name": "userPromptSubmit",
                "cwd": "/tmp",
                "prompt": line,
            }
        });
        std::fs::write(
            root.join("inbox").join("1-prompt.json"),
            serde_json::to_vec(&envelope).unwrap(),
        )
        .unwrap();
        hub.consume_inbox();

        let events = crate::projects::telemetry::recent_events(&session, 0);
        let prompt = events.iter().find(|e| e.kind == "prompt").expect("prompt recorded");
        assert_eq!(prompt.text, line, "the input half of the transcript");
        assert_eq!(prompt.via, "app", "and the receipt for the line we typed");
        // A consumed envelope is removed.
        assert!(!root.join("inbox").join("1-prompt.json").exists(), "envelope consumed");

        let _ = std::process::Command::new("tmux").args(["kill-session", "-t", &session]).status();
        let _ = std::fs::remove_dir_all(root);
    }

    /// A codex SUB-AGENT's brief is the agent's own work, not keyboard input
    /// (board #169; owner 2026-09-11: the feed showed codex INPUT rows nobody
    /// typed — the parent's briefs to its children). Measured on codex-cli
    /// 0.153.4: the child's `UserPromptSubmit` carries `agent_id`/`agent_type`
    /// and the PARENT's `session_id`. Such an event must (1) not open a turn —
    /// the reply edge the requester's delivery set stays, so the parent's final
    /// reply still reaches its sender; (2) not become the window's prompt;
    /// (3) land in the tool lane as a `Subagent` step carrying the brief.
    #[test]
    fn a_subagent_brief_is_a_tool_row_and_leaves_the_turn_alone() {
        let session = format!("tmm-subagent-{}", std::process::id());
        let created = std::process::Command::new("tmux")
            .args(["new-session", "-d", "-s", &session, "sleep 30"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !created {
            eprintln!("no tmux server — skipping");
            return;
        }
        let panes = crate::tmux::list_panes(&session).unwrap_or_default();
        let pane = panes.first().expect("the new session has a pane").clone();
        let pane_id = String::from_utf8(
            std::process::Command::new("tmux")
                .args(["display-message", "-p", "-t", &session, "#{pane_id}"])
                .output()
                .unwrap()
                .stdout,
        )
        .unwrap()
        .trim()
        .to_string();
        let root = crate::config::test_scratch("tmm-subagent-hub");
        let hub = AgentNotificationHub::load_at(root.clone());
        std::fs::create_dir_all(root.join("inbox")).unwrap();
        let write = |name: &str, payload: Value| {
            let envelope = json!({ "backend": "codex", "pane_id": pane_id, "payload": payload });
            std::fs::write(root.join("inbox").join(name), serde_json::to_vec(&envelope).unwrap()).unwrap();
        };

        // Another agent opens the parent's turn with an addressed line (a human
        // sender carries no reply edge by design — the Hub shows the room).
        let line = "[tmm chat] claude: @codex review #164";
        crate::projects::telemetry::record_delivery(&session, &pane.window_name, line, "");
        write("1-parent.json", json!({
            "hook_event_name": "UserPromptSubmit", "session_id": "01a08e9b-root", "turn_id": "t1",
            "prompt": line,
        }));
        hub.consume_inbox();
        assert_eq!(hub.state.lock().unwrap().reply_targets.get(&window_key(&session, &pane.window_name)).map(|m| m.1.clone()), Some(vec!["claude".to_string()]));
        // Board #39 slice 2: the prompt's own turn id is part of its prompt
        // fact, the one a rollout end must carry to end this turn.
        assert_eq!(crate::projects::telemetry::cli_turn(&session, &pane.window_name).as_deref(), Some("t1"));

        // The parent briefs a child: the child's UserPromptSubmit fires on the
        // same pane, with the measured discriminator fields.
        let brief = "Please adversarial-review the in-progress #164 diff";
        write("2-child.json", json!({
            "hook_event_name": "UserPromptSubmit", "session_id": "01a08e9b-root", "turn_id": "t-child",
            "agent_id": "01a08e9b-c9b0-child", "agent_type": "default",
            "prompt": brief,
        }));
        hub.consume_inbox();

        let st = hub.state.lock().unwrap();
        assert_eq!(
            st.reply_targets.get(&window_key(&session, &pane.window_name)).map(|m| m.1.clone()),
            Some(vec!["claude".to_string()]),
            "the child's brief must not replace the parent's reply edge"
        );
        assert!(!st.sessions.contains_key(&window_key(&session, &pane.window_name)) || st.sessions[&window_key(&session, &pane.window_name)].1 == "01a08e9b-root");
        drop(st);
        let events = crate::projects::telemetry::recent_events(&session, 0);
        let prompts: Vec<_> = events.iter().filter(|e| e.kind == "prompt").collect();
        assert_eq!(prompts.len(), 1, "one keyboard/delivery prompt, not two: {events:?}");
        assert_eq!(prompts[0].text, line);
        let mut inputs = Vec::new();
        crate::projects::telemetry::for_each_turn_input(&session, &pane.window_name, None, |senders| inputs.push(senders.to_vec()));
        assert_eq!(inputs, vec![vec!["claude".to_string()]], "the window's one input is still that line, from claude");
        let tool = events.iter().find(|e| e.kind == "tool" && e.tool == "Subagent").expect("the brief lands in the tool lane");
        assert!(tool.text.contains("adversarial-review"), "{}", tool.text);
        assert_eq!(crate::projects::telemetry::cli_turn(&session, &pane.window_name).as_deref(), Some("t1"), "a child's turn id is never the window's");
        // A later prompt with no turn id forgets the earlier one.
        write("3-plain.json", json!({ "hook_event_name": "UserPromptSubmit", "session_id": "01a08e9b-root", "prompt": "[tmm chat] claude: @codex next" }));
        hub.consume_inbox();
        assert_eq!(crate::projects::telemetry::cli_turn(&session, &pane.window_name), None, "no id: none stands");

        let _ = std::process::Command::new("tmux").args(["kill-session", "-t", &session]).status();
        let _ = std::fs::remove_dir_all(root);
    }

    /// Board #29: the thread id of a codex sub-agent child (hook payloads
    /// carry `agent_id`, board #169) is recorded in the agent's home, where
    /// the restart decision reads it, so a child's lock never makes the
    /// parent start fresh.
    #[test]
    fn a_codex_child_thread_is_recorded_in_the_agents_home() {
        crate::projects::tests::use_test_store();
        let session = format!("tmm-child-{}", std::process::id());
        let ws = crate::config::test_scratch("tmm-child-ws");
        std::fs::create_dir_all(ws.join(".tmm/agents/cx")).unwrap();
        std::fs::write(ws.join(".tmm/agents/cx/launch.json"), r#"{"backend":"codex"}"#).unwrap();
        let created = std::process::Command::new("tmux")
            .args(["new-session", "-d", "-s", &session, "-n", "cx", "-c", &ws.to_string_lossy(), "sleep 60"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        assert!(created, "a tmux server is required (npm run test:rust provides one)");
        crate::projects::adopt(&session, Some("child-test")).unwrap();
        let pane_id = String::from_utf8(
            std::process::Command::new("tmux").args(["display-message", "-p", "-t", &session, "#{pane_id}"]).output().unwrap().stdout,
        )
        .unwrap()
        .trim()
        .to_string();
        let root = crate::config::test_scratch("tmm-child-hub");
        let hub = AgentNotificationHub::load_at(root.clone());
        std::fs::create_dir_all(root.join("inbox")).unwrap();
        let child = "01a08e9b-c9b0-7aa0-b09d-74139bb08191";
        std::fs::write(
            root.join("inbox").join("1-child.json"),
            serde_json::to_vec(&json!({"backend": "codex", "pane_id": pane_id, "payload": {
                "hook_event_name": "SubagentStart", "session_id": "01a08e9b-root", "agent_id": child, "agent_type": "default"
            }}))
            .unwrap(),
        )
        .unwrap();
        hub.consume_inbox();
        let recorded = std::fs::read_to_string(ws.join(".tmm/agents/cx").join(crate::backends::codex::CHILD_THREADS)).unwrap_or_default();
        assert_eq!(recorded, format!("{child}\n"));
        let _ = std::process::Command::new("tmux").args(["kill-session", "-t", &session]).status();
        let _ = std::fs::remove_dir_all(&ws);
        let _ = std::fs::remove_dir_all(root);
    }

    /// A codex sub-agent's PermissionRequest IS the window's ask (board #170).
    /// Measured on codex-cli 0.153.4 (scratch CODEX_HOME, -a on-request
    /// -s read-only, child told to write a file): the parent TUI shows the
    /// modal "Would you like to run the following command? Thread: Agent
    /// (01a08eab)…" and blocks the pane until the human answers, and the hook
    /// payload is PermissionRequest {agent_id, agent_type, tool_name: "Bash",
    /// tool_input: {command, description}}. So it must derive
    /// permission_required exactly like the parent's own ask — the door must
    /// not drop it with the other child lifecycle events.
    #[test]
    fn a_subagent_permission_request_is_the_windows_ask() {
        let session = format!("tmm-subask-{}", std::process::id());
        let created = std::process::Command::new("tmux")
            .args(["new-session", "-d", "-s", &session, "sleep 30"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !created {
            eprintln!("no tmux server — skipping");
            return;
        }
        // resolve_pane_id wants tmux's own `%N` id, which TmuxPane doesn't carry.
        let pane_id = String::from_utf8(
            std::process::Command::new("tmux")
                .args(["display-message", "-p", "-t", &session, "#{pane_id}"])
                .output()
                .unwrap()
                .stdout,
        )
        .unwrap()
        .trim()
        .to_string();
        let root = crate::config::test_scratch("tmm-subask-hub");
        let hub = AgentNotificationHub::load_at(root.clone());
        std::fs::create_dir_all(root.join("inbox")).unwrap();
        let envelope = json!({ "backend": "codex", "pane_id": pane_id, "payload": {
            "session_id": "01a08eaa-6d19-root", "turn_id": "01a08eab-3cdc",
            "agent_id": "01a08eab-3cb8-7753-a4fc-a98a33e39728", "agent_type": "default",
            "hook_event_name": "PermissionRequest", "permission_mode": "default",
            "tool_name": "Bash",
            "tool_input": { "command": "echo child-wrote > /tmp/x/child.txt",
                            "description": "Do you approve running the exact command outside the read-only sandbox to write child.txt?" }
        }});
        std::fs::write(root.join("inbox").join("1-ask.json"), serde_json::to_vec(&envelope).unwrap()).unwrap();
        hub.consume_inbox();

        let events = crate::projects::telemetry::recent_events(&session, 0);
        assert!(
            events.iter().any(|e| e.kind == "notif" && e.text == "permission_required"),
            "the child's ask blocks the parent's pane, so it is the window's ask: {events:?}"
        );

        let _ = std::process::Command::new("tmux").args(["kill-session", "-t", &session]).status();
        let _ = std::fs::remove_dir_all(root);
    }

    /// The same path with a SERVER RESTART in the middle — board #5. The agent
    /// is a separate process: it queued our line and submits it when its turn
    /// ends, which can be after we came back. The receipt used to die with the
    /// old process, so the recovered echo was filed as keyboard input (`via:
    /// local`) and the message stayed unconfirmed (owner, 2026-08-29: "后端的服务
    /// 有重启了，然后agent又收到指令确认hooks，这个hooks没有正确把之前的未确认的
    /// 消息变成已读状态，被单独写出来了"). Now the queue is in state.db, so the
    /// hook still recognises the prompt as ours.
    #[test]
    fn a_prompt_envelope_after_a_restart_is_still_a_delivery_receipt() {
        crate::projects::tests::use_test_store();
        let session = format!("tmm-restart-{}", std::process::id());
        let created = std::process::Command::new("tmux")
            .args(["new-session", "-d", "-s", &session, "sleep 30"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !created {
            eprintln!("no tmux server — skipping");
            return;
        }
        let panes = crate::tmux::list_panes(&session).unwrap_or_default();
        let pane = panes.first().expect("the new session has a pane").clone();
        let pane_id = String::from_utf8(
            std::process::Command::new("tmux")
                .args(["display-message", "-p", "-t", &session, "#{pane_id}"])
                .output()
                .unwrap()
                .stdout,
        )
        .unwrap()
        .trim()
        .to_string();

        let root = crate::config::test_scratch("tmm-restart-hub");
        let hub = AgentNotificationHub::load_at(root.clone());
        let line = "[tmm chat] human: @dev restart proof";
        crate::projects::telemetry::record_delivery(&session, &pane.window_name, line, "");
        // ── the restart: a fresh process has no telemetry records at all.
        crate::projects::telemetry::forget_process_state(&session);

        std::fs::create_dir_all(root.join("inbox")).unwrap();
        let envelope = json!({
            "backend": "kiro",
            "pane_id": pane_id,
            "payload": {
                "hook_event_name": "userPromptSubmit",
                "cwd": "/tmp",
                "prompt": line,
            }
        });
        std::fs::write(
            root.join("inbox").join("1-prompt.json"),
            serde_json::to_vec(&envelope).unwrap(),
        )
        .unwrap();
        hub.consume_inbox();

        let events = crate::projects::telemetry::recent_events(&session, 0);
        let prompt = events.iter().find(|e| e.kind == "prompt").expect("prompt recorded");
        assert_eq!(
            prompt.via, "app",
            "the echo of a line typed before the restart is still OUR delivery"
        );

        let _ = std::process::Command::new("tmux").args(["kill-session", "-t", &session]).status();
        let _ = std::fs::remove_dir_all(root);
    }

    /// Board #39 AC4: each measured backend's provider failure normalises to
    /// a failed end with its redacted text; an ordinary failure, and an end
    /// that is not a failure, carry none. Payloads as builder-2 measured them
    /// (claude 2.1.318, kimi 2.5.1, omp 18.15.0 via our extension).
    #[test]
    fn each_measured_backends_provider_failure_normalises_with_its_text() {
        let norm = |backend: &str, payload: Value| {
            normalize(&InboxEnvelope { backend: backend.into(), pane_id: "%1".into(), payload, tmm_tmux: None, launch: None, settings_rev: None, resolved: None, restore: None, produced: None, path: None, stamp: None }).unwrap()
        };
        let fake = "sk-FAKE0123456789abcdefFAKE0123456789";
        let n = norm("claude", json!({"hook_event_name":"StopFailure","error":"authentication_failed","last_assistant_message":format!("Please run /login · API Error: 401 invalid API key {fake}")}));
        assert_eq!((n.kind.as_str(), n.provider_error.as_deref()), ("failed", Some("authentication_failed: Please run /login · API Error: 401 invalid API key <REDACTED>")));
        let n = norm("kimi", json!({"hook_event_name":"StopFailure","error_type":"APIStatusError","error_message":"invalid API key","session_id":"s","cwd":"/w"}));
        assert_eq!((n.kind.as_str(), n.provider_error.as_deref()), ("failed", Some("APIStatusError: invalid API key")));
        let omp = r#"401 {"type":"error","error":{"type":"authentication_error","message":"invalid API key"}}"#;
        let n = norm("omp", json!({"hook_event_name":"StopFailure","error_status":401,"error_message":omp,"session_id":"s"}));
        assert_eq!((n.kind.as_str(), n.provider_error.as_deref()), ("failed", Some(omp)));
        for (backend, payload) in [
            ("claude", json!({"hook_event_name":"StopFailure","error":"rate_limit","last_assistant_message":"API Error: 429"})),
            ("kimi", json!({"hook_event_name":"StopFailure","error_type":"APIStatusError","error_message":"Error code: 503"})),
            ("omp", json!({"hook_event_name":"StopFailure","error_status":529,"error_message":"overloaded"})),
        ] {
            let n = norm(backend, payload);
            assert_eq!((n.kind.as_str(), n.provider_error), ("failed", None), "{backend}: ordinary");
        }
        let n = norm("claude", json!({"hook_event_name":"Stop","last_assistant_message":"401 tests pass"}));
        assert_eq!((n.kind.as_str(), n.provider_error), ("completed", None));
    }

    /// Board #42 AC2: a final reply is stored WHOLE up to one bound, 256 KiB
    /// (the same bound every hook payload already has, `MAX_INBOX_BYTES`;
    /// the largest real reply measured on 2026-11-06 was 14 634 chars).
    /// Past it the row says so in words, never with a bare `…`, and the cut
    /// falls on a char boundary.
    #[test]
    fn a_stored_reply_is_whole_up_to_its_bound_and_says_where_it_was_cut() {
        let fits = format!("{}END", "a".repeat(10_000));
        assert_eq!(stored_reply(&fits), fits, "a long reply is stored whole");
        let edge = "b".repeat(MAX_STORED_REPLY_BYTES);
        assert_eq!(stored_reply(&edge), edge, "exactly at the bound: whole");
        let runaway = "é".repeat(200_000); // 400 000 bytes, two per char
        let cut = stored_reply(&runaway);
        let marker = "\n\n[reply cut at 256 KiB]";
        assert!(cut.ends_with(marker), "{}", &cut[cut.len() - 40..]);
        let kept = &cut[..cut.len() - marker.len()];
        assert_eq!(kept.len(), MAX_STORED_REPLY_BYTES, "cut at the bound, on a char boundary");
        assert!(runaway.starts_with(kept));
    }

    /// Board #42 AC2, the reviewer's case end to end: a final reply past the
    /// old 6144 cap goes through the REAL hook ingestion (an inbox envelope,
    /// `consume_inbox`) and the real room write. The room row keeps its
    /// distinctive tail; the typed `[reply]` keeps its budget and points at
    /// that row.
    #[test]
    fn a_final_reply_past_the_old_cap_reaches_the_room_whole_through_the_hook() {
        crate::projects::tests::use_test_store();
        let session = format!("tmm-whole-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-whole-ws");
        struct Teardown(String, Vec<std::path::PathBuf>);
        impl Drop for Teardown {
            fn drop(&mut self) {
                let _ = std::process::Command::new("tmux").args(["kill-session", "-t", &format!("={}", self.0)]).stderr(std::process::Stdio::null()).status();
                for d in &self.1 {
                    let _ = std::fs::remove_dir_all(d);
                }
            }
        }
        std::fs::create_dir_all(ws.join(".tmm/agents/dev")).unwrap();
        std::fs::write(ws.join(".tmm/agents/dev/launch.json"), "{}").unwrap();
        let created = std::process::Command::new("tmux")
            .args(["new-session", "-d", "-s", &session, "-n", "dev", "-c", &ws.to_string_lossy(), "sleep 60"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !created {
            eprintln!("no tmux server — skipping");
            let _ = std::fs::remove_dir_all(&ws);
            return;
        }
        let root = crate::config::test_scratch("tmm-whole-hub");
        let _teardown = Teardown(session.clone(), vec![ws.clone(), root.clone()]);
        assert!(crate::projects::adopt(&session, Some("whole-test")).is_ok(), "the project is adopted");
        let pane_id = String::from_utf8(
            std::process::Command::new("tmux").args(["display-message", "-p", "-t", &session, "#{pane_id}"]).output().unwrap().stdout,
        ).unwrap().trim().to_string();
        struct Real(std::sync::Mutex<Vec<String>>);
        impl RoomPoster for Real {
            fn post_final(&self, session: &str, agent: &str, _end: Option<i64>, body: &str, reply_to: &[String]) -> Result<(), String> {
                crate::server::post_final_for_test(session, agent, _end, body, reply_to, |_, line| self.0.lock().unwrap().push(line.to_string()))
            }
        }
        let real = std::sync::Arc::new(Real(std::sync::Mutex::new(Vec::new())));
        let hub = AgentNotificationHub::load_at(root.clone());
        hub.set_room_poster(real.clone());
        let (_, win, _) = crate::tmux::resolve_pane_id(&pane_id).expect("pane resolves");
        std::fs::create_dir_all(root.join("inbox")).unwrap();
        let mut n = 0;
        let mut feed = |payload: Value| {
            n += 1;
            std::fs::write(root.join("inbox").join(format!("{n}-ev.json")), serde_json::to_vec(&json!({"backend": "claude", "pane_id": pane_id, "payload": payload})).unwrap()).unwrap();
            hub.consume_inbox();
        };
        let asked = "[tmm chat 2026-11-06 14:40] lead: @dev review it";
        hub.start_turn(&session, &win, reply_targets("", asked));
        feed(json!({"hook_event_name": "UserPromptSubmit", "prompt": asked, "session_id": "c1"}));
        let reply = format!("{} #40 shows the value of independent integration. LANGUAGE-AND-PENTESTER-VERDICTS", "Reviewer retro. ".repeat(600));
        assert!(reply.chars().count() > 9000);
        feed(json!({"hook_event_name": "Stop", "last_assistant_message": reply, "session_id": "c1"}));

        let room = crate::projects::rooms::session_room(&session).unwrap();
        let page = crate::projects::rooms::history_page(&room, None, 10);
        let row = page["messages"].as_array().unwrap().iter().find(|m| m["from"] == "dev").expect("the reply is in the room");
        assert_eq!(row["body"].as_str().unwrap(), reply, "stored whole, tail included");
        let typed = real.0.lock().unwrap();
        assert_eq!(typed.len(), 1, "{typed:?}");
        assert!(typed[0].ends_with(&format!("(whole reply: tmm log --seq {})", row["seq"])), "{}", &typed[0][typed[0].len() - 60..]);
        assert!(!typed[0].contains("PENTESTER-VERDICTS"), "the typed line keeps its budget");
    }

    /// Board #39, the incident: builder-2's claude ended on "API Error: 402
    /// insufficient credit" and derived plain idle for 4 hours. A failed end a
    /// person must clear is idle with `provider_failed` and the redacted text,
    /// and ONE notice goes along the turn's reply edge plus the human; the
    /// next good turn clears it; an ordinary failure posts nothing and stays
    /// `last_turn_failed` (#354). A real tmux window, a real managed home,
    /// claude 2.1.318's StopFailure payloads.
    #[test]
    fn a_provider_failure_a_person_must_clear_is_said_once_and_cleared_by_the_next_good_turn() {
        crate::projects::tests::use_test_store();
        let session = format!("tmm-pf-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-pf-ws");
        std::fs::create_dir_all(ws.join(".tmm/agents/dev")).unwrap();
        std::fs::write(ws.join(".tmm/agents/dev/launch.json"), "{}").unwrap();
        let created = std::process::Command::new("tmux")
            .args(["new-session", "-d", "-s", &session, "-n", "dev", "-c", &ws.to_string_lossy(), "sleep 60"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !created {
            eprintln!("no tmux server — skipping");
            return;
        }
        assert!(crate::projects::adopt(&session, Some("pf-test")).is_ok(), "the project is adopted");
        let pane_id = String::from_utf8(
            std::process::Command::new("tmux").args(["display-message", "-p", "-t", &session, "#{pane_id}"]).output().unwrap().stdout,
        ).unwrap().trim().to_string();
        struct Spy(std::sync::Mutex<Vec<(String, String, Vec<String>)>>);
        impl RoomPoster for Spy {
            fn post_final(&self, _session: &str, agent: &str, _end: Option<i64>, body: &str, reply_to: &[String]) -> Result<(), String> {
                self.0.lock().unwrap().push((agent.into(), body.into(), reply_to.to_vec()));
                Ok(())
            }
        }
        let spy = std::sync::Arc::new(Spy(std::sync::Mutex::new(Vec::new())));
        let root = crate::config::test_scratch("tmm-pf-hub");
        let hub = AgentNotificationHub::load_at(root.clone());
        hub.set_room_poster(spy.clone());
        let (_, win, _) = crate::tmux::resolve_pane_id(&pane_id).expect("pane resolves");
        std::fs::create_dir_all(root.join("inbox")).unwrap();
        let mut n = 0;
        let mut feed = |payload: Value| {
            n += 1;
            std::fs::write(root.join("inbox").join(format!("{n}-ev.json")), serde_json::to_vec(&json!({"backend": "claude", "pane_id": pane_id, "payload": payload})).unwrap()).unwrap();
            hub.consume_inbox();
        };
        let status = || crate::projects::telemetry::derive(&session, "dev", 0);
        let fake = "sk-ant-api03-FAKEfakeFAKEfake0123456789abcdefABCDEF";

        let asked = "[tmm chat 2026-11-06 08:00] lead: @dev fix it";
        hub.start_turn(&session, &win, reply_targets("", asked));
        feed(json!({"hook_event_name": "UserPromptSubmit", "prompt": asked, "session_id": "c1"}));
        feed(json!({"hook_event_name": "StopFailure", "error": "unknown", "session_id": "c1",
            "last_assistant_message": format!("API Error: 402 insufficient credit for key {fake}; contact your tenant owner")}));
        let st = status();
        assert_eq!((st.state.as_str(), st.detail.as_str()), ("idle", "provider_failed"), "at rest, and a person must act");
        assert_eq!(st.error, "unknown: API Error: 402 insufficient credit for key <REDACTED>; contact your tenant owner");
        {
            let posts = spy.0.lock().unwrap();
            assert_eq!(posts.len(), 1, "one notice: {posts:?}");
            let (agent, body, to) = &posts[0];
            assert_eq!(agent, "dev");
            assert_eq!(body, "[tmm] stopped on a provider error a person must clear: unknown: API Error: 402 insufficient credit for key <REDACTED>; contact your tenant owner");
            assert_eq!(to, &vec!["lead".to_string(), "human".to_string()], "the requester, and the human");
            assert!(!body.contains("FAKEfake"), "no key reaches the room");
        }

        // The next good turn clears it.
        feed(json!({"hook_event_name": "UserPromptSubmit", "prompt": "/login done, carry on", "session_id": "c1"}));
        feed(json!({"hook_event_name": "Stop", "last_assistant_message": "Fixed.", "session_id": "c1"}));
        let st = status();
        assert_eq!((st.state.as_str(), st.detail.as_str(), st.error.as_str()), ("idle", "", ""));

        // An ordinary failure: plain rest, no notice.
        feed(json!({"hook_event_name": "UserPromptSubmit", "prompt": "again", "session_id": "c1"}));
        feed(json!({"hook_event_name": "StopFailure", "error": "rate_limit", "last_assistant_message": "API Error: 429 rate limited", "session_id": "c1"}));
        let st = status();
        assert_eq!((st.state.as_str(), st.detail.as_str(), st.error.as_str()), ("idle", "last_turn_failed", ""));
        let posts = spy.0.lock().unwrap();
        assert_eq!(posts.iter().filter(|(_, b, _)| b.starts_with("[tmm] stopped")).count(), 1, "still the one notice: {posts:?}");
        drop(posts);

        let _ = std::process::Command::new("tmux").args(["kill-session", "-t", &session]).status();
        let _ = std::fs::remove_dir_all(&ws);
        let _ = std::fs::remove_dir_all(root);
    }

    /// Board #41 (orchestrator 07:19): a restart's `drain_inbox` runs while the 250 ms loop
    /// may be consuming the same directory. Each envelope is consumed exactly once: 30 prompt
    /// echoes, the loop and the drain racing, and every line is ONE prompt that acked its row.
    #[test]
    fn a_drain_during_the_consume_loop_consumes_each_envelope_once() {
        crate::projects::tests::use_test_store();
        let session = format!("tmm-drain-{}", uuid::Uuid::new_v4());
        let created = std::process::Command::new("tmux").args(["new-session", "-d", "-s", &session, "sleep 60"]).status().is_ok_and(|s| s.success());
        if !created {
            eprintln!("no tmux server — skipping");
            return;
        }
        let pane = crate::tmux::list_panes(&session).unwrap().first().unwrap().clone();
        let pane_id = crate::tmux::pane_format(&format!("{session}:{}", pane.window), "#{pane_id}").unwrap();
        let root = crate::config::test_scratch("tmm-drain-hub");
        let hub = AgentNotificationHub::load_at(root.clone());
        hub.register();
        let lines: Vec<String> = (0..30).map(|i| format!("[tmm chat] human: @dev drain line {i:02}")).collect();
        for (i, line) in lines.iter().enumerate() {
            crate::projects::telemetry::record_delivery(&session, &pane.window_name, line, "");
            let envelope = json!({ "backend": "kiro", "pane_id": pane_id, "payload": { "hook_event_name": "userPromptSubmit", "cwd": "/tmp", "prompt": line } });
            std::fs::write(root.join("inbox").join(format!("1-{i:02}.json")), serde_json::to_vec(&envelope).unwrap()).unwrap();
        }
        let looping = { let hub = hub.clone(); std::thread::spawn(move || for _ in 0..5 { hub.consume_inbox(); }) };
        drain_inbox();
        looping.join().unwrap();
        unregister_for_test();
        let prompts: Vec<_> = crate::projects::telemetry::recent_events(&session, 0).into_iter().filter(|e| e.kind == "prompt").collect();
        for line in &lines {
            let mine: Vec<_> = prompts.iter().filter(|e| e.text.contains(line.as_str())).collect();
            assert_eq!(mine.len(), 1, "{line}: consumed once: {mine:?}");
            assert_eq!(mine[0].via, "app", "{line}: its row acked by the one echo");
        }
        let _ = std::process::Command::new("tmux").args(["kill-session", "-t", &session]).status();
        let _ = std::fs::remove_dir_all(root);
    }

    /// The whole auto-post path, end to end: a real tmux window, a real managed
    /// home, a real inbox file carrying a real kiro `stop` payload — and the
    /// agent's final answer must land in the room and carry the turn's reply
    /// edge.
    #[test]
    fn a_stop_payload_posts_the_agents_final_answer_to_the_room() {
        crate::projects::tests::use_test_store();
        let session = format!("tmm-auto-{}", std::process::id());
        let ws = crate::config::test_scratch("tmm-auto-ws");
        std::fs::create_dir_all(ws.join(".tmm/agents/dev")).unwrap();
        std::fs::write(ws.join(".tmm/agents/dev/launch.json"), "{}").unwrap();
        let created = std::process::Command::new("tmux")
            .args(["new-session", "-d", "-s", &session, "-n", "dev", "-c",
                   &ws.to_string_lossy(), "sleep 60"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !created {
            eprintln!("no tmux server — skipping");
            return;
        }
        let adopted = crate::projects::adopt(&session, Some("auto-test")).is_ok();
        let pane_id = String::from_utf8(
            std::process::Command::new("tmux")
                .args(["display-message", "-p", "-t", &session, "#{pane_id}"])
                .output().unwrap().stdout,
        ).unwrap().trim().to_string();

        // A poster that records what it was asked to post.
        struct Spy(std::sync::Mutex<Vec<(String, String, String, Vec<String>)>>);
        impl RoomPoster for Spy {
            fn post_final(&self, session: &str, agent: &str, _end: Option<i64>, body: &str, reply_to: &[String]) -> Result<(), String> {
                self.0.lock().unwrap().push((
                    session.into(), agent.into(), body.into(), reply_to.to_vec()
                ));
                Ok(())
            }
        }
        let spy = std::sync::Arc::new(Spy(std::sync::Mutex::new(Vec::new())));

        let root = crate::config::test_scratch("tmm-auto-hub");
        let hub = AgentNotificationHub::load_at(root.clone());
        hub.set_room_poster(spy.clone());
        let (_, win, _) = crate::tmux::resolve_pane_id(&pane_id).expect("pane resolves");
        // Board #289: the human asks in the same turn (one combined prompt).
        hub.start_turn(&session, &win, reply_targets("", "[tmm chat 2026-09-08 08:00] lead: @dev fix it\n\n[tmm chat 2026-09-08 08:00] human: @dev and add a test"));
        std::fs::create_dir_all(root.join("inbox")).unwrap();
        // Exactly the payload measured from kiro-cli 2.16.2.
        std::fs::write(
            root.join("inbox").join("1-stop.json"),
            serde_json::to_vec(&json!({
                "backend": "kiro",
                "pane_id": pane_id,
                "payload": {
                    "hook_event_name": "stop",
                    "cwd": ws.to_string_lossy(),
                    "session_id": "conv-1",
                    "assistant_response": "Fixed the flaky test: it assumed a 4 MB read is slow."
                }
            })).unwrap(),
        ).unwrap();
        hub.consume_inbox();

        if adopted {
            let posts = spy.0.lock().unwrap();
            assert_eq!(posts.len(), 1, "the final answer is posted exactly once");
            let (s, agent, body, reply_to) = &posts[0];
            assert_eq!(s, &session);
            assert_eq!(agent, "dev", "posted as the agent, by window name");
            assert!(body.contains("Fixed the flaky test"), "the answer itself: {body:?}");
            assert_eq!(reply_to, &vec!["lead".to_string(), "human".to_string()], "recorded to both (#289)");
        } else {
            eprintln!("could not adopt a project — skipped the assertions");
        }

        let _ = std::process::Command::new("tmux").args(["kill-session", "-t", &session]).status();
        let _ = std::fs::remove_dir_all(&ws);
        let _ = std::fs::remove_dir_all(root);
    }

    /// Board #45 through the real inbox: claude's SessionStart is the effect
    /// a typed `--when-idle` `/clear` waits for, so it retires that command and
    /// the lines behind it are next. A SessionStart for a window with no typed
    /// command first in line changes nothing.
    #[test]
    fn a_session_start_is_the_effect_a_typed_reset_waits_for() {
        crate::projects::tests::use_test_store();
        let session = format!("tmm-effect-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-effect-ws");
        std::fs::create_dir_all(ws.join(".tmm/agents/cl")).unwrap();
        std::fs::write(ws.join(".tmm/agents/cl/launch.json"), json!({ "backend": "claude", "cmd": "claude", "team": "" }).to_string()).unwrap();
        let created = std::process::Command::new("tmux")
            .args(["new-session", "-d", "-s", &session, "-n", "cl", "-c", &ws.to_string_lossy(), "sleep 60"])
            .status().map(|s| s.success()).unwrap_or(false);
        assert!(created, "a tmux server is required (pnpm run test:rust provides one)");
        crate::projects::adopt(&session, Some("effect-test")).expect("adopt project");
        let pane_id = String::from_utf8(std::process::Command::new("tmux").args(["display-message", "-p", "-t", &session, "#{pane_id}"]).output().unwrap().stdout).unwrap().trim().to_string();
        let root = crate::config::test_scratch("tmm-effect-hub");
        let hub = AgentNotificationHub::load_at(root.clone());
        std::fs::create_dir_all(root.join("inbox")).unwrap();
        let put = |name: &str, payload: Value| {
            std::fs::write(root.join("inbox").join(name), serde_json::to_vec(&json!({"backend": "claude", "pane_id": pane_id, "payload": payload})).unwrap()).unwrap();
        };
        let tm = crate::projects::telemetry::held_rows;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        // Names as the helper writes them: `<secs>.<nanos>-…` (board #45 round 2).
        let at = |secs: u64, frac: u32, n: u32| format!("{secs}.{frac:09}-{n}.json");
        put(&at(now - 5, 0, 0), json!({"hook_event_name": "SessionStart", "source": "startup", "session_id": "s0"}));
        hub.consume_inbox();
        let id = crate::projects::telemetry::record_held_command(&session, "cl", "/clear", "m1", None).unwrap();
        crate::projects::telemetry::record_held(&session, "cl", "[tmm chat 2026-11-06 09:00] lead: @cl the brief", 0, "m2").unwrap();
        put(&at(now - 4, 0, 1), json!({"hook_event_name": "SessionStart", "source": "startup", "session_id": "s1"}));
        hub.consume_inbox();
        assert_eq!(tm(&session, "cl").len(), 2, "a command still waiting is no reset that took effect");
        assert!(crate::projects::telemetry::set_command_typed(id, true).unwrap());
        // Typed at S+0.5 (reviewer 16:16's example, S = now).
        crate::projects::delivery::note_typed_at(id, now as u128 * 1_000_000_000 + 500_000_000);
        // reviewer 16:04: a new CLI's startup, consumed late (published 3 s
        // before the typing, by its file name), is not /clear's.
        put(&at(now - 3, 0, 2), json!({"hook_event_name": "SessionStart", "source": "startup", "session_id": "s2"}));
        hub.consume_inbox();
        assert_eq!(tm(&session, "cl").len(), 2, "another source leaves the gate");
        // The right source, published at S+0.1 by a PRIOR /clear, in the SAME
        // second as this one's typing, consumed only now: not this one's.
        put(&at(now, 100_000_000, 4), json!({"hook_event_name": "SessionStart", "source": "clear", "session_id": "s4"}));
        hub.consume_inbox();
        assert_eq!(tm(&session, "cl").len(), 2, "an earlier hook of the same second leaves the gate");
        // An old-format name: its production time is unknown.
        put(&format!("{}-5.json", now + 1), json!({"hook_event_name": "SessionStart", "source": "clear", "session_id": "s5"}));
        hub.consume_inbox();
        assert_eq!(tm(&session, "cl").len(), 2, "an unknown production time leaves the gate");
        put(&at(now, 800_000_000, 3), json!({"hook_event_name": "SessionStart", "source": "clear", "session_id": "s3"}));
        hub.consume_inbox();
        let left: Vec<String> = tm(&session, "cl").into_iter().map(|r| r.line).collect();
        assert!(!left.iter().any(|l| l == "/clear"), "the typed reset took effect: {left:?}");
        let _ = std::process::Command::new("tmux").args(["kill-session", "-t", &session]).status();
        let _ = std::fs::remove_dir_all(&ws);
        let _ = std::fs::remove_dir_all(root);
    }

    /// Board #28 (measured on Claude Code 2.1.318): `/clear` starts a NEW
    /// conversation and fires SessionStart {source: clear} with its id, and
    /// the new transcript exists at once. The recorded id used to move only
    /// at a turn's Stop, so a restart before the next turn's end resumed the
    /// CLEARED conversation. Through the real inbox: a Stop records the old
    /// id, then the SessionStart moves it to the new one.
    #[test]
    fn a_new_conversation_moves_the_recorded_id_at_once() {
        crate::projects::tests::use_test_store();
        let session = format!("tmm-clear-{}", std::process::id());
        let ws = crate::config::test_scratch("tmm-clear-ws");
        std::fs::create_dir_all(ws.join(".tmm/agents/dev")).unwrap();
        std::fs::write(ws.join(".tmm/agents/dev/launch.json"), "{}").unwrap();
        let created = std::process::Command::new("tmux")
            .args(["new-session", "-d", "-s", &session, "-n", "dev", "-c", &ws.to_string_lossy(), "sleep 60"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        assert!(created, "a tmux server is required (pnpm run test:rust provides one)");
        let pane_id = String::from_utf8(
            std::process::Command::new("tmux").args(["display-message", "-p", "-t", &session, "#{pane_id}"]).output().unwrap().stdout,
        )
        .unwrap()
        .trim()
        .to_string();
        let root = crate::config::test_scratch("tmm-clear-hub");
        let hub = AgentNotificationHub::load_at(root.clone());
        let (_, win, _) = crate::tmux::resolve_pane_id(&pane_id).expect("pane resolves");
        std::fs::create_dir_all(root.join("inbox")).unwrap();
        let put = |name: &str, payload: Value| {
            std::fs::write(root.join("inbox").join(name), serde_json::to_vec(&json!({"backend": "claude", "pane_id": pane_id, "payload": payload})).unwrap()).unwrap();
        };
        let old = "77ea58c6-7c66-4132-9348-a8256cac028f";
        let new = "1cdd34e3-d137-41eb-af10-9fbf2fd9681a";
        put("1-stop.json", json!({"hook_event_name": "Stop", "session_id": old, "last_assistant_message": "otter"}));
        hub.consume_inbox();
        assert_eq!(hub.agent_session_for(&session, &win, "claude").as_deref(), Some(old), "a turn's end records its conversation");
        put("2-start.json", json!({"hook_event_name": "SessionStart", "source": "clear", "session_id": new}));
        hub.consume_inbox();
        assert_eq!(hub.agent_session_for(&session, &win, "claude").as_deref(), Some(new), "the cleared conversation is no longer the one a restart resumes");
        // Board #46 round 1 (validator-2 F1): the id is claude's. A window now
        // running another CLI has no conversation here until that CLI reports one.
        assert_eq!(hub.agent_session_for(&session, &win, "omp"), None, "claude's id is not omp's");
        let put_as = |name: &str, backend: &str, payload: Value| {
            std::fs::write(root.join("inbox").join(name), serde_json::to_vec(&json!({"backend": backend, "pane_id": pane_id, "payload": payload})).unwrap()).unwrap();
        };
        let omp_id = "01a1b066-0000-7000-8000-000000000001";
        put_as("3-start.json", "omp", json!({"hook_event_name": "SessionStart", "source": "startup", "session_id": omp_id}));
        hub.consume_inbox();
        assert_eq!(hub.agent_session_for(&session, &win, "omp").as_deref(), Some(omp_id), "omp's own report is omp's");
        assert_eq!(hub.agent_session_for(&session, &win, "claude"), None, "and the window's claude id is gone with claude");
        let _ = std::process::Command::new("tmux").args(["kill-session", "-t", &session]).status();
        let _ = std::fs::remove_dir_all(&ws);
        let _ = std::fs::remove_dir_all(root);
    }

    /// Board #20 round 1 (validator P1, orchestrator 14:39): a typed line shows
    /// its sender's LABEL, so the reply edge must resolve it back to the
    /// physical agent, or the final reply is typed to nobody. Through the real
    /// hook path: userPromptSubmit then Stop into the inbox, a RoomPoster spy
    /// at the end. The current label, a previous label and the physical name
    /// each give reply_to = the physical requester; an agent asking under its
    /// own label is still never its own target.
    #[test]
    fn a_request_typed_under_a_label_gets_its_final_reply() {
        crate::projects::tests::use_test_store();
        let session = format!("tmm-label-reply-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-label-reply-ws");
        for a in ["v", "lead"] {
            std::fs::create_dir_all(ws.join(".tmm/agents").join(a)).unwrap();
            std::fs::write(ws.join(".tmm/agents").join(a).join("launch.json"), "{}").unwrap();
        }
        let created = std::process::Command::new("tmux")
            .args(["new-session", "-d", "-s", &session, "-n", "v", "-c", &ws.to_string_lossy(), "sleep 60"])
            .status().map(|s| s.success()).unwrap_or(false);
        if !created {
            eprintln!("no tmux server — skipping");
            return;
        }
        struct KillOnDrop(String, std::path::PathBuf);
        impl Drop for KillOnDrop {
            fn drop(&mut self) {
                let _ = std::process::Command::new("tmux").args(["kill-session", "-t", &format!("={}", self.0)]).stderr(std::process::Stdio::null()).status();
                let _ = std::fs::remove_dir_all(&self.1);
            }
        }
        let _cleanup = KillOnDrop(session.clone(), ws.clone());
        crate::projects::adopt(&session, Some("label-reply-test")).expect("adopt");
        crate::projects::names::rename(&session, "lead", Some("bob")).unwrap();
        crate::projects::names::rename(&session, "lead", Some("robert")).unwrap();
        crate::projects::names::rename(&session, "v", Some("vera")).unwrap();
        let pane_id = String::from_utf8(
            std::process::Command::new("tmux").args(["display-message", "-p", "-t", &session, "#{pane_id}"]).output().unwrap().stdout,
        ).unwrap().trim().to_string();
        struct Spy(std::sync::Mutex<Vec<Vec<String>>>);
        impl RoomPoster for Spy {
            fn post_final(&self, _s: &str, _a: &str, _end: Option<i64>, _b: &str, reply_to: &[String]) -> Result<(), String> {
                self.0.lock().unwrap().push(reply_to.to_vec());
                Ok(())
            }
        }
        let spy = std::sync::Arc::new(Spy(std::sync::Mutex::new(Vec::new())));
        let root = crate::config::test_scratch("tmm-label-reply-hub");
        let hub = AgentNotificationHub::load_at(root.clone());
        hub.set_room_poster(spy.clone());
        std::fs::create_dir_all(root.join("inbox")).unwrap();
        let mut seq = 0;
        let mut feed = |payload: Value| {
            seq += 1;
            let envelope = json!({ "backend": "kiro", "pane_id": pane_id, "payload": payload });
            std::fs::write(root.join("inbox").join(format!("{seq:03}.json")), serde_json::to_vec(&envelope).unwrap()).unwrap();
            hub.consume_inbox();
        };
        let prompt = |text: &str| json!({ "hook_event_name": "userPromptSubmit", "cwd": ws.to_string_lossy(), "session_id": "c", "prompt": text });
        let stop = |text: &str| json!({ "hook_event_name": "stop", "cwd": ws.to_string_lossy(), "session_id": "c", "assistant_response": text });
        for sender in ["robert", "bob", "lead"] {
            feed(prompt(&format!("[tmm chat 2026-11-05 14:40] {sender}: @vera please check")));
            feed(stop("checked"));
        }
        feed(prompt("[tmm chat 2026-11-05 14:41] vera: [wake] @vera look again"));
        feed(stop("looked"));
        let posts = spy.0.lock().unwrap().clone();
        assert_eq!(posts, vec![vec!["lead".to_string()], vec!["lead".to_string()], vec!["lead".to_string()], vec![]],
            "each request's reply goes to the physical requester; never back to itself");
        let _ = std::fs::remove_dir_all(root);
    }

    /// Board #20 round 1: the typed `[reply]` line shows the replying agent's
    /// label, as every other typed line does; the room row keeps the
    /// physical sender and recipients.
    #[test]
    fn a_typed_reply_line_shows_the_senders_label() {
        crate::projects::tests::use_test_store();
        let session = format!("tmm-label-replyline-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-label-replyline-ws");
        std::fs::create_dir_all(ws.join(".tmm/agents/dev")).unwrap();
        std::fs::write(ws.join(".tmm/agents/dev/launch.json"), "{}").unwrap();
        let p = crate::projects::store::Project {
            id: session.clone(), name: session.clone(), path: ws.to_string_lossy().into_owned(), icon: None, session: session.clone(),
            adopted: false, autostart: false, created_at: 1, last_up_at: None, last_seen_at: None, archived: false, room: String::new(),
        };
        crate::projects::restore_hold::with_store_for_test(|s| s.insert_project(&p)).unwrap();
        crate::projects::names::rename(&session, "dev", Some("robert")).unwrap();
        let mut typed = Vec::new();
        crate::server::post_final_for_test(&session, "dev", None, "done", &["lead".to_string()], |t, l| typed.push((t.to_string(), l.to_string()))).unwrap();
        assert_eq!(typed.len(), 1);
        assert!(typed[0].1.ends_with("robert: [reply] done"), "{typed:?}");
        let _ = std::fs::remove_dir_all(ws);
    }

    /// #256 review (validator 03:11, orchestrator 03:05/03:07): the FULL hook
    /// chain, through the inbox, with a real stop payload. completed → a
    /// tool-only turn (derive_from: running) → orchestrator's input → a
    /// `[reply]` mid-turn → Stop ⇒ the final answer is posted to
    /// orchestrator. Then an interrupt's memo never leaks, on two separate
    /// paths: (a) orchestrator 03:52 — orchestrator asks, the turn is
    /// interrupted from outside, a tool-only turn runs and Stops with NO input
    /// in between ⇒ reply_to [] and nothing is typed to orchestrator (the
    /// epoch alone invalidates the memo; no start_turn runs to clear it);
    /// (b) the same with a `[reply]` before the Stop (start_turn's path).
    #[test]
    fn a_tool_only_turn_then_a_request_then_a_reply_posts_to_the_requester() {
        crate::projects::tests::use_test_store();
        let session = format!("tmm-tool-turn-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-tool-turn-ws");
        std::fs::create_dir_all(ws.join(".tmm/agents/v")).unwrap();
        std::fs::write(ws.join(".tmm/agents/v/launch.json"), "{}").unwrap();
        let created = std::process::Command::new("tmux")
            .args(["new-session", "-d", "-s", &session, "-n", "v", "-c", &ws.to_string_lossy(), "sleep 60"])
            .status().map(|s| s.success()).unwrap_or(false);
        if !created {
            eprintln!("no tmux server — skipping");
            return;
        }
        // Cleanup from here on, even when an assertion (or a negative control)
        // panics: a live session left behind is adopted as a project by the
        // server on the same tmux (#251).
        struct KillOnDrop(String, std::path::PathBuf);
        impl Drop for KillOnDrop {
            fn drop(&mut self) {
                let _ = std::process::Command::new("tmux").args(["kill-session", "-t", &format!("={}", self.0)]).stderr(std::process::Stdio::null()).status();
                let _ = std::fs::remove_dir_all(&self.1);
            }
        }
        let _cleanup = KillOnDrop(session.clone(), ws.clone());
        let adopted = crate::projects::adopt(&session, Some("tool-turn-test")).is_ok();
        let pane_id = String::from_utf8(
            std::process::Command::new("tmux").args(["display-message", "-p", "-t", &session, "#{pane_id}"])
                .output().unwrap().stdout,
        ).unwrap().trim().to_string();
        struct Spy(std::sync::Mutex<Vec<Vec<String>>>);
        impl RoomPoster for Spy {
            fn post_final(&self, _s: &str, _a: &str, _end: Option<i64>, _b: &str, reply_to: &[String]) -> Result<(), String> {
                self.0.lock().unwrap().push(reply_to.to_vec());
                Ok(())
            }
        }
        let spy = std::sync::Arc::new(Spy(std::sync::Mutex::new(Vec::new())));
        let root = crate::config::test_scratch("tmm-tool-turn-hub");
        let hub = AgentNotificationHub::load_at(root.clone());
        hub.set_room_poster(spy.clone());
        std::fs::create_dir_all(root.join("inbox")).unwrap();
        let mut seq = 0;
        let mut feed = |payload: Value| {
            seq += 1;
            let envelope = json!({ "backend": "kiro", "pane_id": pane_id, "payload": payload });
            std::fs::write(root.join("inbox").join(format!("{seq:03}.json")), serde_json::to_vec(&envelope).unwrap()).unwrap();
            hub.consume_inbox();
        };
        let prompt = |text: &str| json!({ "hook_event_name": "userPromptSubmit", "cwd": ws.to_string_lossy(), "session_id": "c", "prompt": text });
        let tool = || json!({ "hook_event_name": "preToolUse", "cwd": ws.to_string_lossy(), "session_id": "c",
                             "tool_name": "execute_bash", "tool_input": { "command": "ls" } });
        let stop = |text: &str| json!({ "hook_event_name": "stop", "cwd": ws.to_string_lossy(), "session_id": "c", "assistant_response": text });
        let (_, win, _) = crate::tmux::resolve_pane_id(&pane_id).expect("pane resolves");

        feed(prompt("[tmm chat 2026-09-28 03:00] lead: @v warm up"));
        feed(stop("warmed"));
        feed(tool());
        assert_eq!(crate::projects::telemetry::derive(&session, &win, 0).state, "running", "a tool-only turn is open");
        feed(prompt("[tmm chat 2026-09-28 03:01] orchestrator: @v final review please"));
        feed(prompt("[tmm chat 2026-09-28 03:01] builder: [reply] fixed at HEAD"));
        feed(stop("SHIP"));

        // (a) NO input between the interrupt and the Stop. The interrupt is
        // what hub_agent_interrupt does: record the end, then drop the edge.
        feed(prompt("[tmm chat 2026-09-28 03:02] orchestrator: @v start X"));
        crate::projects::telemetry::record_interrupt(&session, &win);
        hub.end_turn(&session, &win);
        assert!(!hub.state.lock().unwrap().reply_targets.contains_key(&window_key(&session, &win)),
            "the end edge cleared the interrupted turn's edge");
        feed(tool());
        feed(stop("stopped after the interrupt"));

        // (a') the same, when an end is recorded but nobody called end_turn
        // (a persisted interrupt replayed after a restart): the epoch still
        // keeps the memo from answering the old requester.
        feed(prompt("[tmm chat 2026-09-28 03:03] orchestrator: @v start W"));
        crate::projects::telemetry::record_interrupt(&session, &win);
        feed(tool());
        feed(stop("stopped after an unseen interrupt"));

        // (b) a [reply] before the Stop.
        feed(prompt("[tmm chat 2026-09-28 03:04] orchestrator: @v start Y"));
        crate::projects::telemetry::record_interrupt(&session, &win);
        feed(tool());
        feed(prompt("[tmm chat 2026-09-28 03:05] builder: [reply] fyi"));
        feed(stop("noted"));

        if adopted {
            let posts = spy.0.lock().unwrap();
            assert_eq!(posts.len(), 5, "{posts:?}");
            assert_eq!(posts[0], vec!["lead".to_string()]);
            assert_eq!(posts[1], vec!["orchestrator".to_string()], "the requester of the tool-only turn gets the final answer");
            assert!(posts[2].is_empty(), "(a) interrupt → tool-only → Stop with no input: nobody, not the interrupted requester: {:?}", posts[2]);
            assert!(posts[3].is_empty(), "(a') an end end_turn never saw: the epoch still answers nobody: {:?}", posts[3]);
            assert!(posts[4].is_empty(), "(b) interrupt → tool → [reply] → Stop: nobody: {:?}", posts[4]);
        } else {
            eprintln!("could not adopt a project — skipped the assertions");
        }
        let _ = std::fs::remove_dir_all(root);
    }

    /// Board #355 review P1-2, through the REAL normalize and no-body fallback:
    /// only a real reply reopens the nudge allowance. A Stop whose reply could not
    /// be had — no session file, a blank body, a session whose file is unreadable
    /// — is no evidence that the agent spoke, so after a nudge was spent it
    /// neither reopens the allowance nor owes a nudge itself; a Stop with real text
    /// does reopen it. Each Stop is read exactly as the consumer reads one
    /// (`normalize_in` over the agent's isolated home, then
    /// `record_notification_with` with the quality it returned).
    #[test]
    fn only_a_real_reply_reopens_a_spent_nudge_through_the_real_fallback() {
        crate::projects::tests::use_test_store();
        use crate::projects::telemetry::{arm_nudge, disarm_nudge, nudge_wait, record_notification_with, record_prompt, NudgeWait};
        let home = crate::config::test_scratch("tmm-quality-home");
        let session_file = |id: &str, rows: Option<&str>| {
            let dir = home.join("sessions").join("297005da4b9f6bd1").join(id);
            std::fs::create_dir_all(&dir).unwrap();
            if let Some(rows) = rows {
                std::fs::write(dir.join("messages.jsonl"), rows).unwrap();
            }
        };
        session_file("sess_empty", Some(r#"{"id":"1","payload":{"type":"assistant","content":"(No assistant response was recorded for the preceding turn. This placeholder was inserted automatically to preserve message alternation — it is not a reply the assistant produced.)","operationType":"Say"}}"#));
        session_file("sess_real", Some(r#"{"id":"2","payload":{"type":"assistant","content":"Posted #48; waiting on the critic.","operationType":"Say"}}"#));
        session_file("sess_unreadable", None); // the directory is there, its messages.jsonl is not
        let (s, w) = (format!("quality-{}", uuid::Uuid::new_v4()), "dev");
        let stop = |payload: Value| {
            record_prompt(&s, w, "[tmm chat 2026-10-15 14:00] lead: @dev go on");
            let envelope = InboxEnvelope { backend: "kiro".into(), pane_id: "%1".into(), payload, tmm_tmux: None, launch: None, settings_rev: None, resolved: None, restore: None, produced: None, path: None, stamp: None };
            let n = normalize_in(&envelope, Some(&home)).unwrap();
            record_notification_with(&s, w, &n.kind, n.quality);
            n.quality
        };
        let body_less = |id: &str| json!({"hook_event_name": "stop", "session_id": id});
        use crate::backends::EndQuality as Q;

        // A nudge was owed, delivered, and spent.
        assert_eq!(stop(body_less("sess_empty")), Q::Empty);
        let token = arm_nudge(&s, w).expect("the first empty end is owed a nudge");
        let NudgeWait::Due(due) = nudge_wait(&s, w, token, 0, 0) else { panic!("due") };
        crate::projects::telemetry::spend_nudge(&s, w, due.run);
        disarm_nudge(&s, w, token);

        // Stops with nothing usable in between: they do not forgive it.
        assert_eq!(stop(body_less("sess_not_there")), Q::Unknown, "no session file at all");
        assert_eq!(stop(json!({"hook_event_name": "stop", "assistant_response": " \n "})), Q::Unknown, "a blank body");
        assert_eq!(stop(body_less("sess_unreadable")), Q::Unknown, "a session whose file cannot be read");
        assert_eq!(stop(body_less("sess_empty")), Q::Empty);
        assert!(arm_nudge(&s, w).is_none(), "spent -> unavailable -> placeholder: no second nudge");

        // A real reply forgives it.
        assert_eq!(stop(body_less("sess_real")), Q::Said);
        assert_eq!(stop(body_less("sess_empty")), Q::Empty);
        assert!(arm_nudge(&s, w).is_some(), "spent -> real reply -> placeholder: one nudge");
        let _ = std::fs::remove_dir_all(home);
    }

    /// Board #355, end to end through the consumer: a kiro Stop whose whole reply
    /// is the CLI's placeholder is recorded on the status (`last_turn_empty`) and
    /// arms the one timer it is owed — that is how the test sees the consumer
    /// reached `stalls`, since an empty end nobody armed would still be armable —
    /// and a Stop with something to say names nothing.
    #[test]
    fn an_empty_stop_reaches_the_status_and_owes_one_nudge() {
        crate::projects::tests::use_test_store();
        let session = format!("tmm-empty-turn-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-empty-turn-ws");
        std::fs::create_dir_all(ws.join(".tmm/agents/v")).unwrap();
        std::fs::write(ws.join(".tmm/agents/v/launch.json"), "{}").unwrap();
        let created = std::process::Command::new("tmux")
            .args(["new-session", "-d", "-s", &session, "-n", "v", "-c", &ws.to_string_lossy(), "sleep 60"])
            .status().map(|s| s.success()).unwrap_or(false);
        if !created {
            eprintln!("no tmux server — skipping");
            return;
        }
        struct KillOnDrop(String, std::path::PathBuf);
        impl Drop for KillOnDrop {
            fn drop(&mut self) {
                let _ = std::process::Command::new("tmux").args(["kill-session", "-t", &format!("={}", self.0)]).stderr(std::process::Stdio::null()).status();
                let _ = std::fs::remove_dir_all(&self.1);
            }
        }
        let _cleanup = KillOnDrop(session.clone(), ws.clone());
        let _ = crate::projects::adopt(&session, Some("empty-turn-test"));
        let pane_id = String::from_utf8(
            std::process::Command::new("tmux").args(["display-message", "-p", "-t", &session, "#{pane_id}"])
                .output().unwrap().stdout,
        ).unwrap().trim().to_string();
        let root = crate::config::test_scratch("tmm-empty-turn-hub");
        let hub = AgentNotificationHub::load_at(root.clone());
        // A reply is owed until a poster records it (#67), and the gateway installs one before it consumes.
        struct Room;
        impl RoomPoster for Room { fn post_final(&self, _s: &str, _a: &str, _end: Option<i64>, _b: &str, _r: &[String]) -> Result<(), String> { Ok(()) } }
        hub.set_room_poster(Arc::new(Room));
        std::fs::create_dir_all(root.join("inbox")).unwrap();
        let mut seq = 0;
        let mut feed = |payload: Value| {
            seq += 1;
            let envelope = json!({ "backend": "kiro", "pane_id": pane_id, "payload": payload });
            std::fs::write(root.join("inbox").join(format!("{seq:03}.json")), serde_json::to_vec(&envelope).unwrap()).unwrap();
            hub.consume_inbox();
        };
        let prompt = |text: &str| json!({ "hook_event_name": "userPromptSubmit", "cwd": ws.to_string_lossy(), "session_id": "c", "prompt": text });
        let stop = |text: &str| json!({ "hook_event_name": "stop", "cwd": ws.to_string_lossy(), "session_id": "c", "assistant_response": text });
        let (_, win, _) = crate::tmux::resolve_pane_id(&pane_id).expect("pane resolves");
        let placeholder = "(No assistant response was recorded for the preceding turn. This placeholder was inserted automatically to preserve message alternation — it is not a reply the assistant produced.)";
        let status = || crate::projects::telemetry::derive(&session, &win, 0);

        feed(prompt("[tmm chat 2026-10-15 13:00] lead: @v keep going"));
        feed(stop(placeholder));
        let empty = status();
        assert_eq!((empty.state.as_str(), empty.detail.as_str()), ("idle", crate::projects::telemetry::EMPTY_DETAIL), "at rest, and it says the turn said nothing");
        assert!(crate::projects::telemetry::arm_nudge(&session, &win).is_none(), "the consumer already armed the one timer this empty end is owed");

        feed(prompt("[tmm chat 2026-10-15 13:10] lead: @v ok?"));
        feed(stop("Done: the gate is green."));
        let said = status();
        assert_eq!((said.state.as_str(), said.detail.as_str()), ("idle", ""), "a turn with something to say names nothing");
        let _ = std::fs::remove_dir_all(root);
    }

    /// Board #422 round 3 through the consumer (S1, C1, the revision-4 cell):
    /// a restored window's envelopes are attributed by its hold and launch.
    /// Before the release, one with no launch or another uuid is dropped (no
    /// fact) — a SessionStart included; this launch's tool call is recorded
    /// under the logical slot while the window still has its placeholder
    /// name, and is the incarnation's first accepted fact; this launch's
    /// prompt is recorded under the slot, opens the reply edge, merges the
    /// window into its slot and releases the hold. After it, a late prompt
    /// with no launch and a late Stop of an old uuid change nothing — no
    /// fact, the edge kept — and this launch's Stop ends the turn and posts
    /// the reply to its requester. A second window's ask of its own launch is
    /// its first accepted fact, and its SessionStart of its own launch
    /// releases it (claude: any source) without becoming a fact.
    #[test]
    fn a_restored_windows_envelopes_are_attributed_by_its_hold_and_launch() {
        use crate::projects::store::{Batch, Checkpoint, Hold, HoldPane, HoldStage, TmuxInstance};
        use crate::projects::telemetry::{derive, held_rows, recent_events, turn_version, PERSIST_IN_TEST, RESTORE_NOT_READY_DETAIL};
        crate::projects::tests::use_test_store();
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "an-422");
        let ws = crate::config::test_scratch("tmm-an422");
        for slot in ["dev", "rev"] {
            let home = ws.join(".tmm/agents").join(slot);
            std::fs::create_dir_all(&home).unwrap();
            std::fs::write(home.join("launch.json"), json!({"backend": "claude", "cmd": "claude"}).to_string()).unwrap();
        }
        let ws = ws.canonicalize().unwrap();
        let batch = uuid::Uuid::new_v4().to_string();
        let session = format!("an422-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        let ph = format!("tmm-r-{batch}-0");
        let cwd = ws.to_string_lossy().to_string();
        server.run(&["new-session", "-d", "-s", &session, "-n", &ph, "-c", &cwd, "sleep 600"]).unwrap();
        server.run(&["new-window", "-d", "-t", &format!("={session}:"), "-n", "rev", "-c", &cwd, "sleep 600"]).unwrap();
        crate::projects::adopt(&session, Some(&session)).expect("adopt");
        let project = crate::projects::project_for_session(&session).unwrap().unwrap().id;
        let socket = crate::projects::restore::socket_key();
        let fmt = "#{window_name}\t#{pane_id}\t#{pane_pid}\t#{window_id}\t#{session_id}\t#{pid}\t#{start_time}";
        let listing = server.run(&["list-panes", "-s", "-t", &format!("={session}:"), "-F", fmt]).unwrap();
        let pane_of = |name: &str| -> HoldPane {
            let line = listing.lines().find(|l| l.starts_with(&format!("{name}\t"))).unwrap();
            let f: Vec<&str> = line.split('\t').collect();
            HoldPane {
                instance: TmuxInstance { socket: socket.clone(), pid: f[5].parse().unwrap(), start_time: f[6].parse().unwrap() },
                session_id: f[4].into(),
                window_id: f[3].into(),
                pane_id: f[1].into(),
                pane_pid: f[2].parse().unwrap(),
            }
        };
        let (dev, rev) = (pane_of(&ph), pane_of("rev"));
        // The restore's own objects: the session and both windows carry its tags.
        server.run(&["set-option", "-w", "-t", &dev.window_id, "@tmm_rw", &format!("{batch}:0")]).unwrap();
        server.run(&["set-option", "-w", "-t", &rev.window_id, "@tmm_rw", &format!("{batch}:1")]).unwrap();
        server.run(&["set-option", "-t", &format!("={session}:"), "@tmm_rs", &batch]).unwrap();
        server.run(&["set-environment", "-t", &format!("={session}:"), "TMM_RESTORE_BATCH", &batch]).unwrap();
        let (l_dev, l_rev) = (uuid::Uuid::new_v4().to_string(), uuid::Uuid::new_v4().to_string());
        let hold = |ord: usize, slot: &str, launch: &str, pane: &HoldPane| Hold {
            socket: socket.clone(),
            project_id: project.clone(),
            batch: batch.clone(),
            ord,
            slot: slot.into(),
            launch: launch.into(),
            stage: HoldStage::Armed,
            pane: Some(pane.clone()),
            since: crate::projects::now(),
            accepted_seq: None,
            not_ready: false,
            reported: false,
            merging: false,
        };
        let unrelated = Batch {
            batch: "b-unrelated".into(),
            socket: format!("{socket}-unrelated"),
            boot_id: None,
            owner_pid: 0, attempt: 0,
            instance: None,
            source: Checkpoint { gen: 0, at: 0, boot_id: None, tmux: None, projects: vec![] },
            closed: None,
            projects: vec![],
        };
        let holds = [hold(0, "dev", &l_dev, &dev), hold(1, "rev", &l_rev, &rev)];
        crate::projects::restore_hold::with_store_for_test(|s| s.open_batch(&unrelated, &holds, "x")).unwrap();
        let stored = |launch: &str| crate::projects::restore_hold::with_store_for_test(|s| s.hold_by_launch(launch)).unwrap().unwrap();

        struct Spy(std::sync::Mutex<Vec<(String, Vec<String>)>>);
        impl RoomPoster for Spy {
            fn post_final(&self, _session: &str, agent: &str, _end: Option<i64>, _body: &str, reply_to: &[String]) -> Result<(), String> {
                self.0.lock().unwrap().push((agent.into(), reply_to.to_vec()));
                Ok(())
            }
        }
        let spy = std::sync::Arc::new(Spy(std::sync::Mutex::new(Vec::new())));
        let root = crate::config::test_scratch("tmm-an422-hub");
        let hub = AgentNotificationHub::load_at(root.clone());
        hub.set_room_poster(spy.clone());
        let n = std::cell::Cell::new(0);
        let feed = |pane: &HoldPane, launch: Option<&str>, payload: Value| {
            n.set(n.get() + 1);
            let mut env = json!({"backend": "claude", "pane_id": pane.pane_id, "payload": payload});
            if let Some(l) = launch {
                env["launch"] = l.into();
            }
            std::fs::write(root.join("inbox").join(format!("{:03}.json", n.get())), serde_json::to_vec(&env).unwrap()).unwrap();
            hub.consume_inbox();
            assert!(inbox_files(&root.join("inbox")).is_empty(), "consumed or dropped, never kept");
        };
        let prompt = |text: &str| json!({"hook_event_name": "UserPromptSubmit", "prompt": text, "session_id": "s1"});
        let stop = json!({"hook_event_name": "Stop", "last_assistant_message": "done and verified", "session_id": "s1"});
        let facts = || recent_events(&session, 0).into_iter().map(|e| (e.window, e.kind)).collect::<Vec<_>>();
        PERSIST_IN_TEST.with(|p| p.set(true));
        let sql = |q: &str| crate::projects::restore_hold::with_store_for_test(|s| s.exec_test_sql(q)).unwrap();
        let kept = |pane: &HoldPane, launch: Option<&str>, payload: Value| {
            n.set(n.get() + 1);
            let mut env = json!({"backend": "claude", "pane_id": pane.pane_id, "payload": payload});
            if let Some(l) = launch {
                env["launch"] = l.into();
            }
            std::fs::write(root.join("inbox").join(format!("{:03}.json", n.get())), serde_json::to_vec(&env).unwrap()).unwrap();
            hub.consume_inbox();
            !inbox_files(&root.join("inbox")).is_empty()
        };

        let other = uuid::Uuid::new_v4().to_string();
        // P1-C: the holds cannot be read — an envelope with no launch is KEPT,
        // never taken as normal; once they read again it is dropped.
        sql(&format!("UPDATE restore_holds SET stage = 'bogus' WHERE launch = '{l_dev}'"));
        assert!(kept(&dev, None, prompt("while the holds cannot be read")), "kept, to be judged again");
        assert!(facts().is_empty());
        sql(&format!("UPDATE restore_holds SET stage = 'armed' WHERE launch = '{l_dev}'"));
        hub.consume_inbox();
        assert!(inbox_files(&root.join("inbox")).is_empty() && facts().is_empty(), "judged once readable: dropped, nothing written");
        feed(&dev, None, prompt("no launch"));
        feed(&dev, Some(&other), prompt("another launch"));
        feed(&dev, None, json!({"hook_event_name": "SessionStart", "source": "startup", "session_id": "s1"}));
        assert!(facts().is_empty(), "nothing of another incarnation is a fact: {:?}", facts());
        assert_eq!(stored(&l_dev).stage, HoldStage::Armed);
        // Past its deadline: idle + restore_not_ready, and a line for it is held.
        crate::projects::restore_hold::with_store_for_test(|s| s.age_hold_for_test(&l_dev, 200)).unwrap();
        crate::projects::restore_hold::tick_not_ready();
        let st = derive(&session, "dev", 0);
        assert_eq!((st.state.as_str(), st.detail.as_str()), ("idle", RESTORE_NOT_READY_DETAIL));
        assert!(crate::projects::delivery::deliver(&session, "dev", &dev.pane_id, "TOKEN-HELD", 0, ""));
        assert_eq!(held_rows(&session, "dev").len(), 1);
        feed(&dev, Some(&l_dev), json!({"hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": {"command": "ls"}, "session_id": "s1"}));
        assert_eq!(facts(), vec![("dev".to_string(), "tool".to_string())], "under the slot's name, not the placeholder's");
        assert!(stored(&l_dev).accepted_seq.is_some(), "the first durably accepted fact of this launch");
        assert_eq!(stored(&l_dev).stage, HoldStage::Armed, "a tool call is not release evidence");
        assert_eq!(derive(&session, "dev", 0).state, "running", "this launch's accepted fact wins at once, with no tick (review P1-A)");
        feed(&dev, Some(&l_dev), prompt("[tmm chat 2026-10-19 10:40] lead: @dev go on"));
        assert_eq!(stored(&l_dev).stage, HoldStage::Released, "a person's prompt of this launch releases");
        let names = server.run(&["list-windows", "-t", &format!("={session}:"), "-F", "#{window_name}"]).unwrap();
        assert!(names.lines().any(|n| n == "dev") && !names.contains(&ph), "merged into its slot: {names}");
        assert!(hub.holds_edge(&session, "dev"), "the prompt opened the slot's reply edge");
        assert_eq!(derive(&session, "dev", 0).state, "running");
        assert_eq!(held_rows(&session, "dev").len(), 1, "the release's flush keeps the line for the open turn's end");
        // Late envelopes of another incarnation after the release (S1, C1).
        let (before, version) = (facts(), turn_version(&session, "dev"));
        feed(&dev, None, prompt("a late prompt with no launch"));
        feed(&dev, Some(&other), stop.clone());
        assert_eq!((facts(), turn_version(&session, "dev")), (before, version), "dropped: no turn fact");
        assert!(hub.holds_edge(&session, "dev") && spy.0.lock().unwrap().is_empty(), "the edge is kept and nothing posted");
        feed(&dev, Some(&l_dev), stop.clone());
        assert_eq!(facts().last(), Some(&("dev".to_string(), "notif".to_string())));
        assert_eq!(spy.0.lock().unwrap().clone(), vec![("dev".to_string(), vec!["lead".to_string()])], "this launch's Stop answers the requester");
        // V6: the listing cannot be read: a launch-less END from the
        // restored pane is kept as Unknown, never written as Normal; judged
        // once readable (a live hold, no launch): dropped.
        let (before, version) = (facts(), turn_version(&session, "dev"));
        crate::projects::restore_hold::LIST_FAILS.with(|f| f.set(true));
        let still = kept(&dev, None, stop.clone());
        crate::projects::restore_hold::LIST_FAILS.with(|f| f.set(false));
        assert!(still, "kept while its pane cannot be checked");
        assert_eq!((facts(), turn_version(&session, "dev")), (before.clone(), version), "nothing written");
        hub.consume_inbox();
        assert!(inbox_files(&root.join("inbox")).is_empty(), "judged once readable: dropped");
        assert_eq!((facts(), turn_version(&session, "dev")), (before, version));
        // P1-C residual (1): attributed to rev's launch, then a replace to a
        // new generation before its facts are written: its END and its TOOL
        // write nothing AND have no effect — the new generation's command row
        // is not stepped, its recovery incident is not confirmed.
        let rev_facts = || facts().into_iter().filter(|(w, _)| w == "rev").count();
        let commands = || crate::projects::restore_hold::with_store_for_test(|s| s.pending_deliveries(&session, Some("rev"))).unwrap().into_iter().filter(|r| r.command.is_some()).count();
        crate::projects::telemetry::record_command_delivery(&session, "rev", "/goal next", "");
        crate::projects::recovery::open_incident_for_test(&session, "rev");
        let (cmd_before, rev_before) = (commands(), rev_facts());
        assert_eq!(cmd_before, 1);
        let mut l_rev = l_rev.clone();
        for event in [stop.clone(), json!({"hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": {"command": "ls"}, "session_id": "s2"})] {
            let (gen, rev_pane, next) = (stored(&l_rev), rev.clone(), uuid::Uuid::new_v4().to_string());
            let installed = next.clone();
            AFTER_ATTRIBUTED.with(|h| {
                *h.borrow_mut() = Some(Box::new(move || {
                    assert!(crate::projects::restore_hold::with_store_for_test(|s| s.install_hold(&gen, &installed, HoldStage::Armed, &rev_pane, crate::projects::now())).unwrap());
                }))
            });
            feed(&rev, Some(&l_rev), event);
            l_rev = next;
            assert_eq!((rev_facts(), commands()), (rev_before, cmd_before), "the old generation's fact wrote nothing and stepped no command row");
            assert_eq!(crate::projects::recovery::incident_confirmed_for_test(&session, "rev"), Some(false), "nor confirmed the new generation's incident");
        }
        assert!(spy.0.lock().unwrap().iter().all(|(w, _)| w != "rev"), "nothing posted for it");
        // rev's current generation: an ask of it is an accepted fact.
        feed(&rev, Some(&l_rev), json!({"hook_event_name": "Notification", "notification_type": "permission_prompt", "message": "allow?", "session_id": "s2"}));
        assert!(stored(&l_rev).accepted_seq.is_some(), "an ask of this launch is an accepted fact too");
        assert_eq!(rev_facts(), rev_before + 1);
        feed(&rev, Some(&other), json!({"hook_event_name": "SessionStart", "source": "startup", "session_id": "s2"}));
        assert_eq!(stored(&l_rev).stage, HoldStage::Armed, "another launch's SessionStart is no evidence");
        // P1-C: its release cannot be written: the one SessionStart is kept,
        // and it releases once the store takes the write.
        sql("CREATE TEMP TRIGGER an422 BEFORE UPDATE ON restore_holds BEGIN SELECT RAISE(ABORT, 'disk full'); END;");
        assert!(kept(&rev, Some(&l_rev), json!({"hook_event_name": "SessionStart", "source": "startup", "session_id": "s2"})), "kept for a retry");
        assert_eq!(stored(&l_rev).stage, HoldStage::Armed);
        sql("DROP TRIGGER an422;");
        // P1-C residual (2): attributed, then the release's own listing
        // fails: kept again (cannot verify now), and completed on recovery.
        AFTER_ATTRIBUTED.with(|h| *h.borrow_mut() = Some(Box::new(|| crate::projects::restore_hold::LIST_FAILS.with(|f| f.set(true)))));
        hub.consume_inbox();
        crate::projects::restore_hold::LIST_FAILS.with(|f| f.set(false));
        assert!(!inbox_files(&root.join("inbox")).is_empty(), "release unverifiable: the SessionStart is kept");
        assert_eq!(stored(&l_rev).stage, HoldStage::Armed);
        hub.consume_inbox();
        assert!(inbox_files(&root.join("inbox")).is_empty());
        assert_eq!(stored(&l_rev).stage, HoldStage::Released);
        assert_eq!(rev_facts(), rev_before + 1, "a SessionStart is never a turn fact");
        // The STAGE ruling's non-degradation clause (the reviewer's
        // interleaving): dev's envelope of its launch is checked, then — before
        // its attribution — an ordinary restart kills dev's pane, retires its
        // released row and starts a new CLI with no hold. The old envelope
        // writes nothing for the new incarnation; the new CLI's own
        // launch-less prompt is ordinary.
        let (before, version) = (facts(), turn_version(&session, "dev"));
        let edge = hub.holds_edge(&session, "dev");
        let (s2, old_wid, cwd2) = (session.clone(), dev.window_id.clone(), cwd.clone());
        let new_pane = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
        let np = new_pane.clone();
        let socket2 = socket.clone();
        AFTER_CHECKED.with(|h| {
            *h.borrow_mut() = Some(Box::new(move || {
                crate::tmux::run_tmux_on(Some(&socket2), &["kill-window", "-t", &old_wid]).unwrap();
                let pane = crate::tmux::run_tmux_on(Some(&socket2), &["new-window", "-d", "-t", &format!("={s2}:"), "-n", "dev", "-c", &cwd2, "-P", "-F", "#{pane_id}", "sleep 600"]).unwrap().trim().to_string();
                assert_eq!(crate::projects::restore_hold::before_launch(&s2, "dev", &pane), Ok(crate::projects::restore_hold::Launch::NoHold), "an ordinary restart");
                *np.borrow_mut() = pane;
            }))
        });
        feed(&dev, Some(&l_dev), prompt("[tmm chat 2026-10-19 13:00] lead: @dev an old incarnation's prompt"));
        assert!(crate::projects::restore_hold::with_store_for_test(|s| s.hold_by_launch(&l_dev)).unwrap().is_none(), "the released row was retired");
        assert_eq!((facts(), turn_version(&session, "dev"), hub.holds_edge(&session, "dev")), (before.clone(), version, edge), "the old prompt wrote nothing for the new slot");
        let fresh = HoldPane { pane_id: new_pane.borrow().clone(), ..dev.clone() };
        feed(&fresh, None, prompt("the new CLI's own prompt"));
        assert!(facts().len() > before.len() && facts().last() == Some(&("dev".to_string(), "prompt".to_string())), "an ordinary prompt of the new CLI: {:?}", facts());
        PERSIST_IN_TEST.with(|p| p.set(false));
        let _ = std::fs::remove_dir_all(root);
        let _ = std::fs::remove_dir_all(ws);
    }

    /// kimi end to end (board #224), the three edges claude's review asked
    /// to see pinned rather than described: (1) a turn-start whose `prompt`
    /// is an ARRAY of parts opens the same turn — the same reply targets — as
    /// the string shape; (2) a bodiless `Stop` posts the reply read from THIS
    /// agent's wire (`managed_home` by name — a sibling kimi home holding the
    /// same session id is never read); (3) an `Interrupt` with no text in the
    /// turn CLOSES the turn — the edge is consumed, telemetry records the end,
    /// nothing is posted — instead of pinning the agent at `working`.
    #[test]
    fn kimi_array_prompt_bodiless_stop_and_interrupt_are_turn_edges() {
        crate::projects::tests::use_test_store();
        let session = format!("tmm-kimi-{}", std::process::id());
        let ws = crate::config::test_scratch("tmm-kimi-ws");
        let seed_home = |name: &str, reply: &str| {
            let home = ws.join(".tmm/agents").join(name);
            let kimi = home.join("kimi");
            let sdir = kimi.join("sessions/wd_x_000000000000/session_abc");
            std::fs::create_dir_all(sdir.join("agents/main")).unwrap();
            std::fs::write(home.join("launch.json"), "{}").unwrap();
            std::fs::write(
                kimi.join("session_index.jsonl"),
                format!("{}\n", json!({"sessionId":"session_abc","sessionDir":sdir.to_string_lossy(),"workDir":ws.to_string_lossy()})),
            )
            .unwrap();
            std::fs::write(
                sdir.join("agents/main/wire.jsonl"),
                format!(
                    "{}\n{}\n",
                    r#"{"type":"turn.prompt","input":[{"type":"text","text":"fix it"}]}"#,
                    json!({"message":{"message":{"role":"assistant","content":[{"type":"think","think":"…"},{"type":"text","text":reply}]}},"type":"agent.message.appended"})
                ),
            )
            .unwrap();
            sdir.join("agents/main/wire.jsonl")
        };
        let k1_wire = seed_home("k1", "Fixed it: the test assumed a fast disk.");
        seed_home("k2", "DECOY — k2's answer must never be read for k1.");
        let created = std::process::Command::new("tmux")
            .args(["new-session", "-d", "-s", &session, "-n", "k1", "-c", &ws.to_string_lossy(), "sleep 60"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !created {
            eprintln!("no tmux server — skipping");
            return;
        }
        let adopted = crate::projects::adopt(&session, Some("kimi-test")).is_ok();
        let pane_id = String::from_utf8(
            std::process::Command::new("tmux")
                .args(["display-message", "-p", "-t", &session, "#{pane_id}"])
                .output().unwrap().stdout,
        ).unwrap().trim().to_string();

        struct Spy(std::sync::Mutex<Vec<(String, String, Vec<String>)>>);
        impl RoomPoster for Spy {
            fn post_final(&self, _session: &str, agent: &str, _end: Option<i64>, body: &str, reply_to: &[String]) -> Result<(), String> {
                self.0.lock().unwrap().push((agent.into(), body.into(), reply_to.to_vec()));
                Ok(())
            }
        }
        let spy = std::sync::Arc::new(Spy(std::sync::Mutex::new(Vec::new())));
        let root = crate::config::test_scratch("tmm-kimi-hub");
        let hub = AgentNotificationHub::load_at(root.clone());
        hub.set_room_poster(spy.clone());
        std::fs::create_dir_all(root.join("inbox")).unwrap();
        let drop = |name: &str, payload: Value| {
            std::fs::write(
                root.join("inbox").join(name),
                serde_json::to_vec(&json!({"backend": "kimi", "pane_id": pane_id, "payload": payload})).unwrap(),
            )
            .unwrap();
        };
        // The measured 2.0.2 shapes: the prompt as parts, the Stop without text.
        let line = "[tmm chat 2026-09-20 14:00] lead: @k1 fix it";
        drop("1-prompt.json", json!({"hook_event_name":"UserPromptSubmit","session_id":"session_abc","cwd":ws.to_string_lossy(),
            "client_type":"kimi_code_cli","prompt":[{"type":"text","text":line}],"is_steer":false}));
        drop("2-stop.json", json!({"hook_event_name":"Stop","session_id":"session_abc","cwd":ws.to_string_lossy(),
            "client_type":"kimi_code_cli","stop_hook_active":false}));
        hub.consume_inbox();

        if adopted {
            let (_, win, _) = crate::tmux::resolve_pane_id(&pane_id).expect("pane resolves");
            assert_eq!(win, "k1");
            {
                let posts = spy.0.lock().unwrap();
                assert_eq!(posts.len(), 1, "one final answer: {posts:?}");
                let (agent, body, reply_to) = &posts[0];
                assert_eq!(agent, "k1");
                assert_eq!(body, "Fixed it: the test assumed a fast disk.", "read from k1's wire, not k2's");
                assert_eq!(reply_to, &vec!["lead".to_string()], "the array prompt routed exactly like the string shape");
            }
            assert_eq!(reply_targets("", line), vec!["lead"], "the string shape, for comparison");
            let prompt = crate::projects::telemetry::recent_events(&session, 0)
                .into_iter()
                .find(|e| e.kind == "prompt")
                .expect("the flattened prompt is the transcript's input half");
            assert_eq!(prompt.text, line);

            // A second turn, interrupted before any text: the wire gains only
            // the prompt row; Escape fires `Interrupt` in place of `Stop`.
            let mut wire = std::fs::OpenOptions::new().append(true).open(&k1_wire).unwrap();
            use std::io::Write;
            writeln!(wire, r#"{{"type":"turn.prompt","input":[{{"type":"text","text":"sleep 40"}}]}}"#).unwrap();
            drop("3-prompt.json", json!({"hook_event_name":"UserPromptSubmit","session_id":"session_abc","cwd":ws.to_string_lossy(),
                "prompt":[{"type":"text","text":"[tmm chat 2026-09-20 14:01] lead: @k1 run sleep 40"}]}));
            drop("4-interrupt.json", json!({"hook_event_name":"Interrupt","session_id":"session_abc","cwd":ws.to_string_lossy(),
                "turn_id":2,"reason":"cancelled"}));
            hub.consume_inbox();
            assert_eq!(spy.0.lock().unwrap().len(), 1, "an interrupted turn with no text posts nothing — and never an older answer");
            assert!(hub.take_reply_targets(&session, "k1").is_empty(), "the edge was consumed: the turn is closed, not left running");
            let last_notif = crate::projects::telemetry::recent_events(&session, 0)
                .into_iter()
                .rev()
                .find(|e| e.kind == "notif")
                .expect("the turn end is recorded");
            assert_eq!(last_notif.text, "completed", "Interrupt closes the turn like Stop");
        } else {
            eprintln!("could not adopt a project — skipped the assertions");
        }

        let _ = std::process::Command::new("tmux").args(["kill-session", "-t", &session]).status();
        let _ = std::fs::remove_dir_all(&ws);
        let _ = std::fs::remove_dir_all(root);
    }

    /// A managed dsh agent for real, minus the model (board #404): a pane
    /// running the rendered dsh shell; the generated plugin under node as a
    /// stand-in dsh that replays one ROOT turn whose prompt is its task and
    /// waits for `release-<n>`; the REAL notify helper behind a gate whose
    /// behaviour for the next envelopes of a kind is the file `mode-prompt` /
    /// `mode-stop`, one mode per line, each line consumed by one envelope:
    /// `fail` (exit 1, nothing published),
    /// `hold` (1.5 s, inside the plugin's 3 s bound), `hang` (10 s, past every
    /// bound), `late` (fail now, publish 4 s later from a child that outlives
    /// the invoker); this inbox and its hub; `deliver_chat_line`. Like dsh,
    /// the stand-in AWAITS the plugin's `apply` before the turn opens
    /// (`applied-<n>` once it returned); `factory-hold` keeps the fake
    /// message factory loading until `factory-go` (board #410).
    struct DshRig {
        ws: PathBuf,
        root: PathBuf,
        hub: AgentNotificationHub,
        spy: std::sync::Arc<RigSpy>,
        session: String,
        target: String,
        adopted_from: String,
        /// The pane's process, read once the pane exists and verified as the
        /// leader of its own session (review P1-B): what the drop waits
        /// for, and the only thing it may SIGKILL. `Err` says why it is not
        /// known, and then the drop keeps the workspace.
        shell: Result<u32, String>,
        /// How the drop observes that session (`pgrep -s`), and its wait
        /// before the SIGKILL and after it; fixtures replace both.
        observe: fn(u32) -> Liveness,
        budget: std::time::Duration,
    }

    /// What an observation of the rig's process session can say. Only
    /// `Gone` lets the drop remove what those processes might still write.
    #[derive(Debug, Clone, PartialEq)]
    enum Liveness {
        Alive,
        Gone,
        Unknown(String),
    }

    /// `pgrep -s <sid>`: 0 = a process is in it, 1 = none, anything else
    /// (or no pgrep at all) = not known.
    fn pgrep_session(sid: u32) -> Liveness {
        session_liveness("pgrep", sid)
    }

    /// `pgrep_session` with the program named, so the fixtures run the real
    /// mapping against a program that is missing or exits 2 (validator C6/C7).
    fn session_liveness(pgrep: &str, sid: u32) -> Liveness {
        match std::process::Command::new(pgrep).args(["-s", &sid.to_string()]).output() {
            Err(e) => Liveness::Unknown(format!("pgrep did not run: {e}")),
            Ok(o) => match o.status.code() {
                Some(0) => Liveness::Alive,
                Some(1) => Liveness::Gone,
                code => Liveness::Unknown(format!("pgrep -s {sid} exited {code:?}: {}", String::from_utf8_lossy(&o.stderr).trim())),
            },
        }
    }

    /// Wait up to `budget` for `Gone`; still alive then, `kill` once and
    /// wait as long again. The answer is the last observation.
    fn settle(observe: impl FnMut() -> Liveness, kill: impl FnOnce(), budget: std::time::Duration) -> Liveness {
        settle_on(&RealClock, observe, kill, budget)
    }

    /// The time `settle` reads and spends (#421 review): the wall clock in
    /// the drop, a simulated one in the fixtures, so a budget's expiry is
    /// decided by the simulation and never by the host's scheduling.
    trait RigClock {
        fn now(&self) -> std::time::Instant;
        fn sleep(&self, d: std::time::Duration);  // wait: the rig clock step: real for the drop, simulated in the fixtures
    }
    struct RealClock;
    impl RigClock for RealClock {
        fn now(&self) -> std::time::Instant {
            std::time::Instant::now()
        }
        fn sleep(&self, d: std::time::Duration) {  // wait: RealClock spends d on the wall clock
            std::thread::sleep(d)  // wait: the real clock spends d on the wall clock (the drop)
        }
    }

    fn settle_on(clock: &dyn RigClock, mut observe: impl FnMut() -> Liveness, kill: impl FnOnce(), budget: std::time::Duration) -> Liveness {
        let wait = |observe: &mut dyn FnMut() -> Liveness| {
            let deadline = clock.now() + budget;
            loop {
                let seen = observe();
                if seen == Liveness::Gone || clock.now() >= deadline {
                    return seen;
                }
                clock.sleep(std::time::Duration::from_millis(50));  // wait: the next liveness read through the rig clock, every 50 ms within the settle budget
            }
        };
        match wait(&mut observe) {
            Liveness::Alive => {
                kill();
                wait(&mut observe)
            }
            seen => seen,
        }
    }

    /// The rig's room: records each post; `fail` posts are refused first
    /// (a room write that failed), one per call.
    struct RigSpy(std::sync::Mutex<Vec<(String, String, Vec<String>)>>, std::sync::atomic::AtomicUsize);
    impl RoomPoster for RigSpy {
        fn post_final(&self, _session: &str, agent: &str, _end: Option<i64>, body: &str, reply_to: &[String]) -> Result<(), String> {
            use std::sync::atomic::Ordering;
            if self.1.fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1)).is_ok() {
                return Err("room write failed".into());
            }
            self.0.lock().unwrap().push((agent.into(), body.into(), reply_to.to_vec()));
            Ok(())
        }
    }

    struct RigParts {
        ws: PathBuf,
        root: PathBuf,
        hub: AgentNotificationHub,
        spy: std::sync::Arc<RigSpy>,
        zsh: PathBuf,
        bin: PathBuf,
        zdot: PathBuf,
        dsh_home: PathBuf,
    }

    impl DshRig {
        fn start() -> Option<DshRig> {
            Self::start_in("queue")
        }
        /// The rig with the given input mode (board #410) rendered into the
        /// agent's recipe and home, as spawn does.
        /// Everything but the pane: the workspace with its generated dsh
        /// home (plugin, zshenv, zshrc wired to the production notify
        /// helper), the fake `dsh` loop, the hub and its room.
        fn materialize(mode: &str) -> Option<RigParts> {
            use crate::backends::dsh::tests::which;
            crate::projects::tests::use_test_store();
            let (zsh, node) = (which("zsh")?, which("node")?);
            let ws_raw = crate::config::test_scratch("tmm-dsh-e2e");
            std::fs::create_dir_all(&ws_raw).unwrap();
            let ws = ws_raw.canonicalize().unwrap();
            let home = ws.join(".tmm/agents/d1");
            let (dsh_home, zdot, bin) = (home.join("dsh"), home.join("zsh"), ws.join("bin"));
            for d in [&dsh_home, &zdot, &bin] {
                std::fs::create_dir_all(d).unwrap();
            }
            std::fs::write(home.join("launch.json"), json!({"backend": "dsh", "input_mode": mode, "cmd": "x"}).to_string()).unwrap();
            std::fs::create_dir_all(dsh_home.join("tmm")).unwrap();
            std::fs::write(dsh_home.join("tmm/input_mode"), format!("{mode}\n")).unwrap();
            // dsh's message factory where the plugin looks for it: next to
            // the program it runs as (`realpath(argv[1])`, here driver.mjs).
            // Same contract as @deepseek-ai/dsh-llm's createUserMessage: a
            // fresh id, role user, frozen. With `factory-hold` its module
            // finishes loading only once `factory-go` exists (review P1-C).
            let llm = ws.join("node_modules/@deepseek-ai/dsh-llm");
            std::fs::create_dir_all(llm.join("lib")).unwrap();
            std::fs::write(llm.join("package.json"), r#"{"name":"@deepseek-ai/dsh-llm","version":"0.0.0-fake","type":"module","exports":{".":{"default":"./lib/index.js"}}}"#).unwrap();
            std::fs::write(
                llm.join("lib/index.js"),
                format!(
                    "import {{ randomUUID }} from 'node:crypto'\nimport fs from 'node:fs'\nconst dir = {dir}\n\
                     if (fs.existsSync(`${{dir}}/factory-hold`)) {{ fs.writeFileSync(`${{dir}}/factory-waiting`, ''); while (!fs.existsSync(`${{dir}}/factory-go`)) await new Promise((r) => setTimeout(r, 30)) }}\n\
                     export function createUserMessage(input) {{ return Object.freeze({{ ...input, id: randomUUID(), role: 'user' }}) }}\n",
                    dir = serde_json::to_string(&ws.to_string_lossy()).unwrap(),
                ),
            )
            .unwrap();
            let root = crate::config::test_scratch("tmm-dsh-hub");
            let hub = AgentNotificationHub::load_at(root.clone());
            hub.ensure_helper().unwrap();
            let spy = std::sync::Arc::new(RigSpy(std::sync::Mutex::new(Vec::new()), std::sync::atomic::AtomicUsize::new(0)));
            hub.set_room_poster(spy.clone());
            let q = |p: &Path| crate::shell::quote_always(&p.to_string_lossy());
            // Without its trailing `# marker` comment, which would swallow the
            // rest of a line it is embedded in.
            let full = hub.helper_command("dsh");
            let helper = full.split(" # ").next().unwrap().to_string();
            std::fs::write(
                ws.join("notify.sh"),
                format!(
                    "p=$(cat)\nkind=other\ncase \"$p\" in *UserPromptSubmit*) kind=prompt ;; *'\"Stop\"'*) kind=stop ;; esac\n\
                     f={ws}/mode-$kind\nm=$(head -n 1 $f 2>/dev/null)\n[ -e $f ] && {{ tail -n +2 $f > $f.n; mv $f.n $f; [ -s $f ] || rm -f $f; }}\n\
                     case \"$m\" in\n  hold) sleep 1.5 ;;\n  gate) : > {ws}/held-$kind; i=0; while [ ! -e {ws}/go-$kind ] && [ $i -lt 50 ]; do sleep 0.05; i=$((i+1)); done; [ -e {ws}/go-$kind ] || {{ : > {ws}/gate-expired-$kind; exit 1; }}; : > {ws}/released-$kind ;;\n  hang) sleep 10 ;;\n  fail) exit 1 ;;\n  late) ( sleep 4; printf '%s\\n' \"$p\" | {helper} ) >/dev/null 2>&1 & exit 1 ;;\nesac\n\
                     printf '%s\\n' \"$p\" | {helper}\n",
                    ws = q(&ws),
                ),
            )
            .unwrap();
            let notify = format!("/bin/sh {}", q(&ws.join("notify.sh")));
            let plugin = dsh_home.join("plugins/tmm-telemetry/index.mjs");
            std::fs::create_dir_all(plugin.parent().unwrap()).unwrap();
            std::fs::write(&plugin, crate::backends::dsh::plugin_js(&notify)).unwrap();
            std::fs::write(zdot.join(".zshenv"), crate::backends::dsh::zshenv()).unwrap();
            std::fs::write(zdot.join(".zshrc"), crate::backends::dsh::zshrc(&notify)).unwrap();
            std::fs::write(
                ws.join("driver.mjs"),
                format!(
                    "import * as p from {plugin}\nimport fs from 'node:fs'\nconst dir = {dir}\n\
                     const task = process.argv[process.argv.indexOf('--') + 1]\n\
                     const n = fs.readdirSync(dir).filter((f) => f.startsWith('task-')).length + 1\n\
                     fs.writeFileSync(`${{dir}}/.task-${{n}}`, task); fs.renameSync(`${{dir}}/.task-${{n}}`, `${{dir}}/task-${{n}}`)\n\
                     let h\nconst root = {{ header: {{ id: 'session-e2e-1' }} }}\n\
                     process.on('SIGINT', () => process.exit(130))\n\
                     const queued = [], seen = new Set(), steered = []\n\
                     const agent = {{ session: root, steer(m) {{ if (m?.role !== 'user' || typeof m.id !== 'string' || m.source?.kind !== 'user' || seen.has(m.id) || !Object.isFrozen(m)) throw new Error('not a UserMessage'); seen.add(m.id); queued.push(m) }} }}\n\
                     await p.apply({{ on: (e, f) => {{ if (e === 'session/event') h = f }}, get: (k) => (k === 'agents' ? {{ roots: () => [agent] }} : undefined) }}, {{}})\n\
                     fs.writeFileSync(`${{dir}}/applied-${{n}}`, '')\n\
                     while (fs.existsSync(`${{dir}}/coldstart`) && !fs.existsSync(`${{dir}}/started-${{n}}`)) await new Promise((r) => setTimeout(r, 30))\n\
                     h(root, {{ type: 'turn/start', data: {{ turn: n }} }})\n\
                     h(root, {{ type: 'user/message', data: {{ role: 'user', source: {{ kind: 'user' }}, content: [{{ type: 'text', text: task }}] }} }})\n\
                     const t = setInterval(() => {{ while (queued.length) {{ const m = queued.shift(); steered.push(m.content[0].text); fs.writeFileSync(`${{dir}}/.steer-${{n}}`, m.content[0].text); fs.renameSync(`${{dir}}/.steer-${{n}}`, `${{dir}}/steer-${{n}}-${{steered.length}}`); h(root, {{ type: 'user/message', data: m }}) }}\n\
                     if (fs.existsSync(`${{dir}}/release-${{n}}`)) {{ clearInterval(t)\n\
                     h(root, {{ type: 'assistant/message', data: {{ message: {{ role: 'assistant', content: [{{ type: 'text', text: steered.length ? `done ${{n}} +${{steered.join(' | ')}}` : `done ${{n}}` }}] }} }} }})\n\
                     h(root, {{ type: 'turn/end', data: {{ turn: n, reason: {{ kind: 'completed' }} }} }})\n\
                     fs.writeFileSync(`${{dir}}/ended-${{n}}`, String(process.pid))\n\
                     const bye = setInterval(() => {{ if (!fs.existsSync(`${{dir}}/linger`) || fs.existsSync(`${{dir}}/exit-${{n}}`)) {{ clearInterval(bye); process.exit(0) }} }}, 30) }} }}, 30)\n",
                    plugin = serde_json::to_string(&plugin.to_string_lossy()).unwrap(),
                    dir = serde_json::to_string(&ws.to_string_lossy()).unwrap(),
                ),
            )
            .unwrap();
            // `dsh --version` is the shell's proof the binary runs (board #53): answered, not a turn.
            std::fs::write(bin.join("dsh"), format!("#!/bin/sh\n[ \"$1\" = --version ] && {{ echo 'dsh 0.2.0-fake'; exit 0; }}\nexec {} {} \"$@\"\n", q(&node), q(&ws.join("driver.mjs")))).unwrap();
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(bin.join("dsh"), std::fs::Permissions::from_mode(0o755)).unwrap();
            Some(RigParts { ws, root, hub, spy, zsh, bin, zdot, dsh_home })
        }

        fn start_in(mode: &str) -> Option<DshRig> {
            use crate::backends::dsh::tests::{pane_id, wait_for};
            let RigParts { ws, root, hub, spy, zsh, bin, zdot, dsh_home } = Self::materialize(mode)?;
            let q = |p: &Path| crate::shell::quote_always(&p.to_string_lossy());
            let session = format!("tmm-dsh-e2e-{}", &uuid::Uuid::new_v4().to_string()[..8]);
            let cmd = format!(
                "env -i HOME={} TERM=xterm-256color LANG=C.UTF-8 TMUX_PANE=\"$TMUX_PANE\" PATH={}:/usr/bin:/bin ZDOTDIR={} DSH_HOME={} {} -i",
                q(&ws), q(&bin), q(&zdot), q(&dsh_home), q(&zsh)
            );
            if crate::tmux::run_tmux(&["new-session", "-d", "-s", &session, "-n", "d1", "-c", &ws.to_string_lossy(), &cmd]).is_err() {
                let _ = std::fs::remove_dir_all(&ws);
                return None;
            }
            let before = crate::tmux::run_tmux(&["list-panes", "-s", "-t", &session, "-F", "#{window_index}:#{pane_current_path}|#{session_path}"]).unwrap_or_else(|e| format!("unreadable: {e}"));
            let adopted = crate::projects::adopt(&session, Some(&session)).expect("adopt the scratch session as a project");
            // What the adoption saw (board #421): the pane cwds read just
            // before it, and the path it stored.
            let adopted_from = format!("panes_before=[{}] stored={}", before.trim(), adopted["project"]["path"]);
            let target = pane_id(&session);
            let shell = crate::tmux::run_tmux(&["display-message", "-p", "-t", &target, "#{pane_pid}"])
                .and_then(|s| s.trim().parse::<u32>().map_err(|e| format!("pane_pid {s:?}: {e}")))
                .and_then(|pid| match unsafe { libc::getsid(pid as libc::pid_t) } {
                    sid if sid == pid as libc::pid_t => Ok(pid),
                    sid => Err(format!("pane pid {pid} does not lead its own session (getsid = {sid})")),
                });
            let rig = DshRig { ws, root, hub, spy, session, target, adopted_from, shell, observe: pgrep_session, budget: std::time::Duration::from_secs(5) };
            wait_for("the dsh prompt", 15, || rig.ready());
            Some(rig)
        }
        /// The rig launched through the PRODUCTION restart door (board #422
        /// round 3, H2 review P2): the slot `d1` has a restore hold, and
        /// `up_agent` creates its window, installs the hold's next
        /// generation and types the recipe's line — `TMM_LAUNCH=<uuid> …
        /// exec zsh -i`, sourced into the pane's own shell — so the managed
        /// zsh, its readiness files and its hooks get the uuid the way a
        /// restored dsh does. Returns the rig and that launch.
        fn start_restored(mode: &str) -> Option<(DshRig, String)> {
            use crate::backends::dsh::tests::wait_for;
            let RigParts { ws, root, hub, spy, zsh, bin, zdot, dsh_home } = Self::materialize(mode)?;
            let home = ws.join(".tmm/agents/d1");
            let path = format!("{}:{}:/usr/bin:/bin", bin.display(), zsh.parent().unwrap().display());
            let recipe = json!({
                "backend": "dsh", "input_mode": mode, "cmd": crate::backends::dsh::LAUNCH,
                "env": [["ZDOTDIR", zdot.to_string_lossy()], ["DSH_HOME", dsh_home.to_string_lossy()], ["PATH", path]],
            });
            std::fs::write(home.join("launch.json"), recipe.to_string()).unwrap();
            let session = format!("tmm-dsh-rs-{}", &uuid::Uuid::new_v4().to_string()[..8]);
            let outer = format!("env -i HOME={} TERM=xterm-256color LANG=C.UTF-8 PS1='outer$ ' /bin/sh", crate::shell::quote_always(&ws.to_string_lossy()));
            if crate::tmux::run_tmux(&["new-session", "-d", "-s", &session, "-n", "outer", "-c", &ws.to_string_lossy(), &outer]).is_err() {
                let _ = std::fs::remove_dir_all(&ws);
                return None;
            }
            // The window `up` makes runs a plain shell, as on a host whose login shell is sh.
            crate::tmux::run_tmux(&["set-option", "-t", &format!("={session}:"), "default-shell", "/bin/sh"]).unwrap();
            let adopted = crate::projects::adopt(&session, Some(&session)).expect("adopt the scratch session as a project");
            let adopted_from = format!("stored={}", adopted["project"]["path"]);
            let project = crate::projects::project_for_session(&session).unwrap().unwrap();
            let mut slots = crate::projects::restore_hold::with_store_for_test(|s| s.slots(&project.id)).unwrap();
            slots.push(crate::projects::store::Slot {
                id: None,
                ord: slots.len() as i64,
                window_name: "d1".into(),
                cwd: String::new(),
                kind: crate::projects::store::SlotKind::Agent,
                command: Some("dsh".into()),
                auto_run: true,
                agent_session_id: None,
                first_seen_at: 1,
                settled_at: Some(1),
            });
            crate::projects::restore_hold::with_store_for_test(|s| s.replace_slots(&project.id, &slots)).unwrap();
            let socket = crate::projects::restore::socket_key();
            let planned = crate::projects::store::Hold {
                socket: socket.clone(),
                project_id: project.id.clone(),
                batch: format!("b-{session}"),
                ord: 0,
                slot: "d1".into(),
                launch: uuid::Uuid::new_v4().to_string(),
                stage: crate::projects::store::HoldStage::Planned,
                pane: None,
                since: crate::projects::now(),
                accepted_seq: None,
                not_ready: false,
                reported: false,
                merging: false,
            };
            let unrelated = crate::projects::store::Batch {
                batch: planned.batch.clone(),
                socket: format!("{socket}-unrelated"),
                boot_id: None,
                owner_pid: 0, attempt: 0,
                instance: None,
                source: crate::projects::store::Checkpoint { gen: 0, at: 0, boot_id: None, tmux: None, projects: vec![] },
                closed: None,
                projects: vec![],
            };
            crate::projects::restore_hold::with_store_for_test(|s| s.open_batch(&unrelated, &[planned], "x")).unwrap();
            let r = crate::projects::up_agent(&project.id, "d1").unwrap().expect("the slot");
            assert_eq!((r.status, r.error.as_deref()), ("created", None), "{r:?}");
            let hold = crate::projects::restore_hold::with_store_for_test(|s| s.project_holds(&socket, &project.id)).unwrap().pop().expect("its generation");
            let target = crate::tmux::find_window_by_name(&session, "d1").expect("d1's pane");
            assert_eq!(hold.pane.as_ref().map(|p| p.pane_id.clone()), Some(target.clone()), "the generation is bound to the pane typed into");
            let shell = crate::tmux::run_tmux(&["display-message", "-p", "-t", &target, "#{pane_pid}"])
                .and_then(|s| s.trim().parse::<u32>().map_err(|e| format!("pane_pid {s:?}: {e}")))
                .and_then(|pid| match unsafe { libc::getsid(pid as libc::pid_t) } {
                    sid if sid == pid as libc::pid_t => Ok(pid),
                    sid => Err(format!("pane pid {pid} does not lead its own session (getsid = {sid})")),
                });
            let rig = DshRig { ws, root, hub, spy, session, target, adopted_from, shell, observe: pgrep_session, budget: std::time::Duration::from_secs(5) };
            wait_for("the managed dsh prompt", 20, || rig.ready());
            Some((rig, hold.launch))
        }
        fn ready(&self) -> bool {
            crate::tmux::capture_pane_plain(&self.target, Some(20)).unwrap_or_default().contains(crate::backends::dsh::READY_MARKER)
        }
        /// What a gateway restart does to the hub: a new one over the same
        /// inbox, its memory empty.
        fn restart_gateway(&mut self) {
            self.hub = AgentNotificationHub::load_at(self.root.clone());
            self.hub.set_room_poster(self.spy.clone());
        }
        fn mode(&self, kind: &str, mode: Option<&str>) {
            let f = self.ws.join(format!("mode-{kind}"));
            match mode {
                Some(m) => std::fs::write(f, m).unwrap(),
                None => {
                    let _ = std::fs::remove_file(f);
                }
            }
        }
        fn release(&self, n: usize) {
            std::fs::write(self.ws.join(format!("release-{n}")), "").unwrap();
        }
        /// The runs started so far. The stand-in writes each `task-<n>` (and
        /// each `steer-<n>-<k>`) under a dot name and renames it into place
        /// (board #421: a count was observed and the file read empty), so a
        /// wait on this count observes the same fact `task(n)` reads.
        fn tasks(&self) -> usize {
            std::fs::read_dir(&self.ws).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().starts_with("task-")).count()
        }
        fn task(&self, n: usize) -> String {
            std::fs::read_to_string(self.ws.join(format!("task-{n}"))).unwrap()
        }
        fn inbox(&self) -> Vec<Value> {
            inbox_files(&self.root.join("inbox"))
                .iter()
                .map(|f| serde_json::from_str::<Value>(&std::fs::read_to_string(f).unwrap()).unwrap()["payload"].clone())
                .collect()
        }
        /// Every inbox file is named by its own payload's sequence
        /// (`<secs>-<seq, 20 digits>-<pid>.json`): a publisher that lost the
        /// number (a record it could not parse) writes an unsequenced name,
        /// whose ORDER is only wrong when no second boundary falls between
        /// two writes — so the order alone pins it only sometimes. The name
        /// pins it on every run.
        fn assert_numbered_names(&self) {
            for f in inbox_files(&self.root.join("inbox")) {
                let name = f.file_stem().unwrap().to_string_lossy().to_string();
                let payload = serde_json::from_str::<Value>(&std::fs::read_to_string(&f).unwrap()).unwrap()["payload"].clone();
                let seq = payload["tmm_seq"].as_u64().unwrap_or_else(|| panic!("{name}: no tmm_seq in {payload}"));
                let parts: Vec<&str> = name.split('-').collect();
                assert_eq!(parts.len(), 3, "{name}: an unsequenced name for tmm_seq {seq}");
                assert_eq!(parts[1], format!("{seq:020}"), "{name}: named by another number than its tmm_seq {seq}");
            }
        }
        /// Type into the pane as a person does (no delivery, no receipt).
        fn type_keys(&self, text: &str, enter: bool) {
            crate::tmux::run_tmux(&["send-keys", "-t", &self.target, "-l", text]).unwrap();
            if enter {
                crate::tmux::send_keys(&self.target, "Enter", false).unwrap();
            }
        }
        fn screen(&self) -> String {
            crate::tmux::capture_pane_plain(&self.target, Some(200)).unwrap_or_default()
        }
        fn steer_ready(&self) -> bool {
            self.ws.join(".tmm/agents/d1/dsh/tmm/steer-ready").is_file()
        }
        fn steers(&self, n: usize) -> Vec<String> {
            (1..)
                .map(|k| self.ws.join(format!("steer-{n}-{k}")))
                .take_while(|f| f.is_file())
                .map(|f| std::fs::read_to_string(f).unwrap())
                .collect()
        }
        fn inbox_has(&self, event: &str) -> bool {
            self.inbox().iter().any(|p| p["hook_event_name"] == event)
        }
        fn held(&self) -> usize {
            crate::projects::telemetry::held_rows(&self.session, "d1").len()
        }
        fn busy(&self) -> bool {
            crate::projects::telemetry::turn_busy(&self.session, "d1")
        }
        fn posts(&self) -> Vec<(String, String, Vec<String>)> {
            self.spy.0.lock().unwrap().clone()
        }
        /// `deliver_chat_line`, which every test asserts succeeded: on a
        /// refusal it panics with WHY (board #421), so the next flake is
        /// diagnosable — `diagnose` names the target, the panes, the warn
        /// rows (an `undelivered` reason lands there), the readiness files
        /// and the screen.
        fn deliver(&self, line: &str) -> bool {
            if crate::projects::deliver_chat_line(&self.session, "d1", line) {
                return true;
            }
            panic!("rig.deliver refused {line:?}: {}", self.diagnose());
        }
        /// Everything a failed rig step needs to be read later (board #421:
        /// two flakes left only a bare assert behind).
        fn diagnose(&self) -> String {
            // Never panics itself (review P2): a field that cannot be read
            // says `unreadable: …`, so the failure it reports is not lost
            // behind a second panic. Each read is guarded on its own.
            fn field<T: std::fmt::Debug>(f: impl FnOnce() -> Result<T, String>) -> String {
                match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
                    Ok(Ok(v)) => format!("{v:?}"),
                    Ok(Err(e)) => format!("unreadable: {e}"),
                    Err(p) => format!("unreadable: {}", p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default()),
                }
            }
            let state = self.ws.join(".tmm/agents/d1/dsh/tmm");
            let file = |n: &'static str| {
                let path = state.join(n);
                field(move || match std::fs::read_to_string(&path) {
                    Ok(t) => Ok(t.trim().to_string()),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok("-".into()),
                    Err(e) => Err(format!("{}: {e}", path.display())),
                })
            };
            let ws = self.ws.clone();
            let inbox_dir = self.root.join("inbox");
            // `agent_target`'s three inputs, each read on its own (board
            // #421: it answered None on a live, active d1 pane with its ready
            // file present): the project's workspace, the pane detection and
            // the managed-home check.
            let project = crate::projects::project_for_session(&self.session);
            let workspace = project.as_ref().ok().cloned().flatten().map(|p| p.path);
            let inputs = format!(
                "project={} match={} adopted_from={} tmux_now={} detect={} managed={}",
                field(|| project.clone().map(|p| p.map(|p| p.path))),
                field(|| crate::projects::projects::project_match(&self.session)),
                field(|| Ok::<_, String>(self.adopted_from.clone())),
                field(|| crate::tmux::run_tmux(&["display-message", "-p", "-t", &self.target, "pane_current_path=#{pane_current_path} session_path=#{session_path} pane_pid=#{pane_pid}"]).map(|s| s.trim().to_string())),
                field(|| {
                    let panes = crate::tmux::list_panes(&self.session)?;
                    Ok::<_, String>(
                        panes
                            .iter()
                            .find(|p| p.active && p.window_name == "d1")
                            .map(|p| crate::projects::agents::detect_pane(workspace.as_deref(), p).map(|a| a.backend)),
                    )
                }),
                field(|| Ok::<_, String>(crate::projects::is_managed_in(workspace.as_deref(), "d1"))),
            );
            format!(
                "target={} {inputs} panes={} warns={} ready={} steer-ready={} run={} open={} handoff={} held={} busy={} tasks={} inbox={} screen tail={}",
                field(|| Ok::<_, String>(crate::projects::delivery::agent_target(&self.session, "d1"))),
                field(|| crate::tmux::list_panes(&self.session).map(|ps| ps.iter().map(|p| format!("{}:{} active={} cmd={}", p.window, p.window_name, p.active, p.current_command)).collect::<Vec<_>>())),
                field(|| Ok::<_, String>(crate::projects::telemetry::recent_events(&self.session, 0).into_iter().filter(|e| e.kind == "warn").map(|e| e.text).collect::<Vec<_>>())),
                file("ready"), file("steer-ready"), file("run"),
                field(|| Ok::<_, String>(state.join("open").exists())),
                field(|| Ok::<_, String>(state.join("handoff").exists())),
                field(|| Ok::<_, String>(self.held())),
                field(|| Ok::<_, String>(self.busy())),
                field(move || {
                    let entries = std::fs::read_dir(&ws).map_err(|e| format!("{}: {e}", ws.display()))?;
                    Ok::<_, String>(entries.flatten().filter(|e| e.file_name().to_string_lossy().starts_with("task-")).count())
                }),
                field(move || {
                    inbox_files(&inbox_dir)
                        .iter()
                        .map(|f| {
                            let text = std::fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
                            let v: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", f.display()))?;
                            Ok(v["payload"]["hook_event_name"].as_str().unwrap_or("?").to_string())
                        })
                        .collect::<Result<Vec<_>, String>>()
                }),
                field(|| Ok::<_, String>(self.screen().lines().rev().filter(|l| !l.trim().is_empty()).take(8).map(str::to_string).collect::<Vec<_>>())),
            )
        }
        /// `dsh::tests::wait_for` that says, on a timeout, what the rig
        /// looked like (`diagnose`).
        fn wait_for(&self, what: &str, secs: u64, f: impl FnMut() -> bool) {
            crate::test_wait::until_saying(what, std::time::Duration::from_secs(secs), f, || self.diagnose());
        }
        /// The fact, re-read after each consumption of the inbox (board #159 B3: one door for
        /// what seven tests copied); a timeout names the fact, then what the rig looked like.
        fn consume_until(&self, what: &str, f: &dyn Fn() -> bool) {
            crate::test_wait::until_saying(what, std::time::Duration::from_secs(15), || f() || { self.hub.consume_inbox(); false }, || self.diagnose());
        }
        /// What `hub_agent_interrupt` does, in its order: the turn is ended and
        /// its held lines dropped app-side FIRST, then Escape goes in.
        fn hub_interrupt(&self) {
            crate::projects::delivery::interrupt(&self.session, "d1", || crate::projects::telemetry::record_interrupt(&self.session, "d1"));
            self.hub.end_turn(&self.session, "d1");
            crate::tmux::send_keys(&self.target, "Escape", false).unwrap();
        }
    }

    impl Drop for DshRig {
        /// Leave nothing a later test can trip over (board #421). A
        /// `kill-session` returns before the pane's shell has exited, and a
        /// dying shell still writes its state files (`ready`, `seq`, its
        /// history): removed at once, the workspace survived half-deleted,
        /// without `launch.json`. So the workspace and the hub directory are
        /// removed only once the pane's whole process session (the identity
        /// taken at start) is observed `Gone`; `Unknown` or still `Alive`
        /// after the SIGKILL keeps both and says so in one line (review
        /// P1-B). The project row the rig adopted into the shared test store
        /// is forgotten either way. Never panics: a panic in a drop during an
        /// unwind aborts the run.
        fn drop(&mut self) {
            let _ = crate::tmux::run_tmux(&["kill-session", "-t", &self.session]);
            let state = match &self.shell {
                Err(why) => Liveness::Unknown(why.clone()),
                Ok(sid) => {
                    let (sid, observe) = (*sid, self.observe);
                    settle(
                        || observe(sid),
                        || {
                            let _ = std::process::Command::new("pkill").args(["-KILL", "-s", &sid.to_string()]).status();
                        },
                        self.budget,
                    )
                }
            };
            if let Err(e) = crate::projects::tests::forget_session_project(&self.session) {
                eprintln!("DshRig cleanup incomplete: the project row of {} is not forgotten: {e}", self.session);
            }
            if state == Liveness::Gone {
                let _ = std::fs::remove_dir_all(&self.ws);
                let _ = std::fs::remove_dir_all(&self.root);
            } else {
                eprintln!("DshRig cleanup incomplete: kept {} and {}: its processes are {state:?}", self.ws.display(), self.root.display());
            }
        }
    }

    /// Board #421, review P1-B: only a confirmed `Gone` is `Gone`. An
    /// observation that cannot say keeps saying so, and a session still
    /// alive after its wait is killed once and reported as it is then.
    /// Every observation here is SLOW, as `pgrep` is on a loaded host (120 ms
    /// of real time against a 150 ms budget), and the budget runs on a
    /// simulated clock: whether it expires is decided by the simulation, so
    /// the writer that ends inside it is never killed however the host
    /// schedules this test (review P2: on the wall clock it was).
    #[test]
    fn a_rig_drop_settles_only_on_an_observed_gone() {
        struct SimClock(std::time::Instant, std::cell::Cell<std::time::Duration>);
        impl RigClock for SimClock {
            fn now(&self) -> std::time::Instant {
                self.0 + self.1.get()
            }
            fn sleep(&self, d: std::time::Duration) {  // wait: the simulated clock only adds d to its time; nothing waits
                self.1.set(self.1.get() + d);
            }
        }
        let clock = SimClock(std::time::Instant::now(), std::cell::Cell::new(std::time::Duration::ZERO));
        let slow = || std::thread::sleep(std::time::Duration::from_millis(120));  // grace: each observation costs 120 ms of real time, near the 150 ms budget, so only the simulated clock can decide the expiry (the test point)
        let budget = std::time::Duration::from_millis(150);
        let kills = std::cell::Cell::new(0);
        let unknown = || Liveness::Unknown("pgrep -s 1 exited Some(2)".into());
        let observed = settle_on(&clock, || {
            slow();
            unknown()
        }, || kills.set(kills.get() + 1), budget);
        assert_eq!(observed, unknown(), "a failed observation is never Gone");
        assert_eq!(kills.get(), 0, "and nothing is killed on a guess");
        let observed = settle_on(&clock, || {
            slow();
            Liveness::Alive
        }, || kills.set(kills.get() + 1), budget);
        assert_eq!(observed, Liveness::Alive, "alive past the budget");
        assert_eq!(kills.get(), 1, "killed once, by the identity it was given");
        let mut seen = vec![Liveness::Gone, Liveness::Alive, Liveness::Alive];
        let observed = settle_on(&clock, || {
            slow();
            seen.pop().unwrap_or(Liveness::Gone)
        }, || kills.set(kills.get() + 1), budget);
        assert_eq!(observed, Liveness::Gone, "a writer that ends inside the budget");
        assert_eq!(kills.get(), 1, "is never killed");
        assert!(matches!(pgrep_session(u32::MAX), Liveness::Gone | Liveness::Unknown(_)), "no such session is never Alive");
    }

    /// Board #421, validator C6/C7: the real `pgrep` mapping. A program that
    /// cannot be started, or one that exits 2, is `Unknown`, never `Gone`;
    /// this test's own session is `Alive`.
    #[test]
    fn a_pgrep_that_cannot_answer_is_unknown() {
        let dir = crate::config::test_scratch("tmm-421-pgrep");
        std::fs::create_dir_all(&dir).unwrap();
        let exits2 = dir.join("pgrep");
        std::fs::write(&exits2, "#!/bin/sh\necho 'pgrep: bad session' >&2\nexit 2\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&exits2, std::fs::Permissions::from_mode(0o755)).unwrap();
        let own = unsafe { libc::getsid(0) } as u32;
        let missing = session_liveness(&dir.join("absent").to_string_lossy(), own);
        assert!(matches!(&missing, Liveness::Unknown(why) if why.contains("did not run")), "{missing:?}");
        let two = session_liveness(&exits2.to_string_lossy(), own);
        assert!(matches!(&two, Liveness::Unknown(why) if why.contains("Some(2)") && why.contains("bad session")), "{two:?}");
        assert_eq!(pgrep_session(own), Liveness::Alive, "this test's own session");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Board #421, review P1-B: the real rig keeps its workspace whenever
    /// its processes are not observed gone — no pane pid taken at start,
    /// `pgrep` failing, still alive after the budget — and forgets its
    /// project row in every case.
    #[test]
    fn a_rig_drop_keeps_its_workspace_unless_its_processes_are_gone() {
        type Case = (&'static str, fn(&mut DshRig));
        let cases: [Case; 3] = [
            ("no pane pid at start", |r| r.shell = Err("pane_pid unreadable".into())),
            ("pgrep exits 2", |r| r.observe = |_| Liveness::Unknown("pgrep -s exited Some(2)".into())),
            ("alive past the budget", |r| {
                r.observe = |_| Liveness::Alive;
                r.budget = std::time::Duration::from_millis(200);
            }),
        ];
        for (what, spoil) in cases {
            let Some(mut rig) = DshRig::start() else {
                eprintln!("skipped: no zsh, node or tmux server");
                return;
            };
            let (session, ws, root) = (rig.session.clone(), rig.ws.clone(), rig.root.clone());
            let sid = rig.shell.clone().expect("the rig knows its pane's process");
            spoil(&mut rig);
            drop(rig);
            assert!(ws.join(".tmm/agents/d1/launch.json").is_file(), "{what}: the workspace is kept whole");
            assert!(crate::projects::project_for_session(&session).unwrap().is_none(), "{what}: the row is forgotten anyway");
            // The fixture's own cleanup, now that the session is observed gone.
            assert_eq!(settle(|| pgrep_session(sid), || {}, std::time::Duration::from_secs(10)), Liveness::Gone, "{what}");
            let _ = std::fs::remove_dir_all(&ws);
            let _ = std::fs::remove_dir_all(&root);
        }
    }

    /// Board #421: a dropped rig leaves nothing a later test trips over —
    /// neither the home a dying process of its pane rewrote after the
    /// hangup (it survived half-removed, without `launch.json`), nor its
    /// project row in the shared test store (every later test that walks
    /// projects then reported a stranger's `d1`).
    #[test]
    fn a_dropped_rig_leaves_no_workspace_and_no_project_row() {
        let Some(rig) = DshRig::start() else {
            eprintln!("skipped: no zsh, node or tmux server");
            return;
        };
        let (session, ws) = (rig.session.clone(), rig.ws.clone());
        let home = ws.join(".tmm/agents/d1");
        // A process of the pane that writes into the home 0.3 s after the
        // hangup, as the dying shell writes its state files.
        rig.type_keys(
            &format!(
                "!sh -c 'trap \"sleep 0.3; mkdir -p {h}; echo late > {h}/late; exit 0\" HUP; : > {w}/writer-up; while :; do sleep 0.05; done'",
                h = home.display(),
                w = ws.display()
            ),
            true,
        );
        rig.wait_for("the late writer", 10, || ws.join("writer-up").exists());
        let shell = crate::tmux::run_tmux(&["display-message", "-p", "-t", &rig.target, "#{pane_pid}"]).unwrap().trim().to_string();
        drop(rig);
        crate::test_wait::until(&format!("the pane's session {shell} is gone"), std::time::Duration::from_secs(10), || !std::process::Command::new("pgrep").args(["-s", &shell]).output().unwrap().status.success());
        assert!(!ws.exists(), "the workspace is removed, not rewritten after the drop: {:?}", std::fs::read_dir(&home).map(|d| d.flatten().map(|e| e.file_name()).collect::<Vec<_>>()));
        assert!(crate::projects::project_for_session(&session).unwrap().is_none(), "the rig's project row is forgotten");
        let listed = crate::projects::list(true).unwrap().to_string();
        assert!(!listed.contains(&session), "no listed project names {session}: {listed}");
    }

    /// Board #404 P1-A and P1-C, end to end through production code.
    ///
    /// * P1-A: a line delivered while run 1 is cold-starting and one while
    ///   its turn is open are HELD — a feed-read flush in between types
    ///   nothing — then typed after its Stop as ONE combined prompt, one run;
    ///   the reply goes to the first sender.
    /// * the ACTUAL hub interrupt path, while run 2's prompt envelope is still
    ///   in its notifier: the app ends the turn first; a line delivered
    ///   before the shell is back is held (not typed into the raw TTY), and
    ///   typed once it is; the prompt published before the shell's Stop never
    ///   reopens the ended turn.
    #[test]
    fn a_busy_dsh_turn_holds_lines_and_ends_in_order() {
        use crate::backends::dsh::tests::wait_for;
        let Some(rig) = DshRig::start() else {
            eprintln!("skipped: no zsh, node or tmux server");
            return;
        };
        let l1 = "[tmm chat 2026-10-16 12:00] lead: @d1 first";
        let l2 = "[tmm chat 2026-10-16 12:00] reviewer: @d1 during the cold start";
        let l3 = "[tmm chat 2026-10-16 12:01] lead: @d1 during the turn\nwith a second line";
        assert!(rig.deliver(l1));
        assert!(rig.deliver(l2));
        assert_eq!(rig.held(), 1, "the run owns the TTY from its Enter on");
        crate::projects::delivery::flush_idle(&rig.session);
        assert_eq!(rig.held(), 1, "a feed-read flush before the prompt edge types nothing");
        wait_for("run 1's prompt envelope", 10, || rig.inbox_has("UserPromptSubmit"));
        rig.hub.consume_inbox();
        assert!(rig.busy());
        assert!(rig.deliver(l3));
        assert_eq!(rig.held(), 2);
        crate::projects::delivery::flush_idle(&rig.session);
        assert_eq!(rig.held(), 2, "flush_idle kept both lines");
        std::thread::sleep(std::time::Duration::from_millis(500));  // grace: flush_idle must not type into the running turn; held() above is the witness; a typed-into-pane event would replace this beat (500 ms unmeasured, chosen by hand on 2026-10-16)
        assert_eq!(rig.tasks(), 1, "nothing was typed into the running turn");
        assert_eq!(rig.task(1), l1);

        rig.mode("prompt", Some("gate"));
        rig.release(1);
        wait_for("run 1's Stop", 10, || rig.inbox_has("Stop"));
        rig.hub.consume_inbox();
        assert_eq!(rig.posts(), vec![("d1".to_string(), "done 1".to_string(), vec!["lead".to_string()])]);
        assert_eq!(rig.held(), 0);
        wait_for("run 2", 10, || rig.tasks() == 2);
        assert_eq!(rig.task(2), format!("{l2}\n\n{l3}"), "the held lines, whole, in order, as one prompt");

        // The hub interrupt while run 2's prompt envelope is held in its notifier's
        // gate (Escape is read after it, never inside a publish).
        crate::test_wait::until("run 2's prompt envelope is inside its notifier's gate", std::time::Duration::from_secs(10), || rig.ws.join("held-prompt").exists());
        rig.hub_interrupt();
        assert!(!rig.busy(), "the app ended the turn");
        let l4 = "[tmm chat 2026-10-16 12:02] validator: @d1 right after the interrupt";
        assert!(rig.deliver(l4));
        assert_eq!(rig.held(), 1, "the shell is not back yet: held, not typed into the raw TTY");
        std::fs::write(rig.ws.join("go-prompt"), "").unwrap(); // the gate opens: the envelope publishes
        crate::test_wait::until("the gate acknowledged its release (not its 2.5 s expiry)", std::time::Duration::from_secs(10), || rig.ws.join("released-prompt").exists() || rig.ws.join("gate-expired-prompt").exists());
        assert!(!rig.ws.join("gate-expired-prompt").exists(), "the gate expired before the test released it: the interrupt was not inside the hold");
        wait_for("run 2's Stop", 10, || rig.inbox_has("Stop"));
        rig.hub.consume_inbox();
        rig.mode("prompt", None);
        assert_eq!(rig.held(), 0);
        wait_for("run 3, typed once the shell was back", 10, || rig.tasks() == 3);
        assert_eq!(rig.task(3), l4);
        assert_eq!(rig.posts().len(), 1, "an interrupted turn posts nothing");
        wait_for("run 3's prompt", 10, || rig.inbox_has("UserPromptSubmit"));
        rig.release(3);
        wait_for("run 3's Stop", 10, || rig.inbox_has("Stop"));
        rig.hub.consume_inbox();
        assert_eq!(rig.posts().last().cloned(), Some(("d1".to_string(), "done 3".to_string(), vec!["validator".to_string()])));
        assert!(!rig.busy());
    }

    /// Board #404 P1-C, the failure outcomes of publication, each consumed
    /// BEFORE and AFTER the late event:
    /// * a prompt publish that FAILS now and is published 4 s later by a child
    ///   that outlived it: the shell reports the prompt itself (the plugin
    ///   only marks a publish that succeeded), the turn ends and replies to
    ///   its sender, and the late copy is dropped (tmm_seq at or below the
    ///   window's mark): the turn stays ended, no second reply;
    /// * a prompt notifier that HANGS past the plugin's 3 s bound: killed, the
    ///   run goes on, the shell reports the prompt;
    /// * a shell Stop whose notifier hangs: killed after 3 s, the prompt is
    ///   usable at once; the Stop is kept and published first by the next
    ///   run, so that turn still ends and answers its sender, in order.
    #[test]
    fn dsh_publication_failures_never_reopen_a_turn_or_hang_the_shell() {
        use crate::backends::dsh::tests::wait_for;
        // The durable log is written (to the throwaway test store): the fence
        // a gateway restart must keep is read back from it.
        crate::projects::telemetry::PERSIST_IN_TEST.with(|p| p.set(true));
        let Some(mut rig) = DshRig::start() else {
            eprintln!("skipped: no zsh, node or tmux server");
            return;
        };
        let session = rig.session.clone();
        let events = || {
            crate::projects::telemetry::recent_events(&session, 0)
                .into_iter()
                .filter(|e| e.kind == "prompt" || e.kind == "notif")
                .map(|e| e.kind)
                .collect::<Vec<_>>()
        };

        rig.mode("prompt", Some("late"));
        assert!(rig.deliver("[tmm chat 2026-10-16 12:10] lead: @d1 late prompt"));
        wait_for("run 1", 10, || rig.tasks() == 1);
        rig.release(1);
        wait_for("the shell's prompt and Stop", 10, || rig.inbox_has("Stop"));
        assert_eq!(rig.inbox().iter().map(|p| p["hook_event_name"].as_str().unwrap().to_string()).collect::<Vec<_>>(), ["UserPromptSubmit", "Stop"]);
        rig.hub.consume_inbox();
        assert_eq!(rig.posts(), vec![("d1".to_string(), "done 1".to_string(), vec!["lead".to_string()])]);
        assert!(!rig.busy());
        // P1-C1: the gateway restarts before the late copy lands — the fence
        // is durable (meta, written once the Stop was wholly consumed), not
        // the hub's memory.
        assert!(crate::projects::telemetry::hook_mark(&rig.session, "d1").unwrap() > 0, "written after the envelope's consumption");
        rig.restart_gateway();
        wait_for("the late copy", 10, || rig.inbox_has("UserPromptSubmit"));
        rig.hub.consume_inbox();
        assert!(!rig.busy(), "the late prompt did not reopen the ended turn across a gateway restart");
        assert_eq!(events(), ["prompt", "notif"]);
        rig.mode("prompt", None);

        rig.mode("prompt", Some("hang"));
        assert!(rig.deliver("[tmm chat 2026-10-16 12:11] reviewer: @d1 hanging notifier"));
        wait_for("run 2", 10, || rig.tasks() == 2);
        rig.release(2);
        wait_for("run 2's Stop", 15, || rig.inbox_has("Stop"));
        rig.hub.consume_inbox();
        assert_eq!(rig.posts().last().cloned(), Some(("d1".to_string(), "done 2".to_string(), vec!["reviewer".to_string()])));
        assert!(!rig.busy());
        rig.mode("prompt", None);

        rig.mode("stop", Some("hang"));
        assert!(rig.deliver("[tmm chat 2026-10-16 12:12] lead: @d1 hanging Stop"));
        wait_for("run 3", 10, || rig.tasks() == 3);
        wait_for("run 3's prompt", 10, || rig.inbox_has("UserPromptSubmit"));
        rig.hub.consume_inbox();
        let at = std::time::Instant::now();
        rig.release(3);
        wait_for("the shell's ready file", 8, || rig.ws.join(".tmm/agents/d1/dsh/tmm/ready").is_file());
        assert!(rig.busy(), "run 3's Stop has not been published: its turn has not ended yet");
        // The shell must be READING again within the bound: a line typed now
        // starts its run at once, not when the hung notifier lets go (10 s).
        assert!(rig.deliver("[tmm chat 2026-10-16 12:13] validator: @d1 after it"));
        wait_for("run 4", 15, || rig.tasks() == 4);
        assert!(at.elapsed() < std::time::Duration::from_secs(7), "the hung Stop publish was bounded: {:?}", at.elapsed());
        // The killed Stop is kept (tmm/unsent) and published FIRST by the next
        // run, under its own number: run 3 ends and answers its sender before
        // run 4's prompt opens the next turn.
        wait_for("run 4's prompt", 10, || rig.inbox_has("UserPromptSubmit"));
        let kinds: Vec<String> = rig.inbox().iter().map(|p| p["hook_event_name"].as_str().unwrap().to_string()).collect();
        assert_eq!(kinds, ["Stop", "UserPromptSubmit"], "run 3's Stop before run 4's prompt");
        rig.hub.consume_inbox();
        assert_eq!(rig.posts().last().cloned(), Some(("d1".to_string(), "done 3".to_string(), vec!["lead".to_string()])));
        assert!(rig.busy(), "run 4 is running");
        rig.release(4);
        wait_for("run 4's Stop", 10, || rig.inbox_has("Stop"));
        rig.hub.consume_inbox();
        assert_eq!(rig.posts().last().cloned(), Some(("d1".to_string(), "done 4".to_string(), vec!["validator".to_string()])));
        assert!(!rig.busy());
        assert_eq!(events(), ["prompt", "notif", "prompt", "notif", "prompt", "notif", "prompt", "notif"]);
    }

    /// Board #404 P1-C2: a publication is believed only on a RECEIPT (the
    /// helper's exit 0 once the envelope is in the inbox), and every terminal
    /// fact that was not published is kept and published once, in order:
    /// * the shell's Stop fails at once → kept; the next run's plugin sends
    ///   it before its own prompt: turn 1 ends and answers its sender once;
    /// * that resend fails again → the plugin's own prompt queues BEHIND it
    ///   (a plugin-written unsent record), and the shell, at run 2's end,
    ///   retries both, oldest first, then its Stop;
    /// * the REAL helper cannot write (inbox not writable) → exit 1, kept;
    ///   once it can, the next publisher sends it first.
    ///
    /// Every retried record keeps its own number, checked on the inbox NAME
    /// (`assert_numbered_names`), not only on the order: a record the shell
    /// could not read the number from (the plugin wrote `tmm_seq` last) is
    /// published unsequenced, and that reorders only within one second —
    /// the order alone caught it on some runs (the 66-control run, 20:29).
    #[test]
    fn dsh_publication_receipts_keep_every_terminal_fact() {
        use crate::backends::dsh::tests::wait_for;
        let Some(rig) = DshRig::start() else {
            eprintln!("skipped: no zsh, node or tmux server");
            return;
        };
        let kinds = || rig.inbox().iter().map(|p| p["hook_event_name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        let unsent = rig.ws.join(".tmm/agents/d1/dsh/tmm/unsent");
        let ready_file = rig.ws.join(".tmm/agents/d1/dsh/tmm/ready");

        // Stop fails at once.
        assert!(rig.deliver("[tmm chat 2026-10-16 13:50] lead: @d1 one"));
        wait_for("run 1's prompt", 10, || rig.inbox_has("UserPromptSubmit"));
        rig.hub.consume_inbox();
        rig.mode("stop", Some("fail\nfail"));
        rig.release(1);
        wait_for("the failed Stop kept", 10, || std::fs::read_to_string(&unsent).unwrap_or_default().contains("\"Stop\""));
        wait_for("the shell back", 10, || ready_file.is_file());
        assert!(rig.inbox().is_empty() && rig.busy(), "nothing published: turn 1 has not ended");
        // Run 2: its plugin's resend fails too (second `fail`) → its prompt
        // queues behind; the shell retries both at the end, then its Stop.
        assert!(rig.deliver("[tmm chat 2026-10-16 13:51] reviewer: @d1 two"));
        wait_for("run 2", 10, || rig.tasks() == 2);
        wait_for("the plugin's queued prompt", 10, || std::fs::read_to_string(&unsent).unwrap_or_default().contains("UserPromptSubmit"));
        assert!(rig.inbox().is_empty(), "nothing overtook the unsent Stop");
        rig.release(2);
        wait_for("run 2's Stop", 10, || rig.inbox_has("Stop") && kinds().len() == 3);
        rig.assert_numbered_names();
        assert_eq!(kinds(), ["Stop", "UserPromptSubmit", "Stop"], "turn 1's Stop, then turn 2 — the plugin's own record retried by the shell");
        assert!(!unsent.exists());
        rig.hub.consume_inbox();
        assert_eq!(
            rig.posts(),
            vec![
                ("d1".to_string(), "done 1".to_string(), vec!["lead".to_string()]),
                ("d1".to_string(), "done 2".to_string(), vec!["reviewer".to_string()]),
            ],
            "each turn answered once, its own sender"
        );
        assert!(!rig.busy());

        // The real helper cannot write.
        assert!(rig.deliver("[tmm chat 2026-10-16 13:52] validator: @d1 three"));
        wait_for("run 3's prompt", 10, || rig.inbox_has("UserPromptSubmit"));
        rig.hub.consume_inbox();
        use std::os::unix::fs::PermissionsExt;
        let inbox = rig.root.join("inbox");
        std::fs::set_permissions(&inbox, std::fs::Permissions::from_mode(0o500)).unwrap();
        rig.release(3);
        wait_for("the unwritten Stop kept", 10, || std::fs::read_to_string(&unsent).unwrap_or_default().contains("\"Stop\""));
        std::fs::set_permissions(&inbox, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(rig.busy());
        wait_for("the shell back", 10, || ready_file.is_file());
        assert!(rig.deliver("[tmm chat 2026-10-16 13:53] lead: @d1 four"));
        wait_for("run 4's prompt", 10, || rig.inbox_has("UserPromptSubmit"));
        assert_eq!(kinds(), ["Stop", "UserPromptSubmit"]);
        rig.assert_numbered_names();
        rig.hub.consume_inbox();
        assert_eq!(rig.posts().last().cloned(), Some(("d1".to_string(), "done 3".to_string(), vec!["validator".to_string()])));
        rig.release(4);
        wait_for("run 4's Stop", 10, || rig.inbox_has("Stop"));
        rig.hub.consume_inbox();
        assert_eq!(rig.posts().last().cloned(), Some(("d1".to_string(), "done 4".to_string(), vec!["lead".to_string()])));
        assert_eq!(rig.posts().len(), 4, "every turn answered exactly once");
        assert!(!rig.busy());
    }

    /// Board #404 review round 5 (orchestrator 16:00, option 2): consumption
    /// is AT LEAST ONCE, the window every backend has — a numbered envelope's
    /// fence is durable only after its whole consumption, and nothing is
    /// accepted on a guess:
    /// * the gateway dies between the end row and the reply → the Stop is
    ///   still in the inbox; the next gateway posts the reply (never zero);
    /// * it dies after the reply, before the mark → read again: the reply may
    ///   be posted twice, never lost;
    /// * the end fact's INSERT fails → not accepted, kept, retried: the turn
    ///   is ended exactly once in the log;
    /// * a fresh gateway cannot read the window's mark → kept, not consumed
    ///   past an unknown fence; consumed once the mark reads.
    #[test]
    fn dsh_consumption_is_at_least_once_and_never_guesses_a_fence() {
        use crate::backends::dsh::tests::wait_for;
        crate::projects::telemetry::PERSIST_IN_TEST.with(|p| p.set(true));
        let Some(mut rig) = DshRig::start() else {
            eprintln!("skipped: no zsh, node or tmux server");
            return;
        };
        let crash = |point: &'static str| CRASH.with(|c| *c.borrow_mut() = Some(point));
        let session = rig.session.clone();
        let kinds = || crate::projects::telemetry::durable_kinds(&session).into_iter().filter(|k| k == "prompt" || k == "notif").collect::<Vec<_>>();
        let replies = |rig: &DshRig, body: &str| rig.posts().iter().filter(|p| p.1 == body).count();
        let run = |rig: &DshRig, n: usize, line: &str| {
            assert!(rig.deliver(line));
            wait_for("the run's prompt", 10, || rig.inbox_has("UserPromptSubmit"));
            rig.hub.consume_inbox();
            assert!(rig.busy());
            rig.release(n);
            wait_for("the run's Stop", 10, || rig.inbox_has("Stop"));
        };

        // Dies between the end row and the reply.
        run(&rig, 1, "[tmm chat 2026-10-16 16:10] lead: @d1 one");
        crash("after_end");
        rig.hub.consume_inbox();
        assert_eq!(replies(&rig, "done 1"), 0);
        assert!(rig.inbox_has("Stop"), "not accepted: the Stop is still in the inbox");
        rig.restart_gateway();
        rig.hub.consume_inbox();
        assert_eq!(replies(&rig, "done 1"), 1, "the reply is posted, never zero times");
        assert!(rig.inbox().is_empty() && !rig.busy());

        // Dies after the reply, before the mark.
        run(&rig, 2, "[tmm chat 2026-10-16 16:11] reviewer: @d1 two");
        crash("before_mark");
        rig.hub.consume_inbox();
        assert_eq!(rig.posts().last().cloned(), Some(("d1".to_string(), "done 2".to_string(), vec!["reviewer".to_string()])));
        assert!(rig.inbox_has("Stop"), "the fence never precedes the whole consumption");
        rig.restart_gateway();
        rig.hub.consume_inbox();
        assert!(replies(&rig, "done 2") >= 1, "at least once");
        assert!(rig.inbox().is_empty() && !rig.busy());

        // The end fact's INSERT fails.
        run(&rig, 3, "[tmm chat 2026-10-16 16:12] validator: @d1 three");
        crate::projects::telemetry::exec_test_sql(&format!(
            "CREATE TEMP TRIGGER end404 BEFORE INSERT ON activity WHEN NEW.session = '{session}' AND NEW.kind = 'notif'
             BEGIN SELECT RAISE(ABORT, 'disk full'); END;"
        ));
        rig.hub.consume_inbox();
        assert!(rig.inbox_has("Stop"), "a turn fact that did not reach the log does not accept its envelope");
        assert_eq!(replies(&rig, "done 3"), 0, "a known failure posts nothing");
        crate::projects::telemetry::exec_test_sql("DROP TRIGGER end404;");
        rig.hub.consume_inbox();
        assert!(rig.inbox().is_empty() && !rig.busy());
        assert_eq!(rig.posts().last().cloned(), Some(("d1".to_string(), "done 3".to_string(), vec!["validator".to_string()])));
        assert_eq!(replies(&rig, "done 3"), 1);
        let k = kinds();
        assert_eq!(&k[k.len() - 2..], ["prompt", "notif"], "retried, and turn 3 ended exactly once in the log: {k:?}");

        // A fresh gateway cannot read the mark (a temp table shadows meta).
        rig.restart_gateway();
        assert!(rig.deliver("[tmm chat 2026-10-16 16:13] lead: @d1 four"));
        wait_for("run 4's prompt", 10, || rig.inbox_has("UserPromptSubmit"));
        crate::projects::telemetry::exec_test_sql("CREATE TEMP TABLE meta (shadow INTEGER);");
        rig.hub.consume_inbox();
        crate::projects::telemetry::exec_test_sql("DROP TABLE temp.meta;");
        assert!(rig.inbox_has("UserPromptSubmit"), "kept: never consumed past a fence it could not read");
        assert!(!rig.busy());
        rig.hub.consume_inbox();
        assert!(rig.inbox().is_empty() && rig.busy());
        rig.release(4);
        wait_for("run 4's Stop", 10, || rig.inbox_has("Stop"));
        rig.hub.consume_inbox();
        assert_eq!(rig.posts().last().cloned(), Some(("d1".to_string(), "done 4".to_string(), vec!["lead".to_string()])));
        assert!(!rig.busy());
        crate::projects::telemetry::PERSIST_IN_TEST.with(|p| p.set(false));
    }

    /// Board #404 round 5, the reviewer's combinations (orchestrator 17:30:
    /// a numbered envelope leaves the inbox only once its fact, its effects
    /// and its durable mark all succeeded; the producer's later envelopes
    /// wait behind it).
    ///
    /// A failed fact with repeated polling, a held line, and N+1 queued
    /// behind N: run 1's Stop (N) cannot write its end row. Polls post
    /// nothing, type nothing and change no live state; a feed-read flush
    /// (the shell IS back) types the held line, whose prompt (N+1) then waits
    /// behind N, never accepted past it. Repaired and restarted, both land in
    /// order, each answered once, the prompt with its delivery receipt. Then
    /// a prompt whose row cannot be written keeps the receipt it settled.
    #[test]
    fn a_numbered_window_waits_behind_its_unaccepted_envelope() {
        use crate::backends::dsh::tests::wait_for;
        crate::projects::telemetry::PERSIST_IN_TEST.with(|p| p.set(true));
        let Some(mut rig) = DshRig::start() else {
            eprintln!("skipped: no zsh, node or tmux server");
            return;
        };
        let session = rig.session.clone();
        let rows = || crate::projects::telemetry::durable_turn_rows(&session);
        let kinds = || rig.inbox().iter().map(|p| p["hook_event_name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        let sql = crate::projects::telemetry::exec_test_sql;
        let fail = |kind: &str| {
            sql(&format!(
                "CREATE TEMP TRIGGER fail404 BEFORE INSERT ON activity WHEN NEW.session = '{session}' AND NEW.kind = '{kind}'
                 BEGIN SELECT RAISE(ABORT, 'disk full'); END;"
            ))
        };

        assert!(rig.deliver("[tmm chat 2026-10-16 17:40] lead: @d1 one"));
        wait_for("run 1's prompt", 10, || rig.inbox_has("UserPromptSubmit"));
        rig.hub.consume_inbox();
        assert!(rig.deliver("[tmm chat 2026-10-16 17:40] reviewer: @d1 two"));
        assert_eq!(rig.held(), 1);
        rig.release(1);
        wait_for("run 1's Stop", 10, || rig.inbox_has("Stop"));
        fail("notif");
        for _ in 0..3 {
            rig.hub.consume_inbox();
        }
        assert!(rig.posts().is_empty(), "no reply while its end fact is unwritten");
        assert_eq!((rig.held(), rig.tasks()), (1, 1), "the hub flushed nothing");
        assert!(rig.busy(), "a fact that did not reach the log changes no live state");
        assert_eq!(rows(), [("prompt".to_string(), "app".to_string())]);
        crate::projects::delivery::flush_idle(&rig.session);
        wait_for("run 2", 10, || rig.tasks() == 2);
        wait_for("run 2's prompt", 10, || rig.inbox_has("UserPromptSubmit"));
        for _ in 0..3 {
            rig.hub.consume_inbox();
        }
        assert_eq!(kinds(), ["Stop", "UserPromptSubmit"], "N+1 waits behind N; N is never dropped as old");
        assert!(rig.posts().is_empty());
        assert_eq!(rows().len(), 1, "nothing accepted past N");
        sql("DROP TRIGGER fail404;");
        rig.restart_gateway();
        rig.hub.consume_inbox();
        assert!(rig.inbox().is_empty());
        assert_eq!(rig.posts(), vec![("d1".to_string(), "done 1".to_string(), vec!["lead".to_string()])]);
        assert_eq!(rows().iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["prompt", "notif", "prompt"], "both landed, in order");
        assert_eq!(rows()[2].1, "app", "run 2's prompt took its delivery receipt");
        assert!(rig.busy());
        rig.release(2);
        wait_for("run 2's Stop", 10, || rig.inbox_has("Stop"));
        rig.hub.consume_inbox();
        assert_eq!(rig.posts().last().cloned(), Some(("d1".to_string(), "done 2".to_string(), vec!["reviewer".to_string()])));
        assert_eq!(rig.posts().len(), 2);

        // A prompt whose row cannot be written, while any write back into
        // deliveries fails too (a best-effort restore would lose the receipt
        // there): the settlement and the row are one transaction, so the
        // receipt stays pending through every retry and a restart, and the
        // prompt that finally lands acknowledges it — never local input.
        assert!(rig.deliver("[tmm chat 2026-10-16 17:41] validator: @d1 three"));
        wait_for("run 3's prompt", 10, || rig.inbox_has("UserPromptSubmit"));
        let receipts = crate::projects::telemetry::pending_receipts(&session, "d1");
        assert_eq!(receipts.len(), 1);
        fail("prompt");
        sql(&format!("CREATE TEMP TRIGGER nodel404 BEFORE INSERT ON deliveries WHEN NEW.session = '{session}' BEGIN SELECT RAISE(ABORT, 'disk full'); END;"));
        for _ in 0..3 {
            rig.hub.consume_inbox();
            assert_eq!(crate::projects::telemetry::pending_receipts(&session, "d1"), receipts, "the receipt is still pending, its id and message");
        }
        assert!(rig.inbox_has("UserPromptSubmit") && !rig.busy());
        sql("DROP TRIGGER fail404; DROP TRIGGER nodel404;");
        rig.restart_gateway();
        rig.hub.consume_inbox();
        assert!(rig.busy());
        assert!(crate::projects::telemetry::pending_receipts(&session, "d1").is_empty());
        let (via, refs) = crate::projects::telemetry::durable_prompts(&session).pop().unwrap();
        assert_eq!(via, "app", "never converted to local input");
        assert!(refs.contains(&format!("\"id\":{}", receipts[0].0)), "the prompt names the receipt it settled: {refs}");
        assert_eq!(crate::projects::telemetry::durable_prompts(&session).len(), 3, "one row per prompt");
        rig.release(3);
        wait_for("run 3's Stop", 10, || rig.inbox_has("Stop"));
        rig.hub.consume_inbox();
        assert_eq!(rig.posts().last().cloned(), Some(("d1".to_string(), "done 3".to_string(), vec!["validator".to_string()])));
        assert_eq!(rig.posts().len(), 3);
        assert_eq!(rows().iter().filter(|r| r.0 == "notif").count(), 3, "every turn ended exactly once in the log");
        crate::projects::telemetry::PERSIST_IN_TEST.with(|p| p.set(false));
    }

    /// Board #404 round 6 (orchestrator 21:20, the P2): the room row is an
    /// effect, so a post the room refused is a failed effect. The Stop is
    /// kept, its mark is not written, the held line is not typed (the flush
    /// comes after the post), and the next pass retries the post ALONE —
    /// the end row is written once. When the room takes it: exactly one
    /// post, then the flush, then the mark.
    #[test]
    fn a_room_post_that_failed_is_retried_alone() {
        use crate::backends::dsh::tests::wait_for;
        crate::projects::telemetry::PERSIST_IN_TEST.with(|p| p.set(true));
        let Some(rig) = DshRig::start() else {
            eprintln!("skipped: no zsh, node or tmux server");
            return;
        };
        let session = rig.session.clone();
        let notifs = || crate::projects::telemetry::durable_kinds(&session).iter().filter(|k| *k == "notif").count();
        assert!(rig.deliver("[tmm chat 2026-10-16 21:40] lead: @d1 one"));
        wait_for("run 1's prompt", 10, || rig.inbox_has("UserPromptSubmit"));
        rig.hub.consume_inbox();
        let mark = crate::projects::telemetry::hook_mark(&session, "d1").unwrap();
        assert!(rig.deliver("[tmm chat 2026-10-16 21:40] reviewer: @d1 two"));
        assert_eq!(rig.held(), 1);
        rig.release(1);
        wait_for("run 1's Stop", 10, || rig.inbox_has("Stop"));
        rig.spy.1.store(3, std::sync::atomic::Ordering::SeqCst);
        for _ in 0..3 {
            rig.hub.consume_inbox();
            assert!(rig.posts().is_empty(), "the room refused it");
            assert!(rig.inbox_has("Stop"), "kept");
            assert_eq!(crate::projects::telemetry::hook_mark(&session, "d1").unwrap(), mark, "no mark before the post");
            assert_eq!((rig.held(), rig.tasks()), (1, 1), "nothing flushed before the post");
            assert_eq!(notifs(), 1, "the end fact is written once");
        }
        rig.hub.consume_inbox();
        assert_eq!(rig.posts(), vec![("d1".to_string(), "done 1".to_string(), vec!["lead".to_string()])], "exactly one post");
        assert!(rig.inbox().is_empty());
        assert!(crate::projects::telemetry::hook_mark(&session, "d1").unwrap() > mark);
        assert_eq!(notifs(), 1);
        wait_for("the held line typed on the flush", 10, || rig.tasks() == 2);
        assert_eq!(rig.held(), 0);
        crate::projects::telemetry::PERSIST_IN_TEST.with(|p| p.set(false));
    }

    /// The reviewer's combination A: the durable mark cannot be WRITTEN,
    /// the gateway restarts, then an old prompt (a late copy, numbered below
    /// the run's own envelopes) arrives. The envelope whose mark failed stays
    /// in the inbox, its later envelopes wait behind it, and polling retries
    /// the mark alone (no effect repeats); after the restart the old prompt
    /// is never accepted, and once the mark can be written everything lands,
    /// the old prompt dropped.
    #[test]
    fn a_failed_mark_write_keeps_its_envelope_across_a_restart() {
        use crate::backends::dsh::tests::wait_for;
        crate::projects::telemetry::PERSIST_IN_TEST.with(|p| p.set(true));
        let Some(mut rig) = DshRig::start() else {
            eprintln!("skipped: no zsh, node or tmux server");
            return;
        };
        let session = rig.session.clone();
        let rows = || crate::projects::telemetry::durable_turn_rows(&session);
        let sql = crate::projects::telemetry::exec_test_sql;
        let prompts = |rig: &DshRig| rig.inbox().iter().filter(|p| p["hook_event_name"] == "UserPromptSubmit").count();

        rig.mode("prompt", Some("late"));
        assert!(rig.deliver("[tmm chat 2026-10-16 17:42] lead: @d1 one"));
        wait_for("run 1", 10, || rig.tasks() == 1);
        rig.release(1);
        wait_for("the shell's prompt and Stop", 10, || rig.inbox_has("Stop"));
        sql(&format!(
            "CREATE TEMP TRIGGER mark404i BEFORE INSERT ON meta WHEN NEW.key LIKE 'hook_seq:{session}:%' BEGIN SELECT RAISE(ABORT, 'disk full'); END;
             CREATE TEMP TRIGGER mark404u BEFORE UPDATE ON meta WHEN NEW.key LIKE 'hook_seq:{session}:%' BEGIN SELECT RAISE(ABORT, 'disk full'); END;"
        ));
        for _ in 0..3 {
            rig.hub.consume_inbox();
        }
        assert_eq!(rig.inbox().len(), 2, "the prompt whose mark failed is kept; the Stop waits behind it");
        assert_eq!(rows().len(), 1, "polling retried the mark alone");
        assert!(rig.posts().is_empty());
        rig.restart_gateway();
        rig.hub.consume_inbox();
        wait_for("the late copy", 10, || prompts(&rig) == 2);
        for _ in 0..3 {
            rig.hub.consume_inbox();
        }
        assert_eq!(prompts(&rig), 2, "the old prompt is never accepted while the fence is unwritten");
        assert!(rig.posts().is_empty());
        sql("DROP TRIGGER mark404i; DROP TRIGGER mark404u;");
        rig.hub.consume_inbox();
        assert!(rig.inbox().is_empty(), "repaired: kept envelopes land, the old prompt is dropped");
        assert_eq!(rig.posts(), vec![("d1".to_string(), "done 1".to_string(), vec!["lead".to_string()])]);
        assert!(!rig.busy());
        rig.restart_gateway();
        rig.hub.consume_inbox();
        assert!(!rig.busy());
        assert_eq!(rows().last().map(|r| r.0.clone()), Some("notif".to_string()), "nothing reopened the turn");
        rig.mode("prompt", None);
        crate::projects::telemetry::PERSIST_IN_TEST.with(|p| p.set(false));
    }

    /// Board #422 round 3, H2 review P2: a REAL generated dsh shell, started
    /// through the production restart door (`up_agent` → `before_launch` →
    /// the recipe line with `TMM_LAUNCH`), names that launch in the
    /// readiness file its `zle-line-init` writes; the barrier is released on
    /// it by the production check; a person's line then opens a steer run
    /// whose claim names it too, and the hook envelope the production helper
    /// publishes carries it at top level; consumed, its prompt is recorded
    /// for `d1`. No model is called.
    #[test]
    fn a_real_dsh_shell_from_the_restart_door_names_its_launch_in_readiness_and_hooks() {
        use crate::backends::dsh::tests::wait_for;
        let Some((rig, launch)) = DshRig::start_restored("steer") else {
            eprintln!("skipped: no zsh, node or tmux server");
            return;
        };
        let state = rig.ws.join(".tmm/agents/d1/dsh/tmm");
        let field = |file: &str, at: usize| std::fs::read_to_string(state.join(file)).ok().and_then(|t| t.split_whitespace().nth(at).map(str::to_string));
        assert_eq!(field("ready", 2).as_deref(), Some(launch.as_str()), "the generated shell names its launch: {}", rig.diagnose());
        assert_eq!(crate::projects::restore_hold::release_ready(), vec![launch.clone()], "released on this launch's readiness");
        rig.type_keys("hello from a person", true);
        wait_for("the run's steer claim", 15, || rig.steer_ready());
        assert_eq!(field("steer-ready", 3).as_deref(), Some(launch.as_str()), "the plugin's claim names it too");
        wait_for("the run's prompt envelope", 10, || rig.inbox_has("UserPromptSubmit"));
        let envelopes: Vec<Value> = inbox_files(&rig.root.join("inbox")).iter().map(|f| serde_json::from_str(&std::fs::read_to_string(f).unwrap()).unwrap()).collect();
        let prompt = envelopes.iter().find(|e| e["payload"]["hook_event_name"] == "UserPromptSubmit").unwrap();
        assert_eq!(prompt["launch"], launch.as_str(), "the production helper wrote the launch at top level: {prompt}");
        rig.hub.consume_inbox();
        let recorded = crate::projects::telemetry::recent_events(&rig.session, 0).into_iter().any(|e| e.window == "d1" && e.kind == "prompt" && e.text.contains("hello from a person"));
        assert!(recorded, "its prompt is d1's: {}", rig.diagnose());
        rig.release(1);
    }

    /// Board #421: a refused rig delivery says WHY. Its window gone, the
    /// rig's `deliver` panics naming the missing target and what tmux
    /// listed, never a bare `assertion failed`.
    #[test]
    fn a_refused_rig_delivery_says_why() {
        let Some(rig) = DshRig::start_in("steer") else {
            eprintln!("skipped: no zsh, node or tmux server");
            return;
        };
        crate::tmux::run_tmux(&["new-window", "-d", "-t", &format!("={}:", rig.session), "-n", "spare", "sleep 60"]).unwrap();
        crate::tmux::run_tmux(&["kill-window", "-t", &rig.target]).unwrap();
        let refused = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| rig.deliver("[tmm chat 2026-10-18 03:00] lead: @d1 into nothing")));
        let msg = refused.expect_err("a delivery to a gone window is refused");
        let msg = msg.downcast_ref::<String>().cloned().unwrap_or_default();
        assert!(msg.starts_with("rig.deliver refused") && msg.contains("target=None") && msg.contains("spare"), "{msg}");
    }

    /// Review P2 on fac0989b: `diagnose` never panics itself. A corrupt
    /// inbox file reads as `inbox=unreadable: <path>: <error>` while every
    /// other field is still there.
    #[test]
    fn the_rig_diagnosis_survives_what_it_cannot_read() {
        let Some(rig) = DshRig::start_in("steer") else {
            eprintln!("skipped: no zsh, node or tmux server");
            return;
        };
        let dir = rig.root.join("inbox");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("0-00000000000000000001-1.json"), "{ not json").unwrap();
        let d = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| rig.diagnose())).expect("diagnose never panics");
        assert!(d.contains("inbox=unreadable: ") && d.contains("0-00000000000000000001-1.json"), "{d}");
        assert!(d.contains("target=Some(") && d.contains("tasks=0") && d.contains("ready="), "the other fields are still read: {d}");
    }

    /// Board #410, steer mode end to end — the generated plugin under the
    /// real pane, production delivery, the real helper and inbox, a fake
    /// dsh loop that claims steered input at its next step:
    /// * a line delivered while run 1's root turn is open is TYPED (the
    ///   reader's claim is the one readiness predicate), taken by
    ///   `Agent.steer` as a real UserMessage, echoed as a prompt; its sender
    ///   joins the turn's reply edge, its receipt is settled;
    /// * the next one is held while the previous steer has not echoed
    ///   (one in flight), then typed by the prompt-settled flush;
    /// * the Stop answers ALL three senders once, in one run (one dsh
    ///   process), and the reply reflects the steered lines;
    /// * in a second run, a line delivered during the cold start (before the
    ///   reader claims the pane) is HELD, then steered once the run's own
    ///   prompt settled; a multi-line message arrives as ONE line (bracketed
    ///   paste).
    #[test]
    fn steered_lines_join_the_running_turn_and_every_sender_gets_the_reply() {
        crate::projects::telemetry::PERSIST_IN_TEST.with(|p| p.set(true));
        let Some(rig) = DshRig::start_in("steer") else {
            eprintln!("skipped: no zsh, node or tmux server");
            return;
        };
        let session = rig.session.clone();
        assert!(rig.deliver("[tmm chat 2026-10-17 05:00] lead: @d1 one"));
        rig.consume_until("run 1's prompt", &|| rig.busy());
        rig.wait_for("the steer reader's claim", 10, || rig.steer_ready());
        assert!(rig.deliver("[tmm chat 2026-10-17 05:01] reviewer: @d1 steer two"));
        assert!(rig.deliver("[tmm chat 2026-10-17 05:01] validator: @d1 steer three"));
        rig.consume_until("both steers", &|| rig.steers(1).len() == 2 && crate::projects::telemetry::pending_receipts(&session, "d1").is_empty() && rig.held() == 0);
        assert_eq!(rig.steers(1), ["[tmm chat 2026-10-17 05:01] reviewer: @d1 steer two", "[tmm chat 2026-10-17 05:01] validator: @d1 steer three"]);
        assert_eq!(rig.tasks(), 1, "one run: nothing became a new dsh process");
        rig.release(1);
        rig.consume_until("run 1's reply", &|| !rig.posts().is_empty());
        let (agent, body, to) = rig.posts()[0].clone();
        assert_eq!(agent, "d1");
        assert!(body.starts_with("done 1 +") && body.contains("steer two") && body.contains("steer three"), "{body}");
        assert_eq!(to, ["lead", "reviewer", "validator"], "every sender of the turn, once");
        let prompts = crate::projects::telemetry::durable_prompts(&session);
        assert_eq!(prompts.len(), 3);
        assert!(prompts.iter().all(|(via, _)| via == "app"), "each echo settled its own receipt: {prompts:?}");
        rig.consume_until("the shell back", &|| rig.ready() && !rig.busy());

        // Run 2: a line during the cold start (the fake waits for
        // `started-2` before its turn opens) is held, then steered.
        std::fs::write(rig.ws.join("coldstart"), "").unwrap();
        assert!(rig.deliver("[tmm chat 2026-10-17 05:02] lead: @d1 two"));
        rig.wait_for("run 2", 10, || rig.tasks() == 2);
        assert!(!rig.steer_ready(), "no claim before the root turn opens");
        assert!(rig.deliver("[tmm chat 2026-10-17 05:02] reviewer: @d1 a long one\nwith a second line"));
        assert_eq!(rig.held(), 1, "nothing is typed into a TTY nobody reads");
        rig.hub.consume_inbox();
        assert_eq!(rig.held(), 1);
        std::fs::write(rig.ws.join("started-2"), "").unwrap();
        rig.consume_until("the held line steered", &|| rig.steers(2).len() == 1);
        assert_eq!(rig.steers(2), ["[tmm chat 2026-10-17 05:02] reviewer: @d1 a long one\nwith a second line"], "one line, newline kept");
        rig.release(2);
        rig.consume_until("run 2's reply", &|| rig.posts().len() == 2);
        assert_eq!(rig.posts()[1].2, ["lead", "reviewer"]);
        assert_eq!(rig.tasks(), 2);
        crate::projects::telemetry::PERSIST_IN_TEST.with(|p| p.set(false));
    }

    /// Board #410 P1-C, the hand-off between the run and the shell, in the
    /// gap between the root turn's end and the process's exit (the fake
    /// lingers there until `exit-N`), with the real plugin and shell:
    /// * two complete lines and a draft typed in the gap: the shell sends run
    ///   1's Stop FIRST, then runs each line, one per prompt, through its own
    ///   accept-line (a canary `$(touch …)` reaches dsh's argv, nothing
    ///   runs), then gives the draft back to the buffer;
    /// * a delivery that passed the gate and typed as the turn ended (its
    ///   receipt recorded, its text landing after the end): it becomes the
    ///   next run, and its receipt settles on that run's prompt;
    /// * half a paste typed in the gap, then the exit: unclean, shown as not
    ///   sent, nothing runs;
    /// * a reader killed with SIGKILL after a line in the gap: its record is
    ///   not final, shown as not sent, nothing runs.
    #[test]
    fn a_line_typed_after_the_turn_ended_runs_next_only_from_a_clean_hand_off() {
        crate::projects::telemetry::PERSIST_IN_TEST.with(|p| p.set(true));
        let Some(rig) = DshRig::start_in("steer") else {
            eprintln!("skipped: no zsh, node or tmux server");
            return;
        };
        let session = rig.session.clone();
        let canary = rig.ws.join("canary-410");
        std::fs::write(rig.ws.join("linger"), "").unwrap();
        // Two complete lines and a draft in the gap.
        assert!(rig.deliver("[tmm chat 2026-10-17 05:10] lead: @d1 one"));
        rig.consume_until("run 1's prompt", &|| rig.busy());
        rig.release(1);
        rig.wait_for("run 1's turn end", 10, || rig.ws.join("ended-1").is_file());
        assert!(!rig.steer_ready(), "no claim after the root turn ended");
        rig.type_keys(&format!("late $(touch {})", canary.display()), true);
        rig.type_keys("late two", true);
        rig.type_keys("a draft", false);
        std::thread::sleep(std::time::Duration::from_millis(300));  // grace: the hand-off must not read the TTY before tmux has written the keys typed into the gap; nothing observable says they are there (unread bytes in the tty queue) (300 ms unmeasured, chosen by hand on 2026-10-17)
        std::fs::write(rig.ws.join("exit-1"), "").unwrap();
        rig.wait_for("run 2 from the hand-off", 10, || rig.tasks() == 2);
        assert_eq!(rig.task(2), format!("late $(touch {})", canary.display()), "byte for byte, through the accept-line quoting");
        assert!(!canary.exists(), "nothing ran as shell code");
        rig.wait_for("run 2's prompt", 10, || rig.inbox_has("UserPromptSubmit"));
        let kinds: Vec<String> = rig.inbox().iter().map(|p| p["hook_event_name"].as_str().unwrap().to_string()).collect();
        assert_eq!(kinds, ["Stop", "UserPromptSubmit"], "run 1's Stop before the handed-off run's prompt");
        rig.consume_until("run 1's reply", &|| rig.posts().len() == 1);
        rig.release(2);
        std::fs::write(rig.ws.join("exit-2"), "").unwrap();
        rig.wait_for("run 3 from the hand-off", 10, || rig.tasks() == 3);
        assert_eq!(rig.task(3), "late two");
        rig.release(3);
        std::fs::write(rig.ws.join("exit-3"), "").unwrap();
        rig.consume_until("the shell back with the draft", &|| rig.ready() && rig.screen().lines().any(|l| l.contains("dsh › a draft")));
        assert_eq!(rig.tasks(), 3, "the draft is not run");
        rig.consume_until("runs 2 and 3 answered", &|| rig.posts().len() == 3);
        crate::tmux::send_keys(&rig.target, "C-u", false).unwrap();

        // A delivery that passed the gate as the turn ended.
        assert!(rig.deliver("[tmm chat 2026-10-17 05:11] lead: @d1 four"));
        rig.consume_until("run 4's prompt", &|| rig.busy() && rig.tasks() == 4);
        rig.release(4);
        rig.wait_for("run 4's turn end", 10, || rig.ws.join("ended-4").is_file());
        let raced = "[tmm chat 2026-10-17 05:11] reviewer: @d1 raced the end";
        crate::projects::telemetry::record_delivery(&session, "d1", raced, "");
        crate::tmux::send_command(&rig.target, raced).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));  // grace: the hand-off must not read the TTY before tmux has written the keys typed into the gap; nothing observable says they are there (unread bytes in the tty queue) (300 ms unmeasured, chosen by hand on 2026-10-17)
        std::fs::write(rig.ws.join("exit-4"), "").unwrap();
        rig.wait_for("run 5 from the hand-off", 10, || rig.tasks() == 5);
        assert_eq!(rig.task(5), raced);
        rig.consume_until("its receipt settled by run 5's prompt", &|| crate::projects::telemetry::pending_receipts(&session, "d1").is_empty() && rig.busy());
        assert_eq!(crate::projects::telemetry::durable_prompts(&session).last().unwrap().0, "app");
        rig.release(5);
        std::fs::write(rig.ws.join("exit-5"), "").unwrap();
        rig.consume_until("run 5 answered", &|| rig.posts().len() == 5 && rig.ready());

        // Half a paste in the gap: unclean.
        assert!(rig.deliver("[tmm chat 2026-10-17 05:12] lead: @d1 six"));
        rig.consume_until("run 6's prompt", &|| rig.busy() && rig.tasks() == 6);
        rig.release(6);
        rig.wait_for("run 6's turn end", 10, || rig.ws.join("ended-6").is_file());
        rig.type_keys("\x1b[200~half a paste", false);
        std::thread::sleep(std::time::Duration::from_millis(300));  // grace: the hand-off must not read the TTY before tmux has written the keys typed into the gap; nothing observable says they are there (unread bytes in the tty queue) (300 ms unmeasured, chosen by hand on 2026-10-17)
        std::fs::write(rig.ws.join("exit-6"), "").unwrap();
        rig.consume_until("the shell back", &|| rig.ready() && rig.posts().len() == 6);
        assert!(rig.screen().contains("not sent: half a paste"), "{}", rig.screen());
        std::thread::sleep(std::time::Duration::from_millis(300));  // grace: an unclean hand-off must not start a run; the not-sent screen above is the witness; a run-start event would replace this beat (300 ms unmeasured, chosen by hand on 2026-10-17)
        assert_eq!(rig.tasks(), 6, "nothing of an unclean hand-off runs");

        // SIGKILL after a line in the gap: not final.
        assert!(rig.deliver("[tmm chat 2026-10-17 05:13] lead: @d1 seven"));
        rig.consume_until("run 7's prompt", &|| rig.busy() && rig.tasks() == 7);
        rig.release(7);
        rig.wait_for("run 7's turn end", 10, || rig.ws.join("ended-7").is_file());
        rig.type_keys("killed with its reader", true);
        std::thread::sleep(std::time::Duration::from_millis(300));  // grace: the hand-off must not read the TTY before tmux has written the keys typed into the gap; nothing observable says they are there (unread bytes in the tty queue) (300 ms unmeasured, chosen by hand on 2026-10-17)
        let pid: i32 = std::fs::read_to_string(rig.ws.join("ended-7")).unwrap().trim().parse().unwrap();
        assert_eq!(unsafe { libc::kill(pid, libc::SIGKILL) }, 0);
        rig.consume_until("the shell back", &|| rig.ready() && !rig.busy());
        assert!(rig.screen().contains("not sent: killed with its reader"), "{}", rig.screen());
        std::thread::sleep(std::time::Duration::from_millis(300));  // grace: the killed line must not start a run; the not-sent screen above is the witness; a run-start event would replace this beat (300 ms unmeasured, chosen by hand on 2026-10-17)
        assert_eq!(rig.tasks(), 7);
        crate::projects::telemetry::PERSIST_IN_TEST.with(|p| p.set(false));
    }

    /// Board #410, the interrupt in steer mode through the ACTUAL hub path
    /// (the turn ended app-side first, then Escape): the reader decodes the
    /// lone ESC (after Node's escape-code timeout, ~500 ms) and ends the run
    /// through dsh's SIGINT exit; its claim is gone at once; a draft typed
    /// before it comes back into the shell's buffer from a clean, final
    /// hand-off, and nothing runs. And a lone `-` is refused by the shell: it
    /// would make dsh read its task from the pane the reader owns.
    #[test]
    fn a_steer_run_is_interrupted_by_escape_and_a_lone_hyphen_is_refused() {
        use crate::backends::dsh::tests::wait_for;
        let Some(rig) = DshRig::start_in("steer") else {
            eprintln!("skipped: no zsh, node or tmux server");
            return;
        };
        assert!(rig.deliver("[tmm chat 2026-10-17 05:20] lead: @d1 long task"));
        rig.consume_until("run 1's prompt", &|| rig.busy());
        wait_for("the claim", 10, || rig.steer_ready());
        // Bytes the decoder holds without a key (half a character here; a
        // lone ESC that may be the hub's interrupt is the same case) withdraw
        // the claim at once, until they are decoded — and the decoded
        // character is a draft, which admits nothing until the line is empty.
        crate::tmux::run_tmux(&["send-keys", "-t", &rig.target, "-H", "e4"]).unwrap();
        wait_for("the claim withdrawn while a byte is undecoded", 5, || !rig.steer_ready());
        assert!(rig.busy(), "the run goes on");
        crate::tmux::run_tmux(&["send-keys", "-t", &rig.target, "-H", "b8", "ad"]).unwrap();
        let witness = || std::fs::read_to_string(rig.ws.join(".tmm/agents/d1/dsh/tmm/reader-witness")).unwrap_or_default();
        wait_for("the reader decoded the character into a draft (the test-only witness)", 5, || witness() == r#"{"line":"中","pending":0}"#);
        assert!(!rig.steer_ready(), "the decoded character is a draft in the line: it admits nothing");
        crate::tmux::send_keys(&rig.target, "BSpace", false).unwrap();
        wait_for("the claim back with the line empty", 5, || rig.steer_ready());
        rig.type_keys("a draft", false);
        crate::test_wait::until("the draft withdrew the claim", std::time::Duration::from_secs(5), || !rig.steer_ready());
        let at = std::time::Instant::now();
        rig.hub_interrupt();
        assert!(!rig.busy(), "the hub ended the turn app-side first");
        wait_for("the claim gone", 5, || !rig.steer_ready());
        rig.consume_until("the shell back", &|| rig.ready());
        assert!(at.elapsed() < std::time::Duration::from_secs(3), "{:?}", at.elapsed());
        rig.consume_until("the run's Stop consumed", &|| rig.inbox().is_empty());
        rig.consume_until("the draft back in the buffer", &|| rig.screen().lines().any(|l| l.contains("dsh › a draft")));
        assert_eq!(rig.tasks(), 1, "nothing ran");
        assert!(rig.posts().is_empty(), "an interrupted turn posts nothing");
        crate::tmux::send_keys(&rig.target, "C-u", false).unwrap();
        // A lone `-`.
        rig.type_keys("-", true);
        wait_for("the refusal", 5, || rig.screen().contains("not sent: a lone '-' is not a message"));
        std::thread::sleep(std::time::Duration::from_millis(300));  // grace: the refused lone dash must not start a run; the refusal on screen above is the witness; a run-start event would replace this beat (300 ms unmeasured, chosen by hand on 2026-10-17)
        assert_eq!(rig.tasks(), 1, "no run for a lone '-'");
        assert!(rig.ready());
    }

    /// Board #410 review P1-A, through the real plugin → hand-off → zsh
    /// path: a NUL in a line refuses it whole — in the turn (never steered)
    /// and in the gap (never split into two lines); a handed-off line and a
    /// given-back draft are MESSAGES, so a leading `!` is never the shell
    /// escape and shell metacharacters reach dsh's argv as text; a draft
    /// with a NUL is shown as not sent and nothing runs. No canary, no extra
    /// run.
    #[test]
    fn a_nul_or_a_bang_in_a_typed_line_never_runs_as_shell_code() {
        use crate::backends::dsh::tests::wait_for;
        let Some(rig) = DshRig::start_in("steer") else {
            eprintln!("skipped: no zsh, node or tmux server");
            return;
        };
        let canary = |k: usize| rig.ws.join(format!("canary-{k}"));
        let nul = || crate::tmux::run_tmux(&["send-keys", "-t", &rig.target, "-H", "00"]).unwrap();
        std::fs::write(rig.ws.join("linger"), "").unwrap();
        assert!(rig.deliver("[tmm chat 2026-10-17 08:00] lead: @d1 one"));
        rig.consume_until("run 1's prompt", &|| rig.busy());
        wait_for("the claim", 10, || rig.steer_ready());
        // In the turn: `safe<NUL>!touch …` pasted.
        rig.type_keys("\x1b[200~safe", false);
        nul();
        rig.type_keys(&format!("!touch {}\x1b[201~", canary(1).display()), true);
        wait_for("the refusal", 5, || rig.screen().contains("not sent: unsupported control byte"));
        std::thread::sleep(std::time::Duration::from_millis(300));  // grace: no half of the refused paste may be steered; the refusal on screen above is the witness; a steer event would replace this beat (300 ms unmeasured, chosen by hand on 2026-10-17)
        assert!(rig.steers(1).is_empty(), "no half of it is steered");
        rig.release(1);
        wait_for("run 1's turn end", 10, || rig.ws.join("ended-1").is_file());
        // In the gap: the same paste, a `!` line, metacharacters, a `!` draft.
        rig.type_keys("\x1b[200~safe", false);
        nul();
        rig.type_keys(&format!("!touch {}\x1b[201~", canary(2).display()), true);
        rig.type_keys(&format!("!touch {}", canary(3).display()), true);
        let meta = format!("x; touch {c4} && `touch {c5}` | touch {c5} > {c5}", c4 = canary(4).display(), c5 = canary(5).display());
        rig.type_keys(&meta, true);
        rig.type_keys(&format!("!touch {}", canary(6).display()), false);
        std::thread::sleep(std::time::Duration::from_millis(300));  // grace: the hand-off must not read the TTY before tmux has written the keys typed into the gap; nothing observable says they are there (unread bytes in the tty queue) (300 ms unmeasured, chosen by hand on 2026-10-17)
        std::fs::write(rig.ws.join("exit-1"), "").unwrap();
        wait_for("run 2 from the hand-off", 10, || rig.tasks() == 2);
        assert_eq!(rig.task(2), format!("!touch {}", canary(3).display()), "a handed-off `!` line is a message");
        rig.release(2);
        std::fs::write(rig.ws.join("exit-2"), "").unwrap();
        wait_for("run 3 from the hand-off", 10, || rig.tasks() == 3);
        assert_eq!(rig.task(3), meta, "metacharacters are text");
        rig.release(3);
        std::fs::write(rig.ws.join("exit-3"), "").unwrap();
        wait_for("the draft back", 10, || rig.screen().lines().any(|l| l.contains("dsh › !touch")));
        crate::tmux::send_keys(&rig.target, "Enter", false).unwrap();
        wait_for("the draft as run 4", 10, || rig.tasks() == 4);
        assert_eq!(rig.task(4), format!("!touch {}", canary(6).display()), "a given-back `!` draft is a message");
        wait_for("run 4's claim", 10, || rig.steer_ready());
        rig.release(4);
        wait_for("run 4's turn end", 10, || rig.ws.join("ended-4").is_file());
        // A draft with a NUL in the gap: shown, nothing runs.
        rig.type_keys("\x1b[200~d", false);
        nul();
        rig.type_keys(&format!("!touch {}\x1b[201~", canary(7).display()), false);
        std::thread::sleep(std::time::Duration::from_millis(300));  // grace: the hand-off must not read the TTY before tmux has written the keys typed into the gap; nothing observable says they are there (unread bytes in the tty queue) (300 ms unmeasured, chosen by hand on 2026-10-17)
        std::fs::write(rig.ws.join("exit-4"), "").unwrap();
        wait_for("the shell back", 10, || rig.screen().contains("not sent: d␀!touch"));
        std::thread::sleep(std::time::Duration::from_millis(300));  // grace: the handed-off draft must not start a run; the not-sent screen above is the witness; a run-start event would replace this beat (300 ms unmeasured, chosen by hand on 2026-10-17)
        assert_eq!(rig.tasks(), 4, "no extra run");
        for k in 1..=7 {
            assert!(!canary(k).exists(), "canary {k} ran as shell code");
        }
    }

    /// Board #410 review P1-B: the pane is admitted only from a complete
    /// admission state.
    /// * A person's half paste in the turn (no byte pending, the paste
    ///   open) withdraws the claim: a hub send is HELD, never typed inside
    ///   it; once the person's line is entered and steered, its prompt's
    ///   flush types the held line, which is steered on its own.
    /// * A draft given back after the turn: the shell is not ready while it
    ///   is in the buffer — not while the Stop's publication is held, not at
    ///   the Stop's flush, not at a later flush. Submitted, it is its own run
    ///   and the held line steers into that run, never joined to the draft.
    #[test]
    fn a_half_paste_or_a_given_back_draft_keeps_a_delivery_out() {
        use crate::backends::dsh::tests::wait_for;
        crate::projects::telemetry::PERSIST_IN_TEST.with(|p| p.set(true));
        let Some(rig) = DshRig::start_in("steer") else {
            eprintln!("skipped: no zsh, node or tmux server");
            return;
        };
        let session = rig.session.clone();
        let shell_ready = || rig.ws.join(".tmm/agents/d1/dsh/tmm/ready").is_file();
        std::fs::write(rig.ws.join("linger"), "").unwrap();
        assert!(rig.deliver("[tmm chat 2026-10-17 08:10] lead: @d1 one"));
        rig.consume_until("run 1's prompt", &|| rig.busy());
        wait_for("the claim", 10, || rig.steer_ready());
        rig.type_keys("\x1b[200~half", false);
        wait_for("the claim withdrawn while the paste is open", 5, || !rig.steer_ready());
        let hub = "[tmm chat 2026-10-17 08:11] reviewer: @d1 from the hub";
        assert!(rig.deliver(hub));
        assert_eq!(rig.held(), 1, "held, never typed into the open paste");
        rig.hub.consume_inbox();
        crate::projects::delivery::flush(&session, "d1");
        assert_eq!(rig.held(), 1);
        rig.type_keys(" paste\x1b[201~", true);
        rig.consume_until("both steered", &|| rig.steers(1).len() == 2 && rig.held() == 0);
        assert_eq!(rig.steers(1), ["half paste", hub], "each line on its own");
        rig.release(1);
        wait_for("run 1's turn end", 10, || rig.ws.join("ended-1").is_file());
        // A draft in the gap, a delivery held behind it, the Stop held.
        rig.type_keys("my draft", false);
        let two = "[tmm chat 2026-10-17 08:12] validator: @d1 held two";
        assert!(rig.deliver(two));
        assert_eq!(rig.held(), 1);
        rig.mode("stop", Some("hold"));
        std::thread::sleep(std::time::Duration::from_millis(300));  // grace: the hand-off must not read the TTY before tmux has written the keys typed into the gap; nothing observable says they are there (unread bytes in the tty queue) (300 ms unmeasured, chosen by hand on 2026-10-17)
        std::fs::write(rig.ws.join("exit-1"), "").unwrap();
        // The shell is inside the Stop's publication once it has closed the
        // run (`open` gone); ZLE paints the buffer only after that handler.
        wait_for("the Stop being published", 10, || !rig.ws.join(".tmm/agents/d1/dsh/tmm/open").exists());
        assert!(!rig.inbox_has("Stop"), "the Stop's publication is still held");
        crate::projects::delivery::flush(&session, "d1");
        assert_eq!(rig.held(), 1, "no release while the Stop is held");
        rig.consume_until("run 1's reply (the Stop's flush)", &|| rig.posts().len() == 1);
        wait_for("the draft back", 10, || rig.screen().lines().any(|l| l.contains("dsh › my draft")));
        crate::projects::delivery::flush(&session, "d1");
        assert_eq!(rig.held(), 1, "no release while the draft is in the buffer");
        assert!(!shell_ready(), "a buffer with a draft is not ready");
        assert_eq!(rig.tasks(), 1);
        crate::tmux::send_keys(&rig.target, "Enter", false).unwrap();
        rig.consume_until("the held line steered into the draft's run", &|| rig.steers(2).len() == 1 && rig.held() == 0);
        assert_eq!(rig.task(2), "my draft", "the draft alone");
        assert_eq!(rig.steers(2), [two]);
        rig.release(2);
        std::fs::write(rig.ws.join("exit-2"), "").unwrap();
        rig.consume_until("the shell back and ready", &|| rig.posts().len() == 2 && shell_ready());
        assert_eq!(rig.tasks(), 2);
        crate::projects::telemetry::PERSIST_IN_TEST.with(|p| p.set(false));
    }

    /// Board #410 review P1-C: the run's first prompt is published only once
    /// its reader is whole (dsh awaits the plugin's `apply`, which awaits the
    /// message factory). With the factory held: no prompt, no claim, a hub
    /// line held; once it loads, the claim is on file when the prompt is in
    /// the inbox, and consuming that prompt alone — no feed read, no new
    /// delivery, no turn end — steers the held line into this run, whose
    /// reply then answers both senders.
    #[test]
    fn a_line_held_through_a_slow_factory_steers_the_run_once_its_reader_is_whole() {
        use crate::backends::dsh::tests::wait_for;
        let Some(rig) = DshRig::start_in("steer") else {
            eprintln!("skipped: no zsh, node or tmux server");
            return;
        };
        std::fs::write(rig.ws.join("factory-hold"), "").unwrap();
        assert!(rig.deliver("[tmm chat 2026-10-17 08:20] lead: @d1 one"));
        wait_for("run 1", 10, || rig.tasks() == 1);
        let two = "[tmm chat 2026-10-17 08:20] reviewer: @d1 two";
        crate::test_wait::until("the factory gate holds the plugin", std::time::Duration::from_secs(10), || rig.ws.join("factory-waiting").exists());
        assert!(rig.deliver(two));
        assert_eq!(rig.held(), 1);
        rig.hub.consume_inbox();
        assert!(!rig.inbox_has("UserPromptSubmit") && !rig.busy(), "no prompt before the reader is whole");
        assert!(!rig.steer_ready() && !rig.ws.join("applied-1").exists());
        assert_eq!(rig.held(), 1);
        std::fs::write(rig.ws.join("factory-go"), "").unwrap();
        wait_for("the first prompt", 10, || rig.inbox_has("UserPromptSubmit"));
        assert!(rig.steer_ready(), "the claim is on file before the prompt is consumed");
        rig.consume_until("the held line steered by the prompt's own flush", &|| !rig.steers(1).is_empty());
        assert_eq!(rig.steers(1), [two]);
        rig.release(1);
        rig.consume_until("a reply", &|| !rig.posts().is_empty());
        assert_eq!(rig.posts()[0].2, ["lead", "reviewer"]);
        assert_eq!(rig.tasks(), 1);
    }

    /// Board #410 review round 2, P1-B residual: a person's draft in the
    /// running turn — typed, or a paste closed before its Enter — admits no
    /// delivery. The hub line is held (through a consume and a flush), the
    /// person's Enter steers their exact line, and that prompt's own flush
    /// steers the hub line on its own, with its receipt and its requester.
    #[test]
    fn a_persons_draft_in_the_turn_keeps_a_delivery_out_until_it_is_entered() {
        use crate::backends::dsh::tests::wait_for;
        crate::projects::telemetry::PERSIST_IN_TEST.with(|p| p.set(true));
        let Some(rig) = DshRig::start_in("steer") else {
            eprintln!("skipped: no zsh, node or tmux server");
            return;
        };
        let session = rig.session.clone();
        assert!(rig.deliver("[tmm chat 2026-10-17 10:00] lead: @d1 one"));
        rig.consume_until("run 1's prompt", &|| rig.busy());
        wait_for("the claim", 10, || rig.steer_ready());
        let hubs = ["[tmm chat 2026-10-17 10:01] reviewer: @d1 after a typed draft", "[tmm chat 2026-10-17 10:02] validator: @d1 after a closed paste"];
        for (draft, hub) in [("human draft", hubs[0]), ("\x1b[200~pasted\x1b[201~", hubs[1])] {
            rig.type_keys(draft, false);
            wait_for("the claim withdrawn by the draft", 5, || !rig.steer_ready());
            assert!(rig.deliver(hub));
            assert_eq!(rig.held(), 1, "held, never joined to the draft");
            rig.hub.consume_inbox();
            crate::projects::delivery::flush(&session, "d1");
            assert_eq!(rig.held(), 1);
            let n = rig.steers(1).len();
            crate::tmux::send_keys(&rig.target, "Enter", false).unwrap();
            rig.consume_until("the draft, then the hub line, steered", &|| rig.steers(1).len() == n + 2 && rig.held() == 0);
        }
        assert_eq!(rig.steers(1), ["human draft", hubs[0], "pasted", hubs[1]], "each line exactly, on its own");
        rig.consume_until("every receipt settled", &|| crate::projects::telemetry::pending_receipts(&session, "d1").is_empty());
        rig.release(1);
        rig.consume_until("run 1's reply", &|| !rig.posts().is_empty());
        assert_eq!(rig.posts()[0].2, ["lead", "human", "reviewer", "validator"], "the person's own lines join as the human");
        assert_eq!(rig.tasks(), 1);
        crate::projects::telemetry::PERSIST_IN_TEST.with(|p| p.set(false));
    }

    /// Board #410 review round 2, P1-C: the interrupt keys keep their
    /// meaning inside an unfinished paste. The ACTUAL hub interrupt
    /// (Escape, decoded as a lone ESC) and ^C, each with a paste open: the
    /// claim is withdrawn, the dsh process ends, no reply is posted, and the
    /// unclean draft is shown as not sent, never run.
    #[test]
    fn an_interrupt_ends_a_steer_run_from_inside_an_open_paste() {
        use crate::backends::dsh::tests::wait_for;
        let Some(rig) = DshRig::start_in("steer") else {
            eprintln!("skipped: no zsh, node or tmux server");
            return;
        };
        let claim = rig.ws.join(".tmm/agents/d1/dsh/tmm/steer-ready");
        for (n, text, hub) in [(1usize, "half by escape", true), (2, "half by ctrl-c", false)] {
            assert!(rig.deliver(&format!("[tmm chat 2026-10-17 10:1{n}] lead: @d1 run {n}")));
            rig.consume_until("the run's prompt", &|| rig.busy() && rig.tasks() == n);
            wait_for("the claim", 10, || rig.steer_ready());
            let pid: i32 = std::fs::read_to_string(&claim).unwrap().split(' ').next().unwrap().parse().unwrap();
            rig.type_keys(&format!("\x1b[200~{text}"), false);
            wait_for("the claim withdrawn by the open paste", 5, || !rig.steer_ready());
            if hub {
                rig.hub_interrupt();
                assert!(!rig.busy(), "the hub ended the turn app-side");
            } else {
                crate::tmux::send_keys(&rig.target, "C-c", false).unwrap();
            }
            wait_for("the dsh process gone", 5, || unsafe { libc::kill(pid, 0) } != 0);
            rig.consume_until("the shell back with the draft not sent", &|| rig.screen().contains(&format!("not sent: {text}")) && rig.inbox().is_empty() && !rig.busy());
            assert!(!rig.steer_ready());
        }
        std::thread::sleep(std::time::Duration::from_millis(300));  // grace: a draft the abort left must not start a run; the not-sent screen above is the witness; a run-start event would replace this beat (300 ms unmeasured, chosen by hand on 2026-10-17)
        assert_eq!(rig.tasks(), 2, "no draft ran");
        assert!(rig.posts().is_empty(), "an aborted run posts nothing");
        assert!(rig.steers(1).is_empty() && rig.steers(2).is_empty());
    }

    /// Board #404 P1-C2, the helper contract itself: with `TMM_HOOK_SEQ` its
    /// exit status is a receipt (1 when the envelope did not reach the
    /// inbox); without one it stays fail-soft (0 always), as every other
    /// backend's hooks rely on.
    #[test]
    fn the_helpers_exit_is_a_receipt_only_for_a_numbered_producer() {
        use std::os::unix::fs::PermissionsExt;
        let root = crate::config::test_scratch("tmm-receipt");
        let hub = AgentNotificationHub::load_at(root.clone());
        hub.ensure_helper().unwrap();
        // `reads`: whether the helper reads its payload on this path. With no
        // pane, or an inbox mktemp cannot write into, it exits BEFORE reading,
        // and rightly (board #428): a producer that writes then gets a broken
        // pipe (1 of 20 at once, 20 of 20 after a 0.2 s delay, validator,
        // 2026-10-19). So on those
        // paths the helper is let exit first, the late write is made anyway,
        // and only the exit code — the receipt — is asserted.
        let run = |seq: Option<&str>, pane: Option<&str>, reads: bool| {
            let mut cmd = std::process::Command::new("/bin/sh");
            cmd.arg("-c").arg(hub.helper_command("dsh")).env_remove("TMM_HOOK_SEQ").env_remove("TMUX_PANE");
            if let Some(seq) = seq {
                cmd.env("TMM_HOOK_SEQ", seq);
            }
            if let Some(pane) = pane {
                cmd.env("TMUX_PANE", pane);
            }
            let mut child = cmd.stdin(std::process::Stdio::piped()).spawn().unwrap();
            use std::io::Write;
            let mut stdin = child.stdin.take().unwrap();
            let payload = b"{\"hook_event_name\":\"Stop\"}\n";
            if reads {
                stdin.write_all(payload).unwrap();
                drop(stdin);
                return child.wait().unwrap().code();
            }
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
            let status = loop {
                if let Some(status) = child.try_wait().unwrap() {
                    break status;
                }
                if std::time::Instant::now() >= deadline {
                    let _ = child.kill();
                    panic!("seq={seq:?} pane={pane:?}: the helper waited for its payload on a path that exits before reading");
                }
                std::thread::sleep(std::time::Duration::from_millis(20));  // wait: the helper exits, polled every 20 ms; at the deadline the child is killed before the panic, which until() cannot do
            };
            match stdin.write_all(payload) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => {}
                Err(e) => panic!("seq={seq:?} pane={pane:?}: {e}"),
            }
            status.code()
        };
        assert_eq!(run(Some("5"), Some("%7"), true), Some(0), "published");
        assert_eq!(run(Some("6"), None, false), Some(1), "no pane: nothing published, and it says so");
        assert_eq!(run(None, None, false), Some(0), "an unnumbered caller is never failed");
        std::fs::set_permissions(root.join("inbox"), std::fs::Permissions::from_mode(0o500)).unwrap();
        assert_eq!(run(Some("7"), Some("%7"), false), Some(1), "the write failed: no receipt");
        assert_eq!(run(None, Some("%7"), false), Some(0), "fail-soft for every other backend");
        std::fs::set_permissions(root.join("inbox"), std::fs::Permissions::from_mode(0o700)).unwrap();
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Board #404 P1-C / P2-E: a producer's `TMM_HOOK_SEQ` names the inbox
    /// file (digits only, zero-padded); without one the name keeps its old
    /// `<secs>-<pid>` shape. One order for a mixed directory: the second,
    /// then the sequence (missing = 0), then arrival.
    #[test]
    fn the_helper_names_a_producers_sequence_and_the_inbox_honours_it() {
        let root = crate::config::test_scratch("tmm-seq");
        let hub = AgentNotificationHub::load_at(root.clone());
        hub.ensure_helper().unwrap();
        let run = |seq: Option<&str>| {
            let mut cmd = std::process::Command::new("/bin/sh");
            cmd.arg("-c").arg(hub.helper_command("dsh")).env("TMUX_PANE", "%7").env_remove("TMM_HOOK_SEQ");
            if let Some(seq) = seq {
                cmd.env("TMM_HOOK_SEQ", seq);
            }
            let mut child = cmd.stdin(std::process::Stdio::piped()).spawn().unwrap();
            use std::io::Write;
            child.stdin.take().unwrap().write_all(b"{\"hook_event_name\":\"Stop\"}\n").unwrap();
            child.wait().unwrap();
        };
        run(Some("1792123456789012"));
        run(Some("12; rm -rf x"));
        run(None);
        let names: Vec<String> = std::fs::read_dir(root.join("inbox")).unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .filter(|n| n.ends_with(".json"))
            .collect();
        let shapes: Vec<usize> = { let mut v: Vec<usize> = names.iter().map(|n| n.split('-').count()).collect(); v.sort(); v };
        assert_eq!(shapes, [2, 2, 3], "only a valid sequence changes the name: {names:?}");
        assert!(names.iter().any(|n| n.split('-').nth(1) == Some("00001792123456789012")), "{names:?}");

        // A mixed directory within one second: two unsequenced names (an older
        // helper's, or another backend's) and two sequenced ones whose pids
        // run against their sequence.
        let dir = root.join("order");
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["100-900.json", "100-00000000000000000002-1.json", "100-100.json", "100-00000000000000000001-9.json", "99-00000000000000000009-5.json"] {
            std::fs::write(dir.join(name), "{}").unwrap();
        }
        let order: Vec<String> = inbox_files(&dir).iter().map(|p| p.file_name().unwrap().to_string_lossy().to_string()).collect();
        assert_eq!(
            order,
            ["99-00000000000000000009-5.json", "100-100.json", "100-900.json", "100-00000000000000000001-9.json", "100-00000000000000000002-1.json"],
            "the second; then the sequence, none = 0 (an unsequenced pair keeps today's order); then the name"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn reply_targets_are_addressed_once_and_replies_do_not_loop() {
        assert_eq!(
            reply_targets("",
                "[tmm chat 2026-09-08 08:00] lead: @dev fix it\n\
                 [tmm chat 2026-09-08 08:01] reviewer: @dev check it\n\
                 [tmm chat 2026-09-08 08:02] lead: @dev one more thing"
            ),
            vec!["lead", "reviewer"]
        );
        assert_eq!(reply_targets("", "[tmm chat 2026-09-08 08:03] human: @dev ship it"), vec!["human"], "recorded to the human (#289)");
        assert!(reply_targets("", "[tmm chat 2026-09-08 08:04] lead: [reply] looks good").is_empty());
        assert!(reply_targets("", "[tmm chat 2026-09-08 08:05] worker: [done] old completion").is_empty());
    }

    /// Board #257: one combined prompt of held lines replies to each distinct
    /// requester once; `[reply]` lines in it add nobody.
    #[test]
    fn a_combined_prompt_replies_once_to_each_requester() {
        let combined = [
            "[tmm chat 2026-09-28 03:00] lead: @dev one",
            "[tmm chat 2026-09-28 03:01] validator: @dev two\nwith a second line",
            "[tmm chat 2026-09-28 03:02] lead: @dev three",
            "[tmm chat 2026-09-28 03:03] builder: [reply] fyi",
        ]
        .join("\n\n");
        assert_eq!(reply_targets("", &combined), vec!["lead", "validator"]);
    }

    /// #257 review (validator 04:48, orchestrator 04:49 item 4): a combined
    /// prompt of held lines whose FIRST line carries a multi-KB team context
    /// puts the second requester past the activity text's 1024-char cut.
    /// Held → one combined prompt → submitted → server restart before Stop
    /// → Stop: BOTH requesters get the reply, once each, because the row
    /// stores its requesters parsed from the full prompt. Through the real
    /// database (PERSIST_IN_TEST), the path a restart actually reads.
    #[test]
    fn a_restart_after_a_long_combined_prompt_still_replies_to_every_requester() {
        use crate::projects::telemetry::{record_prompt, PERSIST_IN_TEST};
        crate::projects::tests::use_test_store();
        PERSIST_IN_TEST.with(|p| p.set(true));
        let session = format!("combined-restart-{}", uuid::Uuid::new_v4());
        let context = format!("[tmm team context — background]\n{}\n[/tmm team context]", "room row ".repeat(400));
        let combined = [
            format!("[tmm chat 2026-09-28 04:40] lead: @v first ask\n\n{context}"),
            "[tmm chat 2026-09-28 04:41] validator: @v second ask".to_string(),
        ]
        .join("\n\n");
        assert!(combined.find("validator:").unwrap() > 1024, "the second requester sits past the text cut");
        let root = crate::config::test_scratch("tmm-combined");
        let hub = AgentNotificationHub::load_at(root.clone());
        hub.start_turn(&session, "v", reply_targets("", &combined));
        record_prompt(&session, "v", &combined);
        // validator 05:04 / orchestrator 05:05: the row carries its senders
        // the moment record_prompt returns — one INSERT, no second write.
        let rows = crate::projects::telemetry::test_prompt_rows(&session, "v");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].1.as_deref(), Some(r#"["lead","validator"]"#), "text and requesters in the same row: {rows:?}");
        let mut texts = Vec::new();
        crate::projects::telemetry::recent_events(&session, 0).into_iter().filter(|e| e.kind == "prompt").for_each(|e| texts.push(e.text));
        assert!(!texts[0].contains("validator:"), "the stored display text really is cut before the second sender");

        // Restart before the Stop: a fresh hub, and a fresh turn record.
        crate::projects::telemetry::forget_process_state(&session);
        let restarted = AgentNotificationHub::load_at(root.clone());
        let got = restarted.take_reply_targets(&session, "v");
        PERSIST_IN_TEST.with(|p| p.set(false));
        assert_eq!(got, vec!["lead".to_string(), "validator".to_string()], "both, once each, in order");
        let _ = std::fs::remove_dir_all(root);
    }

    /// validator 05:04: a failed write can never leave a durable prompt row
    /// without its senders. The one INSERT carries both, so an injected
    /// failure (TEMP trigger) leaves NO row at all — never a truncated text
    /// with NULL requesters — and nothing reads a half-written edge.
    #[test]
    fn a_failed_prompt_write_leaves_no_row_without_its_requesters() {
        use crate::projects::telemetry::{record_prompt, test_exec_sql, test_prompt_rows, PERSIST_IN_TEST};
        crate::projects::tests::use_test_store();
        PERSIST_IN_TEST.with(|p| p.set(true));
        let session = format!("prompt-fault-{}", uuid::Uuid::new_v4());
        test_exec_sql(&format!(
            "CREATE TEMP TRIGGER prompt_fault BEFORE INSERT ON activity WHEN NEW.session = '{session}' AND NEW.kind = 'prompt'
             BEGIN SELECT RAISE(ABORT, 'injected'); END;"
        ));
        record_prompt(&session, "v", "[tmm chat 2026-09-28 05:05] lead: @v ask");
        test_exec_sql("DROP TRIGGER prompt_fault;");
        let after_fault = test_prompt_rows(&session, "v");
        record_prompt(&session, "v", "[tmm chat 2026-09-28 05:06] validator: @v ask");
        let after = test_prompt_rows(&session, "v");
        PERSIST_IN_TEST.with(|p| p.set(false));
        assert!(after_fault.is_empty(), "the failed INSERT wrote nothing: {after_fault:?}");
        assert!(after.iter().all(|(_, r)| r.is_some()), "every durable prompt row has its requesters: {after:?}");
        assert_eq!(after.len(), 1);
    }

    /// Board #13 (Claude Code 2.1.318): a finished background task makes
    /// Claude submit a `<task-notification>` prompt by itself. Through the
    /// one prompt door: it starts a turn whose reply goes to no one (also
    /// after a restart, from the log), joins an open turn without adding
    /// anyone, and the same XML pasted by a person, or from a CLI that is not
    /// Claude, is still that person's input.
    #[test]
    fn a_clis_own_prompt_opens_or_joins_the_turn_and_asks_no_one() {
        use crate::backends::Backend;
        use crate::projects::telemetry::PERSIST_IN_TEST;
        crate::projects::tests::use_test_store();
        PERSIST_IN_TEST.with(|p| p.set(true));
        let bg = "<task-notification>\n<task-id>b4hc3uwf8</task-id>\n<tool-use-id>toolu_1</tool-use-id>\n<output-file>/tmp/claude-1000/x/tasks/b4hc3uwf8.output</output-file>\n<status>completed</status>\n<summary>Background command \"ls\" completed (exit code 0)</summary>\n</task-notification>";
        let root = crate::config::test_scratch("tmm-cli-own");
        let hub = AgentNotificationHub::load_at(root.clone());
        let fresh = || format!("cli-own-{}", uuid::Uuid::new_v4());

        // It STARTS a turn: the reply edge names no one, before and after a restart.
        let s = fresh();
        hub.open_prompt(&s, "dev", Some(Backend::Claude), bg, None);
        assert!(hub.holds_edge(&s, "dev"), "it opened the turn's edge");
        assert!(hub.take_reply_targets(&s, "dev").is_empty());
        let s = fresh();
        hub.open_prompt(&s, "dev", Some(Backend::Claude), bg, None);
        crate::projects::telemetry::forget_process_state(&s);
        assert!(AgentNotificationHub::load_at(root.clone()).take_reply_targets(&s, "dev").is_empty(), "the log names no one either");

        // It JOINS an open turn: the turn keeps its requesters, and adds none.
        let s = fresh();
        hub.open_prompt(&s, "dev", Some(Backend::Claude), "[tmm chat 2026-11-05 08:30] lead: @dev run the suite", None);
        hub.open_prompt(&s, "dev", Some(Backend::Claude), bg, None);
        assert_eq!(hub.take_reply_targets(&s, "dev"), vec!["lead".to_string()]);

        // Controls: a person pasting it, and a CLI that is not Claude.
        for (backend, prompt) in [(Some(Backend::Claude), format!("what is this? {bg}")), (Some(Backend::Codex), bg.to_string()), (None, bg.to_string())] {
            let s = fresh();
            hub.open_prompt(&s, "dev", backend, &prompt, None);
            assert_eq!(hub.take_reply_targets(&s, "dev"), vec!["human".to_string()], "{backend:?}");
        }
        PERSIST_IN_TEST.with(|p| p.set(false));
        let _ = std::fs::remove_dir_all(root);
    }

    /// Board #13 end to end, through the hook inbox (the door reads the
    /// envelope's backend): the measured 2.1.318 prompt for a finished
    /// background command opens the managed claude's turn, its row is
    /// `via: cli` with the summary only, the status runs and then rests, and
    /// the Stop's reply is recorded in the room for no one.
    #[test]
    fn claude_background_task_notification_through_the_inbox_asks_no_one() {
        crate::projects::tests::use_test_store();
        let session = format!("tmm-bgtask-{}", std::process::id());
        let ws = crate::config::test_scratch("tmm-bgtask-ws");
        std::fs::create_dir_all(ws.join(".tmm/agents/cl")).unwrap();
        std::fs::write(ws.join(".tmm/agents/cl/launch.json"), "{}").unwrap();
        let created = std::process::Command::new("tmux")
            .args(["new-session", "-d", "-s", &session, "-n", "cl", "-c", &ws.to_string_lossy(), "sleep 60"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !created {
            eprintln!("no tmux server — skipping");
            return;
        }
        let adopted = crate::projects::adopt(&session, Some("bgtask-test")).is_ok();
        let pane_id = String::from_utf8(
            std::process::Command::new("tmux").args(["display-message", "-p", "-t", &session, "#{pane_id}"]).output().unwrap().stdout,
        )
        .unwrap()
        .trim()
        .to_string();
        struct Spy(std::sync::Mutex<Vec<(String, Vec<String>)>>);
        impl RoomPoster for Spy {
            fn post_final(&self, _session: &str, _agent: &str, _end: Option<i64>, body: &str, reply_to: &[String]) -> Result<(), String> {
                self.0.lock().unwrap().push((body.into(), reply_to.to_vec()));
                Ok(())
            }
        }
        let spy = std::sync::Arc::new(Spy(std::sync::Mutex::new(Vec::new())));
        let root = crate::config::test_scratch("tmm-bgtask-hub");
        let hub = AgentNotificationHub::load_at(root.clone());
        hub.set_room_poster(spy.clone());
        std::fs::create_dir_all(root.join("inbox")).unwrap();
        let drop = |name: &str, payload: Value| {
            std::fs::write(root.join("inbox").join(name), serde_json::to_vec(&json!({"backend": "claude", "pane_id": pane_id, "payload": payload})).unwrap()).unwrap();
            hub.consume_inbox();
        };
        let bg = "<task-notification>\n<task-id>b4hc3uwf8</task-id>\n<tool-use-id>toolu_bdrk_01MYxHQnP3B8gZudJRYkWRNv</tool-use-id>\n<output-file>/tmp/claude-1000/-tmp-ws/1f05/tasks/b4hc3uwf8.output</output-file>\n<status>completed</status>\n<summary>Background command \"Sleep 4s then print ok-b4\" completed (exit code 0)</summary>\n</task-notification>";
        drop("1-prompt.json", json!({"hook_event_name": "UserPromptSubmit", "session_id": "1f05", "prompt": bg}));
        if adopted {
            let status = crate::projects::telemetry::derive(&session, "cl", 0).state;
            let prompt = crate::projects::telemetry::recent_events(&session, 0).into_iter().rfind(|e| e.kind == "prompt").expect("the prompt is a turn fact");
            assert_eq!((prompt.via.as_str(), prompt.text.as_str()), ("cli", "Background command \"Sleep 4s then print ok-b4\" completed (exit code 0)"));
            assert!(!prompt.text.contains("/tmp/"), "the output file stays out of the feed");
            assert_eq!(status, "running", "the prompt opened the turn");
            drop("2-stop.json", json!({"hook_event_name": "Stop", "session_id": "1f05", "last_assistant_message": "The command finished with exit code 0."}));
            assert_eq!(spy.0.lock().unwrap().clone(), vec![("The command finished with exit code 0.".to_string(), Vec::<String>::new())], "recorded in the room, delivered to no one");
            assert_ne!(crate::projects::telemetry::derive(&session, "cl", 0).state, "running", "the Stop closed it");
        } else {
            eprintln!("could not adopt a project — skipped the assertions");
        }
        let _ = std::process::Command::new("tmux").args(["kill-session", "-t", &session]).status();
        let _ = std::fs::remove_dir_all(&ws);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_restart_recovers_the_reply_edge_from_prompt_activity() {
        let session = format!("reply-restart-{}", uuid::Uuid::new_v4());
        crate::projects::telemetry::record_prompt(
            &session,
            "w2",
            "[tmm chat 2026-09-08 08:06] lead: @worker finish it",
        );
        let root = crate::config::test_scratch("tmm-reply-edge");
        let restarted = AgentNotificationHub::load_at(root.clone());
        assert_eq!(restarted.take_reply_targets(&session, "w2"), vec!["lead"]);
        let _ = std::fs::remove_dir_all(root);
    }

    /// #256 (temp/stall-analysis.md, #248 20:47–20:51): orchestrator asked
    /// validator for the final review, builder's `[reply]` landed in the SAME
    /// turn and replaced the edge, and the SHIP reached nobody for 3h27m.
    /// A later input in an open turn joins the edge; a closed turn (stop or
    /// interrupt) never leaks its requesters into the next one; a restart
    /// mid-turn rebuilds the edge from every input the turn recorded.
    #[test]
    fn a_later_input_in_the_same_turn_joins_the_reply_edge() {
        use crate::projects::telemetry::{record_interrupt, record_notification, record_prompt};
        crate::projects::tests::use_test_store();
        let session = format!("reply-join-{}", uuid::Uuid::new_v4());
        // Removed on drop, also when an assertion fails (board #269: failed
        // runs had left seven of these behind).
        let scratch = crate::tmux::Scratch::new("reply-join");
        let root = std::path::PathBuf::from(scratch.path());
        let hub = AgentNotificationHub::load_at(root.clone());
        // The live order: start_turn, then the prompt is recorded.
        let input = |hub: &AgentNotificationHub, line: &str| {
            hub.start_turn(&session, "v", reply_targets("", line));
            record_prompt(&session, "v", line);
        };

        input(&hub, "[tmm chat 2026-09-27 20:47] orchestrator: @validator final review of #248 please");
        input(&hub, "[tmm chat 2026-09-27 20:47] builder: [reply] ready for final review");
        input(&hub, "[tmm chat 2026-09-27 20:48] lead: @validator also check the docs");
        input(&hub, "[tmm chat 2026-09-27 20:48] orchestrator: @validator and the tests");
        input(&hub, "[tmm chat 2026-09-27 20:49] human: @validator thanks");
        assert_eq!(
            hub.take_reply_targets(&session, "v"),
            vec!["orchestrator", "lead", "human"],
            "every requester once, in order; [reply] adds nobody; the human is recorded (#289)"
        );
        record_notification(&session, "v", "completed");

        // The next turn opens fresh: nobody from the closed turn rides along.
        input(&hub, "[tmm chat 2026-09-27 20:52] builder: [reply] thanks");
        assert!(hub.take_reply_targets(&session, "v").is_empty());
        record_notification(&session, "v", "completed");

        // An interrupt closes the turn too (it takes no edge: no reply).
        input(&hub, "[tmm chat 2026-09-27 21:00] orchestrator: @validator start X");
        record_interrupt(&session, "v");
        input(&hub, "[tmm chat 2026-09-27 21:01] builder: [reply] fyi");
        assert!(hub.take_reply_targets(&session, "v").is_empty(), "the interrupted turn's requester does not leak");
        record_notification(&session, "v", "completed");

        // A restart mid-turn: the new process's first input joins the inputs
        // the turn already recorded instead of starting over.
        input(&hub, "[tmm chat 2026-09-27 22:00] orchestrator: @validator review #255");
        let restarted = AgentNotificationHub::load_at(root.clone());
        input(&restarted, "[tmm chat 2026-09-27 22:01] builder: [reply] pushed a fix");
        assert_eq!(restarted.take_reply_targets(&session, "v"), vec!["orchestrator"]);
        record_notification(&session, "v", "completed");

        // Validator's review repro: the requester is the FIRST of more than
        // 64 inputs in one open turn, and the server restarts right before
        // the Stop. Recovery reads the whole open turn, not a newest-N page.
        // 71 inputs: past the old 64 bound, inside the test ring's 120 events
        // (the durable SQL read is pinned in store/activity.rs).
        input(&hub, "[tmm chat 2026-09-27 23:00] orchestrator: @validator request");
        for i in 0..35 {
            input(&hub, &format!("[tmm chat 2026-09-27 23:01] builder: [reply] update {i}"));
            input(&hub, &format!("[tmm chat 2026-09-27 23:01] human: @validator note {i}"));
        }
        let restarted = AgentNotificationHub::load_at(root.clone());
        // Recovery agrees with the live edge: the human's notes count (#289).
        assert_eq!(restarted.take_reply_targets(&session, "v"), vec!["orchestrator", "human"], "recovered at the stop");
        let restarted = AgentNotificationHub::load_at(root.clone());
        input(&restarted, "[tmm chat 2026-09-27 23:02] lead: @validator one more");
        assert_eq!(restarted.take_reply_targets(&session, "v"), vec!["orchestrator", "human", "lead"], "recovered at the next input");
        record_notification(&session, "v", "completed");

        // Tool-only turns (validator, orchestrator 03:07): the turn is OPEN
        // by derive_from, but it carries no requester yet, so the next input
        // starts the edge — even after an interrupt, whose memo nobody took.
        use crate::projects::telemetry::{derive, record_tool, turn_busy};
        input(&hub, "[tmm chat 2026-09-28 00:00] orchestrator: @validator start Y");
        record_interrupt(&session, "v");
        record_tool(&session, "v", "memory", "capture");
        input(&hub, "[tmm chat 2026-09-28 00:01] builder: [reply] fyi");
        assert!(hub.take_reply_targets(&session, "v").is_empty(), "no leak through a tool-only stretch");
        record_notification(&session, "v", "completed");
        record_tool(&session, "v", "memory", "capture");
        input(&hub, "[tmm chat 2026-09-28 00:02] lead: @validator go");
        assert_eq!(hub.take_reply_targets(&session, "v"), vec!["lead"]);
        record_notification(&session, "v", "completed");

        // Orchestrator's regression: completed → tool (same second; a
        // tool-only turn, derive = running) → orchestrator input → [reply] →
        // Stop ⇒ the reply reaches orchestrator. `turn_busy` IS derive.
        record_tool(&session, "v", "memory", "capture");
        assert_eq!(derive(&session, "v", 0).state, "running");
        assert!(turn_busy(&session, "v"));
        input(&hub, "[tmm chat 2026-09-28 00:02] orchestrator: @validator review");
        input(&hub, "[tmm chat 2026-09-28 00:02] builder: [reply] fixed");
        assert_eq!(hub.take_reply_targets(&session, "v"), vec!["orchestrator"]);
        record_notification(&session, "v", "completed");
        // ... and completed → a new input with no later tool: idle, fresh.
        assert!(!turn_busy(&session, "v"));
        input(&hub, "[tmm chat 2026-09-28 00:03] lead: @validator next");
        assert_eq!(hub.take_reply_targets(&session, "v"), vec!["lead"]);
        record_notification(&session, "v", "completed");
        // A restart in a tool-only turn: whatever the recovered record says,
        // turn_busy is derive's verdict, and the first input starts the edge
        // (the durable replay itself is pinned in telemetry's #249 tests).
        record_tool(&session, "v", "memory", "capture");
        crate::projects::telemetry::forget_process_state(&session);
        assert_eq!(turn_busy(&session, "v"), matches!(derive(&session, "v", 0).state.as_str(), "running" | "waiting"));
        let restarted = AgentNotificationHub::load_at(root.clone());
        input(&restarted, "[tmm chat 2026-09-28 00:04] orchestrator: @validator after restart");
        assert_eq!(restarted.take_reply_targets(&session, "v"), vec!["orchestrator"]);
        record_notification(&session, "v", "completed");

        // The cap counts distinct requesters and keeps the earliest — live
        // and after a restart alike.
        input(&hub, "[tmm chat 2026-09-28 00:03] orchestrator: @validator first");
        for i in 0..40 {
            input(&hub, &format!("[tmm chat 2026-09-28 00:04] a{i}: @validator ask {i}"));
        }
        let live = hub.state.lock().unwrap().reply_targets.get(&window_key(&session, "v")).map(|m| m.1.clone()).unwrap();
        assert_eq!(live.len(), MAX_REPLY_TARGETS);
        assert_eq!(live[0], "orchestrator");
        let restarted = AgentNotificationHub::load_at(root.clone());
        assert_eq!(restarted.take_reply_targets(&session, "v"), live, "recovery folds to the same capped edge");
    }
    /// A prompt envelope for tmux pane `pane_id`, optionally written under the tmux server `made_by`
    /// (`socket,pid,start_time`, what the notify helper records).
    fn prompt_envelope(pane_id: &str, line: &str, made_by: Option<&str>) -> Vec<u8> {
        let mut e = json!({
            "backend": "kiro", "pane_id": pane_id,
            "payload": { "hook_event_name": "userPromptSubmit", "cwd": "/tmp", "prompt": line }
        });
        if let Some(made_by) = made_by {
            e["tmm_tmux"] = json!(made_by);
        }
        serde_json::to_vec(&e).unwrap()
    }

    fn set_age(path: &Path, age: std::time::Duration) {
        let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
        file.set_modified(std::time::SystemTime::now() - age).unwrap();
    }

    /// The server the held global socket names, as the notify helper would write it.
    fn identity_of_the_server() -> String {
        let i = crate::tmux::server_incarnation().expect("the private server answers");
        format!("{},{},{}", i.socket, i.pid, i.start)
    }

    fn prompts(session: &str) -> usize {
        crate::projects::telemetry::recent_events(session, 0).iter().filter(|e| e.kind == "prompt").count()
    }

    /// Board #425 (validator incident 2026-10-19 03:17): a gateway that looked at a
    /// socket where nothing was listening DROPPED eleven real hook envelopes as
    /// "invalid". A connection error is not a verdict on the envelope: it stays in
    /// the inbox however long that takes, and is delivered when THE SAME server is
    /// back. A malformed file, and a pane the server (the right one) answers does
    /// not exist, are still dropped, once.
    #[test]
    fn an_envelope_for_an_unreachable_server_is_kept_and_delivered_when_that_server_is_back() {
        use crate::tmux::test_support::{GlobalSocket, PrivateTmux};
        crate::projects::tests::use_test_store();
        let guard = GlobalSocket::hold();
        let tmux = PrivateTmux::start(&guard, "inbox-back");
        let session = format!("tmm-back-{}", std::process::id());
        tmux.run(&["new-session", "-d", "-s", &session, "sleep 60"]).expect("the private server starts");
        let real = tmux.socket().to_string();
        let made_by = identity_of_the_server();
        let root = crate::config::test_scratch("tmm-back-hub");
        let hub = AgentNotificationHub::load_at(root.clone());
        let inbox = root.join("inbox");
        std::fs::create_dir_all(&inbox).unwrap();
        let line = "[tmm chat] human: @dev back proof";
        std::fs::write(inbox.join("1-late.json"), prompt_envelope("%0", line, Some(&made_by))).unwrap();
        std::fs::write(inbox.join("2-garbage.json"), b"not json at all").unwrap();

        guard.set(Some(format!("{real}.nowhere")));                    // the gateway looks at a socket with nothing on it
        hub.consume_inbox();
        assert!(inbox.join("1-late.json").exists(), "tmux cannot be reached: the envelope stays");
        assert!(!inbox.join("2-garbage.json").exists(), "a malformed envelope is dropped, once, whatever tmux is doing");
        set_age(&inbox.join("1-late.json"), std::time::Duration::from_secs(25 * 3600));
        hub.consume_inbox();
        assert!(inbox.join("1-late.json").exists(), "and it keeps staying, a day on: waiting is no verdict");
        assert_eq!(prompts(&session), 0);

        guard.set(Some(real));                                          // the same server, back
        hub.consume_inbox();
        assert!(!inbox.join("1-late.json").exists(), "delivered, then removed");
        assert_eq!(prompts(&session), 1, "the prompt reached its window's record");

        // The right server ANSWERS that this pane does not exist: that is a verdict.
        std::fs::write(inbox.join("3-gone.json"), prompt_envelope("%987", line, Some(&made_by))).unwrap();
        hub.consume_inbox();
        assert!(!inbox.join("3-gone.json").exists(), "a pane the server does not have is gone for good");
        let _ = std::fs::remove_dir_all(root);
    }

    /// A pane id means something only to the server INCARNATION that issued it. A new
    /// server on the same socket reuses `%0`, so an envelope written under the old
    /// one must not act on the new one's pane — not even a fresh file, not even with
    /// the same pid and another start time. (Reviewer P1-B, orchestrator ruling.)
    #[test]
    fn an_envelope_from_another_incarnation_of_the_server_is_dropped_never_delivered() {
        use crate::tmux::test_support::{destroy_private_server, GlobalSocket, PrivateTmux};
        crate::projects::tests::use_test_store();
        let guard = GlobalSocket::hold();
        let tmux = PrivateTmux::start(&guard, "inbox-incarnation");
        let session = format!("tmm-incarnation-{}", std::process::id());
        tmux.run(&["new-session", "-d", "-s", &session, "sleep 60"]).expect("the first server starts");
        let old = identity_of_the_server();
        let root = crate::config::test_scratch("tmm-incarnation-hub");
        let hub = AgentNotificationHub::load_at(root.clone());
        let inbox = root.join("inbox");
        std::fs::create_dir_all(&inbox).unwrap();
        let line = "[tmm chat] human: @dev incarnation proof";
        // The first server dies with an envelope on its way; a new one takes the path and the first pane id.
        std::fs::write(inbox.join("1-old.json"), prompt_envelope("%0", line, Some(&old))).unwrap();
        destroy_private_server(tmux.socket()).expect("the first server is destroyed");
        // The dying server may still be removing its socket: start the new one when the path is free.
        crate::test_wait::until("a new server starts on the same socket", std::time::Duration::from_secs(10), || tmux.run(&["new-session", "-d", "-s", &session, "sleep 60"]).is_ok());
        let new = identity_of_the_server();
        assert_ne!(old, new, "control: another incarnation");
        hub.consume_inbox();
        assert!(!inbox.join("1-old.json").exists(), "dropped: its server is gone, and its pane ids with it (a file younger than any probe)");
        assert_eq!(prompts(&session), 0, "and acted on nobody's pane");

        // Same socket, same pid, another start time: another incarnation (the host rebooted, the pid came round).
        let current = crate::tmux::server_incarnation().unwrap();
        let reborn = format!("{},{},{}", current.socket, current.pid, current.start.saturating_sub(7));
        std::fs::write(inbox.join("2-reborn.json"), prompt_envelope("%0", line, Some(&reborn))).unwrap();
        hub.consume_inbox();
        assert!(!inbox.join("2-reborn.json").exists(), "same pid, different birth: not this server's");
        assert_eq!(prompts(&session), 0);

        // Control: an envelope written under THIS incarnation is delivered.
        std::fs::write(inbox.join("3-now.json"), prompt_envelope("%0", line, Some(&new))).unwrap();
        hub.consume_inbox();
        assert!(!inbox.join("3-now.json").exists());
        assert_eq!(prompts(&session), 1, "this incarnation's own envelope is delivered");
        let _ = std::fs::remove_dir_all(root);
    }

    /// An envelope written for ANOTHER server is not this gateway's: it stays, untouched, for the
    /// gateway it belongs to — even when this gateway's own tmux answers — and it does not stop this
    /// server's panes (a pane id is unique only per server).
    #[test]
    fn another_servers_envelope_is_left_untouched_and_does_not_fence_ours() {
        use crate::tmux::test_support::{GlobalSocket, PrivateTmux};
        crate::projects::tests::use_test_store();
        let guard = GlobalSocket::hold();
        let tmux = PrivateTmux::start(&guard, "inbox-foreign");
        let session = format!("tmm-foreign-{}", std::process::id());
        tmux.run(&["new-session", "-d", "-s", &session, "sleep 60"]).expect("the private server starts");
        let mine = identity_of_the_server();
        let root = crate::config::test_scratch("tmm-foreign-hub");
        let hub = AgentNotificationHub::load_at(root.clone());
        let inbox = root.join("inbox");
        std::fs::create_dir_all(&inbox).unwrap();
        let line = "[tmm chat] human: @dev foreign proof";
        std::fs::write(inbox.join("1-foreign.json"), prompt_envelope("%0", line, Some("/tmp/elsewhere/real-default,4242,1700000000"))).unwrap();
        std::fs::write(inbox.join("2-mine.json"), prompt_envelope("%0", line, Some(&mine))).unwrap();
        hub.consume_inbox();
        hub.consume_inbox();
        assert!(inbox.join("1-foreign.json").exists(), "another server's envelope: untouched, not dropped");
        assert!(!inbox.join("2-mine.json").exists(), "ours, for the same pane id, is not held up behind it");
        assert_eq!(prompts(&session), 1, "exactly ours was delivered");
        let _ = std::fs::remove_dir_all(root);
    }

    /// No identity (an older helper's envelope): there is nothing to verify, so it is consumed as
    /// before when it was written after the server started; time only ever KEEPS it otherwise (it
    /// cannot be this server's), and never deletes it, not after a day of an unreachable tmux either.
    #[test]
    fn an_envelope_without_an_identity_is_delivered_only_when_younger_than_the_server_and_never_deleted() {
        use crate::tmux::test_support::{GlobalSocket, PrivateTmux};
        crate::projects::tests::use_test_store();
        let guard = GlobalSocket::hold();
        let tmux = PrivateTmux::start(&guard, "inbox-legacy");
        let session = format!("tmm-legacy-{}", std::process::id());
        let real = tmux.socket().to_string();
        let root = crate::config::test_scratch("tmm-legacy-hub");
        let hub = AgentNotificationHub::load_at(root.clone());
        let inbox = root.join("inbox");
        std::fs::create_dir_all(&inbox).unwrap();
        let line = "[tmm chat] human: @dev legacy proof";
        let day = std::time::Duration::from_secs(3600);
        std::fs::write(inbox.join("1-old.json"), prompt_envelope("%0", line, None)).unwrap();
        set_age(&inbox.join("1-old.json"), 25 * day);
        hub.consume_inbox();                                            // no server at all
        assert!(inbox.join("1-old.json").exists(), "a day of an unreachable tmux deletes nothing");

        tmux.run(&["new-session", "-d", "-s", &session, "sleep 60"]).expect("the server starts");
        hub.consume_inbox();
        assert!(inbox.join("1-old.json").exists(), "older than this server: it cannot be this server's, so it is kept, not delivered and not dropped");
        assert_eq!(prompts(&session), 0);
        std::fs::write(inbox.join("2-new.json"), prompt_envelope("%0", line, None)).unwrap();
        hub.consume_inbox();
        assert!(!inbox.join("2-new.json").exists());
        assert_eq!(prompts(&session), 1, "written after the server started: consumed as before");
        assert!(inbox.join("1-old.json").exists(), "and the old one is still there");
        // A file time that cannot be read (here: before 1970, which `duration_since(UNIX_EPOCH)` refuses) is
        // Unknown all the way through `consume_inbox`: kept, not read as "written when the server started".
        std::fs::write(inbox.join("3-unreadable.json"), prompt_envelope("%0", line, None)).unwrap();
        let before_1970 = std::fs::OpenOptions::new().write(true).open(inbox.join("3-unreadable.json")).unwrap();
        before_1970.set_modified(std::time::UNIX_EPOCH - std::time::Duration::from_secs(86_400)).unwrap();
        drop(before_1970);
        hub.consume_inbox();
        assert!(inbox.join("3-unreadable.json").exists(), "an unreadable file time keeps the envelope");
        assert_eq!(prompts(&session), 1, "and does not deliver it");
        guard.set(Some(real));
        let _ = std::fs::remove_dir_all(root);
    }

    /// A NUMBERED envelope (dsh's plugin and shell, board #404) takes the same door: kept while the
    /// server is unreachable, its producer's later envelope waiting behind it, and both accepted in
    /// order once the same server answers.
    #[test]
    fn numbered_envelopes_wait_for_an_unreachable_tmux_in_order() {
        use crate::tmux::test_support::{GlobalSocket, PrivateTmux};
        crate::projects::tests::use_test_store();
        let guard = GlobalSocket::hold();
        let tmux = PrivateTmux::start(&guard, "inbox-numbered");
        let session = format!("tmm-numbered-{}", std::process::id());
        tmux.run(&["new-session", "-d", "-s", &session, "sleep 60"]).expect("the private server starts");
        let real = tmux.socket().to_string();
        let made_by = identity_of_the_server();
        let root = crate::config::test_scratch("tmm-numbered-hub");
        let hub = AgentNotificationHub::load_at(root.clone());
        let inbox = root.join("inbox");
        std::fs::create_dir_all(&inbox).unwrap();
        let numbered = |seq: u64, line: &str| serde_json::to_vec(&json!({
            "backend": "dsh", "pane_id": "%0", "tmm_tmux": made_by,
            "payload": { "tmm_seq": seq, "hook_event_name": "UserPromptSubmit", "prompt": line, "session_id": "s1" }
        })).unwrap();
        let (first, second) = (inbox.join("1792351000-00000000000000000001-9.json"), inbox.join("1792351000-00000000000000000002-9.json"));
        std::fs::write(&first, numbered(1_000_000_000_000_001, "[tmm chat] human: @dev first")).unwrap();
        std::fs::write(&second, numbered(1_000_000_000_000_002, "[tmm chat] human: @dev second")).unwrap();
        guard.set(Some(format!("{real}.nowhere")));
        hub.consume_inbox();
        assert!(first.exists() && second.exists(), "both wait: tmux cannot be reached");
        guard.set(Some(real));
        hub.consume_inbox();
        assert!(!first.exists() && !second.exists(), "both accepted once the same server answers");
        let lines: Vec<String> = crate::projects::telemetry::recent_events(&session, 0).into_iter().filter(|e| e.kind == "prompt").map(|e| e.text).collect();
        assert!(lines.len() >= 2 && lines.windows(2).any(|w| w[0].contains("first") && w[1].contains("second")), "in producer order: {lines:?}");
        let _ = std::fs::remove_dir_all(root);
    }

    /// The fence (board #404, round 5 P1-B) holds for an unavailable tmux too: when the FIRST of a
    /// producer's numbered envelopes cannot be resolved because tmux flickered, the second must not be
    /// accepted ahead of it in the same pass — its number would then be below the mark and the first
    /// would be dropped as "came after the edge it precedes". Next pass: both, in order.
    #[test]
    fn an_unreachable_first_envelope_fences_its_producers_second_in_the_same_pass() {
        use crate::tmux::test_support::{GlobalSocket, PrivateTmux};
        crate::projects::tests::use_test_store();
        let guard = GlobalSocket::hold();
        let tmux = PrivateTmux::start(&guard, "inbox-fence");
        let session = format!("tmm-fence-{}", std::process::id());
        tmux.run(&["new-session", "-d", "-s", &session, "sleep 60"]).expect("the private server starts");
        let made_by = identity_of_the_server();
        let root = crate::config::test_scratch("tmm-fence-hub");
        let hub = AgentNotificationHub::load_at(root.clone());
        let inbox = root.join("inbox");
        std::fs::create_dir_all(&inbox).unwrap();
        let numbered = |seq: u64, line: &str| serde_json::to_vec(&json!({
            "backend": "dsh", "pane_id": "%0", "tmm_tmux": made_by,
            "payload": { "tmm_seq": seq, "hook_event_name": "UserPromptSubmit", "prompt": line, "session_id": "s1" }
        })).unwrap();
        let (first, second) = (inbox.join("1792351000-00000000000000000001-9.json"), inbox.join("1792351000-00000000000000000002-9.json"));
        std::fs::write(&first, numbered(2_000_000_000_000_001, "[tmm chat] human: @dev first")).unwrap();
        std::fs::write(&second, numbered(2_000_000_000_000_002, "[tmm chat] human: @dev second")).unwrap();
        CRASH.with(|c| *c.borrow_mut() = Some("tmux_unreachable"));      // tmux flickers for the first resolve only
        hub.consume_inbox();
        assert!(first.exists(), "the first waits");
        assert!(second.exists(), "and the second waits behind it, though tmux answers again");
        assert_eq!(prompts(&session), 0, "nothing was recorded out of order");
        hub.consume_inbox();
        assert!(!first.exists() && !second.exists());
        let lines: Vec<String> = crate::projects::telemetry::recent_events(&session, 0).into_iter().filter(|e| e.kind == "prompt").map(|e| e.text).collect();
        assert!(lines.windows(2).any(|w| w[0].contains("first") && w[1].contains("second")), "in producer order: {lines:?}");
        let _ = std::fs::remove_dir_all(root);
    }

    /// Un-numbered producers (kiro, claude, codex …) get the same fence: a prompt kept because tmux
    /// flickered must not be overtaken by its END in the same pass — the turn would read as running
    /// with its reply recorded before it. A one-call seam makes the FIRST resolve fail only.
    #[test]
    fn an_unreachable_prompt_fences_its_ends_for_an_unnumbered_producer() {
        fenced_unnumbered_prompt("tmux_unreachable_unnumbered");
    }

    /// The same for a tmux answer we cannot read (a failed spawn, `Failed to run tmux`): kept like an
    /// unreachable server, never dropped as invalid (validator I9), and, because only a connection error
    /// is remembered for the pass, the END that follows is judged by its own check and must still be
    /// held back by the fence rather than overtake the prompt.
    #[test]
    fn an_unreadable_tmux_answer_keeps_the_prompt_and_fences_its_end() {
        fenced_unnumbered_prompt("tmux_unknown");
    }

    fn fenced_unnumbered_prompt(point: &'static str) {
        use crate::tmux::test_support::{GlobalSocket, PrivateTmux};
        crate::projects::tests::use_test_store();
        let guard = GlobalSocket::hold();
        let tmux = PrivateTmux::start(&guard, &format!("inbox-fence-un-{point}"));
        let session = format!("tmm-fenceun-{point}-{}", std::process::id());
        tmux.run(&["new-session", "-d", "-s", &session, "sleep 60"]).expect("the private server starts");
        let made_by = identity_of_the_server();
        let root = crate::config::test_scratch(&format!("tmm-fenceun-hub-{point}"));
        let hub = AgentNotificationHub::load_at(root.clone());
        let inbox = root.join("inbox");
        std::fs::create_dir_all(&inbox).unwrap();
        let (prompt, end) = (inbox.join("1792351000-100.json"), inbox.join("1792351000-101.json"));
        std::fs::write(&prompt, prompt_envelope("%0", "[tmm chat] human: @dev unnumbered prompt", Some(&made_by))).unwrap();
        std::fs::write(&end, serde_json::to_vec(&json!({
            "backend": "kiro", "pane_id": "%0", "tmm_tmux": made_by,
            "payload": { "hook_event_name": "stop", "cwd": "/tmp", "session_id": "c1", "assistant_response": "done" }
        })).unwrap()).unwrap();
        CRASH.with(|c| *c.borrow_mut() = Some(point));
        hub.consume_inbox();
        assert!(prompt.exists(), "the prompt waits");
        assert!(end.exists(), "and its END waits behind it, though tmux answers again");
        let kinds = |s: &str| crate::projects::telemetry::recent_events(s, 0).into_iter().map(|e| e.kind).collect::<Vec<_>>();
        assert!(!kinds(&session).iter().any(|k| k == "prompt" || k == "completed" || k == "end"), "nothing recorded out of order: {:?}", kinds(&session));
        hub.consume_inbox();
        assert!(!prompt.exists() && !end.exists(), "next pass: both, in order");
        let k = kinds(&session);
        let (p, e) = (k.iter().position(|x| x == "prompt"), k.iter().position(|x| x != "prompt" && x != "tool"));
        assert!(p.is_some(), "the prompt was recorded: {k:?}");
        if let Some(e) = e { assert!(p.unwrap() < e, "prompt before its end: {k:?}"); }
        let _ = std::fs::remove_dir_all(root);
    }

    /// What a failed tmux call says decides keep or remove (reviewer, orchestrator): only an invalid
    /// envelope and a server's own "no such pane" remove; a tmux that could not be asked, or that
    /// answered what we do not read, keeps — a failed spawn and an unreadable reply are never "invalid".
    /// P1-B residual (board #425 review): ONE checked resolve per envelope. A positive answer for one
    /// envelope never authorises the next: here the server is REPLACED (same socket, `%0` reused)
    /// right after the first envelope's check. The first lands in the first server's pane; an old
    /// envelope after the replacement is dropped and does not land in the new pane; a NEW envelope
    /// after it is delivered, not deleted as stale by a cached old identity. Numbered and un-numbered.
    fn replaced_between_envelopes(numbered: bool) {
        use crate::tmux::test_support::{destroy_private_server, GlobalSocket, PrivateTmux};
        crate::projects::tests::use_test_store();
        let guard = GlobalSocket::hold();
        let tag = if numbered { "inbox-swap-n" } else { "inbox-swap-u" };
        let tmux = PrivateTmux::start(&guard, tag);
        let (first_session, second_session) = (format!("tmm-swap-a-{numbered}-{}", std::process::id()), format!("tmm-swap-b-{numbered}-{}", std::process::id()));
        tmux.run(&["new-session", "-d", "-s", &first_session, "sleep 60"]).expect("the first server starts");
        let old = identity_of_the_server();
        let root = crate::config::test_scratch(&format!("tmm-swap-hub-{numbered}"));
        let hub = AgentNotificationHub::load_at(root.clone());
        let inbox = root.join("inbox");
        std::fs::create_dir_all(&inbox).unwrap();
        let envelope = move |seq: u64, line: &str, made_by: &str| -> Vec<u8> {
            let mut payload = json!({ "hook_event_name": if numbered { "UserPromptSubmit" } else { "userPromptSubmit" }, "cwd": "/tmp", "prompt": line, "session_id": "s1" });
            if numbered { payload["tmm_seq"] = json!(3_000_000_000_000_000u64 + seq); }
            serde_json::to_vec(&json!({ "backend": if numbered { "dsh" } else { "kiro" }, "pane_id": "%0", "tmm_tmux": made_by, "payload": payload })).unwrap()
        };
        let name = |n: u64| if numbered { inbox.join(format!("1792351000-{n:020}-9.json")) } else { inbox.join(format!("1792351000-{}.json", 100 + n)) };
        let (a_old, b_new, c_old) = (name(1), name(2), name(3));
        std::fs::write(&a_old, envelope(1, "[tmm chat] human: @dev swap first", &old)).unwrap();
        std::fs::write(&b_new, envelope(2, "[tmm chat] human: @dev swap placeholder", &old)).unwrap();
        std::fs::write(&c_old, envelope(3, "[tmm chat] human: @dev swap stale", &old)).unwrap();
        let (socket, second, b_path) = (tmux.socket().to_string(), second_session.clone(), b_new.clone());
        let write_b = move |made_by: String| std::fs::write(&b_path, envelope(2, "[tmm chat] human: @dev swap second", &made_by)).unwrap();
        AFTER_CHECKED.with(|h| *h.borrow_mut() = Some(Box::new(move || {
            // The server is replaced right after the first envelope's check: same socket, the first pane id again.
            destroy_private_server(&socket).expect("the first server is destroyed");
            crate::test_wait::until("a new server starts on the same socket", std::time::Duration::from_secs(10), || crate::tmux::run_tmux_on(Some(&socket), &["new-session", "-d", "-s", &second, "sleep 60"]).is_ok());
            let i = crate::tmux::server_incarnation().expect("the new server answers");
            write_b(format!("{},{},{}", i.socket, i.pid, i.start));      // the new server's own envelope
        })));
        hub.consume_inbox();
        assert!(!a_old.exists() && !b_new.exists() && !c_old.exists(), "all three were consumed or dropped");
        assert_eq!(prompts(&first_session), 1, "the first envelope landed in the pane of the server it was checked against");
        assert_eq!(prompts(&second_session), 1, "the new server's own envelope was delivered, not deleted by a cached old identity — and the old one did not land in its pane");
        let lines: Vec<String> = crate::projects::telemetry::recent_events(&second_session, 0).into_iter().filter(|e| e.kind == "prompt").map(|e| e.text).collect();
        assert!(lines.iter().all(|l| l.contains("swap second")), "{lines:?}");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn an_unnumbered_envelope_is_checked_alone_when_the_server_is_replaced_between_envelopes() {
        replaced_between_envelopes(false);
    }

    #[test]
    fn a_numbered_envelope_is_checked_alone_when_the_server_is_replaced_between_envelopes() {
        replaced_between_envelopes(true);
    }

    /// An envelope with no identity is a compatibility downgrade: an unreadable file time is Unknown and
    /// keeps; older than the server keeps untouched; only a readable time at or after the start is consumed.
    #[test]
    fn an_identityless_envelope_is_judged_by_a_readable_file_time_or_kept() {
        assert!(matches!(legacy_verdict(None, 100), Err(Consume::Unavailable(_))), "an unreadable time is Unknown: kept");
        assert!(matches!(legacy_verdict(Some(99), 100), Err(Consume::Foreign(_))), "older than the server: untouched");
        assert!(legacy_verdict(Some(100), 100).is_ok() && legacy_verdict(Some(101), 100).is_ok());
    }

    /// Runs the real helper against a fake `tmux` (`body` is its shell script after `#!/bin/sh`). The helper
    /// is its own process group, so everything it starts is ours and nothing else is touched: a leak is
    /// cleaned by that group and found by the probe's own pid, which the fake writes down before anything
    /// else. Returns the published envelope, how long the helper took, and the probe's pid.
    fn helper_against_fake_tmux(body: &str) -> (Value, std::time::Duration, i32, Option<u128>) {
        use std::os::unix::fs::PermissionsExt;
        use std::os::unix::process::CommandExt;
        let root = crate::config::test_scratch("tmm-hang-hub");
        let hub = AgentNotificationHub::load_at(root.clone());
        hub.ensure_helper().unwrap();
        let fake_dir = root.join("fakebin");
        std::fs::create_dir_all(&fake_dir).unwrap();
        let pid_file = root.join("probe.pid");
        std::fs::write(fake_dir.join("tmux"), format!("#!/bin/sh\necho $$ > '{}'\n{body}\n", pid_file.display())).unwrap();
        std::fs::set_permissions(fake_dir.join("tmux"), std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut cmd = std::process::Command::new("/bin/sh");
        cmd.arg(hub.helper_path()).arg("kiro").env_clear()
            .env("PATH", format!("{}:/usr/bin:/bin", fake_dir.display()))
            .env("HOME", { let h = crate::config::test_scratch("tmm-home"); std::fs::create_dir_all(&h).unwrap(); h })
            .env("TMUX_PANE", "%0")
            .env("TMUX", "/tmp/tmm-hang-425/sock,4242,0")
            .stdin(std::process::Stdio::piped())
            .process_group(0);
        let started = std::time::Instant::now();
        let started_ns = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let mut child = cmd.spawn().unwrap();
        let group = child.id() as i32;
        {
            use std::io::Write;
            child.stdin.take().unwrap().write_all(b"{\"hook_event_name\":\"stop\"}\n").unwrap();
        }
        // Bounded here too: a helper that waits for the hung tmux fails this test instead of hanging it. The
        // group is signalled while the leader is not yet reaped, so the kernel still holds its id.
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() { break status; }
            if started.elapsed() > std::time::Duration::from_secs(8) {
                unsafe { libc::kill(-group, libc::SIGKILL) };
                let _ = child.wait();
                let _ = std::fs::remove_dir_all(&root);
                panic!("the helper was still waiting for the fake tmux after 8 s");
            }
            std::thread::sleep(std::time::Duration::from_millis(20));  // wait: the helper exits, polled every 20 ms; past 8 s its group is killed before the panic, which until() cannot do
        };
        let took = started.elapsed();
        assert!(status.success());
        let pid: i32 = std::fs::read_to_string(&pid_file).expect("the fake tmux ran and wrote its pid").trim().parse().unwrap();
        let files: Vec<_> = std::fs::read_dir(root.join("inbox")).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
        let listing: Vec<_> = std::fs::read_dir(root.join("inbox")).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(files.len(), 1, "the envelope was published ({body:?}, {took:?}, status {status:?}): {listing:?}");
        let v: Value = serde_json::from_slice(&std::fs::read(&files[0]).unwrap()).unwrap();
        assert_eq!(v["payload"]["hook_event_name"], "stop");
        // Board #45: the name carries its production time to the nanosecond
        // (this host's GNU date has %N).
        let produced = produced_ns(&files[0]);
        assert!(produced.is_some(), "a nanosecond production time: {listing:?}");
        let produced_after = produced.map(|p| p.saturating_sub(started_ns));
        assert!(std::fs::read_dir(root.join("inbox")).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().contains("probe")), "no probe file left");
        // The probe is gone and reaped. Reaped matters: signal 0 still finds a zombie. The group still holds
        // its members' id while any is alive, so a leak is killed through it and nothing else.
        for _ in 0..30 {
            if unsafe { libc::kill(pid, 0) } != 0 { break; }
            std::thread::sleep(std::time::Duration::from_millis(10));  // wait: the probe is reaped (signal 0 fails), a bounded 300 ms chance before it is killed; not an assertion
        }
        if unsafe { libc::kill(pid, 0) } == 0 {
            unsafe { libc::kill(-group, libc::SIGKILL) };
            let _ = std::fs::remove_dir_all(&root);
            panic!("the probe (pid {pid}) was left behind");
        }
        let _ = std::fs::remove_dir_all(root);
        (v, took, pid, produced_after)
    }

    /// P1-E (board #425 review): the helper's start-time probe is bounded. A tmux that never answers and
    /// ignores TERM, even after printing a number, must not hold the hook: the envelope is published
    /// atomically WITHOUT the field, within the budget, and no probe process is left behind.
    #[test]
    fn a_hung_tmux_does_not_hold_the_helper_and_leaves_no_probe_behind() {
        for body in ["trap '' TERM\nexec sleep 120", "trap '' TERM\necho 1792351058\nexec sleep 120"] {
            let (v, took, _, produced_after) = helper_against_fake_tmux(body);
            assert!(took < std::time::Duration::from_secs(4), "the helper returned within its budget, not after the hung tmux: {took:?}");
            assert!(v.get("tmm_tmux").is_none(), "without the instance field (the legacy path), whatever it printed first: {v}");
            // Board #45 round 3 (validator's P1): the production time is taken
            // BEFORE the bounded tmux probe, so a hook that the probe held is
            // never stamped later than a command typed meanwhile.
            let after = produced_after.expect("a production time");
            assert!(took > std::time::Duration::from_millis(500), "the probe really held the helper: {took:?}");
            assert!(after < 300_000_000, "stamped at the start, not after the {took:?} probe: {} ms after spawn", after / 1_000_000);
        }
    }

    /// The probe's number is an identity only when the probe EXITED 0 (reviewer, round 3): a number printed
    /// before a failure is not a start time, and a wrong one makes the consumer drop a real envelope as an
    /// older server's. A clean exit still carries it.
    #[test]
    fn the_probe_identity_is_used_only_when_tmux_exits_cleanly() {
        let (v, _, _, _) = helper_against_fake_tmux("echo 1792351058\nexit 1");
        assert!(v.get("tmm_tmux").is_none(), "a number then a failure is no identity: {v}");
        let (v, _, _, _) = helper_against_fake_tmux("echo 1792351058\nkill -9 $$");
        assert!(v.get("tmm_tmux").is_none(), "a number then a signal is no identity: {v}");
        // A clean answer is carried.
        let (v, _, _, _) = helper_against_fake_tmux("echo 1792351058");
        assert_eq!(v["tmm_tmux"], "/tmp/tmm-hang-425/sock,4242,1792351058", "a clean answer is carried: {v}");
    }

    /// The helper's cleanup trap is armed only after its watchdog is gone. Bash lets a background subshell
    /// killed with TERM run the EXIT trap it inherited, which deleted the probe file or the envelope's temp
    /// file from under the helper: found under load, an envelope silently lost or stripped of its identity
    /// about one run in thirty. The window is the instant between the watchdog's fork and its first command,
    /// so no fixture can hit it on demand; the order is pinned in the generated script instead.
    #[test]
    fn the_helpers_cleanup_trap_is_armed_after_its_background_jobs_are_gone() {
        let root = crate::config::test_scratch("tmm-trap-hub");
        let hub = AgentNotificationHub::load_at(root.clone());
        hub.ensure_helper().unwrap();
        let script = std::fs::read_to_string(hub.helper_path()).unwrap();
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(script.matches("trap '").count(), 1, "one cleanup trap");
        let (trap, reaped, watchdog_gone) = (script.find("trap '").unwrap(), script.find("wait \"$tp\"").unwrap(), script.find("kill \"$wd\"").unwrap());
        assert!(trap > reaped && trap > watchdog_gone, "the trap comes after the probe was waited for and the watchdog killed");
    }

    /// An empty payload publishes nothing and leaves nothing behind: the temp file the helper made before
    /// it read (the inbox must be writable first, board #428) is removed by the helper itself, because its
    /// cleanup trap is armed later. A numbered producer is told (exit 1), any other caller is not.
    #[test]
    fn an_empty_payload_publishes_nothing_and_leaves_no_temp_file() {
        let root = crate::config::test_scratch("tmm-empty-hub");
        let hub = AgentNotificationHub::load_at(root.clone());
        hub.ensure_helper().unwrap();
        for (seq, expect) in [(None, Some(0)), (Some("9"), Some(1))] {
            let mut cmd = std::process::Command::new("/bin/sh");
            cmd.arg("-c").arg(hub.helper_command("dsh")).env_remove("TMM_HOOK_SEQ").env("TMUX_PANE", "%7").stdin(std::process::Stdio::null());
            if let Some(seq) = seq { cmd.env("TMM_HOOK_SEQ", seq); }
            assert_eq!(cmd.status().unwrap().code(), expect, "exit for seq {seq:?}");
            let left: Vec<_> = std::fs::read_dir(root.join("inbox")).unwrap().flatten().map(|e| e.file_name()).collect();
            assert!(left.is_empty(), "nothing published and no temp file left (seq {seq:?}): {left:?}");
        }
        let _ = std::fs::remove_dir_all(root);
    }

    /// Only a CONNECTION error is remembered for the rest of the pass (every later envelope would get the
    /// same answer). An answer we cannot read is not: it says nothing about the next envelope, which is
    /// asked for itself. Here pane A's envelope meets an unreadable answer and is kept; pane B's, in the
    /// same pass, is checked and delivered.
    #[test]
    fn an_unreadable_answer_for_one_pane_does_not_keep_another_panes_envelope() {
        use crate::tmux::test_support::{GlobalSocket, PrivateTmux};
        crate::projects::tests::use_test_store();
        let guard = GlobalSocket::hold();
        let tmux = PrivateTmux::start(&guard, "inbox-unknown-scope");
        let (a, b) = (format!("tmm-scope-a-{}", std::process::id()), format!("tmm-scope-b-{}", std::process::id()));
        tmux.run(&["new-session", "-d", "-s", &a, "sleep 60"]).expect("the private server starts");
        tmux.run(&["new-session", "-d", "-s", &b, "sleep 60"]).expect("a second session");
        let pane_of = |session: &str| tmux.run(&["display-message", "-p", "-t", session, "#{pane_id}"]).expect("the pane id").trim().to_string();
        let (pane_a, pane_b) = (pane_of(&a), pane_of(&b));
        assert_ne!(pane_a, pane_b);
        let made_by = identity_of_the_server();
        let root = crate::config::test_scratch("tmm-scope-hub");
        let hub = AgentNotificationHub::load_at(root.clone());
        let inbox = root.join("inbox");
        std::fs::create_dir_all(&inbox).unwrap();
        let (for_a, for_b) = (inbox.join("1792351000-100.json"), inbox.join("1792351000-101.json"));
        std::fs::write(&for_a, prompt_envelope(&pane_a, "[tmm chat] human: @dev for a", Some(&made_by))).unwrap();
        std::fs::write(&for_b, prompt_envelope(&pane_b, "[tmm chat] human: @dev for b", Some(&made_by))).unwrap();
        CRASH.with(|c| *c.borrow_mut() = Some("tmux_unknown"));
        hub.consume_inbox();
        assert!(for_a.exists(), "the envelope that met the unreadable answer is kept");
        assert!(!for_b.exists(), "another pane's envelope is asked for itself and consumed in the same pass");
        assert_eq!((prompts(&a), prompts(&b)), (0, 1));
        hub.consume_inbox();
        assert!(!for_a.exists());
        assert_eq!(prompts(&a), 1, "and the kept one is delivered next pass");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_tmux_failure_is_classified_by_what_it_proves() {
        use crate::tmux::{classify, Fact};
        for e in ["tmux error: error connecting to /tmp/s/sock (No such file or directory)\n", "tmux error: no server running on /tmp/tmux-1000/default\n", "tmux error: lost server\n", "tmux error: server exited unexpectedly\n"] {
            assert_eq!(classify(e), Fact::Unavailable, "{e}");
        }
        for e in ["tmux error: can't find pane: %987\n", "tmux error: can't find window: x\n", "tmux error: can't find session: x\n", "missing session", "missing window", "missing pane"] {
            assert_eq!(classify(e), Fact::Missing, "{e}");
        }
        for e in ["Failed to run tmux: Resource temporarily unavailable (os error 11)", "tmux error: some wording we have no class for\n", "invalid pane", "unreadable server identity: \"\""] {
            assert_eq!(classify(e), Fact::Unknown, "a failed spawn or an unreadable reply is never invalid: {e}");
        }
        assert_eq!(classify("invalid tmux pane id"), Fact::Invalid);
        assert_eq!(classify("invalid envelope: expected value at line 1"), Fact::Invalid);
    }

    /// Both producer-side fields are optional at the top level, so an old envelope parses and a new one
    /// carries them next to backend and pane_id (board #425, #422 H2: one helper format change).
    #[test]
    fn an_envelope_parses_with_or_without_the_producing_instance_and_the_launch_uuid() {
        let old: InboxEnvelope = serde_json::from_str(r#"{"backend":"kiro","pane_id":"%1","payload":{"a":1}}"#).unwrap();
        assert!(old.tmm_tmux.is_none() && old.launch.is_none());
        let new: InboxEnvelope = serde_json::from_str(r#"{"backend":"kiro","pane_id":"%1","tmm_tmux":"/tmp/s,12,34","launch":"0b3c9d52-7e1a-4f0c-9a55-3d2e6f8a1b47","payload":{"a":1}}"#).unwrap();
        assert_eq!(new.tmm_tmux.as_deref(), Some("/tmp/s,12,34"));
        assert_eq!(new.launch.as_deref(), Some("0b3c9d52-7e1a-4f0c-9a55-3d2e6f8a1b47"));
        assert_eq!(new.payload["a"], 1);
    }

    #[test]
    fn a_server_identity_is_plain_path_characters_and_digits_or_nothing() {
        use crate::tmux::Incarnation;
        let i = Incarnation::parse("/tmp/tmux-1000/default,1234,1792351058").unwrap();
        assert_eq!((i.socket.as_str(), i.pid, i.start), ("/tmp/tmux-1000/default", 1234, 1792351058));
        for bad in ["", "/tmp/s,1", "/tmp/s,x,1", "/tmp/s,1,x", "/tmp/with space/s,1,2", "/tmp/q\"uote/s,1,2", ",1,2", "/tmp/s,1,2,3"] {
            assert!(Incarnation::parse(bad).is_none(), "{bad:?}");
        }
    }

    /// The helper side, end to end through /bin/sh against a private server: an envelope written from
    /// inside a pane names its server's socket, pid and start time (read back from the server itself);
    /// outside tmux, or if tmux cannot be asked, the field is left out and the envelope is identity-less.
    #[test]
    fn the_helper_records_the_producing_server_and_leaves_it_out_when_it_cannot() {
        use crate::tmux::test_support::{GlobalSocket, PrivateTmux};
        let guard = GlobalSocket::hold();
        let tmux = PrivateTmux::start(&guard, "inbox-helper");
        let session = format!("tmm-helper-{}", std::process::id());
        tmux.run(&["new-session", "-d", "-s", &session, "sleep 60"]).expect("the private server starts");
        let incarnation = crate::tmux::server_incarnation().unwrap();
        let root = crate::config::test_scratch("tmm-helper-hub");
        let hub = AgentNotificationHub::load_at(root.clone());
        hub.ensure_helper().unwrap();
        let tmux_bin = String::from_utf8(std::process::Command::new("which").arg("tmux").output().unwrap().stdout).unwrap();
        let tmux_dir = Path::new(tmux_bin.trim()).parent().unwrap().to_string_lossy().to_string();
        let run = |env: &[(&str, String)], path: &str| {
            let mut cmd = std::process::Command::new("/bin/sh");
            cmd.arg(hub.helper_path()).arg("kiro").env_clear().env("PATH", path).env("HOME", { let h = crate::config::test_scratch("tmm-home"); std::fs::create_dir_all(&h).unwrap(); h });
            for (k, v) in env { cmd.env(k, v); }
            let mut child = cmd.stdin(std::process::Stdio::piped()).spawn().unwrap();
            use std::io::Write;
            child.stdin.take().unwrap().write_all(b"{\"hook_event_name\":\"stop\"}\n").unwrap();
            assert!(child.wait().unwrap().success());
            let mut files: Vec<_> = std::fs::read_dir(root.join("inbox")).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
            files.sort();
            let last = files.pop().expect("an envelope was written");
            let v: Value = serde_json::from_slice(&std::fs::read(&last).unwrap()).unwrap();
            let _ = std::fs::remove_file(last);
            v
        };
        let in_pane = [("TMUX_PANE", "%0".to_string()), ("TMUX", format!("{},{},0", incarnation.socket, incarnation.pid))];
        let v = run(&in_pane, &format!("{tmux_dir}:/usr/bin:/bin"));
        assert_eq!(v["tmm_tmux"], format!("{},{},{}", incarnation.socket, incarnation.pid, incarnation.start), "the helper asked the server itself");
        assert_eq!(v["pane_id"], "%0");
        assert_eq!(v["payload"]["hook_event_name"], "stop", "and the payload is untouched");
        // Outside tmux: no TMUX, so no identity; the envelope is the old shape.
        let v = run(&[("TMUX_PANE", "%0".to_string())], &format!("{tmux_dir}:/usr/bin:/bin"));
        assert!(v.get("tmm_tmux").is_none(), "{v}");
        // The server cannot be asked from the hook (the socket is gone): the field is left out, the envelope still lands.
        let v = run(&[("TMUX_PANE", "%0".to_string()), ("TMUX", "/tmp/nowhere-425/sock,1,0".to_string())], &format!("{tmux_dir}:/usr/bin:/bin"));
        assert!(v.get("tmm_tmux").is_none(), "{v}");
        // The launch uuid (#422 H2): written only when it is exactly a 36-character [0-9a-f-] uuid, beside tmm_tmux.
        let uuid = "0b3c9d52-7e1a-4f0c-9a55-3d2e6f8a1b47".to_string();
        let mut with_launch = in_pane.to_vec();
        with_launch.push(("TMM_LAUNCH", uuid.clone()));
        let v = run(&with_launch, &format!("{tmux_dir}:/usr/bin:/bin"));
        assert_eq!(v["launch"], uuid.as_str(), "{v}");
        assert!(v.get("tmm_tmux").is_some(), "both fields ride together: {v}");
        assert!(v["payload"].get("launch").is_none(), "top level, never inside the payload");
        let v = run(&[("TMUX_PANE", "%0".to_string()), ("TMM_LAUNCH", uuid.clone())], &format!("{tmux_dir}:/usr/bin:/bin"));
        assert_eq!(v["launch"], uuid.as_str(), "the launch field does not depend on tmux");
        assert!(v.get("tmm_tmux").is_none(), "{v}");
        for bad in ["0B3C9D52-7E1A-4F0C-9A55-3D2E6F8A1B47", "0b3c9d52-7e1a-4f0c-9a55-3d2e6f8a1b4", "0b3c9d52-7e1a-4f0c-9a55-3d2e6f8a1b477", "0b3c9d52-7e1a-4f0c-9a55-3d2e6f8a1b4\"", "0b3c9d52 7e1a-4f0c-9a55-3d2e6f8a1b47", "x"] {
            let v = run(&[("TMUX_PANE", "%0".to_string()), ("TMM_LAUNCH", bad.to_string())], &format!("{tmux_dir}:/usr/bin:/bin"));
            assert!(v.get("launch").is_none(), "{bad:?} is not a launch uuid: {v}");
            assert_eq!(v["pane_id"], "%0", "and the envelope still lands: {v}");
        }
        // A server that answers on a socket path with a SPACE in it is still not trusted: the field is
        // plain path characters only, and a path that needs quoting is left to the identity-less path.
        let spaced_dir = crate::config::test_scratch("tmm test spaced");
        std::fs::create_dir_all(&spaced_dir).unwrap();
        let spaced = spaced_dir.join(format!("{}spaced-{}.sock", crate::tmux::test_support::PRIVATE_PREFIX, std::process::id())).to_string_lossy().to_string();
        crate::tmux::run_tmux_on(Some(&spaced), &["new-session", "-d", "-s", "spaced", "sleep 60"]).expect("a server on a spaced socket");
        let spaced_pid = crate::tmux::run_tmux_on(Some(&spaced), &["display-message", "-p", "#{pid}"]).unwrap().trim().to_string();
        let v = run(&[("TMUX_PANE", "%0".to_string()), ("TMUX", format!("{spaced},{spaced_pid},0"))], &format!("{tmux_dir}:/usr/bin:/bin"));
        let _ = crate::tmux::test_support::destroy_private_server(&spaced);
        let _ = std::fs::remove_dir_all(&spaced_dir);
        assert!(v.get("tmm_tmux").is_none(), "a path with a space is not written even when its server answers: {v}");
        assert_eq!(v["pane_id"], "%0");
        // A socket path that is not plain characters is not trusted.
        let v = run(&[("TMUX_PANE", "%0".to_string()), ("TMUX", "/tmp/a b/sock,1,0".to_string())], &format!("{tmux_dir}:/usr/bin:/bin"));
        assert!(v.get("tmm_tmux").is_none(), "{v}");
        let _ = std::fs::remove_dir_all(root);
    }
}
