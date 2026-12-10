//! One agent's own settings, each through one RPC: `tmm agent mode …` (board #271), moved out of tmm.rs as it was
//! (board #226), and `tmm agent engine …` (board #226).
use super::{fail, need_project, rpc, Ctx, Flags, EXIT_USAGE};
use serde_json::json;

/// Board #271: queue/steer for THIS session, the card menu's verb.
pub(super) async fn mode(ctx: &Ctx, rest: &[String]) {
    let session = need_project(ctx);
    let (Some(name), Some(mode)) = (rest.get(1).cloned(), rest.get(2).cloned()) else {
        fail(EXIT_USAGE, "agent mode needs a name and a mode: tmm agent mode <name> queue|steer");
    };
    if !matches!(mode.as_str(), "queue" | "steer") {
        fail(EXIT_USAGE, "agent mode is queue or steer: tmm agent mode <name> queue|steer");
    }
    let r = rpc(ctx, "hub_agent_input_mode", json!({ "session": session, "agent": name, "mode": mode })).await;
    if ctx.json {
        println!("{r}");
    } else if r.get("changed").and_then(|v| v.as_bool()) == Some(false) {
        println!("✓ {name} already runs {mode} mode");
    } else {
        println!("✓ {name} → {mode} mode (this session; a restart returns to its configured mode)");
    }
}

/// Board #226 (ruling 226-7 (B)): move ONE agent to another engine of its backend (kiro: v2 or v3). The person is
/// told FIRST that the conversation starts fresh: without `--yes` nothing changes and the command says so (exit 1);
/// with it the declaration moves (`hub_agent_engine`, one room line) and a running agent is restarted on it.
pub(super) async fn engine(ctx: &Ctx, rest: &[String], flags: &Flags) {
    let session = need_project(ctx);
    let (Some(name), Some(engine)) = (rest.get(1).cloned(), rest.get(2).cloned()) else {
        fail(EXIT_USAGE, "agent engine needs a name and an engine: tmm agent engine <name> v2|v3 --yes");
    };
    if !matches!(engine.as_str(), "v2" | "v3") {
        fail(EXIT_USAGE, "agent engine is v2 or v3: tmm agent engine <name> v2|v3 --yes");
    }
    if !flags.contains_key("yes") {
        fail(1, &format!("moving {name} to {engine} starts its conversation fresh: the other engine does not carry it over (a running agent is restarted). Nothing was changed; run 'tmm agent engine {name} {engine} --yes' to move it"));
    }
    let r = rpc(ctx, "hub_agent_engine", json!({ "session": session, "agent": name, "engine": engine })).await;
    let changed = r.get("changed").and_then(|v| v.as_bool()) == Some(true);
    let running = r.get("running").and_then(|v| v.as_bool()) == Some(true);
    if changed && running {
        let _ = rpc(ctx, "hub_agent_restart", json!({ "session": session, "agent": name })).await;
    }
    if ctx.json {
        println!("{r}");
    } else if !changed {
        println!("✓ {name} already runs {engine}");
    } else if running {
        println!("✓ {name} → {engine}, restarted on it (a fresh conversation)");
    } else {
        println!("✓ {name} → {engine} at its next start (a fresh conversation)");
    }
}
