//! The reply edge of a turn's end, and of a Stop replayed for an end that still owes its reply (board #193).

use super::*;

/// The payload fields a Stop's reply text is read from, in order. `tmm_reply` comes first: it is the body a first
/// pass resolved from a mutable session file and kept with the Stop (`keep_body`), so every replay reads that text
/// inline, as claude's is, and never asks the session file again (ruling 193-4).
pub(super) const INLINE_REPLY: &[&str] = &[KEPT_REPLY, "message", "last_assistant_message", "lastAssistantMessage", "assistant_response", "task_subject"];
const KEPT_REPLY: &str = "tmm_reply";

#[cfg(test)]
thread_local! {
    /// Test seam: the next `keep_body` write fails once.
    static REFUSE_KEEP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
#[cfg(test)]
thread_local! {
    /// Test witness: the log lines `keep_body` wrote for a body it did not keep, on this thread.
    static NOT_KEPT: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}
/// Test witness: take the not-kept lines said on this thread.
#[cfg(test)]
pub(crate) fn take_not_kept_lines_for_test() -> Vec<String> { NOT_KEPT.with(|r| r.take()) }
/// Test seam: refuse this thread's next `keep_body` write once.
#[cfg(test)]
pub(crate) fn refuse_next_keep_for_test() { REFUSE_KEEP.with(|r| r.set(true)); }

/// Keep a reply body the Stop does not carry inline (kiro's and kimi's `reply_fallback`, read from the CLI's session
/// file, which can change or vanish before a replay) IN the kept envelope's own payload, before the end that will
/// owe it is written (ruling 193-4: the text that made an end owe is the text its replay posts). Written to a
/// temporary file beside it and renamed over it, so the envelope is whole either way. A failed write keeps the Stop
/// with nothing written (`Retain`). Without the durable log no end owes anything, and nothing is kept.
/// What is kept is the BOUNDED text the room stores (`stored_reply`, the post's own function), so a replay posts
/// exactly what the first pass would have. Our write never makes a Stop its reader refuses (ruling 193-6): a
/// replacement over the reader's ceiling (`payload::MAX_HOOK_PAYLOAD_BYTES`) is not written, the envelope stays as
/// it was, and one log line says so; that one replay then reads the source again, as before #193.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) fn keep_body(envelope: &InboxEnvelope, body: Option<&str>) -> Result<(), Consume> {
    let (Some(body), Some(path)) = (body, envelope.path.as_deref()) else { return Ok(()) };
    let inline = envelope.payload.as_object().is_some_and(|p| string_field(p, INLINE_REPLY).is_some());
    if inline || !crate::projects::telemetry::persists() {
        return Ok(());
    }
    let keep = |e: String| Consume::Retain(format!("its reply could not be kept with it ({e})"));
    #[cfg(test)]
    if REFUSE_KEEP.with(|r| r.replace(false)) {
        return Err(keep("test: the write was refused".into()));
    }
    let mut kept: Value = serde_json::from_slice(&std::fs::read(path).map_err(|e| keep(e.to_string()))?).map_err(|e| keep(e.to_string()))?;
    let Some(payload) = kept.get_mut("payload").and_then(Value::as_object_mut) else { return Err(keep("its payload is not an object".into())) };
    payload.insert(KEPT_REPLY.into(), Value::String(stored_reply(body)));
    let bytes = serde_json::to_vec(&kept).map_err(|e| keep(e.to_string()))?;
    if bytes.len() as u64 > payload::MAX_HOOK_PAYLOAD_BYTES {
        let line = format!("⚠  {}: its reply was not kept with it: the envelope would be {} bytes, over the reader's {}", path.display(), bytes.len(), payload::MAX_HOOK_PAYLOAD_BYTES);
        eprintln!("{line}");
        #[cfg(test)]
        NOT_KEPT.with(|r| r.borrow_mut().push(line));
        return Ok(());
    }
    let tmp = path.with_extension("json.keep");
    std::fs::write(&tmp, bytes).map_err(|e| keep(e.to_string()))?;
    std::fs::rename(&tmp, path).map_err(|e| keep(e.to_string()))
}

impl AgentNotificationHub {
    /// Who an end answers, and the end a replayed Stop RETRIES. `takes_edge`: the end closes the reply edge (a
    /// completion, or a provider failure a person must clear). A Stop for an idle window whose latest end still
    /// owes its reply is THAT end's retry: it is answered from the prompts of the turn that end closed, and posted
    /// under that end's id (`telemetry::owed_end`). Any failed read keeps the Stop, with nothing written or posted
    /// (ruling 193-2): never "owes nothing" or "no requester".
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub(super) fn end_edge(&self, session: &str, window: &str, takes_edge: bool) -> Result<(Option<i64>, Vec<String>), Consume> {
        if !takes_edge {
            return Ok((None, Vec::new()));
        }
        let keep = |e: String| Consume::Retain(format!("the end it may retry could not be read ({e})"));
        let Some(end) = crate::projects::telemetry::owed_end(session, window).map_err(keep)? else {
            return Ok((None, self.take_reply_targets(session, window)));
        };
        // A memo left in memory is never that end's: the durable prompts are.
        self.end_turn(session, window);
        let mut targets = Vec::new();
        crate::projects::telemetry::for_each_input_of_end(session, window, end, |senders| join_targets(&mut targets, senders.to_vec())).map_err(keep)?;
        targets.retain(|t| t != window);
        Ok((Some(end), targets))
    }

    /// The phone consumes no inbox and keeps no durable end: an end's edge is the live one.
    #[cfg(any(target_os = "android", target_os = "ios"))]
    pub(super) fn end_edge(&self, session: &str, window: &str, takes_edge: bool) -> Result<(Option<i64>, Vec<String>), Consume> {
        Ok((None, if takes_edge { self.take_reply_targets(session, window) } else { Vec::new() }))
    }
}
