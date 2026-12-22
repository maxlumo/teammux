//! A start that goes on with another model than the one asked for is said in the room (board #316). pi, asked at a
//! start for a model it has no login for or cannot find, stays on one it can use; since #312 no turn fails on that,
//! so without this line the agent worked on the wrong model with nothing but a note in its own pane.
//!
//! The extension puts it on the SessionStart it sends anyway (`pi_telemetry`), so it is no edge of its own: the line is
//! posted after everything that hook releases, by the road of #39's notice (`RoomPoster::post_final` to the person,
//! discharging no end), typed into no pane. A room that cannot be written owes it, like a final reply.

use super::{AgentNotificationHub, Consume, EndTail};
use serde_json::Value;

impl AgentNotificationHub {
    /// Post what `payload`, a window's own SessionStart, says about a refused model. Managed windows only.
    pub(super) fn say_refused_model(&self, session: String, window: String, payload: &Value) -> Result<(), Consume> {
        let Some(post) = payload.get("model_refused").map(|refused| body(&window, refused)) else { return Ok(()) };
        let home = crate::projects::managed_home_checked(&session, &window).map_err(|e| Consume::Retain(format!("its project could not be read: {e}")))?;
        if home.is_none() {
            return Ok(());
        }
        let reply_to = vec![crate::address::HUMAN.to_string()];
        self.finish_end(EndTail { session, window, post: Some(post), row: None, reply_to, flush: false, agent_session_id: None })
    }
}

