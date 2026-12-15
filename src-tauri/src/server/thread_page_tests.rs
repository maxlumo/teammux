//! Board #269 row 2 (ruling 269-4): `hub_board_get` with `view: "page"` answers a thread in pages, each within the one
//! figure on every road, walked to note 1 by the derived cursor (`before` = the lowest note number held). Through the
//! real `handle_hub_request` on the test store. A child of `frame_bound_tests`, for its roads.
use super::super::rpc::Response;
use super::super::test_util::req;
use super::{roads, LIGHT_FRAME};
use serde_json::{json, Value};

fn get(params: Value) -> Response {
    super::super::hub_rpc::handle_hub_request(&req("hub_board_get", params), None)
}
fn result(r: Response) -> Value {
    r.result.unwrap_or_else(|| panic!("{:?}", r.error.map(|e| e.message)))
}
/// The note numbers of a page, in its order.
fn numbers(page: &Value) -> Vec<i64> {
    page["notes"].as_array().unwrap().iter().map(|n| n["n"].as_i64().unwrap()).collect()
}
/// A fresh board with one issue and `notes` notes from `body(i)`.
fn thread(tag: &str, notes: usize, body: impl Fn(usize) -> String) -> (String, i64) {
    crate::projects::tests::use_test_store();
    let s = format!("thread-{tag}-{}", uuid::Uuid::new_v4());
    let id = crate::projects::board_save(&s, None, Some("a long thread"), Some("its body"), None, None, "human").unwrap();
    for i in 0..notes {
        crate::projects::board_note(&s, id, "dev", &body(i)).unwrap();
    }
    (s, id)
}
/// Every page as the app asks: the newest, then `before` its lowest number until note 1 is held; `between` runs after
/// each page.
fn walk(s: &str, id: i64, mut between: impl FnMut(usize)) -> Vec<Response> {
    let mut pages = vec![get(json!({ "session": s, "id": id, "view": "page" }))];
    loop {
        let low = numbers(pages.last().unwrap().result.as_ref().unwrap()).first().copied();
        match low {
            Some(low) if low > 1 => {
                between(pages.len());
                pages.push(get(json!({ "session": s, "id": id, "view": "page", "before": low })));
            }
            _ => return pages,
        }
    }
}

#[test]
fn a_thread_answers_in_pages_within_the_figure_on_every_road_and_walks_to_note_1_with_every_note_once() {
    // Each note carries six-byte escapes and three-byte characters, so the cut falls among them.
    let (s, id) = thread("walk", 300, |i| format!("note {i} {} {}", "\u{1}".repeat(300), "标".repeat(200)));
    let whole = result(get(json!({ "session": s, "id": id })));
    let pages = walk(&s, id, |n| if n == 1 { crate::projects::board_note(&s, id, "dev", "posted while the reader walks").unwrap(); });
    for (i, r) in pages.iter().enumerate() {
        let [plain, aes, noise] = roads(r);
        assert!(plain.max(aes).max(noise) <= LIGHT_FRAME, "page {i}: plain {plain} B, aes {aes} B, noise {noise} B, over {LIGHT_FRAME}");
    }
    let first = pages[0].result.as_ref().unwrap();
    let mut head = whole.clone();
    head.as_object_mut().unwrap().remove("notes");
    let mut first_head = first.clone();
    first_head.as_object_mut().unwrap().remove("notes");
    assert_eq!(first_head, head, "the first page's head is the whole answer's, labels and agreement included");
    assert!(pages[1..].iter().all(|r| r.result.as_ref().unwrap().as_object().unwrap().keys().collect::<Vec<_>>() == ["notes"]), "an older page is its notes alone");
    let got: Vec<i64> = pages.iter().rev().flat_map(|r| numbers(r.result.as_ref().unwrap())).collect();
    let want: Vec<i64> = (1..=300).collect();
    assert_eq!(got, want, "every note of the thread as it was opened, once, in order ({} pages)", pages.len());
    assert!(pages.len() > 2, "pieced: {} pages", pages.len());
    eprintln!("[thread-page] 300 notes: {} pages, the largest plain {} B", pages.len(), pages.iter().map(|r| roads(r)[0]).max().unwrap());
}

