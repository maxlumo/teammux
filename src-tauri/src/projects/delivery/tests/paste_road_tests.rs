//! Board #285 (ruling 285-43 (3), ruling 285-45 (2) to (5)): each door's ROAD through the product's real send door,
//! on the `Lifetime` rig's private tmux: the `dev` pane is a raw recorder that asked for bracketed paste, so a paste
//! arrives as `ESC[200~ … ESC[201~` before its Enter and keys as the bare text before it. For codex, pi and claude,
//! every kind of write: a delivery typed at once (the product's own line form, for a message with a product cell's
//! form), a steered line, a held batch flushed at a turn's end (the DELIVERY door), a hub `/command`, a verbatim
//! line that is not a command (recovery's `continue` text) and a held `/command` (the VERBATIM door). Each is read up
//! to a FENCE typed after it, so 'one Enter' is said of every byte before the fence. And THE GUARD by behaviour: a
//! pane changed after the observation (`AFTER_LIFETIME`) or after the text (`tmux::BEFORE_ENTER`) gets nothing.
//! A child of `lifetime`, for its rig.
use super::super::tests::{busy, end, held, pending};
use super::super::when_idle::{command_when_idle, WhenIdle};
use super::super::{deliver, flush, send_into};
use super::tests::Lifetime;
use super::AFTER_LIFETIME;

const OPEN: &[u8] = b"\x1b[200~";
const CLOSE: &[u8] = b"\x1b[201~";
const FENCE: &str = "<FENCE-285>";

/// `at`'s pane respawned as a raw recorder into a fresh file that asks for bracketed paste and prints a ready word
/// after the request (tmux reads a pane's output in order, so the word on the screen means the request was taken),
/// still named as the rig's stand-in. Returns the file.
fn arm(at: &str, tag: &str) -> std::path::PathBuf {
    let file = crate::config::test_scratch(&format!("tmm-285-road-{tag}"));
    let ready = format!("READY-{tag}");
    let cmd = format!("bash -c 'stty raw -echo; printf \"\\033[?2004h{ready}\"; exec -a kiro-cli cat > {}'", file.display());
    crate::tmux::run_tmux(&["respawn-pane", "-k", "-t", at, &cmd]).expect("respawned");
    crate::test_wait::shown(at, &ready);
    crate::test_wait::until("the recorder runs", std::time::Duration::from_secs(10), || {
        crate::tmux::run_tmux(&["display-message", "-p", "-t", at, "#{pane_current_command}"]).is_ok_and(|c| c.trim() == "kiro-cli")
    });
    file
}

/// The rig for `backend` in `mode`, its `dev` pane a recorder. Returns the rig, the pane's address and the file.
fn recorder(server: &crate::tmux::test_support::PrivateTmux, tag: &str, backend: &str, mode: &str) -> (Lifetime, String, std::path::PathBuf) {
    let t = Lifetime::with_backend(server, tag, backend, mode);
    let at = format!("={}:dev", t.s);
    let file = arm(&at, tag);
    (t, at, file)
}

/// The bytes a write of `text` hands the pane on its road, then its one Enter.
fn road(text: &str, pasted: bool) -> Vec<u8> {
    let mut out = Vec::new();
    if pasted {
        out.extend_from_slice(OPEN);
    }
    out.extend_from_slice(text.as_bytes());
    if pasted {
        out.extend_from_slice(CLOSE);
    }
    out.push(b'\r');
    out
}

/// Every byte the recorder holds before a fence typed straight into the pane after the write (unguarded keys, so
/// they arrive after whatever the write sent): a second Enter or a late byte would stand before the fence.
fn fenced(at: &str, file: &std::path::Path) -> Vec<u8> {
    crate::tmux::run_tmux(&["send-keys", "-t", at, "-l", FENCE]).expect("the fence typed");
    let mut got = Vec::new();
    crate::test_wait::until("the fence arrived", std::time::Duration::from_secs(10), || {
        got = std::fs::read(file).unwrap_or_default();
        got.windows(FENCE.len()).any(|w| w == FENCE.as_bytes())
    });
    let at_fence = got.windows(FENCE.len()).position(|w| w == FENCE.as_bytes()).unwrap();
    got.truncate(at_fence);
    got
}

