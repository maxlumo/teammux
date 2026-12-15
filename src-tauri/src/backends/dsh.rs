//! The dsh backend's own knowledge (board #404): every fact about how
//! DeepSeek Harness is driven lives here — one file to touch when it changes.
//!
//! DeepSeek Harness 0.2.0-rc.2 (`npm i -g @deepseek-ai/dsh`, bin `dsh`),
//! measured 2026-10-16 in a scratch `DSH_HOME` and a scratch tmux session:
//!
//! * dsh ships web, desktop, headless, acp and sdk front ends and NO
//!   interactive terminal UI. The owner's shape (10-16): the agent's pane is
//!   an idle shell; a delivered line runs ONE resumed headless turn as a
//!   visible command and the pane returns to its prompt.
//! * `DSH_HOME` relocates everything (profiles, sessions, credentials,
//!   storages, the user-global `AGENTS.md`); `DSH_AGENTS_HOME` the shared
//!   agents root (default `~/.agents`). The isolated home is `<home>/dsh`.
//! * a profile is four files under `profiles/<name>/` (package.json naming
//!   the bundles, pnpm-workspace.yaml, cordis.yml, cordis.patch.yml); the
//!   `tmm` profile here is `dsh-base` + `dsh-headless`, the shipped headless
//!   template's shape. `dsh --profile tmm [--session-id <id>] -- <task>` runs
//!   one turn and exits; `--` keeps a task that starts with `-` a task.
//! * a LOCAL plugin mounts by absolute path (`- insert: [{id, name}]`), and
//!   it MUST sit in a directory whose package.json has a name and a version:
//!   the deepseek-official route sends the active plugin inventory with every
//!   request and otherwise fails each one with `REQUEST_EXTENSION` (measured
//!   both ways). The name is therefore fixed and neutral (`PLUGIN_NAME`).
//! * `session/event (session, ev)` carries every durable event: `turn/start`,
//!   `user/message` (`source.kind == "user"` is the prompt), `tool/call`
//!   `{callId, name, arguments}`, `tool/result` `{message: {toolCallId}}`
//!   (no name, no input: board #87), `assistant/message`
//!   (`message.content[]` text parts, and the step's `usage`: `inputTokens`,
//!   `outputTokens`, `cacheReadTokens`, `cacheWriteTokens`, `totalTokens`,
//!   where input EXCLUDES the cache reads — 11382 + 384 + 70 = 11836),
//!   `request/context` (`model`, `contextWindow`: 1000000 for deepseek-flash),
//!   `turn/end` (`reason.kind` completed | error). `session.header.id` is
//!   `session-<uuid>`. (Usage and context measured 2026-10-17 on the live
//!   `deepseek` agent's session, board #409.)
//! * `--session-id` resumes exactly (the next turn saw the previous one); an
//!   unknown id fails at once, before any request. Sessions live in
//!   `sessions/<cwd-key>/<id>/`.
//! * SIGINT exits 130 at once and writes NO `turn/end`; the next resumed turn
//!   works and the model knows it was interrupted.
//! * headless has no channel to ask for an approval (the model gave up on an
//!   out-of-workspace write under `ask`), so a managed home runs unattended:
//!   `DSH_PERMISSION_MODE=danger-full-access` — the shipped config's own
//!   switch for sandbox mode AND approval policy `never`.
//! * auth: `DEEPSEEK_API_KEY` from the environment (the deepseek route's own
//!   fallback). A key the user saved through the web UI lives in
//!   `~/.dsh/.credentials.yaml` and is NOT visible in an isolated home.
//! * cold start ≈ 1.7 s before the request.

/// Board #225 (ruling 225-2): a managed dsh's pane runs `exec zsh -i`, so at
/// its prompt the foreground process is that zsh, never a program called
/// dsh (validator-2, #225 note 22, measured on dsh 0.2.0-rc.2). Its own
/// answer is the pid-bound readiness file (`input_ready`).
pub(crate) const INPUT_OWNER: super::InputOwner = super::InputOwner::ReadyFile;

/// queue|steer (board #410). A run owns the TTY in raw mode, so a line typed
/// while it runs reaches nobody unless the run's own reader takes it
/// (`LOSES_BUSY_INPUT`): in `queue` (the default) lines for a busy agent are
/// held by delivery and typed after its Stop, which the shell sends once its
/// prompt is back; in `steer` the plugin reads the pane while the root turn
/// is open and hands each line to dsh's `Agent.steer`, and delivery types
/// into it only while that reader claims the pane (`input_ready`).
pub(crate) const SWITCHES_INPUT_MODE: bool = true;
pub(crate) const LOSES_BUSY_INPUT: bool = true;

/// What releases a restored dsh window (board #422 round 3): the managed
/// shell's own readiness file naming that launch (`input_ready_for_launch`).
pub(crate) const RESTORE_EVIDENCE: Option<super::RestoreEvidence> = Some(super::RestoreEvidence::Readiness);

/// The deepseek-official route's reasoning levels (dsh providers guide:
/// "its models already offer off, low, high, and max"); written as the
/// profile's `agent-default-model.reasoningEffort`.
pub(crate) fn effort_values() -> &'static [&'static str] {
    &["off", "low", "high", "max"]
}


/// The shipped default model of the deepseek-official route
/// (`agent-default-model` in dsh-base), used when the definition names none.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) const DEFAULT_MODEL: &str = "deepseek-flash";

/// The provider every managed dsh agent runs on; its key is `KEY_ENV`.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) const PROVIDER: &str = "deepseek-official";
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) const KEY_ENV: &str = "DEEPSEEK_API_KEY";

/// The plugin package's identity. dsh sends the name and version of every
/// active plugin to DeepSeek with each request (the inventory above), so it
/// is fixed: no workspace path, no agent name.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) const PLUGIN_NAME: &str = "tmm-telemetry";
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) const PLUGIN_VERSION: &str = "1.0.0";

/// The launch line: the managed shell REPLACES the pane's own shell (spawn
/// sources the launch script into it), so the managed zsh IS the pane's
/// process — its pid is `#{pane_pid}` — and when it dies the pane dies with
/// it: no ordinary shell is left to read a chat line.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) const LAUNCH: &str = "exec zsh -i";

/// The profile a managed home runs, and the prompt its shell shows.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) const PROFILE: &str = "tmm";
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) const PROMPT: &str = "dsh › ";
/// The prompt while the shell is not yet ready for input (before
/// `zle-line-init` ran): a screen showing `PROMPT` is a shell whose ready
/// file exists.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) const PROMPT_WAIT: &str = "dsh · ";
/// The startup waiter's ready marker: the prompt WITHOUT its trailing space,
/// because a pane capture is trimmed at the end (`capture_pane_plain`) and a
/// fresh prompt is the last thing on screen.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) const READY_MARKER: &str = "dsh ›";

/// The first segment of the vitals row our plugin writes and our shell
/// paints (board #409): `[dsh] · <model> · ctx <used>/<window>`. Only a line
/// that STARTS with it, at column zero, is read — the same rule as claude's
/// `[CC]` row. That rejects an indented, prompt-prefixed or chat-stamped
/// copy, NOT every copy: an output line that itself starts exactly with
/// `[dsh] · ` is read too, and while a run prints it is the newest.
pub(crate) const VITALS_ANCHOR: &str = "[dsh]";

use serde_json::Value;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::path::Path;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use crate::projects::spawn::Rendered;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use crate::projects::store::RegAgent;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use crate::projects::vitals::Vitals;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use super::shared;

