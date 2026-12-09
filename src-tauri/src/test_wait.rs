//! The ONE bounded wait of the Rust tests (board #142; testing.md § Rules: a wait observes the
//! same fact the next assertion reads, #421, #429, #136, #140). A fixed sleep standing in for "it
//! has happened" passes on a fast host and lies on a loaded one; this re-reads the fact until it
//! holds, and at its deadline fails SAYING what it waited for. A replacement is one line:
//! `crate::test_wait::until("the observer found the lock held", secs(10), || …)`.
use std::time::{Duration, Instant};

/// Re-read `fact` until it holds; past `within`, fail with `what`.
pub(crate) fn until(what: &str, within: Duration, fact: impl FnMut() -> bool) {
    until_saying(what, within, fact, String::new);
}

/// `until`, whose failure also says what `why` reads at the deadline (a rig's diagnosis, board
/// #159 B3): the fact first, then the state that explains it.
pub(crate) fn until_saying(what: &str, within: Duration, mut fact: impl FnMut() -> bool, why: impl Fn() -> String) {
    let deadline = Instant::now() + within;
    while !fact() {
        assert!(Instant::now() < deadline, "waited {within:?} for: {what}{}", Some(why()).filter(|w| !w.is_empty()).map(|w| format!(": {w}")).unwrap_or_default());
        std::thread::sleep(Duration::from_millis(10)); // wait: the poll step of this one bounded wait
    }
}

/// The pane `target`, running `cat <screen>; cat`, shows its fixture: its last non-blank line
/// (board #159 B2, the recovery tests' fact before a tick). The marker must be a line the pane
/// did not show before this paint: a pane `respawn-pane -k` restarts is cleared first (measured,
/// tmux 3.2a; pinned below), so a respawned pane cannot answer from its old paint; a pane that
/// is repainted WITHOUT a respawn needs a last line unique to the new screen.
pub(crate) fn painted(target: &str, screen: &std::path::Path) {
    let text = std::fs::read_to_string(screen).unwrap();
    let last = text.lines().map(str::trim).filter(|l| !l.is_empty()).last().unwrap_or_default().to_string();
    until(&format!("{target} shows its fixture"), Duration::from_secs(10), || crate::tmux::capture_pane_plain(target, Some(0)).unwrap_or_default().contains(&last));
}

/// The key an auto-continue typed has echoed on `target` (board #159 B2, the fact after a tick).
pub(crate) fn got(target: &str) {
    until(&format!("{target} got the continue key"), Duration::from_secs(10), || crate::tmux::capture_pane_plain(target, Some(0)).unwrap_or_default().contains("\ncontinue"));
}

/// `target`'s visible screen shows `text` (board #159 B4): the copied pane polls of the hub tests,
/// one wait; its failure ends with the screen it last read.
pub(crate) fn shown(target: &str, text: &str) {
    let screen = || crate::tmux::capture_pane_plain(target, Some(0)).unwrap_or_default();
    until_saying(&format!("{target} shows {text:?}"), Duration::from_secs(10), || screen().contains(text), screen);
}

/// Every write made into `target` BEFORE this call has been echoed AND copied (board #159 B4): a
/// unique `fence-<uuid>` line is typed and waited for twice, the tty's echo and `cat`'s copy. The
/// tty echoes in write order and `cat` copies its lines in read order, so once the fence's copy
/// shows, so has every earlier line's. Only for a `cat` pane with echo on (an echo-off `cat` shows
/// each line once: `fenced_showing(target, 1)`; a reading fake CLI: `fenced_submitted`), and only
/// for a write that is SYNCHRONOUS and has returned: a writer that may still type later (a watcher, a thread) is not covered. It proves
/// ORDER, not RETENTION (ruling B4-2): the absence read after it is complete only while the
/// capture that reads it still holds every line written since the witness (a small fixture, or
/// a capture with history); and the fence itself is counted on the VISIBLE screen, so a fence
/// scrolled off before its copies show is never counted and the wait fails at its bound, naming
/// it. The fence stays on the screen: a later read of that pane must tolerate those lines
/// (unique per call, so no fence answers for another).
pub(crate) fn fenced(target: &str) {
    fenced_showing(target, 2);
}

/// `fenced` for a pane that shows each typed line `copies` times (an echo-off `cat`, a shell's
/// echo: 1).
pub(crate) fn fenced_showing(target: &str, copies: usize) {
    fence(target, &format!("{copies} times"), |screen, fence| screen.matches(fence).count() >= copies);
}

/// `fenced` for a test's fake CLI that READS the pane and prints `SUBMIT:<line>` per Enter, in
/// read order (board #159 B5a): its own SUBMIT line, not a booting pane's tty echo, proves that
/// every line typed before it has been read.
pub(crate) fn fenced_submitted(target: &str) {
    fence(target, "as SUBMIT", |screen, fence| screen.lines().any(|l| l.trim_end().ends_with(&format!("SUBMIT:{fence}"))));
}

