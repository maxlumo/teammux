//! The drift guard (board #362 b): a newer installed CLI than its painted
//! shapes were measured on is said once per room. Moved out of `recovery.rs`
//! unchanged (board #225, ruling 225-3); a module of `projects`, as its code
//! was written, and re-exported from `recovery`.

/// The recovery drift warning for `backend` with `installed` installed
/// (board #362 b), or `None` when every shape it knows was measured on that
/// version or a newer one. "Installed", not "running": a pane started before
/// an upgrade still runs the old binary (reviewer P2-3). A detector tied to a CLI's painted text rots silently when the
/// CLI repaints (#346, #361 were found by the owner noticing a stalled
/// agent), so a newer CLI than the one a shape was measured on is said out
/// loud. No action follows from it. Pure.
pub fn drift_warning(backend: crate::backends::Backend, installed: &str) -> Option<String> {
    let version = crate::backends::parse_version(installed)?;
    let mut by_label: Vec<(String, Vec<String>)> = Vec::new();
    let mut ready = false;
    for m in backend.drift_shapes().filter(|m| crate::backends::newer_than_measured(&version, m)) {
        ready |= m.shape == "ready_screen";
        let name = m.words.to_string();
        match by_label.iter_mut().find(|(l, _)| *l == m.label()) {
            Some((_, names)) => names.push(name),
            None => by_label.push((m.label(), vec![name])),
        }
    }
    if by_label.is_empty() {
        return None;
    }
    let measured = by_label.iter().map(|(l, n)| format!("{l} ({})", n.join(", "))).collect::<Vec<_>>().join(" and ");
    Some(format!(
        "screen shapes for {} were measured on {measured}, installed {installed} (used at the next launch) — re-measure when one of them is next seen{}",
        backend.name(),
        // Board #225 (3): what a changed ready screen looks like to a person.
        if ready { "; a start that stays held (\"has not become ready\") is the ready screen" } else { "" }
    ))
}

/// The version of `backend`'s CLI a NEW pane would run: its `--version`
/// answer, with the PATH managed agents launch with (`shared::launch_path`). A
/// pane started before an upgrade may still run the old binary; this is the
/// one the next start gets, so it is said as "installed".
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn installed_version(backend: crate::backends::Backend) -> Option<String> {
    // The pane's own PATH, tmm's directory included (board #215, ruling 215-9).
    let path = crate::backends::shared::launch_path(&std::env::var("PATH").unwrap_or_default());
    crate::backends::shared::installed_version_on(backend.version_program()?, &path, None)
}

/// The drift guard (board #362 b): for each backend recovery has shapes for,
/// compare the installed CLI with the versions its shapes were measured on,
/// and when it is newer post ONE `[tmm]` line in the room of every live
/// project that runs a managed agent of that backend — once per room per
/// change of installed version (`meta` `recovery_drift:<backend>:<room>`
/// holds the last version told, set only on a successful post; a downgrade
/// back to an older version is a change and is said again), so neither a
/// gateway restart nor the daily check repeats it, and a room missed once is
/// told at the next pass. Nothing else
/// follows: no auto-action, no retry loop. Fail-soft throughout.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn check_drift() {
    check_drift_with(&installed_version, &|project, backend| {
        let Ok(panes) = crate::tmux::list_panes(&project.session) else { return false };
        panes.iter().any(|p| {
            super::is_managed_in(Some(project.path.as_str()), &p.window_name)
                && super::agents::detect_pane(Some(project.path.as_str()), p).is_some_and(|a| a.backend == backend.name())
        })
    }, &|room, line| super::rooms::post(room, "tmm", line).is_ok());
}

