# Testing Conventions

Frontend tests and repository development-script tests run with `pnpm test`
(`node --test`, no framework, no tmux needed). Rust tests: `pnpm run test:rust`
(`cargo test -- --test-threads=1`, needs a running tmux). Multi-server work has a
third environment, Docker, with its own smoke `pnpm run test:e2e:docker`
(below). This file governs the frontend side, the one Rust rule below, and
that environment.

The frontend suite is read from node's own summary line, and in the isolated
runner it reads `skipped 0`. The suite holds rows whose skip depends on the
run's environment (git with a `main` ref, the runner itself, a non-root user,
Linux or not Windows, not the live rig, the cargo home's wry source); in the
runner none of them fires, so `skipped 0` means every such witness could see.
A row node counts as skipped at a gate is a finding: a row that can never run
is removed with its reason (board #230: the one that skipped needed two
commits git had pruned) or given what it needs; a run whose environment made
a witness skip gives no credit until it is repeated where the witness can
see.

Rust's summary has no skipped count, so a Rust test never returns early and passes
because something it needs is missing (board #231, ruling 231-1 (2)). A rig whose tmux
session cannot start fails BY NAME at its start: the eleven rig starts (`Rig::start` in
`server/{ask,dashboard,page_rpc,picker_hold,exited_hold}_tests.rs`, `rig` in
`self_command_tests.rs`, `Rig::new` in `agent_notifications/subagent_tests.rs`,
`Lifetime::with_backend` in `projects/delivery/lifetime.rs`, `restart_inflight_case` and
`Booting::new` in `server/hub_rpc.rs`, `two_cat_panes` in `tmux.rs`) return their rig, not
an Option, and start it through ONE door, `tmux::test_support::start_session`, which panics
with the rig's name, tmux's status and stderr. Its exit status alone is not enough: measured
in the runner on tmux 3.2a, `new-session -d` on a socket it cannot create exits 0 with an
empty stderr, so the door then asks for the session `-s` names, exactly, on the same server, and
a start with no `-s` name is refused by the rig's name before tmux runs (its inert row names a
socket in a directory that does not exist).
The door's one failed-start row (`tmux/start_session_tests.rs`,
`a_rig_whose_session_cannot_start_fails_by_its_name_with_what_tmux_said`: the one that runs tmux, beside
the inert missing-name row above) stages that start on a socket in a
directory that does not exist, so nothing live is contacted; with the exact `has-session`
removed the row is red (it was, on the first build of the door).
Where the runner does not carry a tool a row needs, the row is `#[ignore]`d with its reason (what
it needs and where it runs) and fails by the tool's name inside (`backends::dsh::tests::needs`), so
the summary's ignored figure shows it. In the measured whole-suite run on `31b3a762` the real-dsh
cases did not execute: four rows returned early and passed, and a fifth dropped its real-dsh case
with a printed line. They are the five ignored rows of `backends::dsh` now (the dropped case is
`real_dsh_tests.rs`'s own row), so the lib's ignored figure went from 10 to 15. Whether the
runner carries the real dsh is #258's decision.
The other printed skips are held by a ratchet in the sleep pin's form, not turned into failures
(ruling 231-2): `skip_pin_tests.rs` counts, per file, the lines that hold a print macro and one of
its written stems (`skipping`, `skipped`, `SKIPPED`), against its BASELINE (146 lines in 19 files
at this delivery: tmux guards, tool guards, the root case, a project that could not be adopted,
and one line of tmm's own output, each row saying which). No new printed skip lands; a file's
number never rises; it falls when a guard becomes a failure by name, and the row then demands
the lower number. Its second row finds every tool the table's labels name after `tools:` (tmux,
node, zsh, openssl, script) on the run's PATH by `tmux::find_on_path`, without starting it, or is
red by the tool's name: so a gate without a tool is one red row, not thirty quiet passes. NAMED
LIMITS: a test that returns early and prints nothing; a skip printed with other words; a stem on
another line than its macro; and the baseline itself: a counted tmux guard whose server failed
to start passes in silence in that run (none of the baseline's guards fired in the measured
whole-suite run on `31b3a762`). The tool row says a tool is found, not that it works.

Every change under `src-tauri/` also runs the Android compile check,
`pnpm run check:android` (`cargo check --lib` for `aarch64-linux-android` with
the NDK `build:android` uses; no emulator), and it must report zero errors. A
builder runs it before handing over, and a validator runs it on every such
change (board #32: main stopped compiling for Android after three desktop-green
merges in one day). Always the lib: `build:android` builds only the lib, and
the bins do not compile for Android. The command and the reason are in
[android-platform.md](../design-docs/features/android-platform.md#the-android-compile-check-is-the-lib-never-the-bins-board-378).

Every change under `src-tauri/` also runs `pnpm run check:mac` (board #143),
and it must exit 0. It compiles the Rust code, TESTS INCLUDED, for
`aarch64-apple-darwin`, for the default features and for
`--no-default-features`, offline in the isolated runner (what it downloads and
where: development.md § The Apple-target check). Incident (#136, validator-2
note 21): a test helper called `libc::pipe2`, which macOS does not have, and
nothing in the gates compiled the Apple target. What it does NOT check: C code
(the build scripts of the C crates run a stand-in compiler,
`scripts/mac-check-stand-in-cc.sh`, that compiles nothing, because this host
has no Apple clang or SDK), linking, and running. The stand-in answers YES to
every call, so a build script that PROBES the C compiler (does this flag or
header work?) sets the cfg a successful probe sets, which a real Apple clang
might not (reviewer, #143 note 27): the Rust then checked is the probe-passed
variant, and the owner's Mac build is the check for the other. A Mac build and run stay the
owner's check (clawdbjs). Unix-specific code still names its cfg
(`target_os = "linux"` beside the other unixes), and the gate is what catches
the one that does not.

## The Rust suite runs SEQUENTIALLY and ISOLATED, and never kills a server it did not make (board #349)

Incident 2026-10-12 05:51: a bare `cargo test … --lib` — no `--test-threads=1`
— killed the developer's DEFAULT tmux server; every session on this host
(four projects' agents, the owner's shells) was lost. Mechanism: the tasks
tests' private-server helper issued `kill-server` through the process-global
socket (`tmux::set_socket`); run in parallel, the gateway probe tests, which
start a server and so set that global to `None`, had just reset it, and the
kill landed on whatever `tmux` resolves on its own — the default server.
The only protection was a sentence in a comment saying "sequential tests".

Incident #2, the same day, 07:12:21: the fix for 05:51 was under review, and a
negative control on it — a mutation that deliberately put the 05:51 bug back
(`kill-server` through the global) to prove a test would notice — was run in
the developer's own shell: `$TMUX` set, no `TMUX_TMPDIR`, no throwaway victim.
The new scope had restored the global to `None` before the mutated kill ran,
so the deliberately broken kill went to the real default server. Every session
on the host was lost a second time. Two lessons that are now mechanism, not
rules of conduct: a test process must never be able to SEE a real tmux, and a
helper must destroy its server before anything restores the global.

Four mechanical rules replaced the comment, the first in `scripts/test-rust.mjs`
and the rest in `tmux::test_support`:

- **A full `pnpm run test:rust` runs EVERY test target** (board #11): the
  wrapper always passes `--no-fail-fast` (a caller's own is not repeated;
  `--lib`, `-p` and filters still narrow). Without it cargo stops at the
  first failing test binary, and on this host the lib always has its known
  host failures, so the `tmm` bin, `main.rs` and all 21 integration targets
  never ran: every "full run" cited on #2 to #7 covered the lib only (#8,
  validator, 2026-11-05). #8 measured the cost of running them: about 45 s
  for all non-lib targets together, against about 330 s for the lib. The
  exit status is still non-zero when any test in any target fails.
- **`pnpm run test:rust` isolates the test process from every real tmux.** It
  runs cargo with `TMUX`, `TMUX_PANE`, every `TMM_*` and `TOKEN` unset and
  `TMUX_TMPDIR` set to a fresh `mkdtemp` directory, with `--test-threads=1` FIRST in libtest's option region
  (right after the cargo/harness `--`, before any second `--` the caller
  passes — libtest stops reading options there and treats the rest as test
  filters, measured 2026-10-12) and any `--test-threads` the caller wrote in
  that region dropped, so there is exactly one and it is ours; afterwards it
  kills — each by its own `-S` path — any
  server a test left under that directory, then removes it. The "default"
  server a test could reach is an empty throwaway that did not exist before
  the run. The real server's socket is simply not where the process will look.
  `TMM_*` and `TOKEN` go one layer up (board #407, 2026-10-16): a runner
  whose environment carried `TMM_SERVER=ws://127.0.0.1:9899` (measured on
  tasks run before 17:38 that day; an agent pane carries `TMM_PROJECT`,
  `TMM_AGENT` and `TMM_MCP_CONFIG`, not `TMM_SERVER`) made
  `a_task_runs_with_its_starters_identity` read that real gateway as the
  server of a task whose starter had none; `TOKEN` is the
  credential `Config::load` reads before `config.toml`. This removes the
  caller's inherited routing, identity and credential, nothing more: it is
  not a network sandbox, and `HOME`, `XDG_CONFIG_HOME`, `HOST`/`PORT` and
  `config.toml` still resolve, so a test that talks to a gateway sets its own
  endpoint, token and config dir on its child process.
  Any other cargo test invocation on this host goes through the wrapper,
  which takes cargo's own arguments: `pnpm run test:rust -- <filter|--lib|-p …>
  [-- <harness args>]`, or the same without the first `--`. pnpm 12.16.1
  hands the script that first `--` literally (npm swallowed it), so inside a
  package script `test-rust.mjs` drops ONE leading `--` (`scriptArgs`, board
  #37: before, `-- --lib x` sent `--lib` to libtest, "Unrecognized option:
  'lib'" in every target). Run directly, `node scripts/test-rust.mjs -- …`
  keeps its `--`. The other wrappers were checked: `test:e2e:docker` only
  looks for `--keep` anywhere in its args, `isolated.mjs` is run with node and
  splits at its own first `--`, and `preflight.mjs` takes no forwarded args. When cargo must be run by hand, the equivalent is
  `env -u TMUX -u TMUX_PANE -u TOKEN $(env | sed -n 's/^\(TMM_[A-Za-z0-9_]*\)=.*/-u \1/p')
  TMUX_TMPDIR=$(mktemp -d /tmp/tmm-iso-XXXX) cargo test --no-fail-fast … -- --test-threads=1`
  (every `TMM_*` the shell has, not a list; checked in bash and zsh). The split of guarantees: the wrapper guarantees
  the directory is FRESH; the Rust gate guarantees only that the process is
  NOT looking at the real tmux (`$TMUX`/`$TMUX_PANE` unset, some
  `TMUX_TMPDIR` set) — it cannot tell a fresh dir from a reused one, and the
  private servers' own sockets live under `std::env::temp_dir()`, not under
  `TMUX_TMPDIR`. The cleanup claim is for the wrapper's normal and error exit
  (its `finally`); a wrapper killed with SIGKILL leaves the dir, which the
  next run does not reuse.
- **The wrapper runs cargo under a umask with no group/other write bits**
  (`caller | 022`, restored afterwards; 2026-11-03). The store refuses a
  `state.db` whose directory or any ancestor another user can write
  (`safe_fs::trusted`), which is right for production; but the suite makes its
  directories with the process umask, and on an Ubuntu host with the
  user-private-group umask `002` every one was `775`: 449 of 1252 tests
  failed in one run, 414 of them with `Permission denied: … other users can
  write to it`. A hand-run cargo needs `umask 022` in front too.

- **A destructive command names its server on the command line.**
  `destroy_private_server(socket)` runs `tmux -S <socket> kill-server` through
  `run_tmux_on`, never through the global — the type cannot express "no
  socket" — and refuses, with a panic a test cannot shrug off, anything
  `is_private_socket` rejects: not absolute, not under the temp dir, not a
  `tmm-test-*` file name, or the implicit socket (`tmux::implicit_socket()`:
  `$TMUX`'s path, else `$TMUX_TMPDIR`-or-`/tmp` `tmux-<uid>/default`, read
  from the environment without asking tmux). That is "a private test server's";
  it does not prove this test created it and does not claim to. Every private
  server is a `PrivateServer` (RAII: destroyed by its own socket on drop, on a
  passing test and on an assertion failure alike); `PrivateTmux` wraps one and
  its `Drop` does not consult the global at all.
- **A test touches the global inside ONE `GlobalSocket` scope.** Opening it
  locks the global and snapshots its value; dropping it restores the snapshot
  and only then unlocks — on a normal exit and on a panic — so the next test
  finds what it would have found, and no test writes the global outside a held
  scope (`GlobalSocket::set` is the only sanctioned write). Every `PrivateTmux`
  is started inside a scope the test holds; every probe test that starts a
  real server opens one first.
- **That scope refuses to open unless the run is serial AND isolated.** Before
  any tmux command or global write it reads what libtest reads — the test
  binary's argv for `--test-threads=1` / `--test-threads 1` (last one wins,
  and only up to the first bare `--`: libtest stops reading options there, so a
  `=1` in the filter zone is a filter, not a promise), else
  `RUST_TEST_THREADS=1`, else libtest's default of the machine's
  parallelism — and separately that `TMUX` and `TMUX_PANE` are unset and
  `TMUX_TMPDIR` is set; each failure panics with its incident's date and the
  commands that satisfy it. A mistake fails at once, needs no contention, and
  happens before a side effect. Pure-function and `Scratch` tests that never
  touch the global are not gated.
- **A `PrivateTmux` destroys its server BEFORE its scope restores the global.**
  Its `Drop` body kills the server by its own socket first and only then puts
  the global back, and `server` is declared before `guard` so the implicit
  drops agree. With the explicit `-S` the order changes nothing; it is the
  layer that holds if the `-S` is ever lost — the 07:12 kill found `None` in
  the global because the restore had already happened. A test pins both the
  body's statement order and the field order.

So `pnpm run test:rust` is the command, and the only one: a bare `cargo test`
fails fast at the first tmux-touching test — on parallelism, or on seeing a
real tmux — and kills nothing. Negative controls that touch a destroy path
(`kill-server`, socket removal, a sweep) are run only by the validator, on an
isolated victim, never in a developer's shell; a builder's evidence for such a
control is "left to validator". Reproduced on an isolated
`TMUX_TMPDIR` standing in for the default: before the fix one parallel run of
`tasks::tests gateway::probe::tests` killed it; after, every protected test
(12 of them) refused at the gate on each of three runs, no tmux command ran,
and the victim stayed alive. Controls, each on the committed code: dropping
the `-S` from the destroy path fails the own-socket test (a second private
server stands in for "the server the global now points at" and must survive
the first one's `Drop`); dropping a scope's restore fails the restore test
(two scopes in sequence, the second must open on the entry value); dropping
the serial check lets a protected test run under `--test-threads=4` in a
subprocess, which the gate test refuses to allow; dropping the refusal fails
the predicate test. An earlier control that removed only the probe tests'
locks did NOT revive the kill (the `-S` alone prevents it) — that was recorded
as such, and is why the lock's own contract is now tested as state
restoration, not as a prevented kill. `CARGO_TARGET_DIR` and worktrees are
fine.

## A hand-built rig names its tmux server on every destructive command (board #406)

Incident #3, 2026-10-16 17:38:32: every tmux session on the host died again.
The cargo path above was not involved. The cause was a validator's
hand-written shell rig (a throwaway gateway with its own HOME and tmux for
#404), whose `init.sh` ran, in this order:

```sh
source env.sh        # exports TMUX_TMPDIR=/tmp/val404r5/tmuxdir, which does not exist yet
tmux kill-server     # bare, no -S
mkdir -p $M/tmuxdir  # the directory is created only here
```

Measured on tmux 3.6a (this host), with `TMUX` unset: when `TMUX_TMPDIR`
names a directory that does not exist, tmux does NOT fail. It falls back to
the real default server: `tmux ls` lists the owner's sessions and exits 0,
and `display -p '#{socket_path}'` prints `/tmp/tmux-<uid>/default`. When the
directory exists but holds no server, `tmux ls` fails with
`error connecting to <dir>/tmux-<uid>/default` and exits 1. So `TMUX_TMPDIR`
isolates nothing until its directory exists, and the bare kill went to the
owner's server. `scripts/test-rust.mjs` is safe because it `mkdtemp`s the
directory before anything runs. An ad-hoc rig has no wrapper and no Rust
gate, so these rules apply to every tmux command outside cargo, in scripts
too:

- **A destructive tmux command names its server.** `kill-server`,
  `kill-session` and any sweep run as `tmux -S <absolute private socket> …`.
  A bare `tmux kill-server` is forbidden everywhere. A rig defines its socket
  once (for example `TSOCK=$M/tmuxdir/tmux-$(id -u)/default`), refuses to
  continue if `TSOCK` is not under the rig's own directory, and sends every
  tmux call through it.
- **Create `TMUX_TMPDIR` before exporting it.** Run `mkdir -p` on the
  directory in the same line that exports the variable, before any tmux
  command, and stop if the `mkdir` fails. A teardown works in this order:
  stop the rig's server through its socket and confirm it is gone, and only
  then remove the socket and the other files. Keep the directory itself while
  a later step can still run tmux. A kill that was only attempted, or a
  socket path that disappeared, does not mean the server is gone; deleting
  the socket of a live server leaves it running and unreachable.
- **A teardown kills what the rig owns, by its own identity.** Kill the tmux
  server by its socket path, and the rig's other processes by pid after
  checking that the process environment carries the rig's `HOME`. Never kill
  whatever tmux resolves on its own. A leftover server whose socket file was
  unlinked cannot be reached with `-S`. Kill it by pid only after `ss -xlpn`
  shows that the pid listens on the rig's socket path.

The Docker live rig (`docker/live/live-check.sh`) follows the same rule
although it refuses to run outside its container (#209): that refusal limits
where a bare call lands, it is not the form the rule asks for. A body that
live-check.sh SOURCES (`docker/live/long-echo.sh`, `kiro-v3.sh`,
`restore-evidence.sh` and the function libraries) relies on that refusal,
made before it is sourced; run directly, one is not refused (#282, ruling
282-1). Board #220
(ruling 220-3, validator-2's hold on `788b1c24`: five bare `kill-server` and
`kill-window` in the new restore checks): the restore checks drive their own
server, `S=/work/tmm-220/sock` in a directory of its own with mode 700 (the
restore refuses a socket directory others can reach), and restart the gateway under test on it
(`tmux_socket`). Every destroy spells its socket on its own line, `tmux -S
"${S:?}" kill-…` (an empty `S` aborts the line before tmux runs); probes go
through ONE wrapper `T() { command tmux -S "$S" "$@"; }`; and the script
refuses to go on (exit 2) unless `S` is the path it set and its own server
answers there. A source row in `scripts/live-docker.test.ts` pins the literal
form: every destroy in the script is `tmux -S "${S:?}" kill-…`, one wrapper,
the refusal, and no bare `tmux` in the two #220 checks (red at `788b1c24` on
exactly those five lines, and on the `T kill-…` form).

The 17:37 teardown of the previous rig, whose directory existed, was scoped
correctly. Cleanup after the incident (2026-10-16) killed the leftover rig
servers this way: three by `-S`, and four `tmm-test-own-a-*` servers from
10-12 by pid, since their socket files were already gone.

### In a pane TMUX wins over TMUX_TMPDIR (incident #192, board #209)

Incident #4, 2026-12-03 12:35:12: the real server died a fourth time. An
agent, in its own pane on the host, ran one chained line to see what tmux
prints for "no server": `d=$(mktemp -d); TMUX_TMPDIR=$d tmux -f /dev/null
list-sessions; … new-session -d -s x cat; … kill-session -t x; … TMUX_TMPDIR=$d
tmux kill-server; rm -rf $d`. The list printed the owner's ten sessions, the
line created `x` and `y` among them, and the kill ended the server every
project's agents ran on (44 agents, about 80 minutes without a server).

Measured in the isolated runner on tmux 3.2a, the host's binary: a pane has
`TMUX=<socket>,<pid>,<index>`, and with `TMUX` set, `TMUX_TMPDIR=<dir> tmux …`
addresses the server `TMUX` names (`display -p '#{socket_path}'` printed it).
`TMUX_TMPDIR` is not consulted. Only a socket on the command line (`-S
<path>`, `-L <name>`) or `TMUX` removed from the environment leaves that
server. The section above measured `TMUX_TMPDIR` with `TMUX` unset; this is
the other half. So in a pane `TMUX_TMPDIR` isolates nothing, and a destroy is
never chained after a probe in one call: the probe's output, which would have
shown the real sessions, arrives only after the kill has run.

The mechanism for this path, an agent's own command in its pane, is the tmux
guard first on every managed agent's PATH (agents-overview.md § The tmux guard
is first on that PATH). It refuses a kill-server that names no socket or names
the shared server (by file identity, links followed), and any call with
`TMUX_TMPDIR` set while `TMUX` names a server outside that directory. Its own
refusal rows run it in front of an inert recorder, never a live server: a
row must stay harmless on the day its gate slips (ruling 209-4). **Its limit:** it stops a slip by PATH only. `/usr/bin/tmux
kill-server`, `command -p`, a reset PATH, `run-shell`, a `source-file`, an
alias or a pane that is not a managed agent's are not stopped, so the rules
above still hold: a destroy names a socket the rig created with `-S`, inside
the isolated runner. `docker/live/live-check.sh`, which calls bare `tmux`
throughout, refuses to start unless its image's marker `/etc/teammux-live-rig`
exists (pinned in `scripts/live-docker.test.ts`).

### A Rust test reaches tmux only through a server it names (board #229)

Found on #215 (ruling 215-2, reviewer note 11 (d)), measured 2026-12-09 on
main `5d12acb5`: 182 bare `Command::new("tmux")` calls in test code, a
`new-session` and a teardown `kill-session -t =<name>` in most tests
(`projects/exited.rs:181` was the first one named). A bare `tmux` reaches
whatever server the process resolves, so on a host it is the owner's. Now each
such test holds `GlobalSocket::hold()` + `PrivateTmux::start(&scope, tag)`
(`tmux::test_support`), makes its sessions with `server.run(&["new-session", …])`,
and has no teardown kill: the private server's drop ends every session by its
own socket, on a pass and on a panic alike. A rig struct that makes the session
takes `&PrivateTmux` (it cannot own it: `PrivateTmux` borrows the scope), or
keeps `server.socket()` for calls made from a `'static` closure
(`run_tmux_on(Some(&socket), …)`). The scope is opened at the top of the test,
so a `tmux::Scratch` made after it drops first, while the global still names
the private server: in such a test the Scratch's pre-clean and drop land on
that server. A Scratch in a test with no scope stays on the run's default
server (below, board #231): `Scratch` is not private by its type, and that is
ruled, not owed (#231's withdrawn acceptance 2 and 3).

`tmux_socket_pin_tests.rs` (`every_tmux_launch_and_destroy_is_counted_in_the_table`)
holds it by COUNTING, not by reading calls (rulings 229-6 and 229-7, after
three rounds of a reader of Rust and shell that each missed an ordinary shape).
Its property: no tmux launch and no tmux destroy enters or leaves a source file
uncounted. It proves nothing about a call; every change shows as a number in
one table, and the table's diff is the review.

- **Scope:** every `.rs` file under `src-tauri` but the build artefacts in
  `src-tauri/target` and `src-tauri/gen` (excluded by those paths, so a `gen/`
  or `target/` elsewhere is read), and every file under `scripts/`. There is no
  "is this test code" question; product files are counted too.
  `docker/live/live-check.sh` is outside it: it has #220's own pin in
  `scripts/live-docker.test.ts`.
- **Basis:** the RAW text, comments, strings and the row's own file included,
  so that anyone reproduces a count with grep:
  - verb: `grep -o -E 'kill-(server|session|window)' <file> | wc -l` (every
    occurrence, inside a longer string too);
  - door: `grep -o -w -E 'kill_(session|window|server)' <file> | wc -l`
    (definitions, calls and mentions alike);
  - launch: `grep -o 'Command::new([^)]*tmux' <file> | wc -l` (the argument
    text, to the first `)` on that line, says tmux; matches do not overlap, so
    a launch nested in another's argument is one; `find_tmux(` is not counted
    on its own).
- **The table** (`TABLE`): file, class, count, and what the occurrences are, in
  words. A destroy a test runs is named by its route (board #231): private
  (the command names a server the test made: `-S`, `run_tmux_on(Some(..))`,
  `server.run`), scoped (through the global while the test holds
  `GlobalSocket::hold` and its `PrivateTmux`, so the global names that server),
  or run-default (a call through the global with no held scope: the run's default server,
  below). The pin's header points by file and row at what holds each route.
  Other occurrences are data (never run), product, or a comment; where kinds
  are mixed the words give the split and the row checks
  the sum. The words are a DECLARATION read in review, not something the row
  proves. Any count that differs in either direction, a file the table names
  that holds none, or a file that holds one the table does not name, fails
  naming file, class, expected and found. A legitimate new private kill in a
  test is one number and its words changed in the same commit. NAMED LIMIT:
  nothing holds a destroy's target exact (`=<name>:`, through
  `tmux::exact_session`); a new destroy is a new counted line, and its target
  is read in review.

Two test groups are NOT moved by #229 and keep no scope after #231:
`main.rs`'s bin fixture (`TestSession`; a bin target cannot reach the lib's
`cfg(test)` helpers) and `tmux.rs`'s
`concurrent_sends_to_one_pane_never_interleave`. Their bare call became a call
through the product's global door, a change of spelling only; they reach the
run's default server, as every unscoped test does (their table words say
run-default). `scripts/scratch-env.mjs` counts nothing:
its one tmux call is a creation, by a dev tool, with `TMUX*` stripped on its
own `TMUX_TMPDIR`.

The limit: a verb built at run time, a destroy through a helper whose name is
not a door (a test that destroys through the product's RPC, say), and a
`Command::new(` whose argument is on the next line or names its program by a
variable that does not say tmux (in the tree: `tmux_guard_tests.rs`'s
`real()`) are tokens the row does not have. The count is DEFINED by the grep
lines above; the table is compared with grep whenever it changes.

### The run's default server, and the reaper (board #231)

A call through the global with no held `GlobalSocket` scope creates and kills on
the RUN'S DEFAULT server. The approved routes give every
run its own: `pnpm run test:rust` (`scripts/test-rust.mjs`: a fresh
`TMUX_TMPDIR`, `TMUX`, `TMUX_PANE` and `TMUX_SOCKET` dropped; its row "the test
process cannot see the real tmux: TMUX/TMUX_PANE gone, TMUX_TMPDIR fresh" in `scripts/test-rust.test.ts`), always inside
`node scripts/isolated.mjs` (`/tmp` is the container's own tmpfs, the
environment is built from nothing; its row "the container's /tmp is its own
tmpfs and no host path is mounted at or under it" in `scripts/isolated.test.ts`);
and a cargo test harness started on the host is refused before it runs (#282,
above). The socket pin's table names each destroy by these routes: private,
scoped, run-default.

#282's named exceptions are routes where none of that holds: cargo run from
outside the checkout's ancestor chain (with `--manifest-path`, no config is
found); a host triple other than x86_64 Linux, so the Mac's bare `cargo test` is
not refused (#309); a runner set in the environment; a harness run by hand; and
the person's override. On such a route without the wrapper, a scoped test
refuses at its scope when the run is parallel, `TMUX` is set or `TMUX_TMPDIR`
is not, but the
unscoped tests and the bin's tests have no gate: they create and kill the names
they built (pid- and test-named) on the server that shell resolves. On this host
that is the shared default socket, `/tmp/tmux-<uid>/default`, in a pane or not
(a pane's `TMUX` names the same socket). The person's override through
`pnpm run test:rust` still gets the wrapper's fresh `TMUX_TMPDIR`. Not tested on
the host, and not to be.

The shared default server's one known cost inside a run is the RED-RUN CASCADE:
a test whose trailing teardown a panic skipped (a plain call at the end, not a
`Drop`) leaves its session on the run's default server for the rest of the run,
and a later test that reads server-wide can inherit it, so one red row can turn
others red in the same run. It never leaves the run. Tests need no order, and
no flake from it is recorded (#231's measurement m4).

THE REAPER, `tasks::reap_expired`, lists every task window on the server it
reaches and kills the expired ones. Every lib test that runs it holds
`GlobalSocket::hold` and `PrivateTmux::start` and calls it through ONE helper,
`tasks::tests::reap_on(socket, except)`, which asserts, before anything is
listed, that the socket is a private test server (`is_private_socket`, the
predicate `destroy_private_server` refuses by) and that the global the product
reads (`tmux::get_socket`) IS that server, and fails by name otherwise. Its rows,
in `tasks/reap_on_tests.rs`, call it while the global names another private
server (a socket in a directory that does not exist; neither is live), and with
a path that is not a private test server while the global names that path; each
is red at its assertion, with the tmux seam recording no command before the
refusal. `reaper_pin_tests.rs` counts the
word per file, exactly (`tasks.rs` 2: the definition and the helper;
`bin/tmm.rs` 1, `reap_at_the_door`; the pin's own grep line 1), and its negative
fixture is red on a rise, a fall and a new file, each by path. The count is a
declaration, not proof of what a run did. Of the tests that run the tmm binary,
`tests/config_root_cli.rs` runs `tmm task status`, which DOES call the reaper,
and its child is private by the fixture's own cleared environment and its own
`TMUX_TMPDIR`; `tests/wake_every_cli.rs`'s task cases are `task start --every`,
which the dispatcher sends to the server's `hub_wake_task` method, so they reach
no local task door; `tests/tmm_flags.rs`'s cases are refused before dispatch.
NAMED LIMITS: a future fixture that runs an ordinary `tmm task` verb in a child
without a private `TMUX_TMPDIR` would reap on whatever default server that child
resolves, and the count cannot see it; such a fixture gives its child its own
`TMUX_TMPDIR`, the one line `tests/config_root_cli.rs` has. A test that reaches
the reaper through a product function on the test process's own global is not
seen either (none today).

EXACT TARGETS: tmux widens a bare session name to a prefix match when the exact
session is gone, so on a server a test SHARES with the rest of the run (the
run's default server) a bare target can name another test's session. #231
(ruling 231-3) made nine test-spelled destroys exact through
`tmux::exact_session` (`=<name>:`): the eight on the run's default server
(DshRig's drop in `agent_notifications.rs`, seven in `backends/dsh/dsh_tests.rs`)
and one under a test's own scope (`server/hub_rpc.rs`'s `kill_window` in
`a_restart_before_the_slot_settles_brings_the_agent_back_in_its_own_home`),
which stays exact. A destroy on a test's OWN private server may keep its form,
because nothing else lives there: the three `kill-window` lines in
`server/hub_rpc.rs` (7364, 7524, 7824) still name `<session>:dev` on the test's
own `-S` socket.
The socket pin's named limit says what keeps a new destroy exact (review).

WITHDRAWN: #231's acceptance 2 (`Scratch` private by construction, opening its
own server) and 3 (no destroy in test code without an explicit socket,
anywhere) were withdrawn by ruling 231-1. The ticket was filed against a test's
global create or destroy landing on a server the run did not make; since then
every approved route gives the run its own default server (above) and #282
refuses a host run at the door. By the measurement none of the 60 global
destroys names a server or every session, and what the full move would still
buy is independence between tests after a red one (the cascade above), at the
cost of four verifications and move-only commits in the crate's three largest
files.

## No test runs on this host; live checks run in Docker (board #55)

Owner, 2026-11-06 15:07: no test may change this machine's configuration, and
live tests do not run here. Unit suites run inside `scripts/isolated.mjs`;
`pnpm run check` and `pnpm run check:android` (compile only) may run bare;
`pnpm run check:mac` may too, because it runs its check inside the runner.
A check with a real agent CLI runs only through `pnpm run test:live:docker`
(development.md § Live checks with real agent CLIs run only in Docker; a codex
config that names a model catalogue is run with it, staged, or refused by name
before docker, #166), and
`scripts/scratch-env.mjs` refuses to run anywhere else. Tickets whose live
evidence waits on the rig say "live check pending #55".

`pnpm test` and `pnpm run test:rust` refuse outside the isolated runner
(board #137, `scripts/isolation-guard.mjs`): they exit 96 having started
nothing and print `node scripts/isolated.mjs -- <the same command>`. The
person-only override and what is not guarded are in development.md § the
same rule. Tests: `scripts/isolation-guard.test.ts`, which spawns each entry
with the runner's marker removed (inside the runner, never on the host).

**A direct run of a test file of the class refuses too** (board #282, ruling 282-1): every test process loads
`scripts/test-preload.mjs` first (the suite's `--import`), and its first act is the same guard, then #253's git drop.
Every test file under `scripts/`, every test file #253's ROAD reader matches (a road to a process or to a scripts
module) and every test harness (a non-test module under `src/lib/test/` that reaches vite or jsdom by a static import,
a re-export or a dynamic `import()` of a string literal, as the TypeScript parser reads it: `mount.ts`, `ssr.ts`, which
is reached only by a type import and two dynamic ones) has that import as its FIRST statement (`scripts/test-class.mjs`,
one predicate, generated; pinned by `scripts/host-guard.test.ts`). So a direct `node --test <file>` or a plain
`node <file>` of one, or of a test that imports a harness, is refused on the host before any body, naming what was
typed (`node --test <file>` when node's test runner made the process, `node <file>` otherwise): the file's own process
exits 96, and under `node --test` the outer runner ends with 1 (measured inside the runner by a child with only the
runner's variable dropped: node's own `test:fail` event for that file carries the 96). **A src test file outside the
class is STILL FORBIDDEN on the host: one that reaches a harness is refused through it; one that reaches none (276
today) is merely not refused.** Named limits: those 276 (of 399 outside the class, by a generated count of their static
relative imports; one, `hub.test.ts`, writes a temporary directory through a dynamic import); a test file that imports
vite or jsdom itself and no harness (21 import one of them themselves); the harness arm reads import forms, so a
`require()` of vite or jsdom is not seen (none exists today), nor a specifier that is not a string literal; a bare
`node --test` on the host prints one refusal per file of the class it discovers and can load, and runs the rest;
branches and worktrees older than the landing; a parse, a predicate or `node -e` (no test runner is involved); the
person's override, on purpose.

**A cargo test harness started on the host refuses too** (board #282, ruling 282-1 (7) to (12)): `.cargo/config.toml`
at the repository root holds one table and one key, the runner for `x86_64-unknown-linux-gnu`,
`scripts/cargo-runner.sh`. Cargo hands that script every executable it RUNS (`cargo test`, `cargo run`, `cargo
bench`). An executable whose PARENT DIRECTORY is named `deps` (where cargo puts test and bench binaries, whatever the
target directory or `--target`) asks the one guard through `isolation-guard.mjs`'s entry and, refused, ends with 96
having started nothing; any other executable (`cargo run`'s app, `dev:server`'s server) is run unchanged. The refusal
names the harness and its arguments as cargo handed them and says to use `node scripts/isolated.mjs -- pnpm run
test:rust` (never a bare `cargo test` inside the runner, which would run the tmux rows in parallel); its override line
says the person sets the variable on the command they typed and echoes no command. Measured on cargo
1.99.1 in the runner with only the runner's variable dropped: `cargo test --offline --locked --manifest-path
src-tauri/Cargo.toml --no-default-features --lib -- harness_layout_tests` printed the refusal and exited 96 through the
runner with no test output; with the variable kept the same row passed. Rows: `scripts/cargo-runner.test.ts` (a
stand-in in each target shape, the config, the two readers of a `.cargo` directory, no example target) and the Rust row
`harness_layout_tests` (the running harness's own directory is named `deps`: red by name if cargo's layout changes).
Where node is not on the PATH of the cargo run, a harness is not started and the run ends with the shell's status: it
fails closed, not by name; the same where the script's own name holds no slash (the guard's module is not found; cargo
hands an absolute path, cited). The class and the guard's path come from the shell's own expansion, so no program on
PATH decides them (validator's measurement, note 67: a PATH without `dirname` and `basename` once let a harness
through). A doubled separator right before the file's name gives an empty word and passes through: cargo hands exactly
one separator after `deps` (measured, validator's note 71, three target shapes on cargo 1.99.1; doubled separators above
it are kept and do not matter), so only a person typing the runner by hand could, as a harness typed by hand is. Named limits: a run from outside the checkout's ancestor chain with `--manifest-path` finds
no config (silent and open; measured, validator's note 11);
a harness binary run directly; an example target's tests (the crate has none, a row holds it) and doc tests; any other
host triple (the Mac, another Linux architecture); a runner set in the environment overrides the file (cited from cargo's configuration documentation, not measured
here); compiling on
the host stays a rule; a worktree older than the landing inherits the main checkout's runner and script (a gain).

## A live check never edits an agent home's config in place (board #54)

A managed codex home's `config.toml` (and `.env`, `auth.json`, `*.config.toml`)
is a symlink into the user's real `~/.codex`: on 2026-11-06 a live check's edit
of one changed the user's provider URL twice in 20 minutes. Change a scratch
CLI's settings with a launch-line override or a copy, `readlink -f` any file in
an agent home before writing it, and run `scratch-env check` before teardown:
it fails on a link out of a scratch home and on a changed real config file
(development.md § A scratch home gets COPIES).

## A rig owns its whole environment, not just HOME (board #425)

Incident, 2026-10-19 03:17: a validator's browser rig started a release
gateway with `HOME=/tmp/val424rig/home` and a private `TMUX_SOCKET`, but the
shell exported `XDG_CONFIG_HOME=/home/cfu/.config`, and the config directory is
`$XDG_CONFIG_HOME/tmux-mobile` first, `$HOME/.config/tmux-mobile` only without
it (`config::dirs_next`). The "isolated" gateway ran on the REAL config: it
consumed and dropped eleven real hook notifications from the real inbox,
rewrote the real notify helper and could have written to the real `state.db`.
(Checked afterwards: the real `state.db` has no `restore_checkpoint*` key and no
row naming the rig's socket; the live build predates the checkpoint code, so
nothing inert was written either. The eleven envelopes were deleted and are not
recoverable; the product half, [agent-notifications.md](../design-docs/features/agent-notifications.md),
now keeps an envelope instead of dropping it when tmux cannot be reached.) The
same rig recipe was used for #420.

The rule, next to #406's: **a rig that starts a gateway, `tmm` or anything that
reads the config sets, to its own directory, every variable that decides where
that thing looks**, and proves it before the first start:
- `HOME`, `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and `XDG_STATE_HOME` (setting only
  `HOME` does nothing while `XDG_CONFIG_HOME` is exported);
- `TMUX_TMPDIR` (created first, see above) and `TMUX_SOCKET` (which a gateway's
  config prefers to `TMUX_TMPDIR`, so an exported path to the real server would be
  followed whatever the directory is);
- every `TMM_*` and `TOKEN` (unset, or set to the rig's own).
- **Assert the resolved config dir before starting.** Print it from the
  binary or compute it the way `config::dirs_next` does, and stop unless it is
  under the rig's directory: `case "$cfg" in "$RIG"/*) ;; *) echo "config dir
  outside the rig: $cfg"; exit 1;; esac`. A rig that cannot show its config dir
  is not isolated.
- A rig started from an agent's shell inherits that shell's variables; start it
  with `env -i` plus an explicit list, not with a few overrides on top of the
  inheritance.
`scripts/test-rust.mjs` is the one helper the repository itself ships for a
test process, so the rule is baked in there once: `TMUX_TMPDIR` and the three
XDG roots are subdirectories of its throwaway dir, and `TMUX`, `TMUX_PANE`,
`TMUX_SOCKET`, every `TMM_*` and `TOKEN` are removed (pinned by
`scripts/test-rust.test.ts`, the poison values never connected to); `HOME` is left
alone because the Rust toolchain lives under it. It is not a network sandbox:
`HOST`, `PORT`, `TLS_*` and `config.toml` still resolve, so a test that starts a
gateway sets its own endpoint. An ad-hoc rig has no wrapper, so the list above is its checklist.

The same ownership rule covers PROCESSES: a test that starts a process tree (a fake
`tmux` the helper probes, a hung child) starts it in a process group of its own
(`process_group(0)`), has the fake write its own pid first, and cleans up and checks
through that group and that pid. It never runs `pkill -f` or `pgrep -f` on a command
line: a pattern is shared by every parallel run and by other agents' tasks on this host,
and a control that breaks the product on purpose would reach the wrong process. Signal
the group while its leader is not yet reaped; signal 0 still finds a zombie, so "gone"
means reaped.

A hand-written docker rig that nests one bind mount under another bind into the worktree makes the inner mount point itself first (`mkdir -p`, as the user), or mounts from outside the worktree: Docker creates a missing mount point as ROOT in the host directory, and `git worktree remove` cannot delete it. Incident (board #199, 2026-12-06): #182's screenshot rig, copied for #196, mounted a run directory at `/b` and `playwright-core` at `/b/node_modules/playwright-core`, and left root-owned `temp/196/run-*/node_modules` in `worktree/builder-196` and `temp/196/brand/node_modules` in `worktree/validator-196-r2`. The project's own commands leave none (measured: `test:browser`, the runner's own tests, `check:mac` with its sets inside the worktree).

## A rig cannot reach the live gateway, by network or by socket (board #440)

Incident, 2026-10-20 14:52:36 to 14:53:37: a validator's #438 rig ran `tmm gateway install` with a rig HOME but no rig config.toml. Its preflight probed the DEFAULT port 9899 (the live gateway) with the rig's token. Five failures tripped the per-IP auth lockout (MAX_AUTH_FAILURES 5, AUTH_LOCKOUT_SECS 60) for 127.0.0.1, which is every agent's tmm on this host, so for a minute every `tmm` call was refused. No hook envelope was lost, because the hook helper only writes the inbox and opens no socket (`the_hook_helper_never_opens_a_network_connection`). The product half is websocket-server.md § Two transports: this host's own tmm now reaches its gateway over a 0600 socket that has no lockout.

The rule, on top of #406 and #425: **a rig that starts a gateway or runs `tmm` cannot reach the live one, by any path.**
- **Its own config.toml.** Under its own `XDG_CONFIG_HOME`, written before the first command: `port`, `host = "127.0.0.1"`, `token` and an ABSOLUTE `tmux_socket`. Env overrides alone are not enough, because `--service` and `install` read the file. A relative `tmux_socket` becomes `tmux -S <name>` in the gateway's cwd: a #439 rig left `tmux -S rig439` running in /tmp/builder439 that way.
- **`env -i`** with only `HOME`, `PATH`, the rig's `XDG_*` and the rig's own values. No inherited `XDG_CONFIG_HOME`, `TMM_SERVER`, `TMM_SOCKET` or `TMM_TOKEN` can point back at the owner's.
- **A network namespace** whenever a step could dial a default port: `install`, `status`, a probe, or a `tmm` with no `--server`. Use `unshare -rn sh -c 'ip link set lo up; …'`. Checked on this host: inside `unshare -rn`, a dial to 127.0.0.1:9899 fails with "Network is unreachable".
- **The netns does not isolate the socket.** A filesystem socket is reached by its path, not over the network. What keeps a rig's tmm off the owner's `<config>/sock/gateway.sock` is the rig's own `XDG_CONFIG_HOME` (its derived socket path is then its own) and `env -i` (no inherited `TMM_SOCKET`). "9899 is unreachable in the netns" is never counted as proof that the rig cannot reach the live gateway.

## A full suite runs where the live gateway does not exist (board #503)

Incident, 2026-11-02: every full gate of the day left 3 loopback `Auth failed … invalid proof` lines on this host's LIVE gateway (bursts at 07:11 to 13:17, read from its journal). A test in our own suites reached the real service, and two such runs within a minute spend 6 of the 5-attempt lockout on 127.0.0.1. Two interim recipes failed on the way, measured by kiro:
- `unshare --map-current-user -n` (and `unshare -rn` for a whole suite): a user namespace cannot show real root, so `/`, `/tmp` and `/local` stat as uid 65534 and `safe_fs::trusted` refuses every state.db; with `--map-current-user`, `ip link set lo up` is also not permitted. The trust check is never relaxed for tests.
- `docker run --network none` with the real HOME mounted: no TCP, but the live socket, config, token, state.db and agent homes are all reachable by path (reviewer, 13:29).

The rule: **on this Linux host, a full `pnpm test` or `pnpm run test:rust` runs through `node scripts/isolated.mjs -- <command>`, started from a LINKED worktree** (orchestrator, 2026-11-02: required on any host that runs a live gateway, after #503 lands too, because only a physical boundary stops the next regression; it is not wired into `pnpm test` itself, which would change every developer's loop). It is Linux-only: it mounts this host's `/usr`, `/lib` and toolchain into a container from an empty image. It is not verified on macOS or any other platform. Elsewhere the protection is only that the tests themselves keep off the default port, which #503 fixes and guards. Before any docker call it refuses:
- the main or launch checkout (its git dir is the repository's own);
- a target that is HOME or holds it, or holds the main checkout;
- a worktree with `.tmm/`;
- an inherited `GIT_DIR`, `GIT_WORK_TREE`, `GIT_COMMON_DIR` or `GIT_INDEX_FILE`.
- a `--ro <dir>` (board #143: `check:mac`'s prepared sets) whose REAL path is inside or contains what the self-check hides, judged by the self-check's own lists: a forbidden path (the home's protected entries, the app's config and socket dirs, the checkout's `.tmm`), an ancestor of the worktree (`/` included), or an entry beside the way down (another project, another worktree, the checkout's own files). The door resolves the path ONCE (`realpathSync`) and only that real path is checked, mounted (read-only, at the real path) and printed, so an alias and its direct spelling get one answer; a path that does not resolve (absent, a dangling link, a loop) refuses. Incident (validator-2, #143 note 20): the first version checked the NAME, docker bound what it resolved to, and an alias to a protected home reached a Unix-socket canary inside it with the self-check passing: read-only does not stop a `connect()`. And `--ro` is NOT a general mount (reviewer, #143 note 27; leader ruling 28): the directory must be a PREPARED SET, carrying the receipt `.teammux-prepared-set` (`{kind, key}`, written by the prepare in the stage before the rename) whose key is the directory's own name; anything else is refused with the prepare command. The self-check's list was written for a runner that mounted nothing of the host, so it does not name this user's live sockets outside the home (`/tmp/tmux-<uid>`, `/run/user/<uid>`); the receipt keeps them out. An accident guard of #137's kind: a receipt forged on purpose is no barrier, as whoever forges it can start docker himself. Stated limit: a same-user process that swaps a path component between the check and docker's bind is not defended against (such a process could start docker itself).

**Every run keeps its own evidence (board #119).** The incident (reviewer's retro on #117, note 51): the only log of a failing `restore_run::l10` run was a file the caller redirected to, the next run's redirect overwrote it, and the cause was never established. So the runner itself records every run that reaches docker:
- a RUN ID, `<UTC second>-<8 hex>` (two runs in one second get two), and its own directory `<worktree>/temp/runs/<run id>/`, made exclusively after every other door and before docker: one that exists or cannot be made refuses the run (no run without its evidence), and none is written into by a later run;
- `output.log`: the container's stdout and stderr TEED, each chunk written to the log first and then to the caller's own stream, so a redirect or a pipe receives exactly what it did before and the exit code is the command's; ONE file in the order the chunks reached the runner (the run as a terminal shows it; which stream a line came from is not kept), plus the runner's own `[isolated]` lines;
- `meta.json`: the run id, the container, the worktree, its HEAD and whether it was dirty, the command's argv AS GIVEN, the `--ro` paths, the NAMES of the variables the container gets (never their values), the load at the start, the start, and at the end `finished: true` with the exit. A run killed in between keeps its partial log and says `finished: false` with no exit. The argv is recorded: never pass a secret as an argument to the runner;
- `temp/runs/latest`: a symlink to the newest run, swapped by a rename, never a file; the runner swaps it only when it is absent or its OWN (a link whose target has the run-id shape): a regular file, a directory, or anyone else's link there refuses the run before docker and is left untouched. Incident (#119, validator's notes 12 and 17): the first version replaced a caller's own log file named `latest`, and then a caller's own pointer `latest -> previous.log`;
- ONE identity for the runs directory: the worktree is resolved to its real path once, and `temp` and `temp/runs` must resolve inside it; one that resolves elsewhere (an alias to a cache disk) refuses before any write, so a worktree whose `temp/` is such an alias cannot use the runner until it is a real directory. Incident (#119, note 12): an aliased `temp` put a run's evidence outside the worktree, which the runner promises is the only thing it writes;
- inside, `ISOLATED_RUN_ID` and `ISOLATED_RUN_DIR` (the same path; the worktree is mounted writable), so a suite may add evidence beside the log, and `CARGO_BUILD_JOBS=2` unless the caller's own `CARGO_BUILD_JOBS` is a job count (1 to 9999; anything else refuses), the host's two-job rule for every cargo inside;
- the container named `iso-<worktree dir>-<run id>` (the worktree part reduced to docker's name characters) and labelled `teammux.run` and `teammux.worktree`, so `docker ps` alone says whose run is whose and which directory holds its log.

A verdict cites its log from `temp/runs/<run id>/`, which the leader's archive copies with `temp/` before a worktree is removed; nothing prunes it.

**A run says when its rows finished and its process did not, and ends at a limit (board #183).** The incident (reviewer's retro on #163, item 4): on 2026-11-27 five isolated containers sat 25 to 55 minutes past their last row with `node --test scripts/heavy-slot.test.ts` still up, because fixture children kept polling and held the test's stdio, and the runner noticed nothing. The runner reads the output it tees:
- **the rows finished**: a test runner's FINAL summary line arms it (node --test's `ℹ duration_ms <n>`, or `# duration_ms <n>` in TAP; libtest's `test result: ok|FAILED.`, one per test binary), and any later non-blank line on either stream disarms it. cargo prints `Running <next>` the moment a binary exits, so a summary still armed after the grace means its own process has not exited. Then the runner prints `[isolated] the rows finished N minutes ago and the process is still up (container <name>)` on its stderr and into `output.log` (never the teed stdout, and it never changes the exit code), again every 5 minutes. A command with no rows (`check:mac`, a build) never arms it. The grace (120 s) and the repeat (5 min) are chosen by hand on 2026-12-03, unmeasured; `meta.json`'s `rows_finished` (the time of the summary still armed at the end, else null) lets any run measure its own summary-to-exit gap;
- **the limit**: `--limit <minutes>` before `--`, whole minutes from 1 to 1440, anything else (a fraction, a sign, an exponent, a 400-digit string that would parse to Infinity) refused before docker with exit 2 (validator, #183 note 9). Default 30: 1.9 times the longest of 1006 finished runs measured on this host on 2026-12-03, a full `test:rust` at 954 s; `pnpm test` peaked at 431 s, `check:mac` at 348 s. The RUNNER fires first, at the limit: `docker kill <container>` (at most 10 s), then the label check (`docker ps -a` re-read for at most 10 s, each docker call capped at 10 s); a docker client that has not exited 15 s after that is killed, and its streams get 5 s more to close. It then finalises ONCE, with exit **124** (`timeout`'s code; the runner's own are 97 and 98) and the LIMIT line written last, after the command's output, saying exactly one of: the container is confirmed gone, LEFT <ids>, or the check could not be made (never "gone" for a daemon that did not answer). `meta.json`: `limit_min` from the start; at the end `ended_by: "limit"`, `exit: 124`, `container_check` (that sentence; `container` stays the container's name), `container_removed` (true only for a check that succeeded and listed nothing) and `client_killed`. The BACKSTOP, for a runner or a client that is gone (ruling 183-2: twice on 2026-12-03 a killed runner left its container running): the container's first process is a bash that runs the whole command under GNU `timeout` from the read-only `/usr`, the same limit plus 60 s, TERM and then KILL 10 s later; when that bash exits the container ends with everything in it and the daemon removes it (`--rm`). bash stays the first process because it reaps the orphans a run leaves, which `timeout` would not; `timeout` runs in the foreground, so a run that ends by itself keeps its exit code, signal death (128+n, as before), stdout and stderr. The runner reports the backstop as `ended_by: "deadline"`, exit 124, only by its OWN clock (the command closed at or after the limit plus the margin, with 124 or 137), never from the command's output: a command that prints `timeout`'s words and exits 3 exits 3 (reviewer, #183 note 12). The margin, the three bounds and the grace and repeat above are chosen by hand on 2026-12-03, unmeasured. A longer loop of controls passes its own `--limit`. heavy-slot's slot is released because the runner process exits. Pinned by the #183 rows in `scripts/isolated.test.ts`, which inject the clock, the grace and the limit, so no row waits real minutes.

**The codex model list is checked through the production library (board #76).** `src-tauri/tests/codex_models_path.rs` (`the_codex_model_list_reaches_answer_through_the_real_helper`) is an ordinary integration row that every `pnpm run test:rust` runs (about 1 s). It runs config.toml, the baseline login shell, the real `tmm readiness-probe` helper, `codex debug models`, the frame parse, the cache and `projects::models::answer`, end to end. `cargo test --lib` cannot see this path: in the lib's own tests `listed_by_codex` is the `cfg(test)` stand-in and the helper's PATH is a fixture dir, so the helper never runs. In November a separate probe linked a STALE library, because `cargo test --lib` had rebuilt only its own test binary (#70 note 24). So the row asserts first, by name, that the linked library's commit (`build_info::COMMIT`) is the checkout's HEAD, read from git at RUN time, never from `SOURCE_COMMIT` (the input the stamp itself comes from); an unreadable HEAD fails by name. The helper is found beside the caller's executable, so the row stages a copy of itself and of the real `tmm` (`CARGO_BIN_EXE_tmm`) in a private directory, beside a fake `codex` that records the size of what it served, and runs that copy. The copy starts a private tmux, and every call names its socket with `-S <the path it created>`, the kill included, with a guard on every exit path; a server not confirmed gone, or a stage not removed, fails the row. It refuses to start outside the isolated runner, before either the parent's or the copy's branch. It prints one line per case: 1100 ids give 1024 suggestions, `complete=false`, `list_reason=overflow`; overlong and control-character ids are discarded and the warning stays; a catalogue over the 300 KiB frame cap, witnessed as served, fails whole (`cli_failed`); a typed id outside the list is still accepted. Run it alone with `node scripts/isolated.mjs -- pnpm run test:rust -- --test codex_models_path -- --nocapture` after a change to the codex model path or the readiness helper.

The container has:
- `--network none`;
- the host's system dirs and toolchain mounted READ-ONLY, so real root ownership is what the trust check sees;
- only the worktree, its own git dir and a private `/tmp` writable;
- HOME, XDG_*, CARGO_HOME and TMPDIR inside that `/tmp`, and an empty environment, so no `TMM_*`, `TOKEN` or `TMUX*` crosses.
- node, resolved from the RUNNING node (`realpathSync(process.execPath)`, `nodeRuntime`), never a guessed path, and it is the node everything inside runs: the tripwire, and `pnpm`'s scripts and `env node` through PATH. Under `/usr`, `/lib`, `/lib64`, `/bin` or `/sbin` it is already visible at its own path. When it is also the node the container's PATH (`/usr/local/bin`, `/usr/bin`, `/bin`) picks, nothing is added; when it is not (reviewer, #9 round 2: `/usr/local/node-v26/bin/node` is visible but off PATH, or PATH finds another node first), it is linked first on PATH, with no mount. A `/usr/bin/node` that is a symlink OUT of `/usr` resolves to its real file, which is then mounted like any other; before #9 that link was broken inside. The tripwire quotes the node path, so an install path with a space is one shell word. Elsewhere an ALLOWLIST is mounted read-only under the neutral `/opt/node`: the node binary itself. Never the install prefix: a prefix inside `~/.ssh`, `~/.aws`, the config dir, `.tmm` or `~/.local/share` would expose that dir (validator-2, #9 round 1), and a denylist misses the next sensitive dir. Never the real path either: under HOME that is `~/.local`, which the self-check refuses to see (validator, #8). PATH gains a private `/tmp/node-bin` holding the links. A node path holding `:` or `,` (docker's `-v` cannot carry it) or a node that is not a regular file refuses before any docker call, naming the path and the fix.
- pnpm (board #33; npm and npx are no longer linked), the one the host's PATH finds, by its real path. Under a system dir it is linked at its own path. Elsewhere exactly its binary and the `dist/` beside it are mounted read-only under `/opt/pnpm`, never the directory holding them: here that is `~/.local/share/pnpm-app/{pnpm,dist}`, measured with pnpm 12.16.1, a native binary. It is linked in `/tmp/node-bin`. The same `:`/`,` and regular-file refusals apply. With no pnpm on the host, nothing is linked.

**The runner could not start on this host while its node lived outside `/usr`** (board #9, found by validator on #8, 2026-11-05). The tripwire ran a hardcoded `/usr/bin/node`, and this host's node is `~/.local/share/node/bin/node`, outside every mount: the runner refused in under 3 s ("/usr/bin/node: No such file or directory", "the default-port tripwire could not start", exit 97). The full runs cited on #2 to #7 were run without it. (The image's creation time, 07:36 that day, shows only that it was created then, not that no earlier run happened; reviewer on #8.) The tripwire, the inside-only behaviour rows of `scripts/isolated.test.ts` and the command's own `npm`/`node` now all use the resolved node. Measured after the fix: `node scripts/isolated.mjs -- npm run test:rust -- backends::omp::tests` passed the self-check and ran 3 tests inside (exit 0), and `node scripts/isolated.mjs -- node --test scripts/isolated.test.ts` ran all 30 rows, the 4 tripwire rows included (re-measured in review round 2; npm ran inside with only its own package mounted). Pinned by the #9 rows in `scripts/isolated.test.ts` (the node PATH already picks changes nothing; a visible node PATH would not pick is linked first on PATH with no mount; the tripwire quotes its node; a node inside `.local/share`, `.ssh`, `.aws`, `.config/teammux` or `.tmm/agents/<x>` mounts only its binary and npm's package, never the dir holding a SECRET sibling; a node without npm mounts the binary alone; each refusal names the path and the fix; node comes from the running process and is checked before any docker call).

A self-check runs first and refuses to start the command (exit 97), in this order:
1. the real HOME's contents, the real config dir or its gateway socket are visible, or the main checkout's `.tmm/` (agents, uploads, teams) is;
2. a forbidden variable is set;
3. an ancestor of the worktree shows anything but the way down (plus `.git` in the main checkout), such as another agent's worktree, or cannot be listed. The walk is a quoted `"$dir"/*` with `nullglob dotglob`, so a name with a space or a lone `*` is read as one name. This proves only that the mount list exposes nothing else along the path. It says nothing about what the explicit mounts themselves hold: that is the mount list's job, and its test's. Only a worktree NESTED under its main checkout runs (`worktree/<agent>-<task>`, this repository's layout). A sibling-layout worktree beside the checkout is refused, fail-closed, because the read-only `<checkout>/.git` mount then shows up beside the way down (validator's P2 on d16b9ca0);
4. a step of the private HOME's setup fails;
5. only then, 127.0.0.1:9899 or an outside address answers.

It tests the socket only with `[ -e ]` and never opens it. Every refusal that a test triggers on the host comes before the TCP probes, so no test probes the real 9899.

**An incomplete pnpm install refuses the run** (board #514). Before any docker call, after the target checks, a worktree with a `package.json` must have a finished install. If it doesn't, the runner exits 97 with a fixed reason that names the worktree and the fix: run `pnpm install --frozen-lockfile` alone there, wait for it to exit, then retry. It refuses when:
- a pnpm `install`, `i` or `add` process is running with the worktree as its cwd, read from `/proc`. pnpm 12.16.1 is a native binary and its argv is plain words (measured: `pnpm install --frozen-lockfile`), so the scan matches a `pnpm` word, bare or a path ending in `/pnpm`, followed by the verb. pnpm writes the marker BEFORE it runs the root scripts (`install`, `postinstall`, …; measured with a root `postinstall` held by a sentinel), so a marker alone does not show that pnpm has exited. A shell string such as `sh -c "pnpm install"` is one element and does not match, and the raw cmdline is never printed;
- `node_modules/.modules.yaml` is missing or is not a regular file. It is not proof that pnpm exited successfully;
- that file is older than `pnpm-lock.yaml` and `node_modules/.pnpm/lock.yaml`, pnpm's record of what it installed, differs from the lock's project document. This is a conservative staleness test, not proof that the contents match. The content check exists because `pnpm install --frozen-lockfile` on a lock rewritten with the same content (by `pnpm install --lockfile-only`) answers "Lockfile is up to date" and leaves `.modules.yaml` as it was; without the check, the refusal's own fix never cleared it (measured, pnpm 12.16.1, #33);
- `pnpm-lock.yaml` cannot be stat'ed for any reason other than being absent. An absent lock only skips the staleness test.

Until board #33 (2026-11-05) this rule read npm's marker (`node_modules/.package-lock.json`) and npm 10's two argv shapes (`node …/npm-cli.js ci`, then the one-element title `npm ci`, measured with npm 10.9.9 on 2026-11-04).

This is a start-time preflight, not mutual exclusion for the whole run. An install that starts after the scan, or a process this user cannot read in `/proc`, is not seen. So the rule stands: run `pnpm install --frozen-lockfile` alone, and start the run only after it has exited.

The incident: a test run that started while `npm ci` was still writing gave a partial red run (validator, #511: 2978 tests, 20 fails, `Cannot find package …/jsdom`). The trigger was an install and a run issued as parallel tool calls. The rule is one check for every command. `test:rust` itself loads only node built-ins, so this is a workspace policy with a named fix, not a guess at which command needs `node_modules`.

**The tripwire.** After the self-check, the container holds 127.0.0.1:9899, where a live gateway listens on a real host, with a listener that reads NO peer bytes. On each accept it counts the connection, stamps the time, writes its record and destroys the socket, synchronously and first. So a connection that sends nothing, sends half a request, or arrives at the very end is still counted, and nothing a test sends (a token, a cookie, a signed path) can reach the output. When the command ends, the shell asks the listener to stop, and it drains what is pending and writes a final record marked `ok`.
- Any counted connection fails the run with exit 98, printing only the count and the times.
- A listener that could not start, died, did not stop or ended non-zero, and a record that cannot be read or has no final marker, all fail closed with 97.
- So the next test that dials the default port fails its own gate instead of showing up in the owner's journal.

Measured on 2026-11-02: before the fix, `--test config_root_cli --test config_root_service` tripped with 3 connections. That is the old probe of `gateway status` on a fresh config, which logged in with an empty token, now refused in `gateway::probe`. After the fix, 0. `scripts/isolated.test.ts` pins the mounts, the environment, every refusal and the tripwire's place, using sentinel repositories only. Its tripwire behaviour rows run only inside the runner (`ISOLATED_RUNNER=1`), on a test port:
- a connection held with no data, half a head, and a connection at the very end;
- credential and cookie sentinels that never appear in the output;
- a killed listener;
- an unwritable record. The production journal is only ever READ to check that a run left nothing.

## One run per target directory (board #35)

`pnpm run test:rust` and `pnpm run check:android` take ONE exclusive lock on the directory cargo will write to, `<target>/.tmm-run.lock`, for the whole run, test binaries included. That directory is resolved once, by `cargoTargetDir`, for both: a `--target-dir` in cargo's own args wins (relative to the repo root); otherwise cargo itself names it (`cargo metadata --no-deps --offline`'s `target_directory`, which applies `CARGO_TARGET_DIR`, `CARGO_BUILD_TARGET_DIR`, `build.target-dir` in any `.cargo/config.toml`, and the default). It is canonicalized, so two spellings of one directory share one lock, and cargo is then handed exactly that `--target-dir`, so no config can send it elsewhere (round 2, reviewer P1-R1: `test:rust --target-dir /shared` locked `src-tauri/target` while `check:android` with `CARGO_TARGET_DIR=/shared` locked `/shared`; validator-2 found `CARGO_BUILD_TARGET_DIR` and `build.target-dir` too). Measured: `test:rust --target-dir <a symlink to src-tauri/target>` and `check:android` with `CARGO_TARGET_DIR=<its real path>` refused each other. The second one refuses at once with exit 75, naming the holder (pid, which runner, its command, since when) and the way out: wait for it, or run in another worktree, which has its own target directory. Incident (retro on #25, 2026-11-05): a `check:android` beside an isolated Rust run left 5 tests failing with `current_exe` ENOENT, each passing alone (validator-2). cargo's own build-directory lock covers its BUILDS only; the damage lands while `cargo test` RUNS the binaries, after that lock is released, so this lock covers the whole command.

It is `scripts/target-lock.mjs` (`lockedCommand`): the host's own perl takes a `flock` on the file and runs the command as its child (Node has no flock, and macOS has no `flock` command). The kernel drops the lock when perl exits by any path, kill -9 included, so there is no stale file to clean. The fd is close-on-exec, so a daemon a test leaves behind never holds the directory. The price of that: a kill -9 of the runner's perl ALONE frees the directory while cargo and its tests keep running (validator-2, measured on Linux), so a second run can then start beside them. The guard covers the normal paths, a test that crashes, Ctrl-C and a killed process group (`tmm task stop`'s killpg), which stop perl, cargo and the tests together; it is not a guarantee against a targeted kill of perl. Inside `scripts/isolated.mjs` the lock is on the same bind-mounted file, so it holds across the container boundary; the pid it names is then the container's (measured: `pid 71 (test:rust, child 72)`, and the host's `check:android` refused in 0.15 s). Pinned by `scripts/target-lock.test.ts` (the resolver on a scratch crate for every source and a symlinked spelling; `--target-dir X` and `CARGO_TARGET_DIR=X` take one lock, different dirs two; a held lock refuses within 3 s, names the holder, runs nothing; after a kill -9 the same command runs; the exit status passes through) and the #35 rows in `scripts/test-rust.test.ts` and `scripts/preflight.test.ts` (both runners' cargo goes through the lock; a held lock refuses `check:android` before cargo runs).

**It does not stop a `git commit` in the worktree during a run.** build.rs watches `.git/HEAD`, so a commit mid-run rebuilds and replaces the running test binary (six fake failures on #25: five `Os NotFound` and `build_info`'s head test). Verify a frozen review version: commit before the run, or after it ends.

**A standalone probe links the lib it was built against, not the one `--lib` tests just rebuilt.** `cargo test --lib` rebuilds the TEST harness; the crate's ordinary lib `.rlib`, which a hand-written `rustc --extern <crate>=…` probe links, stays at whatever source last built it. Incident (#81 note 15, 2026-11-08): the validator's production-seam probe reproduced round 0's defect against round 1's tree until `cargo build --no-default-features --lib` rebuilt the rlib; one wasted round. A probe command therefore begins with that build step, in the same isolated invocation.

**A copied Android target names the worktree it was built in.** A `check:android` whose target directory was COPIED from another worktree (to save a cold compile) fails in tauri's build script, not in rustc: "failed to read plugin permissions: failed to read file '<the OTHER worktree>/src-tauri/target/aarch64-linux-android/debug/build/tauri-…/out/permissions/…': No such file or directory". The build output records absolute paths, so a copy is only valid in the tree that made it. Incident (#156 note 12, 2026-11-17): validator's frozen round-1 worktree reused the previous worktree's Android output; one failed gate and a clean recompile (2m37s at two jobs). The repair is a fresh target for this worktree. It is not a Rust diagnostic and is never excused as one; exposing the old checkout to the runner so the path resolves is not a repair either.

## Host capacity: two heavy runs, one node suite (owner, 2026-11-17)

This host is shared with other projects' jobs (renders, encoders). On
2026-11-16 13:16 its 1-minute load reached 590 on 16 cores when three of
our full suites overlapped them, and tests hit 60 s timeouts that had
nothing to do with the code. Since then, and by the owner's word from
2026-11-17:

- At most TWO heavy runs of the team at a time (a full suite, a repeat
  loop, a rig build), and at most ONE of them a full `pnpm test`, always
  `pnpm test -- --test-concurrency=4`. The Rust suite is sequential by
  design and may run beside one other run. A targeted run of a few files is
  not a heavy run.
- Every heavy run starts through `scripts/heavy-slot` (below); `scripts/heavy-slot
  --status` shows the slots, the load, and any isolated-runner container that
  holds no slot.
- A TIMED suite waits while the 1-minute load is above 24, for at most 15
  minutes; then it runs anyway and its evidence states the load. A BUILD
  with no assertions (a gateway image, `cargo build`, `check:android`,
  `check:mac`, which passes `--jobs 2` itself) does not wait; it runs with at
  most two jobs.
- A red from a run that overlapped another, or that ran above that load, is
  re-run ALONE before it is read as a finding. A red whose cause is
  deterministic and already diagnosed (the TLS fixture row below) needs no
  re-run.

### The lock keeps the rule (board #163)

Announcing a slot in the room did not keep it: on 2026-11-17 it was broken
five times between 14:40 and 17:23 (two agents preflight in the same second
and both start; an auto-named container nobody could attribute; a long
command during which messages are not read). From 17:25 the team ran every
heavy run through a local wrapper of flocks, and the rule held for the
remaining four and a half hours and nine merges (the leader's liveness
checks). That wrapper is now `scripts/heavy-slot`, tested by
`scripts/heavy-slot.test.ts`:

```bash
scripts/heavy-slot [--node] [--build] [--alone] [--name LABEL] -- <command…>
scripts/heavy-slot --status
```

`--node` for a full `pnpm test`, `--build` for a build with no assertions (no
load wait), `--alone` for a run that must have the host to itself (a timing
probe, a browser matrix).

Two conventions its test taught (#163's retro, reviewer note 39): a scheduling
test needs a PAUSE seam (`scripts/heavy-slot.test.ts` gates the real `flock`
and `sleep` through a fake tool on PATH and a marker file, so a caller can be
held between its check and its lock); and every row that starts fixture
processes ends with `finally { release the sentinel; await the children }`,
because a child still polling keeps the test process's stdio open and `node
--test` never exits (five runner containers sat 25–55 minutes past their rows
on 2026-11-27 before anyone looked). The locks are flocks in `.git/heavy-slot/` of the
repository (`git rev-parse --git-common-dir`), so every worktree shares them
whatever its environment; the command inherits them, so a killed wrapper's
command keeps its slot until it ends, and its exit code is the wrapper's.

The order, each line a test row:
- At most two slot holders; a third run waits. A node suite takes the node
  lock before anything else, an `--alone --node` caller too: an alone caller
  that held the alone lock while it waited for a node suite which the alone
  lock itself barred was a deadlock (validator-2, #163 note 10).
- An `--alone` caller then takes the alone lock, so two of them run one after
  the other. While it WAITS it holds no slot, and it takes both in one
  decision the first moment both are free. Every slot decision is made under
  `queue.lock`; a `queue.lock` that cannot be taken stops the wrapper (exit
  97) before anything runs.
- While it waits and exactly ONE slot is free, one ordinary start may use it;
  with both free the alone caller takes them; every later ordinary start
  waits until the alone window has run. The ordinary re-checks after its
  flock: if the other slot is free by then (a holder left in between, which
  needs no `queue.lock`), it gives its slot back and waits. An alone caller
  registers (takes the alone lock and resets its count) in ONE step under
  `queue.lock`, so it appears only between two decisions: an ordinary already
  deciding when it arrives is a run already going, not its overtake. So an alone window waits at most for
  the runs already going plus one, and a free slot is not left idle. Two
  faults of the first wrapper are why: its alone caller took slot 1 and
  waited for slot 2 in order while every ordinary start parked, so the second
  slot sat free at load 2 with three runs queued; and a verifier's alone
  window had no place ahead of builders' runs that started after it.
- A timed run waits while the 1-minute load is above 24, at most 15 minutes,
  after its slot is taken; a `--build` does not.
- Ordinary callers are NOT first-come among themselves: each polls, and the
  one whose poll comes first after a slot frees takes it (reviewer P2-a on
  #163). Only the alone window has a place in the order.
- A run on any lock directory but the repository's (`HEAVY_SLOT_DIR`) shares
  no slot with the team, so its start line and `--status` name that directory.

`--status` lists a container named `iso-…` (the isolated runner's, whose
suffix is the run id, #119) as "without a slot" when no slot holder's process
is an ancestor of its `docker run` client: a run someone started outside the
wrapper. "Covered" is read from what the kernel holds: the client or one of its
ancestors has a slot lock file open WITH the flock record on it
(`/proc/<pid>/fdinfo/<fd>` `lock:` line; a file merely open holds nothing), so
a command whose wrapper was killed still counts (it inherited the lock). A
container with no readable client process is listed as "attribution
unavailable", never as without a slot.

## The known failures on this host (board #12)

Every verification on 2026-11-05 rebuilt a clean-main baseline from scratch, about 6 minutes per Rust run, to tell this host's failures from a regression (#2, #3, #6, #7, both validators). This is that baseline, versioned. Compare a branch's isolated run with it instead.

**Measured** on `49882cd0` (main after #11), 2026-11-05 08:34–08:42 UTC, with the default isolated command: `node scripts/isolated.mjs -- npm run test:rust` from a frozen linked worktree (no extra args: `--no-fail-fast` is the default since #11, so every target runs). Result: all 25 targets ran (self-check passed, tripwire silent, exit 101, about 8 minutes). The lib had 1273 passed and 34 failed, `tests/merge_cli.rs` 2 passed and 3 failed, every other target passed: the 36 fixed rows below plus the flaky `projects::scratch` row, which failed this time. Isolated `npm test` on the same commit: 3723 of 3723 passed, so the frontend has no entry.

**It is not a pass list** (reviewer, #7, 07:33). A listed name that fails for a DIFFERENT reason is a failure: compare the failure message with the one below, not only the name. Nine `merge::tests` rows print only an assertion, never the git refusal (for example `no_hook_runs`: `left: Refused`, `right: Landed`). Their git cause was proven only by a throwaway probe that printed the refusal reason (#12), so a name and message match on those rows does NOT prove the git cause: a different refusal would print the same assertion. Rows marked so are re-proven with the probe whenever their message is the only evidence.

The record above was measured with npm, before board #33. Re-measure with `node scripts/isolated.mjs -- pnpm run test:rust` after a `pnpm install --frozen-lockfile`. The Rust suite loads no `node_modules`, so the switch changes nothing in this record; board #33 measured it again with pnpm on `3c7d1f7e` (2026-11-05, about 7 minutes, exit 101): the lib had 1358 passed and 34 failed, `tests/merge_cli.rs` 3 failed, and the 37 failures are the 36 fixed rows plus the flaky `projects::scratch` row, as in the npm run.

Board #58 measured it again, isolated with pnpm on its fix tip on `e29837fa` (2026-11-07, about 8 minutes, exit 101). The lib had 1445 passed and 32 failed, and `tests/merge_cli.rs` 3 failed. All 35 failures are rows of this record. `tasks::tests::stop_closes_the_window_with_its_tail_unless_kept` passed and its row is gone, because its cause was found and fixed: tmux 3.2a pads the dead-pane annotation `Pane is dead (signal 2, …)` with spaces to the pane's width, and `strip_dead_marker` required the line to END with `)`, so the marker stayed and the blank rows above it filled the 20-line tail. Three rows passed in that run without being fixed: the two marked flaky (`projects::scratch`, the dsh steer reader) and `server::local_socket`'s, which is marked not flaky; it stays listed until a run shows otherwise.

Board #89 measured it again, isolated with pnpm on its tip (2026-11-09, about 8 minutes, exit 101, git 2.34.1): the lib had 1540 passed and 4 failed, and `tests/merge_cli.rs` passed 5/5. Every `merge::tests` row and the three `tests/merge_cli.rs` rows left the record, for one reason: `tmm merge` no longer needs git 2.38. On a git without `merge-tree --write-tree` a rebased branch squashes to its own tree, and any other branch merges three-way in a temporary index; `patch-id --verbatim` (git 2.39+) became an optional label (tmm-cli.md § tmm merge). So the "nine rows that print only an assertion" caveat above no longer applies to any row. The four failures left are this record's `gateway::probe`, `projects::scratch` (flaky), `server::hub_rpc` mode-toggle and `tasks` reaping rows.

After that, board #92 removed `tasks::tests::expired_finished_tasks_are_reaped_and_nothing_else_is` (one of #89's four): its cause was not the environment but the code. tmux 3.2a (this host and the isolated runner) leaves `#{pane_dead_time}` empty, so the reaper never expired a task; it now stamps a dead pane itself (tmm-cli.md § Retention is bounded), and the test passes on 3.2a and keeps its 3.6a path.

Then board #114 removed `projects::scratch::tests::the_shell_can_exit_without_ending_the_session_and_a_dead_pane_is_repaired` (listed as flaky, "timing of a dead pane"): its cause was tmux 3.2a, not timing. This host's tmux 3.2a server lost the exited shell's SIGCHLD in 6 to 7 of 10 exits (the shell stayed a zombie of the server), and `pane-died` fires only at the reap, so the hook never respawned it; 3.5a lost none. The scratch pane now runs a loop that starts the shell again (projects.md § It is HIDDEN, and its shell can exit), and its replacement tests pass on 3.2a in the isolated runner and on 3.5a in Docker.

Board #115 removed `server::hub_rpc::tests::the_mode_toggle_and_the_interrupt_go_through_the_send_door` (listed as "capture timing, not diagnosed"): it was the comparison. The fixture prints one row per byte it reads, and `capture-pane -J` keeps a row's trailing spaces, which tmux 3.2a returns padded (`key:023` + 13 spaces, measured in the isolated runner with the fixture alone; without `-J` the row is bare). The test now compares each row without its trailing spaces. It cannot hide a key: a space or an Enter prints a row of its own, and with one extra Enter or one extra space typed after the toggle the test fails (`["key:023", "key:\\r"]`, `["key:023", "key:"]`).

Board #135 removed `server::local_socket::tests::a_dead_socket_is_reclaimed_a_live_one_or_a_foreign_node_never_is` (listed with "cause not diagnosed", `left == right` on the socket's `(dev, ino)`): it was the assertion. The test proved "the dead socket was replaced" by `assert_ne!` on `(dev, ino)`, and a filesystem may give the new node the dead one's inode number: on ext4 it did in 50 of 50 runs (`dead (66306, 144535326) -> new (66306, 144535326)`, measured in the isolated runner with `LOCAL_SOCKET_TEST_ROOT` pointing the test at an ext4 directory; since #308 the variable is gone and `TMPDIR` set to a short ext4 directory does the same, because the rows take their directory from `config::test_scratch`), while the runner's tmpfs `/tmp` never reuses one, which is why it passed in some runs and failed in others. The test now proves the replacement by what cannot coincide: the dead socket refuses a connect, and after `open()` the node there answers one and is the node the claim recorded. 50 of 50 pass on ext4, every one with the inode reused; the old assertion fails there at once.

**Re-measure** when a host fact changes (git, openssl, tmux, node, the kernel), or when a commit touches a listed test or the code it exercises, and replace the whole record with the new run.

| test | target | cause (as observed) and the message it prints | flaky |
|---|---|---|---|
| `gateway::probe::tests::a_tls_gateway_is_ours_only_for_the_configured_valid_leaf_naming_the_address` | lib | host openssl cannot make the TLS fixture, message `openssl could not make the fixture (req: Use -help for summary.)` | no |
| `server::hub_rpc::tests::a_line_steered_into_a_busy_kiro_is_reported_once_and_never_retyped_after_a_restart` | lib | EXPLAINED, the row's own, fixed (board #261, rulings 261-7 (4), 261-10): failed twice in validator's broad runs on `e87722ec` and `8972f7ef` (run `20261211T055853Z-d58857b4`, and validator's broad run on `8972f7ef`, load 40-52), `waited 5s for: the agent sender is told`. MEASURED on main `6d4ac943`: with the sender's pane left at its shell, the same failure, and at 5 s the lead window holds the notice as a held row with the warn `held (the agent is not running: its CLI exited to the shell; …)`, `pane_current_command` `zsh`: the notice (typed by `Taken::announce`'s own thread through `deliver`) meets #77's exited guard, which holds a line for a pane still at its shell, and nothing in the row flushes it. INFERRED for the two reds, from their screens (the line `stty -echo; exec cat` drawn twice: the shell took the typed line before its prompt): a shell slow to start under load, still the foreground when the notice came. A first probe (`sleep 8;` before `exec cat`) did not test this: it left `sleep` in the foreground, not the shell. The row now waits until the sender's pane runs `cat` before the restart | no |
| `backends::dsh::tests::the_steer_reader_frames_bytes_and_hands_off_only_a_clean_state` | lib | node itself aborted (V8 `Lazy deopt`) while another isolated full run shared the host; not a code failure | **yes**: failed once in an overlapping run (validator-2, #7, 08:32), passed alone isolated (08:37) and 3 times for builder-3. Only that abort message counts as this flake; any other message is a failure |
| `src/lib/core/connection.diag.test.ts` ('the late answer joined its record') | frontend (`pnpm test`) | FIXED (board #266, notes 65-68): failed three times in full frontend runs on tickets that touched no file under `src` (#283's `a390574b`; #281's `3f70d99a` and `1e0b85a2` at load about 25), each green on the rerun. A MECHANISM SHOWN BY A CONTROL, not the observed cause of those reds: the row waited 20 event-loop turns, not for the asynchronous receive and decrypt, and with the decrypt held (validator-2's control, #281 note 130) the record is still empty after 20 turns and holds the late answer once the receive ends. The row now waits on that fact with a 5 s deadline and fails by name; a second row holds the decrypt 100 ms (red with the old wait, green now) | no longer listed as flaky after the fix; a red of it again is a failure |
| `scripts/long-echo.test.ts` ('(5) the real child on every road') | frontend (`pnpm test`) | EXPLAINED and MEASURED, fixed (board #285, ruling 285-35): failed once in a full frontend run on #292's `bb4ac3b5` (run `20261213T170905Z-40a75745`), passed alone twice and on the rerun. The row asserted `a prompt of the line first seen 0 s since the post's answer` and the run printed `1 s`: the figure is two reads of bash's `SECONDS` inside run_cell's real child, a new shell whose clock the row's stand-in `sleep` does not reach, so under load the reads straddle a second. MEASURED by validator's control (#285 note 635): the child's clock forced across one second prints `1 s` and fails the old assertion, all four cells finished and the child PASS. The row now asserts that figure by its form (digits, then its unit as its own token); it is the only figure in the row's expected lines the row does not own | no longer listed as flaky after the fix; a red of it again is a failure |

**`local_socket` was listed here as unisolated-only, and that was wrong** (board #48, folding in builder's 08:50 finding on #39). `server::local_socket::tests::a_dead_socket_is_reclaimed_a_live_one_or_a_foreign_node_never_is` passed isolated on #8 (validator), but on 2026-11-06 it fails isolated on clean main `4332176f`: alone, `pnpm run test:rust -- --lib local_socket` in a detached worktree gave 12 passed, 1 failed (builder-2, 07:50), and in each of three isolated full runs that day, with `a dead socket of ours is replaced`, `left: (66306, 49753)`, `right: (66306, 49753)`. Its row was in the known-failures table until board #135 (2026-11-16) diagnosed the cause recorded above (the filesystem hands the freed inode straight back; the test now proves replacement by behaviour) and removed it.

**The 21 frontend failures seen on 2026-11-05 were the install, not the host.** Every unisolated `npm test` that showed them ran on a `node_modules` installed by `pnpm` (this host's interactive zsh aliases `npm` to `pnpm`, which ignores `package-lock.json`), and that tree held Vite 6.4.5 where the lock pins 6.4.2 (builder-3 and builder-4, #14/#13). Measured on `49882cd0`: an UNISOLATED `npm test` on a `bash -c 'npm ci'` install (real npm, Vite 6.4.2) gave 0 failures, the same as isolated. So install with real npm (`command npm ci` or `bash -c 'npm ci'`) before comparing a frontend run with this record, and say so when citing a run from a `pnpm` tree.

## The reboot restore has one live acceptance, and it gates the default (board #422 round 4)

`scripts/restore-acceptance.sh <tmm>` runs a real gateway (`tmm gateway
start`) and a real private tmux server on a rig of its own, with fake
`claude` and `kiro-cli` on PATH that log their argv and every typed line and
fire their own hooks through the helper the app wrote. The rig covers the
claude and kiro fakes only; the real generated dsh shell's restore chain
(readiness naming its launch, through the production launch door) is
covered by the Rust fixtures `a_dsh_hold_is_released_only_by_readiness_naming_its_launch`
and `a_real_dsh_shell_from_the_restart_door_names_its_launch_in_readiness_and_hooks`
(the real generated shell), which the validator runs on the final
tree (orchestrator ruling, 2026-10-19 22:42). It proves the
baseline capture (a checkpoint naming both agents' conversation ids), the
four negatives (old tmux still running; unchanged boot; `restore_on_start =
false`; no checkpoint: nothing restored), the positive on the DEFAULT config
(both sessions back, each agent with its exact id and launch uuid, claude
released by its SessionStart, the fake kiro HELD with its backlog untyped
until the rig types into its pane as a person, then released and the
backlog delivered, one restore line per room), the person's door through
the real CLI and the authenticated RPC with the switch off (`tmm project
restore --run` accepted and run in the background, both sessions back;
`--abandon` with nothing open says so and touches no pane), and that a
wrong token executes nothing. `restore_on_start` defaults to true only
because this passes; a change to the restore runs it again.

- **The boot id is injected by a namespace only.** The gateway runs under
  `unshare --user --map-root-user --mount` with a file bind-mounted over
  `/proc/sys/kernel/random/boot_id` (measured on kernel 6.12 / util-linux
  2.37: the fake id reads back inside, the host's is unchanged outside, and
  tmux clients cross the boundary both ways). There is no production env
  door for the boot id: a process's environment must not be able to fake a
  reboot. The rig checks the host's own boot id before and after.
- **In Docker the rig container runs with `--security-opt
  seccomp=unconfined`.** Docker's default seccomp profile refuses `unshare`
  ("Operation not permitted", measured on Docker 25.0.14), and runc refuses a
  `-v` mount over a `/proc` path. The flag belongs to that disposable test
  container only, which mounts no owner credentials, real config or host
  tmux socket and keeps a private/loopback network and the RPC auth. It is
  not a relaxation of the production or the general e2e configuration. A
  rig that cannot inject the boot id fails; a skip is not acceptance.
- **It follows #406 and #425.** `env -i` with only HOME, PATH,
  XDG_CONFIG/DATA/STATE_HOME, TMUX_TMPDIR, LANG, TERM and SHELL, all under
  the rig; host `127.0.0.1` set explicitly (the default is `0.0.0.0`);
  config, `state.db` and socket asserted inside the rig before each start;
  the gateway is stopped only by the pid it recorded and only while that
  pid carries the rig's HOME; tmux only through `-S` on the rig's socket. No
  owner login is read and no model is called.

## Multi-server work ends in the Docker environment (board #352)

Owner, 2026-10-12: "像你测试整体效果的时候，比如模拟多个连接，可以用 docker 做环境隔离来最终测试".
The multi-server feature (#335 ③, several gateways in one app) was verified
against ONE real gateway plus fakes, and its two-member browser check against
scratch gateways built on this host — their own ports and config dirs, but the
host's kernel, users, `/tmp` and the owner's tmux server. Every incident above
came from test infrastructure sharing the host with the owner's sessions.

Every change that touches more than one server is verified in this
environment, and in two parts: `pnpm run test:e2e:docker`
(`scripts/e2e-docker.mjs`) is the ENVIRONMENT SMOKE — it proves the machines
are real, distinct and isolated, nothing more — and the validator's browser
pass against the kept machines is the functional verdict (the ③ matrix:
reviewer M1 + validator E1–E3). Running the smoke alone does not pass a
multi-server change; the stand-in `kiro-cli` produces no real hook or turn
edge, so "managed, running" is a fixture check, not an agent-workflow check.
The smoke brings up
`docker/validator/compose.yaml`: three containers (`gw-a`, `gw-b`, `gw-c`),
each a real `tmm gateway` with its own tmux server, config root (a token
generated in the container, its own `machine_id`, `state.db`), a managed
project `demo` with one MANAGED agent `kiro` (isolated home, launch recipe;
the `kiro-cli` inside is a stand-in that echoes, so no hook fires and nothing
calls a service), and its own address on the compose network. The agent is
made by `tmm spawn`, not `project create --with-agent`. Since board #250 the smoke also pairs two of the machines: `gw-b` mints a link in a terminal (`script`), `gw-a`'s tmm takes it on its STDIN (`tmm setup --pair -`, in no process's arguments), lists `gw-b`'s projects over the device road with `TMM_TOKEN` empty (refused before the pairing, so only the device key can have logged it in), and is refused after `gw-b` revokes it; a third smoke run judges those facts, and no output, rig log line or `gw-b` gateway log carries the code or the key, with positive controls (the minter's terminal shows the code, `gw-a`'s key file holds the key). The agent, again, is made by `tmm spawn`: measured in `gw-a`
on 2026-10-12, `--with-agent kiro` seeds a plain shell slot (`tmm agent list`
shows `kiro (shell)`, `managed: false`, no `/work/.tmm/agents/` home), which
is not what the multi-server pass reads. The image builds
THIS checkout's web UI, `tmm` and `server` inside the container (`embed-ui`;
cargo with `--jobs 2`, because an image build is one heavy run, § Host
capacity), as the Dockerfile's `gateway` stage, named by `target: gateway` in
compose.yaml: compose builds the LAST stage when none is named, and since
#55 S3 (2026-11-06) that is the live rig, so the smoke's gateways ran
`live-check` and the run failed reading `config.toml` (measured
2026-11-09 05:25);
no host binary, host path or host socket is ever mounted, and the script runs
no tmux, no systemctl and not the host's `tmm`.

**Every assertion runs in a container (board #138).** The host process only
orchestrates: `docker compose` up, restart and down, the facts it reads with
`docker exec` INSIDE each gateway (its token, its `machine_id` file, `tmm
agent list`, and the host probe below, run inside `gw-a`) and `docker network
inspect`. It opens no socket to a gateway and judges nothing. The facts go as
JSON on STDIN (a token is never in an argv or an environment) to the `smoke`
service, the Dockerfile's `smoke` stage (`node:22-trixie-slim` and
`scripts/e2e-docker.mjs` alone, run `--inside`), a container on the rig's own
network started by `compose run` (its profile keeps `up` from starting it).
`--inside` runs only where the image's own marker `/etc/teammux-e2e-smoke`
exists (made as root in that stage); anywhere else it refuses, exit 96, before
it reads its facts or opens anything, and says to start the smoke with
`pnpm run test:e2e:docker` (validator-2, #138 note 13).
It logs in to each gateway BY SERVICE NAME (`ws://gw-a:9899`), which answers
with that machine's id; checks `demo` is up, `/` serves the web UI and the
agent is managed and running; checks the three ids and tokens differ and each
id is the one in that container's file; and judges the probe: `tmm --server …
project list` against `gw-a`'s OWN gateway must list (the probe works), and
against the host (the network's gateway address, read from docker, never from
the owner's config) must end with tmm's own "server not reachable" (exit 2) or
"auth rejected" (exit 3) and nothing else: a probe that did not run (spawn
error, signal, `timeout`'s 124, exec codes) is a failed run, not evidence (the
issue's negative control: a test that depends on the host gateway must fail
inside the network). Then the host restarts `gw-b` and a second smoke run
requires the same identity, token, project and agent back — the mechanism the
browser matrix will use for "server dies" and "reconnect reaches another
machine". The smoke's exit is the run's.

**The agent comes back by Restart, and a second one fails (board #248).** The
smoke restarts `gw-b` seconds after its spawn, before the agent's slot is
captured and settled, so `tmm project up` has nothing to relaunch (on a
machine that has lived past the settle time, `up` gives every settled slot a
window by itself); the entrypoint starts it again from its surviving home with
`tmm agent restart kiro`, and spawns only on the first life. Until #181 it
spawned again and that spawn re-entered kiro's home; since #181 (the owner's
choice, 2026-11-27) a hire always takes a new name, so from 2026-11-27 the
rig hired `kiro-2` and phase 2 failed with `no agent "kiro"`, red on main and
unnoticed until #236 (bisected on #248: last pass e9ed8ec6, first fail
0f8fb21b). Phase 2 now also fails by name on any second agent of the
definition (`kiro-2`), so a rig that slides back to hiring is seen. NOT
measured by this smoke: a restart of the gateway ALONE with tmux alive (every
managed agent whose window still exists is listed), since its restart kills
tmux too; and `up` relaunching a captured, settled managed slot after tmux is
gone, since its restart comes before the slot settles.

**When the smoke must be run (board #248).** It is not in `pnpm test` or the
Rust suite, so it runs on purpose: on every ticket that changes the gateway's
start, the roster (`tmm agent list`, the hub's agent records), spawn, restart
or agent naming, a launch line, or anything under `docker/validator/`; the
builder runs it once on the handed-off sha and the leader's merge gate runs it
for those tickets.

**One rig per run, nothing published.** Every run is its own compose project,
`tmm-e2e-<8 hex>`, passed as `-p` on every call (it outranks a
`COMPOSE_PROJECT_NAME` in the caller's shell, so a down can never be aimed at
another local project), and its images are tagged with it (`TMM_E2E_TAG`), so
two rigs run side by side and never touch each other, and every run starts
from fresh machines by construction. No port is published. Teardown is part of
the verdict: `--profile smoke down -v --remove-orphans --rmi all` (containers,
network, volumes and the run's own images) runs after a pass and after a
failure; a `down` that fails fails the run, PASS is printed only once the
machines are gone. An INTERRUPT has two paths (measured on #138, builder-2
note 9 and validator-2 note 13; reviewer note 19): a signal that arrives while
node waits on a blocking docker call reaches compose in the same process group,
compose exits non-zero, and the FAILURE path tears the rig down: the entry then
exits 1, not 130; only a signal that lands between two docker calls is taken by
the script's own SIGINT/SIGTERM handler, which runs the down itself (JS
`finally` does not run on a signal). Either way nothing is left. What nothing
tears down is a run that was KILLED (SIGKILL, an OOM kill, a host reboot): its
`tmm-e2e-<hex>` containers, network, volumes and two images stay, and no later
run removes them, because each run is its own project. Find one with
`docker compose ls -a | grep tmm-e2e-`; its name is also the first line the run
logged. End it with the down the run would have used:
`TMM_E2E_TAG=<project> docker compose -p <project> -f docker/validator/compose.yaml --profile smoke down -v --remove-orphans --rmi all`
(add `-f docker/validator/compose.keep.yaml` for a kept rig). A container's health is "ready", not "listening":
the entrypoint drops a marker at start and writes it after the project and
agent are in place, and the health check needs the marker, so `compose --wait`
returns usable machines on a slow cold start or restart.

**`--keep` is for two readers** (leader, #138 note 5). It leaves the rig up
and prints both ways in, with each machine's token: the network
(`<project>_tmm`) and the in-network addresses (`ws://gw-a:9899`), for an
agent's browser rig that joins it (`docker run --network <project>_tmm …`,
how agents' browser checks run), and a loopback port per gateway, published
on `--keep` ONLY (`docker/validator/compose.keep.yaml`, `127.0.0.1::9899`: the
kernel picks the host port and the script reads it back, so two kept rigs
never clash) for a person's browser at this machine. It prints the one `down`
command that ends it; a kept rig belongs to whoever started it. The image is
built from the CHECKOUT THAT RUNS THE SCRIPT — the build context is the repo
root the script resolves from its own path — so the UI the containers serve is
that checkout's: to verify a branch's UI in the browser (the ③ pass needs the
Aggregate UI), run `pnpm run test:e2e:docker -- --keep` FROM that branch's
worktree, not from main. The first run compiles tmm + server in release inside
the image (minutes; the cargo registry and target are BuildKit cache mounts, so
later builds are incremental). Measured on #138 (Docker 29.9.2, Compose 5.6.1,
cargo with two jobs, the host shared with other runs): `up --build --wait` took
129 to 165 s on four runs, a whole passing run about 3 minutes; the host's tmux
session count was unchanged across every run.

**The image knows what it was built from (board #368).** `.dockerignore` keeps
`.git` out of the context, on purpose, so inside the image there is no git and
both the UI (vite) and the gateway (build.rs) would call themselves `dev` — and
the stale-UI tell on Settings › About (UI commit ≠ server commit) could never
show. The script hands the image the checkout's PUBLIC source revision as build
args instead: `SOURCE_COMMIT` (`git rev-parse --short=8 HEAD`) and
`SOURCE_TIME` (the UTC minute), which vite and build.rs read FIRST, then git,
then `dev`. A hash and a minute; no path, remote or credential, and no context
widening. A value already in your environment wins, but it only LABELS what the
image says it is: the image is still built from the files of the checkout the
script runs in, so `SOURCE_COMMIT=<A>` does not give you commit A's code. To
produce the MISMATCH on the kept machines, run the script from a checkout AT
commit A (gateways at A; its git supplies the label), then serve a `vite build`
of a checkout at B against one of them and open Settings › About: the server
line turns amber and names A. A `vite` dev server never shows a commit (it is
not a build). The two sides compare by commit PREFIX (`git --short=8` is at
least 8 characters), which is a best-effort tell, not proof that two builds are
the same source: equal prefixes of different commits are possible in principle.

One limit, written down so it is not mistaken for a guarantee: the compose
network is not `internal` — on Docker 25 published ports do not forward from
an internal network (measured: the host could not connect at all), and a
browser on the host must reach the gateways. A container can therefore route
to the host's bridge address; the host gateway stays out of reach because it
binds `127.0.0.1` (as on this host) and because no container holds its token.
The smoke asserts the outcome, not the route.

The browser matrix itself (alias/canonical absorb, address redial, block and
Retry, orphan ask — reviewer M1 + validator E1–E3) is the follow-up on #352;
until it lands, the validator uses `--keep` and runs those cells by hand.

## The save-result browser check (`test:browser`, board #93)

`pnpm run test:browser` opens the real `AgentsPage` with the real stylesheet in a real headless Chrome, against a mocked RPC (`scripts/browser/agents-save-entry.js`), and MEASURES the editor's save result in 4 layouts × 2 outcomes (and, on a second page, the reading filter's 16 cases below): `wide-1280`, `reduced-850`, `stacked-650` and `phone-390`, each with a save that answers one failed and one unconfirmed agent (`mixed`) and one where every agent applied (`quiet`). A case passes when exactly one save was sent, the person is back on a VISIBLE Backends (grok's harness row measured visible, the stored category `backends`), and the result alert is visible when it must be (one alert naming the failure, "application not confirmed" and the reason) and absent when the success is quiet. Visible means measured, not present in the DOM: non-empty client rects, `checkVisibility` with opacity and visibility, and a positive-area intersection with ONE box, the viewport narrowed by every clipping ancestor. This is mocked-RPC browser evidence, not device evidence: it proves the page's layout and CSS in a desktop Chrome, never a phone's WebView or a real server.

The incident (#90 round 2, 2026-11-09): the mount tests passed while the "saved, but not applied" alert was in the DOM and hidden in an 850 px desktop pane, since jsdom computes no layout (the mount tier above). Only the validator's Chromium rig, kept in an ignored `temp/`, saw it, and the rig was not retained (reviewer's retro). This command is that rig, kept.

**The reading filter's cases** (board #195) run in the same browser on a second fixture page, `scripts/browser/reading-filter-entry.js`: the real `Feed` with the real stylesheet and a room of 240 messages, the filter switched exactly as Hub's `setFilter` switches it for a reader (the list swap inside `Feed.withReadingAnchor`). At desktop 1280 and phone 390 each: everyone → alice from mid-history, with a dropped top row, and with nothing on screen kept (the nearest kept row below takes the top row's place); alice → everyone; a round trip; a per-frame sampler across both directions; an expanded reply filling the screen with the next message beginning at the bottom, both ways (the reviewer's case); and at the tail both ways, still following a new message. Each measures, within 2 px, that the row the rule names holds: of the rows on screen the switch keeps, the one with the most pixels on screen (`scripts/browser/reading-filter.mjs`). Red on main: with the list swapped as Hub swapped it all fail (9267 px on desktop), and with the anchor before #195 the cases not at the tail fail. The two pages make the run about 18 s (about 8 s before #195).

**The project page's cases** (board #213) run on a third fixture page, `scripts/browser/project-page-entry.js`: the real `ProjectPage` with a mocked `page_load`, its pictures served by the fixture server's stand-in for the scope door (`serveDoor` in `agents-save.mjs`: `ok.png` at once, `held.png` HELD until the case releases it, anything else 404). At desktop 1280 and phone 390, on a first load and on a revision adopted under the open page, each measures while the door still holds `held.png` that the frame is as tall as its document (2 px) and the held picture has a visible place inside it, marked loading; then it releases the picture (a page that never asked for it is a failure by name) and measures the same with the mark gone and the 404 picture marked failed (`scripts/browser/project-page.mjs`). The cases wait on facts, not on time (ruling 213-4 (d), the rule #159 set for the suite): every wait is `page.until` on the condition the judge then reads, and a wait that runs out is judged and named; no sleep and no hold time, pinned by the source row in `browser-check.test.ts`. Red on the wiring before #213: the frame was 150 px (first load) or the previous revision's height (334 / 463 px) for a 1234 / 2011 px document. `desktop-1280/refresh-fresh` (board #252) loads revision 4 with `?fresh=1`, where every `page_load` mints a NEW cap (`/dl/s/<n>/pp/`, as the server's current revision does) and `serveDoor` answers `fresh.png` as the real door does (ETag, a Last-Modified a day old, no Cache-Control); the case reads the 10 px picture, changes it behind the door (`/fixture/fresh-bump`, 20 px), presses the header's refresh control and requires the 20 px picture; red with the control removed ('the page has no refresh control in its header … the changed file was not fetched again'). It uses the already built project page: no new build; test:browser alone 25.5–26.3 s on main c8848944 (43 cases) and 25.6–25.8 s with it (44 cases), three runs each: its cost is inside the runs' spread.

**The CSP cases** (board #238, S8) run on a fourth page, `scripts/browser/csp-entry.js`, a NORMAL Vite build (not a library build: pdf.js's worker stays a same-origin file, as in the app; not tree-shaken, which costs 3 s and changes nothing a policy sees) whose index.html holds the real index.html's inline script verbatim. It is built by a second child process while the pages are built (never in the check's own process, #198), into its own directory with its own Vite cache, and its cases wait for it. The fixture server's `serveCsp` door serves it as the gateway does: the marker after `<head>` and the policy `ui.rs::policy` gives (the apps' policy from `tauri.conf.json` plus the hash of each inline script of the served file; `csp.mjs::servedPolicy` follows the same rule, and a Rust row pins ui.rs's to literal hashes). Opened at `/csp` with no slash, so the page loads only if index.html's inline script ran and gave it one. `desktop-1280/enforced` and `phone-390/enforced-changed-script` (the inline script served CHANGED, so its own hash allows it) measure: KaTeX, mermaid, highlight.js, CSV and a pdf.js canvas render; the real FilePreview HTML frame and the real ProjectPage frame apply their author's `<style>` and style attribute, and the author's script and handler do not run; NO `securitypolicyviolation` before the injection; then an injected handler (`innerHTML` with `onerror`) and a run-time script element are refused, the two `script-src` violations. `desktop-1280/control-no-policy` serves no policy and sees both injections run, so the refusal is the policy's, not the probe's. `desktop-1280/enforced` also loads two scripts from the door's stand-in for a plain `/dl` answer (`application/octet-stream`, as `download.rs` types a download): the one answered with `X-Content-Type-Options: nosniff` is refused, the same bytes without it run (board #238, ruling 238-3 (2)). The rig's script finder is parse5 (`csp.mjs::inlineScripts`), and it reads the same vectors file as ui.rs's (`src-tauri/src/server/csp-vectors.json`). Time: the whole check 23.5 s alone (three runs at 27b7b275: 24.5, 23.5, 23.6 s; three with the download probe: 24.3, 23.5, 23.5 s; against 22.3-25.1 s before the cases: the room's earlier runs, and 25.1 s today at load 25), the CSP page built in 6.3 s beside the pages' 7.5 s.

**The device-road cases** (board #236, ruling 236-5) run on a fifth page, `scripts/browser/noise-entry.js`: the product's loader (`src/lib/core/noise.ts`) and `connection.ts`'s device road, over a real WebSocket to the fixture server (`scripts/browser/noise.mjs`), which plays the gateway with the same committed module (`scripts/noise-double.mjs`). The page is served at `http://gateway.lan:<port>` (Chrome's `--host-resolver-rules` maps the name to loopback), so the origin is NOT secure, under the policy the gateway gives its UI (`servedPolicy`). `phone-390/device-road` passes when `isSecureContext` and Web Crypto are absent, the module drew its randomness from `crypto.getRandomValues` (counted), the login is sealed and payloads of 0, 65,519 and 1,048,576 bytes travel both ways whole, with no violation. `desktop-1280/control-no-wasm-unsafe-eval` serves the policy without `'wasm-unsafe-eval'` and passes only when the module is REFUSED with a violation, so the case can see a blocked module. In both the harness hashes the `.wasm` and the glue it SERVED against `manifest.json` (the page cannot hash on a non-secure origin); for that the fixture build keeps the glue a file of its own, served verbatim, where the app's build bundles it. **Named limit:** in a browser the native side is proved by the identity of those bytes and by the node row against the native gateway (`noise_tests.rs`, `scripts/noise-cross.mjs`), not by a live native peer; the live pair (a WebView's module against the real gateway) is S4's acceptance on the owner's devices (#240).

**Where the Noise module's rebuild check runs (board #247).** `pnpm test` checks the committed module only OFFLINE (`scripts/noise-wasm.test.ts`: the files are the manifest's, the inputs too, and `WATCHED` is the list `docs/conventions/development.md` § Release binaries shows); it has no docker and no network, so a module and a manifest changed together pass it. The REBUILD (`pnpm run noise:wasm -- --check`, byte for byte in the pinned image) runs by itself in `pnpm run release` on Linux, on the extracted copy of the commit and before anything is built, and refuses the release on a difference; a person still starts it in the leader's merge gate and the validator's verdict for every ticket whose diff touches a WATCHED path.

**The cross-origin cases** (board #249, ruling 249-1) run on a sixth page, `scripts/browser/cross-origin-entry.js`, built by a fourth child into `cross/`: the real `ProjectPage` and the real `FilePreview` HTML frame on one page, an author document with a PNG, an SVG, a picture in a subfolder, a background by `style=""`, one by a `<style>` rule and one through a custom property (`--bg: url(…)` used by `var(--bg)`, ruling 249-2). `scripts/browser/cross-origin.mjs` serves the page at `http://tauri.localhost:<port>` (the Android app's origin) under `tauri.conf.json`'s own policy, and the door, with the real door's headers, at `http://gateway.lan:<port>` and at `https://gateway.lan:<port>` (a self-signed certificate made per run; only that case's browser context ignores certificate errors, `page({ insecureTls })`). `desktop-1280` and `phone-390` × `across-http` and `across-https` pass when both frames' three pictures load AND the door was asked for each of the six files by both frames (board #299: the door's log of those requests is a fact the case WAITS on, `tallyAfter`, in `until`'s form over the host-side log, 10 s at most; nothing orders a background's request before a picture's completion, and two runs under load had read it once too early; ONE READ DECIDES, in ONE function (rulings 299-3, 299-4): `tallyAfter` answers its word, the snapshot its last poll took (it steps, then reads, so no step goes unread) and the failure reasons made from that snapshot; the case only spreads those reasons and prints the word and the snapshot, never a later read; the case's line says `whole at the first read`, `whole later` or `not whole at 10000 ms`, the last still red); `desktop-1280/same-origin` serves the UI from the door's origin and must pass too. Red on main 17234c1d's product code (0 pictures, the door never asked; same-origin ok). `desktop-1280/srcset-vectors` reads the 236 srcset inputs of web-platform-tests `parse-a-srcset-attribute.html` (BSD-3-Clause; `scripts/browser/srcset-vectors.json` records source, commit and licence): for each, the browser's own choice from the author's text equals its choice, mapped back, from the attribute `rebaseSrcset` rewrites with EVERY URL replaced by a door URL that names it; a URL found where the engine finds none, or a candidate whose boundaries move, fails by index (the control, trailing commas kept on a URL, fails vectors 17 and 18). A URL rewritten inside a descriptor the engine already drops is invisible to this case by construction, and harmless: that candidate loads nothing either way.

**The gate's time budget** (board #93; ruling 238-6): 30 s alone and 40 s beside a full suite, on this host. It was 25 s and 35 s while the tier had 32 cases (23.7 s alone); the three CSP cases bring it to 23.9–25.0 s, and the two device-road cases (board #236) from 23.5–24.4 s to 24.0–25.0 s (three runs alone each); the six cross-origin cases (board #249) run in 0.8–0.9 s, their page's build in a fourth child in about 6.2 s beside the others, and take the tier from 24.0–24.7 s (37 cases, main 40fbf469) to 25.3–25.8 s (43 cases), three runs alone each; with ruling 249-2's custom-property background 25.4–26.1 s. The six device-notice cases (board #250: the app shell's one bar at 1280 and 390, a device notice alone, a loss standing over one, and '+2 more', each frame kept as a PNG in the run's `frames/`) take the tier from 25.8–26.0 s (43 cases, two runs alone on 827e57e1's tier) to 27.9–28.3 s (49 cases, three runs alone): PAST 27 s. What was done to run them beside the others: their page is built in the same child as the reading and project pages, the three now side by side once `page/` is built (it empties itself), and the cases reuse one browser page per layout, a fresh load per state; that took the first measured 28.9–29.1 s down to 27.9–28.3 s. With main's #252 case merged in (50 cases), three runs alone measured 30.3, 28.1 and 27.9 s: AT the 30 s line, with one run over it. WHERE THE TIME WENT (measured on 4da2e494's tree, one run alone, 28.6 s): the page build child 9.1 s on the critical path (the editor's page 2.7 s, then the reading, project and notice pages side by side until 8.4 s), the browser's start 0.3 s, the 8 editor cases 5.3 s, the 16 reading cases 8.5 s, the project pages 1.1 s, the notices 2.0 s, CSP 1.3 s, device road 0.2 s, cross-origin 0.8 s. THE SAVING (board #250, ruling 250-5 (7)), no case or assertion removed: the editor's cases need only page/, so its build is the pages child alone and the three pages under page/ are built by their own child started once page/ stands, while the editor's cases run (`buildSub`); the cases that read them wait for that child. Three runs alone: 24.0, 24.2 and 24.1 s (50 cases). The five pure black cases (board #260: the real Hub under dark + pure black at 1280 and 390, then the other three styles on the same page) take it to 27.8, 27.8 and 27.8 s (55 cases, three runs alone): PAST 27 s. Their cases run in 2.8 s; the Hub is the largest page under page/ (built in buildSub's child it took that child from about 9 s to 23 s), so it is built by a child of its own, started beside buildSub's once page/ stands (ready at about 18 s, before its cases are reached), and each layout loads the Hub ONCE, the other styles being its theme attributes switched. THE SAVING #259 pays before its own case (ruling 259-1 (7)), nothing removed: on 8e76600e (55 cases, 27.4, 27.7, 26.9 and 27.3 s alone) the tier stood idle from the editor cases' end (8.9 s) until the pages under page/ were built (10.4 s), while the CSP, device-road and cross-origin pages had been built since 7.4 s and their cases ran last; they now run first, in that gap. Three runs alone: 25.9, 25.9 and 25.8 s (55 cases). The five ask dock cases (#259) ride the pure black page's two loads (no build, no load of their own; its fixture now holds two asks and 50 lines) and cost 2.2 s at 64b114e9 (4.3 s once ruling 259-3's real same-point presses joined them); serial after the notices they took the tier to 29.0 s. So the pure black and dock cases now run as a SECOND LANE on the one browser, started when their page is built (about 17.7 s), beside the reading, project and notice cases, which share nothing with them but the browser: three runs alone 23.4, 23.8 and 23.4 s (60 cases; with 259-3's presses 24.8, 24.9 and 24.8 s, the second lane now the critical path: its page built at about 17.7 s, then 2.7 s of black and 4.3 s of dock cases; with ruling 259-4's two names at each width, 2.9 s more, the tier measured 28.0 s, so the dock cases of the two layouts, on two pages that share nothing, now run side by side, each page's in order: 24.6, 24.4 and 24.4 s, 62 cases), the reading cases' measured positions identical to the serial runs'. The two three-acts cases (board #298: the open card's acts in both languages, light and dark, four frames per width; at 390 the English row's wrap; then three asks behind each other, one real press each on Skip, Won't answer and an option, and a second press at Skip's point) ride the same two dock lanes, one per width, on the same pages, with no build and no load of their own; each costs about 3.3 s at the end of its lane, which is the critical path. Three runs alone: 28.3, 28.1 and 27.9 s (64 cases), PAST 27 s, under 30. Ruling 298-2 (5) made the budget the cap of the Answer and Won't answer presses: past 30 s alone they would not have been added. The two Dashboard cases (board #296, `dash-wakes.mjs`, about 2.3 s each) run on the pure black page's OWN bundle (`page/black/?dash=1`, which mounts the Dashboard instead of the Hub) as a THIRD lane from the moment that page is built: a page of their own cost the tier a build beside the black page's (29.7 to 30.8 s alone with #298's dock cases). With no build of their own, on this host under other projects' load (the alone slot is this repository's only), the tier varies run to run as much as the cases cost: main 5ae53804 alone 31.7 and 28.3 s (64 cases), this branch interleaved with it 28.6 s and others 28.9 to 31.8 s (66 cases); the figure that decides is a clean solo run. The cases are the gate's purpose, so a case is never trimmed to hold the number: a ticket that takes the tier past 27 s alone says so and says what it did to run its case beside the others, and past 30 s it does not merge without a proposal. The budget is the integrator's criterion: `test:browser` prints its time and does not fail on it.

**One Rust test needs node** (board #238): `server::ui`'s property test asks parse5 for its reading of every input through `scripts/browser/csp-oracle.mjs`. The isolated runner has node; where node is missing the test fails by name (`node runs the parse5 oracle`), it does not skip. It adds about 11 s to the Rust suite. A second one (board #236): `server::noise_tests`'s `the_web_client_logs_in_on_the_device_road_against_the_native_gateway` runs node on `scripts/noise-cross.mjs`, the real `connection.ts` with the committed module against the gateway on a loopback port; without node it fails by name (`node runs`).

**The pages are built in a child process, before Chrome starts** (board #198). With the two Vite builds in the launcher's own process, Chrome died at START in 4 of 50 fresh runs (and 0 of 48 on main with one build): signal 11, a General Protection Fault inside libc's `getenv` (the stack: chrome-headless-shell+0x3b05da2 → libc `getenv`+0xad), before it answered its first protocol message. A fault inside `getenv` is often a sign of a `setenv` racing it in another thread, but the trace does not show one: what triggers it is NOT known. What is measured is the change below, not a cause. Ruled out: memory (37 GB available, node at ~400 MB after the builds), `/tmp` (16 GB tmpfs, 1% used), `/dev/shm` (unused since #194), the environment (17 → 18 variables, NODE_ENV), CPU load at launch (0 of 300 launches, 200 of them beside 12 busy threads), a first message written at spawn versus 1 s later (0 of 100 each), a cold container alone (0 of 40). With the builds in a child that has exited, esbuild's service with it, before the launch: 0 of 100 consecutive runs, 24 of 24 cases each, the first 10 beside a full isolated `pnpm test` (median 17.5 s, at most 25.7 s beside the suite). A start failure is never retried: it fails the run by name.

**When it runs:** the integrator runs it on main at every merge, beside `pnpm test` and `pnpm run check`, and every change to `AgentsPage`, `BackendsSection` or the stylesheet runs it before handoff. It is a separate command because the suite's runner has no browser mount. It never skips: a missing image, a missing set or a browser that is not the pinned version fails by name, with the one instruction that fixes it.

**How it is isolated:** as `check:mac`, two steps (`scripts/browser-check.mjs`). On the host, the pinned browser (Chrome for Testing 148.0.7778.96's headless shell, from `mcr.microsoft.com/playwright:v1.60.0-noble` by digest) is a prepared set under `$TEAMMUX_BROWSER_DIR` (default `/opt/dlami/nvme/work/teammux/browser`), copied out of the local image once with `docker create`/`cp`, offline, under the runner's receipt. Then, in `scripts/isolated.mjs` with that set mounted read-only (`--ro`), one Vite build of the page goes into the run's own `temp/runs/<id>/`, and the cases run. The browser is driven over the DevTools protocol on `--remote-debugging-pipe` by node built-ins (`scripts/browser/cdp.mjs`, no npm dependency), so it opens no port. The page is served on `127.0.0.1` at an OS-assigned port inside the container's empty network. The log names the browser's version, every flag with its reason (`--no-sandbox`: the container gives Chrome no user namespace for its own sandbox, and the page is a local fixture with no network), and the 8 cases.

**The red control is on demand, never in the gate:** `pnpm run test:browser -- --control round2` builds the page with #90 round 2's alert placement put back (`{#if section && error}` above the rows, `{#if !section && error}` on the front page). `reduced-850/mixed` and `stacked-650/mixed` then fail by name, because the alert is in the page but not visible in its pane, after one save and a visible return. The control refuses by name when those two lines are no longer where #90 left them, so it never passes by patching nothing. Pinned without a browser by `scripts/browser-check.test.ts`: the set's location, a missing image refusing with its `docker pull` and publishing nothing, an existing set used without docker, the control's transform and refusal on SYNTHETIC source (the suite never reads the real page for the control, so an edit of those lines cannot break the gate; reviewer and validator-2, #93 round 1), a browser that cannot start or dies (absent, not executable, killed at once, killed after reading the first request: each ends the run at once with `FAIL browser` and the re-prepare instruction, the page server closed; measured red at b170f48a with an uncaught EPIPE), a live process that closes its protocol pipes or never answers (the transport is lost by name, its own fact apart from the process's exit, and `close()` kills and awaits the process; each request is unanswered for at most 15 s; measured red at 2a9cbb44: the row timed out, reviewer's note 22), and a browser that dies after the version check (every case fails by name; validator-2's note 28: at 2a9cbb44 the page setup threw outside the case), and the eight case names. The mocked RPC answers each call in a later task, as a WebSocket does: answered within one microtask chain, the wide page froze after a save in about 1 run in 3 under a concurrent `pnpm test` (#93 round 3: `Runtime.evaluate` unanswered; with later-task answers 4 of 4 under the same load). That freeze was measured later (board #194) as the page's RENDERER CRASHING (`Inspector.targetCrashed`, nothing spinning) when the isolated container's 64 MB `/dev/shm` ran out: 81-87% used with the same-microtask mock and 3 crashes in 116 runs, 72% with the later-task mock; with Chrome's `--disable-dev-shm-usage` (its shared memory in `/tmp`) 180 of 180 and `/dev/shm` at 0%, so that flag is one of the check's own. The result is polled for at most 5 s, and a pass must be CONFIRMED by the next sample after the animations settle (`establish`): a first green at or after the deadline is confirmed by one more sample and never passes on its own (ruling 93-3), and it is never judged from one sample (ruling 93-2: validator-2's first of ten runs beside a full suite failed `stacked-650/mixed` on one sample at 3286deaa; each case logs its `samples` and `held_ms`). A failed visibility names the condition that failed with its numbers, compared unrounded and rounded only for display: client rects, `checkVisibility`, the visible width × height inside the box, the box, the viewport, the clipping ancestor that cut the box, what hides the element (a `display: none` on the way up first, e.g. #90's `main.mid`), the element's rect and the running animations. A failed case also reports the page's state (ready state, its own errors, the editor, the RPC count) and a screenshot under the run's `temp/runs/<id>/test-browser/failed/`; a request unanswered for 15 s fails only its case.

**The Hub's age measurement is on demand, never a case** (board #301): `scripts/browser/hub-age.mjs` opens the real Hub over a stand-in gateway with a room GENERATED at run time from a seed (one teammux day: 2,570 messages, 12,200 activity rows), at 1280 and 390, fresh and after the day's rows arrived (the first hour pushed live, the rest by the poll road), and PRINTS figures: nodes, heap, idle main-thread work, the frame after a push, a poll and a roster change, keystrokes, scroll frames, a project switch, five idle minutes of traffic by method, and V8 profiles through the build's source map; since #301's bound also the chat list at its high-water (150 rows) with the reading position across the cut one more message makes, and a desktop page scrolled up through the whole day (the bound's named limit). It asserts nothing and is not in the gate (the tier is at its budget). Run it with `./scripts/heavy-slot -- node scripts/isolated.mjs --ro <browser set> --limit 90 -- node scripts/browser/hub-age.mjs <set>` (about 33 min; `--quick` is a fifth of the day, to check the script, not to cite; `--trace`, ruling 301-7, runs only the trace's matched cells: phone keystrokes fresh against a day-old page at 100 rows with each key's script, style and layout, its stored-state writes and a control with the agents' live states swapped; desktop events at 100 and 150 rows with the long frames and the follow's share; an idle desktop page fresh and a day old, every answer's frame; `--trace-keys` runs only the phone cells, `--trace-reads` only the desktop cells plus a scroll pass in a room with no person's message (no held ask), with every layout read over 1 ms and its caller, through wrappers the stand-in installs only then, so that pass's frame times are not the trace's figures; `--held-top`, rulings 301-12 to 301-14, the held row's witness on its own page, `scripts/browser/held-top-entry.js`, the real Feed under `.hub-root` (compact below 760 px): sweeps through every hold at both edges, one reachable scroll position a step near the edges, after each kind of previous row, at 1280 and 390, at 100 %, page zoom 80 % and 125 % and CSS zoom 0.8 and 1.25, printing the spacing in force, the sticky row's top read from the flow against the old static read, the anchor's transitions by both in reachable positions, a jump from a row seen held at each edge, and the negative control, the sticky row's own offsetTop). The report is `temp/runs/<id>/hub-age/report.json`. Not a device: the tier's software rendering.

## Two rules for measuring in a real browser (boards #467, #468)

**Coarse-pointer CSS is measured under a real coarse match, on the unmodified
stylesheet (#468).** A rule inside `@media (any-pointer: coarse)` is measured
in a context where `matchMedia('(any-pointer: coarse)')` is true, and the
check reads `getComputedStyle`. What was measured in #468: with the
agent-browser used there (Chromium 152), `set device "iPhone 14"` left that
query false, and Playwright's touch emulation (`hasTouch` and `isMobile`, via
`playwright-core` from `node_modules`) made it true on Chromium 152 and, for the
validator, 153. That is a measured configuration, not a capability of any
version or tool, so every run asserts the `matchMedia` result first, then reads
the computed value, and runs the fine pointer too. Never set the variable on `:root` by hand: that skips the cascade, which is
the thing under test. Incident: the turn rail's touch override
(`--turn-tick-edge: 10px`) was declared 340 lines BEFORE the unconditional
default (24px). A media query adds no specificity, so the later default won on
a phone too. A measurement that wrote 10px onto the root passed, and the
reviewer found the bug by reading the file. On the unmodified stylesheet the
reviewed build computed 24px under touch and the fixed one 10px. A source pin
now holds the order.

**Geometry read inside a `requestAnimationFrame` can precede that frame's
ResizeObserver correction, so a rig states its sampling phase and keeps a
control that must drift (#467).** An rAF callback runs before the frame's
ResizeObserver step; a read taken there can be the state before the observers
have re-anchored. A rig therefore says when it samples, takes its baseline
BEFORE the trigger, and orders its reads after the writes it is testing. A read
deferred to the next task or the next frame is a sampling strategy for that rig,
not a reconstruction of the previous frame: other rAF callbacks, or the read's
own forced layout, may already have moved things, and a write queued for the
next frame (the old composer-shell notification wrote the tail one frame later)
would turn a one-frame drift into a 0. A 0 in the next sample does not prove the
earlier non-zero was never shown. In #467 the validator's rig scored sample
k+1 as frame k; the only non-zero tail samples were single ones on attachment
changes, and both builds had them, each back to 0 at the next sample (1280: 46
and 42px; 390: 116px on `main`, 174px a frame later on the tip).
They are pre-correction differences read in rAF with later samples settled, not
proven un-presented drift. Keep a control with the mechanism removed: with the
feed's ResizeObserver doing nothing ("noro"), the tail drifted 57, 62, 174 and
62px at 390 (46, 42, 46 and 344px at 1280, the viewport shrink never
recovered), so this rig can see a drift of that kind. One control that is
caught does not show that every transient is. Reports say "sampled geometry"
(no sampled frame drifted), never "no frame drifted"; a claim about presented
frames needs a trace or a screenshot, and a case the script did not exercise (a
thumbnail whose size arrives late) is not named as covered.

## No long literal in a test (owner, 2026-12-10; board #251)

The owner's rule (10:36, answering the push scan's stop on ask #32173: "测试里不准出现长字面量"): a test, and any fixture it reads, holds no long hex or base64 literal; it MAKES the value when it runs. The intent is the rule, not the pattern: a literal split across concatenated strings, decoded from a shorter form by a call, or moved into an included file is the same literal. How a test gets such a value:

- a repeated-byte key from its byte (`"11".repeat(32)`, `[0x11; 32]`, `Buffer.alloc(36, 7)`);
- an expected MAC or hash from an INDEPENDENT implementation, never the function under test: `keys_tests.rs` writes HMAC-SHA256 out from RFC 2104 over `sha2` (the product uses the `hmac` crate) and checks that against RFC 4231's test case 2; or, stronger than any hash, the bytes themselves (`wire.rs` and `login-frame.test.ts` compare the Noise prologue with the contract's label and the frame);
- published vectors read from their published file in the build's registry: `noise_tests.rs` reads snow 0.10.3's `tests/vectors/cacophony.txt` at test time. NAMED LIMIT (rulings 251-1 (1), 251-2 (3)): the file is found through the run's `CARGO_HOME` (else `~/.cargo`), not through the path the compiler built snow from; the isolated runner and the gates use one registry for both. Its bytes are not pinned: they are as trustworthy as the snow code under test (cargo checks the archive once, when it unpacks it). What IS pinned is each vector's exact shape (ruling 251-3 (3)): exactly the published fields (IK holds no psk; IKpsk2 exactly one per end, 32 bytes), 6 messages each of exactly a non-empty payload and ciphertext, 32-byte keys and handshake hash, 9-byte prologues; every hex field is decoded and checked ONCE (`decode_vector`) before the handshake runs, which reads only the decoded values, so a stripped or malformed vector fails naming its protocol and field, never in an unwrap; and the number of messages run must equal 6. Named limit: a member duplicated in the vector file's JSON is read as serde_json reads it (the last one wins), not refused; a shortened payload or ciphertext passes the decode and fails in the handshake row, which compares every byte;
- a hash of a known text from that text: the CSP vectors (`csp-vectors.json`) and `ui.rs`'s rows hold the inline script BODIES, and each row computes `'sha256-' + base64(SHA-256(body))` with sha2 or node:crypto called directly (the bodies were checked against the hashes the file held before, all equal);
- a binary fixture assembled from readable source (`scripts/browser/csp-pdf.js` writes its PDF's objects and computes the cross-reference offsets; `agents-save.mjs`'s `png()` makes its pictures).

The ratchet is `scripts/long-literals.mjs` with `scripts/long-literals.test.ts`, in the sleep pin's form: one pattern stated once (`PATTERN`, ruling 251-3 (1)), a union never narrower than the push scan's: between single, double or backtick quotes, (a) a hex run of 40 or more, (b) the push scan's own base64 class `[A-Za-z0-9+/]{48,}` with its padding, with no condition, (c) the URL-safe class `[A-Za-z0-9_-]{48,}` (base64url) holding a digit and both letter cases; named limit, (c) only: a URL-safe run lacking one of the three is taken for a name (quoted snake_case and kebab-case names are of that class, 600+ in this tree). PCRE syntax, read by a shell with `grep -P`. It is counted by file (a Map: `constructor` and `__proto__` are names like any other) over the INDEX BLOB of every tracked path (ruling 251-4: oids from `git ls-files -z -s`, bytes from one `git cat-file --batch`, every git call with `--no-replace-objects`, each header's oid checked; a path that is not UTF-8 fails by name; so a symlink is its link text whatever `core.symlinks` checked out, and an UNSTAGED edit is not counted until it is staged; an unmerged path fails by name; a blob with a NUL in its first 8000 bytes is binary and skipped), a rise or a new file fails by name, a fall fails until its row is lowered. The baseline is the older literals already on origin/main when the rule came. The lockfiles' checksum lines and the Noise manifest's hash fields are exempt (the owner, 2026-12-11 09:40, answer EXEMPT to ask #33480; board #272): `EXEMPT` names `src-tauri/Cargo.lock` and `crates/noise-wasm/Cargo.lock` with a whole line `checksum = "<64 hex>"`, and `src/lib/core/noise/manifest.json` with a whole line that is one `"<name>": "<64 hex>"` field indented by spaces; only the 64-hex value on such a line is not counted (a long name on it is), and the same line in any other file, and any other literal in those three, is counted. It cannot see the forms named above, nor an unquoted run; the reviewer reads for them. It is a guard against FORGETTING in this repository as git presents it (its index, replacement off, UTF-8 names): its git calls drop `GIT_DIR`, `GIT_INDEX_FILE`, `GIT_WORK_TREE`, `GIT_COMMON_DIR`, `GIT_OBJECT_DIRECTORY`, `GIT_ALTERNATE_OBJECT_DIRECTORIES` and `GIT_NAMESPACE` (git sets the first two itself under a hook or `rebase --exec`), so the answer is the repository at its directory; a repository arranged to answer differently (grafts, alternates configured in it, another `git` first on PATH, a clean/smudge or textconv filter) is not defended (ruling 251-5); the reviewer and the push scan read the lines independently of this module.

## A test's git never acts on the repository an inherited GIT_DIR names (board #253)

Git sets `GIT_DIR` and `GIT_INDEX_FILE` itself for anything run from a hook or `rebase --exec`. Under them a fixture's `git init` or `git commit` in a temporary directory, and a production module's `git checkout -- <files>`, act on the repository and the WORK TREE the variables name: the person's own. Measured on main `b45c6c62`, in the isolated runner with a scratch repository as the named one: 5 of 409 test files changed it (`baseline-contract`, `doc-adjacency`, `long-literals`, `negative-controls`, `preflight`: commits, a moved ref, a new branch, HEAD, `.git/config`), 6 failed under the variables, and 3 read it instead of the checkout.

The rule (rulings 253-2, 253-3): every test PROCESS drops them once, at load. `scripts/test-preload.mjs` removes EVERY `GIT_*` variable and sets `GIT_CONFIG_GLOBAL` and `GIT_CONFIG_SYSTEM` to the null device, so a fixture's commit does not read the person's signing, hooks path or identity either. The suite's entry loads it into every test file (`IMPORTS` in `scripts/test-node.mjs`, node's `--import`), and every test file that launches git imports it as its FIRST STATEMENT (a relative specifier, `./` or `../`: a bare one is a package to node), so a direct `node --test <file>` is covered. The rules themselves live in `scripts/git-env.mjs`, which has no side effect: the tests' rule (`forTests`), and the ratchet's narrower seven-name list (`REDIRECTS`, `withoutRedirects`, #251), because `long-literals.mjs` reads the person's repository and changes as little as possible. Do not set a `GIT_*` variable in a test except on its own fixture's child process.

Pinned by `scripts/test-git.test.ts`: the import as the file's FIRST STATEMENT, as the TypeScript parser reads the file (`ts.createSourceFile`: text in a comment or a template is no statement; another import, a re-export or code first leaves the file unprotected; the rule is `importsFirst` in `scripts/test-class.mjs`), held since #282 for every file of the class by `scripts/host-guard.test.ts` (every file that can launch git imports `child_process`, which the class's ROAD arm matches; the old counted table of files that launch git and its reader were deleted with that widening, a generated count showing all 11 inside the class); a row that holds the entry's `--import`; and the in-suite witness. The witness runs the test files that hold the word git AND import `child_process` or a scripts `.mjs` module (minus `heavy-slot.test.ts`, by name: 20 s of its own, and its one git call is an `init` in a temporary directory; the row prints the set's size, `the set: 16 files` on #282's tree) as a child WITHOUT the entry's `--import`, the road of a direct `node --test <file>`, so each file's own import is what is run (the reviewer, #253), with the three variables naming a scratch repository it created (named on its own line), and asserts they pass and the scratch repository, `.git` AND a work tree with the fixtures' file names left modified, is byte-identical. Its controls: a planted raw commit and a planted `git checkout -- lib.mjs` without the import each change the scratch. The witness and the rig compare ONE snapshot (`scripts/scratch-snapshot.mjs`): every entry by lstat, as path, type, mode and the bytes' sha256 or the link's target, names and targets read as bytes and recorded hex-encoded (bytes that are not UTF-8 stay distinct), serialised as one JSON array (a newline in a link target cannot look like a second entry), so a file turned into a link, an added link and a changed mode are each seen (controls in the same file). Cost: 10 to 11 s alone; inside the full suite (`pnpm test -- --test-concurrency=4`), measured on #253 at the witness child's concurrency 4, 2 and 1: 21.5 s, 31.9 s and 52.7 s, so it stays at 4, the only one near the ~20 s budget; it counts against the frontend suite's time. If the witness fails, it names the failing rows (file and title) in its diagnostics; its counts and titles come ONLY from node's own test events (`test:fail`, the final `test:summary`), written as data by the reporter `scripts/test-events.mjs` into a file, never from the child's stdout, so a line a row prints cannot pass for a failing row (ruling 253-6 (d); control: a planted failing row is named, a printed line beginning with the failure glyph is not). The rig compares its two snapshots as parsed JSON values. UNEXPLAINED (ruling 253-5, docs/todo.md): once, under heavy parallel load, the witness's child reported 1 failed row of 275; the row's name was not kept, and nine runs since (three beside `isolation-guard`'s self-run) were green. NAMED LIMITS: the 22 UI tests that mention git run in jsdom and start no process, so the witness does not run them; a test file outside the witness's set, run directly and with no import, that reaches git by a spelling the table does not count, through a production module or through a child script. The rig refuses (exit 2) before any git call when `mktemp` gives no directory.

The acceptance proof runs ONCE per handed-off sha, not in the suite: `./scripts/heavy-slot --node -- node scripts/isolated.mjs -- bash scripts/test-git-rig.sh` runs every test file one by one under the three variables (the way the suite runs each) and requires every file to exit 0 and the scratch repository, `.git` and work tree, to be byte-identical at the end. It refuses outside the runner, fails by name when it finds fewer than 300 test files or the scratch's first snapshot is empty (run from another directory, it used to pass with nothing), and drops every inherited `GIT_*` variable BEFORE its own first git call (the scratch's setup), so a `GIT_DIR` handed to it is never written. Measured on #253's first sha: 410 files, 0 failed, byte-identical, 926 s.

## A change does not separate a doc comment from its item (board #49)

Three times on 2026-11-06 a change left a doc comment above the wrong item,
each caught only by a validator reading by eye: #43 S1 (two helpers inserted
between `cap_refusal`'s `///` doc and its fn, tmm.rs), #43 S2 (`blockPicks`
inserted between `editBlocks`'s JSDoc and the function, Board.svelte) and #47
S1 (`fn resuming` inserted between `startup_confirmation`'s doc and its item,
codex.rs). `scripts/doc-adjacency.test.ts` (in `pnpm test`) diffs the working
tree, untracked files included, against `merge-base(HEAD, main)` and fails on
what the change introduces:

- **Separation**: a doc block and its item, the first line after it that is
  not an attribute or decorator (Rust `#[…]`/`#![…]`, one or more, followed
  over lines by their brackets; TS `@name…`), where the item and a doc line
  both survive and the change put code (anything but doc or attribute lines)
  between them, before or after the attributes. This is the only rule that
  sees #43 S1 and #47 S1. Round 1 (reviewer P2-R1 on `be1647b6`, reproduced
  by validator): the first cut took the attribute line itself for the item,
  so a fn inserted between `#[cfg(test)]` and the documented fn was missed.
- **Stranded, single file** (board #51: over EVERY tracked source file, not
  only the change, since the 33 blocks main had when #49 landed were moved
  back; the change test still counts what a change adds or moves): a line-own `/** … */` directly followed by another `/**` block or by
  a blank line (a file's opening JSDoc is exempt), or a `///` run followed,
  past blank or `//` lines, by another `///` run.

Its fixtures are verbatim excerpts of the three incidents, before and after.
With no merge-base (no git, no `main` ref, a shallow checkout) the change test
is a visible skip, `skipped: no merge-base …`, never a pass; the repository
test likewise skips as `skipped: no git listing …` when git cannot list, and
leaves out a tracked file deleted in the working tree (#51 round 1). **What it cannot
see**: it reads lines, not meaning. Two `///` runs that touch are one block
to it (builder-2 on #43), so a file read alone, like main's `cap_refusal`
doc, which also carries `rpc_needing`'s, looks correct; it is caught only
when a diff shows the item moving away. An item line the same change also
edits is not followed, so code inserted together with a signature change is
missed; an attribute's brackets are counted without reading strings, so a
bracket inside an attribute's string literal can end it early or late. #51 moved main's 33 stranded JSDoc blocks back, merged
pairs that documented one item, and deleted two that documented props or
behaviour that no longer exist; separation needs a diff, so it stays a
change check.

## Three Test Tiers

### 1. Unit tests — `<module>.test.ts`

One test file per module, colocated, named EXACTLY after the module it
tests (`ws.test.ts` tests `ws.ts`; `agent-notifications.test.ts` tests
`agent-notifications.svelte.ts`). They import the module and test
behavior. If a module is worth extracting, its invariants are worth
pinning here.

Runes modules (`*.svelte.ts`) are testable in node with the shim:

```js
globalThis.$state = value => value;
```

### 2. Component Contracts: Source and Rendered Markup

`<Component>.source.test.ts` reads source and asserts deliberate wiring or
CSS contracts: which query a template calls, which navigation states exist,
or which cell owns overflow. These assertions do not execute handlers.

- Named after the component, colocated (`Terminal.source.test.ts` next
  to `Terminal.svelte`; `App.source.test.ts` next to `src/App.svelte`).
- One component per file. A cross-component contract gets one file per
  component, each asserting that component's half.
- When one fails after an intentional change, update the assertion —
  the failure means the change must be deliberate, not that it's wrong.
- Prefer upgrading to a real unit test whenever the logic can move into
  an importable module — source regexes are a last resort, and each one
  should explain WHY the invariant matters.
- A source test reads files with Node's own API (`readdirSync`,
  `readFileSync`), never by spawning a host tool (`rg`, `grep`, `find`).
  The project declares no such tool, and the isolation runner rightly does
  not mount one: `harness.source.test.ts` shelled out to ripgrep and failed
  under isolation with `spawnSync rg ENOENT` (board #10, 2026-11-05). `git`
  is the exception, being the repository's own tool.

`<Component>.render.ts` compiles the real component through Vite SSR and
asserts its emitted markup (`Board.render.ts` was the first, as
`Board.render.test.ts`). A suite is a plain module of `test()` calls beside
its component that loads it through the ONE warm harness —
`const h = await renderHarness()` from `src/lib/test/ssr.ts`, then
`h.load('/src/lib/hub/X.svelte')`, `h.render`, `h.fragment(html)` — and it is
collected by `src/lib/test/render.test.ts`, the tier's single process. Every
suite runs under `{ timeout: RENDER_TIMEOUT_MS }`; the harness installs the
one browser-like environment (a jsdom window), so a suite sets no globals
and closes nothing. Prefer it over source regexes for rendered branches and
attributes. SSR does not run client effects or event handlers; it cannot
establish timing, listener order or reactive behavior after a click.

**The render tier is one process with a measured budget** (board #178, lead
2026-09-12: in three review runs every render test — seven of them — timed
out at 60 s together while reruns passed; passing runs showed 35–42 s each).
Measured on this host (16 cores, load ~20) a render process paid, before its
one test could start: import jsdom 1.1 s CPU, import vite 0.3 s,
createServer 0.7–0.9 s, the component graph 1.9–2.6 s (56 of Feed's 80
modules are the svelte runtime, recompiled identically in every process),
render + parse 0.25 s — 5.1 s CPU per file, 44 s CPU for seven files that
ran 2.5–5.4 s alone and 8 s inside the parallel suite; a host at load 54
(leaked headless browsers) stretched that to 35–42 s, and 60 s was 1.5× the
typical, not a budget. The tier is now one process behind one warm server:
the fixed cost is paid once at import, outside any test's timer, and each
suite's timer sees only its own component files. After: 5.9 s wall / 9.8 s
CPU for the whole tier alone; inside the suite the slowest suites are Drawer
3.4 s (xterm through `noExternal`) and Board 2.6 s, the rest 0.04–0.5 s.
`RENDER_TYPICAL_MS` (4 s, that slowest typical) and `RENDER_TIMEOUT_MS`
(20 s, 5× it; the rule is ≥ 3×) are the harness's contract;
`harness.source.test.ts` pins the ratio, that no `*.render.test.ts` process
creeps back, that every `*.render.ts` is on the collector's list, uses the
harness, sets no literal timeout and reaches for neither vite nor jsdom.

**Two pipes have no common order but their arrival** (board #274): a test that asserts how a child's stdout and
stderr interleave in one log makes the child wait on the log (write the next piece once the previous one is in it),
never on a pause, which a loaded parent outlasts (`scripts/isolated.test.ts` "a recorded run").

**A test harness holds no fixed port** (board #177, lead 2026-09-12). Several
agents share this host, so two `pnpm test` runs at once — the launch checkout
and a worktree — are normal, not a mistake. They collided: every render and
mount case in one run timed out at 60 s behind "WebSocket server error: Port
24678 is already in use", and a rerun minutes later was green. Vite 6's
`createServer` in middleware mode opens its OWN http server for the HMR
websocket on the fixed default 24678 even with `server.hmr: false` — that
flag only stops the update messages; `server.ws: false` is what opens no
socket (Vite 6.4.2, `if (config.server.ws === false)`). The render tier
therefore obtains its one server from the ONE helper, `src/lib/test/ssr.ts`
(`ssrServer({ cacheDir, … })`: middleware mode, `hmr: false`, `ws: false`,
no port), and the mount tier builds without serving.
`src/lib/test/harness.source.test.ts` pins both and that `createServer(`
appears nowhere else under `src/` or `scripts/`. Proof: two concurrent
`pnpm test` runs on the fix are both green with 24678 never bound; with
`ws: false` removed the guard fails and a single render test binds the port.
The same holds for the Rust suite (board #476, 2026-10-28): two agents' Rust
gates ran at once and `tests/setup_cli.rs`'s gateway, told to listen on the
fixed port 19977, failed in the second with "Address already in use". A test
takes a free port from the OS (`std::net::TcpListener::bind("127.0.0.1:0")`,
then `local_addr()`), as every other integration test already did. That is
probe-then-release, not a lease held until the child binds: it removes the
certain collision of a fixed port; another process could still take the port
in between (two and three concurrent runs passed on the fix; two on main
reproduced the collision). `scripts/test-rust.test.ts` is a CONVENTION guard
for that shape, not a proof about every Rust spelling: it fails on two literal
forms — a loopback `host:N` (N of 1–5 digits, not 0) in a file under
`src-tauri/tests/`, and `bind("host:N")` / `bind(("host", N))` with a literal
N > 0 in any Rust source — and a self-test pins what its matcher catches and
lets through. A port passed through a constant or a variable, or written with
digit separators, is not seen; parsed or compared port values outside the
tests (fixtures) are not binds and are left alone.

### 3. Client Behavior: `<Component>.mount.test.ts`

Board #115 adds one helper, `src/lib/test/mount.ts`, for executing the real
Svelte client component under `node --test`. `compileMount(component,
mockedModules)` builds once; its `mount(context, options)` creates a fresh
jsdom window for each scenario. Module implementations in `options.modules`
match the declared module order. Keep fixtures and assertions beside the
component, not in a general mock framework.

- Compile client output with browser export conditions, not `ssrLoadModule`.
  The component and `mount`/`tick`/`flushSync`/`unmount` share one Svelte runtime.
- Execute only the trusted test bundle in `getInternalVMContext()` with
  `runScripts: outside-only`. Never assign `global.window` in Node or allow
  document scripts/resources to execute.
- Mock the RPC boundary with explicit responses or controlled promises.
  Replies are JSON-cloned into the client realm. Unknown exports, network
  calls and jsdom errors fail the fixture even if the component catches them.
- Compile before enabling Node's mock clock. `advance(ms)` advances timers;
  `flush()` settles Svelte and the queued rAF callbacks. Do not sleep for
  timing assertions or run active mounts concurrently in one test process.
- Always close the mount in `finally`: unmount, clear frames, close the
  window and reset timers. Cleanup is also registered with the test context.
  Fresh localStorage and a new realm prevent one scenario seeding the next.
- Vite uses `configFile:false`, `write:false` and a unique temporary
  `cacheDir`, removed after compilation. No listener, optimizer, live
  dev-server cache (`.vite/`), public assets or project `dist` is involved.
- Heavy packages (`pdfjs-dist`, Mermaid, highlight.js, KaTeX and xterm)
  are excluded at the test-build boundary; bare lazy package imports stay
  deferred. Attempting to use them fails explicitly. Never modify production
  components to make a fixture cheaper.
- A fixture may REPLACE a heavy package with a stand-in of its own, named by
  exact specifier (`compileMount(..., { standIns })`), for a static and a
  lazy `import()` alike (`test/tauri-stand-in.ts` records Files' Tauri plugin
  calls, board #474). The real package is
  still never bundled, and the stand-in paints nothing: it records calls.
  Two kinds of user: the Terminal fixtures (`Terminal.isolation.mount.test.ts`,
  #335 ③a, and their siblings: two real runtimes, a real Terminal bound to
  each, and `test/xterm-stand-in.ts` recording which terminal each frame
  reached) and `Files.upload.mount.test.ts` (#474: which upload path a
  gesture took, through `test/tauri-stand-in.ts`).
- `compileMount(..., { hoverCard: true })` mounts App's one
  `ui/HoverCard.svelte` beside the component, as App does, because a row's
  long-press card opens THERE, not inside the row's component (board #125).
  `test/press.ts` drives a finger on a coarse pointer (`coarse`,
  `holdAndRelease`, `popupText`); the `*.info-press.mount.test.ts` files
  and the #125 rows in their hosts' files use it. jsdom sends no
  compatibility mouse events, so focus after a real release is proven in
  Chromium, never here.

The initial proof is one `Hub.mount.test.ts` characterization: actual card
clicks select the recipient, defer its menu until 260ms, cancel a pending
menu when another card is clicked, and release the push subscription on
unmount. Three repeats of this same scenario reuse the bundle but not the DOM.
Its negative control removed the per-card guard and failed with `bob` where
the clicked recipient was `alice`.

**Scope:** this tier proves synthetic DOM event wiring, closures, reactive
updates, controlled async ordering, timers and cleanup. It does not prove
layout, sticky geometry, paint, browser navigation, native selection/IME,
clipboard/user activation or renderer output. jsdom has no layout engine;
the inert ResizeObserver and matchMedia defaults are environment fixtures,
not measured geometry. Use real Chromium for those claims.

**Measured cost** (2026-09-09, Node 22.23.2, Svelte 5.53.5, Vite 6.4.1,
jsdom 30.0.1, canonical npm lock): the initial all-dependency bundle took
21.38s with observed RSS around 1.4 GiB. Excluding heavy packages gave five
fresh-process runs at 7.56-7.88s wall time, including 5.13-5.45s compilation;
additional fresh-DOM repeats took 76-87ms, with 388-413 MiB peak RSS on Linux.
Each process had a fresh Vite cache; the OS page cache was not flushed.
Keep added cold-test cost within 10s and additional bundled scenarios below
500ms; remeasure before expanding the tier. These are budget evidence, not
flaky wall-clock assertions in the test.

## Rules

- New module → its `<module>.test.ts` lands in the same commit.
- Tests are TypeScript (`.test.ts`) — node executes them natively via
  type stripping, and `pnpm run check` verifies test code against the
  typed modules it exercises. Deliberately-partial test doubles are cast
  once at the boundary (`as unknown as X`) with a comment; don't build
  full fakes just to satisfy the checker.
- No test file without a clear subject; no subject with two test files of
  the same kind. A component may have source, SSR render and client-mount
  files: structure, emitted markup and executing behavior are different
  contracts. Use the cheapest tier that actually proves the claim.
- Every regression fix starts with a failing test that reproduces it.
- A test that proves "B waited for A's critical section" observes B INSIDE
  that section — from the test hook that holds it, after the pause that gives
  B time to get in — and asserts the observation after the call. It never
  asserts "B has not finished" once A's call has returned: the return is what
  releases B, so the assertion races B's wake-up and passes only when the
  asserting thread happens to run first. Reason: board #386 —
  `a_command_recorded_during_an_end_is_not_retired_by_it` failed once in a
  full gate and 36 of 640 runs (two loops of 8 parallel runners under ~2x CPU
  oversubscription), always at that late assertion; its sibling
  `an_end_racing_an_echo_waits_and_keeps_the_next_command` has the same shape
  and flakes too, less often: 0 of 320 runs in the first investigation, 2 of
  640 in the validator's own loop on the old code. The same fix covers it.
  Looping the one test under load can reproduce a suspected race and show a
  fix holds; #386 did it with 8 parallel runners and 96 busy-loop processes on
  a 48-core host (~2x oversubscription), before and after. That is the
  configuration of one investigation, not a default every race inquiry must
  fill a shared host with: keep it bounded in time, off the tmux server and
  state of the live system (the isolation rules above), and clean up the
  burners. A negative control that fails in such a run shows the test bites in
  that run, not under every load.
- A wait observes the SAME fact the next assertion reads. A fake that writes
  a file whose content is asserted writes it under another name and renames
  it into place, so a wait for its existence or count is a wait for its
  content. Reason: board #421, `a_nul_or_a_bang_in_a_typed_line_never_runs_as_shell_code`
  failed twice under load (at load ~246, and at ~210-240 in the #422 gate):
  `tasks() == 2` was observed, then `task(2)` read an empty file the dsh
  stand-in had created and not yet written.
  A fixed sleep is the same mistake with a clock: board #429,
  `two_empty_turns_before_a_nudge_send_exactly_one_for_the_latest` asserted a
  1 s stall timer's nudge after `sleep(3500 ms)` and read an empty log at load
  29. It now waits for the nudge (30 s bound) and then gives a second one a
  grace; a wait for something that must NOT happen can only miss, never flake.
  The rule is PINNED (board #142): `sleep_pin_tests::no_new_unexplained_sleep_lands_in_src_tauri`
  reads every `.rs` file under `src-tauri`, production included, as ONE text (not line by line,
  #142 round 2) for a sleep call: the word, then any run of whitespace over any number of lines,
  then a parenthesis; an import that renames the function (the word, whitespace, `as`,
  whitespace) is refused outright. The line in a message and for the marker is computed from the
  match's offset. Each call carries `// wait: <the fact it waits for>` or `// grace:
  <what must not happen meanwhile>`, the reason at least three words, on its line or on a comment
  line just above, or is counted in the test's `BASELINE` (one row per
  file, production rows labelled). A new unmarked sleep fails with its file and line; a row whose
  file has more fails; a row whose file has fewer fails until it is LOWERED, so the baseline only
  shrinks: replace a sleep with `crate::test_wait::until(what, within, fact)` (the one bounded wait:
  it re-reads the fact and at its deadline fails saying what it waited for) or mark it, then lower
  the row. The scan is text, not a parser: a comment that names a sleep is counted too (a visible
  red, never a hidden sleep; the pin's own fixtures are assembled from its `word()`, so its file
  has no row). Accepted limits, none writable by accident: a comment between the word and the
  parenthesis or the `as`, a function pointer to it, and a macro that hides the call. Also outside
  the grammar (reviewer's confirming review, #142 note 44): a timed primitive that is not spelled
  with that word (`sleep_until`, `park_timeout`); none exists in the tree at 2bb411f7, and
  `recv_timeout` / `wait_timeout` wait for a fact, so there is nothing to count. The rows
  follow the code: a move-only commit that takes code to a sibling `*_tests.rs` moves its count
  to the new file's row, the sum unchanged. What the pin is: a syntactic count ratchet inside
  that grammar. What it is not (reviewer, #142 note 31): proof that a marker's reason is true,
  or that the calls a row counts are the same ones it counted before; a reviewer still reads
  each new marker. Nor does it see a change that edits the source AND its row (that is how #142
  round 1 raised the pin's own row 2 -> 3): `node scripts/baseline-contract.mjs <base> [<tip>]`
  (board #159) compares the two versions' tables, and every change that touches `BASELINE` runs
  it against `main` before its handoff. An existing row that rises breaks it whatever the total;
  a lowered, unchanged or removed row is kept; a new row (a move) is accepted only while the
  total does not rise. It also reports the `cfg(test)` statics in production files at both
  versions. Exit codes: 0 the contract holds, 1 it is broken, 2 cannot tell (no git, an
  unreadable ref, a missing, unterminated or malformed table, a duplicate row), which is never a
  pass. An empty table, its start and end present with zero rows, is every row removed: exit 0
  (ruling B5c-1; the table is empty since #159 B5c, and the pin alone keeps a new unmarked sleep out).
  Since board #231 the script reads a LIST of pins in this one table form, `PINS`: the sleep
  pin's `sleep_pin_tests.rs` and the printed-skip pin's `skip_pin_tests.rs`, each judged on its
  own under a `== <pin>` line, and any broken one breaks the run (a row that rises in the second
  while its total falls is red, by that pin). Every pin is required at the tip and the sleep pin
  at the base too: a missing one is exit 2, so 'nothing to judge' is never a success (ruling
  231-2, note 46, from validator-2's measured regression on the first build). Only the skip pin
  may be absent at the base, as its introduction (`since: '#231'`): the tip's table is then its
  start, said by its name.
  The same holds for every test WITNESS, gate and helper, not only this script: one that cannot
  observe fails by name and never answers success (#159 retro: B0's main guard exited 0 on a path
  with a space, B3's fixture watchdog expired into the success path, B5c's `exited()` counted an
  unreadable process as gone; each was found by feeding the helper its uncertain input).
  A marker, a derivation or a stated purpose is read against the code and history it names, never
  for its form (B1's six markers; B5c's carried bound, recomputed from main and found wrong); a
  kept fixture timing states a purpose the test MAKES true, checked by a control before it is
  marked (#159 B5a `dispatch.rs`, B5b the dsh plugin's inter-chunk timer); and a poll that replaces
  a sleep keeps every fact the sleep asserted, including the upper bound it set on the thing
  waited for (B5c `wakes.rs`: the first poll passed a wake fired 5 s late).
  Before treating a readiness site as a race, MEASURE whether its fixed beat carries the order:
  delay the worker and see the test go red on the old code. In agent_notifications.rs (#159 B3)
  none did; the synchronous record and the rig's own settle carried it, and the beats were only
  waits to classify. A wait for a negative (something must not happen) first
  waits for the positive fact that makes it mean something (the worker has started, reached its
  door, finished), through a `cfg(test)` seam where none exists. On a `cat` pane, the absence of
  a SYNCHRONOUS write that has returned needs no grace: `crate::test_wait::fenced(target)` types a
  unique fence line and waits for its echo and its copy, and the pane shows its input in write
  order, so every earlier write has been shown by then (#159 B4; a writer that may still type
  later, a watcher or a thread, is not covered; an echo-off pane uses `fenced_showing(target, 1)`, a test's fake CLI that reads the pane
  `fenced_submitted`; a shell line that must not RUN needs an execution fence, a `touch` typed
  after it and waited for, because an echo shows a line without running it, #159 B5a; a managed
  dsh zsh's is `dsh::tests::ran_fence`, a `!touch` line, #159 B5b). A fixture hold that must
  outlast a deadline is made indefinite (`std::future::pending()`), never timed against it (#159 B5b).
  It proves ORDER, not RETENTION (ruling B4-2): the absence is complete only while the capture
  still holds every line written since the witness. A phased test's witness covers
  its next OPERATION, not only its next assertion (reviewer, #142 notes 31 and 40): where "no new
  work" is followed by a restart, wait for the owned lifecycle to END (readiness: the flight's
  slot is empty); a preparation counter plus a grace cannot prove that it ended. A shell-prompt
  prerequisite uses the existing `tmux::wait_for_shell_on` on the exact pane: a pane whose
  current command reads `sh` may be the running script, not a shell at its prompt (#142 note
  14: ten red repeats). Reason: #136 and #140 each shipped a fixed sleep standing for "the
  fork / the thread has happened" that passed on unfixed code; 382 unmarked sleep lines were
  counted when the pin was first written, 374 remained when it merged (their batches: #159).
  An ORDER the test means is made, never raced, FIXTURES included (a pipe's capacity, a FIFO, a
  witness file; never a scheduler assumption: #159 B2's `sleep 1` before a paint, B5a's timed
  split head, B5c's due one second ahead of a floored clock): board #140, the same test
  failed 1 in 20 isolated runs because the timer's first look could land
  between its prompt and its second empty end, answer Gone and exit (forced
  through the seam, 5 of 5 red). The timer's first look now waits for both
  ends (`stalls::FIRST_LOOK`, a test-only gate on the timer's thread).
  How a writer's bytes fall into a reader's `read()` calls is scheduling,
  not behaviour: the tmux key probes (`main.rs` t08/t09) assert on their
  reads concatenated into one byte stream (`probe_reads`), waited for; even
  the ESC + C0 bytes of a Ctrl+Alt key are two adjacent bytes of that stream,
  never one read (a read boundary is not a key boundary, review P1). Reason:
  board #430 — t08 asserted a read `'ab'` and failed at load ~30 when `ab`
  and `\x03` arrived as one.
- A negative control proves its edit applied before its run counts: the
  control shows the diff it ran with (or asserts the edited line is there),
  then runs. Reason: board #136, a `sed` that matched nothing left the
  "unlock disabled" control running the unchanged tip; a green control from
  it would have proved nothing (builder-2 caught it and redid the run).
- A finding from fault injection says how the fault is reached WITHOUT the
  injection (the caller, the input, the timing); when that cannot be shown
  it is reported as an observation, not a finding, and holds nothing.
  Reason: board #136, an injected `EINTR` on a one-byte write to an empty
  single-writer pipe was held as P1 for an hour; the kernel source showed
  the path is reachable only when the write must wait, which that pipe never
  does (validator-2 withdrew it on that evidence).
- An asynchronous operation whose answer must belong to the gesture that
  asked (code-quality.md § 1, captured identity) ships with a DOOR TABLE:
  one table test of every door that makes the answer stale (another request,
  a navigation, a file, project, server or scope change in BOTH directions,
  unmount, and the owner changing in the same update as a new request) ×
  every await boundary of the operation (its FIRST await and each later
  one), with the answer deferred past each; a stale answer requests nothing
  and writes nothing, and a door someone adds later has a row to be listed
  in. Reason: board #144, where one rule took five rounds: a predicate read
  at answer time, then a token taken after the first await, then the
  mount-arrival and the same-update owner change, each found by the
  verifier's next table (`Files.path-find.mount.test.ts` holds both tables
  now; validator-2's pre-stat and owner-arrival probes were the model).
  The table WALKS THIS LIST (board #150, where a table that named the
  concept but not the kinds grew by one finding per round): (a) the
  person's newer intent under the same owner: another request of the same
  kind, a create or New form, Back, Escape, Cancel, a view switch, a
  navigation; (b) an owner change in EACH direction (server, scope
  eligibility, project), away and away-and-back; (c) unmount; each × the
  operation's first await and every later one, for a late answer AND a late
  error; and the request that arrives together with its new owner, in both
  effect orders, which must NOT be retired. Not a door: another operation's
  own completion (the app returning to a list after a save or a delete): the
  pending request is still the last thing the person asked for and lands
  (#150 ruling 35), unless that completion removed the request's own
  target (a delete of the very issue being opened retires it, #152). A door that goes through a SHARED helper is covered by
  that helper's rows plus a source pin binding the action to the helper;
  only a door with its own code path needs its own row (#150 ruling 33).
  The one identity mechanism is `core/owned-token.ts` (begin for an owner,
  own on an owner change, retire); a predicate read at answer time is not
  one.
  The FIRST handoff of such an operation carries its host's DOOR INVENTORY
  (board #151, where the kinds were known and the table still grew by one
  missed door per round): every action of that host that changes what its
  pane shows, found from the state it writes (the view, the folder, the
  open file, a mode, a toolbar view), each marked 'retires in its first
  synchronous beat, before any await' or 'does not change the pane'. The
  table is built from that list, and the verifier reads the list against
  the source (#151 note 40 is the model).
- A job that starts several requests (a Board attachment's stage, #160) is
  tested by its WHOLE ordered trace, not by its last request: the fixture
  records every request the job starts and its local steps as witnesses,
  and each row holds one awaited answer, retires the job while it is out,
  and asserts the exact trace at retirement (the boundary was reached,
  nothing past it started) and after the answer, for a success and an error
  answer. The invariant is no SUBSEQUENT own request: a request already in
  flight completes (the check is made before a request starts); a file's
  transfer already begun is cancelled by its own mechanism (#158), and the
  uploads folder's own `.gitignore` transfer, once begun, is never cancelled
  and runs to its end; so the
  table does not prove cancellation. Each request site has a row, a source
  pin binds every awaited request to the one liveness writer, and each
  site's guard, removed in turn, reddens its rows. The one exception is the
  guard before the stage's `mkdir`: no retirement can precede it (the job is
  born live in the same task, with no await before it), so removing it
  reddens nothing, and the pin's allow-list names it with that reason.
  Reason: #148 round 3
  passed a table that checked only that no final image upload began, while
  a retired job still sent a recovery `fs_stat`. Model:
  `src/lib/hub/Board.drafts-retire.mount.test.ts`.
- A test that feeds a child's stdin writes only what that child reads. Where
  the child rightly exits before reading (the hook helper with no pane, or an
  inbox `mktemp` cannot write into), the test lets it exit, tolerates the
  broken pipe of a late write, and asserts the exit code alone. Reason: board
  #428 — `the_helpers_exit_is_a_receipt_only_for_a_numbered_producer` wrote
  unconditionally and got EPIPE in 1 of 20 runs writing at once and 20 of 20
  after a 0.2 s delay (validator, #425 gate).
- A rig cleans up only what has stopped writing, and forgets what it put in
  the shared store. `kill-session` returns before the pane's processes have
  exited, and a dying shell still writes its state files, so `DshRig`'s drop
  removes the workspace only once the pane's process session — the pane pid
  taken at start, verified as its session's leader — is OBSERVED gone
  (`pgrep -s` exits 1; SIGKILL to that session only, after 5 s). A failed
  observation (`pgrep` missing or exiting 2, no pane pid at start) or a
  session still alive after the SIGKILL is not gone: the drop keeps the
  workspace and prints one `DshRig cleanup incomplete: …` line (review P1-B).
  It deletes the project row it adopted into the per-process test store in
  every case. Reason: board #421 — at load ~105-246 the old drop
  left `/tmp/tmm-dsh-e2e-…/.tmm/agents/d1/` half-removed (`ready`, `seq`,
  `.zsh_history` rewritten by the dying shell, no `launch.json`) with its row
  still in the store, and four `live_config` tests plus a `hub_rpc` test that
  walk every project failed on "d1 (not confirmed) … it has no launch
  recipe". `a_dropped_rig_leaves_no_workspace_and_no_project_row` pins the
  clean path, `a_rig_drop_settles_only_on_an_observed_gone` and
  `a_rig_drop_keeps_its_workspace_unless_its_processes_are_gone` the rest,
  and `a_pgrep_that_cannot_answer_is_unknown` the `pgrep` mapping itself (a
  missing program and one exiting 2, run for real: an injected observer pins
  nothing about the mapping, validator C6/C7).
  The settle fixture runs its budget on a simulated clock (`RigClock`) with
  observations that each take 120 ms of real time: on the wall clock, a
  writer that ends inside the 150 ms budget was killed whenever the host
  scheduled the test late (review P2).
- Rust tests never see the operator's `~/.config/tmux-mobile`. Under
  `cfg(test)` the lib's `config::dirs_next()` is ONE empty temp directory
  per test process (`/tmp/tmm-config-test-<pid>`), so every
  `config_dir()` consumer (config.toml, AGENTS.md, the hooks helper,
  skills-cache, the default state.db) reads defaults and writes scratch;
  a test cannot forget to isolate itself. Integration test crates build
  the lib without `cfg(test)` and point `XDG_CONFIG_HOME` — the app's one
  config-dir override — at a temp dir once per process
  (`isolate_config_dir` in `tests/concurrent_rpc.rs`). A test that WRITES
  a config file uses its own subdirectory, never the shared root. Reason:
  board #216 (2026-09-20) — the live `kiro_engine = "v3"` turned three
  v2-default assertions red on every branch, and earlier the spawn tests
  had pointed the whole process at the real `state.db`.
- A Rust test's tmux sessions and scratch paths are named for its process,
  because every cargo run on the host shares one tmux server and one temp
  dir: a fixed name let a second run kill, reuse or delete the first run's
  session or directory mid-test, and a leaked `tmm-test-share-a` was
  auto-adopted by the live server as a project. Two mechanisms, by lifetime:
  - One test's session or directory: `tmux::Scratch::new(tag)` in the lib
    (sessions `tmm-test-<tag>-<pid>-<part>`, directory
    `<temp>/tmm-test-<tag>-<pid>`), `TestSession` in `main.rs`
    (`_tmux_mobile_test_<pid>_<test>`). The guard is taken before anything
    exists and kills and removes on drop, also on panic (the #251 rule).
    A test that starts its session with a raw `tmux new-session` takes the
    same kind of guard (`KillOnDrop` in `server/hub_rpc.rs`) IMMEDIATELY after
    it succeeds, before any other step that can fail (a `new-window`, an
    `adopt`), never a trailing `kill-session`: a failed assertion skips the trailing
    line, and four `tmm-note-*` sessions were killed by hand on 2026-11-06
    (board #61; measured with a forced panic in
    `a_notified_note_announces_once_and_leaves_the_flagless_note_alone`: one
    session left before the guard, none after; the three other unguarded
    `hub_rpc` tests, board-reply, stop and clean-start, left three before
    and none after). No `hub_rpc` test ends with a trailing `kill-session`.
    Round 2 (validator's LD_PRELOAD fixture failing only that test's
    `new-window` spawn): the notify test and `a_ship_reaches…` took the
    guard after their `new-window` and left one session each; with the guard
    first, none.
  - A directory held for the whole process (the test store, the config
    dir, the kimi/codex homes, the integration crate's config dir, the symlink
    fixtures):
    `config::fresh_process_dir(prefix)`. It has no drop, so it is reclaimed
    at the door: each run first removes every `<prefix>-<pid>` whose
    process is gone, then creates its own.
  - A per-test directory the test does not remove itself (a declared
    project's workspace, a review fixture, a sibling "outside" path):
    `config::test_scratch(name)`, a path `<root>/<name>-<uuid>` inside this
    process's ONE `fresh_process_dir("tmm-scratch")`, so it goes with that
    root at the next run's door. It creates nothing; the test creates,
    canonicalizes or removes as before. A file path takes
    `.with_extension(…)` on it (a probe script, a socket, a log). Never a
    bare `std::env::temp_dir()` in test code, and in production only at a
    declared site: `config::tests::test_code_takes_temp_space_from_the_one_mechanism`
    (rule, reader and rows in `src-tauri/src/temp_dir_pin_tests.rs`) reads
    every `.rs` file under src-tauri (all but `target/` and dot
    directories: `src`, `tests`, `build.rs`) WHOLE, with no
    test-or-production reading, through the sleep pin's reader (one text,
    no lexer; a call is the word as a whole identifier, any whitespace,
    then a parenthesis). Every call carries `// temp-dir: allow` and a
    reason of at least three words, on its line or on a comment line just
    above; a renaming import is refused by name and can never be marked;
    the number of marked calls is held exactly, one per call, so a new
    declared site or a removed one changes a number in review. There are
    five: `fresh_process_dir`'s root and its reclaim test (`config.rs`),
    the private-socket guard and its message (`tmux/test_support.rs`,
    moved out of `tmux.rs` by #220), and production's one other use, the
    readiness probe's private 0700 directory removed on drop
    (`backends/readiness.rs`). Before board #303 the pin read test code
    from cfg(test) items, so a file mounted under cfg(test) by a `#[path]`
    in its parent was read as production and its bare call passed
    (`projects/delivery/tests/too_long_tests.rs`, moved to `test_scratch`).
    NAMED LIMITS: the reader's own (a function taken as a value or a pointer
    and called later; a macro that hides the call; the grammar reads no
    comment inside a spelling: a comment between the word and the
    parenthesis, or on either side of an import's `as`, hides that
    occurrence; marker text inside a string on the call's own line; the
    word's boundary is ASCII, so a non-ASCII letter next to the word does
    not join it and such an identifier is counted, a false red; a mention in
    call form inside a comment or a string is counted, a visible red); a
    renaming import is refused in the reader's spelling (the word,
    whitespace, `as`, whitespace); two marked calls exchanged for two others
    hold the number (each declares its reason beside the code); a quoted
    `/tmp` path or a `TMPDIR` read is not seen (the one known test site of
    that kind, `server/local_socket.rs`'s `t440-*` root, takes its directory
    from `config::test_scratch` since #308: its longest bound socket path is
    62 bytes plus `TMPDIR`'s length with a 7-digit pid (derived: the bind was
    measured at 63 bytes under `/tmp` with a 4-digit pid, validator on #308), so
    a `TMPDIR` over 45 bytes fails those rows at bind). Outside the walk: a file that is not `.rs`, and
    anything under `target/` or a dot directory (a doctest IS read: a call
    in its text is counted). The marker is its text and then a space, so
    `allowance` is not it. The suffix is 12 hex digits, not a full uuid,
    because some of these paths are tmux sockets and a Unix socket path is
    capped near 108 bytes.
  Reason: board #265 (t06 flaked during #264) and #268 (the lib tests #265
  missed; validator 15:30, the per-process store dir grew by one per run).
  A passing full `pnpm run test:rust` leaves nothing in the temp dir but one
  `fresh_process_dir` per prefix (board #269, measured by diffing `/tmp`
  across a run: `tmm-gp-*` and `tmm-spawn-codex-*` had grown by one per run,
  ~130 each, and the symlink fixtures used fixed names). Board #500
  (2026-11-02) found that rule broken again: one full run with an empty
  private `TMPDIR` left 216 entries, ~180 of them per-test directories
  joined straight onto `temp_dir()` (`tmm-r2-*` 115, `tmm-review*` 30,
  `tmm-root-*` 13, `tmm-handoff-ws-*` 9, `tmm-dl-*` 1), and the host had
  ~2400 `tmm-*` entries. Measure it the same way: run the suite with
  `TMPDIR` set to an empty directory and list what is left.
- **No suite test runs a host agent CLI or reads the real user's CLI
  config** (board #515). Where production code asks a CLI or a user file,
  the `#[cfg(test)]` twin of that door points at a per-process stand-in:
  `kiro::models_cli()` is a `kiro-cli` written into
  `fresh_process_dir("tmm-kiro-cli")` that answers only
  `chat --list-models -f json` with a fixed catalogue (`auto`,
  `claude-sonnet-4.5`, `claude-haiku-4.5`); `kimi_user_home()`,
  `grok_user_home()`, `codex_user_home()` and `claude_user_settings()`
  (`shared.rs`) are per-process temp paths. So a test
  that needs the CLI's answer RUNS and can fail in every environment,
  never `return`s early on "CLI unavailable". Before this, two model-list
  tests ran the host `kiro-cli` in a bare `cargo test` (builder-2, #511:
  it touches the real kiro state) and skipped silently inside the isolated
  runner, where no `kiro-cli` is on PATH (kiro, 2026-11-04, main 302bfd8a:
  both printed "kiro-cli unavailable" and passed). `grok models` has the
  same shape, but a search of the suite (kiro, 2026-11-04) found no grok
  definition that saves a model, and an empty model is never validated.

## Current source-contract inventory

| File | Pins |
|------|------|
| `src/App.source.test.ts` | notification refresh on every connect path; terminal nav/page-layer structure |
| `projects/Projects.source.test.ts` | Terminal Projects consumes the same conversation-first update clock/formatter as Chat |
| `sessions/Sessions.source.test.ts` | notification-state import wiring |
| `sessions/PanePicker.source.test.ts` | Team-dot suppression in the picker; it is a fixed popover placed from its opener with the shared dismissal set |
| `terminal/Terminal.source.test.ts` | Terminal chrome uses only Team-filtered queries |
| `team/Team.source.test.ts` | roster chip wrap/overflow CSS contract; the composer's Enter rule; the team switcher is the shared ContextMenu and names teams by project |
| `team/TeamTemplates.source.test.ts` | the phone's template picker is `ui/Select`, never a hand-rolled panel |
| `ui/tokens.source.test.ts` | one type scale: no raw px font-size outside the listed exceptions |
| `ui/confirm.source.test.ts` | every destructive verb goes through the shared confirmation |
| `hub/Hub.source.test.ts` | room/paging/send coordination, the narrow component boundaries and capture-listener order |
| `hub/Feed.source.test.ts` | a tool-lane row is one line (`nowrap`, never `pre`), the argument is never truncated (the lane pans instead), the row cap stays expressed in rows, and reading geometry stays in the one Feed |
| `ui/sidebar.source.test.ts` | one sidebar box: a section header takes its padding and type from `.side-h`, and `.side-h`/`.side-row` keep the same 10px inset |
| `ui/statusdot.source.test.ts` | the running cue: `--status-sleep` stays achromatic, `.live-dot` is defined once in app.css (halo + `dot-breathe` scale, never an opacity fade) and stills under reduced motion, and no component re-implements it |
| `ui/InstallPrompt.source.test.ts` | the PWA install banner fits the window (viewport width, content wraps) and the space it takes is measured at runtime and published as `--install-reserve`, never a literal; the connect page scroller ends above it |
| `app/Settings.source.test.ts` | the connect page is its own vertical scroller (`min-height: 0` + `overflow-y: auto`, no sideways scroll) and the card centres with auto margins, never `align-items: center` |
| `app/preferences.source.test.ts` | Settings embeds the real AgentsPage (never a copy), the category exists only where Agents is not a page, back peels the embedded page first, one head at a time |
| `files/Files.source.test.ts` | back retraces the user's steps; drag-drop uploads into the current directory; markdown preview goes through the ONE safe renderer (never a bare `marked.parse`); heavy preview libraries load on first use; the lined preview is capped |
| `files/DirPicker.source.test.ts` | ONE directory picker under `src/lib` (rule 6); the newest listing wins; it can create the folder it picks |
| `hub/Board.source.test.ts` | the issue detail is a draft (explicit save, guarded exits), assignment is one dispatch, the layout hierarchy, sidebar order, notes as a timeline, columns scroll alone |
| `system/system.source.test.ts` | the vitals corner takes its transport by injection, polls low-frequency and stops while hidden, fails soft, wears tokens |
| `ui/totail.source.test.ts` | the to-tail atoms live in app.css once; both records wear the shared class |
| `ui/motion.source.test.ts` | the micro-motion vocabulary (motion.md): `.chev`/`.flip`, the three intro keyframes and `.state-ctl` live once in app.css on the two tempo tokens and still under reduced motion; `ui/motion.ts` mirrors the tokens; no component redefines an atom, imports `svelte/transition`, uses `animate:flip` without `moveMs()`, or runs an `infinite` loop without a reduced-motion rule |
| `ui/indicator.test.ts`, `ui/hover.test.ts` | the sliding indicator's box→variables mapping and the hover card's dwell/hop timing (pure halves of `ui/indicator.ts` / `ui/hover.ts`) |
| `ui/popover.source.test.ts` | every fixed popover (Select, ContextMenu, PanePicker) dismisses on an outside ancestor scroll but never on its own list scrolling |
