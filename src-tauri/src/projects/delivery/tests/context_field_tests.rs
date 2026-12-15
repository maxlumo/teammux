//! Board #258 (ruling 258-2 (3), (5), (7)): what the delivery door types for each backend with and without a
//! context reading, once per submission, after a Team context, and what forgets the reading. The readings are the
//! dialects' measured footers (`vitals::context_field_tests::footers`), read through the one sniffer door.
use super::*;
use crate::backends::Backend;
use crate::projects::vitals;

const LINE: &str = "[tmm chat 2026-12-11 21:12] lead: @dev go";

/// A session whose window `dev` runs `backend`, with typing faked, and no reading yet.
fn rig(tag: &str, backend: Backend) -> (crate::tmux::Scratch, String) {
    let mut scratch = crate::tmux::Scratch::new(tag);
    let s = scratch.session("s");
    fake();
    agent_with_recipe(&scratch, &s, "dev", backend.name(), "queue");
    (scratch, s)
}

/// Store the dialect's measured footer as `dev`'s reading; the figure it says.
fn read_footer(s: &str, backend: Backend) -> u8 {
    let (_, agent, footer, figure) = vitals::context_field_tests::footers().into_iter().find(|f| f.0 == backend).unwrap();
    assert_eq!(vitals::sniff_remembered(s, "dev", &footer, agent, backend.name()).context_pct, Some(figure));
    figure
}

/// `line` as the door types it into `backend` with no field: `@` as `＠` where it opens a picker.
fn as_typed(backend: Backend, line: &str) -> String {
    if backend.at_opens_picker() { line.replace('@', "\u{ff20}") } else { line.to_string() }
}

/// Per dialect, at the door every typing passes (`typed_form`): the field from the stored reading for a measured
/// backend, the line exactly as today for every other; and for a measured one, the line delivered and its echo.
#[test]
fn the_field_is_typed_from_the_stored_reading_only_for_a_measured_backend() {
    let mut measured: Vec<&str> = Backend::ALL.iter().filter(|b| b.echoes_context_field()).map(|b| b.name()).collect();
    measured.sort_unstable();
    assert_eq!(measured, ["claude", "codex", "kiro", "omp", "pi"], "the ctx-echo list (board #258 note 14; pi: ruling 258-6; kiro: kiro-ctx, ruling 258-K7)");
    for backend in Backend::ALL {
        let (_scratch, s) = rig(&format!("ctx-{}", backend.name()), backend);
        assert_eq!(typed_form(&s, "dev", LINE, 0), as_typed(backend, LINE), "{backend:?}: no reading yet");
        let figure = read_footer(&s, backend);
        let want = if backend.echoes_context_field() {
            as_typed(backend, &LINE.replacen("21:12]", &format!("21:12 ctx {figure}%]"), 1))
        } else {
            as_typed(backend, LINE)
        };
        assert_eq!(typed_form(&s, "dev", LINE, 0), want, "{backend:?}: byte for byte");
        if backend.echoes_context_field() {
            assert!(deliver_with(&s, "dev", "t", LINE, 0, "m1", || None), "{backend:?}");
            assert_eq!(typed(), [want.clone()], "{backend:?}: delivered so");
            assert!(record_prompt(&s, "dev", &want), "{backend:?}: its echo settles the row");
            assert_eq!(pending(&s, "dev"), 0, "{backend:?}");
        }
    }
}

/// Ruling 258-3 (v): the receipt looks for the field only in a window whose backend is typed it, read from the same
/// recipe. A grok window's row (grok answers no: not installed in the rig) is not settled by an echo carrying a field, as on main;
/// its own echo, as typed, settles it.
#[test]
fn a_backend_never_typed_the_field_is_matched_as_on_main() {
    let (_scratch, s) = rig("ctx-grok-receipt", Backend::Grok);
    read_footer(&s, Backend::Grok);
    assert!(deliver_with(&s, "dev", "t", LINE, 0, "", || None));
    let typed = as_typed(Backend::Grok, LINE);
    assert_eq!(super::typed(), [typed.clone()], "no field");
    assert!(!record_prompt(&s, "dev", &typed.replacen("21:12]", "21:12 ctx 9%]", 1)), "main's answer: not this row's echo");
    assert!(record_prompt(&s, "dev", &typed));
    assert_eq!(pending(&s, "dev"), 0);
}

#[test]
fn no_reading_no_field() {
    let (_scratch, s) = rig("ctx-none", Backend::Codex);
    assert!(deliver_with(&s, "dev", "t", LINE, 0, "", || None));
    assert_eq!(typed(), [as_typed(Backend::Codex, LINE)]);
}

