//! The one exit for an answer (board #263, ruling 263-1 (2)): its frame first (serialised, #265's bound noted,
//! #266's slow line, queued for the socket's one writer), THEN the typing its request still owes, on the blocking
//! pool. The request runs in its own detached task, so a socket closed meanwhile (the frame's send then fails, and is
//! ignored as it always was) does not stop the typing. The typing step logs its end when it took a second or more,
//! and a panic in it by name with the windows it did not reach.
use super::rpc::Response;
use super::Outbound;

/// Queue `response` to `method` (produced since `started`; `post_id` a post's client id, #266; `kind` the peer's,
/// `Peer::kind`) on `out`, then run its typing, and log what the typing says.
pub(super) async fn send(out: &tokio::sync::mpsc::UnboundedSender<Outbound>, method: &str, kind: &str, started: std::time::Instant, post_id: Option<&str>, mut response: Response) {
    let body = serde_json::to_string(&response).unwrap();
    super::frame_bound::note(method, kind, body.len());
    super::frame_bound::slow(method, started.elapsed(), post_id, &response);
    let _ = out.send(Outbound::Encrypted(body));
    let typing = std::mem::take(&mut response.typing);
    if typing.is_empty() {
        return;
    }
    // The method as it is: a request owes typing only when dispatch_hub matched one of its deferring arms
    // (`Held::deliver_after_answer`), so it is that arm's literal and never a client's text. Not #266's
    // label helper, which goes with that temporary line (hub-composer.md § the removal).
    let label = method.to_string();
    let typed = tokio::task::spawn_blocking({
        let label = label.clone();
        move || typing.after_answer(&label)
    })
    .await;
    match typed {
        Ok(Some(line)) => eprintln!("{line}"),
        Ok(None) => {}
        Err(e) => eprintln!("✗ typing after the answer did not finish: {label}: {e}"),
    }
}
