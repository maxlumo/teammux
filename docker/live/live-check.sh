#!/bin/bash
# One live check inside the Docker live rig (board #55): this container's own gateway, tmux and
# HOME, the agent CLIs at the versions measured on the host, credentials from the environment only
# (passed by NAME at `docker run`). Nothing of the host is here.
#
#   live-check smoke   one managed codex and one managed claude, one turn each: each must answer
#                      `ready`. Without its credentials an agent is started and its turn is
#                      reported "skipped: <NAME> not set", never passed.
#   live-check codex-models   board #70: codex's model list follows the config it runs. A config
#                      that names a catalogue (model_catalog_json, staged by the rig, #166): the
#                      list is that catalogue's, AUTHORITATIVE, slug for slug. Then, and when the
#                      staged config names none, without one (the line removed from this
#                      container's copy): the list is codex's own `debug models` for that provider
#                      (suggestions), and a provider switch changes it at the next ask. An agent
#                      saved on a listed id other than the default answers a turn on it.
#   live-check codex-provider   board #74: a codex chat started under one provider, restarted
#                      under another (a second provider id for the same endpoint, in this
#                      container's copy of the config), comes back on a fresh conversation and
#                      the room says why; a restart under the same provider resumes as before.
#   live-check codex-start   board #113: eight fresh codex agents, each sent one line at a chosen
#                      moment of its start (pane created, pre-session placeholder, footer, idle),
#                      most under busy loops on every core: each line is one prompt its hook
#                      reports, confirmed and answered; then a line sent to a busy queue-mode codex
#                      waits for the turn and arrives once. A failing round prints its frames.
#   live-check page    board #111 AC8: codex, claude, pi and omp each run `tmm dashboard publish` from
#                      their own working directory with their own shell tool; the store must name
#                      the agent. Not run here: kiro and kimi (not installed), dsh (its stand-in).
#   live-check write-guard   board #117: codex, claude, pi and omp are each sent a long line (800
#                      characters) and a three-line line through the guarded write (if-shell -F on
#                      the observed server, pane and process): each arrives once and whole, its row
#                      settled by the CLI's own prompt hook, with no unconfirmed report; then a
#                      steer-mode codex gets a long line steered into its running turn, once. dsh
#                      answers through the dsh-tools stand-in (text only, a fake key, no model calls).
#                      claude also gets a native slash command (/cost) through the same write.
#                      Not run here (said, not omitted): kiro and kimi (not installed); a slash
#                      command to dsh (its /model, /effort, /new are run by the app; codex-picker,
#                      pi-paste and omp-tools type them for codex, pi and omp); a busy queue line to
#                      claude, omp or dsh (no queue mode offered; codex-start and pi-paste cover it).
#   live-check ctx-echo   board #258: codex, claude, pi, omp and dsh are each sent a control line, then the
#                      context field '[tmm chat <stamp> ctx 47%]' inside a line's body, mid-line and at the start
#                      of a second line; each CLI's prompt hook must give the typed line back byte for byte. The
#                      report prints what was typed and what the hook held, JSON-quoted, and each CLI's version.
#                      Not run here (said, not omitted): kiro (its real CLI needs the owner's key), kimi and grok.
#   live-check long-echo  board #279 (M1): codex, claude, pi, omp and dsh (its stand-in) are each typed a line of
#                      1500, 16384 and 65536 characters, as one line and as many lines (and 8192 as one line), through
#                      the product, each cell's words tagged with that cell; the
#                      text each CLI's prompt hook hands the helper is tapped in this container's copy of the helper
#                      and compared inside the container. Per backend, length and shape ONE verdict of a closed set,
#                      each figure its own token; never the line, the hook's text or a pane. Every verdict is for an
#                      IDLE, READY CLI. Not measured (said): a line pasted while a CLI starts, in a picker or busy;
#                      kiro (the owner's key), kimi and grok (not installed).
#   live-check long-echo-ends, long-echo-roads  board #285 step B: one part of each check's plan a run
#                      (the second argument of the run), every cell on a fresh agent: run 1 the ends
#                      of codex and omp through the product, run 2 the paste and keys lines typed by the tool,
#                      both with the door's cells; not gates (long-echo-b.sh's step_b).
#   live-check pi      board #71: a managed pi agent end to end. The rig writes ~/.pi/agent
#                      in the owner's provider shape (ust anthropic-messages + ust-openai
#                      openai-responses, apiKey $UST_API_KEY; orchestrator, #71 note 6); nothing of
#                      the host's ~/.pi. Spawned with a model and effort, a turn answered through
#                      the telemetry, /model and /thinking from the room, a restart that resumes
#                      the conversation, the user's auth.json and models.json still linked.
#   live-check pi-tools   board #86: a managed pi runs two bash calls; the activity log holds one
#                      tool row per call, each with its command, and no blank (argument-less) row.
#   live-check asks    board #106: a managed pi asks the person with `tmm ask` (its own tool call);
#                      the person's answer goes in over the gateway's WebSocket as the app sends it
#                      (hub_ask_answer, plain token auth); the pi receives it as a chat line quoting
#                      the ask and says which option it got; a retried answer is refused and typed
#                      nothing.
#   live-check pi-paste  board #85: five lines carrying `#81` and ending in `"..."`. typed into a
#                      BUSY pi arrive each whole, once, in room order, with no inserted text and no
#                      unconfirmed report; a user message holding several holds them in the combined
#                      form only (#278); typed into an idle one, each arrives as its own user
#                      message (the idle case alone guards #85's cause: a combined batch is
#                      pasted whatever `pastes` says); a /command stays a command, and a
#                      two-line delivery keeps its break.
#   live-check pi-start  board #88: ten fresh pi agents, each sent one line the moment its pane
#                      exists (before pi's footer, while its tools download): each line is held
#                      until pi's SessionStart, then arrives as its own user message, confirmed,
#                      and is answered; then the tenth, after a 150-line answer, is restarted
#                      with a line sent during the restart, which arrives once, alone.
#   live-check dsh-tools  board #87: a managed dsh 0.2.0-rc.2 against a scripted loopback stand-in
#                      for the Messages API (a fake key, zero model calls, #412's precedent): two
#                      sequential bash calls, two bash calls in ONE step (dsh runs bash exclusively),
#                      then two `read` calls in one step (concurrency-safe: dsh starts both before
#                      either result, and commits results in model order). dsh's own tool/call and
#                      tool/result events are printed from its session log, and the activity log
#                      must hold one row per call, each with its command, and no bare result row.
#   live-check codex-limit   board #66: the provider's request-body limit, bisected with unbilled
#                      requests (a model nobody serves: 404 under the limit, 413 over it), and that
#                      codex takes `model_auto_compact_token_limit` from a profile file.
#   live-check omp-resume  board #177: a managed omp runs a task sub-agent: its id never becomes the
#                      window's and its final is not posted; the id survives a gateway restart; a
#                      restart on an id the home does not hold resumes the newest conversation of its
#                      directory by id (or fresh, with none there), and the room says which.
#   live-check restore-evidence  board #220: for claude (the
#                      control), codex, pi and omp, what each CLI emits when a restore relaunches
#                      it on its recorded conversation: one turn, a restart (so its launch script
#                      carries the resume), then with the gateway STOPPED (so the inbox keeps every
#                      envelope raw) the window is killed and its launch script run again under a
#                      fresh TMM_LAUNCH, once on the recorded id and once on an id its home does
#                      not hold. Printed per run: each envelope's event, source, session id (equal
#                      to the recorded one or not) and launch; the screen; the session files.
#                      PASS/FAIL on what the release evidence rests on (ruling 220-2): claude's
#                      and pi's SessionStart name the recorded id; pi on an unknown id names
#                      another; codex shows its ready proof resumed; codex and omp REFUSE an
#                      unknown id (no envelope, the shell; omp in its own words); omp resumes the
#                      recorded one. Board #280: the id is frozen before the restart, after which
#                      the restarted CLI's own arguments (its process's) must resume THAT id by the
#                      product's own rule (else FAIL, no
#                      relaunch); 'back at the shell' is the pane's shell by its executable owning
#                      the foreground; the pi and omp versions are read from the panes and must be the
#                      image's pins (board #281: one cell, the image's). NAMED LIMIT, shared with
#                      the product's codex::argv_resumes: codex's bare word resume as another option's
#                      operand reads as its subcommand. pi is not judged from its arguments (its
#                      process hides them): its evidence is the PAIR of its SessionStart verdicts
#                      (the recorded id on the resume, another on the unknown id); NAMED LIMIT:
#                      nothing shows the restarted pi has reported before its slot is read again,
#                      and no verdict rests on it. The relaunch
#                      replaces the frozen id's ONE whole-word occurrence; zero or two is a FAIL.
#                      Not run here: kiro and kimi.
#   live-check team-fork  board #311: a team of one pi member, its fork and the fork's fork; the member's model and
#                         effort are changed and the TEAM is restarted: each of the three shows the new ones in pi's own
#                         footer, and a line sent after it reaches the conversation each one had before
#   live-check restore-pi  board #220 acceptance 6: two managed pi agents (at the image's pin; the
#                      pane read printed beside it, not a verdict) lose their tmux server in the same boot; the
#                      person's one action (`tmm project restore --run`) brings them back; each is
#                      shown held, then released BY ITSELF (its SessionStart names its recorded
#                      conversation), and a line typed to it lands in that conversation and is
#                      answered. Prints how long each took. Board #312: each comes back on its DEFINITION's model and
#                      level, by pi's own footer and again after /new: one whose definition changed after the loss,
#                      and one that had another model saved before it.
#   live-check pi-new  board #312: which model and level a managed pi is on, from its own footer. What a person saves
#                      with Ctrl+S in its two pickers, and what is sent as /model and /thinking, is there after /new;
#                      a refused id changes and saves nothing; a restart, the project down and up, and a changed
#                      definition each load the definition, in the conversation it had and after the next /new.
#                      Board #316: a level saved for one model outranks neither a sent one nor the definition's; a
#                      model with no key is said once in the room; each /new is shown by the next line's session file.
#                      Board #315: a restart at once after a /new is in the new conversation, or in a fresh one when
#                      the new one has no turn yet.
#   live-check codex-picker  board #66: the footers of codex's menus are printed; a person opens
#                      /new's picker in a git repo, then /experimental; a delivery sent while each is
#                      open is held (the menu stays open, no worktree), and is typed and answered once
#                      Escape closes it.
#   live-check kiro-v3  board #226: the host's kiro-cli (read-only) with KIRO_API_KEY passed by name and given to
#                      the product's backend key door; nothing leaves the container before the key's occurrences
#                      in everything exported are counted (0, with a control that counts 1). Without the binary or
#                      the key it fails by name. Without --turns: one non-interactive V3 answer and a managed V3
#                      agent's frames with nothing typed. With --turns (5 turns): the brief path, a tool turn, and a
#                      V2 agent kept on V2 by the app-wide switch, then moved by 'tmm agent engine … v3 --yes'.
#                      Every action is a step that stops the run on its first failure (docker/live/kiro-v3.sh);
#                      the export is the rig's report in a closed grammar, never a raw byte (kiro-export.mjs).
#   live-check kiro-ctx  board #258 (c): on kiro-v3's road (the same staging, key and export), whether the real
#                      kiro-cli's prompt hook gives back a typed line holding the context field unchanged: one V3
#                      and one V2 agent, ONE message each (two model turns); a closed report only (kiro-ctx.sh).
#   live-check kiro-help  board #226: the staged kiro-cli's --version and chat --help, raw, in a run with no key.
set -euo pipefail
# Board #209 (incident #192, P5): this script calls bare `tmux` throughout, so run on a host it would
# act on that host's real server. It runs only inside its image, which carries the marker.
[ -e /etc/teammux-live-rig ] || { echo "live-check: refused: it runs only inside the Docker live rig (no /etc/teammux-live-rig here); run it with pnpm run test:live:docker" >&2; exit 2; }
check="${1:-smoke}"
case "$check" in smoke|codex-models|codex-provider|codex-start|write-guard|ctx-echo|long-echo|long-echo-ends|long-echo-roads|pi|pi-tools|asks|pi-paste|pi-start|dsh-tools|omp-tools|omp-resume|restore-evidence|restore-pi|team-fork|pi-new|codex-limit|codex-picker|page|kiro-v3|kiro-ctx|kiro-help) ;; *) echo "live-check: unknown check '$check' (known: smoke, codex-models, codex-provider, codex-start, write-guard, ctx-echo, long-echo, long-echo-ends, long-echo-roads, pi, pi-tools, asks, pi-paste, pi-start, dsh-tools, omp-tools, omp-resume, restore-evidence, restore-pi, team-fork, pi-new, codex-limit, codex-picker, page, kiro-v3, kiro-ctx, kiro-help)" >&2; exit 2 ;; esac

