//! Board #177: an omp sub-agent runs in the window's own process, and the
//! telemetry extension fires for it (measured in the live rig on omp 18.15.0:
//! its session_start and agent_end carry the sub-agent's id, and its header
//! names the parent in `parentSession`, sent as `parent_session`). Nothing a
//! sub-agent sends may become the window's conversation id or its reply.
//! Incident (sound-factory, 2026-11-23 07:52): the sub-agent Ascent8's final
//! was posted as omp-2's reply and its id 01a206c6 was later resumed, which
//! omp refused ("Session … not found"), leaving the agent at the shell.
//! In a file of its own because agent_notifications.rs is over the size limit.

// The recipe door pin (recipe.rs) reads an inline `mod tests` as test code.
#[cfg(test)]
mod tests {
    use super::super::*;
    use serde_json::json;

    const WINDOW: &str = "01a1b6ad-a3a9-707b-a614-b533f530c85d";
    const CHILD: &str = "01a206c6-c8ae-7208-8e95-051215c0d80c";
    const PARENT_FILE: &str = "/w/.tmm/agents/omp-2/sessions/-w/2026-11-07T15-43-15-370Z_01a1b6ad-a3a9-707b-a614-b533f530c85d.jsonl";

    /// A managed omp window in a fresh tmux session, the hub fed through its
    /// real inbox, and every posted final caught. `None` without tmux.
    struct Rig {
        session: String,
        ws: std::path::PathBuf,
        root: std::path::PathBuf,
        pane_id: String,
        hub: AgentNotificationHub,
        posts: std::sync::Arc<Spy>,
        seq: std::cell::Cell<u32>,
    }

    struct Spy(std::sync::Mutex<Vec<String>>);
    impl RoomPoster for Spy {
        fn post_final(&self, _s: &str, _a: &str, _end: Option<i64>, body: &str, _reply_to: &[String]) -> Result<(), String> {
            self.0.lock().unwrap().push(body.to_string());
            Ok(())
        }
    }

    impl Drop for Rig {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.ws);
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    impl Rig {
        fn new(server: &crate::tmux::test_support::PrivateTmux, tag: &str) -> Option<Rig> {
            crate::projects::tests::use_test_store();
            let session = format!("tmm-177-{tag}-{}", uuid::Uuid::new_v4());
            let ws = crate::config::test_scratch("tmm-177-ws");
            std::fs::create_dir_all(ws.join(".tmm/agents/omp-2")).unwrap();
            std::fs::write(ws.join(".tmm/agents/omp-2/launch.json"), "{}").unwrap();
            let created = server.run(&["new-session", "-d", "-s", &session, "-n", "omp-2", "-c", &ws.to_string_lossy(), "sleep 60"]).is_ok();
            if !created {
                eprintln!("no tmux server — skipping");
                let _ = std::fs::remove_dir_all(&ws);
                return None;
            }
            let pane_id = server.run(&["display-message", "-p", "-t", &session, "#{pane_id}"]).unwrap().trim().to_string();
            let root = crate::config::test_scratch("tmm-177-hub");
            std::fs::create_dir_all(root.join("inbox")).unwrap();
            let hub = AgentNotificationHub::load_at(root.clone());
            let posts = std::sync::Arc::new(Spy(std::sync::Mutex::new(Vec::new())));
            hub.set_room_poster(posts.clone());
            let rig = Rig { session, ws, root, pane_id, hub, posts, seq: std::cell::Cell::new(0) };
            crate::projects::adopt(&rig.session, Some(&format!("omp-177-{tag}"))).expect("adopt");
            Some(rig)
        }

        fn feed(&self, payload: Value) {
            self.seq.set(self.seq.get() + 1);
            let envelope = json!({ "backend": "omp", "pane_id": self.pane_id, "payload": payload });
            std::fs::write(self.root.join("inbox").join(format!("{:03}.json", self.seq.get())), serde_json::to_vec(&envelope).unwrap()).unwrap();
            self.hub.consume_inbox();
        }

        fn remembered(&self) -> Option<String> {
            self.hub.agent_session_for(&self.session, "omp-2", "omp")
        }

        fn posts(&self) -> Vec<String> {
            self.posts.0.lock().unwrap().clone()
        }
    }

