---
name: tmm-cli
description: The full tmm CLI reference — project chat, the task board, agent/project self-management, the central registry, and tmm task for work that must outlive the turn (dev servers, watchers, deploys, remote jobs — NOT ordinary commands, which run in the foreground). Use when you need a tmm capability beyond the basics your system prompt teaches (send/log), e.g. spawning a teammate, restarting a stuck agent, sending a teammate a /command, waking yourself or someone later instead of sleeping, asking the person a question that stays open (tmm ask), publishing the project's status page to the person's Dashboard (tmm dashboard publish), managing projects and registry definitions, or keeping a long-running process alive in the background.
---

# The tmm CLI

`tmm` is how an agent talks to the TeamMux project hub and manages its
own workspace. It is fail-soft by design: if the server is unreachable it
exits 2 in ~20ms and NEVER blocks — telemetry must not stop your work.

Exit codes: `0` ok · `1` local/tmux failure · `2` server unreachable ·
`3` auth · `4` not found · `5` usage.

Context flags on every command that talks to the server: `--project <session>`
(default `$TMM_PROJECT`), `--agent <name>` (default `$TMM_AGENT`, else `human`),
`--server <ws://host:port>`, `--output json` for machine-readable output. A flag a
command does not read is refused (exit 5, naming the form it has), never ignored: the
JSON flag is `--output json`, not `--json`. The local commands (`tmm task`, `gateway`,
`mcp servers|tools|call`, `ui`) take only their own flags. Text that looks like a flag
goes after `--` (`tmm board note 3 -- -json`).

## Chat (the basics, for completeness)

```bash
tmm send "@name message"        # post to the project chat; @name types it into
                                #   that agent's pane: idle, it starts a turn;
                                #   busy, it waits for the turn's end or joins
                                #   the running turn, by that CLI and its input
                                #   mode (queue / steer). It never cancels a
                                #   turn (that is `tmm agent interrupt`).
                                #   @human addresses the operator
tmm send "@name /compact"        # a CLI command, typed VERBATIM into that agent's
                                #   CLI (not its model), like the composer; one
                                #   @name or @all (= everyone but you); @human
                                #   stays a chat message; unknown name = exit 4
tmm send "@name /clear" --when-idle   # HOLD it for that agent's turn end
                                #   (never typed into a running turn); lines sent
                                #   after it wait behind it, and after a reset
                                #   for its effect; prints the id to cancel:
tmm send --cancel <id>          #   only by its sender or the human
tmm send "@name text" --re <seq|id>   # reply QUOTING a room message: the line
                                  #   carries [re sender HH:MM: 「its first
                                  #   line」]; seq/id from tmm log --output json
tmm send "progress" --status     # ambient room progress; nobody is interrupted
tmm send "..." --image <path|url>   # attach an image by REFERENCE (repeatable)
tmm log [--since <ts>] [--limit N] [-f]   # read chat; -f follows
tmm log --seq <N>               # exactly room message N, whole: what a cut [reply] points at
tmm log --grep <text> [--grep …] [--global]  # search the FULL history (any-match
                                #   terms; --global = across every project)
```

Normal final responses are recorded by hooks in the room, where the person
reads them, and returned once to every agent who wrote to you during this turn
(never to yourself). So a reply to anyone who wrote to you, the person
included, is your final response ALONE: never send the same result again with
`tmm send`. A result for someone who did not write to you this turn (a handoff,
a question, a notice to the operator) goes with `tmm send`, and your final
response then stays one line pointing to it; a result you already sent mid-turn
is not restated at the end. A send without a recipient is rejected unless it
carries `--status`.

## Wake later — instead of sleeping

Never `sleep` to wait for something: a sleep blocks your turn and burns
context. End the turn and let tmm wake you (or anyone) with an ordinary
message, delivered like one sent at that moment.