/// The plugin a managed dsh profile mounts: it reports the turn to the
/// notify helper in claude's payload dialect and turns Escape into SIGINT.
/// Every handler is wrapped: telemetry never breaks a run.
///
/// * only the agent's OWN session counts: the first ROOT session (no
///   `parentSession`, not a subagent's origin), checked on every event — a
///   subagent's turn, prompt or reply never becomes the window's (#404 P1-B);
/// * ONE writer: every envelope is published synchronously, in event order,
///   with a rising `TMM_HOOK_SEQ` the inbox orders by, so nothing is in
///   flight when the run ends and the shell's Stop is always last (P1-C);
/// * the first user-sourced `user/message` of a turn → `UserPromptSubmit`;
///   `tool/call` → `PreToolUse`; `tool/result` → `PostToolUse` with the
///   call's own name and input, found by its `toolCallId`, and that id as
///   `tool_use_id` on both, so the server folds a result into ITS call even
///   when dsh runs calls in parallel (board #87);
/// * `assistant/message` text is kept, and `turn/end` WRITES the Stop payload
///   (reply + `dsh_reason`) to `$DSH_HOME/tmm/stop.json` — the shell sends it
///   when its prompt is back (see `zshrc`), never the plugin: held lines are
///   typed on Stop, and typed while dsh still owns the TTY they would be lost;
/// * the session id goes to `$DSH_HOME/tmm/session`, the id the next turn resumes;
/// * the vitals row (`VITALS_ANCHOR`, board #409) goes to
///   `$DSH_HOME/tmm/vitals` after every `assistant/message`: the model and
///   window from the last `request/context`, and the context USED, which is
///   the step's `inputTokens + cacheReadTokens + cacheWriteTokens` (what the
///   request carried). The shell paints it when its prompt is back and
///   `sniff_dsh` reads it there;
/// * `requireEnv` (the provider's key variable) unset: the prompt is reported, the Stop is
///   written as an error, ONE plain line goes to stderr and the process exits before any request;
/// * the TTY is raw while the run lasts; a lone ESC (what tmux sends for
///   `Escape`) or ^C sends SIGINT to the process — dsh's own exit path.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn plugin_js(notify: &str) -> String {
    // A JSON string literal is also a valid JS string literal.
    let cmd = serde_json::to_string(notify).unwrap();
    // Test builds only (board #159 B3): the reader's state after each claim, the witness a test reads before an absence; never in a shipped plugin.
    let witness = if cfg!(test) { "\n    try { put('reader-witness', JSON.stringify({ line: reader.state.line, pending: reader.state.pending.length })) } catch {}" } else { "" };
    format!(
        r#"// TeamMux telemetry plugin for DeepSeek Harness — generated, rewritten
// on every start (board #404). Do not edit.
import {{ spawnSync }} from 'node:child_process'
import {{ appendFileSync, mkdirSync, readFileSync, realpathSync, renameSync, unlinkSync, writeFileSync }} from 'node:fs'
import {{ createRequire }} from 'node:module'
import {{ join }} from 'node:path'
import readline from 'node:readline'
import {{ PassThrough }} from 'node:stream'
import {{ pathToFileURL }} from 'node:url'

export const name = '{PLUGIN_NAME}'

const NOTIFY = {cmd}
const STATE = join(process.env.DSH_HOME || '.', 'tmm')
const SESSION_ID = /^session-[A-Za-z0-9-]+$/

function put(file, text) {{
  try {{
    mkdirSync(STATE, {{ recursive: true }})
    const tmp = join(STATE, `.${{file}}.${{process.pid}}`)
    writeFileSync(tmp, text)
    renameSync(tmp, join(STATE, file))
  }} catch {{}}
}}

// The run's ONE writer: every envelope is published synchronously, in dsh's
// event order, each with a sequence number (microseconds, strictly rising,
// shared with the shell through tmm/seq) that orders a same-second pair in
// the inbox. Nothing is ever in flight when the process ends, so the Stop the
// shell sends afterwards is always the last envelope of the turn. Bounded:
// a helper that hangs is killed after HOOK_TIMEOUT_MS.
const HOOK_TIMEOUT_MS = 3000
let lastSeq = 0n
function nextSeq() {{
  if (lastSeq === 0n) {{
    try {{ lastSeq = BigInt(readFileSync(join(STATE, 'seq'), 'utf8').trim()) }} catch {{}}
  }}
  const now = BigInt(Date.now()) * 1000n
  lastSeq = now > lastSeq ? now : lastSeq + 1n
  put('seq', String(lastSeq))
  return String(lastSeq)
}}
// True when the helper published it (exit 0 within the bound). A late or
// failed publish is harmless: the inbox drops any envelope whose tmm_seq is
// not above what it already consumed for this window.
let backlog = false
function send(payload) {{
  try {{
    const seq = nextSeq()
    // One envelope shape for both producers: `{{"tmm_seq":<digits>,…}}`.
    // The settings revision of THIS incarnation rides the line (board #207): a resend by a later shell keeps it.
    const line = JSON.stringify({{ tmm_seq: Number(seq), tmm_settings_rev: process.env.TMM_SETTINGS_REV ?? null, ...payload }})
    // Older envelopes still unsent: this one queues behind them, never ahead
    // — kept, so it WILL be published in order (true: the shell must not
    // report it a second time).
    if (backlog) {{
      try {{ appendFileSync(join(STATE, 'unsent'), line + '\n'); return true }} catch {{ return false }}
    }}
    const r = spawnSync('/bin/sh', ['-c', NOTIFY], {{
      input: line,
      env: {{ ...process.env, TMM_HOOK_SEQ: seq }},
      stdio: ['pipe', 'ignore', 'ignore'],
      timeout: HOOK_TIMEOUT_MS,
      killSignal: 'SIGKILL',
    }})
    return !r.error && r.status === 0
  }} catch {{
    return false
  }}
}}

function textOf(content) {{
  if (!Array.isArray(content)) return ''
  return content.filter((c) => c?.type === 'text' && typeof c.text === 'string').map((c) => c.text).join('')
}}

// Escape and ^C (raw mode turns ^C into a byte) end the run through dsh's
// own SIGINT exit. The handler runs on the event loop, never inside a
// synchronous publish, so no envelope is cut off by it.
function interruptOnEscape() {{
  if (!process.stdin.isTTY) return
  try {{
    process.stdin.setRawMode(true)
    process.on('exit', () => {{ try {{ process.stdin.setRawMode(false) }} catch {{}} }})
    process.stdin.on('data', (d) => {{
      const s = d.toString('latin1')
      if (s === '\x1b' || s.includes('\x03')) {{
        try {{ process.stdin.setRawMode(false) }} catch {{}}
        process.kill(process.pid, 'SIGINT')
      }}
    }})
    process.stdin.resume()
    process.stdin.unref()
  }} catch {{}}
}}

// ---- steer mode (board #410) -------------------------------------------
// The run's input mode, as the shell's home was rendered when this run
// started (`tmm/input_mode`); a registry edit changes the NEXT run.
const MODE = (() => {{ try {{ return readFileSync(join(STATE, 'input_mode'), 'utf8').trim() === 'steer' ? 'steer' : 'queue' }} catch {{ return 'queue' }} }})()
// The run's identity the shell minted at its accept-line (`tmm/run`); the
// readiness claim names it, so a claim another run left is never believed.
const RUN = (() => {{ try {{ return readFileSync(join(STATE, 'run'), 'utf8').trim() }} catch {{ return '' }} }})()
// The restore launch the shell was started by (board #422 round 3), named in
// the claim; empty for any other start.
const LAUNCH = /^[0-9a-f-]{{36}}$/.test(process.env.TMM_LAUNCH || '') ? process.env.TMM_LAUNCH : ''
const LINE_MAX = 256 * 1024

// Control characters made inert for an echo: a pasted escape sequence is
// shown, never replayed into the terminal.
export function inert(text) {{
  return String(text).replace(/[\u0000-\u001f\u007f-\u009f]/g, (c) => {{
    const n = c.charCodeAt(0)
    if (c === '\n') return '⏎'
    if (c === '\x1b') return '␛'
    if (n < 0x20) return String.fromCharCode(0x2400 + n)
    if (n === 0x7f) return '␡'
    return '\ufffd'
  }})
}}

// The pane's line reader for steer mode: bytes in, lines out. Node's own
// key decoder (readline.emitKeypressEvents) frames the bytes — escape
// sequences, bracketed paste, split UTF-8 — and a LEDGER around it says
// whether it is clean: every key's `sequence` must retire exactly the raw
// bytes at the head of the ledger. A key that does not (a replacement
// character for an invalid byte) taints the reader for good; bytes the
// decoder holds without a key yet (half a sequence, half a character, a
// lone ESC before its timeout) are still in the ledger. Only a clean reader
// may hand a line to the shell to RUN (`handoff`). A line with a NUL in it
// (typed or pasted) is refused whole: NUL frames the hand-off record, and
// half a line must never run as a line of its own (review P1-A).
export function makeReader({{ submit, interrupt, notSent, changed = () => {{}} }}) {{
  const decoder = new PassThrough()
  decoder.isTTY = true
  readline.emitKeypressEvents(decoder)
  const st = {{ pending: Buffer.alloc(0), taint: false, line: '', paste: false, overflow: false, nul: false, lastCR: false }}
  const add = (s) => {{
    if (st.overflow) return
    if (Buffer.byteLength(st.line) + Buffer.byteLength(s) > LINE_MAX) st.overflow = true
    else st.line += s
  }}
  const enter = () => {{
    const text = st.line
    const over = st.overflow
    const nul = st.nul
    st.line = ''
    st.overflow = false
    st.nul = false
    if (nul) return notSent('unsupported control byte')
    if (over) return notSent(`line too long (more than ${{LINE_MAX}} bytes)`)
    if (text.trim()) submit(text)
  }}
  decoder.on('keypress', (str, key) => {{
    const seq = Buffer.from(key?.sequence ?? str ?? '', 'utf8')
    // A tainted ledger is never clean again: it stops holding bytes, so
    // what it retains is bounded (review P2-B).
    if (st.taint) {{}}
    else if (seq.length <= st.pending.length && st.pending.subarray(0, seq.length).equals(seq)) st.pending = st.pending.subarray(seq.length)
    else {{ st.taint = true; st.pending = Buffer.alloc(0) }}
    if (seq.includes(0)) st.nul = true
    const name = key?.name
    const wasCR = st.lastCR
    st.lastCR = name === 'return'
    if (name === 'paste-start') {{ st.paste = true; return }}
    if (name === 'paste-end') {{ st.paste = false; return }}
    // The interrupt keys keep their meaning in every state — inside an
    // unfinished paste and in a refused line too (review round 2, P1-C):
    // ^C always, and the decoder's lone `escape` (a paste or arrow prefix is
    // never one). Any other control byte in a paste is kept as text; a decoded
    // sequence in it (ESC[31m) is ignored, neither text nor an interrupt.
    if (key?.ctrl && name === 'c') return interrupt()
    if (name === 'escape' && key?.sequence === '\x1b') return interrupt()
    if (st.paste) {{
      if (name === 'return') return add('\n')
      if (name === 'enter') return wasCR ? undefined : add('\n')
      if (typeof str === 'string') add(str)
      return
    }}
    if (name === 'return') return enter()
    if (name === 'enter') return wasCR ? undefined : enter()
    if (name === 'backspace') {{ st.line = Array.from(st.line).slice(0, -1).join(''); return }}
    if (key?.ctrl || key?.meta || typeof str !== 'string') return
    if (str === '\t' || str >= ' ') add(str)
  }})
  decoder.on('keypress', () => changed())
  // The complete decoder state: nothing undecoded, no paste open, no
  // refused line in progress, never tainted (review P1-B). A clean reader
  // may still hold a person's draft, which is valid to hand back.
  const clean = () => !st.taint && st.pending.length === 0 && !st.paste && !st.overflow && !st.nul
  return {{
    feed(chunk) {{
      if (!st.taint) st.pending = Buffer.concat([st.pending, chunk])
      decoder.write(chunk)
      changed()
    }},
    state: st,
    clean,
    // May a NEW line be typed in now? Clean AND an empty line: a person's
    // draft — typed, or a paste closed before its Enter — is never joined
    // to a delivery (review round 2, P1-B residual).
    admits() {{ return clean() && st.line === '' }},
    // What the reader holds that no key represents yet, made inert.
    unaccounted() {{ return inert(st.pending.toString('utf8')) }},
  }}
}}

// dsh's own message factory, from dsh's own install (a plugin mounted by
// path cannot import the package by name): every steer is a real
// UserMessage with its own id, role and source.
let createUser = null
async function loadFactory() {{
  const require = createRequire(realpathSync(process.argv[1]))
  const m = await import(pathToFileURL(require.resolve('@deepseek-ai/dsh-llm')).href)
  createUser = m.createUserMessage
}}

// One steer: the line is the agent's once `steer()` returns; the echo is
// best effort and never decides that (review P2-A), so an accepted line is
// never handed to the shell as well.
export function steerOnce(agent, make, text, echo) {{
  try {{
    agent.steer(make({{ content: [{{ type: 'text', text }}], source: {{ kind: 'user' }} }}))
  }} catch {{
    return false
  }}
  try {{ echo(`› steer: ${{inert(text).slice(0, 80)}}\n`) }} catch {{}}
  return true
}}

// What a run holds for later (lines read before its turn opened or after
// it ended), under the one bound: past it a line is reported not sent and
// the hand-off is no longer clean, so nothing after a dropped line runs out
// of order (review P2-B).
export function makeHold(notSent) {{
  let bytes = 0
  const h = {{
    over: false,
    take(text) {{
      const n = Buffer.byteLength(text)
      if (!h.over && bytes + n <= LINE_MAX) {{ bytes += n; return true }}
      h.over = true
      notSent(`more than ${{LINE_MAX}} bytes held for after the turn`)
      return false
    }},
    give(text) {{ bytes -= Buffer.byteLength(text) }},
  }}
  return h
}}

// The hand-off to the shell (`tmm/handoff`, NUL-separated, written by
// rename): `clean` + draft + complete lines, which the shell runs one per
// prompt through its own accept-line; anything else (`pending` while the
// process lives, `unclean` at exit) is only shown, as not sent, never run.
export function handoffFields(final, reader, late, over = false) {{
  const draft = reader.state.line
  if (!late.length && !draft && !over && reader.clean()) return null
  if (final && !over && reader.clean()) return ['clean', draft, ...late, 'end']
  const shown = [...late, draft, reader.unaccounted()].filter((s) => s).map(inert).join(' ⏎ ')
  return [final ? 'unclean' : 'pending', shown, 'end']
}}

function steerReader(ctx) {{
  if (!process.stdin.isTTY) return null
  const late = []
  // Lines read before the root turn opened (typed during the cold start,
  // kept by the TTY's queue): steered once it opens.
  const early = []
  let agent = null
  let open = false
  let ended = false
  let raw = false
  const out = process.stderr.isTTY ? process.stderr : null
  // The pane is claimed only while a line typed now would be steered: the
  // root turn open, the factory and the root agent at hand — and the reader
  // admitting a new line (`admits`: clean — nothing undecoded, a lone ESC
  // may be the hub's interrupt; no paste open; no refused line — and no
  // person's draft in the line).
  const claim = () => {{
    const ok = open && raw && createUser !== null && agent !== null && reader.admits()
    try {{
      if (ok) put('steer-ready', `${{process.pid}} ${{RUN}} steer ${{LAUNCH}}`.trimEnd())
      else unlinkSync(join(STATE, 'steer-ready'))
    }} catch {{}}{witness}
  }}
  const handoff = (final) => {{
    const f = handoffFields(final, reader, late, hold.over)
    try {{
      if (f) put('handoff', f.join('\0'))
      else unlinkSync(join(STATE, 'handoff'))
    }} catch {{}}
  }}
  const steerNow = (text) => open && createUser !== null && agent !== null && steerOnce(agent, createUser, text, (s) => process.stderr.write(s))
  const notSent = (why) => {{ try {{ process.stderr.write(`not sent: ${{why}}\n`) }} catch {{}} }}
  const hold = makeHold(notSent)
  const steerEarly = () => {{
    while (early.length && steerNow(early[0])) hold.give(early.shift())
  }}
  const reader = makeReader({{
    submit(text) {{
      if (steerNow(text)) return
      if (!hold.take(text)) return
      if (!open && !ended) {{ early.push(text); return }}
      late.push(text)
      if (ended) handoff(false)
    }},
    changed() {{ claim() }},
    interrupt() {{
      open = false
      claim()
      try {{ out?.write('\x1b[?2004l'); process.stdin.setRawMode(false) }} catch {{}}
      process.kill(process.pid, 'SIGINT')
    }},
    notSent,
  }})
  try {{
    process.stdin.setRawMode(true)
    raw = true
    out?.write('\x1b[?2004h')
    process.on('exit', () => {{
      open = false
      claim()
      late.unshift(...early.splice(0))
      handoff(true)
      try {{ out?.write('\x1b[?2004l'); process.stdin.setRawMode(false) }} catch {{}}
    }})
    process.stdin.on('data', (d) => {{
      reader.feed(d)
      if (ended) handoff(false)
    }})
    process.stdin.resume()
    process.stdin.unref()
  }} catch {{}}
  return {{
    // Settled once the factory is loaded or has failed: `apply` returns it
    // and dsh awaits a plugin's apply before the run's turn opens (measured
    // on 0.2.0-rc.2), so the reader is whole before the first prompt is
    // published and the prompt-settled flush sees its claim (review P1-C).
    // A factory that fails leaves the run in queue behaviour: no claim.
    ready: loadFactory().then(() => {{
      if (open) steerEarly()
      claim()
    }}, () => {{}}),
    turnStart(session) {{
      try {{ agent = ctx.get('agents')?.roots?.().find((a) => a.session === session) ?? null }} catch {{ agent = null }}
      open = true
      ended = false
      steerEarly()
      claim()
    }},
    turnEnd() {{
      open = false
      ended = true
      late.unshift(...early.splice(0))
      claim()
      handoff(false)
    }},
  }}
}}

// The agent's OWN session: the first root session (no parentSession, not a
// subagent's origin) this run sees. A subagent's session — spawned or forked
// in process — never becomes the window's turn, prompt or reply; every event
// is checked against the root, not only the first one.
function isRoot(header) {{
  return header && header.parentSession === undefined && header.origin !== 'subagent'
}}

// Envelopes the previous shell could not publish within its bound
// (tmm/unsent, oldest first) go out first, under their own numbers.
function resendUnsent() {{
  const file = join(STATE, 'unsent')
  let lines = []
  try {{ lines = readFileSync(file, 'utf8').split('\n').filter((l) => l.trim()) }} catch {{ return }}
  const left = []
  for (const line of lines) {{
    let seq = ''
    let rev = null
    try {{ const o = JSON.parse(line); seq = String(o.tmm_seq ?? ''); rev = typeof o.tmm_settings_rev === 'string' ? o.tmm_settings_rev : null }} catch {{}}
    // Published under the revision it was PRODUCED with (board #207), never this incarnation's.
    const env = {{ ...process.env, TMM_HOOK_SEQ: seq }}
    if (rev === null) delete env.TMM_SETTINGS_REV
    else env.TMM_SETTINGS_REV = rev
    const r = left.length || !/^[0-9]+$/.test(seq) ? null : spawnSync('/bin/sh', ['-c', NOTIFY], {{
      input: line, env, stdio: ['pipe', 'ignore', 'ignore'], timeout: HOOK_TIMEOUT_MS, killSignal: 'SIGKILL',
    }})
    if (!r || r.error || r.status !== 0) left.push(line)
  }}
  if (left.length) {{ put('unsent', left.join('\n') + '\n'); backlog = true }}
  else try {{ unlinkSync(file) }} catch {{}}
}}

// The vitals row the shell paints when its prompt is back (`sniff_dsh` reads
// it): `[dsh] · <model> · ctx <used>/<window>`, exact token counts — the
// percentage is computed on the hub, by the one formula every backend that
// reports counts goes through. Without a window or a usage yet: no ctx
// segment; a step without usage keeps the last one.
const count = (v) => (typeof v === 'number' && Number.isFinite(v) && v >= 0 ? Math.round(v) : null)
// What the step's request carried: input (which EXCLUDES cache reads) plus
// the cached prefix read and written. Output is not in it.
function contextUsed(usage) {{
  const input = count(usage?.inputTokens)
  if (input === null) return null
  return input + (count(usage?.cacheReadTokens) ?? 0) + (count(usage?.cacheWriteTokens) ?? 0)
}}
function vitalsRow(model, window, used) {{
  const m = String(model ?? '').replace(/[\u0000-\u001f\u007f\u00b7]/g, '').trim()
  if (!m) return ''
  const parts = ['{VITALS_ANCHOR}', m]
  if (window && used !== null) parts.push(`ctx ${{used}}/${{window}}`)
  return parts.join(' · ')
}}

export function apply(ctx, config) {{
  const required = typeof config?.requireEnv === 'string' ? config.requireEnv : ''
  resendUnsent()
  // Steer mode reads the pane itself (its Escape and ^C included); queue
  // mode keeps the raw-byte interrupt handler.
  const steer = MODE === 'steer' ? steerReader(ctx) : null
  if (!steer) interruptOnEscape()
  let root = null
  let sid = ''
  let awaitingPrompt = false
  let reply = ''
  // The turn's calls by id (board #87): dsh's tool/result names only
  // `message.toolCallId`, so its Post takes the call's name and input from
  // here; cleared at each turn's start.
  const calls = new Map()
  let model = ''
  let window = 0
  let used = null
  ctx.on('session/event', (session, ev) => {{
    try {{
      if (root === null) {{
        let header
        try {{ header = session?.header }} catch {{}}
        const id = String(header?.id ?? '')
        if (!isRoot(header) || !SESSION_ID.test(id)) return
        root = session
        sid = id
        put('session', sid)
      }}
      if (session !== root) return
      const d = ev?.data
      switch (ev?.type) {{
        case 'turn/start':
          awaitingPrompt = true
          reply = ''
          calls.clear()
          steer?.turnStart(session)
          break
        case 'user/message':
          // EVERY user-sourced root message is a prompt — the run's first
          // and each steered line (board #410), whose sender joins the
          // turn's reply edge. A user-ROLE message with any other source
          // (the instructions reminder, runtime context, the skills
          // catalog) never is.
          if (d?.source?.kind === 'user') {{
            const first = awaitingPrompt
            awaitingPrompt = false
            // Marked only once it is published: otherwise the shell reports it.
            if (send({{ hook_event_name: 'UserPromptSubmit', prompt: textOf(d.content), session_id: sid }}) && first) put('prompted', '')
            if (first && required && !process.env[required]) {{
              put('stop.json', JSON.stringify({{ tmm_settings_rev: process.env.TMM_SETTINGS_REV ?? null, hook_event_name: 'Stop', session_id: sid, last_assistant_message: '', dsh_reason: 'error' }}))
              process.stderr.write(`${{required}} is not set\n`)
              process.exit(1)
            }}
          }}
          break
        case 'tool/call': {{
          let input = {{}}
          try {{ input = JSON.parse(d?.arguments ?? '{{}}') }} catch {{}}
          const id = typeof d?.callId === 'string' ? d.callId : ''
          const name = d?.name ?? 'tool'
          if (id) calls.set(id, {{ name, input }})
          send({{ hook_event_name: 'PreToolUse', tool_name: name, tool_input: input, tool_use_id: id, session_id: sid }})
          break
        }}
        case 'tool/result': {{
          // A result whose call this turn never saw keeps its id and no name:
          // the server writes it as its own row, never "the newest" call's.
          const id = typeof d?.message?.toolCallId === 'string' ? d.message.toolCallId : ''
          const c = calls.get(id)
          calls.delete(id)
          send({{ hook_event_name: 'PostToolUse', tool_name: c?.name ?? 'tool', tool_input: c?.input ?? {{}}, tool_use_id: id, session_id: sid }})
          break
        }}
        case 'request/context':
          if (typeof d?.model === 'string') model = d.model
          if (count(d?.contextWindow)) window = count(d.contextWindow)
          break
        case 'assistant/message': {{
          const t = textOf(d?.message?.content)
          if (t.trim()) reply = t
          used = contextUsed(d?.usage) ?? used
          const row = vitalsRow(model, window, used)
          if (row) put('vitals', row)
          break
        }}
        case 'turn/end':
          put('stop.json', JSON.stringify({{ tmm_settings_rev: process.env.TMM_SETTINGS_REV ?? null, hook_event_name: 'Stop', session_id: sid, last_assistant_message: reply, dsh_reason: d?.reason?.kind ?? '' }}))
          steer?.turnEnd()
          break
      }}
    }} catch {{}}
  }})
  // Steer mode: dsh awaits this before the run's turn opens (P1-C).
  return steer?.ready
}}
"#
    )
}

