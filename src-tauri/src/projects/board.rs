//! The project task board facade: statuses, issue refs, and the RPC-facing verbs over store::board.
//!
//! One family of `projects` (board #152): moved whole from mod.rs, which stays
//! the facade — every `projects::X` path is a re-export of this file.
//!
//! A kanban over the session, stored beside the projects it serves (owner,
//! 2026-08-29: "借助软件工程，可以把我们的任务管理的更好"). Four fixed columns —
//! a free-text status would fork the vocabulary per agent and the board would
//! stop being readable at a glance. The HUMAN writes issues on the board page;
//! agents read and update them through `tmm board`.

use super::*;

pub const BOARD_STATUSES: [&str; 4] = ["todo", "doing", "review", "done"];

pub(super) fn board_status_ok(status: Option<&str>) -> Result<(), String> {
    match status {
        Some(s) if !BOARD_STATUSES.contains(&s) => Err(format!(
            "status must be one of {} — got '{s}'",
            BOARD_STATUSES.join("|")
        )),
        _ => Ok(()),
    }
}

/// The chars kept when a titleless issue is identified by its body — a card
/// label / message head, not the content (the `…` says the rest lives on the
/// issue).
pub const ISSUE_REF_CHARS: usize = 40;

/// The chars a TITLE keeps where an issue is named (board #269, ruling 269-3): a real title is at most 267 B
/// (this host's board, 2026-12-11), so nothing seen today is cut; the cap makes one issue's ref fit a page of the
/// chat page's light list whatever its title. The `…` marker says the rest lives on the issue.
pub const ISSUE_TITLE_CHARS: usize = 1_000;

/// `text` whole when it has at most `max` chars; else its first `max` chars, trailing whitespace dropped, and `…`.
fn cut_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let cut: String = text.chars().take(max).collect();
    format!("{}…", cut.trim_end())
}

/// The stable display identity of an issue (board #31: titles are optional,
/// but nothing that SHOWS an issue may render an empty head): the trimmed
/// title when there is one, cut at ISSUE_TITLE_CHARS (#269); else the body, whitespace-squashed to one line
/// and cut on a char boundary (Unicode-safe) with a `…` marker; a legacy
/// all-empty issue falls back to `#id`. Every consumer — room lifecycle
/// lines, review/change/note notices, the CLI's list/show — speaks THIS
/// fallback, so the same issue never wears two names.
pub fn issue_ref(title: &str, body: &str, id: i64) -> String {
    let t = title.trim();
    if !t.is_empty() {
        return cut_chars(t, ISSUE_TITLE_CHARS);
    }
    let squashed = body.split_whitespace().collect::<Vec<_>>().join(" ");
    if squashed.is_empty() {
        return format!("#{id}");
    }
    cut_chars(&squashed, ISSUE_REF_CHARS)
}

pub fn board_list(session: &str) -> Result<Value, String> {
    with_store(|store| Ok(json!({ "issues": store.issues_list(session)?, "statuses": BOARD_STATUSES })))
}

/// The most bytes a page's RESULT holds, the light list's and a thread's (board #269, rulings 269-3, 269-4): #265's figure for what may
/// stand ahead of a small answer at the lowest supported rate is 128,000 B on the wire (5 s at 25 KiB/s, ruling
/// 265-4); the JSON-RPC envelope around a result (`{"jsonrpc":"2.0","id":…,"result":…}`) and the sealed roads'
/// overhead (deflate's few bytes a block where it does not help, AES-GCM's nonce and tag, Noise's frames) take
/// far less than the 1,000 B left. One issue always fits: its ref is at most ISSUE_TITLE_CHARS + 1 chars, at most
/// 6 B each as JSON escapes them, about 6 KB.
pub const PAGE_BYTES: usize = 127_000;

/// `hub_board_list`'s answer (board #269): with `view: "refs"` a page of the chat page's light list; without it
/// today's full board, given to `labelled` (the RPC's one way to add the project's labels, hub_rpc.rs).
pub fn board_list_answer(session: &str, p: &Value, labelled: impl FnOnce(Value) -> Value) -> Result<Value, String> {
    match board_view(p)? {
        Some(after) => board_refs(session, after),
        None => board_list(session).map(labelled),
    }
}