cfg="$HOME/.config/teammux"
mkdir -p "$cfg" /work/live
printf 'host = "127.0.0.1"\nport = 9899\ntoken = "%s"\n' "$(cat /proc/sys/kernel/random/uuid)" > "$cfg/config.toml"
chmod 600 "$cfg/config.toml"
# The host's credential files arrive read-only under /stage (owner 15:26: copy or map them; only the
# files scripts/live-docker.mjs names). They are COPIED into this container's own HOME, so a CLI
# writes only its copy and nothing can reach the host.
if [ -d /stage ]; then
  for d in codex claude; do
    [ -d "/stage/$d" ] || continue
    install -d -m 700 "$HOME/.$d"
    for f in /stage/$d/* /stage/$d/.[!.]*; do [ -f "$f" ] && install -m 600 "$f" "$HOME/.$d/$(basename "$f")"; done
  done
fi
# Board #224: the credentials docker passed by NAME (TMM_LIVE_CREDENTIAL_NAMES, names only) go where a
# person on a real machine has them: the login shell's startup files of this container's own user.
# Since #210 a tmux server the gateway starts takes the user's LOGIN environment (login_env), so a
# variable that only this process has never reaches an agent's pane (measured on #220: pi "No API
# key found for ust", codex "Missing environment variable: UST_API_KEY"). The values are written by
# the shell's own printf, never as an argument or to a log; the file is this container's, mode 600,
# never the image's or the host's.
cred="$HOME/.teammux-live-credentials"
( umask 077; : > "$cred"
  IFS=',' read -r -a names <<< "${TMM_LIVE_CREDENTIAL_NAMES:-}"
  for n in "${names[@]}"; do
    case "$n" in *[!A-Z0-9_]*|"") continue ;; esac
    [ -n "${!n:-}" ] && printf 'export %s=%q\n' "$n" "${!n}" >> "$cred"
  done )
# The source line, once per startup file (a container starts fresh; the guard keeps a second entrypoint run from
# adding it again). bash reads ~/.bash_profile instead of ~/.profile when it exists.
src_line='[ -r "$HOME/.teammux-live-credentials" ] && . "$HOME/.teammux-live-credentials"'
for f in .profile .zprofile .bash_profile; do
  [ "$f" != .bash_profile ] || [ -f "$HOME/$f" ] || continue
  grep -qxF -- "$src_line" "$HOME/$f" 2>/dev/null || printf '%s\n' "$src_line" >> "$HOME/$f"
done
echo "live-check: credentials for the login shell: $(cut -d= -f1 "$cred" | sed 's/^export //' | tr '\n' ' ')(names only; the file's mode $(stat -c %a "$cred"); the login shell is $(getent passwd "$(id -un)" | cut -d: -f7))"
# A value the rig itself sets later for its agents (a stand-in's address, a PATH with a newer CLI) goes the same
# way, so a pane of a gateway-started server has it: appended to the same file, still names only in any output.
login_export() { local n; for n in "$@"; do printf 'export %s=%q\n' "$n" "${!n}" >> "$cred"; done; }
# Board #166: each model catalogue a staged codex config names arrives under /stage/codex-catalog,
# with its (original path, staged name) pair in TMM_LIVE_CATALOGUES, set by scripts/live-docker.mjs,
# the ONE reader of the configs' grammar. Here each catalogue is copied into this HOME, its original
# path is replaced LITERALLY in the copies of the configs, and any model_catalog_json line still
# naming something else fails the run, naming the line.
node -e '
const fs = require("fs"), path = require("path");
const home = process.env.HOME, dir = path.join(home, ".codex");
const pairs = JSON.parse(process.env.TMM_LIVE_CATALOGUES || "[]");
const staged = new Set();
if (pairs.length) fs.mkdirSync(path.join(dir, "catalogs"), { recursive: true, mode: 0o700 });
for (const [, name] of pairs) {
  const to = path.join(dir, "catalogs", name);
  fs.copyFileSync(path.join("/stage/codex-catalog", name), to); fs.chmodSync(to, 0o600); staged.add(to);
}
const configs = fs.existsSync(dir) ? fs.readdirSync(dir).filter((n) => n === "config.toml" || n.endsWith(".config.toml")).sort() : [];
let bad = 0;
for (const n of configs) {
  const file = path.join(dir, n);
  let text = fs.readFileSync(file, "utf8");
  for (const [from, name] of pairs) text = text.split(JSON.stringify(from)).join(JSON.stringify(path.join(dir, "catalogs", name))).split("\x27" + from + "\x27").join(JSON.stringify(path.join(dir, "catalogs", name)));
  fs.writeFileSync(file, text);
  text.split("\n").forEach((line, i) => {
    if (!/^[ \t]*model_catalog_json[ \t]*=/.test(line)) return;
    const named = [...staged].find((to) => line.includes(JSON.stringify(to)));
    if (named) console.log(`live-check: codex catalogue: ~/.codex/${n} runs with ${named.replace(home, "~")}`);
    else { console.error(`live-check: ~/.codex/${n}:${i + 1} names a catalogue the rig did not stage: ${line.trim()}`); bad++; }
  });
}
process.exit(bad ? 2 : 0);
' || exit 2

# Board #226 (ruling 226-4): kiro-v3 needs the host's kiro-cli, staged read-only at /stage/kiro/kiro-cli, and
# KIRO_API_KEY passed by name; without either it fails by NAME, never passes having measured nothing. The key is
# taken into an UNEXPORTED shell variable and removed from the environment before the gateway starts, so no
# process this rig starts inherits it: it reaches a pane only through the product's backend key door (#207).
# The rig's gateway and its one project (every check; kiro-v3 calls it inside its keyed child).
start_gateway() {
  server >"$HOME/server.log" 2>&1 &
  for _ in $(seq 1 100); do tmm project list >/dev/null 2>&1 && break; sleep 0.2; done
  tmm project create /work/live --name live >/dev/null && tmm project up live >/dev/null
}

# The one reader of an agent's idle, for every check (docker/live/agent-idle.sh).
. /usr/local/lib/teammux-live/agent-idle.sh

# Board #226 (ruling 226-11 (B)): this kiro's real version and 'chat --help', in a run of their own with NO key in the
# container at all (scripts/live-docker.mjs passes it none), so their raw text may be exported: stdout, stderr and
# the exit status apart. Nothing else runs: no gateway, no turn.
if [ "$check" = kiro-help ]; then
  [ -x /stage/kiro/kiro-cli ] || { echo "live-check: kiro-help: FAIL: no kiro-cli staged at /stage/kiro/kiro-cli" >&2; exit 2; }
  [ -z "${KIRO_API_KEY+set}" ] || { echo "live-check: kiro-help: FAIL: KIRO_API_KEY is in this container's environment; this run takes none" >&2; exit 2; }
  install -d "$HOME/.local/bin" && install -m 755 /stage/kiro/kiro-cli "$HOME/.local/bin/kiro-cli"
  for args in "--version" "chat --help"; do
    # shellcheck disable=SC2086 # the two argument lists above, split on purpose
    # A time limit (ruling 226-12 (4)): an expiry is recorded as exit 124, never a hung run.
    rc=0; timeout 60 "$HOME/.local/bin/kiro-cli" $args >/tmp/help.out 2>/tmp/help.err || rc=$?
    printf '===== kiro-cli %s: stdout\n' "$args"; cat /tmp/help.out
    printf '===== kiro-cli %s: stderr\n' "$args"; cat /tmp/help.err
    printf '===== kiro-cli %s: exit %s\n' "$args" "$rc"
  done
  exit 0
fi

# Board #258: kiro-ctx takes this same keyed bootstrap and runs on kiro-v3.sh's road.
if [ "$check" = kiro-v3 ] || [ "$check" = kiro-ctx ]; then
  [ -x /stage/kiro/kiro-cli ] || { echo "live-check: $check: FAIL: no kiro-cli staged at /stage/kiro/kiro-cli" >&2; exit 2; }
  [ -n "${KIRO_API_KEY:-}" ] || { echo "live-check: $check: FAIL: KIRO_API_KEY is not set" >&2; exit 2; }
  KIRO_KEY=$KIRO_API_KEY; unset KIRO_API_KEY
  # Ruling 226-11 (B): a key the tripwire cannot count whole (under 12 bytes, or a byte outside printable ASCII) is
  # refused before the run.
  (export LC_ALL=C; [ "${#KIRO_KEY}" -ge 12 ] && [[ $KIRO_KEY != *[^!-~]* ]]) || { echo "live-check: $check: FAIL: KIRO_API_KEY is shorter than 12 bytes or holds a byte outside printable ASCII" >&2; exit 2; }
  install -d "$HOME/.local/bin" && install -m 755 /stage/kiro/kiro-cli "$HOME/.local/bin/kiro-cli"
  export PATH="$HOME/.local/bin:$PATH"
  # The RIG's own config: kiro agents launch on V3 here (it is the container's, nothing of the host).
  printf 'kiro_engine = "v3"\n' >> "$cfg/config.toml"
  # Ruling 226-12 (1): the keyed phase, the gateway's start included, runs in a CHILD with no descriptor to this
  # run's output; this shell then runs only the export program, and exits (docker/live/kiro-v3.sh).
  . /usr/local/lib/teammux-live/kiro-v3.sh
fi

# Each CLI answers for itself at its pinned version (round 1: omp needs its Bun runtime).
[ "$check" = kiro-v3 ] || for c in claude codex omp bun pi dsh; do printf 'live-check: %s --version: %s\n' "$c" "$($c --version 2>&1 | head -1)"; done

if [ "$check" = dsh-tools ] || [ "$check" = write-guard ] || [ "$check" = ctx-echo ] || [ "$check" = long-echo ] || [ "$check" = long-echo-roads ]; then
  # The stand-in answers the n-th Messages request with step n of the script: a tool_use block per
  # call (two blocks in one message = two calls in one step), then the text done-87. It starts
  # before the gateway, so every pane the gateway's tmux opens inherits the fake key and its URL.
  cat > /work/stand-in.mjs <<'JS'
import { createServer } from 'node:http';
import { appendFileSync, writeFileSync } from 'node:fs';
const steps = process.env.STAND_IN_STEPS === 'none' ? [] : [[['bash', { command: 'echo first-87' }]], [['bash', { command: 'echo second-87' }]],
  [['bash', { command: 'echo par-a-87' }], ['bash', { command: 'echo par-b-87' }]],
  [['read', { file_path: '/work/live/a87.txt' }], ['read', { file_path: '/work/live/b87.txt' }]]];
let n = 0;
const ev = (t, d) => `event: ${t}\ndata: ${JSON.stringify(d)}\n\n`;
const srv = createServer((req, res) => {
  let body = ''; req.on('data', (c) => { body += c; }); req.on('end', () => {
    const k = n++;
    appendFileSync('/work/stand-in.log', `${req.method} ${req.url} step ${k}\n`);
    const out = [ev('message_start', { type: 'message_start', message: { id: `m${k}`, type: 'message', role: 'assistant', model: 'deepseek-flash', content: [], stop_reason: null, usage: { input_tokens: 1, output_tokens: 0 } } })];
    const calls = steps[k];
    if (calls) calls.forEach(([name, input], i) => out.push(
      ev('content_block_start', { type: 'content_block_start', index: i, content_block: { type: 'tool_use', id: `call_${k}_${i}`, name, input: {} } }),
      ev('content_block_delta', { type: 'content_block_delta', index: i, delta: { type: 'input_json_delta', partial_json: JSON.stringify(input) } }),
      ev('content_block_stop', { type: 'content_block_stop', index: i })));
    else out.push(ev('content_block_start', { type: 'content_block_start', index: 0, content_block: { type: 'text', text: '' } }),
      ev('content_block_delta', { type: 'content_block_delta', index: 0, delta: { type: 'text_delta', text: 'done-87' } }),
      ev('content_block_stop', { type: 'content_block_stop', index: 0 }));
    out.push(ev('message_delta', { type: 'message_delta', delta: { stop_reason: calls ? 'tool_use' : 'end_turn' }, usage: { output_tokens: 1 } }), ev('message_stop', { type: 'message_stop' }));
    const sse = out.join('');
    res.writeHead(200, { 'content-type': 'text/event-stream', 'content-length': Buffer.byteLength(sse), connection: 'close' });
    res.end(sse);
  });
});
srv.listen(0, '127.0.0.1', () => writeFileSync('/work/stand-in.port', String(srv.address().port)));
JS
  # write-guard (#117) needs only text answers for dsh: no tool steps.
  steps=""; [ "$check" = write-guard ] || [ "$check" = ctx-echo ] || [ "$check" = long-echo ] || [ "$check" = long-echo-roads ] && steps=none
  STAND_IN_STEPS=$steps node /work/stand-in.mjs & for _ in $(seq 1 50); do [ -s /work/stand-in.port ] && break; sleep 0.1; done
  export DEEPSEEK_API_KEY=not-a-key DEEPSEEK_BASE_URL="http://127.0.0.1:$(cat /work/stand-in.port)"
  login_export DEEPSEEK_API_KEY DEEPSEEK_BASE_URL
fi
start_gateway


# The user's ~/.omp/agent in the owner's provider shape (UST, sonnet, low), for every check that runs an omp
# turn (board #224: page's omp had none and called omp's built-in default provider). Needs `base`, the UST URL.
omp_user() {
  base=$(sed -n 's/^base_url *= *"\(.*\)"/\1/p' "$HOME/.codex/config.toml" | head -1)
  O="$HOME/.omp/agent"; mkdir -p "$O"
  printf 'providers:\n  ust:\n    baseUrl: %s\n    api: anthropic-messages\n    auth: apiKey\n    apiKey: UST_API_KEY\n    models:\n      - id: claude-sonnet-5-5\n        reasoning: true\n' "${base%/v1}" > "$O/models.yml"
  printf 'modelRoles:\n  default: ust/claude-sonnet-5-5\ndefaultThinkingLevel: low\n' > "$O/config.yml"
}

# The user's ~/.pi/agent in the owner's provider shape (#71 note 6), for every pi check.
pi_user() {
  [ -n "${UST_API_KEY:-}" ] || { echo "live-check: $check: skipped: UST_API_KEY not set"; exit 2; }
  [ -f "$HOME/.codex/config.toml" ] || { echo "live-check: $check: skipped: no UST base URL (codex config not staged)"; exit 2; }
  A="$HOME/.pi/agent"; mkdir -p "$A"
  base=$(sed -n 's/^base_url *= *"\(.*\)"/\1/p' "$HOME/.codex/config.toml" | head -1)
  cat > "$A/models.json" <<J
{"providers":{"ust":{"baseUrl":"${base%/v1}","api":"anthropic-messages","apiKey":"\$UST_API_KEY","models":[{"id":"claude-opus-5-5","reasoning":true},{"id":"claude-fable-5-1","reasoning":true},{"id":"claude-sonnet-5-5","reasoning":true},{"id":"claude-haiku-5-5","reasoning":true}]},
"ust-openai":{"baseUrl":"$base","api":"openai-responses","apiKey":"\$UST_API_KEY","models":[{"id":"gpt-6-astra"},{"id":"gpt-6.1-sol"}]}}}
J
  printf '{"defaultProvider":"ust","defaultModel":"claude-opus-5-5","defaultThinkingLevel":"medium"}\n' > "$A/settings.json"
  printf '{}\n' > "$A/auth.json"
}

# Board #281 (rulings 281-1 (2), (4); 281-2 (1); 281-3; 281-4 with notes 97, 98): the version of pi or omp a PANE's own
# foreground process runs, never PATH's, compared WHOLE with the pin. ONE program holds everything it reads (pids,
# paths, names, versions) as values, from the pids to ONE closed answer line, so no value read can be taken for a word
# of the answer or for a separator (note 97 (4)).
# WHO IS THE CLI: a process of the pane's foreground group whose executable, resolved, EQUALS the image's own
# interpreter's resolved path (pi: node; omp: bun), never a program merely named so. Its SCRIPT POSITION (its argument
# after the interpreter) has three classes: absent, or a word that begins with a hyphen: no script named there; an
# absolute path: the script; anything else: a relative path, which this check cannot resolve (the process's start
# directory is not known): the named failure. For pi only, whose process overwrites its arguments with its title: when
# its arguments are exactly 'pi' and empty ones, the '_' of THAT process's own environment, held to the same three
# classes. Measured in the image on both pins: pi is node, its arguments 'pi' and 21 empty ones, '_' the pi it was run
# as; omp is bun.exe running 'bun <script>'; each foreground group at rest is the CLI alone.
# WHOSE PACKAGE: from the script's resolved directory up, each entry named package.json, asked WITHOUT following it:
# absent: go on; present: it must be, followed, a REGULAR file (a FIFO, socket, device, directory or a link to one is
# never opened), then parsed; an object with no 'name' key is a marker, walked past; the first with a name decides:
# the expected name: its 'version' (a string); another name: not this package (a nested package is its own); the root
# reached with none named: in no package. Anything else on the way (no entry that can be asked, a file that cannot be
# read or parsed, a non-object, a name or version that is not a string, a script that cannot be resolved): unreadable.
# THE ANSWER, one line, a closed word then the versions found as JSON: 'pin' (every identified process this package,
# all the pin); 'other' (one version, not the pin); 'several'; 'none' (no process identified as this package);
# 'unreadable'; 'relative'. A failure word wins over any version: an unreadable or relative process is never outvoted.
# NAMED LIMITS: a process that sets its own '_' by hand could misname pi's package; the group after a real turn is
# first read in a live run. $1 the backend, $2 the pin, then '--group <pane shell pid>' or (the inert rows) '--pids'.
pane_answer() {
  local run
  case "$1" in pi) run=$(readlink -f "$(command -v node)" 2>/dev/null || true) ;; omp) run=$(readlink -f "$(command -v bun)" 2>/dev/null || true) ;; *) echo none; return 0 ;; esac
  node -e '
    const fs = require("fs"), path = require("path");
    const [backend, pin, run, mode, ...rest] = process.argv.slice(1);
    const want = backend === "pi" ? "@earendil-works/pi-coding-agent" : "@oh-my-pi/pi-coding-agent";
    const stat = (pid) => { try { const t = fs.readFileSync(`/proc/${pid}/stat`, "latin1"); return t.slice(t.lastIndexOf(")") + 2).split(" "); } catch { return null; } };
    let pids = [];
    if (mode === "--group") {
      const st = stat(rest[0]); const tp = st ? st[5] : "";
      if (/^[0-9]+$/.test(tp)) for (const d of fs.readdirSync("/proc")) if (/^[0-9]+$/.test(d)) { const s = stat(d); if (s && s[2] === tp) pids.push(d); }
    } else pids = rest;
    const split = (f) => { try { return fs.readFileSync(f).toString("utf8").split("\0"); } catch { return null; } };
    // The script of one process: {script} | {relative: true} | null (not the CLI, or no script named).
    const scriptOf = (pid) => {
      let exe; try { exe = fs.realpathSync(`/proc/${pid}/exe`); } catch { return null; }
      if (!run || exe !== run) return null;
      const argv = split(`/proc/${pid}/cmdline`); if (!argv) return null;
      const classed = (w) => (w === undefined || w === "" || w.startsWith("-")) ? null : w.startsWith("/") ? { script: w } : { relative: true };
      const pos = classed(argv[1]); if (pos) return pos;
      if (backend === "pi" && argv[0] === "pi" && argv.slice(1).every((x) => x === "")) {
        const env = split(`/proc/${pid}/environ`) || [];
        const u = env.find((e) => e.startsWith("_="));
        return u === undefined ? null : classed(u.slice(2)) || null;
      }
      return null;
    };
    // {version} | {other: true} | {unreadable: true}
    const packageOf = (script) => {
      let dir; try { dir = path.dirname(fs.realpathSync(script)); } catch { return { unreadable: true }; }
      for (;;) {
        const f = path.join(dir, "package.json");
        let present = true;
        try { fs.lstatSync(f); } catch (e) { if (e.code !== "ENOENT") return { unreadable: true }; present = false; }
        if (present) {
          let j;
          try { if (!fs.statSync(f).isFile()) return { unreadable: true }; j = JSON.parse(fs.readFileSync(f, "utf8")); } catch { return { unreadable: true }; }
          if (j === null || typeof j !== "object" || Array.isArray(j)) return { unreadable: true };
          if (Object.prototype.hasOwnProperty.call(j, "name")) {
            if (typeof j.name !== "string") return { unreadable: true };
            if (j.name !== want) return { other: true };
            return typeof j.version === "string" ? { version: j.version } : { unreadable: true };
          }
        }
        const up = path.dirname(dir); if (up === dir) return { other: true }; dir = up;
      }
    };
    let unreadable = false, relative = false; const versions = [];
    for (const pid of pids) {
      const s = scriptOf(pid); if (!s) continue;
      if (s.relative) { relative = true; continue; }
      const p = packageOf(s.script);
      if (p.unreadable) unreadable = true; else if (p.version !== undefined && !versions.includes(p.version)) versions.push(p.version);
    }
    const word = unreadable ? "unreadable" : relative ? "relative" : versions.length === 0 ? "none" : versions.length > 1 ? "several" : versions[0] === pin ? "pin" : "other";
    console.log(`${word} ${JSON.stringify(versions)}`);
' "$1" "$2" "$run" "${@:3}" 2>/dev/null || echo "unreadable []"
}
# foot_of <screen>: pi's footer line (its context gauge, '%/<n>k') of a screen already read, blanks squeezed.
foot_of() { printf '%s\n' "$1" | grep -E '%/[0-9]+k' | tail -1 | sed 's/  */ /g'; }
# The pane read PRINTED, never a verdict (ruling 281-5, the cap applied: in three rounds an inert input gave the read a
# false version each time, the last a directory in the script position, read from its parent's package). One line per
# agent, named by its backend: what pane_answer answered and the image's pin (the Dockerfile's build argument,
# TMM_LIVE_PI_VERSION / TMM_LIVE_OMP_VERSION); it returns success whatever the answer, a failed read included, so no check's exit depends on
# it; only an image that names no pin ends the check. $1 the agent, $2 its backend, $3 after which fact, $4 its pane's shell pid, given by the #220 checks (their own
# socket; given empty, nothing is looked up), looked up on the default server when not given. codex, claude and dsh:
# nothing read here.
pane_note() {
  local n=$1 b=$2 when=$3 ppid=${4:-} want ans p
  case "$b" in pi) want=${TMM_LIVE_PI_VERSION:-} ;; omp) want=${TMM_LIVE_OMP_VERSION:-} ;; *) return 0 ;; esac
  # The image's pin is not an answer of the read: it is what 'measured on' rests on, so an image built without it
  # ends the check by name (ruling 281-5 (f)), whoever calls this.
  [ -n "$want" ] || { echo "live-check: $check: FAIL ($n: the image names no $b version)"; exit 1; }
  # Board #292: its pane by the one lookup; a pid read that failed is dropped, whatever it printed.
  if [ $# -lt 4 ]; then ppid=""; if p=$(gpane "$n"); then ppid=$(tmux display-message -p -t "$p" '#{pane_pid}' 2>/dev/null) || ppid=""; fi; fi
  [[ $ppid =~ ^[0-9]+$ ]] || ppid=0
  ans=$(pane_answer "$b" "$want" --group "$ppid") || ans="unreadable []"
  # Each version its own token (ruling 281-5, note 139): a blank after each comma between the list's items, so two
  # versions are never one token the filter's digit bound would cut ('","' occurs only between items: inside a JSON
  # string a quote is escaped).
  ans=${ans//'","'/'", "'}
  # The line names the BACKEND, a word of the script, never the agent's run-time name, which the filter would cut
  # (ruling 281-5, note 125).
  echo "live-check: $check: $b $when: pane read, not a verdict: $ans; the pin $want"
  return 0
}

if [ "$check" = pi-tools ]; then
  pi_user
  rc=0
  tmm registry save --name lpt --backend pi --model ust/claude-haiku-5-5 --effort low --system "Live check agent. Do exactly what you are asked." >/dev/null
  tmm spawn lpt --project live >/dev/null
  # Ready = pi's footer (its context meter, `%/<n>k`) painted in the pane; polled with a deadline
  # (process.md section 4, validator #86 note 5), never a guessed sleep.
  ready() { screen_at lpt && grep -qE '%/[0-9]+k' <<<"$SCREEN"; }
  # The loop's own outcome decides (board #292): the poll that saw it ends the wait; no second poll after it.
  seen=1; for _ in $(seq 1 120); do ready && { seen=0; break; }; sleep 0.5; done
  [ "$seen" = 0 ] && echo "live-check: pi-tools: pi is ready (its footer is painted)" || { echo "live-check: pi-tools: FAIL ($(wait_said 60 "pi's footer never painted in 60 s"))"; exit 1; }
  ext=$(grep -rl --include='*.ts' 'PostToolUse' /work/live/.tmm/agents/lpt 2>/dev/null | head -1)
  grep -q 'hook_event_name: "PostToolUse", tool_name: event?.toolName ?? "tool", tool_input: event?.input' "$ext" \
    && echo "live-check: pi-tools: the home's extension sends tool_input on PostToolUse ($ext)" \
    || { echo "live-check: pi-tools: FAIL (the extension's PostToolUse carries no input: $ext)"; rc=1; }
  tmm send --project live "@lpt Run exactly two bash tool calls, one after the other: first 'echo first-86', then 'echo second-86'. Then reply with the single word done." >/dev/null
  timeout 180 bash -c "until tmm log --project live --limit 40 | grep -q '] lpt: done'; do sleep 2; done" || { echo "live-check: pi-tools: FAIL (no answer)"; rc=1; }
  pane_note lpt pi "after its answer"
  # The hook helpers run detached, so a tool row may land after the Stop: the activity log is
  # polled for the exact expected state (two bash rows, both commands, no blank) until a 30 s
  # deadline; a log that never reaches it fails with what it holds.
  rows_now() { python3 - "$HOME/.config/teammux/state.db" <<'PY'
import json, sqlite3, sys
db = sqlite3.connect(sys.argv[1])
cols = [r[1] for r in db.execute("PRAGMA table_info(activity)")]
win = "win" if "win" in cols else "window"
for tool, text, w in db.execute(f"SELECT tool, text, {win} FROM activity WHERE kind = 'tool' ORDER BY id"):
    print(json.dumps({"window": w, "tool": tool, "text": text}))
PY
  }
  expected() {
    [ "$(printf '%s\n' "$1" | grep -c '"tool": "bash"' || true)" = 2 ] && ! printf '%s\n' "$1" | grep -q '"text": ""' \
      && printf '%s\n' "$1" | grep -q '"text": "[^"]*echo first-86' && printf '%s\n' "$1" | grep -q '"text": "[^"]*echo second-86'
  }
  for _ in $(seq 1 60); do rows=$(rows_now); expected "$rows" && break; sleep 0.5; done
  echo "live-check: pi-tools: tool rows in the activity log:"; printf '%s\n' "$rows" | sed 's/^/    /'
  n=$(printf '%s\n' "$rows" | grep -c '"tool": "bash"' || true)
  blank=$(printf '%s\n' "$rows" | grep -c '"text": ""' || true)
  for c in first-86 second-86; do printf '%s\n' "$rows" | grep -q "\"text\": \"[^\"]*echo $c" || { echo "live-check: pi-tools: FAIL (no row with echo $c)"; rc=1; }; done
  [ "$n" = 2 ] || { echo "live-check: pi-tools: FAIL ($n bash rows, expected 2)"; rc=1; }
  [ "$blank" = 0 ] || { echo "live-check: pi-tools: FAIL ($blank blank rows)"; rc=1; }
  if [ $rc = 0 ]; then echo "live-check: pi-tools: PASS"; fi
  exit $rc
fi

if [ "$check" = asks ]; then
  pi_user
  rc=0
  tmm registry save --name lask --backend pi --model ust/claude-haiku-5-5 --effort low --system "Live check agent. Do exactly what you are asked." >/dev/null
  tmm spawn lask --project live >/dev/null
  ready() { screen_at lask && grep -qE '%/[0-9]+k' <<<"$SCREEN"; }
  # The loop's own outcome decides (board #292): the poll that saw it ends the wait; no second poll after it.
  seen=1; for _ in $(seq 1 120); do ready && { seen=0; break; }; sleep 0.5; done
  [ "$seen" = 0 ] && echo "live-check: asks: pi is ready" || { echo "live-check: asks: FAIL ($(wait_said 60 "pi's footer never painted in 60 s"))"; exit 1; }
  tmm send --project live "@lask Run exactly this one shell command and nothing else: tmm ask \"Live check 106: pick one\" --option A=alpha --option B=beta --recommend A
Then reply with the single word asked. Later a chat line from human will answer that ask: when it does, reply with received- followed by the option KEY it names (for example received-A), nothing else." >/dev/null
  timeout 180 bash -c "until tmm log --project live --limit 40 | grep -q '] lask: asked'; do sleep 2; done" || { echo "live-check: asks: FAIL (pi never said asked)"; rc=1; }
  pane_note lask pi "after its answer"
  rh=0; tmm_read "$tmm_secs" ask list --project live --output json || rh=$?; re=$TMM_END
  [ $rh = 0 ] || { echo "live-check: asks: FAIL ($(tmm_said "$rh" "$tmm_secs" "the ask list" "$re"))"; exit 1; }
  list=$OUT
  echo "live-check: asks: tmm ask list: $list"
  # The ask list's parser answers its CASE on its exit and only the matched record's seq on its output (board #293,
  # ruling 293-4): 0 a record of the whole list matched (the first that did), 3 the list was read and no record matched
  # (a code nothing else answers: python ends 1 on an error and 2 on its arguments, the shell 126, 127, 128 and more),
  # anything else could not be used; the seq is then held to digits.
  sq=0; seq=$(printf '%s' "$list" | python3 -c 'import json,sys; j=json.load(sys.stdin); sys.exit(1) if not isinstance(j, dict) or not isinstance(j.get("asks"), list) else None; a=j["asks"]; m=[r for r in a if r["asker"]=="lask" and r["question"]=="Live check 106: pick one" and [o["key"] for o in r["options"]]==["A","B"] and r["recommend"]=="A"]; print(m[0]["seq"]) if m else sys.exit(3)') || sq=$?
  case $sq in 0) ;; 3) echo "live-check: asks: FAIL (no open ask by lask with its options)"; exit 1 ;; *) echo "live-check: asks: FAIL (the ask list was read and could not be used)"; exit 1 ;; esac
  [[ $seq =~ ^[0-9]+$ ]] || { echo "live-check: asks: FAIL (the ask list was read and could not be used)"; exit 1; }
  echo "live-check: asks: pi's own tool call opened ask #$seq"
  answer() { node -e '
const [tok, seq, opt] = process.argv.slice(1);
const ws = new WebSocket("ws://127.0.0.1:9899/");
let step = 0;
ws.onmessage = (e) => {
  const m = JSON.parse(e.data);
  if (step === 0) { step = 1; ws.send(JSON.stringify({ method: "auth", params: { token: tok } })); return; }
  if (step === 1) { if (!m.result?.caps?.includes("asks")) { console.log("NO-CAP " + e.data); process.exit(1); } step = 2;
    ws.send(JSON.stringify({ id: 2, method: "hub_ask_answer", params: { session: "live", seq: Number(seq), option: opt, text: "live-106" } })); return; }
  if (m.id === 2) { console.log(JSON.stringify(m.result ?? m.error)); ws.close(); process.exit(0); }
};
setTimeout(() => { console.log("TIMEOUT"); process.exit(1); }, 15000);
' "$(sed -n 's/^token *= *"\(.*\)"/\1/p' "$cfg/config.toml")" "$1" "$2"; }
  r=$(answer "$seq" B)
  echo "live-check: asks: hub_ask_answer: $r"
  printf '%s' "$r" | python3 -c 'import json,sys; r=json.load(sys.stdin); a=r["ask"]; sys.exit(0 if r["applied"] and a["state"]=="answered" and a["answer_key"]=="B" and a["delivery"]=="found" else 1)' \
    || { echo "live-check: asks: FAIL (the answer did not apply and reach the pane)"; rc=1; }
  timeout 180 bash -c "until tmm log --project live --limit 40 | grep -q '] lask: received-B'; do sleep 2; done" \
    && echo "live-check: asks: pi received the answer and named option B" || { echo "live-check: asks: FAIL (pi never said received-B)"; rc=1; }
  # Board #292 B2b: each count from ONE read that succeeded (its word kept); the second read feeds both its count and
  # the alpha test. Two reads on purpose: before and after the retry.
  screen_at lask -S -200 && typed=$(grep -c 'B · beta — live-106' <<<"$SCREEN" || true) || typed=""; typed_at=$SCREEN_AT
  r2=$(answer "$seq" A)
  echo "live-check: asks: retried answer: $r2"
  printf '%s' "$r2" | python3 -c 'import json,sys; r=json.load(sys.stdin); sys.exit(0 if not r["applied"] and r["ask"]["answer_key"]=="B" and r["refused"].startswith("already answered") else 1)' \
    || { echo "live-check: asks: FAIL (a retry was not refused with the winner)"; rc=1; }
  sleep 5
  screen_at lask -S -200 && typed2=$(grep -c 'B · beta — live-106' <<<"$SCREEN" || true) && alpha=$(grep -c 'A · alpha — live-106' <<<"$SCREEN" || true) || { typed2=""; alpha=""; }
  if [ "$typed_at" != read ]; then echo "live-check: asks: FAIL (the retry's effect not measured: the read before it: $typed_at)"; rc=1
  elif [ "$SCREEN_AT" != read ]; then echo "live-check: asks: FAIL (the retry's effect not measured: the read after it: $SCREEN_AT)"; rc=1
  elif [ "$typed" = "$typed2" ] && [ "$alpha" = 0 ]; then echo "live-check: asks: the retry typed nothing (answer lines in the pane: $typed2)"
  else echo "live-check: asks: FAIL (the retry typed something)"; rc=1; fi
  rh=0; tmm_read "$tmm_secs" ask list --project live --all || rh=$?; re=$TMM_END
  if [ $rh = 0 ]; then text_fact "the ask list with --all" "$OUT"; else echo "live-check: asks: $(tmm_said "$rh" "$tmm_secs" "the ask list with --all" "$re")"; fi
  if [ $rc = 0 ]; then echo "live-check: asks: PASS"; fi
  exit $rc
fi

if [ "$check" = dsh-tools ]; then
  rc=0
  printf 'a\n' > /work/live/a87.txt; printf 'b\n' > /work/live/b87.txt
  tmm registry save --name ld87 --backend dsh --system "Live check agent." >/dev/null
  tmm spawn ld87 --project live >/dev/null
  # Ready = the managed shell's own prompt `dsh ›` (its ready marker, #38/#53), polled with a deadline.
  ready() { screen_at ld87 && grep -q 'dsh ›' <<<"$SCREEN"; }
  # The loop's own outcome decides (board #292): the poll that saw it ends the wait; no second poll after it.
  seen=1; for _ in $(seq 1 120); do ready && { seen=0; break; }; sleep 0.5; done
  [ "$seen" = 0 ] && echo "live-check: dsh-tools: dsh is ready (its prompt is painted)" || { echo "live-check: dsh-tools: FAIL ($(wait_said 60 "no dsh prompt in 60 s"))"; screen_fact "dsh's screen" ld87; exit 1; }
  tmm send --project live "@ld87 run the scripted calls" >/dev/null
  timeout 120 bash -c "until tmm log --project live --limit 40 | grep -q '] ld87: done-87'; do sleep 1; done" || { echo "live-check: dsh-tools: FAIL (no answer)"; rc=1; screen_fact "dsh's screen" ld87; }
  echo "live-check: dsh-tools: stand-in requests:"; sed 's/^/    /' /work/stand-in.log
  # AC1: dsh's own events, from its session log (zstd-compressed JSON lines, read with node's zlib):
  # the keys of each tool/call and tool/result, and the ids that pair them.
  echo "live-check: dsh-tools: dsh's own tool events (session log):"
  node - /work/live/.tmm/agents/ld87/dsh/sessions <<'JS' | sed 's/^/    /' || { echo "live-check: dsh-tools: FAIL (the session log could not be read)"; rc=1; }
const { readdirSync, readFileSync } = require('node:fs');
const { join } = require('node:path');
const { zstdDecompressSync } = require('node:zlib');
// The log is a run of zstd frames (one per flush); each is decompressed on its own.
const MAGIC = Buffer.from([0x28, 0xb5, 0x2f, 0xfd]);
const text = (buf) => {
  const out = [];
  for (let at = buf.indexOf(MAGIC); at >= 0;) {
    const next = buf.indexOf(MAGIC, at + 4);
    try { out.push(zstdDecompressSync(buf.subarray(at, next < 0 ? buf.length : next)).toString()); } catch {}
    at = next;
  }
  return out.join('');
};
const walk = (d) => readdirSync(d, { withFileTypes: true }).flatMap((e) => e.isDirectory() ? walk(join(d, e.name)) : [join(d, e.name)]);
let found = 0;
for (const f of walk(process.argv[2]).filter((f) => f.endsWith('.jsonl.zstd'))) {
  for (const line of text(readFileSync(f)).split('\n')) {
    let e; try { e = JSON.parse(line); } catch { continue; }
    const t = e?.type ?? e?.event?.type; const d = e?.data ?? e?.event?.data;
    if ((t === 'tool/call' || t === 'tool/result') && d && typeof d === 'object') {
      found++;
      console.log(JSON.stringify({ type: t, keys: Object.keys(d).sort(), step: d.step, callId: d.callId, name: d.name, arguments: d.arguments, 'message.keys': d.message ? Object.keys(d.message).sort() : undefined, 'message.toolCallId': d.message?.toolCallId }));
    }
  }
}
if (!found) { console.log('no tool events found'); process.exit(1); }
JS
  rows_now() { python3 - "$HOME/.config/teammux/state.db" <<'PY'
import json, sqlite3, sys
db = sqlite3.connect(sys.argv[1])
for tool, text, w in db.execute("SELECT tool, text, win FROM activity WHERE kind = 'tool' ORDER BY id"):
    print(json.dumps({"window": w, "tool": tool, "text": text}))
PY
  }
  want="echo first-87|echo second-87|echo par-a-87|echo par-b-87|/work/live/a87.txt|/work/live/b87.txt"
  expected() {
    [ "$(printf '%s\n' "$1" | grep -c '"window": "ld87"' || true)" = 6 ] || return 1
    printf '%s\n' "$1" | grep -q '"text": ""' && return 1
    local IFS='|'; for c in $want; do printf '%s\n' "$1" | grep -qF "\"text\": \"$c\"" || return 1; done
  }
  # Poll the exact expected state with a deadline (the hook inbox is read asynchronously).
  for _ in $(seq 1 60); do rows=$(rows_now); expected "$rows" && break; sleep 0.5; done
  echo "live-check: dsh-tools: tool rows in the activity log:"; printf '%s\n' "$rows" | sed 's/^/    /'
  expected "$rows" || { echo "live-check: dsh-tools: FAIL (expected one row per call, each with its command, and no bare row)"; rc=1; }
  if [ $rc = 0 ]; then echo "live-check: dsh-tools: PASS"; fi
  exit $rc
fi

if [ "$check" = pi ]; then
  pi_user
  rc=0
  ok() { echo "live-check: pi: $1"; }; bad() { echo "live-check: pi: FAIL ($1)"; rc=1; }
  all=$(tmm agent backends --models 2>&1 || true); row=$(printf '%s\n' "$all" | grep '^pi ' || true); ok "models: ${row:-none; the whole answer: $all}"
  case "$row" in *"ust/claude-haiku-5-5"*) ;; *) bad "the model list lacks models.json's ids" ;; esac
  tmm registry save --name lpi --backend pi --model ust/claude-haiku-5-5 --effort low --system "Live check agent. Answer in one short line." >/dev/null
  tmm spawn lpi --project live >/dev/null
  sleep 25
  H=/work/live/.tmm/agents/lpi
  for f in auth.json models.json; do [ "$(readlink "$H/$f")" = "$A/$f" ] && ok "$f linked to the user's" || bad "$f is not a link to the user's ($(ls -la "$H/$f" 2>&1))"; done
  # foot: the footer line of ONE read of lpi's screen, or '(<the read's word>)' when it was not read (board #292 B2b).
  foot() { if screen_at lpi; then foot_of "$SCREEN"; else echo "($SCREEN_AT)"; fi; }
  ok "pane runs: $(pane_cmd lpi)"
  ok "footer: $(foot)"
  ask() { tmm send --project live "@lpi $1" >/dev/null; timeout 180 bash -c "until tmm log --project live --limit 40 | grep -q '] lpi: $2'; do sleep 2; done"; }
  ask "reply with the single word ready" ready && ok "turn 1 answered ready (Stop recorded through the telemetry)" || bad "no answer to turn 1"
  pane_note lpi pi "after its first answer"
  tmm agent list --project live | grep lpi || true
  # /model first: switching the model resets the level (measured), so /thinking follows it.
  tmm send --project live "@lpi /model ust/claude-sonnet-5-5" >/dev/null; sleep 6
  tmm send --project live "@lpi /thinking high" >/dev/null; sleep 4
  # The line quoted and the line judged are ONE read; a screen not read is said, never a footer without the model.
  if screen_at lpi; then f=$(foot_of "$SCREEN") || f=""; ok "footer after /model ust/claude-sonnet-5-5, /thinking high: $f"; case "$f" in *"claude-sonnet-5-5 • high"*) ;; *) bad "the footer does not show the switched model and level" ;; esac
  else bad "the footer after /model and /thinking: $SCREEN_AT"; fi
  ask "reply with the single word second" second && ok "turn 2 answered second" || bad "no answer to turn 2"
  tmm agent restart lpi --project live >/dev/null
  sleep 25
  ok "restart line: $(tmm log --project live --limit 40 | grep '\[tmm\] restarted lpi' | tail -1)"
  ok "footer after the restart (the definition's model and effort win): $(foot)"
  ask "what single word did you reply first in this conversation? answer with that word only" ready && ok "after the restart it remembered 'ready' (resumed)" || bad "the restart did not resume the conversation"
  pane_note lpi pi "after the restart's answer"
  for f in auth.json models.json; do [ "$(readlink "$H/$f")" = "$A/$f" ] || bad "$f lost its link after a restart"; done
  tmm send --project live "@lpi /new" >/dev/null; sleep 6
  ask "reply with the single word fresh" fresh && ok "after /new it answered fresh" || bad "no answer after /new"
  tmm agent list --project live
  exit $rc
