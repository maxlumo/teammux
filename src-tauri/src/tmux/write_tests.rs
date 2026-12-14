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
        let file = crate::config::test_scratch(&format!("tmm-286-{session}"));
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

// ---- Board #285 step B (6), ruling 285-30 with its two precisions: what tmux hands a pane on each road ----------

/// long-echo-b.sh's text, taken when this binary is BUILT (ruling 285-30's first precision): the 3.5a and 3.7b runs
/// mount only the binary, so the keys road's stretch reaches the row from the sha it was built from (the plans: below).
const LONG_ECHO_B: &str = include_str!("../../../docker/live/long-echo-b.sh");

/// The tool's keys stretch, read from the typing program's `const STRETCH = N;` (never copied): a FIXTURE of the keys
/// road's input, cut as type.mjs cuts it, not a replay of the RPC.
fn stretch_of(text: &str) -> usize {
    let at = text.find("const STRETCH = ").expect("long-echo-b.sh holds no `const STRETCH = `: the keys road's cut is not found");
    let rest = &text[at + "const STRETCH = ".len()..];
    rest[..rest.find(';').expect("the stretch's `;`")].parse().expect("the stretch is a number")
}

/// type.mjs's `stretches`: at most `max` bytes each, never ending inside a UTF-8 character.
fn stretches(buf: &[u8], max: usize) -> Vec<String> {
    let (mut out, mut at) = (Vec::new(), 0);
    while at < buf.len() {
        let mut end = (at + max).min(buf.len());
        while end < buf.len() && (buf[end] & 0xc0) == 0x80 {
            end -= 1;
        }
        out.push(String::from_utf8(buf[at..end].to_vec()).expect("a stretch is whole characters"));
        at = end;
    }
    out
}

/// long-echo-plan.sh, the two plans and nothing else (ruling 285-33 (A)), taken when this binary is BUILT, and ASKED
/// OF BASH (ruling 285-33 (B) with its precisions): no reader of shell syntax is in the row.
const LONG_ECHO_PLAN: &str = include_str!("../../../docker/live/long-echo-plan.sh");

/// Where the row looks for bash: the environment is cleared, so no PATH is searched.
const BASH: [&str; 2] = ["/bin/bash", "/usr/bin/bash"];

/// One question to bash about the plan file `file` (ruling 285-34): ONE bash, started with a CLEARED environment and no
/// startup file (`env_clear`, so no exported function and no BASH_ENV; `--noprofile --norc`), reads the file and runs
/// `ask`. Its output and its errors go to FILES in the test's scratch space, never a pipe, so nothing waits on a
/// descriptor a process it started can hold; the row waits for bash's END under its own limit (30 s), then reads the
/// files once (NAMED, ruling 285-34's precision (3): something the child left running could still write to them after
/// that, and is not seen; the plans are two printf lines). Its facts, each by name in the failure: where bash was found; how it ended (non-zero fails whatever it
/// printed); its errors must be empty; its output ends with a line end. Answers its output's lines.
fn ask_bash(bash: &str, file: &std::path::Path, ask: &str) -> Vec<String> {
    let out_file = crate::config::test_scratch("tmm-285-bash-out");
    let err_file = crate::config::test_scratch("tmm-285-bash-err");
    let create = |f: &std::path::Path| std::fs::File::create(f).unwrap_or_else(|e| panic!("{} could not be made: {e}", f.display()));
    let mut child = std::process::Command::new(bash)
        .env_clear()
        .args(["--noprofile", "--norc", "-c", &format!(". \"$0\" && {ask}")])
        .arg(file)
        .stdin(std::process::Stdio::null())
        .stdout(create(&out_file))
        .stderr(create(&err_file))
        .spawn()
        .unwrap_or_else(|e| panic!("{bash} could not be started for '{ask}': {e}"));
    let mut status = None;
    let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        crate::test_wait::until(&format!("bash ended its '{ask}'"), std::time::Duration::from_secs(30), || {
            status = child.try_wait().ok().flatten();
            status.is_some()
        })
    }));
    if ended.is_err() {
        let _ = child.kill();
        let _ = child.wait();
        panic!("{bash} did not end its '{ask}' within the row's 30 s limit");
    }
    let read = |f: &std::path::Path| std::fs::read_to_string(f).unwrap_or_else(|e| panic!("{bash}'s file {} for '{ask}' could not be read as text: {e}", f.display()));
    let (stdout, stderr) = (read(&out_file), read(&err_file));
    let _ = (std::fs::remove_file(&out_file), std::fs::remove_file(&err_file));
    let status = status.unwrap();
    assert!(status.success() && stderr.is_empty(), "{bash} ended its '{ask}' {status} (it must end with success and write no error): errors {stderr:?}, output {stdout:?}");
    if stdout.is_empty() {
        return Vec::new();
    }
    // Lines are cut at LF ALONE and compared whole (a CR before it stays in the row, where the six-word form refuses it);
    // a file that is not valid text has already failed by name above.
    let body = stdout.strip_suffix('\n').unwrap_or_else(|| panic!("{bash}'s output for '{ask}' does not end with a line end: {stdout:?}"));
    body.split('\n').map(String::from).collect()
}