```bash
tmm task start build --wake -- make all  # most waits are for an END: when the
                                #   task ends by itself, you get "[wake] task
                                #   build exited:<code> after <age>" + its last
                                #   lines (--wake @who wakes someone else;
                                #   `task stop` wakes nobody)
tmm send "@$TMM_AGENT check the deploy" --in 10m   # or a TIME, to yourself
                                #   (your own name, expanded by the shell; no
                                #   alias names you) or anyone: --in 90s|10m|2h|1h30m|1d,
tmm send "@name standup" --at 14:30        #   --at HH:MM (next occurrence) or
                                #   "YYYY-MM-DD HH:MM"; prints the resolved time
                                #   and wake id; at most 7 days ahead
tmm send "@$TMM_AGENT check the queue" --every 30m   # REPEATS by itself until
                                #   cancelled: first one interval from now, or
                                #   give --in/--at for the first time; every 10m
                                #   to 7d, at most 10 a project
tmm task start --every 1d --at 02:00 -- ./backup.sh   # a REPEATING COMMAND:
                                #   started at each time in this project's
                                #   session and THIS directory, as you; named by
                                #   its schedule (every-<id>: no name, --session,
                                #   --replace or --wake); same bounds as --every
tmm wake list [--all]           # pending wakes (this project / every project);
                                #   a repeating one with its interval and what
                                #   its last time did
tmm wake cancel <id>            # yours, or any if you are the human
```

A loop you keep by setting your next wake each turn stops without a word when a
turn fails or forgets: set it once with `--every` instead, and do not set it
again each turn. The interval is ELAPSED time: every 30m from the first time,
not the same clock time across a clock change. A time that comes while your
project is not up, while nobody it addresses can receive it, or while its
previous line is still waiting undelivered (you are in a long turn, say) is
SKIPPED, never stacked; the first skip of a run is said once in the room (typed
to you only when the wake does not address you) and `tmm wake list` shows the
last time's word. After the gateway was down it comes once, late, saying how
many times it missed. It ends when you or the person cancel it, or when you are
removed; the person's cancel is typed to you.

A repeating COMMAND (`tmm task start --every`) is set only through this
machine's local socket. At each time it is started as the task `every-<id>`
(`tmm task logs|status|stop every-<id>` work as for any task); a time is
skipped while its project is not up, while its previous run is still going, or
while its previous start was not confirmed (`tmm task stop every-<id>` clears
that). `tmm wake list` shows its last word: `started`, `not started: <why>`,
`unconfirmed: …`, a skip, or `starting` (claimed, no result recorded yet).
Both lists print its argument list, so never put a secret on it. Cancelling
it stops the next times; a run already going goes on until `tmm task stop
every-<id>`.

A wake arrives as `[wake] <text>` from whoever set it, so when you wake a
teammate its reply comes back to you; a wake to yourself is delivered to your
own pane and returns no reply to yourself. A plain `tmm send "@<you> …"` from
your own turn is never typed into your pane (refused unless it names someone
else real). Only a script whose parent shell has EXITED is not your turn
(`nohup … &` or `setsid`, then the command returns; cron), so its send does
reach you. Your CLI's own background run (kiro run_in_background, Claude
Code's background Bash) stays inside your pane and is still your turn: to be
told a job ended, use `task start --wake`. A `/command` cannot be scheduled. If the server was down at the due
time the wake fires once when it is back, marked late; a task wake that could
not be sent shows as `wake not sent: …` in `tmm task status|list|logs`.

## Asking the person — one question that stays open

A question only the person can answer (a decision, an approval, a choice
between options) goes through `tmm ask`, not a chat line that twenty later
lines bury:

```bash
tmm ask "Desktop Aggregate: the server name on its own row (48 px)?" \
  --option A="own row" --option B="DISK to the hover card" --recommend A --issue 103
tmm ask list [--all]                 # open asks; --all: closed ones with their answers
tmm ask close <id> "why" [--re <seq>]  # withdraw it; --re cites a room message
```