/// What `hub_board_list` is asked for (board #269): `None` for today's full answer (the Board page, `tmm board`),
/// `Some(after)` for the chat page's light list, the page of issues numbered above `after`. Validated here, once.
fn board_view(p: &Value) -> Result<Option<i64>, String> {
    let after = p.get("after").filter(|a| !a.is_null());
    match p.get("view").filter(|v| !v.is_null()) {
        None if after.is_some() => Err("after is a cursor of view 'refs'".into()),
        None => Ok(None),
        Some(v) if v == "refs" => match after {
            None => Ok(Some(0)),
            Some(a) => a.as_i64().filter(|n| *n >= 0).map(Some).ok_or_else(|| format!("after must be an issue number — got {a}")),
        },
        Some(v) => Err(format!("view must be 'refs' — got {v}")),
    }
}

/// One page of the chat page's light list (board #269): `{issues: [{id, ref, status}], next?}` in number order,
/// issues added while the encoded result stays within PAGE_BYTES, at least one a page; `next` is the page's
/// last number when more follow, absent at the end. The ref is `issue_ref`, the one definition.
fn board_refs(session: &str, after: i64) -> Result<Value, String> {
    with_store(|store| store.issue_heads(session, after, refs_page))
}

fn refs_page(heads: &mut dyn Iterator<Item = (i64, String, String, String)>) -> Value {
    // `{"issues":[` … `],"next":<an i64, 20 chars at most>}`: the frame of the page, counted before any issue.
    let mut used = r#"{"issues":["#.len() + r#"],"next":}"#.len() + 20;
    let mut issues: Vec<Value> = Vec::new();
    let mut more = false;
    for (id, title, body, status) in heads {
        let entry = json!({ "id": id, "ref": issue_ref(&title, &body, id), "status": status });
        let n = entry.to_string().len() + usize::from(!issues.is_empty());
        if !issues.is_empty() && used + n > PAGE_BYTES {
            more = true;
            break;
        }
        used += n;
        issues.push(entry);
    }
    let next = issues.last().filter(|_| more).map(|last| last["id"].clone());
    let mut page = json!({ "issues": issues });
    if let Some(next) = next {
        page["next"] = next;
    }
    page
}

/// The board half of the dashboard read (board #108), one store section:
/// the oldest last change in doing, the issues done since `since`, and the
/// issue each assignee holds in doing.
#[allow(clippy::type_complexity)]
pub fn dashboard_board(session: &str, since: i64) -> Result<(Option<(i64, String, String, i64)>, Vec<(i64, String, String, i64)>, Vec<(String, i64, String, Option<i64>)>), String> {
    with_store(|store| Ok((store.issue_oldest_change(session, "doing")?, store.issues_done_since(session, since)?, store.issues_held(session)?)))
}

/// Issue counts for EVERY board in one read (board #39): the Board sidebar
/// wants to show per-project column counts and hide projects with an empty
/// board, and asking `board_list` per project is an N+1 over the wire. Shape:
/// `{ "<session>": { todo, doing, review, done, total } }` — the four statuses
/// are zero-filled SERVER-side so the client never guesses the vocabulary,
/// `total` is explicit so "is this board empty" is one field, and a project
/// with NO issues is ABSENT (absence = hide, matching the issue's "如果该项目
/// 完全为空 则直接不显示" — an all-zeros row would make the client re-derive
/// emptiness the total already answers).
pub fn board_counts() -> Result<Value, String> {
    with_store(|store| {
        let mut per = serde_json::Map::new();
        for (session, status, n) in store.issue_counts()? {
            let row = per.entry(session).or_insert_with(|| {
                let mut zero = serde_json::Map::new();
                for s in BOARD_STATUSES {
                    zero.insert(s.to_string(), json!(0));
                }
                zero.insert("total".to_string(), json!(0));
                Value::Object(zero)
            });
            let obj = row.as_object_mut().expect("rows are built as objects above");
            // Only the fixed vocabulary gets a named key (writes validate
            // against BOARD_STATUSES, so anything else is a foreign row in
            // the db) — but total counts every issue the board really has.
            if BOARD_STATUSES.contains(&status.as_str()) {
                obj.insert(status, json!(n));
            }
            let t = obj.get("total").and_then(|v| v.as_i64()).unwrap_or(0);
            obj.insert("total".to_string(), json!(t + n));
        }
        Ok(json!({ "counts": per }))
    })
}

