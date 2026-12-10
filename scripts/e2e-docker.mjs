#!/usr/bin/env node
// `pnpm run test:e2e:docker` — the Docker-isolated multi-gateway environment
// (board #352) and its smoke.
//
// Why containers: #335 ③ (several servers in one app) was verified against ONE
// real gateway plus fakes, and the validator's two-member browser check was
// built from scratch gateways on this host — each on its own port, config dir
// and tmux socket, but sharing the host's kernel, users, /tmp and the owner's
// tmux server. Every incident of 2026-10-12 (#349 ×2, the #350 risk) came from
// test infrastructure sharing the host with the owner's real sessions. One
// container per simulated machine gives a real `tmm gateway` per server with
// its own tmux, its own config root (token, machine_id, state.db) and its own
// address, and no path at all to the owner's tmux: nothing from the host is
// mounted, and this script never runs tmux, systemctl or the host's tmm.
//
// Two halves (board #138: no test runs on this host). The HOST half only
// orchestrates: compose up / restart / down, the facts it reads with
// `docker exec` INSIDE the gateways (each one's token, machine_id file and
// `tmm agent list`; the host probe run inside gw-a), and `docker network
// inspect`. It opens no socket to a gateway and judges nothing. The facts go
// as JSON on STDIN (a token is never in an argv or an environment) to the
// `smoke` service, a container on the rig's own network (`--inside`, the same
// file), which logs in to each gateway by service name, fetches its UI and
// gives the verdict; its exit is the run's. In order:
//   1. `docker compose up -d --build --wait` (the image builds THIS checkout's
//      web UI, tmm and server inside the container, cargo with two jobs; a
//      host binary never enters);
//   2. smoke, phase 1, for each gateway: a real WebSocket login with its token,
//      which answers with that machine's id; `list_sessions` names the project
//      the entrypoint brought up; GET / serves the embedded web UI; the
//      MANAGED agent (isolated home, launch recipe) runs; the ids and tokens
//      differ, and each id is the one in that container's machine_id file;
//   3. the host's gateway is OUT OF REACH from inside the network: the same
//      `tmm --server … project list` first lists gw-a's OWN gateway (the
//      probe works), then, aimed at the network's gateway address (the host)
//      on the default port, ends with tmm's own "server not reachable" or
//      "auth rejected" — anything else, including a probe that did not run,
//      fails (the issue's negative control);
//   4. gw-b is restarted, and smoke phase 2 requires the same identity, token,
//      project and agent back — the mechanism the ③ matrix uses for "server
//      dies" and "reconnect reaches another machine";
//   5. (board #250) gw-a's tmm becomes a paired DEVICE of gw-b: gw-b mints a
//      link in a terminal (`script`), gw-a runs `tmm setup --pair` with the
//      link on its STDIN (`--pair -`: in no process's arguments), then `tmm --server ws://gw-b:9899
//      project list` with TMM_TOKEN empty (gw-a holds no gw-b token at all)
//      lists gw-b's project over the device road; gw-b revokes the device and
//      the same command is refused. The link and the key stay in this
//      process's memory; no output, log line or gateway log of the rig carries
//      the code or the key, and the same needles DO find the code in the
//      minter's terminal and the key in gw-a's key file (positive controls).
//
// Every run is its own compose project `tmm-e2e-<8 hex>` (-p on EVERY call,
// which outranks a COMPOSE_PROJECT_NAME in the caller's shell) and tags its
// images with that name, so two rigs never touch each other and a run starts
// from fresh machines by construction. No port is published; `--keep` (leave
// the rig up for a reader) adds compose.keep.yaml, which publishes each
// gateway on an ephemeral 127.0.0.1 port, and prints both ways in: the
// network and in-network addresses for a rig that joins it, and the loopback
// ports for a person's browser. Teardown is part of the verdict: a failed
// `down` (after a pass, after a failure) makes the run fail, PASS is said only
// once the machines are gone. An interrupt has two paths (measured, #138): a
// signal during a blocking docker call also reaches compose, which exits
// non-zero, and the FAILURE path tears down (the entry exits 1, not 130); a
// signal between two docker calls is taken by the handler below, which runs
// the down itself. A KILLED run leaves its project behind: testing.md § One
// rig per run says how to find and end it.
//
// Known limit, on purpose: the compose network is NOT `internal` — a kept
// rig's published ports need an ordinary bridge (Docker does not forward
// published ports on an internal network; measured on Docker 25.0.14), and one
// rig has one shape. So a container CAN route to the host's bridge address;
// what keeps the host gateway out is that it binds 127.0.0.1 (as on this host)
// and that no container holds its token. Step 3 asserts the outcome, not the
// route.
import { spawnSync } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { existsSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

export const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..');
export const composeFile = 'docker/validator/compose.yaml';
/** Loaded on --keep only: ephemeral loopback ports for a person's browser. */
export const keepFile = 'docker/validator/compose.keep.yaml';
export const SERVICES = ['gw-a', 'gw-b', 'gw-c'];
/** What the entrypoint declares in every machine (docker/validator/entrypoint.sh). */
export const PROJECT = 'demo';
export const AGENT = 'kiro';
/** The gateway's port INSIDE every container (compose.yaml publishes it). */
export const PORT = 9899;
/** Every run's own compose project (board #138): `tmm-e2e-<8 hex>`, the
 * prefix of every container and network it makes and the tag of its images.
 * Passed as `-p` on EVERY compose call (reviewer P1-A on #352): `-p` outranks
 * `COMPOSE_PROJECT_NAME`, so a shell whose environment names some other local
 * project cannot turn our `down --remove-orphans` into that project's. */
export const PROJECT_PREFIX = 'tmm-e2e';
export function newProject(bytes = randomBytes(4)) {
  return `${PROJECT_PREFIX}-${Buffer.from(bytes).toString('hex')}`;
}
export const networkOf = (project) => `${project}_tmm`;

/** `docker compose -p <project> -f <file> [-f <keep file>] <args>`, the one spelling every call uses. */
export function composeArgs(project, args, { keep = false } = {}) {
  return ['compose', '-p', project, '-f', composeFile, ...(keep ? ['-f', keepFile] : []), ...args];
}

/** The one teardown: containers, the network, the volumes and THIS run's
 * images (the smoke's included, so its profile is named). */
export const DOWN = ['--profile', 'smoke', 'down', '-v', '--remove-orphans', '--rmi', 'all'];
export function downCommand(project, keep = false) {
  return `TMM_E2E_TAG=${project} docker ${composeArgs(project, DOWN, { keep }).join(' ')}`;
}

/** The environment a docker child gets: the caller's, minus the compose
 * variables that re-aim a project or a file. `-p`/`-f` already win, but a
 * value that cannot be there cannot be argued about. */
export function dockerEnv(base) {
  const env = { ...base };
  for (const k of ['COMPOSE_PROJECT_NAME', 'COMPOSE_FILE', 'COMPOSE_PATH_SEPARATOR', 'COMPOSE_PROFILES']) delete env[k];
  return env;
}

/** The public SOURCE REVISION of the checkout this runs from, as the env the
 * image build takes (board #368). The image has no `.git` (.dockerignore keeps
 * it out, on purpose), so without this both sides of the stack would build as
 * `dev` and a build-A-image-with-a-build-B-UI mismatch could never be produced.
 * A caller's own SOURCE_COMMIT / SOURCE_TIME wins, but it only LABELS what the
 * image says it is: the image is still built from this checkout's files, so to
 * build commit A run the script from a checkout AT A. A git failure adds
 * nothing (`dev`). Public metadata only: a hash and
 * a minute, never a path, a remote or a credential. */
export function sourceRevisionEnv(base, run = spawnSync, now = new Date()) {
  const env = { ...base };
  if (!/^[0-9a-f]{8,40}$/.test(String(env.SOURCE_COMMIT ?? '').trim().toLowerCase())) {
    delete env.SOURCE_COMMIT;
    const r = run('git', ['rev-parse', '--short=8', 'HEAD'], { cwd: repoRoot, encoding: 'utf8' });
    const sha = String(r?.stdout ?? '').trim();
    if (r?.status === 0 && /^[0-9a-f]{8,40}$/.test(sha)) env.SOURCE_COMMIT = sha;
  }
  if (!/^\d{4}-\d\d-\d\d \d\d:\d\d$/.test(String(env.SOURCE_TIME ?? '').trim())) {
    delete env.SOURCE_TIME;
    env.SOURCE_TIME = now.toISOString().slice(0, 16).replace('T', ' ');
  }
  return env;
}

/** The token in a config.toml the entrypoint wrote (`token = "…"`). */
export function tokenOf(configToml) {
  const m = /^token\s*=\s*"([^"]+)"/m.exec(configToml);
  if (!m) throw new Error('config.toml has no token line');
  return m[1];
}

