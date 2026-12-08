# Login: from one fixed token to per-device credentials (board #218, design note)

Source: @human 2026-12-08 05:57 (a rotating key instead of one fixed key, in
the style of KiroCrew's refreshed short-lived token; "evaluate the workload").
This note is an ASSESSMENT. Nothing is built without the owner's word.

## 0. The plan in the owner's terms (06:14, #218 note 6)

He asked for no fixed token at all, only temporary credentials that are
refreshed. The plan gives:
- nothing fixed is shown or typed: a pairing code lives 10 minutes and is
  used once;
- each device's secret changes daily;
- an idle device expires;
- the fixed token ends at the cutoff;
- recovery is `tmm` on the host, which mints a new pairing code.

It comes in TWO stages of one plan, both wanted:
- **stage 1:** no fixed token, per-device credentials, revocation;
- **stage 2:** daily rotation. Its estimate comes after a device
  measurement.
Written on main 7013b662; revised for the reviewer's design reads (#218 notes 2, 3, 7), the owner's 06:14 words (note 6) and ruling 218-2. Each claim is marked **measured** (read in the code
or by the leader before filing, #218), **cited** (KiroCrew's spec, as the
leader read it on #218) or **inferred**. Every effort figure is an estimate.

## 1. Threat model

**How the gateway is reached today** (measured: websocket-server.md § Two
transports, § The lockout key; config.md):

| route | who reaches it | what protects the token on the wire |
|---|---|---|
| LAN, `host = 0.0.0.0` | anyone on the network | E2E (HMAC proof, the token never sent), or nothing for the plain login over `ws://` |
| reverse proxy (CloudFront → Caddy → SSH tunnel → `127.0.0.1:9899`) | the internet | TLS to the edge, then E2E on top |
| SSH tunnel itself (`127.0.0.1` on this host) | every local program that opens TCP | same as LAN |
| local socket `<config>/sock/gateway.sock` | this uid only (SO_PEERCRED) | not needed: that uid can read config.toml anyway |

**What an attacker gets today, and what a per-device, refreshed scheme changes:**

| attacker has | today (measured) | with this design (inferred) |
|---|---|---|
| (a) nothing, only the route | 5 guesses per minute per address, then refused for the rest of the minute; a GENERATED token is a UUID v4 (~122 bits): not guessable online. A person-chosen `TOKEN` env value may be weak and is guessable. | Credentials are 256-bit random and never person-chosen: same online picture, and the weak-token case is gone. |
| (b) a recorded connection | **plain login**: the token in clear text over `ws://`. **E2E login**: nonces and an HMAC proof. That is an offline test for guesses, which is harmless for a UUID and fatal for a weak `TOKEN` (inferred). | Plain login over TCP without TLS refused (owner decision 4); an E2E record holds a proof under a 256-bit secret, with nothing to guess. |
| (c) a leaked token (a screenshot of the QR, a backup of config.toml, a copied link) | full control of every terminal and agent, for ever; the only revocation changes the token for every device | a pairing code is single-use and dies in 10 minutes; a leaked device credential is revoked alone, and a replayed old refresh credential revokes its device (theft detection) |
| (d) a lost phone | its localStorage holds the shared token: same as (c) | `tmm gateway devices revoke <phone>` (or Settings) ends that device and its live connections; the others keep working |

**Not closed:** a recorded `ws://` session whose secret leaks LATER. All
session keys are HKDF(secret, the two nonces), and the nonces travel in clear
(measured: `wire.rs`, review #218 P2-E). Whoever recorded the traffic and later
obtains one secret can read that session, and follow a rotation chain to
every later secret without logging in, so replay detection never fires. TLS
covers the proxy route. An ephemeral ECDH in v3 would close it (decision 7).
**Not closed by any token scheme:** a device that is compromised while in use
(it refreshes legitimately until revoked), a compromised gateway host or this
uid, code running inside the client's WebView, and a pairing link phished
within its 10 minutes. The owner's stated worry, brute force, is not a
practical attack on a GENERATED token (measured: 122 bits at 5 per minute per
address). The real exposures are (b) with the plain login or a weak `TOKEN`,
(c) and (d).

## 2. The design, in this product's terms

**Pairing (admitting a device).** `tmm gateway pair [--name <device>]`
mints a pairing code: 128 random bits, single use, 10 minutes, stored hashed
in state.db. The connection link and its QR carry `pair=<code>` in place of
`token=`. An authenticated session can mint one too (Settings → Devices → Add
device), so a phone can admit a laptop (cited: KiroCrew's "an existing session
can mint a link for another device"). Redeeming it is an E2E login whose
proof uses the code, under a new `auth` kind. Inside the encrypted channel
the server answers with `{device_id, secret}`. The secret is 256 random bits
and is never shown again.

**Lineage** (review P1-B): each device row records `admitted_by` (a device
id, or `host` for `tmm` on the gateway's machine) and `how` (`pair` or
`token`), and the list shows both. Revoking a device shows the devices it
admitted and offers to revoke them with it (`--with-admitted`). Every
enrolment, and every clone revocation, posts a server-wide notice naming the
device, how it came in and who admitted it. These notices have no room of
their own, so they depend on the one server-wide notice path that #211
defines (review P2-M). Whether a paired device may admit or revoke others at
all, or only `tmm` on the host, is decision 8. Without such a limit a stolen
phone, before it is revoked, can enrol a laptop and revoke the owner's other
devices.

**Per-device credential.**
- *Server:* a state.db table `devices(id, name, machine_id, admitted_by,
  how, created_at, last_seen_at, last_peer, gen, used_gen, revoked_at)`. The
  secret of generation `g` is DERIVED, never stored:
  `HMAC(K_device, device_id ‖ g)`. So the server can recompute and resend any
  generation it still accepts. state.db holds ids, generations and counters
  only (review P1-J): it is the file this team copies before every migration
  and deploy, so it must not hold anything that derives a credential.
- *Keyed by machine* (review P2-G): a saved entry is one MACHINE with several
  addresses (websocket-client.md, the registry), so the credential belongs to
  the machine id. `server_nonce` carries the machine id (S2), and the client
  picks the credential before it computes the proof. Otherwise an address
  that now answers as another machine would burn lockout attempts.
- *Clients:* the Android app, the desktop app and a browser/PWA all keep a
  saved server's token in WebView localStorage today (measured:
  `Settings.svelte`, `currentConnection(localStorage)`). The credential
  replaces the token in the same saved-server entry, so there is one place
  per client and no new storage mechanism. Android's keystore and the macOS
  keychain would be stronger; they are a named limit here and could be a
  later slice.

**Short-lived, refreshed (rotation, S5; review P1-A).** The WebSocket
connection is the session, so no access token is needed on the socket. The
device's secret rotates BY AGE, at most once a day, never at every login: a
flapping phone must not multiply the risk below. The rules:
- the server offers generation `g+1` inside the encrypted channel;
- it keeps accepting `g` until a LATER login proves `g+1` (`used_gen`
  advances). The grace ends by use, not by a clock;
- a login with `g` after `g+1` was used is a clone: the device is revoked,
  and the log and an alert say so.

| state on the server | the client logs in with | result |
|---|---|---|
| `gen=g`, nothing offered | `g` | ok; offer `g+1` if `g` is a day old |
| offered `g+1`, not yet used | `g` (the ack or the write was lost) | ok; offer `g+1` again (derived, so it is the same) |
| offered `g+1`, not yet used | `g+1` | ok; `used_gen = g+1`; `g` is now dead |
| `used_gen = g+1` | `g` | clone: revoke, alert |
| a gateway restart at any point | either | the same rows: the counters are in state.db, the key in config.toml |
| a phone restored from a backup of an older generation | an older `g` | clone (decision 6 tells the owner what then) |

Before S5 is estimated, a DEVICE measurement is needed. Write a secret, ack
it, kill the app at 1 s, 10 s and 60 s, reopen, and read which secret is on
disk, on Android WebView, WKWebView and a browser. The reviewer cites
Chromium committing DOM storage late (issues.chromium.org/issues/41172838);
not measured here. Ending the grace by use NARROWS the window to the flush delay after one
daily rotation; it does not close it (review P2-K). `g+1` can be used from
memory seconds after it is offered, for example by a reconnect, and then the
app is killed before the write lands: the disk has `g`, the server has
`used_gen = g+1`, and the owner's phone reads as a clone. So the table depends
on one client rule: **the credential is read from storage at every login,
never held in memory past the login that stored it.** The window that remains
is a use from memory right after the offer. The candidate fix is a durable
native write in the two apps (Android, the Mac app). The device measurement
stays the gate of stage 2.

**Across a reconnect, a long sleep, a gateway restart.** A reconnect logs in
with the stored secret. After a long sleep the secret is still valid until
the device's idle expiry (owner decision 1; recommended 30 days without a
login). A gateway restart loses nothing: the table is in state.db (cited:
KiroCrew persists its signing key and revocation state for the same reason).

**Revocation, CLI/UI parity (AGENTS.md non-negotiable 14).**
`tmm gateway devices` lists name, how it came in, admitted by, created, last
seen and last address.
`tmm gateway devices revoke <id>|--all` closes that device's live
connections at once. The RPCs `devices_list`, `devices_revoke` and
`devices_pair` sit under cap `devices`; Settings → Devices has the same three
actions.

**E2E without a shared token.** HKDF's input key material becomes the
device secret (or the pairing code), and the salt stays the two nonces. The
client sends `device_id` in clear with its nonce, so the server knows which
secret to derive from. This is handshake v3; v2 stays for token logins while
they are allowed (measured: v1/v2 are negotiated per login,
websocket-rpc.md).

**The HTTP side.** Today the signed URLs are keyed from the token: `/dl`
uses an HMAC under the token, the upload door `HMAC(token,
"tmm-upload-v1")`, the page/preview door `HMAC(token, "tmm-dl-scope-v1")`
(measured: websocket-rpc.md). They become HMACs under ONE server key `K`: 32 random bytes in
**config.toml** (0600, made at first start). That is where the token lives
today, already the store of a secret, so no new store is added. It is not in
state.db, which is copied (review P1-J; this answers P2-H). Each purpose gets
a labelled subkey, as `wire.rs` does for v2: `K_device = HMAC(K,
"tmm-device-v1")` derives device secrets, and `K_dl`, `K_upload` and
`K_scope` sign the three doors. A device secret and a URL signature never
share a key. The
URLs keep their short lives (60 s, 4 h, 15 min) and need no client
credential. Named limit: a revoked device's URLs live on to their expiry, at
most 4 h; `revoke --all` and `rotate-token` rotate the key, which ends them
all (and every device generation) at once. A copy of config.toml is,
as today, a copy of every credential. The UI files and the PWA shell
stay unauthenticated, as today.

**tmm on the local socket.** It is admitted by the peer's uid, which is
already a checked fact (measured: "a process that can open the socket can
read config.toml beside it"). The login there needs no secret; tmm stops
sending the token. A `tmm` on TCP (`--server` or `TMM_SERVER`, which reach
`127.0.0.1:<port>` and so any local program's port too, tmm-cli.md; review
P2-I) and a remote `tmm` pair like any device. `tmm setup --pair <link>`
stores the credential in its config. After the cutoff an explicit-TCP `tmm`
without one is refused like any other client.

**The plain login** sends the secret itself. With per-device secrets it is
refused for TCP peers unless the connection is TLS or loopback (owner
decision 4). Its only users are browsers on a non-secure `http://` origin
with no Web Crypto (measured); they use the app, or https.

## 3. Compatibility and migration

- **Before login the server says what it accepts.** The `server_nonce`
  message gains `auth: ["token", "device", "pair"]`; an old server sends
  none. A new client with only a device credential against an old server
  says "this server needs an update" and keeps the token, if it still has
  one, to fall back on.
- **An installed APK or Mac app that knows only the token** keeps working
  while token logins are allowed (`token_login = true`, the default during
  migration). The gateway's `tmm gateway status` lists devices still on the
  token.
- **Saved servers migrate themselves, from a FRESH token** (review P1-C).
  Migration starts after S0's `rotate-token`, so a token leaked earlier
  enrols nothing. A new client that logs in with the token on a server
  announcing `devices` enrols at once (`device_enrol {name}` inside E2E,
  `how = token`), stores the credential in that entry, and keeps the token
  there until the cutoff. The owner does nothing per device beyond updating
  the app.
- **The cutoff** is the owner's switch (`token_login = false`), and its
  procedure is: review `tmm gateway devices`, revoke what you do not
  recognise (every `how = token` row is listed as such), then cut. After it
  the token is accepted only on the local socket, where it is not needed.
- **Way back:** set `token_login = true` again. A downgraded server ignores
  the devices table, and clients still hold the token until the cutoff.

## 4. A cheap first step, separately shippable

**S0 is the first step of the migration, not a deliverable of its own**
(#218 note 6). It is `tmm gateway rotate-token` plus a weak-token warning, so
that migration starts from a fresh token (P1-C). The facts it is built on
(measured by the reviewer in source, #218 P2-D):
- the server takes the token once at start (`server::start(…, token)`) and
  nothing rereads it, so `rotate-token` writes a new UUID to config.toml and
  RESTARTS the gateway. It prints the new link and QR FIRST, and restarts
  only on confirm (review P2-L): a person who runs it in a pane watched
  through the app loses that view at the restart. The restart ends every
  connection logged in under the old token, which is what makes it a
  revocation;
- `TOKEN` in the environment wins over config.toml, so with `TOKEN` set
  `rotate-token` refuses and says why;
- **tmm after a rotation (choice):** the local socket stops asking for a
  token in S0 itself, since its uid gate already admits the caller
  (measured: `admit_local`). So a `tmm` process that outlives the rotation
  (it read the token once at start; inferred, not measured) keeps working on
  the socket. A `tmm` on explicit TCP rereads config.toml after an auth
  rejection and retries once.

The warning is testable: any token that is not the generated UUID form, or
is shorter than 32 characters, prints a warning at start and in `tmm gateway
status`. It warns instead of refusing, so an update never locks out an
existing setup.

The other two candidates:
- *Refusing the plain login for remote non-TLS peers* is a real gain, but it
  can cut off a browser on LAN `http://`, so it is decision 4, not S0.
- *A longer lockout with back-off* changes nothing for a generated token
  (measured: 122 bits) and can only hurt the owner's own devices behind one
  address.

## 5. Slices, blocking edges, effort (estimates)

| slice | content | build | verify | owner devices | blocked by |
|---|---|---|---|---|---|
| S0 | rotate-token (config write + restart), the `TOKEN` refusal, weak-token warning, docs | 1–1.5 d | 0.5 d | rescan once | — |
| S1 | one server signing key for `/dl`, `/up`, the scope/page doors | 1 d | 0.5 d | — | — |
| S2 | `auth` list and machine id in `server_nonce`; client reads both | 0.5–1 d | 0.5 d | — | — |
| S3 | devices table with lineage, pairing codes, enrolment alerts, E2E v3 device login, `tmm gateway pair/devices/revoke`, `tmm setup --pair`, RPCs + cap | 3.5–4.5 d | 1.5 d | — | S1, S2 |
| S4 | client: `pair=` links and QR, the credential in the saved entry, auto-enrol from the token, Settings → Devices | 3–4 d | 1.5 d | Android, Mac, browser: 0.5 d | S3 |
| S5 | rotation by age, the state table, grace ended by use, clone revokes | not estimated until the device measurement | — | kill-at-1/10/60 s on three clients: 0.5 d | S4, the measurement |
| S6 | local socket by uid only; the plain-login policy; the `token_login` cutoff switch | 1–1.5 d | 1 d | old APK still connects until cutoff | S4 |

**Two stages of one plan** (the owner's 06:14 words):
1. **Stage 1 = S0 (the migration's first step) + S1–S4 + S6:** no fixed
   token, per-device credentials, revocation, pairing codes. Estimate:
   10.5–14 builder days and about 5.5 verification days, about 1 day more if
   decision 7 (ECDH) is taken. Still open after it: a copied device secret
   works until it is revoked or expires idle.
2. **Stage 2 = S5:** daily rotation, the state table, clone revocation. This
   is the owner's goal. It is not estimated until the device measurement
   (about 0.5 day on the owner's devices), because of the window above.

**Total (estimate), restated:** stage 1 is 10.5–15 builder days and about 5.5
verification days, including the ECDH option. Stage 2 is estimated after its
measurement.

**Risks that could double it:**
- **The registry:** a saved entry is one machine with several addresses,
  and its machine id is recorded only after auth today (websocket-client.md;
  review P2-G). S2 moves the id before the proof; anything in the failover
  code that assumes "after auth" moves with it.
- **Shared localStorage:** two connections from one WebView (split screen,
  tabs) during a rotation; the state table tolerates it because derived
  generations repeat, but it needs its rows.
- **Android:** WebView localStorage and the app's auto-backup could copy the
  credential to a new phone.
- **Old installed apps** that cannot update before the cutoff.
- **Test infrastructure:** the E2E Docker multi-gateway rig must learn
  pairing.

## 6. The owner's decisions (one list, a recommendation each)

1. **Lifetimes:** pairing codes live **10 minutes**, single use; a device
   expires after **30 days** without a login; S5's rotation is at most daily,
   with the grace ended by use. *Recommend as stated.*
2. **The fixed token after migration:** removed (the owner's 06:14 words).
   Recovery is `tmm` on the host minting a pairing code; the local socket
   admits by uid and needs no token.
3. **Old clients:** *recommend* token logins stay allowed until the owner
   flips `token_login = false` himself, once `tmm gateway devices` shows his
   devices enrolled. No automatic date.
4. **Plain login:** *recommend* refusing it over TCP unless TLS or loopback,
   from S6 on. Cost: a browser on LAN `http://` must use the app or https.
5. **Order:** one GO for the whole plan in two stages. Stage 2 starts after
   its device measurement.
6. **Credential storage:** *recommend* localStorage for a STATIC per-device
   secret (the token lives there today; acceptable for stage 1, review
   P1-A), with the Android keystore and macOS keychain as a later slice. A
   phone restored from a backup carries its secret: before S5 that is a
   second copy of the device; with S5 it is detected as a clone and revoked.
7. **Forward secrecy:** *recommend* adding an ephemeral ECDH (Web Crypto,
   present wherever E2E is) to v3, since S3 opens a new handshake anyway.
   About +1 builder day to S3.
8. **Who may admit and revoke:** *recommend* only `tmm` on the host and
   devices the owner marks as admins (none by default). A stolen phone then
   cannot enrol or revoke anything.

Non-goals: accounts, multiple users, OAuth providers.