/// `check_drift` with what it asks of the machine injected: the installed
/// version, whether a project runs a managed agent of a backend, and the post
/// into a room (true = posted). Returns how many rooms were told.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn check_drift_with(
    installed: &dyn Fn(crate::backends::Backend) -> Option<String>,
    runs: &dyn Fn(&super::Project, crate::backends::Backend) -> bool,
    post: &dyn Fn(&str, &str) -> bool,
) -> usize {
    let projects = match super::with_store(|s| s.list_projects(false)) {
        Ok(list) => list,
        Err(_) => return 0,
    };
    let mut total = 0;
    for backend in crate::backends::Backend::ALL {
        if backend.drift_shapes().next().is_none() {
            continue;
        }
        let Some(installed) = installed(backend) else { continue };
        let Some(warning) = drift_warning(backend, &installed) else { continue };
        let mut told = 0;
        for project in &projects {
            // Per ROOM (reviewer P1): the record is "this room was told this
            // version", set only when its post succeeded, so a room whose post
            // failed or whose panes could not be read, and a room that starts
            // running the backend later, are told at the next pass, and a
            // room already told is never told again. The room is the
            // project's stable identity (a session rename keeps it).
            let room = if project.room.is_empty() { format!("proj:{}", project.session) } else { project.room.clone() };
            let key = format!("recovery_drift:{}:{room}", backend.name());
            if super::with_store(|s| s.meta_get(&key)).ok().flatten().as_deref() == Some(installed.as_str()) {
                continue;
            }
            if !runs(project, backend) {
                continue;
            }
            if post(&room, &format!("[tmm] {warning}")) && super::with_store(|s| s.meta_set(&key, &installed)).is_ok() {
                told += 1;
            }
        }
        if told > 0 {
            eprintln!("projects: {warning} (told {told} project room(s))");
        }
        total += told;
    }
    total
}