#[test]
fn a_held_batch_carries_it_once_and_a_line_after_a_team_context_after_its_stamp() {
    let (_scratch, s) = rig("ctx-batch", Backend::Claude);
    busy(&s, "dev");
    deliver_as(&s, "dev", "t", "[tmm chat 12:00] lead: @dev one", "", true);
    deliver_as(&s, "dev", "t", "[tmm chat 12:01] lead: @dev two", "", true);
    read_footer(&s, Backend::Claude);
    end(&s, "dev");
    flush_at(&s, "dev", "t");
    assert_eq!(typed(), ["[tmm chat 12:00 ctx 54%] lead: @dev one\n\n[tmm chat 12:01] lead: @dev two"], "one submission, one figure");
    let (_scratch, c) = rig("ctx-context", Backend::Claude);
    read_footer(&c, Backend::Claude);
    let context = "[tmm team context — background]\n[12-11 21:06] a -> @b: x\n[/tmm team context]\n\n";
    assert!(deliver_with(&c, "dev", "t", &format!("{context}{LINE}"), context.len(), "", || None));
    assert_eq!(typed(), [format!("{context}[tmm chat 2026-12-11 21:12 ctx 54%] lead: @dev go")]);
}

/// Ruling 258-2 (5) and leader's note 13 (a): every edge that makes the reading another conversation's forgets it.
/// A start through `begin_start` is also how an agent removed and added again under the same name starts
/// (spawn.rs's `begin_start`): the text its first line is typed with carries no field.
#[test]
fn a_start_a_session_start_and_a_typed_command_forget_the_reading() {
    let edges: [(&str, &dyn Fn(&str)); 4] = [
        ("a start (restart, spawn, a name added again)", &|s| { begin_start(s, "dev", Some(Backend::Claude)).unwrap(); }),
        ("a SessionStart hook after a compaction", &|s| command_session_started(s, "dev", Some("compact"), None)),
        ("a SessionStart hook of a new start", &|s| command_session_started(s, "dev", Some("startup"), None)),
        ("a /command typed at the idle edge", &|s| {
            busy(s, "dev");
            end(s, "dev");
            command_when_idle(s, "dev", "t", "/compact", "m0", "human").unwrap();
            assert_eq!(typed(), ["/compact"], "typed verbatim, with no field");
        }),
    ];
    for (i, (what, edge)) in edges.into_iter().enumerate() {
        let (_scratch, s) = rig(&format!("ctx-edge{i}"), Backend::Claude);
        read_footer(&s, Backend::Claude);
        assert_eq!(vitals::context_reading(&s, "dev"), Some(54), "{what}: the control holds a reading");
        edge(&s);
        assert_eq!(vitals::context_reading(&s, "dev"), None, "{what}");
        assert_eq!(typed_form(&s, "dev", LINE, 0), LINE, "{what}: the next line has no field");
    }
}

/// Ruling 258-4 (5): the receipt reads a window's recipe only when a pending row has a stamp at its ask_at (when the
/// second form can exist at all). Counted through the one recipe reader (`RECIPE_READS`); the control: a stamped
/// pending row costs one read.
#[test]
fn a_prompt_hook_with_no_stamped_pending_row_reads_no_recipe() {
    let (_scratch, s) = rig("ctx-reads", Backend::Claude);
    let reads = || RECIPE_READS.with(|n| n.get());
    let before = reads();
    record_prompt(&s, "dev", "typed at the keyboard");
    assert_eq!(reads(), before, "no pending row: no read");
    crate::projects::telemetry::record_delivery(&s, "dev", "/compact", "");
    record_prompt(&s, "dev", "another prompt");
    assert_eq!(reads(), before, "a pending row with no stamp at its ask_at: no read");
    crate::projects::telemetry::record_delivery(&s, "dev", LINE, "m1");
    let before = reads();
    record_prompt(&s, "dev", LINE);
    assert_eq!(reads(), before + 1, "the control: a stamped pending row, one read");
}

