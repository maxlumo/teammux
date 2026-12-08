//! `tmm project restore`'s lines about a same-boot loss of the tmux server
//! (board #211), ahead of the rest of `restore_text`: a standing loss says
//! so, and a `--dismiss` says what it did. Facts and the person's act only.

use serde_json::Value;

pub(crate) fn lines(r: &Value) -> String {
    let mut out = String::new();
    match r.get("dismissed").and_then(|v| v.as_bool()) {
        Some(true) => out.push_str("✓ the loss notice is dismissed; the restore evidence is kept\n"),
        Some(false) => out.push_str("no loss notice to dismiss\n"),
        None => {}
    }
    if let Some(loss) = r.get("loss") {
        let at = loss["at"].as_i64().and_then(|t| chrono::DateTime::from_timestamp(t, 0)).map(|t| t.with_timezone(&chrono::Local).format("%H:%M").to_string()).unwrap_or_default();
        let names: Vec<&str> = loss["projects"].as_array().into_iter().flatten().filter_map(|p| p["name"].as_str()).collect();
        let names = if names.is_empty() { "nothing a --run would bring back".to_string() } else { names.join(", ") };
        if loss["dismissed"].as_bool() == Some(true) {
            out.push_str(&format!("the tmux server was lost at {at} (this boot); its notice was dismissed; still down and restorable: {names}. A --run restores it\n"));
        } else {
            out.push_str(&format!("the tmux server was lost at {at} (this boot); not restarted: {names}. A --run restores what is listed below; --dismiss clears this notice\n"));
        }
    }
    out
}
