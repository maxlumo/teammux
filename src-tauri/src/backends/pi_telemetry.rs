//! The telemetry extension of the pi family (board #71): omp (a fork of pi)
//! and pi both auto-load a TS extension from `<agent-dir>/extensions/` and
//! speak the same `pi.on(event, handler)` API, so ONE generator writes both.
//! The skeleton (the notify helper, the session id, the text of a message,
//! the tool events) is shared; the prompt receipt, the settle edge and the
//! session edge differ by measured version, and each is its dialect's own
//! block. The payloads are claude's dialect, so the normalizer needs no new
//! shapes.

/// Which CLI the extension is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Dialect {
    /// omp 18.15.0.
    Omp,
    /// pi 1.5.0 (board #71).
    Pi,
}

/// The extension for `dialect`, whose notify helper is the shell line
/// `notify` (quoted path + backend + marker comment).
pub(crate) fn extension(notify: &str, dialect: Dialect) -> String {
    // Embedded as a JSON string literal, which is also a valid TS one.
    let cmd = serde_json::to_string(notify).unwrap();
    let (prompt, settle, session) = match dialect {
        Dialect::Omp => (OMP_PROMPT, OMP_SETTLE, OMP_SESSION),
        Dialect::Pi => (PI_PROMPT, PI_SETTLE, PI_SESSION),
    };
    let session = session
        .replace("{ENV_MODEL}", super::pi::ENV_MODEL)
        .replace("{ENV_THINKING}", super::pi::ENV_THINKING)
        .replace("{CMD_MODEL}", super::pi::CMD_MODEL)
        .replace("{CMD_THINKING}", super::pi::CMD_THINKING);
    format!("{}{prompt}{settle}{session}{TAIL}", HEAD.replace("{NOTIFY}", &cmd))
}

/// Everything up to the hook's body; `{NOTIFY}` is the helper's literal.
const HEAD: &str = r#"// TeamMux telemetry hook — auto-generated, rewritten on every start
// (refresh_hooks). Forwards turn edges and tool events to the tmm notify
// helper, which is a no-op outside a tmux pane. Do not edit.
import { spawn } from "node:child_process";

const NOTIFY = {NOTIFY};

function send(payload: Record<string, unknown>): void {
  try {
    const child = spawn("/bin/sh", ["-c", NOTIFY], { stdio: ["pipe", "ignore", "ignore"] });
    child.on("error", () => {});
    child.stdin?.write(JSON.stringify(payload));
    child.stdin?.end();
  } catch {}
}

function sessionId(ctx: any): string {
  try { return String(ctx?.sessionManager?.getSessionId?.() ?? ""); } catch { return ""; }
}

// Board #177: the ids of the session this event is for. omp runs a task
// sub-agent in this process and this hook fires for it too; its session is
// filed INSIDE its parent's (<parent>.jsonl beside a <parent>/ directory
// holding <Name>.jsonl), and its header names the parent's file. That file
// is sent as `parent_session`, so the gateway never takes the sub-agent's
// session for the window's. A session filed beside its parent names none.
function ids(ctx: any): Record<string, string> {
  const out: Record<string, string> = { session_id: sessionId(ctx) };
  try {
    const parent = String(ctx?.sessionManager?.getHeader?.()?.parentSession ?? "");
    const file = String(ctx?.sessionManager?.getSessionFile?.() ?? "");
    if (parent.endsWith(".jsonl") && file.startsWith(parent.slice(0, -".jsonl".length) + "/")) out.parent_session = parent;
  } catch {}
  return out;
}

function textOf(content: unknown): string {
  if (typeof content === "string") return content;
  if (Array.isArray(content)) {
    return content.map((c: any) => (typeof c?.text === "string" ? c.text : "")).join("");
  }
  return "";
}

