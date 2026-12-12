//! The context field in the receipt (board #258, rulings 258-3 and its amendments, notes 29, 31, 33, 36): the
//! canon is main's (whitespace and `＠` only); a row is found in an echo as stored, or, for a window whose backend
//! is typed the field, with the door's field after its OWN stamp (the one at its `ask_at`); a cut echo fits by the
//! same two forms, anchored; spans cover the typed line. `fielded` is that backend's answer
//! (`Backend::echoes_context_field`), read by `record_prompt_outcome` from the window's recipe.
use super::*;

const LINE: &str = "[tmm chat 2026-12-11 21:12] lead: @dev go";
const TYPED: &str = "[tmm chat 2026-12-11 21:12 ctx 47%] lead: @dev go";
const CONTEXT: &str = "[tmm team context — background]\n[12-11 21:06] a -> @b: x\n[/tmm team context]\n\n";

/// A delivery row for the pure matcher (`settled_by`): its id and line, and where its stamped line starts.
fn row_at(id: i64, line: &str, ask_at: usize) -> crate::projects::store::DeliveryRow {
    crate::projects::store::DeliveryRow { id, window: "w".into(), line: line.into(), ts: 0, msg_id: String::new(), warned: false, command: None, ask_at, verbatim: None, home: None }
}
fn row(id: i64, line: &str) -> crate::projects::store::DeliveryRow {
    row_at(id, line, 0)
}
fn ids(rows: &[crate::projects::store::DeliveryRow], echo: &str, fielded: bool) -> Vec<i64> {
    settled_by(rows, echo, fielded).into_iter().map(|hit| hit.row.id).collect()
}
/// The receipt's answer for the generated rows of `delivery::tests::context_field_tests` (ruling 258-4): the settled
/// rows' ids and their spans in `echo`, through the production matcher.
pub(crate) fn receipt(rows: &[crate::projects::store::DeliveryRow], echo: &str, fielded: bool) -> Vec<(i64, Option<std::ops::Range<usize>>)> {
    settled_by(rows, echo, fielded).into_iter().map(|hit| (hit.row.id, hit.span)).collect()
}
/// The production candidate and kept lists of `row` over an echo's canon (ruling 258-5 (3)): the function the receipt
/// calls, read as it is.
pub(crate) fn places(row: &crate::projects::store::DeliveryRow, echo_canon: &str, fielded: bool) -> (Vec<std::ops::Range<usize>>, Vec<std::ops::Range<usize>>) {
    let (kept, candidates) = canon::row_form(&row.line, row.ask_at, fielded).hits(echo_canon);
    (candidates, kept)
}
/// The product's canon (main's two rules, not under test in the oracle): both sides are given it.
pub(crate) fn canon_of(s: &str) -> String {
    canon::strip_ws(s)
}
fn spans(rows: &[crate::projects::store::DeliveryRow], echo: &str) -> Vec<String> {
    settled_by(rows, echo, true).into_iter().map(|hit| echo[hit.span.expect("a span")].to_string()).collect()
}

#[test]
fn an_echo_with_the_field_after_the_rows_own_stamp_settles_it_with_any_figure() {
    let rows = [row(1, LINE)];
    assert_eq!(ids(&rows, TYPED, true), [1], "plain");
    assert_eq!(ids(&rows, &TYPED.replace('@', "\u{ff20}"), true), [1], "kiro's typed ＠ and the field together");
    assert_eq!(ids(&rows, "[tmm chat 2026-12-11 21:12 ctx\n 47%] lead: @dev\ngo", true), [1], "a composer's own wrap");
    for figure in [0, 7, 100] {
        assert_eq!(ids(&rows, &LINE.replacen("21:12]", &format!("21:12 ctx {figure}%]"), 1), true), [1], "figure {figure}");
    }
    assert_eq!(ids(&rows, TYPED, false), Vec::<i64>::new(), "a backend never typed the field: main's answer, nothing");
    assert_eq!(canon::strip_ws(TYPED), "[tmmchat2026-12-1121:12ctx47%]lead:@devgo", "the canon holds no field rule");
}

