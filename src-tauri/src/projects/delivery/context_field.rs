//! The context field (board #258, rulings 258-1 and 258-2): the line typed into an agent's pane carries THAT
//! agent's own last known context usage beside the time, `[tmm chat 2026-12-11 21:12 ctx 47%] lead: …`. It is added
//! here, at typing (`typed_form`), never to the row, the room message or the feed's warnings, and the receipt's
//! canon drops it again (`telemetry::canon`), so a row still settles on its echo. ASCII and the word first: a middle
//! dot is the segment separator of four footers' parsers, and `47% ctx` is kiro's and claude's own footer shape.

use std::borrow::Cow;

/// The field's text for a reading, the space before it included: ` ctx 47%`.
pub(crate) fn field(pct: u8) -> String {
    format!(" ctx {pct}%")
}

/// `text` with the field after the stamp of its stamped line, which starts at `ask_at` (after a Team context, 0 when
/// nothing leads it): before the stamp's own `]`, on the stamp's line. Unchanged without a reading, and for a text
/// that does not have a `[tmm chat ` stamp at `ask_at` (nothing to sit beside). Once per typed text: a combined
/// prompt's first stamped line carries it, the lines after it do not (one submission, one figure). Pure.
pub(super) fn with_field(text: &str, ask_at: usize, pct: Option<u8>) -> Cow<'_, str> {
    match (pct, stamp_close(text, ask_at)) {
        (Some(pct), Some(at)) => Cow::Owned(format!("{}{}{}", &text[..at], field(pct), &text[at..])),
        _ => Cow::Borrowed(text),
    }
}

/// Where the field goes in `text`: the byte index of the closing `]` of the stamp that starts at `ask_at`, on the
/// stamp's own line; `None` when no `[tmm chat ` stamp starts there. The ONE answer for where the door writes the
/// field and where the receipt looks for it (`telemetry::canon::row_form`, ruling 258-3 (ii)).
pub(crate) fn stamp_close(text: &str, ask_at: usize) -> Option<usize> {
    let stamped = text.get(ask_at..).filter(|s| s.starts_with("[tmm chat "))?;
    stamped.split('\n').next().unwrap_or_default().find(']').map(|close| ask_at + close)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_field_goes_before_the_stamps_own_bracket_after_a_context_and_only_once() {
        let line = "[tmm chat 2026-12-11 21:12] lead: @dev go";
        assert_eq!(with_field(line, 0, Some(47)), "[tmm chat 2026-12-11 21:12 ctx 47%] lead: @dev go");
        assert_eq!(with_field(line, 0, Some(0)), "[tmm chat 2026-12-11 21:12 ctx 0%] lead: @dev go");
        assert_eq!(with_field(line, 0, None), line, "no reading, no field");
        let combined = "[tmm chat 12:00] lead: @dev one\n\n[tmm chat 12:01] lead: @dev two";
        assert_eq!(with_field(combined, 0, Some(9)), "[tmm chat 12:00 ctx 9%] lead: @dev one\n\n[tmm chat 12:01] lead: @dev two");
        let context = "[tmm team context — background]\n[12-11 21:06] a -> @b: x\n[/tmm team context]\n\n";
        let typed = format!("{context}{line}");
        assert_eq!(with_field(&typed, context.len(), Some(47)), format!("{context}[tmm chat 2026-12-11 21:12 ctx 47%] lead: @dev go"));
        assert_eq!(with_field(&typed, 0, Some(47)), typed, "a context's own rows are never stamped with it");
    }

    #[test]
    fn a_text_with_no_stamp_at_ask_at_is_typed_as_it_is() {
        for text in ["/compact", "continue", "[tmm] restarted", "[tmm chat no bracket on this line\n]", "x [tmm chat 12:00] y"] {
            assert_eq!(with_field(text, 0, Some(47)), text, "{text:?}");
        }
        assert_eq!(with_field("ab", 9, Some(47)), "ab", "an ask_at past the end");
    }

    /// Ruling 258-2 (6)'s source row: the field's own text is not a context segment the footers' shared parser takes.
    #[test]
    fn the_fields_text_is_not_a_context_segment() {
        for pct in [0, 9, 47, 100] {
            let f = field(pct);
            assert_eq!(crate::projects::vitals::context_pct(&f), None, "{f:?}");
            for word in f.split_whitespace() {
                assert_eq!(crate::projects::vitals::context_pct(word), None, "{word:?}");
            }
            assert!(f.is_ascii() && !f.contains('\u{b7}'), "ASCII, no middle dot: {f:?}");
        }
    }
}