/// A message with the FORM of the ends plan's first codex cell (ruling 285-48 as completed, note 887): its address
/// 'le-codex-01', its tag 'LE279-codex-1500-one-t01' and its 1,500 characters, made HERE as a copy (a repeated word,
/// counted; no child is started): it is NOT the lib's bytes and does not follow the lib. Composed as the lib's `post`
/// composes a cell's message ('@<agent> <body>') and made into the product's own line (`hub_rpc::delivered_chat_line`):
/// the line `deliver` is handed. What the row holds is the product's line maker and typed form, every at-sign reaching
/// the pane as the full-width one under paste, the bytes whole up to the fence; the lib's real address and body are
/// carried by the live product cells on the branch.
fn product_cell_line() -> String {
    let mut body = String::from("LE279-codex-1500-one-t01");
    while body.len() < 1500 {
        body.push_str(" t01n00001");
    }
    body.truncate(1500);
    assert_eq!(body.chars().count(), 1500, "the cell's length");
    crate::server::delivered_chat_line("human", &format!("@le-codex-01 {body}"), None).text
}

/// One write of each kind into a fresh rig of `backend`; each asserted against its road, BYTES whole up to the fence.
fn every_kind(backend: &str, at_sign: &str, delivery_pasted: bool, verbatim_pasted: bool) {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, &format!("pr-{backend}"));
    let line = |word: &str| format!("[tmm chat 03:00] lead: @dev {word}");
    let typed = |text: &str| text.replace('@', at_sign);
    let check = |kind: &str, at: &str, file: &std::path::Path, want: Vec<u8>| {
        let got = fenced(at, file);
        assert_eq!(String::from_utf8_lossy(&got), String::from_utf8_lossy(&want), "{backend}: {kind}");
    };

    // The DELIVERY door: the product's own line form of a message with a product cell's form, typed at once.
    let (t, at, file) = recorder(&server, &format!("{backend}-now"), backend, "queue");
    let posted = product_cell_line();
    assert!(posted.contains("human: @le-codex-01 LE279-codex-1500-one-t01 "), "the address stays in the posted line: {posted}");
    assert!(deliver(&t.s, "dev", &t.target(), &posted, 0, ""));
    check("a cell-shaped line at once", &at, &file, road(&typed(&posted), delivery_pasted));
    // A steered line into a running turn.
    let (t, at, file) = recorder(&server, &format!("{backend}-steer"), backend, "steer");
    busy(&t.s, "dev");
    assert!(deliver(&t.s, "dev", &t.target(), &line("STEER-285"), 0, ""));
    check("a steered line", &at, &file, road(&typed(&line("STEER-285")), delivery_pasted));
    // A line held behind a busy turn, flushed alone at its end.
    let (t, at, file) = recorder(&server, &format!("{backend}-flush"), backend, "queue");
    busy(&t.s, "dev");
    assert!(deliver(&t.s, "dev", &t.target(), &line("HELD-285"), 0, ""));
    end(&t.s, "dev");
    flush(&t.s, "dev");
    check("a held line flushed", &at, &file, road(&typed(&line("HELD-285")), delivery_pasted));

    // The VERBATIM door: a hub `/command`; a verbatim line that is NOT a command (recovery's `continue` text through
    // `send_into`; recovery's own site, recovery.rs's one call of `send_into` with it, is held BY SOURCE, not run here:
    // ruling 285-46 (2)); and a held `/command`.
    let (t, at, file) = recorder(&server, &format!("{backend}-cmd"), backend, "queue");
    send_into(&t.s, "dev", &t.target(), "/cost").expect("typed");
    check("a hub command", &at, &file, road("/cost", verbatim_pasted));
    let (t, at, file) = recorder(&server, &format!("{backend}-continue"), backend, "queue");
    send_into(&t.s, "dev", &t.target(), crate::projects::recovery::CONTINUE_LINE).expect("typed");
    check("a verbatim line that is not a command", &at, &file, road("continue", verbatim_pasted));
    let (t, at, file) = recorder(&server, &format!("{backend}-held-cmd"), backend, "queue");
    busy(&t.s, "dev");
    assert!(matches!(command_when_idle(&t.s, "dev", &t.target(), "/cost", "m1", "human"), Ok(WhenIdle::Waiting(_))), "held for the turn's end");
    end(&t.s, "dev");
    flush(&t.s, "dev");
    check("a held command", &at, &file, road("/cost", verbatim_pasted));
}