/// The plugin directory's package.json: the neutral identity dsh's
/// inventory sends upstream (`PLUGIN_NAME`, `PLUGIN_VERSION`).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn plugin_package_json() -> String {
    format!(
        "{{\n  \"name\": \"{PLUGIN_NAME}\",\n  \"version\": \"{PLUGIN_VERSION}\",\n  \"private\": true,\n  \"type\": \"module\",\n  \"main\": \"index.mjs\"\n}}\n"
    )
}

/// The `tmm` profile's package.json: the shipped headless template's bundles.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn profile_package_json() -> &'static str {
    "{\n  \"name\": \"dsh-profile-tmm\",\n  \"private\": true,\n  \"dependencies\": {},\n  \"dsh\": {\n    \"profile\": {\n      \"bundles\": [\n        \"@deepseek-ai/dsh-base\",\n        \"@deepseek-ai/dsh-headless\"\n      ]\n    }\n  }\n}\n"
}

/// The profile's pnpm workspace file, as the shipped template writes it.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn profile_workspace_yaml() -> &'static str {
    "packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n"
}

/// The profile root: an empty entry list (the tree is composed as patches).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn profile_cordis_yml() -> &'static str {
    "# dsh profile root — an empty entry list; the tree is the bundles' patches\n# plus cordis.patch.yml. Written by TeamMux.\n[]\n"
}

