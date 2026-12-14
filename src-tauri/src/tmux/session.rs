//! A session's own options, whether it exists, its rename and its creation, moved verbatim out of tmux.rs
//! (board #297: a move-only commit, so that file does not grow).
use super::*;

/// A user option of one session (`@name`), read through the exact target
/// (display-message accepts `=name:`); None when unset or the session is gone.
pub fn session_option(session: &str, option: &str) -> Option<String> {
    let fmt = format!("#{{{option}}}");
    run_tmux(&["display-message", "-t", &exact_session(session), "-p", &fmt])
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Set a user option on a session. `set-option` rejects the `=` exact form
/// (see `exact_session`), so the caller must have just created or verified
/// the session by its exact name.
pub fn set_session_option(session: &str, option: &str, value: &str) -> Result<(), String> {
    run_tmux(&["set-option", "-t", session, option, value]).map(|_| ())
}

/// Is `session` up (board #297)? Three answers, where `session_exists` has two: `Ok(true)` it is there, `Ok(false)`
/// tmux SAYS it is not (the session or its server is gone, `session_confirmed_absent`), `Err` tmux could not be asked.
/// A repeating wake skips on either of the last two, and never takes the error for "not up".
pub fn session_up(session: &str) -> Result<bool, String> {
    match run_tmux(&["has-session", "-t", &exact_session(session)]) {
        Ok(_) => Ok(true),
        Err(e) if session_confirmed_absent(&e) => Ok(false),
        Err(e) => Err(e),
    }
}

/// True if a tmux session with this exact name exists.
pub fn session_exists(session: &str) -> bool {
    matches!(session_up(session), Ok(true))
}

/// Rename a live session. `-t` is the exact current name; tmux refuses when the
/// new name is already taken, which is why the caller picks a free one first.
pub fn rename_session(from: &str, to: &str) -> Result<(), String> {
    run_tmux(&["rename-session", "-t", &exact_session(from), to]).map(|_| ())
}

/// Ensure `session` exists (detached), creating it at `cwd` if missing. Used
/// before spawning agent windows into a session that may not exist yet.
pub fn ensure_session(session: &str, cwd: &str) -> Result<(), String> {
    if session_exists(session) {
        return Ok(());
    }
    let dir = if cwd.is_empty() { home_dir() } else { cwd.to_string() };
    if dir.is_empty() {
        run_tmux(&["new-session", "-d", "-s", session])?;
    } else {
        run_tmux(&["new-session", "-d", "-s", session, "-c", &dir])?;
    }
    // Deep scrollback so an agent's history survives in its window. set-option
    // rejects an `=` target; the exact session exists as of the line above, and
    // tmux tries the exact name before any prefix, so the bare name is safe here.
    let _ = run_tmux(&["set-option", "-t", session, "history-limit", "100000"]);
    Ok(())
}