pub fn board_get(session: &str, id: i64) -> Result<Value, String> {
    with_store(|store| {
        store
            .issue_get(session, id)?
            .ok_or_else(|| format!("no issue #{id} on this board"))
    })
}

/// `hub_board_get`'s answer (board #269 row 2, ruling 269-4): without a view today's whole issue, given to `labelled`
/// (the RPC's one way to add the project's labels); with `view: "page"` the same head and only its NEWEST notes, and
/// with `before` (a note number) only the notes below it, each page within PAGE_BYTES (`thread_page`).
pub fn board_get_answer(session: &str, p: &Value, labelled: impl FnOnce(Value) -> Value) -> Result<Value, String> {
    let id = p.get("id").and_then(|v| v.as_i64()).ok_or("id required")?;
    let page = thread_view(p)?;
    let issue = board_get(session, id)?;
    Ok(match page {
        None => labelled(issue),
        Some(None) => thread_page(labelled(issue), None),
        Some(Some(before)) => thread_page(issue, Some(before)),
    })
}

/// What `hub_board_get` is asked for (board #269 row 2): `None` for the whole issue (an older app, `tmm`),
/// `Some(None)` for the newest page, `Some(Some(n))` for the notes below note `n`. Validated here, once.
fn thread_view(p: &Value) -> Result<Option<Option<i64>>, String> {
    let before = p.get("before").filter(|b| !b.is_null());
    match p.get("view").filter(|v| !v.is_null()) {
        None if before.is_some() => Err("before is a cursor of view 'page'".into()),
        None => Ok(None),
        Some(v) if v == "page" => match before {
            None => Ok(Some(None)),
            Some(b) => b.as_i64().filter(|n| *n >= 1).map(|n| Some(Some(n))).ok_or_else(|| format!("before must be a note number — got {b}")),
        },
        Some(v) => Err(format!("view must be 'page' — got {v}")),
    }
}

/// One page of a thread (board #269 row 2): `issue`'s notes (all of them, ascending by `n`) cut to the newest ones
/// below `before` (all when `None`), added newest first while the ENCODED result stays within PAGE_BYTES, and at least
/// one when any is there. With `before` the answer is `{notes}` alone; without it, the head with those notes. A note,
/// or the head and one note, larger than PAGE_BYTES is still sent whole: the row's named limit (board.md § A
/// thread is read in pages).
fn thread_page(mut issue: Value, before: Option<i64>) -> Value {
    let notes = match issue.get_mut("notes").map(Value::take) {
        Some(Value::Array(notes)) => notes,
        _ => Vec::new(),
    };
    let below: Vec<Value> = notes.into_iter().filter(|n| before.map_or(true, |b| n["n"].as_i64().is_some_and(|k| k < b))).collect();
    let mut page = if before.is_some() { json!({ "notes": [] }) } else { issue };
    page["notes"] = json!([]);
    // The page's frame with an empty thread, then each note's own encoding and its comma.
    let mut used = page.to_string().len();
    let mut start = below.len();
    while start > 0 {
        let n = below[start - 1].to_string().len() + usize::from(start < below.len());
        if start < below.len() && used + n > PAGE_BYTES {
            break;
        }
        used += n;
        start -= 1;
    }
    page["notes"] = Value::Array(below.into_iter().skip(start).collect());
    page
}

#[allow(clippy::too_many_arguments)]
pub fn board_save(
    session: &str,
    id: Option<i64>,
    title: Option<&str>,
    body: Option<&str>,
    status: Option<&str>,
    assignee: Option<&str>,
    who: &str,
) -> Result<i64, String> {
    board_save_at(session, id, title, body, status, assignee, who).map(|(id, _)| id)
}