fi

if [ "$check" = pi-start ]; then
  # Board #88: pi paints its footer before startup ends, and an Enter while its managed tools
  # download is refused ("Startup is still in progress"); the next line then joins the parked one.
  # A line sent at launch must wait for pi's ready edge. Every wait polls with a deadline.
  pi_user
  rc=0
  ok() { echo "live-check: pi-start: $1"; }; bad() { echo "live-check: pi-start: FAIL ($1)"; rc=1; }
  until_ok() { local t=$1 what=$2; shift 2; local end=$((SECONDS + t)); until "$@"; do [ $SECONDS -ge $end ] && { bad "timed out after ${t} s: $what${said:+: $($said)}"; return 1; }; sleep 0.2; done; }
  # has_pane <name>: its pane is identified by the one lookup; SCREEN_AT says the outcome on every path (board #292).
  has_pane() { local r=0; gpane "$1" >/dev/null || r=$?; if [ "$r" = 0 ]; then SCREEN_AT="its pane was found"; else SCREEN_AT=$(screen_said "$r"); fi; return "$r"; }
  # Board #281 (from #278): both readers decode their pipe as UTF-8, so a character cut across two chunks stays whole.
  users() { { cat /work/live/.tmm/agents/"$1"/sessions/*/*.jsonl 2>/dev/null || true; } | node -e 'let t="";process.stdin.setEncoding("utf8").on("data",d=>t+=d).on("end",()=>{for(const l of t.split("\n")){if(!l.trim())continue;let e;try{e=JSON.parse(l)}catch{continue}if(e===null||typeof e!=="object"||Array.isArray(e)){console.log(JSON.stringify("(a session line that is not a JSON object)"));continue}const m=e.message;if(e.type!=="message"||m===null||typeof m!=="object"||m.role!=="user")continue;const c=typeof m.content==="string"?m.content:Array.isArray(m.content)?m.content.filter(x=>x!==null&&typeof x==="object"&&x.type==="text"&&typeof x.text==="string").map(x=>x.text).join(""):"(a user message whose content is neither text nor a list)";console.log(JSON.stringify(c))}})'; }
  pending() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT count(*) AS n FROM deliveries WHERE win = ?").get(process.argv[2]).n)' "$cfg/state.db" "$1"; }
  settled() { [ "$(pending "$1")" = 0 ]; }
  # A reply row from $1 whose whole body (not the log's first line) holds the word $2.
  # The shape read (ruling 281-2 (2)): 'tmm log --output json' is a list of rows, or an object whose 'messages' is one;
  # each row an object with a string 'from' and a string 'body' (the two fields searched). A valid empty list is 'not
  # yet'. A log that cannot be parsed, or of any other shape, is said once per run, by name, and fails the check.
  answered() {
    local r
    r=$(tmm log --project live --limit 80 --output json | node -e 'let t="";process.stdin.setEncoding("utf8").on("data",d=>t+=d).on("end",()=>{let j;try{j=JSON.parse(t)}catch{console.log("unparsed");process.exit(1)}const rows=Array.isArray(j)?j:(j!==null&&typeof j==="object"&&Array.isArray(j.messages)?j.messages:null);if(!rows||!rows.every(m=>m!==null&&typeof m==="object"&&!Array.isArray(m)&&typeof m.from==="string"&&typeof m.body==="string")){console.log("shape");process.exit(1)}process.exit(rows.some(m=>m.from===process.argv[1]&&new RegExp("\\b"+process.argv[2]+"\\b").test(m.body||""))?0:1)})' "$1" "$2") && return 0
    if [ -z "${unparsed:-}" ]; then
      case "$r" in
        unparsed) unparsed=1; bad "the room's log could not be parsed as JSON while waiting for $1" ;;
        shape) unparsed=1; bad "the room's log is not a list of messages with a string from and body, while waiting for $1" ;;
      esac
    fi
    return 1
  }
  for i in 1 2 3 4 5 6 7 8 9 10; do
    w=ps$i
    tmm registry save --name "$w" --backend pi --model ust/claude-haiku-5-5 --effort low --system "Live check agent. Answer in one short line." >/dev/null
    tmm spawn "$w" --project live >/dev/null & sp=$!
    said=screen_word until_ok 30 "$w's pane" has_pane "$w" || true
    screen_at "$w" && screen=$(grep -c '%/[0-9]*k' <<<"$SCREEN" || true) || screen=$SCREEN_AT
    tmm send --project live "@$w reply with the single word start$i" >/dev/null
    wait "$sp"
    ok "$w: sent at launch (footer painted then: $screen), $(pending "$w") row pending"
    until_ok 200 "$w's line confirmed" settled "$w" || true
    until_ok 180 "$w's answer" answered "$w" "start$i" && ok "$w: answered start$i" || true
    pane_note "$w" pi "after its first answer"
    u=$(users "$w")
    n=$(printf '%s\n' "$u" | grep -c . || true)
    if [ "$n" = 1 ] && printf '%s\n' "$u" | grep -q "single word start$i\"$"; then ok "$w: one user message, the line alone"; else
      bad "$w: user messages: $u"
      screen_fact "pi's screen" "$w" -S -60
      tmm log --project live --limit 40 | grep -E "$w|ready" | sed 's/^/    log|/'
    fi
    if screen_at "$w" -S -200; then if grep -q 'Startup is still in progress' <<<"$SCREEN"; then bad "$w: pi refused an Enter during startup"; fi; else bad "$w: the startup refusal not checked: $SCREEN_AT"; fi
    rh=0; room_has "$tmm_secs" 80 "\[tmm\] unconfirmed $w" || rh=$?; re=$TMM_END; case $rh in 0) bad "$w: unconfirmed" ;; 1) ;; *) bad "$w: unconfirmed reports not judged: $(room_said "$rh" "$tmm_secs" "$re")" ;; esac
    [ $i = 10 ] || tmm agent remove "$w" --project live >/dev/null   # the project's cap is 8 agents (spawn::SPAWN_CAP)
  done
  # A restart into a session longer than one screen (#88 note 21: pi then shows neither its header
  # nor its resource listing, and keeps no history), with a line sent while it restarts.
  w=ps10
  tmm send --project live "@$w print the numbers 1 to 150, one per line, with no other text" >/dev/null
  until_ok 240 "$w's long answer" answered "$w" "150" || true
  before=$(users "$w" | grep -c . || true)
  tmm agent restart "$w" --project live >/dev/null & sp=$!
  until_ok 30 "$w restarting" bash -c "[ -f /work/live/.tmm/agents/$w/starting ]" || true
  tmm send --project live "@$w reply with the single word restarted" >/dev/null
  ok "$w: sent during the restart, $(pending "$w") row pending"
  wait "$sp"
  until_ok 200 "$w's line confirmed after the restart" settled "$w" || true
  until_ok 180 "$w's answer after the restart" answered "$w" "restarted" && ok "$w: answered restarted" || true
  pane_note "$w" pi "after the restart's answer"
  # ONE read for both counts (board #292 B2b): the slot holds the capture as a substitution leaves it, so the lines
  # counted are those through its last non-empty one; an empty slot counts 0.
  if screen_at "$w" -S -; then n=0; [ -z "$SCREEN" ] || n=$(grep -c '' <<<"$SCREEN"); x=$(grep -c '^\[Extensions\]' <<<"$SCREEN" || true); ok "$w: pane history after the restart: $n lines through its last non-empty one; [Extensions] lines on it: $x"; else ok "$w: pane history after the restart: $SCREEN_AT"; fi
  after=$(users "$w")
  n=$(printf '%s\n' "$after" | grep -c "single word restarted\"$" || true)
  [ "$n" = 1 ] && [ "$(printf '%s\n' "$after" | grep -c . || true)" = $((before + 1)) ] && ok "$w: the line arrived once, as its own message" || bad "$w: after the restart: $after"
  rh=0; room_has "$tmm_secs" 80 "\[tmm\] unconfirmed $w" || rh=$?; re=$TMM_END; case $rh in 0) bad "$w: unconfirmed" ;; 1) ;; *) bad "$w: unconfirmed reports not judged: $(room_said "$rh" "$tmm_secs" "$re")" ;; esac
  [ $rc = 0 ] && echo "live-check: pi-start: PASS"
  exit $rc
fi

if [ "$check" = pi-paste ]; then
  # Board #85: a line typed into pi's editor with `#81` in it opened pi's completion list (`#` is
  # one of its default triggers), the list followed every later character, the line's final `.`
  # listed the cwd's dot-entries, and the delivery's Enter accepted `.claude/` instead of
  # submitting: five lines became one prompt with junk at every junction, all unconfirmed.
  # Every wait polls the expected state with a deadline (process.md, board #208).
  rc=0
  pi_user
  mkdir -p /work/live/.claude   # the cwd's first dot-entry, as in the incident
  ok() { echo "live-check: pi-paste: $1"; }; bad() { echo "live-check: pi-paste: FAIL ($1)"; rc=1; }
  # until <seconds> <what> <command…>: poll the command until it succeeds or the deadline passes.
  until_ok() { local t=$1 what=$2; shift 2; local end=$((SECONDS + t)); until "$@"; do [ $SECONDS -ge $end ] && { bad "timed out after ${t} s: $what${said:+: $($said)}"; return 1; }; sleep 1; done; }
  H=/work/live/.tmm/agents/lpi
  shot() { screen_fact "pi's screen ($1)" lpi; }
  state() { agent_state lpi || echo "(its state could not be read)"; }
  is() { state_is lpi "$1"; }
  # footer_has <text>: ONE read of the screen (screen_at), its footer line holding <text>; the wait quotes that read.
  footer_has() { screen_at lpi && [[ $(foot_of "$SCREEN") == *"$1"* ]]; }
  # The user messages pi recorded, one JSON string per line, from its own session files.
  users() { { cat "$H"/sessions/*/*.jsonl 2>/dev/null || true; } | node -e 'let t="";process.stdin.setEncoding("utf8").on("data",d=>t+=d).on("end",()=>{for(const l of t.split("\n")){if(!l.trim())continue;let e;try{e=JSON.parse(l)}catch{continue}const m=e.message;if(e.type!=="message"||!m||m.role!=="user")continue;const c=typeof m.content==="string"?m.content:(m.content||[]).filter(x=>x.type==="text").map(x=>x.text).join("");console.log(JSON.stringify(c))}})'; }
  # Delivery rows still waiting for their confirmation (a confirmed row is deleted), read-only.
  pending() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT count(*) AS n FROM deliveries WHERE win = ?").get("lpi").n)' "$cfg/state.db"; }
  settled() { [ "$(pending)" = 0 ]; }
  # The rows themselves: id, typed-at and the line's head, one per row.
  rows() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});for(const r of d.prepare("SELECT id, ts, line FROM deliveries WHERE win = ? ORDER BY id").all("lpi"))console.log(`    row ${r.id} ts=${r.ts} ${String(r.line).slice(0,90)}`)' "$cfg/state.db"; }
  # The room's reply row naming `$1`, and its recipients (`to`), from the room JSON.
  reply_to() { tmm log --project live --limit 80 --output json | node -e 'let t="";process.stdin.setEncoding("utf8").on("data",d=>t+=d).on("end",()=>{const j=JSON.parse(t);const rows=Array.isArray(j)?j:(j.messages||[]);const r=rows.filter(m=>m.from==="lpi"&&new RegExp("\\b"+process.argv[1]+"\\b").test(m.body||"")).pop();console.log(r?JSON.stringify(r.to):"none")})' "$1"; }
  # The incident's shape: `#81`, and a last token `` `…"..."`. ``. The quote is text, not a task.
  line() { printf '[board #81 reply] builder: note %s. Run nothing; reply with the single word %s. Quoted: `tmm board note 81 "..."`.' "$1" "$1"; }
  # Each marker in exactly one user message, alone, and no message carrying `.claude/`.
  apart() { # $1 label, $2.. markers
    local label=$1; shift; local all; all=$(users)
    for m in "$@"; do
      n=$(printf '%s\n' "$all" | grep -c "single word $m\\." || true)
      [ "$n" = 1 ] || bad "$label: '$m' is in $n user messages"
      if printf '%s\n' "$all" | grep "single word $m\\." | grep -q 'board #81 reply.*board #81 reply'; then bad "$label: '$m' shares its message with another line"; fi
    done
    if printf '%s\n' "$all" | grep -q '\.claude/'; then bad "$label: a user message carries .claude/"; fi
    ok "$label: user messages so far: $(printf '%s\n' "$all" | wc -l)"
  }
  # Board #278 (rulings 278-1, 278-2): lines sent faster than the typing are typed as one combined prompt per batch
  # the delivery releases (the held rows' stamped lines joined by a blank line), so a busy pi may record several in
  # one user message. The judge: each marker once, in room order across the messages; every user message holding a
  # line of this check is the combined form and nothing else: each part between blank lines a stamped line of this
  # check, whole, its stamp exactly `[tmm chat YYYY-MM-DD HH:MM] human: `, or on a message's FIRST part only that
  # stamp with the context field `[tmm chat YYYY-MM-DD HH:MM ctx N%] human: ` (#258: the product types the field once
  # per typed text, at its first stamp; a field on a later part is not the product's form and fails by name); and
  # exactly one other user message, EQUAL to the bootstrap as pi records it: that stamp, U+FF20 `lpi `, then the
  # text the check sent (ruling 278-3). #85's junk at a junction (`.claude/` accepted from the completion list)
  # makes a part that is no such line. The mention's `@` is typed as U+FF20, written as an escape so this script's
  # own characters stay what they were. `judge check <label> <line template> <bootstrap> <markers…>` reads pi's
  # user messages (one JSON string a line) and prints its verdict; `judge bootstrap …` exits 0 when the one user
  # message is the bootstrap; `judge self-test …` runs it on inert sets first, and the check is never a pass
  # without that.
  judge() {
    node -e '
const [mode, label, tmpl, bootText, ...marks] = process.argv.slice(1);
const P = "live-check: pi-paste: ";
const want = new Map(marks.map((m) => [tmpl.split("@M@").join(m), m]));
const plain = /^\[tmm chat \d{4}-\d{2}-\d{2} \d{2}:\d{2}\] human: \uff20lpi /;
const fielded = /^\[tmm chat \d{4}-\d{2}-\d{2} \d{2}:\d{2} ctx \d{1,3}%\] human: \uff20lpi /;
const stamp = (p, first) => plain.exec(p) || (first ? fielded.exec(p) : null);
const isBoot = (c) => { const s = stamp(c, true); return !!s && c.slice(s[0].length) === bootText; };
// The closed count of the context field (rulings 258-8 (1) (b), 258-9), out of the walk of classify, the one
// decision of the busy verdict: of the messages of the check it ACCEPTED whole, how many begin with a fielded stamp;
// the bootstrap is said apart. A message the verdict rejected is in neither figure.
const countLine = (label, r) => `${P}${label}: the bootstrap: ${r.boot}; fielded first stamps ${r.fieldedN} of ${r.acceptedM} messages the judge accepted`;
// One JSON string a line, the stream decoded as UTF-8 across chunk boundaries (ruling 278-2 (5): a U+FF20 cut
// between two chunks must not fail a valid prompt).
function read(stream, done) {
  let t = "";
  stream.setEncoding("utf8").on("data", (x) => (t += x)).on("end", () => done(t.split("\n").filter(Boolean).map((l) => JSON.parse(l))));
}
function classify(msgs) {
  const fails = [];
  const seen = [];
  const shape = [];
  let boots = 0;
  let boot = "none or several";
  let fieldedN = 0;
  let acceptedM = 0;
  msgs.forEach((c, k) => {
    if (!c.includes("board #81 reply")) {
      if (isBoot(c)) { boots++; boot = boots === 1 ? (fielded.test(c) ? "fielded" : "plain") : "none or several"; }
      else fails.push(`user message ${k + 1} is neither the bootstrap nor a line of this check`);
      return;
    }
    const before = fails.length;
    const parts = c.split("\n\n");
    const got = [];
    parts.forEach((p, j) => {
      if (j > 0 && fielded.test(p)) { fails.push(`user message ${k + 1} part ${j + 1} of ${parts.length} carries the context field, which the product types only at the first stamp of a prompt`); return; }
      const s = stamp(p, j === 0);
      const name = s ? want.get(p.slice(s[0].length)) : undefined;
      if (name === undefined) fails.push(`user message ${k + 1} part ${j + 1} of ${parts.length} is not a stamped line of this check, whole`);
      else got.push(name);
    });
    seen.push(...got);
    shape.push(got.join(" ") || "none");
    if (fails.length === before) { acceptedM++; if (fielded.test(c)) fieldedN++; }
  });
  if (boots !== 1) fails.push(`${boots} user messages are the bootstrap, where one is`);
  if (msgs.some((c) => c.includes(".claude/"))) fails.push("a user message carries .claude/");
  if (seen.join(" ") !== marks.join(" ")) fails.push(`the lines arrived as ${seen.join(" ") || "none"}, not once each in room order`);
  return { fails, shape, boot, fieldedN, acceptedM };
}
if (mode === "self-test") {
  const boot = "[tmm chat 2026-12-12 06:29] human: \uff20lpi " + bootText;
  const head = "[tmm chat 2026-12-12 06:30] human: \uff20lpi ";
  const st = (m) => head + tmpl.split("@M@").join(m);
  const join = (...ms) => ms.map(st).join("\n\n");
  // The context field (#258) where the product types it: at the first stamp of a typed text only.
  const ctx = (t, f = " ctx 54%") => t.replace("06:30]", `06:30${f}]`).replace("06:29]", `06:29${f}]`);
  const fjoin = (...ms) => [ctx(st(ms[0])), ...ms.slice(1).map(st)].join("\n\n");
  const all = marks.map(st);
  const [a, b, c, d, e] = marks;
  // Each set: its name, the reason it must fail by (null: it must pass), its user messages.
  const cases = [
    ["the combined form", null, [boot, join(a, b), join(c, d, e)]],
    ["five separate messages", null, [boot, ...all]],
    ["the junk join", "user message 2 part 1 of 1 is not a stamped line", [boot, all.join(".claude/")]],
    ["junk at one junction", "user message 2 part 2 of 5 is not a stamped line", [boot, `${join(a, b)}.claude/\n\n${join(c, d, e)}`]],
    ["junk inside a stamp", "user message 2 part 2 of 2 is not a stamped line", [boot, `${st(a)}\n\n${head.replace("06:30", "06:30 x")}${tmpl.split("@M@").join(b)}`, join(c, d, e)]],
    ["a wrong order", `the lines arrived as ${b} ${a} ${c} ${d} ${e},`, [boot, join(b, a), join(c, d, e)]],
    ["a line twice", `the lines arrived as ${a} ${b} ${b} ${c} ${d} ${e},`, [boot, join(a, b), join(b, c, d, e)]],
    ["a single line break", "user message 2 part 1 of 4 is not a stamped line", [boot, `${st(a)}\n${join(b, c, d, e)}`]],
    ["a missing line", `the lines arrived as ${a} ${b} ${c} ${d},`, [boot, join(a, b, c, d)]],
    ["a stray user message", "user message 3 is neither the bootstrap", [boot, join(a, b), "Ok", join(c, d, e)]],
    ["no bootstrap", "0 user messages are the bootstrap", [join(a, b), join(c, d, e)]],
    ["a message that only ends like the bootstrap", "user message 1 is neither the bootstrap", [`Ok, ${bootText.slice(bootText.length >> 1)}`, join(a, b), join(c, d, e)]],
    ["junk before the bootstrap", "user message 1 is neither the bootstrap", [`.claude/${boot}`, join(a, b), join(c, d, e)]],
    ["the bootstrap twice", "2 user messages are the bootstrap", [boot, boot, join(a, b), join(c, d, e)]],
    ["the field on the bootstrap", null, [ctx(boot), join(a, b), join(c, d, e)]],
    ["the field on the first part of a batch", null, [ctx(boot), fjoin(a, b), fjoin(c, d, e)]],
    ["the field on one line alone", null, [boot, ...all.map((m) => ctx(m))]],
    ["the field on a later part", "user message 2 part 2 of 2 carries the context field", [boot, `${st(a)}\n\n${ctx(st(b))}`, join(c, d, e)]],
    ["a field without its percent sign", "user message 2 part 1 of 2 is not a stamped line", [boot, ctx(join(a, b), " ctx 5"), join(c, d, e)]],
    ["a field of four digits", "user message 2 part 1 of 2 is not a stamped line", [boot, ctx(join(a, b), " ctx 1000%"), join(c, d, e)]],
    ["a field outside the brackets", "user message 2 part 1 of 2 is not a stamped line", [boot, join(a, b).replace("06:30] human: ", "06:30] ctx 5% human: "), join(c, d, e)]],
  ];
  const judged = (why, fails) => (why === null ? fails.length === 0 : fails.some((f) => f.startsWith(why)));
  const wrong = cases.filter(([, why, msgs]) => !judged(why, classify(msgs).fails)).map(([name]) => name);
  // The count sets: every case message fielded; none; mixed; only the bootstrap fielded; a fielded message
  // that is not valid whole (validator-2, note 122).
  const counts = [
    ["the count on a fielded set", [ctx(boot), fjoin(a, b), fjoin(c, d, e)], "fielded 2 2"],
    ["the count on an unfielded set", [boot, join(a, b), join(c, d, e)], "plain 0 2"],
    ["the count on a mixed set", [boot, fjoin(a, b), join(c, d, e)], "plain 1 2"],
    ["the count with only the bootstrap fielded", [ctx(boot), join(a, b), join(c, d, e)], "fielded 0 2"],
    ["the count on a fielded message not valid whole", [boot, `${fjoin(a, b)}.claude/`, join(c, d, e)], "plain 0 1"],
    ["the count with no bootstrap", [fjoin(a, b), join(c, d, e)], "none or several 1 2"],
  ];
  for (const [name, msgs, want3] of counts) { const r = classify(msgs); if (`${r.boot} ${r.fieldedN} ${r.acceptedM}` !== want3) wrong.push(name); }
  // The combined form through the reader, its bytes cut inside the U+FF20 of the first line (the control of
  // validator-2, note 16).
  const bytes = Buffer.from([boot, join(a, b), join(c, d, e)].map((m) => JSON.stringify(m)).join("\n") + "\n");
  const cut = bytes.indexOf(Buffer.from("\uff20"), bytes.indexOf("\n")) + 1;
  const pipe = new (require("node:stream").PassThrough)();
  read(pipe, (msgs) => {
    if (classify(msgs).fails.length !== 0) wrong.push("a chunk cut inside a character");
    if (wrong.length) { console.log(`${P}FAIL (self-test: the busy judge is wrong on ${wrong.join(", ")})`); process.exit(1); }
    const names = (pass) => cases.filter(([, why]) => (why === null) === pass).map(([name]) => name);
    console.log(`${P}self-test: the busy judge passes ${[...names(true), "a chunk cut inside a character"].join(", ")}; it fails ${names(false).join(", ")}, each by its own reason; its field count holds ${counts.map(([name]) => name.slice(10)).join(", ")}`);
    process.exit(0);
  });
  pipe.write(bytes.subarray(0, cut));
  setImmediate(() => pipe.end(bytes.subarray(cut)));
} else if (mode === "bootstrap") read(process.stdin, (msgs) => process.exit(msgs.length === 1 && isBoot(msgs[0]) ? 0 : 1));
else read(process.stdin, (msgs) => {
  const r = classify(msgs);
  const { fails, shape } = r;
  for (const f of fails) console.log(`${P}FAIL (${label}: ${f})`);
  console.log(`${P}${label}: ${shape.length} user messages hold the lines: ${shape.join(" | ")}`);
  console.log(countLine(label, r));
  process.exit(fails.length ? 1 : 0);
});' "$@"
  }
  combined() { # $1 label, $2.. markers in room order
    local label=$1; shift
    users | judge check "$label" "$(line @M@)" "$boot" "$@" || rc=1
  }
  boot="run the shell command 'sleep 40' with your bash tool, then reply with the single word slept"
  judge self-test - "$(line @M@)" "$boot" b1 b2 b3 b4 b5 < /dev/null || exit 1
  tmm registry save --name lpi --backend pi --model ust/claude-haiku-5-5 --effort low --system "Live check agent. Answer in one short line." >/dev/null
  tmm spawn lpi --project live >/dev/null
  said=screen_word until_ok 120 "pi's footer (ready)" footer_has '%/' && ok "ready: $(foot_of "$SCREEN")"
  # BUSY: a turn whose bash tool runs for 40 s; the five lines go in while it is working.
  tmm send --project live "@lpi $boot" >/dev/null
  # Busy is pi's own paint of the running tool (reviewer, #88 note 6), and the bootstrap is its own
  # user message, before any b-line is sent; `running` is a receipt only.
  tool_shown() { screen_at lpi && grep -qE '^ *\$ sleep 40' <<<"$SCREEN"; }
  said=screen_word until_ok 120 "pi paints the running sleep 40" tool_shown && ok "busy: pi shows '$ sleep 40' running; lpi is $(state)"
  users | judge bootstrap - "$(line @M@)" "$boot" && ok "busy: the bootstrap is its own user message" || bad "busy: the bootstrap is not alone: $(users)"
  for i in 1 2 3 4 5; do tmm send --project live "@lpi $(line b$i)" >/dev/null; done
  ok "busy: after the five sends lpi is $(state), $(pending) delivery rows pending:"; rows
  is running || bad "busy: the five lines were sent while lpi was not known to be running ($(state_said running))"
  shot "busy, after the five lines"
  until_ok 240 "every busy delivery confirmed" settled && ok "busy: every delivery row confirmed ($(pending) pending)"
  said="state_said idle" until_ok 240 "the busy turn's end" is idle || true
  ok "busy: reply $(tmm log --project live --limit 40 | grep '] lpi: ' | tail -1 | cut -c1-100)"
  combined busy b1 b2 b3 b4 b5
  rh=0; room_has "$tmm_secs" 200 '\[tmm\] unconfirmed lpi' || rh=$?; re=$TMM_END; case $rh in 1) ok "busy: no unconfirmed report" ;; 0) bad "busy: $COUNT unconfirmed reports" ;; *) bad "busy: unconfirmed reports not counted: $(room_said "$rh" "$tmm_secs" "$re")" ;; esac
  # IDLE: the same five lines, each to an agent at rest: five turns, five replies, each to its sender.
  for i in 1 2 3 4 5; do
    said="state_said idle" until_ok 120 "lpi idle before i$i" is idle || true
    tmm send --project live "@lpi $(line i$i)" >/dev/null
    ok "idle: i$i sent, pending:"; rows
    until_ok 180 "a reply naming i$i" bash -c "tmm log --project live --limit 60 | grep -q '] lpi: .*\bi$i\b'" || true
    to=$(reply_to "i$i"); ok "idle: i$i answered, reply to $to, $(pending) rows pending"
    [ "$to" = '["human"]' ] || bad "idle: the reply naming i$i went to $to, not its sender human"
  done
  until_ok 120 "every idle delivery confirmed" settled && ok "idle: every delivery row confirmed ($(pending) pending)"
  apart idle i1 i2 i3 i4 i5
  rh=0; room_has "$tmm_secs" 200 '\[tmm\] unconfirmed lpi' || rh=$?; re=$TMM_END; case $rh in 1) ok "idle: no unconfirmed report" ;; 0) bad "idle: $COUNT unconfirmed reports" ;; *) bad "idle: unconfirmed reports not counted: $(room_said "$rh" "$tmm_secs" "$re")" ;; esac
  # A /command still reaches pi as a command, and a multi-line delivery keeps its break.
  said="state_said idle" until_ok 120 "lpi idle before /thinking" is idle || true
  tmm send --project live "@lpi /thinking high" >/dev/null
  said=screen_word until_ok 30 "the footer shows • high" footer_has '• high' && ok "footer after /thinking high: $(foot_of "$SCREEN")"
  if users | grep -q '/thinking'; then bad "/thinking high became a user message"; fi
  tmm send --project live "@lpi first line of two
