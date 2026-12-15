//! Board #265: the bound on any one outbound frame (frame_bound.rs) and the pieced read that keeps a file's bytes
//! under it (`fs_download_range`).
use super::frame_bound::{over, FRAME_BOUND};
use super::rpc::{handle_request, Response};
use super::test_util::req;
use serde_json::json;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Bytes no compressor shortens (an xorshift stream): a picture's or a PDF's, as far as deflate is concerned.
fn noise(n: usize) -> Vec<u8> {
    let mut x: u64 = 0x9e37_79b9_7f4a_7c15;
    (0..n).map(|_| { x ^= x << 13; x ^= x >> 7; x ^= x << 17; (x >> 24) as u8 }).collect()
}
fn call(method: &str, params: serde_json::Value) -> Response {
    handle_request(&req(method, params), &crate::server::keys::test_doors())
}

#[test]
fn a_full_piece_of_incompressible_bytes_is_one_frame_within_the_bound_on_every_road() {
    let dir = crate::config::test_scratch("frame-bound-piece");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("photo.bin");
    std::fs::write(&path, noise(3 * crate::fs::PIECE_MAX as usize)).unwrap();
    let r = call("fs_download_range", json!({ "path": path.to_string_lossy(), "offset": crate::fs::PIECE_MAX, "length": crate::fs::PIECE_MAX }));
    // The answer exactly as the gateway hands it to the socket's writer (connection.rs).
    let plain = serde_json::to_string(&r).unwrap();
    assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
    assert!(plain.len() <= FRAME_BOUND, "the plain road's frame is {} B, over {FRAME_BOUND}", plain.len());
    assert!(plain.len() > 128_000, "a full piece: {} B", plain.len());
    // The sealed roads: the wire payload (deflate where it helps), then the token road's AES-GCM and the device
    // road's Noise frames.
    let payload = super::wire::encode_wire_payload(&plain);
    let aes = super::wire::SendHalf::aes(&[7u8; 32]).encrypt(&payload);
    let (mut noise_tx, _) = super::noise_tests::halves();
    let sealed = noise_tx.encrypt(&payload);
    for (road, n) in [("token road (AES-GCM)", aes.len()), ("device road (Noise)", sealed.len())] {
        assert!(n <= FRAME_BOUND, "the {road} frame is {n} B, over {FRAME_BOUND}");
    }
    eprintln!("[frame-bound] a full piece: plain {} B, aes {} B, noise {} B", plain.len(), aes.len(), sealed.len());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_pieced_read_reassembles_the_file_and_refuses_a_change_a_long_piece_and_a_bad_offset_by_name() {
    use base64::Engine;
    let dir = crate::config::test_scratch("frame-bound-pieces");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("doc.pdf");
    let bytes = noise(2 * crate::fs::PIECE_MAX as usize + 1234);
    std::fs::write(&path, &bytes).unwrap();
    let p = path.to_string_lossy().to_string();
    let (mut got, mut offset, mut revision) = (Vec::new(), 0u64, None::<String>);
    loop {
        let r = call("fs_download_range", json!({ "path": p, "offset": offset, "length": crate::fs::PIECE_MAX, "revision": revision }));
        let v = r.result.unwrap_or_else(|| panic!("{:?}", r.error.map(|e| e.message)));
        assert_eq!(v["name"], "doc.pdf");
        assert_eq!(v["size"].as_u64(), Some(bytes.len() as u64));
        let first = v["revision"].as_str().unwrap().to_string();
        if let Some(r) = &revision { assert_eq!(&first, r, "one version across the pieces"); }
        revision = Some(first);
        let piece = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
        offset += piece.len() as u64;
        got.extend(piece);
        if offset >= bytes.len() as u64 { break; }
    }
    assert_eq!(got, bytes, "three pieces, the file whole");
    // The door's ETag and the piece's revision are ONE version (fs::version_tag): a hash, 32 hex digits.
    assert!(revision.as_deref().unwrap().len() == 32 && revision.as_deref().unwrap().bytes().all(|b| b.is_ascii_hexdigit()));
    // A file that changed between pieces is refused by name, never stitched.
    std::fs::write(&path, noise(100)).unwrap();
    let r = call("fs_download_range", json!({ "path": p, "offset": 0, "length": 10, "revision": revision }));
    assert_eq!(r.error.map(|e| e.message).as_deref(), Some("the file changed while it was read"));
    // Longer than a piece, empty, past the end, a revision of another type: each refused by name.
    let r = call("fs_download_range", json!({ "path": p, "offset": 0, "length": crate::fs::PIECE_MAX + 1 }));
    assert!(r.error.unwrap().message.contains("a piece is at most 96000 bytes"));
    let r = call("fs_download_range", json!({ "path": p, "offset": 0, "length": 0 }));
    assert!(r.error.unwrap().message.contains("a piece is 1 to 96000 bytes"));
    let r = call("fs_download_range", json!({ "path": p, "offset": 101, "length": 10 }));
    assert!(r.error.unwrap().message.contains("past the file's end"));
    let r = call("fs_download_range", json!({ "path": p, "offset": 0, "length": 10, "revision": 7 }));
    assert!(r.error.unwrap().message.starts_with("revision:"));
    // Over the ceiling the whole-file read had (50 MB): refused by name at the first piece, nothing read.
    let big = std::fs::File::create(dir.join("huge.bin")).unwrap();
    big.set_len(50 * 1024 * 1024 + 1).unwrap();
    let r = call("fs_download_range", json!({ "path": dir.join("huge.bin").to_string_lossy(), "offset": 0, "length": 10 }));
    assert_eq!(r.error.map(|e| e.message).as_deref(), Some("File too large: 52428801 bytes (max 52428800)"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Ruling 265-3 (1), validator's note 30 measured: a same-size replacement that keeps the mtime was accepted under
/// the old revision (size + mtime) and stitched. Each of these is refused by name at the next piece.
#[test]
fn a_replacement_that_keeps_size_and_mtime_is_still_a_new_version() {
    let dir = crate::config::test_scratch("frame-bound-revision");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("doc.pdf");
    let p = path.to_string_lossy().to_string();
    let first = |p: &str| { let r = call("fs_download_range", json!({ "path": p, "offset": 0, "length": 10 })); r.result.unwrap_or_else(|| panic!("{:?}", r.error.map(|e| e.message)))["revision"].as_str().unwrap().to_string() };
    let next = |p: &str, rev: &str| call("fs_download_range", json!({ "path": p, "offset": 10, "length": 10, "revision": rev })).error.map(|e| e.message);
    let mtime = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
    let write_kept = |path: &std::path::Path, bytes: &[u8]| { std::fs::write(path, bytes).unwrap(); std::fs::File::options().write(true).open(path).unwrap().set_modified(mtime).unwrap(); };
    // 1. Replaced by a rename (copy and install tools): a new inode, the same size and mtime.
    write_kept(&path, &[1u8; 4096]);
    let rev = first(&p);
    assert_eq!(next(&p, &rev), None, "the same file: the next piece is served");
    let tmp = dir.join("doc.pdf.tmp");
    write_kept(&tmp, &[2u8; 4096]);
    std::fs::rename(&tmp, &path).unwrap();
    assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), mtime, "the replacement kept the mtime");
    assert_eq!(next(&p, &rev).as_deref(), Some("the file changed while it was read"), "replaced by rename");
    // 2. Rewritten in place, the mtime put back: the same inode, size and mtime; the ctime moved. The filesystem's
    // clock is coarse (a kernel tick): wait for the FACT that a new ctime would differ, not for a time.
    let rev = first(&p);
    use std::os::unix::fs::MetadataExt;
    let ct = |m: &std::fs::Metadata| (m.ctime(), m.ctime_nsec());
    let before = ct(&std::fs::metadata(&path).unwrap());
    let probe = dir.join("probe");
    while { std::fs::write(&probe, b"t").unwrap(); ct(&std::fs::metadata(&probe).unwrap()) == before } {}
    write_kept(&path, &[3u8; 4096]);
    assert_eq!(next(&p, &rev).as_deref(), Some("the file changed while it was read"), "rewritten in place");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_answer_over_the_bound_is_logged_with_its_method_size_and_peer_kind_only_once_a_minute() {
    let mut last = HashMap::new();
    let t0 = Instant::now();
    assert_eq!(over("fs_download", "forwarded", FRAME_BOUND, t0, &mut last), None, "at the bound: nothing");
    let line = over("fs_download", "forwarded", FRAME_BOUND + 1, t0, &mut last).expect("over: a line");
    assert_eq!(line, format!("⚠ outbound frame over the bound: fs_download {} B (bound {FRAME_BOUND} B) to a forwarded peer", FRAME_BOUND + 1));
    assert_eq!(over("fs_download", "forwarded", 5 << 20, t0 + Duration::from_secs(30), &mut last), None, "quiet for a minute");
    assert!(over("capture_pane", "forwarded", 5 << 20, t0 + Duration::from_secs(30), &mut last).is_some(), "per method");
    // Board #269 row 2: per method AND kind, so a local read does not hide a remote one within the minute.
    assert!(over("fs_download", "local", 5 << 20, t0 + Duration::from_secs(30), &mut last).is_some_and(|l| l.ends_with("to a local peer")), "per kind");
    assert!(over("fs_download", "forwarded", 5 << 20, t0 + Duration::from_secs(61), &mut last).is_some(), "and again after it");
}

// ── The classified methods (ruling 265-1 (4)) ───────────────────────────────────────────────────────────
//
// Every RPC method the gateway dispatches is in exactly ONE of these lists. A method added to a dispatcher and not
// listed fails `every_rpc_method_is_classified_by_whether_its_answer_can_pass_the_bound`, so a new large answer is a
// diff someone reads. The row cannot know that a listed cap is true: `frame_bound::note` logs the answers that pass
// the bound in real use, with their method and byte count.

/// Answers that CAN pass the 1 MiB bound: (method, its cap or why it is allowed). Counted from the source on main
/// 8e76600e (#265 note 6); sizes measured in #265's size rows where it says so.
const OVER: &[(&str, &str)] = &[
    ("fs_download", "a whole file as base64, the file at most 50 MB (MAX_READ_SIZE), about 66.7 MB; kept for apps older than #265, which call it; this app has no caller (files/file-bytes.source.test.ts)"),
    ("capture_pane", "the pane's scrollback (tmux.rs SCROLLBACK, 500 lines by default) with its escapes; no byte cap"),
    ("git", "git's stdout whole (diff, show, log); no cap"),
    ("fs_convert", "a pptx as html; no cap"),
    ("fs_read", "a text file of at most 512 KiB (MAX_PREVIEW_SIZE), which JSON escaping can grow past 1 MiB"),
    ("fs_list", "every entry of a directory; no count cap"),
    ("skills_read", "a skill's file whole; no cap"),
    ("skills_file", "a skill's file whole; no cap"),
    ("hub_board_list", "its full form: every issue of a project with its body, no cap (the Board page, tmm); its view 'refs' (#269, the chat page) is paged within 127,000 B a result"),
    ("hub_board_get", "without a view one issue with every note, no cap (tmm, an older app); its view 'page' (#269 row 2, the Board) is paged within 127,000 B a result, except one note with the head that alone passes it"),
    ("hub_log", "a page of up to 1000 messages (the app asks 100: 42-92 KB measured on #264); bodies not capped"),
    ("hub_search", "a page of hits or files; its page is not counted in bytes"),
    ("review_list", "every review comment of a target; no cap"),
];

/// Answers within the bound by construction: an acknowledgement, one record, or a list of a domain that stays small
/// (sessions, panes, agents, teams, projects, asks, wakes, devices). Grouped by what they answer.
const WITHIN: &[&str] = &[
    // acknowledgements and ids
    "ping", "send_keys", "paste_text", "send_command", "resize_pane", "new_session", "new_window", "kill_session", "kill_window",
    "scratch_session", "scratch_kill", "scratch_release", "set_socket", "save_bookmarks", "set_pref", "fs_write", "fs_mkdir", "fs_delete",
    "fs_rename", "fs_upload_begin", "fs_upload_resume", "fs_upload_abort", "fs_download_url", "fs_preview_base", "page_publish",
    "page_unpublish", "project_create", "project_adopt", "project_up", "project_down", "project_rename", "project_delete", "project_archive",
    "project_autostart", "project_restore", "registry_save", "registry_delete", "global_prompt_set", "teams_save", "teams_delete",
    "skills_save", "skills_delete", "skills_refresh", "skills_import", "skills_load", "mcp_save", "mcp_delete", "review_add", "review_update",
    "review_delete", "review_feedback", "subscribe", "unsubscribe", "hub_post", "hub_command", "hub_command_cancel", "hub_read", "hub_archive",
    "hub_msg_archive", "hub_msg_purge", "hub_msg_restore", "hub_spawn", "hub_spawn_team", "hub_team_remove", "hub_team_restart",
    "hub_agent_engine", "hub_agent_fork", "hub_agent_input_mode", "hub_agent_interrupt", "hub_agent_release", "hub_agent_remove",
    "hub_agent_rename", "hub_agent_restart", "hub_agent_set_team", "hub_agent_stop", "hub_ask", "hub_ask_answer", "hub_ask_dismiss",
    "hub_ask_skip",
    "hub_ask_withdraw", "hub_board_block", "hub_board_delete", "hub_board_note", "hub_board_save", "hub_wake_add", "hub_wake_cancel", "hub_wake_every", "hub_wake_task",
    "backend_settings_save", "devices_pair", "devices_revoke", "devices_admin", "devices_dismiss", "devices_announce", "devices_enrol",
    // one record, or a piece within the bound
    "ui_info", "system_status", "fs_cwd", "fs_stat", "fs_find_tail", "fs_download_range", "get_bookmarks", "get_prefs", "global_prompt_get",
    "page_load", "hub_dashboard", "hub_ask_counts", "hub_board_counts", "hub_unread", "pane_command",
    // lists of a small domain
    "backends_list", "backends_check", "list_sessions", "list_panes", "list_sessions_with_panes", "project_list", "registry_list",
    "teams_list", "skills_list", "skills_files", "mcp_list", "models_list", "hub_agents", "hub_rooms", "hub_activity", "hub_ask_list",
    "hub_wake_list", "backend_settings_list", "devices_list",
];

/// String literals that a dispatcher's region holds in an arm position but are not methods.
const NOT_METHODS: &[&str] = &["pptx"];

/// The methods the dispatchers name, read from their source: every string literal in a match-arm position of the
/// four dispatch regions, the `req.method == ` tests, and backend_settings' METHODS.
fn dispatched() -> std::collections::BTreeSet<String> {
    let src = |f: &str| std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/server").join(f)).unwrap();
    let region = |f: &str, from: &str, to: &str| { let s = src(f); let i = s.find(from).unwrap_or_else(|| panic!("{f}: {from}")); s[i..i + s[i..].find(to).unwrap_or_else(|| panic!("{f}: {to}"))].to_string() };
    let mut out = std::collections::BTreeSet::new();
    let mut take = |text: &str| {
        for line in text.lines() {
            let t = line.trim_start().trim_start_matches('|').trim_start();
            if let Some(rest) = t.split_once("req.method == \"").map(|(_, r)| r) { out.insert(rest.split('"').next().unwrap().to_string()); }
            if !t.starts_with('"') { continue; }
            // `"a" | "b" =>`, `"a" | "b"` continued, or `"a" if …`
            let head = t.split("=>").next().unwrap();
            let lits: Vec<&str> = head.split('|').map(str::trim).collect();
            if lits.iter().all(|l| { let l = l.split(" if ").next().unwrap().trim(); l.len() > 2 && l.starts_with('"') && l.ends_with('"') && l[1..l.len() - 1].bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_') }) {
                for l in lits { let l = l.split(" if ").next().unwrap().trim(); out.insert(l[1..l.len() - 1].to_string()); }
            }
        }
    };
    take(&region("rpc.rs", "fn dispatch(req: &Request", "pub(super) fn handle_request"));
    take(&region("hub_rpc.rs", "fn dispatch_hub(", "pub(super) fn handle_hub_request"));
    // Board #298: the ask methods are named once, in the hub's fall-through to asks::dispatch.
    take(&region("hub_rpc/asks.rs", "pub(super) fn dispatch(", "_ => return None"));
    // Board #297: the wake methods likewise, in wakes::dispatch.
    take(&region("hub_rpc/wakes.rs", "pub(super) fn dispatch(", "_ => return None"));
    take(&region("connection.rs", "let response = match method.as_str() {", "super::answer::send("));
    take(&region("devices.rs", "pub(super) fn dispatch(&self, method: &str", "#[path = \"devices_tests.rs\"]"));
    for m in super::backend_settings_rpc::METHODS { out.insert(m.to_string()); }
    for n in NOT_METHODS { out.remove(*n); }
    out
}

#[test]
fn every_rpc_method_is_classified_by_whether_its_answer_can_pass_the_bound() {
    let named = dispatched();
    assert!(named.len() > 120 && named.contains("hub_post") && named.contains("subscribe") && named.contains("devices_list"), "the reader found the dispatchers: {named:?}");
    let over: std::collections::BTreeSet<&str> = OVER.iter().map(|(m, _)| *m).collect();
    let within: std::collections::BTreeSet<&str> = WITHIN.iter().copied().collect();
    assert_eq!(over.len(), OVER.len(), "OVER lists a method twice");
    assert_eq!(within.len(), WITHIN.len(), "WITHIN lists a method twice");
    let both: Vec<_> = over.intersection(&within).collect();
    assert!(both.is_empty(), "classified twice: {both:?}");
    let unlisted: Vec<_> = named.iter().filter(|m| !over.contains(m.as_str()) && !within.contains(m.as_str())).collect();
    assert!(unlisted.is_empty(), "a dispatched method is not classified by the frame bound (frame_bound.rs): {unlisted:?}; list it in OVER with its cap, or in WITHIN");
    let gone: Vec<_> = over.union(&within).filter(|m| !named.contains(**m)).collect();
    assert!(gone.is_empty(), "classified but not dispatched (removed or renamed?): {gone:?}");
    for (m, why) in OVER { assert!(!why.is_empty(), "{m}: say its cap or why it is allowed"); }
}

/// The sizes of two OVER rows, measured on demand (ruling 265-1 (5); none is changed by #265): `fs_list` of a
/// directory of 20,000 entries and `fs_read` of 512 KiB of text with control bytes, each answer serialized as the
/// gateway writes it. `node scripts/isolated.mjs -- pnpm run test:rust -- --lib frame_sizes -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement for #265's size rows, run on demand"]
fn frame_sizes_of_a_large_listing_and_a_full_text_preview() {
    let dir = crate::config::test_scratch("frame-sizes");
    let many = dir.join("many");
    std::fs::create_dir_all(&many).unwrap();
    for i in 0..20_000 { std::fs::write(many.join(format!("frame-{i:05}.log")), b"x").unwrap(); }
    let r = call("fs_list", json!({ "path": many.to_string_lossy() }));
    let list = serde_json::to_string(&r).unwrap().len();
    // 512 KiB of text, one control byte in every 64 (a log with escape sequences): each becomes \u001b, 6 bytes.
    let text: Vec<u8> = (0..512 * 1024).map(|i| if i % 64 == 0 { 0x1b } else { b'a' + (i % 26) as u8 }).collect();
    let text: Vec<u8> = text.into_iter().chain(std::iter::repeat(b'z')).take(512 * 1024).collect();
    std::fs::write(dir.join("log.txt"), &text).unwrap();
    let r = call("fs_read", json!({ "path": dir.join("log.txt").to_string_lossy() }));
    assert!(r.error.is_none(), "{:?}", r.error.map(|e| e.message));
    let read = serde_json::to_string(&r).unwrap().len();
    // The worst text: every byte a control byte.
    std::fs::write(dir.join("worst.txt"), vec![0x01u8; 512 * 1024]).unwrap();
    let worst = serde_json::to_string(&call("fs_read", json!({ "path": dir.join("worst.txt").to_string_lossy() }))).unwrap().len();
    eprintln!("[frame-sizes] fs_list of 20000 entries: {list} B; fs_read of 512 KiB with a control byte in 64: {read} B; every byte a control byte: {worst} B; bound {FRAME_BOUND} B");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Board #266 (temporary): an answer that took 1 s or more to produce is logged, content-free; hub_post every time,
/// any other method once a minute.
#[test]
fn a_slow_answer_is_logged_with_its_method_and_milliseconds_and_a_post_with_its_id_and_count() {
    use super::frame_bound::{post_id_of, slow_line, SLOW};
    let (t0, mut last) = (Instant::now(), HashMap::new());
    assert_eq!(slow_line("hub_agents", SLOW - Duration::from_millis(1), None, None, t0, &mut last), None, "under the figure: nothing");
    assert_eq!(slow_line("hub_agents", Duration::from_millis(1500), None, None, t0, &mut last).as_deref(), Some("⏱ slow answer: hub_agents 1500 ms"));
    assert_eq!(slow_line("hub_agents", Duration::from_millis(1800), None, None, t0 + Duration::from_secs(30), &mut last), None, "once a minute a method");
    assert!(slow_line("hub_agents", Duration::from_millis(1800), None, None, t0 + Duration::from_secs(61), &mut last).is_some());
    for at in [t0, t0 + Duration::from_secs(1)] {
        assert_eq!(slow_line("hub_post", Duration::from_millis(2048), Some("cid-266-aaaa"), Some(3), at, &mut last).as_deref(), Some("⏱ slow answer: hub_post 2048 ms post cid-266-aaaa to 3"), "a post every time");
    }
    assert_eq!(slow_line("hub_post", Duration::from_millis(1000), None, None, t0, &mut last).as_deref(), Some("⏱ slow answer: hub_post 1000 ms post - to -"));
    // The id is logged only in the client alphabet's form: never raw text a client sent.
    assert_eq!(post_id_of("hub_post", &json!({ "id": "cid-266-aaaa" })).as_deref(), Some("cid-266-aaaa"));
    for bad in [json!({ "id": "has space in it" }), json!({ "id": "short" }), json!({ "id": "line\nbreak-266" }), json!({ "id": 12345678 }), json!({})] {
        assert_eq!(post_id_of("hub_post", &bad), None, "{bad}");
    }
    assert_eq!(post_id_of("hub_agents", &json!({ "id": "cid-266-aaaa" })), None, "only a post's");
}

/// Board #266 (rulings 266-3 (15), 266-4 (2)): the slow line's label is decided by SHAPE: a client's text never
/// reaches the journal, whichever door answered first. Through the hub's door, which refuses a missing session
/// BEFORE it looks at the method.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[test]
fn a_slow_answer_to_a_method_of_any_other_shape_is_logged_as_other() {
    use super::frame_bound::{method_label, slow_line, SLOW_LABELS};
    let forged = "hub_x\nforged line";
    let answer = super::hub_rpc::handle_hub_request(&req(forged, json!({})), None);
    assert!(answer.error.as_ref().is_some_and(|e| e.code != super::rpc::ERR_METHOD_NOT_FOUND), "the hub's door refuses it for another reason first");
    let label = method_label(forged, &answer);
    assert_eq!(label, "other");
    let line = slow_line(label, Duration::from_millis(1500), None, None, Instant::now(), &mut HashMap::new()).unwrap();
    assert_eq!(line, "⏱ slow answer: other 1500 ms");
    assert!(!line.contains('\n'), "one line");
    for (method, want) in [("hub_agents", "hub_agents"), ("Hub_agents", "other"), (&"a".repeat(49) as &str, "other"), ("", "other"), ("ping", "ping")] {
        assert_eq!(method_label(method, &call("ping", json!({}))), want, "{method:?}");
    }
    let not_found = handle_request(&req("zz_unknown", json!({})), &crate::server::keys::test_doors());
    assert_eq!(method_label("zz_unknown", &not_found), "other", "a not-found answer is other too");
    // The map's bound: it is emptied when it reaches SLOW_LABELS, so it never holds more.
    let (mut last, t0) = (HashMap::new(), Instant::now());
    for i in 0..SLOW_LABELS + 5 {
        slow_line(&format!("m{i}"), Duration::from_secs(2), None, None, t0, &mut last);
        assert!(last.len() <= SLOW_LABELS);
    }
}

// ── The chat page's light list (board #269, rulings 269-1 to 269-3) ─────────────────────────────────────────────

/// The answer's frame on each road, in bytes: the plain text, the token road's AES-GCM, the device road's Noise.
fn roads(r: &Response) -> [usize; 3] {
    let plain = serde_json::to_string(r).unwrap();
    let payload = super::wire::encode_wire_payload(&plain);
    let (mut noise_tx, _) = super::noise_tests::halves();
    [plain.len(), super::wire::SendHalf::aes(&[7u8; 32]).encrypt(&payload).len(), noise_tx.encrypt(&payload).len()]
}
/// #265's figure for what may stand ahead of a small answer (ruling 265-4): 128,000 B on the wire.
const LIGHT_FRAME: usize = 128_000;

fn board_list(params: serde_json::Value) -> Response {
    super::hub_rpc::handle_hub_request(&req("hub_board_list", params), None)
}

/// Every page of a board's light list, asked as the app asks: from the start, then `after` each `next`.
fn light_pages(session: &str, mut between: impl FnMut(usize)) -> Vec<Response> {
    let mut pages = Vec::new();
    let mut after = None::<serde_json::Value>;
    loop {
        let r = board_list(json!({ "session": session, "view": "refs", "after": after }));
        let next = r.result.as_ref().unwrap_or_else(|| panic!("{:?}", r.error.as_ref().map(|e| &e.message)))["next"].clone();
        pages.push(r);
        if next.is_null() { return pages; }
        between(pages.len());
        after = Some(next);
    }
}
fn listed(pages: &[Response]) -> Vec<(i64, String, String)> {
    pages.iter().flat_map(|r| r.result.as_ref().unwrap()["issues"].as_array().unwrap().clone()).map(|i| {
        assert_eq!(i.as_object().unwrap().len(), 3, "id, ref and status only: {i}");
        (i["id"].as_i64().unwrap(), i["ref"].as_str().unwrap().to_string(), i["status"].as_str().unwrap().to_string())
    }).collect()
}

#[test]
fn the_light_list_names_each_issue_by_its_ref_and_status_and_the_full_answer_is_unchanged() {
    crate::projects::tests::use_test_store();
    let s = format!("refs-shape-{}", uuid::Uuid::new_v4());
    let titled = crate::projects::board_save(&s, None, Some("  Fix login  "), Some("a body the list does not carry"), None, None, "human").unwrap();
    let titleless = crate::projects::board_save(&s, None, None, Some("the flow\n  breaks"), Some("doing"), None, "human").unwrap();
    let done = crate::projects::board_save(&s, None, Some("shipped"), None, Some("done"), None, "human").unwrap();
    let pages = light_pages(&s, |_| panic!("three issues are one page"));
    assert_eq!(pages[0].result.as_ref().unwrap().as_object().unwrap().keys().collect::<Vec<_>>(), ["issues"], "no next at the end, no statuses or labels");
    assert_eq!(listed(&pages), [
        (titled, "Fix login".to_string(), "todo".to_string()),
        (titleless, "the flow breaks".to_string(), "doing".to_string()),
        (done, "shipped".to_string(), "done".to_string()),
    ]);
    // Without a view: today's answer, the Board page's and tmm's (bodies, statuses, labels).
    let full = board_list(json!({ "session": s })).result.unwrap();
    assert_eq!(full.as_object().unwrap().keys().map(String::as_str).collect::<std::collections::BTreeSet<_>>(), ["issues", "labels", "statuses"].into());
    assert_eq!(full["issues"].as_array().unwrap().len(), 3);
    assert!(full["issues"].as_array().unwrap().iter().any(|i| i["body"] == "a body the list does not carry"));
    // Refused at the door, by name.
    let refused = |p: serde_json::Value| board_list(p).error.map(|e| e.message).unwrap_or_default();
    assert_eq!(refused(json!({ "session": s, "view": "bodies" })), "view must be 'refs' — got \"bodies\"");
    assert_eq!(refused(json!({ "session": s, "after": 3 })), "after is a cursor of view 'refs'");
    assert_eq!(refused(json!({ "session": s, "view": "refs", "after": -1 })), "after must be an issue number — got -1");
}

#[test]
fn a_board_of_a_thousand_longest_refs_answers_in_frames_within_the_figure_and_lists_every_issue_once() {
    crate::projects::tests::use_test_store();
    let s = format!("refs-pages-{}", uuid::Uuid::new_v4());
    // The longest ref there is: a title over the cut, of a char JSON writes as six bytes (`\u0001`).
    let longest = "\u{1}".repeat(crate::projects::ISSUE_TITLE_CHARS + 5);
    let cut = format!("{}…", "\u{1}".repeat(crate::projects::ISSUE_TITLE_CHARS));
    let mut want = Vec::new();
    for n in 0..1000 {
        let status = ["todo", "doing", "review", "done"][n % 4];
        let id = crate::projects::board_save(&s, None, Some(&longest), None, Some(status), None, "human").unwrap();
        want.push((id, cut.clone(), status.to_string()));
    }
    // The board changes between pages: an issue of a later page is deleted, one is filed, one moves to done.
    let (gone, moved) = (want[900].0, want[950].0);
    let mut filed = None;
    let pages = light_pages(&s, |n| if n == 1 {
        crate::projects::board_delete(&s, gone).unwrap();
        crate::projects::board_save(&s, Some(moved), None, None, Some("done"), None, "human").unwrap();
        filed = Some(crate::projects::board_save(&s, None, Some("filed meanwhile"), None, None, None, "human").unwrap());
    });
    for (i, r) in pages.iter().enumerate() {
        let [plain, aes, noise] = roads(r);
        assert!(plain.max(aes).max(noise) <= LIGHT_FRAME, "page {i}: plain {plain} B, aes {aes} B, noise {noise} B, over {LIGHT_FRAME}");
    }
    want.retain(|w| w.0 != gone);
    want.iter_mut().filter(|w| w.0 == moved).for_each(|w| w.2 = "done".into());
    want.push((filed.unwrap(), "filed meanwhile".into(), "todo".into()));
    let got = listed(&pages);
    assert_eq!(got.len(), want.len(), "every issue once: {} pages", pages.len());
    assert!(got == want, "the list the chat page ends with is the board's, in number order");
    assert!(pages.len() > 2, "pieced: {} pages", pages.len());
    eprintln!("[frame-bound] 1000 longest refs: {} pages, the largest plain {} B", pages.len(), pages.iter().map(|r| roads(r)[0]).max().unwrap());
}

#[test]
fn one_issue_with_a_title_of_200000_chars_answers_in_one_frame_within_the_figure() {
    crate::projects::tests::use_test_store();
    let s = format!("refs-one-{}", uuid::Uuid::new_v4());
    let id = crate::projects::board_save(&s, None, Some(&"标".repeat(200_000)), None, None, None, "human").unwrap();
    let pages = light_pages(&s, |_| panic!("one issue is one page"));
    assert!(roads(&pages[0]).into_iter().all(|n| n <= LIGHT_FRAME), "{:?}", roads(&pages[0]));
    assert_eq!(listed(&pages), [(id, format!("{}…", "标".repeat(crate::projects::ISSUE_TITLE_CHARS)), "todo".to_string())]);
}

// Board #269 row 2 (ruling 269-4): a thread read in pages, on this file's roads.
#[path = "thread_page_tests.rs"]
mod thread_page_tests;