export default function hook(pi: any): void {
"#;

/// omp 18.15.0's prompt receipt (board #4).
const OMP_PROMPT: &str = r#"  // The prompt receipt (board #4, measured on omp 18.15.0): `input` fires
  // once at submission ingress with exactly the typed text, idle or busy,
  // BEFORE command interpretation and queueing. A typed line that reaches
  // the model arrives as its own `message_end`: a `user` message whose text
  // is the line (an idle prompt and each line steered into a busy run, which
  // gets no new `agent_start`), or for `/skill:<name> args` a `custom`
  // `skill-prompt` message whose `details.prompt` is the typed line (its
  // content and `before_agent_start.prompt` are the expanded skill body).
  // So a typed line is reported when, and only when, a message carrying it
  // ends: once, by content. Typed state that never reaches a message (a
  // builtin like `/hotkeys`, a line withdrawn from the queue) is never
  // attributed to another prompt. Only a message omp attributes to the user
  // (`attribution: "user"`, its own billing/turn-start field; measured on an
  // idle prompt, a steered line and a skill) can carry a typed line, so a
  // stale held line is never matched by an agent redirect or injection with
  // equal text, and a user-attributed message always has its own held entry
  // (equal text reports the same line). Held lines are never evicted or
  // cleared at `agent_end`: a queued line must survive any amount of typing
  // that starts no run, and a line typed as a run ends may start the next
  // one. The list grows only with lines typed that never ran. A message
  // nobody typed (another extension's, a reminder, runtime context) matches
  // nothing. `context` (every model call) is not read.
  let typed: string[] = [];
  const canon = (t: string): string => t.replace(/\s+/g, "");
  pi.on("input", async (event: any, _ctx: any) => {
    if (event?.source !== "interactive" && event?.source !== "rpc") return;
    if (typeof event?.text === "string" && event.text.trim() !== "") typed.push(event.text);
  });
  pi.on("message_end", async (event: any, ctx: any) => {
    try {
      const m = event?.message;
      if (m?.attribution !== "user") return;
      let carried = "";
      if (m?.role === "user") carried = textOf(m.content);
      else if (m?.role === "custom" && m?.customType === "skill-prompt" && typeof m?.details?.prompt === "string") carried = m.details.prompt;
      else return;
      const key = canon(carried);
      if (key === "") return;
      const i = typed.findIndex((t) => canon(t) === key);
      if (i < 0) return;
      const [line] = typed.splice(i, 1);
      send({ hook_event_name: "UserPromptSubmit", prompt: line, ...ids(ctx) });
    } catch {}
  });
"#;

/// omp's settle edge: `agent_end` unless `willContinue`.
const OMP_SETTLE: &str = r#"  // agent_end with willContinue is an auto-continuation, not a settle.
  pi.on("agent_end", async (event: any, ctx: any) => {
    if (event?.willContinue) return;
    let reply = "";
    let failure: any = null;
    try {
      const messages = event?.messages ?? [];
      for (let i = messages.length - 1; i >= 0; i--) {
        const m = messages[i] as any;
        if (m?.role === "assistant") {
          reply = textOf(m.content);
          // Board #39: a turn the provider refused (omp 18.15.0).
          if (m.stopReason === "error") failure = { error_status: m.errorStatus ?? null, error_message: String(m.errorMessage ?? "") };
          break;
        }
      }
    } catch {}
    if (failure) send({ hook_event_name: "StopFailure", ...failure, ...ids(ctx) });
    else send({ hook_event_name: "Stop", last_assistant_message: reply, ...ids(ctx) });
  });
"#;

/// omp's session edge: `session_switch` (board #28).
const OMP_SESSION: &str = r#"  // Board #28: `/new` (and a fork) switches to a NEW session, written at
  // once; reported as claude's SessionStart so a restart resumes it.
  pi.on("session_switch", async (event: any, ctx: any) => {
    send({ hook_event_name: "SessionStart", source: String(event?.reason ?? "switch"), ...ids(ctx) });
  });
"#;

/// pi 1.5.0's prompt receipt (board #71, measured in the live rig, #71 note
/// 9). `input` fires once per typed line with its exact text, idle or
/// steered; the line reaches the model as a `user` message_end (a steered
/// one inside the running turn, with no new `agent_start`), and
/// `/skill:<name> args` as a user message whose text is the expanded
/// `<skill name="<name>" …>…</skill>` then a blank line and the args. pi's
/// messages carry no `attribution` (omp's gate), so a held line is matched
/// by its text, or by its skill name and args.
const PI_PROMPT: &str = r#"  let typed: string[] = [];
  const canon = (t: string): string => t.replace(/\s+/g, "");
  pi.on("input", async (event: any, _ctx: any) => {
    if (event?.source !== "interactive" && event?.source !== "rpc") return;
    if (typeof event?.text === "string" && event.text.trim() !== "") typed.push(event.text);
  });
  const skillOf = (t: string): [string, string] | null => {
    const m = /^\/skill:(\S+)(?:\s+([\s\S]*))?$/.exec(t.trim());
    return m ? [m[1], canon(m[2] ?? "")] : null;
  };
  const expandedSkill = (t: string): [string, string] | null => {
    const m = /^<skill name="([^"]+)"[^>]*>[\s\S]*<\/skill>(?:\n\n([\s\S]*))?$/.exec(t);
    return m ? [m[1], canon(m[2] ?? "")] : null;
  };
  pi.on("message_end", async (event: any, ctx: any) => {
    try {
      const m = event?.message;
      if (m?.role !== "user") return;
      const carried = textOf(m.content);
      const key = canon(carried);
      if (key === "") return;
      let i = typed.findIndex((t) => canon(t) === key);
      const skill = i < 0 ? expandedSkill(carried) : null;
      if (skill) i = typed.findIndex((t) => { const s = skillOf(t); return !!s && s[0] === skill[0] && s[1] === skill[1]; });
      if (i < 0) return;
      const [line] = typed.splice(i, 1);
      send({ hook_event_name: "UserPromptSubmit", prompt: line, ...ids(ctx) });
    } catch {}
  });