/** `docker compose port <svc> 9899` prints `127.0.0.1:19901`; the number. */
export function hostPortOf(portLine) {
  const m = /:(\d+)\s*$/.exec(portLine.trim());
  if (!m) throw new Error(`not a host:port line: ${JSON.stringify(portLine)}`);
  return Number(m[1]);
}

/** One login + one `list_sessions` over a real WebSocket, the wire the app
 * speaks: the server opens with a plain `server_nonce` frame, the client
 * answers `auth`, and every later request is a JSON-RPC call. The plain-token
 * login is the http:// client path the server still accepts; the smoke needs
 * the machine id it answers with, not the sealed channel. */
export async function loginAndList(url, token, { WebSocketImpl = globalThis.WebSocket, timeoutMs = 5000 } = {}) {
  return new Promise((done, fail) => {
    const ws = new WebSocketImpl(url);
    const timer = setTimeout(() => { ws.close(); fail(new Error(`${url}: no answer within ${timeoutMs} ms`)); }, timeoutMs);
    const finish = (f, v) => { clearTimeout(timer); ws.close(); f(v); };
    let machineId = null;
    ws.onerror = () => finish(fail, new Error(`${url}: websocket error (nothing listening, or not a websocket)`));
    ws.onmessage = (ev) => {
      let msg;
      try { msg = JSON.parse(String(ev.data)); } catch { return finish(fail, new Error(`${url}: non-JSON frame`)); }
      if (msg.server_nonce !== undefined) {
        ws.send(JSON.stringify({ id: 1, method: 'auth', params: { token } }));
      } else if (msg.id === 1) {
        if (msg.result?.authenticated !== true) return finish(fail, new Error(`${url}: auth rejected: ${JSON.stringify(msg.error ?? msg)}`));
        machineId = msg.result.machine_id;
        ws.send(JSON.stringify({ id: 2, method: 'list_sessions', params: {} }));
      } else if (msg.id === 2) {
        if (msg.error) return finish(fail, new Error(`${url}: list_sessions: ${JSON.stringify(msg.error)}`));
        finish(done, { machineId, sessions: (msg.result ?? []).map((s) => s.name) });
      }
    };
  });
}

