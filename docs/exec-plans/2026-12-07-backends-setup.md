# Backends: every agent CLI working in one pass — audit and design (board #200, 2026-12-07)

Source: @human 2026-12-07 10:37, "在 tmm 上管理 backend，你给我好好设计优化，我希望能一下就配置好…". Ticket #200 is audit and design only; nothing here is built. Mock: [2026-12-07-backends-setup-mock.html](2026-12-07-backends-setup-mock.html) (`?server=empty|half|host|failed&lang=en|zh&open=<backend>&view=page|terminal|cli&after=1`); its `next()` is §2.1's table.

Evidence marks: **measured** (ran it, output kept), **cited** (a doc or earlier measurement), **inferred**, **not tested**. Raw evidence is in the worktree's ignored `temp/200/` (image and rig scripts, `install/*.log`, `evidence/run-*/cli.txt`, `first-*.txt`, `frames/*.png`); a reviewer who wants it gets it through @builder.

## 1. Audit

### Where it ran

| place | what it is | used for |
|---|---|---|
| **empty** server | `docker/validator` `gateway` image at main 6d1aa021 (`tmm-b200-gateway:6d1aa021`), internal network. Only a FAKE `kiro-cli` (`docker/validator/kiro-cli`); nothing else installed. | the page and `tmm agent backends` on a fresh server |
| **half** server | the `live` image at 6d1aa021: REAL claude 2.1.319, codex 0.166.0, omp 18.15.0, pi 1.5.0, dsh 0.2.0-rc.2 (+ zsh), no credential, no network. kiro, grok, kimi absent. | installed but not signed in; each CLI's own first screen, captured in the container's own tmux |
| installer containers | throwaway `debian:trixie-slim` / `node:22|24-trixie-slim`, a fresh non-root user, network on, no credential, nothing mounted from the host | each CLI's documented installer: where the program lands, the version, the signed-out answer |
| this host | `tmm agent backends` only (read-only; no `--test`, no `--models`, which write kiro's state) | the **ready** fixture |

The browser was Chromium 1223 in the Playwright image, at 390×844 (touch) and 1280×800, en and zh. A first answer from a real model was **not tested** in any container (no credential is allowed in); it is **cited** from this host, where pi answers (this team runs on it), and from the backend sections of agents-overview.md for the rest.

### What the page and the CLI say today (measured)

- **Desktop 1280**: Agents → Backends shows the rows (name + dot) and, beside them, the readiness page: three facts per backend (Installed, Set up, Answers) with the checker's reason under each, and a fix hint only for `not_found`, `env_unset`, `no_tmux`, `test_only`, `check_timeout`, `path_unreadable`.
- **Phone 390**: Settings → Backends shows ONLY the eight names and dots. No words, no summary, no Refresh. The facts appear only after opening a harness (its editor, above Name/Backend/Model/Thinking effort/While busy).
- **Dots**: amber for every definite `missing` (not installed and not signed in look the same), grey for unknown. On the half server omp and pi are grey ("its credential store is not checked; no credential store") although both open a sign-in screen at their first start.
- `tmm agent backends` (empty server): `claude  claude not found on the managed PATH · set up: unknown (the CLI was not found by the check) · answers: known at its first run`; on the half server `codex  installed 0.166.0 · set up: missing OPENAI_API_KEY (not set in the login shell's environment)`. The CLI never names a next step except kiro's `--test` and grok's "run grok's login".

### Per backend: from a fresh install to a first answer

Each table: the steps a person takes, where, what the page says at that point, and where they get stuck. "Managed PATH" = what agents and the check see: `~/.local/bin`, `~/bin`, `~/.cargo/bin`, `~/.kimi-code/bin`, then the gateway's PATH (`shared::agent_launch_path_from`, cited).

**kiro** (installer measured: kiro-cli 3.8.2)

| step | where | page says | stuck? |
|---|---|---|---|
| install `curl -fsSL https://cli.kiro.dev/install \| bash` | terminal | before: "kiro-cli not found on the managed PATH" + install hint | must already know the command. Lands in `~/.local/bin` (on the managed PATH) |
| sign in `kiro-cli login` (`--use-device-flow` for a remote server, its `--help`) | terminal | "Set up: Unknown, only a Test can tell"; Test button | the page never says "sign in". On the half server (kiro absent) the Test button is still offered, and Test answers "the CLI was not found by the check" |
| Test | page | after Test signed out: "unknown (cli_exit)" | signed-out `kiro-cli whoami` was measured today: prints "Not logged in", exit 1. readiness reads every failing whoami as unknown because signed-out "was never measured" (agents-overview § Backend readiness); it now has been |
| first agent | page → Hub | answers "Yes, N models" after a Test | none, once signed in |

**claude** (installer measured: 2.1.337; image: 2.1.319)

| step | where | page says | stuck? |
|---|---|---|---|
| install `curl -fsSL https://claude.ai/install.sh \| bash` | terminal | "claude not found on the managed PATH" | lands in `~/.local/bin` ✓ |
| sign in `claude auth login` (its `--help`) | terminal | "Missing (the CLI says it is not signed in)", amber, **no hint** | `not_signed_in` has no fix hint, so the page names no command. `claude auth status` signed out: `loggedIn: false`, exit 1 (measured, 2.1.337: the shape readiness already reads) |
| first agent | Hub | "Known at its first run" | first screen without network: "Unable to connect to Anthropic services" (measured; login screen itself not tested) |

**codex** (installer measured: 0.174.0; image: 0.166.0)

| step | where | page says | stuck? |
|---|---|---|---|
| install `curl -fsSL https://chatgpt.com/codex/install.sh \| sh` | terminal | "codex not found…" | lands in `~/.local/bin` ✓; it ends with "Start Codex now? [y/N]". `npm install -g @openai/codex` as a non-root user: **EACCES** (measured) |
| sign in `codex login --device-auth` (its `--help`; also `--with-api-key` from stdin) | terminal | "Missing OPENAI_API_KEY (not set in the login shell's environment)" + hint "Set OPENAI_API_KEY in the server's login shell startup file" | **misleading**: codex's own first screen offers "Sign in with ChatGPT / Device Code / API key / Amazon Bedrock" (measured), and `codex login` writes `auth.json`, which the check already accepts. The page sends the person to edit a shell rc instead |
| first agent | Hub | "Known at its first run" | — |

**grok** (installer measured: grok 1.0.104)

| step | where | page says | stuck? |
|---|---|---|---|
| install `curl -fsSL https://x.ai/cli/install.sh \| bash` | terminal | "grok not found on the managed PATH" | **lands in `~/.grok/bin`, which is NOT on the managed PATH**. After a correct install the page still says not installed, greys the harness and refuses a start. `npm install -g @xai-official/grok` as non-root: EACCES |
| sign in `grok login --device-auth` (its `--help`) | terminal | "missing (no auth.json and no config: run grok's login or add a [model.*] with env_key)" | the right hint, in checker words. Signed out, `grok models` says "You are not authenticated." and still lists models (exit 0) |
| first agent | Hub | — | not tested |

**omp** (installer measured: 19.4.8; image: 18.15.0)

| step | where | page says | stuck? |
|---|---|---|---|
| install `curl -fsSL https://omp.sh/install \| sh` | terminal | "omp not found…" | lands in `~/.local/bin` ✓ |
| sign in: first `omp` run | terminal | "Unknown (its credential store is not checked; no credential store)", grey | omp's first start is a 5-step setup: "Setup step 1 of 5 · Sign in to your providers" (measured). The page shows grey "unknown" and no step |
| first agent | Hub | — | a managed omp started before that setup would meet the wizard in its pane (inferred) |

**pi** (installer measured: 1.8.0; image: 1.5.0)

| step | where | page says | stuck? |
|---|---|---|---|
| install `npm install -g @earendil-works/pi-coding-agent` | terminal | "pi not found…" | as non-root on a system Node: EACCES; with a user prefix `~/.npm-global` the program lands off the managed PATH. `npm install -g --prefix ~/.local …` lands in `~/.local/bin` ✓ (measured) |
| sign in: `pi`, then `/login` | terminal | "Unknown (… no provider config)", grey | pi's first screen: "No models available. Use /login to log into a provider via OAuth or API key" (measured) |
| first agent | Hub | — | answers on this host (cited: this team) |

**kimi** (installer measured: 2.9.0)

| step | where | page says | stuck? |
|---|---|---|---|
| install `curl -fsSL https://code.kimi.com/kimi-code/install.sh \| bash` | terminal | "kimi not found…" | lands in `~/.kimi-code/bin` ✓. The shorter `https://code.kimi.com/install.sh` falls back non-interactively to the legacy uv-based kimi-cli and failed ("uv not found after installation", measured) |
| sign in `kimi login` (device code, `--region mainland-cn|global`, its `--help`) | terminal | "Unknown (it has no config file)", grey | the page names no step |
| first agent | Hub | — | not tested |

**dsh** (npm measured: 0.2.2-rc.5)

| step | where | page says | stuck? |
|---|---|---|---|
| install `npm install -g --prefix ~/.local @deepseek-ai/dsh@latest` | terminal | "dsh not found…" | the plain `npm install -g @deepseek-ai/dsh` fails ETARGET (every version is a prerelease); it declares Node ≥ 24.9, and Node 24's npm skipped four install scripts (node-pty among them) without an opt-in; whether dsh then runs is not tested. zsh is also required (`needs_zsh`) |
| key `DEEPSEEK_API_KEY` in the server's login shell | a file | "Missing DEEPSEEK_API_KEY (not set in the login shell's environment)" + hint | which file is the person's to know (zsh: `~/.zshenv`/`~/.zshrc`) |
| first agent | Hub | — | `dsh web` prints its URL and opens a browser (measured) |