    fn child(mut event: Value) -> Value {
        event["session_id"] = json!(CHILD);
        event["parent_session"] = json!(PARENT_FILE);
        event
    }

    fn prompt() -> Value {
        json!({"hook_event_name": "UserPromptSubmit", "prompt": "[tmm chat 2026-11-23 04:57] human: @explainer go", "session_id": WINDOW})
    }

    fn stop(text: &str, id: &str) -> Value {
        json!({"hook_event_name": "Stop", "last_assistant_message": text, "session_id": id})
    }

    fn start(id: &str) -> Value {
        json!({"hook_event_name": "SessionStart", "source": "startup", "session_id": id})
    }

    /// A1, the incident's order: the window's own turn ends, THEN its
    /// sub-agent (still running in the background) starts and ends. The
    /// window's conversation stays the one a restart resumes.
    #[test]
    fn a_sub_agent_ending_after_the_window_never_becomes_its_conversation() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "177-late");
        let Some(rig) = Rig::new(&server, "late") else { return };
        rig.feed(prompt());
        rig.feed(stop("the window's own answer", WINDOW));
        assert_eq!(rig.remembered().as_deref(), Some(WINDOW));
        rig.feed(child(start(CHILD)));
        assert_eq!(rig.remembered().as_deref(), Some(WINDOW), "a sub-agent's SessionStart is not the window's");
        rig.feed(child(stop("The sparse motion check has now finished", CHILD)));
        assert_eq!(rig.remembered().as_deref(), Some(WINDOW), "a sub-agent's Stop is not the window's");
    }

    /// A1, the ticket's order: the sub-agent's events inside the window's
    /// turn, then the window's own Stop.
    #[test]
    fn a_sub_agent_inside_the_turn_leaves_the_windows_conversation() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "177-inner");
        let Some(rig) = Rig::new(&server, "inner") else { return };
        rig.feed(start(WINDOW));
        rig.feed(prompt());
        rig.feed(child(start(CHILD)));
        rig.feed(child(stop("sub-done", CHILD)));
        assert_eq!(rig.remembered().as_deref(), Some(WINDOW));
        rig.feed(stop("done", WINDOW));
        assert_eq!(rig.remembered().as_deref(), Some(WINDOW));
    }

    /// The same root's other face (11-23 07:43, 07:47, 07:52: three room
    /// lines from omp-2 that were its sub-agents' finals; the rig's
    /// 'lomp: sub-done'): a sub-agent's final is never posted as the agent's
    /// reply; the window's own final is, once.
    #[test]
    fn a_sub_agents_final_is_never_posted_as_the_agents_reply() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "177-reply");
        let Some(rig) = Rig::new(&server, "reply") else { return };
        rig.feed(prompt());
        rig.feed(child(start(CHILD)));
        rig.feed(child(stop("sub-done", CHILD)));
        rig.feed(stop("done", WINDOW));
        rig.feed(child(stop("The sparse motion check has now finished", CHILD)));
        assert_eq!(rig.posts(), vec!["done".to_string()]);
    }

    /// The one definition: omp's payload is a sub-agent's exactly when it
    /// names a parent session; an empty one is the window's own.
    #[test]
    fn omp_names_a_sub_agent_by_its_parent_session() {
        use crate::backends::Backend;
        assert_eq!(Backend::Omp.subagent_thread(&child(stop("x", CHILD))), Some(CHILD));
        assert_eq!(Backend::Omp.subagent_thread(&stop("x", WINDOW)), None);
        assert_eq!(Backend::Omp.subagent_thread(&json!({"hook_event_name": "Stop", "session_id": WINDOW, "parent_session": ""})), None);
        assert_eq!(Backend::Pi.subagent_thread(&child(stop("x", CHILD))), None, "pi ships no sub-agents; not claimed");
    }
}
