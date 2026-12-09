//! `tmm agent release <name>` and `tmm agent release --team <team>` (board #220): a person ends a
//! restore hold, their word that the restored conversation is the right one. In its own file because
//! tmm.rs is over 2000 lines.
use super::{fail, need_project, rpc, Ctx, EXIT_USAGE};
use serde_json::json;

pub(super) async fn release(ctx: &Ctx, name: Option<&String>, team: Option<String>) {
    let session = need_project(ctx);
    let params = match (name, team) {
        (Some(n), None) => json!({ "session": session, "agent": n }),
        (None, Some(t)) if !t.trim().is_empty() => json!({ "session": session, "team": t }),
        _ => fail(EXIT_USAGE, "agent release needs one name or a team: tmm agent release <name> | tmm agent release --team <team>"),
    };
    let r = rpc(ctx, "hub_agent_release", params).await;
    if ctx.json {
        println!("{r}");
        return;
    }
    print!("{}", text(&r));
}

/// The answer, one line per agent: released first, then each refusal with its reason. Pure.
pub(super) fn text(r: &serde_json::Value) -> String {
    let mut out = String::new();
    for n in r["released"].as_array().into_iter().flatten().filter_map(|v| v.as_str()) {
        out.push_str(&format!("✓ released {n}\n"));
    }
    for f in r["refused"].as_array().into_iter().flatten() {
        out.push_str(&format!("· {}: {}\n", f["name"].as_str().unwrap_or("?"), f["error"].as_str().unwrap_or("")));
    }
    if out.is_empty() {
        out.push_str("nothing to release\n");
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_answer_names_each_agent_once_released_or_with_its_reason() {
        let r = serde_json::json!({ "released": ["dev"], "refused": [{ "name": "rev", "error": "rev is not held by a restore" }] });
        assert_eq!(super::text(&r), "✓ released dev\n· rev: rev is not held by a restore\n");
        assert_eq!(super::text(&serde_json::json!({ "released": [], "refused": [] })), "nothing to release\n");
    }
}