- One question, up to 6 options (`KEY=label`, KEY 1-8 letters or digits), your
  recommendation, and the issue it belongs to. It prints the id.
- It stays open on the person's dashboard until the person answers, skips
  or dismisses it, or you withdraw it. **Never repeat an open ask.**
- A skipped ask arrives as `skipped: …`. A skipped ask has no answer and is
  not approval of your recommendation: read the room since you asked; if you
  still need something, say it in ONE room message to the person; do not open
  the same ask again.
- The answer arrives in your pane as a chat line from `human`, quoting the
  ask. If you were stopped when it came, nothing is queued: after a restart,
  read `tmm ask list --all`.
- A "yes" typed in chat names no ask, so it does not close one. If you act on
  it, withdraw the ask citing that message: `tmm ask close <id> "answered in
  chat" --re <seq>`. That never marks it answered.

## The project page — optional, static, the Dashboard's last section

A project may have ONE page for the person: status they read at a glance on
the Dashboard (the Board tab's first view), under Needs you, Now and Notes.
Use it for what a person wants to see without asking: where the work stands,
what was delivered, numbers, a chart, a clip to listen to, links to the files
that matter. It is not a place for questions (use `tmm ask`) or for chat.

**How to make one**

1. Write a folder with a plain `index.html` and its files beside it, anywhere
   you can write (a `status/` folder in the project is a good habit: the next
   agent finds and updates it). Headings, paragraphs, tables, lists,
   `<details>`, `<img>`, `<audio>`, `<video>`, inline SVG. Your own CSS is
   optional: the app applies its look (colours of the person's theme, fonts,
   type sizes), so a page with no CSS already reads native, in dark and light.
2. Publish it, and publish again whenever it changes:

```bash
tmm dashboard publish --check ./status   # what the reader will get; nothing is published
tmm dashboard publish ./status      # status/index.html and the files beside it
tmm dashboard unpublish             # take it down
```

Run `--check` first: it prints every finding with its fix and exits 1 if
there is any. It names each picture a reader would not get (a missing file, a
type the page is not served or that is not an image where a picture goes, a
picture from the web, an absolute path) and warns on a `color-scheme` or a
literal colour on `html`, `body` or `:root`. A publish goes through either
way and prints the same findings. Pictures named only inside a linked
stylesheet, and video and audio sources, are not checked.

A minimal page:

```html
<h1>EP "Deep Space" — status</h1>
<p>Updated 2026-11-17 02:30 by mixer. Next: master track 3.</p>
<table>
  <tr><th>Track</th><th>State</th><th>Listen</th></tr>
  <tr><td>1 Rings</td><td>mastered</td>
      <td><audio controls src="../../../EP/out/rings.mp3"></audio></td></tr>
  <tr><td>2 Drift</td><td>mixing</td><td><a href="../../../EP/notes/drift.md">notes</a></td></tr>
</table>
<details><summary>Decisions</summary><ul><li>48 kHz masters</li></ul></details>
```

**Colours: use the app's tokens, set nothing on the page itself.** The app
gives the page the person's theme. Never set `color-scheme`, and never a
literal colour on `html`, `body` or `:root` (it stays the same in the other
theme). Style your own parts with these tokens: `--bg` `--surface`
`--surface2` `--text` `--text2` `--text3` `--accent` `--accent-ink` `--border`
`--input-border` `--input-bg` `--code-bg` `--status-ok` `--status-warn`
`--status-danger`; fonts `--font-ui` `--font-display` `--font-mono`; sizes
`--fs-meta` `--fs-sub` `--fs-ui` `--fs-body` `--fs-title` `--fs-display`;
corners `--ui-radius-control` `--ui-radius-panel`. For example:

```html
<style>
  .card { background: var(--surface2); border: 1px solid var(--border);
          border-radius: var(--ui-radius-panel); padding: 0.75em; }
  .ok { color: var(--status-ok); } .late { color: var(--status-warn); }
  .shot { width: 100%; }            /* a wide screenshot */
</style>
```

A screenshot of a light app is light in the dark theme too; that is the
picture, not the page.

**What to know**

- Static: no script in it ever runs, and it cannot send anything. Links to
  files open them in the app; web links leave it.
- Everything it shows is a file of the bundle or of the project: nothing
  loads from the web, so a picture, font or stylesheet from a URL does not
  appear. Copy it into the folder.
- A file beside index.html is `style.css`; a project file is
  `../../../<path from the project root>`, e.g.
  `<audio controls src="../../../EP/out/mix.mp3"></audio>`.
- Regular files only (no symlinks), index.html up to 512 KiB, 500 files and
  20 MiB together. The last publish wins and is shown with your name; a page
  someone has on screen keeps reading its own files.
- The server keeps what you publish as numbered revisions under
  `<project>/.tmm/dashboard/` (`page.json` names the current one). Never
  write there yourself: publish again. Your source folder is only read at
  publish time; editing it afterwards changes nothing until you republish.
- The person's view takes a newer page by itself when they are not typing in
  it or playing its media; otherwise they are offered Refresh. So write the
  time and your name in the page: it tells them how fresh it is.
- One page per project: a publish replaces the whole page, so start from the
  current source (`status/`) and keep what other agents put there.

## The task board — shared kanban, humans and agents alike

The project has ONE board (todo / doing / review / done). The human writes
issues on the board page; you read and update the same issues here. If your
task matches a board issue, keep that issue current — the board is the
plan's record, and a stale column misleads everyone who schedules by it.
`<id>` is the CURRENT PROJECT's number: each project starts at `#1` and has
its own independent sequence, so always run the command in the intended
`TMM_PROJECT` (or pass `--project <session>`).

```bash
tmm board                       # the whole board, grouped by column
tmm board show <id>             # one issue + its note thread
tmm board show <id> --note <n>  # exactly note n, whole: the number a board notice names
tmm board add "title" [--body <text>] [--assignee <name>]
tmm board take <id>             # claim it: assignee = you, status = doing
tmm board move <id> review      # done working — hand it to review
tmm board move <id> done        # accepted
tmm board note <id> "found the root cause in store.rs; fix is one COALESCE"
tmm board add "title" --blocked-by 38,39   # filed with the issues that block it
tmm board block <id> 38          # #38 blocks <id>; `unblock` removes the edge
tmm board frontier               # open issues whose blockers are all done (with status)
tmm board note <id> "agreed: …" --agreement   # the issue's CURRENT agreement; show prints it first
```

Conventions that keep the board honest:
- When a decision settles what the issue now requires, post it as ONE
  `--agreement` note instead of leaving it spread over the thread; the next
  reader's `tmm board show` starts from it. A new agreement supersedes the
  last, and nothing is rewritten.
- Declare a dependency as an edge (`--blocked-by`, `block`), not as prose in
  the body: the frontier is derived from edges and status, and a blocker
  reaching done is what puts an issue on it. A blocker informs; it never
  stops you moving an issue.
- `take` before you start — two agents editing one issue's territory is the
  conflict the board exists to prevent.
- `note` decisions and findings ON the issue (not only in chat): the issue
  outlives the conversation and is what the next reader loads first.
  A note is delivered to the issue's reporter AND assignee (never to you or
  the human), so do not also `tmm send` it to them.
