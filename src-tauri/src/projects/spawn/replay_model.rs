//! A replayed pi launch carries TODAY's model (board #312, ruling note 4 (4)). A restart renders the home from the
//! current definition before it replays the recipe; `project up` and a restore only replay it. The definition's model
//! and level are in the recipe's environment for pi, so those two starts would load what the last render wrote.
use super::{refresh_target, Path};
use crate::backends::{pi, Backend};

/// Before `window_name`'s recipe is replayed, a pi's extension is this build's and its environment holds the current
/// definition's model and level. Nothing for another backend. A definition that is gone, no longer valid or another
/// backend's keeps the recipe's values; one that exists and cannot be read refuses the start, as in a restart.
pub(super) fn bring_up_to_date(project_path: &str, window_name: &str, home: &Path) -> Result<(), String> {
    let section = super::super::recipe::recipe_section(home);
    let is_pi = |r: &serde_json::Value| r.get("backend").and_then(|b| b.as_str()).and_then(Backend::parse) == Some(Backend::Pi);
    if !section.read().ok().flatten().as_ref().is_some_and(is_pi) {
        return Ok(());
    }
    let current = refresh_target(&section, project_path, window_name)?.map(|(def, _)| def).filter(|def| Backend::parse(&def.backend) == Some(Backend::Pi));
    let notify = crate::agent_notifications::AgentNotificationHub::load().helper_command(Backend::Pi.name());
    pi::refresh_in(&section, home, &notify, current.as_ref())
        .map(|_| ())
        .map_err(|e| format!("{window_name}: its launch could not be brought up to date, so it is not started: {e}"))
}