### Findings across backends

1. **Two documented installers land off the managed PATH**: grok's (`~/.grok/bin`) and npm with a user prefix. The page then says "not installed" forever and greys the harness: a bug against the #492 requirement that the check reports what an agent would meet (measured). Filed as #201.
2. **The page names no sign-in command** for claude, kimi, omp, pi, kiro, and points codex to an env variable instead of `codex login`. The facts are right; the next step is missing or wrong.
3. **The phone shows no readiness at all** on the Backends front page (dots only).
4. **Amber means two things**: not installed and not signed in share one colour and no word.
5. **Installers install the newest version**, newer than the versions on this host, where the backends were last measured (claude 2.1.337 vs 2.1.319, codex 0.174 vs 0.166, omp 19.4.8 vs 18.22.2, kimi 2.9.0 vs 2.5.1, kiro 3.8.2 vs 3.8.1, pi 1.8.0 vs 1.7.0). The page cannot promise an installed version works with us; only the first answer shows it.
6. **npm as a non-root user fails** (EACCES) for every npm-only CLI unless `--prefix ~/.local`.
7. kiro's Test is offered when kiro-cli is not installed.

## 2. Design (round 2, after reviewer notes 4-6 and leader ruling 200-1)

Round 1 (`ae3f18fe`) is superseded where this section differs. The frame accepted in ruling 200-1 stays.

