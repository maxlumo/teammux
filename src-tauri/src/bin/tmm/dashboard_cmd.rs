//! `tmm dashboard publish [--check] <dir>` and `tmm dashboard unpublish` (boards #111, #213), moved out of
//! tmm.rs (over 2000 lines) when #213 added the check. The TARGET gateway reads <dir>, as `tmm review`
//! leaves the file to it (#434 P1-D): the path is made absolute here, lexically, and nothing here opens or
//! measures it.
use super::{fail, need_project, rpc_needing, Ctx, EXIT_USAGE};
use serde_json::json;

pub(super) async fn dashboard(ctx: &Ctx, rest: &[String], checking: bool) {
    use tmux_mobile::projects::page::cli;
    let session = need_project(ctx);
    let who = ctx.agent.clone().unwrap_or_else(|| "human".into());
    match rest.first().map(String::as_str) {
        Some("publish") => {
            // Board #213: --check runs the publish's validation and the author's check, and publishes nothing.
            let Some(dir) = rest.get(1) else { fail(EXIT_USAGE, "dashboard publish needs a folder: tmm dashboard publish [--check] <dir>") };
            let dir = match std::path::absolute(dir) {
                Ok(p) => p.to_string_lossy().to_string(),
                Err(e) => fail(EXIT_USAGE, &format!("{dir}: {e}")),
            };
            if checking {
                let r = rpc_needing(ctx, "dashboard_check", "page_publish", json!({ "session": session, "dir": dir, "who": who, "check": true })).await;
                if ctx.json { println!("{r}"); } else {
                    for line in cli::finding_lines(&r) { println!("{line}"); }
                    println!("{}", cli::checked_line(&r, &dir));
                }
                if r["findings"].as_array().is_some_and(|a| !a.is_empty()) { std::process::exit(1); }
                return;
            }
            let r = rpc_needing(ctx, "dashboard_page", "page_publish", json!({ "session": session, "dir": dir, "who": who })).await;
            if ctx.json { println!("{r}"); } else { println!("{}", cli::published_line(&r, &session)); }
            if let Some(w) = cli::warning_line(&r) { if !ctx.json { eprintln!("{w}"); } }
            if !ctx.json { for line in cli::finding_lines(&r) { eprintln!("{line}"); } }
        }
        Some("unpublish") => {
            let r = rpc_needing(ctx, "dashboard_page", "page_unpublish", json!({ "session": session, "who": who })).await;
            if ctx.json { println!("{r}"); } else { println!("{}", cli::unpublished_line(&r, &session)); }
            if let Some(w) = cli::warning_line(&r) { if !ctx.json { eprintln!("{w}"); } }
        }
        _ => fail(EXIT_USAGE, "tmm dashboard publish <dir> | tmm dashboard unpublish"),
    }
}