reply with the single word multi" >/dev/null
  until_ok 180 "a reply naming multi" bash -c "tmm log --project live --limit 60 | grep -q '] lpi: .*multi'" && ok "the two-line delivery answered multi"
  pane_note lpi pi "after its last answer"
  users | grep -q 'first line of two\\nreply with the single word multi' && ok "the two-line delivery arrived with its line break" || bad "the two-line delivery lost its line break: $(users | grep 'first line of two')"
  shot "at the end"
  echo "live-check: pi-paste: --- the user messages pi recorded:"; users | sed 's/^/    /'
  tmm log --project live --limit 60 | grep -E 'lpi|unconfirmed' | sed 's/^/    log|/'
  [ $rc = 0 ] && echo "live-check: pi-paste: PASS"
  exit $rc
fi

if [ "$check" = omp-resume ]; then
  # Board #177: a managed omp's conversation id is only ever its own, and a restart on an id its
  # home does not hold comes back on its newest conversation (or fresh), saying so in the room.
  # omp's model comes from a ~/.omp/agent in the owner's provider shape (UST, haiku: cheap turns).
  [ -n "${UST_API_KEY:-}" ] || { echo "live-check: omp-resume: skipped: UST_API_KEY not set"; exit 2; }
  [ -f "$HOME/.codex/config.toml" ] || { echo "live-check: omp-resume: skipped: no UST base URL (codex config not staged)"; exit 2; }
  base=$(sed -n 's/^base_url *= *"\(.*\)"/\1/p' "$HOME/.codex/config.toml" | head -1)
  omp_user
  rc=0; ok() { echo "live-check: omp-resume: $*"; }; bad() { echo "live-check: omp-resume: FAIL ($*)"; rc=1; }
  H=/work/live/.tmm/agents/lomp
  wait_idle() { state_wait lomp idle "${1:-180}" 2; }
  # A turn's wait that does not end idle still ends the check (its bare calls, as before), naming its last poll.
  turn() { tmm send --project live "@lomp $1" >/dev/null; sleep 5; local r=0; wait_idle 300 || r=$?; [ $r = 0 ] || ok "the turn's end: $(state_said idle)"; return $r; }
  slot() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT agent_session_id AS id FROM slots WHERE window_name=?").get("lomp")?.id ?? "")' "$cfg/state.db"; }
  setslot() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1]);d.prepare("UPDATE slots SET agent_session_id=? WHERE window_name=?").run(process.argv[2],"lomp")' "$cfg/state.db" "$1"; }
  # A capture tick (20 s) writes the remembered id to the slot; read it after one has passed.
  slot_settled() { sleep 25; slot; }
  gw_stop() { pkill -x server || true; for _ in $(seq 1 50); do pgrep -x server >/dev/null || break; sleep 0.2; done; ! pgrep -x server >/dev/null; }
  gw_start() { server >>"$HOME/server.log" 2>&1 & for _ in $(seq 1 100); do tmm project list >/dev/null 2>&1 && return 0; sleep 0.2; done; return 1; }
  top() { find "$H/sessions" -mindepth 2 -maxdepth 2 -name '*.jsonl' 2>/dev/null | sort; }
  tmm registry save --name lomp --backend omp --system "Live check agent. Do exactly what you are asked." >/dev/null
  tmm spawn lomp --project live >/dev/null
  wait_idle 120 || bad "omp at its start: $(state_said idle): $(screen_tail 5 lomp)"

  # 1. A sub-agent's events never become the window's: its id is not recorded, its final not posted.
  turn "Use your task tool to run exactly one sub-agent whose whole job is to reply with the word sub-done-177. Wait for its result, then reply with the single word done-177."
  ok "sub-agent files: $(find "$H/sessions" -mindepth 3 -name '*.jsonl' | sed "s|$H/||" | tr '\n' ' ')"
  [ -n "$(find "$H/sessions" -mindepth 3 -name '*.jsonl')" ] || bad "no sub-agent ran (no nested session file)"
  own=$(top | head -1 | sed 's/.*_\(.*\)\.jsonl$/\1/'); ok "the window's conversation: $own ($(top | wc -l) top-level file)"
  rh=0; room_has "$tmm_secs" 40 -F "] lomp: done-177" || rh=$?; re=$TMM_END; case $rh in 0) ok "the window's final is posted" ;; 1) bad "no 'lomp: done-177' in the room" ;; *) bad "the window's final not judged: $(room_said "$rh" "$tmm_secs" "$re")" ;; esac
  pane_note lomp omp "after its first answer"
  rh=0; room_has "$tmm_secs" 40 -F "] lomp: sub-done-177" || rh=$?; re=$TMM_END; case $rh in 0) bad "the sub-agent's final was posted as lomp's reply" ;; 1) ok "no sub-agent final in the room" ;; *) bad "the sub-agent's final not judged: $(room_said "$rh" "$tmm_secs" "$re")" ;; esac
  s=$(slot_settled); [ "$s" = "$own" ] && ok "slot after the turn: $s (the window's)" || bad "slot after the turn is $s, not the window's $own"

  # 2. A4: the id survives a gateway restart, and a restart resumes it.
  gw_stop && gw_start || bad "the gateway did not restart"
  s=$(slot_settled); [ "$s" = "$own" ] && ok "slot after a gateway restart: $s" || bad "slot after a gateway restart is $s"
  tmm agent restart lomp --project live >/dev/null; sleep 5; wait_idle 120 || bad "after the restart: $(state_said idle): $(screen_tail 4 lomp)"
  turn "Reply with the single word back-177."
  pane_note lomp omp "after the restart's answer"
  s=$(slot_settled); n=$(top | wc -l)
  [ "$s" = "$own" ] && [ "$n" = 1 ] && ok "after gateway + agent restart: resumed $s (still $n top-level file)" || bad "after gateway + agent restart: slot $s, $n top-level files"

  # 3. A3: a recorded id its home does not hold → the newest conversation, said in the room.
  gw_stop; setslot 01a20000-0000-7000-8000-000000000000; gw_start || bad "the gateway did not start"
  ok "slot corrupted: $(slot)"
  tmm agent restart lomp --project live >/dev/null; sleep 5
  if wait_idle 120; then ok "back after the restart: $(screen_tail 2 lomp)"; else bad "after a restart on a missing id: $(state_said idle): $(screen_tail 4 lomp)"; fi
  rh=0; room_has "$tmm_secs" 40 -F "] lomp: [tmm] restarted lomp" || rh=$?; re=$TMM_END; line=""; [ $rh != 0 ] || line=${MATCH##*$'\n'}
  case $rh in 0|1) ok "room: ${line:-no restart line}"; case "$line" in *"resumed its newest conversation ${own:0:8}: 01a20000 is not in its home"*) ;; *) bad "the room did not say it resumed the newest, by its id" ;; esac ;; *) bad "the room's restart line not judged: $(room_said "$rh" "$tmm_secs" "$re")" ;; esac
  turn "Reply with the single word again-177."
  s=$(slot_settled); [ "$s" = "$own" ] && [ "$(top | wc -l)" = 1 ] && ok "resumed its previous conversation: $s" || bad "after the missing-id restart: slot $s, $(top | wc -l) top-level files"

  # 4. Only ANOTHER directory's conversation (validator-2's note 11: a moved project folder): the
  # window's own file is moved under another cwd directory with its header naming that cwd. Fresh,
  # and the room says 'for this directory' (never 'resumed').
  gw_stop; mv "$H/sessions" /work/sessions-aside; mkdir -p "$H/sessions/-work-else"
  f=$(find /work/sessions-aside -mindepth 2 -maxdepth 2 -name "*_$own.jsonl" | head -1)
  sed '0,/"type":"session"/s|"cwd":"/work/live"|"cwd":"/work/else"|' "$f" > "$H/sessions/-work-else/$(basename "$f")"
  ok "the other directory's header: $(grep -m1 -o '"type":"session"[^}]*"cwd":"[^"]*"' "$H/sessions/-work-else/$(basename "$f")" | grep -o '"cwd":"[^"]*"')"
  setslot 01a20000-0000-7000-8000-000000000000; gw_start || bad "the gateway did not start"
  tmm agent restart lomp --project live >/dev/null; sleep 5
  if wait_idle 120; then ok "back, fresh: $(screen_tail 2 lomp)"; else bad "after a restart with no conversation for its directory: $(state_said idle): $(screen_tail 4 lomp)"; fi
  rh=0; room_has "$tmm_secs" 40 -F "] lomp: [tmm] restarted lomp" || rh=$?; re=$TMM_END; line=""; [ $rh != 0 ] || line=${MATCH##*$'\n'}
  case $rh in 0|1) ok "room: ${line:-no restart line}"; case "$line" in *"fresh conversation: 01a20000 is not in its home, which holds none for this directory"*) ;; *) bad "the room did not say fresh for this directory" ;; esac ;; *) bad "the room's restart line not judged: $(room_said "$rh" "$tmm_secs" "$re")" ;; esac
  mkdir -p /work/omp-empty/agent; cp "$O/models.yml" "$O/config.yml" /work/omp-empty/agent/
  tmux new-window -d -t '=live:' -n bare -c /work/live "PI_CODING_AGENT_DIR=/work/omp-empty/agent omp --continue; echo EXITED-\$?; sleep 600"
  sleep 20; ok "measured: bare 'omp --continue' in a home with no conversation: $(screen_tail 3 bare)"
  [ $rc = 0 ] && echo "live-check: omp-resume: PASS"
  exit $rc