/// THE GUARD, by behaviour (ruling 285-45 (2), the reviewer's precision): the pane is CHANGED between the observation
/// and the write, at the rig's own seam (`AFTER_LIFETIME`, which runs after `observe` and before the first key): a
/// new process in the same pane, a fresh recorder. The write puts NOTHING into either recorder (no paste, no keys, no
/// Enter, read up to a fence in the new one) and answers a refusal. For codex: a delivery (pasted) and a hub command
/// (keys). Mutant: the guard's conditions made unconditional (validator's control) types into the new recorder.
#[test]
fn codex_writes_nothing_into_a_pane_changed_after_its_observation_on_either_road() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "pr-guard");
    for (kind, word) in [("delivery", "GUARD-DELIVERY-285"), ("command", "/GUARD-COMMAND-285")] {
        let (t, at, _) = recorder(&server, &format!("guard-{kind}"), "codex", "queue");
        let swapped = std::rc::Rc::new(std::cell::RefCell::new(None));
        let (hook_at, hook_file) = (at.clone(), swapped.clone());
        AFTER_LIFETIME.with(|h| *h.borrow_mut() = Some(Box::new(move || *hook_file.borrow_mut() = Some(arm(&hook_at, &format!("guard-new-{}", hook_at.len()))))));
        // The refusal, by its answer: a delivery is KEPT for the next trigger (held, owing nothing), as every write the
        // guard refuses; a command answers the guard's own words, 'the pane is not the one checked'.
        let refused = if kind == "delivery" {
            deliver(&t.s, "dev", &t.target(), &format!("[tmm chat 03:00] lead: @dev {word}"), 0, "");
            (held(&t.s, "dev"), pending(&t.s, "dev")) == (1, 0)
        } else {
            send_into(&t.s, "dev", &t.target(), word).is_err_and(|e| e.contains("the pane is not the one checked"))
        };
        AFTER_LIFETIME.with(|h| *h.borrow_mut() = None);
        let new = swapped.borrow_mut().take().expect("the seam ran: the pane was changed after the observation");
        let into_new = fenced(&at, &new);
        assert!(into_new.is_empty(), "codex {kind}: the changed pane got {:?}", String::from_utf8_lossy(&into_new));
        assert!(refused, "codex {kind}: the write answers a refusal");
    }
}