/** The web UI the gateway serves on the same port (embed-ui): what a browser
 * gets for `/`. `{ status, html }`, or `{ status: 0 }` when nothing answered
 * within `timeoutMs` — a hung HTTP socket must not hold the run (and its
 * teardown) open. */
export async function fetchUi(url, { fetchImpl = globalThis.fetch, timeoutMs = 5000 } = {}) {
  const ctl = new AbortController();
  const timer = setTimeout(() => ctl.abort(new Error(`GET ${url}: no answer within ${timeoutMs} ms`)), timeoutMs);
  try {
    const r = await fetchImpl(url, { signal: ctl.signal });
    const body = await r.text();
    return { status: r.status, html: /<html/i.test(body) };
  } catch {
    return { status: 0, html: false };
  } finally {
    clearTimeout(timer);
  }
}

/** The verdict on one machine's facts. `agents` is `tmm agent list --output
 * json` parsed; `fileId` the container's machine_id file. */
export function judgeMachine(name, { machineId, sessions, fileId, agents, ui }) {
  const problems = [];
  if (!machineId) problems.push('login answered without a machine_id');
  if (machineId && fileId && machineId !== fileId) problems.push(`login says machine ${machineId}, the container's file says ${fileId}`);
  if (!sessions.includes(PROJECT)) problems.push(`list_sessions has no "${PROJECT}" (got ${JSON.stringify(sessions)})`);
  if (ui && !(ui.status === 200 && ui.html)) problems.push(`GET / did not serve the web UI (status ${ui.status})`);
  const agent = (agents?.agents ?? []).find((a) => a.name === AGENT);
  if (!agent) problems.push(`no agent "${AGENT}" in ${PROJECT}`);
  else if (!agent.managed) problems.push(`agent "${AGENT}" is not managed (no isolated home)`);
  else if (agent.state !== 'running') problems.push(`agent "${AGENT}" is ${agent.state}, not running`);
  // Board #248 (ruling 248-1 (1)): since #181 a hire always takes a new name, so a machine that hires again after a
  // restart instead of restarting its own agent shows a second one of the definition; that fails by name.
  for (const other of (agents?.agents ?? []).filter((a) => a.agent === AGENT && a.name !== AGENT)) {
    problems.push(`a second agent of ${AGENT}, "${other.name}": the machine hired again instead of restarting its own`);
  }
  return problems.map((p) => `${name}: ${p}`);
}

