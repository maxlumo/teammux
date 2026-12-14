//! `tmm wake list [--all]` and `tmm wake cancel <id>` (board #275), moved out of tmm.rs (over 2000
//! lines) as they were (board #297); `tmm send --in/--at` adds a wake, and `--every` a repeating one (board #297).
use super::{fail, need_project, rpc, socket_for, Ctx, Flags, EXIT_USAGE};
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
                // A repeating command (board #297b): its task and its WHOLE argument list (ruling 297-6 (4)), never its
                // pairs; a message's body keeps its 60-character preview.
                let argv = w["argv"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(" "));
                let body: String = match &argv { Some(a) => format!("{}: {a}", w["body"].as_str().unwrap_or("")), None => w["body"].as_str().unwrap_or("").chars().take(60).collect() };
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

/// `--in` (board #275): `10s`, `10m`, `2h`, `1d`, or a sum such as `1h30m`;
/// at least 10 seconds. Seconds.
pub(super) fn parse_in(text: &str) -> Result<i64, String> {
    let bad = || format!("--in '{text}': use a duration such as 90s, 10m, 2h, 1h30m or 1d");
    let (mut total, mut n) = (0i64, String::new());
    for c in text.trim().chars() {
        if c.is_ascii_digit() {
            n.push(c);
            continue;
        }
        let unit = match c { 's' => 1, 'm' => 60, 'h' => 3600, 'd' => 86400, _ => return Err(bad()) };
        total += n.parse::<i64>().map_err(|_| bad())?.checked_mul(unit).ok_or_else(bad)?;
        n.clear();
    }
    if !n.is_empty() || total == 0 {
        return Err(bad());
    }
    if total < 10 {
        return Err(format!("--in '{text}': at least 10s"));
    }
    Ok(total)
}

/// `--at` (board #275, orchestrator 08:20 C): `HH:MM` is its NEXT
/// occurrence — today, or tomorrow when already past; a full local
/// `YYYY-MM-DD HH:MM` (or with `T`) is taken as written. Unix seconds.
pub(super) fn parse_at(text: &str, now: chrono::DateTime<chrono::Local>) -> Result<i64, String> {
    use chrono::{Local, NaiveDateTime, NaiveTime, TimeZone};
    let t = text.trim();
    let local = |naive: NaiveDateTime| {
        Local.from_local_datetime(&naive).earliest().map(|d| d.timestamp()).ok_or_else(|| format!("--at '{t}': no such local time"))
    };
    if let Ok(time) = NaiveTime::parse_from_str(t, "%H:%M") {
        let today = local(now.date_naive().and_time(time))?;
        return if today > now.timestamp() { Ok(today) } else { local((now.date_naive() + chrono::Days::new(1)).and_time(time)) };
    }
    for f in ["%Y-%m-%d %H:%M", "%Y-%m-%dT%H:%M"] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(t, f) {
            return local(naive);
        }
    }
    Err(format!("--at '{t}': use 14:30 or 2026-09-30 09:00"))
}

pub(super) fn local_time(unix: i64) -> String {
    chrono::DateTime::from_timestamp(unix, 0)
        .map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_default()
}

/// "in 5h 50m" / "in 40s" / "overdue".
pub(super) fn until(secs: i64) -> String {
    match secs {
        s if s < 0 => "overdue".into(),
        s if s < 60 => format!("in {s}s"),
        s if s < 3600 => format!("in {}m", s / 60),
        s if s < 86400 => format!("in {}h {}m", s / 3600, s % 3600 / 60),
        s => format!("in {}d {}h", s / 86400, s % 86400 / 3600),
    }
}

/// Is this `tmm task start --every …` (board #297b)? It goes to the server, not to the local task subtree.
pub(super) fn is_task_every(pos: &[String], flags: &Flags) -> bool {
    pos.get(1).map(String::as_str) == Some("start") && flags.contains_key("every")
}

/// `tmm task start --every <span> [--in <span> | --at <time>] -- <cmd…>` (board #297b): a repeating COMMAND, named by
/// its schedule (every-<id>), run in this project's session, in this process's directory, as this starter (the
/// launcher's identity pairs, `tasks::starter_env`). A name, --session, --replace and --wake are refused by name.
pub(super) async fn task_every(ctx: &Ctx, rest: &[String], cmdv: &[String], flags: &Flags) {
    if rest.get(1).is_some() {
        fail(EXIT_USAGE, "a repeating task is named by its schedule (every-<id>): tmm task start --every 1d -- <cmd…>");
    }
    for flag in ["session", "replace", "wake"] {
        if flags.contains_key(flag) {
            fail(EXIT_USAGE, &format!("--{flag} cannot go with --every: a repeating task runs in its own project's session, under its schedule's name"));
        }
    }
    if cmdv.is_empty() {
        fail(EXIT_USAGE, "task start --every needs a command after `--`: tmm task start --every 1d -- ./backup.sh");
    }
    let session = need_project(ctx);
    let from = ctx.agent.clone().unwrap_or_else(|| "human".into());
    let now = chrono::Local::now();
    let due = match (flags.get("in").cloned().flatten(), flags.get("at").cloned().flatten()) {
        (Some(d), None) => Some(parse_in(&d).map(|s| now.timestamp() + s)),
        (None, Some(t)) => Some(parse_at(&t, now)),
        (None, None) => None,
        _ => Some(Err("--every takes at most one first time: --in <span> or --at <time>".into())),
    }
    .transpose()
    .unwrap_or_else(|e: String| fail(EXIT_USAGE, &e));
    let secs = flags.get("every").cloned().flatten().map(|e| parse_in(&e)).unwrap_or_else(|| Err("--every needs an interval such as 1h or 1d".into())).unwrap_or_else(|e| fail(EXIT_USAGE, &e));
    let cwd = std::env::current_dir().map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|e| fail(EXIT_USAGE, &format!("this directory: {e}")));
    // The pairs as `tmm task start` makes them (board #291, #440): one definition.
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let server = flags.get("server").cloned().flatten().or_else(|| env("TMM_SERVER"));
    let socket = socket_for(server.is_some(), std::env::var_os("TMM_SOCKET"), &tmux_mobile::config::config_dir()).unwrap_or_else(|e| fail(EXIT_USAGE, &e));
    let socket = socket.as_ref().map(|p| p.to_string_lossy().to_string());
    let pairs = tmux_mobile::tasks::starter_env(Some(&session), ctx.agent.as_deref(), env("XDG_CONFIG_HOME").as_deref(), server.as_deref(), socket.as_deref());
    let w = rpc(ctx, "hub_wake_task", json!({ "session": session, "from": from, "argv": cmdv, "cwd": cwd, "pairs": pairs, "every": secs, "due": due })).await;
    if ctx.json {
        println!("{w}");
    } else {
        let first = w["due_at"].as_i64().unwrap_or_default();
        let task = w["task"].as_str().unwrap_or("");
        println!("✓ wake #{} every {}: task {task}, first at {} ({}) — logs: tmm task logs {task}; cancel: tmm wake cancel {} (a running task goes on: tmm task stop {task})", w["id"], span_text(secs), local_time(first), until(first - now.timestamp()), w["id"]);
    }
}
