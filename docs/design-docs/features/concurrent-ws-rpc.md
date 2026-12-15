# Concurrent RPC on a Single WebSocket

## Context
Before this change, `handle_connection_ws` processed every request serially:

```
while let Some(msg) = receiver.next().await {
    let response = spawn_blocking(handle_request).await;  // BLOCKS the loop
    sender.lock().await.send(response).await;              // BLOCKS the loop
}
```

Two real-world symptoms fell out of that:

1. **`fs_download` starves everything else.** Reading a 50 MB file and
   base64-encoding it inside `spawn_blocking` takes several seconds; then the
   resulting single WS frame saturates the outbound TCP for tens of seconds
   on mobile. During that whole time the receiver `.await` is not polled, so
   other RPCs sitting in the TCP buffer never even get parsed. The client's
   3-polling-timeout disconnect rule trips (see `websocket-client.md`
   "pending.size === 0" gate).
2. **A slow tmux call on any one RPC pauses `pane_output` pushes** (which
   share the same connection).

## Decision
Make each connection process RPCs concurrently, while preserving strict
ordering of the encryption / decryption counters — which would be easy to
corrupt if multiple tasks raced to encrypt into a shared AES-GCM context.

### Architecture
```
                ┌── spawn_blocking(handle_request)
receiver loop  ─┼── spawn_blocking(handle_request)      ─┐
(decrypt FIFO)  ├── spawn_blocking(handle_request)       │─► out_tx ──► send task
                └── ...                                  │            (encrypt FIFO,
                                                         │             ws.send)
subscription_loop  (tmux polling, independent task)  ────┘
```

Key pieces:

- **`recv_cipher`** (`RecvHalf`): lives inside the receiver loop task.
  Every inbound frame is decrypted here, in order, with a monotonically
  incrementing counter. Decryption MUST stay serial — AES-GCM fails loudly
  if counters are reordered.
- **`send_cipher`** (`SendHalf`): lives inside the send task. Every
  outbound frame is encrypted here, in order, with its own counter.
- **`out_tx` / `out_rx`** (`mpsc::UnboundedChannel<Outbound>`): the single
  funnel that serializes send-side work. All tasks (business, subscription,
  errors) enqueue; the send task dequeues in FIFO, encrypts, and writes to
  the WebSocket sink.
- **`Outbound` enum**: `Plain` (pre-auth handshake and plain-fallback
  auth response), `Encrypted` (everything after auth), `Snapshot`
  (pane_output pushes — same wire treatment as `Encrypted` but tracked
  by the in-flight counter, see below), `Ping` (WS protocol keepalive),
  and `InitCipher` (hands the send cipher to the send task right after
  successful auth).
- **`snapshots_inflight`** (`Arc<AtomicUsize>`): backpressure for pane
  snapshots. The subscription loop increments before enqueueing a
  `Snapshot` and *skips the entire capture tick* while the counter is
  non-zero; the send task decrements after the frame is written to the
  socket. Latest-frame-wins: on a link slower than the 200 ms capture
  cadence, the next tick after the socket drains captures *current*
  pane content instead of replaying a backlog of stale frames. Without
  this, slow links accumulated seconds of dead snapshots in the channel
  + kernel buffer, and small RPC replies queued behind them until the
  client's timeout breaker tripped a false disconnect.

### Why two halves, not a `SessionCipher`
The old `SessionCipher` bundled both counters, implying one-object ownership.
Once we split encrypt and decrypt across two tasks, both halves can't share
one object without a Mutex that would re-serialize the very work we want
to parallelize. Two independent halves each with their own counter is the
natural shape.

**The direction is the half's TYPE** (board #236, ruling 236-6, from the
reviewer's P2): `SendHalf` only seals and `RecvHalf` only opens. On the device
road both halves hold the ONE snow `StatelessTransportState`, each with a
counter from 0, so a seal through the receive half would reuse a (key, nonce)
of the send stream under ChaCha20-Poly1305. With one type that could do both,
only ownership (the receive loop never seals) kept it from happening; now the
call does not compile. The token road's halves are the same two types over
their AES-256-GCM direction keys. A source row
(`a_half_seals_or_opens_by_its_type_and_nothing_else_does_either`) pins it.