/** Across machines: no two share an id or a token. A shared token is named
 * by the machines, never by its value — the default run's output is a log. */
export function judgeDistinct(machines) {
  const problems = [];
  for (const key of ['machineId', 'token']) {
    const seen = new Map();
    for (const m of machines) {
      const v = m[key];
      if (seen.has(v)) problems.push(`${m.name} and ${seen.get(v)} share a ${key}${key === 'token' ? '' : ` (${v})`}`);
      seen.set(v, m.name);
    }
  }
  return problems;
}

/** tmm's own exit codes (src-tauri/src/bin/tmm.rs). */
const TMM_UNREACHABLE = 2;
const TMM_AUTH_REJECTED = 3;

/** The negative control's verdict (reviewer P1-C on 8a0f17e2: "did not run"
 * is not "out of reach"). `control` is the SAME probe command aimed at the
 * container's own gateway, run first: it must list, which proves tmm, the
 * `--server` flag and the exec path all work in that container. Only then
 * does `host` count, and only two outcomes are evidence: tmm's own
 * "server not reachable" (exit 2) or "auth rejected" (exit 3), each with its
 * message on stderr. A spawn error, a signal, exec/usage codes (5, 126, 127),
 * `timeout`'s 124 or any other exit is the probe failing to run, and fails
 * the run. */
export function judgeHostOutOfReach({ control, host }) {
  const problems = [];
  if (control.error || control.status !== 0 || !/"projects"/.test(control.stdout ?? '')) {
    problems.push(`the probe did not list ${SERVICES[0]}'s OWN gateway (exit ${control.status ?? control.error?.message}); the host check cannot be trusted`);
    return problems;
  }
  if (host.error) return [`the host probe did not run: ${host.error.message}`];
  const err = (host.stderr ?? '').trim();
  if (host.status === 0 || /"projects"/.test(host.stdout ?? '')) {
    return [`a tmm inside ${SERVICES[0]} LISTED the host gateway's projects — the host is reachable with a working token`];
  }
  if (host.status === TMM_UNREACHABLE && /not reachable/.test(err)) return [];
  if (host.status === TMM_AUTH_REJECTED && /auth rejected/.test(err)) return [];
  return [`the host probe ended with exit ${host.status ?? `signal ${host.signal}`} (${err || 'no error text'}) — neither tmm's "not reachable" nor "auth rejected"; the probe did not reach a verdict`];
}

/** The smoke's verdict on the facts the host read (the half that runs in
 * the `smoke` container): logs in to each gateway BY NAME on the rig's
 * network, fetches its UI, and judges. Phase 1 has all three machines and the
 * host probe; phase 2 (after gw-b's restart) has gw-b and what it was before. */
