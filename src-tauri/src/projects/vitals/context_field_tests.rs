//! Ruling 258-2 (6), the self-feedback witness (board #258): a pane that shows the context field a delivery typed
//! (`[tmm chat <stamp> ctx 47%]`) is read for its FOOTER's figure, never the field's. Per dialect, each measured
//! footer fixture of this repository (the same captures the dialects' own tests read) is given the typed line at
//! EVERY row of the pane, as the CLI paints it (bare, indented, behind its prompt glyph), whole and wrapped at each
//! space of its stamp: no reading is ever the typed figure, and with the line in the scrollback above the footer
//! the reading is the footer's own.
use super::*;
use crate::backends::Backend;

/// A footer fixture per dialect, the agent name the dialect anchors on, and the figure the footer says.
pub(crate) fn footers() -> Vec<(Backend, &'static str, String, u8)> {
    let pane = |rows: &[&str]| rows.iter().map(|r| format!("{r}\n")).collect::<String>();
    let rule = "─".repeat(60);
    vec![
        (Backend::Kiro, "bot", pane(&["────", "bot · claude-opus-5 · ◔ 9%", "/work/p ·", "(main)"]), 9),
        (Backend::Claude, "bot", pane(&["● done", "[CC] · Fable 5.1 · 54% ctx · 108.5K/200K · effort high", "❯ "]), 54),
        (Backend::Codex, "bot", pane(&["• ok", "› Ask Codex to do anything", "", "  openai.gpt-5.6-sol · Context 5% used · /tmp/x", "  ? for shortcuts"]), 5),
        (Backend::Grok, "bot", pane(&["  /work/reports          47K / 500K", "", "  ╭──╮", "  │ ❯ │", "  ╰─ Grok 4.6 (Bedrock) · always-approve ─╯"]), 9),
        (
            Backend::Omp,
            "bot",
            pane(&["╭── π  > ⬢ Fable 5.1 (Bedrock, 1M) · ◒ high > 📁 /work > $0.45 ▶─3%─┃1M───╮", "╰─                            ─╯"]),
            3,
        ),
        (Backend::Pi, "bot", pane(&[" ready", &rule, "", &rule, "/work/p (master)", "↑15k ↓807 2.3%/128k (auto)                    (ust-openai) gpt-6-astra"]), 2),
        (
            Backend::Kimi,
            "bot",
            pane(&["", " ╭──╮", " │ >  │", " ╰──╯", " Never Ask  Kimi K3 on Bedrock thinking  /tmp/ws  master", "                          context: 2% (19.3k/1M)"]),
            2,
        ),
        (Backend::Dsh, "bot", pane(&["dsh › ", "[dsh] · deepseek-flash · ctx 23500/100000"]), 24),
    ]
}

/// The typed line as the pane may show it: behind each prompt glyph, whole, and wrapped at every space of its stamp
/// (a narrow pane breaks a long line where it can).
fn shown_forms() -> Vec<Vec<String>> {
    let line = "[tmm chat 2026-12-11 21:12 ctx 47%] lead: @bot please look";
    let stamp_end = line.find(']').unwrap();
    let mut forms = Vec::new();
    for glyph in ["", "  ", "\u{203a} ", "\u{276f} ", "> ", "\u{2502} "] {
        forms.push(vec![format!("{glyph}{line}")]);
        for (at, _) in line[..stamp_end + 2].match_indices(' ') {
            forms.push(vec![format!("{glyph}{}", &line[..at]), format!("  {}", &line[at + 1..])]);
        }
    }
    forms
}

#[test]
fn a_typed_field_is_never_read_as_the_context_and_the_footer_still_is() {
    let mut cases = 0;
    for (backend, agent, footer, figure) in footers() {
        assert_eq!(backend.sniff(&footer, agent).context_pct, Some(figure), "{backend:?}: the fixture alone reads its figure");
        let rows: Vec<&str> = footer.lines().collect();
        for form in shown_forms() {
            for at in 0..=rows.len() {
                let mut pane: Vec<&str> = rows[..at].to_vec();
                pane.extend(form.iter().map(String::as_str));
                pane.extend(&rows[at..]);
                let read = backend.sniff(&pane.join("\n"), agent).context_pct;
                assert_ne!(read, Some(47), "{backend:?}: the typed figure was read, line at row {at}: {form:?}");
                if at == 0 {
                    assert_eq!(read, Some(figure), "{backend:?}: the line in the scrollback, the footer's figure: {form:?}");
                }
                cases += 1;
            }
        }
    }
    assert!(cases > 8 * shown_forms().len(), "every dialect, every form, every row");
    // The control: the spelling ruled out (a middle dot, the footers' own `47% ctx`), wrapped after its word under
    // kiro's footer, IS read: this witness sees a field a dialect would take.
    let (_, agent, footer, _) = footers().into_iter().find(|f| f.0 == Backend::Kiro).unwrap();
    let ruled_out = format!("{footer}[tmm chat 2026-12-11 21:12 \u{b7} 47% ctx\n] lead: @bot please look\n");
    assert_eq!(Backend::Kiro.sniff(&ruled_out, agent).context_pct, Some(47));
}

/// Ruling 258-2 (5), D2: the figure keeps the time IT was read. A later capture that fills it from the older reading
/// (the footer scrolled off, the model still read) does not make it newer, so past `VITALS_TTL_SECS` from its own
/// read it is not sent; a fresh capture that reads it is.
#[test]
fn a_figure_keeps_its_own_read_time_and_is_not_sent_past_the_ttl() {
    let s = format!("ctx258-ttl-{}", uuid::Uuid::new_v4().simple());
    let status = "bot \u{b7} claude-opus-5 \u{b7} \u{25d4} 9%\n";
    assert_eq!(sniff_remembered(&s, "w", status, "bot", "kiro").context_pct, Some(9));
    assert_eq!(context_reading(&s, "w"), Some(9), "read now");
    let key = (s.clone(), "w".to_string());
    let aged = now_secs() - VITALS_TTL_SECS - 1;
    cache().lock().unwrap().get_mut(&key).unwrap().2 = Some(aged);
    assert_eq!(context_reading(&s, "w"), None, "read past the TTL, though the entry itself is fresh");
    let blind = sniff_remembered(&s, "w", "bot \u{b7} claude-opus-5\n", "bot", "kiro");
    assert_eq!((blind.model.as_deref(), blind.context_pct), (Some("claude-opus-5"), Some(9)), "the card still shows the old figure");
    assert_eq!(cache().lock().unwrap()[&key].2, Some(aged), "a backfill keeps the figure's own time");
    assert_eq!(context_reading(&s, "w"), None);
    sniff_remembered(&s, "w", status, "bot", "kiro");
    assert_eq!(context_reading(&s, "w"), Some(9), "a capture that reads it again");
    forget_context(&s, "w");
    assert_eq!((context_reading(&s, "w"), sniff_remembered(&s, "w", "bot \u{b7} claude-opus-5\n", "bot", "kiro").context_pct), (None, None), "forgotten, and not filled back");
}
