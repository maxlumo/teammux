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
    assert_eq!(measured, ["claude", "codex", "omp"], "the ctx-echo list (board #258 note 14)");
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
/// recipe. A kiro window's row (kiro answers no) is not settled by an echo carrying a field, as on main; its own
/// echo, as typed, settles it.
#[test]
fn a_backend_never_typed_the_field_is_matched_as_on_main() {
    let (_scratch, s) = rig("ctx-kiro-receipt", Backend::Kiro);
    read_footer(&s, Backend::Kiro);
    assert!(deliver_with(&s, "dev", "t", LINE, 0, "", || None));
    let typed = as_typed(Backend::Kiro, LINE);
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
            command_when_idle(s, "dev", "t", "/compact", "m0").unwrap();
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
        // (G1) gate true on (before + typed WITH a reading + after) == gate false on (before + typed WITHOUT + after).
        // Except main's cut side settling a row that was NOT typed because its line merely holds the whole echo
        // (#279's looseness: the field typed into the echo changes that substring, so the two sides cannot agree on
        // a row no echo carries); those rows are named and left out of the comparison, and counted.
        let typed_ids: Vec<i64> = chosen.iter().map(|r| r.id).collect();
        let holds = |r: &DeliveryRow| canon_of(&r.line).len() > canon_of(&without).len() && canon_of(&r.line).contains(&canon_of(&without));
        let loose: Vec<i64> = rows.iter().filter(|r| !typed_ids.contains(&r.id) && holds(r)).map(|r| r.id).collect();
        n.loose += usize::from(!loose.is_empty());
        assert_eq!(ids(&left, &loose), ids(&right, &loose), "G1 ids: {what}: {with:?}");
        // (G2) 'no field' by construction: the text typed with no reading.
        let g_true = receipt(rows, &without, true);
        assert_eq!(ids(&g_true, &[]), ids(&right, &[]), "G2 ids: {what}: {without:?}");
        // Exactly the typed rows, each once, each span its own typed line, where that is true of main: no duplicate,
        // no other pending line standing inside the text, no pending line holding it all.
        let distinct = rows.iter().all(|a| rows.iter().filter(|b| b.line == a.line).count() == 1);
        let inside = rows.iter().any(|r| !typed_ids.contains(&r.id) && canon_of(&without).contains(&canon_of(&r.line)));
        let holds_all = rows.iter().any(|r| canon_of(&r.line).len() > canon_of(&without).len() && canon_of(&r.line).contains(&canon_of(&without)));
        if !(distinct && !inside && !holds_all) {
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
            "[258-gen] cases {}: exact {}, main's ambiguity {} (of which #279's loose cut side {}), the named quote limit {}; oracle rows {}",
            n.cases, n.exact, n.ambiguous, n.loose, n.named, n.oracle
        );
        assert!(n.cases > 50_000 && n.exact > 0 && n.ambiguous > 0 && n.named > 0 && n.loose > 0, "{} {} {} {}", n.cases, n.exact, n.ambiguous, n.named);
    }

    /// (G-cut) the cut table over the GENERATED lines, after each leftover: every cut of the text typed with the
    /// field answers as the cut of the text typed without it at the mapped place with the gate false (main's
    /// path); a cut that holds only the leftover, as main. Its named class is empty by construction (a single typed
    /// row cannot quote its own typed line, and the fixed second row is never quoted by it); counted to show it.
    #[test]
    fn every_cut_of_every_generated_line_answers_as_main() {
        let (scratch, s) = rig("ctx-gencut", Backend::Claude);
        agent_with_recipe(&scratch, &s, "plain", Backend::Claude.name(), "queue");
        read_footer(&s, Backend::Claude);
        let other = row(9, &("[tmm chat 2026-12-11 21:13] qa: @dev other".to_string(), 0));
        let befores: Vec<String> = surroundings().into_iter().map(|(b, _)| b).filter(|b| !b.is_empty()).chain([String::new()]).collect();
        let (mut cuts, mut named) = (0, 0);
        for (k, line) in lines().into_iter().enumerate() {
            let r = row(1, &line);
            let (with, without) = (typed(&s, "dev", &[&r]), typed(&s, "plain", &[&r]));
            let close = crate::projects::delivery::context_field::stamp_close(&without, line.1).unwrap();
            let field = with.len() - without.len();
            let rows = [r.clone(), other.clone()];
            let before = &befores[k % befores.len()];
            for cut in (0..=with.len()).filter(|i| with.is_char_boundary(*i)) {
                let plain = if cut <= close { cut } else if cut <= close + field { close } else { cut - field };
                let (w, p) = (format!("{before}{}", &with[..cut]), format!("{before}{}", &without[..plain]));
                let ids = |text: &str, gate| receipt(&rows, text, gate).into_iter().map(|h| h.0).collect::<Vec<_>>();
                let quotes = quoted(&rows, &p);
                if quotes.is_empty() {
                    assert_eq!(ids(&w, true), ids(&p, false), "cut {cut} of {w:?}");
                } else {
                    named += 1;
                    assert!(quotes.iter().all(|id| ids(&w, true).contains(id)), "the named limit, cut {cut} of {w:?}");
                }
                cuts += 1;
            }
        }
        eprintln!("[258-gen-cut] cuts {cuts}, the named quote limit {named}");
        assert!(cuts > 10_000, "{cuts}");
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
