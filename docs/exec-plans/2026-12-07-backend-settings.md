# Backends: set a backend's provider and environment from the app, and check it (board #204, 2026-12-07)

Source: @human 2026-12-07 14:10: "最好在我们自己的 TMax 里面也可以去配置一些选项，比如说环境变量用的什么 provider 等。相当于我们 UI 上也可以去做相关的检查和配置". Leader's reading (#200 note 18): this answers #200's D2 in the direction of B and widens it, replacing "slice 4, one key field". This ticket is design only; nothing here is built. It builds on [2026-12-07-backends-setup.md](2026-12-07-backends-setup.md) (§3 D2 B and slice 4's boundaries, reviewer note 13 on #200) and on #202's state function. Product-name strings are written as "the app" until #205 settles the spelling. **Round 3** (reviewer notes 7-8 and 10, ruling 204-2): exact binding to the effective provider and full normalized URL; secret writes carry the revision and destination they were typed for; the helper checks the recipe's revision against the store; evidence counts only under the revision it ran under. **Round 2** (reviewer notes 2-4 at 85aff741): no store reader at all; base URLs validated and secrets bound to their provider and origin, CLEARED when either changes (ruling 204-1); one atomic revision; a per-backend effective plan that the checks read; stdin only in the CLI; versions on every preset.

Evidence marks: **measured** (ran it, output kept), **cited** (a doc, the code, or an earlier measurement, named), **not tested**.

## 1. What a person sets, per backend, and through which door

A "door" is how a value reaches a MANAGED agent of that backend, without the person's own files:
- **env**: the environment of the launched CLI process.
- **render**: a key in the config the app already renders into the isolated home (non-negotiable 10).
- **person only**: settable only in the person's own files or by the CLI's own login.

| backend | provider / endpoint / region | key | default model | doors and evidence |
|---|---|---|---|---|
| claude | Anthropic (default); Bedrock: `CLAUDE_CODE_USE_BEDROCK=1`, `AWS_REGION`; a gateway: `ANTHROPIC_BASE_URL` | `ANTHROPIC_API_KEY` / `ANTHROPIC_AUTH_TOKEN`, or `AWS_BEARER_TOKEN_BEDROCK`, or the AWS chain | `ANTHROPIC_MODEL` | **render**: the managed home's `settings.json` `env` block, which `render_claude` already writes (the Bedrock channel is cited and was measured live on 2.1.258 and 2.1.318, agents-overview § claude on Bedrock). The key needs care: **env alone is not enough interactively**. Measured on 2.1.318 (#2): with only `ANTHROPIC_API_KEY`/`ANTHROPIC_AUTH_TOKEN` the pane says "Not logged in", and it answers with an `apiKeyHelper`. So a claude key needs an `apiKeyHelper`. The ONLY form considered (round 2, reviewer note 2) is a constant helper that prints the key claude ITSELF inherited from its own launch environment (`printf %s "$ANTHROPIC_API_KEY"`), with no access to the app's store. Whether claude 2.1.319 accepts that helper is **not tested**; until a private rig passes it, the claude key preset is unavailable. `ANTHROPIC_BASE_URL` is in Claude Code's docs (cited: code.claude.com docs, settings and env); a gateway was not measured here |
| codex | `model_provider` and `[model_providers.<id>]` (`name`, `base_url`, `env_key`, `wire_api`) | the provider's `env_key` variable, `OPENAI_API_KEY`, or `codex login` (`auth.json`) | `model` | **render**: the managed profile file `tmm-agent.config.toml`, layered over the user's config (#448, measured for `mcp_servers` on 0.162.1; `model` and effort are carried there since #455). Whether a profile file may also DEFINE `[model_providers.<id>]` and select it was **not tested**; that is the first measurement of slice 2. **env**: the key, by its `env_key` NAME (cited: codex config docs; this host runs a custom provider whose `env_key` is `UST_API_KEY`, #70) |
| grok | `[model.<id>]` with its `env_key` (and endpoint) in config.toml; `[models].default` | the `env_key` variable, or `grok login` (`auth.json`) | `[models].default` | **render**: `grok_config_toml_from` already copies the user's `[models]`/`[model.*]` into the home (cited, agents-overview § grok; answered live on a Bedrock custom model). **env**: the key. Which keys `[model.*]` takes beyond `env_key` was **not tested** on 1.0.104 |
| kimi | `[providers.<p>]` `type`, `base_url`, `api_key_env`; `[models.<alias>]` `provider`, `model`; `default_model` | `api_key_env`'s variable, or `api_key` in the file, or `kimi login` | `default_model` | **render**: `render_kimi` copies `default_model`, `[providers]` and `[models]` into the home's `config.toml` (measured on 2.0.2, #224: the Bedrock OpenAI-compatible provider). **env**: the key, by its `api_key_env` NAME (measured: `KIMI_API_KEY` there) |
| omp | `models.yml` `providers.<p>` (endpoint, api); `config.yml` `modelRoles` | provider env variables, or `agent.db` (its login) | `modelRoles.default` | **render**: the home is omp's whole relocatable directory; `models.yml` and `modelRoles` carry (cited, agents-overview § omp, measured on 18.15.0). Env-keyed providers "need nothing and lose nothing" (cited). Which env name each provider reads was **not tested** for omp itself |
| pi | `models.json` `providers.<p>` `baseUrl`, `api`, `apiKey`; a built-in provider routed through a proxy by `baseUrl` alone | the provider's env variable (`ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, `DEEPSEEK_API_KEY`, `XAI_API_KEY`, …), `apiKey` in `models.json` (literal, `$NAME`, or `!command`), or `/login` (`auth.json`) | `/model` (session) and settings | cited from pi's own docs on this host (pi 1.7.0, `docs/models.md` lines 10-74, `docs/providers.md` lines 20-61). Precedence (cited, models.md:23): `--api-key`, then `auth.json`, then `models.json` `apiKey`, then env. **env** works for a key; **render** of `models.json` into the home is the pi section's own door (agents-overview § pi), with an app-added provider **not tested** |
| kiro | none to choose (AWS-hosted) | `KIRO_API_KEY` (this host signs kiro in by it, cited: agents-overview § A managed kiro forks the user's settings), or `kiro-cli login` | `chat.defaultModel` | **env**: `KIRO_API_KEY`. **render**: the model goes in the home's `settings/cli.json` (`kiro_settings_from`, cited) |
| dsh | `DEEPSEEK_BASE_URL` | `DEEPSEEK_API_KEY` | its profile's model (`dsh::DEFAULT_MODEL`) | **env**: both (measured in dsh's own tests: a real dsh pointed at a local server by these two, `dsh_tests.rs`). The model is in its profile (render, cited) |

Rows that stay **person only**: any CLI's OAuth or device sign-in (claude, codex, grok, kimi, kiro, pi `/login`, omp's setup). These are #202's `sign_in` step through the CLI's own door (tenet 3), never a form in the app.

## 2. The model: app-owned settings per backend (round 2)

- **Two kinds.**
  - **plain**: provider choice, base URL, region. Shown and editable, and never a credential. The model is NOT a setting here: it stays the definition's existing Model field and catalogue (one mechanism per job).
  - **secret**: keys and tokens. Write-only: a read says only the NAME and "set", and NOTHING reads one back. There is no `secret-get` and no store reader of any kind (reviewer note 2).
- **One store, the declared one** (tenet 7): a `backend_settings` table in state.db (0600, `safe_fs::private_db`) holding `(backend, name, kind, value, bound_to, revision)`. A backend accepts only the names and render keys its OWN file declares, each with its kind. A name that passes `env_name_ok` is not by itself a destination: only a declared name is.
- **A base URL is a credential destination** (reviewer note 3), so it is validated at the door:
  - `https://` only. `http://` is allowed only for a loopback host (127.0.0.1, ::1, localhost), as dsh's own tests use.
  - No userinfo, no query and no fragment.
  - A URL that fails is refused whole, and a refused value is never stored or echoed.
- **A secret is bound to where it goes** (ruling 204-1 (2); round 3, reviewer note 7). Each secret row records `bound_to`, and with it the binding is exact:
  - **What it holds:** the canonical EFFECTIVE provider (the preset id or `custom:<declared provider name>`) and the FULL normalized base URL. Normalization lowercases the scheme and host, drops the default port, removes dot segments and trailing slashes, and keeps the path. Two URLs on one origin that differ by tenant or path are different destinations.
  - **Clearing:** changing the provider or that URL CLEARS every secret bound to the old one, in the same atomic save. The page says why: "The saved AWS_BEARER_TOKEN_BEDROCK was cleared because the provider changed. Enter it again for <destination>."
  - **A secret write names what it was typed for:** `expect_revision` (the revision the dialog was opened on) and `destination` (provider and normalized URL). If either no longer matches, for example because another client switched the provider while this dialog was open, the write is REFUSED without echoing anything. The dialog says "The settings changed since you opened this; enter the key again", and the key must be typed again for the new destination.
  - So a key reaches a destination only by being typed for that exact destination.
- **One atomic snapshot, checked across processes** (round 3, reviewer note 7).
  - **Save:** a save writes all of a backend's changed rows in ONE transaction and bumps that backend's `revision`. A transaction alone does not tie the render to the exec, which are two consumers in two processes.
  - **Render:** the render writes the revision it rendered into the recipe (`settings_revision`, a number, never a value).
  - **Exec:** `tmm secret-exec` reads the secrets AND the current revision in one read transaction. If the current revision is not the recipe's, it injects nothing and execs nothing; the pane says "the backend's settings changed since this agent was prepared; restart it", and the start reports a failure. Every restart re-renders (`refresh_agent`), so the normal path never meets the mismatch; it is a race guard, not a routine step.
- **How each kind reaches a managed agent.**
  - **plain:** through the backend's renderer into the config it already writes into the isolated home: codex profile, claude `settings.json` `env`, grok/kimi `config.toml`, omp `models.yml`/`config.yml`, pi `models.json`, kiro `cli.json`.
  - **secret:** into the environment of the CLI process only, through `tmm secret-exec <backend> -- <launch program …>`.
    - The recipe holds the NAMES and the revision, never a value.
    - The helper refuses unless the program after `--` is that backend's DECLARED launch program, resolved on the managed PATH as an absolute path. It injects only that backend's declared, bound names, then `exec`s that path.
    - The rendered configs carry only references (`env_key = "NAME"`, `api_key_env`, pi's `$NAME`).
- **The trust boundary, said plainly:**
  - Any process of the same uid can read state.db (0600) directly. The helper is a hygiene boundary, not a security boundary against the same user.
  - What it guarantees: no value in any process's ARGUMENTS, the typed line, the pane, shell history, the recipe, the script, any rendered file, any log or any read RPC.
  - The consuming CLI process, its environment and every subprocess it starts (which inherit that environment) are inside the boundary. So is a privileged observer on the host.
  - "Never in ps" means never in process arguments.
- **Precedence** (decision A, decided by the leader in ruling 204-1): for a MANAGED agent, the app's setting wins over the same name from the person's login shell. The person's own files are never written. A CLI that ranks its OWN stored login above an env key (pi: `auth.json` before env, cited) is not overridden. §2b makes the check say so, never "ready on the app's key".
- **Write, replace, remove:** a write-only RPC per change (`backend_settings_save {backend, changes: [{name, value?|remove}]}`, all-or-nothing) and `backend_settings_list` (names, kinds, plain values, `set`, and the provider and origin each secret is bound to, plus the revision). Values arrive over the E2E channel only. A remote write without E2E is refused.
- **Running agents change at their next launch.** They keep the environment and config they started with: the helper ran once, at their exec. After a save the card says "2 running claude agents use the old setting until they restart". Removal likewise reaches only the next launch. No restart-all button.

## 2b. Checks describe what the managed launch will actually use (reviewer note 4)

ONE function per backend, `Backend::effective(settings, person's files, login shell)`, returns the plan a managed launch of THIS revision follows. It is the SAME code the launch uses: the renderer and the helper read their inputs from this plan, so the check cannot describe a launch other than the one that runs (ruling 204-1 (3)). The plan holds:
- which provider and destination;
- which credential source wins, by that CLI's own documented precedence;
- whether every required key is present and bound.

#202's `next()` reads that plan instead of today's `Need`.
- **The basis names the winner**: "credential: set in the app (OPENAI_API_KEY → api.openai.com)", or "credential: your own pi sign-in (auth.json), which pi uses before the app's key".
- **Evidence is attributed to the revision it RAN under, not to when it arrived** (round 3, reviewer note 8). A running agent deliberately keeps revision A after B is saved, and its reply can be posted after the save.
  - **Answers:** #202's qualifying end records the revision the agent was LAUNCHED with beside `answered_by`. The revision comes from immutable launch evidence. **Amended by ruling 207-1 (1):** the helper sets `TMM_SETTINGS_REV=<backend>:<n>` in the CLI's own process environment at exec, and the notify helper copies it into every envelope that incarnation produces, as it already copies `TMM_LAUNCH`; an environment is fixed at exec for that incarnation, while a rendered hook file is rewritten at every refresh. (The round-3 text had the render write it into the hook command.) Built in #207: agents-overview.md § A backend's key set in the app. It is never read from today's `launch.json` when a delayed end is consumed. Row: an old incarnation's Stop delivered after a restart on the new revision credits the OLD revision. Only an answer under the CURRENT revision makes the row `answered` or counted. An older or unknown revision is history ("answered under earlier settings").
  - **Tests:** a kept kiro Test records the revision its probe ran under, and counts only while that is current.
  - **Catalogues:** a catalogue's stamp includes the revision it was fetched under (as codex's follows its config, #70).
  - **Row:** an agent runs on A; B is saved; the old agent answers after the save. B is still `unverified` or `ready` on its credential, never `answered`. After a restart on B, B's first answer qualifies.
- **Examples, each a row of the build's tests:**
  - A saved key while an incompatible login wins: the person's own codex `auth.json` with `model_provider` openai, and an app `OPENAI_API_KEY`. The plan names codex's own rule. If that rule is not documented or measured, the row is `unverified`, not `ready`.
  - The provider switched, so its key was cleared and is missing: `set_key`, naming the provider and origin.
  - Removal falling back to the person's own config or shell: the row says what it falls back to ("your login shell's DEEPSEEK_API_KEY").
- **Unmeasured combinations** stay unavailable, or labelled `unverified`, until the documented door passes a private rig. That covers a preset not yet measured, a backend whose precedence is not documented, and a provider added in a file not yet proven to be read.

## 3. Presets: only what was measured or cited

A preset fills the NAMES and the non-secret defaults, so the person types only the key. Each is declared in the backend's own file with its source and version. No preset comes from memory.

| backend | preset | fills | source |
|---|---|---|---|
| claude | Anthropic API key | secret `ANTHROPIC_API_KEY`, injected into claude's env; `apiKeyHelper` prints claude's own inherited value | **unavailable until measured**: a helper made the pane answer on 2.1.318 (#2), but this constant-helper form was never run. Measure on claude 2.1.319 first |
| claude | Amazon Bedrock | plain `CLAUDE_CODE_USE_BEDROCK=1`, `AWS_REGION`; secret `AWS_BEARER_TOKEN_BEDROCK` (the model stays the card's existing Model field, one mechanism) | measured live on claude 2.1.258 and 2.1.318 (§ claude on Bedrock), with the token from the environment, which Bedrock reads |
| codex | OpenAI API key | secret `OPENAI_API_KEY` | **not available: no measured door on 0.166.0** (ruling 207-2). Measured in #207's rig (run2, P11, the real codex-cli 0.166.0 against a stand-in): with only `OPENAI_API_KEY` in its environment `codex exec` sends no Authorization header and the TUI opens its browser sign-in; `auth.json`'s key is sent alone and beside it; `CODEX_API_KEY` is sent by `exec` only, which a managed codex does not run. The readiness row that counted the variable is #208 |
| codex | A custom OpenAI-compatible provider | plain `model_provider`, `base_url`, `env_key` (the name the key is stored under); secret: that key | **not available** until measured (ruling 207-2): cited (codex config docs; this host's UST provider, #70); defining it in the profile file is **not tested**, and whether its `env_key` is read is #208's measurement, so this preset waits for slice 2 |
| kimi | Bedrock (OpenAI-compatible) | plain provider `type="openai"`, `base_url`, model alias; secret under `api_key_env` | measured on Kimi Code 2.0.2 (#224); the audit installed 2.9.0, so it is re-measured on 2.9.0 before it is offered |
| dsh | DeepSeek | secret `DEEPSEEK_API_KEY`; plain `DEEPSEEK_BASE_URL` (optional) | measured against dsh 0.2.0-rc.2 (dsh tests) |
| kiro | API key | secret `KIRO_API_KEY` | cited on kiro-cli 3.8.1 (this host signs in by it) |

grok, omp and pi get no preset: no app-added provider was measured for them. They offer the declared key names their docs list (pi: the providers table, cited) with no defaults.

## 4. Checks

- §2b's plan is the check, and it states names and destinations only.
- After a save, the page runs ONE Refresh (the existing check). Nothing polls.
- Side-effect-free probes, as measured in the audit:
  - `claude auth status` writes only inside its scratch dir (measured #492).
  - `codex debug models` is read-only, takes 0.02 s and makes no network call (measured #70). It shows the provider config parses, NOT that the key works.
  - kiro's whoami and `--list-models` are NOT side-effect free (they write `data.sqlite3`, measured), so they stay behind Test.
  - `grok models` printed "You are not authenticated." signed out (measured). Whether it writes state was **not tested**, so it is not used.
- No model call of ours. Whether a key works is known at the first answer under THIS revision (§2b).

## 5. The UI (mock: [2026-12-07-backend-settings-mock.html](2026-12-07-backend-settings-mock.html), frames at 390 and 1280)

- **Where:** in #203's harness card, a "Settings" block (设置) under the state card and above Model / Thinking effort / While busy. On the phone it is the same block inside the harness editor.
- **Provider:** one `ui/Select`, the preset list plus "Custom". A preset fills the plain rows and names the secret rows. Custom shows the backend's declared names only.
- **Plain rows:** label, value, editable.
- **Secret rows:** label (the NAME), then "Not set" with Set, or "Set" with Replace and Remove. This is the existing masked-value pattern of MCP secrets (`<set>`, mcp_mask.rs). Set and Replace open a `ui/Dialog` with one masked input, and Remove uses `ui/ConfirmDialog`. The value is never shown, not even right after typing.
- **After a save:** "Saved. 2 running claude agents keep the old setting until they restart." Then the one Refresh, and the state card follows.
- **Words:**

| key | en | zh |
|---|---|---|
| block | Settings | 设置 |
| provider | Provider | 提供方 |
| custom | Custom | 自定义 |
| not set | Not set | 未设置 |
| set | Set | 已设置 |
| actions | Set · Replace · Remove | 设置 · 替换 · 移除 |
| dialog | Set {NAME} for {backend}. It is kept on this server and only given to {backend}'s agents. It is never shown again. | 为 {backend} 设置 {NAME}。它只保存在此服务器上，只交给 {backend} 的 agent，之后不再显示。 |
| saved | Saved. {n} running {backend} agents keep the old setting until they restart. | 已保存。正在运行的 {n} 个 {backend} agent 重启后才会用新设置。 |
| overrides | Overrides the login shell's {NAME}. | 覆盖登录 shell 里的 {NAME}。 |
| basis | set in the app | 在本应用中设置 |

## 6. CLI parity

- `tmm agent backends settings <backend>`: names, kinds, plain values, secrets as `set` / `not set` with the provider and origin each is bound to, and the revision.
- `tmm agent backends set <backend> <NAME>`: the value of EITHER kind comes from stdin. A secret is not echoed on a terminal. Nothing is taken from argv.
- `tmm agent backends unset <backend> <NAME>`. After a provider or origin change, a cleared key is set again with `set`; there is no rebind.
- `tmm agent backends preset <backend> <preset>`: fills the plain rows and lists the secret names still to set.

No value appears in argv, and every answer carries names only.

## 7. Security, restated as the build's acceptance

- **Kept from #200 slice 4** (reviewer note 13):
  - no promise of secrecy from the CLI that consumes the key, from the subprocesses it starts, or from a privileged observer on the same host;
  - the helper runs only the declared program with the declared names;
  - keys are written from a remote client only over a confidential, authenticated connection, and a remote write without E2E is refused;
  - no echo, and no read-back.
- **Controls with synthetic sentinels:**
  - **no reader:** a direct `tmm secret-exec claude -- env` (or any program that is not the declared one) is refused. No command prints a stored value.
  - **running agent:** after a rotation or removal, a running agent keeps the old key until its restart. Nothing it can call reads the new one.
  - **endpoint switch:** two local endpoints, A and B, and a sentinel key saved for A. After a switch to B the key is cleared: B never receives it, and only re-entry for B sends one there.
  - **atomic save:** a launch racing a save either runs the revision it was rendered with, or refuses (recipe and store revisions differ). It never mixes them.
  - **same origin, other path:** two base URLs on one host that differ by path are two destinations. A key saved for one is cleared by a switch to the other.
  - **stale dialog:** a Set dialog opened on revision A, with the provider switched to B by a second client before submit, is refused with nothing echoed, and the key is not stored for B.
- **The sentinel matrix**, every launch path with a synthetic secret: first spawn, team spawn, fork, restart (`relaunch_line`, `relaunch_line_exact`), restore after a gateway restart, a rotation (set A, start, replace with B, restart: B in the process, A nowhere) and a removal. Each is checked against the line, the typed line, the script, the recipe, every rendered config file, the pane capture, `ps`, every read RPC and the gateway log.

## 8. Not built, the slices, and the owner's decisions

**Not built:**
- No writing of the person's own files: tenet 2, and the rc modes measured in #200.
- No OAuth or device login in the app (tenet 3).
- No per-custom-agent overrides (decision B).
- No restart-all button.
- No validation of a key by a model call.
- No presets for grok, omp or pi until measured.

**Slices** (ruling 204-1 (5)):
1. **Key-only backends, end to end** (M+), shippable alone: dsh (`DEEPSEEK_API_KEY`) and kiro (`KIRO_API_KEY`); codex with `OPENAI_API_KEY` LEFT the slice by ruling 207-2 (measured: codex 0.166.0 does not read it, table above). It has NO editable endpoint at all (ruling 204-2 (4)): each key is bound to its backend's built-in destination, and dsh's `DEEPSEEK_BASE_URL` waits for slice 2. The effective plan ENFORCES that destination at launch (reviewer note 13). A key is injected only when the effective provider and endpoint are the built-in ones. If the person's own config or environment routes the CLI elsewhere (codex's own `model_provider` custom provider; a shell `DEEPSEEK_BASE_URL`), the app's key is NOT injected, and the row says why: 'your own config sends codex to <provider>; the app's key is for OpenAI'. The revision, the render-to-exec check and the evidence attribution are in from the start, so no evidence is migrated later. It covers:
   - the `backend_settings` store with revisions and the atomic save;
   - the declared key names;
   - `tmm secret-exec` at launch, with the recipe holding references only;
   - `Backend::effective` for these three, read by #202's `next()`;
   - the CLI verbs (stdin only);
   - the UI's secret rows in #203's card (Set / Replace / Remove, the running-agents line).

   Its acceptance is the controls and the sentinel matrix.
2. **Providers through the renderers, one backend at a time, each measured on a private rig first** (M per backend): URL validation and binding, plain rows, presets and the provider Select. The order:
   - codex custom provider: first, does the profile file define it?
   - kimi Bedrock, re-measured on 2.9.0;
   - claude Bedrock;
   - claude's key through the constant `apiKeyHelper`, if measured;
   - grok, omp and pi only after their doors are measured.

**Decided by the leader (ruling 204-1), not asked:**
- **A:** for an agent the app manages, the app's setting wins over the login shell's same name, and the page says it overrides.
- **B:** settings are per backend only. Per custom agent is not built, and the store does not preclude it.

## Residual risk

- **codex provider in the profile file:** whether a profile file can define and select `[model_providers.<id>]` is unmeasured. Until slice 2 measures it, a custom codex provider stays in the person's own config.
- **claude's `apiKeyHelper` path:** the constant helper that prints claude's own inherited key is unmeasured. Until a private rig passes it on 2.1.319, the claude key preset is unavailable (Bedrock's env token is unaffected).
- **omp, pi and grok provider additions** are unmeasured, so they get key names only.
