//! `tmm wake list [--all]` and `tmm wake cancel <id>` (board #275), moved out of tmm.rs (over 2000
//! lines) as they were (board #297); `tmm send --in/--at` adds a wake, and `--every` a repeating one (board #297).
use super::{fail, local_time, need_project, parse_at, parse_in, rpc, until, Ctx, Flags, EXIT_USAGE};
use serde_json::json;
use tmux_mobile::projects::wakes::span_text;

/// `tmm send "@x text" --in <span> | --at <time>` (board #275), or `--every <span> [--in <span> | --at <time>]`
/// (board #297): `first` the two first-time flags as given, `every` the interval flag (Some(None): given empty).
/// Without a first time, a repeating wake first comes one interval from now. The bounds are the server's.
pub(super) async fn add(ctx: &Ctx, session: &str, from: &str, body: &str, first: (Option<&str>, Option<&str>), every: Option<Option<String>>) {
    let now = chrono::Local::now();
    let due = match first {
        (Some(d), None) => parse_in(d).map(|s| Some(now.timestamp() + s)),
        (None, Some(t)) => parse_at(t, now).map(Some),
        (None, None) if every.is_some() => Ok(None),
        _ if every.is_some() => Err("--every takes at most one first time: --in <span> or --at <time>".into()),
        _ => Err("give one of --in <10m|2h|1h30m> or --at <14:30|2026-09-30 09:00>".into()),
    }
    .unwrap_or_else(|e| fail(EXIT_USAGE, &e));
    let Some(every) = every else {
        let due = due.unwrap_or_default();
        let w = rpc(ctx, "hub_wake_add", json!({ "session": session, "from": from, "body": body, "due": due })).await;
        if ctx.json {
            println!("{w}");
        } else {
            println!("✓ wake #{} at {} ({}) — cancel: tmm wake cancel {}", w["id"], local_time(due), until(due - now.timestamp()), w["id"]);
        }
        return;
    };
    let secs = every.as_deref().map(parse_in).unwrap_or_else(|| Err("--every needs an interval such as 30m, 2h or 1d".into())).unwrap_or_else(|e| fail(EXIT_USAGE, &e));
    // A new method (board #297): a server without it refuses it by name ("unknown hub method: hub_wake_every").
    let w = rpc(ctx, "hub_wake_every", json!({ "session": session, "from": from, "body": body, "every": secs, "due": due })).await;
    if ctx.json {
        println!("{w}");
    } else {
        let first = w["due_at"].as_i64().unwrap_or_default();
        println!("✓ wake #{} every {}, first at {} ({}) — cancel: tmm wake cancel {}", w["id"], span_text(secs), local_time(first), until(first - now.timestamp()), w["id"]);
    }
}

pub(super) async fn wake(ctx: &Ctx, rest: &[String], flags: &Flags) {
    let session = need_project(&ctx);
    let who = ctx.agent.clone().unwrap_or_else(|| "human".into());
    match rest.first().map(String::as_str).unwrap_or("list") {
        "list" => {
            let all = flags.contains_key("all");
            let r = rpc(&ctx, "hub_wake_list", json!({ "session": session, "all": all })).await;
            if ctx.json {
                println!("{r}");
                return;
            }
            let rows = r["wakes"].as_array().cloned().unwrap_or_default();
            if rows.is_empty() {
                println!("no pending wakes");
            }
            let now = chrono::Local::now().timestamp();
            for w in rows {
                let due = w["due_at"].as_i64().unwrap_or(0);
                let body: String = w["body"].as_str().unwrap_or("").chars().take(60).collect();
                let place = if all { format!("{} ", w["session"].as_str().unwrap_or("")) } else { String::new() };
                // A repeating wake (board #297): its interval, and what its last occurrence did.
                let every = w["every_secs"].as_i64().map(|e| format!("every {} ", span_text(e))).unwrap_or_default();
                let last = match (w["last_due"].as_i64(), w["last_word"].as_str()) {
                    (Some(at), Some(word)) => format!("  (last {}: {word})", local_time(at)),
                    _ => String::new(),
                };
                println!("#{:<4} {} ({:>7})  {every}{place}{}: {body}{last}", w["id"], local_time(due), until(due - now), w["sender"].as_str().unwrap_or(""));
            }
        }
        "cancel" => {
            let Some(id) = rest.get(1).and_then(|s| s.trim_start_matches('#').parse::<i64>().ok()) else {
                fail(EXIT_USAGE, "wake cancel <id>  (the id from tmm wake list)");
            };
            let r = rpc(&ctx, "hub_wake_cancel", json!({ "session": session, "id": id, "by": who })).await;
            if ctx.json { println!("{r}") } else { println!("✓ cancelled wake #{id}") }
        }
        other => fail(EXIT_USAGE, &format!("unknown wake verb '{other}': list | cancel <id>")),
    }
}
