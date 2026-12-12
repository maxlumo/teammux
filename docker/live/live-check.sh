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
#   live-check pi      board #71: a managed pi 1.5.0 agent end to end. The rig writes ~/.pi/agent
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
#                      pasted whatever types_by_paste says); a /command stays a command, and a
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
#                      another; codex shows its ready proof resumed; claude, codex and omp
#                      REFUSE an unknown id (no envelope, the shell). Not run here: kiro and kimi.
#   live-check restore-pi  board #220 acceptance 6: two managed pi agents (at the image's pin, then
#                      at the owner host's pi 1.7.0) lose their tmux server in the same boot; the
#                      person's one action (`tmm project restore --run`) brings them back; each is
#                      shown held, then released BY ITSELF (its SessionStart names its recorded
#                      conversation), and a line typed to it lands in that conversation and is
#                      answered. Prints how long each took.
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
#   live-check kiro-help  board #226: the staged kiro-cli's --version and chat --help, raw, in a run with no key.
set -euo pipefail
# Board #209 (incident #192, P5): this script calls bare `tmux` throughout, so run on a host it would
# act on that host's real server. It runs only inside its image, which carries the marker.
[ -e /etc/teammux-live-rig ] || { echo "live-check: refused: it runs only inside the Docker live rig (no /etc/teammux-live-rig here); run it with pnpm run test:live:docker" >&2; exit 2; }
check="${1:-smoke}"
case "$check" in smoke|codex-models|codex-provider|codex-start|write-guard|ctx-echo|long-echo|pi|pi-tools|asks|pi-paste|pi-start|dsh-tools|omp-tools|omp-resume|restore-evidence|restore-pi|codex-limit|codex-picker|page|kiro-v3|kiro-help) ;; *) echo "live-check: unknown check '$check' (known: smoke, codex-models, codex-provider, codex-start, write-guard, ctx-echo, long-echo, pi, pi-tools, asks, pi-paste, pi-start, dsh-tools, omp-tools, omp-resume, restore-evidence, restore-pi, codex-limit, codex-picker, page, kiro-v3, kiro-help)" >&2; exit 2 ;; esac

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

if [ "$check" = kiro-v3 ]; then
  [ -x /stage/kiro/kiro-cli ] || { echo "live-check: kiro-v3: FAIL: no kiro-cli staged at /stage/kiro/kiro-cli" >&2; exit 2; }
  [ -n "${KIRO_API_KEY:-}" ] || { echo "live-check: kiro-v3: FAIL: KIRO_API_KEY is not set" >&2; exit 2; }
  KIRO_KEY=$KIRO_API_KEY; unset KIRO_API_KEY
  # Ruling 226-11 (B): a key the tripwire cannot count whole (under 12 bytes, or a byte outside printable ASCII) is
  # refused before the run.
  (export LC_ALL=C; [ "${#KIRO_KEY}" -ge 12 ] && [[ $KIRO_KEY != *[^!-~]* ]]) || { echo "live-check: kiro-v3: FAIL: KIRO_API_KEY is shorter than 12 bytes or holds a byte outside printable ASCII" >&2; exit 2; }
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

if [ "$check" = dsh-tools ] || [ "$check" = write-guard ] || [ "$check" = ctx-echo ] || [ "$check" = long-echo ]; then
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
  steps=""; [ "$check" = write-guard ] || [ "$check" = ctx-echo ] || [ "$check" = long-echo ] && steps=none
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

if [ "$check" = pi-tools ]; then
  pi_user
  rc=0
  tmm registry save --name lpt --backend pi --model ust/claude-haiku-5-5 --effort low --system "Live check agent. Do exactly what you are asked." >/dev/null
  tmm spawn lpt --project live >/dev/null
  # Ready = pi's footer (its context meter, `%/<n>k`) painted in the pane; polled with a deadline
  # (process.md section 4, validator #86 note 5), never a guessed sleep.
  pane() { tmux list-panes -a -F '#{pane_id} #{window_name}' | awk '$2=="lpt"{print $1; exit}'; }
  ready() { p=$(pane); [ -n "$p" ] && tmux capture-pane -p -t "$p" | grep -qE '%/[0-9]+k'; }
  for _ in $(seq 1 120); do ready && break; sleep 0.5; done
  ready && echo "live-check: pi-tools: pi is ready (its footer is painted)" || { echo "live-check: pi-tools: FAIL (pi's footer never painted in 60 s)"; exit 1; }
  ext=$(grep -rl --include='*.ts' 'PostToolUse' /work/live/.tmm/agents/lpt 2>/dev/null | head -1)
  grep -q 'hook_event_name: "PostToolUse", tool_name: event?.toolName ?? "tool", tool_input: event?.input' "$ext" \
    && echo "live-check: pi-tools: the home's extension sends tool_input on PostToolUse ($ext)" \
    || { echo "live-check: pi-tools: FAIL (the extension's PostToolUse carries no input: $ext)"; rc=1; }
  tmm send --project live "@lpt Run exactly two bash tool calls, one after the other: first 'echo first-86', then 'echo second-86'. Then reply with the single word done." >/dev/null
  timeout 180 bash -c "until tmm log --project live --limit 40 | grep -q '] lpt: done'; do sleep 2; done" || { echo "live-check: pi-tools: FAIL (no answer)"; rc=1; }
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
  pane() { tmux list-panes -a -F '#{pane_id} #{window_name}' | awk '$2=="lask"{print $1; exit}'; }
  ready() { p=$(pane); [ -n "$p" ] && tmux capture-pane -p -t "$p" | grep -qE '%/[0-9]+k'; }
  for _ in $(seq 1 120); do ready && break; sleep 0.5; done
  ready && echo "live-check: asks: pi is ready" || { echo "live-check: asks: FAIL (pi's footer never painted in 60 s)"; exit 1; }
  tmm send --project live "@lask Run exactly this one shell command and nothing else: tmm ask \"Live check 106: pick one\" --option A=alpha --option B=beta --recommend A
Then reply with the single word asked. Later a chat line from human will answer that ask: when it does, reply with received- followed by the option KEY it names (for example received-A), nothing else." >/dev/null
  timeout 180 bash -c "until tmm log --project live --limit 40 | grep -q '] lask: asked'; do sleep 2; done" || { echo "live-check: asks: FAIL (pi never said asked)"; rc=1; }
  list=$(tmm ask list --project live --output json)
  echo "live-check: asks: tmm ask list: $list"
  seq=$(printf '%s' "$list" | python3 -c 'import json,sys; a=json.load(sys.stdin)["asks"]; print(a[0]["seq"] if a and a[0]["asker"]=="lask" and a[0]["question"]=="Live check 106: pick one" and [o["key"] for o in a[0]["options"]]==["A","B"] and a[0]["recommend"]=="A" else "")')
  [ -n "$seq" ] || { echo "live-check: asks: FAIL (no open ask by lask with its options)"; exit 1; }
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
  typed=$(tmux capture-pane -p -S -200 -t "$(pane)" | grep -c 'B · beta — live-106' || true)
  r2=$(answer "$seq" A)
  echo "live-check: asks: retried answer: $r2"
  printf '%s' "$r2" | python3 -c 'import json,sys; r=json.load(sys.stdin); sys.exit(0 if not r["applied"] and r["ask"]["answer_key"]=="B" and r["refused"].startswith("already answered") else 1)' \
    || { echo "live-check: asks: FAIL (a retry was not refused with the winner)"; rc=1; }
  sleep 5
  typed2=$(tmux capture-pane -p -S -200 -t "$(pane)" | grep -c 'B · beta — live-106' || true)
  [ "$typed" = "$typed2" ] && ! tmux capture-pane -p -S -200 -t "$(pane)" | grep -q 'A · alpha — live-106' \
    && echo "live-check: asks: the retry typed nothing (answer lines in the pane: $typed2)" || { echo "live-check: asks: FAIL (the retry typed something)"; rc=1; }
  echo "live-check: asks: tmm ask list --all:"; tmm ask list --project live --all | sed 's/^/    /'
  if [ $rc = 0 ]; then echo "live-check: asks: PASS"; fi
  exit $rc
fi