#[test]
fn an_item_over_the_figure_is_sent_whole_alone_and_the_next_cursor_still_follows() {
    // The floor (ruling 269-4 (4)): the head and ONE note that together pass the figure; an older page of one such note.
    let big = |c: char| c.to_string().repeat(150_000);
    let (s, id) = thread("floor", 3, |i| if i == 2 { big('b') } else if i == 1 { big('a') } else { "small".into() });
    let pages = walk(&s, id, |_| {});
    let shape: Vec<Vec<i64>> = pages.iter().map(|r| numbers(r.result.as_ref().unwrap())).collect();
    assert_eq!(shape, [vec![3], vec![2], vec![1]], "one note a page when one alone passes the figure");
    assert!(roads(&pages[0])[0] > LIGHT_FRAME && roads(&pages[1])[0] > LIGHT_FRAME, "the named limit: such a page is larger than the figure");
    assert_eq!(pages[0].result.as_ref().unwrap()["notes"][0]["body"].as_str().map(str::len), Some(150_000), "whole, never cut");
}

#[test]
fn the_edges_of_before_and_the_answer_without_a_view() {
    let (s, id) = thread("edges", 5, |i| format!("note {i}"));
    let page = |before: Value| result(get(json!({ "session": s, "id": id, "view": "page", "before": before })));
    assert_eq!(page(json!(1)), json!({ "notes": [] }), "nothing below note 1");
    assert_eq!(numbers(&page(json!(99))), [1, 2, 3, 4, 5], "past the newest: the newest page's notes");
    let refused = |p: Value| get(p).error.map(|e| e.message).unwrap_or_default();
    assert_eq!(refused(json!({ "session": s, "id": id, "view": "notes" })), "view must be 'page' — got \"notes\"");
    assert_eq!(refused(json!({ "session": s, "id": id, "before": 3 })), "before is a cursor of view 'page'");
    for bad in [json!(0), json!(-2), json!("3")] {
        assert_eq!(refused(json!({ "session": s, "id": id, "view": "page", "before": bad })), format!("before must be a note number — got {bad}"));
    }
    assert_eq!(refused(json!({ "session": s })), "id required");
    // Without a view: today's answer, byte for byte (the store's issue and the labels, every note).
    let whole = get(json!({ "session": s, "id": id }));
    let mut want = crate::projects::board_get(&s, id).unwrap();
    want["labels"] = whole.result.as_ref().unwrap()["labels"].clone();
    assert_eq!(serde_json::to_string(&whole.result).unwrap(), serde_json::to_string(&Some(want)).unwrap());
    let (empty, eid) = thread("empty", 0, |_| String::new());
    assert_eq!(result(get(json!({ "session": empty, "id": eid, "view": "page" })))["notes"], json!([]), "a thread with no notes");
}

/// A page as the RPC would send it, its head labelled by `labels` (the RPC's labelling door, here a stand-in that
/// adds a map as large as a test needs; the live one reads the project's agents).
fn labelled_page(s: &str, id: i64, before: Option<i64>, labels: &Value) -> Response {
    let mut p = json!({ "session": s, "id": id, "view": "page" });
    if let Some(b) = before {
        p["before"] = json!(b);
    }
    let answer = crate::projects::board_get_answer(s, &p, |mut v| {
        v["labels"] = labels.clone();
        v
    });
    Response::ok(Some(u64::MAX), answer.unwrap())
}
/// The figure on a page's encoded RESULT (ruling 269-3: 128,000 B on the wire less 1,000 B for the envelope).
const RESULT_FIGURE: usize = 127_000;
/// `n` labels of escape-heavy names: about 220 B each as JSON.
fn many_labels(n: usize) -> Value {
    json!((0..n).map(|i| json!({ "agent": format!("agent-{i}"), "label": format!("{i} {}", "\u{1}".repeat(30)), "aliases": [format!("old-{i}")] })).collect::<Vec<_>>())
}