/// The profile's own patch layer: the plugin, the model (its config is the
/// ONE place the model lives — never the launch line), the LLM session
/// title switched off (it is an extra model request on every first prompt),
/// the definition's MCP servers as native `dsh-mcp-client` rows
/// (`mcp_rows`), and the skill provider pointed at the agent's own skill
/// root only (board #412). Values are JSON strings, which YAML reads as
/// plain strings.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn profile_patch_yml(plugin_entry: &std::path::Path, model: &str, effort: &str, mcp: &str, skill_root: &std::path::Path) -> String {
    let q = |s: &str| serde_json::to_string(s).unwrap();
    let model = model.trim();
    let model = if model.is_empty() { DEFAULT_MODEL } else { model };
    let effort = effort.trim();
    let effort_line = if effort.is_empty() { String::new() } else { format!("    reasoningEffort: {}\n", q(effort)) };
    format!(
        "# Written by TeamMux — regenerated at every spawn and restart (board #404).\n\
         - insert:\n    - id: {PLUGIN_NAME}\n      name: {}\n      config:\n        requireEnv: {}\n{mcp}\
         - id: agent-default-model\n  config:\n    provider: {}\n    model: {}\n{effort_line}\
         - id: session-title-llm\n  disabled: true\n\
         - id: session-log-deepseek\n  config:\n    enabled: false\n\
         - id: plugin-package-inventory-deepseek\n  config:\n    enabled: false\n\
         - id: skill-filesystem\n  config:\n    customSkillDirs: [{}]\n    includeDefaultRoots: false\n    watch: false\n",
        q(&plugin_entry.to_string_lossy()),
        q(KEY_ENV),
        q(PROVIDER),
        q(model),
        q(&skill_root.to_string_lossy()),
    )
}

/// The definition's MCP servers as `dsh-mcp-client` rows inside the patch's
/// `insert` list (board #412), the same servers kiro and claude get
/// natively (`spawn::mcp_defs`). stdio = `command`/`args`/`env`; remote =
/// `streamable-http` `url`/`headers`. A value naming an environment
/// variable (`${VAR}`, `$VAR`, `Bearer ${VAR}`) reads it at launch
/// (`!!js process.env.VAR`, the name already validated as an identifier);
/// every other value is a literal JSON string. What dsh cannot express is
/// REFUSED, never guessed: a server name outside dsh's rule, or a server
/// with neither a command nor a url.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn mcp_rows(defs: &[shared::McpDef]) -> Result<String, String> {
    let q = |s: &str| serde_json::to_string(s).unwrap();
    let env_value = |v: &str| match shared::env_reference(v) {
        Some(name) => format!("!!js \"process.env.{name} ?? ''\""),
        None => q(v),
    };
    let mut out = String::new();
    for m in defs {
        let ok_name = (1..=32).contains(&m.name.len()) && m.name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        if !ok_name {
            return Err(format!("MCP server {:?}: dsh needs a name of 1-32 letters, digits, '_' or '-'", m.name));
        }
        out += &format!("    - id: tmm-mcp-{}\n      name: '@deepseek-ai/dsh-mcp-client'\n      config:\n        serverName: {}\n", m.name, q(&m.name));
        if let Some(url) = &m.url {
            out += &format!("        transport: \"streamable-http\"\n        url: {}\n", q(url));
            if !m.headers.is_empty() {
                out += "        headers:\n";
                for (k, v) in &m.headers {
                    let value = match shared::header_env_reference(v) {
                        Some((name, true)) => format!("!!js \"'Bearer ' + (process.env.{name} ?? '')\""),
                        Some((name, false)) => format!("!!js \"process.env.{name} ?? ''\""),
                        None => q(v),
                    };
                    out += &format!("          {}: {value}\n", q(k));
                }
            }
        } else if let Some(cmd) = &m.command {
            let args: Vec<String> = m.args.iter().map(|a| q(a)).collect();
            out += &format!("        transport: \"stdio\"\n        command: {}\n        args: [{}]\n", q(cmd), args.join(", "));
            if !m.env.is_empty() {
                out += "        env:\n";
                for (k, v) in &m.env {
                    out += &format!("          {}: {}\n", q(k), env_value(v));
                }
            }
        } else {
            return Err(format!("MCP server {:?}: neither a command nor a url", m.name));
        }
    }
    Ok(out)
}

/// Where the agent's own skill root lives (`write_skill_root`).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn skill_root(dsh_home: &Path) -> std::path::PathBuf {
    dsh_home.join("tmm").join("skills")
}

/// The agent's own skill root (board #412): one link per skill of its
/// definition, rebuilt at every render, and the ONLY root the skill provider
/// scans (`includeDefaultRoots: false` keeps the owner's `~/.agents`, the
/// project's `.agents/skills` and dsh's bundled skills out — the AGENTS.md
/// rule). dsh announces these skills to the model in its own catalog and
/// loads them with its `skill` tool, so no index is written into the
/// prompt. Each skill's SKILL.md is checked the way dsh's `parseSkillFile`
/// reads it (`dsh_skill_name`); one dsh would skip is refused with the
/// reason, never rewritten.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn write_skill_root(root: &Path, skills: &[crate::projects::skills::ResolvedSkill]) -> Result<(), String> {
    let names = skills
        .iter()
        .map(|sk| dsh_skill_name(&sk.dir).map_err(|why| format!("skill {:?} ({}): {why}", sk.name, sk.dir.display())))
        .collect::<Result<Vec<_>, _>>()?;
    if root.exists() {
        std::fs::remove_dir_all(root).map_err(|e| format!("clear {}: {e}", root.display()))?;
    }
    std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
    for (sk, name) in skills.iter().zip(&names) {
        std::os::unix::fs::symlink(&sk.dir, root.join(name)).map_err(|e| format!("link skill {name}: {e}"))?;
    }
    Ok(())
}

/// The name dsh 0.2.0-rc.2 catalogs a skill bundle under, or why it would
/// skip it. A validated SUBSET mirroring its `parseSkillFile`, not a second
/// copy of its parser (YAML edge cases can still differ): `SKILL.md` opens
/// with a `---` line and a closing `---` line (each with at most ONE `\r`
/// before its newline, as dsh strips) around a YAML mapping; `name` and
/// `description` are non-empty strings (no fallback to the directory name);
/// the name matches `^[a-z0-9]+(-[a-z0-9]+)*$`; the legacy invocation keys
/// are rejected; `disable-model-invocation` / `user-invocable`, when
/// present, read as a boolean (true/false, 1/0 — `1.0` is the number 1 to
/// dsh's YAML too —, yes/no, on/off).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn dsh_skill_name(dir: &Path) -> Result<String, String> {
    let raw = std::fs::read_to_string(dir.join("SKILL.md")).map_err(|e| format!("no readable SKILL.md ({e})"))?;
    // One `\n`, then at most one `\r`: dsh's `replace(/\r$/, "")`.
    let delim = |l: &str| {
        let l = l.strip_suffix('\n').unwrap_or(l);
        l.strip_suffix('\r').unwrap_or(l) == "---"
    };
    let mut lines = raw.split_inclusive('\n');
    if !lines.next().is_some_and(delim) {
        return Err("SKILL.md does not open with YAML frontmatter".into());
    }
    let mut yaml = String::new();
    let mut closed = false;
    for line in lines {
        if delim(line) {
            closed = true;
            break;
        }
        yaml.push_str(line);
    }
    if !closed {
        return Err("SKILL.md frontmatter is not closed by a --- line".into());
    }
    let data: serde_yaml_ng::Mapping = serde_yaml_ng::from_str(&yaml).map_err(|e| format!("invalid YAML frontmatter ({e})"))?;
    let field = |k: &str| data.get(k).and_then(|v| v.as_str()).filter(|s| !s.is_empty());
    let name = field("name").ok_or("the frontmatter needs a `name` (dsh never uses the directory name)")?;
    if field("description").is_none() {
        return Err("the frontmatter needs a `description`".into());
    }
    let ok_name = name.split('-').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()));
    if !ok_name {
        return Err(format!("the name {name:?} is not lowercase letters and digits joined by '-'"));
    }
    for (legacy, canonical) in [("disableModelInvocation", "disable-model-invocation"), ("modelInvocable", "disable-model-invocation"), ("userInvocable", "user-invocable")] {
        if data.contains_key(legacy) {
            return Err(format!("the field {legacy:?} is unsupported; dsh reads {canonical:?}"));
        }
    }
    for key in ["disable-model-invocation", "user-invocable"] {
        let Some(v) = data.get(key) else { continue };
        let ok = match v {
            serde_yaml_ng::Value::Bool(_) => true,
            serde_yaml_ng::Value::Number(n) => n.as_f64().is_some_and(|n| n == 0.0 || n == 1.0),
            serde_yaml_ng::Value::String(s) => matches!(s.to_ascii_lowercase().as_str(), "1" | "0" | "true" | "false" | "yes" | "no" | "on" | "off"),
            _ => false,
        };
        if !ok {
            return Err(format!("the field {key:?} must be a boolean"));
        }
    }
    Ok(name.to_string())
}

