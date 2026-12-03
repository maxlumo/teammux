//! The gateway's own lines about envelopes it KEEPS in the hook inbox (never a room line): one note per
//! file when it is first kept, and at most once a minute a summary of how many are waiting and how long
//! the oldest has waited, with why. Two kinds are kept: an envelope whose tmux response or restore holds
//! cannot be read yet (board #425), and one RETAINED for a retry, whose fact or reply could not be
//! written (board #404; since #67 a final reply that could not be posted, for every producer): its
//! agent's later hook events wait behind it, so its status stops moving while it waits (ruling 67-4:
//! that must be seen, not only on the first line).

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

/// What one inbox pass kept, by kind: how many, the oldest's age and (retained) the oldest's reason.
#[derive(Default)]
pub(super) struct Kept {
    unavailable: (usize, Duration),
    retained: (usize, Duration, String),
}

fn age(path: &Path) -> Duration {
    std::fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).unwrap_or_default()
}

impl Kept {
    /// An envelope kept because tmux or the restore holds could not be read.
    pub(super) fn unavailable(&mut self, path: &Path) {
        self.unavailable.0 += 1;
        self.unavailable.1 = self.unavailable.1.max(age(path));
    }

    /// An envelope retained for a retry, with its reason.
    pub(super) fn retained(&mut self, path: &Path, why: &str) {
        self.retained.0 += 1;
        let age = age(path);
        if self.retained.0 == 1 || age > self.retained.1 {
            self.retained = (self.retained.0, age, why.to_string());
        }
    }

    /// The summary's lines, one per kind that kept anything.
    pub(super) fn lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        let (n, oldest) = self.unavailable;
        if n > 0 {
            out.push(format!("⚠  {n} agent notification(s) kept in the inbox while tmux or the restore holds cannot be read (the oldest has waited {}s)", oldest.as_secs()));
        }
        let (n, oldest, why) = &self.retained;
        if *n > 0 {
            out.push(format!("⚠  {n} agent notification(s) kept for a retry, their agents' later events waiting behind them (the oldest has waited {}s: {why})", oldest.as_secs()));
        }
        out
    }
}

/// The summary, at most once a minute.
pub(super) fn summary(kept: &Kept) {
    static LAST: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    let lines = kept.lines();
    if lines.is_empty() {
        return;
    }
    let mut last = LAST.lock().unwrap();
    if last.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) {
        return;
    }
    *last = Some(std::time::Instant::now());
    for line in lines {
        eprintln!("{line}");
    }
}

/// Say once per file that it is being kept for a retry, not at every poll.
pub(super) fn retain_note(path: &Path, why: &str) {
    static SEEN: std::sync::OnceLock<Mutex<std::collections::HashSet<PathBuf>>> = std::sync::OnceLock::new();
    let seen = SEEN.get_or_init(|| Mutex::new(std::collections::HashSet::new()));
    let mut seen = seen.lock().unwrap();
    if seen.len() > 1024 {
        seen.clear();
    }
    if seen.insert(path.to_path_buf()) {
        eprintln!("⚠  agent notification kept for a retry ({}): {why}", path.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ruling 67-4 (B), validator-2's note 21: a RETAINED envelope is counted in the summary, with how long
    /// the oldest has waited and its reason, like one kept for an unreadable tmux; nothing kept says nothing.
    #[test]
    fn a_retained_notification_is_counted_in_the_summary_with_its_reason() {
        let dir = crate::config::test_scratch("tmm-67-kept");
        std::fs::create_dir_all(&dir).unwrap();
        let (old, new) = (dir.join("1-ev.json"), dir.join("2-ev.json"));
        std::fs::write(&old, "{}").unwrap();
        let when = std::time::SystemTime::now() - Duration::from_secs(90);
        std::fs::File::options().write(true).open(&old).unwrap().set_modified(when).unwrap();
        std::fs::write(&new, "{}").unwrap();
        assert!(Kept::default().lines().is_empty(), "nothing kept: no line");
        let mut kept = Kept::default();
        kept.retained(&new, "its reply could not be posted (the room is read-only)");
        kept.retained(&old, "its reply could not be posted (no room poster is installed yet)");
        kept.unavailable(&new);
        let lines = kept.lines();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[0].starts_with("⚠  1 agent notification(s) kept in the inbox while tmux"), "{}", lines[0]);
        let wait: u64 = lines[1].split("waited ").nth(1).and_then(|t| t.split('s').next()).and_then(|n| n.parse().ok()).expect("an age");
        assert!((90..120).contains(&wait), "the OLDEST's wait: {}", lines[1]);
        assert!(lines[1].starts_with("⚠  2 agent notification(s) kept for a retry, their agents' later events waiting behind them"), "{}", lines[1]);
        assert!(lines[1].ends_with(": its reply could not be posted (no room poster is installed yet))"), "the oldest's reason: {}", lines[1]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
