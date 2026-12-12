//! Board #261, rulings 261-6 to 261-8: a post's rows are decided as `deliver_gated` decides a NEW line. Table-driven:
//! every backend class (no input mode, queue, steer, and dsh's strict readiness, ready or not) with its turn idle,
//! busy or unknown (#394: the log cannot be read), with and without an older line held; each case on two sessions set
//! up alike, one through main's door (`deliver_with` / `deliver`), one through the post's (`record_held` of the post's
//! row, then `deliver_recorded_with`). The two give the same typing and the same rows. The one ruled difference: a
//! window whose recipe cannot be read is not KNOWN to have no mode, so its row keeps #394's protection (261-8).
use super::*;

/// The window's turn made unknown: its log holds a row that does not decode, and the process forgets what it saw.
fn unknown(s: &str) {
    let old = crate::projects::now() - 60;
    crate::projects::with_store(|st| st.insert_dated_activity(s, "dev", old * 1000, "prompt", "a turn", "", "app", "", "")).unwrap();
    telemetry::forget_process_state(s);
    telemetry::test_exec_sql(&format!("UPDATE activity SET win = CAST(win AS BLOB) WHERE session = '{s}'"));
    telemetry::recover_on_start();
    assert!(!telemetry::turn_known(s, "dev"), "{s}: unknown");
}

const OLDER: &str = "[tmm chat 03:00] lead: @dev older";
const NEW: &str = "[tmm chat 03:01] lead: @dev new";

/// (what was typed, held rows, typed rows, steered events) since `from` typings.
fn outcome(s: &str, from: usize) -> (Vec<String>, usize, usize, usize) {
    let steered = telemetry::recent_events(s, 0).into_iter().filter(|e| e.kind == "steered").count();
    (typed()[from..].to_vec(), held(s, "dev"), pending(s, "dev"), steered)
}

