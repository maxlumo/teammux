//! The flags of `tmm log --grep` and `--files` (board #432), moved out of tmm.rs to make room.
use serde_json::json;

/// A flag that only narrows a SEARCH, given without `--grep`: `tmm log --from bob` would
/// print the plain log and say nothing, the worst answer to a narrowing that was asked
/// for (board #432, validator). `--global` already failed this way; `--all` and
/// `--from` join it.
pub(super) fn search_flag_without_grep(flags: &std::collections::HashMap<String, Option<String>>) -> Option<&'static str> {
    ["global", "all", "from"].into_iter().find(|f| flags.contains_key(*f))
}

/// How a narrowing flag is written in an example: `--from` takes a sender name.
pub(super) fn search_flag_example(flag: &str) -> String {
    if flag == "from" { "--from kiro".to_string() } else { format!("--{flag}") }
}

/// `tmm log --grep … --from <name>`: the sender to narrow to (board #432). `--from` with no
/// value or an empty one is a usage error: running the search for EVERYONE would answer a
/// question nobody asked. (`--from --all` never gets here: the splitter refuses a value that
/// is the next flag, so there is one reading of what is a flag, not a second guess here.)
pub(super) fn log_from(flags: &std::collections::HashMap<String, Option<String>>) -> Result<Option<String>, String> {
    let Some(value) = flags.get("from") else { return Ok(None) };
    match value.as_deref().map(str::trim) {
        Some(name) if !name.is_empty() => Ok(Some(name.to_string())),
        _ => Err("--from needs a sender name: tmm log --grep \"deploy\" --from kiro".to_string()),
    }
}

/// The `hub_search` request for `tmm log --grep`, built from the parsed flags in ONE place so a
/// test sees every field that goes on the wire (board #432: `from` was once parsed and never
/// sent). `--all`: every term must match (default any); `--global`: every project's room;
/// `--from <name>`: only that sender's messages (the Hub's agent filter).
pub(super) fn log_search_params(session: &str, terms: &[String], flags: &std::collections::HashMap<String, Option<String>>, limit: i64) -> Result<serde_json::Value, String> {
    let mut params = json!({ "session": session, "grep": terms, "global": flags.contains_key("global"), "all": flags.contains_key("all"), "limit": limit });
    if let Some(from) = log_from(flags)? { params["from"] = json!(from); }
    if flags.contains_key("files") { params["files"] = json!(true); }
    if let Some(before) = log_before(flags)? { params["before_seq"] = json!(before); }
    Ok(params)
}

/// `--before N`: the cursor an earlier `--files` run printed, so a list longer than one run's page
/// budget can be read on (board #432 review). It means nothing without `--files`, which is a
/// usage error whether or not `--grep` is there, never a flag the plain log quietly ignores.
pub(super) fn log_before(flags: &std::collections::HashMap<String, Option<String>>) -> Result<Option<i64>, String> {
    let Some(before) = flags.get("before") else { return Ok(None) };
    if !flags.contains_key("files") {
        return Err("--before continues a --files list: tmm log --files --before 1234".to_string());
    }
    match before.as_deref().and_then(|b| b.parse::<i64>().ok()).filter(|b| *b > 0) {
        Some(b) => Ok(Some(b)),
        None => Err("--before needs the number a --files run printed: tmm log --files --before 1234".to_string()),
    }
}
