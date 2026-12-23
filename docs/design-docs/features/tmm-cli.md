# tmm CLI — the agent's hands

## What this is

`tmm` (binary at `src-tauri/src/bin/tmm.rs`) is the CLI front for the project
hub: one chat room per project and hook-derived agent states. It is the
**only active interface an agent has** to the rest of the
system — the CLI-only substrate decision from
`docs/exec-plans/agents-v2.md` §4.1: what an agent *says* goes through `tmm`,
what we *observe* arrives through hooks into `projects::telemetry`, and the
two channels are joined at read time.

There is deliberately no MCP tool surface for this. MCP requires per-backend
config materialization and three different schema dialects; `tmm` requires
one line in a system prompt. (The agora MCP daemon that once backed the Team
feature was deleted with it, board #100.)

Two subtrees break the client-of-the-hub shape on purpose: `tmm task` and
`tmm mcp` are purely local and never open a socket — see their sections below.

Every command answers tenet 6's question — "what can an agent not do without
it": send/log are the room, board is the shared task state, spawn/registry/
teams are delegation, project is workspace lifecycle, prompt/skills/mcp are
the identity assets, task is background work, agent is teammate control. A
command that no agent needs is not added; `--help` is the complete list and
this reference stays one screen.

## Commands

```
# the room (context from $TMM_PROJECT / $TMM_AGENT, exported by the launcher)
tmm send "@name <text>"              send to one or more recipients (@all, @human)
                                     a name nobody is running is noted on stderr (#347);
                                     sends faster than the typing arrive as one prompt
                                     per batch the delivery releases (#278)
tmm send "@name /command [args]"     typed VERBATIM into its CLI, like the composer (#274);
                                     @name must be a managed agent (else exit 4, nothing
                                     recorded); "@human /x" is a chat message to the person
tmm send "@name /command" --when-idle   typed at the agent's next idle edge, after its
                                     current turn, before any line sent later (#45); prints
                                     the waiting id · tmm send --cancel <id> cancels it;
                                     your own name: only a context command (#67)
tmm send "@name <text>" --in 10m | --at 14:30   a WAKE: delivered then as "[wake] <text>"
                                     (yourself included); prints the time and wake id (#275)
tmm send "@name <text>" --every 30m [--in 10m | --at 14:30]   a REPEATING wake until cancelled (#297)
tmm wake list [--all] · tmm wake cancel <id>   pending wakes; the setter or the human cancels
tmm ask "q" [--option KEY=label]… [--recommend KEY] [--issue N]   one question to the person (#106);
                                     prints its id; open until closed; never repeated
tmm ask list [--all] · tmm ask close <id> "why" [--re <seq>]   open asks (--all: closed, with answers);
                                     withdraw yours, citing a room message; never marks it answered
tmm dashboard publish <dir> · tmm dashboard unpublish   the project page (#111): <dir>/index.html
                                     and its files, static, the Dashboard's last section; the
                                     server reads <dir>; a project file is ../../../<path>
tmm dashboard publish --check <dir>  the author's check (#213): every picture a reader would not
                                     get, a color-scheme or root colour that fights the theme, each
                                     with its fix; exits 1 on any; publishes nothing (a publish
                                     prints the same findings and goes through); pictures only
                                     in a linked stylesheet and video/audio sources are not checked
tmm task start <name> --wake [@who] -- <cmd>   wake @who (default: you) when it ends by itself
tmm send "<text>" --status           ambient progress; room-only, interrupts nobody
tmm scratch [--kill]                 the desktop's scratch terminal session (#324): ensure it
                                     (in $HOME, no project) and print its pane target, or kill it
                                     — only ever OUR session; a name held by anything else refuses
tmm setup                            choose port, listen address, tmux socket, token and TLS (config.toml)
tmm setup --host <addr> [--replace]  the listen address with no question (board #216)
tmm setup --pair - [--replace]       make THIS machine's tmm a paired device of the gateway that printed the link
                                     (`tmm gateway pair` on its host), the link read from stdin (no echo on a terminal);
                                     afterwards `tmm --server <its address>` logs in with this machine's device key and
                                     never offers the token (board #250)
tmm setup --pair <link> [--replace]  the same with the link as an argument: only on a machine no one else uses
tmm gateway                          ensure this machine's gateway service is installed and running
tmm gateway start                    the gateway in the foreground (what the service and `server` run)
tmm gateway install [--replace]      the per-user service for THIS tmm + config root; idempotent
tmm gateway status [--show-token] · restart · uninstall · logs [-f] · rotate-key · rotate-token [--address <url>]
                                     status names the RUNNING gateway's build (`build  v1.0.0 · 46392f16 · 2026-10-14 07:40 UTC`),
                                     read from its login answer; with this tmm's own after it when they differ (a gateway not
                                     restarted after an update), and `unknown` for a gateway older than #368
                                     status prints a `keys` line only when the RUNNING gateway does not run on
                                     config.toml's keys (its own answer: this start only / changed), or, with none
                                     of ours answering, when the file cannot hold them (board #234); rotate-key
                                     replaces the gateway's static key S
                                     (config.md § The gateway's keys); status says `token  short …` when the
                                     token is neither the generated uuid form nor at least 32 characters (board #243)
tmm gateway pair [--name <n>] [--admin] [--address <url>]
                                     a pairing link and QR for one device: it works once, for 10 minutes;
                                     printed only to a terminal, never as JSON (board #237)
tmm gateway devices [--output json] · devices revoke <id> [--with-admitted] | --all [--yes]
                                     · devices admin <id> on|off · devices dismiss
                                     the devices with their state and lineage (every token-enrolled row
                                     marked) and the undismissed notices; revoke ends a device's live
                                     connections; --all also replaces K and offers the restart (board #237)
tmm ui [--open]                      the web UI this machine's gateway serves: its URL, or why none
tmm send … --image <path|url>        attach an image by REFERENCE (repeatable)
tmm log [--since <ts>] [--limit N] [-f]      read chat; --since exclusive (ms), -f follows
tmm log --grep <text> [--grep …] [--all] [--from <name>] [--global]  search FULL history (any-match, or every term with --all; body+sender; --from keeps one sender, and a --from with no name is a usage error, never a search for everyone; each of --all/--from/--global without --grep is refused, not ignored)
tmm log --files [--grep <word>…] [--from <name>] [--global] [--limit N] [--before N]  the FILES the room's messages mention, newest first, with their count in the messages read (words narrow the PATHS and are optional; follows the server's page cursor up to --limit files or 20 pages, and a run that stopped early prints the --before N to continue with (--output json: next); refuses a gateway whose login lacks the `hub_files` cap before sending anything (an older one refuses the empty search outright), and one that answers without a file page; a named subset of what the feed links)

# the task board
tmm board [list] | show <id>         the kanban; one issue + its note thread
tmm board add "title" [--body <t>] [--image <path|url>] [--assignee <n>] [--blocked-by <id>[,<id>]]
tmm board block|unblock <id> <id>[,<id>]   add / remove blocking edges (#43)
tmm board frontier                   open issues whose blockers are all done, with status (#43)
tmm board take <id>                  claim: assignee = you, status = doing
tmm board assign <id> <name|->        hand it to someone else; `-` clears it (#367)
tmm board move <id> <todo|doing|review|done>
tmm board note <id> <text> [--image <path|url>]  progress/decisions ON the issue (an image alone is a note)
                    [--agreement]   …declared the issue's CURRENT agreement (#44): it supersedes the last one
                    [--notify @name[,@name|@all|@human]]   …and announce it in the room in the SAME
                                     call (board #507): one plain mention line pointing at the note

# integration (board #445; local git plus the board note, see § tmm merge)
tmm merge <issue> <branch> --expect <tip> [--message-file <f>] [--dry-run]
                                     squash-merge a reviewed branch onto the branch checked out HERE;
                                     the note is built from this process's own reads

# review comments on a project file (board #434; the Files preview's store)
tmm review list <path> [--all]       open comments with where each is now (located|missing|ambiguous)
tmm review add <path> --lines A[-B] [--cols C-D] --note <text>   the gateway measures the lines
tmm review resolve|reopen|delete <path> <id>
tmm review feedback <path>           the [Document feedback on …] block, every @ as ＠

# teammates and projects
tmm agent list                       windows + agent detection + derived state
tmm agent backends [--test kiro]     backend readiness on this server: installed / set up / answers (#492)
tmm agent backends --models          each CLI's declared model ids, their kind and the baseline default (#511)
tmm agent backends --files <backend> the files it reads (path, present, may hold a secret; never opened) and its variable names, set or not (#202)
tmm agent backends settings <backend>  dsh or kiro: each key set in the app (name, set or not, what it is for), the revision, running agents on an older one (#207)
tmm agent backends set|unset <backend> <NAME>  set (value from stdin; from a terminal only once echo is confirmed off; never an argument) or remove that key; only over the local socket, settled before stdin is read (#207)
tmm agent interrupt|stop|restart|remove <name>   (a restart ends a restore hold, #220)
tmm agent release <name>|--team <team>  end a restore hold: the person's word that the restored conversation
                                     is right; its held lines are typed in order; a refusal names why (#220)
tmm agent restart --team <team> [--only a,b]   align a team with its definition (#286): its members and their
                                     forks, not one the person stopped (#311); --only restarts those alone, so a re-defined member (a new backend, #46) takes effect and
                                     nobody else is restarted; a name the team lacks fails (exit 1), no --only name is usage
tmm agent remove --team <team>       remove every member of a team in this project, running or stopped, a runtime
                                     joiner too (#95): one hub_team_remove; prints who went and, on stderr, each
                                     member that refused (exit 1); the team's DEFINITION stays (tmm spawn --team)
tmm agent mode <name> queue|steer    kiro only: its Ctrl+S, this session (#271)
tmm agent engine <name> v2|v3 --yes  kiro only: move one agent to another engine; without --yes it says the conversation starts fresh and changes nothing (#226)
tmm agent fork <name> [--as <new>]   a NEW agent from a running one's definition (#383)
tmm agent rename <name> <label>      show and address it as <label> in this project; the window, home and
                                     TMM_AGENT keep the physical name, old labels still reach it (#20);
                                     `<name> --reset` shows the physical name again; its prompt follows at its next start
tmm agent team <name> <team|->       move a running agent into a team of this project, or out (-), at runtime
                                     (#384; needs the server's agent_team cap; a definition member is refused;
                                     its prompt follows at its next start; a teammate the notice did not reach
                                     is noted on stderr, exit 0, #388)
tmm spawn <agent> [--brief <text>]   spawn a registry agent into this project (standalone)
tmm spawn <agent> --join <team>      …into a team of this project, at runtime (#382; needs the server's spawn_join cap;
                                     the team must have a member home here, live or stopped)
tmm spawn --team <team> [--brief <text>]     start a configured team (all members)
tmm project list                     ● live / ○ down, session + path
tmm project create <path> [--name n] [--session s] [--with-agent <backend>]
tmm project up|down|archive|unarchive|delete|rename <session>
tmm project restore [--run|--abandon|--dismiss]   the restore: show (reads only; says a same-boot loss, #211) |
                                     run now (accepted, then background) | abandon

# identity assets (central registry)
tmm registry list|save|delete        agent definitions (--backend --system --model
                                     --effort --input-mode --omp-tools --skills --mcp)
tmm teams list|save|set|delete       named agent teams (members + roles + rev);
                                     set = ONE field on the rev it read (#155);
                                     save --file <team.json> reads a team file (#232)
tmm prompt show|path|set|clear       the app-wide instructions (<config>/AGENTS.md)
tmm skills list|save|delete|refresh|import   app-owned skill store
tmm skills load <name>               SKILL.md + the absolute paths of its other files
tmm mcp list|save|delete             central MCP server defs (RPC half)

# background tasks — LOCAL tmux only, no server, never exits 2
tmm task start <name> [--session <s>] [--replace] -- <cmd...>
tmm task list | status <name> | logs <name> [--limit N] [--grep <t>] | stop [--keep] | rm

# local MCP runtime (the mcp-cli skill; progressive tiers)
tmm mcp servers | tools [<server>] | schema <server> <tool> | call … | add …

# local helper
tmm claude-statusline                render Claude Code statusLine JSON from stdin
```

Global flags: `--project <session>`, `--agent <name>`, `--server <ws://…>`,
`--output json` (every read). Token from `config.toml`, overridable with
`$TMM_TOKEN`; server from `$TMM_SERVER`, default `ws://127.0.0.1:<port>`.

### The lockout line (board #441)
`tmm gateway status` prints `lockout   keyed by the TCP peer`, `keyed by X-Forwarded-For behind <trusted_proxies>`, or `keyed by the TCP peer (trusted_proxies ignored: <reason>)`. It is the RUNNING gateway's own answer (the `lockout` member of its login answer, read on the probe's authenticated session), never inferred from config.toml: a file edited since the start is named as `— config.toml says …; tmm gateway restart applies it`, and a gateway older than #441 shows `unknown`. See websocket-server.md § The lockout key behind a trusted proxy.

### The listen line (board #222)
`tmm gateway status`'s `listen` line is the RUNNING gateway's own answer for the address its TCP listener bound (the socket's `local_addr`, not the host string), the `listen` member `{host, port, tls}` of an AUTHENTICATED login answer only, beside `lockout` (nothing a client reads before it logs in carries it: `the_bound_address_is_told_only_after_a_login_succeeds`). The line is `gateway::probe::listen_line`, its first word always the address in effect where known, IPv6 written `[::1]:9899`: the same address as config.toml (compared parsed) → `127.0.0.1:9899` as before; another → `0.0.0.0:9899 — the address this gateway bound; config.toml says 127.0.0.1:9899 (the file may have changed after it started, or HOST, PORT or TLS may have been set when it started); a start that reads only the file binds the file's address: the service by tmm gateway restart, a gateway started by hand by stopping it and starting it without those variables`: both possible causes, neither asserted (ruling 222-1 (2)), and the remedy only where it is true (222-2 (2): `tmm gateway restart` restarts the SERVICE, which reads the file alone; measured by validator, a foreground gateway kept 0.0.0.0 after it); a file host that is a NAME → `[::1]:9899 — the address this gateway bound; config.toml says localhost:9899`, both sides and no cause (222-2 (4), validator note 7: `localhost` bound `[::1]` with no override and no edit); no gateway of ours answering, or one older than #222 → `127.0.0.1:9899 (configured; no running gateway of ours said where it listens)`. Measured on #216 (validator note 19): a foreground `tmm gateway start` with `HOST=0.0.0.0` inherited bound every interface while the old line printed the file's 127.0.0.1 (`the_status_names_the_address_the_running_gateway_bound`, a private gateway in the isolated runner). Limit: the probe dials the CONFIG's address and port, so a gateway that bound another port, or only another specific address, does not answer it and the line reads `configured` beside `gateway   not running`. INSTALL.md step 4 checks this line instead of a kernel listing, against the address THAT run set (recorded with its decision), never the file as it is now (222-3 (2)).

### Which transport (board #440)
The gateway also listens on a 0600 Unix socket, `<config>/sock/gateway.sock`, which carries no per-IP auth lockout (websocket-server.md § Two transports). On this host 127.0.0.1 is every agent's tmm, the Vite proxy and the SSH tunnel at once: five bad tokens from a rig that probed the default port locked the whole team out of tmm for 60 s (validator, 2026-10-20 14:52). No hook envelope was lost: the hook helper only writes the inbox and opens no socket (`the_hook_helper_never_opens_a_network_connection`).

| target | `TMM_SOCKET` | transport |
|---|---|---|
| `--server <url>` or a non-empty `TMM_SERVER` | any | TCP to that url, always |
| neither (the default target, this config's port) | non-empty, absolute (an agent's recipe, a task's starter) | that socket |
| neither | unset (a person's own shell) | this config's `<config>/sock/gateway.sock` |
| neither | set but empty (a starter that had none) | TCP to the default |
| neither | relative | a usage error, exit 5: not a socket, and not silently TCP |

So another port, a proxy URL or a remote host is always explicit and always TCP. Before the token is sent, the socket must be a 0600 socket of this uid in a 0700 directory of this uid, and its peer must be this uid (SO_PEERCRED / getpeereid). After the login, the gateway's `endpoint` must be THIS config's (`{port, config}`: its port and canonical config dir). If not, nothing more is sent: a stale `TMM_SOCKET` pointing at another gateway is an error, not a silent switch.

Only a socket that is absent or has no listener (ENOENT, ECONNREFUSED, before any byte) falls back to TCP, inside the same 2 s connect deadline. A failed check, a refused login, a dropped handshake or a lost answer is an error, never retried over TCP: a send or a spawn must not run twice, and a bad token must not reach the TCP lockout by a fallback.

**`tmm gateway pair` and `tmm gateway devices`** (board #237, login S3b) act on THIS machine's gateway through its local socket ONLY (the host's tmm is the admin of decision 8; nothing is sent over TCP), and need the login cap `devices`. `pair` refuses, with nothing minted, when stdout is not a terminal (the link carries a code that admits a device), on a name that is empty, longer than 64 characters or holds a control character, on an address `link::addresses` refuses (the same rule as rotate-token, checked before the mint), when no gateway answers on the socket, and with the gateway's own words when its keys are not config.toml's or its `S` is not the one the devices were paired to, or 32 codes are pending. It prints the pairing link (`link::pairing_link`, the token link's builder with `pair=` and `sk=` in place of `token=`) and, for a single address, its QR, and says until when it works. `devices revoke` refuses no id, an id with `--all`, and `--all` with `--with-admitted`; `--all` asks y/N on a terminal and needs `--yes` without one, then says that K was replaced, that links signed before stay valid until the restart (at most 4 h) and that no device can pair until it, and offers the restart; when K cannot be written it says the devices ARE revoked and their connections ended, that K was NOT replaced and why, and what to do, and exits 1 (a partial result, ruling 237-3 (2)). `devices admin <id> on|off` is the host's alone; `devices dismiss` dismisses the notices up to the newest, never one about the caller. The rows: `tests/gateway_devices_cli.rs` (a real private gateway: pair in a terminal, the code works once, a device logs in over the Noise road, the list and its notice, the refusals, a revoke that ends the live connection, and the gateway's output carrying no code or key).

**`tmm setup --pair - [--replace]`** (board #250, login S3b-2; rulings 250-1 to 250-4) makes THIS machine's tmm a paired device of another machine's gateway. `-` reads the link from stdin, one line; from a terminal only once echo is confirmed off (the guard `tmm agent backends set` reads a secret with), so the link, which admits a device until it is used or 10 minutes pass, is in no process's arguments; tmm starts no process while it pairs. `--pair <link>` takes it as an argument, which puts it in the shell's history and, while the command runs, in the process list: safe only on a machine no one else uses. The link is the one `tmm gateway pair` prints on the gateway's host; its address must pass `link.rs`'s one address check, and `pair=` and `sk=` must decode (24 and 32 bytes); a refusal names the part, never the text. The device's NAME is the one the minter gave (`tmm gateway pair --name`, validated before anything is minted); the link carries none, so this side chooses none. The key file is `<config>/devices/<host>_<port>.key` (`gateway/device_file.rs`): 0600 in a 0700 directory, JSON `{format: 1, address, device, device_private_key, gateway_public_key}`. Its NAME is the address's host and port only, so the same host dialled by another scheme or path finds the file and refuses. The order: ONE per-address lock file (`<name>.lock`, flock, the file S5's rotation locks too) is taken, non-blocking, BEFORE the existing-key check and held to the install; a second attempt for that address refuses ("another tmm setup --pair for <addr> is running") and touches nothing; a pending file found under the lock is a dead attempt's and is removed, never read as a key; the attempt writes its OWN pending file (exclusive, random name), runs IKpsk2 with `sk` pinned and the code's PSK, and renames it into place only after the authenticated answer, before it closes the session. After the rename the key IS installed: a failed sync of its directory says "paired and installed; the key file could not be made durable" and exits 0. It ends in exactly one of four, each with its own words: this tmm holds the key the gateway enrolled; nothing was enrolled from this attempt (a refusal, a failure or the deadline BEFORE the confirmation's write began, because the gateway changes nothing until the initiator's first transport message, #236; said as that, "nothing was enrolled", and no key file); the answer came but the key could not be installed here ("<addr> enrolled this machine as device <id>, but its key could not be installed here (the device key could not be put in place): on its host run tmm gateway devices revoke <id>, then pair again"; the pending file is removed under the lock, so no key that is not installed is kept); or the confirmation's write had begun and no answer came (one flag, set as that write begins, read also when the deadline cancels the attempt), which says so by name ("the pairing's answer did not arrive: <addr> may have enrolled this machine; on its host run tmm gateway devices and revoke the device paired just now if it is listed, then mint another code") and exits non-zero. A used, expired or unknown code and a link that pins another gateway's key get ONE answer, because the gateway gives one (it must not tell a stranger which codes exist): "the gateway refused the pairing, and nothing was enrolled: the code was used, expired or never made there, or <addr> is not the gateway that made the link; mint another with tmm gateway pair on its host". Without `--replace` an existing key refuses; `--replace` keeps the old key until the new one is installed, then says that the old device is still enrolled on the gateway until it is revoked or idles out (30 days), naming it and `tmm gateway devices revoke <id>` on the host.

**Every explicit-TCP login takes its key through ONE function** (`device_file::lookup`, ruling 250-1 (a)): `tmm --server <addr> …` (`try_rpc_tracked`'s TCP arm, which then skips #243's token re-read), and the gateway probe (`tmm gateway status`, `tmm ui`, the start's check), which dials only this config's own address. `tmm gateway status` takes no `--server` (an unknown flag). ONLY AN ABSENT key file is the token road: a present one that cannot be read, does not parse, has another format, names another address (ws against wss included) or is readable by others makes the command refuse by name (exit 3) before anything connects. With a usable key the device road runs, and a refusal says "<addr> refused this device: it was revoked, idled out, or never enrolled there; pair again with tmm setup --pair <link> --replace". tmm dials `ws://` only, as its token road does.

NAMED LIMITS until the switch-over (S4/S6): (1) **no way back to the token** while a key file for that address exists: a person who wants the token road again pairs again with `--replace`, or removes the key file by hand; (2) **another spelling of the same gateway** (its IP where the link had its name, or another port mapping) has no key file and takes the token road; (3) the argument form `--pair <link>` puts the link in the shell's history and the process list; `--pair -` does not. The rows: `gateway/device_file_tests.rs` (the file, the four unusable shapes, the lock, a dead attempt), `gateway/device_road_tests.rs` (a close after the confirmation, a deadline after it and a deadline before it, each with its words; two concurrent attempts), `gateway/link_tests.rs` (the link read back, each bad part refused by name), and `tests/gateway_devices_cli.rs` (another machine's real tmm pairs with a real gateway, runs a command with its token EMPTY, a used code and a wrong-key link each leave no key file and the wrong key spends no code, each unusable shape makes no connection at all to a recording listener, a revoke ends it, and no output or log carries the code or the key, with positive controls).