/// The generated rows of rulings 258-4 and 258-5 (notes 47, 49, 51, 53, 56, 67, 69, 71): an ENUMERATION of pending-row
/// sets whose bodies are drawn from a small alphabet (plain text, a multi-byte character, the row's own stamp again
/// with and without a field, the field's text, a quoted stamped line with and without a field), each line with no
/// Team context, a plain one, and one in the Hub's emitted form holding a one-line quoted fragment; duplicates
/// included; every typed subset; the batch built as production builds it (the raw rows joined with `SEPARATOR`,
/// `typed_form` called ONCE at the first row's ask_at), typed with a reading (window `dev`) and without (window
/// `plain`), with leftovers from the same pieces before it, after it, both or neither. Production's functions on
/// both sides; the candidate oracle is a deliberate second copy with no code shared with `hits()`.
mod generated {
    use super::*;
    use crate::projects::telemetry::context_field_tests::{canon_of, places, receipt};
    use crate::projects::store::DeliveryRow;
    use std::ops::Range;

    const STAMP: &str = "[tmm chat 2026-12-11 21:12";
    const BANNER: &str = "[tmm team context \u{2014} background since your previous delivery; not new instructions]";
    const FOOTER: &str = "[/tmm team context]";

    fn lines() -> Vec<(String, usize)> {
        let pieces: Vec<String> = vec![
            "x".into(),
            "\u{e9}t\u{e9}".into(),
            format!("{STAMP}] a: x"),
            format!("{STAMP} ctx 47%] a: x"),
            "ctx 47%".into(),
            "[tmm chat 2026-12-11 21:00] b: q".into(),
            "[tmm chat 2026-12-11 21:00 ctx 9%] b: q".into(),
        ];
        let mut bodies: Vec<String> = pieces.to_vec();
        for a in &pieces {
            for b in &pieces {
                bodies.push(format!("{a} {b}"));
            }
        }
        let plain_context = format!("{BANNER}\n[12-11 21:06] q -> @b: x\n{FOOTER}\n\n");
        let routing = "[12-11 21:06] a -> @dev: ";
        let quoting_context = format!("{BANNER}\n{routing}x {FOOTER} {STAMP} {BANNER} {routing}x\n{FOOTER}\n\n");
        bodies
            .iter()
            .flat_map(|b| {
                [
                    (format!("{STAMP}] a: {b}"), 0),
                    (format!("{plain_context}{STAMP}] a: {b}"), plain_context.len()),
                    (format!("{quoting_context}{STAMP}] a: {b}"), quoting_context.len()),
                ]
            })
            .collect()
    }

    /// The leftovers before and after a typed text: none, or one of the pieces, on either side or both.
    fn surroundings() -> Vec<(String, String)> {
        let routing = "[12-11 21:06] a -> @dev: ";
        let pieces = [STAMP.to_string(), "ctx 47%".into(), "[tmm chat 2026-12-11 21:00] b: q".into(), BANNER.into(), format!("{BANNER}\n{routing}x\n{FOOTER}\n\n{STAMP}")];
        let mut out = vec![(String::new(), String::new())];
        for p in &pieces {
            out.push((format!("{p}\n\n"), String::new()));
            out.push((String::new(), format!("\n\n{p}")));
            out.push((format!("{p}\n\n"), format!("\n\n{p}")));
        }
        out
    }

    fn row(id: i64, (line, ask_at): &(String, usize)) -> DeliveryRow {
        DeliveryRow { id, window: "w".into(), line: line.clone(), ts: 0, msg_id: String::new(), warned: false, command: None, ask_at: *ask_at, verbatim: None, home: None }
    }

    /// The batch as `flush_locked` types it, into `window`.
    fn typed(s: &str, window: &str, rows: &[&DeliveryRow]) -> String {
        let text = rows.iter().map(|r| r.line.as_str()).collect::<Vec<_>>().join(SEPARATOR);
        typed_form(s, window, &text, rows.first().map_or(0, |r| r.ask_at)).into_owned()
    }

    /// The doc's named limit, ONE class with ONE label (ruling 258-4, note 53), made with the door's own function:
    /// the pending rows whose line, as the door would type it with some figure, stands in `text` (a body's quote).
    /// The figures are the ones `text` holds after a `ctx`; every other figure cannot stand in it.
    fn quoted(rows: &[DeliveryRow], text: &str) -> Vec<i64> {
        let c = canon_of(text);
        let figures: Vec<u8> = c
            .match_indices("ctx")
            .filter_map(|(i, _)| {
                let digits: String = c[i + 3..].chars().take_while(|d| d.is_ascii_digit()).collect();
                (c[i + 3 + digits.len()..].starts_with('%')).then(|| digits.parse::<u8>().ok()).flatten()
            })
            .collect();
        rows.iter()
            .filter(|r| figures.iter().any(|&f| c.contains(&canon_of(&crate::projects::delivery::context_field::with_field(&r.line, r.ask_at, Some(f))))))
            .map(|r| r.id)
            .collect()
    }