/// The five near misses stay owed; and the bare fragments of a field settle nothing, while a bare `c` gets MAIN's
/// answer (note 36: main's truncation side settles any echo that is a substring of the row, and `c` is in
/// `[tmmchat`; that looseness is #279's, not this ticket's).
#[test]
fn near_misses_and_bare_fragments_are_compared_as_written() {
    let rows = [row(1, LINE)];
    for (what, echo) in [
        ("no percent sign", "[tmm chat 2026-12-11 21:12 ctx 47] lead: @dev go"),
        ("four digits", "[tmm chat 2026-12-11 21:12 ctx 4700%] lead: @dev go"),
        ("the footer's order", "[tmm chat 2026-12-11 21:12 47% ctx] lead: @dev go"),
        ("a middle dot", "[tmm chat 2026-12-11 21:12 \u{b7} ctx 47%] lead: @dev go"),
        ("outside the brackets", "[tmm chat 2026-12-11 21:12] ctx 47% lead: @dev go"),
        ("a bare word", "ctx"),
        ("a bare start", "ctx 4"),
        ("a bare field", "ctx 47%"),
    ] {
        assert_eq!(ids(&rows, echo, true), Vec::<i64>::new(), "{what}");
    }
    for fielded in [false, true] {
        assert_eq!(ids(&rows, "c", fielded), [1], "main's answer for 'c', fielded {fielded}");
    }
}

/// Ruling 258-3 (P1), validator's measured pair (note 27): two rows of one sender in one minute whose BODIES quote a
/// stamp with different figures. Each is settled only by its own echo; the expected values are main fb99182a's
/// answers, measured by validator: with only the older row owed, the newer one's echo settles nothing; with both
/// owed, it settles the newer. The same for the quoted stamp in a Team context block and at the start of a later
/// body line, for a backend that is typed the field and one that is not (258-3 (v)).
#[test]
fn a_stamp_quoted_in_a_body_a_context_or_a_later_line_is_compared_as_written() {
    let quoted = |figure: u8| format!("[tmm chat 2026-12-11 21:00 ctx {figure}%] lead: earlier");
    let shapes: [(&str, Box<dyn Fn(u8) -> (String, usize)>); 3] = [
        ("in the body", Box::new(move |f| (format!("[tmm chat 2026-12-11 21:12] lead: @dev see {}", quoted(f)), 0))),
        ("in a Team context", Box::new(move |f| {
            let context = format!("[tmm team context — background]\n[12-11 21:06] a -> @b: {}\n[/tmm team context]\n\n", quoted(f));
            (format!("{context}{LINE}"), context.len())
        })),
        ("at the start of a later line", Box::new(move |f| (format!("[tmm chat 2026-12-11 21:12] lead: @dev see\n{}", quoted(f)), 0))),
    ];
    for fielded in [false, true] {
        for (what, shape) in &shapes {
            let ((one, at1), (two, at2)) = (shape(40), shape(50));
            assert_eq!(ids(&[row_at(1, &one, at1)], &two, fielded), Vec::<i64>::new(), "{what}, fielded {fielded}: nothing of the older");
            let both = [row_at(1, &one, at1), row_at(2, &two, at2)];
            assert_eq!(ids(&both, &two, fielded), [2], "{what}, fielded {fielded}: the newer echo settles the newer");
            assert_eq!(ids(&both, &one, fielded), [1], "{what}, fielded {fielded}: and the older the older");
        }
    }
}

/// Ruling 258-3 (P3): the span of a row settled by an echo WITH the field is the whole typed line, the field
/// included: the plain line, a combined prompt (the field on its first line only, each row once with its own span),
/// a line after a Team context. Asserted as the echo's bytes.
#[test]
fn the_span_of_a_settled_row_is_the_whole_typed_line_with_its_field() {
    assert_eq!(spans(&[row(1, LINE)], TYPED), [TYPED]);
    let second = "[tmm chat 2026-12-11 21:13] qa: @dev two";
    assert_eq!(spans(&[row(1, LINE), row(2, second)], &format!("{TYPED}\n\n{second}")), [TYPED, second]);
    let typed = format!("{CONTEXT}{TYPED}");
    assert_eq!(spans(&[row_at(1, &format!("{CONTEXT}{LINE}"), CONTEXT.len())], &typed), [typed.clone()]);
}

/// Ruling 258-3 (iii): a row's two forms are one count. Two identical lines typed as ONE prompt (the first with the
/// field, the second without) settle two rows; typed as two prompts, each echo settles exactly one.
#[test]
fn the_two_forms_of_a_line_are_one_count() {
    let rows = [row(1, LINE), row(2, LINE)];
    assert_eq!(ids(&rows, &format!("{TYPED}\n\n{LINE}"), true), [1, 2]);
    assert_eq!(ids(&rows, TYPED, true), [1], "the first prompt spends one");
    assert_eq!(ids(&rows[1..], LINE, true), [2], "the second prompt the other");
}

