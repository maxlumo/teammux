# Development — commands, the dev loop, and build gotchas

Everything about RUNNING and BUILDING the project. Testing conventions are in `testing.md`; frontend coding rules in `frontend.md`; runtime configuration in `../reference/config.md`.

## Prerequisites and first run

- macOS or Linux with tmux; recommended `set-option -g history-limit 50000`.
- Rust toolchain and Node (version below).
- A WebKit webview for the desktop app (macOS has one; Linux needs
  `webkit2gtk-4.1`), or skip it with the headless build below.

```bash
pnpm install
pnpm run build:server           # the server and tmm, web UI embedded
ln -s "$PWD/src-tauri/target/release/tmm" ~/.local/bin/tmm   # or call it by path
tmm gateway                     # the backend, as a per-user background service
pnpm run dev:all                # Vite on :5173
```

The build puts `tmm` in `src-tauri/target/release`; nothing installs it on your
PATH, and the gateway service records the absolute path of the `tmm` that
installed it, so link the real file rather than copying it.

The first launch generates a token in `config.toml` in `~/.config/teammux/` (an install made before the rename keeps `~/.config/tmux-mobile/`).
Open `http://localhost:5173` on this machine; the connection field is pre-filled
with `ws://localhost:5173/ws`, because Vite proxies `/ws` and `/dl` to the
loopback-only Rust server. Only port 5173 needs to be reachable — and Vite
listens on the LOOPBACK only (board #393, see [The dev server](#the-dev-server-what-it-watches-and-a-lost-hmr-socket-393)):
to open it from another device on your network, start it with
`TEAMMUX_DEV_HOST=0.0.0.0 pnpm run dev:all` and open
`http://<your-machine-ip>:5173`, which then pre-fills `ws://<your-machine-ip>:5173/ws`.

**Environment variable names (board #472, phase B2).** The `TMUX_MOBILE_*` variables of these scripts are now `TEAMMUX_*` (`DEV_HOST`, `DEV_SERVER_PORT`, `DEV_WITH_SERVER`, `GATEWAY_TMM`). The old names are still read: alone they work and each prints one line, once per process, naming the variable (never its value); with both set and different the new one wins and the line says so; a provided new value that is invalid or empty is the new value's problem, never a silent return to the old one. `scripts/env-names.mjs` is the one rule; `TMM_*` are not renamed.

`tmm` is built next to the server binary and is on every managed agent's PATH.
From any shell:

```bash
tmm project create ~/work/my-app --name "My app"
tmm spawn claude --brief "Read docs/tenet.md, then fix the failing test in src/lib/core."
tmm log -f
```

## Node and Package Installation

Development tests require Node `^22.22.2 || ^24.15.0 || >=26.0.0`
since the jsdom 30 client-mount tier (board #115, 2026-09-09).
Verified here with Node 22.23.2. This is a development-tool prerequisite,
not a change to the browser runtime.

**pnpm is the one package manager** (owner, 2026-11-05: "都统一用pnpm吧";
board #33). `pnpm-lock.yaml` is canonical and tracked; `package.json` names
the version (`packageManager: pnpm@12.16.1`). Install with
`pnpm install --frozen-lockfile`, which refuses rather than re-resolve when the
lock and `package.json` disagree. Change a dependency with `pnpm add`/`pnpm
remove`, which rewrites the lock, and commit both. Do not upgrade unrelated
locked packages when adding a test dependency. `package-lock.json` is gone and
gitignored, so a stray `pnpm install` cannot leave a second, unread source of
versions.

The lock has two YAML documents (pnpm 12 with `packageManager` set): the
first pins pnpm itself (`packageManagerDependencies`, every platform's
`@pnpm/exe.*`), the second is the project. Readers of the lock use the project
document (`scripts/pnpm-lock.mjs`). A lock without the first document is
refused by `pnpm install --frozen-lockfile` ("Cannot update
packageManagerDependencies with frozen-lockfile"), so commit the lock pnpm
wrote, both documents.

**The supervised units after the switch (board #33, checked 2026-11-05).**
Both start with no tty and no prompt:
- the gateway unit runs `<repo>/src-tauri/target/release/tmm gateway start
  --service` directly and calls no package manager. Only `pnpm run
  gateway:update`, which a person or agent runs, builds through pnpm.
- the dev unit, `tmux-mobile-dev.service`, should run `pnpm run dev:all`
  instead of `npm run dev:all`. Measured from a worktree with `setsid pnpm run
  dev:all </dev/null`: Vite listened on 127.0.0.1:5173 and answered 200. The
  unit was not installed on this host at the time (`systemctl --user status`:
  not found), so its line is the owner's to change. Its `PATH` must reach
  `pnpm` (`~/.local/share/pnpm` here), and the launch checkout needs one
  `pnpm install --frozen-lockfile` before it starts.

`pnpm-workspace.yaml` holds the two settings that make that deterministic:
- `allowBuilds`: the dependencies whose install scripts run. They are
  exactly the lock's two: `esbuild` and `fsevents`, which is optional and
  macOS-only. Without the entry `pnpm install` stops with
  `ERR_PNPM_IGNORED_BUILDS` (measured, pnpm 12.16.1).
- `verifyDepsBeforeRun: error`: a `pnpm run` whose `node_modules` does not
  match the lock stops and says so. pnpm's default re-installs first.

**The incident behind both.** 2026-11-05, before the switch, the owner's shell
aliased `npm` to `pnpm`. pnpm ignored `package-lock.json` and resolved newer
versions within the ranges (`@tauri-apps/api` 2.12.4, vite 6.4.5), and it
re-installed before every `run`, overwriting a real-npm install. An
untracked, gitignored `pnpm-lock.yaml` in the launch checkout kept those
versions alive. `tauri android build` then refused: "Found version
mismatched Tauri packages" (the crate is tauri 2.10.2).

**The conversion.** `pnpm import` from `package-lock.json` deduped
`@tauri-apps/api` to 2.11.1. The lock had pinned the root copy at 2.10.1 and
the plugins' nested copies at 2.11.1. `package.json` therefore pins
`@tauri-apps/api` EXACTLY at 2.10.1, the constraint the crate imposes. After
that, all 302 resolved packages and their integrity hashes equal
package-lock's. `scripts/tauri-versions.test.ts` pins every `@tauri-apps/*`
to its crate's major.minor in `src-tauri/Cargo.lock`, so a bump on either
side fails in `pnpm test`, not at the APK build.

When changing dependencies in a worktree, use that worktree's own
`node_modules`, not a symlink into the live checkout: installation must not
rewrite the running Vite optimizer's dependency tree. The client-mount
helper also uses its own disposable build cache and never starts another
dev server; see [testing.md](testing.md#3-client-behavior-componentmounttestts).

**A dependency change merges only after the live main checkout has the
dependency installed, with the owner's OK.** This covers a new or changed
entry in `package.json` (and its lock) and in the Cargo dependencies. The
live checkout's `node_modules` is what the supervised dev Vite on :5173
serves, and what `gateway:update`'s `vite build` uses, so a dependency
that is in the branch but not installed there breaks both at once: the dev
app gets a 500 on the import and does not load, and `gateway:update`
refuses to build and leaves the gateway on the previous version. A green
gate in a worktree proves nothing about it, because the worktree ran its
own install. Incident (10-16): #403 added `qr` 0.7.2, passed review and
validation, was merged as 9845e69f, broke :5173 at once, and was reverted
as 39dd125e until the owner approves the install; #392's `css-tree` was
caught before its merge by a read-only check of the live checkout. The
review of a dependency change names the exact install step for that
checkout (`pnpm install --frozen-lockfile` after the merge, which rewrites
`node_modules` and needs the dev server restarted), and the owner runs it or
approves it before the merge.

## Commands

```bash
pnpm run dev:all         # one :5173 (loopback unless TEAMMUX_DEV_HOST says otherwise); proxies /ws + /dl to the gateway
pnpm run dev             # Vite dev server only (web UI on 127.0.0.1:5173; TEAMMUX_DEV_HOST=0.0.0.0 for the LAN)
pnpm run gateway:update  # rebuild; restart the gateway if it is not running these bytes
pnpm run dev:server:watch # standalone WS server; rebuild/restart on Rust changes
pnpm run tauri:dev       # Desktop app + WS server (dev mode)
pnpm run tauri:dev:release # Release-mode desktop app + WS server
pnpm run build:mac       # macOS .app + .dmg
pnpm run build:android   # Android APK (aarch64)
pnpm test                # Frontend + dev-script tests (node --test; see docs/conventions/testing.md)
pnpm run check           # svelte-check: type-checks .ts/.svelte.ts/.svelte files
pnpm run check:android   # cargo check of the Rust lib for the phone (aarch64-linux-android); every src-tauri change
pnpm run check:mac       # cargo check --tests for aarch64-apple-darwin, both feature sets, in the isolated runner; every src-tauri change
pnpm run test:browser    # the editor's save result measured in a pinned headless Chrome, in the isolated runner; every merge, and every AgentsPage/CSS change (testing.md § test:browser)
pnpm run build:server    # web UI (vite build) + server + tmm with it embedded (embed-ui), no webview needed (release)
pnpm run release         # the release assets of THIS commit into temp/release/<tag>/ (board #232); publishes nothing
pnpm run dev:server     # standalone WS server (pair with `pnpm run dev`)
pnpm run test:rust       # Rust tests, sequential (needs tmux running)
```

Run Tauri through these project scripts. Do not use `pnpx tauri`: `pnpx` is
`pnpm dlx` and downloads the unrelated `tauri` package instead of invoking the
installed `@tauri-apps/cli`. Release mode is the `--release` option, not a
positional `release` argument.

On a memory-constrained machine, lower Cargo concurrency per invocation without
changing the project default:
`CARGO_BUILD_JOBS=2 pnpm run tauri:dev:release`.

### The Apple-target check (`check:mac`, board #143)

`pnpm run check:mac` (`scripts/mac-check.mjs`) runs
`cargo check --tests --target aarch64-apple-darwin` twice, for the default
features (the Mac app) and for `--no-default-features` (the server and `tmm`),
inside `scripts/isolated.mjs` with no network. What it checks and what it does
not is in [testing.md](testing.md). It needs two prepared sets, which its first
step makes on the host when they are missing (a download, no build, no test):

- **the Apple std** for this rustc: `rust-std-<release>-aarch64-apple-darwin.tar.xz`
  from `static.rust-lang.org`, its sha256 checked against that release's channel
  manifest, which must name this rustc's commit; about 146 MB unpacked. It is
  never installed with `rustup target add`: inside the runner a sysroot in
  `/tmp` links the toolchain's own host rustlib and this one, and cargo passes it
  as `--sysroot` to target crates only.
- **the crates of this `Cargo.lock`**: `cargo vendor --locked`, every platform,
  about 1.1 GB, because the host's crate cache lacks the mac-only crates. Its
  downloads go to a private `CARGO_HOME` beside the stage, removed after;
  nothing is written under `~/.cargo` or `~/.rustup`.

They live in `<checkout>/temp/mac-check/`, or in the directory
`TEAMMUX_MAC_CHECK_DIR` names (absolute), so that one host keeps one copy for
all its worktrees; on this host the team uses
`TEAMMUX_MAC_CHECK_DIR=/opt/dlami/nvme/work/teammux/mac-check` (leader, #143
note 4). Each set is named by what it was made from (`std-<release>-<commit>-…`,
`vendor-<sha256 of Cargo.lock>`), filled in a `.stage-*` beside its name,
renamed in, and never changed afterwards: another rustc or lock file is another
set, so a shared copy is never stale, and two preparers racing end with one
whole set. Each set carries a RECEIPT (`.teammux-prepared-set`: its kind and its own name),
written in the stage before the rename, and the runner mounts only a directory whose receipt names
it (testing.md). The names carry the set format (`std2-…`, `vendor2-…`): sets from before the
receipt (`std-…`, `vendor-…`) are never used or written into; a new name is prepared beside them.
Old sets are not removed by the script, so the shared directory grows by one vendor set (about
1.1 GB) per `Cargo.lock` and one std set (146 MB) per rustc. Remove the ones no checkout uses,
with nothing running: LIST the directory first, written out (the default `<checkout>/temp/mac-check`,
or the shared one), compare it with `pnpm run check:mac`'s `using …` lines, then remove each unused
set by its FULL name; never a glob and never a bare optional variable (validator-2, #143 note 32:
`"$TEAMMUX_MAC_CHECK_DIR"/std-*` expands to `/std-*` when the variable is unset, the supported
default). A removed current set is simply prepared again. On this host, for example:

```bash
ls -l /opt/dlami/nvme/work/teammux/mac-check
rm -rf -- /opt/dlami/nvme/work/teammux/mac-check/vendor-27bbc62c529f861d
```

Both sets are mounted read-only in the runner (`isolated.mjs --ro <dir>`), each at its real path: the runner resolves it once and refuses one that is inside or contains what it hides (testing.md), and `check:mac` hands the check inside the same real paths, so a `TEAMMUX_MAC_CHECK_DIR` that is a symlink works. With a set
missing and no network it refuses, naming the set and the URL; it never skips.
cargo runs with `--jobs 2`, the host's rule for a build with no assertions
(testing.md § Host capacity), so it holds no heavy slot and does not wait for the
load. The measured times are on #143.

### Headless build (server + CLI, no webview)

```bash
pnpm run build:server    # vite build, then server + tmm (embed-ui), release
pnpm run dev:all         # Vite alone (the recommended browser dev loop)
pnpm run gateway:update  # rebuild; restart the gateway if it is not running these bytes
pnpm run dev:server:watch # watched server only; pair with `pnpm run dev`
pnpm run dev:server     # one-shot server only; pair with `pnpm run dev`
pnpm run test:rust       # the Rust tests
```

**On this dev host both halves are supervised — do not restart either.** Since
board #343 the design is two units with one job each; the owner performs the
switch himself with the runbook below, so until he has, this host still runs
the single old chain (unit → `dev-stack.mjs` → `dev-server-watch.sh` →
`server`) and `tmm gateway status` still says the service is not installed.

The two units, after the switch:

- **the backend** is the gateway, `tmux-mobile-gateway.service`, installed by
  `tmm gateway install` and running `<repo>/src-tauri/target/release/tmm
  gateway start --service` (board #323). It reads `config.toml` ALONE, so the
  port and the listen address live there and nowhere else. Its unit carries
  `KillMode=process` and `OOMPolicy=continue` (#350, #438): a kernel OOM kill of
  a pane's process ends that process, not the gateway; the unit's cgroup holds
  every pane (by process inheritance), so its memory figure is theirs. It is rebuilt and
  restarted by `pnpm run gateway:update`, never by a file watcher.
- **the frontend** is the systemd user unit `tmux-mobile-dev.service`
  (`Restart=always`) → `scripts/dev-stack.mjs` (`pnpm run dev:all`) → vite on
  :5173, which proxies `/ws` and `/dl` to the gateway. Vite serves from disk,
  so a frontend edit needs a browser reload, not a restart.

Neither is a `tmm task` (verified with `ps` and `systemctl --user status`,
2026-09-29, board #282); starting one as a task would run a SECOND backend
beside the first. Restarting a unit is the owner's call, which he makes
himself; a reviewer or an issue never does it.

`pnpm run dev:all` therefore preflights :5173 only. The server port is held for
good by the installed gateway, and the old `dev` preflight (both ports) would
have refused to start the frontend at all.

The switch itself — for this host and any machine still on the old chain — is
the runbook in [§ Switching a dev host to the gateway](#switching-a-dev-host-to-the-gateway) below
(it lived in install.md until board #216 made INSTALL.md the one install guide).

**The watcher is still there, for a machine with no gateway**:
`TEAMMUX_DEV_WITH_SERVER=1 pnpm run dev:all` puts
`scripts/dev-server-watch.sh` back beside vite (and preflights both ports), and
`pnpm run dev:server:watch` runs it alone. It is what
`tauri dev` would have given us for the server half, which cannot build here (no
webkit2gtk-4.1, no DISPLAY): it restarts the server when it EXITS (2 s backoff),
polls Rust source mtimes every 3 s (no inotify — NFS-safe, ~4 ms per scan),
rebuilds release (`--bins`: the server AND `tmm`) after the tree has been quiet
for one interval, and restarts ONLY when the rebuilt SERVER binary's BYTES
differ. A bash script is read when it starts, so an edit to the watcher takes
effect only when whatever started it restarts. `tmm` is rebuilt with it because
it is the one CLI every agent and the
owner run (`~/.local/bin/tmm` → `target/release/tmm`); built alone, the server
learned verbs (`task --wake`, `wake`, `agent mode`) that a three-day-old `tmm`
could not say (board #282). A rebuilt `tmm` restarts nothing: each run execs
the file anew. `scripts/dev-server-watch.test.ts` pins both halves. Restarting
only when the bytes differ matters — cargo fingerprints by mtime, so a
`touch`, a checkout, or a comment-only edit relinks an identical binary and
dropping every client for that would be noise. `gateway:update` keeps that
rule, and this is where it comes from; what it compares is the binary against
the one the gateway was last CONFIRMED running (a receipt naming the binary,
the config root and the service — the service's own identity), because a
one-shot script re-reading the file each time cannot otherwise tell a finished
deploy from a restart that failed. It confirms, then records, then reports, so
exit 0 means the gateway answered as ours after everything that run did, and an
unconfirmed deploy is tried again rather than remembered. A failed
rebuild keeps the last
good binary running and retries on the next change. Owner correction, 2026-08-19.
These pass `--no-default-features`, which turns off the `gui` Cargo feature —
`tauri` plus its four plugins (dialog, fs, opener, notification). What remains is what the WebSocket server and
`tmm` actually use, and the webview leaves the dependency graph entirely. Use
this wherever there is no WebKit webview to link against (a Linux host with no
WebKitGTK development package, a CI runner, a container): on Linux `tauri`
reaches gtk3 and webkit2gtk-4.1 through wry, so a `--bin server` build that
needs none of it fails in `glib-sys`'s build script. It is also the faster way
to run the Rust tests anywhere, because none of them touch the Tauri shell.

Two things the gate has to preserve, both easy to break:
- `build.rs` emits the `desktop` / `mobile` cfg aliases itself when `gui` is
  off. They are not cosmetic — the `Config` import (and other desktop-only
  items) are gated on `desktop`. It cannot just call `tauri_build::build()`,
  which panics looking for the `cargo:dev` instruction `tauri`'s own build
  script would have emitted.
- The `tmux-mobile` bin still has to compile, so `main.rs` keeps a stub `main`
  that points at `server`.

The release profile has `incremental = false` deliberately. With it on, every
release build after a source edit failed at link time with hundreds of
`Undefined symbols: "_anon.<hash>.llvm.<n>" … referenced from libtmux_mobile.rlib`
and only `cargo clean -p tmux-mobile --release` recovered — the same cost as a
non-incremental build. If you hit that error on a branch that re-enables it,
that is the cause (this crate emits staticlib + cdylib + rlib, and LLVM's
per-CGU anonymous symbols get renamed between incremental runs).

Dev commands run a port preflight (`scripts/preflight.mjs`): if the ports that
run WANTS (5173 for vite, the server port for a backend it starts itself) are
already held they fail fast and print the owning PIDs instead of half-starting
(a second vite instance corrupts the dep-optimizer cache → blank page on every
open client). `build:android` ends with a postflight that re-points this
machine's gradle build-dir symlink at THIS checkout's output and prints the real
APK path; a signed APK is also copied to the checkout's gitignored
`temp/android/app-universal-release-<commit>[-dirty].apk`, and
`temp/android/latest.apk` is re-pointed at it (owner, 2026-11-09: one path that
always means the newest build; gradle overwrites one fixed file per build, so
without the copy the previous APK is gone and nothing names the commit). A
worktree keeps its own `temp/`; the release copies the owner installs live in the
launch checkout's. It computes the target rather than guessing: a global gradle init
script redirects `build/` to
`~/.cache/builds/gradle-builds/<dirname>-<md5(gradle root abs path)[:12]>/`, so
the slug is a pure function of the path. Two failure modes, and the second is
the dangerous one — dangling (cache pruned) is loud, but a link pointing at a
**second checkout of the same repo** hashes to a different slug and makes a
green build silently serve that other tree's older APK. Healing only the
dangling case, or picking the newest APK across all `android-*` dirs, is how you
end up shipping the wrong tree.

**Vite's dep cache is per checkout, outside `node_modules` (board #464,
2026-10-24).** Vite's default `cacheDir` is `<root>/node_modules/.vite`, and a task
worktree's `node_modules` is usually a SYMLINK to the launch checkout's. The default
then resolved THROUGH the link into the launch checkout's cache, so any Vite started
from a worktree rewrote the supervised dev server's `deps/_metadata.json` while that
server kept serving its old dep hash: the owner's browser showed a blank page
(2026-10-24 22:03). `_metadata.json` was rewritten at 16:58 by a scratch Vite on another
port from a worktree with a symlinked `node_modules` (an agent's measurement
page for #463; the same pattern earlier for #461). The port preflight above guards the SAME port
only. The rule is now mechanical rather than a matter of care: `vite.config.js` sets
`cacheDir` to `<real directory of the config>/.vite` (gitignored), for `serve` and
`build` alike. A worktree gets its own cache; a scratch config that extends the main
one inherits it. So a worktree may share `node_modules` by symlink ONLY because the
cache no longer lives there; a dependency CHANGE still needs the worktree's own install
(above), and a scratch Vite never sets `cacheDir` into another checkout, and still
never runs in the launch checkout. Optimized deps are served from `/.vite/deps/…` now.

The unit of isolation is the CHECKOUT, not the process or the port: two dev servers
in the same checkout still share its `.vite`, so the port preflight stays and a
second Vite is not started there on another port. A scratch config with
`configFile: false` inherits NOTHING, the cache path included: it sets its own,
with the config's one helper and no second path calculator
(`import { viteCacheDir } from '../../vite.config.js'; … cacheDir: viteCacheDir()`,
the import being THIS worktree's config, so it gets this worktree's `.vite`;
importing the launch checkout's config would hand it the launch checkout's path).
`viteCacheDir` is resolved through symlinks, so a symlinked path to a worktree and
the worktree itself are the SAME cache, while a worktree and the launch checkout are
two.
Verified (Vite 6.4.2): two Vite instances from two worktrees that symlink one
`node_modules` each wrote their own `.vite/deps/_metadata.json` (different hashes,
`svelte.js?v=` 200 on both) and the launch checkout's `node_modules/.vite/deps/_metadata.json`
kept its mtime and md5; `scripts/vite-config.test.ts` reproduces the incident on a
scratch fixture (the default cache lands in the shared install) and pins the fix. The
supervised unit moves to the new path when this change lands, without a restart: a
running Vite restarts ITSELF when `vite.config.js` changes on disk (measured by the
validator on #464: it switched to `<checkout>/.vite` at once and an open page reloaded
once and mounted), so open pages reload once and the first load re-bundles. A
render-test cache (`node_modules/.vite-render-test`, `src/lib/test/ssr.ts`) is a separate
directory the dev server never reads, and is left as it is.
`vite build` writes nothing into the cache (measured after `rm -rf .vite`: the directory does
not exist afterwards; pinned on a scratch root with the real config's plugins), so the
`build:android` runs in the launch checkout are not a second writer next to the supervised server.


### Switching a dev host to the gateway

A machine that has been developing TeamMux for a while starts its backend
from `scripts/dev-server-watch.sh` inside `tmux-mobile-dev.service`: that
watcher's `server` IS the gateway binary, just not under the gateway's own
unit, so `tmm gateway status` says "not installed" while something answers on
the port. Board #343 splits the two jobs — vite stays in the dev unit, the
backend becomes `tmux-mobile-gateway.service`, and `pnpm run gateway:update`
rebuilds and restarts it after each merge to main.

Run these steps yourself (an agent does not restart your stack), in this order:
`tmm gateway install` REFUSES while anything else holds the port, which is
deliberate — a second instance could only fail, and an answering stranger would
hide that.

1. **See what you have.** `tmm gateway status` should say the service is not
   installed while a gateway answers; `systemctl --user cat
   tmux-mobile-gateway.service` should find no file.

2. **Stop the whole old supervision chain**, not just whatever holds a port.
   The chain is the unit → `scripts/dev-stack.mjs` → `scripts/dev-server-watch.sh`
   → `server`: kill only the server and the watcher starts another one, and a
   momentarily free port proves nothing.

   First read the unit AS CONFIGURED, drop-ins included:

   ```bash
   systemctl --user cat tmux-mobile-dev.service
   ```

   **Your tmux server is probably INSIDE this unit's cgroup.** The gateway
   that ran `tmm project up` was the watcher's child, and a tmux server
   inherits the cgroup of whoever forked it — so the server holding every
   agent pane you have may be a member of `tmux-mobile-dev.service`. See for
   yourself before touching anything:

   ```bash
   systemd-cgls --user-unit tmux-mobile-dev.service   # is `tmux` listed under it?
   ```

   This host carries a `cutover.conf` drop-in with `KillMode=none` and
   `Restart=no`. Per `systemd.kill(5)`, `none` kills NOTHING on stop (it only
   runs `ExecStop`), `process` signals the main process alone, and the
   default, `control-group`, kills every process in the cgroup — which, if
   tmux is in there, is your tmux server and every agent in it (incident
   risk #3, board #350; the 05:51 and 07:12 incidents of 2026-10-12 were the
   same loss by other hands). So **do NOT remove the drop-in** while tmux
   shows in that cgroup: `KillMode=none` is the only thing standing between
   `systemctl --user stop` and your sessions. Keep it until the tmux server
   has been restarted outside the unit. That restart is YOUR maintenance
   window, not a step of this runbook: a reboot, or a deliberate
   `tmux kill-server` — which ends every session and every shell in them,
   and `tmm project up` afterwards recreates only the declared project
   windows and agents, not arbitrary shells or their state — once the GATEWAY
   unit carries `KillMode=process` (step 5 installs one that does).
   Stop the unit and then terminate `dev-stack.mjs` yourself — it handles
   `SIGTERM` by stopping each service's process group, escalating to `SIGKILL`
   after 5 s; it never signals tmux:

   ```bash
   systemctl --user stop tmux-mobile-dev.service
   systemd-cgls --user-unit tmux-mobile-dev.service          # the authority: what is left in the cgroup
   pgrep -fa "$PWD/scripts/dev-stack.mjs|$PWD/scripts/dev-server-watch.sh|$PWD/src-tauri/target/release/server"
   kill <the dev-stack.mjs pid>    # top-down: the supervisor first, never the
   #                                 server alone; re-run pgrep until it is empty
   ```

   The cgroup listing is what decides, and the `pgrep` is scoped to THIS
   checkout's paths: the question is whether this unit's chain is gone, not
   whether the machine runs nothing of that shape. Never `pkill` by a broad
   pattern — other agents' builds and servers run on this host. Only once this
   unit's processes are gone and both ports stay free is the chain down:

   ```bash
   ss -ltn | grep -E '5173|9899'   # expect nothing, and again a few seconds later
   ```

   A surviving watcher would otherwise race `install` for the port, or relink
   `target/release` under the new gateway.

3. **Write the port and the listen address into `config.toml`.** The service
   reads that file ALONE, and the `HOST`/`PORT` the watcher passed came from
   its environment, which never reaches it. Skip this and the gateway comes up on
   the defaults — `0.0.0.0:9899`, reachable from your whole network instead of
   loopback-only.

   ```bash
   tmm setup
   #   Port [9899]:                     ← Enter
   #   Listen on [0.0.0.0]: 127.0.0.1   ← what the watcher passed; loopback only
   #   tmux socket …:                   ← Enter (empty = tmux's default, as today)
   #   Keep the existing token? [y]:    ← Enter; a new token re-pairs every saved client
   #   TLS certificate …:               ← see below
   ```

   It edits the file in place with `toml_edit`: your token, `team_rules` and
   `kiro_engine` stay, comments and all.

   On TLS, Enter is not "no TLS": with a certificate already in the file Enter
   KEEPS it and `-` clears it. Check `config.toml` and decide deliberately. The
   dev loop needs plain `ws`/`http` on the loopback hop — Vite's proxy speaks
   nothing else, and the watcher used to force it by passing empty
   `TLS_CERT`/`TLS_KEY`, which the gateway does not read. So either confirm
   `tls_cert`/`tls_key` are empty (clear them with `-`), or keep TLS and
   configure the proxy to match; do not leave a certificate set and expect the
   plain hop to work.

4. **Build the binary the service will run.** The watcher built `--bins`
   WITHOUT `embed-ui`, so the `tmm` sitting in `target/release` right now
   carries no web UI: installed as it is, the gateway serves none and `tmm ui`
   says so until the first `build:server` (that is also what
   `pnpm run gateway:update` would fix afterwards). Build it here, with nothing
   watching the tree to relink a UI-less copy over it:

   ```bash
   pnpm run build:server
   ```

5. **Install the gateway** with the `tmm` of this checkout:

   ```bash
   ~/.local/bin/tmm gateway install
   ```

   It writes `~/.config/systemd/user/tmux-mobile-gateway.service` with
   `ExecStart=<repo>/src-tauri/target/release/tmm gateway start --service`,
   runs `daemon-reload` and `enable --now`, and returns only once OUR gateway
   answers. `~/.local/bin/tmm` is a symlink to that same file, so the identity
   the unit records (this `tmm`, this config root) survives every rebuild.

   The unit carries `KillMode=process` (board #350): a restart of the gateway
   — which `pnpm run gateway:update` does after every merge — signals the
   gateway alone, and the tmux servers it forked live on. A unit installed
   before #350 lacks the line; `tmm gateway status` says so (reading the
   manager's EFFECTIVE value, drop-ins included), and a plain
   `tmm gateway install` protects it in place — write, `daemon-reload`, read
   back — with nothing stopped or restarted (measured: systemd applies a
   changed `KillMode=` to a running unit on reload). Until the manager
   reports `KillMode=process`, every `tmm` path that would stop the running
   gateway — `gateway restart`, so `gateway:update` too, and `uninstall` —
   refuses and names this step.

   The unit also carries `OOMPolicy=continue` (board #438). The tmux servers
   the gateway forks, and every agent pane under them, inherit its cgroup by
   ordinary process inheritance (`KillMode=process` only keeps a stop of the
   gateway from signalling them), so `systemctl status` shows every pane's
   memory under the gateway, not the gateway's own. When the kernel's OOM
   killer picks a process in that cgroup (2026-10-20: a 49 GB python render in
   a pane, twice), a unit with `OOMPolicy=stop` is stopped for it. The default
   comes from the manager's `DefaultOOMPolicy`; on this host it was `stop`.
   With `continue` the gateway keeps running and only the killed process is
   lost. It does not make the gateway itself immune to being the OOM victim.
   The gateway also ignores SIGXFSZ (board #34): under a file-size limit
   (`RLIMIT_FSIZE`), a write past it fails with EFBIG on that request alone
   instead of the signal's default, which terminates the whole gateway.
   A unit from before #438 gains the line the way `KillMode` was added: a
   plain `tmm gateway install` writes it, runs `daemon-reload` and reads the
   manager's value back, with nothing restarted. The running manager's value
   is the authority; the file only declares what the next load applies. Only a
   read-back of `continue` is reported as in effect. A different value (a
   drop-in) or an answer that cannot be read is an install error that stops
   nothing and is finished by running `install` again; `status` shows the
   policy on an `oom` line and warns in both cases. A running manager whose own answer has no such property (systemd before
   v243) is told so by the install; the `systemctl` client's version is never
   used for that. launchd has no equivalent, so the macOS agent is unchanged.

6. **Start the frontend again.** The dev unit needs no edit — `dev-stack.mjs`
   is vite alone by default since #343:

   ```bash
   systemctl --user restart tmux-mobile-dev.service
   ```

7. **Verify.** `tmm gateway status` now says the service is installed and
   running and that the gateway answers at `ws://127.0.0.1:9899` (this
   machine); `ss -ltn | grep -E '5173|9899'` shows both; `tmm ui` prints the
   URL the gateway itself serves; open the app.

From then on, after every merge to main: `pnpm run gateway:update`. It runs
`pnpm run build:server`, then restarts the gateway unless the binary is already
the one the gateway is running — the receipt beside the binary
(`.tmm-gateway-deployed.json`, naming the binary, the config root and the
service, as the service's own identity does) records a deploy the gateway was
then seen answering with, written after that check and dropped before any
restart that could change what runs. A build's output alone cannot say what is
running: after a failed restart the next build produces the same bytes, and
"nothing changed" would skip the deploy for good. So a failed build leaves the
running gateway alone, a restart that is not confirmed records nothing and is
tried again next run, and exit 0 — with the commit it prints — means this
machine's gateway answered as ours after everything that run did. It supports the default Cargo layout only:
a `CARGO_TARGET_DIR`, a `--target`, or a `target-dir` in a cargo config moves
the artifact, and the run stops and asks you to name it with
`TEAMMUX_GATEWAY_TMM` (the old `TMUX_MOBILE_GATEWAY_TMM` is still read) rather than hash one file and restart another.

**One restart after each rename.** The unit text carries `Description=TeamMux gateway` now (board #205; `Teammax gateway` from board #196, `Teammux gateway` before it); a unit installed earlier has the old text, which is not part of the unit's identity (`unit_identity` reads only `ExecStart` and `Environment`), so it is still ours. `tmm gateway install` compares the whole file, so on an existing host the next explicit install plans an Update, which stops the running gateway and starts it again once (`KillMode=process` keeps the tmux servers and the agents). Nothing else changes, and `pnpm run gateway:update` restarts the gateway anyway.

To go back: `tmm gateway uninstall`, then run the dev stack with the watcher
again (`TEAMMUX_DEV_WITH_SERVER=1`).

## Build targets

- **macOS** — `pnpm run build:mac` → `src-tauri/target/release/bundle/dmg/`.
  `tauri.conf.json` sets `app.macOSPrivateApi` (and `Cargo.toml` the matching
  `macos-private-api` tauri feature) for WebKit's element fullscreen (board
  #454): a private API, so the app is a dmg and never a Mac App Store build.
- **Android** — `rustup target add aarch64-linux-android && pnpm run build:android`.
  Needs the Android SDK, NDK 28+ and Java 17+; signing is below. The build
  needs `ANDROID_HOME` (or `ANDROID_SDK_ROOT`) naming an SDK that holds an NDK
  under `ndk/<version>/`, and `build:android` refuses to start without one
  (`preflight.mjs android-env`, board #460). Measured with tauri-cli 2.10.0
  and 2.11.1: tauri takes the SDK from `ANDROID_HOME`, else
  `ANDROID_SDK_ROOT`, else an auto-detected one, and the NDK from that SDK's
  `ndk/`; `NDK_HOME` does not decide it. When the SDK it uses has no
  `ndk/<version>`, tauri asks whether to install the command line tools — an
  interactive prompt that hangs a `tmm task` or any shell nobody answers (an
  hour on 2026-10-23: with `ANDROID_HOME` unset, the auto-detect picked an
  empty SDK). Of several NDKs tauri uses the directory under `ndk/` whose
  NAME sorts last as a string — not the highest version (measured with
  2.11.1: of `9.0.0` and `10.0.0` it uses `9.0.0`). One that is present but
  broken fails loudly instead of prompting; the guard checks only that
  tauri's pick holds `source.properties`, the first file tauri reads, not
  that the NDK is complete. `NDK_HOME` is optional; if set, it must be that
  NDK (compared through symlinks). Per host:
  - `cfu`: the SDK is `/home/cfu/Android/sdk` (lowercase) with the NDK at
    `/home/cfu/Android/sdk/ndk/28.2.13676358`; `/home/cfu/Android/Sdk`
    (capital S) also exists, is empty, and is what the auto-detect picks:

    ```bash
    ANDROID_HOME=/home/cfu/Android/sdk pnpm run build:android
    ```
  - `ubuntu` (board #16): the SDK is `/home/ubuntu/Android/Sdk` with one NDK,
    `ndk/28.2.13676358`, plus platform-tools 37.0.1, `platforms;android-36`
    and `build-tools;36.0.0` from sdkmanager. `build-tools;35.0.0` is there
    too: gradle installed it itself during the first build (build log,
    08:59:34 UTC), so the build uses it. `~/.zshrc` exports
    `ANDROID_HOME` and `NDK_HOME` from that directory, so a login shell needs
    no prefix. First build 2026-11-05, about 08:55 to 09:02 UTC (7 min, gradle
    8.14.3), at main `49882cd0` in a detached worktree with `pnpm install --frozen-lockfile`
    (the shell's `npm` is pnpm). No signing files exist on this host, so the
    APK is `app-universal-release-unsigned.apk` and the postflight exits 1.
- **Linux server only** — `pnpm run build:server` needs no WebKitGTK; it is all
  the browser UI and the phone talk to. It runs `vite build` first and embeds
  `dist/` (`embed-ui`), so `tmm gateway` serves the web UI on its own port and
  `tmm ui` prints its URL (board #323). The dev watcher builds without it.
- **iOS** — not implemented; tracked in [docs/todo.md](../todo.md).

## Release binaries (board #232)

`pnpm run release` builds the release of the commit it runs on, into
`temp/release/<tag>/`, and publishes nothing. The tag is
`v<version>-r<YYYYMMDD>.<sha8>` (the version stays as it is; the date is the
commit's, UTC), so every commit has its own name. It refuses a dirty tree and a
commit that is not on `origin/main`, and prints the commit, the tag, each
asset's SHA-256 and how each asset was started. A dirty tree includes an
UNTRACKED file (`git status --porcelain` lists it): remove or commit it first.
Where `pnpm` rewrites `pnpm-lock.yaml` on every run (the Mac host, measured
2026-12-09), the tree is dirty the moment `pnpm run release` starts: run
`node scripts/release.mjs` (with the same options) there instead.

- **The Noise module is checked first (board #247).** On Linux, BEFORE it builds
  anything, `pnpm run release` rebuilds the clients' committed WebAssembly module
  in its pinned image and compares it byte for byte with the commit's
  (`scripts/noise-wasm.mjs` `rebuildCheck`, what `pnpm run noise:wasm -- --check`
  runs), and REFUSES the release by name on a difference, a toolchain other than
  the manifest's, or when docker cannot run the check; each Linux asset's identity
  file records `module: { rebuilt: true, … }`. On a Mac (its native build has no
  docker) it says the module was NOT rebuilt there and that the Linux build of
  the same commit is the check, and records `rebuilt: false`. `--check` refuses
  unless an identity of this release records the module rebuilt byte for byte.
  It reads the extracted copy of the commit the assets are built from (`git archive HEAD`), never the
  checkout. Two lists, not one (ruling 247-2): `INPUTS` is what the manifest hashes and the identity records
  (with the output directory, as `paths`); the WATCHED paths are what make a ticket run the rebuild check, wider
  on purpose (the script holds the build line, and a file picked up by its presence lies under a directory here):
<!-- watched: scripts/noise-wasm.mjs WATCHED -->
- `crates/noise-wasm/`
- `crates/noise-frame/`
- `docker/noise-wasm/`
- `src/lib/core/noise/`
- `scripts/noise-wasm.mjs`
<!-- /watched -->

  Named limit: the script that runs the check (`scripts/release.mjs`, `scripts/noise-wasm.mjs`) is the
  checkout's own, as the whole release is; only what it checks comes from the extracted copy.
  `--check` takes as proof only a Linux asset's own record (its `asset` the file it sits beside, `built_on`
  linux) whose image, rustc and wasm-bindgen are present and equal to the commit's manifest's (present too) and
  whose paths are the release's; a Mac record must say `rebuilt: false`. `--sums` reads nothing of the module.
  Named limit: a file cargo or the Dockerfile picks up by its presence (a `build.rs`, a `.cargo/config.toml`) is
  watched but is not among the manifest's hashed inputs, so the offline check does not see it; the rebuild does.

  Where the check runs BY ITSELF: `pnpm run release` on Linux, every time. Where a
  person still starts it: the leader's merge gate (`pnpm run noise:wasm -- --check`)
  for every ticket whose diff touches a WATCHED path, and the validator's run
  for the verdict on such a ticket; `pnpm test` checks only offline (it has no
  docker and no network), which would accept a module and manifest changed
  together.
- **What it builds from:** a copy of the commit (`git archive HEAD` into
  `temp/release/work/src`, the checkout's `node_modules` linked in), so the web
  UI it embeds and every build output are that commit's and stay under
  `temp/release/`; nothing else in the checkout is written (not even `dist/`).
- **On Linux** it builds `tmm` (the web UI inside, `--features embed-ui`) for
  x86_64 and aarch64 Linux as MUSL STATIC binaries, which need no glibc at
  all (measured on debian:9, centos:7 and alpine), in a container built from
  `docker/release/Dockerfile`: rustc pinned by the image digest, zig and
  cargo-zigbuild by version (they compile the C of aws-lc-rs and SQLite for
  both targets), run as the host's own user with the checkout read-only.
- **On a Mac** it builds `tmm` for arm64 macOS with the cargo that is there:
  the HOST's rustc (Homebrew's 1.97.1 on 2026-12-09), not the Linux
  container's pinned one; its identity file names it (`builder`).
  This is the LEADER's step at publish time, on the Mac host, from the same
  commit (an Intel Mac has no asset: the guide builds from source there).
- Everything it writes is under `temp/release/` (the copy, the target dir, a
  private `CARGO_HOME`, the zig cache, the assets). Each binary is stamped
  with `SOURCE_COMMIT`/`SOURCE_TIME` (the commit and its commit time), built
  with `--remap-path-prefix` for the checkout, the private `CARGO_HOME` and
  the home directory, and refused if it still holds the home, the checkout
  path, or a `/home/<user>/` or `/Users/<user>/` path. It reads no secret: no
  config file, no token (ruling 232-6 (1): nothing in the build reads one, so a
  token has no road into a binary).
- **Every asset is started once** by `scripts/release-smoke.sh` before it is
  listed: unpacked in a private directory, a clean environment (no `TMUX`, its
  own `HOME`, `TMUX_TMPDIR` and config root), a gateway on 127.0.0.1:19899
  written into that private config, its `gateway`, `build` and `listen`
  lines; then that gateway is stopped by its own pid, its port is proved free
  and the directory gone, and only then `SMOKE_OK`. On Linux it runs in
  `docker/release/smoke.Dockerfile` (debian by digest) with no network; the
  aarch64 asset there runs under qemu-user, which is EMULATION, not arm
  hardware, and its identity file says so. On a Mac it runs natively.
- **The container is written by the script, not by the host's tar**
  (ruling 232-10: GNU tar put the building account `ubuntu/ubuntu` and the
  build's times in the headers, and the Mac's bsdtar added AppleDouble `._`
  entries with an ACL that its own listing hid): POSIX ustar, exactly `tmm`
  (0755), `LICENSE` and `teams/dev.json` (0644) in that order, owner 0:0 with
  empty names, every time the commit's, no extended header, then the two end
  blocks; framed by the script as ONE gzip member: its own fixed ten-byte
  header (no name, time 0, `XFL 2`, `OS 3`, whatever the host's zlib would
  pick), zlib's raw deflate stream, and the CRC-32 and length it computes.
- **An asset is accepted only if it IS that archive** (ruling 232-12), after
  packing, at `--sums` and at `--check` (`archiveProblems`): the first ten
  bytes are the fixed header; the raw inflate of the rest reports how many
  bytes its one stream used (`inflateRawSync(…, { info: true })`,
  `engine.bytesWritten`; node's `gunzip` alone does not enforce one member
  and nothing after it: on node 26 it joins a second member and throws on
  trailing bytes that are not gzip); exactly eight bytes
  follow, the tar's CRC-32 and length; and the decompressed bytes EQUAL, as a
  whole buffer, the script's own tar of the three files found inside at the
  commit's time. So no byte anywhere (a field's slack, padding, a header after
  the end blocks, a second member) can differ and pass. The equality is on the
  DECOMPRESSED bytes, never the compressed ones: two hosts' zlib builds may
  deflate the same bytes differently, and that is not a difference in what is
  published. The field reader only words the refusal (an owner, a time, a
  link, a pax header, an AppleDouble entry, …); it decides nothing.
- The assets: `tmm-linux-x86_64.tar.gz`, `tmm-linux-aarch64.tar.gz`,
  `tmm-macos-arm64.tar.gz` (each holds `tmm`, `LICENSE` and `teams/dev.json`,
  and has an identity file `<asset>.json` beside it: tag, commit, SHA-256, how
  it was started, the builder), `INSTALL.md` with its one release line stamped
  with `https://github.com/maxlumo/teammux/releases/download/<tag>` (never
  `latest`: a guide installs exactly its own release, ruling 232-2), a
  `SHA256SUMS` over all of them, and `manifest.json`. `--base <url>` stamps
  another address instead: a LOCAL test release, written under
  `temp/release/local/<tag>/` (it may be built from a commit not on
  `origin/main`, and is never published).
- `--sums` writes `SHA256SUMS` and the manifest again (after a second host's
  asset is copied in); `--check` is the check before publishing. Both refuse
  what the build refuses, and both refuse an asset whose identity file is
  missing or names another commit or tag; `--check` also refuses a local
  release, an `INSTALL.md` not stamped for this tag, and any asset the guide can
  ask for that is missing or not listed in `SHA256SUMS` with its hash.

**Publishing a release** (the leader, after the ticket's SHIP and CLEAR; the
script never does any of it):

1. On this host, at the merged commit of `main`, clean: `pnpm run release`.
2. On the Mac host, at the same commit: `pnpm run release` (it ends with the
   smoke on its own asset; the host's live gateway on 9899 and its tmux server
   are never reached). Copy `tmm-macos-arm64.tar.gz` AND
   `tmm-macos-arm64.tar.gz.json` into this host's `temp/release/<tag>/`, and
   run `pnpm run release -- --sums` there.
3. Last, `pnpm run release -- --check`; publish only on its success line. It
   refuses any file in the directory that is not a release's (the three assets,
   their identity files, `INSTALL.md`, `SHA256SUMS`, `manifest.json`), and a
   `SHA256SUMS` that lists an asset twice or not at all, or anything else; it
   ends with the line `upload: <files>`.
4. `gh release create <tag> <the files of that upload line> --target <commit> --title <tag> --latest --notes "…"`
   (the explicit list `--check` printed, never a glob).
   The notes say: the macOS binary was built and run by the leader, not
   verified by a validator; the aarch64 binary was started under emulation,
   not on arm hardware. `latest` is ONE pointer for the whole repository: only
   a TeamMux release is ever marked latest; any other release of the
   repository (`page-assets`) is created or edited with `--latest=false`.
5. Then check the URL a person is given:
   `curl -fsSL https://github.com/maxlumo/teammux/releases/latest/download/INSTALL.md | grep -x "release_base='https://github.com/maxlumo/teammux/releases/download/<tag>'   # THE RELEASE LINE: .*"`
   must print the line. After the last check from the real release
   (#232 acceptance 5), README's link moves to that URL in the leader's docs
   commit.

**Named limits.** `SHA256SUMS` is authenticated only by HTTPS and the
repository's write access: it stops a damaged or wrong download, not a
compromised repository. The macOS `tmm` is ad-hoc signed and not notarised:
fetched with `curl` it runs; downloaded in a browser macOS refuses it until
`xattr -d com.apple.quarantine <file>`. Updating an existing release install
is not covered: the guide stops at an earlier install and asks the person. An
Intel Mac has no asset. The aarch64 asset is started under emulation only. The
Rust and e2e suites run on the glibc build, not on the musl artefact; the
artefact itself is checked by the smoke and by #232's install measurement.

## The clients' Noise module (board #236)

The app, the browser and the PWA log in with the SAME Noise the gateway runs: snow, compiled to
WebAssembly by the wrapper crate `crates/noise-wasm` (plan docs/exec-plans/2026-12-08-per-device-login.md
§ 2.3, ruling 236-1). The module is a COMMITTED artefact in `src/lib/core/noise/` (the `.wasm`,
wasm-bindgen's glue `.js` and two `.d.ts`), with `manifest.json` beside it: every input's sha256 (the
Dockerfile, the crate's Cargo.toml, Cargo.lock and source, and the shared framing crate
`crates/noise-frame` the gateway uses too), every output's sha256, the image by digest,
and the `rustc` and `wasm-bindgen` versions the container reported. So NO build of the UI needs a Rust
toolchain for it: not this host, the Mac, the gates' containers, the Android build, INSTALL.md's source
road or the release (`.gitattributes` marks the four files generated: a diff shows a size).

- `pnpm run noise:wasm` rebuilds it in `docker/noise-wasm`'s image (rust pinned by digest, the wasm32
  target and wasm-bindgen-cli 0.2.130 installed `--locked`; the crate built `--locked` from its
  committed Cargo.lock), as the host's own user with a private CARGO_HOME under `temp/noise-wasm/`, and
  rewrites the four files and the manifest. It is the ONE door for whoever changes the wrapper crate,
  its lockfile or the Dockerfile.
- `pnpm test` checks OFFLINE (`scripts/noise-wasm.test.ts`) that the artefact is the manifest's and so is
  every input: a source or lockfile change without a rebuild fails by name.
- `pnpm run noise:wasm -- --check` rebuilds into a scratch directory and compares BYTES with the committed
  files, and refuses a toolchain other than the manifest's; it writes nothing git tracks. EVERY field the
  manifest declares is compared (ruling 236-8 (2)): `inputs` and `outputs` by sha256, the `note` and the set
  of fields themselves offline; `image` offline against the Dockerfile's `FROM` (pinned by digest) and, in
  `--check`, against the image the rebuild RAN in (the container is started by the built image's ID, whose
  layers must begin with those of the base docker pulled by that digest); `rustc` and `wasmBindgen` against
  what the container reported. **It is a
  required gate of every ticket whose diff touches the artefact, its manifest, the wrapper crate, its
  lockfile or the Dockerfile:** the validator runs it for the verdict and the leader before the merge
  (the offline check alone would accept an artefact and manifest changed together). Measured on #236: two
  fresh builds from copies at different source paths give the same bytes; a build takes about 10 s once
  the image exists.
- `src/lib/core/noise.ts` is the ONE loader (a row: nothing else under `src/` imports the module), and the
  two lockfiles lock the same snow (a row). The module's `Side` takes either Noise role; the clients use
  only the initiator, and the responder role with `remote_static` is there for the tests' gateway double
  (`scripts/noise-double.mjs`, ruling 236-5 (4)); it holds no secret and needs a static key passed in.
- The wrapper crate is its own workspace and is not part of the app's build (`src-tauri` does not depend
  on it; `cargo metadata` of src-tauri names no `noisewasm`).
- **Named limits:** the rebuild needs docker and the network (the image's base and crates.io); the bytes
  are reproduced in that one x86_64 image, not on a Mac; if crates.io or the image digest disappears, the
  artefact can no longer be re-derived, and a new pin is a reviewed change.

## Remote access (Tailscale)

```bash
tailscale serve --bg 9899
# UI:        https://your-machine.tailnet-name.ts.net/    (the gateway's own UI, embed-ui)
# WebSocket: wss://your-machine.tailnet-name.ts.net/ws
```

The gateway still listens on the loopback; `tailscale serve` dials it there.
Never `serve` (or `funnel`) the dev server's `:5173`: see the next section.

## The dev server is never public (#505)

**Rule.** The Vite dev server (`:5173`) is reached only DIRECTLY: from this host
on the loopback, or from the LAN when a person opts in with `TEAMMUX_DEV_HOST`.
It is never put behind a reverse SSH tunnel, a reverse proxy, a CDN or
`tailscale serve`/`funnel`. A browser anywhere else uses the gateway's own UI
(`pnpm run build:server` embeds `dist/`, `server/ui.rs` serves it with `/ws` and
`/dl` on the gateway's port), so the dev server is never a production origin. An
edge's catch-all route answers `404`; it is never a fallback to Vite. Forwarding
`:5173` anywhere is a forbidden config, not a known risk.

**The real topology** (2026-11-02, after the containment below):

```
CloudFront d2s31qhvdzbz3r ─▶ Caddy on tky (:8082, CloudFront's origin-facing prefix list only)
   this host's secret route prefix (BACKEND_PATH) ─▶ 127.0.0.1:9899 on tky
        ─▶ reverse SSH tunnel (tmm-tunnel-tky.service: -R 127.0.0.1:9899 only)
        ─▶ this host's gateway 127.0.0.1:9899 (UI + /ws + /dl; lockout keyed by XFF, #441)
   other secret prefixes                           ─▶ other machines' gateways (not drawn)
   anything else                                   ─▶ respond 404
this host: Vite 127.0.0.1:5173, proxying /ws and /dl to 127.0.0.1:9899 — local dev only
```

The edge (Caddy, the tunnel unit) is configured outside this repository; the
secret path names live there and are never written here.

**Why (incident, 2026-11-02 17:00).** Until then the edge's catch-all `handle`
reverse-proxied to port 5173 and the tunnel also forwarded that port, so the
public distribution's root WAS the dev server. The
owner's pentest reported, all through that one route: the gateway's `/ws` control
channel at the root (a real handshake and `invalid token` answer, any `Origin`);
a `/@fs` read of the gitignored `deploy/caddy/Caddyfile`, which names a secret
route prefix; source reads over `/@fs` that echo absolute paths and the username;
`/__open-in-editor` as a file-existence oracle that spawns a process; 500/502
from Vite's proxy on large bodies; and lockouts through that route. Those
findings are the owner's report; this section did not reproduce them. The report
explained the lockouts as Vite's proxy dropping `X-Forwarded-For`, so that every
login shared the 127.0.0.1 key. The source does not support that mechanism, and it
is unproven: `devProxy()` is only `target` + `ws: true`, Vite's proxy copies the
incoming request headers (Caddy's `X-Forwarded-For` included; without `xfwd` it
adds none, and it removes none), and #441's go-live check measured a login on
`/ws` at the root keyed by the viewer. Closing the route does not depend on it.
Orchestrator contained it the same hour (reversible): the catch-all became
`respond 404` (Caddyfile backup kept on tky) and the `:5173` forward was dropped
from the tunnel unit. Read back afterwards from this host: the running tunnel
carries `-R 127.0.0.1:9899` and no `:5173`; `https://d2s31qhvdzbz3r.cloudfront.net/`
and `/@vite/client` answer 404; `127.0.0.1:9899/` answers 200 with the
`tmm-gateway` marker; Vite listens on `127.0.0.1:5173` only.

**How the rule is held from the source** (the edge cannot be tested from here):

- *The dev server refuses proxied requests* (`refuseProxied()` in
  `vite.config.js`, the first plugin). A request that carries any header a
  reverse proxy or CDN adds on the way in (`Forwarded`, `X-Forwarded-For`,
  `-Host`, `-Proto`, `X-Real-IP`, `Via`, `CloudFront-Viewer-Address`,
  `X-Amz-Cf-Id`) gets `403` before Vite sees it: pages, `/@fs`,
  `/__open-in-editor`, the HMR socket and the `/ws` + `/dl` proxy. The gate sits on
  the HTTP server's `emit`, ahead of every `request` and `upgrade` listener, so a
  refused `/ws` upgrade never dials the gateway. Caddy always adds
  `X-Forwarded-For`, and CloudFront adds `Via`, so re-adding the old route gives
  403s, not the app. `scripts/vite-config.test.ts` runs a real server: each header
  alone is refused on every door, the stand-in gateway is dialled zero times, and
  the same requests without the headers are served (the control). With the gate
  disabled the test fails.
- *No proxied host name.* `allowedHosts` is `['localhost']`; `.ts.net` went with
  the old Tailscale recipe that served the dev port. (Vite always accepts an IP address, which is
  what LAN dev uses.)
- *Gitignored deploy configs are not served.* `deploy/` joined `NOT_THE_WEB_APP`
  (watch, scan and `fs.deny`); the served-files test asserts
  `deploy/caddy/Caddyfile` is 403 by plain URL and `/@fs`.
- *No tracked recipe forwards it.* `scripts/vite-config.test.ts` fails if a tracked
  file outside `docs/exec-plans/` holds an ssh `-R` forward of `5173`, a
  `reverse_proxy` or `header_up Host` to `:5173`, or a `tailscale serve`/`funnel`
  of `5173`.

What is left open: a raw TCP forward with no HTTP proxy in front adds no header.
Vite's host check still refuses a domain name there, not a bare IP address, and
the dev server would still be public. Only the rule above prevents that.

## Android signing

The release keystore is NOT in the repository. `gen/android/app/build.gradle.kts`
reads `src-tauri/gen/android/key.properties` (gitignored; copy
`key.properties.example` and fill in `storeFile`, `storePassword`, `keyAlias`,
`keyPassword`; `storeFile` is relative to `gen/android/`). Without the file a
release build still succeeds but the APK is unsigned, and gradle says so — in
a Git worktree both files are absent (gitignored), so symlink `key.properties`
AND `keystore.jks` from the launch checkout before `pnpm run build:android`
there (2026-09-09, board #131: the first worktree build produced
`app-universal-release-unsigned.apk` and the postflight flagged it). The
`android-apk` postflight recognises that APK and names the missing files and
this section, instead of blaming the gradle build dir redirect (board #17).

Why: until 2026-09-03 `keystore.jks` and its passwords were committed in the
gradle script. Anyone with the repository could sign an update that installed
copies of `com.tmuxmobile.dev` would accept. The file was untracked that day; the
key itself is still the one installed apps trust, so rotating it means users
reinstall — an owner decision, not a build step. Until it is rotated, treat the
history as containing a live signing key.

### The dev server: what it watches, and a lost HMR socket (#393)

Until #505 (2026-11-02) the owner's browser app was the Vite dev server
(`:5173`, through CloudFront → Caddy → a reverse SSH tunnel; forbidden now,
§ The dev server is never public). Two things made its tab reload by itself
("[vite] server connection lost. Polling for restart…" is Vite's dev client
about to call `location.reload()`).

**Vite watches the web app, not the checkout.** An `.html` file that changes
anywhere under the root is answered with a full page reload of EVERY open
browser, and an Android build writes them into the checkout: the supervised
server's journal, 2026-10-15, shows `page reload
src-tauri/target/aarch64-linux-android/release/build/…/tauri-codegen-assets/<hash>.html`
twice at 15:11 and twice at 22:50, and `src-tauri/gen/android/build/reports/problems/problems-report.html`
at 15:16. So `vite.config.js` (`watchIgnored`, `scanEntries`) skips everything the
web app cannot import: `worktree/`, `src-tauri/`, `temp/`, `build/`, `dist/`
(a `vite build` while the dev server runs would reload every tab too) and `.tmm/`.
The list is absolute and anchored at the config's directory, and the dependency
scan's entry glob carries the same exclusions. `scripts/vite-config.test.ts`
runs a real Vite watcher on a scratch root: a changed `.html` under any of them
is not even reported, the control `index.html` is. Add a new build-output
directory to `NOT_THE_WEB_APP` the day one appears.

**Vite listens on the loopback, and does not serve what is not the web app**
(security, reviewer on #393). A watch ignore is not access control. The dev
server used to listen on `0.0.0.0:5173`, reachable from the whole security group
(and, through the CloudFront route, from the internet), and it served the whole
checkout: measured on a private Vite before the change, `.tmm/agents/x/launch.json`
(an agent's environment), `temp/`, `worktree/` and `src-tauri/` answered 200 over
a plain URL and over `/@fs/<absolute path>`. Now (`devHost`, `fsDeny` in
`vite.config.js`):

- `server.host` is `127.0.0.1` by default. The only intended path from outside
  this host is the reverse SSH tunnel, which dials `127.0.0.1`, so the CloudFront
  route keeps working (measured: no Tailscale on this host). A person who wants the
  dev server on the LAN says so — `TEAMMUX_DEV_HOST=0.0.0.0` (Tauri's own
  `TAURI_DEV_HOST` for mobile dev is honoured too). `ss -ltn` on a Vite started
  with no flag: `127.0.0.1:<port>`. `allowedHosts` is not widened.
- `server.fs.deny` REPLACES Vite's defaults, so it restates them (`.env`, `.env.*`,
  `*.{crt,pem}`, `**/.git/**` on 6.4.2; a test fails if the installed Vite's own
  default has something this list lacks) and adds `worktree/`, `src-tauri/`,
  `temp/`, `build/`, `dist/` and `.tmm/`, absolute and anchored at the config.
  Measured on the private Vite after: all of them 403 over the plain URL AND
  `/@fs/<abs path>`; `/`, `/src/main.ts`, `/.vite/deps/…` (`/node_modules/.vite/deps/…` before #464) and
  `/@fs/<abs>/src/main.ts` still 200. `scripts/vite-config.test.ts` runs a real
  server and asserts the same on a scratch root.

This did NOT close the CloudFront route to Vite: whoever held that URL still
reached the app's own source through Vite, and the 2026-11-02 pentest used
exactly that. The route is closed now and forwarding the dev server is forbidden
(§ The dev server is never public, #505).

**A lost HMR socket reconnects; it does not reload the page.** `quietDevReconnect()`
(a Vite plugin in `vite.config.js`) patches Vite's own dev client, the way
`allowCompactXtermLines()` patches xterm ([xterm-patch.md](../design-docs/features/xterm-patch.md)),
at four pieces of text, so that after the ping answers the page reconnects instead
of calling `location.reload()`:

1. Vite's transport wrapper is a state machine that a failed dial POISONS (a
   rejected `connectingPromise` sticks and every later `connect()` re-awaits it;
   `disconnect()` is a no-op once the socket has closed; and the default path
   swaps its socket factory to the server's DIRECT address, which a remote browser
   cannot reach). So the patch turns the transport into a factory
   (`__tmmNewTransport`) and builds a FRESH one per attempt, always dialled at the
   page's own proxied address first, handing it to the same `HMRClient` so the
   modules' hot registrations survive. A failed attempt is thrown away.
2. The 30 s ping timer of a closed socket is cleared (the wrapper never does it
   after a natural close: one timer would leak per drop).
3. A failed re-dial is NOT evidence of a restart: the same server may refuse one
   handshake and take the next. The evidence is the server's IDENTITY — its HMR
   token is new on every start — so the page re-reads `/@vite/client` and compares.
   Only a confirmed new identity reloads, and only a page on the loopback
   (`localhost`, `127.0.0.1`, `[::1]`: the local dev loop's wanted answer to a
   restart); a page reached through any other host never reloads and logs once
   "the dev server restarted; HMR is off until this page is reloaded". With the
   identity unchanged or unreadable it keeps trying and then logs that HMR is off
   until a reload. The trying is BOUNDED, and stops after a while: 12 attempts
   (about a minute when every dial fails at once), each given 8 s and each identity
   read 5 s, so a PENDING upgrade or fetch delays the next dial and never blocks it;
   a timed-out attempt is invalidated, and if its socket opens late it is shut and
   its messages ignored, so it can never touch the live transport. THE COST: counting
   starts after the ping answers (the server is reachable), so it is not a recovery
   window for a whole network outage; and when HTTP is reachable but HMR keeps
   failing, the tab stops receiving source updates and needs a refresh to get them
   back — HMR carries source updates, not the room's data, so the app's own socket,
   the draft and the page are untouched. Hot updates are NOT promised to resume
   after an outage of any length.
4. If the same server is back, HMR resumes and the console says "connection
   restored; the page was not reloaded".

Tabs opened before the supervised server picked the new config up (Vite restarts
itself when `vite.config.js` changes) keep the old client until reloaded once.

*What was measured* (2026-10-15; nothing of the owner's was touched, the real
URL was only read through, one read-only HMR socket per probe):

- through the real path (`d2s31qhvdzbz3r.cloudfront.net` → Caddy → tunnel → Vite)
  an HMR WebSocket that carried no frame in either direction was cut at exactly
  600.2 s (close code 1006, no close frame) — a 10-minute idle timeout, not the
  distribution's 60 s origin read timeout; with a client frame every 30, 60 or
  90 s it stayed open for the whole 14 minutes. Vite's own client sends one every
  `server.hmr.timeout` (30 s), so a live tab never idles that long;
- a tab FROZEN for 11 minutes and then resumed (headless Chrome, CDP
  `Page.setWebLifecycleState`, what a sleeping or memory-saved tab does), through
  the same real URL, two tabs side by side: the owner's Vite client AS SERVED
  logged "server connection lost. Polling for restart…" at the moment of
  resume and the page RELOADED (the page's own variable gone, `navigation.type ==
  "reload"`, a new `timeOrigin`); the same client text with the patch applied
  (answered through CDP `Fetch`, so the owner's service was not touched — the HMR
  socket still crossed the real path) logged "connection restored; the page was
  not reloaded" and the page kept its variable and `timeOrigin` for the 32 s
  watched afterwards. Even a 5 s freeze closed the socket on resume (patched client:
  lost, then restored), so this trigger needs no idle timeout at all;
- on a private Vite behind a TCP hop that drops every connection for 5 s: the
  unpatched client reloaded the page (`navigation.type == "reload"`, the page's
  own variable gone); the patched one kept it, with the draft in the composer;
  two drops in a row recovered both times and a hot update (an edit to
  `App.svelte`) was delivered after each; with the hop refusing the FIRST HMR
  handshake after a drop (the reviewer's sequence) the page still recovered with no
  reload (the rig can reach the server's direct address, so Vite's own fallback
  carries it; the dynamic test below drives the case where it cannot);
  restarting that Vite: a loopback page reloaded as before, an `app.localhost`
  page (not in the loopback list) stayed put, logged the failed dial and then
  "the dev server restarted…" once.

*No server heartbeat.* The idle cut is already prevented by Vite's 30 s client
ping for a live tab, and the reconnect now makes every other drop invisible, so a
heartbeat would be a second mechanism for a case the first covers.

**The patch edits Vite's code, so it is stamped and it fails loudly.**
`QUIET_RECONNECT_MEASURED_ON` is the Vite version it was measured on (6.4.2); the
transform throws "Unsupported Vite dev client: … not found exactly once" when any of
the four pieces of text it replaces is gone or doubled, and `scripts/vite-config.test.ts`
fails when the installed Vite is another version OR any piece is gone, so an upgrade
can never quietly lose the patch (or quietly keep one that no longer does anything).
`pnpm-lock.yaml` pins the same version (the `package-lock.json` of the time, until
board #33) and a second test compares the lock with the
stamp (board #396: the first test reads `node_modules`, so a checkout whose
`node_modules` had been updated past the lock stayed green while every fresh install —
6.4.1 from the lock — failed it): an upgrade moves the lock, the stamp and the patch
in one commit.
`scripts/vite-client-reconnect.test.ts` RUNS the patched client of the installed Vite
in Node against a fake WebSocket, fetch, document and location with mocked timers: ping
answers → the first HMR dial fails → the same server comes back must re-dial the page's
own address, deliver later hot updates to modules registered before the drop and recover
a second drop, the old ping timers must be gone, a failed dial with an unchanged or
unreadable identity never reloads, and only a changed identity reloads a loopback page.
The unpatched client is run through the same sequence as the control (it reloads).
Upgrade procedure: run the tests; when they fail, read the new
`node_modules/vite/dist/client/client.mjs` (the transport wrapper, the ping timer and
§ `vite:ws:disconnect`), adapt the patch until `vite-client-reconnect.test.ts` passes on
it, re-run the live check (a private Vite with its own `--port` and
`cacheDir`, a TCP hop you can cut, a headless browser: a 5 s cut must leave the
page's own variable in place), then update the stamp. Never weaken the guard to
make the dev server start.

The app's own WebSocket never reloads the page either; how long it retries
before the connect card is in
[disconnect-grace.md](../design-docs/features/disconnect-grace.md#the-clients-side-how-long-a-dropped-connection-is-retried-board-393).

## Workflow

### Agent worktree isolation

- **Develop in a dedicated worktree, never in the launch checkout.** Before the
  first tracked-file edit for a task, a coding agent creates or reuses one task
  branch in a separate `git worktree`. The checkout where the agent was launched
  is for reading, coordination and final integration only. A session already
  launched inside its task worktree uses that worktree; read-only work needs no
  extra checkout.
- Keep one task per worktree, at `<repo>/worktree/<agent>-<task>` — INSIDE the
  launch checkout, in its gitignored `worktree/` directory, never outside the
  repository (owner, 2026-10-10: "worktree直接在当前项目目录里建一个worktree的
  目录，里边再建二级目录开发吧，不要放到外边"; the previous default,
  `~/work/worktrees/<repo>/…`, was wiped externally at 14:26 that day and took
  an uncommitted fix with it). Create it with a branch such as
  `agent/<agent>/<task>`, based on the intended integration HEAD:
  `git worktree add -b agent/<agent>/<task> <abs-repo>/worktree/<agent>-<task> <base>`.
  Use the worktree's **absolute path** for every file tool, test, build and Git
  command; a relative path from an agent process may still resolve to the
  launch checkout.
- What the location changes, measured with git 2.50.1 (2026-10-10, #342). Git
  itself accepts a worktree anywhere inside the repository — tracked directory
  or not. The `worktree/` ignore entry is what keeps the launch checkout clean:
  without it the directory shows as untracked, and `git add -A` there stages a
  worktree as an EMBEDDED REPOSITORY (a gitlink). `git clean -fdx` skips a
  worktree ("Would skip repository"), but `git clean -ffdx` — double force —
  removes the whole `worktree/` directory with every uncommitted change in it:
  never run it in the launch checkout. The dev server serving the checkout
  would also read `worktree/` — Vite watches the whole root, and its dependency
  scan treats every worktree's `index.html` as another app — so
  `vite.config.js` excludes it from both (measured on a private Vite with a
  nested 304-entry `worktree/`: 304 → 0 watches there, and the scan stopped
  following its imports; `scripts/vite-config.test.ts` pins it; the same
  ignore list now covers the rest of what is not the web app, see
  [The dev server](#the-dev-server-what-it-watches-and-a-lost-hmr-socket-393)). `pnpm test`'s
  globs and tsconfig's `include` are anchored at `src/`/`scripts/`, so they
  never reach it.
- **Three places say where a worktree goes, and only the first two are the
  project's.** (1) The repo's `AGENTS.md` non-negotiable 4, which every agent
  working ON this repository reads. (2) This section. (3) The owner's own
  app-wide `<config>/AGENTS.md` (`tmm prompt`), which leads every managed
  agent's prompt on every backend and is where a person's workflow rules
  live — it is user configuration, not a file in git, and the one place that
  should carry the same location (`<repo>/worktree/<agent>-<task>`, inside the
  project directory, `worktree/` gitignored) for agents working on OTHER
  projects. They must agree. What must NOT carry it is the shipped registry
  seed (`projects/store/registry.rs`): a release hands every fresh install a
  persona line only (board #344), so a location written there would be one
  owner's convention in everyone's defaults. A mismatch between (1)-(2) and
  (3) is silent — the agent simply builds its worktree where the prompt says —
  so changing the location means editing all three, and the third by hand.
- Verify and commit on the task branch. Only then fast-forward/cherry-pick the
  verified commit into the intended branch from the integration checkout. Keep
  the worktree until integration is confirmed, then remove it with
  `git worktree remove`; never absorb, clean or overwrite another dirty
  checkout. A fresh worktree has its own ignored files and dependencies, so run
  the documented setup there when a check needs them.
- The supervised dev stack on this host serves the launch checkout, not every
  linked worktree. Validate inside the worktree with its tests/build (or a
  separate free-port preview); do not mistake the existing server's UI for the
  worktree's code and do not restart the supervised server.

### Live checks with real agent CLIs run only in Docker (board #55)

Owner, 2026-11-06 15:07: "Why did you change the system's configuration
during development? These are things that are forever forbidden. If you want
to test, open a virtual environment in Docker; do not test on this machine."
That day's live checks on this host relinked `~/.local/bin/claude` four times
and rewrote `~/.codex/config.toml` twice. So **no test runs on this host**:
unit suites run inside `scripts/isolated.mjs` (each run's log and meta land in
`<worktree>/temp/runs/<run id>/`, testing.md; `node scripts/isolated.mjs --
pnpm test`, `node scripts/isolated.mjs -- bash -c 'pnpm run test:rust'`),
only `pnpm run check`, `pnpm run check:android` (no run) and `pnpm run check:mac`
(which starts the runner itself) are allowed bare,
and every live check with a real agent CLI runs in the live rig.

**The test entries enforce it** (board #137, after three slips on record: a
`node --test` run on the host, nested quoting that ran check and probes on
the host, and 33 host runs of `node scripts/test-rust.mjs`, whose own
tmux/XDG isolation is not the runner). `pnpm test` (`scripts/test-node.mjs`)
and `pnpm run test:rust` (`scripts/test-rust.mjs`) ask
`scripts/isolation-guard.mjs` before anything else, with the command as it was
called, arguments included, each shell-quoted where it must be: inside the runner means `ISOLATED_RUNNER=1` AND a container
(`/.dockerenv`), so a variable typed on the host is not enough. Outside it
they exit 96, start nothing, and print the command to use
(`node scripts/isolated.mjs -- <the same command>`). The one override, for a
PERSON at this terminal who means to run a suite here, is
`TEAMMUX_HOST_TESTS=i-am-the-human-at-this-terminal` in the environment of
that one command (no default, never read from a file). **Agents never set
it.** A direct `node --test <file>` of a test file of #282's class meets the
same guard through its first import (testing.md § the isolated runner); any
other test file is covered by the rule above, not by the guard. `pnpm run check`,
`pnpm run check:android`, `pnpm run check:mac` (its check step refuses outside
the runner) and the Docker entries (`test:e2e:docker`,
`test:live:docker`, which build their own containers) are not guarded.
**Cargo on the host** (board #282 D2): a test harness that cargo runs on this
host (`cargo test`, from the checkout or a worktree under it) meets the same
guard through cargo's runner (`.cargo/config.toml`, `scripts/cargo-runner.sh`;
testing.md § the isolated runner), and every other executable cargo runs is
started unchanged. What it adds to a Rust run: one node start per harness,
measured in the runner at 20 runs in 646 ms through the guard against 80 ms for
a pass-through (about 28 ms a harness; counts of one run). Ruling 243-2 (any
cargo command on the host is offline) is in the doors: `check:android` passes
`--offline --locked` itself, as `check:mac` does, and the `cargo metadata` call
beside it (`target-lock.mjs`, the target directory) already passes `--offline`.
`pnpm run test:e2e:docker` (`scripts/e2e-docker.mjs`, board #138) runs every
assertion INSIDE Docker: the host process only orchestrates (`docker compose`
up, restart and down, `docker exec` reads inside the gateways, `docker network
inspect`), opens no socket to a gateway and judges nothing; a `smoke` container
on the rig's own network logs in by service name and gives the verdict. It
publishes no port (only `--keep` publishes loopback ports, for a person's
browser), so agents run it like the other Docker entries; its image build is
one heavy run, cargo with two jobs, started through `scripts/heavy-slot`
(testing.md § Host capacity). Its Dockerfile copies the tree piece by piece, so it copies every PATH
dependency of `src-tauri/Cargo.toml` too (`crates/noise-frame`, board #236); `src-tauri/tests/docker_path_deps.rs`
reads the manifest with a TOML parser and fails by name for a Dockerfile that copies src-tauri and misses one. Named limit (validator-2, #236): it reads COPY sources only, not their stage or destination, so a copy into the wrong stage or path passes it; the image build is the check for that.
The other doors that build src-tauri take the whole tree: the isolated runner and `check:android` mount the
worktree, `check:mac` vendors from the checkout and checks in the runner, and `pnpm run release` builds a
`git archive` of the commit. The isolated
runner cannot start it: by rule it has no Docker socket.
The live checks:

```bash
pnpm run test:live:docker            # check `smoke`: one codex turn and one claude turn
pnpm run test:live:docker codex-models   # board #70: codex's list follows its config (agents-overview.md § Model catalogue); a named catalogue is the list, authoritative (#166)
pnpm run test:live:docker codex-provider   # board #74: a codex chat restarted under another provider comes back fresh (agents-overview.md)
pnpm run test:live:docker write-guard      # board #117: a long and a three-line line reach codex, claude, pi and omp once and whole through the guarded write (hub-composer.md)
pnpm run test:live:docker ctx-echo         # board #258: what codex, claude, pi, omp and dsh's prompt hooks give back for a typed line holding the context field `[tmm chat <stamp> ctx 47%]`, byte for byte
pnpm run test:live:docker long-echo        # board #279 (M1): what codex, claude, pi, omp and dsh's prompt hooks hand the helper for a line of 1500, 16384 and 65536 characters, one line and many lines, and 8192 as one line, typed into an IDLE, READY CLI: one closed verdict each (whole, whole canon <what differs>, whole K times, prefix N of M, split K, other, the tap holds no prompt, the tap holds N prompts without the line), with the prompts of another cell and the stray ones counted beside it; the tap and the STORE'S FACTS OF THE CELL'S MESSAGE are read after the final pace (the tap first, then the facts in the verdict's one read transaction, #285 ruling 285-17) and must agree: whole with no exact receipt is `whole not settled` and FAILS, a pending row deleted with no ref of this message included; a receipt with no prompt of the line in the tap is `not-measured tap-missed: receipt read and the tap holds no prompt of its line`; no prompt of the line beside a report of the message is counted on the product's report. The tap is proven once per backend, by the control line, not per cell; whether a prompt reached the HOOK in a reported cell is not established by this check (the two 'tap holds' words say what the tap held). A reported cell excluded a cut in #279's M1 only because main's receipt then still settled any part of a line; after #279's deletion that no longer follows, and a reported cell says only what its tap holds; it reads ONLY a string prompt or an array of parts whose type is absent or `text` with a string text (a payload with no prompt, a stop or a tool event, is ignored; any other prompt shape, or a file that is not JSON, makes its cell not measured, ruling 279-4); a cell's ONE wait ends only on an OUTCOME of its message, its exact receipt or a report of it (a pending row keeps it waiting, an absence never ends it, a receipt at the first read ends it though no pending row was ever seen), and at its deadline the last read names what there was (`a pending row and no outcome`, `no fact of the message in the store`, `the store could not be read`), not measured; it FAILS on any prefix, split, other, repeat or cell not measured, and on a backend with no whole cell (whole and settled: a 'whole canon … not settled' is none, #285), compared inside the container from a tap in its own copy of the helper; never the text; it is a MEASURING TOOL, NOT A GATE (ruling 279-6): its PASS proves nothing, only 'whole' (or whole canon) with the message's exact receipt is established; the tap's copy for a cell FAILS CLOSED (it must hold exactly the tap's payloads, else `not-measured snapshot`, #285); a PROMPT, for this tool, is what the product hands its receipt (#285, ruling 285-3 (1)): a payload of the backend's prompt-submit event by the product's own rule (`is_user_prompt_submit`, copied into the tool: a named residual) whose prompt is not blank; ONE function decides it for every reader, and any other event's text is counted as `other events with text N`, never judged as a line's echo; each cell's tap is checked against the product by a BOUNDED CROSS-CHECK, the WITNESS (#285, ruling 285-2 (3)): those prompts against the window's prompt rows written since a point taken before the cell's send, rows of ours and of a person by their stored text (the prompt cut at 1,024 characters; true for an agent outside a Team, as the rig's are: a Team row's stored text is rewritten) as a multiset, a store it cannot read is never settled, reported or a count (ruling 285-3 (2)): every reader of the store or the room (the point before the send, the message's outcome, the agent list, the tap's count, the verdict's rows and facts) answers its OWN status apart from its payload, with no flag carried across reads or stages (ruling 285-4), and a failed read a printed fact rests on is `not-measured the store could not be read …` (or `the room …`, `the tap …`, `witness: the prompt rows could not be read`) for that cell; a WAIT ends on its LAST poll, and a failed poll that a later poll replaced is no outcome and no reason: it is said by its count (`store reads asked again N`, `room reads asked again N`) on EVERY printed line of that backend's turn or cell, measured, not measured or timed out, from the one place that prints them (`say`, ruling 285-5), counted from the top of the turn and of each cell, and never in the cells' file the end parses; it changes no word; the pane read's line (pi's and omp's, after the control line, #281) is not a line of the measurement: live-check.sh's own `pane_note` prints it and it carries no count; the query's fit to the product's store, and every store reader's, is held by a Rust row in every `pnpm run test:rust` (`long_echo_store_tests`, #285 step B (1), ruling 285-9): the PRODUCT writes its rows (the prompts by `record_prompt_outcome`, the hook's own function; the owed line by `record_delivery` (its message id, the receipt's ref when its echo settles it); the unconfirmed warn by its own sweep (its refs name the message); the undelivered warn by `record_undelivered` with the door's `too long` sentence, whose two figures are the row's) into the process's one test store, a state.db file the product holds open in WAL mode, and the tool's comparator and readers, cut out of long-echo-lib.sh, read that file read-only from node while the handle is open, as in the rig; node is a need of the row (none: it fails by name); MEASURED there, a prompt the product did not type (a person's, or a line a tool typed into the pane) is stored `via: local`, raw, a 1,500-character one cut at 1,024 characters and an ellipsis, a 1,024-character one whole, and the witness agrees on both by stored text; the late reader's tag is two digits, so a run keeps under 100 cells; rows the CLI submitted itself by count; a mismatch either way is `not-measured witness: …` (it disproves that the tap saw what the product saw), and a match is said as `the bounded cross-check agrees: …`, which does NOT establish identity (two prompts equal in their first 1,024 characters are one to it); the tap line is controlled against the product's own helper by `long_echo_tap_tests` (Rust: the template written by the product, long-echo's `put_tap` cut out of this file; a tap it can write gets the payload, one it cannot write only the inbox); a report can precede a LATE echo, so 'reported' says what the receipt had been handed until then, and the late prompts of an earlier cell are judged TOGETHER against its OWN cell's line by the one judge a cell's own prompts get (`late cell <n> <word>`, #285, rulings 285-2 (5), 285-3 (4): the same whole line twice is `whole 2 times`), counted on the end line, and any but one whole FAILS; dsh's cells are its stand-in's. Its control line and its cell are the lib's `control_line` and `product_cell` (#285 step B (5) (a), a refactor by ruling 285-25 (1), which step B's checks call too); each says what its caller does next in a variable (`CTRL` reached | lost, `CELL` next | end) and is run on its own line, never inside `if` or `||`, so the check's `set -e` holds in it as it did in the loop; row `(5a)` in `scripts/long-echo.test.ts` runs long-echo.sh's whole body over stand-in readers and holds each lane's exit, records and removals as they were before the refactor. Runs: run 1 (an earlier tree) ended at the 2,700 s limit; builder's run 3 took 1,089 s and validator's run on 4125ac50 1,054 s, under half the limit; #281's rerun on c42be5d4 (pi 1.7.0, omp 18.22.2) took 597 s and exited 1 (agent-status.md). UNEXPLAINED (as 253-5's): run 1 printed claude 'other wrapped' at two cells (the body whole inside, the stamp not at the start) where later runs printed whole. THE STORE'S FACTS OF A MESSAGE (#285, ruling 285-17 with notes 338, 344, 346): every product-typed line, the control line included, is posted with `tmm send --output json` only after its file was read (an unread or empty body posts NOTHING: `the body could not be read, so nothing was posted`) and its MESSAGE ID is read from the post's own answer (success, else `the post failed`; the whole stdout parsed and a non-empty id, else `the post answered no id`; not measured); EVERY read of the activity table (the witness's rows, the facts, the line's prompt row, the turn's end, for product-typed cells, tool cells and the diagnostic alike) is of the live project's SESSION and the window since the point, and no verdict is asked without the session (ruling 285-19 (2), note 389); a door-refused cell is counted in the end line under `the tap holds no prompt` and under `door refused`; its facts are four, all of the live project's session (read once a backend from the projects table) and the window since the point: a PENDING row of that id; its exact RECEIPT, a prompt row whose refs hold a ref whose message EQUALS the id; an UNCONFIRMED report, a warn row `unconfirmed: ...` whose refs hold the id; the UNDELIVERED report, tied BY MARKER (a named limit: the product's feed row `undelivered (<reason>): <the line as shown, cut at 160>` carries no refs, so the reason is matched from the row's start through its closing bracket and the cell's marker, as a whole token, must be in the line after it): none, the size refusal `too long to type as one line: its command is N bytes; the limit is L` (WriteFailed::TooLong's own text, held to the product's formatter by `long_echo_store_tests`), or another reason. Refs are read by the product's contract (`delivery_refs`: exactly '' is no refs, else the JSON array of `{id, msg?, behind?}`); anything that does not decode makes the facts UNREAD (`not-measured the store could not be read: ...`), never 'no receipt'. The line prints the four facts apart (`pending yes|no; receipt yes|no; unconfirmed yes|no; undelivered none|door refused N L|another reason`) and then the SETTLEMENT WORD of a total table over them (24 tuples, generated rows in `scripts/long-echo.test.ts`): `receipt read`; `receipt read; reported unconfirmed beside it (a late echo)`; `reported unconfirmed, its row still pending`; `reported unconfirmed; no pending row`; `reported unconfirmed and undelivered: another reason (no order inferred)`; `reported undelivered: another reason`; `door refused: its command is N bytes; the limit L`; not measured: `a pending row and no outcome`, `no pending row, no receipt, no report`, and every CONFLICT, named in a fixed order (`a pending row beside a receipt`, `a pending row beside an undelivered report`, `a receipt and an undelivered report`, `an unconfirmed report beside a size refusal`, each named wherever its facts hold), with the tap's own conflict beside them, `refused and the tap holds a prompt of the line` (a size refusal and a prompt of the line in the tap, whether or not a receipt exists; nothing is attributed to one delivery road). PRECEDENCE, written once (`cell`): a tap payload the tool cannot read, first and by name, with the four facts beside it (note 389 (B)); an unread fact; every conflict that holds, printed with the tap's whole verdict (its judge's word and the witness's words) and the four facts, before a witness that disagrees; then that witness; a not-measured word; with the receipt the judge's word stands, without it a whole word is `<word> not settled`. THE END fails on its eight (prefix, split, other, whole twice or more, whole not settled, any not-measured line, a backend with no whole cell, a late prompt not whole) and counts `door refused N` under its own word without failing on it: the size refusal is the product's measured answer since #286. The control line is reached only on its exact receipt (`the control line was reported, with no receipt` otherwise). WHAT tmux HANDS THE PANE on each of step B's roads is a Rust row, not this check (`tmux/write_tests.rs`, ruling 285-30; agent-status.md). STEP B's parts (#285, ruling 285-6 as amended; not yet a check of its own: its two checks come with their wiring) are in `docker/live/long-echo-b.sh`, sourced after long-echo-lib.sh: the TOOL-TYPED mode types a cell's line into the agent's pinned pane through the product's own RPCs over the rig's loopback WebSocket (`paste_text`, or `send_keys` with the literal flag in stretches of at most 16,000 bytes that never cut a character), then the product's 200 ms beat and one Enter by `send_keys` (the named key); only the split points, the beat and the Enter are the tool's, and the words are `terminal paste + tool Enter` and `keys in N commands + tool Enter`, never 'product delivery'; its typing program answers one closed line (`typed paste`, `typed keys N`, `typed enter`, `refused <step> of <steps>`, or where it STOPPED, from the steps whose replies it read and whether a request is outstanding, written on the open socket and not yet answered, ruling 285-15 (3): `unreachable before any request`, every way it can end before a request, a port the socket cannot open included; `no reply to step S of T`; `stopped after R of T steps, none outstanding`; `no recognised reply to step S of T`, ruling 285-16 (1); 'written' is the socket's send returning, a local observation, never the peer's receipt; its limit, 60 s, is an ARGUMENT tool_type passes, `type_secs`, never the environment's), never a text the product gave, and the line is evidence only in the ONE form for the road that was asked (ruling 285-12 (3): `typed paste`, `typed keys N` with N the program's own `plan` of the same body by the same cut (on a 32,000-byte body with a multi-byte character across the 16,000 point the cut gives 3 where the arithmetic gives 2, ruling 285-13 (2)), `typed enter`, each with exit 0; `refused S of T` with exit 1 and T the asked road's steps; `unreachable before any request` with exit 2; `no reply to step S of T` with exit 3; `stopped after R of T steps, none outstanding` with exit 4 and R < T; `no recognised reply to step S of T` with exit 5), else `the typing program ended without its line (exit N)`, never a refusal (ruling 285-11 (2)); a cell whose program stopped is not measured by those words; the road's words come from the request; the line carries NO stamp (a stamped one would be read as a stamped request), so the comparator judges it against exactly the bytes sent (`<marker>.tool`, outcome `tool`: no settled column, an empty tap is its fact), a leading or trailing blank it forgives is said (`whole canon leading-blank`, `... trailing-blank`); IDLE AFTER ITS PROMPT is an ordered fact in the store, never the room's word (ruling 285-11 (1), the product writes a row before the live state the room's idle derives from): when the tap holds a prompt of the line the cell waits for the product's prompt row of the line since the point (else `the product recorded no prompt of the line`, not measured), then for the window's NEWEST turn fact since the point to be an END newer than that row (ruling 285-12 (1): a later prompt, the CLI's own or a second arrival, opens a turn again and reads `not ended`), an end recognised by the three words the product writes (`completed`, `failed`, `interrupted`; an ask is not an end, nor another window's end; only the newest end's word is printed), and the cell's line says `its turn after the prompt: completed | failed | interrupted | not ended at the final read`, the word of the VERDICT MODE, which reads the witness's prompt rows and the window's newest turn fact in ONE read transaction (ruling 285-13 (1): in WAL mode each statement outside a transaction takes its own snapshot), never the wait's last poll; the wait only bounds how long the cell LOOKS (`turn_secs` = 120 s, a stated figure, twice the first attempt's 60 s): the word on the line is the final read's and claims no duration (ruling 285-14), and the figure is said only by the wait's own `timed out after N s` line when the wait really ran to its deadline; the room's word is printed beside it and decides nothing; NO CELL DECIDES ABOUT ITS AGENT: in step B's two checks every cell runs on a FRESH agent whatever the cell before gave (ruling 285-13 (1): three interleavings of one keep decision were found in turn, so the road was removed); a cell whose tap holds no prompt of the line prints the room's pace (`idle at the pace yes|no`); its witness rows are `via: local` (measured by `long_echo_store_tests`, which also writes each end word through the product's own functions); a prompt OF THE LINE, in the tap and in the product's prompt rows, is decided by ONE predicate, the verdict's own (its marker or its cell's tag, so a tagged fragment is one), and a tap payload the tool cannot read is never 'no prompt' (ruling 285-15 (1)); a pane that is not the bound agent's or is in a mode gets no key (`not-bound-or-in-a-mode`); the first attempt waits a STATED 60 s for its prompt in the tap (the product's 45 s unconfirmed window and 15 s for the hook's write), since nothing reports a line the product does not owe; a failed tap read a later one replaced is said `tap reads asked again N`. THE LEDGER AND THE TIME BUDGET of step B's checks (ruling 285-21, `long-echo-b.sh`): every planned cell is declared once as data before the first spawn (`plan_cell`, printed `ledger: planned N: <backend> <length> <shape> <road>[, flagged for the extra Enter]`), the skips by design once each (`plan_skip`); a cell runs only through `run_cell`, in a child that writes into ITS OWN file (framed into the cells' file when it has ended, then removed; a write after that recreates it and the run's close names it `late`), with the check's own `set -euo pipefail`; the frame is `ledger <N> start`, the records, the child's closing `ledger <N> done` (only after its function returned with success), and ONE claim `ledger <N> claim <K> <measured|not-measured> <K> <finished|code-R>`; additive (the existing record lines are unchanged and the end mode ignores the ledger's). THE CLOSE, AS CUT BY THE CAP (ruling 285-24 (A), (C), (D): a reconciliation by a per-id state machine was built, held by an oracle, and held twice more; it was removed whole): EVERY line is parsed whole against the closed forms (an exact field count for plan, skip, late, the ledger's lines and `enter <backend> <NN> <none|late|typed|unmeasured>`; `cell <backend> <rest>` and `not-measured <backend> <rest>` with a non-empty rest never parsed), and any line that is none of them fails, AN EMPTY LINE INCLUDED; then ONE BOUND, called that: per backend, the number of first-attempt records (measured or not measured) equals the number of planned cells; each other line acts alone, with no order and no state: a not-measured record fails the run, a claim whose end is not `finished` fails it by name (`cell N ended with exit R`), `late N` fails it, a second skip of one reason fails it, `not-started` is counted, plan, cell and enter lines are counted, `start` and `done` are ADMITTED (their order is not checked). NOT CHECKED, named: the order of records, duplicates of a ledger claim, whether a flagged cell has its decision (the decision's own printed line is its evidence), the plan's numbering (a repeated or skipped plan number is admitted and only moves the bound); a measured prefix, split, other, door refusal or a backend with no whole cell is a measurement and fails nothing; its line says `planned P, not started by the budget B, first-attempt records R (measured M, not measured X), skipped by design D, extra Enter decision lines E; the bound: per backend the first-attempt records equal the planned cells; not checked: their order, duplicate ledger claims, a flagged cell's decision`. THE BUDGET's clock is the container's: the lifetime is the runner's one figure (`LIFETIME_S`, passed by name as `TMM_LIVE_LIFETIME_S` to the checks that keep a budget, `BUDGETED`: step B's two, and to no other, so kiro's checks still get only their own names), read once (absent, not a whole number or not above the reserve: `FAIL (the lifetime could not be read)` and nothing starts); the clock is the container's ONE monotonic clock, its first process's age (the runner's `--init`, PID 1: `/proc/1/stat`'s start time against `/proc/uptime`) read afresh at every admission, never the wall clock or the shell's SECONDS (ruling 285-22 (3)); a cell starts only if its BOUND, the kill grace (5 s), its agent's removal with its own grace (60 s and 5 s) and the reserve for teardown and the summary (120 s) fit what is left, else `not started: it needs N s (its bound W s, 5 s of grace, 65 s for its agent's removal with its grace, 120 s kept back) and L s are left of the lifetime`; the check's setup before its first cell is in no cell's bound: the admission reads the container's real age, so it is counted where it was spent (each cell on its OWN bound); the bound is ENFORCED, so it is a worst case: `run_cell` runs the whole cell in a child under `timeout` of the sum of the stated deadlines on its longest path plus the unit's allowance (`bound_secs`), and WHAT ENDED a cell that did not finish is NOT said (ruling 285-24 (B), the cap: a start sampled before the launch's preparation let a child that exited 124 at once read as 'the limit'): a cell is `finished` only when its child ended with success AND wrote its closing record, otherwise its line prints two facts and no reading, `cell N ended with R; its limit W s`, as the runner's own exit line does since #284; the container's age is read for the admission alone; the product-typed road (`product`, and the door's candidate `under`) is bounded by the outcome's wait (`outcome_secs`, 400 s, long-echo's figure), the pace and the allowance, and EVERY road adds its fresh agent's ready (120 s), its control line's receipt (`control_secs`, 120 s) and its pace (300 s). THE EXTRA ENTER (`extra_enter`, ruling 285-6 (1) as amended, (f), (g); ruling 285-15 with notes 288 and 290) is a separate, budgeted DIAGNOSTIC after a tool-typed cell, never a rescue and never a verdict: it decides only whether a bisect is worth its cells and returns nothing a caller acts on; the first attempt's record (its printed line, its cells'-file line, its tap's copy) is written before anything is pressed and is byte-equal after (a row); its own line and its own cells'-file line `enter <backend> <tag> none|late|typed|unmeasured`. ELIGIBLE, said positively: the first attempt's record is a judged cell whose tap holds no prompt of the line, the agent was idle at the pace, the pinned pane is the bound agent's and in no mode; anything else is `no extra Enter: <the reason by name>` (`the tap holds a prompt of the line`, `the first attempt was not measured: <its words>`, `the agent was not idle at the pace`, `the pane is not the agent's or is in a mode`, ...) and no key. An eligible cell gets a QUIET window of T with no key, then, right before the one key and in this order, a fresh successful read of the pane, of the room (idle) and LAST of the tap; a failed or contrary read arms nothing, and these are observations in that order, never a claim that nothing arrived between the last read and the key; then ONE Enter by the typing program and a second window of T. After its RPC: `no extra Enter: the door was not reached` (nothing written), `extra Enter typed, its reply read` (the reply to its own key, never the product's receipt, ruling 285-36 (1); not proof the CLI acted), or `extra Enter attempted; its outcome not measured: <the program's words>` (a refusal, a lost reply, anything else). After a SIGHT in either window the time of the read that saw it is kept, the product's prompt row of the line is awaited (bounded, of kind store; none: `the product recorded no prompt of the line`, no judge's word), and only then the verdict mode is asked: a judge's word, or `not judged: <its own words>` (the witness's, a failed snapshot, a failed comparator). EVERY FIGURE NAMES THE EDGE IT WAS READ AT, the shell's clock at an RPC reply it saw: `no prompt of the line in the tap Q s since the first typing reply` with Q the quiet window's LAST successful poll that found no prompt of the line (another prompt may be in the tap); `first seen N s since the first typing reply, with no key` or `first seen N s since the extra Enter reply`, the read that saw it; `no prompt of the line arrived within T` only when the second window's wait ran to its deadline. The typing program RECOGNISES a reply only in the product's two forms (server/rpc.rs: the step's id with result `{"ok": true}` and no error; or its id with an error of an integer code and a string message and no result, a refusal); a push (id null with a method) is not a reply; any other frame while a step is outstanding (an empty result, a null, a non-object, unparseable, another id) is `no recognised reply to step S of T`, its outcome not known. The room's idle (the lib's `idle`, so long-echo's own pace too) is read from `tmm agent list --output json`, its rows trusted ONLY when the answer's own `panes` is exactly `ok` (server/hub_rpc.rs roster_with: `absent` or `failed`, or no `panes`, means the rows are no reading, ruling 285-18 (2)), the agent's name compared EXACTLY and its state one of the product's five (telemetry's derive: running, waiting, idle; projects/exited.rs: starting, exited; a row holds the copy equal to the product's text, ruling 285-18 (1)), so a fresh agent `starting` at a poll is read and not idle, never a failed read; an agent absent from the list or another word is `could not be read`, never `not idle` (ruling 285-16 (3): a pattern over the printed list matched another agent's name suffix). The diagnostic's asked-again counts start at zero at its top: they are its own record. T (60 s, a GUESS until a run prints a late arrival's delay) and the 0.5 s poll are said once per run (`enter_terms`). The prose is `whole first observed after an extra Enter`, never `the Enter caused it`. Rows: `scripts/long-echo.test.ts`. THE WIRING (#285 step B (5), ruling 285-25 with its additions): `long-echo-ends` and `long-echo-roads` are `step_b` at the end of `long-echo-b.sh`, sourced after the lib by one block of live-check.sh, the file copied into the image beside the lib; the runner's `scriptsOf` adds it to THEIR vocabulary alone (the other checks' are unchanged), both NEED `UST_API_KEY`, and roads runs the dsh stand-in. The lib's `ok` and `bad` print the RUN check's prefix (`live-check: $check: `: the runner's filter admits only that one, so with the old fixed prefix every line of both checks was withheld, validator's measurement), and `check` is on `run_cell`'s export list. EACH PLAN IS DATA (`ends_plan`, 12 cells: codex one line 1,500, 8,192 twice, the door's over cell 16,384 and its under-bound candidate; omp many lines 1,500, 16,384 twice, the door's two; then, APPENDED (ruling 285-43), codex one line of 40 characters and of 65,536 by the product, part 5, the cells of step C1, where codex's deliveries are pasted: its 16,384 cell then meets no size door, and its line says what the product did; `roads_plan`, 25 cells: the paste and keys roads, one sample each, codex 8,192 (paste), 16,384 and 65,536, claude, omp and dsh 16,384 and 65,536, and the door's two cells for claude and dsh; then, APPENDED so every cell keeps its number (ruling 285-40), the CODEX LADDER, one line by the tool's keys in ONE command at 2,640, 4,650 and 8,192 (equal ratios from the product's whole 1,500 to its lost 8,192, neither added size a binary figure; counts of 1 each, never a threshold, and no further ladder without a ruling), and omp 16,384 MANY lines by the tool's paste, its body the product's own `omp 16384 many` body (the same generator, shape and line ends), so it differs from ends part 3 only in what the product adds (the stamp, the guard, the delivery row, its own gap); THE LADDER'S LOWER END IS OF ANOTHER FORM: the whole 1,500 was the PRODUCT's stamped line, the tool's keys have no whole cell in any record, so if all three steps are lost the ladder says so of those three and nothing of where keys begin to arrive; priced at about 290 s of wall if all three arrive and nearer 900 s if all three are lost (three windows of 60 s a lost cell beside its control turn and removal; inferred from ends part 1's 665 s for two lost and one whole)), every cell flagged for the extra Enter, in PARTS of at most three cells in the plan's order (ruling 285-31: `ends_plan` 5 parts, cells 1-3, 4-5, 6-8, 9-10, 11-12; `roads_plan` 10, cells 1-3, 4-5, 6-8, 9-11, 12-13, 14-15, 16-18, 19-21, 22-24, 25; three fit the admission in the lane where every eligible line is lost while the setup stays under the figure the first part prints), a cell's NUMBER its line's (its tag, its agent's name `le-<backend>-<NN>` and its marker) whichever part runs it, and each line of ONE PART; a MANY-line body by KEYS (which would type each line end as an Enter: several prompts, not one message) is refused where its plan line is read, and the run FAILS by name before any cell starts (`FAIL (the plan's line N: a many-line body is typed by paste only, never by keys)`), never a skip; a TOOL cell's shape is the plan's word, passed to the body generator, and its marker the product cell's form (`LE279-<backend>-<length>-<shape>-t<tag>`); every cell's head, its waits' and not-measured words (`its <length> <shape> <road> line`), extra Enter decision line and screen line carry its shape (ruling 285-40: one form for product and tool cells; the parts recorded before that delivery were all `one` by the plan, and their tool cells' heads and markers had the road where the shape now stands); a run takes ONE PART, the runner's second argument (`pnpm run test:live:docker long-echo-ends 1`), passed by name as `TMM_LIVE_PART` to those two checks alone (any other check given one is refused by name and nothing starts), read once before anything starts as a CLOSED SET OF STRINGS, never arithmetic (ruling 285-26 (2): exactly one of the plan's part words, compared AS A STRING with each, no pattern tool between (ruling 285-27 (1): a whole-line pattern match read a part holding a line end as two patterns and let it in), so a wider number, a sign, a leading zero or an empty word is `FAIL (the part could not be read: one of 1 to Q is the runner's second argument)`; at 92327bcc a 20-digit part passed the shell's failed comparison, planned nothing and closed FAIL, validator's measurement); the RUNNER holds the same set per check (`PARTS`, a row holds it equal to each plan's) and refuses before the build, by name, a part not in it, a budgeted check given none, a part given to any other check, and any argument beyond the check and its part (`positions`: its one flag is `--turns`, so `long-echo -1` is refused, where it was dropped and a full check was built); a valid part's FIRST own line is `part P of Q: N cells`, then `the CLI's own record is not read`; an under-bound cell's plan line says its figure is the bound (`the bound 16364 (its body sized at the cell)`), the body's size being on the cell's own line; only that part's cells are planned, so the close stands as cut. The parts are the leader's to size at the re-pricing; until then one a backend. EVERY CELL ON A FRESH AGENT (`fresh`, inside the cell's unit in `run_cell`'s child): its managed home ABSENT before the spawn and present after, ready by the one gate (`agent_ready`; its failure says the gate's own word, `not ready: <ready_said>`), its control line's exact receipt (`control_line`, which reads the live project's session for the cell), its pane bound once by `gpane` (zero or not; its reason is the one sayer's, `pane_said`); the child is a new shell that reads only what is exported, so EVERY FIGURE at the top of the lib and of long-echo-b.sh is EXPORTED WHERE IT IS DEFINED (ruling 285-26 (1): at 92327bcc four were read unexported and every cell's child ended after its spawn, validator's and the reviewer's finding), `run_cell` exports live-check.sh's own `check` and `cfg`, and a row runs the REAL chain (step_b, run_cell, cell_unit, fresh) on every road with no export added, then removes each exported name alone: the 14 the child reads each turn it red, the 6 it does not (the stages' counts, the budget's figures) are listed; per codex agent `the launch line holds the paste-burst switch: yes | no | could not be read`, read from its launch script and deciding nothing; per omp agent (board #285 C2, ruling 285-51 (5) with note 943) `<agent>: the home's config.yml holds paste.largeMenuThreshold once, the renderer's 0 | does not hold paste.largeMenuThreshold once at the renderer's 0 | could not be read; the workspace's .omp/config.yml absent | present | could not be read` (`omp_home_fact`: the key by its name and a count, never the file's content; the project layer outranks the home), a fact of the file at that read and deciding nothing: that omp applied it rests on the cell's first-Enter prompt and receipt; omp-tools prints the managed home's `config.yml` as text twice, and the key's name is not in that check's vocabulary, so the runner's filter cuts it from those two lines (nothing is added to widen it, #289): the long-echo checks' home fact is where the key is said; after the cell, the screen fact, positive only, `tag seen in final viewport | not seen in final viewport | viewport unreadable`, through the one pane id with the capture's status read first; SEEN is a whole token of THIS cell, its marker or a filler word `t<tag>n<5 digits>`, with no letter, digit or hyphen beside it (an embedded tag and another cell's marker are not seen); it decides nothing, and if its matcher is held once more it is cut from both checks (ruling 285-26 (3)). long-echo's OWN not-ready line says the gate's word too (`not ready: <ready_said>`, ruling 285-26 (4)), and the lib's put_tap refusal prints through `bad`, the check's own prefix. THE REMOVAL is the parent's, exactly when the cell's child was launched (a killed child cannot remove), under `timeout` of 60 s and 5 s of grace; one that does not end 0 prints `agent <name>: its removal ended with R; its limit 60 s`, the run goes on, and its exit is the close's status OR a failed removal (named: a child that ended before its spawn leaves a removal of an agent never made, which fails beside that cell's own failure). THE PRODUCT CELL'S EXTRA ENTER: ONE predicate for every road (the record was read, the product did not refuse the line, the tap holds no prompt of the line); a product cell's store word must be, whole, `reported unconfirmed, its row still pending` or `reported unconfirmed; no pending row`, else `no extra Enter: the product refused the line at its door` or `no extra Enter: the store said <its word>`; its figures' edge is `since the post's answer`, and its sight is judged against the message (`msg:<id>`), its line carrying the verdict's four facts read in that one transaction beside the judge's word (`<word>; pending ...; receipt ...; unconfirmed ...; undelivered ...`, ruling 285-39 (B)(i); a verdict line without them says `the four facts not in the verdict's line`); what the PRODUCT does with a whole stamped line inside the pair `user_query` is `delivery/tests/context_field_tests.rs`'s own row, and the tool's verdict read over the product's store around such a late prompt (a row pending and reported unconfirmed, then the receipt with no pending row; a proper part inside the same pair settling nothing) is `long_echo_store_tests` (ruling 285-39 (A) as narrowed). THE DOOR'S UNDER-BOUND CANDIDATE (`under_size`) for a backend whose deliveries the product PASTES (codex and pi, the shell's `pasted`, held equal to `Backend::pastes` by a row that reads its source) is sized the same way and printed `body N characters, sized as for keys (a reference only: <backend>'s deliveries are pasted, so the size door does not apply and no command is predicted)` with the widths read, and no predicted command (ruling 285-43 (4)); for every other backend it is sized from the command's overhead measured in the run of 2026-12-13 (269 codex and claude, 268 omp, 260 dsh; agent-status.md) less margins read or stated at the cell: the context field at its full 9 bytes (none for dsh, which is typed none), the name's extra length (once in the typed line), three times the pane id's extra digits and the two pids' (tmux/write.rs: the guarded command holds the server pid, the pane id three times and the pane pid; the position target is replaced by the pane id there, so the window index is printed and is no term) and 16 bytes of stated slack; its line says the body, the PREDICTED command and every width as read, and that no threshold is established. THE VERDICT LINE NAMES THE BACKEND ALONE (`verdict_line`, long-echo's line too; ruling 285-29, the cap applied to the version reader after two readers were held: no version command is run for the line and no banner is read). A run's versions are the image's pins at the run's commit, on which every 'measured on' already rests (281-5), and, for pi and omp, the pane read's printed line. live-check.sh's shared setup prints one `<cli> --version` line per CLI without the check's prefix; the runner's filter withholds them in every run, so a run's withheld count is not 0 for that reason alone. EVERY PRINTED FIGURE IS ITS OWN TOKEN: the wait prints `timed out after N s` (it printed `Ns`, which the filter cuts, the reviewer's carry), and the preflight row passes every line the rows print, stdout and stderr, through the runner's REAL `lineFilter` for both checks and holds them written whole; the real-child row puts the check's RAW stdout and stderr, unselected, through it (its own status goes to a file of its own) and holds none withheld, none changed and stderr empty (ruling 285-27 (2)(a): a row that kept only the prefixed lines stayed green with an unprefixed line planted in every cell), beside a source row that refuses an expansion joined to a letter or a digit in a printed string.
pnpm run test:live:docker long-echo-ends 1   # board #285 step B (5): run 1, the ends, part P of its plan (the wiring above); a measuring tool, not a gate; no run before the leader's GO; THE BUILD AND ITS GUARD (ruling 285-36 (3)): the runner's build looks up the base images' metadata at the registry on every run (the bases are named by moving tags), and that each image's layers 1 to 7 equal the cached reference's is what shows the bases were reused; the runner builds and runs in ONE command, so the guard is READ AFTER THE RUN: a 'differ' cannot stop a run, it VOIDS that run's record and goes to the leader
pnpm run test:live:docker long-echo-roads 1  # board #285 step B (5): run 2, the roads, part P of its plan
pnpm run test:live:docker codex-start      # board #113: the first line to a fresh codex, sent before its session is configured and under load, is one submitted prompt (agent-status.md)
pnpm run test:live:docker pi             # board #71: a managed pi end to end (agents-overview.md § The pi backend)
pnpm run test:live:docker pi-tools       # board #86: a pi tool call is one row with its argument (agent-status.md)
pnpm run test:live:docker asks           # board #106: a pi asks with tmm ask, the person answers over the WS, the pi receives it once (asks.md)
pnpm run test:live:docker pi-paste       # board #85: lines carrying `#81` reach a busy pi whole, once, in room order (several in one message only in the combined form, #278) and an idle pi alone; the busy case's judge also prints the context field's closed count out of its own verdict (`the bootstrap: fielded | plain | none or several; fielded first stamps N of M messages the judge accepted`, #258: the field is admitted on a message's first stamp only; the idle case prints no count); #85's cause is guarded by the idle case alone, since a combined batch is pasted anyway (agents-overview.md § The pi backend)
pnpm run test:live:docker pi-start       # board #88: a line sent to ten fresh pi agents at launch waits for pi's ready edge (agents-overview.md § The pi backend)
pnpm run test:live:docker dsh-tools      # board #87: a dsh tool call is one row, its result folded by call id (agents-overview.md § dsh)
pnpm run test:live:docker omp-tools        # board #72: omp's own tools off by default, on by the switch (agents-overview.md)
pnpm run test:live:docker restore-evidence   # board #220, #280: what claude, codex, pi and omp emit when relaunched on their recorded conversation and on an id their home does not hold (the restart waits for the agent's own answer and an id in its slot; the restarted CLI's own arguments, from its process, are judged against the id frozen before the restart by the product's own resume rule per backend (codex, claude, omp); NAMED LIMIT shared with codex::argv_resumes: codex's bare word resume as another option's operand reads as its subcommand; pi is NOT judged from its arguments, which its process hides: its evidence is the PAIR of its SessionStart verdicts, the recorded id on the resume and another id on an id its home does not hold, neither alone (NAMED LIMIT: nothing shows the restarted pi has reported before its slot is read again; no verdict rests on it); every relaunch replaces the frozen id's ONE whole-word occurrence in the launch script (measured once in every backend's real script, both cells of the check as it then was, 2026-12-12; #281 removed its second cell), and a script holding it zero or two times FAILs with nothing relaunched); PASS/FAIL on what the restore's release evidence rests on (projects.md § Release is positive evidence); both #220 checks run tmux only on their own -S socket (testing.md § #406)
pnpm run test:live:docker team-fork           # board #311: a pi team member, its fork and the fork's fork; the member's model and effort change, the TEAM restarts: pi's own footer shows them in all three, each in the conversation it had
pnpm run test:live:docker restore-pi          # board #220 acceptance 6: two pi agents (at the image's pin, the pane read printed beside it, not a verdict; its second cell, pi 1.7.0 by the script's PATH, is removed by #281: #280 measured that such a cell ran the image's pi in its panes, and with the image at 1.7.0 it would repeat the first) lose their tmux server, one `tmm project restore --run` brings them back, each releases by itself and answers a typed line; after the /new at the end the next line is in another session file (board #316)
pnpm run test:live:docker pi-new              # board #312: a managed pi's model and level from its own footer: Ctrl+S in its pickers and a sent /model or /thinking last across /new; a restart, project down/up and a changed definition load the definition; a level saved for one model in pi's /settings outranks neither a sent level at /new nor the definition's at the project up; a definition on a provider with no key is said once in the room (board #316); every /new is shown by the next line's own session file; a restart at once after a /new is in the new conversation, or fresh when it has no turn yet (board #315) (agents-overview.md § The pi backend)
pnpm run test:live:docker codex-limit      # board #66: the provider's body limit, and a profile's compaction limit is taken (config.md)
pnpm run test:live:docker codex-picker     # board #66: a delivery waits while codex's /new picker is open (hub-composer.md)
```

- **An agent's state has ONE reader** (board #291, ruling 291-1): `agent_state` in
  `docker/live/agent-idle.sh`, sourced by live-check.sh before any check, reads the
  product's structured list (`tmm agent list --output json`) and gives the word only
  when `panes` is exactly `ok` and the exact name occurs once with one of the
  product's five states; `idle`, `state_is` and `state_wait` stand on it, and a wait's
  end says its LAST poll by name (`idle`, `not idle: <the word>`, `its state could not
  be read`), never a second read, and a FAIL line it ends with says the same in its
  own sentence (ruling 291-2: a ready() wait names what its last poll looked at
  last: the state, the start mark or the screen); no check gains a FAIL from it.
  `agent_state` answers 0 with one word or 2 with none, whatever its parser ends
  with. The kiro report's state line takes that word too (the product's five
  states or `could not be read`); kiro-v3's state lines changed in #291 and it
  has not run live since (ruling 291-3: its live run needs the owner's kiro key,
  not authorised for #291). No wait's status is left to end a check silently:
  every caller names what its last poll read. The ONE readiness gate is
  `agent_ready` (the agent idle, its start mark gone, its screen settled; the
  screen read `settled_screen` and `gpane` beside it, defined once): it answers
  2 only when the agent's state could not be read and 1 for every other
  not-ready, its word saying which (`ready_said`: not idle, the start mark
  still present, the screen not settled, or `its screen could not be read`: a
  capture that ends non-zero is no reading, its bytes dropped; only two
  successful, equal captures are a settled screen, both of the ONE pane id the
  poll resolved). **Every pane under docker/live is found by ONE lookup**
  (board #292, rulings 292-1 and 292-2): `gpane <name> [<socket>]` in
  agent-idle.sh asks tmux on the caller's socket (none: the default server;
  restore-evidence passes its own `$S`) for ONE list of every
  pane, each row the pane id, a blank and tmux's OWN answer to "session name
  equal `live` and window name equal `<name>`" (format
  `#{pane_id} #{&&:#{==:#{session_name},live},#{==:#{window_name},<name>}}`):
  no name is printed or parsed by us, so no name can forge a row. It answers 0
  and the id when exactly one row says 1; 1 `its pane was not found` (every
  row read and said 0); 2 `the pane list could not be read` (the list ended
  non-zero, whatever it printed, or gave no row or a row that is not `%N 0` or
  `%N 1`; every line the shell reads from the call's output is checked, the
  end included: a guard character kept after the output stops the shell's
  substitution from dropping an empty row at the end, and a last row with no
  line end is a cut row); 3 `its name did not identify exactly one pane` (two windows of the
  name, or a split window); 4 `its name was refused before any lookup`: the
  asked name is held to ASCII letters, digits, `-` and `_` before any call (the
  RIG's rule, a subset of the product's `agents::valid_name`, which admits
  letters of any script); 5 `its socket was given empty, nothing was asked` (a
  socket argument present and empty is never the default server). kiro-v3's
  `kv3_pane` stays as a wrapper over this one lookup that turns its codes into
  kiro's report words. `pane_said <code>` is the one sayer; callers test zero
  or non-zero, and gpane's codes stop at its caller (agent_ready still answers 2
  only when the state could not be read). The format text is exactly the one
  validator-2 measured on tmux 3.2a (the isolated runner's) and 3.5a (the live
  image's): a whole expression tmux cannot expand prints the id and no bit and
  is unread; NAMED LIMIT, measured: an unknown field INSIDE the otherwise valid
  comparison gives a legal 0 on every row and reads as not found, which is why
  the only variable parts are the session word and the held name, the suite
  compares the whole argument with the measured text, and any edit of the
  expression is measured again on both versions before it lands. NAMED LIMIT
  (ruling 292-4): the list passes through the shell's command substitution,
  which drops a NUL byte before the check, so a row holding one is not seen
  as malformed. A row of tmux's cannot hold one: `list-panes` builds each row
  as a C string and prints it as one (cmd-list-panes.c at 3.2a and 3.5a; READ
  FROM SOURCE, not measured), and this format prints a pane id and tmux's own
  0 or 1, nothing a window or a session names. Every tmux
  target is a pane id the lookup returned, bound and checked before its first
  use (window verbs too: tmux takes a pane id as a window target, measured on
  the issue), never a name tmux resolves itself (exact, then prefix, then
  pattern); an id names a pane only while its server lives, so after a
  kill-server, `restore --run`, `agent restart` or a relaunch it is looked up
  again. THE ONE EXCEPTION: `new-window` takes tmux's exact session form
  `-t '=live:'`, which means no prefix and no pattern, and no more. A kill after
  a lookup that found the pane reads its own status. `scripts/live-targets.test.ts`
  holds the inventory of every target by verb and class: LEXICAL, a text parse,
  not a control-flow proof; since #292's B1 it holds the final state: every
  target is a checked binding, the exact session form or the caller's
  argument, and the pane list is read only by gpane (and by omp-tools' dump of
  the whole list for a person, which names no pane). A named window's screen
  is read through `screen_at` or `capture_at` (below); a pane's pid or
  command through a binding and `display-message` of the id, a pid read that
  failed dropped whatever it printed. A SCREEN IS NOT DUMPED (#292 B2c,
  rulings 292-12, 292-13): since #283 the runner's filter is the only reader
  of a live run and withholds every unprefixed line, so where a check once
  dumped a pane's screen it prints ONE line with its own prefix that names no
  window: `<what>: read, <N> non-blank lines, not shown`, or `<what>: not
  read: <the word>` (`screen_fact <what> [--socket <path>] <name> [flags]`,
  `slot_fact` of the slot's last read, `text_fact` of a screen already read;
  codex-start's recorder writes no screen and keeps two counters, one
  constant line an event in a file of its own: `screens recorded <S>, polls
  not read <U>`). Inside a printed message, the ONE display reader is
  `screen_tail <n> [--socket <path>] <name> [flags]`: the last <n> non-blank
  lines of one read joined for the message (each followed by `|`),
  `(its screen read, blank)` only when the selection chose nothing,
  `(<the read's word>)` when it was not read, `(its line count was refused,
  nothing was asked)` for a count that is not one to four digits and not
  zero, `(its screen was read and could not be shown)` when the selection or
  the trim failed. It decides nothing and always answers 0. Its calls are held
  by a LEXICAL RATCHET OVER RAW TEXT (ruling 292-17): every occurrence of its
  name in the top-level shell files of docker/live is on its definition line,
  on a comment-shaped line, or inside a match of `$(screen_tail <count>
  [--socket "$S"] <name word>)`, each count asserted (1, 2, 13) and the name
  counted a second time as a plain substring (16): it turns red when a counted
  figure or an allowed class changes (a change in the NUMBER of calls, a call
  written another way, a new comment-shaped line, a longer name holding the
  reader's), and a person reads the line. It does NOT TRACK WHERE A SITE
  STANDS: a call moved in the same spelling to another message, two calls
  swapped, or one removed while another is added change no figure. It does not
  see whether bash runs a match as a substitution (a dollar or a backslash
  before its opening, single quotes around it), a comment-shaped line that
  bash executes (in a quoted text over several lines or an unquoted
  here-document), or a call built at run time. A READING, not a rule: on
  2026-12-13, on #292's B2c round 3, both verifiers read the thirteen lines
  one by one for what the row does not see (what stands before each opening;
  each inside a double-quoted message of ok, bad or say; none in a
  here-document or on a comment-shaped line; no call decides by the reader's
  output). The wrapper inventory's thirteen calls in its class printed are
  validator-2's run and the reviewer's read of the row by source. codex-start's
  recorder counts its first read as a screen whatever it holds. Other unprefixed dumps a check prints (the room's log, the ask
  list, the stand-in's log, the tool rows, pi's recorded messages, omp-tools'
  pane list) are output a live run withholds (#293); reads that feed one printed fact or
  one verdict use one binding or one capture (codex-provider's project-layer
  line: one capture for the verdict and the text it quotes). THE ONE CAPTURE
  (#292 B2a, ruling 292-6): `capture_at [--socket <path>] <id> [capture
  flags]` captures an already checked pane id into ONE fixed slot, `SCREEN`,
  and says the read in `SCREEN_AT`; `screen_at [--socket <path>] <name>
  [capture flags]` looks the window up once (gpane, on that socket) and
  feeds it (the socket word is capture_at's own; empty or missing, nothing
  is asked). Both run in the caller's shell,
  never inside a substitution or a pipeline: their first statement clears
  the slot and assigns the word on every path, and the bytes reach the slot
  only after the capture ended with success. `--socket` is the primitive's
  own word (capture-pane's `-S` is its history start) and refuses an empty
  path; the id must be, entire, a pane id (`%N`): an empty id or a window
  name (which tmux would resolve by prefix and pattern) asks nothing (7, `it
  was given no pane id, nothing was asked`). `screen_said <code>` is the one
  sayer (6 `its screen could not be read`, 7, and 1 to 5 gpane's words;
  `ready_said` says the same words), and a wait on a pane prints its last
  poll's word on its FAIL line (`screen_word`: the word, or `its screen read,
  the awaited text not on it`). A wait states an ABSENCE only when its last
  poll read the screen (`wait_said <seconds> <absence>`: else `timed out after
  N s: <the read's word>`), and only the poll that saw a text announces it
  (restore-evidence's `codex: titled:` line). The inventory
  also classes HOW each capture, display-message and reader call takes its
  status (lexical: condition, assigned and read, a function's last command,
  heading a pipeline, inside an argument's substitution, `|| true`, bare).
  THE READS THAT DECIDE (#292 B2b, ruling 292-9): a pid or command read
  takes its value first, reads its status and holds the value to digits
  (a pid) before it is used, dropping whatever a failed read printed
  (restore-evidence's judge, shell_state and codex verdict; own_tmux's
  server pid); a pane's command is read by ONE `pane_cmd <name>`
  (agent-idle.sh: the command and 0, else the read's word and non-zero), and
  a caller decides on it only through that status. A predicate that passes
  on an ABSENCE passes only on a screen that was READ: an unread one is said
  by name and does not pass (pi-start's startup refusal, codex-provider's
  resume failure), never a false cause (codex-picker never says `answered`
  of a screen it did not read); codex-provider's MEASURED line says
  honoured, not honoured or `not measured: <word>`. omp-tools' list is whole
  only when `/tools` was sent, every page was read and every key sent:
  otherwise `tools()` prints only its first reason and no verdict on the
  list is made. Each fact is said of its own read: restore-evidence's
  omp:unknown names the one that failed (the refusal not seen, an
  envelope, or the shell state not read) and never denies the other. A screen
  shown and the verdict beside it are ONE capture (codex-picker's `shot`
  fills the slot the next line decides from; asks' second read feeds its
  count and the alpha test; pi's footer is quoted and judged from one read;
  pi-start's history counts, an empty slot counted 0, say they count the
  lines through the last non-empty one). THE WRAPPER INVENTORY
  (`scripts/live-targets.test.ts`) is a LEXICAL RATCHET over the scripts as
  they are written today (rulings 292-10, 292-11): it lists the functions
  defined in the one form it reads (`name() {` where a command starts) whose
  body holds a tmux read (capture-pane, display-message and its alias
  display, list-panes, list-windows, show, has-session; any other verb after
  tmux is a named act or fails its row) or calls such a function, to a fixed
  point (the row asserts how many), and classes each call where it stands:
  status-tested (heading no pipeline, no always-true alternative), compared
  whole with a non-empty quoted sentence, printed (alone or through the
  display stages sed, tr, cut, tail, head, sort and a grep that is not
  quiet), or assigned / compared with a variable, listed with one word each
  WRITTEN BY HAND; any other form of the calls it reads is `other`, at 0. It
  turns red when a listed site changes or a plain regression of the planted
  kinds appears. It is NOT a proof: a definition in the keyword form fails by
  name, but one continued over a line end is not seen; an outer command
  deciding on a text it classed as printed is not seen; whether an
  alternative after a failed call can itself fail is not judged; which side
  of an equality with a sentence passes is not seen (an equality whose
  failing side is the pass passes on an unread word), so the compared-whole
  sites are in the hand column too (today the two of restore-evidence's
  self-test wait, where equality is what it waits for); a call built at run
  time, a wrapper passed through a variable and how an assigned output is
  consumed after its assignment (the hand column) are not seen. What holds
  each site is its own row on the line as it stands. Since #292's B2c every
  unread class of the status inventory is 0 and `screen_of` is gone.
  long-echo-b.sh's five tmux reads (pane_fit, the viewport capture, the
  server pid, the pane pid and the window index) take their status inline
  and are not moved onto the slot in this ticket.
  NAMED LIMIT (ruling 291-7, closed by #292): write-guard's `/cost` wait
  (`slash_answered`) answers no when the pane was not found or its capture
  failed, but its FAIL line says only `timed out after 60 s: claude's /cost
  answer`, not which. NAMED LIMIT: a failed
  screen capture that a later poll replaced is not counted on long-echo's line
  (its counts are of store, room and tap reads, ruling 285-4); whether
  long-echo prints the gate's word or counts screen reads is #285's to decide
  in its wiring commit. Every other `tmm agent list` line is display
  only (its output read again by nothing but the tripwire's count), named in
  `scripts/agent-idle.test.ts`.
- **The room is read by ONE bounded reader** (board #293, ruling 293-1 with its
  precisions; delivery D1). `tmm_read <bound> <tmm arguments>` (agent-idle.sh) runs
  one tmm read as a child under timeout's KILL form (a real limit: validator-2
  measured a plain bound returning 124 only after 357 ms around an 80 ms figure
  for a child that ignores TERM), its output into a FILE made for that call and
  removed on every path, read once after the child ENDED: a substitution or a
  pipe would wait for every holder of the output, and a process that leaves the
  tool's group (setsid) outlives the bound (the row plants one and holds that
  the reader returns by its bound; with a substitution it returned after 20 s).
  The bound is `tmm_secs`, 30 s, above the sum of tmm's own configured limits,
  22 s (CONNECT_TIMEOUT 2 s, RPC_TIMEOUT 10 s twice, src-tauri/src/bin/tmm.rs; a
  sum of figures, not a measured maximum). `room_has <bound> <limit> [-F]
  <pattern>` is tmm_read of `tmm log` and the site's OWN pattern and flags
  matched over a here-string of a finished read: 0 seen (ROOM, MATCH, COUNT),
  1 read and not seen (COUNT 0), and not read by its own code: 2 the child
  ended non-zero, 4 an argument refused, an empty pattern included (nothing
  asked), 5 the match tool failed, 6 the file could not be made, opened
  (by the reader itself on a descriptor BEFORE the child starts, so no child
  figure is said of it) or read back. Each reader's FIRST statement
  empties its slots; bytes reach them only after a success. THE CALL HAS ONE
  FORM: `rh=0; room_has … || rh=$?; re=$TMM_END`, then a `case` on `rh`
  (never a bare statement under set -e, never `if !` or `&& … ||`, where 1
  and 2 become one answer); the end code is taken into a local beside the
  code, so a later read cannot change the figure, and the decision is made on
  the code, never on the slot. `tmm_said <code> <bound> <what> <end>` and
  `room_said <code> <bound> <end>` say a not-read code with NO CAUSE: `the room was not read: it ended with <code>;
  its bound <N> s` (whether the bound ended it is never said: a child can end
  with the bounding tool's own code). Since D1 every room read that DECIDES
  goes through it: the eleven that passed on an unread log (pi-start's two,
  omp-resume's sub-agent final, write-guard's unconfirmed, undelivered and
  steer, ctx-echo's report, codex-start's two, codex-picker's two 'answered
  under' tests), the counts (pi-paste's two, codex-picker's two), the one that
  failed as absent (omp-resume's final), the four restart lines a `case`
  judges (omp-resume's two, codex-provider's two) and the ask list's read and
  its `--all` dump (one line through text_fact); the ask list's parser takes
  its own status and two TYPED questions (the document is an object that has
  `asks`, and `asks` is a list), and the one value the site uses afterwards,
  the matching record's `seq`, is held to digits in the shell, on TWO
  channels: the parser's EXIT says the case (0 a record of the WHOLE list
  matched, the first that did, and its seq is the output; 3, a code nothing
  else answers, the list was read and no record matched; anything else not
  usable, a record that is not an object included), so an empty or odd seq
  of a match is never the absence: anything else,
  no output included, is `the ask list was read and could not be used`, never
  an end with no line. `no open ask by lask with its options` is said of a
  list in which no record matched, and is true of every such list whatever
  its records hold. NOT judged (ruling 293-3 (c)): the types of a record's
  other fields; a read that succeeded is judged by the site's own match. An unread log now FAILS by name; a site that passes on
  an absence passes only on the code 1; ctx-echo's verdict on an unread room
  is `not-measured:the-room-could-not-be-read`, whatever an earlier line
  found, never a measurement word. THE RULE OF THAT BLOCK (ruling 293-3): its
  line says `measured-…` only when everything the verdict rests on was read;
  the first thing not read is the word (`unread:<word>`, set once, replaced
  neither by `changed` nor by a later not-read), and a difference that WAS
  measured keeps its own line above. Its settle wait and its store read take
  the rule in D4 and D3.
  `scripts/live-room.test.ts` runs the readers over a stand-in tmm and every
  changed site's own lines, cut from the file, three times (seen, not seen,
  not read) with three outcomes; a site added or lost changes its count (22).
  OPEN until #293's D4: the room's WAITS (27, thirteen of them in
  `timeout … bash -c` strings) and its displays inside messages still read
  `tmm log` directly; they fail closed (an unread log is "not yet" until the
  deadline) but their FAIL lines do not say whether the last poll read the
  log. The store (D3) and the process list, inbox and tmux lists (D2) follow.
- **A new check polls, never sleeps** (process.md § 4, board #208): every
  state it relies on — the CLI ready, a turn running, a row confirmed, a
  reply recorded — is read from the pane, the log or state.db with a
  deadline. The two checks added on 2026-11-08 (#85 `pi-paste`, #86
  `pi-tools`) first shipped with guessed `sleep`s copied from the older `pi`
  check and were each returned once for it (retro, #85 note 26); the older
  check is no exemption.
- **The rig files are a shared boundary** (`docker/live/live-check.sh`,
  `scripts/live-docker.mjs`, `docker/validator/Dockerfile`, this list): two
  tickets that add checks in parallel collide here (#85 vs #86 and #87,
  2026-11-08: a squash conflict, one rebase). Announce before touching them;
  whoever lands second rebases.

- **The image** is `docker/validator/Dockerfile`'s `live` target: this
  checkout's `server` and `tmm` built inside, and the CLIs pinned to the
  versions measured on this host: claude 2.1.319, codex-cli 0.166.0, omp
  and pi by the build arguments `OMP_VERSION` and `PI_VERSION` (board #281:
  18.22.2 and 1.7.0, the versions this project's users run; omp is the npm
  distribution under Bun, @oh-my-pi/pi-coding-agent (the owner's host runs
  the standalone omp binary of the same version), and pi is
  @earendil-works/pi-coding-agent, board #71), dsh 0.2.0-rc.2 (npm, @deepseek-ai/dsh, board #87; its checks need no key: a loopback stand-in answers it), with Bun 1.4.4 for omp (its package's `engines` names
  `bun >=1.4.4`; round 1, validator-2: without it `omp --version` failed with
  `env: bun: No such file or directory`). Measured in the built image: each
  `--version` answers its pinned version. kiro-cli 2.37.1 and kimi 2.5.1 have no public pinned install
  measured, so they are not in the image and nothing fakes them. Every CLI's
  no-update switch is set. **What "measured on" rests on: THE IMAGE** (board #281, rulings 281-1
  (2) and 281-5): pi and omp are each installed ONCE, by one global install
  line, at the version of one build argument, exported as
  `TMM_LIVE_PI_VERSION` and `TMM_LIVE_OMP_VERSION`; a check on an image that
  names no pin FAILS by name. Measured in the image on both pins (no network,
  no credential; 2026-12-12, the new pins' image e0067c75edb5 and the old
  pins' ab6331e64d7c): every package.json under node_modules parsed (1,130
  and 1,231), exactly one of each package, at the pin; every pi and omp a
  PATH lookup finds (all matches): one each, a link into that package, and
  none in the directories the product's recipe PATH puts ahead of it except
  tmm's own directory, which holds those same two entries (read on
  e0067c75edb5 as the container user: the guard's directory absent at rest,
  the gateway writes only `tmux` there; the five home bins absent; only the
  kiro checks create `~/.local/bin`, with kiro-cli alone); one
  manifest between each CLI's script and its package root; each pane's
  foreground group at rest is the CLI alone, its executable the image's own
  interpreter. Since cell 2 is gone the image holds ONE pi and ONE omp, so
  the cause of #280's wrong cell (two installed versions and the product's
  PATH order) is absent by construction. **MEASURED ON THESE PINS** (board
  #281 delivery C, 2026-12-13; one at a time from a clean detached c42be5d4,
  each image's layers 1 to 7 equal to the cached reference's, the records on
  #281): pi, pi-tools, asks, pi-paste, pi-start, page, write-guard, omp-tools,
  omp-resume, restore-evidence, restore-pi and ctx-echo each exit 0;
  long-echo exit 1, with the reason agent-status.md gives under its table;
  every pane read line printed `pin` at the image's pin. **The pane read is a PRINTED LINE
  and is NOT ESTABLISHED:** every pi and omp check prints, per
  BACKEND AND FACT (its answer, or omp's tool list), `<backend> <when>: pane
  read, not a verdict: <answer> <versions>; the pin <pin>` (`pane_note`,
  live-check.sh), and no check's exit depends on it. The line names the
  backend, never the agent: an agent's name is composed at run time in six
  checks and the filter would cut it (ruling 281-5, note 125); checks with
  several agents of one backend (pi-start's ten, restore-pi's two) print
  equal lines for different panes, and nothing rests on telling them apart.
  The versions are printed with a blank after each comma between them, so
  each is its own token (two omp versions in one token, ten digits, would be
  cut; note 139). NAMED LIMIT of the filter: a SINGLE version of more than
  eight digits is cut to an ellipsis (a row holds that form as cut). The reader
  (`pane_answer`, one program from the pids to one closed answer: `pin`,
  `other`, `several`, `none`, `unreadable`, `relative`) was held four times on
  an inert input that it read as pi (an unrelated process with the path as an
  argument; a nested package or a name in a nested field; an unreadable
  manifest or a relative script; last, a directory in the script position,
  read from its parent's package), and the cap of rulings 281-3 and 281-4 made
  it a line. Its known holes, besides the directory entrypoint: a process
  whose executable link, arguments or environment cannot be read is passed
  over like one that is not the CLI. A pane-level proof is #290. NAMED LIMITS:
  a process that sets its own `_` by hand could misname pi's package; the
  foreground group after a real turn is first seen in a live run.
  long-echo reads its pi and its omp pane once each, after that backend's
  control line reached the tap (`after its control line`, #281 delivery C),
  so all thirteen checks print the line. There is one cell: #280's second cell (a newer pi and omp put on
  PATH at run time) is removed, since with the pins moved it would run the
  same versions again; an image of OTHER pins, the control for a red, is
  built from a scratch worktree of the same commit whose only change is the
  two `ARG` defaults (the `[live]` line then says `dirty`). **A rig proves its build by its stamp** (board #122,
  builder, 2026-11-12): the image's cargo cache mount keeps build output
  between builds, so an image built for another commit can carry the previous
  build's binary unless the cache key (`SOURCE_COMMIT`) changes; before any
  rig evidence counts, read `tmm gateway status` inside it and write the
  `build` sha next to the pinned tip. A stamp that differs is not evidence.
  **The run uses the image it built, by its id** (board #281, ruling 281-1
  (3)): the build writes the id (`--iidfile`) into a directory of the
  runner's own, the runner requires its exact form (`sha256:` and 64 hex
  digits; measured on this host's docker: 71 bytes, no newline) before it
  builds the run's arguments, removes the file as soon as it is read, and
  passes the id to `docker run`; an empty or malformed file fails the run by
  name and no container is started. Before #281 every run built and ran the
  one shared tag `tmm-live:local`, so two agents' builds could swap each
  other's image under a run. The image is UNTAGGED (ruling 281-2 (5)): an old
  one is dangling and a plain `docker image prune` removes it, where a tag per
  commit would keep every build and cost this machine's disk; the `[live]`
  line names the id's short form, which finds it. NAMED LIMIT: between the
  build and the run the image is held by no container, so a prune in that
  instant can remove it. **The `[live]` source line** says `commit
  <sha>` or `the commit could not be read`, and the tree as ONE closed word
  from `git status --porcelain --untracked-files=normal` (the mode on the
  command, since a config's `status.showUntrackedFiles=no` would hide an
  untracked file the build still copies): `clean` only when git ran, ended
  with 0 and printed nothing; `dirty` when it printed something (never the
  paths); otherwise `the tree's state could not be read`. A run from a dirty
  tree earns no gate credit as exact (#279's run 3). NAMED LIMITS: the state
  is read a moment before the build reads the tree, and a change in those
  seconds is not seen; a file git IGNORES is not seen by it, and the build
  context still copies some: by source, `.dockerignore` excludes the root's
  `temp`, `node_modules`, `target`, `src-tauri/gen` and the rest it names,
  but `COPY public` takes the git-ignored `public/fonts/`, and the
  git-ignored patterns that hold at any depth (`._*`, `.nfs.*`, `temp/`,
  `*.db` and its `-wal`/`-shm`) are copied where they occur under `public/`,
  `src/`, `src-tauri/`, `crates/noise-frame` or `assets/skills`. The image carries `/etc/teammux-live-rig`, the
  only place `scripts/scratch-env.mjs` agrees to run (with `/.dockerenv`); on
  the host it refuses and names this command.
  A check body live-check.sh sources, run directly: testing.md (#282).
- **Credentials** (owner, 15:26: copy or map them from this system). Only the
  measured files are bind-mounted, each READ-ONLY, under `/stage`:
  `~/.codex/config.toml` and its `*.config.toml` layers, `auth.json` and
  `.env` when present, and `~/.claude/settings.json` (its env block and its
  `apiKeyHelper`, `printenv <NAME>` here, which the image has).
  `~/.claude.json` is not needed. The container's entrypoint COPIES them into
  its own HOME, so a CLI writes only its copy. A link is refused, never
  followed into a mount. Environment credentials (`UST_API_KEY`, which the
  codex config names by `env_key`, and the `ANTHROPIC_*` names) pass as
  `docker run -e NAME`, by name only. No value is ever in an argv, a log, the
  image or a file in the image. Nothing else of the host is mounted: no HOME,
  no `~/.config/teammux`, no socket.
- **Where the credentials live inside the container** (board #224,
  2026-12-11). Since #210 a tmux server the GATEWAY starts takes the user's
  LOGIN environment (`login_env`: the login shell run once), never the
  gateway's own, so a variable docker passed to the entrypoint never reached
  an agent's pane (measured on #220 at 788b1c24: pi "No API key found for
  ust", codex "Missing environment variable: UST_API_KEY", omp 401; every
  check that needs a model answer failed). The rig now gives the container's
  own user the credential the way a person has it: `scripts/live-docker.mjs`
  passes the NAMES it passed (`TMM_LIVE_CREDENTIAL_NAMES`, names only; not
  for `kiro-v3`, `kiro-ctx` and `kiro-help`, which keep #226's arrangement), and the
  entrypoint writes those values with bash's own `printf %q` into
  `~/.teammux-live-credentials`, created under `umask 077` (0600 from its
  first byte), sourced from `~/.profile` and `~/.zprofile` (and
  `~/.bash_profile` when it exists). Its one output line names the names and
  the login shell, never a value. A value the rig itself sets later for its
  agents goes into the same file (`login_export`): the dsh stand-in's
  `DEEPSEEK_*` and a check's PATH with a newer CLI. The file is the
  container's, never the image's or the host's, and goes with the container.
  So `restore-pi` no longer starts each tmux server itself: every server is
  the gateway's, from `login_env` (its first live proof).
  The source line is added to each startup file only when it is not there
  yet, so a second run of the entrypoint does not repeat it (a container
  starts fresh anyway). The values are in bash's `printf %q` form, which the
  login shell reads because it is bash; a value holding a control character
  is not supported.
- **What a live run may write: one filter at the one sink** (board #283,
  rulings 283-1 and 283-2, 2026-12-12). Since #224 every pane of a
  gateway-started server holds the owner's credentials, and the checks print
  pane screens, a CLI's own lines, room rows and the gateway's log through
  dozens of paths (counted on #283: 46 `capture-pane`, 40 `tmm log`, 25
  `2>&1`, …). So the rule closes where bytes LEAVE, not where they come
  from: the container's stdout and stderr, and the daemon's json log of
  them. `scripts/live-docker.mjs` runs every check with `--log-driver none`
  and with docker's stdout and stderr piped through `runFiltered`, their only
  reader; nothing else runs the live image. What passes: whole non-empty
  lines (LF and CR both end one, so CR LF is one end and an empty line is
  dropped uncounted; at most `LINE_CAP` = 4,096 characters; an unterminated
  or longer line is withheld whole) that begin `live-check: <the check being
  run>: ` (smoke, the script's final block, names its two backends instead,
  `live-check: codex: ` and `live-check: claude: `, read from its loop; and
  the entrypoint's one line `live-check: credentials for the login shell: `,
  #224's evidence, only as the FIRST such line and before any line of the
  check, on either stream, in every mode); a written line beginning `[live]`
  is the host's alone and is withheld from every container, kiro-v3,
  kiro-ctx and kiro-help included; the rest
  is cut at blanks into tokens, each whole or not at all: every character
  printable ASCII or one the script's own text holds, every word (a maximal
  run of `[A-Za-z0-9]`) a word of the script's text or digits, and at most
  `NUMBER_DIGITS` = 8 digits in the whole token, every digit counted, those
  inside a word of the script too; a token that fails is shown
  as `…`, and the filter writes one space between tokens (a TAB or a run of
  blanks from the container is never copied). Every one of these is decided
  at ONE emit point, on the FINAL text after every normalisation, which also
  writes the line's end (ruling 283-3 (A): each hole found in rounds 1 and 2
  was a test made on the input before a later step changed what was
  written). The word is cut that small so
  that a version (`2.1.319`) and a date (`2026-12-11`) pass without a grammar
  written for them. The 8 is derived from the longest tokens the checks
  print: a date (8 digits) and codex-limit's first bisection bound, 64 MiB =
  67108864 bytes (`hi=$((64 * 1024 * 1024))`); a version, a time, a pid or a
  count holds fewer, and digits printed in groups (`1234-5678-9012-3456`)
  count as one token's. The vocabulary is the whole text of the script the
  container runs, read at the run: live-check.sh with the check bodies it
  sources (long-echo.sh and its shared part long-echo-lib.sh, #285; restore-evidence.sh, #281), and for kiro-v3
  also kiro-v3.sh and kiro-export.mjs (kiro-ctx: kiro-ctx.sh too). WHAT THE THREE KIRO CONTAINERS WRITE, by
  source: kiro-v3's and kiro-ctx's steps run in a child whose output goes to its own
  `log.txt` (kiro-v3.sh `exec </dev/null >"$out/log.txt" 2>&1`), so its
  stdout holds the entrypoint's lines (the credentials line with no names:
  neither gets any of the general list), its `live-check: <check>: FAIL …`
  lines, and its export program's closed report, written bare (`step N
  <name> ok`, `tripwire 0`): those lines are judged with no prefix, by its
  scripts' words. kiro-help's container holds no key (no name passed,
  `--network none`); it writes the entrypoint's lines and `===== kiro-cli
  <args>: stdout|stderr|exit` around kiro's raw help, judged by its lines
  and characters only. It FAILS CLOSED: a vocabulary that cannot be read
  runs nothing; an exception in the filter, a read error on either pipe, a
  write error on this process's own output, docker's spawn error or an
  exception at the close withholds everything after it and answers
  non-zero. EVERY CONTAINER HAS A HARD LIFETIME (ruling 283-4 (H)): the
  runner starts it with coreutils' `timeout` as the entry
  (`--entrypoint timeout … --kill-after=30s 2700s live-check <check>`, the
  entry named as the Dockerfile names it, held equal by a row): TERM at the
  limit, KILL 30 s later, so the entry script ends whatever it traps; the
  container then ends because its first process (`--init`'s, whose child
  timeout was) exits, which takes the gateway, the tmux server and the
  agents still running with it, and `--rm` removes it. The 2,700 s is
  derived: the longest check measured on this host, restore-evidence, took
  1,287 s for the whole runner (#224, image build included); twice that,
  up to the next quarter hour. This bound holds even when the runner itself
  is killed with a signal it cannot catch. GIVING A PROCESS UP IS ONE
  FUNCTION (ruling 284-1, `giveUp`): kill it, destroy every stream the
  runner holds from it, stop referencing it, and end at once, never waiting
  for its close. Every road on which the runner stops waiting uses it: the
  kill's deadline or error; the docker client's deadline (the limit plus the
  grace plus 60 s), its error after the start, any filter failure; and a
  client that EXITED while a descendant keeps its pipes, so no close comes:
  after 10 s (the kill's figure REUSED, not derived: what is left after the
  exit is at most what the pipes' buffers held) it is given up and the run
  answers non-zero, since what stayed in the pipes was not judged. What the
  runner starts and holds (the table in `scripts/live-docker.test.ts`, held
  to the spawn calls by a row, and, since #281, to the import list: each
  imported function's own source says whether it starts a process, so one
  started inside an import is counted too): the client, whose stdout and
  stderr the filter reads; `docker kill`, with no stream and a 10 s deadline
  (docker stop's default grace, the longest docker itself waits for a
  container to end; a kill has none); `docker build`, with inherited output
  and NO BOUND (it runs before any container and any credential, a hanging
  build has not been observed, and a signal to the group ends it); and git
  twice through one call site (`git rev-parse` for the stamp, which
  `sourceRevisionEnv` runs through the runner's own git, and `git status`
  for the tree's word; #284's table had missed the first), synchronous,
  before the build, no stream held after it returns, NO BOUND as the build,
  the repository at the checkout whatever `GIT_DIR` and its kin say
  (`git-env.mjs`'s `withoutRedirects`). THE ONE
  ENDING, once: a clean zero exit first waits, within the same 10 s
  (reused), for the writes already begun on the runner's own output, and a
  write that failed or did not complete makes the run non-zero (ruling
  284-2 (2): validator-2 measured a late EPIPE under a clean 0); then the
  count of what the filter withheld (where the run failed before its
  filters had ended, of what they had read: an unterminated last line and
  what stayed in the pipes are not counted; 284-3 (2)), the host's exit line, and, on every end that is
  not a clean zero exit (a plain failed check included), ONE `docker kill`
  of the exact name and one neutral line of what was asked and what docker
  answered, with the limit; it infers nothing about the container (after a
  plain failed check the container has normally ended and the kill's
  non-zero answer means nothing), nor that docker took the kill. A run in
  which docker never started asks nothing and says so once. The runner's
  process then ends through `exitWhenWritten`: an output the run already
  waited for in vain is not waited for again, so it leaves AT ONCE and
  non-zero, at the one bound (284-3 (1)); otherwise by itself when its own
  output's writes complete within 10 s, or at once and non-zero. THAT BOUND
  HOLDS FOR A PIPE (measured by builder-2 and validator-2 on #284: a Node
  pipe's writes buffer inside the process, whose timers still run, so a
  reader that stopped reading cannot hold it). NAMED LIMIT: when the
  runner's output is a TERMINAL whose reader has stalled, Node writes it
  synchronously, the write blocks the process and no bound of the runner
  can fire: it does not exit until the terminal reads again (validator-2,
  a private PTY: the armed timer did not run); the container is still
  ended by its own hard lifetime. A file as the output was not measured. A
  live run started through `tmm task` writes to a tmux pane, a terminal
  tmux keeps reading. AN
  INTERRUPTED RUNNER (SIGINT, SIGTERM, SIGHUP, registered with `on`;
  `onSignal`, ruling 284-2 (1)) shares the run's one record: the first
  signal's code is latched and a further signal changes nothing; with the
  kill not yet asked the run is given up and the one ending asks it (if
  the ending is waiting for its writes, the signal ends that wait at once:
  a signalled run is not clean whatever the writes do); with it in flight
  the helper keeps its own deadline; then, the ending complete (the count
  line once, the signal's line after it), every process still running is
  given up and the runner exits 130, 143 or 129. The RUNNER never starts a
  second kill and never cuts the first; its bound in every state is the
  kill's deadline, one figure. But a terminal's Ctrl-C and `tmm task stop`
  signal the process GROUP, so a kill in flight is signalled too and then
  answers "ended by a signal"; the rows signal the runner's process
  alone. THE EXIT LINE FOLLOWS THE RUNNER'S OWN CLOCK
  (284-1 (6), as amended): 124 and 137 always print both figures (`exit
  124 after N s; limit 2700 s, kill 30 s after`, the elapsed time rounded
  DOWN, so a reading is never shown on the other side of a boundary, which
  are whole seconds), and the clock can only EXCLUDE: the client starts
  before the container, so a run shorter than the limit was not ended by
  it, and a 137 shorter than the limit plus the grace was not its KILL; at
  or past those the line says only that the limit can have ended it. The
  other sources found are named every time: for 124 an inner timeout of the
  check that ends the script (codex-limit's `honoured()` was one: `timeout
  240 codex exec` inside a command substitution, called bare under `set -euo
  pipefail`, ended the script with 124 and no line of its own, measured on
  #284; since #281 each of its two turns prints its own FAIL with the step,
  the exit code and the seconds, the clock only excluding; by source the
  others are inside an if, a || or a &&, two in helpers whose callers are,
  and kiro-v3's under errexit off, so none is known),
  for 137 a `docker kill` or the kernel
  (out of memory). 125, 126 and 127, which docker and timeout share, are
  said for both readings
  (failed before the check, could not be invoked, not found). The host's
  own `[live]` line counts the non-empty lines and the tokens it withheld. A
  source row checks that every `live-check: <name>: ` the script writes
  names a check of its case list or a stated exception (smoke's `$b`,
  `$check`, the in-image refusal, the catalogue error), so a check that words
  its verdict under another name is found without a live run. WHAT THIS IS:
  a bound on secrets in what is WRITTEN (the terminal, a log, a task's last
  lines, the board). It is not 226-11's closed grammar: text made of the
  script's own words still passes in a pane's order, and a pane could forge
  a prefixed line, so THE EXIT CODE IS THE VERDICT, never a printed word.
  The host itself is protected only by the rule that no agent reads or
  prints a value: anyone who can run docker here can read a running check's
  environment (`docker inspect`), its files and panes (`docker exec`), and
  this user's processes' environments under `/proc`, and every agent's login
  environment holds the keys, which is how they are passed by name at all.
  NAMED LIMITS: prose of the script's words passes (`FAIL (the model call):
  answered ready`); a token whose every piece is a short word of the script
  passes; a value made only of digits and the script's words passes (an
  address such as 10.0.0.12:80); a one-letter word passes, so a value spelled
  one character a token would; a version with a `v` prefix (`v18.15.0`) is
  withheld unless the script holds that word; and a red whose check has no
  word for its cause cannot be diagnosed by an agent (#224's own cause was
  read from a pane's error row, `No API key found for ust`): a person runs
  docker by hand. The cure for that is a closed class at each failure site
  in the checks' file, its own ticket when such a red first costs time. Not
  built: a raw switch for a person, and masking of known values (one
  mechanism). #258's ctx-echo keeps its verdict word and its version line;
  what was typed and what the hook held stays in the container.
- **Unexplained, smoke** (board #283, 2026-12-12, on builder-2-283 at
  7aab6da4's tree, this host's Docker): one run FAILED `live-check: codex:
  FAIL (no answer in 180 s)` and `live-check: claude: FAIL (no answer in 180
  s)` (a 535 s run), then the one neutral line of an unclean end; the two
  reruns passed, and restore-pi and codex-limit passed on the same tree.
  The filter withheld the panes, so its cause could not be read by an agent
  (283-1's named cost). Not explained; a green rerun does not close it
  (253-5).
- **Unexplained, codex-start** (board #224, 2026-12-11, 22:45 to 22:53 UTC, on
  builder-2-224b before c6d4aa3d, this host's Docker): one run FAILED
  `timed out after 180s: csq's busy-a`, its other rows passing: cs1 to cs8
  answered and were each reported as one prompt; csq's `busy-b` was sent
  while csq was running with 2 rows pending, and afterwards `each line
  reported as one prompt`. The pane was not captured by the check, and the
  run's full log was overwritten by its rerun (the runner wrote one file a
  check; it now writes one a run), so only those lines remain. The rerun
  PASSED. Not explained; a green rerun does not close it (253-5).
- **Model catalogues** (board #166, 2026-11-18: codex 0.166's own catalogue
  has no gpt-6.2, so the owner's `config.toml` names one with
  `model_catalog_json`; the rig staged the config but not the file, and codex
  in the rig ended with "No such file or directory"). Each catalogue a staged
  codex config names (every assignment of that ONE key, in `config.toml` and
  its layers; a commented line is none) is staged read-only as
  `/stage/codex-catalog/<sha256 of its path, 16 hex>.json`, once per path.
  What the rig reads is an assignment LINE that begins with the key, in any
  table (`[profiles.x]` included). A dotted key
  (`profiles.x.model_catalog_json = …`), valid TOML too, is read by neither
  the host nor the entrypoint's check: such a config still fails inside
  codex, not by name (the known limit; reviewer, #166 note 10).
  The host script is the ONE reader of the configs' grammar: it hands the
  container the (original path, staged name) pairs in `TMM_LIVE_CATALOGUES`,
  a variable the rig sets itself, by value (paths, not credentials; no host
  file). The entrypoint copies each catalogue into its HOME, replaces those
  literal paths in its COPIES of the configs, and fails, naming the line, if
  any `model_catalog_json` there names anything else. A catalogue that is
  absent, a link, not a regular file, unreadable, a relative or `~` path
  (codex's own resolution of those is not measured here) or not one plain
  string refuses the run before docker builds or runs anything, naming the
  config and the path. The run prints which catalogue each config ran with;
  the host snapshot covers every named catalogue. **A path the mount record
  cannot carry** is refused the same way, for EVERY staged source (configs,
  credentials, catalogues), at the one place the `--mount` argument is built
  (`mountArg`), naming the path and a catalogue's config (round 1, validator
  note 5: a readable catalogue named `a,b.json` passed staging and failed
  inside docker). Docker reads `--mount` as ONE CSV record (docker/cli
  `opts/mount.go`: encoding/csv, each field split at its first `=`, its value
  compared with its trimmed form); measured on docker 29.9.2 here: `,` and
  `"` do not parse, a newline ends the record, trailing whitespace is
  refused, while a space inside, `=`, a tab and `'` mount literally. So
  exactly `,`, `"`, CR, LF and leading or trailing whitespace are refused. No
  quoting scheme: a refusal is the smaller, closed rule.
- **The proof** is the host's own: before and after the run, the script
  snapshots an ALLOW-LIST of the user's config, credential and link paths
  (the files above, `~/.claude.json`, `~/.config/teammux/config.toml` and
  every link in `~/.local/bin` by its target) and fails, naming each path, on
  any change. An unreadable path fails too, and so does an entry of a dir that
  can be listed but not searched (round 1, validator-2: its links had vanished
  from both snapshots). An allow-list, because the user's
  own CLIs write their sessions and history meanwhile.
- **Measured** 2026-11-06 15:3x: the managed codex and the managed claude each
  answered `ready` inside the container, and all 24 host paths were unchanged.
  Without credentials each agent starts and its turn is reported skipped,
  never passed.

### A scratch gateway never reaches the live tmux server (board #14)

A scratch gateway or server you start from an agent's pane (or any shell
inside tmux) inherits `TMUX` and `TMUX_PANE`, and `src-tauri/src/tmux.rs`
reads `$TMUX` BEFORE `TMUX_TMPDIR`: the server then drives the LIVE tmux
server, whatever `TMUX_TMPDIR` says. The pane also carries `TMM_SOCKET`, the
live gateway's local socket, plus `TMM_PROJECT` and `TMM_AGENT`.
Incident 2026-11-05 (builder-3, #6 at about 06:10 and #7 at about 06:57 and
08:06): three scratch gateways started this way used the live tmux server,
and the 08:06 one's UI listed the live sessions. The live `tmux
list-sessions` was unchanged and the scratch stores held no projects, so
nothing was restored; option or hook writes could not be ruled out.

Start every scratch process through `scripts/scratch-env.mjs`, which gives it
`isolatedEnv` from `scripts/test-rust.mjs`, the same environment every Rust
test run gets. That drops `TMUX`, `TMUX_PANE`, `TMUX_SOCKET` (Config prefers
it to `TMUX_TMPDIR`), `TOKEN` and every `TMM_*`, and puts `TMUX_TMPDIR` and
the XDG roots under one private dir. It also makes every level of the
server's config root 0700: the store refuses a `state.db` under any level
others can change, and `mkdir -m 700 -p` sets only the last one.

```bash
D="$(mktemp -d)/gw"                                   # never /tmp itself
node scripts/scratch-env.mjs run "$D" --port 19951 -- src-tauri/target/debug/server
node scripts/scratch-env.mjs check "$D" --gateway     # exit 0, or says what routes elsewhere
node scripts/scratch-env.mjs check "$D"               # AGAIN before deleting: the user's CLI links
kill "$(cat "$D/pid")"                                # by its own pid, never pkill -f
tmux -S "$D/tmux-$(id -u)/default" kill-server          # its socket, by name (the tmux guard refuses a bare kill-server, #209)
```

- **Configured before the first launch.** `--port` writes
  `$D/xdg-config/teammux/config.toml` (`127.0.0.1`, that port, a random
  token, mode 0600) before the server starts, so it never binds the default
  port 9899, the live gateway's; `--port 9899` is refused. Reviewer's P2 on
  `dc5a1aa6`: the first recipe launched once on the default config and then
  restarted.
- **`check <dir>` compares values, not names** (reviewer P1-R1 on
  `dc5a1aa6`; validator reproduced it): a variable that is merely SET proves
  nothing. An empty `TMUX_TMPDIR` is treated by tmux as unset and falls back
  to `/tmp`, which here IS the live socket root. The check fails unless:
  - `<dir>` is an absolute, existing directory of yours at 0700 and not `/tmp`;
  - the process in `<dir>/pid` has `TMUX_TMPDIR` exactly `<dir>`, and its three
    XDG roots exactly the ones under it;
  - it kept no `TMUX`, `TMUX_PANE`, `TMUX_SOCKET`, `TOKEN` or `TMM_*`.
- **The environment is read per platform, and unreadable FAILS** (board
  #30). Linux reads `/proc/<pid>/environ`. macOS has no `/proc`, so `check`
  reads `sysctl(KERN_PROCARGS2)` for the pid through the host's
  `/usr/bin/python3` (ctypes; no root for our own processes): argc, the exec
  path, padding, argv, then the environment, every string NUL-ended, up to an
  empty string before the kernel's apple strings (measured on clawdbjs, macOS
  27.0.1, for #27). Every boundary is the kernel's, so an argv word or a value
  such as `NOTE="diagnostic TMUX_TMPDIR=<dir>"` never reads as a variable.
  Round 1 (reviewer P1-R1): the first reader used `ps -E`, which joins argv
  and environment with spaces, so that value forged a private `TMUX_TMPDIR`
  where Linux finds it unset. An environment that cannot be read is a failure
  with its reason, never "nothing found" (#26's lesson): the kernel shows no
  environment (a platform binary such as `/bin/sleep`), the bytes are cut
  short, the pid is gone or not ours (`EINVAL`), python3 is missing, or the
  platform is another. Before #30 the check died with
  `ENOENT /proc/<pid>/environ` on macOS and the environment was inspected by
  hand.
- **`--gateway` asks the gateway itself.** It plants a `scratch-env-marker`
  session on the private tmux server, then calls the gateway's own
  `list_sessions` with the scratch config's token. The gateway must list
  exactly the private server's sessions, the marker included. An empty
  `tmm project list` is NOT that proof: it is stored and adopted state, and is
  empty before adoption even on the wrong tmux. Measured 2026-11-05 from an
  agent pane: the scratch gateway listed `[scratch-env-marker]` while the live
  server held five sessions.
- **No CLI updates itself from a scratch run** (board #48). Incidents
  2026-11-06 08:00, 08:55 and 09:11: a scratch claude ran its updater under
  the private `XDG_DATA_HOME` and the REAL `HOME`, installed into
  `<dir>/xdg-data/claude/versions/`, and relinked the user's real
  `~/.local/bin/claude` there. Once the dir was deleted, every claude on the
  host failed to start (`claude: not found`). Measured on claude 2.1.319 with
  a fake HOME: the relink came within 10 s of its first screen, and with
  `DISABLE_AUTOUPDATER=1` it did not come in 60 s. So `isolatedEnv` sets each
  installed CLI's switch, over the caller's value (`UPDATE_SWITCHES` in
  `scripts/test-rust.mjs`): claude `DISABLE_AUTOUPDATER=1` and
  `DISABLE_UPDATES=1` (both documented; the second also blocks a typed
  `claude update`), kimi `KIMI_CODE_NO_AUTO_UPDATE=1`, and kiro
  `KIRO_NO_AUTO_UPDATE=1`. kiro's is read by kiro-cli-chat 2.37.1 but is not
  documented; its documented door, the setting `app.disableAutoupdates`,
  lives under the real HOME and so cannot be set for one scratch run. codex
  (a manual `codex update`; the managed launch already sets
  `check_for_update_on_startup=false` and `--no-daemon`) and omp (a manual
  `omp update`) needed none: neither changed a link in 90 s.
- **The switch has to reach the PANES.** A pane inherits the private tmux
  SERVER's environment from the moment the server started, not the
  gateway's. The 09:11 relink happened with the switch set on `run` alone,
  because `check --gateway` had started the server first with its own
  environment. Now every starter (`run`, `check`, `test:rust`) uses
  `isolatedEnv`, and `check` reads the running private server's
  `show-environment -g` and fails if a switch is missing, which is the shape
  a hand-started `tmux` gives. Live (2026-11-06, a real managed claude
  2.1.319 under this script): the claude process carried both claude
  switches, and after 80 s `readlink -f ~/.local/bin/claude` was unchanged
  and `<dir>/xdg-data/claude` did not exist.
- **The guard.** `run` writes `<dir>/real-links.json`, every symlink in
  `~/.local/bin` and `~/.kimi-code/bin` with its target. `check` fails on any
  of those links that now resolves inside `<dir>`, names what it pointed at
  before, and prints the `ln -sfn` that repairs it, shell-quoted. Run `check`
  again BEFORE deleting a scratch dir. It reports and never repairs. Round 1
  (reviewer P1-R1..P2-R3, each reproduced by validator): **only what was
  observed counts.** A link dir, link or target that cannot be read (EACCES,
  EIO; only ENOENT is absence) fails `check` with its path and reason, and the
  all-clear line is then never printed. A private tmux server is "none" only
  when tmux itself says so (`no server running on …`, or `error connecting to
  … (No such file or directory)`, measured on this host's tmux). Any other
  answer (`Permission denied`, tmux missing) fails, because a server that
  cannot be asked is not proven safe. A confirmed-absent server has no panes,
  so it passes even with a gateway recorded. Targets and the scratch dir are
  resolved the way the KERNEL resolves a path (`resolveOnDisk`, round 2):
  component by component from `/`, each symlink followed when it is met, and
  `..` applied only after that, so `alias/../v/cli` lands at the parent of
  alias's target, not alias's. Node's JS `realpathSync` normalises `..`
  lexically first and gets it wrong; the tests compare against
  `realpathSync.native` (libc `realpath`). The raw link text is kept until
  then, never `path.resolve`d. Only a component the filesystem says is
  missing (ENOENT) takes the dangling fallback (the rest as written, below
  what exists), so a link into a deleted scratch dir is still reported. Any
  other error on the way (EACCES on a directory that cannot be searched, EIO)
  and more than 40 symlinks (ELOOP) make the target UNKNOWN, and `check`
  fails naming the link and the reason. An alias of the dir, `..`, a trailing
  slash or macOS's `/var` → `/private/var` therefore cannot hide a link. A managed claude OUTSIDE scratch relinks within the
  real install (orchestrator 09:31: builder-3's fork moved it to 2.1.318). That
  is #50's fix at the source (claude's launch env), not this script's.
- **A scratch home gets COPIES of the user's CLI config, never links**
  (board #54). Incident 2026-11-06 14:00:38 and 14:20:04: a live check edited a
  scratch codex home's `config.toml` to point codex at a fake provider. That
  file is a symlink into the user's real `~/.codex/config.toml` (the managed
  render links it by design, `inherit_codex_system_files`), so the write
  changed the user's provider URL, and every codex started in the next
  20 minutes read a dead port. Measured on main 05a548c7 with one managed agent
  of each backend under this script: only codex links outside its home
  (`config.toml` and `*.config.toml`, plus `.env` and `auth.json` when the user
  has them); kiro's one link points INTO the home, and claude and kimi copy.
  So `run` sets the gateway's `CODEX_HOME` to `<dir>/codex-user`, which
  `codex_user_home` reads, and fills it with 0600 copies of exactly those files:
  the scratch's codex homes link the copy. `run` also writes
  `<dir>/real-config.json`, the sha256 of each real file a render links or
  reads (`~/.codex`'s linked set, `~/.claude/settings.json`,
  `~/.kimi-code/config.toml`). `check` fails when the gateway's `CODEX_HOME` is
  not the copy, when any link under `<dir>` or under a scratch workspace's
  `.tmm/agents` (the projects the scratch store declares) resolves outside
  `<dir>` and those workspaces, naming it, and when a real config's hash moved,
  naming the file. Round 1 (validator-2 F1 on `80ce562b`, live): codex 0.166.0
  links its own arg0 helpers (`tmp/arg0-linux/<id>/apply_patch`, `applypatch`,
  `codex-linux-sandbox`) to its executable, so `check` was red on every codex
  run. A link whose real target is the executable of a NAMED agent CLI
  (`CLI_PROGRAMS`: claude, codex, dsh, grok, kimi, kiro-cli, omp, found on the
  gateway's PATH and the user CLI bins a managed pane adds) passes; a link to
  any config, credential or data file, or to any other executable, still fails.
  Round 2 (reviewer P1-A/B on `40ed7067`, both reproduced by validator-2 with
  fake homes): `run` reuses an existing dir, and the copy followed a link
  already standing at `<dir>/codex-user` or at a file in it. Now the copy dir
  must be a real 0700 directory of ours (a link, a file or an open mode is
  refused), and each copy is a FRESH 0600 file written beside it with
  `O_EXCL|O_NOFOLLOW` and renamed over the name, so a symlink or a hard link
  already there is replaced and never written through or chmodded. And, as
  #48's rule: a scratch subtree or a real config that cannot be read (anything
  but ENOENT) fails `check` by path, never reads as absent or clean. Still the rule outside a script: **never edit an agent
  home's config in place**; `readlink -f` it first, and change a scratch CLI's
  settings with a launch-line override (`-c key=value`) or a copy.
- **Scope.** This removes INHERITED ROUTING to the live tmux server and
  gateway. `isolatedEnv` keeps `HOME` and the network, so a child that dials
  the live gateway's port on purpose still can; it is not a sandbox
  (`scripts/isolated.mjs` is). `pnpm run test:rust` and `isolated.mjs` are
  already isolated. A scratch server started without the helper is
  unguarded; the closest manual form is `env -u TMUX -u TMUX_PANE -u
  TMUX_SOCKET -u TMM_SOCKET TMUX_TMPDIR=<private> <command>`, but only the
  helper drops every `TMM_*` and `TOKEN`.

Board #48 is pinned by `scripts/scratch-env.test.ts` (every switch is set over the caller's value, `check` reports a missing one, and the 08:00 shape is reproduced on a fake home: a relinked link and a new link into the dir are both reported, with the earlier target and its repair; round 1: an unreadable link dir fails both the function and the `check` command with no all-clear line, tmux's two absence wordings versus any other error, a link through an alias and a dangling one into a deleted dir, four spellings of the root, and a repair with a space and a quote; round 2: `alias/../v/cli` and a relative target agree with the kernel's `realpath`, a target through a directory that cannot be searched fails the guard with EACCES, a symlink loop is ELOOP, and a missing component keeps the dangling fallback) and by `scripts/test-rust.test.ts` (`isolatedEnv` sets each switch).

Pinned by `scripts/scratch-env.test.ts`: the macOS KERN_PROCARGS2 parser on
bytes captured on clawdbjs (the argv copy cut, a value holding
` TMUX_TMPDIR=<dir>` kept whole and the check failing as on Linux) and each
unreadable case failing; the file runs on macOS too (the real `/proc` read is
Linux-only); the value checks on this pane's real
variables, with negative controls for an empty TMUX_TMPDIR, `/tmp`, a foreign
config root and an unset root; the root's privacy; the config written before
launch and port 9899 refused; the routing verdict for the incident's answer,
an empty answer, a foreign session and a missing marker. None of them starts
anything against the live server.

### Integrating a reviewed branch (`tmm merge`, board #445)

The integration checkout merges a branch only after reviewer CLEAR and
validator SHIP of ONE tip. `tmm merge <issue> <branch> --expect <that tip>`
does the rest, run in that checkout:
- reads the issue and binds the repository, the target and the branch tip;
- squash-merges with `git merge-tree --write-tree` (git 2.38+), or on an older git (this host's 2.34.1) a rebased branch's own tree or a temporary-index three-way merge (tmm-cli.md § tmm merge, #89);
- proves the squash diff is byte-for-byte the branch diff;
- commits with the configured author and the branch's own Co-authored-by
  trailers;
- swaps the target ref by compare-and-swap and checks it out;
- reads it all back and posts the issue note from those reads.

It does not push, deploy or delete the branch; those stay separate, explicit
steps. The manual sequence it replaces is the same order, written out in
tmm-cli.md § tmm merge. A value typed into a note by hand is exactly what the
command exists to stop.

### Commits and AI attribution

- **Commit after every verified change** (owner's standing instruction): once a
  fix/feature is tested and its docs are updated, commit it right away — one
  logical change per commit. Don't let verified work sit uncommitted in the
  tree. Never commit `agent-team-page/` or other unrelated in-progress work
  without being asked.
- Preserve the human's configured Git author. The agent that made the change
  adds exactly one final trailer, after a blank line; an agent that only
  reviewed or integrated someone else's commit adds none. The canonical
  trailer per backend is THIS table, nothing else (owner, 2026-09-28: the
  Kimi one was invented on the spot by the first kimi session and copied
  from history ever after — an unlisted backend adds NO trailer until the
  owner assigns one, never one it made up or excavated from git log):

  | backend | trailer | what the address is |
  |---|---|---|
  | kiro | `Co-authored-by: Kiro Agent <244629292+kiro-agent@users.noreply.github.com>` | the public Kiro Agent GitHub identity — attributable |
  | claude | `Co-Authored-By: Claude <model> <noreply@anthropic.com>` as the CLI emits it (e.g. `Claude Fable 5.1`, `Claude Opus 4.8 (1M context)`) | Anthropic's noreply — not project-controlled |
  | codex | `Co-authored-by: Codex <noreply@openai.com>` | OpenAI's noreply — not project-controlled |
  | kimi | `Co-authored-by: Kimi Agent <kimi-agent@users.noreply.github.com>` | **a historical plain-text marker**: a GitHub user `kimi-agent` does exist (id 263675458), but its ownership is unverified, and this address is not that account's canonical noreply (accounts created after 2017-07-18 get `ID+USERNAME@users.noreply.github.com`) — so it is not an attributable identity. Born 2026-09-20 with the first kimi session (#222); kept for consistency with the commits that carry it |
  | grok / omp | none assigned | no trailer until the owner assigns one |

## Testing

```bash
tmux new-session -d -s test
pnpm run test:rust
```
Rust tests are sequential (shared tmux state), spread across `src-tauri/src/*.rs`
(`main.rs`, `tmux.rs`, and the `server/` and `projects/` modules — unit tests
live in the submodule they test). Frontend tests: `pnpm test` (node --test,
`src/**/*.test.{js,ts}`, no tmux needed; conventions in
