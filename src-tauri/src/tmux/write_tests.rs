//! Board #286: the door decides by size before it invokes tmux (ruling 286-1). Every row runs on a private tmux
//! (`PrivateTmux`) whose pane writes what it reads to a file, raw: a canonical tty keeps only 4,095 bytes of a line,
//! so a pane's screen cannot say whether 16 KB were typed, and a file holds every byte once.
use super::*;
use crate::tmux::test_support::{GlobalSocket, PrivateTmux};

/// A session whose one pane runs `cat` in raw mode into `file`.
struct Sink {
    file: std::path::PathBuf,
    session: String,
    pane: String,
}

impl Sink {
    /// A private tmux that cannot start a session FAILS the row by name (ruling 286-2 (5)): never a pass.
    fn new(server: &PrivateTmux<'_>, session: &str) -> Self {
        let file = std::env::temp_dir().join(format!("tmm-286-{session}-{}", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let cmd = format!("stty raw -echo; exec cat > {}", crate::shell::quote_always(&file.to_string_lossy()));
        if let Err(e) = server.run(&["new-session", "-d", "-s", session, &cmd]) {
            panic!("no private tmux session for {session}: {e}");
        }
        let at = format!("={session}:0.0");
        crate::test_wait::until("the sink runs cat", std::time::Duration::from_secs(10), || run_tmux(&["display-message", "-p", "-t", &at, "#{pane_current_command}"]).is_ok_and(|c| c.trim() == "cat"));
        let pane = run_tmux(&["display-message", "-p", "-t", &at, "#{pane_id}"]).unwrap().trim().to_string();
        Sink { file, session: session.to_string(), pane }
    }
    fn read(&self) -> String {
        std::fs::read_to_string(&self.file).unwrap_or_default()
    }
    /// Everything typed before this call is in the file: a fence line typed after it has arrived.
    fn fence(&self, n: usize) {
        let fence = format!("<FENCE-{n}>");
        send_command(&self.pane, &fence).expect("the fence is typed");
        crate::test_wait::until("the fence arrived", std::time::Duration::from_secs(10), || self.read().contains(&fence));
    }
}

impl Drop for Sink {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.file);
    }
}

/// The sentence a refusal says, and its figures: `(bytes, limit)`.
fn refusal(e: &str) -> Option<(usize, usize)> {
    let rest = e.strip_prefix("too long to type as one line: its command is ")?;
    let (bytes, limit) = rest.split_once(" bytes; the limit is ")?;
    Some((bytes.parse().ok()?, limit.parse().ok()?))
}

/// The rule against tmux itself, cell by cell (ruling 286-1, ROWS): targets of every form the door uses, unguarded
/// and in the write guard's `if-shell` form, texts of one-byte letters, of the characters the guard's quoting changes,
/// and of three-byte characters, each at the rule's edge and two either side. tmux's own exit status is the oracle,
/// and every cell tmux took is in the pane's input exactly once.
#[test]
fn the_rule_and_tmux_agree_at_every_cell_of_the_boundary_table() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "w-the_rule_and_tm");
    let sink = Sink::new(&server, "w286table");
    let guard = resolve_pane_checked(&sink.pane).unwrap().guard(&sink.pane).expect("the pane's guard");
    let s = &sink.session;
    let plain = [s.clone(), format!("{s}:0.0"), format!("={s}:0.0"), sink.pane.clone()];
    let forms: Vec<(Option<WriteGuard>, String)> = plain.into_iter().map(|t| (None, t)).chain([(Some(guard), sink.pane.clone())]).collect();
    let (mut n, mut typed, mut refused) = (0, 0, 0);
    let fills = ["a", "'\"\\$#;", "字"];
    for fill in fills {
        for (g, target) in &forms {
            let text = |n: usize, chars: usize| format!("<{n:04}>{}Z", fill.chars().cycle().take(chars).collect::<String>());
            let cmd = |text: &str| ["send-keys", "-t", target, "-l", "--", text].map(String::from).to_vec();
            let fits = |chars: usize| with_write_guard(g.clone(), || too_long(&[cmd(&text(0, chars))]).is_none());
            // The rule's edge, found by the rule; tmux judges the cells around it.
            let (mut lo, mut hi) = (0, COMMAND_PACKED_MAX);
            while hi - lo > 1 {
                let mid = (lo + hi) / 2;
                if fits(mid) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            for chars in lo - 2..=lo + 2 {
                n += 1;
                let text = text(n, chars);
                let args = cmd(&text);
                let rule = with_write_guard(g.clone(), || too_long(&[args.clone()]).is_none());
                let sent = match g {
                    Some(g) => guarded(g, &args.iter().map(String::as_str).collect::<Vec<_>>()),
                    None => args.clone(),
                };
                let answer = run_tmux(&sent.iter().map(String::as_str).collect::<Vec<_>>());
                let cell = format!("cell {n}: fill {fill:?}, target {target}, guarded {}, {chars} chars, {} packed bytes", g.is_some(), packed(&sent));
                assert_eq!(rule, answer.is_ok(), "{cell}: the rule and tmux disagree ({answer:?})");
                if answer.is_ok() {
                    typed += 1;
                    assert!(g.is_none() || answer.as_deref().is_ok_and(|o| o.trim() == "TMM_BOUND_OK"), "{cell}: the guard ran its action ({answer:?})");
                    let marker = format!("<{n:04}>");
                    crate::test_wait::until("the cell arrived", std::time::Duration::from_secs(10), || sink.read().contains(&text));
                    assert_eq!(sink.read().matches(&marker).count(), 1, "{cell}: typed exactly once");
                } else {
                    refused += 1;
                }
            }
        }
    }
    sink.fence(0);
    let edges = fills.len() * forms.len();
    assert_eq!((typed, refused), (3 * edges, 2 * edges), "{} fills x {} forms, five cells at each edge: three taken, two refused", fills.len(), forms.len());
}