fi

# Board #220 round 1 (ruling 220-3; testing.md #406): the two #220 checks drive a tmux server of their
# OWN, by -S, inside this container: the gateway under test is restarted on it (config.toml's
# tmux_socket), and every tmux command of these checks names it: probes through T, and each
# destroy spells `tmux -S "${S:?}"` on its own line (an empty S aborts it). The script refuses to
# go on unless S is the path set here and a server it started answers on it.
own_tmux() {
  # Its own directory, mode 700: the restore refuses a socket whose directory others can reach.
  mkdir -p -m 700 /work/tmm-220 && chmod 700 /work/tmm-220
  S=/work/tmm-220/sock; T() { command tmux -S "$S" "$@"; }
  pkill -x server || true; for _ in $(seq 1 50); do pgrep -x server >/dev/null || break; sleep 0.2; done
  printf 'tmux_socket = "%s"\n' "$S" >> "$cfg/config.toml"
  server >>"$HOME/server.log" 2>&1 & for _ in $(seq 1 100); do tmm project list >/dev/null 2>&1 && break; sleep 0.2; done
  tmm project up live >/dev/null 2>&1 || true
  T has-session 2>/dev/null || T new-session -d -s own220 /bin/sh
  if [ "$S" != /work/tmm-220/sock ] || [ ! -S "$S" ] || ! T has-session 2>/dev/null; then
    echo "live-check: $check: refused: no tmux server of its own on '${S:-<empty>}'" >&2; exit 2
  fi
  local pid; pid=$(T display-message -p '#{pid}' 2>/dev/null) && [[ $pid =~ ^[1-9][0-9]*$ ]] || pid="its pid could not be read"
  echo "live-check: $check: the checks' own tmux server: $S ($pid)"
}

if [ "$check" = restore-evidence ]; then
  . /usr/local/lib/teammux-live/restore-evidence.sh
fi

if [ "$check" = restore-pi ]; then
  own_tmux
  pi_user
  rc=0; say() { echo "live-check: restore-pi: $*"; }; bad() { say "FAIL ($*)"; rc=1; }
  detail() { tmm agent list --project live 2>/dev/null | grep -E "(^|[^a-z0-9])$1 \[" | head -1; }
  answered() { local end=$((SECONDS + 240)); until tmm log --project live --limit 80 | grep -q "] $1: $2" || [ $SECONDS -ge $end ]; do sleep 2; done; tmm log --project live --limit 80 | grep -q "] $1: $2"; }
  slot() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT agent_session_id AS id FROM slots WHERE window_name=?").get(process.argv[2])?.id ?? "")' "$cfg/state.db" "$1"; }
  # The user lines of the conversation file named by its id (pi: sessions/<cwd>/<ts>_<id>.jsonl).
  in_conv() { cat /work/live/.tmm/agents/"$1"/sessions/*/*"$2"*.jsonl 2>/dev/null | grep -c "$3" || true; }
  stage() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});const r=d.prepare("SELECT stage FROM restore_holds WHERE slot=?").get(process.argv[2]);console.log(r?r.stage:"none")' "$cfg/state.db" "$1"; }
  # Board #224: every tmux server here is the GATEWAY's, started from the user's LOGIN environment
  # (#210's login_env), which holds the credentials since the entrypoint wrote them to the login profile.
  # Before #224 the rig started each server itself from this script's environment (the `anchor`), so
  # login_env was never exercised; now the restore starts the server it restores into.
  tmux -S "${S:?}" kill-server 2>/dev/null || true; tmm project up live >/dev/null 2>&1 || true
  shows() { local end=$((SECONDS + 90)) foot; while :; do foot="($SCREEN_AT)"; screen_at --socket "$S" "$2" && foot=$(foot_of "$SCREEN" || true); case "$foot" in *"$3 • $4"*) say "$1: $2: $foot"; return 0 ;; esac; [ $SECONDS -ge $end ] && { bad "$1: $2 not on $3 • $4: $foot"; return 0; }; sleep 1; done; }
  SCREEN_AT="not read"
  round() {
    local cell=$1 a="${1}a" b="${1}b" n id t0
    for n in "$a" "$b"; do
      tmm registry save --name "$n" --backend pi --model ust/claude-haiku-5-5 --effort low --system "Live check agent. Answer in one short line." >/dev/null
      tmm spawn "$n" --project live >/dev/null
    done
    for n in "$a" "$b"; do
      state_wait "$n" idle 180 2 || say "$cell: a pi agent after its spawn: $(state_said idle)"
      tmm send --project live "@$n reply with the single word one-$n" >/dev/null
      answered "$n" "one-$n" && say "$cell: $n answered its first turn" || say "$cell: $n did not answer its first turn (the model call): $(screen_tail 8 --socket "$S" "$n")"
      pane_note "$n" pi "after its first answer" "$(p=$(gpane "$n" "$S") && q=$(T display-message -p -t "$p" '#{pane_pid}' 2>/dev/null) && printf '%s' "$q")"
    done
    # A capture tick (20 s) writes the checkpoint the restore reads.
    # A slot is restorable once settled (capture::SETTLE_SECS, 120 s) and checkpointed: wait until the
    # plan a --run would take names both, read from the product's own show.
    local end=$((SECONDS + 300)); until tmm project restore 2>/dev/null | grep -qx "    $a — agent" && tmm project restore 2>/dev/null | grep -qx "    $b — agent" || [ $SECONDS -ge $end ]; do sleep 5; done
    say "$cell: recorded: $a=$(slot "$a") $b=$(slot "$b")"
    shows "before" "$a" claude-haiku-5-5 low
    tmm send --project live "@$b /model ust/claude-fable-5-1" >/dev/null; shows "a choice saved before the loss" "$b" claude-fable-5-1 low
    tmux -S "${S:?}" kill-server || true
    end=$((SECONDS + 60)); until tmm project restore 2>/dev/null | grep -q "the tmux server was lost" || [ $SECONDS -ge $end ]; do sleep 1; done
    say "$cell: before --run: $(tmm project restore 2>&1 | tr '\n' '|' | cut -c1-700)"
    tmm registry save --name "$a" --backend pi --model ust/claude-sonnet-5-5 --effort high --system "Live check agent. Answer in one short line." >/dev/null && say "the definition of $a changed after the loss" || bad "the definition was not saved"
    t0=$SECONDS
    tmm project restore --run >/dev/null || bad "$cell: restore --run refused"
    sleep 5; say "$cell: after --run: $(tmm project restore 2>&1 | tr '\n' '|' | cut -c1-400)"
    say "$cell: windows: $(T list-windows -a -F '#{session_name}:#{window_name}' 2>/dev/null | tr '\n' ' ')"
    say "$cell: agents: $(tmm agent list --project live 2>&1 | tr '\n' '|' | cut -c1-600)"
    say "$cell: gateway log: $(grep -i -e restore -e loss "$HOME/server.log" 2>/dev/null | tail -12 | tr '\n' '|' | cut -c1-1500)"
    # Both are sampled together, every 0.5 s: when each window appears and when its hold row goes
    # from armed to released (state.db), before anything is typed to either.
    local done_a="" done_b="" st
    end=$((SECONDS + 180)); while [ $SECONDS -lt $end ] && { [ -z "$done_a" ] || [ -z "$done_b" ]; }; do
      for n in "$a" "$b"; do
        st=$(stage "$n")
        if [ "$n" = "$a" ] && [ -z "$done_a" ] && [ "$st" = released ]; then done_a=$((SECONDS - t0)); fi
        if [ "$n" = "$b" ] && [ -z "$done_b" ] && [ "$st" = released ]; then done_b=$((SECONDS - t0)); fi
      done
      sleep 0.5
    done
    for n in "$a" "$b"; do
      local at; [ "$n" = "$a" ] && at=$done_a || at=$done_b
      if [ -n "$at" ]; then say "$cell: $n released by itself by +$at s (its hold row: $(stage "$n")): $(detail "$n")"; else bad "$cell: $n still held at +$((SECONDS - t0)) s: $(stage "$n") $(detail "$n")"; fi
    done
    shows "restored, its definition changed" "$a" claude-sonnet-5-5 high
    shows "restored, its definition unchanged" "$b" claude-haiku-5-5 low
    for n in "$a" "$b"; do
      id=$(slot "$n")
      tmm send --project live "@$n reply with the single word back-$n" >/dev/null
      end=$((SECONDS + 90)); until grep -rqs "back-$n" /work/live/.tmm/agents/"$n" --include='*.jsonl' || [ $SECONDS -ge $end ]; do sleep 1; done
      local f; f=$(grep -rls "back-$n" /work/live/.tmm/agents/"$n" --include='*.jsonl' | head -1 || true)
      case "$f" in *"$id"*) say "$cell: the line reached $n's recorded conversation ($f)" ;; "") bad "$cell: the line reached no conversation of $n: $(screen_tail 4 --socket "$S" "$n")" ;; *) bad "$cell: the line reached ANOTHER conversation of $n: $f (recorded $id)" ;; esac
      answered "$n" "back-$n" && say "$cell: $n answered it" || bad "$cell: $n did not answer the typed line: $(screen_tail 4 --socket "$S" "$n")"
      pane_note "$n" pi "after the restore's answer" "$(p=$(gpane "$n" "$S") && q=$(T display-message -p -t "$p" '#{pane_pid}' 2>/dev/null) && printf '%s' "$q")"
    done
  }
  say "gateway: $(tmm gateway status 2>&1 | grep -m1 build)"
  round p
  for n in pa pb; do tmm send --project live "@$n /new" >/dev/null; done; sleep 6
  shows "after /new" pa claude-sonnet-5-5 high; shows "after /new" pb claude-haiku-5-5 low
  # Board #316 (6): the footer was there before the /new too, so each /new is shown by the next line's own session file.
  for n in pa pb; do
    tmm send --project live "@$n reply with the single word new-$n" >/dev/null
    answered "$n" "new-$n" || bad "p: $n did not answer after /new"
    f=$(grep -rls "new-$n" /work/live/.tmm/agents/"$n" --include='*.jsonl' | head -1 || true)
    if [ -n "$f" ] && ! grep -q "back-$n" "$f"; then say "p: the line after /new is in another conversation of $n"; else bad "p: the line after /new is not in another conversation of $n"; fi
  done
  [ $rc = 0 ] && say "PASS" || say "FAIL"
  exit $rc
fi

if [ "$check" = team-fork ]; then
  pi_user
  rc=0; say() { echo "live-check: team-fork: $*"; }; bad() { say "FAIL ($*)"; rc=1; }
  slot() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT agent_session_id AS id FROM slots WHERE window_name=?").get(process.argv[2])?.id ?? "")' "$cfg/state.db" "$1"; }
  # answers <agent> <word>: one line sent, its answer awaited in the room (the one room read).
  answers() { local end=$((SECONDS + 240)) r; tmm send --project live "@$1 reply with the single word $2" >/dev/null || return 1; while :; do r=0; room_has $tmm_secs 80 "] $1: $2" || r=$?; [ $r = 0 ] && return 0; [ $SECONDS -ge $end ] && return $r; sleep 2; done; }
  # shows <agent> <model> <effort>: pi's own footer says both, within the wait; FOOT is the last one read.
  shows() { local end=$((SECONDS + 90)); while :; do FOOT="($SCREEN_AT)"; screen_at "$1" && FOOT=$(foot_of "$SCREEN"); case "$FOOT" in *"$2 • $3"*) return 0 ;; esac; [ $SECONDS -ge $end ] && return 1; sleep 2; done; }
  SCREEN_AT="not read"
  must() { local what=$1; shift; "$@" >/dev/null || { say "FAIL ($what)"; exit 1; }; }
  must "the base definition was not saved" tmm registry save --name tfbase --backend pi --model ust/claude-haiku-5-5 --effort low --system "Live check agent. Answer in one short line."
  must "the team was not saved" tmm teams save --name tfteam --def '[{"name":"member","base":"tfbase","role":"answers","model":"ust/claude-haiku-5-5","effort":"low"}]'
  must "the team was not started" tmm spawn --team tfteam --project live
  state_wait member idle 180 2 || bad "the member after its spawn: $(state_said idle)"
  must "the member was not forked" tmm agent fork member --as forked --project live
  state_wait forked idle 180 2 || bad "the fork after its start: $(state_said idle)"
  must "the fork was not forked" tmm agent fork forked --as again --project live
  state_wait again idle 180 2 || bad "the fork's fork after its start: $(state_said idle)"
  declare -A had
  for n in member forked again; do
    if shows "$n" claude-haiku-5-5 low; then say "$n before: $FOOT"; else bad "$n does not show the first definition: $FOOT"; fi
    answers "$n" "one-$n" && say "$n answered its first turn" || bad "$n did not answer its first turn"
    end=$((SECONDS + 180)); until had[$n]=$(slot "$n"); [ -n "${had[$n]}" ] || [ $SECONDS -ge $end ]; do sleep 3; done
    [ -n "${had[$n]}" ] && say "$n: its conversation is recorded" || bad "$n: no conversation was recorded"
  done
  must "the team was not changed" tmm teams set tfteam --member member --model ust/claude-sonnet-5-5 --effort high
  said=$(tmm agent restart --team tfteam --project live 2>&1) || bad "the team restart ended non-zero"
  say "the restart said: $(printf '%s' "$said" | tr '\n' '|')"
  for n in member forked again; do
    if shows "$n" claude-sonnet-5-5 high; then say "$n after: $FOOT"; else bad "$n does not show the current definition: $FOOT"; fi
    answers "$n" "back-$n" && say "$n answered after the restart" || bad "$n did not answer after the restart"
    f=$(grep -rls "back-$n" "/work/live/.tmm/agents/$n" --include='*.jsonl' | head -1 || true)
    if [ -n "${had[$n]}" ] && [[ $f == *"${had[$n]}"* ]] && grep -q "one-$n" "$f"; then say "$n: the line is in the conversation it had before"; else bad "$n: the line is not in the conversation it had before"; fi
  done
  pane_note forked pi "after the team restart's answer"
  [ $rc = 0 ] && say "PASS" || say "FAIL"
  exit $rc
fi

if [ "$check" = pi-new ]; then
  pi_user
  rc=0; say() { echo "live-check: pi-new: $*"; }; bad() { say "FAIL ($*)"; rc=1; }
  must() { local what=$1; shift; "$@" >/dev/null || { say "FAIL ($what)"; exit 1; }; }
  define() { must "the definition was not saved" tmm registry save --name lnew --backend pi --model "$1" --effort "$2" --system "Live check agent. Answer in one short line."; }
  H=/work/live/.tmm/agents/lnew
  # saved <provider/model> <level>: the home's settings.json names them as pi's defaults.
  saved() { node -e 'const s=JSON.parse(require("fs").readFileSync(process.argv[1],"utf8"));process.exit(`${s.defaultProvider}/${s.defaultModel}`===process.argv[2]&&s.defaultThinkingLevel===process.argv[3]?0:1)' "$H/settings.json" "$1" "$2"; }
  # on <what> <model> <level>: pi's own footer says both, within the wait.
  on() { local end=$((SECONDS + 90)) foot; while :; do foot="($SCREEN_AT)"; screen_at lnew && foot=$(foot_of "$SCREEN" || true); case "$foot" in *"$2 • $3"*) say "$1: $foot"; return 0 ;; esac; [ $SECONDS -ge $end ] && { bad "$1: not on $2 • $3: $foot"; return 0; }; sleep 1; done; }
  SCREEN_AT="not read"
  send() { must "a line was not sent" tmm send --project live "@lnew $1"; }
  answers() { local end=$((SECONDS + 240)) r; send "$1"; while :; do r=0; room_has $tmm_secs 80 "] lnew: $2" || r=$?; [ $r = 0 ] && { say "it answered $2"; return 0; }; [ $SECONDS -ge $end ] && { bad "no answer $2"; return 0; }; sleep 2; done; }
  # with <word>: the session file whose typed line asked for it.
  with() { grep -rl "the single word $1\"" "$H/sessions" --include='*.jsonl' | head -1 || true; }
  slot() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});const r=d.prepare("SELECT agent_session_id AS id, settled_at AS at FROM slots WHERE window_name=?").get("lnew");console.log(r&&(r.at||process.argv[2])?r.id??"":"")' "$cfg/state.db" "${1:-}"; }
  # recorded <word>: the project's record names that conversation. The capture tick copies it there (20 s, docs/todo.md),
  # and a window comes back with its project only once settled, so the project down waits for it; a restart does not (#315).
  recorded() { local end=$((SECONDS + 240)) id; until id=$(slot) && [ -n "$id" ] && [[ $(with "$1") == *"$id"* ]]; do [ $SECONDS -ge $end ] && { bad "its conversation was not recorded"; return 0; }; sleep 3; done; }
  same() { local f; f=$(with "$2"); if [ -n "$f" ] && [ "$f" = "$(with "$1")" ]; then say "it is in the conversation it had"; else bad "it is not in the conversation it had"; fi; }
  # fresh: /new. The footer read after it was there before it too, so moved says whether the /new happened.
  fresh() { send /new; sleep 5; }
  # moved <word> <word>: the line sent after a /new is in another session file than the one before it (board #316 (6)).
  moved() { local a b; a=$(with "$1"); b=$(with "$2"); if [ -n "$a" ] && [ -n "$b" ] && [ "$a" != "$b" ]; then say "the /new opened another conversation"; else bad "the /new opened no other conversation"; fi; }
  # levelled <model>: the model in use (pi lists it first) has its OWN level high, set by real keys in pi's /settings (off, minimal, low, medium, high).
  levelled() { local got; keys /settings Enter "level per model" Enter "$1" Enter Down Down Down Down Enter Escape Escape Escape; got=$(node -e 'const s=JSON.parse(require("fs").readFileSync(process.argv[1],"utf8"));console.log(s.modelThinkingLevels?.[process.argv[2]]??"none")' "$H/settings.json" "ust/claude-$1") || got="not read"; [ "$got" = high ] && say "the own level of $1 is saved" || bad "the own level of $1 is $got"; }
  # refusals <count>: the room holds that many lines on a model this agent was not started on.
  refusals() { local r=0 e; room_has $tmm_secs 200 '] lnew: \[tmm\] lnew was not started on its model mistral/mistral-large-latest; it is on ust/claude-haiku-5-5 instead: ' || r=$?; e=$TMM_END; case $r in 0|1) [ "$COUNT" = "$1" ] && say "the room says the refused model: $COUNT" || bad "the room says the refused model $COUNT times" ;; *) bad "the refused model in the room was not counted: $(room_said "$r" "$tmm_secs" "$e")" ;; esac; }
  keys() { local pn; pn=$(gpane lnew) || { bad "its pane for the keys"; return 0; }; while [ $# -gt 0 ]; do tmux send-keys -t "$pn" "$1" || bad "a key was not sent"; sleep 1; shift; done; }
  # again <word>: a restart at once, the record behind its conversation or not (board #315: it used to wait for the record).
  again() { local id; id=$(slot any); if [ -n "$id" ] && [[ $(with "$1") == *"$id"* ]]; then say "at the restart the record names its conversation"; else say "at the restart the record is behind its conversation"; fi; restarted; }
  restarted() { must "it was not restarted" tmm agent restart lnew --project live; state_wait lnew idle 180 2 || bad "after a restart: $(state_said idle)"; }
  define ust/claude-haiku-5-5 low
  must "it was not started" tmm spawn lnew --project live
  state_wait lnew idle 180 2 || bad "after its start: $(state_said idle)"
  on "a start" claude-haiku-5-5 low
  grep -qE -- '--model|--thinking' "$H/launch.json" && bad "a flag is on its launch line" || say "no model or level on its launch line"
  answers "reply with the single word first" first
  pane_note lnew pi "after its first answer"
  # A person's Ctrl+S in pi's own pickers, by real keys (a picker filters by what is typed into it).
  keys /model Enter fable-5-1 C-s; on "Ctrl+S in the model picker" claude-fable-5-1 low
  keys /thinking Enter high C-s; on "Ctrl+S in the thinking picker" claude-fable-5-1 high
  fresh; on "after /new" claude-fable-5-1 high
  answers "reply with the single word other" other; moved first other
  # Sent from the room.
  send "/model ust/claude-sonnet-5-5"; on "/model sent" claude-sonnet-5-5 high
  send "/thinking medium"; on "/thinking sent" claude-sonnet-5-5 medium
  saved ust/claude-sonnet-5-5 medium && say "both are saved" || bad "a sent choice was not saved"
  fresh; on "after /new" claude-sonnet-5-5 medium
  send "/model ust/no-such-model"; sleep 3
  screen_at lnew && grep -q 'no model "ust/no-such-model"' <<<"$SCREEN" && say "a refused id is said" || bad "a refused id is not said"
  saved ust/claude-sonnet-5-5 medium && say "a refused id is not saved" || bad "a refused id was saved"
  on "after the refused id" claude-sonnet-5-5 medium
  answers "reply with the single word second" second; moved other second
  # Board #316 (1): a level saved for this one model does not outrank a sent one at /new.
  levelled sonnet-5-5; on "its own level in the settings" claude-sonnet-5-5 high
  send "/thinking low"; on "/thinking sent over its own level" claude-sonnet-5-5 low
  fresh; on "after /new" claude-sonnet-5-5 low
  answers "reply with the single word levels" levels; moved second levels
  # Every start loads the definition: unchanged, changed, and replayed by the project's up.
  again levels; on "a restart, the definition unchanged" claude-haiku-5-5 low
  answers "reply with the single word back-second" back-second; same levels back-second
  fresh; on "after /new" claude-haiku-5-5 low
  answers "reply with the single word third" third; moved back-second third
  # Board #315: a /new with no turn yet, then a restart: neither the conversation before it nor a pane left at the shell.
  had=$(slot any); fresh; [ "$(slot any)" = "$had" ] && say "at the restart the record is behind its conversation" || say "at the restart the record moved"
  restarted; on "a restart after /new with no turn" claude-haiku-5-5 low
  answers "reply with the single word empty" empty; moved third empty
  define ust/claude-sonnet-5-5 high
  again empty; on "a restart, the definition changed" claude-sonnet-5-5 high
  answers "reply with the single word back-third" back-third; same empty back-third
  fresh; on "after /new" claude-sonnet-5-5 high
  answers "reply with the single word fourth" fourth; moved back-third fourth
  # (2): the project up will find a level saved for the model its definition then names.
  send "/model ust/claude-haiku-5-5"; on "/model sent" claude-haiku-5-5 high
  send "/thinking low"; on "/thinking sent" claude-haiku-5-5 low
  levelled haiku-5-5; on "its own level in the settings" claude-haiku-5-5 high
  recorded fourth
  must "the project was not taken down" tmm project down live
  define ust/claude-haiku-5-5 medium
  said=$(tmm project up live 2>&1) || bad "the project up ended non-zero"
  say "the up said: $(printf '%s' "$said" | tr '\n' '|')"
  state_wait lnew idle 180 2 || bad "after the up: $(state_said idle)"
  on "the project up, the definition changed while down" claude-haiku-5-5 medium
  answers "reply with the single word back-fourth" back-fourth; same fourth back-fourth
  fresh; on "after /new" claude-haiku-5-5 medium
  answers "reply with the single word fifth" fifth; moved back-fourth fifth
  # (4): a definition on a provider with no key: pi goes on with the conversation's own model, and the room says so, once.
  refusals 0
  define mistral/mistral-large-latest low
  again fifth; on "a start on a model with no key" claude-haiku-5-5 medium
  refusals 1
  answers "reply with the single word back-fifth" back-fifth; same fifth back-fifth
  # At the /new pi picks by its own rule (the saved default is the refused model), so its choice is printed, not judged.
  fresh; screen_at lnew && say "after /new pi is on: $(grep -F '%/' <<<"$SCREEN" | tail -1 | sed 's/  */ /g' || true)" || bad "its screen was not read: $SCREEN_AT"
  send "/model ust/claude-haiku-5-5"; answers "reply with the single word sixth" sixth; moved back-fifth sixth
  refusals 1
  pane_note lnew pi "after the last /new"
  [ $rc = 0 ] && say "PASS" || say "FAIL"
  exit $rc
fi

if [ "$check" = omp-tools ]; then
  # Board #72: a managed omp's own tools (plan, ask, goal, out) are off by default and on by
  # the definition's switch, read from omp's own /tools list ('* name' active, '- name' not).
  rc=0
  # omp's /tools is a scrolling table (│ │ name │ description); every page is read, then closed. lomp's pane is
  # found by the ONE lookup (gpane, board #292) before anything is typed, once per list (a restart makes a new pane).
  # tools() prints the list and answers 0 only when /tools was sent, EVERY page was read and every key was sent (board
  # #292 B2b): a page not read, or a PageDown not sent (25 captures of one page would look whole), makes the list unread:
  # it then prints ONLY the first reason and answers non-zero, after the close is still tried. Pages are joined with a
  # line end, so a page's first row is not glued to the last row of the page before it.
  tools() {
    local pn k why="" pages=""; pn=$(gpane lomp) || { pane_said $?; return 1; }
    tmm send --project live "@lomp /tools" >/dev/null || { echo "its /tools could not be sent"; return 6; }
    sleep 6
    for k in $(seq 1 25); do
      capture_at "$pn" || { why="page $k: $SCREEN_AT"; break; }
      pages+=$SCREEN$'\n'
      tmux send-keys -t "$pn" PageDown || { why="page $k: its PageDown could not be sent"; break; }
      sleep 0.4
    done
    tmux send-keys -t "$pn" Escape || why=${why:-"its Escape could not be sent"}
    [ -z "$why" ] || { echo "$why"; return 6; }
    printf '%s' "$pages" | sed -n 's/^[[:space:]]*│ │ \([a-z_][a-z0-9_]*\)[[:space:]]*│.*/\1/p' | sort -u
  }
  has() { printf '%s\n' "$1" | grep -qx "$2"; }
  tmm registry save --name lomp --backend omp --system "Live check agent." >/dev/null
  tmm spawn lomp --project live >/dev/null
  sleep 25
  echo "live-check: omp-tools: config.yml (default): $(tr '\n' ' ' < /work/live/.tmm/agents/lomp/config.yml)"
  if off=$(tools); then
    echo "live-check: omp-tools: /tools with the switch off: $(printf '%s ' $off)"
    for t in ask goal; do if has "$off" "$t"; then echo "live-check: omp-tools: FAIL ($t active with the switch off)"; rc=1; fi; done
    if ! has "$off" read; then echo "live-check: omp-tools: FAIL (no tool list read)"; rc=1; echo "    panes: $(tmux list-panes -a -F '#{pane_id} #{window_name} #{pane_current_command}' | tr '\n' ';')"; tmm log --project live --limit 6 | sed 's/^/    /'; fi
  else rc=1; echo "live-check: omp-tools: FAIL (/tools with the switch off: the list was not read: $off)"; fi
  pane_note lomp omp "after its tool list"
  tmm registry save --name lomp --backend omp --system "Live check agent." --omp-tools on >/dev/null
  tmm agent restart lomp --project live >/dev/null
  sleep 25
  echo "live-check: omp-tools: config.yml (on): $(tr '\n' ' ' < /work/live/.tmm/agents/lomp/config.yml 2>/dev/null || echo absent)"
  if on=$(tools); then
    echo "live-check: omp-tools: /tools with the switch on: $(printf '%s ' $on)"
    if ! has "$on" ask; then echo "live-check: omp-tools: FAIL (ask not active with the switch on)"; rc=1; fi
  else rc=1; echo "live-check: omp-tools: FAIL (/tools with the switch on: the list was not read: $on)"; fi
  pane_note lomp omp "after the restart's tool list"
  if [ $rc = 0 ]; then echo "live-check: omp-tools: PASS"; fi
  exit $rc
fi

if [ "$check" = codex-models ]; then
  [ -f "$HOME/.codex/config.toml" ] || { echo "live-check: codex-models: skipped: ~/.codex/config.toml not staged"; exit 2; }
  rc=0
  row() { tmm agent backends --models | grep '^codex '; }
  first=$(row); echo "live-check: codex-models: as staged: $first"
  cp "$HOME/.codex/config.toml" "$HOME/.codex/config.toml.staged"
  # The catalogue this copy names, if any (the entrypoint rewrote it to the staged copy, #166).
  catalogue=$(sed -n 's/^[ \t]*model_catalog_json[ \t]*=[ \t]*"\(.*\)".*/\1/p' "$HOME/.codex/config.toml" | head -1)
  if [ -n "$catalogue" ]; then
    want=$(node -e 'console.log(JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")).models.map((m) => m.slug).join(", "))' "$catalogue")
    echo "live-check: codex-models: premise: a catalogue is named ($catalogue): the list is its slugs, authoritative"
    case "$first" in *"models (authoritative, "*"): $want · default:"*) ;; *) echo "live-check: codex-models: FAIL (not the catalogue's list, authoritative: want $want)"; rc=1 ;; esac
    # And the no-catalogue premise, on this copy without the line.
    sed -i '/^[ \t]*model_catalog_json[ \t]*=/d' "$HOME/.codex/config.toml"
    own=$(row); echo "live-check: codex-models: without the catalogue: $own"
  else
    echo "live-check: codex-models: premise: no catalogue named: the list is codex's own"
    own=$first
  fi
  case "$own" in *"models (suggestions,"*) ;; *) echo "live-check: codex-models: FAIL (no suggestions list)"; rc=1 ;; esac
  provider=$(sed -n 's/^model_provider *= *"\(.*\)"/\1/p' "$HOME/.codex/config.toml")
  echo "live-check: codex-models: staged provider: ${provider:-openai}"
  # The switch, in this container's COPY only: the other built-in catalogue (bedrock-runtime).
  cp "$HOME/.codex/config.toml" "$HOME/.codex/config.toml.own"
  sed -i 's/^model_provider *=.*/model_provider = "amazon-bedrock-runtime"/; s/^model *=.*/model = "global.openai.gpt-6.1-sol"/' "$HOME/.codex/config.toml"
  switched=$(row); echo "live-check: codex-models: after switch to amazon-bedrock-runtime: $switched"
  case "$switched" in *global.openai.*) ;; *) echo "live-check: codex-models: FAIL (the list did not follow the switch)"; rc=1 ;; esac
  cp "$HOME/.codex/config.toml.own" "$HOME/.codex/config.toml"
  back=$(row); echo "live-check: codex-models: switched back: $back"
  [ "$back" = "$own" ] || { echo "live-check: codex-models: FAIL (switching back is not the same list)"; rc=1; }
  cp "$HOME/.codex/config.toml.staged" "$HOME/.codex/config.toml"
  [ "$(row)" = "$first" ] || { echo "live-check: codex-models: FAIL (the staged copy restored is not the first list)"; rc=1; }
  # A listed id other than the default saves, and the agent answers on it.
  default=$(printf '%s\n' "$first" | sed -n 's/.* · default: //p')
  pick=$(printf '%s\n' "$first" | sed -n 's/.*models ([^)]*): \(.*\) · default:.*/\1/p' | tr ',' '\n' | tr -d ' ' | grep -vxF "$default" | head -1)
  echo "live-check: codex-models: picked the first listed id that is not the default ($default): $pick"
  tmm registry save --name lcodex --backend codex --model "$pick" --system "Live check agent. Answer in one short line." >/dev/null
  tmm spawn lcodex --project live >/dev/null
  sleep 20
  tmm send --project live "@lcodex reply with the single word ready" >/dev/null
  if timeout 180 bash -c "until tmm log --project live --limit 20 | grep -q '] lcodex: ready'; do sleep 2; done"; then
    echo "live-check: codex-models: agent on $pick answered ready"
  else
    echo "live-check: codex-models: FAIL (no answer in 180 s)"; rc=1
  fi
  screen_at lcodex && f=$(grep -E 'Context [0-9]+% (used|left)' <<<"$SCREEN" | tail -1 || true) || f="($SCREEN_AT)"
  echo "live-check: codex-models: lcodex footer: $f"
  tmm agent list --project live
  exit $rc
