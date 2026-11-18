# System Status (server vitals) — design

Board #56. The WHAT is in
[requirements](../../requirements/features/system-status.md); this is why the
pieces are shaped the way they are.

## The client's poll interval IS the CPU measurement window

CPU% is a delta (busy time / total time between two samples). The obvious
implementations both cost something the feature doesn't need: a background
sampler thread ticks forever for a corner nobody may be looking at, and a
sleep-inside-the-request (sample, wait 200ms, sample) stalls every poll.

Instead `system_status.rs` keeps ONE process-wide `sysinfo::System` behind a
`OnceLock<Mutex<…>>` and each RPC call reports usage **since the previous
call**. The client's low tempo (20s) becomes the measurement window — the
lazy path is also the honest one. Two consequences are deliberate:

- The **first** call of a server's life has no window and answers
  `cpu_pct: null`. The client drops that part for a tick rather than showing
  a made-up 0%.
- Two clients polling share the window (each sees usage since ANYONE last
  asked). For a glanceable number this is fine; it is the documented trade.

## Dependency: `sysinfo`, pinned exact, features cut down

`sysinfo = "=0.39.6"`, `default-features = false`, features `system` + `disk`
only (no process table, no network counters, no multithread refresh).

- **Why a crate at all**: the macOS half (host_statistics64 / sysctl FFI) is
  unsafe code this project cannot exercise in CI or on the Linux dev host;
  sysinfo's readers for both platforms are the ecosystem-standard ones. No
  shell-outs (`df`/`top` are slow and parsing them is a dialect per OS), so
  there is no injection surface and no subprocess cost.
- **Why exact-pinned**: the crate renamed its reading APIs across recent
  minors (0.30→0.31→0.33); a caret would let an unrelated `cargo update`
  break the build.
- **Why desktop-gated** (same `cfg` as `projects`): a phone is a client
  of a desktop server and never answers `system_status`; the sampler would be
  dead weight in the mobile shell.

## GPUs: NVML through `nvml-wrapper`, opened once (board #102)