    /// THE ORACLE'S CANDIDATES (ruling 258-5 (3)), a deliberate second copy: at EVERY byte offset of the echo's
    /// canon, a plain byte comparison with the row's stored line, and with its second form read as the row's text up
    /// to its own stamp's bracket (the place from the door's `stamp_close` at its ask_at), then `ctx`, one to three
    /// digits, `%`, then the rest, for EVERY spelling the receipt admits (any 1-3 digits). Byte slices only: no
    /// string is indexed inside a character.
    fn oracle_candidates(r: &DeliveryRow, echo: &[u8]) -> Vec<Range<usize>> {
        let line = canon_of(&r.line).into_bytes();
        let head = crate::projects::delivery::context_field::stamp_close(&r.line, r.ask_at).map(|close| canon_of(&r.line[..close]).len());
        let mut out = Vec::new();
        for b in 0..echo.len() {
            if echo[b..].starts_with(&line) {
                out.push(b..b + line.len());
            }
            let Some(h) = head else { continue };
            let (stamp, rest) = line.split_at(h);
            if !echo[b..].starts_with(stamp) || !echo[b + h..].starts_with(b"ctx") {
                continue;
            }
            for digits in 1..=3 {
                let field = &echo[b + h + 3..];
                if field.len() > digits && field[..digits].iter().all(u8::is_ascii_digit) && field[digits] == b'%' && field[digits + 1..].starts_with(rest) {
                    out.push(b..b + h + 3 + digits + 1 + rest.len());
                }
            }
        }
        out.sort_by_key(|c| (c.start, c.end));
        out
    }

    /// The largest number of pairwise disjoint ranges among `c`, by exhaustive search (each one in or out).
    fn most_disjoint(c: &[Range<usize>], from: usize, taken: &mut Vec<Range<usize>>) -> usize {
        if from == c.len() {
            return taken.len();
        }
        let without = most_disjoint(c, from + 1, taken);
        if taken.iter().all(|t| t.end <= c[from].start || c[from].end <= t.start) {
            taken.push(c[from].clone());
            let with = most_disjoint(c, from + 1, taken);
            taken.pop();
            return with.max(without);
        }
        without
    }

    /// (3)(a)-(d) for every row of a case: the product's candidate list IS the oracle's, range for range; its kept
    /// list is pairwise disjoint and unique, every one a candidate, and as large as the oracle's maximum.
    fn check_places(rows: &[DeliveryRow], echo: &str) -> usize {
        let c = canon_of(echo);
        for r in rows {
            let (mut candidates, kept) = places(r, &c, true);
            candidates.sort_by_key(|h| (h.start, h.end));
            let want = oracle_candidates(r, c.as_bytes());
            assert_eq!(candidates, want, "(a) the candidate list: {:?} in {echo:?}", r.line);
            assert!(want.len() <= 16, "small cases only: {}", want.len());
            assert!(kept.windows(2).all(|w| w[0].end <= w[1].start), "(b) disjoint, unique: {kept:?}");
            assert!(kept.iter().all(|k| want.contains(k)), "(b) every kept range a candidate");
            assert_eq!(kept.len(), most_disjoint(&want, 0, &mut Vec::new()), "(b) the oracle's maximum: {:?} in {echo:?}", r.line);
        }
        rows.len()
    }

    #[derive(Default)]
    struct Counts {
        cases: usize,
        exact: usize,
        ambiguous: usize,
        named: usize,
        oracle: usize,
        loose: usize,
    }