fi

if [ "$check" = codex-provider ]; then
  [ -f "$HOME/.codex/config.toml" ] || { echo "live-check: codex-provider: skipped: ~/.codex/config.toml not staged"; exit 2; }
  rc=0
  cfg_file="$HOME/.codex/config.toml"
  provider=$(sed -n 's/^model_provider *= *"\(.*\)"/\1/p' "$cfg_file")
  echo "live-check: codex-provider: staged provider: ${provider:-openai}"
  ask() { # $1 word: one turn that must answer it
    tmm send --project live "@lcodex reply with the single word $1" >/dev/null
    timeout 180 bash -c "until tmm log --project live --limit 30 | grep -q '] lcodex: $1'; do sleep 2; done"
  }
  tmm registry save --name lcodex --backend codex --system "Live check agent. Answer in one short line." >/dev/null
  tmm spawn lcodex --project live >/dev/null
  sleep 20
  if ask alpha; then echo "live-check: codex-provider: turn 1 on $provider answered alpha"; else echo "live-check: codex-provider: FAIL (no first answer)"; exit 1; fi
  # Same provider: the restart resumes, as before.
  tmm agent restart lcodex --project live >/dev/null
  sleep 20
  echo "live-check: codex-provider: same-provider restart line: $(tmm log --project live --limit 40 | grep '\[tmm\] restarted lcodex' | tail -1)"
  # The switch, in this container's COPY only: a second provider id for the same endpoint.
  awk -v p="$provider" '
    $0 ~ "^\\[model_providers\\."p"\\]" {copy=1}
    copy && /^\[/ && $0 !~ "^\\[model_providers\\."p"\\]" {copy=0}
    {print} copy {buf=buf $0 "\n"}
    END {sub("\\[model_providers\\."p"\\]", "[model_providers."p"2]", buf); printf "\n%s", buf}
  ' "$cfg_file" > "$cfg_file.new"
  sed -i "s/^model_provider *=.*/model_provider = \"${provider}2\"/" "$cfg_file.new"
  mv "$cfg_file.new" "$cfg_file"
  echo "live-check: codex-provider: switched to ${provider}2 (sections: $(grep -c '^\[model_providers\.' "$cfg_file"))"
  tmm agent restart lcodex --project live >/dev/null
  sleep 25
  rh=0; room_has "$tmm_secs" 40 '\[tmm\] restarted lcodex' || rh=$?; re=$TMM_END; line=""; [ $rh != 0 ] || line=${MATCH##*$'\n'}
  case $rh in 0|1) echo "live-check: codex-provider: cross-provider restart line: $line"; case "$line" in *"fresh conversation: its chat was started on $provider and codex is now on ${provider}2"*) ;; *) echo "live-check: codex-provider: FAIL (the room did not say why)"; rc=1 ;; esac ;; *) echo "live-check: codex-provider: FAIL (the cross-provider restart line not judged: $(room_said "$rh" "$tmm_secs" "$re"))"; rc=1 ;; esac
  # The command printed is the command judged: ONE read, decided on through its status (board #292 B2b).
  if c=$(pane_cmd lcodex); then echo "live-check: codex-provider: pane runs: $c"; case "$c" in bash|zsh|sh|dash) echo "live-check: codex-provider: FAIL (a shell, not codex)"; rc=1 ;; esac
  else echo "live-check: codex-provider: FAIL (its command: $c)"; rc=1; fi
  if ask beta; then echo "live-check: codex-provider: after the switch it answered beta"; else echo "live-check: codex-provider: FAIL (no answer after the switch)"; rc=1; fi
  if screen_at lcodex -S -200; then if grep -q 'thread/resume failed' <<<"$SCREEN"; then echo "live-check: codex-provider: FAIL (codex printed thread/resume failed)"; rc=1; fi
  else echo "live-check: codex-provider: FAIL (thread/resume failed not checked: $SCREEN_AT)"; rc=1; fi
  # Review R2, MEASURED and reported, never pass/fail: does a trusted project config's
  # model_provider outrank the home's? The chat now runs on ${provider}2. The project names
  # ${provider}; our rule then predicts nothing (unknown), so the restart resumes as before.
  # If codex honours the project layer it refuses that resume, a provider mismatch.
  mkdir -p /work/live/.codex
  printf 'model_provider = "%s"\n' "$provider" > /work/live/.codex/config.toml
  printf '\n[projects."/work/live"]\ntrust_level = "trusted"\n' >> "$cfg_file"
  tmm agent restart lcodex --project live >/dev/null
  sleep 25
  echo "live-check: codex-provider: project-layer restart line: $(tmm log --project live --limit 40 | grep '\[tmm\] restarted lcodex' | tail -1)"
  # ONE capture feeds the verdict and the text it quotes (ruling 292-5 (4)); three outcomes (ruling 292-6 (4)).
  if ! screen_at lcodex -S -200; then
    echo "live-check: codex-provider: MEASURED project layer: not measured: $SCREEN_AT"
  elif grep -q 'thread/resume failed' <<<"$SCREEN"; then
    echo "live-check: codex-provider: MEASURED project layer: honoured (codex refused the resume: $(grep -m1 'thread/resume failed' <<<"$SCREEN"))"
  else
    echo "live-check: codex-provider: MEASURED project layer: not honoured for the provider (resumed; pane runs $(pane_cmd lcodex))"
  fi
  # Round 3 (orchestrator, #74 note 27): the home goes back to ${provider}, so home and project
  # AGREE on ${provider} while the chat runs on ${provider}2. Whichever layer wins, codex would
  # refuse that chat, so the restart must start fresh, say why, and answer.
  sed -i "s/^model_provider *=.*/model_provider = \"${provider}\"/" "$cfg_file"
  tmm agent restart lcodex --project live >/dev/null
  sleep 25
  rh=0; room_has "$tmm_secs" 40 '\[tmm\] restarted lcodex' || rh=$?; re=$TMM_END; line=""; [ $rh != 0 ] || line=${MATCH##*$'\n'}
  case $rh in 0|1) echo "live-check: codex-provider: agreeing project and home restart line: $line"; case "$line" in *"fresh conversation: its chat was started on ${provider}2 and codex is now on ${provider}"*) ;; *) echo "live-check: codex-provider: FAIL (agreeing layers: no fresh start with its reason)"; rc=1 ;; esac ;; *) echo "live-check: codex-provider: FAIL (the agreeing project and home restart line not judged: $(room_said "$rh" "$tmm_secs" "$re"))"; rc=1 ;; esac
  if c=$(pane_cmd lcodex); then case "$c" in bash|zsh|sh|dash) echo "live-check: codex-provider: FAIL (agreeing layers: a shell, not codex)"; rc=1 ;; esac
  else echo "live-check: codex-provider: FAIL (agreeing layers: its command: $c)"; rc=1; fi
  if ask gamma; then echo "live-check: codex-provider: agreeing layers: it answered gamma"; else echo "live-check: codex-provider: FAIL (agreeing layers: no answer)"; rc=1; fi
  tmm agent list --project live
  exit $rc
fi

if [ "$check" = page ]; then
  # Board #111 AC8: can each installed real CLI run `tmm dashboard publish` from its own working
  # directory, inside whatever sandbox its managed launch runs it in? Each agent is asked to make a
  # page folder there with its own shell tool and publish it; the store must then name THAT agent
  # and hold its marker. kiro and kimi are not in this image (said, not omitted); dsh's tool calls
  # need a model here (its stand-in is scripted for #87's commands only).
  [ -f "$HOME/.codex/config.toml" ] || { echo "live-check: page: skipped: ~/.codex/config.toml not staged"; exit 2; }
  pi_user
  omp_user
  rc=0
  ok() { echo "live-check: page: $1"; }; bad() { echo "live-check: page: FAIL ($1)"; rc=1; }
  for b in codex claude pi omp; do
    w=pg$b; extra=""; [ $b = pi ] && extra="--model ust/claude-haiku-5-5 --effort low"
    tmm registry save --name "$w" --backend "$b" $extra --system "Live check agent. Do exactly what you are asked." >/dev/null
    tmm spawn "$w" --project live >/dev/null
    state_wait "$w" idle 120 1 || ok "$b after its spawn: $(state_said idle)"
    tmm send --project live "@$w Run exactly these shell commands in your working directory, then reply with the single word done: pwd; mkdir -p page-$b && printf '<h1>PAGE-$b-111</h1>' > page-$b/index.html && tmm dashboard publish page-$b" >/dev/null
    end=$((SECONDS + 240)); until python3 - "$w" "$b" <<'PY' 2>/dev/null || [ $SECONDS -ge $end ]; do sleep 2; done