/// The plans as bash gives them (rulings 285-33 (B), 285-34): the plan file is written to the test's scratch space and
/// asked ONE QUESTION PER CHILD (no framing inside any output): its functions (`declare -F`), which must be exactly the
/// two plans, each line in bash's one form for a plain function; then each plan, every line of whose output is a row,
/// held to the six-word data form AS IT IS TAKEN, before anything reads its words (a row is data, not shell).
fn plans_by_bash(names: &[&str]) -> Vec<Vec<String>> {
    let bash = *BASH.iter().find(|b| std::path::Path::new(b).is_file()).unwrap_or_else(|| panic!("no bash at {BASH:?}: the row asks the plans of bash and does not skip"));
    let file = crate::config::test_scratch("tmm-285-plan.sh");
    std::fs::write(&file, LONG_ECHO_PLAN).unwrap_or_else(|e| panic!("the plan file could not be written to {}: {e}", file.display()));
    let listed = ask_bash(bash, &file, "declare -F");
    let functions: Vec<&str> = listed.iter().map(|l| l.strip_prefix("declare -f ").filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')).unwrap_or_else(|| panic!("bash's list of functions holds {l:?}, not bash's one form for a plain function"))).collect();
    assert_eq!(functions, names, "the functions bash defined from the plan file are exactly the two plans");
    let word = |w: &str, f: fn(u8) -> bool| !w.is_empty() && w.bytes().all(f);
    let rows = names
        .iter()
        .flat_map(|n| ask_bash(bash, &file, n))
        .map(|row| {
            let w: Vec<&str> = row.split(' ').collect();
            let data = w.len() == 6 && word(w[0], |b| b.is_ascii_lowercase()) && word(w[1], |b| b.is_ascii_digit()) && matches!(w[2], "one" | "many") && word(w[3], |b| b.is_ascii_lowercase()) && matches!(w[4], "yes" | "no") && word(w[5], |b| b.is_ascii_digit());
            assert!(data, "a plan row bash printed is not the six-word data form '<backend> <length> <one|many> <road> <yes|no> <part>': {row:?}");
            w.into_iter().map(String::from).collect()
        })
        .collect();
    let _ = std::fs::remove_file(&file);
    rows
}

/// What tmux is asked to do for a typed line: the ROAD as the product's functions make it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Road {
    /// The door's write (delivery.rs write_observed): send_command_checked under the pane's write guard; keys.
    ProductKeys,
    /// The same door, a line with a newline or a backend that types by paste: paste_text, then the Enter.
    ProductPaste,
    /// rpc.rs paste_text then send_keys Enter, no guard (the tool's 'terminal paste + tool Enter').
    ToolPaste,
    /// rpc.rs send_keys literal per stretch then the Enter, no guard ('keys in N commands + tool Enter').
    ToolKeys,
}