    /// G1, G2, the classes and the oracle for one typed batch inside its leftovers.
    fn check_case(rows: &[DeliveryRow], chosen: &[&DeliveryRow], (with_typed, without_typed): (&str, &str), (before, after): (&str, &str), n: &mut Counts, what: &str) {
        let (with, without) = (format!("{before}{with_typed}{after}"), format!("{before}{without_typed}{after}"));
        let (left, right) = (receipt(rows, &with, true), receipt(rows, &without, false));
        let ids = |hits: &[(i64, Option<Range<usize>>)], skip: &[i64]| hits.iter().map(|h| h.0).filter(|id| !skip.contains(id)).collect::<Vec<_>>();
        n.cases += 1;
        n.oracle += check_places(rows, &with);
        let quotes = quoted(rows, &without);
        if !quotes.is_empty() {
            // The named limit: gate true settles the quoted line, one receipt per quoted place; the rest is main's.
            n.named += 1;
            let line_of = |id: &i64| rows.iter().find(|r| r.id == *id).map(|r| r.line.clone());
            let settles = |hits: &[(i64, Option<Range<usize>>)]| quotes.iter().all(|q| hits.iter().any(|h| line_of(&h.0) == line_of(q)));
            assert!(settles(&left), "G1 named limit: {what}: {without:?}");
            assert_eq!(ids(&left, &quotes), ids(&right, &quotes), "G1 outside the quoted rows: {what}");
            let g_true = receipt(rows, &without, true);
            assert!(settles(&g_true), "G2 named limit: {what}");
            assert_eq!(ids(&g_true, &quotes), ids(&right, &quotes), "G2 outside the quoted rows: {what}");
            return;
        }
        // (G1) gate true on (before + typed WITH a reading + after) == gate false on (before + typed WITHOUT + after),
        // every row compared (board #279: with no cut side the class 'loose', an untyped row settled because its line
        // holds the whole echo, is gone; counted by the RESULT, on both gates, and asserted empty).
        let typed_ids: Vec<i64> = chosen.iter().map(|r| r.id).collect();
        let placeless = |id: i64, text: &str, gate: bool| rows.iter().any(|r| r.id == id && places(r, &canon_of(text), gate).0.is_empty());
        let loose = |hits: &[(i64, Option<Range<usize>>)], text: &str, gate: bool| hits.iter().any(|h| !typed_ids.contains(&h.0) && placeless(h.0, text, gate));
        n.loose += usize::from(loose(&left, &with, true) || loose(&right, &without, false));
        assert_eq!(ids(&left, &[]), ids(&right, &[]), "G1 ids: {what}: {with:?}");
        // (G2) 'no field' by construction: the text typed with no reading.
        let g_true = receipt(rows, &without, true);
        assert_eq!(ids(&g_true, &[]), ids(&right, &[]), "G2 ids: {what}: {without:?}");
        // Exactly the typed rows, each once, each span its own typed line, where that is true of main: no duplicate,
        // no other pending line standing inside the text.
        let distinct = rows.iter().all(|a| rows.iter().filter(|b| b.line == a.line).count() == 1);
        let inside = rows.iter().any(|r| !typed_ids.contains(&r.id) && canon_of(&without).contains(&canon_of(&r.line)));
        if !(distinct && !inside) {
            n.ambiguous += 1;
            return;
        }
        n.exact += 1;
        assert_eq!(ids(&left, &[]), typed_ids, "exactly the typed rows: {what}");
        let field = with_typed.len() - without_typed.len();
        let mut at = before.len();
        let own: Vec<String> = chosen
            .iter()
            .enumerate()
            .map(|(k, r)| {
                let len = r.line.len() + if k == 0 { field } else { 0 };
                let own = with[at..at + len].to_string();
                at += len + SEPARATOR.len();
                own
            })
            .collect();
        // Its own typed line wherever main names a span (main's non-overlapping search can miss a second place of a
        // line that repeats its stamp, and then names none; there this side names the row's own line or none).
        for ((((_, sp), (_, main_sp)), (_, g_sp)), own) in left.iter().zip(&right).zip(&g_true).zip(&own) {
            let mine = sp.clone().map(|sp| with[sp].to_string());
            assert!(mine.as_ref() == Some(own) || (main_sp.is_none() && mine.is_none()), "each span its own typed line: {what}: {mine:?}");
            if main_sp.is_some() {
                assert_eq!(g_sp, main_sp, "G2 spans: {what}");
            }
        }
    }