import json, sys, pathlib
w, b = sys.argv[1], sys.argv[2]
d = pathlib.Path('/work/live/.tmm/dashboard')
m = json.loads((d / 'page.json').read_text())
cur = next(r for r in m['revisions'] if r['rev'] == m['current'])
sys.exit(0 if cur['by'] == w and f'PAGE-{b}-111' in (d / str(cur['rev']) / 'index.html').read_text() else 1)
PY
    if python3 - "$w" "$b" <<'PY'
import json, sys, pathlib
w, b = sys.argv[1], sys.argv[2]
d = pathlib.Path('/work/live/.tmm/dashboard')
m = json.loads((d / 'page.json').read_text())
cur = next(r for r in m['revisions'] if r['rev'] == m['current'])
sys.exit(0 if cur['by'] == w and f'PAGE-{b}-111' in (d / str(cur['rev']) / 'index.html').read_text() else 1)
PY
    then ok "$b: published from its working directory (revision by $w holds PAGE-$b-111)"
    else bad "$b: no revision by $w"; fi
    pane_note "$w" "$b" "after its answer"
    screen_fact "the agent's pane" "$w" -S -60
    tmm agent remove "$w" --project live >/dev/null || true
  done
  [ $rc = 0 ] && echo "live-check: page: PASS"
  exit $rc
fi

if [ "$check" = write-guard ]; then
  # Board #117: every ordinary write runs under the native guard of one observation (if-shell -F
  # on the server, the pane and its process). Each installed real CLI is sent a long line and a
  # three-line line; each must arrive once and whole: its row settled by the CLI's own prompt hook
  # (the server matches the WHOLE line), one prompt row naming its marker, no unconfirmed report.
  [ -f "$HOME/.codex/config.toml" ] || { echo "live-check: write-guard: skipped: ~/.codex/config.toml not staged"; exit 2; }
  pi_user
  rc=0
  ok() { echo "live-check: write-guard: $1"; }; bad() { echo "live-check: write-guard: FAIL ($1)"; rc=1; }
  until_ok() { local t=$1 what=$2; shift 2; local end=$((SECONDS + t)); until "$@"; do [ $SECONDS -ge $end ] && { bad "timed out after ${t} s: $what${said:+: $($said)}"; return 1; }; sleep 0.5; done; }
  pending() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT count(*) AS n FROM deliveries WHERE win = ?").get(process.argv[2]).n)' "$cfg/state.db" "$1"; }
  prompts() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT count(*) AS n FROM activity WHERE win = ? AND kind = ? AND instr(text, ?) > 0").get(process.argv[2],"prompt",process.argv[3]).n)' "$cfg/state.db" "$1" "$2"; }
  # Ready to be typed into: idle, its start released (no start mark: the backend's own ready
  # edge where it has one), and its screen settled (two reads 1 s apart are the same).
  # A typed slash command's arrival (AC4: once and whole): its echo, a line that is the command
  # alone after an optional prompt glyph, EXACTLY once; and an answer line the echo cannot be:
  # a dollar amount. Pinned below by validator-2's two bad transcripts, which must fail.
  slash_counts() { printf '%s\n' "$2" | awk -v c="$1" '{ t=$0; sub(/^[[:space:]]*(>|❯|›)?[[:space:]]*/, "", t); sub(/[[:space:]]+$/, "", t); if (t == c) e++; if ($0 ~ /\$[0-9]+\.[0-9]+/) a++ } END { printf "echo=%d answer=%d", e+0, a+0 }'; }
  slash_once() { case "$(slash_counts "$1" "$2")" in "echo=1 answer="[1-9]*) true ;; *) false ;; esac; }
  slash_answered() { screen_at "$2" -S -300 && slash_counts "$1" "$SCREEN" | grep -q 'answer=[1-9]'; }
  good=$(printf '❯ /cost\n  Usage by model:\n  write ($0.1053)\n'); dup=$(printf '> /cost\n> /cost\n  write ($0.1053)\n'); bare=$(printf '> /cost\n  Esc to cancel\n')
  if slash_once /cost "$good" && ! slash_once /cost "$dup" && ! slash_once /cost "$bare"; then ok "the slash predicate passes one answered echo and fails a duplicate and an echo with no answer"; else bad "the slash predicate's own controls"; fi
  # Pacing only (omp's turn may not end in this rig): waits, never fails, says the state.
  pace() { state_wait "$1" idle 120 0.5 || true; ok "${1#g} before the next line: $(state_said idle)"; }
  long=$(for i in $(seq 1 160); do printf 'w%03d ' "$i"; done)
  for b in codex claude pi omp dsh; do
    w=g$b; extra=""; [ $b = pi ] && extra="--model ust/claude-haiku-5-5 --effort low"
    tmm registry save --name "$w" --backend "$b" $extra --system "Live check agent. Answer in one short line." >/dev/null
    tmm spawn "$w" --project live >/dev/null
    said=ready_said until_ok 120 "$b ready" agent_ready "$w" || true
    tmm send --project live "@$w LONG-$b-117 reply with the single word long. $long" >/dev/null
    until_ok 120 "$w's long line settled" bash -c "[ \"\$(node --no-warnings -e 'const {DatabaseSync}=require(\"node:sqlite\");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare(\"SELECT count(*) AS n FROM deliveries WHERE win = ?\").get(process.argv[2]).n)' $cfg/state.db $w)\" = 0 ]" || true
    pace "$w"
    printf -v multi '@%s MULTI-%s-117 first of three\nsecond of three\nreply with the single word multi' "$w" "$b"
    tmm send --project live "$multi" >/dev/null
    until_ok 120 "$w's multi-line settled" bash -c "[ \"\$(node --no-warnings -e 'const {DatabaseSync}=require(\"node:sqlite\");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare(\"SELECT count(*) AS n FROM deliveries WHERE win = ?\").get(process.argv[2]).n)' $cfg/state.db $w)\" = 0 ]" || true
    pace "$w"
    a=$(prompts "$w" "LONG-$b-117"); m=$(prompts "$w" "MULTI-$b-117")
    if [ "$a" = 1 ] && [ "$m" = 1 ] && [ "$(pending "$w")" = 0 ]; then ok "$b: the long line and the three-line line each arrived once, settled"; else bad "$b: prompts long=$a multi=$m, $(pending "$w") rows pending"; fi
    rh=0; room_has "$tmm_secs" 80 "\[tmm\] unconfirmed $w" || rh=$?; re=$TMM_END; case $rh in 0) bad "$b: unconfirmed" ;; 1) ;; *) bad "$b: unconfirmed reports not judged: $(room_said "$rh" "$tmm_secs" "$re")" ;; esac
    rh=0; room_has "$tmm_secs" 80 "undelivered" || rh=$?; re=$TMM_END; case $rh in 0) bad "$b: undelivered: $(tail -n 2 <<<"$MATCH")" ;; 1) ;; *) bad "$b: undelivered reports not judged: $(room_said "$rh" "$tmm_secs" "$re")" ;; esac
    pane_note "$w" "$b" "after its two lines"
    if [ $b = claude ]; then
      # A native slash command, typed verbatim through the same guarded write (hub_command):
      # its echo is on the pane EXACTLY once, and claude's answer is there, recognised by a
      # line the echo cannot match (a dollar amount of the cost breakdown).
      tmm send --project live "@$w /cost" >/dev/null
      said=screen_word until_ok 60 "claude's /cost answer" slash_answered "/cost" "$w" || true
      # gpane's own word for a pane it did not identify (board #292), read from this one lookup.
      if p=$(gpane "$w"); then gr=0; else gr=$?; fi
      if [ "$gr" != 0 ]; then bad "claude: /cost: $(pane_said "$gr")"
      elif ! shown=$(tmux capture-pane -p -S -300 -t "$p"); then bad "claude: /cost: its screen could not be read"
      else
        text_fact "claude's screen after /cost" "$shown"
        if slash_once "/cost" "$shown"; then ok "claude: /cost reached the CLI once and was answered"; else bad "claude: /cost: $(slash_counts "/cost" "$shown")"; fi
      fi
    fi
    tmm agent remove "$w" --project live >/dev/null || true
  done
  # A STEER line through the guard (codex, the installed backend that offers steer): typed into
  # the RUNNING turn, recorded as a steered event with no pending row, and taken by codex once
  # (its prompt hook fires inside the turn, codex.rs SWITCHES_INPUT_MODE).
  w=gsteer
  tmm registry save --name "$w" --backend codex --input-mode steer --system "Follow the requested shell command exactly; answer in one short line." >/dev/null
  tmm spawn "$w" --project live >/dev/null
  said=ready_said until_ok 120 "$w ready" agent_ready "$w" || true
  tmm send --project live "@$w Run the shell command: sleep 25. Then reply with the single word slept" >/dev/null
  said="state_said running" until_ok 60 "$w working" state_is "$w" running || true
  tmm send --project live "@$w STEER-codex-117 also say the word steered. $long" >/dev/null
  steered() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT count(*) AS n FROM activity WHERE win = ? AND kind = ? AND instr(text, ?) > 0").get(process.argv[2],"steered",process.argv[3]).n)' "$cfg/state.db" "$1" "$2"; }
  until_ok 60 "$w's steered event" bash -c "[ \"\$(node --no-warnings -e 'const {DatabaseSync}=require(\"node:sqlite\");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare(\"SELECT count(*) AS n FROM activity WHERE win = ? AND kind = ? AND instr(text, ?) > 0\").get(process.argv[2],\"steered\",\"STEER-codex-117\").n)' $cfg/state.db $w)\" = 1 ]" || true
  until_ok 180 "$w's prompt hook took the steer line" bash -c "[ \"\$(node --no-warnings -e 'const {DatabaseSync}=require(\"node:sqlite\");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare(\"SELECT count(*) AS n FROM activity WHERE win = ? AND kind = ? AND instr(text, ?) > 0\").get(process.argv[2],\"prompt\",\"STEER-codex-117\").n)' $cfg/state.db $w)\" -ge 1 ]" || true
  pace "$w"
  st=$(steered "$w" "STEER-codex-117"); pr=$(prompts "$w" "STEER-codex-117")
  if [ "$st" = 1 ] && [ "$pr" = 1 ] && [ "$(pending "$w")" = 0 ]; then ok "codex steer: the line steered into the running turn once (steered 1, prompt 1, nothing pending)"; else bad "codex steer: steered=$st prompt=$pr pending=$(pending "$w")"; fi
  rh=0; room_has "$tmm_secs" 80 "\[tmm\] unconfirmed $w" || rh=$?; re=$TMM_END; case $rh in 0) bad "codex steer: unconfirmed" ;; 1) ;; *) bad "codex steer: unconfirmed reports not judged: $(room_said "$rh" "$tmm_secs" "$re")" ;; esac
  screen_fact "the agent's screen" "$w"
  [ $rc = 0 ] && echo "live-check: write-guard: PASS"
  exit $rc
fi

if [ "$check" = ctx-echo ]; then
  # Board #258 (ruling 258-2 (3)): what each installed real CLI's prompt hook gives back for a typed
  # line holding the context field '[tmm chat <stamp> ctx 47%]', BEFORE the product types one. The
  # field rides in the body of an ordinary delivery, once mid-line and once at the start of the
  # line after a newline (where a combined prompt puts a stamp). A control line without the field
  # proves the hook was reached; without it the backend is 'not measured'. The report is closed: the
  # typed lines and the hook's text for THEM (found by their marker), JSON-quoted, and per backend its
  # version and ONE word of a closed set (measured-unchanged, measured-changed, not-measured:did-not-start,
  # not-measured:no-credential, not-measured:no-echo, not-measured:the-room-could-not-be-read); no byte of a pane is printed (ruling 258-3 (P2)).
  [ -f "$HOME/.codex/config.toml" ] || { echo "live-check: ctx-echo: skipped: ~/.codex/config.toml not staged"; exit 2; }
  pi_user
  rc=0
  ok() { echo "live-check: ctx-echo: $1"; }; bad() { echo "live-check: ctx-echo: FAIL ($1)"; rc=1; }
  until_ok() { local t=$1 what=$2; shift 2; local end=$((SECONDS + t)); until "$@"; do [ $SECONDS -ge $end ] && { ok "timed out after ${t} s: $what${said:+: $($said)}"; return 1; }; sleep 0.5; done; }
  pending() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT count(*) AS n FROM deliveries WHERE win = ?").get(process.argv[2]).n)' "$cfg/state.db" "$1"; }
  settled() { [ "$(pending "$1")" = 0 ]; }
  pace() { state_wait "$1" idle 120 0.5 || ok "${1#x} before the next line: $(state_said idle)"; }
  # The hook's prompt rows for window $1 holding marker $2, each JSON-quoted on its own line. A prompt
  # row whose line has ask_at 0 is stored as the hook gave it (telemetry::stored_prompt), cut at 1024.
  echoes() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});for (const r of d.prepare("SELECT text FROM activity WHERE win = ? AND kind = ? AND instr(text, ?) > 0 ORDER BY id").all(process.argv[2],"prompt",process.argv[3])) console.log(JSON.stringify(r.text))' "$cfg/state.db" "$1" "$2"; }
  # Why a window took no line, as ONE word of a closed set the check chooses (ruling 258-3 (P2)): the pane's text
  # on stdin is classified and never printed. 'no-credential' only for a CLI's own words about a missing key or
  # variable; 'no-echo' for any other pane. Pinned by scripts/live-docker.test.ts with inert text. The word is
  # given by screen_class (agent-idle.sh, #291): when the pane is not read, it is gpane's word for a pane it did not
  # identify (pane_said, board #292) or 'its screen could not be read' instead.
  pane_class() { if grep -qiE 'api key|apikeyhelper|missing environment variable|not set in the login'; then echo no-credential; else echo no-echo; fi; }
  case "$(printf 'Error: No API key found for ust. CTX-SELFTEST-PANE\n' | pane_class)/$(printf 'the model said CTX-SELFTEST-PANE\n' | pane_class)" in
    no-credential/no-echo) ok "self-test: a pane is reported as a word of the closed set, never its text" ;;
    *) bad "the pane classes' self-test"; exit 1 ;;
  esac
  verdict_line() { ok "$1 ($($1 --version 2>&1 | head -1)): $2"; }
  stamp=$(date '+%Y-%m-%d %H:%M')
  for b in codex claude pi omp dsh; do
    w=x$b; extra=""; [ $b = pi ] && extra="--model ust/claude-haiku-5-5 --effort low"
    tmm registry save --name "$w" --backend "$b" $extra --system "Live check agent. Answer in one short line." >/dev/null
    if ! tmm spawn "$w" --project live >/dev/null 2>&1; then verdict_line "$b" not-measured:did-not-start; continue; fi
    said=ready_said until_ok 120 "$b ready" agent_ready "$w" || true
    ctl="CTX-CTRL-258-$b reply with the single word ok"
    tmm send --project live "@$w $ctl" >/dev/null
    if ! until_ok 120 "$w's control line settled" settled "$w"; then
      verdict_line "$b" "not-measured:$(screen_class "$w")"
      tmm agent remove "$w" --project live >/dev/null || true; continue
    fi
    pace "$w"
    seg1="[tmm chat $stamp ctx 47%] human: CTX-ECHO-258-$b-mid"
    body1="@$w $seg1 reply with the single word ok"
    seg2="[tmm chat $stamp ctx 47%] human: CTX-ECHO-258-$b-start reply with the single word ok"
    printf -v body2 '@%s CTX-ECHO-258-%s-two first line\n%s' "$w" "$b" "$seg2"
    verdict=yes
    for n in 1 2; do
      body=body$n; seg=seg$n; marker="CTX-ECHO-258-$b-$([ $n = 1 ] && echo mid || echo two)"
      tmm send --project live "${!body}" >/dev/null
      until_ok 120 "$w's field line $n settled" settled "$w" || verdict=changed
      pace "$w"
      ok "$b typed $n: $(node -e 'console.log(JSON.stringify(process.argv[1]))' "${!body}")"
      got=$(echoes "$w" "$marker")
      if [ -z "$got" ]; then ok "$b hook $n: (no prompt row holds $marker)"; verdict=changed; continue; fi
      printf '%s\n' "$got" | while IFS= read -r e; do ok "$b hook $n: $e"; done
      picker=plain; case $b in codex|omp|pi) picker=picker ;; esac
      ok "$b hook $n: the product's own field at the prompt's start: $(lead_field "$(printf '%s\n' "$got" | head -1)")"
      exact "$(printf '%s\n' "$got" | head -1)" "${!body}" "${!seg}" "$picker" || { ok "$b $n: the hook's text is NOT the typed line byte for byte"; verdict=changed; }
    done
    rh=0; room_has "$tmm_secs" 80 "\[tmm\] unconfirmed $w" || rh=$?; re=$TMM_END; case $rh in 0) ok "$b: an unconfirmed report"; [[ $verdict == unread:* ]] || verdict=changed ;; 1) ;; *) ok "$b: unconfirmed reports not judged: $(room_said "$rh" "$tmm_secs" "$re")"; [[ $verdict == unread:* ]] || verdict=unread:the-room-could-not-be-read ;; esac
    case $verdict in yes) verdict_line "$b" measured-unchanged ;; unread:*) verdict_line "$b" "not-measured:${verdict#unread:}" ;; *) verdict_line "$b" measured-changed ;; esac
    pane_note "$w" "$b" "after its field lines"
    [ $verdict = yes ] || rc=1
    tmm agent remove "$w" --project live >/dev/null || true
  done
  ok "not run here (listed): kiro (its real CLI needs the owner's key, not used), kimi and grok (not installed)"
  [ $rc = 0 ] && echo "live-check: ctx-echo: PASS"
  exit $rc
fi