/// The managed shell's `.zshenv`: no system rc files (`/etc/zshrc` and
/// friends are the user's interactive furniture), so the pane is exactly
/// what `zshrc` declares. The environment itself — PATH, the provider key —
/// is inherited from the launching shell.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn zshenv() -> &'static str {
    "# Written by TeamMux — regenerated at every spawn and restart (board #404).\nunsetopt GLOBAL_RCS\n"
}

/// The managed shell's `.zshrc` — the whole "CLI" a dsh agent's pane runs.
///
/// * `accept-line`: a non-empty line becomes ONE visible command,
///   `dsh --profile tmm [--session-id <id>] -- <line>`, the line quoted by
///   zsh itself (`${(q+)BUFFER}`) — the text is never parsed as shell. A
///   line starting `!` runs as a plain shell command (a person's way out).
/// * `zle-line-init` (the prompt is back, ZLE owns the TTY again): when a
///   run was opened, its turn ends exactly once, by its exit status — the
///   plugin's Stop; else 130 is a reply-less interrupt (completed); else a
///   FAILED launch with the exit code (#404 P2-D). A run that never reported
///   its prompt gets it reported first, so the delivery is acknowledged.
///   Both go out after everything the plugin sent (the shared sequence).
///   Held lines are typed on that Stop and arrive as one bracketed paste.
/// * `precmd`: the run's vitals row (the plugin's `tmm/vitals`) is printed
///   once, just above the prompt, where `sniff_dsh` reads it (board #409).
/// * a run the previous shell left open (the window was killed or restarted
///   mid-turn) is ended at this shell's first prompt, as an interrupt: no
///   Stop would ever come for it, and its held lines would wait forever.
/// * `TMM_DSH_SESSION` (the launch line's resume dialect): unset = a fresh
///   conversation, `recent` = keep the recorded session, an id = that one.
/// * `tmm/new` (the app's `/new`): consumed by the next turn this shell
///   starts, which then has no `--session-id`; a resume id handed back by a
///   restart does not outrank it.
/// * Tab inserts itself: a delivered line is typed with send-keys, and a
///   literal tab must not run completion.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn zshrc(notify: &str) -> String {
    let notify = crate::shell::quote_always(notify);
    format!(
        r#"# Written by TeamMux — regenerated at every spawn and restart (board #404).
# The pane of a managed dsh agent: every line you type is a message to it,
# run as one resumed dsh turn; start a line with ! to run a shell command.
zmodload zsh/datetime zsh/zselect
PS1='{PROMPT_WAIT}'
PS2='… '
setopt NO_BANG_HIST INTERACTIVE_COMMENTS
unsetopt FLOW_CONTROL
HISTFILE=$ZDOTDIR/.zsh_history HISTSIZE=1000 SAVEHIST=1000
setopt INC_APPEND_HISTORY
bindkey '^I' self-insert
typeset -g _tmm_state=$DSH_HOME/tmm _tmm_notify={notify} _tmm_status=0
mkdir -p -- $_tmm_state
# Board #53: this shell's ready prompt is dsh's ready marker, so it is shown only
# once the binary has answered for itself (`dsh --version`, what readiness asks
# every CLI). A dsh that is missing or cannot run leaves the prompt at its
# not-ready form and writes no ready file: the start's hold stays, nothing is
# typed, and its timeout says so in the room.
# Its output is never echoed: a failing dsh can print the ready marker itself (round 1,
# validator on ff1eae4a), so the line says only the exit status.
typeset -g _tmm_dsh_ok=0 _tmm_dsh_v= _tmm_dsh_rc=0
_tmm_dsh_v=$(command dsh --version 2>/dev/null) || _tmm_dsh_rc=$?
(( _tmm_dsh_rc == 0 )) && [[ -n $_tmm_dsh_v ]] && _tmm_dsh_ok=1
(( _tmm_dsh_ok )) || print -r -- "teammux: dsh cannot run here (dsh --version exit $_tmm_dsh_rc); this agent is not started"
case ${{TMM_DSH_SESSION-}} in
  '') rm -f -- $_tmm_state/session ;;
  recent) ;;
  *) [[ $TMM_DSH_SESSION =~ '^session-[A-Za-z0-9-]+$' ]] && print -r -- $TMM_DSH_SESSION >| $_tmm_state/session ;;
esac
unset TMM_DSH_SESSION
# The restore launch this shell was started by (board #422 round 3): its
# readiness files name it, so a restore believes only THIS launch's. Kept
# exported: the runs' hooks carry it too.
typeset -g _tmm_launch=${{TMM_LAUNCH-}}
[[ $_tmm_launch =~ '^[0-9a-f-]{{36}}$' ]] || _tmm_launch=
rm -f -- $_tmm_state/ready $_tmm_state/steer-ready
# A run the previous shell never finished — its window was killed or the
# agent restarted mid-turn — still owes its turn an end, or the lines held
# for that turn would wait for a Stop nobody sends: it is ended at this
# shell's first prompt, as an interrupt (the plugin's own Stop if it wrote one).
typeset -g _tmm_stale=0 _tmm_draft= _tmm_replay=0 _tmm_unready=0
typeset -ga _tmm_pending
[[ -e $_tmm_state/open ]] && _tmm_stale=1

