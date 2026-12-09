//! `tmm agent list`'s detail tail (boards #362 c, #39), moved whole out of tmm.rs (over 2000 lines).

/// The status detail, its remedy when a person must act, and the provider's
/// error text when the server sent one (board #39).
pub(super) fn detail_tail(detail: &str, error: &str) -> String {
    let words = match (detail.is_empty(), tmux_mobile::projects::recovery::person_remedy(detail)) {
        (true, _) => return String::new(),
        (false, Some(remedy)) => format!(" — {detail} ({remedy})"),
        (false, None) => format!(" — {detail}"),
    };
    if error.is_empty() { words } else { format!("{words}: {error}") }
}

#[cfg(test)]
mod tests {
    /// Board #362 c: a detail that needs a person names what to do; every
    /// other detail prints as before.
    #[test]
    fn agent_list_names_the_remedy_of_a_detail_that_needs_a_person() {
        assert_eq!(super::detail_tail("auth_expired", ""), " — auth_expired (run mwinit, then restart it)");
        assert_eq!(super::detail_tail("conversation_blocked", ""), " — conversation_blocked (save its state, then clear the conversation)");
        assert_eq!(super::detail_tail("recovery_exhausted", ""), " — recovery_exhausted (auto-continue stopped; needs a person)");
        assert_eq!(super::detail_tail("last_turn_failed", ""), " — last_turn_failed");
        assert_eq!(super::detail_tail("cli_exited", ""), " — cli_exited (its CLI exited to the shell; restart it)", "#65 item 3");
        assert_eq!(super::detail_tail("", ""), "");
        // Board #39: a provider failure also prints the provider's own words.
        assert_eq!(
            super::detail_tail("provider_failed", "unknown: API Error: 402 insufficient credit"),
            " — provider_failed (its provider refused it; fix what the error says, then send it a line): unknown: API Error: 402 insufficient credit"
        );
    }
}
