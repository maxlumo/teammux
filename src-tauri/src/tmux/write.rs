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
/// (`Backend::pastes`, boards #85 and #285).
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
    /// A command of the write would not fit tmux's message (board #286): decided by the door BEFORE any write, from
    /// the command's own bytes (`too_long`), never from tmux's error. Nothing was typed, and nothing ever can be by
    /// keys: the line is undelivered, never held again.
    TooLong { bytes: usize, limit: usize },
    /// The window is another lifetime than the one the write is for (board #116; a typed variant since #288, so no
    /// consumer reads it from words): decided by the delivery's observation BEFORE any write; nothing was typed, and
    /// the line or command is not owed to the window's new owner.
    Replaced,
}

/// What a write aimed at another lifetime says, and the reason the feed's `undelivered (…)` row gives.
pub const REPLACED: &str = "the agent it was meant for was removed or replaced";

impl WriteFailed {
    pub fn text(self) -> String {
        match self {
            WriteFailed::Before(e) | WriteFailed::Invoked(e) => e,
            WriteFailed::TooLong { bytes, limit } => format!("too long to type as one line: its command is {bytes} bytes; the limit is {limit}"),
            WriteFailed::Replaced => REPLACED.to_string(),
        }
    }
}

/// The most one tmux command may carry, in bytes of its packed arguments (board #286): tmux sends a command as ONE
/// imsg of at most MAX_IMSGSIZE = 16,384 bytes, a 16-byte header and a 4-byte argument count, then every argument
/// with its NUL. Read from tmux's source; measured on tmux 3.2a (1,417 generated cells, tmux's own exit status the
/// witness, #286 note 7) and 3.5a and 3.7b (in containers, 1,722 cells each; agent-status.md). A tmux with
/// a larger message would refuse here what it could take (loud); a smaller one refuses a command this passes, which
/// stays `Invoked` as before.
pub const COMMAND_PACKED_MAX: usize = 16_384 - 16 - 4;

/// The bytes a command's arguments take in tmux's message: each argument and its NUL.
pub(super) fn packed(args: &[String]) -> usize {
    args.iter().map(|a| a.len() + 1).sum()
}

/// The first command of `plan` that would not fit, as (its packed bytes, the limit), measured on the command as it
/// will be sent: in the write guard's `if-shell` form when one is set (`guarded`).
pub(super) fn too_long(plan: &[Vec<String>]) -> Option<(usize, usize)> {
    let guard = WRITE_GUARD.with(|g| g.borrow().clone());
    plan.iter()
        .map(|args| match &guard {
            Some(g) => packed(&guarded(g, &args.iter().map(String::as_str).collect::<Vec<_>>())),
            None => packed(args),
        })
        .find(|&bytes| bytes > COMMAND_PACKED_MAX)
        .map(|bytes| (bytes, COMMAND_PACKED_MAX))
}

/// The commands `send_keys` sends for a literal text, in order: each stretch between control bytes as one
/// `send-keys -l`, each control byte (and an ESC before one) as a named key: `send_keys`'s loop as a list (board #286).
pub(super) fn plan_literal(target: &str, keys: &str, c0_key_name: fn(char) -> Option<&'static str>) -> Vec<Vec<String>> {
    let cmd = |tail: &[&str]| ["send-keys", "-t", target].iter().chain(tail).map(|a| a.to_string()).collect::<Vec<_>>();
    let mut plan = Vec::new();
    let mut buf = String::new();
    let mut chars = keys.chars().peekable();
    while let Some(c) = chars.next() {
        let named = if c == '\x1b' { chars.peek().copied().and_then(c0_key_name).map(|n| format!("M-{n}")) } else { None };
        let key = named.clone().or_else(|| c0_key_name(c).map(str::to_string));
        match key {
            Some(k) => {
                if named.is_some() {
                    chars.next();
                }
                if !buf.is_empty() {
                    plan.push(cmd(&["-l", "--", &std::mem::take(&mut buf)]));
                }
                plan.push(cmd(&["--", &k]));
            }
            None => buf.push(c),
        }
    }
    if !buf.is_empty() {
        plan.push(cmd(&["-l", "--", &buf]));
    }
    plan
}

/// A pane write as the write guard sends it (moved out of `write_pane`, board #286, move only): the same command
/// aimed at the guard's `%id`, inside `if-shell -F` on the whole identity.
pub(super) fn guarded(g: &WriteGuard, args: &[&str]) -> Vec<String> {
    // Only the TARGET option is rewritten: never anything after `--`, where
    // the payload begins (a literal `-t` is text, H2 review P2).
    let mut parts: Vec<String> = Vec::new();
    let mut it = args.iter();
    let mut options = true;
    while let Some(a) = it.next() {
        parts.push(a.to_string());
        if options && *a == "--" {
            options = false;
        } else if options && *a == "-t" {
            it.next();
            parts.push(g.pane_id.clone());
        }
    }
    let action = parts.iter().map(|p| tmux_quote(p)).collect::<Vec<_>>().join(" ");
    let eq = |f: &str, v: &str| format!("#{{==:#{{{f}}},{v}}}");
    let cond = format!(
        "#{{&&:#{{&&:{},{}}},#{{&&:{},{}}}}}",
        eq("pid", &g.pid.to_string()),
        eq("start_time", &g.start_time.to_string()),
        eq("pane_id", &g.pane_id),
        eq("pane_pid", &g.pane_pid.to_string())
    );
    ["if-shell", "-F", "-t", &g.pane_id, &cond, &format!("{action} ; display -p TMM_BOUND_OK"), "display -p TMM_BOUND_REFUSED"].iter().map(|a| a.to_string()).collect()
}

/// `send_command_with`, saying where it failed (`WriteFailed`).
pub fn send_command_checked(target: &str, command: &str, paste: bool, before_enter: impl FnOnce() -> Result<(), String>) -> Result<(), WriteFailed> {
    let start = PANE_WRITES.with(|n| n.get());
    let failed = |e: String| if PANE_WRITES.with(|n| n.get()) == start { WriteFailed::Before(e) } else { WriteFailed::Invoked(e) };
    send_command_counted(target, command, paste, before_enter).map_err(|e| match e {
        WriteFailed::Before(e) => WriteFailed::Before(e),
        WriteFailed::Invoked(e) => failed(e),
        decided @ (WriteFailed::TooLong { .. } | WriteFailed::Replaced) => decided,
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
    // The size before the mode (board #286, ruling 286-1 (3)): a line too long can never be typed by keys, whatever
    // the pane does later, so it is never held again behind copy mode. Keys only: a paste has no command size.
    if !command.contains('\n') && !paste {
        let mut plan = plan_literal(target, command, c0_key_name);
        plan.push(["send-keys", "-t", target, "--", "Enter"].iter().map(|a| a.to_string()).collect());
        if let Some((bytes, limit)) = too_long(&plan) {
            return Err(WriteFailed::TooLong { bytes, limit });
        }
    }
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

#[cfg(test)]
#[path = "write_tests.rs"]
mod tests;