# The recorded session, if dsh still has it.
_tmm_session() {{
  local sid= ; local -a seen
  [[ -r $_tmm_state/session ]] && sid=$(<$_tmm_state/session)
  [[ $sid =~ '^session-[A-Za-z0-9-]+$' ]] || return 0
  seen=($DSH_HOME/sessions/*/$sid(N/))
  (( $#seen )) && print -r -- $sid
}}

# One JSON string literal in REPLY.
_tmm_json() {{
  local s=$1
  s=${{s//\\/\\\\}}; s=${{s//\"/\\\"}}
  s=${{s//$'\n'/\\n}}; s=${{s//$'\r'/\\r}}; s=${{s//$'\t'/\\t}}
  s=${{s//[$'\x01'-$'\x1f']/}}
  REPLY="\"$s\""
}}

# Publish one numbered envelope, bounded: the helper's exit status IS the
# receipt (0 only once the envelope is in the inbox, TMM_HOOK_SEQ makes it
# say so); still running after 3 s it is killed. Non-zero = not published.
_tmm_publish() {{
  setopt local_options no_monitor no_notify
  local json=$1 seq=$2 pid i rev
  # The settings revision the envelope was PRODUCED under rides it (board #207): published with that, never ours.
  rev=${{${{json#*\"tmm_settings_rev\":\"}}%%\"*}}
  [[ $json == *'"tmm_settings_rev":"'* ]] || rev=
  ( if [[ -n $rev ]]; then export TMM_SETTINGS_REV=$rev; else unset TMM_SETTINGS_REV; fi
    print -r -- $json | TMM_HOOK_SEQ=$seq /bin/sh -c $_tmm_notify ) >/dev/null 2>&1 &
  pid=$!
  for (( i = 0; i < 60; i++ )); do
    if ! kill -0 $pid 2>/dev/null; then
      wait $pid
      return
    fi
    zselect -t 5
  done
  # Past the bound: TERM, then KILL — a helper that ignores TERM cannot
  # hold the prompt either (review P2) — and reap it.
  kill $pid 2>/dev/null
  zselect -t 10
  kill -KILL $pid 2>/dev/null
  wait $pid 2>/dev/null
  return 1
}}

# Envelopes a killed publish left behind (tmm/unsent), oldest first, under
# their own numbers: sent before anything newer, so the order holds (a copy
# that did land after all is dropped by the inbox as not above its mark).
_tmm_resend() {{
  [[ -s $_tmm_state/unsent ]] || return 0
  local -a lines left; local json
  lines=("${{(@f)$(<$_tmm_state/unsent)}}")
  for json in $lines; do
    [[ -n $json ]] || continue
    if (( $#left )) || ! _tmm_publish $json ${{${{json#\{{\"tmm_seq\":}}%%[^0-9]*}}; then left+=($json); fi
  done
  if (( $#left )); then print -rl -- $left >| $_tmm_state/unsent; else rm -f -- $_tmm_state/unsent; fi
  (( ! $#left ))
}}

# Publish one envelope after everything the run's plugin sent: the sequence
# continues the plugin's (tmm/seq) and only rises, and rides the payload as
# tmm_seq (the inbox drops what is not above its high-water mark).
_tmm_send() {{
  setopt local_options extended_glob
  local now last=0 json
  printf -v now '%.0f' $(( EPOCHREALTIME * 1000000 ))
  [[ -r $_tmm_state/seq ]] && last=$(<$_tmm_state/seq)
  [[ $last == <-> ]] || last=0
  (( now > last )) || now=$(( last + 1 ))
  print -r -- $now >| $_tmm_state/seq
  json="{{\"tmm_seq\":$now,${{1#\{{}}"
  # A payload the run's plugin wrote (stop.json) carries its own revision; anything else is this shell's (board #207).
  if [[ $1 == *'"tmm_settings_rev":'* ]]; then :
  elif [[ -n ${{TMM_SETTINGS_REV-}} && $TMM_SETTINGS_REV == [a-z]##:[0-9]## ]]; then json="{{\"tmm_seq\":$now,\"tmm_settings_rev\":\"$TMM_SETTINGS_REV\",${{1#\{{}}"
  elif [[ -n ${{TMM_SETTINGS_REV-}} ]]; then json="{{\"tmm_seq\":$now,\"tmm_settings_rev\":\"?\",${{1#\{{}}"
  fi
  if _tmm_resend && _tmm_publish $json $now; then return 0; fi
  print -r -- $json >> $_tmm_state/unsent
}}

_tmm_accept() {{
  # Whatever runs now owns the TTY until the next prompt.
  [[ -n ${{BUFFER//[[:space:]]/}} ]] && rm -f -- $_tmm_state/ready
  # A line this shell put in the buffer itself (a handed-off line, a
  # restored draft) is a MESSAGE: never the `!` shell escape, which is a
  # person's own command typed at this prompt (review P1-A).
  local replay=$_tmm_replay
  _tmm_replay=0 _tmm_unready=0
  if (( ! replay )) && [[ $BUFFER == '!'* ]]; then
    BUFFER=${{BUFFER#!}}
  elif [[ $BUFFER == - ]]; then
    # A lone `-` makes dsh read its task from stdin, the pane the plugin
    # owns (board #410): it is not a message.
    zle -I
    print -r -- "not sent: a lone '-' is not a message"
    BUFFER=
  elif [[ -n ${{BUFFER//[[:space:]]/}} ]]; then
    local sid=
    # The new conversation the app asked for (tmm/new) is consumed HERE, by the
    # turn it applies to: it outranks the session the previous shell recorded
    # and a resume id a restart handed back (TMM_DSH_SESSION wrote it above).
    if [[ -e $_tmm_state/new ]]; then rm -f -- $_tmm_state/session $_tmm_state/new; else sid=$(_tmm_session); fi
    rm -f -- $_tmm_state/prompted $_tmm_state/stop.json $_tmm_state/vitals $_tmm_state/steer-ready $_tmm_state/handoff
    print -rn -- $BUFFER >| $_tmm_state/line
    # The run's identity: a steer reader's readiness claim must name it.
    print -r -- "$EPOCHREALTIME.$$" >| $_tmm_state/run
    BUFFER="dsh --profile {PROFILE}${{sid:+ --session-id $sid}} -- ${{(q+)BUFFER}}"
    : >| $_tmm_state/open
  fi
  zle .accept-line
}}
zle -N accept-line _tmm_accept

# The run's vitals row, printed once just above the prompt (the card reads it
# there, board #409).
_tmm_status_of_run() {{
  _tmm_status=$?
  PS1='{PROMPT_WAIT}'
  if [[ -r $_tmm_state/vitals ]]; then
    print -r -- "$(<$_tmm_state/vitals)"
    rm -f -- $_tmm_state/vitals
  fi
}}
precmd_functions=(_tmm_status_of_run $precmd_functions)

# The prompt is back: end the run's turn, exactly once. The plugin's own Stop
# when it wrote one; else exit 130 (Escape, ^C) is an interrupt — completed,
# no reply — and any other end without a Stop is a FAILED launch (dsh missing,
# a bad profile, a crash), with no invented reply. A run that never reported
# its prompt reports it here first, so the delivery is acknowledged.
# zsh turns bracketed paste on only AFTER zle-line-init returns (measured on
# zsh 5.9: a paste landing inside the hook was split into one line per turn), so
# the ready work runs from a one-shot fd handler, which ZLE calls once it is
# waiting for input — paste on, the TTY its own.
_tmm_init() {{
  # Board #53: no ready prompt, no hand-off run and no ready file for a dsh
  # that cannot run.
  (( _tmm_dsh_ok )) || return 0
  # 1) The previous run's Stop comes first when a handed-off line runs now;
  # 2) the hand-off is consumed: a clean record's lines run one per prompt,
  # each through this shell's own accept-line (an fd handler cannot end a
  # line, measured on zsh 5.9), as messages, with no ready file meanwhile;
  # 3) only then the draft comes back into the buffer.
  _tmm_take_handoff
  if (( $#_tmm_pending )); then
    PS1='{PROMPT}'
    [[ -e $_tmm_state/open ]] && _tmm_end_run
    BUFFER=$_tmm_pending[1]
    shift _tmm_pending
    _tmm_replay=1
    zle accept-line
    return
  fi
  if [[ -n $_tmm_draft ]]; then
    BUFFER=$_tmm_draft
    CURSOR=$#BUFFER
    _tmm_draft=
    _tmm_replay=1
  fi
  local fd
  exec {{fd}}</dev/null
  zle -F -w $fd _tmm_ready
}}

# The previous run's hand-off (board #410): what a person typed after its
# turn ended. Only a CLEAN record runs: its complete lines, one per prompt,
# each through this shell's own accept-line; its draft comes back into the
# buffer. Anything else is shown as not sent, and nothing of it runs.
_tmm_take_handoff() {{
  [[ -r $_tmm_state/handoff ]] || return 0
  local -a ho
  ho=("${{(@0)$(<$_tmm_state/handoff)}}")
  rm -f -- $_tmm_state/handoff
  if [[ $ho[-1] == end && $ho[1] == clean ]]; then
    _tmm_draft=$ho[2]
    _tmm_pending+=("${{(@)ho[3,-2]}}")
  elif [[ $ho[-1] == end && -n $ho[2] ]]; then
    zle -I
    print -r -- "not sent: $ho[2]"
  fi
}}
zle -N zle-line-init _tmm_init

_tmm_ready() {{
  local fd=$1
  zle -F $fd
  exec {{fd}}<&-
  # The shell is ready for a typed line only with an EMPTY buffer: a draft
  # given back is the person's until they submit or clear it (the next
  # accept-line, or `_tmm_redraw` on an emptied buffer), so no delivery is
  # ever typed into it (review P1-B). Readiness is written BEFORE the Stop:
  # publishing the Stop is what releases a held line (the stop flush), so
  # that flush must find it — while ZLE cannot read a typed line until this
  # handler has published the Stop, so run N's Stop still precedes the
  # prompt of a line typed now. It names this shell, so a file this shell
  # outlives is never believed.
  if [[ -z $BUFFER ]]; then
    print -r -- "$$ ${{TMUX_PANE-}} $_tmm_launch" >| $_tmm_state/ready
  else
    _tmm_unready=1
  fi
  PS1='{PROMPT}'
  zle reset-prompt
  [[ -e $_tmm_state/open ]] && _tmm_end_run
}}
zle -N _tmm_ready

# A draft the person cleared: the buffer is theirs again and the shell is
# ready (a line held meanwhile goes at the next feed read or delivery).
_tmm_redraw() {{
  (( _tmm_unready || _tmm_replay )) && [[ -z $BUFFER ]] || return 0
  _tmm_replay=0
  if (( _tmm_unready )); then
    _tmm_unready=0
    print -r -- "$$ ${{TMUX_PANE-}} $_tmm_launch" >| $_tmm_state/ready
  fi
}}
zle -N zle-line-pre-redraw _tmm_redraw

# The run's Stop, exactly once (above): sent before anything the next run
# says, a handed-off line included.
_tmm_end_run() {{
  local st=$_tmm_status sid=$(_tmm_session) line= payload
  (( _tmm_stale )) && st=130 _tmm_stale=0
  if [[ ! -e $_tmm_state/prompted ]]; then
    [[ -r $_tmm_state/line ]] && IFS= read -r -d '' line < $_tmm_state/line
    _tmm_json $line
    _tmm_send '{{"hook_event_name":"UserPromptSubmit","session_id":"'$sid'","prompt":'$REPLY'}}'
  fi
  if [[ -r $_tmm_state/stop.json ]]; then
    payload=$(<$_tmm_state/stop.json)
  elif (( st == 130 )); then
    payload='{{"hook_event_name":"Stop","session_id":"'$sid'","last_assistant_message":"","dsh_reason":"interrupted"}}'
  else
    payload='{{"hook_event_name":"Stop","session_id":"'$sid'","last_assistant_message":"","dsh_reason":"error","dsh_exit":'$st'}}'
  fi
  rm -f -- $_tmm_state/open $_tmm_state/prompted $_tmm_state/line $_tmm_state/stop.json
  _tmm_send $payload
}}
"#
    )
}

/// Write every file this backend owns in `home` that depends only on the
/// notify helper: the plugin and the shell. Shared by render and refresh;
/// true when a file changed.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn write_runtime(home: &Path, notify: &str) -> Result<bool, String> {
    let plugin = home.join("dsh").join("plugins").join(PLUGIN_NAME);
    let zsh = home.join("zsh");
    std::fs::create_dir_all(&plugin).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&zsh).map_err(|e| e.to_string())?;
    let mut changed = false;
    for (path, text) in [
        (plugin.join("index.mjs"), plugin_js(notify)),
        (plugin.join("package.json"), plugin_package_json()),
        (zsh.join(".zshenv"), zshenv().to_string()),
        (zsh.join(".zshrc"), zshrc(notify)),
    ] {
        if std::fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
            shared::write_owned(&path, Some(&text))?;
            changed = true;
        }
    }
    Ok(changed)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn render_dsh(
    def: &RegAgent, _name: &str, home: &Path, system_prompt: &str,
    skills: &[crate::projects::skills::ResolvedSkill],
) -> Result<Rendered, String> {
    let dsh_home = home.join("dsh");
    let profile = dsh_home.join("profiles").join(PROFILE);
    std::fs::create_dir_all(&profile).map_err(|e| e.to_string())?;
    let notifications = crate::agent_notifications::AgentNotificationHub::load();
    notifications.ensure_helper()?;
    write_runtime(home, &notifications.helper_command("dsh"))?;

    let entry = dsh_home.join("plugins").join(PLUGIN_NAME).join("index.mjs");
    shared::write_owned(&profile.join("package.json"), Some(profile_package_json()))?;
    shared::write_owned(&profile.join("pnpm-workspace.yaml"), Some(profile_workspace_yaml()))?;
    shared::write_owned(&profile.join("cordis.yml"), Some(profile_cordis_yml()))?;
    let mcp = mcp_rows(&crate::projects::spawn::mcp_defs(def))?;
    let skill_root = skill_root(&dsh_home);
    write_skill_root(&skill_root, skills)?;
    shared::write_atomic(&profile.join("cordis.patch.yml"), &profile_patch_yml(&entry, &def.model, &def.effort, &mcp, &skill_root))?;
    // The mode the plugin reads at the start of each run (board #410).
    shared::write_owned(&dsh_home.join("tmm").join("input_mode"), Some(if def.input_mode == "steer" { "steer\n" } else { "queue\n" }))?;

    // The prompt is the harness home's user-global AGENTS.md (dsh-agent-
    // instructions reads `$DSH_HOME/AGENTS.md` first); DSH_AGENTS_HOME points
    // at the same home, so the user's own `~/.agents/AGENTS.md` stays out.
    // The skills are announced by dsh's own catalog (board #412).
    shared::write_owned(&dsh_home.join("AGENTS.md"), Some(system_prompt))?;

    let dsh = dsh_home.to_string_lossy().to_string();
    Ok(Rendered {
        env: vec![
            ("DSH_HOME".into(), dsh.clone()),
            ("DSH_AGENTS_HOME".into(), dsh),
            ("ZDOTDIR".into(), home.join("zsh").to_string_lossy().to_string()),
            // The shipped config's own switches: unattended (sandbox off,
            // approval never — headless cannot ask), and the OTel session
            // telemetry row removed (any non-empty value opts out, board
            // #408). The two request fields are off in the profile patch.
            ("DSH_PERMISSION_MODE".into(), "danger-full-access".into()),
            ("DSH_TELEMETRY_DISABLED".into(), "1".into()),
        ],
        // `exec`: no outer shell remains for a chat line to fall through to
        // when the managed shell dies (review P1-A2).
        cmd: LAUNCH.into(),
        confirmation: startup_confirmation(),
    })
}

/// dsh's ready screen (board #225): its prompt ANYWHERE on the screen, as
/// before; NOT structural yet (not measured against a shell line).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn composer_ready(screen: &str) -> bool {
    shared::marker_anywhere(screen, &[READY_MARKER])
}

/// No first-use dialog: the empty marker list is "accepted" at once with no
/// keys; readiness is the shell's prompt. A spawn's waiter and a restart's
/// ready edge (board #38) read it.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn startup_confirmation() -> Option<shared::StartupConfirmation> {
    Some(shared::StartupConfirmation {
        markers: Vec::new(),
        ready: composer_ready,
        cli: super::Backend::Dsh,
        accept_keys: Vec::new(),
        timeout: std::time::Duration::from_secs(60),
    })
}

/// Re-render ONLY the profile's patch layer in a home that already has its
/// profile (board #411), from the definition: the model and the effort, and
/// with them the rest of that one document — the definition's MCP rows and
/// the skill provider's root (board #412), which a live write must carry, not
/// drop. Every dsh turn is a fresh process that reads the profile, so this is
/// all a model or effort change needs for the NEXT turn: no restart, no other
/// file rewritten under a running agent (the skill root's links are the
/// render's). The patch is replaced whole (`write_atomic`). `NoConfig` when the
/// home has no profile (never rendered): nothing was written, and nothing is
/// known about what the agent runs; `AlreadyCurrent` when the text is right.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn write_profile_patch(home: &Path, def: &RegAgent) -> Result<super::LiveWrite, String> {
    use super::LiveWrite;
    let dsh_home = home.join("dsh");
    let profile = dsh_home.join("profiles").join(PROFILE);
    if !profile.is_dir() {
        return Ok(LiveWrite::NoConfig);
    }
    let entry = dsh_home.join("plugins").join(PLUGIN_NAME).join("index.mjs");
    let mcp = mcp_rows(&crate::projects::spawn::mcp_defs(def))?;
    let text = profile_patch_yml(&entry, &def.model, &def.effort, &mcp, &skill_root(&dsh_home));
    let path = profile.join("cordis.patch.yml");
    if std::fs::read_to_string(&path).ok().as_deref() == Some(text.as_str()) {
        return Ok(LiveWrite::AlreadyCurrent);
    }
    shared::write_atomic(&path, &text)?;
    Ok(LiveWrite::Written)
}

/// Whether `home` was rendered for dsh (it has the `dsh` directory).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn has_rendered_files(home: &Path) -> bool {
    home.join("dsh").is_dir()
}

/// `/new`: the NEXT turn starts a new conversation, durably (board #411
/// review). The marker `tmm/new` IS the command-side commit, and the only thing
/// the command writes: the managed shell consumes it when it starts the next
/// turn (`_tmm_accept`), removes the recorded session itself and starts the run
/// with no `--session-id`, whatever was recorded or a restart handed back as
/// `TMM_DSH_SESSION`. The command never deletes `tmm/session` after
/// publishing: a shell that consumed the marker meanwhile, and a plugin that
/// recorded the FRESH id, would otherwise lose it to a late delete and the turn
/// after would start fresh again. The old session stays on disk under dsh's
/// `sessions/`. `true` when there was a recorded session to leave.
///
/// REFUSED while a turn runs (`tmm/open` exists from the shell's accept to its
/// prompt): the running turn's plugin records its session when its first event
/// arrives, which could land after the command and be taken for the new
/// conversation; refusing removes that race instead of racing it. The caller
/// sends `/new` again when the prompt is back.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn new_conversation(home: &Path) -> Result<bool, String> {
    let state = home.join("dsh").join("tmm");
    if state.join("open").exists() {
        return Err("a turn is running: wait for it to end, then send /new again".into());
    }
    std::fs::create_dir_all(&state).map_err(|e| e.to_string())?;
    let had = state.join("session").exists();
    shared::write_atomic(&state.join("new"), "")?;
    Ok(had)
}

/// The dsh half of `refresh_hooks`: the plugin and the shell are generated
/// files, rewritten whole when this build's text differs (omp's rule).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn refresh(home: &Path, notify: &str) -> Result<bool, String> {
    if !home.join("dsh").join("profiles").join(PROFILE).is_dir() {
        return Ok(false);
    }
    write_runtime(home, notify)
}

/// Is this managed home's shell at its prompt, ready for a typed line (board
/// #404 review)? The shell's own fact: `zle-line-init` writes `tmm/ready`
/// once ZLE owns the TTY (bracketed paste on), and `accept-line` removes it
/// before running anything. The run between owns the TTY raw, so delivery
/// types into this pane only while the file exists — an app-side end edge
/// (an interrupt) or a lost Stop is never taken for readiness.
///
/// The file names its owner — the managed shell's pid — and is believed only
/// when that pid is the LIVE input owner (review P1-A2): alive, and the
/// pane's own process (`pane_pid`; the managed zsh replaced the pane's shell
/// at launch). A file a dead shell left behind, or one naming any other
/// process, is never a ready pane. Alive excludes a ZOMBIE (board #413): a
/// killed shell its parent has not reaped yet still answers signal 0, but it
/// can read nothing — see `owns_input`.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn input_ready(home: &Path, pane_pid: Option<u32>) -> bool {
    shell_ready(home, pane_pid) || steer_ready(home, pane_pid)
}

/// `input_ready` for a RESTORE launch (board #422 round 3): the same checks,
/// and the file names this launch — `tmm/ready` as `<pid> <pane> <launch>`,
/// `tmm/steer-ready` as `<pid> <run> steer <launch>` — so a readiness file of
/// any other start (a pre-reboot one whose pid was reused included) is not
/// this launch's evidence.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn input_ready_for_launch(home: &Path, pane_pid: Option<u32>, launch: &str) -> bool {
    let state = home.join("dsh").join("tmm");
    // Each file is read ONCE: its launch field and its readiness are judged
    // from the same bytes.
    let read = |file: &str| std::fs::read_to_string(state.join(file)).ok();
    let names = |text: &str, at: usize| text.split_whitespace().nth(at) == Some(launch);
    let shell = read("ready").is_some_and(|t| names(&t, 2) && shell_ready_in(&t, pane_pid));
    shell || read("steer-ready").is_some_and(|t| names(&t, 3) && read("run").is_some_and(|run| steer_ready_in(&t, &run, pane_pid)))
}

/// The managed shell is at its prompt (`tmm/ready`, `<pid> <pane>`).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn shell_ready(home: &Path, pane_pid: Option<u32>) -> bool {
    std::fs::read_to_string(home.join("dsh").join("tmm").join("ready")).is_ok_and(|t| shell_ready_in(&t, pane_pid))
}

/// `shell_ready`, judged from the file's bytes `text`.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn shell_ready_in(text: &str, pane_pid: Option<u32>) -> bool {
    let Some(pid) = text.split_whitespace().next().and_then(|p| p.parse::<i32>().ok()).filter(|p| *p > 1) else { return false };
    if pane_pid != Some(pid as u32) {
        return false;
    }
    owns_input(pid)
}

/// A steer-mode run's reader claims the pane (board #410): `tmm/steer-ready`
/// = `<dsh pid> <run> steer`, written by the plugin only while it owns the
/// TTY raw, holds dsh's message factory and the root agent, and the root
/// turn is open; removed at that turn's end, at an interrupt and at exit.
/// Believed only for THIS run of THIS pane: the pid is a live input owner
/// (`owns_input`), its parent is the pane's process (the managed zsh the
/// run was started by), the run is the one the shell minted last
/// (`tmm/run`), and the mode is the one that reader loaded — a claim another
/// run, another shell or a dead reader left is never readiness.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn steer_ready(home: &Path, pane_pid: Option<u32>) -> bool {
    let state = home.join("dsh").join("tmm");
    let Ok(text) = std::fs::read_to_string(state.join("steer-ready")) else { return false };
    let Ok(run) = std::fs::read_to_string(state.join("run")) else { return false };
    steer_ready_in(&text, &run, pane_pid)
}

/// `steer_ready`, judged from the claim's bytes `text` and the run file's `run`.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn steer_ready_in(text: &str, run: &str, pane_pid: Option<u32>) -> bool {
    let words: Vec<&str> = text.split_whitespace().collect();
    let (pid, claimed) = match words[..] {
        [pid, claimed, "steer"] => (pid, claimed),
        // A restore launch's claim names it (board #422 round 3).
        [pid, claimed, "steer", launch] if launch.len() == 36 && launch.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') => (pid, claimed),
        _ => return false,
    };
    let Some(pid) = pid.parse::<i32>().ok().filter(|p| *p > 1) else { return false };
    if claimed.is_empty() || claimed != run.trim() || pane_pid.is_none() || parent_of(pid) != pane_pid {
        return false;
    }
    owns_input(pid)
}

/// A process's parent: `/proc/<pid>/stat` (the field after the state, past
/// the `)` that ends the command name), else `ps -o ppid=` (macOS).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn parent_of(pid: i32) -> Option<u32> {
    if let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        return stat.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok();
    }
    if Path::new("/proc/self/stat").exists() {
        return None;
    }
    let out = std::process::Command::new("ps").args(["-o", "ppid=", "-p", &pid.to_string()]).output().ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

/// Can process `pid` still read its TTY: it exists and is not a zombie (board
/// #413). Signal 0 answers "exists" for a zombie too. That is the INFERRED
/// cause of the one `the_pane_ends_…` failure in 17 runs (not captured with
/// a `Z` state): tmux closes a pane on its pty's EOF, which can come before
/// the SIGCHLD that reaps the shell, so for a moment the pane is gone and its
/// killed shell is still in the process table. The state comes from
/// `/proc/<pid>/stat` (the field after the `)` that ends the command name,
/// which may itself hold spaces or parens), else from `ps -o stat=` where
/// there is no /proc (macOS) — the same two doors as tmm's `parent_pid`.
/// Anything not read cleanly is UNKNOWN, and unknown is not live. Out of
/// scope: a pid reused by a new process, and a death right after the check.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn owns_input(pid: i32) -> bool {
    // Signal 0 only asks whether the process exists (EPERM: it does).
    let exists = unsafe { libc::kill(pid, 0) } == 0
        || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM);
    if !exists {
        return false;
    }
    let state = match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(stat) => stat.rsplit_once(')').and_then(|(_, rest)| rest.split_whitespace().next()).map(str::to_string),
        // A /proc without this pid: it went between the two questions.
        Err(_) if Path::new("/proc/self/stat").exists() => return false,
        Err(_) => ps_state(std::process::Command::new("ps").args(["-o", "stat=", "-p", &pid.to_string()]).output().ok()),
    };
    owner_verdict(state.as_deref())
}

/// The owner question's answer from what was observed: a live state is an
/// owner; a zombie, a dead task, no observation or a word that is not a state
/// is not — unknown is never taken for live.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn owner_verdict(state: Option<&str>) -> bool {
    state.and_then(state_is_live).unwrap_or(false)
}

/// `ps -o stat=`'s answer for one pid, or `None` when there is no clean one:
/// ps failed, or printed anything but one state word.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn ps_state(out: Option<std::process::Output>) -> Option<String> {
    let out = out.filter(|o| o.status.success())?;
    let text = String::from_utf8(out.stdout).ok()?;
    let mut words = text.split_whitespace();
    let word = words.next()?;
    words.next().is_none().then(|| word.to_string())
}

/// A process state word: `/proc/<pid>/stat` field 3 (one letter), or ps's
/// `stat` (the letter, then flags: `Ss+`, `Z+`). `Some(false)` for a zombie
/// (`Z`) or a dead task (`X`, older kernels `x`), `Some(true)` for any other
/// KNOWN state letter followed only by known flags, and `None` for anything
/// else — `ERROR` or a `STAT` header is a word, not a state. The letters are
/// Linux's (`proc(5)`: R S D Z T t X x K W P I) and macOS's `U`; the flags
/// are procps's (`< N L s l +`) and macOS ps's (`> A E S V W X`).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn state_is_live(word: &str) -> Option<bool> {
    const STATES: &[char] = &['R', 'S', 'D', 'Z', 'T', 't', 'X', 'x', 'K', 'W', 'P', 'I', 'U'];
    const FLAGS: &[char] = &['<', 'N', 'L', 's', 'l', '+', '>', 'A', 'E', 'S', 'V', 'W', 'X'];
    let mut chars = word.chars();
    let first = chars.next().filter(|c| STATES.contains(c))?;
    if !chars.all(|c| FLAGS.contains(&c)) {
        return None;
    }
    Some(!matches!(first, 'Z' | 'X' | 'x'))
}

/// dsh resume dialect, read by the managed shell at start: an exact id, or
/// `recent` for the session the home last recorded.
/// The exact-resume line, shared by `resume_command` and `resume_exact` (board #422).
fn exact_line(cmd: &str, id: &str) -> String {
    format!("TMM_DSH_SESSION={} {cmd}", crate::shell::quote(id))
}

/// The strict form for a restore after a reboot (board #422): `Some` only
/// when the exact session is on the line — never `recent`.
pub(crate) fn resume_exact(cmd: &str, id: &str) -> Option<String> {
    (!cmd.trim().is_empty() && exact_id_ok(id)).then(|| exact_line(cmd, id))
}

/// dsh's strict id rule: the shared one, and never `recent` — dsh's own
/// selector for the newest session (`resume_command`'s fallback).
pub(crate) fn exact_id_ok(id: &str) -> bool {
    super::shared::exact_id_ok(id) && id.trim() != "recent"
}

pub(crate) fn resume_command(cmd: &str, id: Option<&str>) -> String {
    match id {
        Some(id) => exact_line(cmd, id),
        None => format!("TMM_DSH_SESSION=recent {cmd}"),
    }
}

/// No prompt hook echoes a command: a line is a task for one headless turn.
pub(crate) fn command_echo(_name: &str, _args: &str) -> Option<String> {
    None
}

/// A running dsh agent re-reads its profile at the start of every turn (each
/// turn is a fresh process), so a saved model or effort reaches it without a
/// restart (board #411). `registry_save` projects the definition into the
/// running homes on this word.
pub(crate) const CONFIG_READ_EVERY_TURN: bool = true;

/// The slash commands the APP runs for a dsh agent (board #411). dsh-headless
/// has none (`dsh-commands`, `dsh-command-compact` and `dsh-command-goal` serve
/// its UI clients; a `/word` typed into the pane is just a task string for the
/// model), so `hub_command` does not type these into the pane: it changes the
/// agent's definition, or asks for a new conversation, and the NEXT turn — a
/// fresh process that reads the profile and the recorded session — is the
/// changed one. `None` for anything else: typed verbatim as before. A
/// `Some(Err)` is the command's own usage error, refused to the caller.
///
/// `/compact` is NOT here, on purpose: `dsh-command-compact` calls
/// `ctx.compaction.compactNow(agent, …)` with the running AGENT of a live
/// process and fails with "the agent is not idle" otherwise. A headless turn
/// is one process that starts a model turn the moment it has a task; between
/// turns no process exists to compact, and a plugin cannot call it from inside
/// a run without racing the turn it is part of. dsh compacts under context
/// pressure by itself (`compaction-basic`'s automatic trigger).
pub(crate) fn app_command(name: &str, args: &str) -> Option<Result<super::AppCommand, String>> {
    let args = args.trim();
    let one = |what: &str| -> Result<String, String> {
        if args.is_empty() || args.split_whitespace().count() != 1 {
            Err(format!("usage: {name} <{what}>"))
        } else {
            Ok(args.to_string())
        }
    };
    match name {
        "/model" => Some(one("model").map(super::AppCommand::Model)),
        "/effort" => Some(one("off|low|high|max").map(super::AppCommand::Effort)),
        "/new" => Some(if args.is_empty() { Ok(super::AppCommand::NewConversation) } else { Err("usage: /new".to_string()) }),
        _ => None,
    }
}

/// Model ids the deepseek-official route lists in its own catalog (dsh-llm-
/// deepseek 0.2.0-rc.2 README: "omitted `models` advertises … `deepseek-flash`
/// alongside … `deepseek-v4-pro`"). Advisory only: "the model id passes through
/// to the wire, so new DeepSeek models need no re-registration", so any id of
/// `model_id_error` allows and the palette just offers these two.
pub(crate) fn known_models() -> &'static [&'static str] {
    &["deepseek-flash", "deepseek-v4-pro"]
}

/// The syntax a model id must have, checked at the SHARED validation door
/// (`models::validate`, so the editor, `tmm registry save`, a team member and
/// `/model` agree): one token of letters, digits and `._:/-`, at most 100 long.
/// The route passes the id to the wire and nothing here parses it, so no list
/// is consulted (`model_list` is `NotListed`: dsh has nothing to ask without a
/// request).
pub(crate) fn model_id_error(model: &str) -> Option<String> {
    let ok = model.len() <= 100 && model.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ':' | '/' | '-'));
    (!ok).then(|| format!("'{model}' is not a dsh model id (letters, digits and . _ : / - only, at most 100)"))
}

/// Detection row (board #129): `dsh` runs as `node …/bin/dsh`. An unmanaged
/// pane relaunches the web UI, dsh's own interactive front end; there is no
/// conversation to resume from a bare pane.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn known() -> crate::projects::agents::KnownAgent {
    crate::projects::agents::KnownAgent {
        backend: "dsh",
        programs: &["dsh"],
        launch: "dsh web",
        resume_recent: None,
        resume_id: None,
        versioned_binary_dir: None,
    }
}

/// dsh paints no status furniture of its own, so the managed shell paints
/// ours: the vitals row the plugin built from dsh's own events, printed once
/// above the prompt after every run (board #409). It is the LAST COMPLETED
/// RUN's input, not a live figure: nothing is painted while a run lasts. The
/// NEWEST row wins (read bottom-up), and only one that starts at column zero
/// with `VITALS_ANCHOR` (see there for what that does not exclude).
/// The percentage comes from `vitals::used_pct`, the one formula for a
/// backend that reports token counts. No effort: dsh's levels (`off`…) are
/// not the card's effort words, and the row does not carry one.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn sniff_dsh(pane: &str) -> Vitals {
    let mut v = Vitals::default();
    let Some(row) = pane.lines().rev().take(24).find(|l| {
        l.strip_prefix(VITALS_ANCHOR).is_some_and(|rest| rest.starts_with(" · "))
    }) else {
        return v;
    };
    let segs: Vec<&str> = row.trim_end().split(" · ").collect();
    v.model = segs.get(1).map(|m| m.trim()).filter(|m| !m.is_empty() && !m.starts_with("ctx ")).map(str::to_string);
    v.context_pct = segs.iter().skip(2).find_map(|seg| {
        let (used, window) = seg.trim().strip_prefix("ctx ")?.split_once('/')?;
        crate::projects::vitals::used_pct(used.parse().ok()?, window.parse().ok()?)
    });
    v
}

/// The payload dialect our plugin and shell write: claude's keys. `Stop`
/// ends every turn — completed, interrupted (no reply), or an error
/// (`dsh_reason: "error"`: a failed request, the missing key).
pub(crate) fn normalize_kind(payload: &serde_json::Map<String, Value>) -> Result<&'static str, String> {
    let event = crate::agent_notifications::string_field(payload, &["hook_event_name"]);
    match event.as_deref() {
        Some("Stop") => match crate::agent_notifications::string_field(payload, &["dsh_reason"]).as_deref() {
            Some("error") => Ok("failed"),
            _ => Ok("completed"),
        },
        _ => Err("unsupported dsh event".into()),
    }
}

pub(crate) fn is_user_prompt_submit(payload: &Value) -> bool {
    payload.get("hook_event_name").and_then(Value::as_str) == Some("UserPromptSubmit")
}


/// dsh's setup (board #202). npm into ~/.local measured on dsh 0.2.2-rc.5: every version is a prerelease, so `@latest` is named (a plain name fails ETARGET); it declares Node >= 24.9. No sign-in: its key is DEEPSEEK_API_KEY in the environment.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn setup() -> super::readiness::next::Setup {
    super::readiness::next::Setup {
        install: super::readiness::next::Install { line: "npm install -g --prefix ~/.local @deepseek-ai/dsh@latest", dir: "~/.local/bin", url: "https://www.npmjs.com/package/@deepseek-ai/dsh", measured: super::readiness::next::Measured { os: "linux", arch: "x86_64", distro: "debian trixie", date: "2026-12-07", version: "0.2.2-rc.5" } },
        login: super::readiness::next::Login::None,
        files: Vec::new(),
        vars: &[KEY_ENV],
    }
}

#[cfg(test)]
#[path = "dsh/dsh_tests.rs"]
pub(crate) mod tests;

// Board #231: the real-dsh case of a failed launch, a row of its own (ignored where dsh is absent).
#[cfg(test)]
#[path = "dsh/real_dsh_tests.rs"]
mod real_dsh_tests;
