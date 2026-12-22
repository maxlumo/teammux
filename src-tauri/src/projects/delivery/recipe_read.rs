//! What a delivery reads from a window's launch recipe (moved from delivery.rs, board #312: that file is over 2,000
//! lines and does not grow).

/// The launch recipe of `window`; `None` for a window this app did not start.
fn recipe_of(session: &str, window: &str) -> Option<serde_json::Value> {
    #[cfg(test)]
    RECIPE_READS.with(|n| n.set(n.get() + 1));
    let ws = crate::projects::project_for_session(session).ok().flatten()?.path;
    let home = crate::projects::agents::home_dir(&ws, window)?;
    serde_json::from_str(&std::fs::read_to_string(home.join("launch.json")).ok()?).ok()
}

/// The launch recipe's backend and START mode (board #245): the mode the
/// session began in; a recipe from before the field reads `queue`, the v25
/// default. `None` for a window this app did not start.
pub(super) fn recipe_mode(session: &str, window: &str) -> Option<(crate::backends::Backend, &'static str)> {
    let recipe = recipe_of(session, window)?;
    let backend = crate::backends::Backend::parse(recipe["backend"].as_str()?)?;
    Some((backend, if recipe["input_mode"].as_str() == Some("steer") { "steer" } else { "queue" }))
}

/// What a `/command` sent to `window` is typed as when its backend types it as another line (board #312: pi's
/// `/model X` and `/thinking L`, `Backend::typed_command`); `None` types the line itself.
pub(super) fn typed_command(session: &str, window: &str, text: &str) -> Option<String> {
    let recipe = text.starts_with('/').then(|| recipe_of(session, window)).flatten()?;
    crate::backends::Backend::parse(recipe["backend"].as_str()?)?.typed_command(text, &recipe)
}

#[cfg(test)]
thread_local! {
    /// How many launch recipes this thread read (board #258, ruling 258-4 (5): the receipt reads none for a hook with no stamped row).
    pub(crate) static RECIPE_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