The owner (2026-11-10: "系统资源状态那里如果是我们这种gpu机器要显示状态 显存利用
率") wants the GPU on machines like this host (one NVIDIA L4). The reader is
NVML through `nvml-wrapper` `=0.13.0`, pinned exact like `sysinfo` and
desktop-gated by the same cfg. Not `nvidia-smi`: a process per poll is the
shell-out this module forbids. Not a hand-rolled `dlopen`: NVML's ABI has
versioned entry points and struct layouts (`nvmlInit_v2`, `nvmlMemory_v2`),
and binding the wrong one reads garbage with no error (leader's ruling, #102
note 1). The crate loads `libnvidia-ml` at run time, so every machine builds
the same, and one without the NVIDIA driver simply has no GPU.

`Nvml::init` runs ONCE per process, on the first `system_status`, and its
answer is kept in a `OnceLock`: a machine with no library or no device pays
one failed load in its life, then reports `gpu: null` on every poll with no
retry and no log. Per card: name, `utilization_rates().gpu` (a card that
does not report it gives `null`), and VRAM as NVML memory v2's own `used`
and `total`, which is the pair `nvidia-smi` reports: `used` leaves out the
driver's `reserved`. Measured on this host's L4 (fix round 1, validator note
12, the real device in Docker's NVIDIA runtime): `nvidia-smi` 17458/23034
MiB; NVML v2 used 18306039808 B (= 17458 MiB), reserved 491651072 B, free
5355208704 B, total 24152899584 B. The first cut used `total - free`, which
counts the reservation and read 0.46 GiB high. `summarize_gpus` folds the cards into the strip's one value: VRAM
summed, utilization the highest card's, the first card's name (pure, unit
tested; this host has one card, so several GPUs are proven by the test
only).

## What the strip shows: one row, fitted at the widest forms (board #167)

The owner, 2026-11-18 09:08: "这里一行能放下，就不用分拆两行了，一行就行，还有 gpu
你这里写的是显存用量百分比，应该用 VMEM 单独写出来，gpu 应该写的还是和核心的利用率
更合理". So GPU is the core utilization (the summary's `util_pct`, the highest
card's) and VMEM the VRAM used, in percent, a part of its own. It replaces #102
note 5 (GPU = the VRAM percentage, utilization only in the card).

**The fit rule (leader ruling 1 on #167, every layout):** the name (when
shown) and then CPU, MEM, GPU, VMEM, DISK are laid in that order into ONE row
of the readout's width, each whole at its WIDEST form, up to the first that
does not fit; what does not fit is in the card, which spells every reading
and opens on hover with a fine pointer and on a tap with a coarse one (#124,
`hoverInfo { tap: true }`). The earlier "touch has no hover card" no longer
holds, so touch follows the same rule. A second row exists only when not even
CPU fits beside the name (§ Several servers). `sysFit` is that rule, pure.

- **Widest form** (`SysPart.widest`): CPU, GPU and VMEM `100%`; MEM and DISK
  the longest string `fmtPair` can print for the reported TOTAL (the total
  over itself, or `9.9/<total>` when its unit has a decimal). It follows the
  total, never the used value, so a changing number changes neither the row
  count nor which parts show; a width change or a change in what the server
  reports (a GPU appears, another total) does. CPU is reserved while a reading
  lacks it (`sysSlots`), so the server's first sample does not reflow a tick
  later. A fixed `100/128G` for every machine was rejected: it takes DISK off
  the default-width strip of every server without a GPU (203.6 > 201).
- **Measured in the page, by a probe:** a `.sv-probe` inside the strip renders
  each widest form and the name with the strip's own markup; it is
  `aria-hidden`, absolutely positioned, `visibility: hidden`, and nothing reads
  the strip's text from it. ONE ResizeObserver on the strip and the probe
  re-decides on a width change or a font load; an effect re-decides when the
  slots or the name change. A strip with no width (a closed drawer, a
  collapsed sidebar) keeps its last fit.
- **First paint:** before the first measurement the strip lays every part in
  one row, 1 row reported. The effect measures after the DOM update and before
  the frame is painted, and a drawer's reveal is measured in that frame's
  ResizeObserver step, whose DOM writes are painted in the same frame. Sampled
  in the real App (playwright 1.60: Chromium 148.0.7778.96, WebKit 26.4): an observer
  created after the strip's, in the same step, saw only the fitted state at
  the 320 drawer's reveal; a control that delays the strip's observer by one
  frame saw the unfitted one (`temp/167/matrix.mjs`, `ONLY=first`).
- **Dots:** GPU keeps `--status-hot`; VMEM is memory, so it wears memory's
  `--status-purple` (the alarm hues warn and danger would read as a warning;
  the order never sets MEM and VMEM side by side).
- **Rule 4:** a card without utilization has no GPU part and VMEM still shows;
  no VRAM total, neither.

Measured on e106c145 + this change, the real App in Docker (playwright 1.60:
Chromium 148.0.7778.96 / WebKit 26.4), widest-form widths (the larger engine): CPU 48.8, MEM
`9.9/60G` 64.2 or `100/128G` 68.7, GPU 48.8, VMEM 57.3, DISK `0.9/1.9T` 68.1,
gap 9; names `remote-a` 51.6, a 19-character name 90 (capped).
Readout: sidebar 180 → 141, 240 → 201, 325 → 286, 420 → 381; the 717 sheet
261; the phone drawer 320 → 259.2, 390 → 284. Host = MEM 60G, DISK 1.9T.

| layout | Single, GPU | Single, no GPU | `seoul`, GPU | `remote-a`, GPU |
|---|---|---|---|---|
| sidebar 180 | CPU MEM | CPU MEM | name CPU | name CPU |
| sidebar 240 | CPU MEM GPU | CPU MEM DISK (128G: CPU MEM) | name CPU MEM | name CPU MEM |
| sidebar 325 | CPU MEM GPU VMEM | CPU MEM DISK | name CPU MEM GPU | name CPU MEM GPU |
| sidebar 420 | all five | CPU MEM DISK | all five | name CPU MEM GPU VMEM (Chromium: all five, 380.1 of 381) |
| 717 sheet | CPU MEM GPU VMEM | CPU MEM DISK | name CPU MEM GPU | name CPU MEM GPU |
| drawer 320 | CPU MEM GPU VMEM | CPU MEM DISK | name CPU MEM GPU | name CPU MEM GPU |
| drawer 390 | CPU MEM GPU VMEM | CPU MEM DISK | name CPU MEM GPU | name CPU MEM GPU |

Every row is 24 px except the capped 19-character name at sidebar 180 (two
rows: the name, then CPU MEM). No value is clipped in any of the 256 desktop
and 144 touch cases (dark and light). `seoul` with a GPU shares the row with
CPU, MEM, GPU and VMEM from sidebar 328 px (Chromium; WebKit 330), 332 / 334
with a 128G MEM total; at the owner's ~325 VMEM is in the card. On the phone
a GPU machine's DISK is in the card. The coarse tap opens the card with every
reading and a second tap closes it (Chromium, at 320, 390 and the 717 sheet);
see § Known limit for WebKit.

**Known limit, WebKit's tap (measured, not on a device):** in playwright's
WebKit a tap's `click` reports `pointerType: 'mouse'`, so `ui/hover.ts`'s tap
opener (which skips a mouse click) never opens the card there; Chromium's
click reports `touch`. Whether iOS Safari does the same is not measured.

Fit is judged by the SUM OF NATURAL WIDTHS plus the gaps against the readout's
width, never by `scrollWidth > clientWidth`: both are rounded to whole pixels,
so a part that flex shrank by 0.4 px reported "not clipped" while its ellipsis
was on screen (#102 round 5).

## Which disk is "the disk"

`pick_root_disk` (pure, tested): the exact `/` mount when present with a
non-zero total, else the largest mounted disk. macOS splits the APFS
container across a read-only `/` and a data volume; "largest total" is the
capacity a person means by 「disk容量」. An empty/unreadable disk list yields
0/0, which the client treats as "nothing to say".

## Client: transport injected, tempo floored, failure keeps the reading

`src/lib/system/` is self-contained: `system.ts` (wire type + pure
formatters) and `SystemStatus.svelte` (the corner). The component takes a
`load: () => Promise<SystemStatus | null>` **prop** — it never imports
`ws.ts`, so it tests with a stub and integrates into App with two lines
(mount + wire `load` to the RPC), keeping the App/ws territory free for
concurrent work.

- **Tempo**: `interval` prop defaults to `SYS_POLL_MS` (20s) and is clamped
  to `SYS_POLL_MIN_MS` (5s) — the server computes CPU% over this interval,
  so a hot loop would be cost AND noise. Hidden (`visible === false`) stops
  the timer entirely (the hidden-terminal lesson in miniature); re-show
  reads immediately.
- **Fail-soft**: only a truthy answer overwrites the reading ("I could not
  ask" is not "there is nothing" — the roster lesson), and nothing renders
  until the first success (the verdict rule).
- **Formatting**: `fmtPair` puts used/total in the TOTAL's unit so the pair
  reads as a fraction (`210/473G`), one decimal only under 10. Labels
  CPU/MEM/DISK are universal abbreviations — no i18n entries needed.
- **The full reading is the hover card** (motion.md §1.16, board #86): the
  corner wears `use:hoverInfo` and the ONE shared card spells what the
  abbreviation drops — CPU to one decimal, memory and disk as two-decimal
  fractions with a percentage (`sysDetail`, pure, same drop-the-unknowable
  rule as `sysParts`) and the poll tempo as the note. The native `title`
  that used to carry this is gone: a second tooltip beside the card is the
  species the rule forbids. Load average and uptime are NOT on the wire
  (`system_status` returns cpu/mem/disk only), so the card does not invent
  them.

## Integration (App, board #56 final phase)

`ws.ts` exports the typed wrapper — `systemStatus(): Promise<SystemStatus |
null>` — whose `catch(() => null)` absorbs EVERY failure including an older
or mobile server's method-not-found: null is the reading the component
already treats as "keep what I have / say nothing", so no error can escape
into the page. App mounts exactly one sampler whenever connected
(`sysMounted = connected`) and passes `visible={connected}`, so a dropped
connection stops the timer. Layout changes only where that singleton paints:
desktop keeps it in the primary sidebar; touch parks it until the current
visible page contains an open shared `.side-sheet`.

**The strip belongs to the primary sidebar, never the main column.** Board
#85 replaced the full-width flow footer after the owner reported that the
grey horizontal row still read as crossing the work area. App keeps ONE
polling instance in a shell-level `.sys-sidebar`: fixed at `left: 46px`
(after the icon rail), `width: var(--sidebar-w)`, with a single named 24px
height. The page keeps the full viewport height; no footer track, colour,
border, or empty reservation extends under the terminal/content column.

Fixed is safe here because space is reserved, not hand-waved: the three
shared primary-sidebar shells (`.sidebar`, `.term-side`, `.files-left`) get
bottom padding of that exact named height while the desktop rail layout is
active. The Files PAGE takes the same padding (`.files.strip-over`) whenever
no list column is under the strip: its single-pane chain, or the split with
its list hidden below 900px. Its content then fills the strip's corner, and
the review fold's "Comments (N)" and "Send as feedback" took 0 clicks under
the strip at 700 and 390 px (#434, validator on 4500d422). The Hub drawer's
Files never sits under the strip and never matches. Global `border-box` makes their content area end above the strip, so
their last row remains visible and scrollable. The strip is singleton rather
than copied into every page, preserving one poll timer and one CPU sampling
window. Its z-index sits below the icon rail and popovers.

On touch, the same shell instance is hidden by default. A relational gate on
`.page-layer:not(.hidden) .side-sheet.open` reveals it at `left: 0`, the
shared drawer's exact `min(300px, 86vw)` width, and z27 (one step above the
drawer's z26). That open drawer reserves the same 24px plus `--sab`, and the
strip includes that safe-area padding, so the final list row and the reading
both clear the home indicator. Restricting the gate to the visible page
prevents an open-state class parked in a kept-alive hidden page from leaking a
status row onto another tab. One component means one 20s timer, not one per
page.

Visual hierarchy is a quiet system-monitor readout, not three cards. The
shared sidebar background continues uninterrupted; each metric has no local
fill, border, radius, or padding. A restrained 4px accent/purple/green (GPU: orange) dot is
the only category colour, labels use `--text2`, and the actual readings use
full `--text` ink plus the mono data face. Metrics use natural width and flow
from the left rather than stretching into three equal columns. Both themes
therefore stay legible without making telemetry compete with the work.

## Several servers: the reading is the focus's (board #335 ③c-5)

With Aggregate mode (websocket-client.md ③) the app holds several servers at
once, but a machine's CPU is not another machine's, so the strip never sums
or averages. It shows ONE server's reading — the focused one's. App passes
the singleton two more props: `owner` (the bound runtime HANDLE, not its id —
reviewer P1-C2 on 018d4fa5: a same-id runtime replaced by a reconnect is a new
owner) and `tag` (its name: in Aggregate ALWAYS the focus's name, one member
included or many — orchestrator 02:28, the name is the identity of the number
and coarse input has no hover; Single passes null). The one effect that owns
the timer depends on `owner`, and every run is a GENERATION: the last reading
is dropped before anything is asked, the new owner is read at once, and an
answer is shown only if the generation it was asked in is still current — a
late answer of the old owner's (A's request still out when the focus moved
to B) is dropped, so B's tag never sits over A's numbers; unanswered is no
reading, never a relabelled old one. The name sits BESIDE the reading (the
one `ServerTag` atom) and the card's title carries it too. `load` is still
injected from the bound runtime, so the component imports nothing of
servers. Only the focus is polled (D4): no member's vitals are fetched for a
hover or a row, and the server switcher's card carries no readings at all
(websocket-client.md ③c-5). The 08:17 sentence promising every member's
reading on its Connection row is withdrawn (orchestrator 02:28).

**A shown server name shares the one row (board #167, the owner 2026-11-18
09:08: "这里一行能放下，就不用分拆两行了，一行就行"; leader ruling 1 on #167).**
The name leads the row and the parts follow it under the one fit rule (§ What
the strip shows), so in Aggregate the parts the name pushes out are in the
card, never a second row. #103 (leader note 13, 2026-11-14) had given a shown
name a row of its own on every layout, because a per-case layout once clipped
names; that two-row strip is what the owner pushed back on, and his standing
word on this bar is #326 ("需要维持得小一点"). The name is still never cut to
fit the numbers: it is laid whole, at its `ServerTag` width (the atom's own
10em cap), before any part. A second row exists only when not even CPU fits
beside the name (measured: the capped 19-character name at sidebar 180, 90 +
9 + 48.8 > 141): then the name alone on row 1 and the parts that fit on row 2.
The strip reports `rows` to App, which sets `sys-two-rows` on `main`; that
class gives `--sys-sidebar-h` its one second value, `calc(2 * 24px)`, and the
strip, the desktop sidebars' bottom reservation and the open phone drawer's
all follow that one variable. The reservation is bottom padding, so a row
change on a sidebar resize moves no list row and no sticky head (#164).
`rows` and the render gate read the same parts: a strip with nothing to show
draws nothing and stays 24 px (validator, #103 note 16).

## Tests

- Rust (`system_status.rs` module tests): first-call-null then bounded
  percent; `pick_root_disk` preference + fallbacks + degenerate cases; the
  serialized wire shape.
- `system.test.ts`: formatter behaviour incl. clamps and verdict-rule
  emptiness; the tempo constants; the parts' order and widest forms (they
  follow the total, never the used value); `sysFit` with the measured widths
  as literals (#167).
- `system.source.test.ts` pins the contracts refactors would silently break:
  no ws/App/hub imports, the interval clamp, hidden-stops-timer, the
  failed-load-keeps-reading shape, tokens-only type.
- `App.shell.mount.test.ts` (③c-5): the reading is the focus's and named
  beside the number; a focus move drops the old reading before the new server
  answers and reads it at once; A's late answer does not overwrite B's; A→B→A
  fast lands only the final owner's; one included member is still named;
  the other member is never polled; Single names no server.
- `SystemStatus.mount.test.ts`: a fresh handle for the same id is a new
  owner (the old handle's late answer is dropped); after unmount a late
  answer reaches no DOM (the test asserts the absence of the corner, not the
  absence of an internal assignment — the cleanup clears the timer and does
  not bump the generation). Board #167, with a given strip width and probe
  widths: a changing number keeps the row count and the parts and a width
  change moves them; GPU = utilization and VMEM = VRAM in strip and card;
  several cards, no utilization, no GPU; a second row only when CPU does not
  fit beside the name; the probe is aria-hidden and not the strip's text; an
  unmeasured strip is one row of everything and a hidden one keeps its fit.
- The real-browser matrix (`temp/167/matrix.mjs` in the builder's worktree,
  not a suite): 400 cases, the first-paint samplers with their control, the
  coarse tap card, `seoul`'s smallest width.

## Rules and their reasons

Each entry is a decision with the reason it was made; treat them as normative. They lived in the root `CLAUDE.md` until 2026-09-02 (board #73), when that file became an index and the rules moved next to the design they belong to.

### Server vitals occupy reserved sidebar space; they never enter the main column

(board #56, refined by #85): desktop `system_status` samples CPU/MEM/root disk in-process through exact-pinned, desktop-gated `sysinfo`; the 20s client poll is the CPU delta window and first CPU is null. `SystemStatus` keeps the last good reading. App mounts one connected-client sampler: desktop places it at the primary sidebar's exact x/width and `.sidebar`, `.term-side`, `.files-left` reserve its named height, and so does the Files page when no list column is under the strip (`.files.strip-over`, #434); touch reveals that same instance only under the current visible page's open shared side drawer, whose bottom reservation includes the safe area. Metrics are natural-width and left-aligned. The main page remains full-height and receives no footer row. A fixed strip without matching sidebar reservation, duplicate per-page samplers, a full-width footer, pointer-through claims, and layer-only insets are forbidden.

### One row, fitted at the widest forms; the card spells the rest (#167)

The owner (2026-11-18 09:08): one row whenever it fits, GPU is the core's
utilization, VMEM the VRAM. On every layout the name and then CPU, MEM, GPU,
VMEM, DISK are laid whole, in order, at their widest forms (which follow the
reported totals, never the used values), up to the first that does not fit;
the hover card, opened by hover or a coarse tap, spells every reading. A
second row exists only when not even CPU fits beside the name. Deciding the
fit on the current numbers (a strip that flips as CPU goes from 5% to 100%),
cutting a part or the name to make room, a second row because the name costs
a reading, and a touch-only rule are forbidden.

### The strip shows one server's reading, the focus's, named beside it, never a sum (#335 ③c-5; P1-C2)

A machine's CPU, memory and disk are its own; adding two machines' is a
number that describes nothing. With several servers held, `SystemStatus`
takes the focus's HANDLE and name (`owner`, `tag`): a new owner drops the
last reading, invalidates every answer still in flight (generation) and reads
again at once; in Aggregate the name sits beside the number always. Only the
focus is polled (D4); no other member's vitals are fetched for any surface.
Summing or averaging across servers, keeping the old server's reading until
the next tick after a focus move, showing an old owner's late answer under
the new name, keying the owner by id (a reconnected same-id runtime borrows
nothing), a hover-only name, and a per-member sampler are forbidden.
