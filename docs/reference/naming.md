# Naming: Teammax, and what still says Teammux or tmux-mobile

The project is **Teammax** (owner, 2026-12-06, board #196). Before that it was
**Teammux** (owner, 2026-10-26, board #472), and before that tmux-mobile. The command
stays `tmm`, the project data stays `<workspace>/.tmm/`, and the repository is
`github.com/maxlumo/teammux` until the owner renames it (the old `vokako/tmux-mobile`
address redirects).

A person reads the new name everywhere: the README, the docs, the page title and
installed-app name of the web app, the About row, what the binaries print and what
agents are told, and the two-tone wordmarks of the top bar and the connect card, which
read `Team` with an accent `max`. The app's version became 2.0.0 with the rename. Each
old name remains only in the places listed below, each for a reason that is not "we
have not got to it". `scripts/naming.test.ts` holds both tables as tests: a new
`tmux-mobile` (or `tmux_mobile`, `TMUX_MOBILE`, `TmuxMobile`, `tmuxmobile`) or a new
`Teammux` (any case) in prose, a UI string or a banner fails until it says Teammax or
is allowed there with its reason. An occurrence is allowed by its CONTEXT, never by its
file (ruling 196-2), except for the dated records and the lists themselves: a file that
legitimately holds `~/.config/teammux` still fails on a new banner that says Teammux. In the
Teammux table the context is judged per OCCURRENCE (ruling 196-3): the shape of the word,
or a line pattern whose own match covers that occurrence, so an allowed phrase on a line
(`the rename to Teammux`) never carries a second, displayed `Teammux` beside it, and a
token holding the name twice is two occurrences. No file has a blanket allowance for the
lowercase word: in a doc each allowed `teammux` is its own phrase (ruling 196-4). In `.svelte` and
`.html` files the test reads each line twice: as written, which sees attributes
(`placeholder`, `alt`, `aria-label`, `title`, `href`), and again with its static tags
removed. The second reading exists because the two-tone wordmarks split the name with an
inline `<span>`, so the raw line never matched and #472's sweep left both on screen
(owner, 2026-11-01, #489). The tag-free reading covers one source line only: a name
split across lines, an entity or a Svelte expression is not something a line regex
renders. The rendered brand is pinned by its own test (`App.shell.mount.test.ts`).

## What still says Teammux (board #196)

| Old string | Where | Why it stays |
|---|---|---|
| `~/.config/teammux/` (`config.rs` `ROOT_NAME`), and its spellings in rigs, tests and docs | config.rs, the config-root tests, scratch/live rigs, config.md | The directory a fresh install made since #472: the user's `config.toml`, `state.db`, `machine_id`. Renaming it would need a third root to resolve and a move that B1's rule (nothing is moved) forbids |
| `TEAMMUX_DEV_HOST`, `TEAMMUX_DEV_SERVER_PORT`, `TEAMMUX_DEV_WITH_SERVER`, `TEAMMUX_GATEWAY_TMM`, `TEAMMUX_MAC_CHECK_DIR`, `TEAMMUX_BROWSER_DIR`, `TEAMMUX_HOST_TESTS` | scripts, their tests, development.md, testing.md | Each is set by a person, a unit or a gate command, and none is read as the product's name; kept under its name with no legacy layer (ruling 196-1). `TEAMMUX_HOST_TESTS` is the exact word the person types to run tests on the host |
| docker labels `teammux.run` / `teammux.worktree` | `scripts/isolated.mjs` | `heavy-slot --status` finds runner containers by them, those already running included |
| `.teammux-prepared-set` | `scripts/isolated.mjs` and the prepared sets | The receipt inside every prepared mac/browser set on disk; a rename refuses those sets |
| `/etc/teammux-e2e-smoke`, `/etc/teammux-live-rig` | the validator image, e2e/scratch scripts | Markers baked into built images |
| `/opt/dlami/nvme/work/teammux/{browser,mac-check}` | scripts, testing.md | Prepared data on this host |
| `teammux-hover-guard` | `scripts/hover-guard.mjs` | An internal postcss plugin id, shown to nobody |
| `"name": "teammux"` | `package.json` | A package identifier, never displayed |
| the tmm project and tmux session named `teammux`, the checkout path `~/work/projects/teammux`, `/work/teammux` in samples | this host, tests, dated measurements | The name of a project declared on the owner's machine |
| `github.com/maxlumo/teammux` | About, README | The repository's real address, until the owner renames it |
| the first rename's history (`the rename to Teammux`, `#472`, `Teammux.app` as the app a Mac moves from) | install.md, pwa-install.md, `tmm config`'s note, env-names.mjs | A record of the first rename, which is still true |
| `docs/exec-plans/`, dated incident text | docs | A record of what each board saw under the name it had |

An installed unit's `Description=Teammux gateway` stays ours (`unit_identity` reads only
`ExecStart` and `Environment`); the next `tmm gateway install` writes the new text once
(install.md). A Mac's DMG installs `Teammax.app` beside `Teammux.app`; the bundle id did
not change, so the saved servers are shared, and the gateway service still names the old
app's `tmm` until it is re-pointed (install.md, moving from an older app name).

## What still says tmux-mobile (board #472)

| Old string | Where | Why it stays | Planned |
|---|---|---|---|
| `tmux-mobile-e2e`, `…/v2/proof`, `…/v2/c2s`, `…/v2/s2c` | `server/wire.rs`, `core/connection.ts`, the test fixture, websocket-rpc.md | HKDF `info` strings of the encrypted handshake. Client and server must derive the same keys; one changed byte breaks every existing pair. A protocol constant, not a name | never |
| `tmux-mobile-agent-notify`, grok `hooks/tmux-mobile.json`, `# tmux-mobile managed kiro entries (board #207)` (the line is the dedup key of an existing `.git/info/exclude`) | `agent_notifications.rs`, `backends/grok.rs`, `backends/kiro.rs` | Written into agents' hook configs and `.git/info/exclude`, then read back to find our own entries. Renaming strands the old entries in every home and in the user's own files | with a cleanup protocol (phase B) |
| `~/.config/tmux-mobile/` and the files in it | `config.rs` (`LEGACY_ROOT_NAME`), docs, rig scripts | The user's state (`config.toml`, `state.db`, `machine_id`, …). Nothing is moved: an install that has this directory keeps it for good (no rename, no link, no copy), a fresh install is `~/.config/teammux/`, two names reaching different places refuse before any write, and the choice is made once per process. The service identity records the PARENT of the directory (the XDG base), which no choice changes | done in B1 (the old name stays for existing installs) |
| `TMUX_MOBILE_*` (`DEV_HOST`, `DEV_SERVER_PORT`, `DEV_WITH_SERVER`, `GATEWAY_TMM`) | the legacy constants in `scripts/`, their tests, one sentence in development.md | Still READ, so the owner's units and shells keep working; the new name wins, each old name prints one line naming it (never a value) | done in B2; removed when nobody sets them |
| `tmux-mobile-gateway.service`, `tmux-mobile-dev.service`, launchd `cc.voka.tmux-mobile` | `gateway/service.rs`, `scripts/`, docs | Installed on real hosts. Install must recognise the old unit as ours; running units are not restarted by us | phase B, label domain is an owner question |
| Cargo package `tmux-mobile`, lib `tmux_mobile`, bin `tmux-mobile`, `libtmux_mobile.so`, Android `Theme.tmux_mobile`, the `Log` tag `tmux-mobile`, `src-tauri/gen/apple` | Rust, Gradle, Kotlin | Build and load names that must agree with each other; checked by one Android build | phase B |
| `com.tmuxmobile.dev` (Android applicationId, namespace, Kotlin package, FileProvider, tauri `identifier`, macOS bundle id) | `tauri.conf.json`, `gen/android` | Changing it installs a NEW app: stored servers and tokens stay behind. Kept so a new build upgrades in place. Android and macOS share one `identifier` today; a later platform config can decide them apart | owner decision |
| `Download/TmuxMobile` | Android downloads folder | Files already saved there stay in the old folder (nothing deletes them) while new ones go elsewhere | owner decision |
| `tmux_state`, `tmux_address`, `tmux_token`, `tmux_machine_id`, `tmux_hub_*` | `localStorage` | A `tmux_` prefix, not the project name; the browser's saved state | never |
| the tmm project / tmux session named `tmux-mobile`, the checkout path, `proj:tmux-mobile` and `tmux-mobile:1` in samples | this host, docs and tests | The name of a project declared on the owner's machine | owner decision |
| `Copyright (c) 2026 vokako` | `LICENSE` | The copyright holder, a legal name, not the project's | owner decision |
| `docs/exec-plans/`, dated incident text in `docs/design-docs/` | docs | A record of what each board saw under the name it had | never |
| `tmux-mobile behavior(s)` / `reverse_proxy blocks` in the CloudFront and Caddy runbook | config.md | Steps against the owner's live infrastructure, worded as its console shows them | with the infrastructure |

The names of the installed artefacts changed in their own step: `productName` and
the window title (then `Teammux.app`, `Teammux_<version>_<arch>.dmg`, now `Teammax.app`
and `Teammax_<version>_<arch>.dmg`), the Android launcher label and its Settings > Apps
entry. The identifiers in the table did not,
so a new Android build installs over the old one, and on a Mac the new app shares
the saved servers; the one thing that needs the owner's hands is the gateway
service's path, in [install.md](install.md).