export async function smoke(facts, { login = loginAndList, getUi = fetchUi, log = console.log } = {}) {
  const problems = [];
  const seen = [];
  for (const f of facts.machines ?? []) {
    const label = facts.before ? `${f.name} after restart` : f.name;
    const url = `ws://${f.name}:${PORT}`;
    let m;
    try {
      m = { ...(await login(url, f.token)), ui: await getUi(`http://${f.name}:${PORT}/`) };
    } catch (e) {
      problems.push(`${label}: ${e.message}`);
      continue;
    }
    problems.push(...judgeMachine(label, { ...m, fileId: f.fileId, agents: f.agents }));
    seen.push({ name: f.name, machineId: m.machineId, token: f.token });
    log(`[e2e:smoke] ${label}  ${url}  machine ${m.machineId}  sessions ${JSON.stringify(m.sessions)}`);
  }
  if (seen.length > 1) problems.push(...judgeDistinct(seen));
  if (facts.probe) {
    problems.push(...judgeHostOutOfReach(facts.probe));
    log(`[e2e:smoke] host gateway from ${SERVICES[0]} (ws://${facts.probe.hostAddr}:${PORT}): exit ${facts.probe.host.status} — ${(facts.probe.host.stderr ?? '').trim() || 'no error text'} (own gateway: exit ${facts.probe.control.status})`);
  }
  if (facts.pairing) {
    const p = judgePairing(facts.pairing);
    problems.push(...p.map((x) => `pairing: ${x}`));
    if (!p.length) log('[e2e:smoke] pairing: gw-a listed gw-b over the device road with no token, and was refused after the revoke; no secret in any output or log (positive controls found)');
  }
  if (facts.before) {
    const b = facts.before;
    const again = seen.find((m) => m.name === b.name);
    if (again && again.machineId !== b.fileId) problems.push(`${b.name}: machine_id changed across a restart (${b.fileId} → ${again.machineId})`);
    const token = (facts.machines ?? []).find((m) => m.name === b.name)?.token;
    if (token !== b.token) problems.push(`${b.name}: token changed across a restart`);
  }
  return problems;
}

/** Board #250: the verdict on the cross-machine pairing's facts (`pairAcross`). `secrets` are the
 * needles; `said` is every text the rig produced or read (outputs, its own log, gw-b's log). */
export function judgePairing(f) {
  const problems = [];
  // A verdict is a FIXED sentence: the step, its exit, a classified reason. A tool's text is never put in
  // one, because inside() logs the verdicts (validator-2 on 58f90099, leader: 250-3 (iv)).
  const quote = (t) => (/refused this device/u.test(t) ? 'refused as a revoked device' : /auth rejected/u.test(t) ? 'auth rejected'
    : /not reachable/u.test(t) ? 'not reachable' : /already paired/u.test(t) ? 'already paired' : /refused the pairing/u.test(t) ? 'the pairing refused' : 'another error');
  if (f.before.status !== TMM_AUTH_REJECTED) problems.push(`before the pairing, gw-a's tokenless tmm was not refused by gw-b (exit ${f.before.status})`);
  if (f.pair.status !== 0 || !/paired with ws:\/\/gw-b:/u.test(f.pair.stdout)) problems.push(`tmm setup --pair on gw-a exited ${f.pair.status}: ${quote(f.pair.stderr)}`);
  if (f.over.status !== 0 || !/"projects"/u.test(f.over.stdout) || !f.over.stdout.includes(`"${PROJECT}"`)) problems.push(`over the device road gw-a did not list gw-b's projects (exit ${f.over.status}: ${quote(f.over.stderr)})`);
  if (!f.device) problems.push('gw-b lists no device after the pairing');
  if (f.after.status !== TMM_AUTH_REJECTED || !/refused this device/u.test(f.after.stderr)) problems.push(`after the revoke gw-a's command was not refused as a revoked device (exit ${f.after.status}: ${quote(f.after.stderr)})`);
  for (const [i, n] of f.secrets.entries()) {
    if (!n || n.length < 16) { problems.push(`secret needle ${i} is too short to search for`); continue; }
    if (f.said.some((t) => t.includes(n))) problems.push(`secret ${i} is in an output or a log of the rig`);
  }
  if (!f.controls.code) problems.push('positive control: the minter\'s terminal did not show the code, so a zero means nothing');
  if (!f.controls.key) problems.push('positive control: gw-a\'s key file does not hold the key, so a zero means nothing');
  return problems;
}

