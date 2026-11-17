//! The ONE bounded wait of the Rust tests (board #142; testing.md § Rules: a wait observes the
//! same fact the next assertion reads, #421, #429, #136, #140). A fixed sleep standing in for "it
//! has happened" passes on a fast host and lies on a loaded one; this re-reads the fact until it
//! holds, and at its deadline fails SAYING what it waited for. A replacement is one line:
//! `crate::test_wait::until("the observer found the lock held", secs(10), || …)`.
use std::time::{Duration, Instant};

/// Re-read `fact` until it holds; past `within`, fail with `what`.
pub(crate) fn until(what: &str, within: Duration, mut fact: impl FnMut() -> bool) {
    let deadline = Instant::now() + within;
    while !fact() {
        assert!(Instant::now() < deadline, "waited {within:?} for: {what}");
        std::thread::sleep(Duration::from_millis(10)); // wait: the poll step of this one bounded wait
    }
}

#[cfg(test)]
mod tests {
    use super::until;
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
}
