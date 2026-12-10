# Login: from one fixed token to per-device credentials (board #218, design note)

Source: @human 2026-12-08 05:57 (a rotating key instead of one fixed key, in
the style of KiroCrew's refreshed short-lived token; "evaluate the workload"),
06:14 (no fixed token at all, only temporary credentials that are refreshed)
and 2026-12-09 15:18 (「每台设备单独的凭证会轮换吗？你还是一步到位吧 可以用已有的成熟的密码验证机制和方案」:
does each device's credential rotate; do it in one step; mature published
schemes may be used). GO as ONE delivery after this revision (ruling 218-4).

Each claim is marked **measured** (run or read here, with where), **cited**
(a published text, with its section) or **inferred**. Every effort figure is
an estimate. Revision history: 25a3ef7c (assessment), c176c238 and 0ac3ccef
(design reads, rulings 218-2/3), c170f83f (ruling 218-4: published schemes,
the device measurement, one delivery), this revision (rulings 218-5 and
218-6: when a handshake counts, the reuse family, snow in WebAssembly by
measurement, script in the app's origin, the lock-out), and its amendment
for ruling 218-7 (GO): the successor got-or-created in one transaction, the
60 s overlap, enrolment only inside an encrypted session, the wasm build's
delivery decided in S3a, S8's two rows.

## 0. The plan in the owner's terms

- Nothing fixed is shown or typed. A device is admitted by a pairing code
  that lives 10 minutes and works once.
- **Yes, each device's credential rotates**, daily, and a copy that is used
  out of turn revokes the device (OAuth's refresh-token rotation with reuse
  detection, RFC 9700 § 4.14.2). The credential is a key the device proves
  at every login and never sends; the gateway keeps only its PUBLIC half, so
  a copy of the gateway's database admits nobody.
- **What it is not:** the key is bound to the device's storage, not to the
  hardware and not against script in the app's own page. A copy of the app's
  data, or a script running in the page, could take it; rotation then catches
  the copy at the next rotation. The page runs only the script the product
  ships (§ 3.3, S8 keeps it so).
- The connection gets forward secrecy: a recorded session stays unreadable
  even if a key leaks later (a Noise handshake, § 2.3). The same login works
  in a browser on the plain LAN `http://` address (measured, § 3.2), with the
  limit in § 2.3.
- An idle device expires after 30 days; the fixed token ends at the
  switch-over; recovery is `tmm` on the host, which mints a new pairing code.
- **The lock-out to know about.** With no fixed token, a device that loses
  its key (app data cleared, a browser that evicts its storage, 30 idle days,
  a revocation after a restored backup) comes back only through `tmm` on the
  host or a device marked admin (none by default, decision 8). With ONE paired
  device and no shell at hand, that is a lock-out until he reaches the host.
  **Recommended:** keep a second paired device marked admin (the Mac app, or
  the phone), or keep SSH to the host. Which stores can lose the key: a
  browser's IndexedDB can be evicted under storage pressure unless
  `navigator.storage.persist()` is granted (asked where it exists; cited:
  developer.chrome.com, storage and cookies), and Safari clears script-written
  storage of a site after seven days of Safari use without interaction (cited:
  WebKit's tracking-prevention cap, as described on security.stackexchange
  227866; home-screen apps have their own counter); the Android app's and the
  Mac app's WebView stores are app data, removed with the app or by "clear
  data" (inferred; G1 asks `persist()` there too). The MOST exposed client is
  a browser on a plain `http://` LAN origin: it has no `navigator.storage`
  at all, so its store cannot be made persistent (measured, Chromium 148,
  `218-locks2.log`).
- ONE delivery: the slices merge one at a time behind today's token login,
  and the owner sees one switch-over at the end (§ 5).

## 1. Threat model

**How the gateway is reached today** (measured: websocket-server.md § Two
transports, § The lockout key; config.md):

| route | who reaches it | what protects the token on the wire |
|---|---|---|
| LAN, `host = 0.0.0.0` | anyone on the network | E2E (HMAC proof, the token never sent), or nothing for the plain login over `ws://` |
| reverse proxy (CloudFront → Caddy → SSH tunnel → `127.0.0.1:9899`) | the internet | TLS to the edge, then E2E on top |
| SSH tunnel itself (`127.0.0.1` on this host) | every local program that opens TCP | same as LAN |
| local socket `<config>/sock/gateway.sock` | this uid only (SO_PEERCRED) | not needed: that uid can read config.toml anyway |

**What an attacker gets today, and with this design:**

| attacker has | today (measured) | with this design (inferred from the cited schemes) |
|---|---|---|
| (a) nothing, only the route | 5 guesses per minute per address; a GENERATED token is a UUID v4 (~122 bits), not guessable online; a person-chosen `TOKEN` may be weak | nothing person-chosen: a device key is a 255-bit X25519 key, a pairing code 128 random bits |
| (b) a recorded connection | plain login: the token in clear over `ws://`; E2E login: an offline test for guesses, harmless for a UUID, fatal for a weak `TOKEN`; and a LATER leak of the token decrypts every recorded session (the keys are HKDF(token, two clear nonces), `wire.rs`) | Noise IK: ephemeral-ephemeral DH in every session, so a later leak of a device key or the server key decrypts no recorded session (Noise rev 34 § 7.7: IK's transport payloads reach destination property 5, "Encryption to a known recipient, strong forward secrecy"); the plain login is refused over non-TLS TCP (decision 4) |
| (c) a leaked token (a screenshot of the QR, a backup of config.toml, a copied link) | full control, for ever; revoking means changing it for every device | a pairing code dies at its first use or in 10 minutes; config.toml holds the server's identity key and the URL key, no device credential; state.db holds device PUBLIC keys only |
| (d) a lost phone | its localStorage holds the shared token: as (c) | revoke that device alone (`tmm gateway devices revoke`, Settings); its live connections end; the others keep working |
| (e) a copy of the phone's app data (an Android auto-backup restored elsewhere, a disk image) | the token | the device key (bytes in IndexedDB; even a non-extractable key works from a file copy, measured, § 3.1); the daily rotation makes the copy's use out of turn a reuse, which revokes the device (RFC 9700 § 4.14.2); the backup is excluded (S7, decision 9) |
| (f) a copy of config.toml (the gateway's static key `S`) | the token: everything | impersonate the gateway to every paired device on a path the attacker controls, and see what the person types there; it admits no device (devices prove their own keys). Remedy: `tmm gateway rotate-key` makes a new `S`; every device pairs again (cost: one pairing per device) |
| (g) content rendered in the app's origin (an agent's message, a file preview, a project page, a converted slide deck) | script it carries could read the token from localStorage if it ever ran | script it carries could read the device key if it ever ran. Today it does not run: § 3.3 lists every place, and S8 pins the frame invariant and adds a CSP to the UI the gateway serves |
| (h) an active attacker on a plain `http://` LAN path | can rewrite the served UI and read the token | can rewrite the served UI and read the key: Noise protects the channel, not the page's code delivered without TLS. No worse than today; the app (bundled UI) and https are not exposed to it |

**Not closed by any scheme here:** a device compromised while in use (it
rotates legitimately until revoked), a compromised gateway host or this uid,
code running inside the client's WebView (it can COPY the key, which is bytes
the page holds; rotation's reuse rule catches a copy used out of turn), and a
pairing link phished within its 10 minutes.

## 2. Each self-built mechanism against the published scheme it should be

The candidates are the leader's (ruling 218-4); each was checked against its
own text, fetched 2026-12-09 (rfc-editor.org, noiseprotocol.org). Constraints:
only maintained Rust crates and browser-native primitives; no hand-written
primitive. Client support is MEASURED in Chromium 148 (§ 3); Android WebView
is Chromium, version on the owner's phone unknown; WKWebView is NOT
measured.

### 2.1 Rotation with clone detection → OAuth 2.0 refresh-token rotation (RFC 9700 § 4.14.2)

RFC 9700 (BCP 240, January 2025), § 4.14.2: for public clients the
authorization server "MUST utilize one of these methods to detect refresh
token replay": **sender-constrained** refresh tokens ("cryptographically binds
the refresh token to a certain client instance", e.g. RFC 9449 DPoP) **or
refresh token rotation** ("The previous refresh token is invalidated, but
information about the relationship is retained … one of them will present an
invalidated refresh token … it will revoke the active refresh token"); and
"Refresh tokens SHOULD expire if the client has been inactive for some time".
RFC 6749 § 10.4 is the baseline it builds on.

- **Correctness:** the earlier note's state table IS this pattern. Taken from
  the RFC: the names (rotation, reuse, revoke the active credential, inactive
  expiry) and the rule that the server keeps the relationship (the device row
  and every key ever announced for it, its family, § 4). One deliberate difference, kept and named: RFC 9700
  invalidates the old token when the new one is ISSUED; here the old key
  stays valid until the new one is first USED, because a lost answer would
  otherwise revoke a healthy phone (the same lost-response retry other
  implementations allow; RFC 9700 does not forbid it).
- **What is delivered against RFC 9700's two methods:** the key is proved at
  every login inside the handshake and never sent, and it rotates with reuse
  detection. It is NOT bound to the client instance against script in the
  page (the snow-in-WebAssembly road, § 2.3: the key is bytes the page
  holds), so the method that carries the RFC's guarantee here is rotation. DPoP itself (RFC 9449) is an HTTP
  header carrying a signed JWT per request; the WebSocket here is one
  long-lived connection whose handshake already proves the key, so DPoP's
  framing adds nothing and is not adopted (inferred).
- **What we still write:** the devices table, the key family per device and
  the reuse rule (about 150 lines of Rust, inferred).
- **Effect on the flush window:** the window came from the server minting a
  secret that the client must store before it uses it. Here the CLIENT
  generates the next key, stores it in IndexedDB, waits for the transaction's
  `complete`, and only then announces its public half. The gateway never
  knows a key the device has not stored, so a kill between store and announce
  leaves an unannounced key, never a clone. Measured in Chromium (§ 3): an
  IndexedDB write acknowledged by `complete` survived every kill (0 s to
  60 s); localStorage did not.

### 2.2 Pairing and the login proof → no PAKE; the pairing code is a Noise PSK

SPAKE2 (RFC 9382 § 1): "a means for two parties that share a password to
derive a strong shared key without disclosing the password". OPAQUE
(RFC 9807, abstract): an augmented PAKE for "a client-server setting without
reliance on PKI and with security against pre-computation attacks upon server
compromise", for a password the server must never learn.

- **Correctness:** a PAKE exists to stop OFFLINE guessing of a LOW-entropy
  secret from a recorded exchange. The pairing code is 128 random bits and
  lives 10 minutes once: there is nothing to guess offline, so a PAKE buys
  nothing here (inferred from RFC 9382 § 1). OPAQUE protects a reusable
  password at rest on the server; there is no password in this design.
- **Client support:** Web Crypto has no PAKE (the probe in § 3.1 lists what
  it has). With snow in WebAssembly (§ 2.3) a Rust PAKE crate could run in
  the page too, so support is not the reason; correctness is: there is
  nothing to guess.
- **What it becomes:** the code is the pre-shared key of the pairing
  handshake, Noise `IKpsk2` (§ 2.3; WireGuard's pattern), so the code proves
  the device to the gateway AND the gateway's static key, pinned from the
  link, proves the gateway to the device.
- **Named for later:** if a SHORT code a person types (6 digits) is ever
  wanted, it is low-entropy and then a PAKE is required (CPace or SPAKE2);
  that is not this delivery.

### 2.3 The encrypted channel and forward secrecy → Noise `IK`, replacing our handshake v3

Noise Protocol Framework, revision 34: handshake patterns built from DH
operations, with named security properties per pattern (§ 7.7) and PSK
modifiers (§ 9). `IK`: "Static key for initiator Immediately transmitted to
responder", the responder's static key known in advance (`<- s`). In § 7.7's
table IK's TRANSPORT payloads reach source property 2 and destination
property 5 ("Encryption to a known recipient, strong forward secrecy"); its
FIRST message, `-> e, es, s, ss`, has only source 1 and destination 2: it is
replayable and proves nothing yet about the initiator (review P1-1). The
rule that follows is in § 4: nothing changes state before the initiator's
first transport message.

- **Correctness:** today's v2 and the earlier note's v3 are our own HKDF
  handshakes: no analysis, no forward secrecy (v2) or an ad-hoc ECDH bolted on
  (v3, decision 7). Noise IK gives mutual authentication (device static key,
  gateway static key), forward secrecy from the ephemerals, and test vectors.
  It also authenticates the GATEWAY to the device by a key, which the token
  scheme never did (a device proves nothing about who answered).
- **Rust:** `snow` 0.10.3 (crates.io; Apache-2.0 OR MIT; its README:
  "designed to be Hard To Fuck Up", tracking Noise revision 34) on the
  gateway and in `tmm`.
- **Browser: the SAME `snow`, compiled to WebAssembly** (ruling 218-5 (3),
  decided by the measurement in § 3.2). It built for `wasm32-unknown-unknown`
  with its default resolver (aes-gcm, sha2, curve25519-dalek; randomness from
  `getrandom` 0.4's `wasm_js` backend, which calls `crypto.getRandomValues`),
  passed the published vectors in node and in Chromium, talked IK and IKpsk2
  to native snow, and ran on a NON-secure `http://` origin. So one Noise
  implementation runs on both ends, no protocol code is written by hand, and
  nothing depends on X25519 in Web Crypto or on a secure context (the earlier
  G1 redesign risk is gone). The TypeScript state machine of c170f83f is NOT
  written.
- **What it gives up, chosen knowingly** (ruling 218-5 (3), the leader):
  the device's static key cannot stay a non-extractable Web Crypto key.
  snow's DH is synchronous (`fn dh(&self, pubkey: &[u8], out: &mut [u8]) ->
  Result<(), Error>`, snow 0.10.3 `src/types.rs`), Web Crypto's `deriveBits`
  returns a Promise, and the page's main thread cannot block on it, so a
  custom resolver cannot keep the key inside Web Crypto (read from source,
  not built). The key is 32 bytes in IndexedDB that the page's own script
  can read. What still protects it: only the product's own script runs in
  the page (§ 3.3, S8); a file copy defeats a non-extractable key anyway
  (§ 3.1); rotation's reuse rule catches a copy used out of turn.
- **Suite:** `Noise_IK_25519_ChaChaPoly_SHA256` and
  `Noise_IKpsk2_25519_ChaChaPoly_SHA256` (ruling 236-3 (b); this line said
  AESGCM while the browser was to use Web Crypto, which has no
  ChaCha20-Poly1305). MEASURED (#236 note 6): in Chromium 148's WebAssembly,
  ChaChaPoly seals and opens 103–107 MB/s against AESGCM's 56–62 (AES there is
  software); natively (EPYC 7R13, AES-NI) the two are close, 290–420 MB/s.
  The cost against today's Web Crypto AES-GCM (434–1,092 MB/s in the same
  browser) is accepted for this slice; S4's device check times it on the
  owner's phone (#240).
- **Framing** (ruling 236-3 (a)): a Noise message is at most 65,535 bytes and
  a WebSocket message here up to 80 MB, so one wire payload rides ONE binary
  WebSocket message as a sequence of `[u16 big-endian length][transport
  message]`; each transport plaintext is a flag byte (`0x00` more, `0x01`
  last) and at most 65,518 payload bytes, every chunk but the last full, an
  empty payload one message holding only `0x01`. A truncated, reordered,
  altered or extended message fails WHOLE and closes the session. One
  implementation, `crates/noise-frame`, used by the gateway, `tmm` and the
  clients' WebAssembly module, no key taken out of the transport. The gateway
  and `tmm` keep a nonce counter per direction over snow's STATELESS
  transport (ruling 236-3 (c)); on the gateway the two halves come from ONE
  constructor that consumes the session state (ruling 236-10). The clients'
  module uses snow's own STATEFUL transport, which keeps its two nonces
  itself. Both count one nonce per chunk, in order, so they agree on the wire.
- **What the shipped module contains** (ruling 236-5 (4)): `Side` in either
  Noise role, `seal`/`open` (the framing above), `remote_static` and
  `keypair`. The clients use only the initiator; the responder role and
  `remote_static` exist for the tests' gateway double, which plays the
  gateway in node and behind the browser rig's page. Neither holds a secret.
- **Cost:** 182,097 bytes of wasm (54,488 gzipped) plus 2,981 bytes of glue
  gzipped, beside 5,251,169 bytes of JavaScript today (1,594,330 gzipped);
  measured, § 3.2. A handshake with both ends in wasm: median 1.7 ms.
- **CSP:** WebAssembly needs `'wasm-unsafe-eval'` in `script-src`
  (measured, § 3.2: `script-src 'self'` refused the module); the app's CSP in
  tauri.conf.json is `script-src 'self'` today, so S8 adds it there and in
  the gateway's new policy.
- **The plain `http://` LAN origin:** the device login works there (no
  secure context needed), so decision 4's cost disappears: a LAN browser
  gets the same login instead of the app or https. Its limit is row (h) of
  § 1: the page's own code is delivered without TLS.

### 2.4 A device key that cannot be copied → WebAuthn not adopted; what the key is instead

WebAuthn would make the key hardware-bound. It does not fit a self-hosted
gateway: an RP ID "must be a domain string … You cannot use IP addresses"
(web.dev, WebAuthn RP ID; cited), and the RP is the PAGE's origin
(`tauri.localhost` in the app), not the gateway; Android WebView needs the
Credential Manager integration with Digital Asset Links and WKWebView an
Associated Domains entitlement for a domain the app is tied to (cited:
developer.android.com credential-manager-webview; Apple developer forums).
Not adopted; it could complement this later for a gateway on its own https
domain.

A non-extractable `CryptoKey` stored in IndexedDB was the c170f83f choice.
Measured in Chromium 148 (§ 3.1): after a SIGKILL it is present, `exportKey`
is refused, and it signs; but its raw private bytes are in the profile's
IndexedDB files and a FILE COPY of the profile, opened by another browser,
uses it. With snow in WebAssembly (§ 2.3) the key is plain bytes in IndexedDB
instead, readable by the page's script. In both forms the guard against a
copy is rotation's reuse rule; against script in the page it is § 3.3's
invariant that only the product's script runs there.

### 2.5 What stays self-built

The devices table, pairing codes, the rotation rule, the revocation verbs
(CLI/UI parity), the thin wasm-bindgen wrapper around snow's handshake and
transport calls, and the signed HTTP URLs: HMACs under labelled subkeys of one server key `K` in
config.toml (`K_dl`, `K_upload`, `K_scope`), as in the accepted note; `K` is
never returned by an RPC, shown by a command or written to a log, has no
environment override, and a sentinel row pins it (ruling 218-3). The device
secret subkey `K_device` of the earlier note is gone: no device secret exists
on the gateway.

## 3. Measurements and the source check

### 3.1 Write durability (ruling 218-4 (c))

**Where:** the isolated runner (`scripts/isolated.mjs`: no network, no real
HOME), Chrome for Testing 148.0.7778.96 headless shell (the project's pinned
browser set), Linux. Probe `temp/218/durability.mjs` in the #218 worktree;
logs `/opt/dlami/nvme/work/teammux/218-durability.log`,
`218-durability-window.log` (2026-12-09). Test values are random strings.

**Method:** an OLD value is written and made durable by a graceful browser
close; the browser is reopened on the same profile, a NEW value is written to
localStorage and to IndexedDB with durability `default`, `relaxed` and
`strict` (ack = `setItem` returned / the transaction's `complete`), then the
whole browser process group is SIGKILLed `d` seconds after the ack; the
profile is reopened and read. The page is served as `http://tauri.localhost`
(the Android app's origin).

| kill after ack | localStorage | IndexedDB default | relaxed | strict |
|---|---|---|---|---|
| 0 s (5 runs) | OLD 5/5 | NEW 5/5 | NEW 5/5 | NEW 5/5 |
| 1 s (5) | OLD 5/5 | NEW 5/5 | NEW 5/5 | NEW 5/5 |
| 2 s (3), 3 s (3) | OLD 6/6 | NEW 6/6 | NEW 6/6 | NEW 6/6 |
| 10 s (5) | NEW 5/5 | NEW 5/5 | NEW 5/5 | NEW 5/5 |
| 60 s (2) | NEW 2/2 | NEW 2/2 | NEW 2/2 | NEW 2/2 |

IndexedDB acks took 4–14 ms. (Two later runs at 5 s and 7 s did not complete:
the browser did not answer its first protocol request under host load 22;
no result was read from them.)

**A non-extractable key** (P-256, imported non-extractable, stored in
IndexedDB `strict`): present after a SIGKILL 1 s later, `extractable=false`,
`exportKey` refused, its signature verifies; its 32 raw private bytes are in
`Default/IndexedDB/http_tauri.localhost_<port>.indexeddb.leveldb/000003.log`;
a file copy of the profile, opened as another browser, signs with it.

**Primitives at `http://tauri.localhost`:** secure context; ECDSA P-256, ECDH
P-256, X25519 and Ed25519 present; ChaCha20-Poly1305 absent. At
`http://gateway.lan` (a LAN page): not a secure context, no `crypto.subtle`.

**What it shows:** localStorage keeps a write in memory for more than 3 s
and less than 10 s before it is on disk; a process kill inside that window
loses it. IndexedDB's `complete` is on disk for a process kill, at every
durability. This decides the storage: the device key and its successor live
in IndexedDB, written with `durability: 'strict'` (Chrome's default became
`relaxed` in Chrome 121, cited: developer.chrome.com, "IndexedDB durability
mode now defaults to relaxed"), and the announce waits for `complete`.
`strict` matters for a POWER loss, which a process kill does not test (MDN:
`relaxed` commits "as soon as all outstanding changes have been written to
the operating system"); not measured.

**Not measurable here:** Android WebView (no Android emulator can run: this
host has no `/dev/kvm`, measured; an ARM image without acceleration is
impractical, inferred) and WKWebView (needs macOS). **Accepted on the owner's
devices** (§ 5): G1, before S4, on the phone and the Mac app: an IndexedDB
`strict` write survives a force-stop 1 s after `complete`, the wasm module
loads under the app's CSP, and whether `navigator.storage.persist()` is
granted; G2, before the switch-over: a rotation followed by a force-stop
within 1 s, a reopen, and a login that is not a reuse.

### 3.2 snow in WebAssembly (ruling 218-5 (3))

**Where:** built in `rust:1.99-bookworm` with network and its own
CARGO_HOME and target under `/opt/dlami/nvme/work/teammux/218-wasm/`
(nothing on the host): snow 0.10.3, wasm-bindgen 0.2.130 (its CLI the same
version), getrandom 0.4.4 with `wasm_js`; the probe crate and the runner are
`temp/218/noisewasm/` and `temp/218/wasm-probe.mjs` in the #218 worktree.
Run in the isolated runner with the pinned Chromium 148; logs
`218-wasm/build.log`, `probe.log`, `probe2.log` (2026-12-09).

| check | result |
|---|---|
| build for `wasm32-unknown-unknown`, default resolver | ok (9 s release build) |
| published vectors (snow's `tests/vectors/cacophony.txt` and `snow.txt`): IK and IKpsk2, 25519, AESGCM and ChaChaPoly, SHA256 | every vector of those names passes, in node (wasm), in Chromium (wasm) and native: cacophony 4 of 4, snow.txt 2 of 2 (it has no IKpsk2 rows) |
| negative control: one ciphertext nibble of the IK vector changed | fails (`msg 0 ciphertext differs`) |
| IK: wasm initiator ↔ native snow responder (node; Chromium at `http://gateway.lan`) | PASS: the responder learns the initiator's static key, the handshake payload and a transport echo arrive |
| IKpsk2, the same | PASS |
| negative: wrong pinned gateway key | the responder refuses message 1 (`Decrypt`) |
| negative: wrong PSK in IKpsk2 | the responder ANSWERS message 1 (psk2 mixes the PSK at the end of message 2) and the initiator refuses message 2 (`Decrypt`): the responder learns that the code was right only from the initiator's first transport message, which is § 4's confirmation rule |
| the origin | `http://gateway.lan:<port>`: `isSecureContext` false, no `crypto.subtle`; `crypto.getRandomValues` present, two key pairs differ |
| size, minimal build (AES-GCM only, no vector runner) | 182,097 bytes wasm, 54,488 gzipped; glue 2,981 gzipped. Today's UI build: 5,251,169 bytes of JavaScript, 1,594,330 gzipped (`vite build` in the runner) |
| time, both ends in wasm, IK + one transport message | node median 1.69 ms (p95 2.41); Chromium median 1.70 ms (p95 1.90); module init 13 ms |
| CSP `script-src 'self'` | the module is REFUSED (`CompileError … 'unsafe-eval' is not an allowed source`) |
| CSP `script-src 'self' 'wasm-unsafe-eval'` | loads, makes a key pair |
| the static key inside Web Crypto | not possible with snow: its `Dh::dh` is synchronous and Web Crypto's `deriveBits` is a Promise (read in snow 0.10.3 `src/types.rs`; not built) |

### 3.3 Script in the app's origin (ruling 218-6), read from main 88ca6285

The condition: **no script the product did not ship runs in the app's
origin.** Read with grep, nothing run:
- **No script from another origin.** `index.html` loads one module
  (`./src/main.ts`) and one inline script (the trailing-slash redirect);
  there is no `<script src=http…>`, no import of a URL, no script element
  created at run time. pdf.js's worker is a bundled asset
  (`file-preview.ts`, `pdf.worker.min.mjs?url`).
- **Frames:** `FilePreview.svelte` (HTML preview) and `ProjectPage.svelte`
  (the Dashboard's project page) put agent- or file-written HTML in an
  iframe with `srcdoc` and `sandbox="allow-same-origin"`, no
  `allow-scripts`: script there does not run. The INVARIANT, pinned by a
  source row in S8: no frame that shows agent- or file-written content has
  both `allow-scripts` and the app's origin.
- **`{@html}` sites in `src/lib`** (9 found; each with what it relies on):

  | site | content | relies on |
  |---|---|---|
  | `hub/Feed.svelte` 1113 | chat bodies | `renderMarkdown`: HTML escaped FIRST (`core/markdown.ts`, non-negotiable 13), `markedSafeUrl` for link schemes, KaTeX with `trust` off (default); then `markMentions` and `markIssueRefs` add markup to its output (`hub.ts` 1392, 1419), so their own escaping is part of this row |
  | `hub/AskCard.svelte` 120 | an ask's question | `renderMarkdown` |
  | `hub/AgentsPage.svelte` 1280 | a skill's SKILL.md | `renderMarkdown` |
  | `files/FilePreview.svelte` 104 | a markdown file | `renderMarkdown` (spans) |
  | `files/FilePreview.svelte` 106 | a CSV file | `renderCsv` escapes `<` in every cell |
  | `files/FilePreview.svelte` 153 | a `.pptx` converted on the gateway | `pptx.rs` `escape_html` on every text run |
  | `files/FilePreview.svelte` 160, `files/Files.svelte` 2110 | code lines | highlight.js output (escapes its input), fallback escapes `&` and `<` |
  | `file-preview.ts` 488 (`innerHTML`) | mermaid diagrams | mermaid's default `securityLevel` (`strict`; not set in our code: S8 sets it explicitly, so the row does not rest on a library default that can move with an upgrade) |

  None relies on nothing. S8 adds a row per site, so a new `{@html}` without
  its escape fails by name. (S8, as built: `AskCard.svelte` has a second
  `{@html renderMarkdown(ask.question)}` on line 118, and two more sinks are
  rows: `file-preview.ts`'s `pdfContainer.innerHTML = ''`, a constant, and its
  `outerHTML` read of the inert preview document; see file-handling.md
  § Content Security Policy.)
- **CSP:** the apps: `script-src 'self'` (tauri.conf.json), which refuses
  wasm (§ 3.2). The UI the GATEWAY serves: no Content-Security-Policy header
  (only the download scopes set one, `download.rs`), so a browser or PWA
  would run an injected inline script that the app refuses. S8 gives the
  served UI a policy, with what it must allow measured first: `'self'`, the
  hash of the inline redirect script, `'wasm-unsafe-eval'`, the pdf.js
  worker, KaTeX's and mermaid's styles.

## 4. The design, in this product's terms

**Keys.** The gateway has a static X25519 key pair `S` in config.toml (0600,
made at first start, beside `K`; never returned, shown or logged; no
environment override; `tmm gateway rotate-key` replaces it, and then every
device pairs again, row (f) of § 1). Each device has its own X25519 key pair
`D`, made ON the device by snow: in the apps and the browser 32 bytes in
IndexedDB (written `strict`, `navigator.storage.persist()` asked); in `tmm`
a key file in its config (0600).

**Where `S` is trusted from** (review P2-1): a device pins `S` only from the
pairing link, or from INSIDE an authenticated session (the token-enrolment
road of § 5), never from an unauthenticated frame. The pre-login frame
(`server_nonce`) carries no `S` and no machine id: a stable machine id shown
to anyone who connects would be a fingerprint (as ruling 222-1 kept the bind
address to authenticated answers), and "this address now answers as another
gateway" is already what a failed handshake against the saved `S` means.
The gateway's machine id travels in its login answer, the gateway's first
transport message after the confirmation (#236: message 2's payload is empty,
so nothing is said before the device has proved itself), so the registry learns it after the proof, as it does today
(websocket-client.md), and S2 does not move it. A client whose handshake
fails against the saved `S` stops after ONE try and says the address now
answers as another gateway or that gateway's key changed; it does not retry
into the lockout.

**Negotiation, no downgrade** (review P2-2). The frame carries the protocol
version and the auth kinds offered (`auth: ["token", "device", "pair"]`).
Its bytes, as received, are the Noise prologue, so a changed frame fails the
handshake. **Client rule:** a client that holds a device key for a gateway
never offers the token to it; a frame without `device` from a gateway it
holds a key for is refused with "this gateway was downgraded or replaced". A client offers ONLY a kind the
frame lists: with no device key and no `token` listed (after the switch-over) it says "this gateway needs
pairing" and sends no proof; until S3b builds the pairing commands it adds that this version cannot
pair yet, and names no command (ruling 235-3). A frame naming a `version` greater than the client knows stops it before any
proof, saying to update (an absent `version` is 0, an older gateway) (ruling 235-2). The gateway raises
the number only for a change an older client cannot speak; clients shipped before S2 (the cce0af60 APK)
ignore the field and cannot be stopped by it. Only an ABSENT field takes the legacy reading: a present
`auth` that is not a list of strings, or a present `version` that is not a non-negative integer, stops
before any proof with "the login frame cannot be read: update"; validity is checked first, then the
version, then the kind (ruling 235-4).

**Pairing (admitting a device).** `tmm gateway pair [--name <device>]` or
Settings → Devices → Add device mints a code of two parts: an 8-byte id and
a 16-byte secret (128 random bits). The link and its QR carry `pair=<id,
secret>` and `sk=<S's public key>` in place of `token=`. The PSK is
`HKDF-SHA256(secret, info "tmm-pair-psk-v1")`, 32 bytes (review P2-3). The
gateway keeps a pending code IN MEMORY only (id → PSK, name, admitted_by,
expiry), never in state.db (the file that is copied), so a gateway restart
drops it and the person mints another. The device makes `D` and runs
`Noise_IKpsk2_25519_ChaChaPoly_SHA256` with `S` pinned from the link; message 1's
payload is the code's id (encrypted to `S`, a lookup, nothing that acts); the
gateway finds the pending code and sets its PSK before it writes message 2;
the pairing is CONFIRMED by the device's first transport message, and only
then is the code consumed and `D`'s public key recorded under a new device
id. As built (S3b, #237, ruling 237-1): the code is the ONE secret an RPC
returns, by its nature, ONCE, to its minter (`devices_pair`: the host's tmm
or an admin device), never listed, logged or returned again, and printed by
`tmm gateway pair` only to a terminal, never as JSON (decision 1, the stated
exception to the #218 rule that no RPC returns a secret); at most 32 codes
are pending; a mint and a confirmation are both refused while the running
gateway's keys are not config.toml's (234-1) or `S`'s public fingerprint,
kept in state.db beside the devices, is not the one the live devices were
paired to (234-2 (3)); `revoke --all` records the running one. A revoke
takes with it every pending code its revoked devices minted (`--all`: every
code, the host's too, since no device can pair before the restart that
applies the new `K`), and a confirmation re-checks that the code's minter is
the host or a live admin device (ruling 237-3 (1)).

**When a handshake counts** (review P1-1; Noise § 7.7: IK's first message has
source property 1 and destination property 2, replayable). **Nothing on the
gateway changes state until the handshake is CONFIRMED by the initiator's
first transport message under the session keys:** not a rotation, not a
reuse revocation, not the idle clock, not a pairing code's use. The first
message carries nothing that acts (no rotation announce, no command); its
payload is at most a lookup key. A first message that is never confirmed
changes nothing. What counts in the existing lockout (5 per minute per
address) like a failed login: every refusal at message 1, a confirmation
that does not open, and a wrong frame in its place; a connection that ENDS
(closed, or its auth deadline passed) between a valid message 1 and the
confirmation is NOT counted (ruling 236-9; what counts while a login is pending is an ALLOW-LIST of frames that arrived and were refused, so a stream that ends with no close frame, read by tungstenite 0.26.2 as Protocol(ResetWithoutClosingHandshake), or a TCP reset is an end, ruling 236-13): only the holder of a known key, or
of a pairing code's id, gets that far, message 1 cannot be replayed on
another connection (the prologue holds its nonce), so the count limited
nothing an attacker without a key can do, and it locked out a person's own
address after five handshakes cut on a bad link. NAMED LIMIT: such a holder
can make the gateway do handshake work without being counted, each attempt
bounded by the auth deadline; a pairing message 1 needs only the code's id,
and a wrong secret is tested only against message 2 (128 random bits, as hard
off line as on line). (WireGuard, the pattern's model, adds a
timestamp to that message for the same reason; here confirmation makes the
replay harmless.)

| on the wire | gateway state after it |
|---|---|
| a recorded message 1 replayed (any key, dead or alive) | unchanged; counted in the lockout |
| message 1 with a revoked or unknown key | refused at once; counted in the lockout |
| message 1 + 2, the connection then ends (closed, or the auth deadline) before the initiator's transport message | unchanged; NOT counted (ruling 236-9) |
| message 1 + 2, then a confirmation that does not open, or a text frame in its place | unchanged; counted in the lockout |
| a confirmed handshake | the login: the rows below apply |

**Rotation (S5), RFC 9700 § 4.14.2's rules, and the key family** (review
P1-2). The gateway keeps, per device, EVERY public key ever announced for it
(the family: current, pending, dead). At most daily, by age:
1. inside a confirmed session the gateway offers rotation;
2. the device GETS OR CREATES `D'` in ONE IndexedDB readwrite transaction
   (`strict`): it reads the stored successor and writes a new one only if
   there is none; after `complete` it announces the key the transaction
   returned; the gateway records it as `pending`. The transaction is atomic
   across every tab and split-screen page in every context, so two holders
   never make two successors and no lock is needed (ruling 218-7 (i)). Web
   Locks is NOT used: it exists only in a secure context (MDN, Web Locks API:
   "available only in secure contexts"), and MEASURED in Chromium 148:
   `navigator.locks` is undefined at `http://gateway.lan` and present at
   `http://tauri.localhost`; two pages on `http://gateway.lan` that
   got-or-created at the same moment returned the SAME key, one of them
   creating it, in 10 of 10 runs (`temp/218/locks-probe.mjs`,
   `218-locks.log`). `tmm` processes that share one key file do the same
   under a file lock (`flock` on the key file): read the stored successor,
   or make and write one;
3. the announce is IDEMPOTENT: after a lost answer the device re-announces
   the SAME stored `D'`;
4. the device's next confirmed login with `D'` makes `D'` current; `D`
   stays acceptable for an OVERLAP of 60 seconds after that first use, and
   is dead after it (ruling 218-7 (ii)). Why: a handshake begun with `D`
   by another tab, a reconnecting page or a parallel `tmm` can be confirmed
   just after `D'` was first used; without the overlap that healthy device
   revokes itself, and with § 0's lock-out a false revocation is the
   expensive failure. Why 60 s: it covers a handshake in flight (1.7 ms of
   work, § 3.2, plus a round trip and a reconnect's back-off) with room,
   and stays short beside the daily rotation. Its cost: a copy holding `D`
   that logs in inside those 60 s is not detected; one after them is;
5. a REUSE revokes the device, the log says so and a notice goes through
   #211's server-wide path: a confirmed login with any family key that is
   neither current nor pending; or a DIFFERENT successor announced while one
   is pending.

| state on the gateway | confirmed event | result |
|---|---|---|
| current `D`, nothing pending | login with `D` | ok; offer rotation if `D` is a day old |
| pending `D'` | login with `D` (the answer was lost, or `D'` not yet read back) | ok; the device re-announces `D'` (the same key): no change |
| pending `D'` | login with `D`, then an announce of `D''` ≠ `D'` | reuse: two holders of `D` (a copy and the device): revoke, notice |
| pending `D'` | login with `D'` | ok; `D'` current; `D` in its 60 s overlap |
| `D'` current, less than 60 s since its first use | login with `D` | ok (the overlap); nothing changes |
| `D'` current, 60 s or more since its first use (`D` dead) | login with `D` | reuse: revoke, notice |
| `D` dead | login with `D` | reuse: revoke, notice |
| a gateway restart | either | the same rows (state.db holds the family's public keys) |
| a restored backup holding an older key | login with a dead key | reuse (decision 6); S7 keeps it out of the backup |

As built (S3b, #237): the server half of these rules is in state.db's
devices family (`projects/store/devices.rs`) and the door's `DeviceBook`
(`server/devices.rs`). `lookup` admits message 1 for ANY key of a live
device's family (only a confirmation proves its holder has it), and
`confirmed(device, key)` applies the table in one transaction and re-reads
the device (a revoke or an expiry since message 1 refuses). The overlap is
stored as the old key `dead` with `retired_at`, acceptable while less than
60 s old. An announce from a session on an old key (inside its overlap) is
refused with nothing changed, so an honest old tab never revokes its device.
A reuse at the confirmation is a refused login and is counted like every
refused login (decision 8 of ruling 237-1). NAMED LIMIT (ruling 237-3 (3)):
the 60 s overlap and the 24 h offer read the gateway's wall clock, so a clock
stepped forward inside an overlap turns an honest old key into a recorded
reuse. NAMED LIMIT (ruling 237-4): a device name holds no character of
general category Cc, Cf, Co, Cn, Zl or Zp (the regex crate's tables,
Unicode 16.0.0), because it is printed in a terminal list and a notice; so
an emoji sequence joined by U+200D, a Persian or Indic spelling with U+200C
and tag-sequence flags are refused too, and the refusal says to use letters,
digits, spaces and punctuation. 'Unassigned' (Cn) follows the table's
Unicode 16.0.0, so a character added in a later Unicode version is refused
until the crate is updated. The check sees the name as given; only plain
spaces at its two ends are then removed, nothing else (ruling 237-5); a
name of white space only, of any kind, is refused as empty (ruling 237-6). Pinned by ONE generated table,
every family state by every event with the invariants per cell (ruling
237-1 (c)).

The client rule the table rests on: **the device reads its key from IndexedDB
at every login, gets or creates its successor in one transaction, and
announces only after `complete`; it announces at most one successor and
repeats that one until it is used.**

**Idle expiry.** A device with no confirmed login for 30 days is expired
(decision 1; RFC 9700 § 4.14.2's "SHOULD expire if the client has been
inactive"). Only a confirmed login resets the clock. As built: DERIVED from
`last_seen` at each read, never stored, so no timer and no notice for an
expiry; a connection already open when its device crosses 30 days is not
ended (named).

**tmm's own key** (review P2-6). A `tmm` on explicit TCP is a device like any
other: its key file rotates by the same rule (snow natively, the successor
got-or-created under a file lock, store then announce), and its failed
handshakes count in the same lockout. On the local
socket it is admitted by the peer's uid (measured: `admit_local`) and holds
no key.

**Lineage, revocation, parity.** Unchanged from the accepted note: each
device row records `admitted_by` and `how` (`pair` or `token`);
`tmm gateway devices`, `tmm gateway devices revoke <id>|--all
[--with-admitted]`, RPCs `devices_list`, `devices_revoke`, `devices_pair`
under cap `devices`, Settings → Devices with the same actions; revoking ends
that device's live connections at once; every enrolment and reuse posts a
notice through #211's server-wide path; who may admit and revoke is
decision 8. `revoke --all` also rotates `K` (ends every signed URL). As built
(S3b, ruling 237-1): the notices are recorded in state.db, pushed as
`devices_changed`, listed by `devices_list` and `tmm gateway devices`, and
dismissed only by the host or an admin device, never by the device a notice
is about; the bar that shows them is #250's. `revoke --all` writes the new
`K` through config.toml's door, effective at the gateway's next start (the
command says so and offers the restart; signed links live until then, at
most 4 h); a live swap is not built. The revoke is told (connections end,
`devices_changed`) right after its transaction and BEFORE `K` is written; a
`K` that cannot be written is answered as the revoke done and `K` not
replaced, with why (ruling 237-3 (2)). A device becomes admin only on the host
(`tmm gateway pair --admin`, `tmm gateway devices admin <id> on|off`).

**The HTTP side.** Signed URLs under `K_dl`, `K_upload`, `K_scope` (labelled
subkeys of `K`), short lives as today (60 s, 4 h, 15 min). Named limit: a
revoked device's URLs live to their expiry, at most 4 h.

**The plain login** (the token in clear) is refused for TCP peers unless TLS
or loopback (decision 4). A browser on a plain `http://` LAN origin uses the
device login instead (§ 3.2), with § 1 row (h)'s limit.

## 5. Migration, the slices, the switch-over

**Migration.** S0's `rotate-token` first (a fresh token, so a token leaked
earlier enrols nothing). A client that logs in with the token on a gateway
announcing `device`, over an ENCRYPTED session (the E2E login, TLS or
loopback), enrols at once inside that session (`how = token`); a client on
the plain login has no such session (an attacker on its path could hand it
another `S`), so it pairs with a link instead (ruling 218-7 (b)). The
gateway hands it `S` there (inside the token-authenticated E2E session, the
one place besides the pairing link that `S` is pinned from, § 4), the device
sends `D`'s public key, and it keeps the token until the switch-over. `token_login = true` during migration.
**The switch-over** (`token_login = false`) is the one moment the owner sees:
review `tmm gateway devices`, revoke what is not recognised (every
`how = token` row is marked), then cut. Way back: `token_login = true`.

**One slice list** (estimates, restated after § 3.2; build and verify in
builder days, owner's device time separate):

| slice | content | build | verify | owner devices | blocked by |
|---|---|---|---|---|---|
| S0 | `rotate-token` (config write, link and QR printed first, restart on confirm), refusal with `TOKEN` set, short-token warning (neither the generated UUID form nor at least 32 characters: ruling 243-1 (3); a person's own long token is not warned about), local socket stops asking for a token, explicit-TCP `tmm` rereads config once after an auth rejection | 1–1.5 | 0.5 | rescan once | — |
| S1 | `K` and `S` in config.toml (made at first start, never returned/shown/logged, no env override, sentinel row); `/dl`, `/up`, scope doors under labelled subkeys of `K`; `tmm gateway rotate-key` | 1 | 0.5 | — | — |
| S2 | `server_nonce` gains the version and `auth: [...]` (no `S`, no machine id); the frame's bytes are the Noise prologue; the client rule "a device key never offers the token" | 0.25–0.5 | 0.5 | — | S1 |
| S3a | its own design note FIRST, measured: how the wasm module reaches a UI build, either built at every UI build (a wasm32 target and wasm-bindgen at snow's pinned version become prerequisites of every build: this host, the Mac, INSTALL.md's source road, #232's release command) or a committed artefact rebuilt reproducibly and checked by a row; neither INSTALL.md nor the release gains a step silently (ruling 218-7 (c)). Then Noise: snow 0.10.3 on the gateway and in `tmm`; the same snow in wasm for the clients (a thin wasm-bindgen wrapper); IK login and IKpsk2 pairing behind the `device` auth kind; the confirmation rule (§ 4) with its rows; vectors and the wasm↔native cross test as rows | 3–4.5 | 1.5 | — | S2 |
| S3b | (#237, the GATEWAY side by ruling 237-1) devices table (the key family, lineage), in-memory pairing codes, revoke (live connections end), idle expiry, the server half of rotation (the reuse rule, `devices_announce`, the offer), the server half of token enrolment (`devices_enrol`), `tmm gateway pair/devices/revoke/admin/dismiss`, RPCs + cap, the notices recorded, pushed, listed and dismissed | 2.5–3.5 | 1 | — | S3a, #211 |
| S3b-2 | (#250) `tmm setup --pair` and tmm's key file, ruling 235-3's tmm sentence, the device notices in the one notice bar, a pairing across two machines in the three-gateway rig | 1–1.5 | 0.5 | — | S3b |
| G1 | on the owner's phone and Mac app: IndexedDB `strict` survives a force-stop 1 s after `complete`; the wasm module loads under the app's CSP; `persist()` granted or not. Built (#239, ruling 239-1): a probe opened by a long-press or right-click on Settings › About's TeamMux label (no visible control); a run writes a marker, waits 10 s, writes a `localStorage` CONTROL and the IndexedDB value at one moment, and the app ends its own process (`g1_probe_end`, gui build only, SIGKILL) 1 s after `complete`; the next open reads both into a tally (a run whose control survived could not show a loss and says so); the WASM cell loads the module through `noise.ts` and makes one key pair; the copied result is fixed English tokens, and on the Mac it says the app's process was ended, not WebKit's storage process. #239 stays open until the probe is REMOVED whole after the results are recorded | 0.25 | — | 10 min | S8's app CSP |
| S4 | clients: `D` in IndexedDB (`strict`, `persist()` where it exists), `pair=`/`sk=` links and QR, enrolment from the token ONLY inside an encrypted session (a plain-login client pairs by link), Settings → Devices; the one-try rule on a failed handshake | 3–4 | 1.5 | Android, Mac, browser: 0.5 | S3b, G1 |
| S5 | rotation's CLIENT half (the server half is S3b's): acting on the offer, the successor got-or-created in one IndexedDB transaction, store-then-announce, the idempotent announce, `tmm`'s key file under a file lock. Rows: two pages on the non-secure origin offered rotation at once announce the SAME key and the device is not revoked; a login with `D` inside the overlap is accepted and after it is a reuse; two `tmm` processes make one successor | 2–3 | 1 | G2: rotate, force-stop within 1 s, reopen, login: 0.5 | S4 |
| S6 | plain-login policy (decision 4); the `token_login` switch | 1–1.5 | 1 | an old APK still connects until the switch | S4 |
| S7 | Android: exclude the WebView's data from Auto Backup (the manifest has no `allowBackup`, so the default backs it up; cited: developer.android.com Auto Backup) | 0.5 | 0.5 | a backup/restore check: 0.5 | — |
| S8 | script in the app's origin (ruling 218-6): a CSP for the UI the gateway serves, with what it must allow measured first (`'self'`, the inline script's hash, `'wasm-unsafe-eval'`, the pdf.js worker, KaTeX and mermaid styles); `'wasm-unsafe-eval'` added to the apps' CSP; a source row for the frame invariant; a row per `{@html}` site and its escape (the Feed row naming `markMentions` and `markIssueRefs`); mermaid's `securityLevel` set explicitly | 1.5–2 | 1 | the app still renders previews, KaTeX, mermaid, PDFs: 0.25 | — |

**Edges:** S1 → S2 → S3a → S3b → S4 → S5, S4 → S6; S8 → G1 → S4; #211 →
S3b; S0 and S7 independent. **The switch-over** waits for S0–S8 and G2.

**Total (estimate):** 16–22.5 builder days (G1 included), about 9
verification days, about 2 hours of the owner's device time (G1, S4, S5's
G2, S7, S8). Against c170f83f (15–21 days): S3a's Noise is smaller (no
second Noise implementation, about 300 hand-written lines gone) but gains
its build-delivery design note (+0.5–1); S2 is smaller (nothing moves
before the proof); S8 is new.

**Risks that could double it:** the apps' WebViews refusing the wasm module
or evicting IndexedDB (G1 catches it before S4); old installed apps that
cannot update before the switch-over; the E2E Docker multi-gateway rig
learning pairing; two tabs during a rotation (S5's lock); a CSP that breaks
a renderer nobody measured (S8 measures first).

## 6. The owner's decisions (the team proceeds on each recommendation; ruling 218-4 (d))

The owner is told and can change any of them before the switch-over.

1. **Lifetimes:** pairing codes 10 minutes, single use; a device expires
   after 30 days without a login; rotation at most daily.
2. **The fixed token after migration:** removed. Recovery is `tmm` on the
   host minting a pairing code; the local socket admits by uid.
3. **Old clients:** token logins stay allowed until the owner flips
   `token_login = false`, once his devices show as enrolled. No automatic
   date.
4. **Plain login:** refused over TCP unless TLS or loopback, from S6. No
   cost left: a browser on LAN `http://` uses the device login (§ 3.2), with
   § 1 row (h)'s limit.
5. Superseded by ruling 218-4 (a): one delivery.
6. **A restored backup:** its old key is a reuse and revokes that device; the
   owner pairs it again. S7 keeps the key out of Android's backup.
7. **Forward secrecy:** taken, by Noise IK (§ 2.3); no separate decision.
   The key held as bytes in the page (snow in WebAssembly) instead of a
   non-extractable key: chosen by the leader (ruling 218-5 (3)) for one
   Noise implementation and no dependence on Web Crypto's X25519; the owner
   is told it in the GO message.
8. **Who may admit and revoke:** only `tmm` on the host and devices the owner
   marks as admins (none by default). With § 0's lock-out in mind: mark a
   second device admin, or keep SSH to the host.
9. **Android backup (new):** exclude the WebView's data from Auto Backup
   (S7). Cost: a new phone restored from a backup must pair again.

Non-goals: accounts, multiple users, OAuth providers.