"#;

/// pi's settle edge: `agent_end` repeats on a retry, a compaction retry or
/// queued follow-ups, and `agent_settled` is its final edge (its extension
/// docs; measured: one per turn, after `agent_before_settle`). The reply is
/// the last assistant message of the last `agent_end`. pi's assistant
/// message has `stopReason` and `errorMessage` but no `errorStatus`.
const PI_SETTLE: &str = r#"  let ended: any[] | null = null;
  pi.on("agent_end", async (event: any, _ctx: any) => {
    ended = Array.isArray(event?.messages) ? event.messages : [];
  });
  pi.on("agent_settled", async (_event: any, ctx: any) => {
    let reply = "";
    let failure: any = null;
    try {
      const messages = ended ?? [];
      for (let i = messages.length - 1; i >= 0; i--) {
        const m = messages[i] as any;
        if (m?.role === "assistant") {
          reply = textOf(m.content);
          if (m.stopReason === "error") failure = { error_status: null, error_message: String(m.errorMessage ?? "") };
          break;
        }
      }
    } catch {}
    ended = null;
    if (failure) send({ hook_event_name: "StopFailure", ...failure, ...ids(ctx) });
    else send({ hook_event_name: "Stop", last_assistant_message: reply, ...ids(ctx) });
  });
"#;