    /// G1, G2 and the oracle over every generated set and typed subset; the leftovers over every single row and the
    /// pairs of every fourth line.
    #[test]
    fn main_through_the_door_is_the_oracle_for_every_generated_case() {
        let (scratch, s) = rig("ctx-gen", Backend::Claude);
        agent_with_recipe(&scratch, &s, "plain", Backend::Claude.name(), "queue");
        read_footer(&s, Backend::Claude);
        assert!(typed_form(&s, "dev", LINE, 0).contains(" ctx 54%]") && !typed_form(&s, "plain", LINE, 0).contains(" ctx "), "the two windows");
        let lines = lines();
        let surroundings = surroundings();
        let mut sets: Vec<(Vec<usize>, bool)> = Vec::new();
        for i in 0..lines.len() {
            sets.push((vec![i], true));
            for j in i..lines.len() {
                sets.push((vec![i, j], i % 4 == 0 && j % 4 == 0));
            }
        }
        let few: Vec<usize> = (0..lines.len()).step_by(9).collect();
        for (k, &i) in few.iter().enumerate() {
            for &j in &few[k..] {
                for &l in &few[k..] {
                    sets.push((vec![i, j, l], false));
                }
            }
        }
        let mut n = Counts::default();
        for (set, around) in &sets {
            let rows: Vec<_> = set.iter().enumerate().map(|(k, &l)| row(k as i64 + 1, &lines[l])).collect();
            for mask in 1u32..(1 << rows.len()) {
                let chosen: Vec<&DeliveryRow> = rows.iter().enumerate().filter(|(k, _)| mask & (1 << k) != 0).map(|(_, r)| r).collect();
                let (with, without) = (typed(&s, "dev", &chosen), typed(&s, "plain", &chosen));
                assert!(with.contains(" ctx 54%]"), "{with:?}");
                let around: &[(String, String)] = if *around { &surroundings } else { &surroundings[..1] };
                for (before, after) in around {
                    check_case(&rows, &chosen, (&with, &without), (before, after), &mut n, &format!("set {set:?} mask {mask} before {before:?} after {after:?}"));
                }
            }
        }
        eprintln!(
            "[258-gen] cases {}: exact {}, main's ambiguity {}, #279's loose class {} (must be 0), the named quote limit {}; oracle rows {}",
            n.cases, n.exact, n.ambiguous, n.loose, n.named, n.oracle
        );
        assert!(n.cases > 50_000 && n.exact > 0 && n.ambiguous > 0 && n.named > 0, "{} {} {} {}", n.cases, n.exact, n.ambiguous, n.named);
        assert_eq!(n.loose, 0, "no untyped row settled without a place of its line in the text, on either gate (#279)");
    }

    /// (G-cut) the cut table over the GENERATED lines, after each leftover, flipped by board #279 (ruling 279-1
    /// (4)(i)): every PROPER cut of the text typed with the field, and of the text typed without it at the mapped
    /// place, settles exactly the pending rows that stand WHOLE in the cut, in either form, as the brute-force
    /// oracle finds them (no code shared with the receipt): never the row it is a cut of.
    #[test]
    fn every_proper_cut_of_every_generated_line_settles_only_what_stands_whole_in_it() {
        let (scratch, s) = rig("ctx-gencut", Backend::Claude);
        agent_with_recipe(&scratch, &s, "plain", Backend::Claude.name(), "queue");
        read_footer(&s, Backend::Claude);
        let other = row(9, &("[tmm chat 2026-12-11 21:13] qa: @dev other".to_string(), 0));
        let befores: Vec<String> = surroundings().into_iter().map(|(b, _)| b).filter(|b| !b.is_empty()).chain([String::new()]).collect();
        let (mut cuts, mut whole_inside) = (0, 0);
        for (k, line) in lines().into_iter().enumerate() {
            let r = row(1, &line);
            let (with, without) = (typed(&s, "dev", &[&r]), typed(&s, "plain", &[&r]));
            let close = crate::projects::delivery::context_field::stamp_close(&without, line.1).unwrap();
            let field = with.len() - without.len();
            let rows = [r.clone(), other.clone()];
            let before = &befores[k % befores.len()];
            for cut in (0..with.len()).filter(|i| with.is_char_boundary(*i)) {
                let plain = if cut <= close { cut } else if cut <= close + field { close } else { cut - field };
                let (w, p) = (format!("{before}{}", &with[..cut]), format!("{before}{}", &without[..plain]));
                let ids = |text: &str, gate| receipt(&rows, text, gate).into_iter().map(|h| h.0).collect::<Vec<_>>();
                let whole_in = |r: &DeliveryRow, text: &str, gate: bool| {
                    if gate { !oracle_candidates(r, canon_of(text).as_bytes()).is_empty() } else { canon_of(text).contains(&canon_of(&r.line)) }
                };
                let stand = |text: &str, gate: bool| rows.iter().filter(|r| whole_in(r, text, gate)).map(|r| r.id).collect::<Vec<_>>();
                assert_eq!(ids(&w, true), stand(&w, true), "cut {cut} of {w:?}");
                assert_eq!(ids(&p, false), stand(&p, false), "its plain cut {plain} of {p:?}");
                assert!(!ids(&w, true).contains(&1) && !ids(&p, false).contains(&1), "never the row it is a cut of: {w:?}");
                whole_inside += usize::from(!stand(&w, true).is_empty());
                cuts += 1;
            }
            assert_eq!(ids_of(&rows, &with, true), [1], "the whole typed line settles its row: {with:?}");
        }
        eprintln!("[279-gen-cut] proper cuts {cuts}, of which a pending line stands whole in {whole_inside}");
        assert!(cuts > 10_000, "{cuts}");
        fn ids_of(rows: &[DeliveryRow], text: &str, gate: bool) -> Vec<i64> {
            receipt(rows, text, gate).into_iter().map(|h| h.0).collect()
        }
    }