### 2.1 Facts → one state, with precedence and basis

ONE server function, `readiness::next(row, last_answer) -> {state, basis, counted, action}`, is the only place a state is decided. The page, the summary and `tmm agent backends` print its answer and never re-derive it (tenet 8). Its inputs are the three facts readiness already returns (installed, set up, answers) plus one durable fact, the **last answer**.

**The last answer** comes from durable turn facts in state.db, not from memory:
- **Source:** the newest turn end in `activity` with state `completed` AND `via` = `replied` (`store::activity::REPLIED`, set by `hub_append_discharging` in the same transaction as the room post). That is positive evidence that a final reply was posted. "No longer `owes-reply`" is not: an empty completed end also leaves `via` unmarked (reviewer note 10). **The backend is the one the end was produced under, recorded on the row.** The hook's inbox envelope already names its `backend` at production time (`InboxEnvelope.backend`), and slice 1 stores it with a qualifying end. It is never looked up in today's `launch.json`, which can change: a window that answered as pi yesterday and runs codex today gives codex nothing. Rows written before slice 1 have no recorded backend, so they are not counted (unknown, not guessed). On the day slice 1 ships, every backend starts with no last answer.
- **Durability:** a restart keeps it. It is lost when the activity prune drops the row (it keeps `KEEP_EVENTS` rows per session, so a busy session's other windows can push it out) or when its session is deleted. The state then falls back to the facts below, and slice 1 may keep the newest answer per backend if that loss shows in practice.
- **Display:** dated evidence: "last answered 11:07 on this server (agent leader)". It never promises the current config works.
- **Excluded:** a turn that ended `failed` or `interrupted`, a model-list command, and a Test do not count. A known gap: codex has no StopFailure (agents-overview § parity), so a codex turn whose model call failed can still end `completed` with error text.

Rules, first match wins. A current negative fact always comes before the last answer.

| # | facts | state | counted as ready | basis shown | action |
|---|---|---|---|---|---|
| 1 | installed `unknown` (the check could not decide: `check_*`, `path_unreadable`, probe or baseline reasons) | `check` | no | the reason | **Refresh** |
| 2 | installed `missing` (`not_found`, `needs_zsh`) | `install` | no | "not on the managed PATH" / "needs zsh" | **Install in a terminal** |
| 3 | set up `missing`: `not_signed_in` (the CLI's own answer), `no_auth`, `env_unset`, and kiro's measured signed-out whoami (slice 2) | `sign_in` if the backend declares a login, else `set_key` (dsh) | no | "the CLI says it is not signed in" / "no auth.json and no key" / the variable NAME | **Sign in in a terminal** / **Set key** |
| 4 | a last answer exists | `answered` | yes | "last answered {time} by {agent}" | **New agent** |
| 5 | set up `present`, basis `cli` or `presence` | `ready` | yes | "signed in per the CLI ({via})" / "credential: {via}" (auth.json, env NAME set) | **New agent** |
| 6 | set up `unknown`, `test_only` (kiro, installed) | `test` | no | "only a Test can tell" | **Test** |
| 7 | set up `unknown` for a check reason (`check_*`, `probe_*`, `no_tmux`, `cli_timeout`, `cli_lost`…) | `check` | no | the reason | **Refresh** |
| 8 | set up `unknown` with NO credential artefact (omp "no credential store", pi "no provider config", kimi `config_absent`) | `sign_in` | no | "no sign-in found" | **Sign in in a terminal** |
| 9 | any other set up `unknown` (a store present but not read, `aws_chain`, `unrecognised_provider`, `config_invalid`…) | `unverified` | no | "sign-in not verified ({why})" | **New agent**: its first answer decides |

The summary is "{answered + ready} of {n} ready". `unverified` is named on its own line ("Not verified: omp") and never counted. The order of Next steps is check → sign in → key → test → install (rows 1, 3/8, 3, 6, 2).

Notes on the rules:
- **A key the app can take leads the step** (board #214, ruling 214-1; added after slice 1 of the settings plan, docs/exec-plans/2026-12-07-backend-settings.md). On rows 3 (`set_key`, `sign_in`) of a backend that takes settings (dsh, kiro), `next.app` = `{names, cli}` names the declared keys that are NOT set and the server line `tmm agent backends set <b> <NAME>`, decided in `readiness/next.rs` (`app_json`) and null otherwise: a store that could not be read, a backend without settings, or every name already set (a key that is set and still refused is not "set it here"; a withheld key is always a set one). The older step fields are unchanged (208-1). Which way the harness card leads with is the page's, since only it knows its connection: the Settings block's `door`, which answers PER NAME, computed where the block's one `canSave` is (cap, seal, a current list): `can` only while the block's own list, the one its dialog pins, says that name is unset and is not newer than the card's readiness row; `cannot` only when this login cannot save (a known cap list without the door, or a socket that is not encrypted); otherwise `unknown` (rulings 214-2, 214-3). (a) `can`: "Set {NAME}, the API key {b} reads, here", whose button opens the block's own pinned dialog; (b) `cannot`: "connect over an encrypted connection, or run this on the server" and the line, copied; then, unfolded, "Or:" with the CLI's own way: the shell-file steps (dsh) or the CLI's login line (kiro). `unknown` (any read of the list unanswered or its latest answer an error: a mount, a relogin, a dialog closed by a newer revision or by a refused write, all through the block's one `readList`; or the list saying the name is set while the row said unset) shows today's step and never names a cause; the block shows a failed read's error. A list NEWER than the card's row asks the card's one Refresh, once per list revision of that backend (a save's own Refresh counts as it; ruling 214-5 (2)), so the lead and the block agree again (validator's measured case on 8f14906e: a row at revision 2 said unset, the list at 3 said set, and the card's Set opened a dialog that would have replaced the key). With no `next.app` (withheld: the person's `DEEPSEEK_BASE_URL`) the card leads with today's step. The Backends front page has no Settings block: where `next.app` is present its step says "Open {b}'s card to set {NAME} in the app." and today's step follows as "Or:". `tmm agent backends` prints `run: tmm agent backends set dsh DEEPSEEK_API_KEY (or add DEEPSEEK_API_KEY to the server's login shell startup file)` and `run: tmm agent backends set kiro KIRO_API_KEY, or: kiro-cli login --use-device-flow`.
- **"Signed out" and "not verified" stay apart.** Row 3 is a definite negative (the CLI said no, or a required file or variable is confirmed absent). Row 8 is an absence that suggests a sign-in without proving it (omp and pi can also read provider keys from env vars). Row 9 has something to read that nobody read. The words differ: "not signed in" / "no sign-in found" / "sign-in not verified".
- **The last answer beats an unverified or a present sign-in** (rows 4 > 5, 8, 9), because it is the strongest evidence. It never beats rows 1-3.
- **"Check failed" and "kiro needs a Test" are two states** (rows 1/7 vs 6), with two actions.

### 2.2 Five measured inputs, and what each gives

The mock's `next()` is this table in JavaScript, and its page, summary and CLI text are all drawn from it (`?view=cli`). Measured inputs are from §1, cut to the fields `next()` reads. The CLI lines below are copied from the mock's `?view=cli` output.

| input (source) | facts | state · counted | page row · action | CLI line (proposed) |
|---|---|---|---|---|
| half server, claude (measured) | installed 2.1.319; set up missing `not_signed_in` (cli) | row 3 → `sign_in` · no | "Sign in" · Sign in in a terminal | `claude  sign in    · installed 2.1.319 · run: claude auth login` |
| half server, pi (measured) | installed 1.5.0; unknown `credential_store_unverified`, via "no provider config" | row 8 → `sign_in` · no | "Sign in": steps 1. run pi, 2. type /login, 3. come back · typed: `pi` | `pi      sign in    · installed 1.5.0 · run: pi, then follow its steps` |
| this host, kiro (measured) | installed 3.8.1; unknown `test_only`; no last answer | row 6 → `test` · no | "Test" · Test | `kiro    test       · installed 3.8.1 · run: tmm agent backends --test kiro` |
| this host, pi (measured facts; last answer measured from this room: leader [pi] replied 11:07) | installed 1.7.0; unknown, via "provider config present"; last answer 11:07 | row 4 → `answered` · yes | "Ready" · New agent | `pi      ready      · installed 1.7.0 · last answered 11:07 by leader` |
| this host, omp (measured) | installed 18.22.2; unknown, via "credential store present" | row 9 → `unverified` · no | "Not verified" · New agent | `omp     unverified · installed 18.22.2 · sign-in not verified (credential store present)` |
| synthetic, codex (labelled; the reason code is readiness.rs's own) | installed unknown `check_timeout` | row 1 → `check` · no | "Can't check" · Refresh | `codex   check      · install state unknown · the check did not answer in time` |

Summaries the same rule gives: empty server "0 of 8 ready. Next: test kiro; install claude, codex, grok, omp, kimi, dsh, pi." Half server: "0 of 8 ready. Next: sign in to claude, codex, omp, pi; set a key for dsh; install kiro, grok, kimi." This host: "4 of 8 ready. Next: test kiro; install grok, dsh. Not verified: omp." On the host fixture, the last answer was measured only for pi. claude, codex and kimi are `ready` on their credential basis (row 5); whether their custom agents answered was not looked up (not tested). Finding 7 is gone: on the half server kiro is `install`, so no Test is offered.

### 2.3 The terminal action: its own new terminal, never an existing pane

- **Where it runs:** the server the page is bound to. A page is bound to one server for life (§ Model catalogue), so there is no server choice to get wrong.
- **What is created:** ONE server-owned, project-less session `tmm-setup`, built like the scratch session: recognised by a session mark (`@tmm-setup=1`), its name reserved from every claiming path (projects.md § the scratch terminal's session). Each tap creates a NEW window in it, named for the step (`login-codex`, `install-grok`), running the tmux default shell. Nothing else ever types into that window. If a window of that name already exists, a new one is not made and nothing is typed. The action becomes "Open the codex sign-in terminal", which only shows it.
- **What is typed:** only `login.line` or `install.line`, ONE executable line, typed without Enter after the window is created. The person reads it and presses Enter. A step that is more than one command shows numbered human steps on the card; only its first executable line is typed: omp (`omp`, then follow its setup), pi (`pi`, then `/login`).
- **The fallback is Copy:** if the window cannot be made (no tmux, a refusal), or the typed line does not reach a clean prompt, the action is Copy and the card says why. "A clean prompt" is a measurement for slice 4: whether a line typed into a just-created window survives bash and zsh startup (an rc that prints, a slow rc, zsh's line editor). If it does not, the line is typed only once the pane shows its first prompt, or the action stays Copy. Not tested.
- **Phone route:** Settings → Backends → tap a row → card → **Sign in in a terminal**. The app switches to the Terminal tab on `tmm-setup:login-codex`. Back returns to Backends, the same rule as a Chat-jumped Terminal (app-shell.md § Back; board #58). Re-entering the section is a new visit and runs its ONE Refresh (§ Backend readiness, "exactly ONE Refresh per actual ENTRY").
- **Desktop route:** the same window opens on the Terminal page. There is no history Back on the desktop; the person returns through the rail, and the entry runs the one Refresh. The page does not poll, and nothing changes behind the person's back.
- **The 390 px walk-through** (mock frames `1-front` → `2-codex-card` → `3-terminal` → `4-back-checking` → `5-back-checked`, en and zh): Backends "0 of 8 ready", codex "Sign in" → codex card "installed but not signed in", `codex login --device-auth`, "Sign in in a terminal" → Terminal tab, window `login-codex`, the line typed with the cursor after it → Back → "Checking…" → codex "Ready", "1 of 8 ready" (its auth.json is the basis, row 5).

### 2.4 Files and secrets

The rule this page keeps: **no value ever leaves the server through it** (§ Backend readiness). Every file is classified by what it CAN hold, not by its name:

| backend | file | can it hold a secret value? |
|---|---|---|
| kiro | `~/.kiro/settings/cli.json` | free-form JSON settings; no documented secret field, but nothing stops one. Treated as yes |
| claude | `~/.claude/settings.json` | yes: its `env` block can carry `ANTHROPIC_API_KEY` and others |
| codex | `~/.codex/config.toml`, `.env`, `auth.json` | yes, all three (provider `http_headers`, `.env` values, tokens) |
| grok | `~/.grok/auth.json`, `config.toml` | yes |
| omp | `~/.omp/agent/agent.db`, `models.yml`, `config.yml` | yes (credential store; `models.yml` can carry an `apiKey`) |
| pi | `~/.pi/agent/auth.json`, `models.json` | yes |
| kimi | `~/.kimi-code/config.toml` (`kimi_user_home`: `KIMI_CODE_HOME`, else `~/.kimi-code`) | yes (`api_key`) |
| dsh | none; `DEEPSEEK_API_KEY` from the environment | the variable is the secret |
| every backend | shell startup files (`~/.zshrc`, `~/.zshenv`, `~/.bashrc`, `~/.profile`) | yes |

So every listed file is **path and presence only, with no Open**. Every variable is its NAME and "set / not set". No backend has a file that provably cannot hold a secret, so round 1's "Open in Files" is dropped whole (restraint: no special case for one harmless file). Only the app's own definition fields (model, effort, input mode) are offered for editing.

What then remains is how a person sets a key without reading docs. That is D2 (§3), with three options and what each costs.

### 2.5 Declared per backend file, with where it was measured

`install` = {line, the directory it lands in, the vendor's URL, `measured: Linux x86_64, debian trixie, 2026-12-07, <version>`}. `login` = {line or none, numbered human steps or none}. `files` = {path, `may_hold_secret: true`} and variable names. The values are §1's.

On a server whose OS is not in `measured` (any macOS host today; no CLI may be installed on the Mac mini to measure it), the card shows the vendor's documented command and URL marked **"not measured on macOS"**. It names no landing directory and never offers a Linux path as universal. The managed PATH is the same on both, and an install that lands elsewhere shows as `install` until it is found.

### 2.6 Words (en / zh)

| key | en | zh |
|---|---|---|
| summary | {r} of {n} ready | {n} 个中 {r} 个就绪 |
| not verified line | Not verified: {names} | 未验证：{names} |
| next steps | Next steps | 下一步 |
| row words | Ready · Sign in · Needs key · Install · Test · Can't check · Not verified | 就绪 · 需登录 · 需密钥 · 需安装 · 需测试 · 无法检查 · 未验证 |
| answered | {b} last answered at {time} on this server (agent {a}). | {b} 最近一次在 {time} 于此服务器应答（agent {a}）。 |
| ready | {b} is ready ({basis}). | {b} 已就绪（{basis}）。 |
| sign_in (row 3) | {b} is installed but not signed in. | {b} 已安装，但还没有登录。 |
| sign_in (row 8) | {b} is installed; no sign-in found. | {b} 已安装，没找到登录信息。 |
| unverified | {b} is installed; its sign-in is not verified ({why}). Its first answer will tell. | {b} 已安装，登录未验证（{why}）。它第一次应答时就知道。 |
| test | {b} is installed. Only a Test can tell whether it is signed in. | {b} 已安装。只有测试才能确定它是否已登录。 |
| check | This server could not check {b} ({reason}). | 此服务器没能检查 {b}（{reason}）。 |
| install | {b} is not installed on this server. | 此服务器上没有安装 {b}。 |
| measured | Measured on Linux ({version}, 2026-12-07). Installs into {dir}. | 已在 Linux 上实测（{version}，2026-12-07）。安装到 {dir}。 |
| not on macOS | Not measured on macOS: see the vendor's page. | 未在 macOS 上实测：请看厂商的页面。 |
| terminal note | Opens a new terminal on this server with the line typed, not run. Press Enter there. | 在此服务器上新开一个终端，命令已输入但不会执行。在那里按回车。 |
| terminal fallback | No new terminal could be opened ({reason}); copy the line instead. | 没能新开终端（{reason}），请复制这一行。 |
| secret file | may hold a secret, not opened here | 可能含密钥，这里不打开 |
| buttons | Install in a terminal · Sign in in a terminal · Edit in a terminal (D2 A) · Set key (D2 B) · Test · Refresh · New agent · Copy | 在终端安装 · 在终端登录 · 在终端编辑（D2 A）· 设置密钥（D2 B）· 测试 · 刷新 · 新建 agent · 复制 |

### 2.7 The CLI

`tmm agent backends` prints the summary, then one line per backend: `name  state  · installed <v> · <basis or next line>` (§2.2). `--output json` adds `state`, `counted`, `basis` and `next {action, line, steps}` to each row; the existing fields stay. `--files <backend>` prints paths with present/absent and "may hold a secret", plus variable names with set/not set. The CLI never offers to open a file. Under D2 B (new work, §3), `tmm agent backends --set-key <backend>` reads the value from stdin, never from an argument (so it is not visible in `ps`), and prints only the NAME and "saved"; `--unset-key` removes it.

### 2.8 Not built, and why

- **No in-app login or install.** Each CLI's own door runs in a real pane (tenet 3).
- **No file opening** (§2.4).
- **No "answers" probe of our own:** the last answer comes from real turns (D3).
- **No wizard, no second editor.**
- **No polling:** one Refresh per entry, as today.
- **No `no default model` state:** none was observed (inferred from §1).
- **No Next-steps list on the phone:** each row's state word is the step, and the card holds the action. The desktop shows the list beside the rows, where there is room.

### 2.9 Slices, each shippable alone

1. **`next()`, the last answer and the declared tables (server and CLI):** rows 1-9, the last answer from durable turn facts, kiro's signed-out whoami (exit 1, "Not logged in") read as `not_signed_in`, and no Test for a kiro that is not installed. Acceptance:
   - a Rust test per row, on §2.2's measured inputs as literals;
   - the last answer survives a gateway restart on the rig, and ignores a `failed` end and a `completed` end with no posted reply (`via` not `replied`);
   - a window that answered as pi and is restarted as codex gives codex no last answer, while pi keeps its own;
   - rows from before slice 1 (no recorded backend) give no last answer;
   - `tmm agent backends` on the empty and half rigs prints §2.2's lines;
   - the existing no-value sentinel tests cover `--files`.
2. **The page:** row words, summary, Next steps (desktop), the card with copyable lines and numbered steps, the presence-only file list. Acceptance:
   - mount tests per state;
   - real-browser frames at 390 and 1280 on the empty and half rigs, en and zh;
   - the design-language source tests stay green;
   - a source test that the card never calls `openFilesTab`.
   - a key backend (dsh) shows D2 A's numbered steps (open the shell file in a terminal, add the line, save, come back) with Copy, so a key can be set from the first slice on; D2 B's field replaces them only in slice 4.
3. **The terminal action**, if D1 allows: `tmm-setup` with marks, reservation and one window per step; the typed line, the Copy fallback, Back and the one Refresh. Acceptance on the half rig:
   - phone 390 and desktop: the line is typed into a new window and not run;
   - a window that already exists is shown, not typed into;
   - the scratch and every project session are unchanged (pane capture before and after);
   - bash and zsh startup measured, the clean-prompt result written down.
4. **Set key** (D2 B, if chosen; new work): the reference-only recipe, the `tmm secret-exec` helper and the store. Acceptance:
   - the sentinel matrix of §3 D2 B over every launch path and a rotation;
   - precedence over a shell key, shown in readiness;
   - write, replace and remove through the RPC and the CLI, with names only in every answer.
   - Boundaries (reviewer note 13):
     - no promise of secrecy from the CLI that consumes the key, the subprocesses it starts (they inherit its environment), or a privileged observer on the same host;
     - `tmm secret-exec` runs only the backend's DECLARED launch program with that backend's DECLARED variable names, never a caller-chosen command that would receive a key;
     - a key is written from a remote client only over a confidential, authenticated connection;
     - terminal input to `--set-key` is not echoed;
     - nothing reads a value back.

(The grok PATH bug is #201, off this list.)

## 3. Decisions for the owner (D1 and D2; D3 is the leader's)

- **D1. May one tap start an install or a sign-in on the server?**
  - A: show and copy only.
  - **B (recommended):** a tap opens a NEW terminal on that server, made for this step, with the one command typed and not run. The person presses Enter and finishes the CLI's own flow; no existing terminal is ever typed into.
  - C: a tap runs it at once.

  B keeps the real CLI in a real pane under the person's hand (tenet 3). Every sign-in needs the person anyway (device code, browser link). C would run a remote install script on one tap. B falls back to A wherever the new terminal cannot be made.
- **D2. How does a person set a key such as `DEEPSEEK_API_KEY` without leaving the page?** No file is opened from the page in any option (§2.4).
  - **A: the person sets it in the server's terminal.** Size: nothing new is built beyond D1's terminal step (or Copy if D1 is A). The new terminal of D1 opens with `${EDITOR:-vi} ~/.zshenv` typed, and the card shows "add `export DEEPSEEK_API_KEY=<your key>`, save, come back".
    - Costs: three steps and a terminal editor on a phone. The value passes through the person's own terminal, as over ssh. The key sits in the person's rc file with its own mode (typically 0644, so readable by other local users), and every program the shell starts gets it.
    - Nothing new is built.
  - **B (recommended; NEW work, nothing today carries it; built as the LAST slice, with A's route working from the first): a masked field.** Size: one new store, one hidden helper on every keyed backend's launch line, a write-only RPC and two CLI flags, and readiness reading names. The sentinel matrix below has to pass before it ships. That is about one slice of the size of slice 1. The value goes to the server only and is kept as an app-owned secret for that backend. It is handed to that backend's managed agents at launch, never returned and never written into the person's files.
    - **What exists today, and why it is NOT precedent (corrected, reviewer note 9):** #448 keeps MCP secret values OUT of the launch recipe, the launch env, the line and the script. `spawn::tests::no_backend_puts_an_mcp_secret_on_the_line_and_every_copy_is_private` asserts that for every backend; the values live in each backend's private profile or config file instead. The recipe's `env` pairs are replayed by `relaunch_line` and `relaunch_line_exact` through `with_env` into the typed or scripted line. So a key VALUE in the recipe would break the #448 rule on every restart and restore path. Round 2's claim that the recipe "can carry B" was wrong.
    - **What B would be:**
      - **Recipe:** it holds only a REFERENCE: the variable NAME and "kept by Teammax", never the value.
      - **Store:** the value lives in ONE app-owned file per backend, `<config>/secrets/backends/<backend>.env`. The file is 0600 in a 0700 directory, written by `safe_fs::write_private`, and reads return names only.
      - **How the value reaches the CLI:** the launch line runs the CLI through a hidden, local-only `tmm` helper: `tmm secret-exec <backend> -- <cmd…>`, like `tmm readiness-probe`. The helper opens that file, adds the value to its own environment and `exec`s the CLI, so the value exists only in that process's environment.
      - **Why a helper and not the launch script reading the file:** the launch script is SOURCED into the pane's interactive shell (`shared::write_launch_script`). A script that read the file would leave the key exported in the person's shell after the CLI exits.
      - **Where the value never appears:** argv, the typed line, the pane and its history, the recipe, the script, a log, or any read RPC.
    - **Write, replace, remove:** a write-only RPC and `tmm agent backends --set-key <backend>` (value on stdin) write or replace; `--unset-key` removes. Each answers the NAME and "saved" or "removed".
    - **Next launch vs running agents:** the change applies to every agent of that backend started or restarted after it. A running agent keeps the environment it started with until its restart; the card says "N running dsh agents keep the old key until they restart". Removing a key does not kill anyone.
    - **Precedence:** for a managed agent, the app's key beats the same NAME from the login shell, because it is the person's explicit choice for this backend. readiness says which applies: "DEEPSEEK_API_KEY kept by Teammax (overrides the login shell's)". A hand-started CLI outside Teammax still sees only the shell's.
    - **readiness:** `Need::Env` also accepts "the app store holds NAME" (names only).
    - **Before it may be offered,** synthetic sentinels must pin every launch path: first spawn, team spawn, fork, restart (`relaunch_line`, `relaunch_line_exact`), restore after a gateway restart, and a rotation (replace, then restart: the new value is in the process, the old one is nowhere). Each is checked against the line, the script, the recipe, the pane capture, `ps` and every read RPC. This is the slice-4 acceptance; nothing of it is built in #200.
    - **Costs:** a new hidden helper on every launch line of a keyed backend, and a new secret store. The value travels once from client to server, as MCP values do today. It covers keys read from the environment (dsh, codex's API-key mode, grok's `env_key`, kimi's `api_key_env`); an OAuth sign-in stays D1.
  - **C: the app writes the person's shell file.**
    - Costs: it touches the person's own files (tenet 2: we reach a CLI through its doors, we do not edit the user's setup). Shell rc formats differ (zsh, bash, fish; which file runs for a login shell differs). Duplicate or stale lines appear. The rc's mode decides who can read the key (often 0644).

  B is the only option that is one step and touches nothing of the person's. It is also the only one that needs new launch machinery, and it is offered as that.
- **D3 is decided by the leader (ruling 200-2), not asked:** a backend counts as ready only on a stated basis: the CLI's own sign-in answer, a found credential (§2.1 row 5), or a recorded answer (row 4). No model call of ours. "Not verified" is never counted.

## Residual risk

- **Installers change.** Installer behaviour and URLs are as measured on Linux on 2026-12-07; each declared line carries its date and version. No macOS measurement exists.
- **Login commands were not completed.** They are read from each CLI's `--help`; no sign-in was finished, because no credential is allowed in the audit. The claude login screen and every first model answer outside this host are not tested.
- **Clean prompt not measured.** Whether a line typed into a just-created window survives bash and zsh startup is unmeasured (slice 3 measures it, and Copy is the fallback).
- **The last answer starts empty.** It needs `via = replied` plus a backend recorded at the end, which slice 1 adds; history before it is not credited. codex's `completed`-with-error gap is named in §2.1.
- **npm `--prefix ~/.local` was measured for install and `--version` only.** dsh on Node 24 skipped install scripts, and whether it runs after that is not tested.
- **Evidence:** no credential or shell history is in the audit evidence. The dsh URL token is redacted, and the rig's gateway token is a throwaway for a disposable container on an internal network.
