//! Board #285, step B (1), ruling 285-9 with its precisions (notes 187, 188): long-echo's store query and its store
//! readers run against the PRODUCT'S store, the one file the product writes. The hook's road
//! (`agent_notifications` -> `telemetry::record_prompt_outcome`) writes through the process-wide handle, opened once by
//! `Store::open` (the server's migrations, WAL mode) on `TMM_STATE_DB`, which `use_test_store` points at a FILE named
//! state.db; that handle is never closed, so it is open while every node reader of the tool runs, as the gateway's is
//! in the rig. Every row is written by a product function: the prompt rows by `record_prompt_outcome` (so their `via`
//! and stored text are READ back, measured), the owed line by `record_delivery`, the unconfirmed warn by the product's
//! own sweep (`sweep_deliveries`, after the turn ends and the row is backdated as delivery.rs's tests do), the
//! undelivered warn by `record_undelivered` with the door's own refusal sentence (`tmux::WriteFailed::TooLong`'s text;
//! its two figures are the row's: the product's constant is in a private module). Then the comparator's verdict mode (its exact query, the heredoc of
//! `docker/live/long-echo-lib.sh`) and every store reader of the tool, cut out of that file, run against the file, and
//! the row asserts the TOOL'S OWN lines. node is a need: without it the row fails by name. No server, no tmux.
use crate::projects::telemetry::{
    backdate_deliveries_for_test, forget_process_state, record_delivery, record_interrupt, record_notification, record_notification_at, record_prompt_outcome, record_provider_failure, record_undelivered,
    sweep_deliveries,
};

fn lib() -> String {
    std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docker/live/long-echo-lib.sh")).expect("long-echo-lib.sh")
}

/// One function of the shell file as it stands: a one-line definition, or its lines up to its closing brace.
fn function(block: &str, name: &str) -> String {
    let head = format!("  {name}() {{");
    if let Some(one) = block.lines().find(|l| l.starts_with(&head) && l.trim_end().ends_with('}')) {
        return one.to_string();
    }
    let start = block.find(&format!("{head}\n")).unwrap_or_else(|| panic!("{name}()"));
    let end = start + block[start..].find("\n  }\n").unwrap_or_else(|| panic!("{name}'s end")) + "\n  }\n".len();
    block[start..end].to_string()
}

/// A child of the row, asked three things in this order (ruling 285-10): can it be started (a runner without the
/// program fails here by name, never skips), how did it end (anything but success fails the row with the program's
/// name, its exit and its stderr, before a byte of its output is read as evidence), what did it print (its stdout, and
/// its stderr to say beside a failed assertion). Every child this row starts is expected to END WITH SUCCESS; where
/// the tool answers a failed read with a word, the word is on stdout and the exit is still zero (said at the call).
fn run(program: &str, mut cmd: std::process::Command) -> (String, String) {
    let out = cmd.output().unwrap_or_else(|e| panic!("this row needs {program} on PATH (the tool's readers are node programs run by bash): {e}"));
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "{program} did not end with success ({}): {err}", out.status);
    (String::from_utf8(out.stdout).unwrap(), err)
}