/// A body of exactly `len` bytes of numbered filler words carrying `tag`, an LF after about every 100 bytes for
/// 'many'. tmux does not read the words: this is not the lib's body generator, only its shape.
fn filler(tag: &str, len: usize, many: bool) -> Vec<u8> {
    let (mut out, mut k, mut col) = (format!("<{tag}>"), 0, 0);
    while out.len() < len {
        k += 1;
        let sep = if many && col > 90 { '\n' } else { ' ' };
        col = if sep == '\n' { 0 } else { col + 1 + 10 };
        out.push(sep);
        out.push_str(&format!("t{tag}n{k:05}"));
    }
    out.truncate(len);
    out.into_bytes()
}

/// A recorder pane: raw mode, then (when `bracketed`) the request for bracketed paste, then a READY word printed after
/// both on the pane's own output, then `cat` writing every byte it reads to a file. The row waits for the word on the
/// screen (tmux reads a pane's output in order, so the word means the request before it was taken); no process name,
/// no pause (ruling 285-30 (2)).
struct Recorder {
    file: std::path::PathBuf,
    pane: String,
}

impl Recorder {
    /// Arms the recorder, or says by name why it could not (ruling 285-32 (2)): the session, the pane's id, the ready
    /// word. Never a panic: the cell then prints 'not measured' and the row goes on.
    fn new(server: &PrivateTmux<'_>, session: &str, bracketed: bool) -> Result<Self, String> {
        // The ONE test temp mechanism (testing.md; the reviewer's note 592): never a bare temp_dir.
        let file = crate::config::test_scratch(&format!("tmm-285-{session}"));
        let ready = format!("READY-{session}");
        let request = if bracketed { "\\033[?2004h" } else { "" };
        let cmd = format!("stty raw -echo && printf '{request}{ready}' && exec cat > {}", crate::shell::quote_always(&file.to_string_lossy()));
        server.run(&["new-session", "-d", "-s", session, &cmd]).map_err(|e| format!("its recorder's session could not be made: {}", e.trim()))?;
        let pane = run_tmux(&["display-message", "-p", "-t", &format!("={session}:0.0"), "#{pane_id}"]).map_err(|e| format!("its pane's id could not be read: {}", e.trim()))?.trim().to_string();
        let rec = Recorder { file, pane };
        if !pane_id_shape(&rec.pane) {
            return Err(format!("its pane's id is not a pane id: {:?}", rec.pane));
        }
        let shown = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| crate::test_wait::shown(&rec.pane, &ready)));
        // The wait's own words (what it waited for and the screen it last read), as the arming's reason.
        shown.map_err(|p| format!("its ready word did not show: {}", p.downcast_ref::<String>().cloned().unwrap_or_default()))?;
        Ok(rec)
    }
    /// The file as BYTES (ruling 285-30 (1)); a read that fails is said, never an empty answer.
    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.file).map_err(|e| format!("the recorder's file could not be read: {e}"))
    }
    /// The bytes typed before a fence that has arrived, the fence outside them; Err names what failed.
    fn fenced(&self, n: usize) -> Result<Vec<u8>, String> {
        let fence = format!("<FENCE-285-{n}>");
        send_command(&self.pane, &fence).map_err(|e| format!("the fence could not be typed: {e}"))?;
        let mut last = Ok(Vec::new());
        let seen = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            crate::test_wait::until("the fence arrived", std::time::Duration::from_secs(30), || {
                last = self.bytes();
                last.as_ref().is_ok_and(|b| find(b, fence.as_bytes()).is_some())
            })
        }));
        let bytes = last?;
        if seen.is_err() {
            return Err(format!("the fence did not arrive within 30 s ({} bytes in the file)", bytes.len()));
        }
        Ok(bytes[..find(&bytes, fence.as_bytes()).unwrap()].to_vec())
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.file);
    }
}

