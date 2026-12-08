# A tmux server lost in the same boot: told at once, restored by one action (board #211, design note)

Source: @human 2026-12-07 21:18, ask #26942 'ALL', incident #192. The server
was gone from 12:35 to 13:57 on 2026-12-03. The restore is automatic only
after a reboot, so a same-boot loss is treated as a person's act, and nothing
was restored or said. This note is acceptance 0. Written on main 7013b662.
Revised for ruling 211-1. Claims are marked **measured** (read in the code or the docs named) or
**inferred**.


> **As built (rulings 211-2 to 211-6):** the Dashboard door below was measured unreachable on a
> cold start with no server (the Hub listed no project; the ring was empty) and removed whole. The
> notice is the app shell's ONE bar as a STANDING notice at the top (design-language.md § One bar),
> read from `project_restore` show; the empty project list was a Hub read that a failed pane
> listing rejected, fixed. The rule as built is projects.md § A same-boot loss of the tmux server is
> told, never restored by itself; this note is the history of how it got there.

## How the gateway knows: an edge it already writes

The capture tick runs every `CAPTURE_INTERVAL` = 20 s (measured:
`projects/capture.rs`). It lists the socket's sessions once and publishes a
checkpoint `{boot_id, tmux:{socket,pid,start_time}|null, projects}` in
`Store::commit_scanned` → `write_checkpoint` (measured:
`projects/store/restore.rs`).

`write_checkpoint` already detects the loss. Its branch
`(cp.tmux = None, prev.tmux = Some)` is "a tick found no server where the
last one saw one", and it keeps that last checkpoint as
`restore_checkpoint_prev:<socket>` (measured; projects.md § An empty tick
keeps the last evidence). The same comparison also gives the second shape of
a loss, which tmux itself causes. A new server can be started between two
ticks, for example by the gateway's own next `new-session` or by a person.
That shows as `cp.tmux = Some(other pid or start_time)` while the previous
checkpoint saw projects live.

**THE RULE:** a loss is decided in that one transaction. The previous
checkpoint is of this boot and saw at least one project live, and this one
sees no server or another instance. The transaction then writes ONE loss
record, `restore_loss:<socket> = {at, boot_id, lost_gen}`, where `lost_gen`
is the gen of the kept evidence. A further empty tick writes nothing new: its
previous checkpoint is the empty one. So the edge fires once per loss, and a
healthy server pays one comparison per tick and no new polling or tmux
command.

## What was lost, and when nothing is said

"What was lost" is not a second definition. It is what `tmm project restore`
(`show`) would start now, the existing plan over `evidence(latest, prev)`
(measured: projects.md § the manual doors). The plan already drops a project
with a person's `down` and a slot with a person's `Stop`.

