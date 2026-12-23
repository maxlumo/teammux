//! The conversation each window's CLI last reported, in the gateway's memory: what the capture tick stamps on the slot
//! (its one writer), and what a start within that tick reads before the slot (`capture::to_start`, board #315).

use super::{window_key, AgentNotificationHub};

/// A reported conversation and whose it is.
pub(super) struct Reported {
    /// The backend whose hook reported it (board #46 round 1): a window that now runs another CLI has none here.
    backend: String,
    pub(super) id: String,
    /// The managed home it was reported from, by its id (`asks::home_id`, board #315): `Ok(None)` for a window with
    /// none, `Err` when it could not be read.
    home: Result<Option<String>, ()>,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn home_of(session: &str, window: &str) -> Result<Option<String>, ()> {
    crate::projects::asks::home_id(session, window).map_err(|e| eprintln!("hooks: {session}:{window}: whose conversation this is cannot be read: {e}"))
}
#[cfg(any(target_os = "android", target_os = "ios"))]
fn home_of(_session: &str, _window: &str) -> Result<Option<String>, ()> {
    Ok(None)
}

impl AgentNotificationHub {
    /// The ONE place a window's conversation id is recorded (board #28): a
    /// turn's end and a conversation's start. A restart resumes it.
    pub(super) fn remember_session(&self, session: &str, window: &str, backend: &str, id: String) {
        let reported = Reported { backend: backend.to_string(), id, home: home_of(session, window) };
        self.state.lock().unwrap().sessions.insert(window_key(session, window), reported);
    }

    /// The agent conversation id last reported by a hook in this tmux window,
    /// if any: the capturer stamps the slot with it, so `up` can resume that
    /// conversation rather than open a fresh one. Only `backend`'s own: after
    /// a switch the window's last id is the OLD CLI's until the new one
    /// reports, and a capture in between stamped it under the new backend, so
    /// the next restart resumed it there (validator-2 F1 on 3ae66da7:
    /// `omp --resume <codex id>`, a bare shell).
    ///
    /// And only that agent's own (board #315): nothing clears this memory, so
    /// an agent removed and hired again under its name was given the first
    /// one's conversation. A managed home answers only for what was reported
    /// from it; one that cannot be read has no remembered conversation. A
    /// window with no managed home NOW (a hand-started agent, or a session
    /// being adopted) is not asked whose it was.
    pub fn agent_session_for(&self, session: &str, window: &str, backend: &str) -> Option<String> {
        let (id, from) = self.state.lock().ok()?.sessions.get(&window_key(session, window)).filter(|r| r.backend == backend).map(|r| (r.id.clone(), r.home.clone()))?;
        match home_of(session, window).ok()? {
            Some(home) => (from == Ok(Some(home))).then_some(id),
            None => Some(id),
        }
    }
}