/// Ruling 286-1 (1): the whole write is planned and every command tested before the first is sent. A control byte
/// early splits the line into several commands; the over-long stretch after it refuses the line, and the stretch
/// before it is never typed.
#[test]
fn a_line_with_a_control_byte_before_an_over_long_stretch_types_nothing() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "w-a_line_with_a_c");
    let sink = Sink::new(&server, "w286ctrl");
    let line = format!("<HEAD-286>\x02{}", "a".repeat(16_384));
    let e = send_command(&sink.pane, &line).expect_err("refused");
    sink.fence(1);
    assert!(!sink.read().contains("<HEAD-286>"), "nothing typed, the head neither: {:?} ({e:?})", sink.read());
    assert!(refusal(&e).is_some(), "the door's own sentence: {e:?}");
}

/// The same plan-first rule on `send_keys`'s own literal path, which the app's terminal reaches directly
/// (`rpc.rs`), not through `send_command`'s test (reviewer's P2-a (ii)).
#[test]
fn a_literal_send_keys_with_a_control_byte_before_an_over_long_stretch_types_nothing() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "w-a_literal_send_");
    let sink = Sink::new(&server, "w286keys");
    let keys = format!("<KEYS-286>\x02{}", "a".repeat(16_384));
    let e = send_keys(&sink.pane, &keys, true).expect_err("refused");
    sink.fence(3);
    assert!(!sink.read().contains("<KEYS-286>"), "nothing typed, the head neither: {:?} ({e:?})", sink.read());
    assert!(refusal(&e).is_some(), "the door's own sentence: {e:?}");
}

/// Ruling 286-1 (3): the size is decided before the mode. A line too long is refused by its size even when its pane
/// is in copy mode: it is never held to be retried when the person leaves scrollback.
#[test]
fn a_line_too_long_for_a_pane_in_copy_mode_is_refused_by_its_size() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "w-a_line_too_long");
    let sink = Sink::new(&server, "w286mode");
    run_tmux(&["copy-mode", "-t", &sink.pane]).unwrap();
    let e = send_command(&sink.pane, &"a".repeat(16_384)).expect_err("refused");
    let short = send_command(&sink.pane, "short");
    assert!(pane_in_mode(&sink.pane).unwrap(), "the mode is never cancelled for us");
    run_tmux(&["send-keys", "-t", &sink.pane, "-X", "cancel"]).unwrap();
    assert!(refusal(&e).is_some(), "refused by its size, not the mode: {e:?}");
    assert_eq!(short, Err(PANE_IN_MODE.to_string()), "a short line is still refused by the mode");
}

/// The sentence names the command's bytes and the limit (ruling 286-1 (4)), worked from tmux's message layout for
/// `send-keys -t <pane> -l -- <text>`: each argument's bytes and its NUL, against 16,384 less a 16-byte header and a
/// 4-byte argument count. A line just under the bound is typed once, whole.
#[test]
fn the_refusal_names_the_commands_bytes_and_a_line_just_under_is_typed_once() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "w-the_refusal_nam");
    let sink = Sink::new(&server, "w286words");
    let over = "a".repeat(16_384);
    let e = send_command(&sink.pane, &over).expect_err("refused");
    let bytes = "send-keys".len() + 1 + "-t".len() + 1 + sink.pane.len() + 1 + "-l".len() + 1 + "--".len() + 1 + over.len() + 1;
    assert_eq!(refusal(&e), Some((bytes, 16_384 - 16 - 4)), "{e:?}");
    let under = format!("<UNDER-286>{}", "b".repeat(16_000));
    send_command(&sink.pane, &under).expect("typed");
    sink.fence(2);
    assert_eq!(sink.read().matches(&under).count(), 1, "typed once, whole");
    assert!(!sink.read().contains(&over), "the refused line typed nothing");
}