fn pane_id_shape(p: &str) -> bool {
    p.strip_prefix('%').is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

const OPEN: &[u8] = b"\x1b[200~";
const CLOSE: &[u8] = b"\x1b[201~";

/// The judge, BY POSITION (ruling 285-30 (4)): the bytes against `expected` (the open marker or none, the body with
/// LF as CR on a paste, tmux.1's paste-buffer without -r, the close marker or none, then ONE CR, the Enter), as facts:
/// the markers counted, the first differing byte, the byte at the Enter's position, and the bytes beyond it.
fn judged(got: &[u8], body: &[u8], markers: bool, pasted: bool) -> (bool, String) {
    let body: Vec<u8> = if pasted { body.iter().map(|&b| if b == b'\n' { b'\r' } else { b }).collect() } else { body.to_vec() };
    let mut expected = Vec::new();
    if markers {
        expected.extend_from_slice(OPEN);
    }
    expected.extend_from_slice(&body);
    if markers {
        expected.extend_from_slice(CLOSE);
    }
    let enter = expected.len();
    expected.push(b'\r');
    let count = |m: &[u8]| got.windows(m.len()).filter(|w| *w == m).count();
    let first = got.iter().zip(&expected).position(|(a, b)| a != b).or((got.len() < expected.len()).then_some(got.len()));
    let at = got.get(enter).map(|b| if *b == b'\r' { "CR".to_string() } else { format!("{b:#04x}") }).unwrap_or_else(|| "absent".into());
    let beyond = got.len().saturating_sub(expected.len());
    let line = format!(
        "bytes {} of {}; open {} close {}; first difference {}; at the Enter's byte {enter}: {at}; beyond it {beyond}",
        got.len(),
        expected.len(),
        count(OPEN),
        count(CLOSE),
        first.map(|i| format!("at byte {i}")).unwrap_or_else(|| "none".into())
    );
    (got == expected.as_slice(), line)
}

/// The table's mark for an under-bound line: its size is found on its own cell's pane.
const UNDER: usize = usize::MAX;

/// The pane's write guard, by the one observation the door uses; Err when the server has no such pane (ruling 285-32
/// (7): a product cell never writes unguarded under the label of the door's guarded write).
fn pane_guard(pane: &str) -> Result<WriteGuard, String> {
    resolve_pane_checked(pane)?.guard(pane).ok_or_else(|| format!("the server has no pane {pane}, so no guard"))
}

/// The door's own size rule for a keys line of filler of `len` bytes into `pane` under `guard` (as
/// send_command_counted plans it: the stretches and the Enter).
fn door_fits(pane: &str, guard: &WriteGuard, len: usize) -> bool {
    let text = String::from_utf8(filler("u", len, false)).unwrap();
    let mut plan = plan_literal(pane, &text, c0_key_name);
    plan.push(["send-keys", "-t", pane, "--", "Enter"].map(String::from).to_vec());
    with_write_guard(Some(guard.clone()), || too_long(&plan).is_none())
}

/// The largest filler the door admits into `pane` under `guard`, by the rule itself (#286's table row's search).
fn largest_admitted(pane: &str, guard: &WriteGuard) -> usize {
    let (mut lo, mut hi) = (0, COMMAND_PACKED_MAX);
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        if door_fits(pane, guard, mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

/// A cell's or a control's write, given its armed recorder: the commands' words and the write's answer.
type Write<'a> = Box<dyn Fn(&Recorder) -> (String, Result<(), String>) + 'a>;

/// Ruling 285-30 with its precisions and ruling 285-32: every line of the two plans MAPPED, through the product's own
/// functions, to its road or to the door's refusal; each distinct cell, the extras and the controls RUN once into a
/// raw recorder on a private server. Every cell has a printed line WHATEVER failed (its recorder not armed, its pane
/// without a guard, its fence not arrived: 'not measured: <why>'), printed BEFORE any assertion, with the server's own
/// version and its extended-keys value; the failures are collected and asserted at the end; every printed figure is
/// asserted from its own list. The tool's 200 ms beat is not reproduced (tmux orders a pane's input; no sleep is
/// added). NAMED LIMITS: an inert recorder says nothing of any CLI; a 3.7b built in a Linux container is not the Mac's
/// binary; the plain key mode only.
#[test]
fn every_road_hands_the_pane_its_bytes_whole_with_its_markers_and_one_enter() {
    let scope = GlobalSocket::hold();
    let server = PrivateTmux::start(&scope, "w-every_road_hand");
    let stretch = stretch_of(LONG_ECHO_B);

    // THE PLANS, asked of bash: exactly the two the row knows, every row in the data form.
    let names = ["ends_plan", "roads_plan"];
    let plans = plans_by_bash(&names);
    let probe = Recorder::new(&server, "rdprobe", true).unwrap_or_else(|e| panic!("the probe recorder, which the table's refusals are decided on: {e}"));
    let probe_guard = pane_guard(&probe.pane).unwrap_or_else(|e| panic!("the probe recorder's guard: {e}"));
    // The SERVER's own version and its extended-keys value, asked on the private socket once it runs (ruling 285-30 (6)).
    let version = server.run(&["display-message", "-p", "#{version}"]).map(|v| v.trim().to_string());
    let ek = server.run(&["show-options", "-sv", "extended-keys"]).map(|v| v.trim().to_string());
    let (Ok(version), Ok(ek)) = (version, ek) else { panic!("the private server's version or extended-keys could not be read") };
    let head = format!("tmux {version}, extended-keys {ek}");

    // THE TABLE: every plan line to its road and size, or the door's refusal (decided by the door's own rule).
    let mut table: Vec<(Road, usize, bool, bool)> = Vec::new(); // (road, length, many, refused)
    for l in &plans {
        let (backend, many) = (crate::backends::Backend::parse(&l[0]).unwrap_or_else(|| panic!("a plan's backend {:?}", l[0])), l[2] == "many");
        // An under-bound line's text is sized on its own cell's pane (UNDER): the pane id's width is in the command.
        let len = if l[3] == "under" { UNDER } else { l[1].parse().unwrap() };
        let road = match l[3].as_str() {
            "product" | "under" if many || backend.pastes(crate::backends::WriteDoor::Delivery) => Road::ProductPaste,
            "product" | "under" => Road::ProductKeys,
            "paste" => Road::ToolPaste,
            "keys" => Road::ToolKeys,
            other => panic!("a plan's road {other:?}"),
        };
        let refused = road == Road::ProductKeys && len != UNDER && !door_fits(&probe.pane, &probe_guard, len);
        println!("{head}: plan {} -> {}", l.join(" "), if refused { "the door refuses it before any write".to_string() } else if len == UNDER { format!("{road:?} the largest the door admits on its pane, one") } else { format!("{road:?} {len} {}", if many { "many" } else { "one" }) });
        table.push((road, len, many, refused));
    }
    let mut cells = table.clone();
    cells.sort();
    cells.dedup();
    // The EXTRAS, each with its source: omp's many-line 65,536 (long-echo.sh's matrix, the loss of the 0585940b run);
    // 285-13 (2)'s body, 32,000 bytes with a three-byte character across the stretch point; pi's road, a one-line
    // paste through the product.
    let extras = [(Road::ProductPaste, 65_536, true, false), (Road::ToolKeys, 32_000, false, false), (Road::ProductPaste, 16_384, false, false)];
    let mut failures = Vec::new();
    // WHAT THE RUN PRINTED, counted WHERE a line is printed (ruling 285-33 (C)): one entry per printed line, by its
    // scope (a cell or a control) and its kind (typed, refused, not measured).
    let mut printed: Vec<(&str, &str)> = Vec::new();
    let not_measured = |failures: &mut Vec<String>, printed: &mut Vec<(&str, &str)>, scope: &'static str, what: String, why: String| {
        let line = format!("{head}: {what}: not measured: {why}");
        println!("{line}");
        printed.push((scope, "not measured"));
        failures.push(line);
    };
    let mut n = 0;
    for &(road, len, many, refused) in cells.iter().chain(&extras) {
        n += 1;
        let tag = format!("rd{n:02}");
        let label = if len == UNDER { format!("cell {n} {road:?} under one") } else { format!("cell {n} {road:?} {len} {}", if many { "many" } else { "one" }) };
        let rec = match Recorder::new(&server, &tag, true) {
            Ok(r) => r,
            Err(e) => { not_measured(&mut failures, &mut printed, "cell", label, e); continue }
        };
        let guard = match pane_guard(&rec.pane) {
            Ok(g) => g,
            Err(e) => { not_measured(&mut failures, &mut printed, "cell", label, e); continue }
        };
        // The under-bound text: the LARGEST the door's rule admits in the guard's form on THIS pane, found by the rule.
        let len = if len == UNDER { largest_admitted(&rec.pane, &guard) } else { len };
        let body = if (road, len) == (Road::ToolKeys, 32_000) {
            let mut b = vec![b'a'; stretch - 1];
            b.extend_from_slice("字".as_bytes());
            b.resize(len, b'b');
            b
        } else {
            filler(&tag, len, many)
        };
        let text = String::from_utf8(body.clone()).unwrap();
        let (commands, sent) = match road {
            Road::ProductKeys => ("the door's guarded keys and Enter".to_string(), with_write_guard(Some(guard), || send_command_checked(&rec.pane, &text, false, || Ok(()))).map_err(|e| e.text())),
            Road::ProductPaste => ("the door's paste and guarded Enter".to_string(), with_write_guard(Some(guard), || send_command_checked(&rec.pane, &text, true, || Ok(()))).map_err(|e| e.text())),
            Road::ToolPaste => ("paste_text, send_keys Enter".to_string(), paste_text(&rec.pane, &text).and_then(|_| send_keys(&rec.pane, "Enter", false))),
            Road::ToolKeys => {
                let parts = stretches(&body, stretch);
                (format!("send_keys literal in {} commands, send_keys Enter", parts.len()), parts.iter().try_for_each(|p| send_keys(&rec.pane, p, true)).and_then(|_| send_keys(&rec.pane, "Enter", false)))
            }
        };
        let shape = format!("cell {n} {road:?} {len} {}", if many { "many" } else { "one" });
        match (rec.fenced(n), refused) {
            (Err(e), _) => not_measured(&mut failures, &mut printed, "cell", shape, e),
            (Ok(got), true) => {
                let ok = got.is_empty() && sent.as_ref().is_err_and(|e| refusal(e).is_some());
                println!("{head}: {shape}: the door refused it ({sent:?}); bytes before the fence {}", got.len());
                printed.push(("cell", "refused"));
                if !ok {
                    failures.push(format!("{shape}: a refusal that is not the door's, or bytes arrived"));
                }
            }
            (Ok(got), false) => {
                let pasted = matches!(road, Road::ProductPaste | Road::ToolPaste);
                let (ok, line) = judged(&got, &body, pasted, pasted);
                println!("{head}: {shape} ({commands}): {line}{}", if sent.is_ok() { String::new() } else { format!("; the write answered {sent:?}") });
                printed.push(("cell", "typed"));
                if !ok || sent.is_err() {
                    failures.push(format!("{shape}: {line}"));
                }
            }
        }
    }

    // THE CONTROLS, each asserting the body and the Enter too, so an absence is said of bytes that arrived, and each
    // required to FAIL the road's expectation, so the judge is seen to tell them apart: (what, the recorder asks for
    // bracketed paste, its write, its own expectation (markers, body, pasted), the road's (markers, body)).
    let body = filler("ctl", 1_500, true);
    let text = String::from_utf8(body.clone()).unwrap();
    let controls: Vec<(&str, bool, Write, (bool, Vec<u8>, bool), (bool, Vec<u8>))> = vec![
        // A recorder that did NOT ask for bracketed paste: the same paste, no markers.
        ("a paste into a pane that did not ask for bracketed paste", false, Box::new(|r: &Recorder| (String::new(), paste_text(&r.pane, &text).and_then(|_| send_keys(&r.pane, "Enter", false)))), (false, body.clone(), true), (true, body.clone())),
        // paste-buffer WITHOUT -p into a pane that asked: no markers (the flag is what asks tmux for them).
        ("paste-buffer without -p", true, Box::new(|r: &Recorder| (String::new(), server.run(&["set-buffer", "-b", "tmm-285-nop", &text]).and_then(|_| server.run(&["paste-buffer", "-d", "-b", "tmm-285-nop", "-t", &r.pane])).and_then(|_| send_keys(&r.pane, "Enter", false)))), (false, body.clone(), true), (true, body.clone())),
        // The product's literal send_keys of a KEY'S NAME types its letters; without -l tmux types the key (one CR).
        ("the product's literal send_keys of the text 'Enter'", true, Box::new(|r: &Recorder| (String::new(), send_keys(&r.pane, "Enter", true).and_then(|_| send_keys(&r.pane, "Enter", false)))), (false, b"Enter".to_vec(), false), (false, b"\r".to_vec())),
        ("send-keys without -l of 'Enter'", true, Box::new(|r: &Recorder| (String::new(), server.run(&["send-keys", "-t", &r.pane, "Enter"]).map(|_| ()).and_then(|_| send_keys(&r.pane, "Enter", false)))), (false, b"\r".to_vec(), false), (false, b"Enter".to_vec())),
    ];
    for (k, (what, bracketed, write, (markers, own, pasted), (road_markers, road_body))) in controls.iter().enumerate() {
        let label = format!("control {what}");
        let rec = match Recorder::new(&server, &format!("rdctl{k}"), *bracketed) {
            Ok(r) => r,
            Err(e) => { not_measured(&mut failures, &mut printed, "control", label, e); continue }
        };
        let (_, sent) = write(&rec);
        match rec.fenced(901 + k) {
            Err(e) => not_measured(&mut failures, &mut printed, "control", label, e),
            Ok(got) => {
                let (ok, line) = judged(&got, own, *markers, *pasted);
                let (road_ok, road_line) = judged(&got, road_body, *road_markers, *pasted);
                println!("{head}: {label}: {line}; against the road's expectation: {road_line}");
                printed.push(("control", "judged"));
                if !ok || road_ok || sent.is_err() {
                    failures.push(format!("{label}: {line} ({sent:?})"));
                }
            }
        }
    }
    drop(probe);
    // THE COUNTS (ruling 285-33 (C)): the lines PRINTED, by kind, against the lists: one line per distinct cell and
    // extra, the refusals printed against those planned, one line per control.
    let refused = cells.iter().filter(|c| c.3).count();
    let count = |scope: &str, kind: Option<&str>| printed.iter().filter(|(s, k)| *s == scope && kind.is_none_or(|x| x == *k)).count();
    println!("{head}: plan lines {} (bash's rows), distinct cells {} of which refused {}, extras {}, controls {}; printed: cells typed {}, refused {}, not measured {}; controls judged {}, not measured {}", table.len(), cells.len(), refused, extras.len(), controls.len(), count("cell", Some("typed")), count("cell", Some("refused")), count("cell", Some("not measured")), count("control", Some("judged")), count("control", Some("not measured")));
    assert!(!plans.is_empty(), "bash printed no plan row");
    assert_eq!(table.len(), plans.len(), "every row bash printed is mapped once");
    assert_eq!((count("cell", None), count("cell", Some("refused")), count("control", None)), (cells.len() + extras.len(), refused, controls.len()), "one PRINTED line per distinct cell and extra, the refusals printed as planned, one printed line per control");
    assert!(failures.is_empty(), "{head}: {failures:#?}");
}
