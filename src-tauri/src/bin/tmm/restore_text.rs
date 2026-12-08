//! `tmm project restore`'s human text, moved here unchanged from tmm.rs (board #211: tmm.rs is over
//! 2000 lines and makes room so that nothing in it is folded to hold its count).

use serde_json::Value;

use super::restore_loss_text;

/// `tmm project restore`'s human text (board #422 round 4), from the RPC's
/// answer: what a run starts from, each project and window with its state
/// or plan and the reason, and what a `--run` / `--abandon` did.
pub(crate) fn restore_text(action: &str, r: &Value) -> String {
    let s = |v: &Value, k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let why = |v: &Value| match v.get("reason").and_then(|x| x.as_str()) {
        Some(w) if !w.is_empty() => format!(": {w}"),
        _ => String::new(),
    };
    let mut out = restore_loss_text::lines(r);
    let batch_lines = |out: &mut String, b: &Value| {
        for p in b.get("projects").and_then(|v| v.as_array()).into_iter().flatten() {
            out.push_str(&format!("  {} ({}) — {}{}\n", s(p, "name"), s(p, "session"), s(p, "state"), why(p)));
            for w in p.get("windows").and_then(|v| v.as_array()).into_iter().flatten() {
                out.push_str(&format!("    {} — {}{}\n", s(w, "name"), s(w, "state"), why(w)));
            }
        }
    };
    match action {
        "run" => {
            out.push_str(&format!("✓ restore {} accepted ({}, attempt {}); it runs in the gateway's background — `tmm project restore` shows its progress\n", s(r, "batch"), s(r, "mode"), r["attempt"]));
            batch_lines(&mut out, &r["items"]);
        }
        "abandon" => match r["abandoned"].as_bool() {
            Some(true) => out.push_str(&format!("✓ restore {} abandoned; no window was touched\n", s(r, "batch"))),
            _ => out.push_str(&format!("nothing to abandon: {}\n", s(r, "reason"))),
        },
        _ => {
            let switch = if r["restore_on_start"].as_bool() == Some(true) { "on" } else { "off" };
            out.push_str(&format!("restore on start: {switch} · boot {}\n", r["boot_id"].as_str().unwrap_or("unknown")));
            match s(r, "source").as_str() {
                source @ ("open" | "last") => {
                    let b = &r["batch"];
                    let which = if source == "open" { "open" } else { "last (closed)" };
                    let closed = match b.get("closed").and_then(|x| x.as_str()) {
                        Some(c) => format!(": {c}"),
                        None => String::new(),
                    };
                    out.push_str(&format!("{which} restore {} (attempt {}){closed}\n", s(b, "batch"), b["attempt"]));
                    batch_lines(&mut out, b);
                }
                "plan" => {
                    let plan = &r["plan"];
                    out.push_str("a --run would restore, from the latest checkpoint:\n");
                    for p in plan.get("projects").and_then(|v| v.as_array()).into_iter().flatten() {
                        let shells = if p["autostart_only"].as_bool() == Some(true) { " — shells only (autostart)" } else { "" };
                        out.push_str(&format!("  {} ({}){shells}\n", s(p, "name"), s(p, "session")));
                        for w in p.get("windows").and_then(|v| v.as_array()).into_iter().flatten() {
                            out.push_str(&format!("    {} — {}\n", s(w, "name"), s(w, "kind")));
                        }
                        for w in p.get("skipped").and_then(|v| v.as_array()).into_iter().flatten() {
                            out.push_str(&format!("    {} — not restored: {}\n", s(w, "name"), s(w, "text")));
                        }
                    }
                    for p in plan.get("skipped").and_then(|v| v.as_array()).into_iter().flatten() {
                        out.push_str(&format!("  {} — not restored: {}\n", s(p, "name"), s(p, "text")));
                    }
                }
                _ => out.push_str(&format!("nothing to restore: {}\n", s(r, "reason"))),
            }
        }
    }
    out
}