- `move <id> review` when YOUR part is done — this is a HANDOFF, not a
  label: a managed reporter gets the handoff in its pane and reviews it
  (a human reporter sees it on the board). Whoever accepts the work (the
  reporter by default, or the lead the team names) moves it to `done`; if it
  needs fixes they `note` what to fix and move it back to `doing`.
- Board status is the ISSUE's lifecycle; live agent state comes from hooks.
- Every status change is recorded in the room (`[tmm] board #N a → b`),
  so the chat shows the flow without anyone narrating it.
- Notices (review handoff, assignment, notes) are lines typed into a pane,
  so they reach a live MANAGED agent only: never you, never the human. The
  human reads the board and the room.

The ideal loop (and who moves what): the human (or lead) files the issue →
the lead assigns it (a managed assignee gets it in its pane) → the
assignee `take`s it (todo → doing) → finishes and `move review` (a managed
reporter is notified) → whoever accepts the work (the reporter by default,
or the lead the team names) accepts with `move done`, or `note`s fixes and
moves it back to `doing`.

## Review comments on a project file

The Files preview's review comments (board #434) are the same store from the
shell. A path is a file inside this project; the server refuses anything else.

```bash
tmm review list <path> [--all]                    # open comments (--all: resolved too), with where each is now
tmm review add <path> --lines 12-14 --note "…"     # whole lines; --cols 5-9 narrows to columns (inclusive)
tmm review resolve|reopen|delete <path> <id>
tmm review feedback <path>                        # the "[Document feedback on …]" block of the open comments
```