if [ "$check" = dsh-tools ]; then
  rc=0
  printf 'a\n' > /work/live/a87.txt; printf 'b\n' > /work/live/b87.txt
  tmm registry save --name ld87 --backend dsh --system "Live check agent." >/dev/null
  tmm spawn ld87 --project live >/dev/null
  pane() { tmux list-panes -a -F '#{pane_id} #{window_name}' | awk '$2=="ld87"{print $1; exit}'; }
  # Ready = the managed shell's own prompt `dsh ›` (its ready marker, #38/#53), polled with a deadline.
  ready() { p=$(pane); [ -n "$p" ] && tmux capture-pane -p -t "$p" | grep -q 'dsh ›'; }
  for _ in $(seq 1 120); do ready && break; sleep 0.5; done
  ready && echo "live-check: dsh-tools: dsh is ready (its prompt is painted)" || { echo "live-check: dsh-tools: FAIL (no dsh prompt in 60 s)"; tmux capture-pane -p -t "$(pane)" | tail -5 | sed 's/^/    /'; exit 1; }
  tmm send --project live "@ld87 run the scripted calls" >/dev/null
  timeout 120 bash -c "until tmm log --project live --limit 40 | grep -q '] ld87: done-87'; do sleep 1; done" || { echo "live-check: dsh-tools: FAIL (no answer)"; rc=1; tmux capture-pane -p -t "$(pane)" | tail -8 | sed 's/^/    /'; }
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
  pane() { tmux list-panes -a -F '#{pane_id} #{window_name}' | awk '$2=="lpi"{print $1; exit}'; }
  foot() { tmux capture-pane -p -t "$(pane)" | grep -E '%/[0-9]+k' | tail -1 | sed 's/  */ /g'; }
  ok "pane runs: $(tmux list-panes -a -F '#{window_name} #{pane_current_command}' | awk '$1=="lpi"{print $2; exit}')"
  ok "footer: $(foot)"
  ask() { tmm send --project live "@lpi $1" >/dev/null; timeout 180 bash -c "until tmm log --project live --limit 40 | grep -q '] lpi: $2'; do sleep 2; done"; }
  ask "reply with the single word ready" ready && ok "turn 1 answered ready (Stop recorded through the telemetry)" || bad "no answer to turn 1"
  tmm agent list --project live | grep lpi || true
  # /model first: switching the model resets the level (measured), so /thinking follows it.
  tmm send --project live "@lpi /model ust/claude-sonnet-5-5" >/dev/null; sleep 6
  tmm send --project live "@lpi /thinking high" >/dev/null; sleep 4
  ok "footer after /model ust/claude-sonnet-5-5, /thinking high: $(foot)"
  case "$(foot)" in *"claude-sonnet-5-5 • high"*) ;; *) bad "the footer does not show the switched model and level" ;; esac
  ask "reply with the single word second" second && ok "turn 2 answered second" || bad "no answer to turn 2"
  tmm agent restart lpi --project live >/dev/null
  sleep 25
  ok "restart line: $(tmm log --project live --limit 40 | grep '\[tmm\] restarted lpi' | tail -1)"
  ok "footer after the restart (the definition's model and effort win): $(foot)"
  ask "what single word did you reply first in this conversation? answer with that word only" ready && ok "after the restart it remembered 'ready' (resumed)" || bad "the restart did not resume the conversation"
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
  until_ok() { local t=$1 what=$2; shift 2; local end=$((SECONDS + t)); until "$@"; do [ $SECONDS -ge $end ] && { bad "timed out after ${t}s: $what"; return 1; }; sleep 0.2; done; }
  pane() { tmux list-panes -a -F '#{pane_id} #{window_name}' | awk -v w="$1" '$2==w{print $1; exit}'; }
  has_pane() { [ -n "$(pane "$1")" ]; }
  users() { { cat /work/live/.tmm/agents/"$1"/sessions/*/*.jsonl 2>/dev/null || true; } | node -e 'let t="";process.stdin.on("data",d=>t+=d).on("end",()=>{for(const l of t.split("\n")){if(!l.trim())continue;let e;try{e=JSON.parse(l)}catch{continue}const m=e.message;if(e.type!=="message"||!m||m.role!=="user")continue;const c=typeof m.content==="string"?m.content:(m.content||[]).filter(x=>x.type==="text").map(x=>x.text).join("");console.log(JSON.stringify(c))}})'; }
  pending() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT count(*) AS n FROM deliveries WHERE win = ?").get(process.argv[2]).n)' "$cfg/state.db" "$1"; }
  settled() { [ "$(pending "$1")" = 0 ]; }
  # A reply row from $1 whose whole body (not the log's first line) holds the word $2.
  answered() { tmm log --project live --limit 80 --output json | node -e 'let t="";process.stdin.on("data",d=>t+=d).on("end",()=>{const j=JSON.parse(t);const rows=Array.isArray(j)?j:(j.messages||[]);process.exit(rows.some(m=>m.from===process.argv[1]&&new RegExp("\\b"+process.argv[2]+"\\b").test(m.body||""))?0:1)})' "$1" "$2"; }
  for i in 1 2 3 4 5 6 7 8 9 10; do
    w=ps$i
    tmm registry save --name "$w" --backend pi --model ust/claude-haiku-5-5 --effort low --system "Live check agent. Answer in one short line." >/dev/null
    tmm spawn "$w" --project live >/dev/null & sp=$!
    until_ok 30 "$w's pane" has_pane "$w" || true
    screen=$(tmux capture-pane -p -t "$(pane "$w")" 2>/dev/null | grep -c '%/[0-9]*k' || true)
    tmm send --project live "@$w reply with the single word start$i" >/dev/null
    wait "$sp"
    ok "$w: sent at launch (footer painted then: $screen), $(pending "$w") row pending"
    until_ok 200 "$w's line confirmed" settled "$w" || true
    until_ok 180 "$w's answer" answered "$w" "start$i" && ok "$w: answered start$i" || true
    u=$(users "$w")
    n=$(printf '%s\n' "$u" | grep -c . || true)
    if [ "$n" = 1 ] && printf '%s\n' "$u" | grep -q "single word start$i\"$"; then ok "$w: one user message, the line alone"; else
      bad "$w: user messages: $u"
      echo "live-check: pi-start: --- $w's screen:"; tmux capture-pane -p -S -60 -t "$(pane "$w")" | grep -v '^\s*$' | tail -25 | sed 's/^/    |/'
      tmm log --project live --limit 40 | grep -E "$w|ready" | sed 's/^/    log|/'
    fi
    if tmux capture-pane -p -S -200 -t "$(pane "$w")" | grep -q 'Startup is still in progress'; then bad "$w: pi refused an Enter during startup"; fi
    tmm log --project live --limit 80 | grep -q "\[tmm\] unconfirmed $w" && bad "$w: unconfirmed" || true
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
  lines=$(tmux capture-pane -p -S - -t "$(pane "$w")" | wc -l); ok "$w: pane history after the restart: $lines lines; [Extensions] on it: $(tmux capture-pane -p -S - -t "$(pane "$w")" | grep -c '^\[Extensions\]' || true)"
  after=$(users "$w")
  n=$(printf '%s\n' "$after" | grep -c "single word restarted\"$" || true)
  [ "$n" = 1 ] && [ "$(printf '%s\n' "$after" | grep -c . || true)" = $((before + 1)) ] && ok "$w: the line arrived once, as its own message" || bad "$w: after the restart: $after"
  tmm log --project live --limit 80 | grep -q "\[tmm\] unconfirmed $w" && bad "$w: unconfirmed" || true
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
  until_ok() { local t=$1 what=$2; shift 2; local end=$((SECONDS + t)); until "$@"; do [ $SECONDS -ge $end ] && { bad "timed out after ${t}s: $what"; return 1; }; sleep 1; done; }
  H=/work/live/.tmm/agents/lpi
  pane() { tmux list-panes -a -F '#{pane_id} #{window_name}' | awk '$2=="lpi"{print $1; exit}'; }
  shot() { echo "live-check: pi-paste: --- screen: $1"; tmux capture-pane -p -t "$(pane)" | grep -v '^\s*$' | tail -12 | sed 's/^/    |/'; }
  foot() { tmux capture-pane -p -t "$(pane)" 2>/dev/null | grep -E '%/[0-9]+k' | tail -1 | sed 's/  */ /g'; }
  state() { tmm agent list --project live | sed -n 's/^[0-9]*: lpi \[pi\] \([a-z]*\).*/\1/p'; }
  is() { [ "$(state)" = "$1" ]; }
  footer_has() { case "$(foot)" in *"$1"*) return 0 ;; *) return 1 ;; esac; }
  # The user messages pi recorded, one JSON string per line, from its own session files.
  users() { { cat "$H"/sessions/*/*.jsonl 2>/dev/null || true; } | node -e 'let t="";process.stdin.setEncoding("utf8").on("data",d=>t+=d).on("end",()=>{for(const l of t.split("\n")){if(!l.trim())continue;let e;try{e=JSON.parse(l)}catch{continue}const m=e.message;if(e.type!=="message"||!m||m.role!=="user")continue;const c=typeof m.content==="string"?m.content:(m.content||[]).filter(x=>x.type==="text").map(x=>x.text).join("");console.log(JSON.stringify(c))}})'; }
  # Delivery rows still waiting for their confirmation (a confirmed row is deleted), read-only.
  pending() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT count(*) AS n FROM deliveries WHERE win = ?").get("lpi").n)' "$cfg/state.db"; }
  settled() { [ "$(pending)" = 0 ]; }
  # The rows themselves: id, typed-at and the line's head, one per row.
  rows() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});for(const r of d.prepare("SELECT id, ts, line FROM deliveries WHERE win = ? ORDER BY id").all("lpi"))console.log(`    row ${r.id} ts=${r.ts} ${String(r.line).slice(0,90)}`)' "$cfg/state.db"; }
  unconfirmed() { tmm log --project live --limit 200 | grep -c '\[tmm\] unconfirmed lpi' || true; }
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
  # check, whole, its stamp exactly `[tmm chat YYYY-MM-DD HH:MM] human: ` (pi gets no context field, #258); and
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
const stamp = /^\[tmm chat \d{4}-\d{2}-\d{2} \d{2}:\d{2}\] human: \uff20lpi /;
const isBoot = (c) => { const s = stamp.exec(c); return !!s && c.slice(s[0].length) === bootText; };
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
  msgs.forEach((c, k) => {
    if (!c.includes("board #81 reply")) {
      if (isBoot(c)) boots++;
      else fails.push(`user message ${k + 1} is neither the bootstrap nor a line of this check`);
      return;
    }
    const parts = c.split("\n\n");
    const got = [];
    parts.forEach((p, j) => {
      const s = stamp.exec(p);
      const name = s ? want.get(p.slice(s[0].length)) : undefined;
      if (name === undefined) fails.push(`user message ${k + 1} part ${j + 1} of ${parts.length} is not a stamped line of this check, whole`);
      else got.push(name);
    });
    seen.push(...got);
    shape.push(got.join(" ") || "none");
  });
  if (boots !== 1) fails.push(`${boots} user messages are the bootstrap, where one is`);
  if (msgs.some((c) => c.includes(".claude/"))) fails.push("a user message carries .claude/");
  if (seen.join(" ") !== marks.join(" ")) fails.push(`the lines arrived as ${seen.join(" ") || "none"}, not once each in room order`);
  return { fails, shape };
}
if (mode === "self-test") {
  const boot = "[tmm chat 2026-12-12 06:29] human: \uff20lpi " + bootText;
  const head = "[tmm chat 2026-12-12 06:30] human: \uff20lpi ";
  const st = (m) => head + tmpl.split("@M@").join(m);
  const join = (...ms) => ms.map(st).join("\n\n");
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
  ];
  const judged = (why, fails) => (why === null ? fails.length === 0 : fails.some((f) => f.startsWith(why)));
  const wrong = cases.filter(([, why, msgs]) => !judged(why, classify(msgs).fails)).map(([name]) => name);
  // The combined form through the reader, its bytes cut inside the U+FF20 of the first line (the control of
  // validator-2, note 16).
  const bytes = Buffer.from([boot, join(a, b), join(c, d, e)].map((m) => JSON.stringify(m)).join("\n") + "\n");
  const cut = bytes.indexOf(Buffer.from("\uff20"), bytes.indexOf("\n")) + 1;
  const pipe = new (require("node:stream").PassThrough)();
  read(pipe, (msgs) => {
    if (classify(msgs).fails.length !== 0) wrong.push("a chunk cut inside a character");
    if (wrong.length) { console.log(`${P}FAIL (self-test: the busy judge is wrong on ${wrong.join(", ")})`); process.exit(1); }
    const names = (pass) => cases.filter(([, why]) => (why === null) === pass).map(([name]) => name);
    console.log(`${P}self-test: the busy judge passes ${[...names(true), "a chunk cut inside a character"].join(", ")}; it fails ${names(false).join(", ")}, each by its own reason`);
    process.exit(0);
  });
  pipe.write(bytes.subarray(0, cut));
  setImmediate(() => pipe.end(bytes.subarray(cut)));
} else if (mode === "bootstrap") read(process.stdin, (msgs) => process.exit(msgs.length === 1 && isBoot(msgs[0]) ? 0 : 1));
else read(process.stdin, (msgs) => {
  const { fails, shape } = classify(msgs);
  for (const f of fails) console.log(`${P}FAIL (${label}: ${f})`);
  console.log(`${P}${label}: ${shape.length} user messages hold the lines: ${shape.join(" | ")}`);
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
  until_ok 120 "pi's footer (ready)" footer_has '%/' && ok "ready: $(foot)"
  # BUSY: a turn whose bash tool runs for 40 s; the five lines go in while it is working.
  tmm send --project live "@lpi $boot" >/dev/null
  # Busy is pi's own paint of the running tool (reviewer, #88 note 6), and the bootstrap is its own
  # user message, before any b-line is sent; `running` is a receipt only.
  tool_shown() { tmux capture-pane -p -t "$(pane)" | grep -qE '^ *\$ sleep 40'; }
  until_ok 120 "pi paints the running sleep 40" tool_shown && ok "busy: pi shows '$ sleep 40' running; lpi is $(state)"
  users | judge bootstrap - "$(line @M@)" "$boot" && ok "busy: the bootstrap is its own user message" || bad "busy: the bootstrap is not alone: $(users)"
  for i in 1 2 3 4 5; do tmm send --project live "@lpi $(line b$i)" >/dev/null; done
  ok "busy: after the five sends lpi is $(state), $(pending) delivery rows pending:"; rows
  is running || bad "busy: the five lines were not sent into a running turn"
  shot "busy, after the five lines"
  until_ok 240 "every busy delivery confirmed" settled && ok "busy: every delivery row confirmed ($(pending) pending)"
  until_ok 240 "the busy turn's end" is idle || true
  ok "busy: reply $(tmm log --project live --limit 40 | grep '] lpi: ' | tail -1 | cut -c1-100)"
  combined busy b1 b2 b3 b4 b5
  [ "$(unconfirmed)" = 0 ] && ok "busy: no unconfirmed report" || bad "busy: $(unconfirmed) unconfirmed reports"
  # IDLE: the same five lines, each to an agent at rest: five turns, five replies, each to its sender.
  for i in 1 2 3 4 5; do
    until_ok 120 "lpi idle before i$i" is idle || true
    tmm send --project live "@lpi $(line i$i)" >/dev/null
    ok "idle: i$i sent, pending:"; rows
    until_ok 180 "a reply naming i$i" bash -c "tmm log --project live --limit 60 | grep -q '] lpi: .*\bi$i\b'" || true
    to=$(reply_to "i$i"); ok "idle: i$i answered, reply to $to, $(pending) rows pending"
    [ "$to" = '["human"]' ] || bad "idle: the reply naming i$i went to $to, not its sender human"
  done
  until_ok 120 "every idle delivery confirmed" settled && ok "idle: every delivery row confirmed ($(pending) pending)"
  apart idle i1 i2 i3 i4 i5
  [ "$(unconfirmed)" = 0 ] && ok "idle: no unconfirmed report" || bad "idle: $(unconfirmed) unconfirmed reports"
  # A /command still reaches pi as a command, and a multi-line delivery keeps its break.
  until_ok 120 "lpi idle before /thinking" is idle || true
  tmm send --project live "@lpi /thinking high" >/dev/null
  until_ok 30 "the footer shows • high" footer_has '• high' && ok "footer after /thinking high: $(foot)"
  if users | grep -q '/thinking'; then bad "/thinking high became a user message"; fi
  tmm send --project live "@lpi first line of two
reply with the single word multi" >/dev/null
  until_ok 180 "a reply naming multi" bash -c "tmm log --project live --limit 60 | grep -q '] lpi: .*multi'" && ok "the two-line delivery answered multi"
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
  pane() { tmux list-panes -a -F '#{pane_id} #{window_name}' | awk '$2=="lomp"{print $1; exit}'; }
  shown() { tmux capture-pane -p -t "$(pane)" | grep -v '^\s*$' | tail -${1:-3} | tr '\n' '|'; }
  idle() { tmm agent list --project live | grep -q "lomp \[[a-z]*\] idle"; }
  wait_idle() { end=$((SECONDS + ${1:-180})); until idle || [ $SECONDS -ge $end ]; do sleep 2; done; idle; }
  said() { tmm log --project live --limit 40 | grep -F -- "$1"; }
  turn() { tmm send --project live "@lomp $1" >/dev/null; sleep 5; wait_idle 300; }
  slot() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT agent_session_id AS id FROM slots WHERE window_name=?").get("lomp")?.id ?? "")' "$cfg/state.db"; }
  setslot() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1]);d.prepare("UPDATE slots SET agent_session_id=? WHERE window_name=?").run(process.argv[2],"lomp")' "$cfg/state.db" "$1"; }
  # A capture tick (20 s) writes the remembered id to the slot; read it after one has passed.
  slot_settled() { sleep 25; slot; }
  gw_stop() { pkill -x server || true; for _ in $(seq 1 50); do pgrep -x server >/dev/null || break; sleep 0.2; done; ! pgrep -x server >/dev/null; }
  gw_start() { server >>"$HOME/server.log" 2>&1 & for _ in $(seq 1 100); do tmm project list >/dev/null 2>&1 && return 0; sleep 0.2; done; return 1; }
  top() { find "$H/sessions" -mindepth 2 -maxdepth 2 -name '*.jsonl' 2>/dev/null | sort; }
  tmm registry save --name lomp --backend omp --system "Live check agent. Do exactly what you are asked." >/dev/null
  tmm spawn lomp --project live >/dev/null
  wait_idle 120 || bad "omp never came up: $(shown 5)"

  # 1. A sub-agent's events never become the window's: its id is not recorded, its final not posted.
  turn "Use your task tool to run exactly one sub-agent whose whole job is to reply with the word sub-done-177. Wait for its result, then reply with the single word done-177."
  ok "sub-agent files: $(find "$H/sessions" -mindepth 3 -name '*.jsonl' | sed "s|$H/||" | tr '\n' ' ')"
  [ -n "$(find "$H/sessions" -mindepth 3 -name '*.jsonl')" ] || bad "no sub-agent ran (no nested session file)"
  own=$(top | head -1 | sed 's/.*_\(.*\)\.jsonl$/\1/'); ok "the window's conversation: $own ($(top | wc -l) top-level file)"
  said "] lomp: done-177" >/dev/null && ok "the window's final is posted" || bad "no 'lomp: done-177' in the room"
  if said "] lomp: sub-done-177" >/dev/null; then bad "the sub-agent's final was posted as lomp's reply"; else ok "no sub-agent final in the room"; fi
  s=$(slot_settled); [ "$s" = "$own" ] && ok "slot after the turn: $s (the window's)" || bad "slot after the turn is $s, not the window's $own"

  # 2. A4: the id survives a gateway restart, and a restart resumes it.
  gw_stop && gw_start || bad "the gateway did not restart"
  s=$(slot_settled); [ "$s" = "$own" ] && ok "slot after a gateway restart: $s" || bad "slot after a gateway restart is $s"
  tmm agent restart lomp --project live >/dev/null; sleep 5; wait_idle 120 || bad "not back after the restart: $(shown 4)"
  turn "Reply with the single word back-177."
  s=$(slot_settled); n=$(top | wc -l)
  [ "$s" = "$own" ] && [ "$n" = 1 ] && ok "after gateway + agent restart: resumed $s (still $n top-level file)" || bad "after gateway + agent restart: slot $s, $n top-level files"

  # 3. A3: a recorded id its home does not hold → the newest conversation, said in the room.
  gw_stop; setslot 01a20000-0000-7000-8000-000000000000; gw_start || bad "the gateway did not start"
  ok "slot corrupted: $(slot)"
  tmm agent restart lomp --project live >/dev/null; sleep 5
  if wait_idle 120; then ok "back after the restart: $(shown 2)"; else bad "not back after a restart on a missing id: $(shown 4)"; fi
  line=$(said "] lomp: [tmm] restarted lomp" | tail -1); ok "room: $line"
  case "$line" in *"resumed its newest conversation ${own:0:8}: 01a20000 is not in its home"*) ;; *) bad "the room did not say it resumed the newest, by its id" ;; esac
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
  if wait_idle 120; then ok "back, fresh: $(shown 2)"; else bad "not back after a restart with no conversation for its directory: $(shown 4)"; fi
  line=$(said "] lomp: [tmm] restarted lomp" | tail -1); ok "room: $line"
  case "$line" in *"fresh conversation: 01a20000 is not in its home, which holds none for this directory"*) ;; *) bad "the room did not say fresh for this directory" ;; esac
  mkdir -p /work/omp-empty/agent; cp "$O/models.yml" "$O/config.yml" /work/omp-empty/agent/
  tmux new-window -d -t live -n bare -c /work/live "PI_CODING_AGENT_DIR=/work/omp-empty/agent omp --continue; echo EXITED-\$?; sleep 600"
  sleep 20; ok "measured: bare 'omp --continue' in a home with no conversation: $(tmux capture-pane -p -t live:bare | grep -v '^\s*$' | tail -3 | tr '\n' '|')"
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
  echo "live-check: $check: the checks' own tmux server: $S ($(T display-message -p '#{pid}'))"
}

if [ "$check" = restore-evidence ]; then
  own_tmux
  pi_user
  omp_user
  say() { echo "live-check: restore-evidence: $*"; }
  inbox="$cfg/agent-notifications/inbox"
  pane() { T list-panes -a -F '#{pane_id} #{window_name}' | awk -v w="$1" '$2==w{print $1; exit}'; }
  idle() { tmm agent list --project live | grep -q "$1 \[[a-z]*\] idle"; }
  wait_idle() { local end=$((SECONDS + ${2:-180})); until idle "$1" || [ $SECONDS -ge $end ]; do sleep 2; done; idle "$1"; }
  answered() { local end=$((SECONDS + 240)); until tmm log --project live --limit 60 | grep -q "] $1: $2" || [ $SECONDS -ge $end ]; do sleep 2; done; tmm log --project live --limit 60 | grep -q "] $1: $2"; }
  slot() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT agent_session_id AS id FROM slots WHERE window_name=?").get(process.argv[2])?.id ?? "")' "$cfg/state.db" "$1"; }
  slot_settled() { local end=$((SECONDS + 60)) s; until s=$(slot "$1"); [ -n "$s" ] || [ $SECONDS -ge $end ]; do sleep 2; done; sleep 25; slot "$1"; }
  gw_stop() { pkill -x server || true; for _ in $(seq 1 50); do pgrep -x server >/dev/null || break; sleep 0.2; done; ! pgrep -x server >/dev/null; }
  gw_start() { server >>"$HOME/server.log" 2>&1 & for _ in $(seq 1 100); do tmm project list >/dev/null 2>&1 && return 0; sleep 0.2; done; return 1; }
  screen() { T capture-pane -p -t "$(pane "$1")" 2>/dev/null | grep -v '^\s*$' | tail -"${2:-4}" | tr '\n' '|'; }
  settled_screen() { local a b; a=$(T capture-pane -p -t "$(pane "$1")" 2>/dev/null); sleep 2; b=$(T capture-pane -p -t "$(pane "$1")" 2>/dev/null); [ -n "$a" ] && [ "$a" = "$b" ]; }
  # Every envelope in the inbox for this launch's pane, one line each: what it is, judged by nobody.
  envelopes() { node --no-warnings -e '
    const fs=require("fs"),path=require("path");const [dir,pane,rec,launch]=process.argv.slice(1);
    for (const f of fs.readdirSync(dir).filter(n=>n.endsWith(".json")).sort()) {
      let e; try { e=JSON.parse(fs.readFileSync(path.join(dir,f),"utf8")); } catch (x) { console.log(`live-check: restore-evidence:   ${f}: unreadable (${x.message})`); continue; }
      const p=e.payload||{}; const sid=p.session_id??p.sessionId??"";
      console.log(`live-check: restore-evidence:   ${f}: pane=${e.pane_id}${e.pane_id===pane?"(this)":"(other)"} backend=${e.backend} event=${p.hook_event_name??p.type??"?"} source=${p.source??"-"} session_id=${sid||"-"} ${sid? (sid===rec?"(= recorded)":"(NOT recorded)") : ""} launch=${e.launch===launch?"this":(e.launch?"other":"none")} keys=${Object.keys(p).join(",")}`);
    }' "$inbox" "$1" "$2" "$3"; }
  files() { find "/work/live/.tmm/agents/$1" -newer "$2" -type f \( -name '*.jsonl' -o -name '*.json' \) 2>/dev/null | grep -v -e '/hooks' -e 'launch' | sed "s|/work/live/.tmm/agents/$1/||" | head -8 | tr '\n' ' '; }
  # One relaunch of $n's launch script with the conversation id $2, under a fresh TMM_LAUNCH.
  relaunch() {
    local n=$1 id=$2 label=$3 H="/work/live/.tmm/agents/$1" L mark p end
    L=$(cat /proc/sys/kernel/random/uuid); mark=$(mktemp); sleep 1
    sed "s/$rec/$id/g" "$H/launch-$n.sh" > "$H/relaunch-$n.sh"
    tmux -S "${S:?}" kill-window -t "live:$n" 2>/dev/null || true
    rm -f "$inbox"/*.json
    T new-window -d -t live -n "$n" -c /work/live
    p=$(pane "$n")
    # codex: wide enough that the title item shows whole, so the frame proves the thread is titled.
    if [ "$B" = codex ]; then T resize-window -t "$p" -x 220 -y 50; fi
    T send-keys -t "$p" "export TMM_LAUNCH=$L; . $H/relaunch-$n.sh" Enter
    # Every DISTINCT frame for 60 s (ruling 220-1 (2): codex's ready proof is read from them,
    # by the product's own rule, in a unit row over these frames).
    local last="" f t0=$SECONDS k=0
    end=$((SECONDS + 60)); while [ $SECONDS -lt $end ]; do
      f=$(T capture-pane -p -t "$p" 2>/dev/null || true)
      if [ "$f" != "$last" ] && [ "$B" != claude ] && [ "$B" != pi ]; then
        k=$((k + 1)); say "$B $label: frame $k at +$((SECONDS - t0)) s:"
        printf '%s\n' "$f" | sed 's/^/live-check: restore-evidence:   | /'
        last=$f
      fi
      sleep 0.5
    done
    say "$B $label: version $($B --version 2>&1 | head -1); launch=$L pane=$p screen: $(screen "$n" 6)"
    local env shot; env=$(envelopes "$p" "$rec" "$L"); shot=$(T capture-pane -p -t "$p" 2>/dev/null || true)
    say "$B $label: envelopes (gateway stopped, raw):"; [ -n "$env" ] && printf '%s\n' "$env"
    say "$B $label: files written since the relaunch: $(files "$n" "$mark")"
    rm -f "$mark"
    # The verdict (ruling 220-2): what the product's release evidence rests on, per backend.
    local mine; mine=$(printf '%s\n' "$env" | grep -c "pane=$p(this)" || true)
    case "$B:$4" in
      claude:rec) printf '%s\n' "$env" | grep -q "event=SessionStart source=resume session_id=$rec (= recorded) launch=this" && pass "claude resumed: SessionStart resume with the recorded id" || fail "claude resumed: no SessionStart resume naming $rec" ;;
      pi:rec) printf '%s\n' "$env" | grep -q "event=SessionStart source=[a-z]* session_id=$rec (= recorded) launch=this" && pass "pi resumed: SessionStart with the recorded id" || fail "pi resumed: no SessionStart naming $rec" ;;
      pi:unknown) printf '%s\n' "$env" | grep -q "event=SessionStart source=[a-z]* session_id=.* (NOT recorded) launch=this" && pass "pi on an unknown id: SessionStart with ANOTHER id (why the id is the evidence)" || fail "pi on an unknown id: no SessionStart with another id" ;;
      codex:rec) # Rulings 220-8 to 220-11: a process of the pane terminal's foreground group whose own
        # whole argv is codex with `resume <recorded id>`, the ready screen, on a TITLED thread.
        local ppid tp fgargs; ppid=$(T display-message -p -t "$p" '#{pane_pid}'); tp=$(ps -o tpgid= -p "$ppid" | tr -d ' ')
        fgargs=$(ps -axo pid=,pgid= | awk -v g="$tp" '$2==g{print $1}' | while read -r q; do tr '\0' ' ' < "/proc/$q/cmdline" 2>/dev/null; echo; done)
        say "codex resumed: foreground group $tp: $(printf '%s' "$fgargs" | tr '\n' '|' | cut -c1-400)"
        foot=$(printf '%s\n' "$shot" | grep -v '^\s*$' | tail -2 | head -1)
        [[ $shot == *"Ask Codex to do anything"* ]] && [[ $foot == *"Live Titled 220"* ]] && printf '%s\n' "$fgargs" | grep -qE "(^|/)codex(\.js)? .*resume $rec( |$)" && pass "codex resumed on a titled thread: its foreground codex runs resume $rec, ready screen ($foot)" || fail "codex resumed: no foreground codex resuming $rec, no ready screen, or not titled: $foot" ;;
      codex:unknown) [ "$mine" = 0 ] && [[ $shot == *"No saved session found"* ]] && [[ $shot != *"Ask Codex to do anything"* ]] && pass "codex refuses an unknown id: the shell, never ready" || fail "codex did not refuse an unknown id" ;;
      omp:unknown) [ "$mine" = 0 ] && [[ $shot == *"not found"* ]] && pass "omp refuses an unknown id" || fail "omp did not refuse an unknown id" ;;
    esac
  }
  verdict=0; pass() { say "PASS: $*"; }; fail() { say "FAIL: $*"; verdict=1; }
  say "gateway: $(tmm gateway status 2>&1 | grep -m1 build)"
  measure() { local cell=$1; shift; for B in "$@"; do
    n="${cell}${B:0:2}"
    if [ "$B" = claude ] && [ -z "${ANTHROPIC_API_KEY:-}${ANTHROPIC_AUTH_TOKEN:-}" ] && ! grep -q apiKeyHelper "$HOME/.claude/settings.json" 2>/dev/null; then say "claude: skipped: no claude credentials"; continue; fi
    case "$B" in pi) model="--model ust/claude-haiku-5-5 --effort low" ;; *) model="" ;; esac
    tmm registry save --name "$n" --backend "$B" $model --system "Live check agent. Answer in one short line." >/dev/null
    tmm spawn "$n" --project live >/dev/null
    wait_idle "$n" 180 || say "$B: not idle after its spawn: $(screen "$n" 5)"
    tmm send --project live "@$n reply with the single word one-220" >/dev/null
    answered "$n" one-220 && say "$B: turn answered" || say "$B: no answer to the turn: $(screen "$n" 5)"
    if [ "$B" = codex ]; then
      # A TITLED thread (ruling 220-6, validator-2's /rename): its footer's title item then shows the title.
      T resize-window -t "$(pane "$n")" -x 220 -y 50
      tmm send --project live "@$n /rename Live Titled 220" >/dev/null
      t_end=$((SECONDS + 60)); until T capture-pane -p -t "$(pane "$n")" | grep -q 'Live Titled 220' || [ $SECONDS -ge $t_end ]; do sleep 1; done
      say "codex: titled: $(T capture-pane -p -t "$(pane "$n")" | grep -v '^\s*$' | tail -2 | head -1)"
    fi
    tmm agent restart "$n" --project live >/dev/null
    wait_idle "$n" 180 || say "$B: not idle after the restart: $(screen "$n" 5)"
    rec=$(slot_settled "$n"); say "$B: recorded conversation id: ${rec:-none}"
    say "$B: launch script: $(sed -n 2p "/work/live/.tmm/agents/$n/launch-$n.sh" | grep -o -e 'resume[^;&|]*' -e '--session[^;&|]*' -e '--continue[^;&|]*' -e '-S [^ ]*' -e '-r [^ ]*' | head -3 | tr '\n' ' ')"
    [ -n "$rec" ] || { say "$B: no recorded id, nothing to relaunch"; continue; }
    gw_stop || say "the gateway did not stop"
    relaunch "$n" "$rec" "resume on the recorded id" rec
    relaunch "$n" "$(cat /proc/sys/kernel/random/uuid)" "resume on an id its home does not hold" unknown
    tmux -S "${S:?}" kill-window -t "live:$n" 2>/dev/null || true
    gw_start || say "the gateway did not start"
  done; }
  measure r claude codex pi omp
  # Cell 2 (leader, 2026-12-08 16:33): the owner's host runs pi 1.7.0 and omp 18.22.2, not the
  # image's pins; the same checks again on those, installed into this container only.
  if npm install -g --prefix /work/cell2 @earendil-works/pi-coding-agent@1.7.0 @oh-my-pi/pi-coding-agent@18.22.2 >/work/cell2.log 2>&1; then
    export PATH="/work/cell2/bin:$PATH"; T set-environment -g PATH "$PATH"; login_export PATH
    gw_stop; gw_start || say "the gateway did not start"
    say "cell 2: pi --version: $(pi --version 2>&1 | head -1); omp --version: $(omp --version 2>&1 | head -1)"
    measure s pi omp
  else
    fail "cell 2: pi 1.7.0 / omp 18.22.2 could not be installed: $(tail -3 /work/cell2.log | tr '\n' ' ')"
  fi
  [ "$verdict" = 0 ] && echo "live-check: restore-evidence: PASS" || echo "live-check: restore-evidence: FAIL"
  exit "$verdict"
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
  round() {
    local cell=$1 a="${1}a" b="${1}b" n id t0
    for n in "$a" "$b"; do
      tmm registry save --name "$n" --backend pi --model ust/claude-haiku-5-5 --effort low --system "Live check agent. Answer in one short line." >/dev/null
      tmm spawn "$n" --project live >/dev/null
    done
    for n in "$a" "$b"; do
      local end=$((SECONDS + 180)); until tmm agent list --project live | grep -q "$n \[[a-z]*\] idle" || [ $SECONDS -ge $end ]; do sleep 2; done
      tmm send --project live "@$n reply with the single word one-$n" >/dev/null
      answered "$n" "one-$n" && say "$cell: $n answered its first turn" || say "$cell: $n did not answer its first turn (the model call): $(T capture-pane -p -t "live:$n" 2>/dev/null | grep -v '^\s*$' | tail -8 | tr '\n' '|')"
    done
    # A capture tick (20 s) writes the checkpoint the restore reads.
    # A slot is restorable once settled (capture::SETTLE_SECS, 120 s) and checkpointed: wait until the
    # plan a --run would take names both, read from the product's own show.
    local end=$((SECONDS + 300)); until tmm project restore 2>/dev/null | grep -qx "    $a — agent" && tmm project restore 2>/dev/null | grep -qx "    $b — agent" || [ $SECONDS -ge $end ]; do sleep 5; done
    say "$cell: recorded: $a=$(slot "$a") $b=$(slot "$b")"
    tmux -S "${S:?}" kill-server || true
    end=$((SECONDS + 60)); until tmm project restore 2>/dev/null | grep -q "the tmux server was lost" || [ $SECONDS -ge $end ]; do sleep 1; done
    say "$cell: before --run: $(tmm project restore 2>&1 | tr '\n' '|' | cut -c1-700)"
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
    for n in "$a" "$b"; do
      id=$(slot "$n")
      tmm send --project live "@$n reply with the single word back-$n" >/dev/null
      end=$((SECONDS + 90)); until grep -rqs "back-$n" /work/live/.tmm/agents/"$n" --include='*.jsonl' || [ $SECONDS -ge $end ]; do sleep 1; done
      local f; f=$(grep -rls "back-$n" /work/live/.tmm/agents/"$n" --include='*.jsonl' | head -1 || true)
      case "$f" in *"$id"*) say "$cell: the line reached $n's recorded conversation ($f)" ;; "") bad "$cell: the line reached no conversation of $n: $(T capture-pane -p -t "live:$n" 2>/dev/null | grep -v '^\s*$' | tail -4 | tr '\n' '|')" ;; *) bad "$cell: the line reached ANOTHER conversation of $n: $f (recorded $id)" ;; esac
      answered "$n" "back-$n" && say "$cell: $n answered it" || bad "$cell: $n did not answer the typed line: $(T capture-pane -p -t "live:$n" 2>/dev/null | grep -v '^\s*$' | tail -4 | tr '\n' '|')"
    done
  }
  say "gateway: $(tmm gateway status 2>&1 | grep -m1 build); pi $(pi --version 2>&1 | head -1)"
  round p
  if [ $rc != 0 ]; then say "FAIL (cell 1 failed; cell 2 not run)"; exit 1; fi
  if npm install -g --prefix /work/cell2 @earendil-works/pi-coding-agent@1.7.0 >/work/cell2.log 2>&1; then
    export PATH="/work/cell2/bin:$PATH"; login_export PATH
    pkill -x server || true; for _ in $(seq 1 50); do pgrep -x server >/dev/null || break; sleep 0.2; done
    tmux -S "${S:?}" kill-server 2>/dev/null || true
    server >>"$HOME/server.log" 2>&1 & for _ in $(seq 1 100); do tmm project list >/dev/null 2>&1 && break; sleep 0.2; done
    tmm project up live >/dev/null 2>&1 || true
    say "cell 2: pi $(pi --version 2>&1 | head -1)"
    round q
  else
    bad "cell 2: pi 1.7.0 could not be installed: $(tail -3 /work/cell2.log | tr '\n' ' ')"
  fi
  [ $rc = 0 ] && say "PASS" || say "FAIL"
  exit $rc
fi

if [ "$check" = omp-tools ]; then
  # Board #72: a managed omp's own tools (plan, ask, goal, out) are off by default and on by
  # the definition's switch, read from omp's own /tools list ('* name' active, '- name' not).
  rc=0
  pid() { tmux list-panes -a -F '#{pane_id} #{window_name}' | awk '$2=="lomp"{print $1; exit}'; }
  # omp's /tools is a scrolling table (│ │ name │ description); every page is read, then closed.
  tools() {
    tmm send --project live "@lomp /tools" >/dev/null; sleep 6
    for _ in $(seq 1 25); do tmux capture-pane -p -t "$(pid)" || true; tmux send-keys -t "$(pid)" PageDown; sleep 0.4; done \
      | sed -n 's/^[[:space:]]*│ │ \([a-z_][a-z0-9_]*\)[[:space:]]*│.*/\1/p' | sort -u
    tmux send-keys -t "$(pid)" Escape
  }
  has() { printf '%s\n' "$1" | grep -qx "$2"; }
  tmm registry save --name lomp --backend omp --system "Live check agent." >/dev/null
  tmm spawn lomp --project live >/dev/null
  sleep 25
  echo "live-check: omp-tools: config.yml (default): $(tr '\n' ' ' < /work/live/.tmm/agents/lomp/config.yml)"
  off=$(tools); echo "live-check: omp-tools: /tools with the switch off: $(printf '%s ' $off)"
  for t in ask goal; do if has "$off" "$t"; then echo "live-check: omp-tools: FAIL ($t active with the switch off)"; rc=1; fi; done
  if ! has "$off" read; then echo "live-check: omp-tools: FAIL (no tool list read)"; rc=1; echo "    panes: $(tmux list-panes -a -F '#{pane_id} #{window_name} #{pane_current_command}' | tr '\n' ';')"; tmm log --project live --limit 6 | sed 's/^/    /'; fi
  tmm registry save --name lomp --backend omp --system "Live check agent." --omp-tools on >/dev/null
  tmm agent restart lomp --project live >/dev/null
  sleep 25
  echo "live-check: omp-tools: config.yml (on): $(tr '\n' ' ' < /work/live/.tmm/agents/lomp/config.yml 2>/dev/null || echo absent)"
  on=$(tools); echo "live-check: omp-tools: /tools with the switch on: $(printf '%s ' $on)"
  if ! has "$on" ask; then echo "live-check: omp-tools: FAIL (ask not active with the switch on)"; rc=1; fi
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
  pane=$(tmux list-panes -a -F '#{pane_id} #{window_name}' | awk '$2=="lcodex"{print $1; exit}')
  echo "live-check: codex-models: lcodex footer: $(tmux capture-pane -p -t "$pane" | grep -E 'Context [0-9]+% (used|left)' | tail -1)"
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
  pane_cmd() { tmux list-panes -a -F '#{window_name} #{pane_current_command}' | awk '$1=="lcodex"{print $2; exit}'; }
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
  line=$(tmm log --project live --limit 40 | grep '\[tmm\] restarted lcodex' | tail -1)
  echo "live-check: codex-provider: cross-provider restart line: $line"
  case "$line" in *"fresh conversation: its chat was started on $provider and codex is now on ${provider}2"*) ;; *) echo "live-check: codex-provider: FAIL (the room did not say why)"; rc=1 ;; esac
  echo "live-check: codex-provider: pane runs: $(pane_cmd)"
  case "$(pane_cmd)" in bash|zsh|sh|dash) echo "live-check: codex-provider: FAIL (a shell, not codex)"; rc=1 ;; esac
  if ask beta; then echo "live-check: codex-provider: after the switch it answered beta"; else echo "live-check: codex-provider: FAIL (no answer after the switch)"; rc=1; fi
  pane=$(tmux list-panes -a -F '#{pane_id} #{window_name}' | awk '$2=="lcodex"{print $1; exit}')
  if tmux capture-pane -p -S -200 -t "$pane" | grep -q 'thread/resume failed'; then echo "live-check: codex-provider: FAIL (codex printed thread/resume failed)"; rc=1; fi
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
  pane=$(tmux list-panes -a -F '#{pane_id} #{window_name}' | awk '$2=="lcodex"{print $1; exit}')
  if tmux capture-pane -p -S -200 -t "$pane" | grep -q 'thread/resume failed'; then
    echo "live-check: codex-provider: MEASURED project layer: honoured (codex refused the resume: $(tmux capture-pane -p -S -200 -t "$pane" | grep -m1 'thread/resume failed'))"
  else
    echo "live-check: codex-provider: MEASURED project layer: not honoured for the provider (resumed; pane runs $(pane_cmd))"
  fi
  # Round 3 (orchestrator, #74 note 27): the home goes back to ${provider}, so home and project
  # AGREE on ${provider} while the chat runs on ${provider}2. Whichever layer wins, codex would
  # refuse that chat, so the restart must start fresh, say why, and answer.
  sed -i "s/^model_provider *=.*/model_provider = \"${provider}\"/" "$cfg_file"
  tmm agent restart lcodex --project live >/dev/null
  sleep 25
  line=$(tmm log --project live --limit 40 | grep '\[tmm\] restarted lcodex' | tail -1)
  echo "live-check: codex-provider: agreeing project and home restart line: $line"
  case "$line" in *"fresh conversation: its chat was started on ${provider}2 and codex is now on ${provider}"*) ;; *) echo "live-check: codex-provider: FAIL (agreeing layers: no fresh start with its reason)"; rc=1 ;; esac
  case "$(pane_cmd)" in bash|zsh|sh|dash) echo "live-check: codex-provider: FAIL (agreeing layers: a shell, not codex)"; rc=1 ;; esac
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
  idle() { tmm agent list --project live | grep -q "$1 \[[a-z]*\] idle"; }
  for b in codex claude pi omp; do
    w=pg$b; extra=""; [ $b = pi ] && extra="--model ust/claude-haiku-5-5 --effort low"
    tmm registry save --name "$w" --backend "$b" $extra --system "Live check agent. Do exactly what you are asked." >/dev/null
    tmm spawn "$w" --project live >/dev/null
    end=$((SECONDS + 120)); until idle "$w" || [ $SECONDS -ge $end ]; do sleep 1; done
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
    echo "live-check: page: --- $w pane:"; tmux capture-pane -p -S -60 -t "$(tmux list-panes -a -F '#{pane_id} #{window_name}' | awk -v w="$w" '$2==w{print $1; exit}')" | grep -v '^\s*$' | tail -14 | sed 's/^/    |/'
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
  until_ok() { local t=$1 what=$2; shift 2; local end=$((SECONDS + t)); until "$@"; do [ $SECONDS -ge $end ] && { bad "timed out after ${t}s: $what"; return 1; }; sleep 0.5; done; }
  pending() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT count(*) AS n FROM deliveries WHERE win = ?").get(process.argv[2]).n)' "$cfg/state.db" "$1"; }
  prompts() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT count(*) AS n FROM activity WHERE win = ? AND kind = ? AND instr(text, ?) > 0").get(process.argv[2],"prompt",process.argv[3]).n)' "$cfg/state.db" "$1" "$2"; }
  idle() { tmm agent list --project live | grep -q "$1 \[[a-z]*\] idle"; }
  # Ready to be typed into: idle, its start released (no start mark: the backend's own ready
  # edge where it has one), and its screen settled (two reads 1 s apart are the same).
  gpane() { tmux list-panes -a -F '#{pane_id} #{window_name}' | awk -v w="$1" '$2==w{print $1; exit}'; }
  settled_screen() { local a b; a=$(tmux capture-pane -p -t "$(gpane "$1")" 2>/dev/null); sleep 1; b=$(tmux capture-pane -p -t "$(gpane "$1")" 2>/dev/null); [ -n "$a" ] && [ "$a" = "$b" ]; }
  ready() { idle "$1" && [ ! -e "/work/live/.tmm/agents/$1/starting" ] && settled_screen "$1"; }
  # A typed slash command's arrival (AC4: once and whole): its echo, a line that is the command
  # alone after an optional prompt glyph, EXACTLY once; and an answer line the echo cannot be:
  # a dollar amount. Pinned below by validator-2's two bad transcripts, which must fail.
  slash_counts() { printf '%s\n' "$2" | awk -v c="$1" '{ t=$0; sub(/^[[:space:]]*(>|❯|›)?[[:space:]]*/, "", t); sub(/[[:space:]]+$/, "", t); if (t == c) e++; if ($0 ~ /\$[0-9]+\.[0-9]+/) a++ } END { printf "echo=%d answer=%d", e+0, a+0 }'; }
  slash_once() { case "$(slash_counts "$1" "$2")" in "echo=1 answer="[1-9]*) true ;; *) false ;; esac; }
  slash_answered() { slash_counts "$1" "$(tmux capture-pane -p -S -300 -t "$(gpane "$2")")" | grep -q 'answer=[1-9]'; }
  good=$(printf '❯ /cost\n  Usage by model:\n  write ($0.1053)\n'); dup=$(printf '> /cost\n> /cost\n  write ($0.1053)\n'); bare=$(printf '> /cost\n  Esc to cancel\n')
  if slash_once /cost "$good" && ! slash_once /cost "$dup" && ! slash_once /cost "$bare"; then ok "the slash predicate passes one answered echo and fails a duplicate and an echo with no answer"; else bad "the slash predicate's own controls"; fi
  # Pacing only (omp's turn may not end in this rig): waits, never fails, says the state.
  pace() { local end=$((SECONDS + 120)); until idle "$1" || [ $SECONDS -ge $end ]; do sleep 0.5; done; ok "$1 is $(tmm agent list --project live | grep -o "$1 \[[a-z]*\] [a-z]*" | awk '{print $3}') before the next line"; }
  long=$(for i in $(seq 1 160); do printf 'w%03d ' "$i"; done)
  for b in codex claude pi omp dsh; do
    w=g$b; extra=""; [ $b = pi ] && extra="--model ust/claude-haiku-5-5 --effort low"
    tmm registry save --name "$w" --backend "$b" $extra --system "Live check agent. Answer in one short line." >/dev/null
    tmm spawn "$w" --project live >/dev/null
    until_ok 120 "$w ready" ready "$w" || true
    tmm send --project live "@$w LONG-$b-117 reply with the single word long. $long" >/dev/null
    until_ok 120 "$w's long line settled" bash -c "[ \"\$(node --no-warnings -e 'const {DatabaseSync}=require(\"node:sqlite\");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare(\"SELECT count(*) AS n FROM deliveries WHERE win = ?\").get(process.argv[2]).n)' $cfg/state.db $w)\" = 0 ]" || true
    pace "$w"
    printf -v multi '@%s MULTI-%s-117 first of three\nsecond of three\nreply with the single word multi' "$w" "$b"
    tmm send --project live "$multi" >/dev/null
    until_ok 120 "$w's multi-line settled" bash -c "[ \"\$(node --no-warnings -e 'const {DatabaseSync}=require(\"node:sqlite\");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare(\"SELECT count(*) AS n FROM deliveries WHERE win = ?\").get(process.argv[2]).n)' $cfg/state.db $w)\" = 0 ]" || true
    pace "$w"
    a=$(prompts "$w" "LONG-$b-117"); m=$(prompts "$w" "MULTI-$b-117")
    if [ "$a" = 1 ] && [ "$m" = 1 ] && [ "$(pending "$w")" = 0 ]; then ok "$b: the long line and the three-line line each arrived once, settled"; else bad "$b: prompts long=$a multi=$m, $(pending "$w") rows pending"; fi
    if tmm log --project live --limit 80 | grep -q "\[tmm\] unconfirmed $w"; then bad "$b: unconfirmed"; fi
    if tmm log --project live --limit 80 | grep -q "undelivered"; then bad "$b: undelivered: $(tmm log --project live --limit 80 | grep undelivered | tail -2)"; fi
    if [ $b = claude ]; then
      # A native slash command, typed verbatim through the same guarded write (hub_command):
      # its echo is on the pane EXACTLY once, and claude's answer is there, recognised by a
      # line the echo cannot match (a dollar amount of the cost breakdown).
      tmm send --project live "@$w /cost" >/dev/null
      until_ok 60 "claude's /cost answer" slash_answered "/cost" "$w" || true
      shown=$(tmux capture-pane -p -S -300 -t "$(gpane "$w")")
      echo "live-check: write-guard: --- $w after /cost:"; printf '%s\n' "$shown" | grep -v '^\s*$' | tail -12 | sed 's/^/    |/'
      if slash_once "/cost" "$shown"; then ok "claude: /cost reached the CLI once and was answered"; else bad "claude: /cost: $(slash_counts "/cost" "$shown")"; fi
    fi
    tmm agent remove "$w" --project live >/dev/null || true
  done
  # A STEER line through the guard (codex, the installed backend that offers steer): typed into
  # the RUNNING turn, recorded as a steered event with no pending row, and taken by codex once
  # (its prompt hook fires inside the turn, codex.rs SWITCHES_INPUT_MODE).
  w=gsteer
  tmm registry save --name "$w" --backend codex --input-mode steer --system "Follow the requested shell command exactly; answer in one short line." >/dev/null
  tmm spawn "$w" --project live >/dev/null
  until_ok 120 "$w ready" ready "$w" || true
  tmm send --project live "@$w Run the shell command: sleep 25. Then reply with the single word slept" >/dev/null
  until_ok 60 "$w working" bash -c "tmm agent list --project live | grep -q '$w \[codex\] running'" || true
  tmm send --project live "@$w STEER-codex-117 also say the word steered. $long" >/dev/null
  steered() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT count(*) AS n FROM activity WHERE win = ? AND kind = ? AND instr(text, ?) > 0").get(process.argv[2],"steered",process.argv[3]).n)' "$cfg/state.db" "$1" "$2"; }
  until_ok 60 "$w's steered event" bash -c "[ \"\$(node --no-warnings -e 'const {DatabaseSync}=require(\"node:sqlite\");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare(\"SELECT count(*) AS n FROM activity WHERE win = ? AND kind = ? AND instr(text, ?) > 0\").get(process.argv[2],\"steered\",\"STEER-codex-117\").n)' $cfg/state.db $w)\" = 1 ]" || true
  until_ok 180 "$w's prompt hook took the steer line" bash -c "[ \"\$(node --no-warnings -e 'const {DatabaseSync}=require(\"node:sqlite\");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare(\"SELECT count(*) AS n FROM activity WHERE win = ? AND kind = ? AND instr(text, ?) > 0\").get(process.argv[2],\"prompt\",\"STEER-codex-117\").n)' $cfg/state.db $w)\" -ge 1 ]" || true
  pace "$w"
  st=$(steered "$w" "STEER-codex-117"); pr=$(prompts "$w" "STEER-codex-117")
  if [ "$st" = 1 ] && [ "$pr" = 1 ] && [ "$(pending "$w")" = 0 ]; then ok "codex steer: the line steered into the running turn once (steered 1, prompt 1, nothing pending)"; else bad "codex steer: steered=$st prompt=$pr pending=$(pending "$w")"; fi
  if tmm log --project live --limit 80 | grep -q "\[tmm\] unconfirmed $w"; then bad "codex steer: unconfirmed"; fi
  echo "live-check: write-guard: --- $w's last lines:"; tmux capture-pane -p -t "$(tmux list-panes -a -F '#{pane_id} #{window_name}' | awk -v w=$w '$2==w{print $1; exit}')" | grep -v '^\s*$' | tail -12 | sed 's/^/    |/'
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
  # not-measured:no-credential, not-measured:no-echo); no byte of a pane is printed (ruling 258-3 (P2)).
  [ -f "$HOME/.codex/config.toml" ] || { echo "live-check: ctx-echo: skipped: ~/.codex/config.toml not staged"; exit 2; }
  pi_user
  rc=0
  ok() { echo "live-check: ctx-echo: $1"; }; bad() { echo "live-check: ctx-echo: FAIL ($1)"; rc=1; }
  until_ok() { local t=$1 what=$2; shift 2; local end=$((SECONDS + t)); until "$@"; do [ $SECONDS -ge $end ] && { ok "timed out after ${t}s: $what"; return 1; }; sleep 0.5; done; }
  pending() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT count(*) AS n FROM deliveries WHERE win = ?").get(process.argv[2]).n)' "$cfg/state.db" "$1"; }
  settled() { [ "$(pending "$1")" = 0 ]; }
  idle() { tmm agent list --project live | grep -q "$1 \[[a-z]*\] idle"; }
  gpane() { tmux list-panes -a -F '#{pane_id} #{window_name}' | awk -v w="$1" '$2==w{print $1; exit}'; }
  settled_screen() { local a b; a=$(tmux capture-pane -p -t "$(gpane "$1")" 2>/dev/null); sleep 1; b=$(tmux capture-pane -p -t "$(gpane "$1")" 2>/dev/null); [ -n "$a" ] && [ "$a" = "$b" ]; }
  ready() { idle "$1" && [ ! -e "/work/live/.tmm/agents/$1/starting" ] && settled_screen "$1"; }
  pace() { local end=$((SECONDS + 120)); until idle "$1" || [ $SECONDS -ge $end ]; do sleep 0.5; done; }
  # The hook's prompt rows for window $1 holding marker $2, each JSON-quoted on its own line. A prompt
  # row whose line has ask_at 0 is stored as the hook gave it (telemetry::stored_prompt), cut at 1024.
  echoes() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});for (const r of d.prepare("SELECT text FROM activity WHERE win = ? AND kind = ? AND instr(text, ?) > 0 ORDER BY id").all(process.argv[2],"prompt",process.argv[3])) console.log(JSON.stringify(r.text))' "$cfg/state.db" "$1" "$2"; }
  # Byte for byte: everything after the stamp's sender is the body AS TYPED ($2), and it holds the
  # field segment ($3) exactly. As typed: into a CLI whose '@' opens a file picker (codex, omp, pi:
  # Backend::at_opens_picker) the product types every '@' as U+FF20 ($4 = picker), so that is the
  # text the hook must return; the field holds no '@'. The stamp the product types before the body may carry
  # the product's OWN field (a backend that answers echoes_context_field, with a reading): that is allowed, and
  # lead_field says which, as a word: the field at the very start of a prompt, measured when it is there.
  exact() { node --no-warnings -e 'const [e, sent, seg, picker] = process.argv.slice(1); const t = JSON.parse(e); const body = picker === "picker" ? sent.replaceAll("@", "\uff20") : sent; const head = t.slice(0, t.length - body.length); process.exit(t.endsWith(body) && t.includes(seg) && /^\[tmm chat \d{4}-\d\d-\d\d \d\d:\d\d( ctx \d{1,3}%)?\] [^:\n]+: $/u.test(head) ? 0 : 1)' "$1" "$2" "$3" "$4"; }
  lead_field() { node --no-warnings -e 'process.stdout.write(/^\[tmm chat [^\]\n]* ctx \d{1,3}%\] /u.test(JSON.parse(process.argv[1])) ? "present" : "absent")' "$1"; }
  # Why a window took no line, as ONE word of a closed set the check chooses (ruling 258-3 (P2)): the pane's text
  # on stdin is classified and never printed. 'no-credential' only for a CLI's own words about a missing key or
  # variable; 'no-echo' for any other pane. Pinned by scripts/live-docker.test.ts with inert text.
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
    until_ok 120 "$w ready" ready "$w" || true
    ctl="CTX-CTRL-258-$b reply with the single word ok"
    tmm send --project live "@$w $ctl" >/dev/null
    if ! until_ok 120 "$w's control line settled" settled "$w"; then
      verdict_line "$b" "not-measured:$(tmux capture-pane -p -t "$(gpane "$w")" 2>/dev/null | pane_class)"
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
    if tmm log --project live --limit 80 | grep -q "\[tmm\] unconfirmed $w"; then ok "$b: an unconfirmed report"; verdict=changed; fi
    verdict_line "$b" "$([ $verdict = yes ] && echo measured-unchanged || echo measured-changed)"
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
  until_ok() { local t=$1 what=$2; shift 2; local end=$((SECONDS + t)); until "$@"; do [ $SECONDS -ge $end ] && { bad "timed out after ${t}s: $what"; return 1; }; sleep 0.1; done; }
  pane() { tmux list-panes -a -F '#{pane_id} #{window_name}' | awk -v w="$1" '$2==w{print $1; exit}'; }
  has_pane() { [ -n "$(pane "$1")" ]; }
  footer() { tmux capture-pane -p -t "$(pane "$1")" 2>/dev/null | grep -qE 'Context [0-9]+% (used|left)'; }
  pending() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT count(*) AS n FROM deliveries WHERE win = ?").get(process.argv[2]).n)' "$cfg/state.db" "$1"; }
  settled() { [ "$(pending "$1")" = 0 ]; }
  answered() { tmm log --project live --limit 80 | grep -q "] $1: .*$2"; }
  # The user prompts codex itself recorded (its rollout's user_message events).
  # The prompts the CLI's own hook reported for this window (userPromptSubmit), holding $2.
  prompts() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT count(*) AS n FROM activity WHERE win = ? AND kind = ? AND instr(text, ?) > 0").get(process.argv[2],"prompt",process.argv[3]).n)' "$cfg/state.db" "$1" "$2"; }
  placeholder() { local f; f=$(tmux capture-pane -p -t "$(pane "$1")" 2>/dev/null) && [[ $f == *"Ask Codex to do anything"* ]] && [[ $f != *"Context "* ]]; }
  # Every distinct frame, stamped in ms since the spawn, until the file /tmp/stop-$1 exists.
  record() { local w=$1 t0=$2 last="" f; until [ -f "/tmp/stop-$w" ]; do
      p=$(pane "$w"); [ -n "$p" ] && f=$(tmux capture-pane -p -t "$p" 2>/dev/null | grep -v '^\s*$') && [ "$f" != "$last" ] && { echo "=== +$(( $(date +%s%3N) - t0 )) ms"; echo "$f"; last=$f; }
      sleep 0.05; done > "/tmp/frames-$w"; }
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
      launch) until_ok 30 "$w's pane" has_pane "$w" || true ;;
      footer) until_ok 120 "$w's footer" footer "$w" || true ;;
      idle) until_ok 120 "$w's footer" footer "$w" || true; sleep 10 ;;
      # The placeholder painted before the footer, the validator's #106 poll (/Ask Codex/).
      placeholder) until_ok 60 "$w's placeholder" placeholder "$w" || true ;;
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
    if tmm log --project live --limit 80 | grep -q "\[tmm\] unconfirmed $w"; then bad "$w: unconfirmed"; fi
    if [ $rc != $rc0 ] || [ $i = 1 ]; then echo "live-check: codex-start: --- $w's frames from the spawn:"; sed 's/^/    |/' "/tmp/frames-$w" | tail -400; fi
    tmm agent remove "$w" --project live >/dev/null || true   # the project's cap is 8 agents (spawn::SPAWN_CAP)
  done
  # The busy queue (#257) is unchanged: a line sent while a queue-mode codex works waits for the
  # turn's end and becomes its own prompt, once.
  w=csq; tmm registry save --name "$w" --backend codex --input-mode queue --system "Follow the requested shell command exactly; answer in one short line." >/dev/null
  tmm spawn "$w" --project live >/dev/null
  until_ok 120 "$w's footer" footer "$w" || true
  tmm send --project live "@$w Run the shell command: sleep 20. Then reply with the single word busy-a" >/dev/null
  until_ok 60 "$w working" bash -c "tmm agent list --project live | grep -q '$w \[codex\] running'" || true
  tmm send --project live "@$w Reply with the single word busy-b" >/dev/null
  ok "$w: busy-b sent while $w is $(tmm agent list --project live | grep -o "$w \[codex\] [a-z]*" | awk '{print $3}'), $(pending "$w") row pending"
  until_ok 180 "$w's busy-a" answered "$w" busy-a && until_ok 120 "$w's busy-b" answered "$w" busy-b && ok "$w: answered busy-a, then busy-b" || true
  until_ok 60 "$w's lines confirmed" settled "$w" || true
  a=$(prompts "$w" "single word busy-a"); b=$(prompts "$w" "single word busy-b")
  if [ "$a" = 1 ] && [ "$b" = 1 ]; then ok "$w: each line reported as one prompt"; else bad "$w: prompts busy-a $a, busy-b $b"; fi
  if tmm log --project live --limit 80 | grep -q "\[tmm\] unconfirmed $w"; then bad "$w: unconfirmed"; fi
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
  pane=$(tmux list-panes -a -F '#{pane_id} #{window_name}' | awk '$2=="lcodex"{print $1; exit}')
  shot() { echo "live-check: codex-picker: --- screen: $1"; tmux capture-pane -p -t "$pane" | sed 's/^/    |/'; }
  shot "idle composer"
  # The menus a person can open: the slash list, then each menu's bottom furniture (round 1:
  # validator's /experimental footer starts `space toggle`). Escape twice closes any of them.
  tmux send-keys -t "$pane" -l /; sleep 1; shot "the slash list"; tmux send-keys -t "$pane" Escape; sleep 1; tmux send-keys -t "$pane" C-u; sleep 1
  for m in /model /experimental /skills /permissions /approvals /mcp /theme /personality /statusline /resume; do
    tmux send-keys -t "$pane" -l "$m"; sleep 1; tmux send-keys -t "$pane" Enter; sleep 3
    echo "live-check: codex-picker: --- footer of $m:"; tmux capture-pane -p -t "$pane" | grep -v '^\s*$' | tail -3 | sed 's/^/    |/'
    tmux send-keys -t "$pane" Escape; sleep 1; tmux send-keys -t "$pane" Escape; sleep 1; tmux send-keys -t "$pane" C-u; sleep 1
  done
  shot "after the survey"
  tmm send --project live "@lcodex reply with the single word ready" >/dev/null
  timeout 180 bash -c "until tmm log --project live --limit 20 | grep -q '] lcodex: ready'; do sleep 2; done" || { echo "live-check: codex-picker: FAIL (no first answer)"; exit 1; }
  sleep 2
  tmux send-keys -t "$pane" -l /new; sleep 1; tmux send-keys -t "$pane" Enter; sleep 3; shot "/new during a conversation"
  tmux capture-pane -p -t "$pane" | grep -q 'enter select' || { echo "live-check: codex-picker: FAIL (no /new picker to test against)"; exit 1; }
  # The incident: the stamp's `2026` answered the picker (option 2, a new worktree).
  tmm send --project live "@lcodex reply with the single word picked" >/dev/null; sleep 6
  shot "a delivery sent while the /new picker is open"
  if tmux capture-pane -p -t "$pane" | grep -q 'enter select'; then echo "live-check: codex-picker: the picker is still open, nothing typed into it"; else echo "live-check: codex-picker: FAIL (the picker was answered)"; rc=1; fi
  if ls -d /work/live/.tmm/agents/lcodex/codex/worktrees/* >/dev/null 2>&1; then echo "live-check: codex-picker: FAIL (a new worktree was created)"; rc=1; fi
  if tmm log --project live --limit 10 | grep -q '] lcodex: picked'; then echo "live-check: codex-picker: FAIL (answered under the picker)"; rc=1; fi
  # A person closes it (Escape: back, keeping the current chat); the capture tick types the line.
  tmux send-keys -t "$pane" Escape
  if timeout 120 bash -c "until tmm log --project live --limit 10 | grep -q '] lcodex: picked'; do sleep 2; done"; then echo "live-check: codex-picker: after Escape the held line was typed and answered"; else echo "live-check: codex-picker: FAIL (no answer after the picker closed)"; rc=1; fi
  shot "after Escape"
  n=$(tmm log --project live --limit 20 | grep -c 'single word picked' || true)
  [ "$n" = 1 ] || { echo "live-check: codex-picker: FAIL (the line is in the room $n times)"; rc=1; }
  # Round 1 (validator's note 10): a menu whose footer leads with `space`, not `enter`.
  sleep 3
  tmux send-keys -t "$pane" -l /experimental; sleep 1; tmux send-keys -t "$pane" Enter; sleep 3; shot "/experimental opened"
  tmux capture-pane -p -t "$pane" | grep -q 'esc save/close' || { echo "live-check: codex-picker: FAIL (no /experimental menu to test against)"; exit 1; }
  tmm send --project live "@lcodex reply with the single word toggled" >/dev/null; sleep 6
  shot "a delivery sent while /experimental is open"
  if tmux capture-pane -p -t "$pane" | grep -q 'esc save/close'; then echo "live-check: codex-picker: /experimental is still open, nothing typed into it"; else echo "live-check: codex-picker: FAIL (the /experimental menu was answered)"; rc=1; fi
  if tmm log --project live --limit 10 | grep -q '] lcodex: toggled'; then echo "live-check: codex-picker: FAIL (answered under /experimental)"; rc=1; fi
  tmux send-keys -t "$pane" Escape
  if timeout 120 bash -c "until tmm log --project live --limit 10 | grep -q '] lcodex: toggled'; do sleep 2; done"; then echo "live-check: codex-picker: after Escape on /experimental the held line was typed and answered"; else echo "live-check: codex-picker: FAIL (no answer after /experimental closed)"; rc=1; fi
  n=$(tmm log --project live --limit 20 | grep -c 'single word toggled' || true)
  [ "$n" = 1 ] || { echo "live-check: codex-picker: FAIL (the toggled line is in the room $n times)"; rc=1; }
  exit $rc
fi

if [ "$check" = long-echo ]; then
  # Board #279 (ruling 279-1, M1): does any real CLI hand its prompt hook a CUT of a long line, or a line in pieces?
  # The receipt's truncation side exists for such a cut; by source no hook cuts. What is measured is the text the
  # RECEIPT receives: each CLI's hook payload as the helper reads it, tapped in this container's own copy of the helper
  # (one line after its read, writing the payload to $tap; the gateway rewrites the helper at a spawn, so the tap is
  # put after each spawn and checked before and after each line: 'no-tap' is never a pass). The comparison runs here
  # (long-echo.mjs below); what leaves is ONE verdict per backend, length and shape, each figure its own token, and
  # the receipt on main in words: never the line, the hook's text or a pane. Every verdict is for an IDLE, READY CLI.
  [ -f "$HOME/.codex/config.toml" ] || { echo "live-check: long-echo: skipped: ~/.codex/config.toml not staged"; exit 2; }
  pi_user
  omp_user
  rc=0
  ok() { echo "live-check: long-echo: $1"; }; bad() { echo "live-check: long-echo: FAIL ($1)"; rc=1; }
  until_ok() { local t=$1 what=$2; shift 2; local end=$((SECONDS + t)); until "$@"; do [ $SECONDS -ge $end ] && { ok "timed out after ${t}s: $what"; return 1; }; sleep 0.5; done; }
  pending() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT count(*) AS n FROM deliveries WHERE win = ?").get(process.argv[2]).n)' "$cfg/state.db" "$1"; }
  settled() { [ "$(pending "$1")" = 0 ]; }
  idle() { tmm agent list --project live | grep -q "$1 \[[a-z]*\] idle"; }
  gpane() { tmux list-panes -a -F '#{pane_id} #{window_name}' | awk -v w="$1" '$2==w{print $1; exit}'; }
  settled_screen() { local a b; a=$(tmux capture-pane -p -t "$(gpane "$1")" 2>/dev/null); sleep 1; b=$(tmux capture-pane -p -t "$(gpane "$1")" 2>/dev/null); [ -n "$a" ] && [ "$a" = "$b" ]; }
  ready() { idle "$1" && [ ! -e "/work/live/.tmm/agents/$1/starting" ] && settled_screen "$1"; }
  # Idle again, or false at its deadline: every verdict is for an idle, ready CLI, so a CLI still busy stops its backend.
  pace() { local end=$((SECONDS + 300)); until idle "$1"; do [ $SECONDS -ge $end ] && return 1; sleep 0.5; done; }
  # A pane is ONE word of a closed set, never its text (ruling 258-3 (P2)), as in ctx-echo.
  pane_class() { if grep -qiE 'api key|apikeyhelper|missing environment variable|not set in the login'; then echo no-credential; else echo no-echo; fi; }
  # The store, read only, per LINE (its marker): a row of an earlier line still pending must not answer for this one.
  owed() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT count(*) AS n FROM deliveries WHERE win = ? AND instr(line, ?) > 0").get(process.argv[2],process.argv[3]).n)' "$cfg/state.db" "$1" "$2"; }
  line_settled() { [ "$(owed "$1" "$2")" = 0 ]; }
  warned() { node --no-warnings -e 'const {DatabaseSync}=require("node:sqlite");const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare("SELECT count(*) AS n FROM activity WHERE win = ? AND kind = ? AND substr(text, 1, length(?)) = ? AND instr(text, ?) > 0").get(process.argv[2],"warn",process.argv[3],process.argv[3],process.argv[4]).n)' "$cfg/state.db" "$1" "$2" "$3"; }
  said() { [ "$(warned "$1" unconfirmed "$2")" != 0 ] || [ "$(warned "$1" undelivered "$2")" != 0 ]; }
  helper="$cfg/agent-notifications/tmux-mobile-agent-notify"
  tap=/work/le-tap; mkdir -p "$tap" /work/le
  tapped() { grep -q '# long-echo tap$' "$helper"; }
  put_tap() {
    tapped && return 0
    # shellcheck disable=SC2016 # the line is the helper's own text, expanded when the helper runs
    sed -i 's|^IFS= read -r payload \|\| true$|&\n[ -n "$payload" ] \&\& printf "%s\\n" "$payload" > /work/le-tap/"$now-$$".json # long-echo tap|' "$helper"
    tapped
  }
  # The comparator: the hook's prompt as the product reads it (agent_notifications::prompt_text: a string, or the text
  # parts joined by newlines) against the body as the product types it ('@' as U+FF20 into codex, omp and pi) after its
  # stamp. A prompt's line is known BY CONSTRUCTION (ruling 279-3 (9)): every cell's filler words carry that cell's own
  # tag (t<NN>n<NNNNN>), so a tapped prompt is a piece of THIS line (its marker or its tag), a prompt of ANOTHER cell's
  # line (another tag: a late arrival), or a prompt with no word of the check (a CLI's placeholder, a person). The cells'
  # results go to a file, and the run's end is decided from it by the same module ('end'), so the decision is testable.
  cat > /work/le/long-echo.mjs <<'JS'
import { mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
const canon = (s) => s.replace(/\s/gu, '').replaceAll('\uff20', '@');
// The shapes this tool reads, and no others (ruling 279-4 (c), FAIL CLOSED): a payload with no 'prompt' is no prompt
// (a Stop, a notification); a string prompt is its text; an array of parts each an object whose type is absent or
// 'text' with a string text is those texts joined by newlines (empty: no prompt, as the product's prompt_text). ANY
// other prompt, or a file that is not JSON, is UNREADABLE: its cell is not measured.
const UNREADABLE = Symbol('unreadable');
const promptOf = (p) => {
  if (p === null || typeof p !== 'object' || Array.isArray(p)) return UNREADABLE;
  if (!Object.hasOwn(p, 'prompt')) return null;
  const v = p.prompt;
  if (typeof v === 'string') return v;
  if (!Array.isArray(v) || !v.every((x) => x !== null && typeof x === 'object' && (!Object.hasOwn(x, 'type') || x.type === 'text') && typeof x.text === 'string')) return UNREADABLE;
  const t = v.map((x) => x.text).join('\n');
  return t === '' ? null : t;
};
const head = /^\[tmm chat \d{4}-\d\d-\d\d \d\d:\d\d( ctx \d{1,3}%)?\] [^:\n]+: /u;
// No word boundary: a composer that drops a break glues two words (t07n00001t07n00002), and each is still read.
const ANY_TAG = /t(\d\d)n\d{5}|LE279-[a-z]+-\d+-[a-z]+-t(\d\d)/gu;
const tagsOf = (t) => new Set([...t.matchAll(ANY_TAG)].map((m) => m[1] ?? m[2]));
const nums = (t, tag) => [...t.matchAll(new RegExp(`t${tag}n(\\d{5})`, 'gu'))].map((m) => Number(m[1]));
const after = (t) => { const s = t.trimStart(); const m = head.exec(s); return m ? s.slice(m[0].length) : null; };
/** One prompt that is this line's only piece, against the body. */
function one(t, body, tag) {
  const cb = canon(body);
  const rest = after(t);
  if (rest === null) {
    const at = canon(t).indexOf(cb);
    return at < 0 ? 'other no-stamp' : `other wrapped before ${at} after ${canon(t).length - at - cb.length}`;
  }
  if (rest === body) return t !== t.trimStart() ? 'whole canon leading-blank' : 'whole';
  const cr = canon(rest);
  if (cr === cb) {
    if (rest.replace(/\r\n?/gu, '\n') === body) return 'whole canon line-ends';
    if (rest.replace(/\s+$/u, '') === body.replace(/\s+$/u, '')) return 'whole canon trailing-blank';
    if (rest.split('\n').length !== body.split('\n').length) return 'whole canon wrapped-newline';
    return 'whole canon other-whitespace';
  }
  const n = nums(rest, tag);
  if (cb.startsWith(cr)) return `prefix ${cr.length} of ${cb.length} last word ${n.length ? Math.max(...n) : 0}`;
  if (cb.endsWith(cr)) return 'other suffix';
  if (cb.includes(cr)) return 'other inside';
  if (cr.includes(cb)) return 'other longer';
  return 'other different';
}
/** The verdict of one cell: its own word, then the prompts of other lines and the stray ones, each its own count. */
export function verdict(prompts, body, marker, tag) {
  const own = prompts.filter((t) => t.includes(marker) || tagsOf(t).has(tag));
  const foreign = prompts.filter((t) => !own.includes(t) && tagsOf(t).size > 0).length;
  const stray = prompts.length - own.length - foreign;
  let v;
  // About the TAP, not the hook (ruling 279-5 (c)): whether a prompt reached the hook in a reported cell is not established.
  if (own.length === 0) v = stray === 0 ? 'the tap holds no prompt' : `the tap holds ${stray} prompts without the line`;
  else if (own.length === 1) v = one(own[0], body, tag);
  else {
    const each = own.map((t) => one(t, body, tag));
    if (each.every((x) => x.startsWith('whole'))) v = `whole ${own.length} times`;
    else {
      // A split: DIFFERENT parts of this line, in order, that together are the line (the first after its stamp).
      const ranges = own.map((t) => { const n = nums(t, tag); return n.length ? [Math.min(...n), Math.max(...n)] : null; });
      const apart = ranges.every((r, i) => r && (i === 0 || r[0] > ranges[i - 1][1]));
      const joined = canon((after(own[0]) ?? own[0]) + own.slice(1).join(''));
      v = apart && joined === canon(body) ? `split ${own.length} words ${ranges.map((r) => `${r[0]} to ${r[1]}`).join(' ')}` : `other ${own.length} prompts hold its words`;
    }
  }
  return `${v}; prompts of another line ${foreign}; prompts without a word of the check ${stray}`;
}
/** The tapped prompts, in order, and how many tapped payloads the tool could not read. */
const tapped = (dir) => {
  let unreadable = 0;
  const prompts = readdirSync(dir).filter((f) => f.endsWith('.json')).sort().flatMap((f) => {
    let t;
    // Bytes that are not UTF-8 are unreadable too: a lenient decode would turn them into U+FFFD and a prompt.
    try { t = promptOf(JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(readFileSync(`${dir}/${f}`)))); } catch { t = UNREADABLE; }
    if (t === UNREADABLE) { unreadable += 1; return []; }
    return t === null ? [] : [t];
  });
  return { prompts, unreadable };
};
/** A cell's line from its tap: not measured when any payload could not be read, else the verdict. */
// THE AGREEMENT of the tap and the product's outcome for the row, both read after the final pace (ruling 279-5 (b)):
// whole and settled is the measured good case; whole and NOT settled is the forward side failing (its own word, the run
// fails); no prompt of the line in the tap and SETTLED is not measured (the tap missed what the receipt saw); no prompt
// of the line and REPORTED is counted, resting on the product's report (main's receipt settles any echo that holds the
// line or is held in it, so a report says it was handed neither). <outcome>: settled | reported | both | none.
export function cell(dir, body, marker, tag, outcome) {
  const { prompts, unreadable } = tapped(dir);
  if (unreadable > 0) return `not-measured unreadable ${unreadable} payloads`;
  const v = verdict(prompts, body, marker, tag);
  const word = v.split(';')[0];
  const settled = outcome === 'settled' || outcome === 'both';
  if (word.startsWith('the tap holds')) {
    if (settled) return 'not-measured tap-missed: the row was settled and the tap holds no prompt of its line';
    if (outcome !== 'reported') return 'not-measured no-outcome';
  } else if (word.startsWith('whole') && !settled) return v.replace(word, `${word} not settled`);
  return v;
}
/** The run's end from the cells' file (one line each: 'backend <b>', 'cell <b> <verdict...>', 'not-measured <b> <why>'):
 * FAIL on any prefix, split, other, whole twice or more, not measured, or a backend with no whole cell; else PASS.
 * The counts are said either way, the cells whose tap holds no prompt of the line by their two words. */