#[test]
fn a_page_at_the_figure_counts_its_labels_and_its_agreement_in_the_head() {
    // Ruling 269-6 (3) (i): the head carries a non-empty label map and the current agreement, and the page is filled
    // to the figure: the next older note would pass it. Mutant: the labels added after the count (thread_page before
    // labelled) puts this page over the figure.
    crate::projects::tests::use_test_store();
    let s = format!("thread-labelled-{}", uuid::Uuid::new_v4());
    let id = crate::projects::board_save(&s, None, Some("a labelled thread"), Some(&"b".repeat(4_000)), None, None, "human").unwrap();
    crate::projects::board_note_as(&s, id, "lead", &format!("the agreement {}", "\u{1}".repeat(3_000)), true).unwrap();
    for i in 0..200 {
        crate::projects::board_note(&s, id, "dev", &format!("note {i} {} {}", "\u{1}".repeat(100), "标".repeat(100))).unwrap();
    }
    let labels = many_labels(100);
    let page = labelled_page(&s, id, None, &labels);
    let [plain, aes, noise] = roads(&page);
    assert!(plain.max(aes).max(noise) <= LIGHT_FRAME, "plain {plain} B, aes {aes} B, noise {noise} B, over {LIGHT_FRAME}");
    let body = page.result.as_ref().unwrap();
    assert_eq!(body["labels"], labels, "the labels are in the page");
    assert_eq!(body["agreement"]["n"], json!(1), "the agreement is in the head");
    let labels_bytes = labels.to_string().len();
    assert!(labels_bytes > LIGHT_FRAME - RESULT_FIGURE, "the labels ({labels_bytes} B) outweigh the envelope's slack: a count without them would pass the figure");
    let low = numbers(body)[0];
    let whole = crate::projects::board_get(&s, id).unwrap();
    let next = whole["notes"][(low - 2) as usize].to_string().len() + 1;
    assert!(body.to_string().len() + next > RESULT_FIGURE, "filled to the figure: the next older note ({next} B) would pass it");
}

#[test]
fn a_note_that_fits_alone_is_pushed_over_by_its_head_and_is_sent_whole_with_the_cursor_derivable() {
    // Ruling 269-6 (3) (ii): note 3 fits the figure alone, the head (a body, the agreement, the labels) pushes it over;
    // note 2 passes it alone. Each goes whole in its own page, the first and an older one, and the walk reaches note 1.
    crate::projects::tests::use_test_store();
    let s = format!("thread-combined-{}", uuid::Uuid::new_v4());
    let id = crate::projects::board_save(&s, None, Some("a combined floor"), Some(&"b".repeat(10_000)), None, None, "human").unwrap();
    crate::projects::board_note_as(&s, id, "lead", &"a".repeat(15_000), true).unwrap();
    crate::projects::board_note(&s, id, "dev", &"o".repeat(150_000)).unwrap();
    crate::projects::board_note(&s, id, "dev", &"c".repeat(100_000)).unwrap();
    let labels = many_labels(50);
    let first = labelled_page(&s, id, None, &labels);
    let head = first.result.as_ref().unwrap();
    assert_eq!(numbers(head), [3], "the newest note alone");
    assert!(head["notes"][0].to_string().len() < RESULT_FIGURE, "control: it fits alone");
    assert!(roads(&first)[0] > LIGHT_FRAME, "with its head it passes the figure: the named limit");
    assert_eq!(head["notes"][0]["body"].as_str().map(str::len), Some(100_000), "whole on the first page");
    let older = labelled_page(&s, id, Some(3), &labels);
    assert_eq!(numbers(older.result.as_ref().unwrap()), [2], "the cursor (the lowest number held, 3) reaches note 2");
    assert_eq!(older.result.as_ref().unwrap()["notes"][0]["body"].as_str().map(str::len), Some(150_000), "whole on an older page");
    assert_eq!(numbers(labelled_page(&s, id, Some(2), &labels).result.as_ref().unwrap()), [1], "and note 1");
}

#[test]
fn an_explicit_null_view_or_before_is_absent() {
    // Ruling 269-7 (2): one convention with row 1's light list (a null 'view' or 'after' is absent there too).
    let (s, id) = thread("null", 5, |i| format!("note {i}"));
    let plain = |p: Value| serde_json::to_string(&result(get(p))).unwrap();
    assert_eq!(plain(json!({ "session": s, "id": id, "view": "page", "before": null })), plain(json!({ "session": s, "id": id, "view": "page" })), "the newest page");
    assert_eq!(plain(json!({ "session": s, "id": id, "before": null })), plain(json!({ "session": s, "id": id })), "the whole answer");
    assert_eq!(plain(json!({ "session": s, "id": id, "view": null })), plain(json!({ "session": s, "id": id })), "the whole answer");
}
