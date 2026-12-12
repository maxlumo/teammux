//! The receipt's canon (board #258): the form a delivered row's line and its echo are compared in, moved out of
//! telemetry.rs, which is over code-quality.md's 2000-line limit. ONE definition for both sides: all whitespace
//! removed and `＠` read as `@`, nothing else (ruling 258-3 (a)). The context field the door types is not in it: it
//! is recognised per ROW, only where the door writes it (`RowForm`, ruling 258-3 (b)).

/// The canon of `s`, and for each of its bytes the byte range in `s` of the
/// character it came from — how a match in the canon is found again in the
/// echo itself.
pub(super) fn canon_with_origin(s: &str) -> (String, Vec<(usize, usize)>) {
    let mut canon = String::with_capacity(s.len());
    let mut origin = Vec::with_capacity(s.len());
    for (i, c) in s.char_indices().filter(|(_, c)| !c.is_whitespace()) {
        let k = canon_char(c);
        canon.push(k);
        origin.extend(std::iter::repeat_n((i, i + c.len_utf8()), k.len_utf8()));
    }
    (canon, origin)
}

/// The canon alone (`canon_with_origin`'s text, the one definition). The
/// delivery-receipt containment match runs on THIS form — see `record_prompt`
/// for why anything gentler lost multi-line messages: byte-exact lost them to
/// newline→space, squash-to-one-space lost them to newline→NOTHING (tmux
/// dropped the byte).
pub(super) fn strip_ws(s: &str) -> String {
    canon_with_origin(s).0
}

/// `＠` reads as `@` in the receipt's form (board #436): a kiro delivery is
/// TYPED with every `@` as `＠` (`delivery::typed_form`, so the CLI's file
/// picker never opens) while its row keeps the line as sent, and the echo
/// must still settle that row. The one place the two spellings meet.
fn canon_char(c: char) -> char {
    if c == '＠' { '@' } else { c }
}

/// A row's line in the canon, and where the delivery door would have written the context field into it (board #258,
/// ruling 258-3): before the closing bracket of the row's OWN stamp, the one at its `ask_at`, placed by the door's
/// own function (`delivery::context_field::stamp_close`). `None` for a row with no stamp there, or for a window
/// whose backend is never typed the field (`Backend::echoes_context_field`, 258-3 (v)): its line has one form only,
/// main's.
pub(super) struct RowForm {
    pub(super) line: String,
    /// The canon length of the line up to the stamp's `]`.
    field_at: Option<usize>,
}

pub(super) fn row_form(line: &str, ask_at: usize, fielded: bool) -> RowForm {
    let field_at = fielded
        .then(|| crate::projects::delivery::context_field::stamp_close(line, ask_at))
        .flatten()
        .map(|close| strip_ws(&line[..close]).len());
    RowForm { line: strip_ws(line), field_at }
}

impl RowForm {
    /// Where the row's line is in `echo` (an echo's canon), in its two forms and no third: as stored, or with the
    /// door's field between its stamp and the stamp's `]`. Returned twice: the KEPT list the row's receipt is
    /// counted from, which holds no two overlapping ranges (ruling 258-4), and THE CANDIDATE LIST: every place
    /// either form stands, which the caller picks a span from (the first no earlier row holds): main's own places
    /// of the stored form and every second-form place by start, then the overlapping places main's search skips;
    /// one list, read as it is by the tests' brute-force oracle (ruling 258-5 (3)). Main's search is
    /// non-overlapping, so where a line repeats its stamp main can name no span for a row it settles; this list can
    /// then name the row's own line (the generated table's one allowed difference from main: a span where main has
    /// none, never another).
    ///
    /// The kept list is the most disjoint candidates: by earliest end, each kept only if it starts at or after the
    /// end of the last kept one, over EVERY place either form stands (overlapping places included). For the stored
    /// form alone this is exactly main's `match_indices` (candidates of one length: earliest end is leftmost start),
    /// so a backend never typed the field counts as on main. With the field, the two forms have different lengths,
    /// and start order under-counted (the generated table, ruling 258-4: two identical rows that repeat their own
    /// stamp, typed together, settled one). A body that holds the row's own stamp again makes the forms overlap
    /// (validator's probe, note 46); one typed line occupies one range, so it is counted once. Which way a doubt
    /// falls (ruling 258-4, note 56): the list cannot under-count the typed lines (it is the largest disjoint set);
    /// it can hold more places than typed lines only where main's can (a body that holds a pending line) and in the
    /// named limit (a body that quotes a pending line as the door types it).
    pub(super) fn hits(&self, echo: &str) -> (Vec<std::ops::Range<usize>>, Vec<std::ops::Range<usize>>) {
        let Some(head) = self.field_at else {
            let hits: Vec<std::ops::Range<usize>> = echo.match_indices(self.line.as_str()).map(|(i, m)| i..i + m.len()).collect();
            return (hits.clone(), hits);
        };
        // ONE scan, at every start (a byte offset of the canon at a character boundary), for BOTH forms (ruling
        // 258-5 (1)): a non-overlapping search of either form can let an earlier place swallow the real one's start
        // (validator's probes, notes 46 and 66).
        let (stamp, tail) = self.line.split_at(head);
        let mut hits: Vec<std::ops::Range<usize>> = Vec::new();
        for (i, _) in echo.char_indices() {
            let at = &echo[i..];
            if at.starts_with(self.line.as_str()) {
                hits.push(i..i + self.line.len());
            }
            if let Some(after) = at.strip_prefix(stamp) {
                if let Some(len) = field_len(after) {
                    if after[len..].starts_with(tail) {
                        hits.push(i..i + head + len + tail.len());
                    }
                }
            }
        }
        // The span order: main's own places of the stored form and every second-form place, by start (so a text
        // with no field picks main's span, and a typed line its own fielded place); then the stored form's
        // overlapping places main's search skips, by start, where main has no span to give.
        let main_places: Vec<std::ops::Range<usize>> = echo.match_indices(self.line.as_str()).map(|(i, m)| i..i + m.len()).collect();
        let (mut spans, extra): (Vec<_>, Vec<_>) = hits.iter().cloned().partition(|h| main_places.contains(h) || h.len() != self.line.len());
        spans.extend(extra);
        hits.sort_by_key(|h| (h.end, h.start));
        let mut kept: Vec<std::ops::Range<usize>> = Vec::with_capacity(hits.len());
        for h in hits {
            if kept.last().is_none_or(|k| k.end <= h.start) {
                kept.push(h);
            }
        }
        (kept, spans)
    }
}

/// How many leading bytes of `s` are the door's whole context field without its space (`ctx`, 1–3 digits, `%`);
/// `None` when `s` does not start with one.
fn field_len(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    if !b.starts_with(b"ctx") {
        return None;
    }
    let digits = b[3..].iter().take(3).take_while(|c| c.is_ascii_digit()).count();
    (digits > 0 && b.get(3 + digits) == Some(&b'%')).then_some(3 + digits + 1)
}