/// `board_save`, answering also the `updated_at` this save wrote (board #148: a client orders the
/// base it keeps by the server's time, so a late answer of an older save moves nothing).
#[allow(clippy::too_many_arguments)]
pub fn board_save_at(
    session: &str,
    id: Option<i64>,
    title: Option<&str>,
    body: Option<&str>,
    status: Option<&str>,
    assignee: Option<&str>,
    who: &str,
) -> Result<(i64, i64), String> {
    board_status_ok(status)?;
    let now = chrono::Utc::now().timestamp();
    with_store(|store| store.issue_save(session, id, title, body, status, assignee, who, now)).map(|id| (id, now))
}

pub fn board_note(session: &str, id: i64, author: &str, body: &str) -> Result<i64, String> {
    board_note_as(session, id, author, body, false)
}

/// Board #44: a note, or one DECLARED as the issue's current agreement.
/// Answers the note's number `n` (board #42).
pub fn board_note_as(session: &str, id: i64, author: &str, body: &str, agreement: bool) -> Result<i64, String> {
    let now = chrono::Utc::now().timestamp();
    with_store(|store| store.issue_note_as(session, id, author, body, now, agreement))
}

/// Board #43 P1-R1: file a NEW issue with its initial blockers in one
/// transaction: the issue and every edge, or nothing.
#[allow(clippy::too_many_arguments)]
pub fn board_create_blocked(
    session: &str,
    title: Option<&str>,
    body: Option<&str>,
    status: Option<&str>,
    assignee: Option<&str>,
    who: &str,
    blocked_by: &[i64],
) -> Result<i64, String> {
    board_status_ok(status)?;
    let now = chrono::Utc::now().timestamp();
    with_store(|store| store.issue_create_blocked(session, title, body, status, assignee, who, now, blocked_by))
}

/// Board #43: add and remove blocking edges of issue `id`; answers the
/// edges that really changed (added, removed).
pub fn board_block(session: &str, id: i64, add: &[i64], remove: &[i64]) -> Result<(Vec<i64>, Vec<i64>), String> {
    with_store(|store| store.issue_blocks_set(session, id, add, remove))
}

/// Board #120: issue the hand-off of issue `id` to `name` (`Store::issue_handoff_issue`): the
/// brief composed from the live row, stored as a `kind` row of `room`, and the fact recorded,
/// in one store call. The stored row, for the caller to publish and deliver OUTSIDE the lock.
///
/// Board #267: `lines` holds its recipient's line in the same transaction.
pub fn board_handoff_issue(
    at: &super::store::board::HandoffTarget<'_>,
    compose: impl FnOnce(&Value, Option<i64>) -> String,
    lines: impl FnOnce(&super::store::Store, &super::store::HubMsg) -> Vec<super::store::post_requests::HeldLine>,
) -> Result<Option<super::store::HubMsg>, String> {
    let to = serde_json::to_string(&[at.name]).unwrap_or_else(|_| "[]".into());
    with_store(|store| store.issue_handoff_issue(at, &to, super::rooms::now_ms(), compose, lines))
}

pub fn board_delete(session: &str, id: i64) -> Result<bool, String> {
    with_store(|store| store.issue_delete(session, id))
}

#[cfg(test)]
mod tests {
    use super::super::tests::use_test_store;
    use super::*;

    #[test]
    fn issue_ref_speaks_one_fallback_language() {
        // A real title wins, trimmed.
        assert_eq!(issue_ref("  Fix login  ", "whatever", 7), "Fix login");
        // No title → the body, squashed to one line.
        assert_eq!(issue_ref("", "the flow\n  breaks   at step 2", 7), "the flow breaks at step 2");
        // Long bodies cut on a CHAR boundary with the … marker (Unicode-safe:
        // 40 chars of CJK is 40 chars, not a split codepoint panic).
        let long = "标题可以为空".repeat(10);
        let r = issue_ref(" ", &long, 7);
        assert_eq!(r.chars().count(), ISSUE_REF_CHARS + 1, "cut + one … char");
        assert!(r.ends_with('…'));
        assert!(r.starts_with("标题可以为空"));
        // Exactly at the budget: no marker — the message is complete.
        let exact = "x".repeat(ISSUE_REF_CHARS);
        assert_eq!(issue_ref("", &exact, 7), exact);
        // Legacy all-empty → the id.
        assert_eq!(issue_ref("", "   ", 7), "#7");
    }