    /// Validator's probe on 1bce6bc8 (note 66), as a literal row: a Team row whose context block in the Hub's form
    /// quotes a footer, its stamp's opening, the banner and a routing line, after a composer's leftover that repeats
    /// the block's opening. Main settles it at 161..494 unfielded; the fielded text at 161..502 (red at 1bce6bc8: []).
    #[test]
    fn a_team_line_after_a_leftover_that_repeats_its_opening_is_settled() {
        let (_scratch, s) = rig("ctx-v2-open", Backend::Claude);
        let head = LINE.strip_suffix("] lead: @dev go").unwrap();
        let routing = "[12-11 21:06] a -> @dev: ";
        let repeat = format!("{BANNER}\n{routing}x\n{FOOTER}\n\n{head}");
        let body = format!("x {FOOTER} {head} {BANNER} {routing}x");
        let prefix = format!("{BANNER}\n{routing}{body}\n{FOOTER}\n\n");
        let line = format!("{prefix}{LINE}");
        let rows = [row(1, &(line.clone(), prefix.len()))];
        let plain = typed_form(&s, "dev", &line, prefix.len()).into_owned();
        read_footer(&s, Backend::Claude);
        let fielded = typed_form(&s, "dev", &line, prefix.len()).into_owned();
        let before = format!("{repeat}\n\n");
        assert_eq!(receipt(&rows, &format!("{before}{plain}"), false), [(1, Some(161..494))], "main's answer");
        assert_eq!(receipt(&rows, &format!("{before}{fielded}"), true), [(1, Some(161..502))]);
    }
}

/// Board #279 (ruling 279-1 (4)): the receipt has no cut side. An echo that is a proper part of a pending line proves
/// the agent received a part, or a person typed it: it settles nothing, the prompt is recorded as a person's with its
/// row, and the line is swept and reported once. A line that arrives whole settles in every dress, as before.
mod no_cut_side {
    use super::*;

    const ASK: &str = "[tmm chat 2026-12-12 09:00] lead: @dev check the build";

    /// `line` from `lead`, pending, naming a room message; the session and its room.
    fn owed_line(tag: &str, line: &str) -> (String, String) {
        telemetry::PERSIST_IN_TEST.with(|p| p.set(true));
        let s = setup(tag);
        let room = crate::projects::rooms::session_room(&s).unwrap();
        let id = uuid::Uuid::new_v4().to_string();
        crate::projects::rooms::post_routed_as(&room, &id, "lead", "@dev check the build", &["dev".to_string()]).unwrap();
        assert!(deliver_with(&s, "dev", "t", line, 0, &id, || None));
        assert_eq!(pending(&s, "dev"), 1);
        (s, room)
    }
    fn owed(tag: &str) -> (String, String) {
        owed_line(tag, ASK)
    }
    fn unconfirmed_lines(room: &str) -> usize {
        let page = crate::projects::rooms::history_page(room, None, 1000);
        page["messages"].as_array().unwrap().iter().filter(|m| m["body"].as_str().unwrap_or("").starts_with("[tmm] unconfirmed")).count()
    }
    /// The turn the person's prompt opened ends. The row's ack clock then runs from that end (pinned in telemetry's
    /// tests, `every_overdue_line_is_reported_not_just_the_first`), so no sweep reports it yet; the store's activity
    /// clock never runs backwards, so a test cannot date that end 45 s ago. What the sweep does with a row still owed
    /// past its window is its ordinary path, below with no turn in between.
    fn the_turn_ends(s: &str) {
        end(s, "dev");
        assert!(report_unconfirmed(s).is_empty(), "the clock runs from the turn's end");
        assert_eq!(pending(s, "dev"), 1, "still owed");
    }
    fn last_prompt(s: &str) -> telemetry::ActivityEvent {
        telemetry::recent_events(s, 0).into_iter().filter(|e| e.kind == "prompt").last().unwrap()
    }