/// Ruling 258-2 (4) and 258-3 (c), (i), (iv), GENERATED: the echo of a typed line cut at EVERY character position
/// gets the receipt's answer that the same line's echo without the field gets when cut at the same place in the line
/// (the field's own characters count as the character before them). Over a line and a SHORT line cut in its last
/// characters, with a Team context too, so an echo longer than the stored line but shorter than the typed form
/// is in the table.
#[test]
fn a_cut_echo_with_the_field_answers_as_the_same_cut_without_it() {
    let short = "[tmm chat 12:00] a: hi";
    let cases = [(LINE.to_string(), 0), (short.to_string(), 0), (format!("{CONTEXT}{LINE}"), CONTEXT.len())];
    let other = row(9, "[tmm chat 2026-12-11 21:13] qa: @dev other");
    let mut cuts = 0;
    for (line, ask_at) in &cases {
        let close = crate::projects::delivery::context_field::stamp_close(line, *ask_at).unwrap();
        let typed = format!("{} ctx 47%{}", &line[..close], &line[close..]);
        let rows = [row_at(1, line, *ask_at), other.clone()];
        let field_len = typed.len() - line.len();
        for cut in (0..=typed.len()).filter(|i| typed.is_char_boundary(*i)) {
            let plain = if cut <= close { cut } else if cut <= close + field_len { close } else { cut - field_len };
            assert_eq!(ids(&rows, &typed[..cut], true), ids(&rows, &line[..plain], true), "cut at {cut}: {:?}", &typed[..cut]);
            cuts += 1;
        }
        assert_eq!(ids(&rows, &typed, true), [1], "the whole echo settles its row alone");
    }
    assert!(cuts > 3 * LINE.len(), "every position of every case");
}

/// The reviewer's overlap (note 39) and validator's probe: a line whose body quotes its own stamp WITH a field, and an
/// echo that continues past it, so a second-form match starts inside the stored-form match and ends outside it. One
/// typed occurrence is one receipt: of two identical rows the echo settles one, as main fb99182a does for the same
/// echo (its answer, the literal here, is the stored form's single occurrence).
#[test]
fn an_overlapping_second_form_match_is_not_a_second_receipt() {
    let stamp = "[tmm chat 2026-12-11 21:12";
    let line = format!("{stamp}] a: x {stamp} ctx 47%] a: x");
    let echo = format!("{line} {stamp} ctx 47%] a: x");
    let rows = [row(1, &line), row(2, &line)];
    assert_eq!(receipt(&rows, &echo, false), [(1, Some(0..73))], "main's answer: the stored form at the start, once");
    assert_eq!(receipt(&rows, &echo, true), [(1, Some(0..73))], "the same with the second form tried (red at db61bc28: [1, 2])");
}

/// Ruling 258-3 (i): an echo that BEGINS inside the row's stamp or inside the field is compared as written; the field
/// is recognised only after the stamp's whole opening. Expected values: main's answers for the same echoes (an echo
/// the stored line holds settles it by main's substring rule; one holding a field it never wrote does not).
#[test]
fn an_echo_beginning_inside_the_stamp_or_the_field_is_compared_as_written() {
    let rows = [row(1, LINE)];
    assert_eq!(ids(&rows, "chat 2026-12-11 21:12 ctx 47%] lead: @dev go", true), Vec::<i64>::new(), "inside the stamp, with the field");
    assert_eq!(ids(&rows, "tx 47%] lead: @dev go", true), Vec::<i64>::new(), "inside the field");
    assert_eq!(ids(&rows, "47%] lead", true), Vec::<i64>::new(), "inside the field's figure");
    assert_eq!(ids(&rows, "chat 2026-12-11 21:12] lead: @dev go", true), [1], "inside the stamp, without one: main's substring rule");
}

/// Validator's probe on 1bce6bc8 (note 59): a Team preamble whose own text begins like the row's stamp, after an
/// earlier fragment of it, so the opening (preamble + stamp) has a place that overlaps the typed line's real start.
/// The row is settled with the field as it is without it (main's answer, gate false, the expected value): every start
/// of the opening is a candidate, overlapping ones included.
#[test]
fn an_opening_that_overlaps_an_earlier_place_still_finds_the_typed_line() {
    let context = "[tmm chat 2026-12-11 21:12 x]\n\n";
    let line = format!("{context}{LINE}");
    let rows = [row_at(1, &line, context.len())];
    let typed = format!("{context}{context}{TYPED}");
    let plain = format!("{context}{context}{LINE}");
    assert_eq!(ids(&rows, &plain, false), [1], "main's answer without the field");
    assert_eq!(spans(&rows, &typed), [format!("{context}{TYPED}")], "with it: the same row, its own typed line");
}
