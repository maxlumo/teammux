//! Writing a line into a pane, and saying where a write failed (boards #436, #85, #261), moved verbatim out of
//! tmux.rs (board #261: a move-only commit, so that file does not grow; only visibility changes).
use super::*;

/// Test seam (board #261): how many tmux commands ran while their thread held the store (a `with_store` section).
#[cfg(test)]
pub(crate) static CALLS_IN_STORE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// `send_command` with one step between the beat and the Enter, run under
/// the same pane lock: `before_enter` may look at the pane and send a key
/// (board #436: the kiro picker guard of a verbatim `/command`,
/// `delivery::send_into`). An error from it sends no Enter. `paste` pastes
/// even a one-line text, for a CLI whose typed keys can take the Enter
/// (`Backend::types_by_paste`, board #85).
pub fn send_command_with(target: &str, command: &str, paste: bool, before_enter: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
    send_command_checked(target, command, paste, before_enter).map_err(WriteFailed::text)
}

/// Where a pane write failed (board #261, rulings 261-4, 261-5): `Before` no pane-writing command ran (the mode check
/// refused, a paste buffer could not be loaded, or the native guard refused the FIRST write, which proves its action
/// did not run), so the same text may be written again; `Invoked` a pane-writing command ran (or may have: a failed
/// or unclassified answer), so the text may be in the pane's input and must never be written again. Decided by the
/// writer's own count of pane writes (`PANE_WRITES`), never read back from words.
#[derive(Debug, Clone, PartialEq)]
pub enum WriteFailed {
    Before(String),
    Invoked(String),
}

impl WriteFailed {
    pub fn text(self) -> String {
        match self {
            WriteFailed::Before(e) | WriteFailed::Invoked(e) => e,
        }
    }
}

/// `send_command_with`, saying where it failed (`WriteFailed`).
pub fn send_command_checked(target: &str, command: &str, paste: bool, before_enter: impl FnOnce() -> Result<(), String>) -> Result<(), WriteFailed> {
    let start = PANE_WRITES.with(|n| n.get());
    let failed = |e: String| if PANE_WRITES.with(|n| n.get()) == start { WriteFailed::Before(e) } else { WriteFailed::Invoked(e) };
    send_command_counted(target, command, paste, before_enter).map_err(|e| match e {
        WriteFailed::Before(e) => WriteFailed::Before(e),
        WriteFailed::Invoked(e) => failed(e),
    })
}

thread_local! {
    /// Pane-writing commands this thread has run (or may have: see `write_pane`), so a writer can tell "nothing was
    /// written" from "something may have been" (board #261). Per thread: right while one write runs on one thread
    /// from its first key to its Enter, as every write does (under the pane's send lock).
    pub(super) static PANE_WRITES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn send_command_counted(target: &str, command: &str, paste: bool, before_enter: impl FnOnce() -> Result<(), String>) -> Result<(), WriteFailed> {
    // Serialize per pane (board #122): the text→Enter pair below must land
    // whole before another caller's does.
    let lock = pane_send_lock(target);
    let _guard = lock.lock().unwrap();
    // A pane in a mode (copy-mode, a chooser) routes every key and paste to
    // the MODE: the text is swallowed, and the mode's own bindings may even
    // leave it (`q`, Enter), after which tmux reported success and nothing had
    // been typed (board #250, measured on tmux 3.6a: send-keys and
    // paste-buffer both vanish, `pane_in_mode` 1 → 0). The mode is a person
    // reading scrollback, so it is never cancelled for them; the send fails
    // instead and the caller says so.
    if pane_in_mode(target).map_err(WriteFailed::Before)? {
        return Err(WriteFailed::Before(PANE_IN_MODE.to_string()));
    }
    let invoked = WriteFailed::Invoked;
    if command.contains('\n') {
        // A newline cannot ride send-keys: literal mode passes it as a raw C0
        // byte inside `-l`, and with `extended-keys on` tmux silently DROPS
        // raw C0 bytes for panes in an extended key mode — every modern agent
        // TUI. The lines arrived GLUED together ("AgenticAI\nAgentic" reached
        // the composer as "AgenticAIAgentic"), which both corrupted what the
        // agent read and broke the delivery receipt (owner, 2026-08-24: "多行
        // 内容…没办法正确已读"). Naming it `Enter` instead would submit the
        // half-typed line. Bracketed paste is the one channel that carries a
        // newline INTO a composer: paste_text wraps the block in ?2004 markers
        // exactly when the pane app asked for them, and an agent TUI inserts
        // the break instead of submitting.
        paste_text(target, command).map_err(invoked)?;
    } else if paste {
        paste_text(target, command).map_err(invoked)?;
    } else {
        send_keys(target, command, true).map_err(invoked)?;
    }
    // backend-quirk(measured): a beat before the Enter (codex 0.148.0, kiro's picker guard).
    // A beat between the text and the Enter. It was added for codex
    // (0.148.0: a delivered line parked in its composer). That symptom is
    // consistent with codex's paste-burst heuristic, measured on 0.162.1
    // only (board #446), which no beat wins reliably: a long line still
    // lost at 200 ms and 500 ms there. codex's own door switches it off
    // (`tui.disable_paste_burst`, codex.rs). The beat stays for what reads
    // the screen before the Enter (kiro's picker guard, `before_enter`);
    // 200 ms is imperceptible next to a model turn.
    std::thread::sleep(std::time::Duration::from_millis(200));  // grace: the pane gets a repaint before the before_enter read (kiro's picker guard) and the Enter; it does not reliably beat codex's paste burst (see above; 200 ms unmeasured, chosen by hand on 2026-08-22)
    #[cfg(test)]
    if let Some(hook) = BEFORE_ENTER.with(|h| h.borrow_mut().take()) {
        hook();
    }
    before_enter().map_err(invoked)?;
    send_keys(target, "Enter", false).map_err(invoked)?;
    Ok(())
}