#[test]
fn long_echos_query_and_store_readers_read_the_rows_the_product_wrote_in_its_own_open_store() {
    crate::projects::tests::use_test_store();
    // The durable log is written in a test only on a thread that opts in (telemetry's PERSIST_IN_TEST, as the
    // delivery rows do); the guard turns it off again however the row ends.
    struct Persisting;
    impl Drop for Persisting {
        fn drop(&mut self) {
            crate::projects::telemetry::PERSIST_IN_TEST.with(|p| p.set(false));
        }
    }
    crate::projects::telemetry::PERSIST_IN_TEST.with(|p| p.set(true));
    let _persisting = Persisting;
    let db = std::path::PathBuf::from(std::env::var_os("TMM_STATE_DB").expect("the test store's path"));
    assert_eq!(db.file_name().and_then(|n| n.to_str()), Some("state.db"), "the tool's readers open \"$cfg/state.db\"");
    let cfg = db.parent().unwrap().to_path_buf();
    let session = format!("le285-{}", uuid::Uuid::new_v4());
    // The window names are this row's own: the query and the readers select by window name only.
    let tag = uuid::Uuid::new_v4().simple().to_string();
    let (win, other, owed) = (format!("lecodex{}", &tag[..8]), format!("leother{}", &tag[8..16]), format!("leowed{}", &tag[16..24]));
    let marker = "LE279-codex-1500-one-t02";
    let line = format!("@{win} {marker} reply with the single word ok");
    let prompt = format!("[tmm chat 2026-12-12 23:30] human: {line}");
    // Two prompts no row of the product holds, as a tool types them: 1,500 characters with the full-width at sign
    // (its stored text is cut at 1,024 and an ellipsis), and exactly 1,024 (stored whole).
    let long = format!("a line typed by a tool \u{ff20}lecodex {}", "w ".repeat(734));
    let edge = format!("an edge line {}", "e".repeat(1011));
    assert_eq!((long.chars().count(), edge.chars().count()), (1500, 1024));
    let notice = "<task-notification>\n<status>completed</status>\n<summary>Background command \"ls\" completed (exit code 0)</summary>\n</task-notification>";
    let shown = "Background command \"ls\" completed (exit code 0)";

    let before = record_prompt_outcome(&session, &win, "before the point", None, None).row.expect("a row before the point");
    // After the point: the product's own line (typed, then its echo), the two tool lines, the CLI's own, another
    // window's prompt, an undelivered line; and in a third window a line left owed and reported unconfirmed.
    record_delivery(&session, &win, &prompt, "m-le285");
    assert!(record_prompt_outcome(&session, &win, &prompt, None, None).acked, "the echo settles the product's line");
    assert!(!record_prompt_outcome(&session, &win, &long, None, None).acked, "no row of the product holds a tool's line");
    assert!(!record_prompt_outcome(&session, &win, &edge, None, None).acked);
    record_prompt_outcome(&session, &win, notice, Some(shown), None);
    record_prompt_outcome(&session, &other, "another window", None, None);
    // Turn ends, by the product's own functions (ruling 285-11 (1), notes 214, 217, 218): in the prompts' window an ask
    // (not an end) and then a completed end, both AFTER its prompts; a window whose line is followed by a failed end,
    // one by an interrupted end; and one whose only end is OLDER than its line, with a completed end in ANOTHER window
    // after that line.
    let more = uuid::Uuid::new_v4().simple().to_string();
    let (failed, stopped, old) = (format!("lefail{}", &more[..8]), format!("lestop{}", &more[8..16]), format!("leold{}", &more[16..24]));
    record_notification(&session, &win, "permission_required");
    record_notification(&session, &win, "completed");
    record_prompt_outcome(&session, &failed, &format!("{marker} fails"), None, None);
    record_provider_failure(&session, &failed, "the provider refused the turn");
    record_prompt_outcome(&session, &stopped, &format!("{marker} stopped"), None, None);
    record_interrupt(&session, &stopped);
    record_notification(&session, &old, "completed");
    record_prompt_outcome(&session, &old, &format!("{marker} after its end"), None, None);
    record_notification(&session, &other, "completed");
    // A window whose line's turn completed and then ANOTHER prompt opened a turn again (the CLI's own, by count).
    let again = format!("leagain{}", &more[24..32]);
    record_prompt_outcome(&session, &again, &format!("{marker} then more"), None, None);
    record_notification(&session, &again, "completed");
    record_prompt_outcome(&session, &again, notice, Some(shown), None);
    // Ruling 285-12 (1): the window's NEWEST turn fact decides: a later prompt closed by a later end; two ends in a row.
    let last = uuid::Uuid::new_v4().simple().to_string();
    let (reclosed, twice) = (format!("lemore{}", &last[..8]), format!("letwice{}", &last[8..16]));
    record_prompt_outcome(&session, &reclosed, &format!("{marker} and again"), None, None);
    record_notification(&session, &reclosed, "completed");
    record_prompt_outcome(&session, &reclosed, "a later prompt", None, None);
    record_notification(&session, &reclosed, "completed");
    record_prompt_outcome(&session, &twice, &format!("{marker} twice ended"), None, None);
    record_provider_failure(&session, &twice, "the provider refused the turn");
    record_notification(&session, &twice, "completed");
    // The owed line's window: its one turn fact is an end 60 s ago (the sweep's clock starts at a turn's end, and a
    // window with no fact of its own is not reported); the line is typed and backdated 50 s, past the product's 45 s,
    // so the product's own sweep reports it.
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    record_notification_at(&session, &owed, "completed", secs - 60);
    record_delivery(&session, &owed, &format!("{marker} still owed"), "m-le285-owed");
    backdate_deliveries_for_test(&session, 50);
    sweep_deliveries(&session, &|_| Ok(None));
    // The door's own refusal sentence (its words); the two figures are this row's (ruling 285-9, note 192). Ruling
    // 285-17 (5): in a window of its own, after a point, for ANOTHER cell's marker (t03): the tool's facts read it by
    // that marker, and a refusal holding another cell's marker is not this cell's.
    let refwin = format!("lerefused{}", &last[16..24]);
    let refused_marker = "LE279-codex-16384-one-t03";
    let refused_since = record_prompt_outcome(&session, &refwin, "before the refusal", None, None).row.expect("a row before the refusal");
    let refused = crate::tmux::WriteFailed::TooLong { bytes: 16_400, limit: 16_364 }.text();
    record_undelivered(&session, &refwin, &format!("{refused_marker} refused"), &refused);

    // MEASURED, read from the FILE (the ring the feed reads holds no row ids): the via and the stored text of each
    // prompt row of the window, the session's warn rows, and the newest row id, by this row's own query.
    let mut read = std::process::Command::new("node");
    read.args(["--no-warnings", "-e", r#"const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});
const rows=d.prepare("SELECT via, text FROM activity WHERE win = ? AND kind = 'prompt' ORDER BY id").all(process.argv[2]).map((r)=>[r.via,r.text]);
const warns=d.prepare("SELECT text FROM activity WHERE session = ? AND kind = 'warn' ORDER BY id").all(process.argv[3]).map((r)=>r.text);
process.stdout.write(JSON.stringify({rows,warns,max:d.prepare("SELECT max(id) AS n FROM activity").get().n}));"#]).arg(&db).arg(&win).arg(&session);
    // The row's own query: it ends with zero, or run() fails the row.
    let (text, err) = run("node", read);
    let stored: serde_json::Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {err}"));
    let cut = format!("{}\u{2026}", long.chars().take(1024).collect::<String>());
    let want = [("local", "before the point"), ("app", prompt.as_str()), ("local", cut.as_str()), ("local", edge.as_str()), ("cli", shown)];
    assert_eq!(stored["rows"], serde_json::json!(want.map(|(v, t)| [v, t])), "the via and the stored text of each prompt row");
    let warns: Vec<&str> = stored["warns"].as_array().unwrap().iter().map(|w| w.as_str().unwrap()).collect();
    assert_eq!(warns.len(), 2, "one undelivered and one unconfirmed warn: {warns:?}");
    assert!(warns.iter().any(|w| w.starts_with("undelivered (too long to type as one line") && w.contains(refused_marker)) && warns.iter().any(|w| w.starts_with("unconfirmed") && w.contains(marker)), "{warns:?}");
    let max = stored["max"].as_i64().unwrap();

    // The verdict mode as the driver calls it, against the product's file, the product's handle open.
    let block = lib();
    let dir = crate::config::test_scratch("le285-store");
    let snap = dir.join("snap");
    std::fs::create_dir_all(&snap).unwrap();
    let js = &block[block.find("<<'JS'\n").unwrap() + "<<'JS'\n".len()..block.find("\nJS\n").unwrap()];
    let comparator = dir.join("long-echo.mjs");
    std::fs::write(&comparator, js).unwrap();
    let body = dir.join(format!("{marker}.line"));
    std::fs::write(&body, &line).unwrap();
    for (i, p) in [prompt.as_str(), long.as_str(), edge.as_str(), notice].iter().enumerate() {
        std::fs::write(snap.join(format!("{i}.json")), serde_json::json!({ "hook_event_name": "UserPromptSubmit", "prompt": p }).to_string()).unwrap();
    }
    let mut verdict = std::process::Command::new("node");
    verdict.arg(&comparator).arg("verdict").arg(&snap).arg(&body).args([marker, "02", "msg:m-le285"]).arg(&db).arg(&win).arg(before.to_string()).args(["codex", session.as_str()]);
    // The verdict mode ends with zero whatever its word, a 'not-measured' one included (its first bad-column control
    // is that word on stdout); a non-zero end is the comparator failing, and run() fails the row on it.
    let (said, err) = run("node", verdict);
    // Ruling 285-17 (4): the receipt is the message id the product wrote in the prompt row's refs.
    assert_eq!(said, "whole; prompts of another line 0; prompts without a word of the check 3; the bounded cross-check agrees: texts 3, the CLI's own by count 1; pending no; receipt yes; unconfirmed no; undelivered none; receipt read", "{err}");
    // Ruling 285-17 (5): the product's own refusal row, read by the tool with both of ITS figures; and the same window
    // asked for this cell's marker (t02): another cell's refusal is not this cell's, so no fact of the message at all.
    let empty = dir.join("empty-snap");
    std::fs::create_dir_all(&empty).unwrap();
    let refused_body = dir.join(format!("{refused_marker}.line"));
    std::fs::write(&refused_body, format!("{refused_marker} refused")).unwrap();
    for (m, t, f, want) in [
        (refused_marker, "03", &refused_body, "the tap holds no prompt; prompts of another line 0; prompts without a word of the check 0; the bounded cross-check agrees: texts 0, the CLI's own by count 0; pending no; receipt no; unconfirmed no; undelivered door refused 16400 16364; door refused: its command is 16400 bytes; the limit 16364"),
        (marker, "02", &body, "not-measured no pending row, no receipt, no report; pending no; receipt no; unconfirmed no; undelivered none"),
    ] {
        let mut ask = std::process::Command::new("node");
        ask.arg(&comparator).arg("verdict").arg(&empty).arg(f).args([m, t, "msg:m-le285-refused"]).arg(&db).arg(&refwin).arg(refused_since.to_string()).args(["codex", session.as_str()]);
        let (got, err) = run("node", ask);
        assert_eq!(got, want, "{err}");
    }

    // Every store reader of the tool, as the tool runs it: its status, and the point's count.
    // The comparator's own path in the container is /work/le/; here it is this row's scratch copy.
    let readers = ["num", "point", "outcome_of", "prompt_rows", "prompt_row", "turn_end_word", "turn_ended"]
        .map(|n| function(&block, n))
        .join("\n")
        .replace("/work/le/", &format!("{}/", dir.display()));
    let script = format!(
        "{readers}\nagain_store=0\nsession=$SESSION\nfor q in \"outcome_of $W $S m-le285 $M\" \"outcome_of $W $S m-other $M\" \"outcome_of $O $S m-le285-owed $M\" \"outcome_of $O $S m-le285 $M\" \"outcome_of $RW $RS m-x $RM\" \"outcome_of $RW $RS m-x $M\" \"prompt_row $W $S $M\" \"prompt_row $O $S $M\" \"turn_ended $W $S $M\" \"turn_ended $F $S $M\" \"turn_ended $I $S $M\" \"turn_ended $L $S $M\" \"turn_ended $A $S $M\" \"turn_ended $R $S $M\" \"turn_ended $T $S $M\" \"num point\"; do r=0; END=; LAST=; $q || r=$?; out=; for x in $q; do case $x in \"$W\") x=w ;; \"$O\") x=o ;; \"$RW\") x=rw ;; \"$RS\") x=rs ;; \"$RM\") x=rm ;; \"$F\") x=f ;; \"$I\") x=i ;; \"$L\") x=l ;; \"$A\") x=a ;; \"$R\") x=r ;; \"$T\") x=t ;; \"$S\") x=s ;; esac; out=\"$out $x\"; done; echo \"${{out# }} $r${{END:+ $END}}${{LAST:+ $LAST}}\"; done; echo \"point $NUM\""
    );
    let mut ask = std::process::Command::new("bash");
    ask.arg("-c").arg(script).env("cfg", &cfg).env("W", &win).env("O", &owed).env("F", &failed).env("I", &stopped).env("L", &old).env("A", &again).env("R", &reclosed).env("T", &twice).env("S", before.to_string()).env("M", marker).env("SESSION", &session).env("RW", &refwin).env("RS", refused_since.to_string()).env("RM", refused_marker);
    // Each reader's STATUS (0 the fact holds, 1 it does not, 2 the read failed) is its answer: the loop records it on
    // its own line and goes on, and the script ends on its last print, so it ends with zero; a non-zero end is the
    // script failing, and run() fails the row on it.
    let (statuses, err) = run("bash", ask);
    // (After the readers' statuses, which name the point's count.) Ruling 285-13 (1), ONE SNAPSHOT, on the product's store: a tool-typed line whose turn the product ends; the tool's
    // reader sees 'completed'; then the CLI's own prompt opens a turn again BEFORE the verdict. The verdict mode reads
    // the witness's rows and the newest turn fact in one read transaction: its witness counts the later prompt AND its
    // turn's word is 'not ended at the final read' (ruling 285-14: it claims no duration), never 'completed' beside it.
    let late_win = format!("lelate{}", &last[16..24]);
    let tool_marker = "LE279-codex-1500-one-t05";
    let tool_line = format!("{tool_marker} reply with the single word ok; the rest is numbered filler: t05n00001");
    let tool_since = record_prompt_outcome(&session, &late_win, "before the late point", None, None).row.expect("a row before the point");
    record_prompt_outcome(&session, &late_win, &tool_line, None, None);
    record_notification(&session, &late_win, "completed");
    let mut seen_end = std::process::Command::new("node");
    seen_end.arg(&comparator).arg("turn").arg(&db).arg(&session).arg(&late_win).arg(tool_since.to_string()).arg(tool_marker);
    assert_eq!(run("node", seen_end).0, "completed\n", "the reader sees the end before the later prompt");
    record_prompt_outcome(&session, &late_win, notice, Some(shown), None);
    let late_snap = dir.join("late-snap");
    std::fs::create_dir_all(&late_snap).unwrap();
    for (i, p) in [tool_line.as_str(), notice].iter().enumerate() {
        std::fs::write(late_snap.join(format!("{i}.json")), serde_json::json!({ "hook_event_name": "UserPromptSubmit", "prompt": p }).to_string()).unwrap();
    }
    let tool_body = dir.join(format!("{tool_marker}.tool"));
    std::fs::write(&tool_body, &tool_line).unwrap();
    let mut late = std::process::Command::new("node");
    late.arg(&comparator).arg("verdict").arg(&late_snap).arg(&tool_body).args([tool_marker, "05", "tool"]).arg(&db).arg(&late_win).arg(tool_since.to_string()).args(["codex", session.as_str()]);
    let (late_said, late_err) = run("node", late);
    assert_eq!(
        late_said,
        "whole; prompts of another line 0; prompts without a word of the check 1; the bounded cross-check agrees: texts 1, the CLI's own by count 1; its turn after the prompt: not ended at the final read",
        "{late_err}"
    );
    let _ = std::fs::remove_dir_all(&dir);
    // The shared test process: this row's rows are under its own session and window names, which no other row reads;
    // it deletes no row (none of another row's, and its own stay as the product wrote them) and forgets only its own
    // session's in-memory state.
    forget_process_state(&session);
    assert_eq!(
        statuses,
        format!(
            "outcome_of w s m-le285 {marker} 0 receipt\noutcome_of w s m-other {marker} 1 none\noutcome_of o s m-le285-owed {marker} 0 report\noutcome_of o s m-le285 {marker} 1 none\noutcome_of rw rs m-x rm 0 report\noutcome_of rw rs m-x {marker} 1 none\nprompt_row w s {marker} 0\nprompt_row o s {marker} 1\nturn_ended w s {marker} 0 completed\nturn_ended f s {marker} 0 failed\nturn_ended i s {marker} 0 interrupted\nturn_ended l s {marker} 1 not ended\nturn_ended a s {marker} 1 not ended\nturn_ended r s {marker} 0 completed\nturn_ended t s {marker} 0 completed\nnum point 0\npoint {max}\n"
        ),
        "{err}"
    );
}

/// Ruling 285-39 (A) as narrowed (note 716): what no row holds yet. The PRODUCT settling a whole line inside the pair
/// user_query is `delivery/tests/context_field_tests.rs`'s
/// `a_whole_line_settles_in_every_dress_and_a_part_still_names_its_sender`, not copied here. This row adds the TOOL's
/// verdict mode read over the product's store around such a late prompt: a stamped line owed and reported unconfirmed
/// by the product's own sweep (its row pending AND unconfirmed before the prompt, validator's note 715), then the whole
/// line inside the pair (a receipt, no pending row), and in a second window a proper PART of it inside the same pair
/// (settles nothing). It says what the product does with such a prompt, never what a CLI sent.
#[test]
fn the_tools_verdict_reads_the_receipt_after_a_wrapped_whole_line_and_a_pending_row_after_a_wrapped_part() {
    crate::projects::tests::use_test_store();
    struct Persisting;
    impl Drop for Persisting {
        fn drop(&mut self) {
            crate::projects::telemetry::PERSIST_IN_TEST.with(|p| p.set(false));
        }
    }
    crate::projects::telemetry::PERSIST_IN_TEST.with(|p| p.set(true));
    let _persisting = Persisting;
    let db = std::path::PathBuf::from(std::env::var_os("TMM_STATE_DB").expect("the test store's path"));
    let session = format!("le285w-{}", uuid::Uuid::new_v4());
    let tag = uuid::Uuid::new_v4().simple().to_string();
    let block = lib();
    let dir = crate::config::test_scratch("le285-wrapped");
    std::fs::create_dir_all(&dir).unwrap();
    let js = &block[block.find("<<'JS'\n").unwrap() + "<<'JS'\n".len()..block.find("\nJS\n").unwrap()];
    let comparator = dir.join("long-echo.mjs");
    std::fs::write(&comparator, js).unwrap();
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    // One window per case: a stamped line owed, then reported unconfirmed by the product's sweep; the verdict mode read
    // before the late prompt (an empty tap) and after it (the prompt the tap holds).
    let case = |win: &str, msg: &str, marker: &str, t: &str, wrapped: &dyn Fn(&str) -> String| -> (String, String) {
        let line = format!("@{win} {marker} reply with the single word ok");
        let prompt = format!("[tmm chat 2026-12-13 22:30] human: {line}");
        // The point is a row of ANOTHER window (ids are the store's one sequence): a prompt in this window would open a
        // turn after its end, and the product's sweep reports nothing during a turn.
        let since = record_prompt_outcome(&session, &format!("{win}-point"), "before the point", None, None).row.expect("a row before the point");
        record_notification_at(&session, win, "completed", secs - 60);
        record_delivery(&session, win, &prompt, msg);
        backdate_deliveries_for_test(&session, 50);
        sweep_deliveries(&session, &|_| Ok(None));
        let body = dir.join(format!("{marker}.line"));
        std::fs::write(&body, &line).unwrap();
        let ask = |snap: &std::path::Path| {
            let mut v = std::process::Command::new("node");
            v.arg(&comparator).arg("verdict").arg(snap).arg(&body).args([marker, t, &format!("msg:{msg}")]).arg(&db).arg(win).arg(since.to_string()).args(["codex", session.as_str()]);
            run("node", v)
        };
        let empty = dir.join(format!("{t}-empty"));
        std::fs::create_dir_all(&empty).unwrap();
        let (before, e1) = ask(&empty);
        let late = wrapped(&prompt);
        record_prompt_outcome(&session, win, &late, None, None);
        let snap = dir.join(format!("{t}-snap"));
        std::fs::create_dir_all(&snap).unwrap();
        std::fs::write(snap.join("0.json"), serde_json::json!({ "hook_event_name": "UserPromptSubmit", "prompt": late }).to_string()).unwrap();
        let (after, e2) = ask(&snap);
        (before, format!("{after}\n{e1}{e2}"))
    };
    let pair = |p: &str| format!("<user_query>\n{p}\n</user_query>");
    let owed = "the tap holds no prompt; prompts of another line 0; prompts without a word of the check 0; the bounded cross-check agrees: texts 0, the CLI's own by count 0; pending yes; receipt no; unconfirmed yes; undelivered none; reported unconfirmed, its row still pending";
    // The whole line: before the prompt pending and unconfirmed; after it the receipt, no pending row. The judge's
    // figures by hand: the pair's opening tag is 12 characters and the stamp '[tmm chat 2026-12-13 22:30] human:' 30
    // without its blanks, so 42 before the line; the closing tag 13 after it.
    let (whole_win, part_win) = (format!("lewhole{}", &tag[..8]), format!("lepart{}", &tag[8..16]));
    let (before, after) = case(&whole_win, "m-le285-whole", "LE279-omp-16384-many-t07", "07", &|p| pair(p));
    assert_eq!(before, owed, "the row pending and reported unconfirmed before the late prompt");
    let (after, err) = after.split_once('\n').unwrap();
    assert_eq!(after, "other wrapped before 42 after 13; prompts of another line 0; prompts without a word of the check 0; the bounded cross-check agrees: texts 1, the CLI's own by count 0; pending no; receipt yes; unconfirmed yes; undelivered none; receipt read; reported unconfirmed beside it (a late echo)", "{err}");
    // A proper part (the line less its last six characters) inside the same pair: nothing settles, the row still
    // pending. Mutant: a matcher that accepts a part of the line.
    let (before, after) = case(&part_win, "m-le285-part", "LE279-omp-16384-many-t08", "08", &|p| pair(&p[..p.len() - 6]));
    assert_eq!(before, owed);
    let (after, err) = after.split_once('\n').unwrap();
    assert_eq!(after, "other no-stamp; prompts of another line 0; prompts without a word of the check 0; the bounded cross-check agrees: texts 1, the CLI's own by count 0; pending yes; receipt no; unconfirmed yes; undelivered none; reported unconfirmed, its row still pending", "{err}");
    let _ = std::fs::remove_dir_all(&dir);
    forget_process_state(&session);
}