### Auth is still serial
Authentication must complete before the cipher is known. The auth branch
of the receiver loop runs inline (does not `spawn` a task), sends its
response via `out_tx`, and on success emits `InitCipher` + the auth
response in that order.

Plain-token auth (the fallback for `http://` clients without
`crypto.subtle` — e.g. a browser pointing at a LAN IP) is different:
`authenticated` flips to `true`, but **no `InitCipher` is ever
emitted**. Subsequent RPC responses still go out as
`Outbound::Encrypted(...)` from the dispatch code (they don't know
which auth style the client used). The send task therefore has a
fallback: when it sees `Outbound::Encrypted` and has no cipher, it
sends the JSON as plain text instead of dropping it. That matches the
client's expectations in plain-token mode. If we ever want to force
the encrypted path and reject plain-fallback entirely, tighten the
auth branch — do not rely on the send task's silent fallback.

## Alternatives Considered
- **Second WebSocket just for downloads**: clean separation but requires
  a second auth + second key-exchange handshake on connect. More moving
  parts for a narrow win.
- **HTTP-only download endpoint** (a preexisting work-in-progress in
  `ws.ts`): still the right long-term direction for huge transfers
  because it bypasses the WS framing entirely. Complementary to this
  change — concurrent WS RPC is the floor, HTTP download is the ceiling.
- **Chunked frame downloads**: server splits `fs_download` into many
  small WS frames, each an independent `Message`. Would let the send
  task interleave poller responses in between chunks. Rejected for now:
  meaningfully changes the client's decode path and duplicates what
  `fs_download_url` already does via HTTP.
- **Per-message async `Mutex`-guarded cipher**: keep one `SessionCipher`
  behind `Arc<tokio::sync::Mutex<_>>`. Works but the mutex is held for the
  entire send, so you end up serializing anyway — and cross-task encrypt
  ordering becomes easy to get wrong when multiple tasks each do
  "lock -> encrypt -> drop lock -> enqueue to ws". Not worth the risk.

## Trade-offs
- **Response ordering is no longer request-ordering.** Two `tmux
  list_panes` requests submitted in A,B order may come back B,A if B
  finishes first. Clients always key responses by `id`, so this is OK,
  but if anything ever relied on FIFO it will now break.
- **Send task is a single consumer.** If the send side ever got stuck
  (OS socket buffer full, slow peer), the channel would grow unbounded
  in memory for RPC responses. Pane snapshots are exempt: the
  `snapshots_inflight` counter caps them at one in flight, so the
  dominant traffic source self-limits. For the large download frame,
  we accept the transient memory hit.
- **Error on the send task** (ws.send failure) just returns; the
  receiver loop notices on its next ws read (it will get an error)
  and tears down. Could be tighter but adequate.

## One outbound frame is at most 1 MiB (board #265, 2026-12-11)