fn fence(target: &str, how: &str, seen: impl Fn(&str, &str) -> bool) {
    let fence = format!("fence-{}", uuid::Uuid::new_v4().simple());
    crate::tmux::run_tmux(&["send-keys", "-t", target, "-l", &fence]).unwrap();
    crate::tmux::run_tmux(&["send-keys", "-t", target, "Enter"]).unwrap();
    let screen = || crate::tmux::capture_pane_plain(target, Some(0)).unwrap_or_default();
    until_saying(&format!("{target} shows {fence} {how}"), Duration::from_secs(10), || seen(&screen(), &fence), screen);
}

#[cfg(test)]
mod tests {
    use super::{fenced, painted, until};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    #[test]
    fn a_fact_that_holds_returns_at_once_and_one_that_comes_later_is_waited_for() {
        // A fact already true is read once and holds at return: no poll step, no clock asserted
        // (board #142 round 3, reviewer P2-B: a wall-clock bound here tested the scheduler).
        let reads = AtomicUsize::new(0);
        until("already true", Duration::from_secs(5), || { reads.fetch_add(1, Ordering::SeqCst); true });
        assert_eq!(reads.load(Ordering::SeqCst), 1, "one evaluation of a fact that already holds");
        let flag = Arc::new(AtomicBool::new(false));
        let f = flag.clone();
        let setter = std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(100)); f.store(true, Ordering::SeqCst); }); // grace: the fact must not hold before this delay
        until("the other thread set the flag", Duration::from_secs(10), || flag.load(Ordering::SeqCst));
        setter.join().unwrap();
    }

    #[test]
    #[should_panic(expected = "for: a fact that never holds")]
    fn past_its_deadline_it_fails_saying_what_it_waited_for() {
        until("a fact that never holds", Duration::from_millis(50), || false);
    }

    /// Board #159 B2 (reviewer note 54; validator-2 note 60): painted() reads a shared last line
    /// only off the NEW paint, because a respawned pane is cleared first. Two screens with the
    /// same tail, the new one held behind a FIFO so the order old -> cleared -> new is MADE: the
    /// old tail shows, the respawn clears it while the new paint waits, then painted() sees new.
    #[test]
    fn a_respawned_pane_is_cleared_so_painted_waits_for_the_new_screen() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "tw-painted");
        let mut scratch = crate::tmux::Scratch::new("tw-painted");
        let session = scratch.session("s");
        let ws = std::path::PathBuf::from(scratch.path());
        let (old, new, gate) = (ws.join("old.txt"), ws.join("new.txt"), ws.join("gate"));
        std::fs::write(&old, "OLD SCREEN\nshared tail line\n").unwrap();
        std::fs::write(&new, "NEW SCREEN\nshared tail line\n").unwrap();
        let target = format!("{session}:w");
        let tmux = |a: &[&str]| assert!(server.run(a).is_ok(), "{a:?}");
        tmux(&["new-session", "-d", "-x", "60", "-y", "10", "-s", &session, "-n", "w", &format!("cat {}; cat", old.display())]);
        let screen = || crate::tmux::capture_pane_plain(&target, Some(0)).unwrap_or_default();
        until("the old screen shows", Duration::from_secs(10), || screen().contains("OLD SCREEN") && screen().contains("shared tail line"));
        assert!(std::process::Command::new("mkfifo").arg(&gate).status().unwrap().success());
        tmux(&["respawn-pane", "-k", "-t", &target, &format!("read go < {}; cat {}; cat", gate.display(), new.display())]);
        assert!(!screen().contains("shared tail line"), "the respawn cleared the old paint: {:?}", screen());
        std::fs::write(&gate, "go\n").unwrap(); // opens when the new process reads: the new paint starts now
        painted(&target, &new);
        assert!(screen().contains("NEW SCREEN") && !screen().contains("OLD SCREEN"), "{:?}", screen());
    }

    /// Board #159 B4: once fenced() returns, a write made into a `cat` pane before it is on the
    /// screen echoed and copied, ten times over on one pane (each call types its own fence).
    #[test]
    fn a_write_made_before_the_fence_shows_by_the_time_the_fence_does() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "tw-fenced");
        let mut scratch = crate::tmux::Scratch::new("tw-fenced");
        let session = scratch.session("s");
        let target = format!("{session}:w");
        assert!(server.run(&["new-session", "-d", "-x", "120", "-y", "40", "-s", &session, "-n", "w", "cat"]).is_ok());
        let screen = || crate::tmux::capture_pane_plain(&target, Some(0)).unwrap_or_default();
        for i in 0..10 {
            crate::tmux::run_tmux(&["send-keys", "-t", &target, "-l", &format!("early-{i}")]).unwrap();
            fenced(&target);
            assert_eq!(screen().matches(&format!("early-{i}")).count(), 2, "run {i}, echoed and copied: {:?}", screen());
        }
    }
}
