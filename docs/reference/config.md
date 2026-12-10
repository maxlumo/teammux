# Configuration reference

Runtime configuration of the WebSocket server and the Team feature. Build and dev-loop settings are in `../conventions/development.md`.

`tmm gateway status` shows where the RUNNING gateway listens (its own answer; a difference from the file is named, board #222: tmm-cli.md § The listen line). `tmm setup --host <addr> [--replace]` sets the listen address with no question (board #216: creates the file with a token if there is none, never replaces another address without `--replace`, never prints the token). `tmm setup` writes the connection keys interactively (board #323; the first `tmm gateway` asks too when the file is absent), keeping every other byte (board #246: every writer, setup, `setup --host`, the gateway's first-start token and keys, `rotate-key` and `rotate-token`, changes the file's own text through `config_door::set_keys`: a replaced value keeps its line's spelling, spacing, inline comment and line ending; an inserted key is one line ending as the file's lines end; a cleared key takes only its own line, so a comment line written above it stays and then stands above the next line; the door takes a writer's key changes, never a text, applies them itself, and checks that the result parses to the old file with exactly those keys changed, every other value compared by the bytes of its own source text at the span the parser gives it (so a `nan` nobody asked to change is equal to itself, and `0x10` respelled `16` is a change), else nothing is written; named limit, #234's: a piece of code that writes the config path without the door, through a path it got from elsewhere, is caught by no guard) and saving paths absolute; a file it cannot read or parse is left untouched and stops the command. File: `<config>/config.toml`, the configuration directory chosen as described under *Where the configuration lives* — token, host, port, tmux_socket, tls_cert, tls_key, scrollback, disconnect_grace_secs, kiro_engine, agent_cap, ui_dir, restore_on_start, trusted_proxies, and the gateway's own two keys `url_signing_key` and `noise_static_key` (below).

```toml
token = "auto-generated-uuid"  # written on first launch; `tmm gateway rotate-token` replaces it (board #243)
host = "0.0.0.0"               # optional
port = 9899                    # optional
tmux_socket = ""               # optional, tmux -S path
tls_cert = ""                  # optional, PEM cert for wss://
tls_key = ""                   # optional, PEM private key for wss://
disconnect_grace_secs = 600    # optional
restore_on_start = true        # optional; board #422 (false turns the automatic start off)
ui_dir = ""                    # optional, absolute path of a built web UI (dist/)
trusted_proxies = []           # optional; board #441 (OFF: read the preconditions below first)
```

**The gateway's keys (board #234).** `url_signing_key` (`K`, which signs the `/dl`, `/up` and scope links through labelled subkeys) and `noise_static_key` (`S`, the gateway's static key for the per-device login, board #218) are 64 hex characters each, made from the OS's randomness at the gateway's FIRST start and written into config.toml through the same in-place edit `tmm setup` uses: only the missing keys are inserted, as top-level keys after the existing ones and before any `[table]`; every other key, comment and blank line stays; the write is atomic and 0600, on the file's real path (a symlinked config.toml stays a link), under one lock so two racing starts end with the same keys. Measured in the isolated runner on a file with comments, a trailing table and a symlinked path: the first start adds exactly the two lines, a second start changes nothing (#234 evidence). They are never returned, shown or logged and have NO environment override. A copy of config.toml is, as with the token, a copy of every credential. A file that does not parse, or a malformed key, is never written: the gateway then runs on keys made for that start and says so on stderr without quoting the file. **Every writer of config.toml goes through ONE door** (`config_door::edit`, board #234, ruling 234-2): the file's own lock (`.<name>.lock` beside its real path), the file as it is NOW, the writer's own edit, a schema check of the new text, an atomic 0600 write. Its writers: the keys' first start and `rotate-key`, `tmm setup` (its answers are applied to the file as it is when they are written, not as it was when the questions began), `tmm setup --host`, and the token a start generates. A writer waits for the lock (a holder holds it for one read-edit-write); none ever puts back text from before another's change. **The door serialises DECISIONS, not only writes** (rulings 234-4, 234-5): every `tmm setup` answer is one of three, decided again on the file under the lock: GIVEN (typed, `n` for a new token, `-` to clear): applied as given; KEPT (Enter on a value the file had when it was shown): the file is left as it is then, present or absent, byte for byte, so Enter never puts back what another writer removed and never rewrites a kept path (a relative or `~` socket path stays as written; before #234 Enter rewrote it absolute); DEFAULT (the wizard made it because the file had none: the port, the address, a new token): set only where the file still lacks it, and setup says when a token written meanwhile was kept. The TLS pair is KEPT only when Enter was pressed on both the certificate and the key the file had; a typed certificate or key makes it GIVEN. How an answer is classified comes from what the person did at the prompt, before any normalisation, never from comparing values (ruling 234-6). A typed path is still saved absolute. `tmm setup` and `tmm setup --host` write THROUGH a symlinked config.toml, as the keys do (before #234 they replaced the link with a regular file). The lock is not re-entrant: no writer's edit loads the config. A counted table pins every source file that names this config path (`config_door::tests::every_file_that_names_our_config_path_is_counted`); `write_0600` is private to the door. **The generated token is a TOP-LEVEL key** (ruling 234-3, a measured fix): before #234 it was appended, which put it inside a trailing `[table]` where nothing reads it, so every later start ran on a new token (main 5d87e245, #234 note 20); a file with a top-level token is left byte-identical, a token from the environment is not written (as before), and a file that does not parse is not written, so each start of a gateway on it runs on a login token of its own, which clients must be given again after each restart until the file is repaired. **`tmm gateway status`'s keys line** is the RUNNING gateway's own state (its login answer's `keys`, websocket-rpc.md): nothing when it runs on the file's keys; `this start only: …` when it made its own; `changed: …` when the file the configured path resolves to NOW no longer holds the keys it runs on (a repair on disk, a `rotate-key`, keys remade by another start, a config symlink retargeted), worded by what a restart will do: use the file's other keys, make new ones (the file holds none), or run on keys of its own (a key is malformed or the file does not parse). With no gateway of ours answering (status cannot log into a gateway started on a file that does not parse: there is no token in it), it says what the file holds: nothing with both keys in place, `config.toml has none yet: …`, `config.toml does not parse: … and on a login token of its own too (unless `TOKEN` is set in the gateway's environment), so clients must be given the token again after each restart …`, or `config.toml cannot hold them …`. The state's read of config.toml at each login runs on the blocking pool. `tmm gateway rotate-key` replaces `S` the same way (at the next start; once devices are paired, every device pairs again).

Env vars `TOKEN`, `HOST`, `PORT`, `TMUX_SOCKET`, `TLS_CERT`, `TLS_KEY`, `SCROLLBACK`, `DISCONNECT_GRACE_SECS`, `KIRO_ENGINE`, `AGENT_CAP` override config. **An installed gateway service does not use them** (board #323): it runs `tmm gateway start --service`, which loads `config.toml` ALONE, so neither the installing shell nor the user manager's environment can change its port, bind, token or TLS. `tmm gateway install|status` say so when any override is set in the calling shell, and `status` reads the same file-only view, read-only. Put a lasting change in `config.toml`, then `tmm gateway restart`. The service's own environment is fixed at install: `XDG_CONFIG_HOME`, `HOME`, `PATH` and, when the installing shell sets them, `LANG`, `LC_ALL`, `LC_CTYPE` (board #154); a changed PATH or locale reaches it through `tmm gateway install` again. (The retired Team feature's `TEAM_*` keys are gone, board #100; `projects::rooms::import_legacy` still reads `TEAM_DB`/`team_db`/`crew_db`/`agora_db` once to locate a legacy team.db for the one-off chat-history import.)
Default scrollback: 500 lines.
`ui_dir` (config.toml only, absolute): a built web UI the gateway serves on its own port (board #323). Unset: the UI built into the binary (`--features embed-ui`, what `pnpm run build:server` builds), else none. A `ui_dir` without a readable `index.html` serves nothing — `tmm ui` says why. See tmm-cli.md § The web UI on the gateway's own port.
`<config>/AGENTS.md` — optional app-wide agent instructions, prepended to every managed agent's system prompt at spawn (`tmm prompt`, Settings → Agents). Absent = none. See `docs/design-docs/features/tmm-cli.md` § The app-wide instructions.
`state.db` must live in a directory only you can change: the default configuration directory is made 0700, and a custom `TMM_STATE_DB` directory must be yours and not group- or other-writable, under ancestors owned by root or you (sticky allowed), or the store refuses to open (board #448; agents-overview.md § A definition's secrets). Per-agent settings are not in this file: each registry definition (backend, model, effort, input mode `queue`|`steer`, prompt, skills, MCP) lives in `state.db` and is edited in Settings → Agents or with `tmm registry save`. The input mode is offered only for kiro and codex; see agents-overview.md § The input mode.
A managed codex compacts its conversation at **700,000 input tokens** (board #66): `model_auto_compact_token_limit` in the managed profile (`<home>/codex/tmm-agent.config.toml`, `codex::AUTO_COMPACT_TOKENS`), never in the user's `config.toml`, which the home links. Not configurable. Measured provider limit: the UST gateway refuses a request body over 10 MB (`request body exceeds 10 MB limit`; 10,467,328 bytes taken, 10,531,840 refused; `pnpm run test:live:docker codex-limit`, 2026-11-08, with unbilled requests naming a model nobody serves: every one of its 12 steps answered either `404 model_not_found`, a body taken, or `413 body_too_large`, the only two answers the check counts; any other status fails the run, #66 round 1). Measured ratio: the team's codex rollouts ran 4.1 to 8.7 bytes of history per input token. The arithmetic (orchestrator, #66 note 5): 10,467,328 B / 8.7 B per token = 1,203,141 tokens; x 0.6 margin = 721,885; rounded down to 700,000. Codex's own threshold comes from the window (`model_context_window = 1050000`, clamped to the catalogue's 872,000) and is higher, so this one takes effect. codex-cli 0.166.0 takes the key from a profile file (the same check: a limit of 2000 compacted once over two turns, no key compacted never). It prevents a 413 from history size only. **`max_output_tokens` stops are not addressed**: the rollouts hold 14 (11-06 and 11-07, from 376,464 input tokens), but requests also succeeded up to 807,802, so input size is not shown to cause them (inferred unrelated, not tested). The earlier gateway's 413s (11-05, from 340,226 tokens) were on a retired endpoint and bound nothing today. A trusted project `.codex/config.toml` sits above the profile (#448) and can set its own.

`kiro_engine` (default `v3` since board #226; env `KIRO_ENGINE`): the kiro-cli agent engine a NEW managed kiro agent is spawned with — `v2` or `v3`. An existing agent keeps its own declared engine (its home's `chat.agentEngine`), so changing this key moves nobody: a move loses the conversation (measured on #226); `tmm agent engine <name> v2|v3 --yes` moves one agent. Under `v3` each managed kiro agent also gets a symlink `<ws>/.kiro/agents/<name>.json` into its isolated home (see agents-overview.md § kiro 2.22.1), and its launch line carries `--trust-workspace`, so the v3 "Trust this workspace?" menu never parks an unattended pane (board #487). Boards #207, #226.

`agent_cap` (default `16`; env `AGENT_CAP`): how many managed agents one project may run at once, a whole number from 1 to 64. Counts the project's managed agent windows (a stopped agent and a hand-started shell do not count); a team spawn counts its expanded members, and a team save is refused when its expansion is larger. Read at every spawn, team spawn and team save, so a change applies with no gateway restart. Anything else (0, negative, over 64, not a whole number) uses 16 with a note on stderr; the rest of the file still loads. 16 is the leader's default (the owner said 8 was too small and gave no number). See agents-overview.md § The spawn cap. Board #178.

Default restore_on_start: true (since board #422 round 4's live acceptance, `scripts/restore-acceptance.sh`). A gateway start after a host reboot brings back the sessions and agents the last checkpoint saw live (`docs/design-docs/features/projects.md` § After a host reboot); `false` turns that off, and so does a config.toml that cannot be read or parsed (said on stderr by kind and line/column only, never the file's text, which holds the token: a person's opt-out is never lost to a torn file). The switch governs only the automatic start: `tmm project restore --run` is the person's door either way, and `tmm project restore` shows the switch's state.

`trusted_proxies` (config.toml only; default OFF): IPs or CIDRs whose `X-Forwarded-For` the auth lockout believes (board #441; websocket-server.md § The lockout key behind a trusted proxy). From a TCP peer inside the list, the lockout is keyed by the right-most `X-Forwarded-For` entry outside the list; any missing or unusable header keys by the peer, as when OFF. A wrong entry or shape turns the key off as a whole (said once, by position) and leaves the rest of the file loading. `tmm gateway status` shows what the running gateway does. **Read before setting it:**

- *What it trusts.* `trusted_proxies = ["127.0.0.1/32", "::1/128"]` trusts every program that can open a TCP connection to the gateway's port from this host without passing the proxy, and each can choose its own lockout key (dodge it, or lock someone else out). Two preconditions: (1) the reverse tunnel's far end binds loopback only. On tky, sshd's `GatewayPorts yes` makes the `-R 127.0.0.1:9899` and `:5173` forwards listen on 0.0.0.0, reachable without Caddy from the security groups' other sources; set `GatewayPorts clientspecified` (or `no`) and confirm with `ss -ltn` that they listen on 127.0.0.1 only. (2) This host's agents reach the gateway over the local socket (board #440), not TCP, and no other local program you do not trust talks to the TCP port.
- *What reaches the gateway today.* Caddy on tky, without its own `trusted_proxies`, replaces any incoming `X-Forwarded-For` with the CloudFront edge's address (measured, Caddy v2.11.4). Setting the key alone therefore keys by EDGE: a stranger on another edge can no longer lock the owner out, one on the owner's edge still can.
- *Keying by the viewer* (option B; every step is the owner's, in this order, against production). Placeholders: `<edge>` is the host that runs Caddy and is the reverse tunnel's far end; `<caddy-dir>` holds its compose file, `Caddyfile` (bind-mounted read-only into the container) and `proxy.env`; `<caddy-container>` and `<caddy-service>` are the container and its compose service; `<tunnel-unit>` is this host's user unit that opens the `-R 127.0.0.1:9899` forward (it also forwarded the Vite dev server's `:5173` until 2026-11-02; that forward is forbidden now, [development.md § The dev server is never public](../conventions/development.md#the-dev-server-is-never-public-505)); `<distribution-id>` and `<distribution-domain>` are the CloudFront distribution's. This deployment's values, and the inventory of the edge's other reverse forwards, are on board #441. Every block below is bash and **fails closed**: it runs in a subshell with `set -eu -o pipefail` and checks its preconditions first. A line starting `stop, nothing published:` is a failed check before any write: the block can be rerun once the cause is fixed. A line starting `FAIL, may be partly applied:` comes after something was already applied (a file written, an update accepted, a service restarted): do not rerun; check the state and recover with the exact line it prints. A command that fails without its own message stops the block the same way; a failure before the block's first write changed nothing. The Caddyfile runs with `admin off`, so step 3 restarts the Caddy service, which drops every open connection through it, other sites' included.
  0. **An owner-only working directory** on the machine with the AWS profile, outside the repository: the distribution's config holds the origin's custom headers (an origin-verification secret among them), so no copy of it is ever readable by others, pasted into the room or committed. Keep it until the deployment is accepted or rolled back, then remove it (`rm -rf "$OP"`).
     ```bash
     umask 077; OP=$(mktemp -d "${TMPDIR:-/tmp}/trusted-proxies.XXXXXX") && export OP && echo "ok: $OP (mode $(stat -c %a "$OP"))"   # → mode 700
     ```
  1. **Close the direct path on `<edge>`** (precondition: a forward listening on `0.0.0.0` lets anything that reaches it set its own `X-Forwarded-For`). First decide the bind every OTHER reverse forward into `<edge>` needs: from the next reconnect, a forward whose `-R` names no address binds loopback only, so one meant to be reached on another interface must name it (`-R <that-interface's-address>:<port>:localhost:<port>`); list them with `ss -ltnpH | grep sshd`. Then, on `<edge>`:
     ```bash
     ( set -eu -o pipefail
       [ "$(sshd -T | grep -i '^gatewayports ')" = "gatewayports yes" ] || { echo "stop, nothing published: GatewayPorts is not 'yes' — re-read before changing"; exit 1; }
       [ "$(grep -c '^GatewayPorts yes$' /etc/ssh/sshd_config)" = 1 ] || { echo "stop, nothing published: not exactly one 'GatewayPorts yes' line in sshd_config"; exit 1; }
       cp -p /etc/ssh/sshd_config /etc/ssh/sshd_config.new
       sed -i 's/^GatewayPorts yes$/GatewayPorts clientspecified/' /etc/ssh/sshd_config.new
       { sshd -t -f /etc/ssh/sshd_config.new && [ "$(sshd -T -f /etc/ssh/sshd_config.new | grep -i '^gatewayports ')" = "gatewayports clientspecified" ]; } \
         || { echo "stop, nothing published: the edited copy does not check out"; rm /etc/ssh/sshd_config.new; exit 1; }
       BAK=/etc/ssh/sshd_config.bak-$(date +%Y%m%d-%H%M%S); cp -p /etc/ssh/sshd_config "$BAK"
       cat /etc/ssh/sshd_config.new > /etc/ssh/sshd_config || { echo "FAIL, may be partly applied: writing sshd_config failed and it may be partly written; do not reload; restore with: cat $BAK > /etc/ssh/sshd_config"; exit 1; }
       cmp -s /etc/ssh/sshd_config.new /etc/ssh/sshd_config && sshd -t || { echo "FAIL, may be partly applied: sshd_config is not the checked copy; do not reload; restore with: cat $BAK > /etc/ssh/sshd_config"; exit 1; }
       rm /etc/ssh/sshd_config.new
       systemctl reload ssh || { echo "FAIL, may be partly applied: reload failed with the new file in place; check: systemctl status ssh; to go back: cat $BAK > /etc/ssh/sshd_config && systemctl reload ssh"; exit 1; }   # or sshd, by distribution; open sessions and forwards stay as they are
       echo "ok: backup $BAK" )
     ```
     Existing forwards keep their old bind until their ssh connection is made again: on this host, `systemctl --user restart <tunnel-unit>` (remote clients drop and reconnect). **Check** on `<edge>`: `ss -ltnH '( sport = :9899 or sport = :5173 )'` lists `127.0.0.1:9899` only, no `0.0.0.0` or `[::]`, and nothing on `:5173`. Also confirm the second precondition: this host's agents reach the gateway over the local socket (#440), and nothing else here you do not trust talks to TCP `127.0.0.1:9899`.
  2. **Switch the origin request policy** of the tmux-mobile behavior(s) from Managed-AllViewer (`216adef6-5c7f-47e4-b989-5492eafa07d3`) to Managed-AllViewerAndCloudFrontHeaders-2022-06 (`33f36d7e-f396-46d9-90e0-52428a34d9dc`, [AWS managed policies](https://docs.aws.amazon.com/AmazonCloudFront/latest/DeveloperGuide/using-managed-origin-request-policies.html)), which adds `CloudFront-Viewer-Address` (the viewer's `ip:port`); when a policy adds that header, CloudFront overwrites a viewer-sent value of the same name ([Restrictions on Lambda@Edge, "CloudFront headers"](https://docs.aws.amazon.com/AmazonCloudFront/latest/DeveloperGuide/lambda-at-edge-function-restrictions.html)). Only the behaviors you name change, and only if each is on the old policy; the change is recorded in `$OP/changes.json`, which is all the rollback undoes. First list the behaviors and their policies, and choose (`default` is the default cache behavior, anything else a path pattern). This listing block is also the way to look at the distribution later: it keeps the config in `$OP` and prints only each behavior's policy, never the whole config (whose origin headers hold a secret):
     ```bash
     ( set -eu -o pipefail; umask 077; cd "${OP:?run step 0 first}"
       aws cloudfront get-distribution-config --id <distribution-id> > dist-list.json
       jq -r '.DistributionConfig | (.DefaultCacheBehavior | "default \(.OriginRequestPolicyId)"), (.CacheBehaviors.Items[]? | "\(.PathPattern) \(.OriginRequestPolicyId)")' dist-list.json )
     ```
     Then, with `TARGETS` set to the chosen behaviors:
     ```bash
     export TARGETS='default'   # space-separated: default and/or path patterns
     ( set -eu -o pipefail; umask 077; cd "${OP:?run step 0 first}"
       ID=<distribution-id> OLD=216adef6-5c7f-47e4-b989-5492eafa07d3 NEW=33f36d7e-f396-46d9-90e0-52428a34d9dc
       [ "$(aws cloudfront get-origin-request-policy --id "$NEW" --query OriginRequestPolicy.OriginRequestPolicyConfig.Name --output text)" = "Managed-AllViewerAndCloudFrontHeaders-2022-06" ] \
         || { echo "stop, nothing published: $NEW is not Managed-AllViewerAndCloudFrontHeaders-2022-06"; exit 1; }
       cat > flip.jq <<'JQ'
     def flip($t; $from; $to):
       if $t == "default" then
         if .DefaultCacheBehavior.OriginRequestPolicyId == $from then .DefaultCacheBehavior.OriginRequestPolicyId = $to
         else error("default: policy is \(.DefaultCacheBehavior.OriginRequestPolicyId), not \($from)") end
       else
         ([.CacheBehaviors.Items[]? | select(.PathPattern == $t)] | length) as $n
         | if $n != 1 then error("\($t): \($n) behaviors with that path pattern") else
             .CacheBehaviors.Items |= map(if .PathPattern != $t then .
               elif .OriginRequestPolicyId == $from then .OriginRequestPolicyId = $to
               else error("\($t): policy is \(.OriginRequestPolicyId), not \($from)") end)
           end
       end;
     .DistributionConfig | ($targets | split(" ") | map(select(. != ""))) as $ts
     | if ($ts | length) == 0 then error("no behavior named") else reduce $ts[] as $t (.; flip($t; $from; $to)) end
     JQ
       aws cloudfront get-distribution-config --id "$ID" > dist-before.json
       [ -n "${TARGETS//[[:space:]]/}" ] || { echo "stop, nothing published: TARGETS names no behavior"; exit 1; }
       jq --arg targets "$TARGETS" --arg from "$OLD" --arg to "$NEW" -f flip.jq dist-before.json > dist-after.json \
         || { echo "stop, nothing published: a named behavior is missing or not on $OLD (jq says which, above)"; exit 1; }
       cmp -s <(jq -S 'del(.. | .OriginRequestPolicyId?)' <(jq .DistributionConfig dist-before.json)) <(jq -S 'del(.. | .OriginRequestPolicyId?)' dist-after.json) \
         || { echo "stop, nothing published: more than OriginRequestPolicyId would change"; exit 1; }
       jq -n --arg id "$ID" --arg targets "$TARGETS" --arg old "$OLD" --arg new "$NEW" '{id: $id, targets: $targets, old: $old, new: $new}' > changes.json
       aws cloudfront update-distribution --id "$ID" --if-match "$(jq -r .ETag dist-before.json)" --distribution-config file://dist-after.json > /dev/null \
         || { echo "FAIL, may be partly applied: update-distribution failed; check with the listing block above (never a bare get-distribution-config); if a recorded behavior did change, run the rollback block (2)"; exit 1; }
       echo "ok: updated $TARGETS; waiting for Deployed"
       aws cloudfront wait distribution-deployed --id "$ID" && [ "$(aws cloudfront get-distribution --id "$ID" --query Distribution.Status --output text)" = Deployed ] \
         || { echo "FAIL, may be partly applied: the update was accepted but is not Deployed yet; do not rerun; check: aws cloudfront get-distribution --id $ID --query Distribution.Status"; exit 1; }
       echo "ok: Deployed" )
     ```
     **Do not go on until it says `ok: Deployed`**: an accepted update is not yet on every edge, and an edge on the old policy forwards a viewer-sent value.
  3. **Copy the header into `X-Forwarded-For` in Caddy**, on EVERY gateway `reverse_proxy` block, which is each block carrying `header_up Host localhost:9899`. Count them first; do not assume three. On the deployment in board #441 there were five: the exact `/{$BACKEND_PATH}` and the `/{$BACKEND_PATH}/*` prefix to `:9899`, the default `handle` to `:5173` (closed to `respond 404` on 2026-11-02, #505), and two blocks for another machine's gateway on `:19899` that also send `Host localhost:9899`. The line changes nothing for a gateway until that gateway sets its own `trusted_proxies`. A block for another service (no such Host line) gets nothing. Two parts on `<edge>`, in `<caddy-dir>`. First a READ-ONLY inventory: it lists each matching `Host` line with the upstream of the `reverse_proxy` block it sits in (never the route's path), so a person checks that every one is a gateway upstream and that no other service is included:
     ```bash
     awk '/reverse_proxy/ { up = $2 } /^[[:blank:]]*header_up Host localhost:9899$/ { print "line " NR ": upstream " up }' Caddyfile
     ```
     Then set `GATEWAY_BLOCKS` to the number of lines you CONFIRMED (`export GATEWAY_BLOCKS=<n>`). The publish block refuses unless its own count equals it. The edit is made on a copy, which is published only if it adds exactly one line per confirmed block and nothing else, and Caddy validates it with the running image:
     ```bash
     ( set -eu -o pipefail; cd <caddy-dir>
       LINE='header_up X-Forwarded-For {http.request.header.CloudFront-Viewer-Address}'
       [ "$(grep -cF "$LINE" Caddyfile || true)" = 0 ] || { echo "stop, nothing published: the line is already there"; exit 1; }
       : "${GATEWAY_BLOCKS:?run the inventory above and set GATEWAY_BLOCKS to the confirmed count}"
       N=$(grep -cE '^[[:blank:]]*header_up Host localhost:9899$' Caddyfile || true)
       [ "${N:-0}" -ge 1 ] && [ "$N" = "$GATEWAY_BLOCKS" ] || { echo "stop, nothing published: the Host lines found are not the confirmed GATEWAY_BLOCKS"; exit 1; }
       cp -p Caddyfile Caddyfile.new
       sed -i 's/^\([[:blank:]]*\)header_up Host localhost:9899$/&\n\1header_up X-Forwarded-For {http.request.header.CloudFront-Viewer-Address}/' Caddyfile.new
       [ "$(grep -cF "$LINE" Caddyfile.new || true)" = "$N" ] || { echo "stop, nothing published: not one added line per gateway block"; rm Caddyfile.new; exit 1; }
       diff Caddyfile Caddyfile.new > Caddyfile.diff || true
       [ "$(grep -c '^[<>]' Caddyfile.diff || true)" = "$N" ] && [ "$(grep '^>' Caddyfile.diff | grep -vcF "$LINE" || true)" = 0 ] \
         || { echo "stop, nothing published: the diff is not exactly the added lines"; rm Caddyfile.new Caddyfile.diff; exit 1; }
       docker run --rm --env-file proxy.env -v "$PWD/Caddyfile.new:/etc/caddy/Caddyfile:ro" \
         "$(docker inspect -f '{{.Config.Image}}' <caddy-container>)" caddy validate --config /etc/caddy/Caddyfile --adapter caddyfile > /dev/null 2>&1 \
         || { echo "stop, nothing published: caddy validate failed"; rm Caddyfile.new Caddyfile.diff; exit 1; }
       BAK="Caddyfile.bak-$(date +%Y%m%d-%H%M%S)"; cp -p Caddyfile "$BAK"
       cat Caddyfile.new > Caddyfile || { echo "FAIL, may be partly applied: writing Caddyfile failed and it may be partly written; do not restart; restore with: cat $BAK > Caddyfile"; exit 1; }   # in place: the bind mount follows this file's inode
       cmp -s Caddyfile.new Caddyfile || { echo "FAIL, may be partly applied: Caddyfile is not the validated copy; do not restart; restore with: cat $BAK > Caddyfile"; exit 1; }
       rm Caddyfile.new Caddyfile.diff
       docker compose restart <caddy-service> || { echo "FAIL, may be partly applied: the new Caddyfile is in place but the restart failed; check: docker compose ps; to go back: cat $BAK > Caddyfile && docker compose restart <caddy-service>"; exit 1; }
       echo "ok: published; backup $BAK" )
     ```
     **Check** on `<edge>`, in `<caddy-dir>`: the root and the dev server's endpoints are refused and this host's gateway UI route answers (the catch-all is `respond 404` since #505; a `200` at the root means the dev server or something else is on the public root, so do not take it as success). The block reads `BACKEND_PATH` from `proxy.env` and prints no URL or path, only fixed labels. Then the app reconnects. The gateway still ignores the header (step 4 has not happened).

     ```bash
     ( set -eu -o pipefail
       BP=$(sed -n 's/^BACKEND_PATH=//p' proxy.env | tr -d '"'"'"'\r' | head -n1)
       [ -n "$BP" ] || { echo "stop: no BACKEND_PATH in proxy.env"; exit 1; }
       code() { curl -sS -o /dev/null -w '%{http_code}' "https://<distribution-domain>$1" 2>/dev/null || echo 000; }
       for p in / /@vite/client /@fs/ /__open-in-editor; do
         [ "$(code "$p")" = 404 ] || { echo "FAIL: a dev or root path ($p) is not 404"; exit 1; }
       done
       [ "$(code "/$BP/")" = 200 ] || { echo "FAIL: the gateway UI route is not 200"; exit 1; }
       echo "ok: root and dev paths 404, the gateway UI route 200" )
     ```
  4. **Trust the tunnel.** On this host, add `trusted_proxies = ["127.0.0.1"]` at the top level of `~/.config/tmux-mobile/config.toml` (not inside a `[table]`), then `tmm gateway restart` (every client drops and reconnects). **Check**: `tmm gateway status` says `keyed by X-Forwarded-For behind 127.0.0.1…`. Anything else (`keyed by the TCP peer (trusted_proxies ignored: …)`) is the reason, by position; undo before going on.
  5. **The go-live check is an owner-authorized window, not a formality.** On this host (it reads the gateway's journal), with `BACKEND_PATH` set to the value in `<caddy-dir>/proxy.env` (never pasted into the room). One plain login per route with forged `CloudFront-Viewer-Address` and `X-Forwarded-For` and a wrong token: the exact `/$BACKEND_PATH` and the prefix `/$BACKEND_PATH/ws`. Each probe passes only on the server's `invalid token` answer within 10 s, and then only if the journal has exactly ONE new `Auth failed` line since the probe began, naming this host's address as CloudFront sees it, via `127.0.0.1`. That address is read first from a NON-AWS IPv4 echo: a host can leave for AWS endpoints by another path than the one CloudFront sees (board #441, 2026-11-02: `checkip.amazonaws.com` named the other path and turned a working cutover into a failed check). The echo is the exit this host was OBSERVED to use toward CloudFront on that night, not a rule: another host or route may leave differently. If the address does not match, the check stops; it is never passed by trying another echo or by reading the expected value from the log. The block prints no address in any form; a failure names only its case. Run it with bash. Anything else is a failed check:
     ```bash
     ( set -eu -o pipefail; umask 077; cd "${OP:?run step 0 first}"
       : "${BACKEND_PATH:?set BACKEND_PATH from <caddy-dir>/proxy.env}"
       ME=$(curl -sS -4 --max-time 10 https://api.ipify.org); [ -n "$ME" ]
       case "$ME" in 127.*|192.0.2.*) echo "stop, nothing probed: the echoed address is loopback or forged"; exit 1;; esac
       echo "$ME" | grep -Eq '^((25[0-5]|2[0-4][0-9]|1?[0-9]?[0-9])\.){3}(25[0-5]|2[0-4][0-9]|1?[0-9]?[0-9])$' || { echo "stop, nothing probed: the echoed address is not IPv4"; exit 1; }
       cat > probe.mjs <<'JS'
     const [url, label] = process.argv.slice(2);
     const fail = (why) => { console.error(`FAIL ${label}: ${why}`); process.exit(1); };
     const timer = setTimeout(() => fail('no answer within 10 s'), 10_000);
     const ws = new WebSocket(url, { headers: { 'CloudFront-Viewer-Address': '192.0.2.1:1', 'X-Forwarded-For': '192.0.2.2' } });
     let asked = false;
     ws.onmessage = (m) => {
       let r; try { r = JSON.parse(String(m.data)); } catch { fail('an answer that is not JSON'); }
       if (!asked && typeof r?.server_nonce === 'string') { asked = true; ws.send(JSON.stringify({ method: 'auth', params: { token: 'wrong' } })); return; }
       if (asked && r?.error?.code === -32000 && r.error.message === 'invalid token') { clearTimeout(timer); console.log(`ok ${label}: invalid token`); process.exit(0); }
       fail('an unexpected answer');
     };
     ws.onerror = () => fail('connection error');
     ws.onclose = (e) => fail(`closed before the answer (code ${e.code})`);
     JS
       for route in "$BACKEND_PATH" "$BACKEND_PATH/ws"; do
         label="/<BACKEND_PATH>${route#"$BACKEND_PATH"}"
         MARK=$(date +%s); sleep 1
         NODE_OPTIONS=--dns-result-order=ipv4first node probe.mjs "wss://<distribution-domain>/$route" "$label"
         sleep 2
         NEW=$(journalctl --user -u tmux-mobile-gateway.service --since "@$MARK" --no-pager -o cat | grep 'Auth failed from' || true)
         N=$(printf '%s' "$NEW" | grep -c . || true)
         [ "$N" = 1 ] || { echo "FAIL $label: $N new Auth failed lines, not exactly one"; exit 1; }
         case "$NEW" in
           *"192.0.2."*) echo "FAIL $label: case forged (a forged header was believed)"; exit 1;;
           *"Auth failed from 127."*) echo "FAIL $label: case loopback (keyed by the tunnel)"; exit 1;;
           *"Auth failed from $ME (via 127.0.0.1:"*) echo "ok $label: keyed by the viewer";;
           *) echo "FAIL $label: case other (the address differs from the echo, or not via 127.0.0.1)"; exit 1;;
         esac
       done
       echo "ok: every route keys by the viewer" )
     ```
     On any `FAIL`, undo step 4 at once (then step 3) and treat the deployment as not done. The three wrong tokens count three of your address's five attempts; a correct login clears them, or they expire in 60 s.
- *Rolling back* — the reverse order, and the trust ALWAYS first, so there is never a window where the old policy forwards a viewer's own header while the gateway believes it (the gateway cannot detect a policy change). (4) remove `trusted_proxies`, `tmm gateway restart`, and confirm `tmm gateway status` says `keyed by the TCP peer`. (3) on `<edge>`, in `<caddy-dir>`: `cat Caddyfile.bak-<stamp> > Caddyfile && docker compose restart <caddy-service>`, with the backup step 3 printed. (2) only the behaviors `changes.json` recorded, and only while each is still on the new policy; one that has changed since stops the block for a human decision:
     ```bash
     ( set -eu -o pipefail; umask 077; cd "${OP:?run step 0 first}"
       ID=$(jq -r .id changes.json) TARGETS=$(jq -r .targets changes.json) OLD=$(jq -r .old changes.json) NEW=$(jq -r .new changes.json)
       aws cloudfront get-distribution-config --id "$ID" > dist-now.json
       jq --arg targets "$TARGETS" --arg from "$NEW" --arg to "$OLD" -f flip.jq dist-now.json > dist-revert.json \
         || { echo "stop, nothing published: a recorded behavior has changed since (jq says which, above); decide by hand"; exit 1; }
       cmp -s <(jq -S 'del(.. | .OriginRequestPolicyId?)' <(jq .DistributionConfig dist-now.json)) <(jq -S 'del(.. | .OriginRequestPolicyId?)' dist-revert.json) \
         || { echo "stop, nothing published: more than OriginRequestPolicyId would change"; exit 1; }
       aws cloudfront update-distribution --id "$ID" --if-match "$(jq -r .ETag dist-now.json)" --distribution-config file://dist-revert.json > /dev/null \
         || { echo "FAIL, may be partly applied: update-distribution failed; check with the listing block of step 2 (never a bare get-distribution-config)"; exit 1; }
       aws cloudfront wait distribution-deployed --id "$ID" || { echo "FAIL, may be partly applied: the revert was accepted but is not Deployed yet; do not rerun; check: aws cloudfront get-distribution --id $ID --query Distribution.Status"; exit 1; }
       echo "ok: $TARGETS back on $OLD" )
     ```
     (1) only if the wildcard binds are wanted back: restore the `sshd_config.bak-<stamp>` step 1 made, `sshd -t`, `systemctl reload ssh`, and reconnect the forwards. Then `rm -rf "$OP"`.
- *A known limit, IPv6:* a viewer's key is its full IPv6 address (/128), so one viewer can change addresses inside its own /64 and get a fresh counter each time (validator, #441). Against a 122-bit token this does not make guessing feasible; it means the lockout does not slow an IPv6 guesser. Keying IPv6 by /64 would close it and is not built.

Default disconnect_grace_secs: 600 (10 min). Delay before a disconnected client's tmux window is auto-resized back; set to 0 for legacy immediate restore. See `docs/design-docs/features/disconnect-grace.md`.

## Per-device client settings

Kept in the client's `localStorage`, not in `config.toml`; each device has its own.

| key | values | default | what |
|---|---|---|---|
| `tmux_transfer_limit` | 1 to 8 | 3 | Max concurrent transfers (board #134): downloads and uploads in flight at once on this device, every server together; Settings › Connection |

## Where the configuration lives (board #472)

The directory is `<base>/teammux`, where `<base>` is `$XDG_CONFIG_HOME` when it is absolute, else `~/.config`, taken exactly as the environment gives it (the gateway service records it). It is chosen ONCE per process, before anything is read, created or written, by looking at the two names under `<base>`:

| `teammux` | `tmux-mobile` | result |
|---|---|---|
| absent | absent | `teammux`, created on first use (a fresh install) |
| absent | a directory | `tmux-mobile`, for good: an install made before the rename keeps its directory, and nothing is renamed, linked or copied |
| a directory | absent | `teammux` |
| a directory | a directory reaching the SAME place | `teammux` (the other name is another way in; the base is still `<base>`, wherever the links lead) |
| a directory | a directory reaching a DIFFERENT place | refused before any write, whichever side is empty |
| anything that cannot be examined, a link that dangles or loops, a link owned by another user, a name that is not a directory | | refused; "absent" means not found and nothing else |

A refusal names both paths and says nothing was changed; the commands that read no configuration (`--help`, `claude-statusline`, a local `task`) still answer. `tmm gateway status` prints the directory in use and says when it is the old name. Limits: two processes starting at once on an empty base can each create a different name (an older build knows nothing of this rule), and the next start then refuses; a fresh `teammux` install followed by an older binary on the same base is an unsupported downgrade. Design and review: board #472.

## The machine id (`machine_id`, board #99)

`<dir>/machine_id` holds the machine's id, a uuid the gateway reports at login (`machine_id`) and clients pair by. It is created once, by whichever process needs it first, and never changed. An id is published only COMPLETE, and a reader never adopts an incomplete one (orchestrator, #99 note 5). The new id is written whole to a private file in the same directory and published under the name by the first door the filesystem has that fails when `machine_id` already exists: a hard link; else a no-replace rename (`renameat2` `RENAME_NOREPLACE`, Linux); else an exclusive create (`create_new`) plus write. The process that loses re-reads the winner's id. Only the last door shows an empty file for a moment, so a reader that finds an empty or non-uuid file re-reads it until it is a uuid, up to 1 s. Still not a uuid then, it is CORRUPTION, not an identity: the process stops (exit 78) with an error that names the file and says to delete it if nothing else is writing it; nothing runs on an id the file disagrees with, and the file is left as it is (round 2, orchestrator note 10: validator-2 measured a write split past the deadline whose losers took its first 8 bytes as their id). Creating one fails the same way (round 3, orchestrator note 15): when the directory or the private file cannot be written, or no door publishes the id (the exclusive create's write failing part-way removes its partial file), the error names the file and what each door said, and the start stops; a fresh id held only in memory is never used (validator-2 measured a gateway that authenticated as `c971e824-…` while its file held `c971e824` after an ENOSPC). Round 1 (validator-2, note 4): the first fix's fallback was a bare exclusive create, and a losing creator that read the still-empty file used its own id. Incident, 2026-11-09: the e2e smoke's gw-a reported machine `d3e6e2fa…` at login while its file held `a8509150…`, because the gateway and the entrypoint's `tmm` both found no file at first start and each wrote its own id (check, then write); the gateway kept an id the file no longer held until it restarted. Pinned by `config::tests::concurrent_creators_agree_on_the_id_the_file_holds` (8 creators × 40 rounds on an empty directory), `config::tests::the_exclusive_create_door_never_hands_out_an_incomplete_id` (the link door off, then the rename door too, the create's write delayed 120 ms: 8 creators × 20 rounds agree; an empty file written 200 ms late is waited for) and `a_partial_or_non_uuid_machine_id_is_an_error_never_an_adopted_id` (a write split 8 bytes / the rest 1.5 s later: no reader takes the part, a reader past the deadline errs; junk is an error naming the file and is left untouched) and `a_failed_publication_is_an_error_and_no_id_is_adopted` (every door off and the last write failing with ENOSPC after 8 bytes, or a read-only directory: an error, no id, nothing partial left; the next start creates one), and the smoke compares every gateway's login id with its file.