That matters because tmux exits by itself when its last session closes. A
`tmm project down` of the last project, or Sessions → kill, ends the server
too. The plan then restores nothing, so **no notice is given** (inferred from
the plan's down suppression; a row pins it). A person who ran
`tmux kill-server` by hand made no down mark; they get the notice and do
nothing with it. That costs one line, and nothing is ever restored without
the action.

## What the person sees: within 30 s, ONE ring (ruling 211-1 (1))

The notice comes within one capture interval plus the tick, stated as
**30 s**. One loss rings a device once and leaves a record in every lost
project's room. Both come from lines that exist today:

- **The ringing line, one per loss.** It is ONE `alert` line, in the room of
  the first lost project (by name), and it names every lost project and the
  action:

  > `[tmm] tmux server lost at 12:35 (this boot): teammux (4 windows, 2 agents), ops (2 windows), … — not restarted. Restore: tmm project restore --run, or Dashboard → Restore`

  `alert` is the existing kind that rings at every level (board #437). Today
  it is recognised by the exact head of the server's one report
  (`rooms::news_kind` → `unconfirmed_report`, measured in source). This
  ticket adds ONE more head to that recognition, in the shared case table
  that the Rust `news_kind` and the TS `newsKind` both run, so the two cannot
  drift: `tmux server lost at `, from `NOTICE_SENDER` only. No new kind, no
  new visual species.
- **The record, in every other lost project's room.** A plain `[tmm]`
  narration line: `[tmm] tmux server lost at 12:35 (this boot); this
  project was not restarted (see the alert in <first room>)`. Narration is
  `none` in the same case table (measured: `news_kind` returns `None` for a
  `[tmm] ` line that is not a board move or the alert head), so it records
  without ringing. The first project's room holds the alert itself, so every
  lost project's room has its record.
- **The Dashboard**, while the loss stands: `hub_dashboard` gains
  `server_loss {at, projects:[{name, windows, agents}]}`. It shows ONE
  banner per loss. That is the UI door for `tmm project restore`: today the
  RPC `project_restore` has no caller in `src/lib` (measured), so the
  restore has no UI at all, a CLI/UI parity gap this ticket closes. The door
  has two actions:
  - **Restore**, through `ui/ConfirmDialog`, calls
    `project_restore {action: "run"}`;
  - **Dismiss** clears the loss record.

  The loss record is cleared by a restore run's admission, by a dismiss, or
  by the next loss. It is never cleared by a tick merely seeing a server
  again: the new server holds none of the lost sessions.

## The ONE action

The action is the existing restore, invoked on purpose: `tmm project restore
--run`, or Dashboard → Restore. Both run the same admission (`project_restore
{run}`, attempt ≥ 1), so the person asserts the loss. The switch, the reboot
test and "this boot was already restored" do not apply; the checkpoint, the
plan, down/Stop, the executor's rereads and the launch door all do (measured:
§ the manual doors). Its holds are armed and released as every restore's are
(acceptance 2), with nothing new.

**What is NOT automatic, and why:** a same-boot loss may be the person's own
`kill-server`, or the last session's close. A gateway that restarted
everything by itself would undo a deliberate stop, so the gateway tells and
waits.

## The gaps recorded on #192 (ruling 211-1 (2))

The leader filed the four gaps as two tickets, both after this one: **#219**
(lines held during a hold are lost when the agent is stopped: a data-loss
bug) and **#220** (pi, omp, kiro and codex holds never end by themselves;
`tmm agent restart` re-arms a hold; the list shows a hold only after 120 s).

Said plainly: after this ticket's one action, an agent on pi, omp, kiro or
codex is restored HELD until #220 lands. A person's prompt typed into its
pane is today's only release. This ticket's real-host acceptance (a team
back and answering) is taken together with #220.

## Rows (acceptance 3), in the isolated runner on the test's own socket

1. **The edge, one ring.** A server on the test's `-S` socket with TWO
   projects tick-published as live. The test kills that server by the same
   socket and runs the next tick. It then reads the loss record, ONE line
   whose `news_kind` is `alert` (in the first project's room, naming both
   projects), and one `none` narration line in the other room. A second
   tick adds nothing. The case table gains the alert-head row, read by
   both twins.
2. **Down suppression.** `tmm project down` of the only project (tmux then
   exits by itself) gives no loss record and no line.
3. **Another instance.** A new server on the same socket between two ticks
   is a loss.
4. **The action.** `project_restore {run}` after a loss brings the declared
   windows back on the test's socket, and the loss record is cleared. A
   dismiss clears it with nothing started.
5. **UI.** The Dashboard banner and its ConfirmDialog render the state (a
   source-contract and mount row), with no live server.

Docs: projects.md § the manual doors, plus a new § "A same-boot loss is told,
never restored by itself", with incident #192. The Dashboard design note;
tmm-cli.md; the RPC contract (`hub_dashboard.server_loss`, a cap
`server_loss`).

## Effort (estimate)

About 2.5–3.5 builder days:
- the edge and the record: 0.5 d;
- the alert line and the plan read: 0.5 d;
- the RPC, cap and Dashboard door: 1–1.5 d;
- rows and docs: 0.5–1 d.

Verification is about 1.5 d. The owner checks the banner on his phone.