**On the local socket a token is neither required nor checked** (board #243, ruling 243-1 (1)): the peer's uid was checked at accept, so a plain login there is admitted with no token, the right one or a stale one (an encrypted login still needs its proof). A managed agent carrying an older `TMM_TOKEN` therefore goes on working after `rotate-token`. `tmm` still SENDS its token on the socket: a gateway from before #243 checks it as it always did, so a new `tmm` against an old gateway (the window of a deploy) works with no fallback. **Over TCP**, a refused login rereads config.toml ONCE (unless `TMM_TOKEN` is set) and logs in again only if the file's token differs from the one tried; no call is sent before a login succeeds, so nothing runs twice. That is what keeps a `tmm log -f` over TCP following across a rotation.

**`tmm gateway rotate-token [--address <url>]`** (board #243, login S0) makes a new generated token (a uuid v4) and writes it to config.toml through its one door, every other byte kept. It refuses, with nothing written, when `TOKEN` is set in this environment (a gateway started from it runs on TOKEN), when stdout is not a terminal (the link carries the login; an agent's transcript goes to its model provider), and when it cannot name an address. The ADDRESS rule (`gateway/link.rs::addresses`, the one S3b's pairing link reuses): `--address` (a `ws(s)://` address, or the `http(s)://` page your devices open, which becomes `<page dir>ws` as the app makes it); else the config's host and port (`wss` with TLS); `0.0.0.0` or `::` → one link per non-loopback IPv4 of this machine; a loopback-only host → refused, asking for `--address`. It prints the link FIRST (the app's own form, `connection-link.ts` `buildConnectionLink`, pinned by `gateway/link-vectors.json` that a Rust and a JS row read) and, for a single address, its QR (Nayuki's `qrcodegen` 1.8.0, half blocks, light modules drawn as `qrencode -t UTF8` does; a row decodes it back with the app's own `qr` decoder). Then what the rotation does: every app and browser is logged out at the restart until it scans the new link; `tmm` on this machine's socket goes on working; a TCP `tmm` rereads config.toml once; the way back is the command again, or a token of your own in config.toml before the restart. Last it asks `Restart the gateway now so it takes the new token? [y/N]`: `y` restarts the installed service; anything else leaves the gateway on the old token until its next start. Nothing is written before everything that can fail is made (ruling 243-4 (D)): the token in memory, then EVERY address, given or derived from config.toml, through ONE check (`link.rs::usable`, ruling 243-7 (1)): an address is accepted only in its CANONICAL spelling, byte for byte what the WHATWG URL serialiser (the `url` crate; the browser's `new URL` in `connection-link.ts` implements the standard) writes for it, but the `/` it adds after a bare host, so a spelling it would repair or rewrite is refused, never normalised (surplus slashes, a backslash, an empty user info, upper case, `127.1`, `0x7f.0.0.1`, a default port: a derived address therefore leaves out port 80 for `ws` and 443 for `wss`); and only from a CLOSED set of parts: `ws` or `wss`; a host that is an IP address or a name of lower-case letters, digits, `-` and `_`; no user info, query or fragment; a port absent or 1–65535; path segments of letters, digits, `-`, `.`, `_`, `~` only, none empty but a final one. That set is an allow-list of what every reader reads alike, not a copy of the app's rules; refusing an address the app would take is allowed. The refusal says the accepted form (`ws://host:port or wss://host[:port][/path]`). AGREEMENT IS MEASURED: `link-vectors.json` holds the accepted addresses with their links, the refused ones, and the ones the app takes and tmm refuses, read by a Rust and a JS row (the JS row reads each link back with `parseConnectionLink`); and a generated corpus (insertions, deletions, doublings and case changes of seed addresses, the spellings of validator's note 37, and config hosts and ports on the derived road) goes through tmm's check and link builder and then through the app's own `parseConnectionLink` (`scripts/link-oracle.mjs`): every link of an accepted address must read back to the same address, token and socket, and a disagreement fails by the input's index. Then the link, the QR lines; then the write, then the print. A refusal never repeats the address given, in whole or in part (a pasted link carries the login). The write changes only the token VALUE's string, at the span the TOML parser gives it (`config_door::set_keys`, the one mechanism every writer uses, board #246): the line's spacing, an inline comment, the line ending and every other byte stay. It never inserts: a config.toml with no top-level token is refused with nothing written (`has no token to replace: the gateway writes one at its first start, or run tmm setup`), so the command's only write is that splice (ruling 243-7 (2)). A terminal is not a private place: a pane's scrollback and the app's capture of the pane hold what was printed, and a command run under `script` or typed into a pane has a terminal (the guard is against a slip, not a will). `TOKEN` is read from THIS shell's environment, not the gateway's: a service started with `TOKEN` in its own environment is not seen at the question, only at the restart, whose readiness wait then fails and says so.

**After a rotation with no restart** (the answer `n`, or an interrupt after the write), `tmm gateway status` says `token  the gateway running here is this machine's and still runs on the token from before config.toml's: tmm gateway restart applies the file's` instead of `occupied` (ruling 243-3), and exits as for a running gateway of ours. Derived, not guessed (rulings 243-3, 243-5, 243-6 (2)): only when the probe's TCP login with the file's token was refused, the probe kept the socket address it actually CONNECTED to, and the gateway on this config's local socket (asked with no token: it admits by uid) answers with this machine's id, the same TLS, a `listen` port equal to the reached port and a `listen` host that reads as an IP and is the reached IP or the wildcard of its family; otherwise the line is as before. A name as config.toml's host (`localhost`) works: the probe resolved it. Named limit: in that window each `tmm gateway status` is ONE refused loopback login, counted toward the TCP lockout (5 failures within 60 s lock that address for 60 s, `server/mod.rs` `MAX_AUTH_FAILURES`, `AUTH_LOCKOUT_SECS`). The TCP reread is a READ (ruling 243-4 (A)): off the async thread, it reads config.toml's token and nothing else (`config::file_token`: not the machine id), never makes a token, an id or a file; no token there, or an unreadable file, means no second login. A client's retry never creates a credential.

A TCP handshake the server drops before the upgrade says `… refused the connection during the handshake (possibly the per-IP auth lockout, 60 s): <error>`, the possible cause next to the real error.

An agent's recipe writes `TMM_SOCKET` (the socket its gateway bound, `''` when none; agents-overview.md). `tasks::starter_env` and the wake hook carry the starter's EFFECTIVE candidate after this table, always written like `TMM_SERVER`, so a stale tmux-global value is masked. Agents spawned before the gateway had a socket carry no `TMM_SOCKET`, so they derive this config's socket like a person's shell does, unless they have an explicit `TMM_SERVER`. Those keep TCP (the v1 scope: not every local tmm escapes the lockout).

Pinned by `src-tauri/tests/local_socket_cli.rs` (the real CLI against a fake TCP gateway and a fake socket gateway: each row above, the endpoint mismatch, the refused login and the lost answer with no TCP retry, a 0666 socket or a 0755 directory refused before any byte, and the lockout wording) and `the_local_socket_is_chosen_by_the_selection_table`.

Central assets (skills, MCP defs, registry agents, teams) are the app's own
store; how they materialize into agents — built-in skills, one-url import,
isolated homes — is [agents-overview.md](agents-overview.md).

## Self-management: the app operates itself through its own CLI

Everything the UI can do to projects and the registry, `tmm` can do — and the
spawn prompt tells agents so. A lead can set up a whole project
(`tmm project create` → `up`), define a NEW kind of agent
(`tmm registry save`) and then spawn it: definition → instantiation →
delegation, all inside one conversation. This adds no authority: an agent
already holds a shell (it can run tmux or edit files directly), so first-class
commands only replace ad-hoc power with a documented, observable interface.
The former `can_hire` spawn gate followed that logic out on 2026-09-26 (owner:
"本身就是 agent 自己能够通过命令行获得的能力，不应该加到里边"): every agent may
spawn; the per-project cap (`agent_cap` in config.toml, default 16, board #178) alone bounds fan-out. `project up/down/archive` accept the SESSION NAME (resolved to the
project id via project_list), because the session is what agents and humans
actually see. `tmm spawn <agent>` always starts a NEW agent: beside a stopped
`claude` it is `claude-2`, and `tmm agent restart claude` is how the stopped one
comes back (board #181; agents-overview.md § A hire from the registry never
starts in an existing home).

**dsh models are live on the next turn** (board #411). `tmm registry save --model/--effort` for a dsh definition re-renders the profile of every running window of it at save time, so the change applies to the next turn with no restart; the answer carries `unapplied: [{project, window, definition, team, bases, kind, error}]` for any home it could not update or confirm (scoped by provenance: the definition's own windows and the team members that inherit from it), and `tmm registry save` / `tmm teams save` print each on stderr after the saved line (the definition is saved either way, the exit code stays 0) (the other backends apply a saved model at restart). The composer's `/model`, `/effort` and `/new` for a dsh agent are the same operation, and an agent reaches a teammate the same way with `tmm send "@dsh1 /model deepseek-v4-pro"`; there is no separate command, because the registry save IS the door.

Verified with a real agent: a spawned lead briefed to "create a project at
/tmp/evolve" ran `tmm project create /tmp/evolve --session evolve`, verified
with `tmm project list`, and reported done — 21s end to end.

## The two hard rules

**Fail soft, never block.** The server is optional (agents-v2 principle 4):
an agent is a plain CLI process in a tmux window and must keep working when
the server is down. `tmm` enforces this with a 2s connect timeout, a 10s RPC
timeout, no retries: a dead server is one stderr line and exit 2, measured at
~20ms for connection-refused. Anything that calls `tmm` from a hook or a
prompt can treat it as fire-and-forget.

**Tiered exit codes** (multica's convention, adopted after reading its CLI
docs): `0` ok · `1` local/tmux failure (`tmm task` only) · `2` server
unreachable · `3` auth rejected · `4` not found (method missing on this
server — mobile or old build; or no such task) · `5` usage/params.
Agents and scripts branch on the class without parsing error prose.
`tmm task *` opens no socket, so it can never return 2 — see below.

## Flags are refused, not ignored (board #456, 2026-10-23)

`tmm board list --json` used to succeed and print the table: the flag was parsed, nothing read
it, and a script that wrote it believed it had asked for JSON (the flag is `--output json`).
The rule now: **a flag a command does not read is refused before anything runs.** Exit 5 (tmm's
usage code; 2 already means "server unreachable", and a script that treats 2 as "carry on"
would swallow a typo), nothing on stdout, and one stderr line that names the flag (never its
value) and a form THIS command has:
`tmm: unknown flag --json for "tmm board list": did you mean --output json? (text that starts with a dash goes after --)`.
The suggestion comes only from that command's own flags (the alias `json` -> `--output json`
where the command has `--output`, else the nearest flag within two edits, else the flag list).

- **One table, no global set.** `VERB_FLAGS` in `tmm.rs` is the only list of what each command
  accepts, keyed by verb path (`board add`, `task logs`, `gateway status`). `ctx` adds the four
  flags every RPC command reads through its Ctx (`--project`, `--agent`, `--server`,
  `--output`). The local commands (`task start|list|status|logs|stop|rm`, `gateway`, `mcp
  servers|tools|schema|add|call`, `ui`, `setup`, `claude-statusline`) never build a Ctx and list
  only what their own branch reads: `tmm gateway restart --server ws://other` is refused instead
  of restarting THIS machine's service, and `tmm mcp servers --output json` is refused because
  that code never printed JSON. There are no compatibility exceptions: a script that leaned on
  an ignored flag is told. `--help` is answered first, so `tmm board list --nope --help` prints
  the usage and exits 0; it is the one exception. A command the table does not know keeps the
  dispatcher's own unknown-command answer.
- **Where it runs.** `refuse_unknown_flags` is called once in `main`, right after
  `parse_command_line`, before the local subtrees, before `Config::load()` (which would seed a
  `config.toml`), before any socket, window or service call. `tests/tmm_flags.rs` runs the
  refusals with an empty HOME and a PATH that has no tmux and asserts nothing was created.
- **What is a flag.** An argument is a flag only if it has a flag's shape,
  `^--?[A-Za-z][A-Za-z0-9_-]*(=.*)?$`. Everything else that begins with `-` is text: a markdown
  bullet `- done`, a lone `-` (`board assign 3 -`), a negative number. Before this, `tmm board
  note 3 "- done"` made " done" a flag and the note lost its words without a word.
- **Values.** A valued flag written `--name value` takes the next token only if there is one and
  it is not itself flag-shaped; otherwise `--name needs a value` (`--limit --grep x` used to
  swallow `--grep`). `-5` and `- x` are values. `--name=value` takes everything after the first
  `=`, empty included: `--model=` and `--effort=` stay the explicit "clear it" form and
  `--body=--literal` is a literal. A switch given a value (`--kill=1`) is refused.
  `--wake [@who]` stays a boolean plus the positional recipient after the task name (`--wake=@lead`
  is refused with that spelling). `--args-json` joined the valued flags: it was not one, so the
  documented `mcp call s t --args-json '{...}'` died on "tool arguments are key=value".
- **`--`.** A bare `--` ends flag parsing. `task start <name> -- <cmd...>` keeps the rest as an
  opaque command (recognised from the positionals the flag metadata produced, so leading context
  flags do not change it). For every other command, `task list` included, the rest is ordinary
  text; before this it was silently dropped, so `tmm board note 3 -- -json` recorded nothing.
- **How the table is held to the code.** `tmm.rs` tests read this file's own source: every flag
  read anywhere is listed and every listed flag is read; each dispatch arm group reads exactly
  the flags its rows list (a flag hung on the wrong command fails); the local functions are cut
  into their branches and each branch is held to its own row (`--wake` on `task list` fails;
  `service` is the shared `gateway` preamble and is owned by `gateway`, `gateway install`,
  `gateway start`); the usage text's flags are accepted by the command they are shown under; every
  guarded arm has a key. `tests/tmm_flags.rs` covers what a scan of arms cannot, the sub-verbs
  that share one arm: for each sub-verb-specific flag, changing the flag's value changes what is
  sent or printed (`board add --assignee`, `project rename --name`, `review add --cols`, ...).
  Not proven by any test: that a flag shared by EVERY sub-verb of one arm is read by each.
  The `task start x -- <cmd>` pass-through of `--release`/`--json` is proven at the parse level
  only (`parse_command_line`, including leading context flags); no test here starts a real task,
  so a real start is checked by hand (the validator's rig), not claimed by the suite.
  Every occurrence of `--name=value` is checked for its flag's arity before the occurrences are
  merged, so `--kill=0 --kill` is refused in either order; a text after `--` is the board title
  as typed (`board add --body kept -- --literal` files `--literal`), no command re-guesses what a
  positional is.

## Background tasks (`tmm task`) — local tmux, no server

Retention is bounded since board #206 (30 min past death, every verb reaps;
`stop` closes; see "Retention is bounded" below).

**A task window is created in exactly its session** (board #58, 2026-11-07). `new-window -t` takes a target WINDOW, so a bare session name resolved to a window whose name starts with it, and the second task of a session named like its first failed with `index 1 in use`. `create_window` now targets `=session:` (`tmux::exact_session`), as every other window command in `tmux.rs` already did. And a dead task's tail is its OUTPUT: on tmux 3.2a the `Pane is dead (…)` annotation is padded to the pane's width, and the stripper ignores that padding, or `stop` and `logs` returned the blank rows above it. Pinned by `a_task_window_is_created_in_its_session_whatever_its_windows_are_named`, `dead_marker_and_its_padding_leave_the_log` and `stop_closes_the_window_with_its_tail_unless_kept` (all three red before the fix).

The rest of `tmm` is a thin WS client: the hub subcommands go through
`rpc()` and `state.db` is owned by the server process. `tmm task` is the one
subtree that is purely local (`src-tauri/src/tasks.rs`, over `tmux.rs`), and it
has to be: **what an agent most often wants to run in the background is the
server itself.** A task manager that needed the hub to be up could not start
the hub. So `task` is dispatched in `main()` before `Config::load()` — which is
not just a read, it seeds a token and a machine id into `config.toml`, and a
command that only talks to tmux has no business doing that.

### `tmm mcp` — the CLI door that became a skill

The history matters because it explains the shape: for a few hours on
2026-08-28 this subtree REPLACED native MCP entirely ("可以不用各种 agent 内部
的 mcp 工具调用了，可以用 MCP Inspector CLI 来统一来做"), and the same day the
owner reversed the call ("mcp 工具还是用原生的方式调用吧，给 kiro 的 mcp 工具
开启 toolsearch。我们这个 cli 方式调用 mcp，只作为另一个 skill 就好"). The
final shape:

- **Native MCP is the invocation path**: registry defs materialize into each
  backend's own config at spawn (kiro `mcpServers`, claude `mcp.json` +
  `--strict-mcp-config`, codex's managed profile `tmm-agent.config.toml` (`--profile tmm-agent`, board #448), grok `[mcp_servers.*]`
  toml), exactly as before the detour.
- **kiro gets toolSearch**: managed kiro homes carry `toolSearch.enabled=true`
  with `minPct=0`/`minTokens=0` (`kiro_cli_settings` — written at spawn,
  backfilled by `refresh_hooks`), so MCP schemas are always DEFERRED into a
  compact list and loaded on demand through kiro's built-in `tool_search`.
  That is the progressive-loading behavior, natively.
- **`tmm mcp` survives as a SKILL** (`assets/skills/mcp-cli/SKILL.md`,
  imported into the store as `mcp-cli`): the system prompt does NOT teach it
  (a spawn.rs test pins that); an agent gets it only by listing the skill.
  Its niche is what native cannot do: per-call config reads, so `tmm mcp add`
  makes a server callable on the NEXT command with no restart, uniformly on
  every backend.
- **Three places, named for their reader** (board #83, owner 2026-11-09:
  the layering is acceptable, make it easier for an agent to understand):
  central definitions (`tmm mcp list|save|delete`, for agent DEFINITIONS to
  name), an agent's definition `mcp` field (rendered natively into its home
  at start, the CLI's own tools), and the project's `.tmm/mcp.json` (read only
  by `tmm mcp servers|tools|schema|call|add`, seeded from the agents'
  definitions by MERGE at spawn and never pruned, so a server stays until
  deleted — the 2026-11-08 `kiro-web-search` leftover). `tmm mcp list` and
  `tmm mcp servers` therefore answer different questions; the mcp-cli SKILL
  carries the table that says which, and that an `add`ed server is callable
  through the skill but not native until it is in a definition and the agent
  restarts.

The subtree itself is the second purely-local one (like `task`, dispatched
before `Config::load()`):

- The verbs shell out to the **MCP Inspector CLI** (`$TMM_MCP_CLI`, default
  `npx -y @modelcontextprotocol/inspector --cli`), which connects, invokes one
  method, prints, and exits — its exit codes are a stable contract (4
  unreachable, 5 tool error) and pass straight through.
- Discovery is **progressive, like skills** (owner, 2026-08-28: "渐进式加载…
  避免一次性加载太多上下文，有点像 toolsearch"): each tier loads only what the
  previous one made you want. `servers` prints names; `tools <server>` prints
  ONE LINE per tool (name — first line of the description; the reshaping is
  `mcp_cli::compact_tools` over the inspector's `--format json` output, so a
  50-tool server costs 50 lines, not pages of schema); `schema <server> <tool>`
  prints ONE tool's full record, read just before calling; `call` invokes it.
  The SKILL tells its reader to walk the ladder and never dump every schema up
  front (the system prompt deliberately says nothing about any of this).
- **Dynamic**: `tmm mcp add <name> --def '{"command":…}'` merges one server
  into the config NOW (creating `.tmm/mcp.json` in a fresh workspace), and
  because the inspector reads the file per call, the next call has it. Editing
  the file directly is equally valid — `add` is sugar.
- The config is a STANDARD `{"mcpServers": …}` file at
  `<workspace>/.tmm/mcp.json` — **the agent's file**: `spawn` seeds missing
  entries from the registry defs (`seed_mcp_config`) but an existing entry
  always wins and unknown entries are kept, so an agent can edit its own tool
  set and the NEXT call reads it — no restart, which the native path could
  never offer. `$TMM_MCP_CONFIG` (set at spawn) names it from any cwd; without
  the env var the CLI walks up from cwd like git does.
- `tmm mcp list|save|delete` (the central registry defs) stay RPC — they are
  the catalog; `servers|tools|schema|call|add` is the runtime. `mcp list`
  never prints an env or header VALUE (board #451): each shows as `"<set>"`,
  and `mcp save` of a listed def keeps the stored values. There is no
  `--reveal`, for agents or anyone (CLI/UI parity: the Hub's editor shows the
  same marker). `mcp list|save`, `registry list|save` and `teams list|save`
  need the gateway's `mcp_masked` login cap and refuse an older gateway
  before sending (`rpc_needing`). Design and reasons: agents-overview.md §
  A definition read never carries an MCP value.

### Why this belongs to an agent at all

An agent's constraints differ from a human's. Every tool call is a fresh,
TTY-less, one-shot shell; the only state shared between calls is the
filesystem and the process table; and the agent's own context gets compacted.
So:

- **The handle must be discoverable, not remembered.** A PID noted in the
  conversation is exactly the thing that rots. `tmm task list` is one
  `tmux list-windows -a` call that enumerates every task in every session, so
  an agent that lost its context can rediscover what it left running.
- **Output must be bounded.** Context is the scarce resource; `cat`-ing a
  500 MB log destroys the caller. `logs` scans the whole scrollback but returns
  a bounded tail (50 lines by default).
- **A real TTY matters more than it looks.** Two reasons. When stdout is a pipe
  or file, libc switches from line to block buffering, so a Python/Node task
  can write nothing to its log for minutes — an agent polling it concludes the
  task hung and kills a healthy process. And a TTY is what makes `C-c` reach
  the whole foreground process group, so `stop` collapses the process tree
  instead of orphaning its children (a `nohup`-ed `npm → tauri → vite + server`
  chain cannot be given that signal; `scripts/preflight.mjs` exists because
  those orphans really happened). The TERM/KILL escalation follows the same
  rule (2026-09-03 review): it goes to the pane's process GROUP (`killpg`),
  not to `#{pane_pid}` — that pid is the `sh -c` wrapper, and a TERM to it
  alone let `pnpm run dev` or a pipeline run on headless while the pane went
  dead and the task said `killed:term`. tmux starts every pane as a session
  leader, so the wrapper's pgid is its own pid and the group is exactly the
  tree the task started; `stop_ends_the_whole_process_group_not_just_the_wrapper`
  pins it with a wrapper that ignores INT and a `nohup`-ed child — the kernel's
  SIGHUP to the foreground group when the wrapper dies is exactly what such a
  child shrugs off, which is why the pid-only version looked fine in casual use.

`pm2` was rejected, not just as an extra dependency: **auto-restart lies to an
agent.** From a log tail you cannot tell "running fine" from "crashed five
times and retrying", and for a build task the restart loop is pure harm. A
standalone shell wrapper was rejected because `tmux.rs` already solves socket
discovery (`-S`), tmux binary location, and `capture-pane -J` wrap
normalization — bash would duplicate all three, badly.

### The five tmux facts it rests on (1 to 3 verified on tmux 3.7b, 4 and 5 on 3.2a and 3.6a)

1. **`remain-on-exit on` is what makes a finished task observable.** The pane
   goes `#{pane_dead}=1` with the code in `#{pane_dead_status}`, and the
   scrollback stays readable. Status *and* log retention from one native
   mechanism — no pidfiles, no sentinel files, no log files. A task that
   auto-vanished would be evidence destroyed: the agent could never find out
   why it failed.
2. **It must be set with `-w`.** Session scope would turn it on for every
   window the user has open, so their shells would stop closing on exit. Not
   ours to change. Verified: with a task running in the current session, a
   sibling window still auto-closes and global `remain-on-exit` is still `off`.
3. **The registry is a window option, not a file.** `@tmm_task` marks the
   window; `@tmm_cmd` and `@tmm_started` ride along so `list` needs no second
   lookup. The options are set *before* `respawn-window -k` runs the command,
   otherwise a command that exits in milliseconds takes its window down first.
4. **A pane with a pipe is read to its end before it is dead; one without is
   not (board #314).** tmux calls a pane dead when its process ends and closes
   the pty, and only for a pane with a pipe does it first check that nothing is
   left to read (`window_pane_destroy_ready`). What was left is LOST, not late,
   so no wait in `logs` or in the wake can bring it back. Incident: a test on
   2026-12-22 found a dead task without its output. Measured, 1,000 tasks that
   print 8,000 lines and end: the last line was missing 7 times on 3.2a and 29
   on 3.6a; with a pipe 0 and 1. The rate varies with the load (the
   validator's own loop: 175 and 365, with a pipe 3 and 0). On macOS with 3.7b
   nothing was lost in 1,200 runs, with or without the pipe. So
   every run gets `pipe-pane 'exec cat >/dev/null'`, in the same command list as
   its `respawn-window`; exit code, signal and `pane-died` are as before. It
   costs one idle `cat` per task window, until the window goes. LIMIT: about 1
   to 6 in 1,000 such bursts still lose their end, inferred to be bytes the
   kernel has not yet handed to the pty's reader when tmux looks; closing that
   too would take a wrapper around the command, and with it the task's own
   signals. Pinned by `tasks/last_output_tests.rs`.
5. **A task's process must end before its pty does, or tmux 3.2a never learns
   of it (board #317).** When the pty's end comes first, tmux calls libutempter,
   which takes the process's SIGCHLD with it: the task stays an unreaped
   zombie, its code is unknown, `pane-died` never fires and its WAKE NEVER
   COMES, until some other child of that server ends. 3.6a sends itself a
   SIGCHLD there and has no such loss. Incident: a validator's loop on
   2026-12-22 saw `exited:-1` for `exit 5`. Measured on this host's 3.2a, each
   task alone on its server, 1,000 each: no code and no wake 137 times for a
   task that ends at once, 340 for one that ends after 1.5 s. Now 0 and 0, one
   wake each, the slowest seen 1.03 s. Three parts, no poll and no wrapper: the
   pipe holds the task's tty open (`3<>#{pane_tty}`), so the process is always
   seen first; one `run-shell -b 'sleep 1'` per start covers a run that ends
   before the pipe has the tty (24 of 1,000 without it), so a wake is at most
   about a second late; and every task's `pane-died` runs a child, for tasks
   that end in the same instant (66 of 500 without it). LIMIT, 3.2a only: a
   window that is not a task and closes in the same instant can still take the
   SIGCHLD (26 of 1,000 when made to coincide); that task reads `running` and
   its wake is late, until the server's next window or child. Pinned by
   `tasks/ended_tests.rs`.

Task names are globally unique — the name is the handle — so lookups scan all
sessions, and `start` refuses a name a live task holds (`--replace` to take it
over). Refusing rather than clobbering matches preflight's philosophy and keeps
parallel subagents from silently stealing each other's tasks.

### Retention is bounded (board #206, 2026-09-20)

Owner: "当 agent 每轮都用新名称执行 tmm task start，它默认开启 remain-on-exit，任务结束后窗口
仍保留；停止任务也不等于删除窗口，这样就导致大量冗余窗口堆积…只有特别长时的任务 异步任务 后台
运行的任务采用 tmm task 执行". Measured on the live tmux 3.6a: 40 task windows, 39
dead, aged 21h–7d, every name used once, never `rm`'d. Two layers were wrong:
retention was unbounded and manual (`remain-on-exit` kept every finished window
until someone ran `rm`; `stop` kept the window on purpose), and the skill
prompt read as "run any command as a task".

- **A finished task's window lives `TTL` past its death**, 30 minutes by
  default (`tasks::DEFAULT_TTL_SECS`; `TMM_TASK_TTL_SECS` overrides, 0 for
  tests). The clock is tmux's own `#{pane_dead_time}` — the epoch second of
  the LATEST death; verified on 3.6a: set when the pane dies, EMPTY while it
  is alive again after `respawn-window`, set anew on the next death — so a
  reused name is never judged by an old death. **Two clocks, one rule**
  (board #92, 2026-11-08): this host's tmux 3.2a leaves
  `#{pane_dead_time}` EMPTY for a dead pane (measured: every exited task
  window, `pane_dead=1`, `remain-on-exit on`), so nothing ever expired and
  14 finished windows piled up in teammux, ~20 in token-porta. Where tmux
  gives no death time, the first verb that sees the pane dead stamps the
  window `@tmm_dead_at` (epoch seconds) and reaps nothing that time; later
  verbs read the stamp; `tmm task start` (and `--replace`) unsets it before
  the new command runs, so a reused name is judged by its own death even when
  the run exits before any verb sees it alive (validator note 5 on #92: the
  first cut cleared it only on seeing the pane alive, and a quick re-run was
  reaped by the old stamp); a verb that sees the pane running clears it too
  (`tasks::death_step`, tmux's time wins when both exist). Every stamp,
  clear and reap is bound to the RUN it observed and applied by ONE
  `if-shell -F` that the tmux server evaluates (it serialises every client):
  the window must still carry that run's `@tmm_run`, its pane pid, and the observed dead/alive
  state; otherwise nothing is written. A start owns the window by a
  TRANSITIONAL id (#92 round 4): it writes `@tmm_run = starting:<uuid>`
  before it touches anything else (clearing the old stamp first let a
  paused reaper stamp the gap, validator note 27), runs every later write
  and the `respawn-window -k` through the same native guard on that id, and
  publishes `<uuid>` last, only over its own `starting:<uuid>` (one
  `if-shell -F` each, arguments single-quoted for tmux's parser). A reaper
  never acts on a `starting:` window: in the middle of a start its pane,
  pid and clock are still the previous run's (reviewer note 34, a fresh
  reaper killed the window being started). A start that finds another id
  at any step stops without touching the window and says `a later start
  took its window before this one finished` (reviewer notes 37 and 39: a
  late unguarded respawn of the earlier start killed the later run's
  process). A start that died mid-way leaves `starting:…`; `tmm task list`
  shows it as `starting`, no TTL reaps it, and the next start replaces it.
  On a window the start has just CREATED there is nothing to invalidate, so
  its first write puts the name (`@tmm_task`) and the transitional id
  together in ONE tmux invocation (`set-option … ; set-option …`): tmux runs
  a client's command list in one go when nothing in it waits (round 5,
  orchestrator notes 50-54; an observer polling every window during 150
  fresh first writes never saw a name without its run id, and saw it at
  once with two invocations). As a belt, a window with a name but no run
  id, no command and no start time (a start interrupted before its first
  writes landed) is `starting` too, and a default start takes it over; a
  PRE-UPGRADE task, which has its command and start time and only lacks the
  run id, is an ordinary task and the TTL reaps it.
  Reviewer note 17 on #92: a reaper in
  one `tmm` process could stamp or kill a run another process had just
  started in the same window; `@tmm_started` alone is whole seconds and
  cannot tell two quick runs apart (note 20). Measured on 3.2a: `#{&&:…}` and
  `#{==:…}` evaluate in `if-shell -F`; `display -t` of a killed pane still
  exits 0, so a reap is confirmed from `list-panes`. Measured in the isolated runner on
  tmux 3.2a with TTL 0: `tmm task start` stamped the finished window and the
  next `tmm task list` reaped it.
- **Every `tmm task` verb reaps at its door**, ONE mechanism, local, no
  daemon/timer/file, working with the server down: `tasks::reap_expired`
  closes windows that carry `@tmm_task`, are `pane_dead`, and died more than
  the TTL ago — never a running task, never a window without `@tmm_task`
  (a plain dead window is not ours). A verb reaps AFTER its own work and
  shields its own target, so `logs`/`status`/`rm` on an expired task still
  answer; `list` reaps first so what it prints is what exists. Reaped names go
  to stderr (`--output json` stdout stays clean).
- **`stop` finishes**: C-c → TERM → KILL as before, then it prints the last
  20 lines (`STOP_TAIL_LINES`) and CLOSES the window; `--keep` leaves it (and
  `logs` still reads it). Stopping an already finished task closes it too.
  `rm` is unchanged: close now.
- **The prompt reverses its default**: `assets/skills/tmm-cli/SKILL.md`
  (embedded as a built-in skill by `projects/skills.rs`, materialised to
  `<state dir>/skills/tmm-cli/SKILL.md` by `seed_builtin_skills()` at server
  start, which is where agents load it — so a changed asset lands at the next
  server start, not at merge) says the foreground is the default and `tmm
  task` is for long-running / asynchronous / must-outlive-the-turn work only,
  finished with `stop`/`rm` or reaped by the TTL.

Tests (`tasks::tests`, real tmux on a PRIVATE socket — a TTL-0 sweep on the
shared server would close the developer's own finished windows, which is the
production effect and not a test's): the expired task is reaped, the verb's
target is shielded, a running task and a dead non-task window are untouched,
a fresh death is not expired at the default TTL; `stop` closes with its tail,
`--keep` keeps, and `stop` on a finished task closes.

### A task runs as whoever started it (board #291, 2026-09-30)

Owner (14:55, LingTing): a line `@architect [queue-watch from data] …` showed
as the HUMAN's outgoing bubble, though the human never sent it. `data` had
started the watcher with `tmm task start lingting-queue-watch -- …`. A tmux
window starts with the tmux SERVER's environment, not the caller's, so the
task had no `TMM_AGENT` (its script exported `TMM_PROJECT` by hand) and every
`tmm send` inside fell back to `human`. Meanwhile the `--wake` hook of the same
task did carry the starter. One mechanism had two answers.

Now `tasks::starter_env` is the ONE definition of the starter, and both
consumers take it: the task command gets it as `respawn-window -e KEY=VAL`
(tmux's own door, set on every start, so a reused window gets it too), and
`wake_shell` prefixes the wake with it. It holds `TMM_PROJECT` (`--project`,
else `$TMM_PROJECT`) and `TMM_AGENT` (`--agent`, else `$TMM_AGENT`). Both are
always set, and empty when the starter has none, because tmm reads empty as
unset: a stale identity in the server's environment cannot leak in, and a task
the human starts speaks as the human. `TMM_SERVER` is always set too (empty
when the starter has none, and tmm reads an empty one as unset, `server_for`):
before board #407 it travelled only when the starter had one, so a task the
human started inherited whatever server the tmux server's environment
carried: a test runner with `TMM_SERVER=ws://127.0.0.1:9899` exported seeded
its private tmux server with it, and the task read `server=[ws://127.0.0.1:9899]`
for a starter with none.
`TMM_SOCKET` travels the same way (board #440): always written, the starter's
effective local socket after the transport table above, `''` when it had none.
`XDG_CONFIG_HOME` travels only when the starter has it, because it is read by
every program the task runs, not only tmm. A task pane is not its starter's turn (board #285), so a
task's `@<starter>` send reaches the starter too. A task no longer has to
export `TMM_PROJECT`/`TMM_AGENT` itself. Rows already recorded as `human`
(state.db seq 10820, 10962, 11123) are not rewritten. Pinned by
`a_task_runs_with_its_starters_identity` (`tasks.rs`, real tmux: a stale
server env, a fresh window as an agent, a reused window as the human).
Negative control: dropping the `-e` fails it with `agent=[stale]
project=[stale]`, which is the bug.

### Two things that read as bugs and are not

**`logs` filters tmux's own `Pane is dead (…)` line.** tmux writes it into the
pane, on the bottom row, padding the gap above with blank rows. Left in, a
bounded `--limit 5` returned five blank lines and the real output fell out of
view. So `logs` returns task output only (and only strips the marker for dead
tasks), while `status` stays the single place that reports how it ended.

**A signal death is not an exit code.** `State::Killed(String)` is fed from
`#{pane_dead_signal}` (3.7b names it `kill`, `int`, `term`; 3.6a gives the number;
3.2a gives nothing). The first cut reported a SIGKILL as `exited:-1`, which is a
lie an agent would then act on. JSON carries `exit_code` and `signal` as separate
fields, at least one of which is null. A task that ended with neither is
`exited:unknown` (board #317), both fields null, and its wake says "exit code
unknown": never a number, and still one token of the `exited:` family, so a loop
that waits for `exited:` or `killed:` ends (reviewer; the first cut printed three
words, which such a loop never matches). On 3.2a that is every task a signal
killed. A status read within about a second of a very short task's end can say it
too, before the code is there (1 of 1,000 in the busy loop).

### Naming

`task`, not `bg`: the existing management surface is `<noun> <verb>`
(`project up`, `registry save`), a noun is what `list` can enumerate, and
shell `bg` actually means "resume a *stopped* job", which is the wrong
semantics. `spawn` was unavailable — it already spawns agents. `start`, not
`run`, because `run` implies it blocks and returns output, and an agent holding
that mental model waits forever. No aliases: they double the surface an agent
can get wrong to save three characters.

### Known limits

- Output lives in the tmux scrollback, so anything past `history-limit` is
  gone. Deliberate: writing a log file would bring back the CR/ANSI sludge
  that makes `capture-pane` output nice to read in the first place.
- Tasks are tmux windows, so `tmux kill-server` takes them with it.
- The `tmm-tasks` fallback session keeps one idle shell window (the one tmux
  creates with the session). Harmless, and it keeps the session alive between
  tasks.

## tmm merge (board #445, 2026-11-02)

Why it exists: "paste the hash from returned output" was broken by every agent, the orchestrator included, about a hundred times (the tally on #445). Each time a value was written before, or without, the command that produced it. A rule everyone breaks under load is in the wrong layer, so the merge, its proof and its record are now one command that reads every value itself (tenet 12). The contract is reviewer-CLEARed (2026-11-02 11:02). The code is `src-tauri/src/merge.rs`; `tmm.rs` reads the issue and posts the note.

`tmm merge <issue> <branch> --expect <tip> [--message-file <f>] [--dry-run] [--output json]` runs on the repository and branch of the caller's working directory, normally the launch checkout.

- **What it does not check: the gates.** YOU confirm reviewer CLEAR and validator SHIP of one tip, and pass that tip as the required `--expect` (at least 8 hex characters). The command checks only that `--expect` names exactly one commit (git's own ambiguity refusal stands) and that this commit is the branch tip. The board keeps no gate record a program could read, and a hash found in free text is no approval. The note says so: "the gates were confirmed by <you>, not checked by this command".
- **The order.** Every value is read once, and from then on only full OIDs are used, never a movable name.
  1. Read the issue in this project (`hub_board_get`) before anything local. The answer must BE that issue (its `id`), not just a successful reply.
  2. Locate the repository, then read an existing `tmm-merge.lock` BEFORE any other work (below). A real run takes the lock here, so its own checks run alone.
  3. Bind the git dirs, the target ref (`symbolic-ref HEAD`; a detached HEAD refuses), OLD, and the branch: an existing `refs/heads/<name>` (`show-ref --verify`; a revision such as `feat~1` is not a branch), then its tip.
  4. Refuse if a merge, cherry-pick, revert, bisect, rebase or sequencer is in progress, or if a tracked file has changes. These checks never write the index (below).
  5. Require exactly one merge base.
  6. Build the merged tree without touching the checkout's index or files, through ONE door chosen by `merge::tree_door` (board #89). On git 2.38+ it is `git merge-tree --write-tree` (unchanged). Without it (this host runs git 2.34.1; every merge of 2026-11-08 was refused and done by hand): a branch whose merge base IS the target head (rebased) squashes to its own tree; any other branch is merged three-way in a temporary index (`GIT_INDEX_FILE=<git-dir>/tmm-merge-tree-index-<pid> git read-tree -m -i --aggressive BASE OLD tip`, then `git write-tree`; the file is removed after). A conflict refuses with `the merge has conflicts (<paths>); rebase the branch first.` on both doors. The temporary-index door is stricter than merge-tree: a file both sides changed, even in separate hunks, is left unmerged by read-tree and refuses (rebase the branch), where merge-tree would merge it and the diff-equality check decide.
  7. Refuse a submodule (gitlink) change.
  8. Compare the diffs (next bullet).
  9. Build the trailers and the message.
  10. Check the paths the merge adds (below).
  11. Write the commit object (`commit-tree`, the configured author, one parent).
  12. Read the commit back: tree, parent, author and trailers.
  13. Land it (below).
  14. Post the note, and print the same line. Hashes are shown as git's unique abbreviation here (`rev-parse --short=8`), never a fixed cut.
- **`patch-id --verbatim` is a label, when git has it.** The record and the report carry the branch diff's `git patch-id --verbatim` (git 2.39+); on a git without `--verbatim` (below 2.39; 2.34.1 offers only `--stable`/`--unstable`) no patch-id is asked for at all, the record holds `null` and the report says `no patch-id --verbatim on this git`. Nothing is decided by it. The ONE `git version` read picks both this and the squash-tree door. A git child that exits before reading its input (EPIPE) is answered by its exit code, never a refusal: the first cut asked 2.34's patch-id anyway, it exited on its usage line, and a 20000-line branch diff refused the merge as `git stdin: Broken pipe` (validator, #89 note 7).
- **Diff equality is byte-exact, not `patch-id`.** `git patch-id --stable` ignores whitespace (measured: a tab-indented and a space-indented line give one id). Both sides, `BASE..tip` and `OLD..merged tree`, come from ONE diff form: `--no-color --no-ext-diff --no-textconv --binary --no-renames --diff-algorithm=myers`, fixed prefixes, `-U3`, with `diff.*` config neutralised. The only normalisation drops a header's `index` line and the line numbers in `@@`. If the target changed lines next to the branch's hunks, the context differs and the command refuses with "rebase the branch". There is no force. The note shows the byte length and `patch-id --verbatim` as display values only.
- **Trailers and the message.** The Co-authored-by set is the distinct values on the branch's own commits, oldest first (`rev-list --reverse --topo-order`), and nothing of the merging agent's (development.md: an integrator adds none). A one-commit branch keeps its message; more commits need `--message-file`. Only the Co-authored-by trailers are replaced, and every other trailer (`Signed-off-by` …) stays. git's own `interpret-trailers --parse` finds the block and checks the result.
- **Files nobody tracked.** Measured on git 2.50.1: `git read-tree -m -u` overwrites an IGNORED file in the way of a path it adds, and its `-n` dry run does not refuse it. So the command checks that nothing exists at any path the merge adds, and that no ancestor of one exists as a file OLD does not track. Paths are git's raw `-z` records, kept as bytes: a name git would quote in text output (CJK, a tab, a newline, invalid UTF-8) is looked up as itself, and shown escaped only in messages. A lookup that fails other than "not found" (permission, I/O) refuses: a path that cannot be checked is never treated as free. It never cleans, stashes, resets or moves a file.
- **Checks never write the index.** Every git call carries `--no-optional-locks`, but that does not stop `git diff --quiet` from saving refreshed stat data when a file's stat is stale and its content is not (measured, git 2.50.1). So the worktree-versus-index check reads a private copy of the index (`GIT_INDEX_FILE`, removed afterwards). A dry run or a refusal leaves the index's bytes as they were.
- **No hook runs.** Every git call carries `-c core.hooksPath=/dev/null`: read-tree fires post-index-change and update-ref fires reference-transaction (measured). A deploy a hook would have done stays a separate step.
- **The landing, and its precondition.** While it runs, nothing else may write this checkout or the target ref. The command DETECTS a breach at fixed checkpoints and stops; it does not exclude one. `tmm-merge.lock` keeps out only a second `tmm merge`, and git has no lock covering a ref swap plus a checkout. The steps:
  1. Just before the swap, re-check that HEAD still points at the target, that the target is still OLD, the index file's identity, that index and files are clean against OLD, and that the added paths are still empty.
  2. Swap with `git update-ref <target> NEW OLD`, a compare-and-swap on the ref by name. Another branch checked out at the same OID cannot receive it, and a target moved even to an ancestor fails it. A swap git reports as failed is classified by reading the ref: still OLD is a refusal; NEW, another value or an unreadable ref is unconfirmed, with no checkout.
  3. Re-check the same things BEFORE any index or file write. A takeover stops here, with the ref landed and nothing written.
  4. Update the checkout with `git read-tree -m -u OLD NEW`.
  5. Read back the target, HEAD, NEW's tree and parent, the index and the files.

  SIGINT and SIGTERM are ignored from the swap to the end of the read-back. The gap between the last check and read-tree is covered only by the precondition: a file a concurrent writer creates there can be overwritten.
- **Outcomes**, each with OLD and NEW printed, and nothing ever rolled back or replayed by itself:
  - *refused*: no ref, index or file changed, though unreferenced git objects may exist.
  - *landed*.
  - *ref landed, checkout not started*: a takeover was detected, or read-tree refused and the read-back proves index and files untouched. The finishing `git read-tree -m -u OLD NEW` is printed only in that proven case.
  - *ref landed, checkout incomplete*: read-tree failed after it may have written; the output lists what to inspect.
  - *unconfirmed*: a read-back did not match.
- **The note.** It is posted for every outcome past the swap, and says which one. *Posted* means the server answered `{ok: true}`, the acknowledgement `hub_board_note` gives. *Refused* (the server answered an error, or nothing was sent): the text is printed to post by hand. *Unknown* (no answer after it may have been sent, or an answer that does not confirm the note): "it may be on the card, check `tmm board show` first". Re-running `tmm merge` is never the fix: the lock refuses it, and so would the diff check, since the target already holds the change.
- **The lock** is `<git-common-dir>/tmm-merge.lock`, created exclusively. It is the mutex and the record of the run. Each phase is saved atomically: a temp file, fsync, rename, fsync of the directory. A process killed mid-write therefore leaves the previous valid record.
  - Phases: `binding`, `bound`, `committed`, `swapping` (saved BEFORE the swap, so a crash right after a successful swap is still visible), `swapped`, `checking-out`, `checked-out`, then `noting` or `unsettled`. It records the pid, issue, target, OLD, SRC, NEW, the outcome and the note text.
  - A record that cannot be saved before the swap is a refusal. After the swap it ENDS the run, before any further write, the issue note included. The note is posted only once its own record (`noting` or `unsettled`) is durable. A lost record exits non-zero with `record: lost` and `note: not_attempted` in the JSON. The line says whether the merge had landed and read back, so a landed merge is never described as not merged, and the lock keeps the last record that was saved.
  - It is removed only after a landed merge whose note posted and whose last record saved, or after a refusal.
  - Any run, a dry run included, reads an existing lock FIRST. A live holder refuses. A dead one (SIGKILL, crash) refuses with the recorded phase and what git says NOW: the target is OLD, NEW or neither, and the index matches OLD, NEW or neither. The index is read in the checkout the command runs in, which is named, as is the recorded one when they differ (the lock is in the common git dir, shared by worktrees). It also prints the saved note. The refusal says "this run did nothing", never "nothing was merged", which would deny what the earlier run did. An unreadable lock refuses too. The command never removes a lock and never binds over one; the operator removes it after checking.
- **`--dry-run`** checks everything up to the landing and prints what it would do. It changes no ref, index or file, writes no commit and posts no note (merge-tree may leave unreferenced trees and blobs).
- **Never:** push, deploy, delete a branch.
- **Pinned by** `src/merge/tests.rs` on scratch repositories:
  - a clean two-commit squash, with its parent, author, trailer, message, checkout and note;
  - Signed-off-by kept; trailer order and none-means-none;
  - `--expect` too short, not hex, unknown, or another commit; a missing message file;
  - a dirty tree, a conflict, a detached HEAD, MERGE_HEAD, nothing to merge;
  - whitespace drift that `--stable` cannot see (the control row asserts it cannot);
  - normalisation; a gitlink; an ignored file at a new path and a file where a directory must go;
  - hooks that never run; the dry run;
  - a twin branch at OLD and a target moved to an ancestor before the swap;
  - a target moved by another writer AFTER the pre-swap re-read and before update-ref, the window only the compare-and-swap guards: their commit stays the target, nothing is checked out (X7, a test-only seam);
  - a takeover after the swap (the index byte-identical, no file written), and a file appearing after the swap;
  - read-tree refused untouched versus failed partway;
  - a tracked file edited right after the checkout (unconfirmed, nothing rolled back);
  - ignored files named in CJK, with a tab, with a newline and in invalid UTF-8, each found and kept; a path that cannot be checked;
  - a stale stat cache: the dry run and a refusal leave the index's bytes alone;
  - a run stopped after the swap and after the checkout, reported by the next run (a dry run too) from the lock and from git;
  - a crash between the swap and its record; a swap reported failed but done;
  - a failed record at `swapped`, `checking-out` and `checked-out`, and of the final `noting` (a landed merge) and `unsettled`: no note is posted, the run fails, and the previous record is kept;
  - a record write cut halfway (the previous record still parses); a half-written temp record; an unreadable lock; a revision given as the branch;
  - a live lock and a dead lock; an interruption after the checkout; a refused or lost note.

  `tests/merge_cli.rs` pins the real CLI against a fake gateway: the issue is read first, the note is exactly the printed line, a missing issue or an answer that is not the issue does nothing local, `--expect` is required, a dry run posts nothing, and a refused, lost or unconfirmed note exits 1.

## `board note --notify` (board #507, 2026-11-02)

Why it exists: `tmm merge` removed the merge-value slip, and what survived it was the **note+notify pair** — an agent records a note, then in a SEPARATE command sends the room line that points at it, and the two go out in one batch so the "it's on the card" message precedes the note it names. The #445 tally logged this shape across every role (builder-2 four times in one hour while designing this very command). Two commands are two chances to batch; one command has none. Contract reviewer-CLEARed 2026-11-02 17:49.

`tmm board note <id> <text> [--image …] [--notify @name[,@name|@all|@human]]`. Without the flag nothing changes: the note is recorded and the issue's own reply notice reaches the assignee and the reporter (`board_note_notice`, #255) — that half already worked. The flag adds the two halves it never had: a **room record** of the announcement (the human and the feed read the room; a pane notice is invisible there) and **recipients beyond the two declared parties**.

- **An ORDERING GUARANTEE, not a transaction** (orchestrator's ruling, 2026-11-02 17:45). Within the one call: read the issue and resolve the recipients, store the note, write the room record, then deliver. The note is the durable record of work, so it is stored first and is **never rolled back** for an announcement that failed, and an announcement can never exist without its note. Two tables in one database would make a paired commit possible (`hub_append_once_in` + `push_stored`, the #422 pattern), and it was deliberately NOT taken: typing into a pane cannot join a transaction anyway, so the honest boundary is the order. Nothing here promises exactly-once across a crash, and a flagged note is never auto-retried. The atomicity this command delivers is at the TOOL level — one call, so there is no second command to batch and no provenance sentence to get wrong.
- **One frozen set, decided at the door.** The request's `notify` is read WHOLE — a list of strings, or the request is refused; one item of another type is never dropped to accept the rest. `all` is the project's DECLARED managed agents (every home carrying the launch recipe, live or stopped: `managed_names_in`), read ONLY when `all` is written and expanded once. Each directory passes the same identity entry every reader uses (`is_managed_in`, so `valid_name` first), and a routing word (`all`, `human`, any case: `address::is_routing_word`) is never an expansion result — review P1-B, round 2: a directory called `dev @all` carrying a marker would have been expanded into two addresses, one of them a broadcast. As a last door the line must read back as EXACTLY the frozen set (`mention_names(line) == recipients`), or the request is refused with nothing written; nothing may re-expand it later, or a name that appeared after validation would receive a line nobody asked for. The author is dropped wherever it appears, `human` is a valid record-only recipient (it has no pane and reads the room), duplicates collapse. The issue is read in the same step, BEFORE the write: its declared parties are the reply notice's targets. The delivery path keeps its own liveness and `is_managed_in` checks: they may narrow or report, never widen.
- **Validation is by DECLARED identity, not liveness.** An explicit name is checked with `is_managed_in` — the same question `board_save`'s hand-off and `offline_report` ask — so a legitimate teammate that is **stopped** stays in the set and comes back `offline`, which is a fact the sender needs. Nothing about an explicit name or `human` depends on tmux answering (review P1-B, 2026-11-04: v1 read the live roster for every request, so a stopped session refused even `@human`). Everything that can refuse (a `notify` that is not a list of strings, an empty value, a bad name, the full-width `＠` copied out of the feed, an unknown name, a set that resolves to nobody but the author, an issue that cannot be read, an agents directory that cannot be listed when `all` was asked, a missing capability) refuses BEFORE the note is stored, so a refusal leaves nothing behind.
- **One line per recipient.** The announcement SUPPRESSES the issue's own reply notice for the names it carries, so notifying the assignee does not deliver twice. A declared party not named in `--notify` still gets the ordinary notice. If the room write FAILS, the announcement reached nobody, so the notice runs on its **full unsuppressed** set instead — suppression must never swallow a notification that would otherwise have existed.
- **The delivered line carries no bracket marker.** It is a plain mention: `@name board #<id> note <n>: <first text line of the note> (tmm board show <id> --note <n>)` (board #42: the exact note, by #44's number; the routing check runs before the write, on the same line without the number, which is digits and cannot address anyone). `promptParts` anchors `[board #N …]` at the body's start, so `@name [board #N reply] …` would not match and the reader would show the raw marker — the regression the owner reported on 2026-09-11 (board #172). A pointer, never a second copy of the note: the first non-empty text line, cut by `excerpt` on a char boundary; an image-only note says `(image)`. Every `@` in the carried text is escaped (`unaddressed`), so routing comes from the resolved set alone and a note reading "ask @all" cannot broadcast (#367 review P1-A).
- **The answer reports stages, with the word "notified" nowhere.** `note: "stored"`; `recipients`, the frozen set; `line`, the exact text posted; `room` — `{state: "recorded", seq, id}` or `{state: "failed", error}`; `announce.attempted`, the names a live managed pane was FOUND for at the answer (`post_and_deliver_found`) — never `human`, never an offline name, never the request repackaged (review P1-D); the existing `offline` rows; and `notice: {targets, attempted}` for the issue's own reply notice (`posted::owe_notice`: a live managed pane and its lifetime were found). The wire names stay (the CLI's parse requires them); what they say is what was DONE at the answer: the pane was found and the line QUEUED for it, typed after the answer (board #263 for the announcement, #276 for the notice). A queued MESSAGE line (the announcement) is a held row: typed by the delivery's own rules (at once when the agent is idle; when busy, held for its turn's end, or steered into the running turn in steer mode), and reported when refused or lost. A queued NOTICE is not a row: typed after the answer through the bound door; refused for a removed or replaced agent with the door's feed row, so a replacement under the same name gets nothing of it; and a notice lost to a gateway stop or a panic between the answer and its step is NOT reported (the board's thread, the room line and the feed hold the fact): concurrent-ws-rpc.md § No answer waits for a delivery, limit (a). So no stage claims a delivery; those outcomes stay with the receipts and the feed, exactly as for `tmm send`. The CLI prints `room line recorded for … (seq S); queued for: …`, and `none (see the offline notes)` when nothing was queued — never "no live pane", since tmux may not have answered. A recorded row also needs `seq > 0` and a non-empty `id`.
- **One reading of the answer, one exit status, both formats** (review P1-A). The CLI classifies the answer once (`note_notify_outcome`) and only then prints it — text or `--output json` — so the two formats always exit alike: a recorded answer exits 0; a room failure exits 1; an answer that does not confirm both stages (`{}`, `ok: false`, an unknown room state, a recorded row without its seq or id) is UNKNOWN and exits 1, exactly like a lost one.
- **Failure wording states facts, never a command** (board #507; the restraint cut, orchestrator 2026-11-04 03:10). A failed room write says the note IS stored on #N, that the room line was NOT recorded and why, and what became of the issue's own notice (attempted and unconfirmed, no live pane, or nobody else on it) — it never claims nobody received anything (review P1-B). Then it gives the exact line the SERVER built (the frozen recipients, already de-addressed), as text on its own line, and says to resend it by hand once you are sure of the original gateway, project and credentials, and never to re-run `--notify`, which would add a second note. A lost or malformed reply is reported UNKNOWN: check the issue's notes and the room first, then resend only what is absent. **No command to paste is printed in either case.** Four review rounds each found one more piece of context a printed command would have to carry to be safe to replay — the transport, the socket, the config root, and last a replaying shell's `$TMM_TOKEN` overriding the original call's config token — so the command builder was removed rather than grown. The token is never printed.
- **Compatibility.** The flag needs the `board_notify` login capability. `tmm` checks it on the connection that would carry the flag, so an older gateway refuses before anything is written instead of storing a note and announcing nothing. The Hub sends no `notify` today; any client that does must check the same cap.

Tests. Pure: `notify_targets` (freezing; `all` as the declared set, read only when written and once; dedupe; author-only; stopped teammate; explicit names with an unreadable agents list; every refusal) and `notify_line` (pointer, escaping, cut, image-only). The handler with its I/O scripted (`NoteIo`, the `HandOff` pattern): a bad `notify` value, an unreadable issue and an unreadable agents list write nothing; the order is read → store → post → notice; `attempted` is what was found; a failed room write restores the unsuppressed notice. Real tmux (`a_notified_note_announces_once_and_leaves_the_flagless_note_alone`): the flagless answer gains no field; a live agent, `human` and a stopped declared teammate in one request — attempted is the live one, the stopped one is `offline`; the assignee gets the announcement INSTEAD of a second reply notice; a pane in copy mode is attempted and not offline. Real CLI against a fake gateway (`tests/board_notify_cli.rs`), in text and JSON: recorded, room failed (the server's exact line as text, and no command to paste), lost and five malformed answers (unknown), an older gateway, shape refusals, a server refusal, and the unchanged flagless note. Round 3 adds: `managed_names_in` against marker-carrying sentinels (`dev @all`, `all`, `Human`, a dot, a leading dash); the read-back door refusing a widening expansion with nothing written. Not staged for real: a busy queue-mode hold (#257) — the attempt is the delivery path's `found`, which a hold does not change. Negative controls, run 2026-11-04 one at a time and restored byte-identical: room failure exiting 0, a malformed answer read as success, `all` read eagerly, non-string items dropped, the notice suppressed after a failed room write, and `attempted` set to the request — each turns its test red (a sixth, on the recovery command's context, was removed with the command). Round 3, run 2026-11-04 the same way: the enumeration without the name check, without the routing-word exclusion, the read-back door removed, a zero seq counted as recorded, and "no live pane" — each red (its recovery-command controls went with the command).

## Blocking edges and the frontier (board #43, 2026-11-06)

`tmm board add … --blocked-by 38,39` files an issue with its blockers in the one save; `tmm board block <id> 38[,41]` and `tmm board unblock <id> 38` are the edit verbs (one `hub_board_block` each); `tmm board frontier` prints every issue that is not done and whose blockers are all done, as `#N [status] title @assignee`, oldest number first. The design and the store rules (derived, never stored; self, cycle and another board refused; reopen and delete) are in board.md § An issue declares what blocks it.

- **The frontier is the list, filtered on the server's `blocked`.** The CLI has no rule of its own about what blocks: it reads `hub_board_list` and keeps `status != done && blocked == false`, so the board page, `list` and `frontier` can never disagree. It never assigns anything. `--output json` answers `{issues}` with the rows as the server shaped them.
- **`list` and `show` name the blockers.** A list row ends `· blocked by #38` while a blocker is open, and says nothing once they are all done; `show` prints `blocked by #38` or `blockers: #40 (all done)`.
- **The frontier refuses what it cannot know** (reviewer P2-R2 on 450dfe7d, reproduced by validator-2 against the live gateway on main ee21afb8: 'the frontier is empty: every open issue waits on another', exit 0, with 46 issues on the board). `frontier` needs the `board_blocks` cap like the writes, so an older server is refused before the call, in text and JSON alike, with a non-zero exit; and a row that is not done but does not say whether it is blocked is refused by number, never read as blocked. An empty frontier is printed only when the server said so for every open issue.
- **Refused before writing on an older server.** `add --blocked-by`, `block` and `unblock` need the `board_blocks` cap; an older server would ignore `blocked_by` and file the issue with no edges as if it had worked. A save that needs two caps (`--assignee` and `--blocked-by`) names both, and the refusal names the first one missing (`try_rpc`'s `need` is a comma list).
- **Numbers are checked at the door.** `38`, `#38` and `38,39` are accepted; an empty list or anything else is a usage error with nothing sent.

Pinned by `tests/board_blocks_cli.rs` (one save carrying `blocked_by`; the older server refused with no write, and `frontier` refused on it in text and JSON; a row without its blocking state refused; `block`/`unblock` one edit each; malformed lists refused before any call; the frontier's rows and JSON from a mixed board; `list`/`show` naming the blockers).

## The current agreement (board #44, 2026-11-06)

`tmm board note <id> "…" --agreement` posts a note DECLARED as the issue's current agreement; the newest such note is current and every earlier one stays in the thread, superseded. `tmm board show <id>` prints `current agreement (note N, author): text` FIRST, before the original text and the thread, and labels each agreement note in the thread `[agreement]` or `[agreement, superseded by note N]`. The design (declared at write, never re-marked; derived on every read; numbered by row id) is board.md § An issue points to its current agreement. `tmm log --seq N` (board #42) prints exactly room message `N`, whole. It is what a cut `[reply]` names. `seq` is ONE store-wide counter (`hub_msgs.seq`, AUTOINCREMENT), so a room's numbers have gaps. The CLI asks `hub_log` for this room's one row below `N+1` and refuses any row that is not `N` itself, so a number from another room, or one not written yet, never prints a neighbour in its place. It reads ONE row, so every other `log` flag (`--from`, `--since`, `--global`, `--limit`, …) is refused by name before the call, never ignored, and a number with no `N+1` (`i64::MAX`) is a usage error, not a panic (validator 14:53/14:56 on 68f14dfe: `--from builder` printed reviewer's row). `tmm board show <id> --note <n>` (board #42) prints only note `n`, whole: its head (`#id note n · author [label]`) and then its body. It is the command every board notice names, and a number the thread does not have is an error, never the nearest note.

- **One call, either note path.** `--agreement` rides the plain note and the `--notify` note alike (`agreement: true` in the one `hub_board_note`); there is no separate verb to mark an existing note, because a note is never re-marked. To bring an older agreement back, post a new one that cites it ("as note 9").
- **Refused before writing on an older server.** It needs the `board_agreement` cap (with `--notify`, both caps), because an older server ignores the key and stores a plain note as if it were the agreement. A plain note on that server still goes.
- **An older server's `show` prints no agreement**, because it sends none: the absence makes no claim.

Pinned by `tests/board_agreement_cli.rs` (one call carrying the flag, with and without `--notify`, and none on a plain note; refused on an older server on both paths, a plain note still going; `show` prints the current agreement before the original text and the thread, and labels the superseded one).

## Waking an agent later (`--in` / `--at`, board #275)

Owner, 2026-09-29 08:04: agents running very long jobs sat in `sleep`, which blocks the turn and burns context. `tmm send "@name text" --in 10m` (or `--at 14:30`) lets the agent end its turn instead. The server types the line later, through the same path as a line sent now. No CLI has a native way to do this (measured: kiro-cli 2.22.1 and codex-cli 0.154.0 have nothing; Claude Code 2.1.284's background sessions cannot type into another pane), so one mechanism serves every backend.

- **A declaration.** Each wake is a row of `wakes` (state.db v29, `projects/store/wakes.rs`). It is not a `deliveries` row: a delivery is one line already typed for one window, waiting for its echo, and a wake's recipients are resolved only when it fires. One sleeper (`projects::wakes::run`) waits until the earliest due time; a schedule or cancel wakes it. There is no tick.
- **At most once, and from the row.** The sleeper holds only a wake's id and due time. `fire_wake(id)` claims the row (`fired_at`), reads it back, resolves its room from the project read in that same step and stores its room line, all in ONE store transaction (`Store::wake_fire`, board #122), then fires with the row's CURRENT session, so a rename while the sleeper waited cannot send it to a dead room (validator 09:54). A second fire does nothing. The claim and the room line are stored together or not at all: a project read that fails (#118) or a room line that cannot be stored (#122, validator, measured on 83b358cc: the claim used to be written first and a failed post returned silently, leaving the wake fired with no line and no retry) rolls the claim back, the wake stays due, and the sleeper's next try after its 5 s back-off fires it once. So does a COMMIT that itself fails: the one transaction helper (`Store::in_transaction`, also #120's hand-off) rolls back then too, so the connection is never left inside an open transaction (validator-2, #122 note 8). Delivery into the panes happens after the transaction, outside the store lock. A crash after the commit and before the delivery leaves the line in the room, not typed; a crash before the commit leaves the wake due, so it fires at the next start. At server start every past-due row fires once, in due order, and says `(late: was due …)`; there is no drop window, because the 7-day limit already caps the delay (orchestrator 08:20 B).
- **One fire path, one record.** The fire posts `[wake] <text>` as the SCHEDULER, in the `[reply]` marker shape, and delivers it with `deliver_mentions`. So busy/queue/steer holding and team context apply exactly as for a line sent now, and when A wakes B, B's reply returns to A. The room records it once, when it fires; nothing is posted at scheduling.
- **Self-wake: two rules.** (1) `deliver_mentions` never types a line back into its sender, except a fired wake or a post detached from the sender's turn (both `to_sender`; the second is board #285, below), so an agent's `tmm send "@$TMM_AGENT …" --in 10m` reaches its own pane. There is no `@me` alias: a second self-name would be a second rule (orchestrator 10:21). (2) An agent is never its own reply target (`take_reply_targets`): replying to its own wake would type the answer back into the same pane, a loop. Rule 2 holds for every prompt, not only wakes.
- **The CLI says so (board #283).** Because of rule 1, an unscheduled `tmm send` whose only recipient is the sending agent reaches nobody. It is refused with exit 5 (usage) and names the two doors: `--in 10s` or `tmm task start <name> --wake -- <cmd>`. When other names ride along, the CLI checks them against the live roster with the same `hub_agents` read a `/command` target uses (#274; orchestrator 14:28: say only what is true). `@human` is a real recipient; `@all` is one only when another managed agent exists; any other name must be a managed agent. If none is real (an unknown name, `@all` in a room where the sender is the only agent) the send is refused like a self-only one, naming the unknown tokens; otherwise it is sent and stderr says the sender's own copy is not typed, naming any unknown token. A roster read that fails fails the send as any RPC does. `--status`, a wake and the `human` identity (`--agent human`, `TMM_AGENT=human`, or none; it has no pane) are unaffected; the server skip does not change. Incident: LingTing watcher scripts run with `nohup` inherited `TMM_AGENT` and posted `@<self> [watcher] …`; `✓ sent` hid five lost notices on 2026-09-29, one a training failure found 68 minutes late. Pinned by `a_send_to_yourself_is_refused_unless_someone_real_else_gets_it` (`bin/tmm.rs`). The refusal and the note apply only to a call made by the agent's own turn (next rule).
- **A script the agent left behind is not its turn (board #285).** The skip exists so a turn cannot type into itself. A watcher started with `nohup … &` inherits `TMM_AGENT` and even `TMUX_PANE` from the agent's pane, then outlives the turn under init, and its `@<self>` copy is exactly what the agent needs (owner, 2026-09-30: four LingTing job notices lost in two days, even after #283). So `tmm send` asks the process table, not the environment: the call is the agent's turn only when `$TMUX_PANE` is the agent's own window AND this `tmm` descends from that pane's `#{pane_pid}` (`from_own_pane`, `descends_from`: `/proc/<pid>/stat`, else `ps -o ppid=`). Otherwise (reparented because its parent shell exited, as with `nohup … &` or `setsid`; no `TMUX_PANE` as under cron or a k8s hook; a pane that is gone; a `tmm task` pane) the post carries `detached: true` and `hub_post` types the sender's copy too: the plain `[tmm chat …] <agent>: …` line everyone else gets, not a `[wake]`, because it is the same message. `@all` then includes the sender. A turn's own call keeps the skip and the refusal above. So does a process started by the CLI's OWN background run (kiro `run_in_background`, Claude Code's background Bash): it stays under `node ← bun ← kiro-cli-chat` inside the pane, a descendant of `pane_pid`, so its `@<self>` is skipped (validator 06:06, measured). The skill says so and points at `tmm task start --wake`, which reaches the agent from a task pane. `detached` is a courtesy flag like `--agent`. Measured on this host 2026-09-30: an in-turn call's chain is `zsh ← node ← bun ← kiro-cli-chat ← kiro-cli ← <pane zsh = pane_pid>`; the LingTing watcher's parent was `systemd --user`. Live scratch check (one kiro, v3 engine): a nohup'd script with the kiro pane's `TMUX_PANE` and `TMM_AGENT=kiro` sent `@kiro [watcher] …`; kiro received it and answered; kiro running `tmm send "@kiro …"` in its own turn got exit 5. Pinned by `a_call_is_the_agents_turn_only_when_it_descends_from_the_pane` (`bin/tmm.rs`, pure chain plus the real process table) and the detached post in `a_fired_wake_reaches_its_own_sender_once` (real tmux). Negative controls: a server that ignores `detached`, or a walk that always answers "descends", fails them.
- **Limits.** `--in` is at least 10 s, with units s/m/h/d that can be summed (`1h30m`). `--at HH:MM` is its next occurrence: today, or tomorrow when already past (orchestrator 08:20 C). `YYYY-MM-DD HH:MM` is taken as written. The CLI always prints the resolved local time and the wake id. A wake is at most 7 days ahead, at most 50 are pending per project, and it needs an addressee. A `/command` cannot be scheduled yet (orchestrator 08:20).
- **Repeating: `--every <span> [--in <span> | --at <time>]` (board #297, rulings 297-1 and 297-2).** The owner (2026-12-14): a wake that repeats by itself until cancelled, like a cron job, because a loop an agent keeps by setting its next wake each turn stops silently when one turn fails or forgets. It is the SAME row with an interval (state.db v48: `every_secs`, `last_due`, `last_word`, `last_msg`, added by `ensure_wakes_v48`, also a heal floor), set by its own method `hub_wake_every`, so an older server refuses it by name (no cap); the setter is stored by its physical name (`names::resolve` at the door), so its cancel and its removal find it whatever its label. `wakes::cancel`, the one place that compares, resolves BOTH the stored setter and the caller to physical names (ruling 297-3 (5)): an agent cancels under its label, an old label or its physical name, and a one-shot stored under a raw label still matches the name that set it; `human` is untouched. `tmm send --cancel <id> --every …` is refused like every other companion of `--cancel`. The machine's own cron is neither written nor rebuilt: the gateway's one sleeper is the runner, and a gateway that is down fires nothing (tenet 4).
  - **Bounds, refused by name:** an interval from 10 minutes (the shortest loop agents keep by hand; a schedule nobody watches must not fill a room or a pane) to 7 days (the furthest any wake may be set), at most 10 repeating wakes a project, inside the 50 pending; everything a one-shot refuses. Without `--in`/`--at` the first time is one interval from now. The interval is ELAPSED time on a grid from the first time (`store::wakes::next_on_grid`), not a wall-clock time across a clock change.
  - **One occurrence, one transaction (`Store::wake_occur`).** The fire reads the row, then decides, then writes in ONE transaction guarded on the due time it READ: nothing is written unless the row is still pending, repeating and due at that time, and that time has come (a second fire of the same id reads the moved row and writes nothing; reviewer, #297), and the move to the next time must change one row. So the sleeper, its retry and a catch-up give one firing per occurrence; a cancel committed first prevents that occurrence, an occurrence committed first stands and a later cancel stops every later one. A repeating row is never claimed as a one-shot (`claim_wake` skips it) and never gets `fired_at`. The sleeper backs off 5 s only when its fire left the wake where it was, the same id at the same due time (`wakes::stuck`, ruling 297-3 (3)); a repeating wake moved by a good occurrence is first again at a later time and is waited for. After downtime the next time is the first on the grid after now: it fires ONCE, `(late: was due …, N missed)`, never stacked. A failure anywhere rolls back and the occurrence stays due, as a one-shot's.
  - **The words, in ONE order; the first that stops an occurrence is its word:** (1) `skipped: whether its project is up could not be read`, (2) `skipped: its project is not up` (`tmux::session_up`, three answers; `session_exists` reads through it; nothing is created and no session is brought up), (3) `skipped: who can receive it could not be read`, (4) `skipped: no recipient can receive it` (both from the SAME resolution the delivery is built from, `Held::receivable_word`: a found agent whose bind succeeds can be typed or held; a wake that addresses the person is posted, its room line is its delivery), (5) `skipped: whether the previous one was delivered could not be read`, (6) `skipped: the previous one is not yet delivered` (`Store::msg_held`: a line of the last POSTED message in the held queue AT THAT READ, nothing more; the delivery path flips a row out before its keys and back on a refusal before any key), else `posted`, the one-shot's road (its room line and held rows in the transaction, `deliver` after it). A failed read is never clearance. Tmux is read outside the transaction, at another instant than the decision: a line posted to a project that stopped in between is held or refused by the one delivery path, as a one-shot's is. A recipient whose CLI exited to its shell holds the line until its restart, so that schedule skips until then, said once and shown in both lists.
  - **A run of skips is said once.** The first skip after a posted occurrence (or none) records ONE room line, `[tmm] wake #N (every 30m: <first line>) <word>`, from `tmm`, written in the occurrence's transaction; it is addressed and typed to the setter (`wake_skipped_notice`, on the notice road `owe_notice`) only when the setter is NOT a recipient by the one reading of a wake's recipients (`addressed_by`: itself, an old label of its own, `@all`), else recorded and typed to nobody (ruling 297-1 (6) form (a): a self-wake during a long turn would otherwise end every long turn with a notice about a loop that works). Later skips of the run write nothing; `last_word` shows them.
  - **Ends.** The setter's or the person's cancel. The person's cancel of an agent's repeating wake is one room line to the setter in the cancel's transaction, and one notice typed to it (`wake_cancelled_notice`); the setter's own cancel says nothing. The setter's removal (`agent_remove`'s refusable steps) ends its repeating wakes with one room line each, `[tmm] the wake #N of <setter> ended with its setter`, typed to nobody, so a same-name agent created later inherits none. A project's deletion removes ALL its wake rows, one-shot and repeating, in the deletion's transaction, with no line (the room goes with it). A rename changes nothing in the row.
  - **Named:** the notice road's typing is not a row, so a stop between the commit and the notice loses the notice (the room line stays), as every product notice (#276 limit (a)). The roads pin's `NOTICE_TABLE` counts reads of a MESSAGE's sender and `told(` in the three notice readers; the two new notices read neither (their recipient is the wake's setter, read in projects/wakes.rs and the fire), so its counts do not change. The roads pin's `TABLE` gains one call: `prepare_held` in `posted.rs` from 2 to 3, `fire_repeating` on HELD ROAD 5.
  - **Pinned by** the store rows in `projects/store/wakes.rs` (the grid's worked examples, one firing per occurrence, both cancel orders, the kept last line and a failed commit, the setter's removal, the project's deletion, the held read across a release and a hold again, v47 to v48), the rows in `projects/wakes.rs` (each bound's words, the words' precedence with two that apply, the run said once, the setter-is-recipient forms, the person's cancel, the list's fields, `N missed`) and `server/hub_rpc/every_tests.rs` on a private tmux (posted and typed, held then skipped and said once with the setter's notice typed, flushed and posted again; nobody can receive it, one reachable, the person alone; a project not up brings nothing up, and a second fire at once moves nothing; two fires of one due occurrence that posts give one line, one move, one typing; a failed up read (a socket in a directory the run may not search) is its own word before a held previous line; a failed pane listing, through the existing `prepare_held_with` seam, is `who can receive it could not be read`, while a real session cannot stage that pair, so the fire's arm is held by source; the cancel under label, old label, physical name and a raw-label one-shot, another agent refused; the person's cancel typed to the setter, an old label of the setter as recipient, the removal's line), and `tests/wake_every_cli.rs` (the real tmm against a fake server: the interval and first time sent, an older server refused by name with no one-shot fallback, the usage refusals including `--cancel` with `--every`, the list's line, and the one-shot's `--in`/`--at` fields and refusals as before). Mutants each caught by one row: the held read made to win over an earlier word, the setter always told, the grid's `+ 1` dropped, the read-due guard dropped, the no-recipient word dropped, the deletion's wake line dropped; round 2: the time-has-come condition dropped, the cancel's physical comparison dropped, `stuck` by id alone, `every` out of `--cancel`'s refusals, a failed up read taken as up, the failed-listing word dropped.
- **A repeating COMMAND: `tmm task start --every <span> [--in <span> | --at <time>] -- <cmd…>` (board #297b, rulings 297-4 and 297-5).** The same row as a repeating wake, with the command's argument list. Its task is NAMED BY ITS SCHEDULE, `every-<wake id>`, so a task's name is never taken for ownership: the person gives no name, and a name, `--session`, `--replace` or `--wake` with `--every` is refused by name before anything is sent; from this change the ORDINARY task door refuses a name of the form `every-<digits>` (`tasks::reserved_name`), and an ordinary `tmm task start` refuses `--in`/`--at`, which give a repeating task's first time. `tmm task logs|status|stop every-<id>` work as for any task. The answer line and both lists print the task's name and its argument list, so a secret never goes on it.
  - **The door.** Its own method, `hub_wake_task`, granted to the LOCAL socket ITSELF at the connection's dispatch (`connection.rs`, `TASK_LOCAL_ONLY`): every other peer, a sealed TCP login on the token road or the device road included, is refused before the hub reads it (the backend-write guard's "sealed or local" is not its precedent: a command runs as this machine's user). The SERVER holds the closed list of the five identity pair names (`wakes::PAIR_NAMES`: `TMM_PROJECT`, `TMM_AGENT`, `XDG_CONFIG_HOME`, `TMM_SERVER`, `TMM_SOCKET`); an unknown or duplicate name is refused, and the pairs are stored with the launcher's clearing (`tasks::starter_env`: the four TMM names always, empty when absent; `XDG_CONFIG_HOME` only when given). No refusal, answer or list shows a pair or the directory. The directory is tmm's own process's, checked at the door (absolute, an existing directory) and stored canonicalized. The set reads the tasks ONCE, successfully, before the store's lock (an unread listing refuses it, a tmux that SAYS it has no server included, fail closed: a failed listing is never "no tasks" at a door that acts on absence, ruling 297-6 (6): `the tasks could not be read; nothing was set`); in the insert's transaction the name is derived from the id actually allocated, and a task of that name rolls the insert back, named. Own project's session only; `from` is stored by its physical name, as for a message.
  - **The store, v49** (`ensure_wakes_v49`, also a heal floor): three additive columns, `argv_json`, `cwd`, `pairs_json`. `argv_json` present is the ONE fact that a row is a command. Its `body` is `task every-<id>`: no address, never the argument list. Each reader of `body`: `addressed_to` is false for a command row whatever its body, so the card's next wake, the stall nudge and every sender notice take no recipient from it (an argument holding `@dev` names nobody); `named` reads `#N (every 1d: task every-N)`; `tmm wake list` and the Dashboard print `task every-N: <argv>` from the list answer's `argv`, the argument list WHOLE in `tmm wake list` (a message's body keeps its 60-character preview; ruling 297-6 (4)), and the Dashboard shows no `→` for it. An OLDER client shows `task every-N` with no argument list: a named limit. `last_msg` stays empty.
  - **Each occurrence** (`posted::fire_wake` dispatches on `argv_json` to `fire_task`). FIVE words before the claim, in this order, the first that applies being its word (`wakes::task_before_claim`, one place): (1) `skipped: whether its project is up could not be read`; (2) `skipped: its project is not up`; (3) `skipped: whether the previous run is still going could not be read` (`tasks::try_list` failed); (4) `skipped: its previous start was not confirmed (stopping its task clears it)` (the task of its name IN THE PROJECT'S EXACT SESSION is still in its transitional state: its window is a placeholder or a command whose confirmation was lost, never taken for a running command and never overwritten); (5) `skipped: the previous run is still going` (that task runs). A task of its name in ANOTHER session is no previous run: the occurrence goes on to the claim and the start refuses it by its own reason (ruling 297-6 (1)). Then THREE steps: (a) THE CLAIM, guarded as a message's occurrence (pending, a command, due at the time read, that time come), moves the row to its next time with `last_word` `starting` and RETURNS THE WORD IT REPLACED; a cancel committed first wins the occurrence, one committed after it stops every later one; no due time is started twice. (b) THE START: the ONE start path (`tasks::start_in`) with the SCHEDULED policy, which decides from ONE listing read by the reader that says whether it succeeded (`try_list`), in its OWN closed match, and never enters the ordinary match, so the ordinary kill arm and bring-up arm cannot be reached by construction (ruling 297-6 (1)): the listing failed: `the tasks could not be read`; a task of its name in ANOTHER session, running or dead: `a task of its name is in another session`, nothing touched; one in the exact session that runs or is transitional: `the previous run is still going` (a start between the fire's read and this one is not a second run); a dead one there: THAT pane is reused, from the same snapshot; none: a new window in the exact session, never bringing a session up (no `ensure_session`; a session that is gone is `its project is not up`). The stored directory is checked at each start and applied with `-c` to a new window AND to a reused one (`respawn-window -c`). Ordinary starts pass the ordinary policy and behave as before. NAMED LIMIT, under the one-store premise: the instant between the snapshot and the first write. A stored argument list or pair list that no longer parses is not started before any of this: `its stored command could not be read`. (c) THE RESULT, guarded on that due time AND `starting`: `started`; `not started: <closed reason>` when nothing was spawned, the reasons being ONE closed list (`wakes::NOT_STARTED_REASONS`, ruling 297-6 (3)), the whole of it: `its project is not up`; `its directory is gone`; `a task of its name is in another session`; `the previous run is still going`; `the tasks could not be read`; `its stored command could not be read`; `tmux refused the start`; `unconfirmed: the start was issued and its result could not be read`. THE DECIDING EDGE between the last two is the ATTEMPT to respawn the window with the command (`respawned`, set just before it): a failure before it is `not started`, one from it on is `unconfirmed`; never the words of an error. One edge case of that rule, named: the respawn runs under the transitional-id guard, so a guard that refuses (another run id on the window) is `unconfirmed` although nothing was respawned; only a start of `every-<id>` outside its schedule can put another id there, and the ordinary door refuses that name. No tmux error text is stored, listed, pushed or logged: the gateway's log line for a refused start is made by a function of the wake's ID alone (`refused_line`), `[wake] #N: tmux refused the start`; a diagnosis is made by running the command by hand.
  - **A run of skips** is the POSITIVE closed list `is_skip` reads in one place: every skip word of both kinds, `not started: <reason>` for each reason of the one list (the WHOLE word; a lookalike with no reason or an unknown one is not a run word), and `unconfirmed: …`; `posted`, `started` and `starting` are not in it. Its first is said once in the room, `[tmm] wake #N (every 1d: task every-N) <word>`, typed to an agent setter on the notice road (a command addresses nobody, so the setter is never its recipient). The result step decides "first of a run" from the word the claim replaced, so a claim's `starting` neither breaks nor starts a run; a skip after a `starting` left by a gateway stop is a first, so its line is said once more: harmless, named. `N missed` is NOT shown for a command, not even in its word (a closed word carries no count); the list shows its last time and word.
  - **No sweep.** A `starting` left by a gateway stop between the claim and the result STAYS until that schedule's next claim replaces it. `starting` means claimed with no result recorded; it proves neither a start nor a failure, and no age bound is named, because none is backed by a measured bound.
  - **Ends.** Cancel (the setter's or the person's, as for a message) stops future claims and NEVER ends a running task: `tmm task stop every-<id>` stops the run, and the set's answer says so. The setter's removal and the project's deletion end it as they end a repeating message.
  - **Premises, named.** ONE STORE PER TMUX SERVER: the task's name space is one tmux server and its id comes from one store; two stores (two gateways, or `TMM_STATE_DB`) serving one tmux server can derive the same name, and nothing is built for that. A `tmm` binary OLDER than the gateway can still create a task of the reserved form; the two are built and deployed together. A gateway that is down starts nothing (tenet 4).
  - **Pinned by** `projects/store/wakes_task_tests.rs` (the name from the allocated id and the collision's rollback; the claim's guards and the word it replaced; the result once over its own claim; a cancel before and after the claim; v48 to v49), `projects/wakes_task_tests.rs` (each refusal of the set by its words; the collision against the next ids; the pairs' clearing and no pair, directory or sentinel in the list; an address in an argument names nobody, whatever the body; the five words' order with two that apply; the reviewer's three run-rule rows; every reason of the one list a run word and its lookalikes not), `tasks/scheduled_tests.rs` on a private tmux (the reserved name at the ordinary door; no session brought up and the directory refusals; the directory on a new and a reused window; another session's task untouched; a running one not replaced; `unconfirmed` through the `BEFORE_PUBLISH` seam; on the tmux command recorder (`tmux::CALLS`), no kill and no session creation in any case of the scheduled match: the listing failed (one listing, then nothing), another session's task, running, transitional, dead and reused, none with the session gone, none with a new window), `server/hub_rpc/every_task_tests.rs` on a private tmux through `fire_wake` (the door's typed refusals; started once in its directory with its pairs and a second fire of the same due time starting nothing; still going said once; not up bringing nothing up, and an unread up read; unconfirmed, then skipped until `tmm task stop`, then started; a directory gone and a sentinel pair value in no stored word, list or room line (its scope, as it is: those three, through `its directory is gone`); the set refused while tmux has no server; a stored command that no longer parses; a task of its name in another session refused at the start and untouched; the log line's text), `server/connection/task_door_tests.rs` (TCP and forwarded peers refused, the local socket reaches the hub), `tests/concurrent_rpc.rs` (`a_repeating_command_is_refused_to_a_sealed_tcp_login`, both sealed roads) and `tests/wake_every_cli.rs` (the call's argv, directory and pairs; a name, `--session`, `--replace`, `--wake`, no command and an ordinary `--in` refused with nothing sent; the list prints a command's argument list whole). The pre-claim `tasks unread` word and `tmux refused the start` cannot be staged on a real tmux while the up read succeeds: the first is held by the pure decision's row and the fire's call of it by source; the second's log line by `refused_line`'s row and its type (the wake's id alone). Mutants, each caught by its row: the door's guard dropped (local and sealed rows), the ordinary door taking the reserved name, the scheduled start bringing a session up, `-c` dropped on respawn, the other-session and the running arms dropped, the deciding edge dropped, the directory not checked at the start, `starting` read after `running`, a failed tasks read taken as clear, `is_skip` back to "anything but posted", the claim's read-due guard dropped, the result's `starting` guard dropped, the collision unchecked, the pairs stored raw, a duplicate pair accepted, a command row addressed, the list without `argv`, the CLI accepting a name, sending no pairs, an ordinary `--in` accepted; in the app, the recipients read from the shown text and the `→` shown for a command. Round 2 (ruling 297-6): the scheduled start entering the ordinary match, the scheduled listing read as `find` (a failure as none), a transitional task in the exact session reused, the fire counting a task elsewhere as the previous run, `is_skip` back to a prefix, a stored command's parse failure taken as an empty command, the whole argument list cut to 60.
- **See and cancel.** `tmm wake list [--all]` and `tmm wake cancel <id>`. A repeating wake's row says `every 30m` before its setter and `(last 14:00: posted)` after its text. Only the scheduler or the human may cancel, so a teammate cannot drop your reminder by mistake (orchestrator 08:20 A). This is a courtesy rule against mistakes, not a security boundary (orchestrator 09:33): tmm has no per-agent authentication, and every verb (send, board, agent stop/remove, wake cancel) trusts the declared `--agent` / `TMM_AGENT`; the token authenticates the client, not the agent. The UI shows the next wake as one hover row on the addressee's card, `wake 14:30 · builder +2` (`hub_agents.wake`, `wakeLine`), and the Dashboard lists every project's pending wakes, each with its id, so the person cancels one here, adding `--project <session>` for a wake of another project (`tmm wake list --all` prints each wake's session; without it the server answers that no such wake is pending in this project) (board #296, dashboard.md § Scheduled; the page has no Cancel). `tmm wake list` and that list read ONE answer, `projects::wakes::list_answer`: a store that cannot be read makes `tmm wake list` exit non-zero with the server's words, never "no pending wakes". The card's hover row still reads `pending`, which takes an unreadable store for none: named, not this ticket's.
- **When a task ends: `tmm task start <name> --wake [@who] -- <cmd>`.** Most sleeps wait for an end, not a time. The task's pane gets a tmux `pane-died` hook that runs `tmm task wake <name>`. That verb schedules a wake due now, with the body `@who task <name> exited:<code> after <age>; last lines:` followed by the last 15 lines and one closing sentence saying what to do about it — "Continue the work this task was for: read the output and post the result." (board #355: an agent that had ended its turn to wait read a bare "task X exited:0" as news and did not act on it for three hours, the wake delivered the whole time). Measured on tmux 3.6a: the hook fires once per death with `#{pane_dead_status}` or `#{pane_dead_signal}`, and not for a command that `respawn -k` replaces, so no wrapper is needed around the task's command (orchestrator's fallback). The hook's shell command lives in a pane option expanded with `E:`, so no task name or path goes through tmux's command parser; literals are `#`-escaped. The hook carries `TMM_PROJECT`, the starter as `TMM_AGENT`, `XDG_CONFIG_HOME`, and the server the task was started against (`--server` or `TMM_SERVER`), but never the token: tmm reads it from config, as an agent's tmm does. An `@` in the output gets a zero-width space after it, so a log line never addresses anyone. `tmm task stop` clears the hook first, because the one who stopped it knows. Every start sets or clears the hook, so a reused window never keeps an old one. Fail-soft and visible (orchestrator 09:33): with the server down nothing is sent and nothing retries, and the reason is recorded ON the task (`@tmm_wake_err`). `tmm task status`, `list` and `logs` then print `wake not sent: @lead was not woken (…)`. It is not printed into the pane itself because a dead pane's tty is closed: measured on tmux 3.6a, neither a `run-shell` hook's output nor a write to `#{pane_tty}` appears on its screen. Every start of the task clears it, with or without `--wake` (`a_wake_failure_is_recorded_on_the_task_until_it_restarts`). Pinned by `a_wake_task_runs_its_command_once_at_its_own_end` (real tmux: one run for a self-ended task with its status, none for a stopped one, none after a restart without `--wake`) and `a_task_end_wake_says_how_it_ended_and_addresses_only_its_target`.
- **Renames.** Wakes are keyed by the project's session, like the board, and follow a rename in the SAME `set_session` transaction (validator 09:31). That is less surface than keying them by the project id, which would need an id lookup on every wake call. Pinned by `a_wake_follows_two_renames_and_fires_once_into_the_real_pane` (after A → B the list, hover and cancel see it; after A → B → C, firing the id the sleeper held from BEFORE the renames posts once into C's real pane and room). Negative controls: without the move, B lists nothing; firing the pre-rename snapshot fails the test.
- **Pinned by** `a_fired_wake_reaches_its_own_sender_once` (real tmux: an ordinary self-addressed post types nothing, the wake reaches its sender, a second fire types nothing more, one room record), `an_agent_is_never_its_own_reply_target`, `the_sleeper_fires_missed_wakes_once_then_new_ones_on_time`, the store claim/cancel test and the CLI parse tests. Negative controls: dropping the `to_sender` exception, the self-target filter or the claim each fails its test.

## A command for the next idle edge (`--when-idle`, board #45)

Incidents 2026-11-05 07:38 and 2026-11-06 06:25: a `/clear` sent to an agent that was busy, or that a delivery had just started, landed queued in its composer behind an assignment; a person recalled it with Up and Backspace. Checking the pane first does not help: another delivery can start a turn between the check and the command. `tmm send "@x /clear" --when-idle` holds the command on the server instead, as a held row in the one deliveries queue, and the server types it when the agent's turn facts say it is idle. When it is typed and what waits behind it is the delivery's rule, in [hub-composer.md](hub-composer.md).

- **Only a `/command`.** A chat message already waits for a busy agent's turn end, so `--when-idle` on anything else is refused with exit 5, and so is `--when-idle` with `--in`/`--at` (one wait at a time), `--status`, `--re` or an image (each makes the body a message). Nothing is sent.
- **Refused before sending on an older server.** It needs the `command_when_idle` login cap, because an older server ignores the key and types the command at once, into a turn that may be running. A plain `/command` on that server still goes.
- **The answer.** A command typed at once prints `✓ /clear → x` as before. One that waits prints `✓ /clear → x waits for its turn to end — cancel: tmm send --cancel <id>`, one line per agent for `@all`. When it is typed, and what the lines behind a reset wait for (its effect, never a timer), is in hub-composer.md § `--when-idle`.
- **After a message** (board #263). `tmm send` returns when the message and its held rows are recorded, before they are typed. A plain `/command` sent next to the same agent first types that agent's releasable held lines, so the line comes first, as before; a line the agent cannot take yet (a busy queue-mode CLI) stays held behind the command, so a command that must follow it uses `--when-idle`. An interrupt sent straight after a message can drop its line (said once as undelivered), and a stop or restart straight after one finds it held or mid-write (typed once by the next start, or reported once): agent-status.md § A post's answer leaves before its typing.
- **Cancel.** `tmm send --cancel <id>` takes only the id (`12` or `#12`). Only the command's sender or the human may cancel it, the wakes' courtesy rule (above), read from the room line the command was accepted under. The room records the cancel under the canceller; the lines held behind it are offered to the window again at once. A command already typed and still waiting for its effect (a reset, hub-composer.md § `--when-idle`) is cancelled the same way, said as `no longer waiting for it to take effect`. An id that took effect, was cancelled, is a chat line or another project's is refused (`hub_command_cancel`).

- **To yourself: only a context command, only `--when-idle`** (board #67). Owner, 2026-11-07 09:47: "you can also compact your own context"; then the orchestrator measured `tmm send "@orchestrator /compact"` refused (`orchestrator cannot send a command to itself`), with `--when-idle` too, so only a person could compact an agent from the Hub; on 2026-11-27 14:30 the leader, at 65 % context, wrote "a /new sent to myself is refused" and had builder-2 send it instead. The guard stays, for its reason: a command typed now would land in the very turn that sent it. `tmm send "@$TMM_AGENT /compact" --when-idle` (the agent's own name; there is no `@me` alias) passes it: the command is held in the one deliveries queue and typed at the agent's own next idle edge, after the turn that sent it has ended and its final reply is in the room (hub-composer.md § `--when-idle`), and the answer prints the waiting id; an agent that is already idle (a detached script that inherited `TMM_AGENT`) gets it at once, because the server decides on the window's turn facts, never on who called. Only that backend's CONTEXT commands pass, each declared in the backend's own file (`Backend::context_commands`) and only if it runs to completion without a person: claude and codex `/compact` `/clear` (measured with #45; codex's `/new` opens a picker), pi `/compact` `/new` (pi 1.7.0's docs, and typed into this team's pi panes through this path); kiro, omp and kimi declare none until a command is OBSERVED to complete without input on the installed CLI (ruling 67-3: their command lists say what a command does, not that it asks nothing), grok none (not installed), dsh none (its `/new` is app-run). Every other self command is refused with `--when-idle` too (`only its context commands (…) can wait for its own idle edge`), a backend with none by name, and without `--when-idle` the refusal names the form that works. `all` still skips the sender. The decision is `delivery::self_command`, the server's (`hub_command`); `tmm send` passes a self command through. Pinned by `server/self_command_tests.rs` (busy: held, not typed by a competing flush, typed once at the end; idle: typed now; each refusal with its words; the order with lines before and after; after a pi `/new` the next delivery is typed as any is, carrying the room delta since the previous delivery, as after anyone's `/new`) and the four order rows in `projects/delivery/when_idle.rs` (below).

Pinned by `tests/send_when_idle_cli.rs` (the call carries `when_idle`; refused on an older server, nothing sent; the refusals send nothing; cancel carries only the id) and `a_held_command_is_cancelled_once_and_said` (`projects/delivery/when_idle.rs`). Negative control: sending `--when-idle` without the cap check turns the older-server test red.

## The gateway (`tmm gateway`, board #323)

Owner, 2026-10-09: "通过输入 tmm gateway 就可以启动后台的 server…做成 Linux 或 macOS 下的一个后台进程任务". `gateway::start` (`src-tauri/src/gateway/`) is the ONE start path: `tmm gateway start` runs it in the foreground, the `server` binary is a thin alias of it (the dev watcher and existing units launch that name), and the installed service runs `tmm gateway start`.

- **Bare `tmm gateway` = ensure the service is installed and running**; `install` is the same verb with `--replace` available.
- **`tmm setup --host <addr> [--replace]`** (board #216, ruling 216-8: an installing agent edited `config.toml` in a shell, and a config path with a space and an indented `host` line both broke it, validator note 31). The one non-interactive door to the listen address, through the same reader and writer as the wizard (`setup::host_edit`, pure; `run_host`): the address must be an IP address; no `config.toml` → a new file with this host and a token of its own (`Created`; never the token of an exported `TOKEN`, which a first start made with it left out of the file, measured on #216; the machine id is made by the gateway's own first start, as before); a file with no host is an EXISTING install whose address in effect (`0.0.0.0`, `config::DEFAULT_HOST`) is the person's → nothing written, that address and `--replace` named, exit 1 (`Unset`; ruling 216-16 withdrew 216-9's 'no host → set' after validator measured, note 68, a token-only config whose running gateway stayed on 0.0.0.0 while the file and the status said 127.0.0.1); with `--replace` → set at the top level, every other key, table and comment kept (`Set`); the same ADDRESS, in any spelling (both sides parsed: `0:0:0:0:0:0:0:1` is `::1`, ruling 216-14) → nothing written, exit 0 (`Same`); ANOTHER host → nothing written, the file's host named with `--replace`, exit 1 (`Different`); `--replace` → only the host changed (`Replaced`). The token is never printed. An unparsable file stops it before anything is written. Pinned by `setting_the_host_creates_sets_keeps_refuses_or_replaces_and_never_touches_the_token` and, through the real CLI in an isolated root with a space in its path, `setup_host_sets_the_listen_address_with_no_question_and_never_overwrites_another`.
- **First-run setup** (`gateway/setup.rs`; owner: "如果本地没有 TMM 的配置，启动时可以提供配置引导"). `tmm setup` runs it alone; `tmm gateway`, `gateway install` and `gateway start` run it when `config.toml` does not exist yet, in the foreground caller — the installed service (`gateway start --service`) never prompts (it has no terminal), and `status` never does (it reads with `peek_service`). One step, `setup_step`, decides, with ONE read/validate boundary first in every mode (`read_existing`): only a file that does NOT EXIST is a first run; an unreadable file, non-UTF-8 bytes or a file the schema rejects stops the command in a terminal and without one alike — the bytes stay as they are and no token or machine id is created. Its outcome is `Existing` (a valid file: nothing asked), `Proceed` (answered and written), `Cancelled` (EOF, or three invalid answers to one question: nothing written, and `tmm gateway …` exits non-zero with "setup cancelled — nothing was installed or started" — no unit, no start) or `NonInteractiveDefaults` (no terminal, no file: only what any first start does, a token and a machine id, and it says so). It asks the port, the listen address (default `0.0.0.0`, with the two lines "reachable from your phone on this network — the token is the guard, not encryption; use TLS or Tailscale off your LAN" / "127.0.0.1 = this machine only"), the tmux socket (a running server's socket is shown as a hint; empty = tmux's default), whether to keep an existing token (else a new one), and an optional TLS certificate + key (both files must exist). Where a socket or certificate is already set, the prompt says Enter keeps it and `-` clears it. **Paths are saved absolute**: the service runs from another directory, so a relative answer is resolved against the caller's cwd and `~`/`~/…` against HOME at setup time (`~user` is refused); the socket need not exist yet. The answers are written through the ONE schema `Config` reads (`config::validate_file`) by editing the file's own text through `config_door::set_keys` (board #246), the one way every writer changes config.toml: a replaced value keeps its line (the key's spelling, the spacing round `=`, an inline comment, the line ending), an inserted key gets one line where `toml_edit` puts a new key, ending as the file's lines end, a cleared key (`-`) takes only its own line; every other byte stays; the write is a 0600 temp file renamed over the old one. **A parse error never quotes the file** — toml's own message prints the offending line, which may hold the token — only the kind ("not valid TOML" / "a value of the wrong type or out of range") and line and column. Tested over scripted answers (defaults, re-asks, EOF, three strikes, token keep/replace, TLS both-or-neither, relative and `~` paths), on bytes (keys and comments kept, schema rejects, 0600, no temp left, unreadable/non-UTF-8/invalid unchanged in both modes with a dummy secret never echoed), and through the real CLI (`src-tauri/tests/setup_cli.rs`: an isolated root, a fake init system that only logs, a pty): a cancelled `gateway install` writes no config, no unit and makes no native call; an unparsable config stops it the same way and the dummy secret never reaches the terminal; relative TLS answers start `gateway start --service` from `/` on `wss://`.
- **The service** is a launchd LaunchAgent `~/Library/LaunchAgents/cc.voka.tmux-mobile.plist` (the label clawdbjs already ran by hand since #313 — deliberately not the app bundle id `com.tmuxmobile.dev`) or a systemd user unit `~/.config/systemd/user/tmux-mobile-gateway.service` (`Restart=on-failure`, `WantedBy=default.target`). It runs `<absolute tmm> gateway start --service` directly — no shell — with `XDG_CONFIG_HOME` (the config ROOT, the parent of the app's config dir), `HOME` and `PATH` in its environment, and the installing shell's locale: `LANG`, `LC_ALL` and `LC_CTYPE`, each only when set and not empty (board #154; the hand-written plist it replaces set `LANG`, and a gateway started at boot gives every tmux server, shell and agent it forks the environment it has; a service manager whose own environment sets `LC_ALL` overrides a written `LANG` unless the installing shell had `LC_ALL` too, so set it in that shell); never the token. **`--service` loads config.toml ALONE** (`Config::load_service`): a user manager's environment cannot change the service's port, bind, token or TLS, so the service and `status` always read the same thing. The unit is rendered with systemd's quoting (`\`, `"`, `%` specifiers, `$` expansion in ExecStart; `$` stays literal in Environment=); the plist is SERIALISED by the `plist` crate. A newline or NUL in any value is refused. It lives in the user session (launchd `gui/<uid>`, systemd `--user`): on Linux a headless host needs `loginctl enable-linger <user>` for it to start at boot; it is never a root daemon.
- **The unit does not take tmux down with it (`KillMode=process`, board #350).** Found during the #343 host switch, 2026-10-12 08:02, by reading cgroups: the owner's default tmux server and every agent pane were INSIDE `tmux-mobile-dev.service`'s cgroup, because the gateway that ran `tmm project up` was the watcher's child and a forked tmux server inherits its spawner's cgroup; only a hand-made `KillMode=none` drop-in had kept `systemctl --user stop` from killing all of it. The gateway unit has the identical shape — it forks tmux servers, and `pnpm run gateway:update` restarts it after every merge — so with systemd's default `control-group`, the first restart after the gateway became the forker would have lost every session a third time that day (05:51 and 07:12 did, by other hands; this one was found before it fired). The unit therefore renders `KillMode=process`: systemd signals the main process only; children live on. What `process` does NOT promise: it changes only the signal scope when THIS service stops; the children stay in our cgroup, so a user-slice shutdown, logout, or a hand `kill` of the cgroup still takes them. `none` was rejected — it spares the children but kills nothing on stop, so a wedged gateway could never be ended. `systemd-run --user --scope` around the fork would put tmux in a cgroup of its own, so OUR service's stop could never reach it by any KillMode — but that scope still lives under the same user manager and slice, so it is no promise about logout or a slice shutdown either. It was evaluated and rejected for now: a second place that knows about systemd, Linux-only while the forking code is shared with macOS, and it needs the bus from inside the service; one `KillMode=` line covers the restart that actually recurs. **The protection is a fact about the MANAGER, not the file.** Measured on this host (2026-10-12): `systemctl --user daemon-reload` applies a changed `KillMode=` to an already-running unit — same MainPID — so protecting an old unit needs NO restart, and the manager can be asked (`systemctl show -p KillMode`, drop-ins included) before anything is stopped. Every path that would stop a running unit of ours — `install`'s update, `restart` (which `gateway:update` calls), `uninstall` — asks `Sys::stop_allowed` first, and only an effective `process` on a unit the manager plainly reports as RUNNING passes; a manager that reports anything else, or that cannot be read (a failed `show`, a missing field, a transitional state), refuses with the hazard and the way out — not knowing whether it runs is not knowing whether it is protected. A protection that does not take (a `daemon-reload` failure, a drop-in) stops nothing and leaves the new text in place on purpose: the next plain `install` finds the file complete, reloads, reads the manager back, and finishes — the half-done PROTECTION is recovered by the same command, and a `Keep` is never a quiet no-op while the manager is not at `process`. An ordinary Update whose stop fails after the text is loaded is a different, narrower case: the protection is in effect, the old instance runs on with its start-time environment, a later `install` finds nothing to change, and applying the new text is an explicit `tmm gateway restart` once the stop failure is fixed — the error says so. A pre-#350 unit is still ours (same identity; `KillMode` joined the grammar) and `plan` names it `Protect` when the missing line is the only difference: `install` writes, reloads, reads back, and returns `Protected` without a stop; an `Update` on such a unit does the same first and stops only after the manager confirms. `status` reads the manager's value while the unit runs and the file when it does not. launchd has no cgroup kill: never `Protect`, stop always allowed. Pinned on the rendered text, the plan, and a fake manager whose `show` follows the file only on `daemon-reload`; the live cgroup effect is not something a test can measure.
- **A kernel OOM kill inside a pane does not stop the gateway (`OOMPolicy=continue`, board #438).** 2026-10-20 12:00 and 12:53: a global host OOM killed a 49 GB python render running in a tmux pane. The pane's processes are in the gateway unit's cgroup because tmux servers and their panes inherit the cgroup of the process that forked them (`KillMode=process`, #350, only keeps a STOP of the unit from signalling them), and a unit whose `OOMPolicy` is `stop` is stopped when any process in its cgroup is OOM-killed: the gateway was stopped and restarted 8 s later (`Restart=on-failure`) with the same binary; tmux and the agents survived, and the gateway was down for those seconds. The default policy comes from the manager's `DefaultOOMPolicy`, which was `stop` here; it is not a fact about every machine. The unit therefore renders `OOMPolicy=continue` after `KillMode`: the killed process is lost, the gateway stays (it does not make the gateway immune to being the victim itself). The gateway's cgroup accounts every pane's memory by design (39 GB at that time), so a large figure in `systemctl status` is the panes, not the gateway. `OOMPolicy` joined the strict unit grammar, and a unit that lacks `KillMode` and/or `OOMPolicy` (and differs in nothing else) is still ours: `plan` names it `Protect`, `install` writes it, runs `daemon-reload` and reads the manager back, with no stop (measured on this host, systemd 252, 2026-10-20: a reload changes `OOMPolicy` of a RUNNING unit, same MainPID). **The read-back has three answers, never two** (reviewer P1): `Policy(v)`, `Unsupported` and `Unknown`. Only `continue` read back is "in effect". A different value (a drop-in) is an install error naming it; `Unknown` (a failed `systemctl show`, or an answer without the value, on a manager that has the property) is an install error too ("NOT known to be in effect"), and a `Keep` of a running unit with an unreadable policy reloads and fails the same way instead of being a quiet no-op. Both stop nothing, leave the complete file in place, and are finished by the next plain `install`. `Unsupported` is the RUNNING manager's own answer, never the `systemctl` client's version (a client binary can differ from the manager after a package upgrade or downgrade): a successful `systemctl --user show -p OOMPolicy` with no `OOMPolicy` line means the manager does not know the property (systemd before v243), and so does launchd; a failed `show`, or a line with an empty value, is `Unknown`. There the install returns `ProtectedWithoutOom` and says the OOM protection does not exist on that systemd. `OOMPolicy` does not gate `restart` or `uninstall`; only `KillMode` does. `status` prints an `oom` line with the policy as the manager reports it (`OOMPolicy=continue (manager)`; the file's value, labelled as such, when the unit does not run; `unknown (reason)`; `not available (reason)` when the manager has no such property) and warns when the value is not `continue` or is unknown. launchd has no equivalent: a LaunchAgent has no cgroup and no OOM policy, so nothing is rendered there. Pinned on the rendered text (both keys), the plan, a fake manager whose `show` follows the file only on `daemon-reload` (an old unit gains the key with no stop), a drop-in that overrides it, a failed query and an empty answer on a modern manager (refused, warned), and a systemd 237 (accepted, not claimed), and on the words `install` prints.
- **Identity, structurally.** Every verb reads the installed file back. Ours = exactly our shape for this name, by a grammar that refuses anything it does not interpret. A plist is parsed as a structure (XML or binary): only the keys tmm writes (`Label`, `ProgramArguments`, `EnvironmentVariables`, `RunAtLoad`, `KeepAlive`, `StandardOutPath`, `StandardErrorPath` — so `Program`, `WorkingDirectory`, `UserName`, … are not ours), `Label` = the file's name, `ProgramArguments` exactly `[<this tmm>, gateway, start, --service]`, `EnvironmentVariables` only `XDG_CONFIG_HOME`/`HOME`/`PATH`/`LANG`/`LC_ALL`/`LC_CTYPE` with `XDG_CONFIG_HOME` = this root. A unit is read by section: only `[Unit]`, `[Service]`, `[Install]`, each once, each with only the keys tmm writes; identity is the `[Service]` section alone — exactly one `ExecStart="<this tmm>" gateway start --service` and `Environment=` lines in our quoted form, one per key, only `XDG_CONFIG_HOME`/`HOME`/`PATH`/`LANG`/`LC_ALL`/`LC_CTYPE`, with `XDG_CONFIG_HOME` = this root (an `Environment=` in `[Install]` is never identity). Quoting is read back by the renderer's exact inverse: only `\\` and `\"` escapes (plus `%%`, and `$$` in ExecStart) — systemd decodes `\t`, `\n`, `\x…` to other bytes, so any other escape is not ours. Leading or trailing whitespace, a continuation line, a CR, a duplicate key, an `ExecStart` prefix (`-`, `@`, …) or any unknown key → not ours. Only a file that does NOT EXIST is absent; any other read or parse failure is "not ours". Not ours → refused with what it names, never adopted, overwritten or removed (`uninstall`, `restart` and `logs` included). `TMM_GATEWAY_SERVICE` must be a bare file name (no separator, no `..`, no leading `.`/`-`, `.service` on Linux).
- **Native operations are checked** (`service::Sys`, injectable; the tests drive a fake init system). Before installing when ours is not running, the probe must say `None` — a held port, or this machine's gateway answering outside this service (a foreground `start`), refuses before anything is written, because a new instance could only fail and the other answer would mask it. A stop that fails aborts before the file changes, unless the service is confirmed not loaded — and only the init system's explicit answer counts (systemd `LoadState=not-found` or inactive+disabled; launchd's "Could not find service"); a query that fails otherwise is an error, never "stopped". Install, a forced start and `restart` WAIT until OUR instance runs (its pid stable) and the probe says Ours — a 10 s polling budget that counts the probes and queries, not only the sleeps: no poll starts past it, so the wait ends within 10 s plus one poll (a probe is bounded at 1.5 s; the native queries carry no timeout of their own) — and fail with the last reason otherwise; the CLI exits non-zero. Same identity and same bytes and running → nothing at all happens (the pid is kept); same identity, different bytes (a new PATH, a locale the file lacks: a unit or plist written before #154 is still ours, `status` and `restart` treat it as before and it keeps running without a locale until a plain `install` rewrites it) → stop, rewrite, load, wait. `--replace` is the explicit migration of a file of THIS name that is not ours (the #313 hand plist), and it runs BEFORE the port check, because that old service may be the very gateway on the port: copy the old file to a backup name no earlier backup has (`<file>.bak-<ts>-<n>`), stop it (a failed stop changes nothing), THEN wait until the stopped service's own process (its pid, read before the stop) is gone and the port is free. Three budgets, in order, none sharing a clock (board #156, leader's ruling 19): the OBSERVATION before anything is touched has its own 2 s (running out there refuses with nothing stopped); the RELEASE after the stop has READY's full 10 s (running out there means a restore, so time spent reading the manager before the stop never shortens it); then the new instance's readiness has its own 10 s. Each is counted polls, checked before a poll starts; a native query itself has no timeout (board #156. MEASURED on clawdbjs 2026-11-17 11:27: after stopping the old service the port check refused with "is not a WebSocket server", and the restore put the old service back. INFERRED: that the listener was the old process still exiting after `launchctl bootout` returned. CITED (launchctl(1), launchd.plist(5), systemctl(1)): a booted-out job is out of the domain, so KeepAlive cannot restart it; `systemctl --user disable --now` waits for its stop, so on Linux this returns at once), and only then refuse a port still held (the stopped pid named if it is the one that stayed; an unrelated occupant as before), write ours, load, wait. Gone is OBSERVED, never inferred (validator's HOLD at cd382a08; reviewer note 15 and the leader's amended ruling, round 2): the old service's state is established BEFORE anything is unloaded, in one bounded step (`observed`: the install's first read, then reads repeated for up to 2 s; a pid seen in any of them is kept). Still unknown at that bound, the install refuses BEFORE unloading ("could not read whether <name> runs …; nothing was stopped or changed"): nothing was stopped and there is nothing to restore. After the stop the only proof of death is that captured pid seen dead (`Sys.alive`); a pre-stop "not loaded" needs no wait beyond the port; a post-stop "Could not find service" is never used as proof, because `bootout` removes the registration before the process need have exited. A free port alone never proves the process gone. As in the readiness wait, the budget is checked before each poll, so no observation starts past it, and the refusal is the last poll's reason; an Update of our own running service waits the same way before loading the new text; on any failure it stops ours, copies the old file back, loads it and — when it was running — checks it runs again, and reports both errors, keeping the backup, when that restore fails too. `restart` is the only forced restart.
- **`status`** is read-only (`Config::peek_service`: nothing is created, so it never makes a machine look configured) and prints the service state (installed / running pid / not ours) and the local probe's verdict — `answering at <url> (this machine)`, `occupied — <why>`, or `not running` — then the listen address, the config dir and the connect hint; the token only with `--show-token`. Exit 0 only when our gateway answers. A config with NO token never logs in (board #503): nothing can be ours, and an empty-token proof is a bad credential that spent the live gateway's per-IP lockout (3 `Auth failed … invalid proof` per full test run on this host, from `gateway status` on a fresh config in `config_root_cli` and `config_root_service`). Its port is checked by a BIND instead (socket2, no `SO_REUSEADDR`, never listened on, inside the probe's 1.5 s deadline; a hostname is resolved inside the same budget), which opens no connection: free → `not running`, taken or undecidable → `occupied — <url>: port unavailable; no credentials to identify it; not asked`. Linux is measured; macOS is not verified.
- **The probe** (`gateway::probe`) logs in with the server's OWN challenge: it waits for the `server_nonce` greeting (anything else is not our gateway), answers with a fresh client nonce and the v2 HMAC proof, and accepts only a reply sealed under the s2c key — so the token never crosses the wire (an echo server receives a nonce and a proof; validator's fixture), and a plain "authenticated" answer is a forgery, not ours. `Ours` = a sealed answer with our machine id; `Occupied` = everything else that answers, with a CLASSIFIED reason (not a WebSocket, not the protocol, token refused, cannot seal, another machine, a TLS failure, no answer in 1.5 s) — no peer bytes are ever quoted; `None` = connection refused. The address follows the config (a wildcard bind is reached on the matching loopback, a specific address on itself; `wss` when TLS is configured). TLS is verified by rustls's `WebPkiServerVerifier` with the configured certificate as the only trust anchor (signature, validity period, subjectAltName against the dialled address) plus a pin on that leaf; a `CA:TRUE` certificate is reported as needing a leaf certificate. Only `None` means free. A second `gateway start` on a taken port fails and says who holds it.
- **Smoke** (`scripts/gateway-smoke.sh <tmm> [port]`) on a real systemd user manager, under a TEST name unique to the run (`tmux-mobile-gateway-test-<pid>.service`): preflight refuses when it exists or the port is taken; every call is `env -i` with only HOME, PATH, the user bus, the scratch `XDG_CONFIG_HOME` and the test name; the EXIT trap stops the foreground gateway it started and removes the unit ONLY through `tmm gateway uninstall` (the identity check above — a unit that is not this run's is refused and never stopped, and its failed state is not reset); a failed cleanup fails the run, and while a unit remains its scratch root (exe and config) is kept, with the journal and unit as evidence; every check is an assertion. It proves `--service` ignores `PORT=1 HOST=9.9.9.9`, the unit carries the root and no token, the service listens on the scratch port, status sees it, a second install keeps the pid, restart changes it, a second foreground start names the holder, another executable's uninstall is refused and changes nothing, a path-escaping name is refused, uninstall removes it. `scripts/gateway-smoke.test.ts` runs the script itself against a fake user manager and a fake tmm: a competing install is refused and the other unit is never stopped, a foreground-phase failure leaves no foreground gateway, a cleanup whose stop fails exits non-zero and keeps the evidence and the exe.

- **The web UI on the gateway's own port** (`server/dispatch.rs`, `server/ui.rs`; owner: "tmm ui 或类似命令来启动 UI 的 server"). There is no second server: every connection, plain or TLS, goes through ONE door that reads the request head (16 KiB up to the blank line, 5 s) and routes it from the parsed request line and headers — a `…/dl` PATH with a query → the signed download (as before); `Upgrade: websocket` (case-insensitive, a token list) → the WebSocket handshake; any other `GET`/`HEAD` → the static UI; anything else → 400. The handler gets a stream that REPLAYS every byte already read, so the download parser and tungstenite see the request exactly as sent; this replaced the 256-byte peek and the TLS `fill_buf` special case. The UI's source is one rule: `ui_dir` (absolute) when set, else the `dist/` embedded with the `embed-ui` feature (`build.rs` writes a sorted `include_bytes!` table; it fails clearly without `dist/index.html`, and any change under `dist/` rebuilds), else none. A `ui_dir` without a readable `index.html` is an error, never a silent fall back; `ui_info` and every GET resolve through ONE function (`resolve` → File / Missing / Refused), so `index.html` as a directory or as a link out of the root is "no UI" to `tmm ui` and 404 to the browser alike. `build.rs` refuses any symbolic link in `dist/` (a link could embed a file from outside it, or loop). Paths are percent-decoded once; `..`, `.`, empty segments, `\` and NUL are 404; a directory source canonicalises and must stay under its root, so a symlink cannot leave it. The SPA fallback answers navigations only (`Accept` has `text/html`, no extension) and only for a path that does not EXIST — a missing script is 404, and a refused path (a link out of the root, dangling or not) is 404 even when asked as a page. `immutable` only for a name Vite gave a content hash (`assets/<name>-<8 base64url chars>.<ext>`); `public/` files copied under their own names (`assets/icon.svg`, `assets/notify.wav`, …) and `index.html`/`sw.js` are `no-cache` (a test runs the rule over the real `public/assets`); `HEAD` = the same headers, no body. index.html gets `<meta name="tmm-gateway" content="1">` injected into the RESPONSE (the file on disk / in the binary is unchanged, so the PWA precache stays truthful); the page then defaults its address to its own origin (`connection-address.ts`). No token or address is ever in the page or a URL. Every HTML document the door answers (index.html, the navigation fallback, any other `.html` of the source) carries a `Content-Security-Policy`: the apps' policy from `tauri.conf.json` with the hash of each inline script of THAT document in `script-src` (board #238; file-handling.md § Content Security Policy); assets carry none.
- **`tmm ui [--open]`** asks the gateway over the PROBE's own authenticated session (`probe_and_ask`: the challenge login, sealed frames both ways, the configured TLS trust; the request is sent only after the login proved the gateway ours, never on a second connection) the `ui_info` method, which answers from the same source check the requests use. Verdicts: nothing listening → "no gateway is running … start it with: tmm gateway" (exit 2); something else on the port → "not this machine's gateway: <classified reason>" (exit 2); ours without a UI → the reason (no embed-ui and no ui_dir / ui_dir unreadable / no index.html / not absolute; exit 4); an older gateway without `ui_info` → says so (exit 4); ours with a UI → the page URL (`http(s)://<local_url host:port>/`), and `--open` runs `open`/`xdg-open` with that URL as one argument. Nothing is opened in any other case. Tested: sniff classification (query `/dl?` is not a download, case, token lists, bad methods/versions), a head split across 7-byte segments replayed byte-exact, the 16 KiB limit (also within one segment, and frame bytes after the head not counted), traversal/symlink/SPA/404/cache/marker, `ui_info` on the real server's sealed session, an echo gateway asked nothing; smoke from `/` with a copied binary: `embed-ui` serves `/` (marker), assets (bytes = dist), 404 / 200-navigation / traversal 404 / HEAD / POST 400, WS login on the same port, `tmm ui` URL and all three no-UI verdicts; TLS: `https://` page, `/dl` preflight 204 and the probe on one port.
- **First address of a client** (one derivation: `Config::local_url`, which the probe, `tmm ui` and `get_local_config`'s `url` share — wildcard → loopback, IPv6 bracketed, a specific bind on itself, `wss` with both TLS files). A saved address always wins. A gateway-hosted page → its own origin and directory, `<page dir>ws` (board #517, below). The desktop app (not Android) decides the TARGET first (a saved address, else one typed while the config loaded, else `url`) and fills the local token and socket ONLY when that target is the local gateway (`isLocalTarget`), each only when nothing is saved for it and nobody changed it; a saved or typed remote address never gets local values. The auto-filled values remember which address they are for: moved to another server, the ones still untouched are cleared (`dropAutofilled`); what the person typed stays. A history pick first drops the untouched auto values that do not belong to the picked address — the socket included, since history entries carry none — then applies the entry's address and token (`pickHistory`); picking the local gateway keeps its socket, still tracked. `Settings.autofill.mount.test.ts` drives the real Settings with a delayed `get_local_config`: fresh install filled; saved remote with no token, remote typed during the wait, auto-fill then switch to remote, and auto-fill then a remote HISTORY pick never carry the local token/socket (the entry's token stays); a local history pick keeps the socket; Android never asks.
- **The UI under a path prefix** (board #517, owner 2026-11-04: "打开是白屏什么都用不了"). A reverse proxy may serve the gateway's UI under a prefix it strips (the CloudFront secret path: `https://<cf>/<prefix>/…` → the gateway's `/…`), and only the page's own URL knows it. So the built UI names nothing from the origin root: Vite `base: './'` makes every chunk, stylesheet and CSS font page-relative; `index.html`, the manifest, the service worker registration and the public files named in code (`assets/<backend>.svg`, `assets/icon-*.svg`, `assets/notify.wav`, `pwa-192.png`) are written page-relative in the source; a server's catalogue `icon` (`/assets/<name>.svg`, a path under the UI root, unchanged on the wire so an older server still works) is read through `agents.ts::pageAsset`, which converts only that form; any other value falls back to the client's own icon. The hosted default address keeps the page's directory (`wss://<cf>/<prefix>/ws`; the gateway upgrades at any path), and downloads follow it (`httpOriginForWs` keeps the socket's path minus `/ws`; the door accepts a prefix). A proxy forwards `/<prefix>` and `/<prefix>/` alike, and from the first a relative URL resolves at the root, so `index.html`'s FIRST script normalises the entry before anything loads; the gateway cannot (it sees `/` for both), and an edge redirect would be one proxy's fix. Its contract: it runs only in a gateway-hosted (the marker, which `ui.rs::with_marker` injects right after `<head>`) `http:`/`https:` document — never in Vite dev, Tauri, a custom scheme or a file; on `new URL(location.href)` it changes ONLY the pathname, giving a path that ends in neither `/` nor `/index.html` its slash, then `location.replace(u.href)`, so the origin, query and hash are kept and a `//host` path cannot leave the origin. Supported: `/`, a prefix directory with or without its slash (multi-level, dotted: `/tenant.html` is a directory), and an explicit `…/index.html`. Unsupported, stated not guessed: a deep path under the prefix (`/<prefix>/foo`, which the navigation fallback answers) cannot be told from a prefix of that name once the proxy strips it, so it is read as one and its files 404 (the UI makes no such URL), and a prefix whose last segment is `index.html`. CSP: Tauri's codegen (2.5.4, `context.rs` `script:not(:empty)`) hashes every inline script of an HTML asset into its `script-src`; the gateway's own policy for the UI (board #238, file-handling.md § Content Security Policy) allows it by the hash `ui.rs` computes from the served index.html, so a change to it needs no other change. A SAVED same-origin address is kept, never replaced: a browser that saved the old root address (`wss://<cf>/ws`) shows it on the connect screen, and the person sets the page's prefix plus `ws` or removes the saved server. Routing is hash-based, so the page's directory never changes while it runs. Before: index.html loaded `/assets/index-*.js` from the root (the edge's 404) and the page dialled `wss://<cf>` with no path — a white screen, which a check of index.html (200) and the upgrade (101) alone did not see. Pinned by `page-relative.source.test.ts` (no source names a shipped file from the root; the normaliser is the first script, and the REAL script, run in `node:vm`, over the whole entry matrix and the never-run entries; the manifest's scope), `vite-config.test.ts` (`base`), `connection-address.test.ts` (a prefix, a deeper one, `index.html`, the root, dev) and `agents.server.test.ts` (a served icon, and only its wire form).

- **The desktop app reuses the gateway** (`lib.rs::run`, 323-app). At start, before the window, it loads `Config::load` (the app keeps its environment-aware load; the service's `load_service` is file-only, so the two agree on the file and differ only where the app's process environment overrides HOST/PORT/TOKEN/TLS/socket) and runs `gateway::probe` ONCE, bounded at 1.5 s. `Ours` → the gateway is reused and no in-process server starts; `None` → the embedded server starts through `gateway::start_ready`, and is reported `starting` until the listener is bound and TLS loaded (`start_with_socket_ready` sends `ready` right before the first accept), then `embedded`; an error before or after is `failed` with our own error; `Occupied` → nothing starts, the reason is the probe's classified text. No re-probe: if a reused gateway dies the app reconnects like any client and does not start a server (no central node). The mode is a small state machine keyed by a start generation (`advance_mode`, pure, tested): within a generation `embedded` applies only over `starting` and `failed` is terminal, so a ready signal whose task runs after the failure was written never revives the mode (review P1-a). Each APPLIED transition mints a `seq` in the same lock and is emitted as `server_mode_changed` while the lock is held, so publication order is seq order; `server_mode` (a Tauri command, `null` off the desktop) answers the same snapshot shape `{mode, url, reason?, gen, seq}`. The frontend's `localServer` (`server-mode.svelte.ts`) subscribes ONCE and reads once, and both go through `newerMode`, which keeps only a strictly newer `seq` — an old read landing late, or an old event landing after a newer read, never moves it back (review). No polling. The rail's server card shows it as a **This computer** line (labelled as this machine, not the connection, so it reads the same whatever server is connected — `localServerLine`; `starting` and `embedded`/`gateway` are achromatic, `occupied` warn, `failed` danger), and the connect card shows it when there is no server (occupied / failed), since there is no rail then; both follow a transition without reopening. An OPEN hover card re-reads its getter (`hoverCard.show(…, live)`), so it changes with the state too. The first stderr line is the start decision (`decision starting at …`); only `… (listening)` and a real listener prove the embedded server is up. `build:mac` is `tauri build --features embed-ui`. Tauri copies EVERY `[[bin]]` of the crate into `Contents/MacOS/` (`tmux-mobile`, `server`, `tmm`), so the app already carries `tmm`; `embed-ui` makes its gateway serve the web UI (`beforeBuildCommand` builds `dist/` first). A `bundle.externalBin` named `tmm` was tried and is wrong: the crate's own `tmm` bin overwrites it (measured on clawdbjs — the bundled file's hash was the bin's, not the sidecar's). Installation for users: [INSTALL.md](../../../INSTALL.md).
  Accepted on clawdbjs (macOS 27.0.1, arm64, 2026-10-09) with an ISOLATED variant: the same tree built with bundle id `com.tmuxmobile.test323` / product `TmuxMobileTest323` (its own WebView store, so the owner's saved `:9899` server was never seen), `XDG_CONFIG_HOME` passed explicitly to the binaries with `env -i` (never through Finder or `launchctl setenv`), port 19977 bound to 127.0.0.1, its own tmux socket. No gateway → `embedded … (listening)` and the APP pid held 19977; quit → port free. `Contents/MacOS/tmm gateway start --service` → the app said `gateway at ws://127.0.0.1:19977`, the only listener was the gateway's pid, the app held none; through `ssh -L` the gateway served the page (with the `tmm-gateway` marker), its hashed asset and a 101 WebSocket upgrade; quitting the app left the gateway answering. The owner's launchd agent (`cc.voka.tmux-mobile`, pid 79095, `*:9899`) and checkout were the same before and after. The release-id DMG was built but not launched (launching it would open the owner's WebView store).

## Server side — where each verb's design lives

`hub_*` RPCs in `src-tauri/src/server/hub_rpc.rs`, dispatched by prefix in
`connection.rs`. The room is `proj:<session>` in state.db's `hub_msgs`
(`projects/rooms.rs`, board #107); a room is implicit — it exists exactly when
it has messages. Mobile has no projects store, so every `hub_*` method answers
method-not-found there (`tmm` maps it to exit 4).

The rules behind each surface live next to their design, not here:

| surface | design doc |
|---|---|
| chat store, feed, paging, drafts, images | [hub-feed.md](hub-feed.md) |
| delivery, receipts, status derivation, vitals, activity log | [agent-status.md](agent-status.md) |
| recipients, `/commands`, the palette, interrupt | [hub-composer.md](hub-composer.md) |
| the task board (`hub_board_*`, `tmm board`) | [board.md](board.md) |
| asks (`hub_ask*`, `tmm ask`) | [asks.md](asks.md) |
| project page (`page_*`, `tmm dashboard publish\|unpublish`) | [dashboard.md § The project page](dashboard.md#the-project-page-board-111) |
| spawn, isolated homes, registry, per-backend knowledge, AGENTS.md | [agents-overview.md](agents-overview.md) |
| project lifecycle, restart/resume | [projects.md](projects.md) |

**A mention nobody received is noted, not failed** (board #367's sibling,
#347, 2026-10-15). `tmm send` exits 0 and prints, once per unreached name on stderr, from the
`offline` rows the server's answer carries:
`note: @name is not online (stopped|unknown) — it was not typed to anyone's
pane and nothing is queued for it`, or — when tmux itself could not be asked
— `note: @name was not typed to anyone's pane — tmux could not be asked
whether it is online; nothing is queued for it` (`unchecked`: **not being able
to check is not the same as having stopped**, and the CLI will not say
`stopped` for it). The same FACTS reach three readers in three wordings — the
room row (`[tmm] offline <name> — …`), this stderr note, and the one line
typed into the sender's pane — so do not match on any of them as if they
were one string; `--output json` carries the structured rows
(`{name, why}`) instead. Exit 0 because the message IS in the room: being
told is not a failure, and there is no retry and no queue to promise — the
design and the three words are in
[hub-composer.md](hub-composer.md#a-mention-nobody-received-is-said-board-347-2026-10-15).

## CLI/UI parity

Every agent and project verb is reachable from both the chat UI and `tmm` —
the CLI is not a subset (owner: "所有的 Agent 也可以通过 TMM 命令直接交互所有
的操作"), because an agent that can only be managed by a human cannot manage
a teammate:

| | CLI | UI |
|---|---|---|
| Agent | `tmm agent interrupt\|stop\|restart\|remove <name>` | roster card/context menu: Watch / Interrupt / Restart / Stop / Remove |
| Fork | `tmm agent fork <name> [--as <new>]` | agent card/context menu: Fork (zh 复制一个), running agents only, one tap (#383) |
| Backend readiness | `tmm agent backends [--test kiro] [--output json]`: since #202 a summary line (`4 of 8 ready. Next: test kiro; install grok, dsh. Not verified: omp.`) and one line per backend, `name  state · installed <v> · <basis or the one next step>` | Agents page, Backends section: Refresh, and kiro's Test (phase 2 of #492; the states and next steps, #203) |
| What a backend reads | `tmm agent backends --files <backend> [--output json]` | the editor card's presence-only list of files and variables (#203) |
| A backend's key | `tmm agent backends settings <backend>`, `set <backend> <NAME>` (stdin), `unset <backend> <NAME>` | the harness card's Settings block: Set / Replace / Remove (#207; agents-overview.md § A backend's key set in the app) |
| Model catalogue | `tmm agent backends --models [--output json]` | the agent editor's Model field: its list, the empty field's "default: <id>" label, and Retry (#511) |
| Input mode | `tmm agent mode <name> queue\|steer` | kiro card context menu: Switch to Steer / Switch to Queue (#271) |
| Engine | `tmm agent engine <name> v2\|v3 --yes` | none yet: a card control is #255 (#226) |
| Runtime team | `tmm agent team <name> <team\|->` | drag the card onto a team (mouse/pen); card menu: Move to team t / Leave team t (#384) |
| CLI command | `tmm send "@name /compact"` (`@all` = everyone else) | composer: `@name /compact` (#274, one rule: `address::slash_command` ⇄ `slashCommand`) |
| Project | `tmm project up\|down\|archive\|unarchive\|delete <session>` | header: Open / Close / Delete (archive is the list's own action); recycle bin: Restore (#415) |
| Reboot restore | `tmm project restore [--run\|--abandon]` | none: an operator's door; the project room carries each restore's line (#422 round 4, projects.md § the manual doors) |
| Board hand-off | `tmm board assign <id> <name\|->` | Board detail: the assignee picker (its first row clears it) |
| Skill | `tmm skills list\|load <name>` (root, SKILL.md, the other files' paths) | Agents > Skills: the list and the skill editor's file preview (#418) |

**`tmm board assign` (board #367, 2026-10-15).** Found reassigning #363–#366
away from an agent that had been removed: `take` claims an issue for the
CALLER and `--assignee` only works at creation, so the one thing an
orchestrator does all day — move an open issue to another agent — existed in
the UI and nowhere else. The verb is the picker's own save, `hub_board_save`,
and that save is also the hand-off: an assignment DISPATCHES (the UI's rule
since board #11), and since board #377 the SERVER does it — one `@name` line
through the one delivery carrier, so the agent is actually woken instead of
silently gaining a label. The verb asks for it (`dispatch: true`) and carries
no brief of its own; the text, the room record and the delivery are the same
whichever surface asked (see
[board.md](board.md#an-assignment-is-handed-over-by-the-server-once-board-377-2026-10-15)).
The line is the owner's hand-off, not a pointer: who assigned it, the ENTIRE
title and body, the note thread under a 1200-character budget (a cut points to
`tmm board show <id>`), and `tmm board take <id>` last. A name is checked at
the door against the project's managed agents (plus `human`, who reads the
board) because an assignment to a typo looks exactly like a success, and `-` is
the one spelling of "nobody" — a shell cannot pass an empty argument
comfortably, and it is the picker's first row. The record is the server's too:
every assignee CHANGE posts one `[tmm] assigned <name> — board #N <title>` room
line (`unassigned <who-lost-it>` when cleared), from whichever surface saved
it, which is how the status moves have always read. `tmm board add --assignee`
is the same door: the issue is filed and handed over in one request (it used to
write only a label).

Four things the reviews made explicit, and where they live now. The quoted words
in the line — title, body, notes, who — are DE-ADDRESSED first
(`address::unaddressed`, the same `@` → `＠` rule a reply's quote has used
since #290): a title like "修复 @all 的投递" would otherwise have typed a
hand-off meant for one agent into every pane, because `mention_names` reads
the whole body and cannot tell our words from the ones we quoted — the
assignee is the only address in that line, and the stored issue is untouched.
That rule is applied where the line is written, in the server's
`board_assign_brief`, and the assignee itself is validated at the save door
(`""`, `human`, or ONE valid name; `all` and `dev @all` are refused with
nothing saved). Second, the answer: the save is committed before the telling,
so how the telling went comes back as `dispatch: sent | offline | failed` and
is read, not guessed. `tmm` prints the saved line first; `failed` then exits
non-zero ("`#N` IS assigned to `<name>` on the board, but `<name>` was not
told"), and `offline` is a note on stderr in `tmm send`'s words (#347), exit 0,
because the assignment is on the board. That holds for `add --assignee` as for
`assign`. The old two-request world needed an "unconfirmed" report when the
second answer was lost; there is one request now, so a lost answer is just a
failed command: no `✓`, non-zero, and the save may or may not have landed. The
recovery is unchanged and is the contract: **naming the assignee again
re-sends the hand-off** (the server hands the issue over whenever a flagged
save names an assignee, changed or not), at the cost of a possible duplicate,
which `tmm log --grep "board #N"` lets the operator check first. No
exactly-once is claimed anywhere. Third, compatibility: the verb reads
`board_dispatch` in the server's login answer BEFORE it sends the save and, on
a server that lacks it, exits (code 4, like any method the server does not
have) with "update the server to assign. Nothing was saved." — a gateway older
than the `tmm` that runs against it would otherwise store a label and print a
success. An older `tmm` against this server sends no flag and posts its own
brief, which is exactly one hand-off. The CLI is tested against a fake server
(`tests/board_assign_cli.rs`): one save and no post of its own, the save
carrying the assignee, `who` and the flag, a server without the capability
refused with the save never sent (and `add` without an assignee unaffected),
`add --assignee` in one save, a lost answer exiting non-zero without a `✓`, a
failed hand-off saved-but-not-told with a non-zero exit, a failed save
changing nothing, an unknown name writing nothing, `-` saving without checking
a name, an absent assignee said on stderr for both entry points, and a re-run
with the SAME assignee still sending the save — that last one guards the
recovery contract from being quietly turned into a skip. A fake server is the
right test because the `-` that never reached the argument parser proved that
string tests of the helpers do not hold this verb.

`remove` is the eject button next to stop's pause button: it kills the window,
DROPS THE SLOT (so `up` never recreates it) and deletes the isolated home (so
`is_managed_in` stops recognising it). `delete` is archive's irreversible
sibling: it closes the session, removes every `<path>/.tmm/agents/<name>/` the
app created, and forgets the row (slots cascade; the Board's issues go with a
permanent delete, board #41). The homes are the DIRECTORY's, so while another
project (archived ones count) declares the same directory, or its path cannot
be resolved, delete keeps them and answers `agent_homes_kept_for:
[{project, reason}]` (`declared` | `unresolved`), which the CLI prints, and
`agent_homes_error` / `agent_homes_left_in` when not everything could be
removed (board
#415: a stale probe project on this repository's own path would have deleted
every live agent's home; the decision and the claim are one store section,
see projects.md). `unarchive` is the recycle bin's restore: `project_archive`
with `archived: false`, no `down`, nothing deleted (`project_archive_cli.rs`). Two things both verbs leave alone on purpose:
**your files** — we only ever delete inside `.tmm/agents/` — and **the chat
history**, because the room is the record. In the chat UI, delete is a recycle
bin, not destruction (hub-feed.md); the raw CLI keeps the sharper verbs as-is.

## Verified

Against the live server: `project list` (6 projects, ● markers), `send` →
`log` roundtrip (message in `proj:tmux` with ts cursor working), `--output
json` on all reads. Dead server → exit 2 in 21ms; wrong token → exit 3.
Unit tests: derivation table (9 cases), hub dispatch (4 cases), all in
`cargo test --lib`.

`tmm task`, end to end against the real binary: a task started in the current
session reports `running`, then `exited:7` with the code from
`pane_dead_status`; `logs --limit 3` and `logs --grep error` both return
bounded, already-rendered text; `stop` on a process trapping INT and TERM
escalates and reports `killed:kill` with `exit_code: null`; `rm` on a running
task exits 5, `start` on a taken name exits 5, `status` on an unknown task
prints `missing` and exits 4. Scope: global `remain-on-exit` still `off`,
session-level unset, a sibling window still auto-closes. `-- printf %s|%s|%s
--release --limit -f` reached the command verbatim, proving flags after `--`
never touch the parser. With `TMUX`/`TMUX_PANE` unset the task lands in
`tmm-tasks` and stays fully operable from outside tmux. 13 unit tests cover the
pure helpers (quoting, row parsing incl. signal vs status, bounded tail, grep,
dead-marker strip, name validation, ages).