/** Board #250: gw-a's tmm pairs with gw-b and runs a command over the device road until gw-b revokes it.
 * `exec(svc, cmd, input?)` runs INSIDE a gateway; nothing it returns is logged here but the verdict. */
export function pairAcross(exec, gatewayLog) {
  const pick = (r) => ({ status: r.status ?? null, stdout: r.stdout ?? '', stderr: r.stderr ?? '' });
  const said = [];
  const run = (svc, cmd, input) => { const r = pick(exec(svc, cmd, input)); said.push(r.stdout, r.stderr); return r; };
  const list = `TMM_TOKEN= timeout 10 tmm --server ws://gw-b:${PORT} project list --output json`;
  const before = run('gw-a', list);
  const minted = pick(exec('gw-b', `script -qec 'tmm gateway pair --name gw-a --address ws://gw-b:${PORT}' /dev/null`));
  const link = (minted.stdout.split('\n').find((l) => l.includes('#?addr=')) ?? '').trim();
  const param = (k) => new URLSearchParams(link.split('#?')[1] ?? '').get(k) ?? '';
  const pair = run('gw-a', 'tmm setup --pair -', link);
  const over = run('gw-a', list);
  const devices = run('gw-b', 'tmm gateway devices --output json');
  let device = '';
  try { device = JSON.parse(devices.stdout).devices.find((d) => d.name === 'gw-a')?.id ?? ''; } catch { /* judged below */ }
  if (device) run('gw-b', `tmm gateway devices revoke ${device}`);
  const after = run('gw-a', list);
  const keyFile = pick(exec('gw-a', `cat "$HOME/.config/tmux-mobile/devices/gw-b_${PORT}.key"`)).stdout;
  let key = '';
  try { key = JSON.parse(keyFile).device_private_key ?? ''; } catch { /* judged below */ }
  const code = param('pair');
  const hex = Buffer.from(code, 'base64url').toString('hex');
  said.push(gatewayLog());
  return {
    before, pair, over, after, device,
    secrets: [code, hex, hex.slice(16), key, Buffer.from(key, 'base64url').toString('hex')],
    controls: { code: code.length > 0 && minted.stdout.includes(code), key: key.length > 0 && keyFile.includes(key) },
    said,
  };
}

/** The smoke image's own marker (Dockerfile stage `smoke`, made as root before USER): `--inside`
 * runs only where it exists (board #138 ruling 12), like the live rig's /etc/teammux-live-rig. */
export const SMOKE_MARKER = '/etc/teammux-e2e-smoke';

/** `--inside`: the smoke container's entry. Outside the smoke image it refuses before it reads its
 * facts or opens anything; inside, the facts arrive on stdin. */
export async function inside({ stdin = process.stdin, log = console.log, marker = SMOKE_MARKER } = {}) {
  if (!existsSync(marker)) {
    log(`[e2e:smoke] REFUSED: --inside runs only in the rig's smoke container (no ${marker} here); start the smoke with pnpm run test:e2e:docker`);
    return 96;
  }
  let text = '';
  for await (const chunk of stdin) text += chunk;
  let facts;
  try { facts = JSON.parse(text); } catch { log('[e2e:smoke] FAIL: the facts on stdin are not JSON'); return 1; }
  const problems = await smoke(facts, { log });
  if (problems.length) {
    log('[e2e:smoke] FAIL');
    for (const p of problems) log(`  - ${p}`);
    return 1;
  }
  log('[e2e:smoke] ok');
  return 0;
}