    /// Board #269 (ruling 269-2 (a), 269-3): the ONE table both twins run (issue-ref-cases.json; its TS row is in
    /// src/lib/hub/board.test.ts), so an issue wears one name whichever side names it.
    #[test]
    fn issue_ref_answers_the_shared_table_of_awkward_inputs() {
        let table: Value = serde_json::from_str(include_str!("issue-ref-cases.json")).unwrap();
        let text = |parts: &Value| -> String {
            parts.as_array().unwrap().iter().map(|p| match p {
                Value::String(s) => s.clone(),
                Value::Array(r) => r[0].as_str().unwrap().repeat(r[1].as_u64().unwrap() as usize),
                other => panic!("a part is a string or [string, n]: {other}"),
            }).collect()
        };
        let mut wrong = Vec::new();
        for c in table["cases"].as_array().unwrap() {
            let got = issue_ref(&text(&c["title"]), &text(&c["body"]), c["id"].as_i64().unwrap());
            let n = got.chars().count();
            let said = if n > 60 { format!("{n} chars ending {:?}", got.chars().skip(n - 3).collect::<String>()) } else { format!("{got:?}") };
            if got != text(&c["ref"]) { wrong.push(format!("{}: got {said}", c["name"].as_str().unwrap())); }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn board_counts_zero_fill_the_vocabulary_and_omit_empty_boards() {
        use_test_store();
        // Unique names: the store is process-wide and sequential tests leave
        // their own boards behind — this test asserts ITS sessions only.
        let sa = format!("counts-a-{}", uuid::Uuid::new_v4());
        let sb = format!("counts-b-{}", uuid::Uuid::new_v4());
        let se = format!("counts-empty-{}", uuid::Uuid::new_v4());
        let a1 = board_save(&sa, None, Some("one"), None, None, None, "human").unwrap();
        board_save(&sa, None, Some("two"), None, None, None, "human").unwrap();
        board_save(&sa, Some(a1), None, None, Some("review"), None, "human").unwrap();
        let b1 = board_save(&sb, None, Some("three"), None, None, None, "human").unwrap();
        board_save(&sb, Some(b1), None, None, Some("done"), None, "human").unwrap();

        let v = board_counts().unwrap();
        let counts = v["counts"].as_object().unwrap();
        // Cross-session: each board counts its own, in one RPC-shaped read.
        assert_eq!(counts[&sa]["todo"], 1);
        assert_eq!(counts[&sa]["review"], 1);
        assert_eq!(counts[&sb]["done"], 1);
        // All four statuses are PRESENT on every returned row (server-side
        // zero fill) and total is explicit — the client never sums or guesses.
        for s in BOARD_STATUSES {
            assert!(counts[&sa][s].is_i64(), "{s} zero-filled on a");
            assert!(counts[&sb][s].is_i64(), "{s} zero-filled on b");
        }
        assert_eq!(counts[&sa]["doing"], 0);
        assert_eq!(counts[&sa]["done"], 0);
        assert_eq!(counts[&sa]["total"], 2);
        assert_eq!(counts[&sb]["total"], 1);
        // A project whose board is EMPTY is absent — the issue's own
        // semantics ("完全为空 则直接不显示"), not an all-zeros row.
        assert!(!counts.contains_key(&se), "empty board ⇒ no key");
        // And deleting the last issue removes the row again: absence tracks
        // the LIVE state, not creation history.
        let only = board_save(&se, None, Some("transient"), None, None, None, "human").unwrap();
        assert_eq!(board_counts().unwrap()["counts"][&se]["total"], 1);
        board_delete(&se, only).unwrap();
        assert!(!board_counts().unwrap()["counts"].as_object().unwrap().contains_key(&se));
    }
}
