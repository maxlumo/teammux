# live-check's kiro-v3 check (board #226), SOURCED by live-check.sh once the gateway is up; the inert rows of
# scripts/live-docker.test.ts source it with stand-in tmm, kiro-cli, tmux and sed on PATH. Needs: $KIRO_KEY (an
# UNEXPORTED shell variable), $cfg (the rig's config dir); optional KV3_OUT, KV3_WS, KV3_POLL, KV3_MAX_WAIT (tests).
#
# Rulings 226-10 (A) and 226-11 (A): THE RIG STOPS BY CONSTRUCTION. Every action (a tmm or kiro call, a door change,
# a resize, a wait for an answer) is one `step` of the list below, and nothing calls tmm, kiro-cli or tmux outside
# `step`. A step, in order: looks at the panes it names that exist and fails WITHOUT acting if one shows a prompt of
# kiro's own (a login, a sign-in, a trust or a migration question); runs its action; checks the action's exit; looks
# at the named panes again; waits for the expected answer in the room within its deadline. Every command whose status
# decides a step has its own status read (no pipeline answers for it). The first failure marks the run aborted, and
# every later step is "not run": nothing is typed, nothing moved. The run then exits non-zero. Pure file reads are
# `kv3_read`s between steps (skipped once aborted) or the facts collected after the steps.
# Ruling 226-11 (B): NO RAW BYTE LEAVES. Everything kiro, a pane, a hook or a tool wrote stays under $out, which dies
# with the container. The rig writes its own REPORT, one line per fact, into $out/report.grammar; the export program
# (kiro-export.mjs) emits it only if every line is in its closed grammar, beside a tripwire count of the key over
# every staged raw byte. When a step fails, the report says which step and how, never what was on the screen.
# The keyed phase (the gateway's start, the steps, the facts) runs in a CHILD whose stdout and stderr are the log and
# which holds no other descriptor (bounded completion of 226-11, validator note 62: an inherited descriptor to the
# real output let any process write past the grammar); the parent, which alone holds the real output, runs nothing
# but the export program after the child has ended.
# THE MODEL: the guard is against a key ECHOED into what an agent or a person reads (a pane, a hook payload, a tool's
# output, a file kiro wrote). A CLI that deliberately opens another process's descriptors, or sends the key over the
# network, is outside it: it holds the key and the network already.
kv3_lib=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# Board #258: kiro-ctx's step list and facts (kctx_main), run on this same road.
. "$kv3_lib/kiro-ctx.sh"
out=${KV3_OUT:-/work/kiro-out}
ws=${KV3_WS:-/work/live}
mkdir -p "$out/frames"
set +e +o pipefail
kv3_prompt='log ?in|sign ?in|trust this|switch to v3|keep v2|\[y/n\]'
kv3_n=0
kv3_failed=""
rep() { echo "$*" >>"$out/report.grammar"; }

# The pane of window $1 by the ONE lookup (agent-idle.sh's gpane, board #292): kv3_p its id; 1 no window has that name
# (the 'before' phase skips it); 2 any other answer, said in kv3_why (never skipped).
kv3_pane() {
  local r
  kv3_p=$(gpane "$1") || { r=$?; [ "$r" = 1 ] && return 1; case $r in 2) kv3_why="list-failed" ;; 3) kv3_why="two-panes $1" ;; *) kv3_why="refused-name $1" ;; esac; return 2; }
}