export async function runE2E({
  argv = process.argv.slice(2),
  spawn = spawnSync,
  log = console.log,
  env = process.env,
  onSignal = (handler) => { for (const s of ['SIGINT', 'SIGTERM']) process.once(s, handler); },
  revision = (base) => sourceRevisionEnv(base),
  project = newProject(),
} = {}) {
  const keep = argv.includes('--keep');
  const denv = { ...revision(dockerEnv(env)), TMM_E2E_TAG: project };
  const sh = (args, opts = {}) => spawn('docker', composeArgs(project, args, { keep }), { cwd: repoRoot, encoding: 'utf8', env: denv, ...opts });
  const must = (args, what) => {
    const r = sh(args);
    if (r.error) throw new Error(`${what}: docker: ${r.error.message}`);
    if (r.status !== 0) throw new Error(`${what}: docker compose ${args.join(' ')} exited ${r.status}\n${r.stderr ?? ''}`);
    return r.stdout ?? '';
  };
  const exec = (svc, cmd, input) => sh(['exec', '-T', svc, 'sh', '-c', cmd], input === undefined ? {} : { input });
  const inside = (svc, cmd) => {
    const r = exec(svc, cmd);
    if (r.status !== 0) throw new Error(`${svc}: ${cmd}: exit ${r.status}\n${r.stderr ?? ''}`);
    return (r.stdout ?? '').trim();
  };
  /** The run's own teardown; its exit is the verdict. */
  const down = (why) => {
    log(`[e2e:docker] compose down (${why})`);
    const r = sh(DOWN, { stdio: ['ignore', 'inherit', 'inherit'] });
    if (r.error) return `down: docker: ${r.error.message}`;
    if (r.status !== 0) return `down exited ${r.status}; the environment may be left behind — ${downCommand(project, keep)}`;
    return null;
  };
  /** One smoke run in the rig's network, the facts on its stdin. */
  const runSmoke = (facts, build) => {
    const r = sh(['run', ...(build ? ['--build'] : []), '--rm', '-T', 'smoke'], { input: JSON.stringify(facts), stdio: ['pipe', 'inherit', 'inherit'] });
    if (r.error) return `smoke: docker: ${r.error.message}`;
    return r.status === 0 ? null : `the smoke exited ${r.status}`;
  };

  const version = spawn('docker', ['compose', 'version'], { encoding: 'utf8', env: denv });
  if (version.error || version.status !== 0) {
    log('[e2e:docker] docker compose is not available here; this suite needs Docker with the compose plugin');
    return 1;
  }

  // A Ctrl-C mid-run must not leave three machines up: `finally` does not run
  // on a signal, so the signal does the down itself (synchronously) and exits
  // non-zero. `--keep` keeps even then.
  let up = false;
  let passed = false;
  onSignal((sig) => {
    log(`[e2e:docker] ${sig}`);
    if (up && !keep) {
      const left = down(sig);
      if (left) log(`[e2e:docker] ${left}`);
    }
    process.exit(130);
  });

  const problems = [];
  try {
    log(`[e2e:docker] ${project}: compose up --build --wait (the first build compiles tmm + server inside the image, two jobs; minutes)`);
    const t0 = Date.now();
    up = true;
    const upRun = sh(['up', '-d', '--build', '--wait'], { stdio: ['ignore', 'inherit', 'inherit'] });
    if (upRun.status !== 0) {
      log(sh(['logs', '--no-color', '--tail', '40']).stdout ?? '');
      throw new Error(`compose up exited ${upRun.status}`);
    }
    log(`[e2e:docker] up in ${Math.round((Date.now() - t0) / 1000)} s`);

    // The docker-side facts, each read INSIDE its gateway.
    const facts = (name) => ({
      name,
      token: tokenOf(inside(name, 'cat "$HOME/.config/tmux-mobile/config.toml"')),
      fileId: inside(name, 'cat "$HOME/.config/tmux-mobile/machine_id"'),
      agents: JSON.parse(inside(name, `tmm agent list --project ${PROJECT} --output json`)),
    });
    const machines = SERVICES.map(facts);
    // The host gateway, from inside: the network's gateway address IS the
    // host. Read from docker, never from the owner's config. The control run
    // (same command, the container's own gateway) proves the probe works.
    const net = spawn('docker', ['network', 'inspect', '-f', '{{(index .IPAM.Config 0).Gateway}}', networkOf(project)], { encoding: 'utf8', env: denv });
    const hostAddr = (net.stdout ?? '').trim();
    let probe;
    if (net.status !== 0 || !hostAddr) problems.push(`could not read ${networkOf(project)}'s gateway address: ${net.stderr ?? ''}`);
    else {
      const probeCmd = (addr) => `timeout 5 tmm --server ws://${addr}:${PORT} project list --output json`;
      const pick = (r) => ({ status: r.status ?? null, signal: r.signal ?? null, stdout: r.stdout ?? '', stderr: r.stderr ?? '', ...(r.error ? { error: { message: r.error.message } } : {}) });
      probe = { hostAddr, control: pick(exec(SERVICES[0], probeCmd('127.0.0.1'))), host: pick(exec(SERVICES[0], probeCmd(hostAddr))) };
    }
    const first = runSmoke({ machines, probe }, true);
    if (first) problems.push(first);

    const victim = machines[1];
    log(`[e2e:docker] restarting ${victim.name} (the "server dies" mechanism)`);
    must(['restart', victim.name], `restart ${victim.name}`);
    must(['up', '-d', '--wait', '--no-build', victim.name], `wait for ${victim.name}`);
    const second = runSmoke({ machines: [facts(victim.name)], before: { name: victim.name, fileId: victim.fileId, token: victim.token } }, false);
    if (second) problems.push(`after the restart: ${second}`);

    // Board #250: a pairing across two machines, then the device road, then the revoke. The facts are read
    // inside the gateways and judged by the smoke, on its stdin, as every other verdict is.
    log('[e2e:docker] gw-a pairs with gw-b (the link stays in memory)');
    const third = runSmoke({ pairing: pairAcross(exec, () => sh(['logs', '--no-color', 'gw-b']).stdout ?? '') }, false);
    if (third) problems.push(`the pairing: ${third}`);

    if (problems.length) {
      log('[e2e:docker] FAIL');
      for (const p of problems) log(`  - ${p}`);
      return 1;
    }
    if (keep) {
      log('[e2e:docker] PASS: 3 gateways answer with 3 machine ids and serve the UI, 3 managed agents, host out of reach, restart keeps identity');
      log(`[e2e:docker] --keep: ${project} stays up. A rig that joins network ${networkOf(project)} reaches each gateway by name; a browser on this machine uses the loopback port (token per machine):`);
      for (const m of machines) {
        const port = hostPortOf(must(['port', m.name, String(PORT)], `${m.name} port`));
        log(`  ${m.name}  ws://${m.name}:${PORT}  ws://127.0.0.1:${port}  token ${m.token}`);
      }
      log(`  down: ${downCommand(project, true)}`);
      passed = true;
      return 0;
    }
    // PASS is said only once the machines are gone: "every path leaves
    // nothing" is part of what passes.
    const left = down('done');
    up = false;
    if (left) {
      log(`[e2e:docker] FAIL: the smoke passed but ${left}`);
      return 1;
    }
    log('[e2e:docker] PASS: 3 gateways answer with 3 machine ids and serve the UI, 3 managed agents, host out of reach, restart keeps identity, a device pairs across machines until revoked, nothing left');
    return 0;
  } catch (e) {
    log(`[e2e:docker] ${e.message}`);
    return 1;
  } finally {
    if (up && !keep) {
      const left = down('after failure');
      if (left) log(`[e2e:docker] ${left}`);
    } else if (up && keep && !passed) {
      log(`[e2e:docker] --keep: the machines stay up after this failure; end them with ${downCommand(project, true)}`);
    }
  }
}

const isMain = process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url);
if (isMain) (process.argv.includes('--inside') ? inside() : runE2E()).then((code) => { process.exitCode = code; });