A comment is anchored to the text it quotes: after an edit it is `located`
again, `missing` when the text is gone, or `ambiguous` when it could be at
more than one place (then it has no position). The feedback block types `＠`
for every `@` in it, so pasting it into a message addresses nobody new.

## Background tasks — LOCAL tmux, no server needed

**The foreground is the default.** A command that finishes within your turn
— a test run, a build, a one-shot script, `git`, `curl` — runs in the
foreground, where you read its output directly. Reach for `tmm task` ONLY for
work that is long-running (minutes or more), asynchronous, or must outlive
the turn: a dev server, a watcher, a deploy, a remote job. Every task is a
tmux window; a window you start is yours to finish.

Each task is a tmux window with window-scoped `remain-on-exit`, so status and
logs survive the command exiting. It works even when the server is down.
A task runs as you: it gets your `TMM_PROJECT`, `TMM_AGENT` and
`TMM_SERVER` (empty when you have none) and your `XDG_CONFIG_HOME` if you
have one, so a `tmm send` inside it
is from you and an `@<you>` in it reaches your own pane. Do not export them
in the task's script.

```bash
tmm task start <name> -- <cmd...>   # run detached in its own tmux window
      [--session <s>]               # default: your session, else "tmm-tasks"
      [--replace]                   # take over a name a live task holds
      [--wake [@who]]               # wake @who (default: you) when it ends by
                                    #   itself — see "Wake later" above
tmm task list                       # every task, in every session, + state
tmm task status <name>              # running | exited:<code|unknown> | killed:<signal>  (exit 4 if gone)
tmm task logs <name> [--limit N] [--grep <text>]   # default 50 lines, tail
tmm task stop <name> [--keep]       # C-c, then TERM, then KILL; prints the last
                                    # 20 lines and CLOSES the window (--keep keeps it)
tmm task rm <name>                  # close a finished task's window now
```

Finish what you start: `stop` when you are done with a long-running task,
`rm` after reading a finished one. A finished window you leave behind is
reaped 30 minutes after its process ended (the next `tmm task` verb closes
it; `TMM_TASK_TTL_SECS` overrides) — read its logs before then, or `--keep`.
Reuse names (`--replace`) instead of inventing a new one per run.

## Agents — manage yourself and your teammates