/// pi's session edge and its model (board #312). `session_start` with its
/// reason (`startup`, `new`, `resume`, `fork`; measured: `startup` at launch,
/// `new` after `/new` under the new id) is reported as claude's SessionStart so
/// a restart resumes the session the pane is in.
///
/// The model and thinking level are NOT on pi's launch line: pi reads its
/// arguments again at every `/new`, so a `--model` there beat whatever the
/// person had saved, for ever. They arrive in the launch environment
/// (`pi::ENV_MODEL`, `pi::ENV_THINKING`) and are applied here once, at
/// `startup`, because a resumed session restores its own over settings.json.
/// They are taken OUT of `process.env` first: a `pi` the agent itself runs from
/// its shell loads this extension too, and must keep its own flags. Applied
/// before the SessionStart is sent, which releases the first held line.
///
/// After `/new` the saved defaults decide. pi reads them itself; this only
/// covers what pi's own reading does not take and the flag did (an id outside
/// its catalogue, a workspace's own `.pi/settings.json`).
///
/// `resolveCliModel` is pi's reading of `--model`, so a definition names the
/// same model it did on the line. `SettingsManager` is pi's own locked writer.
/// Both are exported by pi 1.7.0 and 1.11.0.
///
/// pi reads a model's OWN saved level (`modelThinkingLevels`, its /settings)
/// before the default one, so a level that becomes the agent's default, at a
/// start or by a sent `/thinking`, is saved through `saveLevel`, which removes
/// that entry for the model in use and the default model (board #316). A start
/// whose model pi will not use carries `model_refused` on its SessionStart;
/// the hub says it in the room (`agent_notifications/start_notice.rs`).
const PI_SESSION: &str = r#"  const sdk = (): Promise<any> => import("@earendil-works/pi-coding-agent");
  const say = (ctx: any, text: string, kind: string): void => { try { ctx?.ui?.notify?.(text, kind); } catch {} };
  const settingsOf = async (ctx: any): Promise<any> => {
    const { SettingsManager, getAgentDir } = await sdk();
    return SettingsManager.create(ctx.cwd, getAgentDir());
  };
  const flushed = async (settings: any): Promise<void> => {
    await settings.flush();
    const failed = settings.drainErrors?.() ?? [];
    if (failed.length) throw new Error(`the default was not saved: ${failed[0]?.error?.message ?? "settings.json was not written"}`);
  };
  // `level` as the agent's default, which no model's own saved level outranks at the next /new.
  const saveLevel = (settings: any, ctx: any, level: string): void => {
    const saved = settings.getGlobalSettings();
    if (saved.defaultThinkingLevel !== level) settings.setDefaultThinkingLevel(level);
    for (const [p, m] of [[ctx.model?.provider, ctx.model?.id], [saved.defaultProvider, saved.defaultModel]]) {
      if (settings.getGlobalSettings().modelThinkingLevels?.[`${p}/${m}`] !== undefined) settings.removeModelThinkingLevel(p, m);
    }
  };
  // The session on `model` and `level`; what `model` resolved to, and the level, its own `:<level>` included.
  const use = async (ctx: any, model: string, level: string): Promise<{ found: any; level: string }> => {
    let found: any;
    if (model) {
      const { resolveCliModel } = await sdk();
      const registry = ctx.modelRegistry;
      const all = registry.getAll();
      const r = resolveCliModel({ cliModel: model, cliThinking: level || undefined, modelRuntime: {
        getModels: () => all,
        hasConfiguredAuth: (p: string) => all.some((m: any) => m.provider === p && registry.hasConfiguredAuth(m)),
      } });
      if (!r.model) throw new Error(r.error ?? `Model "${model}" not found.`);
      found = r.model;
      level ||= r.thinkingLevel ?? "";
      if (ctx.model?.provider !== found.provider || ctx.model?.id !== found.id) {
        if (!(await pi.setModel(found))) throw new Error(`No API key for ${found.provider}/${found.id}`);
      }
    }
    if (level && pi.getThinkingLevel() !== level) pi.setThinkingLevel(level);
    return { found, level };
  };
  pi.on("session_start", async (event: any, ctx: any) => {
    const reason = String(event?.reason ?? "startup");
    const refused: Record<string, unknown> = {};
    try {
      if (reason === "startup" && process.env.{ENV_MODEL} !== undefined) {
        const model = process.env.{ENV_MODEL} ?? "";
        const level = process.env.{ENV_THINKING} ?? "";
        delete process.env.{ENV_MODEL};
        delete process.env.{ENV_THINKING};
        const { found, level: on } = await use(ctx, model, level).catch((e: any) => {
          refused.model_refused = { asked: model, using: ctx.model ? `${ctx.model.provider}/${ctx.model.id}` : "", reason: String(e?.message ?? e) };
          throw e;
        });
        const settings = await settingsOf(ctx);
        const saved = settings.getGlobalSettings();
        if (found && (saved.defaultProvider !== found.provider || saved.defaultModel !== found.id)) settings.setDefaultModelAndProvider(found.provider, found.id);
        if (on) saveLevel(settings, ctx, on);
        await flushed(settings);
      } else if (reason === "new") {
        const saved = (await settingsOf(ctx)).getGlobalSettings();
        if (saved.defaultProvider && saved.defaultModel) {
          const id = `${saved.defaultProvider}/${saved.defaultModel}`;
          await use(ctx, id, saved.modelThinkingLevels?.[id] ?? saved.defaultThinkingLevel ?? "");
        }
      }
    } catch (e: any) {
      say(ctx, `TeamMux: this agent's model was not applied: ${e?.message ?? e}`, "error");
    }
    send({ hook_event_name: "SessionStart", source: reason, ...refused, ...ids(ctx) });
  });
  // `/model X` and `/thinking L` sent from the Hub or by `tmm send` are typed
  // as these (`pi::typed_command`): pi's own, given an argument, change the
  // session only and open no picker to press Ctrl+S in. Refused, nothing changes.
  pi.registerCommand("{CMD_MODEL}", { description: "TeamMux: switch the model and save it as this agent's default", handler: async (args: string, ctx: any) => {
    try {
      const want = args.trim().toLowerCase();
      const all = ctx.modelRegistry.getAvailable();
      const named = all.filter((m: any) => `${m.provider}/${m.id}`.toLowerCase() === want);
      const hits = named.length ? named : all.filter((m: any) => m.id.toLowerCase() === want);
      if (hits.length !== 1) throw new Error(hits.length ? `"${args.trim()}" is offered by ${hits.map((m: any) => m.provider).join(", ")}; name it provider/id` : `no model "${args.trim()}"; /model lists them`);
      const [model] = hits;
      if (!(await pi.setModel(model))) throw new Error(`No API key for ${model.provider}/${model.id}`);
      const settings = await settingsOf(ctx);
      settings.setDefaultModelAndProvider(model.provider, model.id);
      await flushed(settings);
      say(ctx, `Default model: ${model.provider}/${model.id}`, "info");
    } catch (e: any) { say(ctx, `/model: ${e?.message ?? e}`, "error"); }
  } });
  pi.registerCommand("{CMD_THINKING}", { description: "TeamMux: set the thinking level and save it as this agent's default", handler: async (args: string, ctx: any) => {
    try {
      const level = args.trim().toLowerCase();
      const before = pi.getThinkingLevel();
      // pi clamps a level the model does not have; what it kept says so.
      pi.setThinkingLevel(level);
      if (pi.getThinkingLevel() !== level) {
        pi.setThinkingLevel(before);
        throw new Error(`"${args.trim()}" is not a level of ${ctx.model?.id ?? "this model"}`);
      }
      const settings = await settingsOf(ctx);
      saveLevel(settings, ctx, level);
      await flushed(settings);
      say(ctx, `Default thinking level: ${level}`, "info");
    } catch (e: any) { say(ctx, `/thinking: ${e?.message ?? e}`, "error"); }
  } });
