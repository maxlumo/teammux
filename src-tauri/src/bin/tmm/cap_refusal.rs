//! What a call needing a capability says when the server's login lacks it, moved out of tmm.rs to make
//! room (board #237, ruling 237-2).
use super::{COMMAND_WHEN_IDLE, MCP_MASKED};

/// `rpc` for a call that only an up-to-date server can do (board #377): the
/// login answer's `caps` is read BEFORE the call is sent, so a server that
/// lacks `need` is refused with nothing written. Without this a `tmm board
/// assign` against an older gateway would save a label no agent is ever told
/// about and print a success line.
/// What a write needing `need` says when the server's login lacks it (board
/// #377; #382 for `spawn_join`): what it cannot do, how to get it, and that
/// nothing was written.
pub(super) fn cap_refusal(need: &str) -> String {
    match need {
        MCP_MASKED => format!(
            "this gateway does not mask MCP secrets in definitions (its login answer lacks `{need}`; an older gateway prints env and header values, and would store \"{}\" as a literal) — update the gateway. Nothing was read or saved.",
            tmux_mobile::projects::mcp_mask::VALUE_SET
        ),
        "backend_settings" => format!(
            "this server cannot keep a backend's key (its login answer lacks `{need}`) — update the server. Nothing was read or saved."
        ),
        "hub_files" => format!(
            "this gateway does not list files (its login answer lacks `{need}`; an older gateway refuses an empty search or answers with messages) — update the gateway. Nothing was read."
        ),
        "agent_team" => format!(
            "this server cannot move an agent between teams (its login answer lacks `{need}`) — update the server. Nothing was changed."
        ),
        "board_agreement" => format!(
            "this server is older than agreement notes (its login answer lacks `{need}`; an older server would store a plain note as if it were the agreement) — update the server. Nothing was saved."
        ),
        COMMAND_WHEN_IDLE => format!(
            "this server cannot hold a command for the agent's turn to end (its login answer lacks `{need}`; an older server would type it at once, into a turn that may be running) — update the server. Nothing was sent."
        ),
        "asks" => format!(
            "this server is older than asks (its login answer lacks `{need}`): it would keep the question as a plain message that nothing can close — update the server. Nothing was sent."
        ),
        "dashboard_page" => format!(
            "this server is older than project pages (its login answer lacks `{need}`) — update the server. Nothing was published or changed."
        ),
        // Board #213: an older server ignores `check` and would PUBLISH; refused before sending.
        "dashboard_check" => format!(
            "this server is older than the page check (its login answer lacks `{need}`): it would publish instead of checking — update the server. Nothing was checked or published."
        ),
        "board_blocks" => format!(
            "this server is older than blocking edges (its login answer lacks `{need}`): it neither keeps blockers nor says which issues are blocked — update the server. Nothing was read or saved."
        ),
        "team_rev" => format!(
            "this server cannot tell whether a team changed since it was read (its login answer lacks `{need}`; an older server would overwrite whatever it is sent) — update the server. Nothing was saved."
        ),
        "devices" => format!(
            "this gateway does not keep devices (its login answer lacks `{need}`) — update the gateway. Nothing was read or changed."
        ),
        "spawn_join" => format!(
            "this server cannot start an agent inside a team (its login answer lacks `{need}`; an older server would start it standalone) — update the server to join. Nothing was spawned."
        ),
        _ => format!(
            "this server cannot hand an assignment over (its login answer lacks `{need}`) — update the server to assign. Nothing was saved."
        ),
    }
}
