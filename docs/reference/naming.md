# Naming: TeamMux, and what still says Teammax, Teammux or tmux-mobile

The project is **TeamMux**, with the second m capital (owner, 2026-12-07 21:11: "第二个m大写 TeamMux",
board #205). It has had four names, in this order:

1. **tmux-mobile**, until 2026-10-26.
2. **Teammux** (owner, 2026-10-26, board #472).
3. **Teammax** (owner, 2026-12-06, board #196; the repository moved to `github.com/maxlumo/teammax` on
   2026-12-07 at 09:43). Version 2.0.0 came with it.
4. **TeamMux** (owner, 2026-12-07 14:16: "刚才我们还是改名字吧 就叫 TeamMux吧", board #205). The repository is
   `github.com/maxlumo/teammux` again; the `teammax` address redirects to it.

The command stays `tmm`, the project data stays `<workspace>/.tmm/`, and the app stays version 2.0.0:
#205 took the name back, not the version. A person reads TeamMux everywhere: the README, the docs, the
page title and installed-app name of the web app, the About row and its repository link, what the
binaries print and what agents are told, and the two-tone wordmarks of the top bar and the connect card,
which read `Team` with an accent `Mux`. Two banners that were lowercase before #196 are lowercase again:
dsh's `teammux: dsh cannot run here …` and the scripts' `[teammux]` prefix, which read like a program's
name.

`scripts/naming.test.ts` holds the lists as tests, all by CONTEXT and never by file (ruling 196-2), except
for the dated records and the lists themselves, and judged per OCCURRENCE (ruling 196-3): a line pattern
allows only the occurrences inside its own match, so an allowed phrase never carries a second, displayed
name beside it. In `.svelte` and `.html` files each line is read twice: as written, which sees attributes
(`placeholder`, `alt`, `aria-label`, `title`, `href`), and with its static tags removed, because a two-tone
wordmark splits the name with an inline `<span>` (#489). The tag-free reading covers one source line only;
the rendered brand is pinned by `App.shell.mount.test.ts`.

- **Teammax**, any case, fails anywhere but dated history (below).
- **Teammux** as it was displayed, capital T and lowercase m, fails anywhere but the history of the first
  rename and the app a Mac moves from. The check is CASE-EXACT (ruling 205-1 (3)), so the identifier
  `teammux` (all lowercase) and `TEAMMUX_*` (all uppercase) are never read: they never stopped being
  identifiers (`~/.config/teammux/`, `"name": "teammux"`, the docker labels, `.teammux-prepared-set`,
  the image markers, `/opt/dlami/nvme/work/teammux/`, the session, project and checkout named teammux,
  every `TEAMMUX_*` variable, ruling 196-1). The price, accepted by ruling 205-1 (3): new lowercase product
  copy ("install the teammux app") is not caught, because it is the identifier's spelling; the guard is
  for the name a person reads, which is capitalised.
- **tmux-mobile** and its spellings, below.

## What still says Teammax (board #205)

| Old string | Where | Why it stays |
|---|---|---|
| `docs/exec-plans/`, dated incident text | docs | A record of what each board saw under the name it had |
| "The name became **Teammax** … say Teammax." | pwa-install.md | What the manifest said from #196 to #205 |
| `Teammax.app`, `Teammax gateway` from board #196 | INSTALL.md | The app and the unit text a Mac or a host moves from |
| "what still says Teammax" | AGENTS.md (the link to this list) | The list's own name |

A Mac that installed the Teammax DMG has `Teammax.app`; the TeamMux DMG installs `TeamMux.app` beside it,
and on a default (case-insensitive) volume it REPLACES a `Teammux.app` rather than sitting beside it,
because the two names differ only by case (inferred, not measured on a Mac; INSTALL.md). The bundle id did
not change in any step, so the saved servers are shared, and the gateway service names whichever app's
`tmm` installed it until it is re-pointed (INSTALL.md, moving from an older app name). An installed unit's
`Description=Teammax gateway` (or `Teammux gateway`) stays ours (`unit_identity` reads only `ExecStart` and
`Environment`); the next `tmm gateway install` writes `TeamMux gateway` once.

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

The names of the installed artefacts changed in their own step each time: `productName` and
the window title (`Teammux.app`, `Teammux_<version>_<arch>.dmg`; from #196 `Teammax.app`
and `Teammax_<version>_<arch>.dmg`; now `TeamMux.app` and `TeamMux_<version>_<arch>.dmg`), the Android
launcher label and its Settings > Apps entry. The identifiers in the table did not,
so a new Android build installs over the old one, and on a Mac the new app shares
the saved servers; the one thing that needs the owner's hands is the gateway
service's path, in [INSTALL.md](../../INSTALL.md).