```bash
tmm agent list                      # who is here and their derived states
tmm agent interrupt <name>          # cancel the turn it is RUNNING (types
                                    #   Escape into its pane); a chat line never
                                    #   cancels a turn — it waits or joins it
tmm agent mode <name> queue|steer   # kiro only: switch how a line typed while it
                                    #   is busy lands (queue = after the turn,
                                    #   steer = into it) for THIS session; a
                                    #   restart returns to the configured mode
tmm agent stop <name>               # stop the process (slot survives)
tmm agent restart <name>            # bring it back, resuming its conversation
                                    #   (ends a restore hold, #220)
tmm agent release <name>            # end a restore hold: you confirm the restored
tmm agent release --team <team>     #   conversation is right; held lines are typed
tmm agent restart --team <team>     # align a team with its current definition:
                                    #   restart who it still has and their
                                    #   forks (not a stopped one), start who it gained, stop
                                    #   who it dropped (home kept). A registry
                                    #   agent that joined, or a fork whose member
                                    #   is gone, is left as it is; the room says why
tmm agent restart --team <team> --only a,b  # only those members or forks: a re-defined
                                    #   member (e.g. a new backend, which starts
                                    #   a fresh conversation) takes effect and
                                    #   nobody else restarts
tmm agent fork <name> [--as <new>]  # a NEW agent from a RUNNING one: its backend,
                                    #   model, effort, mode, prompt, skills, MCP
                                    #   and team, in a fresh home with a fresh
                                    #   conversation; the source is untouched.
                                    #   Name = <name>-2 (or --as); a stopped
                                    #   agent or a deleted definition is refused
tmm agent team <name> <team|->      # move a running agent into a team of this
                                    #   project, or out (-), at runtime; its
                                    #   prompt follows at its next start; a
                                    #   definition member cannot be moved
tmm agent remove <name>             # eject: stop + forget slot + delete home
tmm spawn <registry-name> [--brief "<text>"]   # hire a teammate into this
                                    #   project; no brief = it waits silently;
                                    #   standalone unless you add --join
tmm spawn <registry-name> --join <team>   # …into a team of this project (live or
                                    #   stopped): it gets
                                    #   the team's context and is told its
                                    #   teammates; the team's definition is not
                                    #   changed (a team stop stops it, a team
                                    #   restart leaves it as it is)
```

## Projects

```bash
tmm project list
tmm project create <path> [--name n] [--session s] [--with-agent kiro|claude|codex|grok|omp|kimi|dsh|pi]
tmm project up <session>            # bring the tmux session up (recreates
                                    #   missing windows, relaunches agents)
tmm project down <session>          # kill the session, KEEP the declaration
tmm project rename <session> --name "New name"   # the tmux session follows
                                    #   the name (slugged; printed); the room,
                                    #   board and wakes move with it
tmm project archive <session>       # forget the project (session survives)
tmm project unarchive <session>     # bring an archived project back
tmm project delete <session>        # forget it AND delete its agents' homes
                                    #   (kept while another project declares
                                    #   the same directory)
```

## Registry — central agent/skill/MCP definitions

```bash
tmm registry list
tmm registry save --name <n> --backend <kiro|claude|codex|grok|omp|kimi|dsh|pi>
      [--system <text>] [--model m] [--effort low|...|high]
      [--skills a,b] [--mcp <json>] [--input-mode queue|steer] [--omp-tools on|off]
                                    # steer (kiro, codex): a line typed while
                                    #   busy enters the running turn; applied
                                    #   on restart
tmm registry delete <name>
tmm teams list                      # each team: members, roles and its rev
tmm teams set <team> --description <text>   # ONE field, on the rev it read
tmm teams set <team> --member <name> [--role R] [--model M] [--effort E]
                                    #   never re-sends the rest; if THAT field
                                    #   changed meanwhile it refuses and prints it
tmm teams save --name <n> --def '<members json>' [--description <text>] --base <rev>
                                    # the whole definition: --base (from teams
                                    #   list) is needed to overwrite a team
tmm skills list                     # the app-managed skill store (with each root)
tmm skills load <name>              # print its SKILL.md + the paths of its other files
tmm skills save --name <n> --source <abs dir|github url>   # import files
tmm skills refresh <name>           # re-sync from the recorded source
tmm skills delete <name>            # (built-in skills refuse: they reseed)
tmm mcp list|save|delete            # central MCP server defs (the catalog;
                                    #   calling MCP tools is the mcp-cli skill).
                                    #   Every env/header value lists as "<set>"; saving
                                    #   "<set>" keeps the stored value, so a listed def
                                    #   saves back whole. There is no way to print a value.
```