# Look at each named window ("-": none) and save its frame as frames/<label>-<window>.txt. $1 phase: "before" (a
# missing pane is skipped: the action may create it) or "after" (a missing pane fails). 1 on a failure.
kv3_look() {
  local phase=$1 agents=$2 label=$3 w rc
  [ "$agents" = - ] && return 0
  for w in ${agents//,/ }; do
    kv3_pane "$w"; rc=$?
    [ "$rc" = 2 ] && return 1
    if [ "$rc" != 0 ]; then [ "$phase" = before ] && continue; kv3_why="no-pane $w"; return 1; fi
    [ "$phase" = before ] && kv3_seen=$((kv3_seen + 1))
    KV3_PHASE=$phase tmux capture-pane -p -t "$kv3_p" >"$out/frames/$label-$w.txt" || { kv3_why="capture-failed $w"; return 1; }
    grep -qiE "$kv3_prompt" "$out/frames/$label-$w.txt"; rc=$?
    [ "$rc" = 0 ] && { kv3_why="prompt-$phase $w"; return 1; }
    [ "$rc" = 1 ] || { kv3_why="capture-failed $w"; return 1; }
  done
  return 0
}

# step NAME AGENTS ANSWER DEADLINE -- ACTION...
#   AGENTS   comma-separated windows looked at before the action, after it, and at every poll ("-": none)
#   ANSWER   an extended regex the room must show within DEADLINE seconds ("-": none; with AGENTS, the panes are
#            then watched for DEADLINE seconds)
step() {
  local name=$1 agents=$2 answer=$3 deadline=$4 rc t=0 room
  shift 5
  # Tests only (the inert table): a shorter longest wait; the logic is the same.
  [ -n "${KV3_MAX_WAIT:-}" ] && [ "$deadline" -gt "$KV3_MAX_WAIT" ] && deadline=$KV3_MAX_WAIT
  kv3_n=$((kv3_n + 1))
  local tag="step $kv3_n $name agents=$agents answer=$([ "$answer" = - ] && echo no || echo yes)"
  if [ -n "$kv3_failed" ]; then echo "$tag pre=0: not run" >>"$out/steps.txt"; rep "step $kv3_n $name not run"; return 1; fi
  export KV3_STEP=$kv3_n
  kv3_why="" kv3_seen=0
  if kv3_look before "$agents" "$name-before"; then
    "$@"; rc=$?
    if [ "$rc" != 0 ]; then kv3_why="exit $rc"
    elif ! kv3_look after "$agents" "$name-0"; then :
    elif [ "$answer" != - ] || [ "$agents" != - ]; then
      while :; do
        if [ "$answer" != - ]; then
          room=$(tmm log --project live --limit 40); rc=$?
          [ "$rc" = 0 ] || { kv3_why="poll-exit $rc"; break; }
          grep -qE "$answer" <<<"$room" && break
        fi
        [ "$t" -ge "$deadline" ] && { [ "$answer" = - ] || kv3_why="no-answer"; break; }
        sleep "${KV3_POLL:-2}"; t=$((t + 2))
        kv3_look after "$agents" "$name-$(printf %03d "$t")" || break
      done
    fi
  fi
  export KV3_STEP=out
  tag="$tag pre=$kv3_seen"
  if [ -n "$kv3_why" ]; then
    kv3_failed="step $kv3_n ($name): $kv3_why"
    echo "$tag: FAILED: $kv3_why" >>"$out/steps.txt"; rep "step $kv3_n $name FAILED $kv3_why"
    return 1
  fi
  echo "$tag: ok" >>"$out/steps.txt"; rep "step $kv3_n $name ok"
}

# Actions with their own redirections, each called only by `step`.
kv3_to() { local f=$1; shift; "$@" >"$out/$f" 2>&1; }
# The end's agent list, printed for a person (staged raw, read again only by the tripwire's count), and each agent's
# state word by the ONE reader (agent_state, board #291): the report's state line is read from that word, never from
# the printed list.
kv3_list_end() { tmm agent list --project live >"$out/agent-list-end.txt" 2>&1 || return $?; local a s; for a in lk3 lk2; do s=$(agent_state "$a") || s="could not be read"; echo "$a $s"; done >"$out/states-end.txt"; }
kv3_expect() { local want=$1; shift; "$@"; [ "$?" = "$want" ]; }
kv3_set_key() { printf '%s' "$KIRO_KEY" | tmm agent backends set kiro KIRO_API_KEY; [ "${PIPESTATUS[1]}" = 0 ]; }
kv3_versions() { kiro-cli --version >"$out/versions-$1.txt" 2>&1; }
kv3_step1() { KIRO_API_KEY="$KIRO_KEY" timeout 180 kiro-cli chat --no-interactive --v3 "Reply with the single word ok and nothing else." >"$out/step1.txt" 2>&1; }
# kv3_ps <agent>: the agent's pane process id and the process table, staged raw (read by kiro_facts.py only).
kv3_ps() { kv3_pane "$1" && tmux display -p -t "$kv3_p" '#{pane_pid}' >"$out/pane-pid-$1.txt" && ps -axo pid=,ppid=,pgid=,tpgid=,args= >"$out/ps-$1.txt"; }
kv3_resize() { kv3_pane lk3 && tmux resize-window -t "$kv3_p" -x "$1" -y 40; }
kv3_door() { sed -i "s/^kiro_engine = \"$1\"\$/kiro_engine = \"$2\"/" "$cfg/config.toml" && grep -q "^kiro_engine = \"$2\"\$" "$cfg/config.toml"; }
# A pure read between steps (no tmm, kiro-cli or tmux; nothing typed or moved), taken only while the run is not
# aborted, so nothing at all happens after a failed step.
kv3_read() { [ -z "$kv3_failed" ] && "$@"; return 0; }
# The home's declared settings and its launch script at a named moment (raw, staged only).
kv3_snap() {
  local h="$ws/.tmm/agents/$1"
  cp "$h/settings/cli.json" "$out/settings-$1-$2.json" 2>/dev/null
  cp "$h/launch-$1.sh" "$out/launch-$1-$2.sh" 2>/dev/null
  return 0
}
# kiro's places in this HOME: present or absent (names only, from a closed list).
kv3_places() {
  local d n
  for n in dot-kiro:.kiro share-kiro-cli:.local/share/kiro-cli config-kiro:.config/kiro aws:.aws; do
    d="$HOME/${n#*:}"; if [ -e "$d" ]; then rep "kiro-place $1 ${n%%:*} present"; else rep "kiro-place $1 ${n%%:*} absent"; fi
  done
}

# The raw files both keyed checks stage for the tripwire, after their steps (a pure read: nothing typed or moved).
kv3_raw() {
cp "$HOME/server.log" "$out/server.log" 2>/dev/null
# The hooks' record, row by row, for the tripwire (never the whole state.db: it is the product's own key store, #207).
python3 - "$HOME/.config/teammux/state.db" >"$out/activity.txt" 2>&1 <<'PY'
import sqlite3, sys
db = sqlite3.connect(f"file:{sys.argv[1]}?mode=ro", uri=True)
cols = [r[1] for r in db.execute("PRAGMA table_info(activity)")]
for row in db.execute("SELECT * FROM activity ORDER BY id"):
    print(dict(zip(cols, row)))
PY
kv3_raw_st=$?
cp /tmp/kiro-v3-pre.log "$out/pre.log" 2>/dev/null
}

# THE CHILD's body: the gateway, the steps, the facts. Its status says whether a step failed.
kv3_main() {
# The gateway's start is the first step (validator note 73: its failure must stop the run like any other).
step start-gateway - - 0 -- start_gateway
rep "mode $([ -n "${TMM_KIRO_TURNS:-}" ] && echo turns || echo no-turns)"
kv3_places before
agent_def=(--backend kiro --system "Live check agent. Do exactly what you are asked.")
# THE STEP LIST. Its order is the run; the inert table is generated from it (steps.txt), and the export's grammar
# takes its step names from it (each `step <name>` at the start of a line, or after `&& `).
step backends-set - - 0 -- kv3_set_key
step backends-settings - - 0 -- kv3_to backends-settings.txt tmm agent backends settings kiro
step versions-before - - 0 -- kv3_versions before
# One non-interactive V3 answer: a turn on the owner's key, so only in the run without turns.
[ -z "${TMM_KIRO_TURNS:-}" ] && step step1-noninteractive - - 0 -- kv3_step1
step registry-lk3 - - 0 -- kv3_to registry-lk3.txt tmm registry save --name lk3 "${agent_def[@]}"
if [ -z "${TMM_KIRO_TURNS:-}" ]; then
  # No brief and nothing typed: kiro's frames as it paints them, watched for 90 s.
  step spawn-lk3 lk3 - 90 -- kv3_to spawn-lk3.txt tmm spawn lk3 --project live
else
  # The start hold's typed-brief path on V3 (turn 1).
  step spawn-lk3 lk3 '\] lk3: ready-226' 90 -- kv3_to spawn-lk3.txt tmm spawn lk3 --project live --brief "Reply with the single word ready-226."
fi
step agent-list-start - - 0 -- kv3_to agent-list-start.txt tmm agent list --project live
step ps-lk3 lk3 - 0 -- kv3_ps lk3
step resize-w44 lk3 - 2 -- kv3_resize 44
step resize-w80 lk3 - 2 -- kv3_resize 80
step resize-w120 lk3 - 2 -- kv3_resize 120
step resize-w80-back lk3 - 0 -- kv3_resize 80
if [ -n "${TMM_KIRO_TURNS:-}" ]; then
  # ONE tool turn on V3 (turn 2): the tool hook's event and payload shape.
  step tool-lk3 lk3 '\] lk3: done-226' 90 -- tmm send --project live "@lk3 Use your shell tool to run exactly: echo tool-226. Then reply with the single word done-226."
  step versions-after-lk3 - - 0 -- kv3_versions after-lk3
  # V2 -> V3 as #226 built it: a V2 agent (the rig's door at v2 for its spawn, turn 3); the door to v3 and a restart:
  # it KEEPS V2 and its conversation (turn 4); the person's move: one room line, a restart on V3, a fresh
  # conversation (turn 5).
  step door-v2 - - 0 -- kv3_door v3 v2
  step registry-lk2 - - 0 -- kv3_to registry-lk2.txt tmm registry save --name lk2 "${agent_def[@]}"
  step spawn-lk2 lk2 '\] lk2: noted' 90 -- kv3_to spawn-lk2.txt tmm spawn lk2 --project live --brief "Remember the word heron-226 and reply with the single word noted."
  kv3_read kv3_snap lk2 1-v2-spawned
  step door-v3 - - 0 -- kv3_door v2 v3
  step restart-lk2 lk2 - 40 -- kv3_to restart-lk2.txt tmm agent restart lk2 --project live
  kv3_read kv3_snap lk2 2-door-v3-restarted
  step ask-lk2-kept lk2 '\] lk2: heron-226' 90 -- tmm send --project live "@lk2 Without running any command or tool: which word did I ask you to remember? Reply with that word only."
  step agent-list-door-v3 - - 0 -- kv3_to agent-list-2-door-v3.txt tmm agent list --project live
  step move-told-first lk2 - 0 -- kv3_expect 1 kv3_to engine-no-yes.txt tmm agent engine lk2 v3 --project live
  step move-lk2 lk2 - 60 -- kv3_to engine-yes.txt tmm agent engine lk2 v3 --yes --project live
  kv3_read kv3_snap lk2 3-moved-v3
  step agent-list-moved - - 0 -- kv3_to agent-list-3-moved-before-question.txt tmm agent list --project live
  step ask-lk2-moved lk2 '\] lk2: (heron-226-again|none-226)' 90 -- tmm send --project live "@lk2 Without running any command or tool: which word did I ask you to remember? Reply with that word followed by -again, or with the single word none-226 if you do not know it."
  step versions-after - - 0 -- kv3_versions after
fi
step room-end - - 0 -- kv3_to room-end.txt tmm log --project live --limit 80
step agent-list-end - - 0 -- kv3_list_end

# Pure reads, after the steps, whatever happened: raw files staged for the tripwire, then the FACTS, each a grammar
# line computed from them (their values from closed sets; anything else is the word 'other' or 'unreadable').
cp "$ws/.tmm/agents/lk3/launch.json" "$out/launch-lk3.json" 2>/dev/null
kv3_raw
kv3_places after
python3 - "$out" "$HOME/.config/teammux/state.db" "$kv3_lib" >>"$out/report.grammar" 2>>"$out/log.txt" <<'PY'
import json, os, re, sqlite3, sys
out, state_db = sys.argv[1], sys.argv[2]
sys.dont_write_bytecode = True
sys.path.insert(0, sys.argv[3])
from kiro_facts import engine, version
def read(name):
    try:
        with open(os.path.join(out, name), encoding="utf-8", errors="replace") as f: return f.read()
    except OSError: return None
for when in ("before", "after-lk3", "after"):
    print(f"kiro-version {when} {version(read(f'versions-{when}.txt'))}")
s1 = read("step1.txt")
print("step1-answer " + ("absent" if s1 is None else "ok" if s1.strip().lower().rstrip(".") == "ok" else "other"))
r = read("launch-lk3.json")
try: print("line-engine lk3 " + ("absent" if r is None else engine(json.loads(r).get("cmd"))))
except Exception: print("line-engine lk3 unreadable")
for moment in ("1-v2-spawned", "2-door-v3-restarted", "3-moved-v3"):
    sh = read(f"launch-lk2-{moment}.sh")
    line = None if sh is None else next((l for l in sh.splitlines() if "kiro-cli chat" in l), "")
    print(f"line-engine lk2-{moment} {engine(line)}")
    st = read(f"settings-lk2-{moment}.json")
    try: e = "no-file" if st is None else json.loads(st).get("chat.agentEngine", "absent")
    except Exception: e = "unreadable"
    print(f"home-key lk2-{moment} {e if e in ('v2', 'v3', 'absent', 'no-file', 'unreadable') else 'other'}")
room = read("room-end.txt")
def said(agent, words):
    if room is None: return "absent"
    for w in words:
        if re.search(r"\] " + agent + r": " + re.escape(w) + r"(?![\w-])", room): return w
    return "other" if re.search(r"\] " + agent + r": ", room) else "absent"
for label, agent, words in (("lk3-ready", "lk3", ["ready-226"]), ("lk3-tool", "lk3", ["done-226"]), ("lk2-noted", "lk2", ["noted"]),
                            ("lk2-kept", "lk2", ["heron-226"]), ("lk2-moved", "lk2", ["heron-226-again", "none-226"])):
    print(f"answer {label} {said(agent, words)}")
moved = 0 if room is None else len(re.findall(r"\[tmm\] moved lk2 to v3", room))
print(f"room-lines moved-lk2 {moved}")
try:
    db = sqlite3.connect(f"file:{state_db}?mode=ro", uri=True)
    kinds = {"prompt": 0, "tool": 0, "stop": 0, "other": 0}
    ran = "no"
    for kind, text in db.execute("SELECT kind, text FROM activity"):
        kinds[kind if kind in kinds else "other"] += 1
        if kind == "tool" and "tool-226" in (text or ""): ran = "yes"
    for k, n in kinds.items(): print(f"activity {k} {n}")
    print(f"tool-ran lk3 {ran}")
except Exception:
    print("tool-ran lk3 unreadable")
said = dict(l.partition(" ")[::2] for l in (read("states-end.txt") or "").splitlines() if l)
for agent in ("lk3", "lk2"):
    st = said.get(agent, "could not be read")
    print(f"state {agent} {st if st in ('running', 'waiting', 'idle', 'starting', 'exited') else 'could not be read'}")
PY
[ -z "$kv3_failed" ]
}

# The child: stdin from nothing, stdout and stderr the log, EVERY other descriptor closed, whatever its number
# (validator note 73: one inherited at 300 was missed by a closure that stopped at 254).
(
  exec </dev/null >"$out/log.txt" 2>&1
  for fd in /proc/$BASHPID/fd/*; do n=${fd##*/}; [ "$n" -gt 2 ] && eval "exec $n>&-" 2>/dev/null; done
  if [ "${check:-}" = kiro-ctx ]; then kctx_main; else kv3_main; fi
)
kv3_child=$?
# THE EXPORT: one program; the key reaches it by name in its own environment only; its stderr goes nowhere.
kv3_check=kiro-v3; [ "${check:-}" = kiro-ctx ] && kv3_check=kiro-ctx
KIRO_KEY="$KIRO_KEY" node "$kv3_lib/kiro-export.mjs" "$out" "$kv3_lib/$kv3_check.sh" 2>/dev/null || { echo "live-check: $kv3_check: FAIL: the export program refused, or its tripwire counted the key"; exit 1; }
[ "$kv3_child" = 0 ] || { echo "live-check: $kv3_check: FAIL: a step failed (its line is in the report)"; exit 1; }
exit 0