    /// (ii) the red at the store, and (iii) that row carried to its end once: the part's turn ends with the row still
    /// owed, and a row owed past its window is swept and reported once, one room line, the sender told once.
    #[test]
    fn a_part_of_a_pending_line_settles_nothing_and_the_line_is_reported_once() {
        let less_one = &ASK[..ASK.len() - 1];
        for (k, part) in ["c", "build", "[tmm chat", less_one].into_iter().enumerate() {
            let (s, _) = owed(&format!("nocut-{k}"));
            let out = telemetry::record_prompt_outcome(&s, "dev", part, None, None);
            assert!(!out.acked, "{part:?}: no receipt");
            assert!(out.row.is_some(), "{part:?}: the prompt is recorded, its turn edge kept");
            assert_eq!(last_prompt(&s).via, "local", "{part:?}: a person's prompt");
            assert_eq!(pending(&s, "dev"), 1, "{part:?}: the line is still owed");
            the_turn_ends(&s);
        }
        let (s, room) = owed("nocut-sweep");
        telemetry::backdate_deliveries_for_test(&s, 50);
        let reports = report_unconfirmed(&s);
        assert_eq!(reports.len(), 1, "swept and reported");
        assert_eq!(senders_to_tell(&reports).keys().copied().collect::<Vec<_>>(), vec!["lead"], "the sender told once");
        assert!(report_unconfirmed(&s).is_empty(), "once");
        assert_eq!(unconfirmed_lines(&room), 1, "one room line");
    }

    /// (iv) a many-line line submitted in pieces (the first a prefix): nothing settles, and when the pieces' turn ends the
    /// line is still owed with no room line yet. The report of a row owed past its window is the second half of
    /// `a_part_of_a_pending_line_settles_nothing_and_the_line_is_reported_once`.
    #[test]
    fn a_line_submitted_in_pieces_settles_nothing() {
        let line = format!("{ASK}\nsecond line\nthird line");
        let (s, room) = owed_line("nocut-pieces", &line);
        for piece in line.split('\n') {
            assert!(!record_prompt(&s, "dev", piece), "{piece:?}");
        }
        assert_eq!(pending(&s, "dev"), 1);
        the_turn_ends(&s);
        assert_eq!(unconfirmed_lines(&room), 0);
    }

    /// (v) what must not change: the line whole settles in every dress, and a part's stamp still opens the reply edge.
    #[test]
    fn a_whole_line_settles_in_every_dress_and_a_part_still_names_its_sender() {
        let dresses = [ASK.to_string(), ASK.replace(' ', "\n"), format!("<user_query>\n{ASK}\n</user_query>"), format!("a person's words {ASK}")];
        for (k, echo) in dresses.iter().enumerate() {
            let (s, _) = owed(&format!("nocut-dress-{k}"));
            assert!(record_prompt(&s, "dev", echo), "{echo:?}");
            assert_eq!(pending(&s, "dev"), 0);
        }
        let (scratch, c) = rig("nocut-team", Backend::Claude);
        let _ = &scratch;
        read_footer(&c, Backend::Claude);
        let context = "[tmm team context — background]\n[12-12 08:58] a -> @b: x\n[/tmm team context]\n\n";
        assert!(deliver_with(&c, "dev", "t", &format!("{context}{ASK}"), context.len(), "", || None));
        let typed_line = typed().pop().unwrap();
        assert!(typed_line.contains(" ctx 54%]"), "the field typed");
        assert!(record_prompt(&c, "dev", &typed_line), "a Team row with its context and the field");
        assert_eq!(pending(&c, "dev"), 0);
        let (s, _) = owed("nocut-edge");
        record_prompt(&s, "dev", &ASK[..ASK.len() - 6]);
        assert_eq!(last_prompt(&s).requesters, Some(vec!["lead".to_string()]), "the reply edge comes from the prompt");
    }

    /// (vi) a person's prompt that wins no row deletes the oldest idle command row, as every such prompt does.
    #[test]
    fn a_part_that_wins_no_row_retires_the_idle_command_as_any_person_prompt_does() {
        let (s, _) = owed("nocut-cmd");
        assert!(telemetry::record_command_delivery(&s, "dev", "compact", "m-cmd").is_some());
        let commands = || crate::projects::with_store(|st| st.pending_deliveries(&s, Some("dev"))).unwrap().into_iter().filter(|r| r.command.is_some()).count();
        assert_eq!(commands(), 1);
        assert!(!record_prompt(&s, "dev", "c"));
        assert_eq!(commands(), 0, "the command echoed nothing");
        assert_eq!(pending(&s, "dev"), 1, "the chat line is still owed");
    }
}