"#;

/// The tool events and the hook's end, the same in every dialect.
const TAIL: &str = r#"  pi.on("tool_call", async (event: any, ctx: any) => {
    send({ hook_event_name: "PreToolUse", tool_name: event?.toolName ?? "tool", tool_input: event?.input ?? {}, ...ids(ctx) });
  });
  pi.on("tool_result", async (event: any, ctx: any) => {
    send({ hook_event_name: "PostToolUse", tool_name: event?.toolName ?? "tool", tool_input: event?.input ?? {}, ...ids(ctx) });
  });
}
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    /// Run the generated extension under node with a stand-in `pi`
    /// (`pi.on(event, handler)`), replaying `events` (`[name, payload]`) in
    /// order; the notify helper appends each payload to a file, so what
    /// comes back is what the hub would receive. `None` without node.
    fn replay(dialect: Dialect, events: Value) -> Option<Vec<Value>> {
        let node = crate::backends::dsh::tests::which("node")?;
        let dir = crate::config::test_scratch("tmm-pi-ext");
        let sink = dir.join("sink");
        std::fs::create_dir_all(&sink).unwrap();
        let notify = format!("cat > {}/$$.json", crate::shell::quote_always(&sink.to_string_lossy()));
        std::fs::write(dir.join("ext.ts"), extension(&notify, dialect)).unwrap();
        std::fs::write(
            dir.join("driver.ts"),
            format!(
                "import hook from './ext.ts';\nconst h: Record<string, any[]> = {{}};\n\
                 hook({{ on: (e: string, f: any) => {{ (h[e] ??= []).push(f); }}, registerCommand: () => {{}} }});\n\
                 const ctx = {{ sessionManager: {{ getSessionId: () => 'sess-1' }} }};\n\
                 const as = (c: any) => c ? {{ sessionManager: {{ getSessionId: () => c.id, getSessionFile: () => c.file, getHeader: () => c.header }} }} : ctx;\n\
                 for (const [e, p, c] of {events}) for (const f of h[e] ?? []) await f(p, as(c));\n"
            ),
        )
        .unwrap();
        let out = std::process::Command::new(node).arg("driver.ts").current_dir(&dir).stdin(std::process::Stdio::null()).output().unwrap();
        assert!(out.status.success(), "driver failed: {}", String::from_utf8_lossy(&out.stderr));
        let hooks = std::fs::read_dir(&sink).unwrap().map(|e| serde_json::from_str(&std::fs::read_to_string(e.unwrap().path()).unwrap()).unwrap()).collect();
        let _ = std::fs::remove_dir_all(&dir);
        Some(hooks)
    }

    /// Board #177, the emitted field (measured on omp 18.15.0 in the live
    /// rig): a task sub-agent's events carry its own id, and its session file
    /// is filed inside its parent's directory with `parentSession` naming the
    /// parent's file; that file rides as `parent_session`. The window's own
    /// session and a session filed BESIDE the one it names (a fork) send none.
    #[test]
    fn a_sub_agents_events_name_their_parent_session() {
        let parent = "/h/sessions/--w--/2026-11-25T18-36-27-738Z_01a213fe.jsonl";
        let own = json!({"id": "01a213fe", "file": parent, "header": {"type": "session", "id": "01a213fe"}});
        let sub = json!({"id": "01a213ff", "file": "/h/sessions/--w--/2026-11-25T18-36-27-738Z_01a213fe/SubDone.jsonl", "header": {"type": "session", "id": "01a213ff", "parentSession": parent}});
        let fork = json!({"id": "01a21400", "file": "/h/sessions/--w--/2026-11-25T18-40-00-000Z_01a21400.jsonl", "header": {"type": "session", "id": "01a21400", "parentSession": parent}});
        for dialect in [Dialect::Omp, Dialect::Pi] {
            let Some(hooks) = replay(dialect, json!([
                ["agent_start", {}, own], ["session_start", {"reason": "startup"}, sub],
                ["tool_call", {"toolName": "bash", "input": {"command": "echo"}}, sub],
                ["agent_end", {"messages": []}, sub], ["agent_settled", {}, sub],
                ["session_switch", {"reason": "fork"}, fork], ["session_start", {"reason": "fork"}, fork],
                ["agent_end", {"messages": []}, own], ["agent_settled", {}, own],
            ])) else { return };
            let named: Vec<(String, String, String)> = hooks.iter()
                .map(|h| (h["hook_event_name"].as_str().unwrap().into(), h["session_id"].as_str().unwrap().into(), h["parent_session"].as_str().unwrap_or("-").into()))
                .collect();
            for (event, id, parent_of) in &named {
                let want = if id == "01a213ff" { parent } else { "-" };
                assert_eq!(parent_of, want, "{dialect:?} {event} of {id}");
            }
            assert!(named.iter().any(|(e, id, _)| e == "Stop" && id == "01a213ff"), "{dialect:?}: the sub-agent's Stop is sent, named: {named:?}");
            assert!(named.iter().any(|(e, id, _)| e == "PreToolUse" && id == "01a213ff"), "{dialect:?}: its tool call too");
        }
    }

    fn of(hooks: &[Value], event: &str, field: &str) -> Vec<String> {
        let mut v: Vec<String> = hooks.iter().filter(|h| h["hook_event_name"] == event).map(|h| h[field].as_str().unwrap_or("").to_string()).collect();
        v.sort();
        v
    }

    fn typed(text: &str) -> Value {
        json!(["input", { "type": "input", "text": text, "source": "interactive" }])
    }
    fn user(text: &str) -> Value {
        json!(["message_end", { "type": "message_end", "message": { "role": "user", "content": [{ "type": "text", "text": text }] } }])
    }
    fn end(reply: &str) -> Value {
        json!(["agent_end", { "type": "agent_end", "messages": [{ "role": "assistant", "content": [{ "type": "text", "text": reply }], "stopReason": "stop" }] }])
    }
    fn settled() -> Value {
        json!(["agent_settled", { "type": "agent_settled", "aborted": false }])
    }

    /// The measured idle turn (pi 1.5.0, #71 note 9): input, a system
    /// message_end, the user message_end, agent_end, agent_settled. One
    /// prompt, one Stop with the reply.
    #[test]
    fn a_pi_turn_reports_its_prompt_and_one_stop() {
        let system = json!(["message_end", { "type": "message_end", "message": { "role": "system", "content": "" } }]);
        let before = json!(["agent_before_settle", { "type": "agent_before_settle", "outcome": "completed" }]);
        let Some(h) = replay(Dialect::Pi, json!([typed("reply with ready"), system, user("reply with ready"), end("ready"), before, settled()])) else { return };
        assert_eq!(of(&h, "UserPromptSubmit", "prompt"), ["reply with ready"]);
        assert_eq!(of(&h, "Stop", "last_assistant_message"), ["ready"]);
        assert!(h.iter().all(|p| p["session_id"] == "sess-1"));
    }

    /// A line steered into a busy run (measured: `streamingBehavior: steer`,
    /// its user message inside the same run): both lines are reported, once
    /// each, and the run settles once.
    #[test]
    fn a_steered_line_is_its_own_prompt_and_the_run_settles_once() {
        let steer = json!(["input", { "type": "input", "text": "also say steered", "source": "interactive", "streamingBehavior": "steer" }]);
        let Some(h) = replay(Dialect::Pi, json!([typed("run it"), user("run it"), steer, user("also say steered"), end("finished steered"), settled()])) else { return };
        assert_eq!(of(&h, "UserPromptSubmit", "prompt"), ["also say steered", "run it"]);
        assert_eq!(of(&h, "Stop", "last_assistant_message"), ["finished steered"]);
    }

    /// `/skill:greet now` reaches the model as the expanded skill (measured
    /// shape); it is reported as the typed line. Another skill's or other
    /// args' expansion does not match it.
    #[test]
    fn a_skill_line_is_matched_by_its_expansion() {
        let expanded = "<skill name=\"greet\" location=\"/h/skills/greet/SKILL.md\">\nReferences are relative to /h/skills/greet.\n\nSay the word GREETED.\n</skill>\n\nnow";
        let Some(h) = replay(Dialect::Pi, json!([typed("/skill:greet now"), user(expanded), end("GREETED"), settled()])) else { return };
        assert_eq!(of(&h, "UserPromptSubmit", "prompt"), ["/skill:greet now"]);
        let other = expanded.replace("\n\nnow", "\n\nlater");
        let Some(h) = replay(Dialect::Pi, json!([typed("/skill:greet now"), user(&other), end("x"), settled()])) else { return };
        assert!(of(&h, "UserPromptSubmit", "prompt").is_empty(), "other args are another prompt");
    }

    /// Typed state that never reaches a message (a builtin such as
    /// `/hotkeys`) is never attributed to another line, and a user message
    /// nobody typed (an extension's) reports nothing.
    #[test]
    fn only_a_typed_line_that_reaches_the_model_is_reported() {
        let Some(h) = replay(Dialect::Pi, json!([typed("/hotkeys"), user("injected by an extension"), typed("hello"), user("hello"), end("hi"), settled()])) else { return };
        assert_eq!(of(&h, "UserPromptSubmit", "prompt"), ["hello"]);
    }

    /// `agent_end` repeats on a retry; only `agent_settled` ends the turn,
    /// with the LAST run's reply. A provider error on the final run is a
    /// StopFailure with its message (pi has no errorStatus).
    #[test]
    fn a_retry_settles_once_and_an_error_is_a_stop_failure() {
        let failed = json!(["agent_end", { "type": "agent_end", "messages": [{ "role": "assistant", "content": [], "stopReason": "error", "errorMessage": "403 Forbidden" }] }]);
        let Some(h) = replay(Dialect::Pi, json!([typed("go"), user("go"), failed.clone(), end("recovered"), settled()])) else { return };
        assert_eq!(of(&h, "Stop", "last_assistant_message"), ["recovered"]);
        assert!(of(&h, "StopFailure", "error_message").is_empty());
        let Some(h) = replay(Dialect::Pi, json!([typed("go"), user("go"), failed, settled()])) else { return };
        assert_eq!(of(&h, "StopFailure", "error_message"), ["403 Forbidden"]);
        assert!(h.iter().filter(|p| p["hook_event_name"] == "StopFailure").all(|p| p["error_status"].is_null()));
        assert!(of(&h, "Stop", "last_assistant_message").is_empty());
    }

    /// `session_start` (measured: `startup`, then `new` after `/new`) is
    /// claude's SessionStart with its reason.
    #[test]
    fn a_pi_session_start_is_reported_with_its_reason() {
        let Some(h) = replay(Dialect::Pi, json!([["session_start", { "type": "session_start", "reason": "new" }]])) else { return };
        assert_eq!(of(&h, "SessionStart", "source"), ["new"]);
    }

    /// Board #86: both halves of a tool call carry its input (pi's
    /// `tool_result` has `event.input`, extensions.md § tool_result), so the
    /// Post is never a bare tool name; in both dialects (one TAIL).
    #[test]
    fn both_halves_of_a_tool_call_carry_its_input() {
        let input = json!({ "command": "cd x" });
        for dialect in [Dialect::Pi, Dialect::Omp] {
            let events = json!([["tool_call", { "toolName": "bash", "input": input }], ["tool_result", { "toolName": "bash", "input": input, "content": [] }]]);
            let Some(h) = replay(dialect, events) else { return };
            for event in ["PreToolUse", "PostToolUse"] {
                let sent: Vec<&Value> = h.iter().filter(|p| p["hook_event_name"] == event).collect();
                assert_eq!(sent.len(), 1, "{event}");
                assert_eq!(sent[0]["tool_input"], input, "{event} carries the input");
                assert_eq!(sent[0]["tool_name"], "bash");
            }
        }
    }

    /// omp's dialect keeps its own blocks: pi's settle edge and session
    /// edge are not in omp's extension, and omp's are not in pi's.
    #[test]
    fn each_dialect_carries_only_its_own_edges() {
        let omp = extension("N", Dialect::Omp);
        let pi = extension("N", Dialect::Pi);
        assert!(omp.contains("willContinue") && omp.contains("\"session_switch\"") && !omp.contains("agent_settled"));
        assert!(pi.contains("\"agent_settled\"") && pi.contains("\"session_start\"") && !pi.contains("willContinue") && !pi.contains("attribution"));
    }
}