#[test]
fn a_posts_row_is_decided_as_main_decides_a_new_line_for_every_backend_class() {
    let mut scratch = crate::tmux::Scratch::new("rec-classes");
    // (class, the recipe's backend and mode, what main's door reads as the mode)
    let classes: [(&str, &str, &str, Option<&'static str>); 3] = [("none", "claude", "", None), ("queue", "codex", "queue", Some("queue")), ("steer", "codex", "steer", Some("steer"))];
    let mut cases = 0;
    for (class, backend, recipe_mode, mode) in classes {
        for turn in ["idle", "busy", "unknown"] {
            for older in [false, true] {
                let tag = format!("rec-{class}-{turn}-{older}");
                let (main, post) = (scratch.session(&format!("{tag}-main")), scratch.session(&format!("{tag}-post")));
                fake();
                for s in [&main, &post] {
                    agent_with_recipe(&scratch, s, "dev", backend, recipe_mode);
                    if older {
                        telemetry::record_held(s, "dev", OLDER, 0, "m-older").unwrap();
                    }
                    match turn {
                        "busy" => busy(s, "dev"),
                        "unknown" => unknown(s),
                        _ => {}
                    }
                }
                let from = typed().len();
                deliver_with(&main, "dev", "t", NEW, 0, "m-new", || mode);
                let on_main = outcome(&main, from);
                let from = typed().len();
                telemetry::record_held(&post, "dev", NEW, 0, "m-new").unwrap();
                deliver_recorded_with(&post, "dev", "t", || mode);
                assert_eq!(outcome(&post, from), on_main, "{tag}: the post's row as main's new line");
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 18, "every case ran");
}

/// Board #267 (ruling 267-1 (E)): roads 2 to 5 (a board note's `--notify`, the hand-off brief, an ask's close, a fired
/// wake) took ONE old door, the routed loop's `deliver_for` (through `deliver_routed_with`), with the mode read from
/// the recipe; each now holds its row in its own transaction and is delivered by `deliver_recorded`. The same table:
/// every class, idle, busy or unknown, with and without an older line held; the old door's answer is the new one's.
#[test]
fn a_roads_row_is_decided_as_the_routed_loops_door_decided_its_line_for_every_backend_class() {
    old_door_against_the_held_row("rec-roads", |s| { deliver_for(s, "dev", "t", NEW, 0, "m-new", None); });
}

/// Board #271 (ruling 271-1 (G), r11): the final reply's return took `deliver_chat_line`'s door, `deliver` with no
/// message id and no lifetime; it now holds its row in the reply's transaction and is delivered by
/// `deliver_recorded`. The same table, every class, turn and older line: the old door's answer is the held row's.
#[test]
fn a_returns_row_is_decided_as_deliver_chat_lines_door_decided_it_for_every_backend_class() {
    old_door_against_the_held_row("rec-return", |s| { deliver(s, "dev", "t", NEW, 0, ""); });
}

/// The table both rows run: `old` types the line through a road's old door on one session; the other session holds
/// the same line as a road's row and delivers it; each case's (typed, held, typed rows, steered) must be equal.
fn old_door_against_the_held_row(tag: &str, old: impl Fn(&str)) {
    let mut scratch = crate::tmux::Scratch::new(tag);
    let classes: [(&str, &str, &str); 3] = [("none", "claude", ""), ("queue", "codex", "queue"), ("steer", "codex", "steer")];
    let mut cases = 0;
    for (class, backend, recipe_mode) in classes {
        for turn in ["idle", "busy", "unknown"] {
            for older in [false, true] {
                let tag = format!("{tag}-{class}-{turn}-{older}");
                let (on_old_door, new) = (scratch.session(&format!("{tag}-old")), scratch.session(&format!("{tag}-new")));
                fake();
                for s in [&on_old_door, &new] {
                    agent_with_recipe(&scratch, s, "dev", backend, recipe_mode);
                    if older {
                        telemetry::record_held(s, "dev", OLDER, 0, "m-older").unwrap();
                    }
                    match turn {
                        "busy" => busy(s, "dev"),
                        "unknown" => unknown(s),
                        _ => {}
                    }
                }
                let from = typed().len();
                old(&on_old_door);
                let on_old = outcome(&on_old_door, from);
                let from = typed().len();
                telemetry::record_held(&new, "dev", NEW, 0, "m-new").unwrap();
                deliver_recorded(&new, "dev", "t");
                assert_eq!(outcome(&new, from), on_old, "{tag}: the road's held row as its old door's line");
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 18, "every case ran");
}

/// Ruling 261-8's condition (validator's note 48): "no input mode" is a positive fact. A window whose recipe cannot be
/// read answers no mode to the reader too, but its row is NOT released into an unknown turn; a known mode-less one is.
#[test]
fn only_a_backend_known_to_have_no_mode_is_released_into_an_unknown_turn() {
    let mut scratch = crate::tmux::Scratch::new("rec-unread");
    let unread = scratch.session("unread");
    let claude = scratch.session("claude");
    fake();
    agent_with_recipe(&scratch, &claude, "dev", "claude", "");
    for s in [&unread, &claude] {
        unknown(s);
        telemetry::record_held(s, "dev", NEW, 0, "m-new").unwrap();
    }
    let from = typed().len();
    deliver_recorded_with(&unread, "dev", "t", || None);
    assert_eq!(outcome(&unread, from), (vec![], 1, 0, 0), "no recipe: the protection stays, held");
    flush_at(&unread, "dev", "t");
    assert_eq!(held(&unread, "dev"), 1, "and every trigger keeps it");
    let from = typed().len();
    deliver_recorded_with(&claude, "dev", "t", || None);
    assert_eq!(outcome(&claude, from), (vec![NEW.to_string()], 0, 1, 0), "claude, known to have no mode: typed");
}

/// Ruling 261-9: main's two answers for a backend with no input mode both stand. A NEW post into a known busy turn
/// is typed at once (the table's "none, busy" cases); a row already HELD waits at a later trigger for a KNOWN busy
/// turn's end (a restore hold's line, #422), and an unknown turn does not keep it.
#[test]
fn a_held_row_for_a_backend_with_no_mode_waits_for_a_known_busy_turn_and_not_for_an_unknown_one() {
    let mut scratch = crate::tmux::Scratch::new("rec-held");
    let s = scratch.session("held");
    fake();
    agent_with_recipe(&scratch, &s, "dev", "claude", "");
    busy(&s, "dev");
    telemetry::record_held(&s, "dev", OLDER, 0, "m-older").unwrap();
    flush_at(&s, "dev", "t");
    assert!(typed().is_empty(), "a known busy turn keeps the held row");
    assert_eq!(held(&s, "dev"), 1);
    end(&s, "dev");
    flush_at(&s, "dev", "t");
    assert_eq!(typed(), vec![OLDER.to_string()], "typed at the turn's end");
    let u = scratch.session("held-unknown");
    agent_with_recipe(&scratch, &u, "dev", "claude", "");
    telemetry::record_held(&u, "dev", NEW, 0, "m-new").unwrap();
    unknown(&u);
    flush_at(&u, "dev", "t");
    assert_eq!(typed().last().map(String::as_str), Some(NEW), "an unknown turn does not keep it");
    assert_eq!(held(&u, "dev"), 0);
}

/// The strict class (dsh, #404): ready or not by its own readiness file, the turn known or not. It needs a tmux server
/// for the pane's process; without one it FAILS by name rather than pass having run nothing.
#[test]
fn a_posts_row_for_a_strict_cli_is_decided_as_main_decides_a_new_line() {
    let mut scratch = crate::tmux::Scratch::new("rec-dsh");
    let mut cases = 0;
    for ready in [false, true] {
        for turn_unknown in [false, true] {
            let tag = format!("rec-dsh-{ready}-{turn_unknown}");
            let mut sessions = Vec::new();
            for side in ["main", "post"] {
                let s = scratch.session(&format!("{tag}-{side}"));
                agent_with_recipe(&scratch, &s, "dev", "dsh", "queue");
                crate::tmux::run_tmux(&["new-session", "-d", "-s", &s, "-n", "dev", "sleep 120"]).expect("the strict cases need a tmux server for the pane's process");
                sessions.push(s);
            }
            fake();
            for s in &sessions {
                if turn_unknown {
                    unknown(s);
                }
            }
            // The two sessions share the scratch project's home: its ready file names one session's pane at a time.
            let ready_for = |s: &str| {
                let file = std::path::Path::new(&scratch.path()).join(".tmm/agents/dev/dsh/tmm/ready");
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                let owner = crate::tmux::find_window_by_name(s, "dev").and_then(|p| crate::tmux::pane_format(&p, "#{pane_pid}")).unwrap();
                std::fs::write(&file, if ready { format!("{owner} %1") } else { String::new() }).unwrap();
            };
            let (main, post) = (&sessions[0], &sessions[1]);
            ready_for(main);
            let from = typed().len();
            deliver(main, "dev", "t", NEW, 0, "m-new");
            let on_main = outcome(main, from);
            ready_for(post);
            let from = typed().len();
            telemetry::record_held(post, "dev", NEW, 0, "m-new").unwrap();
            deliver_recorded(post, "dev", "t");
            assert_eq!(outcome(post, from), on_main, "{tag}: the post's row as main's new line");
            cases += 1;
        }
    }
    assert_eq!(cases, 4, "every strict case ran");
}

/// Board #276 (the item carried from #263): `deliver_recorded` on a window with nothing held returns before it reads
/// the mode (two tmux calls) or takes the turn-fact lock; with a row held it reads the mode once. Counted at the
/// injected reader, not timed.
#[test]
fn a_window_with_nothing_held_reads_no_mode() {
    let mut scratch = crate::tmux::Scratch::new("rec-empty");
    let s = scratch.session("empty");
    fake();
    agent_with_recipe(&scratch, &s, "dev", "claude", "");
    let reads = std::cell::Cell::new(0);
    deliver_recorded_with(&s, "dev", "t", || { reads.set(reads.get() + 1); None });
    assert_eq!(reads.get(), 0, "nothing held: no mode read");
    telemetry::record_held(&s, "dev", NEW, 0, "m-new").unwrap();
    deliver_recorded_with(&s, "dev", "t", || { reads.set(reads.get() + 1); None });
    assert_eq!(reads.get(), 1, "a row held: the mode read once");
}