/// What is known: the agent, the model asked for, the one in use, the CLI's own reason; and that the one in use is not
/// settled (the saved default is still the refused one, so each `/new` is pi's own pick).
fn body(agent: &str, refused: &Value) -> String {
    let said = |key: &str| Some(refused.get(key)?.as_str()?.trim()).filter(|s| !s.is_empty()).map(crate::backends::shared::room_text);
    let asked = said("asked").unwrap_or_else(|| "(not named)".into());
    let using = said("using").map_or("the model it is on instead could not be read".to_string(), |m| format!("it is on {m} instead"));
    let reason = said("reason").unwrap_or_else(|| "no reason was given".into());
    format!("[tmm] {agent} was not started on its model {asked}; {using}: {}. Until its definition names a model pi can use, pi picks one itself and may pick another at /new.", reason.trim_end_matches('.'))
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use serde_json::json;

    /// The room rows of `session`: (from, to, body).
    fn rows(session: &str) -> Vec<(String, Value, String)> {
        let room = crate::projects::rooms::session_room(session).unwrap();
        let page = crate::projects::rooms::history_page(&room, None, 20);
        page["messages"].as_array().unwrap().iter().map(|m| (m["from"].as_str().unwrap().into(), m["to"].clone(), m["body"].as_str().unwrap().into())).collect()
    }

    struct Real(std::sync::Mutex<Vec<String>>);
    impl RoomPoster for Real {
        fn post_final(&self, session: &str, agent: &str, end: Option<i64>, body: &str, reply_to: &[String]) -> Result<(), String> {
            crate::server::post_final_for_test(session, agent, end, body, reply_to, |to, _| self.0.lock().unwrap().push(to.to_string()))
        }
    }

    /// Through the real inbox and the real room. Each start with a refused model is one line to the person, typed to
    /// nobody; inside an open turn, with a line held behind a start hold, it changes none of the three, nor who the turn
    /// answers; a start that says nothing, a `/new` and a pane that is no managed agent's post nothing; a room not yet there is owed, not lost.
    #[test]
    fn a_refused_model_is_one_room_line_and_no_turn_edge() {
        let scope = crate::tmux::test_support::GlobalSocket::hold();
        let server = crate::tmux::test_support::PrivateTmux::start(&scope, "316-model");
        crate::projects::tests::use_test_store();
        let session = format!("tmm-316-{}", uuid::Uuid::new_v4());
        let ws = crate::config::test_scratch("tmm-316-ws");
        std::fs::create_dir_all(ws.join(".tmm/agents/dev")).unwrap();
        std::fs::write(ws.join(".tmm/agents/dev/launch.json"), "{}").unwrap();
        let dir = ws.to_string_lossy().to_string();
        server.start_session("start_notice", &["new-session", "-d", "-s", &session, "-n", "dev", "-c", &dir, "sleep 60"]);
        server.run(&["new-window", "-d", "-t", &session, "-n", "plain", "-c", &dir, "sleep 60"]).unwrap();
        let pane = |w: &str| server.run(&["display-message", "-p", "-t", &format!("{session}:{w}"), "#{pane_id}"]).unwrap().trim().to_string();
        let (dev, plain) = (pane("dev"), pane("plain"));
        crate::projects::adopt(&session, Some("model-316")).expect("adopt");
        let root = crate::config::test_scratch("tmm-316-hub");
        std::fs::create_dir_all(root.join("inbox")).unwrap();
        let hub = AgentNotificationHub::load_at(root.clone());
        let n = std::cell::Cell::new(0);
        let feed = |pane: &str, payload: Value| {
            n.set(n.get() + 1);
            std::fs::write(root.join("inbox").join(format!("{:03}.json", n.get())), json!({ "backend": "pi", "pane_id": pane, "payload": payload }).to_string()).unwrap();
            hub.consume_inbox();
        };
        let start = |source: &str, refused: Option<Value>| {
            let mut p = json!({ "hook_event_name": "SessionStart", "source": source, "session_id": "s1" });
            if let Some(r) = refused { p["model_refused"] = r; }
            p
        };
        let refused = || Some(json!({ "asked": "mistral/large", "using": "ust/small", "reason": "No API key for mistral/large, key=abcdef0123456789" }));
        let line = "[tmm] dev was not started on its model mistral/large; it is on ust/small instead: No API key for mistral/large, key=<REDACTED>. Until its definition names a model pi can use, pi picks one itself and may pick another at /new.";
        let inbox = || std::fs::read_dir(root.join("inbox")).unwrap().count();

        feed(&dev, start("startup", refused()));
        assert_eq!((inbox(), rows(&session).len()), (1, 0), "no room yet: owed");
        assert_eq!(hub.agent_session_for(&session, "dev", "pi").as_deref(), Some("s1"), "and the start itself is taken");
        let posts = std::sync::Arc::new(Real(Default::default()));
        hub.set_room_poster(posts.clone());
        hub.consume_inbox();
        assert_eq!((inbox(), rows(&session)), (0, vec![("dev".to_string(), json!(["human"]), line.to_string())]));

        let asked = "[tmm chat 2026-12-22 16:10] lead: @dev go on";
        feed(&dev, json!({ "hook_event_name": "UserPromptSubmit", "prompt": asked, "session_id": "s1" }));
        let derived = || crate::projects::telemetry::derive(&session, "dev", 0).state;
        assert_eq!(derived(), "running");
        crate::projects::delivery::begin_start(&session, "dev", Some(crate::backends::Backend::Pi)).unwrap().expect("a start hold");
        crate::projects::telemetry::record_held(&session, "dev", "[tmm chat 2026-12-22 16:11] lead: next", 0, "m1").unwrap();
        let state = || (derived(), turn_epoch(&session, "dev"), crate::projects::delivery::is_starting(&session, "dev"), crate::projects::telemetry::held_rows(&session, "dev").len());
        feed(&dev, start("startup", None));
        let before = state();
        assert_eq!((before.2, before.3), (true, 1), "this pane runs no pi, so its hold stays");
        feed(&dev, start("startup", Some(json!({ "asked": "zz/x", "using": "", "reason": "Model \"zz/x\" not found." }))));
        assert_eq!(state(), before, "as a start without it");
        assert_eq!(rows(&session).last().unwrap().2, "[tmm] dev was not started on its model zz/x; the model it is on instead could not be read: Model \"zz/x\" not found. Until its definition names a model pi can use, pi picks one itself and may pick another at /new.");
        assert!(posts.0.lock().unwrap().is_empty(), "typed into no pane");
        feed(&dev, json!({ "hook_event_name": "Stop", "last_assistant_message": "done", "session_id": "s1" }));
        assert_eq!(rows(&session).last().unwrap().1, json!(["lead"]), "the turn still answers its requester");

        let told = rows(&session).len();
        feed(&dev, start("startup", None));
        feed(&dev, start("new", None));
        feed(&plain, start("startup", refused()));
        assert_eq!((inbox(), rows(&session).len()), (0, told));
        let _ = (std::fs::remove_dir_all(&ws), std::fs::remove_dir_all(&root));
    }
}