/// At gateway start (after the first capture ticks have adopted the live
/// sessions) and then once a day.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub async fn drift_loop() {
    tokio::time::sleep(std::time::Duration::from_secs(60)).await;  // wait: the first capture ticks adopt the live sessions before the first drift check (60 s after start)
    loop {
        let _ = tokio::task::spawn_blocking(check_drift).await;
        tokio::time::sleep(std::time::Duration::from_secs(24 * 60 * 60)).await;  // wait: the next daily drift check, once every 24 hours
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Board #362 b: the warning names every shape measured on an older CLI
    /// than the one running, grouped by version, and nothing when none is.
    #[test]
    fn a_newer_cli_than_the_shapes_were_measured_on_is_said_once_in_words() {
        use crate::backends::Backend;
        assert_eq!(drift_warning(Backend::Kiro, "2.31.0").as_deref(), Some(
            "screen shapes for kiro were measured on ≤ 2.18.1 (stream error, model unavailable) and 2.28.0 (high traffic, too many requests, conversation blocked), installed 2.31.0 (used at the next launch) — re-measure when one of them is next seen"));
        assert_eq!(drift_warning(Backend::Kiro, "2.28.0").as_deref(), Some(
            "screen shapes for kiro were measured on ≤ 2.18.1 (stream error, model unavailable), installed 2.28.0 (used at the next launch) — re-measure when one of them is next seen"),
            "the upper-bound shapes are unmeasured on any kiro after 2.18.1");
        assert_eq!(drift_warning(Backend::Kiro, "2.18.1"), None);
        assert_eq!(drift_warning(Backend::Claude, "2.1.284"), None, "running what was measured");
        assert_eq!(drift_warning(Backend::Claude, "2.1.200"), None, "older than measured is not drift");
        assert!(drift_warning(Backend::Claude, "2.1.288").unwrap().contains("measured on 2.1.284 (Bedrock 5xx), installed 2.1.288 (used at the next launch)"));
        assert_eq!(drift_warning(Backend::Codex, "0.162.1").as_deref(), Some(
            "screen shapes for codex were measured on 0.154.0 (auth expired), installed 0.162.1 (used at the next launch) — re-measure when one of them is next seen"),
            "codex joins the guard with its one person-needed shape");
        // Board #225 (3): the structural ready screens join the same line.
        assert_eq!(drift_warning(Backend::Claude, "2.1.319").as_deref(), Some(
            "screen shapes for claude were measured on 2.1.284 (Bedrock 5xx), installed 2.1.319 (used at the next launch) — re-measure when one of them is next seen"),
            "the ready screen's own version is not drift");
        assert_eq!(drift_warning(Backend::Claude, "2.1.320").as_deref(), Some(
            "screen shapes for claude were measured on 2.1.284 (Bedrock 5xx) and 2.1.319 (ready screen), installed 2.1.320 (used at the next launch) — re-measure when one of them is next seen; a start that stays held (\"has not become ready\") is the ready screen"));
        assert_eq!(drift_warning(Backend::Codex, "0.167.0").as_deref(), Some(
            "screen shapes for codex were measured on 0.154.0 (auth expired) and 0.166.0 (ready screen), installed 0.167.0 (used at the next launch) — re-measure when one of them is next seen; a start that stays held (\"has not become ready\") is the ready screen"));
        assert_eq!(drift_warning(Backend::Kimi, "9.0.0"), None, "kimi: marker anywhere, no structural screen to drift");
        assert_eq!(drift_warning(Backend::Codex, "0.154.0"), None);
        assert_eq!(drift_warning(Backend::Grok, "1.0.5"), None, "no shape, nothing to drift");
        assert_eq!(drift_warning(Backend::Kiro, "garbage"), None);
    }

    /// Board #362 b, the posting, once per ROOM per change of installed
    /// version (reviewer P1; round 2): each room running the backend gets one line; a room
    /// whose post fails is told at the next pass and the room already told
    /// gets nothing extra; a room that starts running the backend later is
    /// told at the next pass; a restart (another pass) repeats nothing; a
    /// newer version is said again in every room, and so is a downgrade back; a project that does not run
    /// it hears nothing; a CLI that cannot be asked says nothing. The posts
    /// are recorded, not written to the shared test room log (a real post
    /// there took seq 1 from the legacy-import test running beside it).
    #[test]
    fn the_drift_warning_is_posted_once_per_room_and_version_and_a_missed_room_is_told_later() {
        use crate::backends::Backend;
        use std::cell::RefCell;
        super::super::tests::use_test_store();
        let tag = uuid::Uuid::new_v4().simple().to_string()[..8].to_string();
        let mk = |name: &str| super::super::Project {
            id: format!("{name}-{tag}"), name: format!("{name}-{tag}"), path: format!("/tmp/drift-{name}-{tag}"), icon: None,
            session: format!("drift-{name}-{tag}"), adopted: false, autostart: false, created_at: 1_000,
            last_up_at: None, last_seen_at: None, archived: false, room: format!("room:{name}-{tag}"),
        };
        let (a, b, later, none) = (mk("a"), mk("b"), mk("later"), mk("none"));
        for p in [&a, &b, &later, &none] { super::super::with_store(|s| s.insert_project(p)).unwrap(); }
        let posted = RefCell::new(Vec::<(String, String)>::new());
        let failing = RefCell::new(vec![b.room.clone()]);
        let post = |room: &str, line: &str| {
            if failing.borrow().iter().any(|r| r == room) { return false; }
            posted.borrow_mut().push((room.to_string(), line.to_string()));
            true
        };
        let lines = |p: &super::super::Project| posted.borrow().iter().filter(|(r, _)| *r == p.room).map(|(_, l)| l.clone()).collect::<Vec<_>>();
        let version = RefCell::new(None::<&str>);
        let installed = |k: Backend| (k == Backend::Kiro).then(|| version.borrow().map(str::to_string)).flatten();
        let running = RefCell::new(vec![a.id.clone(), b.id.clone()]);
        let runs = |p: &super::super::Project, k: Backend| k == Backend::Kiro && running.borrow().contains(&p.id);
        assert_eq!(check_drift_with(&installed, &runs, &post), 0, "kiro cannot be asked: nothing said");
        *version.borrow_mut() = Some("2.31.0");
        assert_eq!(check_drift_with(&installed, &runs, &post), 1, "a is told; b's post fails");
        assert_eq!((lines(&a).len(), lines(&b).len()), (1, 0));
        assert!(lines(&a)[0].starts_with("[tmm] screen shapes for kiro") && lines(&a)[0].contains("installed 2.31.0 (used at the next launch)"));
        // b recovers, and `later` starts running kiro: both are told at the next pass; a is not told again.
        failing.borrow_mut().clear();
        running.borrow_mut().push(later.id.clone());
        assert_eq!(check_drift_with(&installed, &runs, &post), 2);
        assert_eq!((lines(&a).len(), lines(&b).len(), lines(&later).len()), (1, 1, 1));
        assert!(lines(&none).is_empty(), "a project that does not run kiro hears nothing");
        assert_eq!(check_drift_with(&installed, &runs, &post), 0, "a restart or the daily check repeats nothing");
        *version.borrow_mut() = Some("2.32.1");
        assert_eq!(check_drift_with(&installed, &runs, &post), 3, "a newer CLI is said again in every room that runs it");
        // A downgrade is a change too (orchestrator, round 2): the room keeps the LAST version told.
        *version.borrow_mut() = Some("2.31.0");
        assert_eq!(check_drift_with(&installed, &runs, &post), 3, "back to 2.31.0 is said again");
        assert_eq!(check_drift_with(&installed, &runs, &post), 0);
        for p in [&a, &b, &later, &none] { let _ = super::super::with_store(|s| s.delete_project(&p.id)); }
    }
}