Concurrency inside the gateway does not help an answer that is READY: the send task writes one connection's frames
in order, so a small answer waits behind the frame being written for its bytes over the link's rate (#264, measured:
an 11.2 MB `fs_download` frame held a post's answer to 10.86 s at 1 MiB/s; the gateway had read the post at +82.6 ms,
so reading the next request during a long write already works and is not the cure; nor is a longer client timer).
The rule: **no one outbound frame over 1 MiB** (`server/frame_bound.rs` `FRAME_BOUND`), counted on the encoded JSON
as handed to the writer, before the sealed road's deflate. A file's bytes come under it by the door or by pieces
(file-handling.md § Which road a file's bytes take). Two guards hold it, each for what it can see:

- **The source row** (`frame_bound_tests.rs` `every_rpc_method_is_classified_by_whether_its_answer_can_pass_the_bound`):
  every method the dispatchers name is in exactly one of two lists. It READS the method names as source text, by line
  shape (string literals in a match-arm position, `req.method == "…"`), from four dispatch regions (rpc.rs `dispatch`,
  hub_rpc.rs `dispatch_hub`, connection.rs's post-auth match, devices.rs's dispatch) and backend_settings' METHODS: a
  dispatcher added in another file is not seen until it is added to the row. Each method is in OVER (its cap, or why it is allowed) or WITHIN; a new method
  fails until it is listed, so a new large answer is a diff someone reads. It cannot know that a listed cap is true.
- **The log line** at the place an answer is handed to the socket's writer (connection.rs): an answer over the bound
  writes `⚠ outbound frame over the bound: <method> <bytes> B (bound 1048576 B) to a <kind> peer` to the gateway's log,
  the method, the byte count and the peer's KIND only (`local`, `tcp` or `forwarded`, `Peer::kind`; no address, no
  path, no content), at most once a minute per method and kind, so a local read cannot hide a remote one (#269 row 2:
  the log could not tell which population read #285's 1.7 MB thread). Nothing is refused (refusing a
  capture would break the terminal). It is what shows which answers are large in real use (#269 reads it).

The OVER rows on main 8e76600e, sizes measured in the isolated runner (#265 note 17): `capture_pane` (500 lines of
TUI colour 0.74 MB, 2,000 lines 2.76 MB), `git` (a large diff 4.4 MB), `fs_list` (20,000 entries 4.16 MB),
`fs_read` (512 KiB of control bytes 3.1 MB), `hub_board_list` (this host's 268 issues about 0.64 MB, growing; since #269 the chat page reads its light view in
pages of at most 128,000 B on the wire, the full form stays the Board page's and tmm's),
`fs_download` (kept for old apps), and the rest with no cap counted. They are #269's, not changed by #265. Pushes
(`pane_output` snapshots) are another writer and are not counted by the log line (measured 22-25 KB, #264).

## A post's answer does not wait for its typing (board #263, 2026-12-11)

MEASURED on main ff38c764 (#263 notes 4-7), a real gateway of the tree with fake agents in the isolated runner:
`hub_post` answered after the LAST recipient's Enter, about 235 ms a recipient in sequence (the 200 ms beat before
each Enter, `tmux::send_command_with`), so 25 recipients took 5.9 s idle and 7.3 s under load, past the app's 6 s
timer, and `tmm send @all` waited the same (tenet 4: `tmm` never blocks). By source nothing in the answer is known
only after the typing: its row comes from the transaction, `offline` from the resolution and the binds.

- **The rule (ruling 263-1).** On the four RPC roads a caller waits on (`hub_post` and `tmm send` through it, `board
  note --notify`, the dispatching save's brief, an ask's answer or dismissal) NOTHING is typed before the answer: the
  report half runs in the request (`Held::report`: a refused bind said, the `[tmm] offline` room lines, the answer's
  `offline`), and the typing (each bound recipient's rows through `delivery::deliver_recorded`, then the poster's
  offline notice) is handed to the request's list (`Held::deliver_after_answer`). A fired wake and a final reply's
  return type at once as before (`Held::deliver`): nobody waits on their answer.
- **The answer carries it.** `posted::answering`, called by `handle_hub_request` alone, collects the list on the
  request's thread; `rpc::Response::typing` (an opaque `posted::Typing`, `#[serde(skip)]`, never on the wire: an
  older app and `tmm` read the same keys) carries it out. `Typing::run` takes its steps, so running it twice types
  once, and a window whose held rows are gone types nothing.
- **One exit** (`server/answer.rs` `send`): the answer is serialised, #265's bound noted, #266's slow line written and
  the frame queued, THEN the typing runs on the blocking pool. The request's task is detached, so a socket closed in
  between (the queue's send fails, ignored as always) does not stop the typing. The typing logs its end when it took
  1 s or more (`⏱ slow typing after the answer: <method> <ms> ms, <n> steps: <windows>`) and a panic by name (`✗
  typing after the answer panicked: <method> in <session>: <why>; not reached: <windows>`): its rows stay held.
- **Measured after** (the rig below on this ticket's code, isolated runner, 24 fake agents; 1-minute load 4.8 to 5.8
  in the idle rounds, 12.2 to 13.2 under 16 busy processes): the answer took 12 to 14 ms idle and 22 to 38 ms loaded
  at 1, 6, 12 and 24 recipients, with 0 of n typed at it (main: 243, 1,415 and 2,819 ms at 1, 6 and 12, n of n
  typed); the last of 24 was typed 5.6 s (idle) and 7.1 s (loaded) after the post; `tmm send` to 24 returned in
  22 ms, exit 0, `✓ sent`.
- **Named limits.** The last of n recipients is still reached about n × 235 ms after the post (serial, as before).
  A list whose typing never ran (a panic, a gateway stopped in between) waits for the next flush: the recipient's
  turn end, a later line to it, an open Hub's 5 s `hub_activity` read, a restart; there is no clock. A held row is
  typed by whichever typist reaches its window first, in row order (the window lock). The live page's own read
  and the board's notices typed inside their request until #276 (below).
- **Pinned by** `server/hub_rpc/answer_tests.rs` (in-process, private tmux: post A, post B, B's list run first then
  A's: A then B on every pane, once; a duplicate owes nothing; a plain command after an unrun post follows its line;
  the answer serialises as one without a list, two runs type once; the tail types with the socket's receiver gone; a
  panic and a slow end said; the test guard; the door's one production caller, the three deferring call sites and
  the tail's order, counted over production source) and `answer_rig_tests.rs` (ignored, a real gateway: fewer than n
  typed at the answer for n = 12 and 24, each typed once after, a socket closed at once, `tmm send` to 24; times and
  load printed, never asserted). Red on main: the rig read 12 of 12 typed at the answer.

## No answer waits for a delivery (board #276, 2026-12-12)

THE RULE (ruling 276-1): NO RPC ANSWER WAITS FOR A DELIVERY, a line the product decides to type into someone's pane
on behalf of a message, a notice or a held row. A request whose own act IS a write into the pane it names (a
`/command`, an interrupt, terminal keys, a spawn's launch line) answers with that write, as before.

MEASURED on main 09dc9110 (#276 note 3; in-process and on a real gateway of the tree, isolated runner, 24 fake
agents): the live page's read (`hub_activity`) typed every held window before it answered, about 247 ms a window
(24 windows: 5.9 s idle, 7.8 s under load, against the app's 6 s timer; on a real gateway straight after a post to
24: 3.7 s); a board note's notice to assignee and reporter about 510 ms, the review and the change notice about
250 ms each, `--notify`'s notice 519 ms, the read's notice to an unconfirmed line's sender 281 ms.

- **One carrier, #263's list; six call sites join it.** `hub_activity`: its flush (a `Step::Flush`, the same
  `delivery::flush_idle`, after the answer) and its sweep's notices to senders (`posted::owe_live_read`); the board:
  a note's notice, the review notice, the change notice, and `--notify`'s notice (`posted::owe_notice`), each
  a `Step::Notice`; and a repeating wake's notices (board #297): the person's cancel, owed by `hub_wake_cancel`,
  and the first skip's, typed at once by the fire. Outside a request (a row calling a road itself) they type at once.
- **The net stays.** Every live read with something held owes the flush; a read with nothing held owes nothing and
  starts no typing (`telemetry::held_windows`, the query `flush_idle` starts with). A lost flush (a panic, a stop)
  is owed again by the next read.
- **Who is told stays decided in delivery** (ruling 271-3): `delivery::sweep_unconfirmed` sweeps and RETURNS the
  (sender, notice) pairs; the capture tick's `report_unconfirmed` types them at once, the read owes them.
- **The other way a notice is typed after its request already exists** and is not this list: the stop's "may be
  lost" notice (`delivery.rs`) and the retire's notice (`delivery/undelivered.rs`) each run on a detached thread of
  their own, because their caller holds a window lock; a spawn's typed brief runs from the ready watcher.
- **A notice is owed to the AGENT found at its answer, never to a name** (ruling 276-2; validator-2 measured on
  8244dfb6 a same-name replacement, even on the same window and pane index, receiving the old notice). The step
  carries the physical window and the managed home's id read at the answer (its lifetime, #116) and types through
  the bound door (`managed::deliver_chat_line_bound` -> `delivery::deliver_for`), which types only into a pane of
  that lifetime and refuses another at the write with the feed's usual `undelivered (the agent it was meant for was
  removed or replaced)` row. A pane gone gets nothing. No notice is owed when the lookup finds no live managed pane
  or the home's id cannot be read. #263's offline notice to the poster takes the same step. The names the line
  shows are made at the typing, as before.
- **`--notify`'s answer** says what was DONE at the answer: `attempted` names the targets whose live managed pane was
  found and the line queued for (tmm-cli.md § The answer reports stages).
- **Measured after** (the same probes on this ticket's code): the read answered in 0 to 1 ms in-process with 1 to 24
  held windows, each typed once after; the board's notices 0 to 1 ms; `--notify` 35 ms; the read with a sender's
  notice 16 ms; on the real gateway the read sent straight after a post to 24 answered in 1 ms with 0 of 24 typed
  (`[r276]`), every pane typed once. `deliver_recorded` with nothing held: 51 us a call (6,003 us on main: it read
  the mode, two tmux calls, before testing for rows).
- **Named limits.** (a) A notice step is not a row: a gateway stop or a panic between the answer and the step loses
  that notice with no report (the board's thread, the room line and the feed still hold the fact); a notice refused
  because its agent was replaced is in the feed (above). (b) Order across
  requests: a notice is typed after its answer, so a line sent right after a board note can be typed before the
  note's notice; the room's order is untouched, and the notices arrive as before in content and recipients, not in
  their place among other lines. (c) The read still waits for the turn-fact lock while another typist holds it over
  its keys (`telemetry::delivery_decision`, held across a delivery's write since #45): measured on the real gateway
  with the read sent during a post's 24-window tail, `owe_live_read` took about 165 ms, one window's typing, in 4 of 4
  rounds (measured). By source the sweep takes that lock ONCE per read, outside its loop
  (`telemetry::sweep_deliveries`), and only when a row is pending; the lock is a plain mutex with no promised order
  and the tail takes it again for each next window, so a longer wait is not excluded by the code.
- **Pinned by** `server/hub_rpc/owed_tests.rs` (private tmux, posted_tests' fake agents: each site answers with
  nothing typed and types once after; a read with nothing held, or a page back in history, owes nothing; the tick
  types the sweep's notice at once and the read owes it; `--notify` names what it found; a panic in a notice step
  names the flush it did not reach, and the next read types the row once; a board notice and the sweep's notice
  owed to an agent replaced on the same target before the step: the successor's own line first, then nothing of the
  old notice and the feed's refused row, the unchanged recipient once), `delivery/tests/recorded_tests.rs` (`a
  window with nothing held reads no mode`: the mode reader counted, not timed) and `answer_rig_tests.rs` (ignored, a
  real gateway: the read after a post to 24 answers with fewer than 24 typed, and every pane shows the line exactly
  once, the two typists sharing each window's lock). Red on 4ba43194 (main before this ticket's change, with these
  rows): 6 of the 7 new rows fail (the nothing-held row holds on main, where a read owes nothing); the two
  replacement rows fail on 8244dfb6 (the successor got the old notice), with their same-target precondition holding.

## Lessons Learned
- AES-GCM nonce reuse is immediate data loss. Every variant of "share a
  cipher across tasks" needs a mutex; once you have the mutex you've
  given up the parallelism you wanted. Pivot is to *own* the cipher
  (each half by exactly one task) and funnel work through a channel.
- `tokio::task::spawn` around a `spawn_blocking(...).await` is the
  pattern — it lets the async receiver return immediately while the
  blocking work happens on the blocking threadpool. It applies to EVERY
  synchronous handler, not just `handle_request`: the `team_` and `hub_`
  arms do rusqlite reads, spawn
  tmux, and `send_command` sleeps 200 ms per delivery — run inline in the
  business task they parked a worker thread for the whole `@all` fan-out,
  stalling every other connection's pushes (found in the 2026-09-03
  review, when the since-retired `agent_notifications_`/`agent_hooks_` arm
  shared the pattern; only the subscription-map edits, which do no I/O,
  stay async).
- The send task must receive an explicit `InitCipher` message rather
  than reading a shared cipher via `Arc<Mutex<...>>`: the latter
  re-introduces the ordering problem. The former guarantees that by the
  time the task processes an `Encrypted` item, its cipher is in place
  (because it saw `InitCipher` earlier in the same FIFO).
- Receiver's own `decrypt` must stay serial. Moving decryption into a
  spawn would reorder counters; since every RPC dispatch begins by
  spawning (business task), the decrypt step has to happen *before*
  that spawn, in the receiver loop body itself.