if [ "$check" = codex-start ]; then
  # Board #113: a fresh codex left the first delivered line whole in its composer, unsubmitted:
  # its placeholder paints before its session is configured, and a queue-mode Enter typed then is
  # dropped. Each round spawns one fresh codex and sends one line at a moment of its start. Every
  # frame of the pane is recorded from the spawn, so a failing round shows what codex painted
  # when the line was typed. Every wait polls with a deadline.
  [ -f "$HOME/.codex/config.toml" ] || { echo "live-check: codex-start: skipped: ~/.codex/config.toml not staged"; exit 2; }
  rc=0; rounds=${CODEX_START_ROUNDS:-8}
  ok() { echo "live-check: codex-start: $1"; }; bad() { echo "live-check: codex-start: FAIL ($1)"; rc=1; }
  until_ok() { local t=$1 what=$2; shift 2; local end=$((SECONDS + t)); until "$@"; do [ $SECONDS -ge $end ] && { bad "timed out after ${t} s: $what${said:+: $($said)}"; return 1; }; sleep 0.1; done; }
  # has_pane, footer and placeholder: each poll says its read in SCREEN_AT on every path (board #292).
  has_pane() { local r=0; gpane "$1" >/dev/null || r=$?; if [ "$r" = 0 ]; then SCREEN_AT="its pane was found"; else SCREEN_AT=$(screen_said "$r"); fi; return "$r"; }
  footer() { screen_at "$1" && grep -qE 'Context [0-9]+% (used|left)' <<<"$SCREEN"; }
  pending() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT count(*) AS n FROM deliveries WHERE win = ?").get(process.argv[2]).n)' "$cfg/state.db" "$1"; }
  settled() { [ "$(pending "$1")" = 0 ]; }
  answered() { tmm log --project live --limit 80 | grep -q "] $1: .*$2"; }
  # The user prompts codex itself recorded (its rollout's user_message events).
  # The prompts the CLI's own hook reported for this window (userPromptSubmit), holding $2.
  prompts() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT count(*) AS n FROM activity WHERE win = ? AND kind = ? AND instr(text, ?) > 0").get(process.argv[2],"prompt",process.argv[3]).n)' "$cfg/state.db" "$1" "$2"; }
  placeholder() { screen_at "$1" && [[ $SCREEN == *"Ask Codex to do anything"* ]] && [[ $SCREEN != *"Context "* ]]; }
  # frames_fact <w>: the recorder's fact (its screens are not printed: ruling 292-13): the distinct screens it read and
  # the polls not read, two COUNTERS the recorder wrote (ruling 292-14), each its own token, or that the record could
  # not be read.
  frames_fact() { local f u; f=$(grep -c '' "/tmp/screens-$1" 2>/dev/null) || [ "$f" = 0 ] || f=""; u=$(grep -c '' "/tmp/unread-$1" 2>/dev/null) || [ "$u" = 0 ] || u=""; if [[ $f =~ ^[0-9]+$ ]] && [[ $u =~ ^[0-9]+$ ]]; then echo "live-check: codex-start: the frames from the spawn: screens recorded $f, polls not read $u, not shown"; else echo "live-check: codex-start: the frames from the spawn: their record could not be read"; fi; }
  # record <w> <t0>: polls the agent's screen until the file /tmp/stop-<w> exists, and COUNTS AT THE RECORDING EDGE
  # (ruling 292-14 with its precision (a)): each event adds ONE CONSTANT LINE to its own counter file, a poll read that
  # gave a new screen to /tmp/screens-<w>, a poll not read to /tmp/unread-<w>; the figure is the file's line count.
  # Nothing a pane or a read can write is counted, and no screen is written anywhere (nothing read the frames' text).
  # THE FIRST READ IS A READ (ruling 292-15 (1)): an explicit 'a screen has been seen' state; the first poll that was
  # read is a recorded screen whatever it holds, an empty one included; afterwards a read counts when it differs.
  record() { local w=$1 last="" seen=0 f; : > "/tmp/screens-$w"; : > "/tmp/unread-$w"; until [ -f "/tmp/stop-$w" ]; do
      if screen_at "$w"; then f=$SCREEN; if [ "$seen" = 0 ] || [ "$f" != "$last" ]; then echo screen >> "/tmp/screens-$w"; last=$f; seen=1; fi; else echo unread >> "/tmp/unread-$w"; fi
      sleep 0.05; done; }
  for i in $(seq 1 "$rounds"); do
    w=cs$i; mode=queue; [ $((i % 4)) = 0 ] && mode=steer
    # The plan, one round each: when the line is sent, and how long it is. The long line is the
    # validator's #106 bootstrap (262 characters, codex wraps it to four rows).
    plan=${CODEX_START_PLAN:-placeholder:long:load launch:long:load placeholder:short:load placeholder:long:load footer:long:load placeholder:short:load idle:short placeholder:long}
    step=$(echo $plan | cut -d' ' -f$(( (i - 1) % $(echo $plan | wc -w) + 1 )))
    when=$(echo "$step" | cut -d: -f1); size=$(echo "$step" | cut -d: -f2); load=$(echo "$step" | cut -d: -f3)
    # load: busy loops on every core while codex starts (the validator's rig ran its Rust gates
    # beside it), stopped once the round is judged.
    burners=""; if [ "$load" = load ]; then for _ in $(seq 1 $(( $(nproc) * 2 ))); do (while :; do :; done) & burners="$burners $!"; done; fi
    tmm registry save --name "$w" --backend codex --input-mode "$mode" --system "Follow the requested shell command exactly; answer in one short line." >/dev/null
    t0=$(date +%s%3N); record "$w" "$t0" & rec=$!
    tmm spawn "$w" --project live >/dev/null & sp=$!
    case $when in
      launch) said=screen_word until_ok 30 "$w's pane" has_pane "$w" || true ;;
      footer) said=screen_word until_ok 120 "$w's footer" footer "$w" || true ;;
      idle) said=screen_word until_ok 120 "$w's footer" footer "$w" || true; sleep 10 ;;
      # The placeholder painted before the footer, the validator's #106 poll (/Ask Codex/).
      placeholder) said=screen_word until_ok 60 "$w's placeholder" placeholder "$w" || true ;;
    esac
    if [ $size = long ]; then line="Execute this shell command: touch /work/live/start$i; while ! test -f /work/live/start$i; do sleep 1; done; echo gate-open. Then reply with the single word start$i. When you subsequently receive an answer to an ask, reply BUSY-B only."
    else line="Run the shell command: echo start$i. Then reply with the single word start$i"; fi
    tmm send --project live "@$w $line" >/dev/null
    ok "$w ($mode, $size line, sent at $when${load:+, under load}, +$(( $(date +%s%3N) - t0 )) ms): $(pending "$w") row pending"
    wait "$sp" || true; rc0=$rc
    until_ok 60 "$w's line confirmed" settled "$w" || true
    until_ok 120 "$w's answer" answered "$w" "start$i" && ok "$w: answered start$i" || true
    touch "/tmp/stop-$w"; wait "$rec" || true
    [ -z "$burners" ] || kill $burners 2>/dev/null || true
    n=$(prompts "$w" "single word start$i")
    if [ "$n" = 1 ]; then ok "$w: its hook reported the line as one prompt"; else bad "$w: its hook reported the line $n times"; fi
    rh=0; room_has "$tmm_secs" 80 "\[tmm\] unconfirmed $w" || rh=$?; re=$TMM_END; case $rh in 0) bad "$w: unconfirmed" ;; 1) ;; *) bad "$w: unconfirmed reports not judged: $(room_said "$rh" "$tmm_secs" "$re")" ;; esac
    if [ $rc != $rc0 ] || [ $i = 1 ]; then frames_fact "$w"; fi
    tmm agent remove "$w" --project live >/dev/null || true   # the project's cap is 8 agents (spawn::SPAWN_CAP)
  done
  # The busy queue (#257) is unchanged: a line sent while a queue-mode codex works waits for the
  # turn's end and becomes its own prompt, once.
  w=csq; tmm registry save --name "$w" --backend codex --input-mode queue --system "Follow the requested shell command exactly; answer in one short line." >/dev/null
  tmm spawn "$w" --project live >/dev/null
  said=screen_word until_ok 120 "$w's footer" footer "$w" || true
  tmm send --project live "@$w Run the shell command: sleep 20. Then reply with the single word busy-a" >/dev/null
  said="state_said running" until_ok 60 "$w working" state_is "$w" running || true
  tmm send --project live "@$w Reply with the single word busy-b" >/dev/null
  ok "$w: busy-b sent while $w is $(agent_state "$w" || echo "(its state could not be read)"), $(pending "$w") row pending"
  until_ok 180 "$w's busy-a" answered "$w" busy-a && until_ok 120 "$w's busy-b" answered "$w" busy-b && ok "$w: answered busy-a, then busy-b" || true
  until_ok 60 "$w's lines confirmed" settled "$w" || true
  a=$(prompts "$w" "single word busy-a"); b=$(prompts "$w" "single word busy-b")
  if [ "$a" = 1 ] && [ "$b" = 1 ]; then ok "$w: each line reported as one prompt"; else bad "$w: prompts busy-a $a, busy-b $b"; fi
  rh=0; room_has "$tmm_secs" 80 "\[tmm\] unconfirmed $w" || rh=$?; re=$TMM_END; case $rh in 0) bad "$w: unconfirmed" ;; 1) ;; *) bad "$w: unconfirmed reports not judged: $(room_said "$rh" "$tmm_secs" "$re")" ;; esac
  [ $rc = 0 ] && echo "live-check: codex-start: PASS"
  exit $rc
fi

if [ "$check" = codex-picker ]; then
  # Board #66 item 1: codex's own pickers and menus, opened by a person in the pane, and what
  # a delivery does while one is open. The screens are printed whole: the reading is by structure.
  [ -f "$HOME/.codex/config.toml" ] || { echo "live-check: codex-picker: skipped: ~/.codex/config.toml not staged"; exit 2; }
  rc=0
  # The /new picker asks where the new chat runs, so it shows only in a git repository (orchestrator, 11-05 16:56).
  git -C /work/live init -q && git -C /work/live -c user.name=live -c user.email=live@rig commit -q --allow-empty -m init
  tmm registry save --name lcodex --backend codex --system "Live check agent. Answer in one short line." >/dev/null
  tmm spawn lcodex --project live >/dev/null
  sleep 20
  # lcodex's pane by the ONE lookup (gpane, board #292), before the first key; no key is typed without it.
  pane=$(gpane lcodex) || { echo "live-check: codex-picker: FAIL (lcodex: $(pane_said $?))"; exit 1; }
  # shot: ONE capture into the slot (capture_at), printed; the line after it decides from that slot and its word, so
  # the screen shown and the verdict are one read (board #292 B2b).
  shot() { capture_at "$pane" || SCREEN=""; slot_fact "the screen ($1)"; }
  shot "idle composer"
  # The menus a person can open: the slash list, then each menu's bottom furniture (round 1:
  # validator's /experimental footer starts `space toggle`). Escape twice closes any of them.
  tmux send-keys -t "$pane" -l /; sleep 1; shot "the slash list"; tmux send-keys -t "$pane" Escape; sleep 1; tmux send-keys -t "$pane" C-u; sleep 1
  for m in /model /experimental /skills /permissions /approvals /mcp /theme /personality /statusline /resume; do
    tmux send-keys -t "$pane" -l "$m"; sleep 1; tmux send-keys -t "$pane" Enter; sleep 3
    screen_fact "the screen with $m open" lcodex
    tmux send-keys -t "$pane" Escape; sleep 1; tmux send-keys -t "$pane" Escape; sleep 1; tmux send-keys -t "$pane" C-u; sleep 1
  done
  shot "after the survey"
  tmm send --project live "@lcodex reply with the single word ready" >/dev/null
  timeout 180 bash -c "until tmm log --project live --limit 20 | grep -q '] lcodex: ready'; do sleep 2; done" || { echo "live-check: codex-picker: FAIL (no first answer)"; exit 1; }
  sleep 2
  tmux send-keys -t "$pane" -l /new; sleep 1; tmux send-keys -t "$pane" Enter; sleep 3; shot "/new during a conversation"
  [ "$SCREEN_AT" = read ] || { echo "live-check: codex-picker: FAIL (the /new picker: $SCREEN_AT)"; exit 1; }
  grep -q 'enter select' <<<"$SCREEN" || { echo "live-check: codex-picker: FAIL (no /new picker to test against)"; exit 1; }
  # The incident: the stamp's `2026` answered the picker (option 2, a new worktree).
  tmm send --project live "@lcodex reply with the single word picked" >/dev/null; sleep 6
  shot "a delivery sent while the /new picker is open"
  if [ "$SCREEN_AT" != read ]; then echo "live-check: codex-picker: FAIL (the picker's state: $SCREEN_AT)"; rc=1
  elif grep -q 'enter select' <<<"$SCREEN"; then echo "live-check: codex-picker: the picker is still open, nothing typed into it"; else echo "live-check: codex-picker: FAIL (the picker was answered)"; rc=1; fi
  if ls -d /work/live/.tmm/agents/lcodex/codex/worktrees/* >/dev/null 2>&1; then echo "live-check: codex-picker: FAIL (a new worktree was created)"; rc=1; fi
  rh=0; room_has "$tmm_secs" 10 '] lcodex: picked' || rh=$?; re=$TMM_END; case $rh in 0) echo "live-check: codex-picker: FAIL (answered under the picker)"; rc=1 ;; 1) ;; *) echo "live-check: codex-picker: FAIL (whether it answered under the picker not judged: $(room_said "$rh" "$tmm_secs" "$re"))"; rc=1 ;; esac
  # A person closes it (Escape: back, keeping the current chat); the capture tick types the line.
  tmux send-keys -t "$pane" Escape
  if timeout 120 bash -c "until tmm log --project live --limit 10 | grep -q '] lcodex: picked'; do sleep 2; done"; then echo "live-check: codex-picker: after Escape the held line was typed and answered"; else echo "live-check: codex-picker: FAIL (no answer after the picker closed)"; rc=1; fi
  shot "after Escape"
  rh=0; room_has "$tmm_secs" 20 'single word picked' || rh=$?; re=$TMM_END; case $rh in 0|1) [ "$COUNT" = 1 ] || { echo "live-check: codex-picker: FAIL (the line is in the room $COUNT times)"; rc=1; } ;; *) echo "live-check: codex-picker: FAIL (the line in the room not counted: $(room_said "$rh" "$tmm_secs" "$re"))"; rc=1 ;; esac
  # Round 1 (validator's note 10): a menu whose footer leads with `space`, not `enter`.
  sleep 3
  tmux send-keys -t "$pane" -l /experimental; sleep 1; tmux send-keys -t "$pane" Enter; sleep 3; shot "/experimental opened"
  [ "$SCREEN_AT" = read ] || { echo "live-check: codex-picker: FAIL (the /experimental menu: $SCREEN_AT)"; exit 1; }
  grep -q 'esc save/close' <<<"$SCREEN" || { echo "live-check: codex-picker: FAIL (no /experimental menu to test against)"; exit 1; }
  tmm send --project live "@lcodex reply with the single word toggled" >/dev/null; sleep 6
  shot "a delivery sent while /experimental is open"
  if [ "$SCREEN_AT" != read ]; then echo "live-check: codex-picker: FAIL (the /experimental menu's state: $SCREEN_AT)"; rc=1
  elif grep -q 'esc save/close' <<<"$SCREEN"; then echo "live-check: codex-picker: /experimental is still open, nothing typed into it"; else echo "live-check: codex-picker: FAIL (the /experimental menu was answered)"; rc=1; fi
  rh=0; room_has "$tmm_secs" 10 '] lcodex: toggled' || rh=$?; re=$TMM_END; case $rh in 0) echo "live-check: codex-picker: FAIL (answered under /experimental)"; rc=1 ;; 1) ;; *) echo "live-check: codex-picker: FAIL (whether it answered under /experimental not judged: $(room_said "$rh" "$tmm_secs" "$re"))"; rc=1 ;; esac
  tmux send-keys -t "$pane" Escape
  if timeout 120 bash -c "until tmm log --project live --limit 10 | grep -q '] lcodex: toggled'; do sleep 2; done"; then echo "live-check: codex-picker: after Escape on /experimental the held line was typed and answered"; else echo "live-check: codex-picker: FAIL (no answer after /experimental closed)"; rc=1; fi
  rh=0; room_has "$tmm_secs" 20 'single word toggled' || rh=$?; re=$TMM_END; case $rh in 0|1) [ "$COUNT" = 1 ] || { echo "live-check: codex-picker: FAIL (the toggled line is in the room $COUNT times)"; rc=1; } ;; *) echo "live-check: codex-picker: FAIL (the toggled line in the room not counted: $(room_said "$rh" "$tmm_secs" "$re"))"; rc=1 ;; esac
  exit $rc
fi

if [ "$check" = long-echo ]; then
  . /usr/local/lib/teammux-live/long-echo.sh
fi

# Board #285 step B (5): the two checks of step B, each one part of its plan a run (long-echo-b.sh's step_b).
if [ "$check" = long-echo-ends ] || [ "$check" = long-echo-roads ]; then
  . /usr/local/lib/teammux-live/long-echo-lib.sh
  . /usr/local/lib/teammux-live/long-echo-b.sh
  . /usr/local/lib/teammux-live/long-echo-plan.sh
  if [ "$check" = long-echo-ends ]; then step_b ends_plan "claude, pi and dsh: run 1 is codex's and omp's ends (ruling 285-6 (2))"
  else step_b roads_plan "pi: every pi line is pasted by the product, and #279 measured it whole at 16384 and 65536"; fi
fi

if [ "$check" = codex-limit ]; then
  # Board #66: the provider's request-body limit, measured with UNBILLED requests: a body of N
  # bytes naming a model no provider serves is refused 404 model_not_found when the gateway takes
  # it, 413 when the body is over its limit; the limit is bisected to 64 KiB. Nothing is generated.
  # Only those two answers are measurements (round 1, validator's note 11: a 502 had been counted
  # as taken); any other status fails the run.
  [ -n "${UST_API_KEY:-}" ] || { echo "live-check: codex-limit: skipped: UST_API_KEY not set"; exit 2; }
  base=$(sed -n 's/^base_url *= *"\(.*\)"/\1/p' "$HOME/.codex/config.toml" | head -1)
  [ -n "$base" ] || { echo "live-check: codex-limit: skipped: no base_url in the staged codex config"; exit 2; }
  # node is in the image (the CLIs run on it); curl is not.
  status() {
    node -e 'const [n, url] = process.argv.slice(1);
      const body = `{"model":"tmm-limit-probe-no-such-model","input":"${"a".repeat(+n)}"}`;
      fetch(url, { method: "POST", headers: { authorization: `Bearer ${process.env.UST_API_KEY}`, "content-type": "application/json" }, body })
        .then(async (r) => { require("fs").writeFileSync("/tmp/limit-out", (await r.text()).slice(0, 160)); console.log(r.status); }, (e) => { require("fs").writeFileSync("/tmp/limit-out", String(e.cause ?? e)); console.log("000"); });' "$1" "$base/responses"
  }
  # Does codex take `model_auto_compact_token_limit` from a profile FILE, the layer the managed
  # profile is (`<name>.config.toml`, --profile)? A scratch CODEX_HOME holding this container's copy
  # of the user's config and a profile with a limit far below one turn's prompt: codex compacts.
  # The control, the same profile without the key, does not. Two one-word turns each.
  # A turn that did not end with 0: the step, its exit code and its seconds. The words name no cause from the code
  # (ruling 284-1 (6)): 124 is timeout's answer at its limit and also any member's of the pipe; the clock only excludes.
  step_failed() {
    local why="at or past the 240 s limit: the limit can have ended it"
    [ "$4" -ge 240 ] || why="under the 240 s limit: not the limit"
    echo "live-check: codex-limit: FAIL (profile limit $1, $2: exit $3 after $4 s; $why)"
  }
  honoured() {
    local rc=0
    for limit in 2000 none; do
      H=$(mktemp -d); cp "$HOME/.codex/config.toml" "$H/"
      { echo '# live-check profile'; [ "$limit" = none ] || echo "model_auto_compact_token_limit = $limit"; } > "$H/tmm-limit.config.toml"
      # Board #281 (ruling 281-1 (6)): each turn is a step with a FAIL line of its own, never a bare end under set -e.
      # Its status is the substitution's, the second's inside a quoted assignment too (pinned by an inert row).
      t0=$SECONDS; r=0
      out=$(cd "$H" && CODEX_HOME="$H" timeout 240 codex exec --profile tmm-limit --skip-git-repo-check "Reply with the single word ready." 2>&1 | tail -2 | tr '\n' ' ') || r=$?
      if [ $r != 0 ]; then step_failed "$limit" "the first turn" $r $((SECONDS - t0)); rc=1; else
        # codex compares the limit before its NEXT request: a second turn on the same chat.
        t0=$SECONDS
        out="$out / $(cd "$H" && CODEX_HOME="$H" timeout 240 codex exec --profile tmm-limit --skip-git-repo-check resume --last "Reply with the single word again." 2>&1 | tail -2 | tr '\n' ' ')" || r=$?
        [ $r = 0 ] || { step_failed "$limit" "the second turn" $r $((SECONDS - t0)); rc=1; }
      fi
      if [ $r = 0 ]; then
        n=$(cat "$H"/sessions/*/*/*/*.jsonl 2>/dev/null | grep -c '"type":"compacted"' || true)
        echo "live-check: codex-limit: profile limit $limit: compactions $n; codex said: ${out:0:160}"
        case "$limit:$n" in 2000:0) echo "live-check: codex-limit: FAIL (the profile's limit was not taken)"; rc=1 ;; none:[1-9]*) echo "live-check: codex-limit: FAIL (compacted with no limit)"; rc=1 ;; esac
      fi
      # Board #224 (ruling 224-1 (3)): `codex exec` can leave a process of its own writing in the scratch home after
      # it answers (measured: rm -rf failed on its .tmp/plugins-clone-…, "Directory not empty"). The home is removed
      # once no process has its cwd in it or names it in its arguments, waited for with a deadline; the wait prints
      # only the writers' program names.
      # (No grep in the loop: its own argv would name the home. `set -euo pipefail` holds, so it ends with 0.)
      writers() { local p a; for p in /proc/[0-9]*; do
        case "$(readlink "$p/cwd" 2>/dev/null || true)" in "$H"|"$H"/*) basename "$(readlink "$p/exe" 2>/dev/null || echo gone)"; continue ;; esac
        a=$(tr '\0' ' ' < "$p/cmdline" 2>/dev/null || true)
        if [[ $a == *"$H"* ]]; then basename "$(readlink "$p/exe" 2>/dev/null || echo gone)"; fi
      done; return 0; }
      w=$(writers | sort | uniq -c | awk '{printf "%s x%s ", $2, $1}')
      [ -z "$w" ] || echo "live-check: codex-limit: waiting for ${w}to leave the scratch home"
      end=$((SECONDS + 60)); until [ -z "$(writers)" ] || [ $SECONDS -ge $end ]; do sleep 0.5; done
      if [ -n "$(writers)" ]; then echo "live-check: codex-limit: FAIL (still in the scratch home after 60 s: $(writers | sort -u | tr '\n' ' '))"; rc=1
      elif ! rm -rf "$H"; then echo "live-check: codex-limit: FAIL (the scratch home could not be removed)"; rc=1; fi
    done
    exit $rc
  }
  lo=$((1024 * 1024)); hi=$((64 * 1024 * 1024))
  # 404 (taken: the model was looked up) or 413 (refused for size), else the run fails.
  measured() {
    case "$1:$(cat /tmp/limit-out)" in
      404:*model_not_found*) echo taken ;; 413:*) echo over ;;
      *) echo "live-check: codex-limit: FAIL ($2 bytes -> $1, neither the 404 model_not_found nor a 413: $(head -c 160 /tmp/limit-out))" >&2; echo none ;;
    esac
  }
  s=$(status $lo); echo "live-check: codex-limit: $lo bytes -> $s $(head -c 160 /tmp/limit-out)"
  [ "$(measured "$s" $lo)" = taken ] || { echo "live-check: codex-limit: FAIL (1 MiB not taken)"; exit 1; }
  s=$(status $hi); echo "live-check: codex-limit: $hi bytes -> $s $(head -c 160 /tmp/limit-out)"
  case "$(measured "$s" $hi)" in over) ;; taken) echo "live-check: codex-limit: no 413 up to 64 MiB"; honoured ;; *) exit 1 ;; esac
  while [ $((hi - lo)) -gt 65536 ]; do
    mid=$(((lo + hi) / 2)); s=$(status $mid)
    echo "live-check: codex-limit: $mid bytes -> $s"
    case "$(measured "$s" $mid)" in over) hi=$mid ;; taken) lo=$mid ;; *) exit 1 ;; esac
  done
  echo "live-check: codex-limit: accepted at $lo bytes, 413 at $hi bytes"
  honoured
fi

for b in codex claude; do tmm registry save --name "l$b" --backend "$b" --system "Live check agent. Answer in one short line." >/dev/null; done

rc=0
for b in codex claude; do
  # A CLI with no credentials here starts, and its turn is said to be skipped, never passed.
  missing=""
  case $b in
    codex) [ -f "$HOME/.codex/config.toml" ] || missing=" ~/.codex/config.toml" ;;
    claude) [ -f "$HOME/.claude/settings.json" ] || missing=" ~/.claude/settings.json" ;;
  esac
  tmm spawn "l$b" --project live >/dev/null
  if [ -n "$missing" ]; then echo "live-check: $b: started; turn skipped:${missing} not staged"; continue; fi
  sleep 20
  tmm send --project live "@l$b reply with the single word ready" >/dev/null
  if timeout 180 bash -c "until tmm log --project live --limit 20 | grep -q '] l$b: ready'; do sleep 2; done"; then
    echo "live-check: $b: PASS (answered ready)"
  else
    echo "live-check: $b: FAIL (no answer in 180 s)"; rc=1
  fi
done
tmm agent list --project live
exit $rc