export function end(text) {
  const lines = text.split('\n').filter(Boolean);
  const backends = lines.filter((l) => l.startsWith('backend ')).map((l) => l.split(' ')[1]);
  const cells = lines.filter((l) => l.startsWith('cell ')).map((l) => { const [, b, ...v] = l.split(' '); return { b, v: v.join(' ').split(';')[0] }; });
  const not = lines.filter((l) => l.startsWith('not-measured ')).length;
  const unreadable = lines.filter((l) => l.startsWith('not-measured ') && l.includes(' unreadable ')).length;
  const count = (p) => cells.filter((c) => p(c.v)).length;
  const c = {
    whole: count((v) => v === 'whole'), canon: count((v) => v.startsWith('whole canon') && !v.endsWith(' not settled')), twice: count((v) => /^whole \d+ times/u.test(v)),
    prefix: count((v) => v.startsWith('prefix')), split: count((v) => v.startsWith('split')), other: count((v) => v.startsWith('other')),
    none: count((v) => v === 'the tap holds no prompt'), without: count((v) => /^the tap holds \d+ prompts without the line$/u.test(v)),
    unsettled: count((v) => v.endsWith(' not settled')),
  };
  const empty = backends.filter((b) => !cells.some((x) => x.b === b && (x.v === 'whole' || x.v.startsWith('whole canon')))).length;
  const fail = c.prefix + c.split + c.other + c.twice + c.unsettled + not + empty > 0;
  return { fail, line: `${fail ? 'FAIL' : 'PASS'}: cells ${cells.length}: whole ${c.whole}, whole canon ${c.canon}, whole twice or more ${c.twice}, prefix ${c.prefix}, split ${c.split}, other ${c.other}, whole not settled ${c.unsettled}, the tap holds no prompt ${c.none}, the tap holds prompts without the line ${c.without}; not measured ${not}, of which a tap the tool could not read ${unreadable}; backends with no whole cell ${empty}` };
}
const [mode, a, b, c, d] = process.argv.slice(2);
if (mode === 'body') {
  // body <marker> <tag> <length> <shape>: exactly <length> characters of body (the address and the stamp come on top;
  // the last word may be cut), numbered words carrying the cell's tag, ~100 characters a line for 'many'.
  const len = Number(c); let out = `${a} reply with the single word ok; the rest is numbered filler:`; let k = 0; let col = out.length;
  while (out.length < len) { k += 1; const w = `t${b}n${String(k).padStart(5, '0')}`; const sep = d === 'many' && col > 90 ? '\n' : ' '; col = sep === '\n' ? w.length : col + 1 + w.length; out += sep + w; }
  process.stdout.write(out.slice(0, len));
} else if (mode === 'verdict') {
  // verdict <tap dir> <body file> <marker> <tag> <outcome>
  process.stdout.write(cell(a, readFileSync(b, 'utf8'), c, d, process.argv[7]));
} else if (mode === 'count') {
  process.stdout.write(String(tapped(a).prompts.filter((t) => t.includes(b)).length));
} else if (mode === 'end') {
  const r = end(readFileSync(a, 'utf8'));
  process.stdout.write(`${r.line}\n`);
  process.exit(r.fail ? 1 : 0);
} else if (mode === 'self-test') {
  // Inert cases, one per verdict word and each control of ruling 279-3 (8); none of their text may reach the output (a
  // credential-shaped fragment in each).
  const body = 'LE279-self-test-1-one-t07 x sk-INERT279 t07n00001 t07n00002\nt07n00003 t07n00004';
  const late = '[tmm chat 2026-12-12 06:29] human: LE279-self-test-1-one-t06 t06n00001 t06n00002';
  const s = '[tmm chat 2026-12-12 06:30] human: ';
  const tail = (v) => `${v}; prompts of another line 0; prompts without a word of the check 0`;
  const cases = [
    [[`${s}${body}`], tail('whole')], [[`${s}${body}  `], tail('whole canon trailing-blank')], [[`${s}${body.replace('\n', '\r\n')}`], tail('whole canon line-ends')],
    [[`${s}${body.replace('\n', ' ')}`], tail('whole canon wrapped-newline')], [[`\n${s}${body}`], tail('whole canon leading-blank')],
    [[`${s}${body.slice(0, 56)}`], tail('prefix 52 of 73 last word 1')],
    [[`${s}${body.slice(0, 49)}`, body.slice(49)], tail('split 2 words 1 to 1 2 to 4')],
    [[`${s}${body}`, `${s}${body}`], tail('whole 2 times')],
    [[`${s}${body}`, late], 'whole; prompts of another line 1; prompts without a word of the check 0'],
    [[late], 'the tap holds no prompt; prompts of another line 1; prompts without a word of the check 0'],
    [['[Pasted text #1 +40 lines]'], tail('the tap holds 1 prompts without the line').replace('check 0', 'check 1')], [[], tail('the tap holds no prompt')],
    [[`${s}x ${body.slice(30)}`], tail('other different')], [[`${s}${body.slice(30)}`], tail('other suffix')], [[body.slice(30)], tail('other no-stamp')],
    [[`<user_query>${s}${body}</user_query>`], tail('other wrapped before 42 after 13')], [[`${s}${body.slice(5, 60)}`], tail('other inside')],
    [[`${s}${body} and more`], tail('other longer')], [[`${s}${body}`, 't07n00002 again'], tail('other 2 prompts hold its words')],
  ];
  let bad = 0;
  for (const [prompts, want] of cases) { const got = verdict(prompts, body, 'LE279-self-test-1-one-t07', '07'); if (got !== want || /INERT|sk-/u.test(got)) { bad += 1; process.stdout.write(`case ${want} differs\n`); } }
  const ends = [
    ['backend a\ncell a whole; x\ncell a the tap holds no prompt; x\n', false], ['backend a\nbackend b\ncell a whole; x\nnot-measured b no-tap\n', true],
    ['backend a\ncell a whole; x\ncell a whole not settled; x\n', true], ['backend a\ncell a whole canon line-ends not settled; x\n', true],
    ['backend a\nbackend b\ncell a whole; x\ncell b the tap holds no prompt; x\n', true], ['backend a\ncell a whole 2 times; x\ncell a whole; x\n', true],
    ['backend a\ncell a prefix 3 of 9 last word 0; x\ncell a whole; x\n', true], ['backend a\ncell a whole canon line-ends; x\n', false],
    ['backend a\ncell a whole; x\nnot-measured a unreadable 1 payloads in its 1500 one line\n', true], ['backend a\ncell a whole; x\nnot-measured a no-outcome after its 8192 one line\n', true],
  ];
  for (const [text, fail] of ends) if (end(text).fail !== fail) { bad += 1; process.stdout.write(`end ${fail ? 'FAIL' : 'PASS'} differs\n`); }
  // Ruling 279-4 (b), (c): a tap file the tool cannot read makes its cell not measured, whatever else the tap holds.
  const taps = [
    [['{"prompt": "x" sk-INERT279'], 'not-measured unreadable 1 payloads'],
    [[JSON.stringify({ prompt: [{ type: null, text: 'x' }] })], 'not-measured unreadable 1 payloads'],
    [[JSON.stringify({ prompt: [{ type: 7, text: 'x' }] })], 'not-measured unreadable 1 payloads'],
    [[JSON.stringify({ prompt: null })], 'not-measured unreadable 1 payloads'],
    [[JSON.stringify({ prompt: { text: 'x' } }), JSON.stringify({ prompt: `${s}${body}` })], 'not-measured unreadable 1 payloads'],
    [[JSON.stringify({ hook_event_name: 'Stop' }), JSON.stringify({ prompt: [{ type: 'text', text: `${s}${body}` }] })], tail('whole')],
    [[JSON.stringify({ prompt: [{ text: `${s}${body}` }] })], tail('whole')],
    [[Buffer.from([0x7b, 0x22, 0x70, 0x72, 0x6f, 0x6d, 0x70, 0x74, 0x22, 0x3a, 0x22, 0xff, 0x22, 0x7d])], 'not-measured unreadable 1 payloads'],
    // The table of four (279-5 (b)), and the outcome the wait cannot have left (none).
    [[JSON.stringify({ prompt: `${s}${body}` })], tail('whole'), 'settled'], [[JSON.stringify({ prompt: `${s}${body}` })], tail('whole'), 'both'],
    [[JSON.stringify({ prompt: `${s}${body}` })], tail('whole not settled'), 'reported'],
    [[], 'not-measured tap-missed: the row was settled and the tap holds no prompt of its line', 'settled'],
    [[JSON.stringify({ hook_event_name: 'Stop' })], 'not-measured tap-missed: the row was settled and the tap holds no prompt of its line', 'both'],
    [[], tail('the tap holds no prompt'), 'reported'], [[JSON.stringify({ prompt: 'a person typed this' })], tail('the tap holds 1 prompts without the line').replace('check 0', 'check 1'), 'reported'],
    [[], 'not-measured no-outcome', 'none'],
  ];
  for (const [files, want, outcome = 'settled'] of taps) {
    const d = mkdtempSync(`${tmpdir()}/le279-`);
    files.forEach((f, i) => writeFileSync(`${d}/${i}.json`, f));
    const got = cell(d, body, 'LE279-self-test-1-one-t07', '07', outcome);
    rmSync(d, { recursive: true, force: true });
    if (got !== want || /INERT|sk-/u.test(got)) { bad += 1; process.stdout.write(`tap ${want} differs\n`); }
  }
  process.stdout.write(bad ? `self-test ${bad} differ\n` : 'self-test ok\n');
  process.exit(bad ? 1 : 0);
}
JS
  case "$(node /work/le/long-echo.mjs self-test)" in
    "self-test ok") ok "self-test: every verdict word and the run's end come out of the comparator for their inert cases, with none of their text" ;;
    *) bad "the comparator's self-test"; exit 1 ;;
  esac
  cells=/work/le/cells; : > "$cells"
  # Every 'not measured', at any level, is a line of the cells' file, and the end fails on it (ruling 279-3 (3)).
  not_measured() { echo "not-measured $1 $2" >> "$cells"; verdict_line "$1" "not-measured $2"; }
  verdict_line() { ok "$1 ($($1 --version 2>&1 | head -1)): $2"; }
  n=0
  for b in codex claude pi omp dsh; do
    echo "backend $b" >> "$cells"
    w=le$b; extra=""; [ $b = pi ] && extra="--model ust/claude-haiku-5-5 --effort low"
    tmm registry save --name "$w" --backend "$b" $extra --system "Live check agent. Answer in one short line." >/dev/null
    if ! tmm spawn "$w" --project live >/dev/null 2>&1; then not_measured "$b" did-not-start; continue; fi
    if ! until_ok 120 "$w ready" ready "$w"; then not_measured "$b" not-ready; tmm agent remove "$w" --project live >/dev/null || true; continue; fi
    put_tap || { not_measured "$b" no-tap; tmm agent remove "$w" --project live >/dev/null || true; continue; }
    rm -f "$tap"/*.json
    ctl="LE279-CTRL-$b reply with the single word ok"
    tmm send --project live "@$w $ctl" >/dev/null
    if ! until_ok 120 "$w's control line settled" settled "$w"; then
      not_measured "$b" "$(tmux capture-pane -p -t "$(gpane "$w")" 2>/dev/null | pane_class)"
      tmm agent remove "$w" --project live >/dev/null || true; continue
    fi
    if ! pace "$w"; then not_measured "$b" not-idle; tmm agent remove "$w" --project live >/dev/null || true; continue; fi
    if [ "$(node /work/le/long-echo.mjs count "$tap" "LE279-CTRL-$b")" = 0 ]; then
      not_measured "$b" no-tap; tmm agent remove "$w" --project live >/dev/null || true; continue
    fi
    verdict_line "$b" "measured, the control line reached the tap"
    picker=no; case $b in codex|omp|pi) picker=yes ;; esac
    # The cells: 8192 for the one-line shape only (ruling 279-3 (6)), then 1500, 16384 and 65536 in both shapes.
    for cell in "1500 one" "1500 many" "8192 one" "16384 one" "16384 many" "65536 one" "65536 many"; do
      len=${cell% *}; shape=${cell#* }; n=$((n + 1)); tag=$(printf '%02d' "$n")
      marker="LE279-$b-$len-$shape-t$tag"
      node /work/le/long-echo.mjs body "$marker" "$tag" "$len" "$shape" > "/work/le/$marker.sent"
      real=$(node -e 'process.stdout.write(String([...require("node:fs").readFileSync(process.argv[1], "utf8")].length))' "/work/le/$marker.sent")
      # The body as the product types it: the address and the body, '@' as U+FF20 where it opens a picker.
      { printf '@%s ' "$w"; cat "/work/le/$marker.sent"; } > "/work/le/$marker.line"
      if [ $picker = yes ]; then sed -i 's/@/\xef\xbc\xa0/g' "/work/le/$marker.line"; fi
      tapped || { not_measured "$b" "no-tap before its $len $shape line"; break; }
      rm -f "$tap"/*.json
      tmm send --project live "@$w $(cat "/work/le/$marker.sent")" >/dev/null
      # Settled, or said (unconfirmed, or undelivered: the door could not type it), whichever comes first.
      done_or_said() { line_settled "$w" "$marker" || said "$w" "$marker"; }
      # Neither at the deadline: the product has said nothing about the row, so nothing is known of the hook (279-4 (a)).
      if ! until_ok 400 "$w's $len $shape line settled or reported" done_or_said; then not_measured "$b" "no-outcome after its $len $shape line"; break; fi
      # The pace after a cell decides what the NEXT cell is typed into (279-3 (11)): a CLI still busy ends its backend.
      if ! pace "$w"; then not_measured "$b" "not-idle after its $len $shape line"; break; fi
      tapped || { not_measured "$b" "no-tap after its $len $shape line"; break; }
      # Both facts after the final pace, the TAP FIRST (a copy), then the product's outcome for the row (279-5 (b)): a
      # prompt that lands between the two reads can only make the cell not measured or a FAIL, never a pass.
      snap="/work/le/$marker.tap"; mkdir -p "$snap"; cp "$tap"/*.json "$snap"/ 2>/dev/null || true
      got=no; line_settled "$w" "$marker" && got=yes
      rep=no; [ "$(warned "$w" unconfirmed "$marker")" != 0 ] && rep=yes
      und=no; [ "$(warned "$w" undelivered "$marker")" != 0 ] && und=yes
      outcome=none; [ $rep = yes ] || [ $und = yes ] && outcome=reported
      [ $got = yes ] && { [ $outcome = reported ] && outcome=both || outcome=settled; }
      v=$(node /work/le/long-echo.mjs verdict "$snap" "/work/le/$marker.line" "$marker" "$tag" "$outcome")
      case "$v" in not-measured\ *) not_measured "$b" "${v#not-measured } in its $len $shape line"; continue ;; esac
      echo "cell $b $v" >> "$cells"
      ok "$b $len $shape: body $real characters: $v; settled $got; unconfirmed report $rep; undelivered $und"
    done
    tmm agent remove "$w" --project live >/dev/null || true
  done
  ok "not measured (listed): kiro (its real CLI needs the owner's key, ask 39382), kimi and grok (not installed); under C a cut there, if one exists, is reported unconfirmed for a line that partly arrived"
  ok "not measured (said): a line pasted while a CLI starts, in a picker, or busy; every verdict above is for an idle, ready CLI"
  rc=0; result=$(node /work/le/long-echo.mjs end "$cells") || rc=1
  echo "live-check: long-echo: $result"
  exit $rc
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
  honoured() {
    local rc=0
    for limit in 2000 none; do
      H=$(mktemp -d); cp "$HOME/.codex/config.toml" "$H/"
      { echo '# live-check profile'; [ "$limit" = none ] || echo "model_auto_compact_token_limit = $limit"; } > "$H/tmm-limit.config.toml"
      out=$(cd "$H" && CODEX_HOME="$H" timeout 240 codex exec --profile tmm-limit --skip-git-repo-check "Reply with the single word ready." 2>&1 | tail -2 | tr '\n' ' ')
      # codex compares the limit before its NEXT request: a second turn on the same chat.
      out="$out / $(cd "$H" && CODEX_HOME="$H" timeout 240 codex exec --profile tmm-limit --skip-git-repo-check resume --last "Reply with the single word again." 2>&1 | tail -2 | tr '\n' ' ')"
      n=$(cat "$H"/sessions/*/*/*/*.jsonl 2>/dev/null | grep -c '"type":"compacted"' || true)
      echo "live-check: codex-limit: profile limit $limit: compactions $n; codex said: ${out:0:160}"
      case "$limit:$n" in 2000:0) echo "live-check: codex-limit: FAIL (the profile's limit was not taken)"; rc=1 ;; none:[1-9]*) echo "live-check: codex-limit: FAIL (compacted with no limit)"; rc=1 ;; esac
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