/// THE ENTER's OWN GUARD (ruling 285-46 (1) with note 869): the pane changes AFTER the text and BEFORE its Enter, at
/// the door's seam for that moment (`tmux::BEFORE_ENTER`); the hook first WAITS until the old recorder holds the whole
/// text (the paste's closing marker, or the last byte of the keys), then replaces the pane. The old recorder holds the
/// text and NO carriage return; the replacement gets nothing up to a fence. What the product LEAVES, measured: an
/// immediate delivery refused at its Enter is HELD AGAIN (held 1, pending 0), on the paste road (codex) and on the keys
/// road (claude) alike, so C1 changes nothing there; the held steer line's flush answers the opposite pair (#261, its
/// own row in lifetime.rs). Mutant: only the Enter's predicates made unconditional (validator's control) puts a CR
/// into the replacement.
#[test]
fn no_enter_reaches_a_pane_changed_between_the_text_and_its_enter_on_either_road() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "pr-enter");
    for (backend, at_sign, pasted) in [("codex", "\u{ff20}", true), ("claude", "@", false)] {
        let (t, at, old) = recorder(&server, &format!("enter-{backend}"), backend, "queue");
        let line = format!("[tmm chat 03:00] lead: @dev ENTER-{backend}-285");
        let mut text = road(&line.replace('@', at_sign), pasted);
        text.pop();
        let swapped = std::rc::Rc::new(std::cell::RefCell::new(None));
        let (hook_at, hook_file, hook_old, want) = (at.clone(), swapped.clone(), old.clone(), text.clone());
        crate::tmux::BEFORE_ENTER.with(|h| {
            *h.borrow_mut() = Some(Box::new(move || {
                crate::test_wait::until("the old recorder holds the whole text", std::time::Duration::from_secs(10), || std::fs::read(&hook_old).unwrap_or_default().len() >= want.len());
                *hook_file.borrow_mut() = Some(arm(&hook_at, &format!("enter-new-{}", hook_at.len())));
            }))
        });
        deliver(&t.s, "dev", &t.target(), &line, 0, "");
        crate::tmux::BEFORE_ENTER.with(|h| *h.borrow_mut() = None);
        let new = swapped.borrow_mut().take().expect("the seam ran: the pane was changed after the text");
        let into_new = fenced(&at, &new);
        assert!(into_new.is_empty(), "{backend}: the changed pane got {:?}", String::from_utf8_lossy(&into_new));
        assert_eq!(String::from_utf8_lossy(&std::fs::read(&old).unwrap_or_default()), String::from_utf8_lossy(&text), "{backend}: the old pane holds the text and no Enter");
        assert_eq!((held(&t.s, "dev"), pending(&t.s, "dev")), (1, 0), "{backend}: refused at its Enter, the immediate delivery is held again");
    }
}

/// codex: every delivery pasted (its `@` typed as `＠`), every verbatim line typed. Mutants: a codex that pastes its
/// commands, or types its deliveries, is red here.
#[test]
fn codex_pastes_every_delivery_and_types_every_verbatim_command() {
    every_kind("codex", "\u{ff20}", true, false);
}

/// pi: both doors pasted (#85), unchanged.
#[test]
fn pi_pastes_both_doors() {
    every_kind("pi", "\u{ff20}", true, true);
}

/// claude: both doors typed, unchanged (its `@` opens no picker: typed as is).
#[test]
fn claude_types_both_doors() {
    every_kind("claude", "@", false, false);
}

/// Board #312: `/model X` sent to a pi of this build reaches the pane as our extension's command, by the hub's door and
/// by the held one; to a pi of an older build, and for a command with no argument, the line goes as it is.
#[test]
fn a_sent_pi_model_is_typed_as_the_command_that_saves_it() {
    let scope = crate::tmux::test_support::GlobalSocket::hold();
    let server = crate::tmux::test_support::PrivateTmux::start(&scope, "pr-312");
    for (tag, env, line, want) in [
        ("now", serde_json::json!([["TMM_PI_MODEL", "p/a"], ["TMM_PI_THINKING", ""]]), "/model p/b", "/tmm-model p/b"),
        ("picker", serde_json::json!([["TMM_PI_MODEL", "p/a"], ["TMM_PI_THINKING", ""]]), "/model", "/model"),
        ("old", serde_json::json!([["PI_TELEMETRY", "0"]]), "/model p/b", "/model p/b"),
    ] {
        let (t, at, file) = recorder(&server, &format!("m312-{tag}"), "pi", "queue");
        let home = crate::projects::managed_home(&t.s, "dev").unwrap();
        crate::projects::recipe::update_recipe(&home, |r| r.as_mut().unwrap()["env"] = env).unwrap();
        send_into(&t.s, "dev", &t.target(), line).expect("typed");
        assert_eq!(String::from_utf8_lossy(&fenced(&at, &file)), String::from_utf8_lossy(&road(want, true)), "{tag}");
        if tag == "now" {
            let file = arm(&at, "m312-held");
            busy(&t.s, "dev");
            assert!(matches!(command_when_idle(&t.s, "dev", &t.target(), "/thinking high", "m1", "human"), Ok(WhenIdle::Waiting(_))));
            end(&t.s, "dev");
            flush(&t.s, "dev");
            assert_eq!(String::from_utf8_lossy(&fenced(&at, &file)), String::from_utf8_lossy(&road("/tmm-thinking high", true)), "held");
        }
    }
}
