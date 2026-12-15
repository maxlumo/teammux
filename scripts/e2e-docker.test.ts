import './test-preload.mjs'; // first: the host refusal before any body (board #282)
// The Docker multi-gateway environment (board #352): the harness's judgement
// and the shape of the compose/Dockerfile pair, pinned without Docker. The
// environment itself is exercised by `pnpm run test:e2e:docker`.
import assert from 'node:assert/strict';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { readFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, posix } from 'node:path';
import test from 'node:test';
import {
  AGENT, PORT, PROJECT, SERVICES, composeArgs, composeFile, fetchUi, hostPortOf,
  judgeDistinct, judgeHostOutOfReach, judgeMachine, loginAndList, runE2E, tokenOf,
  PROJECT_PREFIX, DOWN, SMOKE_MARKER, downCommand, inside, keepFile, networkOf, newProject, dockerEnv, smoke, sourceRevisionEnv,
} from './e2e-docker.mjs';

const read = (rel: string) => readFile(new URL(`../${rel}`, import.meta.url), 'utf8');

test('pnpm run test:e2e:docker is the harness', async () => {
  const pkg = JSON.parse(await read('package.json'));
  assert.equal(pkg.scripts['test:e2e:docker'], 'node scripts/e2e-docker.mjs');
});

test('every compose call names the compose file AND this run\'s own project, whatever the shell says', () => {
  const p = 'tmm-e2e-0a1b2c3d';
  assert.equal(newProject(Buffer.from([0x0a, 0x1b, 0x2c, 0x3d])), p);
  assert.match(newProject(), /^tmm-e2e-[0-9a-f]{8}$/u);
  assert.notEqual(newProject(), newProject(), 'two runs, two projects');
  assert.equal(PROJECT_PREFIX, 'tmm-e2e');
  assert.deepEqual(composeArgs(p, ['up', '-d']), ['compose', '-p', p, '-f', 'docker/validator/compose.yaml', 'up', '-d']);
  assert.deepEqual(composeArgs(p, ['up'], { keep: true }), ['compose', '-p', p, '-f', 'docker/validator/compose.yaml', '-f', 'docker/validator/compose.keep.yaml', 'up']);
  assert.equal(composeFile, 'docker/validator/compose.yaml');
  assert.equal(networkOf(p), 'tmm-e2e-0a1b2c3d_tmm');
  assert.deepEqual(DOWN, ['--profile', 'smoke', 'down', '-v', '--remove-orphans', '--rmi', 'all'], 'containers, network, volumes and this run\'s images, the smoke\'s included');
  assert.equal(downCommand(p), `TMM_E2E_TAG=${p} docker compose -p ${p} -f docker/validator/compose.yaml --profile smoke down -v --remove-orphans --rmi all`);
  // Belt and braces: the compose variables that re-aim a project never reach docker.
  const env = dockerEnv({ COMPOSE_PROJECT_NAME: 'owner-stack', COMPOSE_FILE: 'x.yml', COMPOSE_PROFILES: 'p', PATH: '/bin', HOME: '/h' });
  assert.deepEqual(env, { PATH: '/bin', HOME: '/h' });
});

test('the compose file publishes NO port and mounts nothing; images are tagged by the run; the smoke is a profile service on the same network', async () => {
  const yaml = await read(composeFile);
  assert.doesNotMatch(yaml, /^name:/m, 'no fixed project name: every run names its own');
  for (const svc of [...SERVICES, 'smoke']) assert.match(yaml, new RegExp(`^  ${svc}:$`, 'm'));
  assert.doesNotMatch(yaml, /^\s+ports:/m, 'a test run publishes nothing on the host (board #138)');
  assert.doesNotMatch(yaml, /^\s+volumes:/m, 'a mounted host path is a road to the owner\'s tmux or config');
  assert.doesNotMatch(yaml, /network_mode:\s*host/, 'host networking would share the owner\'s ports');
  assert.doesNotMatch(yaml, /internal:\s*true/, 'one shape of rig: a kept rig\'s ports need a plain bridge');
  assert.match(yaml, /image: tmm-e2e-gateway:\$\{TMM_E2E_TAG:\?[^}]*\}/u);
  // `down --rmi all` removes every service image: safe only because each one is THIS run's tag (leader, #138).
  const images = [...yaml.matchAll(/^\s+image: (.+)$/gm)].map((m) => m[1]!);
  assert.equal(images.length, 2);
  for (const i of images) assert.match(i, /^tmm-e2e-(gateway|smoke):\$\{TMM_E2E_TAG:\?/u, `a per-run tag: ${i}`);
  assert.match(yaml, /image: tmm-e2e-smoke:\$\{TMM_E2E_TAG:\?[^}]*\}/u);
  const smokeSvc = yaml.slice(yaml.indexOf('  smoke:'));
  assert.match(smokeSvc, /target: smoke/);
  assert.match(smokeSvc, /profiles: \[smoke\]/, '`up` never starts it');
  assert.match(smokeSvc, /networks: \[tmm\]/, 'the rig\'s own network: gateways by name');
});

test('--keep only: compose.keep.yaml publishes each gateway on an EPHEMERAL LOOPBACK port, nothing else', async () => {
  const yaml = await read(keepFile);
  const ports = [...yaml.matchAll(/^\s+ports: \["([^"]+)"\]$/gm)].map((m) => m[1]);
  assert.deepEqual(ports, SERVICES.map(() => `127.0.0.1::${PORT}`), 'loopback, the host port left to the kernel so two kept rigs never clash');
  for (const svc of SERVICES) assert.match(yaml, new RegExp(`^  ${svc}:$`, 'm'));
  assert.doesNotMatch(yaml, /volumes:|network_mode|image:|build:/u, 'it adds ports and nothing else');
});

test('the smoke stage holds the script alone and runs it --inside, unprivileged, not last', async () => {
  const df = await read('docker/validator/Dockerfile');
  const stage = df.slice(df.indexOf('AS smoke'), df.indexOf('FROM', df.indexOf('AS smoke')));
  assert.match(df, /^FROM node:22-trixie-slim AS smoke$/m);
  assert.deepEqual([...stage.matchAll(/^COPY (.+)$/gm)].map((m) => m[1]), ['scripts/e2e-docker.mjs /smoke/e2e-docker.mjs']);
  assert.match(stage, /^USER node$/m);
  // The image carries the smoke's marker (board #138 ruling 12), made as root before USER: nobody else has it.
  assert.equal(SMOKE_MARKER, '/etc/teammux-e2e-smoke');
  assert.match(stage, /^RUN : > \/etc\/teammux-e2e-smoke$/m);
  assert.ok(stage.indexOf('teammux-e2e-smoke') < stage.indexOf('USER node'));
  assert.match(stage, /^ENTRYPOINT \["node", "\/smoke\/e2e-docker\.mjs", "--inside"\]$/m);
  assert.ok(df.indexOf('AS smoke') < df.indexOf('AS live'), 'the live rig stays the last stage (live-docker builds it by default)');
  // The script it carries needs nothing but node's own modules.
  const script = await read('scripts/e2e-docker.mjs');
  for (const m of script.matchAll(/^import .* from '([^']+)';$/gm)) assert.match(m[1]!, /^node:/u, `only node: builtins in the smoke image: ${m[1]}`);
});

test('the image copies every local module the vite build loads (board #493: #472 added one and the build broke)', async () => {
  const dockerfile = await read('docker/validator/Dockerfile');
  const copied = dockerfile.split('\n').filter((l) => /^COPY\s/.test(l) && !/--from=/.test(l))
    .flatMap((l) => l.trim().split(/\s+/).slice(1, -1));
  // vite.config.js's relative imports, transitively, as the build loads them.
  const needed: string[] = [];
  const queue = ['vite.config.js'];
  while (queue.length) {
    const rel = queue.shift()!;
    for (const m of (await read(rel)).matchAll(/from\s+['"](\.\.?\/[^'"]+)['"]/g)) {
      const dep = posix.normalize(posix.join(posix.dirname(rel), m[1]!));
      if (!needed.includes(dep)) { needed.push(dep); queue.push(dep); }
    }
  }
  assert.ok(needed.includes('scripts/dev-ports.mjs'), `the walk found the config's imports: ${needed.join(', ')}`);
  for (const dep of needed) {
    assert.ok(copied.some((c) => c === dep || dep.startsWith(`${c.replace(/\/$/, '')}/`)), `the image copies ${dep} (COPY sources: ${copied.join(' ')})`);
  }
});

test('the image builds this checkout inside the container and copies no host binary', async () => {
  const df = await read('docker/validator/Dockerfile');
  assert.match(df, /cargo build --locked --jobs 2 --manifest-path src-tauri\/Cargo\.toml[\s\\]+--no-default-features --features embed-ui --release --bins/, 'two jobs: an image build is one heavy run (testing.md § Host capacity)');
  assert.match(df, /^RUN pnpm exec vite build$/m, 'the web UI is built in the image, then embedded');
  // The only COPY from outside the build context's sources is from the build stages.
  for (const line of df.split('\n').filter((l) => /^COPY /.test(l))) {
    assert.doesNotMatch(line, /target\/release/, `a host build artifact must not enter the image: ${line}`);
  }
  assert.match(df, /^USER tmm$/m, 'the gateway does not run as root');
  assert.match(df, /^HEALTHCHECK /m);
  const ignore = await read('.dockerignore');
  for (const dir of ['target', 'src-tauri/target', 'node_modules', '.tmm', 'worktree']) {
    assert.match(ignore, new RegExp(`^${dir.replace(/[.]/g, '\\.')}$`, 'm'), `${dir} stays out of the build context`);
  }
});

test('the entrypoint writes its own token, starts the gateway as the service does, and spawns a MANAGED agent', async () => {
  const sh = await read('docker/validator/entrypoint.sh');
  assert.match(sh, /tmm gateway start --service/, 'config.toml alone, no first-run prompt');
  assert.match(sh, /\/proc\/sys\/kernel\/random\/uuid/, 'a token generated in the container, never the operator\'s');
  assert.match(sh, /host = "0\.0\.0\.0"/, 'reachable from the compose network and the published port');
  assert.match(sh, /tmm project create \/work --name "\$project"$/m, 'no --with-agent: that seeds a plain shell slot');
  assert.match(sh, /tmm spawn "\$agent" --project "\$project"/, 'a registry agent: isolated home + recipe + hooks');
  assert.match(sh, new RegExp(`TMM_PROJECT:-${PROJECT}`));
  assert.match(sh, new RegExp(`TMM_AGENT:-${AGENT}`));
  // Health = READY (reviewer P2-1): the marker is dropped at start, written
  // after spawn, and required by `health`, in that order.
  const rm = sh.indexOf('rm -f "$ready"'); const touch = sh.indexOf('touch "$ready"'); const spawnAt = sh.indexOf('tmm spawn');
  assert.ok(rm > 0 && spawnAt > rm && touch > spawnAt, 'drop marker → create/up/spawn → write marker');
  assert.match(sh, /\[ -f "\$ready" \] && exec tmm project list/, 'health needs the marker AND an answering gateway');
});

test('config.toml and port lines are read, not guessed', () => {
  assert.equal(tokenOf('host = "0.0.0.0"\nport = 9899\ntoken = "ab-12"\n'), 'ab-12');
  assert.throws(() => tokenOf('port = 9899\n'), /no token/);
  assert.equal(hostPortOf('127.0.0.1:19901\n'), 19901);
  assert.equal(hostPortOf('[::]:19901'), 19901);
  assert.throws(() => hostPortOf(''), /not a host:port/);
});

test('loginAndList speaks the wire: nonce, auth, list_sessions', async () => {
  const sent: string[] = [];
  class FakeWS {
    onmessage: ((ev: { data: string }) => void) | null = null;
    onerror: (() => void) | null = null;
    constructor() { queueMicrotask(() => this.onmessage?.({ data: JSON.stringify({ server_nonce: 'aa', e2e: 2 }) })); }
    send(s: string) {
      sent.push(s);
      const req = JSON.parse(s);
      const reply = req.method === 'auth'
        ? { id: 1, result: { authenticated: true, machine_id: 'm-1', hostname: 'gw-a' } }
        : { id: 2, result: [{ name: 'demo', windows: 1 }, { name: 'other', windows: 1 }] };
      queueMicrotask(() => this.onmessage?.({ data: JSON.stringify(reply) }));
    }
    close() {}
  }
  const r = await loginAndList('ws://x', 'tok', { WebSocketImpl: FakeWS as unknown as typeof WebSocket });
  assert.deepEqual(r, { machineId: 'm-1', sessions: ['demo', 'other'] });
  assert.deepEqual(JSON.parse(sent[0]), { id: 1, method: 'auth', params: { token: 'tok' } });
  assert.equal(JSON.parse(sent[1]).method, 'list_sessions');
});

test('a rejected login or a dead port is an error, not a machine', async () => {
  class Rejecting {
    onmessage: ((ev: { data: string }) => void) | null = null;
    onerror: (() => void) | null = null;
    constructor() { queueMicrotask(() => this.onmessage?.({ data: JSON.stringify({ server_nonce: 'aa' }) })); }
    send() { queueMicrotask(() => this.onmessage?.({ data: JSON.stringify({ id: 1, error: { code: 401, message: 'invalid token' } }) })); }
    close() {}
  }
  await assert.rejects(loginAndList('ws://x', 't', { WebSocketImpl: Rejecting as unknown as typeof WebSocket }), /auth rejected/);
  class Dead {
    onmessage = null;
    onerror: (() => void) | null = null;
    constructor() { queueMicrotask(() => this.onerror?.()); }
    send() {}
    close() {}
  }
  await assert.rejects(loginAndList('ws://x', 't', { WebSocketImpl: Dead as unknown as typeof WebSocket }), /websocket error/);
  class Silent { onmessage = null; onerror = null; send() {} close() {} }
  await assert.rejects(loginAndList('ws://x', 't', { WebSocketImpl: Silent as unknown as typeof WebSocket, timeoutMs: 10 }), /no answer/);
});

test('fetchUi reports the web UI, and nothing when nothing answers', async () => {
  const ok = async () => ({ status: 200, text: async () => '<!doctype html><html><head></head></html>' });
  assert.deepEqual(await fetchUi('http://x/', { fetchImpl: ok as unknown as typeof fetch }), { status: 200, html: true });
  const notFound = async () => ({ status: 404, text: async () => 'no' });
  assert.deepEqual(await fetchUi('http://x/', { fetchImpl: notFound as unknown as typeof fetch }), { status: 404, html: false });
  const down = async () => { throw new Error('ECONNREFUSED'); };
  assert.deepEqual(await fetchUi('http://x/', { fetchImpl: down as unknown as typeof fetch }), { status: 0, html: false });
  // A hung socket cannot hold the run open: the fetch carries an abort signal.
  let signal: AbortSignal | undefined;
  const hang = (_u: string, init: { signal: AbortSignal }) => new Promise<never>((_, rej) => { signal = init.signal; init.signal.addEventListener('abort', () => rej(init.signal.reason)); });
  assert.deepEqual(await fetchUi('http://x/', { fetchImpl: hang as unknown as typeof fetch, timeoutMs: 5 }), { status: 0, html: false });
  assert.ok(signal?.aborted);
});

const good = {
  machineId: 'm-1', fileId: 'm-1', sessions: ['demo'], ui: { status: 200, html: true },
  agents: { agents: [{ name: 'kiro', managed: true, state: 'running' }] },
};

test('a machine passes only when the login id is the file id, the project is up, the UI serves and the managed agent runs', () => {
  assert.deepEqual(judgeMachine('gw-a', good), []);
  assert.match(judgeMachine('gw-a', { ...good, machineId: 'm-9' })[0], /login says machine m-9, the container's file says m-1/);
  assert.match(judgeMachine('gw-a', { ...good, machineId: undefined })[0], /without a machine_id/);
  assert.match(judgeMachine('gw-a', { ...good, sessions: [] })[0], /no "demo"/);
  assert.match(judgeMachine('gw-a', { ...good, ui: { status: 404, html: false } })[0], /did not serve the web UI/);
  assert.match(judgeMachine('gw-a', { ...good, agents: { agents: [] } })[0], /no agent "kiro"/);
  // The shell slot `--with-agent` seeds is NOT a managed agent (measured in gw-a, 2026-10-12).
  assert.match(judgeMachine('gw-a', { ...good, agents: { agents: [{ name: 'kiro', managed: false, state: 'shell' }] } })[0], /not managed/);
  assert.match(judgeMachine('gw-a', { ...good, agents: { agents: [{ name: 'kiro', managed: true, state: 'stopped' }] } })[0], /is stopped/);
  for (const p of judgeMachine('gw-b', { ...good, sessions: [] })) assert.match(p, /^gw-b: /);
  // Board #248 (ruling 248-1 (1)): a second agent of the definition (the rig sliding back to hiring after a
  // restart, as it did from #181 on) fails by name, beside a running 'kiro'.
  const hired = { ...good, agents: { agents: [{ name: 'kiro', agent: 'kiro', managed: true, state: 'running' }, { name: 'kiro-2', agent: 'kiro', managed: true, state: 'running' }] } };
  assert.deepEqual(judgeMachine('gw-b', hired), ['gw-b: a second agent of kiro, "kiro-2": the machine hired again instead of restarting its own']);
});

test('two machines may not share an id or a token', () => {
  const a = { name: 'gw-a', machineId: 'm-1', token: 't-1' };
  const b = { name: 'gw-b', machineId: 'm-2', token: 't-2' };
  assert.deepEqual(judgeDistinct([a, b]), []);
  assert.deepEqual(judgeDistinct([a, { ...b, machineId: 'm-1' }]), ['gw-b and gw-a share a machineId (m-1)']);
  assert.deepEqual(judgeDistinct([a, { ...b, token: 't-1' }]), ['gw-b and gw-a share a token'], 'the value is a secret; the log names the machines');
});

test('the negative control: only a probe that RAN and got tmm\'s refusal is evidence', () => {
  const own = { status: 0, stdout: '{"projects":[]}', stderr: '' };
  const unreachable = { status: 2, stdout: '', stderr: 'tmm: server not reachable at ws://240.11.0.1:9899: Connection refused' };
  const rejected = { status: 3, stdout: '', stderr: 'tmm: auth rejected — check token' };
  assert.deepEqual(judgeHostOutOfReach({ control: own, host: unreachable }), []);
  assert.deepEqual(judgeHostOutOfReach({ control: own, host: rejected }), []);
  // The host answered: a failure whatever the exit.
  assert.equal(judgeHostOutOfReach({ control: own, host: { status: 0, stdout: '{"projects":[]}', stderr: '' } }).length, 1);
  assert.equal(judgeHostOutOfReach({ control: own, host: { status: 1, stdout: '{"projects":[]}', stderr: '' } }).length, 1);
  // "Did not run" is NOT "out of reach" (reviewer P1-C): each of these fails.
  for (const host of [
    { status: 124, stdout: '', stderr: '' },                         // timeout killed it
    { status: 127, stdout: '', stderr: 'sh: tmm: not found' },        // no tmm
    { status: 126, stdout: '', stderr: 'permission denied' },
    { status: 5, stdout: '', stderr: 'tmm: usage' },
    { status: null, signal: 'SIGKILL', stdout: '', stderr: '' },
    { status: 2, stdout: '', stderr: '' },                           // exit 2 without tmm's message
    { status: 3, stdout: '', stderr: 'something else' },
    { error: new Error('spawn docker ENOENT'), status: null, stdout: '', stderr: '' },
  ]) {
    const v = judgeHostOutOfReach({ control: own, host });
    assert.equal(v.length, 1, JSON.stringify(host));
    assert.match(v[0], /did not run|did not reach a verdict/);
  }
  // A probe that cannot even list its own gateway proves nothing about the host.
  for (const control of [{ status: 2, stdout: '', stderr: 'not reachable' }, { status: 127, stdout: '', stderr: '' }, { error: new Error('x'), status: null, stdout: '' }]) {
    const v = judgeHostOutOfReach({ control, host: unreachable });
    assert.equal(v.length, 1);
    assert.match(v[0], /OWN gateway/);
  }
});

/** A fake docker: a healthy three-machine environment, with knobs for the
 * failures the harness must report. Records every argv, the env and the stdin
 * it got. The smoke container is a fake too: its verdict is a knob. */
const P = 'tmm-e2e-feedf00d';
function fakeDocker(opts: { down?: number; up?: number; smoke?: number[]; hostProbe?: { status: number; stderr: string }; onRestart?: () => void } = {}) {
  const calls: string[][] = [];
  const envs: Array<Record<string, string> | undefined> = [];
  const inputs: Array<string | undefined> = [];
  const machineIds: Record<string, string> = { 'gw-a': 'm-a', 'gw-b': 'm-b', 'gw-c': 'm-c' };
  let smokes = 0;
  let isUp = false;
  let paired = false, revoked = false;
  const spawn = (cmd: string, args: string[], o?: { env?: Record<string, string>; input?: string }) => {
    calls.push([cmd, ...args]);
    envs.push(o?.env);
    inputs.push(o?.input);
    if (cmd === 'docker' && args[0] === 'network') return { status: 0, stdout: '240.11.0.1\n', stderr: '' };
    if (args[1] === 'version') return { status: 0, stdout: 'v5', stderr: '' };
    if (args.includes('down')) { const code = opts.down ?? 0; if (code === 0) isUp = false; return { status: code, stdout: '', stderr: code ? 'down failed' : '' }; }
    if (args.includes('restart')) opts.onRestart?.();
    if (args.includes('run')) { const code = opts.smoke?.[smokes] ?? 0; smokes += 1; return { status: code, stdout: '', stderr: '' }; }
    if (args.includes('up')) { isUp = true; return { status: opts.up ?? 0, stdout: '', stderr: '' }; }
    if (args.includes('port')) { const svc = args[args.indexOf('port') + 1]!; return { status: 0, stdout: `127.0.0.1:3276${svc.charCodeAt(3) - 96}\n`, stderr: '' }; }
    if (args.includes('exec')) {
      const svc = args[args.indexOf('-T') + 1]!;
      const cmdline = args[args.length - 1]!;
      if (/config\.toml/.test(cmdline)) return { status: 0, stdout: `token = "tok-${svc}"\n`, stderr: '' };
      if (/machine_id/.test(cmdline)) return { status: 0, stdout: `${machineIds[svc]}\n`, stderr: '' };
      if (/agent list/.test(cmdline)) return { status: 0, stdout: JSON.stringify({ agents: [{ name: 'kiro', managed: true, state: 'running' }] }), stderr: '' };
      // Board #250's pairing cell: gw-b mints, gw-a pairs from stdin, lists, gw-b revokes.
      if (/gateway pair/.test(cmdline)) return { status: 0, stdout: 'works ONCE\nhttp://gw-b:9899/#?addr=ws%3A%2F%2Fgw-b%3A9899&pair=CODECODECODECODECODECODECODECODE&sk=k&socket=\n', stderr: '' };
      if (/setup --pair -$/.test(cmdline)) { paired = o?.input?.includes('pair=CODE') ?? false; return { status: 0, stdout: 'paired with ws://gw-b:9899 as device d1\n', stderr: '' }; }
      if (/gateway devices --output json/.test(cmdline)) return { status: 0, stdout: JSON.stringify({ devices: [{ id: 'd1', name: 'gw-a' }] }), stderr: '' };
      if (/devices revoke d1/.test(cmdline)) { revoked = true; return { status: 0, stdout: 'revoked d1\n', stderr: '' }; }
      if (/devices\/gw-b_9899\.key/.test(cmdline)) return { status: 0, stdout: JSON.stringify({ device_private_key: 'KEYKEYKEYKEYKEYKEYKEYKEYKEYKEYKEYKEY' }), stderr: '' };
      if (/--server ws:\/\/gw-b/.test(cmdline)) return paired && !revoked ? { status: 0, stdout: '{"projects":[{"name":"demo"}]}', stderr: '' } : { status: 3, stdout: '', stderr: revoked ? 'tmm: ws://gw-b:9899 refused this device: it was revoked' : 'tmm: auth rejected' };
      if (/--server ws:\/\/127\.0\.0\.1/.test(cmdline)) return { status: 0, stdout: '{"projects":[]}', stderr: '' };
      if (/--server ws:/.test(cmdline)) return { status: opts.hostProbe?.status ?? 2, stdout: '', stderr: opts.hostProbe?.stderr ?? 'tmm: server not reachable at ws://240.11.0.1:9899' };
    }
    return { status: 0, stdout: '', stderr: '' };
  };
  const logs: string[] = [];
  const run = (argv: string[] = [], extra: Record<string, unknown> = {}) =>
    runE2E({ argv, spawn: spawn as never, log: (s: string) => logs.push(s), env: { PATH: '/bin' }, onSignal: () => {}, project: P, ...extra });
  const smokeInputs = () => calls.flatMap((c, i) => (c.includes('run') ? [JSON.parse(inputs[i]!)] : []));
  return { calls, envs, inputs, logs, run, smokeInputs, isUp: () => isUp };
}

const composeCalls = (calls: string[][]) => calls.filter((c) => c[0] === 'docker' && c[1] === 'compose' && c[2] !== 'version');

test('a passing run: up, the smoke twice with the facts on stdin, PASS only after the final down; every call pinned to THIS run\'s project', async () => {
  const f = fakeDocker();
  assert.equal(await f.run(), 0, f.logs.join('\n'));
  const downs = f.calls.filter((c) => c.includes('down'));
  const upAt = f.calls.findIndex((c) => c.includes('up'));
  assert.equal(downs.length, 1, 'no pre-down: a new project is fresh by construction');
  assert.ok(f.calls.indexOf(downs[0]!) > upAt);
  for (const x of DOWN) assert.ok(downs[0]!.includes(x), `down carries ${x}`);
  const passAt = f.logs.findIndex((l) => /PASS/.test(l));
  const lastDownAt = f.logs.findIndex((l) => /compose down \(done\)/.test(l));
  assert.ok(lastDownAt >= 0 && passAt > lastDownAt, 'PASS is said after the machines are gone');
  assert.ok(!f.isUp());
  for (const c of composeCalls(f.calls)) assert.deepEqual(c.slice(1, 6), ['compose', '-p', P, '-f', 'docker/validator/compose.yaml'], c.join(' '));
  for (const c of composeCalls(f.calls)) assert.ok(!c.includes('docker/validator/compose.keep.yaml'), `nothing is published without --keep: ${c.join(' ')}`);
  for (const e of f.envs.filter(Boolean)) assert.equal(e!.TMM_E2E_TAG, P, 'the images are tagged by the run');
  assert.ok(f.calls.some((c) => c[0] === 'docker' && c[1] === 'network' && c.includes(`${P}_tmm`)));
  // The smoke: phase 1 builds its image and gets all three machines and the probe; phase 2 gets gw-b and what it was.
  const runs = f.calls.filter((c) => c.includes('run'));
  assert.deepEqual(runs.map((c) => c.slice(6)), [['run', '--build', '--rm', '-T', 'smoke'], ['run', '--rm', '-T', 'smoke'], ['run', '--rm', '-T', 'smoke']]);
  const [one, two, three] = f.smokeInputs();
  // Board #250: the third smoke judges the pairing; the link went on gw-a's STDIN, never in an argv.
  assert.deepEqual([three.pairing.before.status, three.pairing.over.status, three.pairing.after.status], [3, 0, 3]);
  assert.ok(f.calls.every((c) => !c.join(' ').includes('pair=CODE')), 'the link is never in an argv');
  assert.deepEqual(one.machines.map((m: { name: string }) => m.name), SERVICES);
  assert.deepEqual(one.machines[0], { name: 'gw-a', token: 'tok-gw-a', fileId: 'm-a', agents: { agents: [{ name: 'kiro', managed: true, state: 'running' }] } });
  assert.equal(one.probe.hostAddr, '240.11.0.1');
  assert.deepEqual([one.probe.control.status, one.probe.host.status], [0, 2]);
  assert.deepEqual(two, { machines: [{ name: 'gw-b', token: 'tok-gw-b', fileId: 'm-b', agents: { agents: [{ name: 'kiro', managed: true, state: 'running' }] } }], before: { name: 'gw-b', fileId: 'm-b', token: 'tok-gw-b' } });
  const restartAt = f.calls.findIndex((c) => c.includes('restart'));
  assert.ok(f.calls.indexOf(runs[0]!) < restartAt && restartAt < f.calls.indexOf(runs[1]!));
});

test('the host opens no socket and judges nothing, and a token is never in an argv or an environment', async () => {
  const src = await read('scripts/e2e-docker.mjs');
  const host = src.slice(src.indexOf('export async function runE2E('), src.indexOf('const isMain = '));
  assert.doesNotMatch(host, /\blogin\(|getUi\(|loginAndList\(|fetchUi\(|WebSocket|fetch\(|judge[A-Z]\w*\(/u, 'every network assertion and every verdict is the smoke container\'s');
  const f = fakeDocker();
  assert.equal(await f.run(), 0);
  for (const c of f.calls) assert.ok(!c.join(' ').includes('tok-gw'), `no token in an argv: ${c.join(' ')}`);
  for (const e of f.envs) assert.ok(!Object.values(e ?? {}).some((v) => String(v).includes('tok-gw')), 'no token in an environment');
  assert.ok(f.inputs.some((i) => i?.includes('tok-gw-a')), 'the tokens travel on the smoke\'s stdin');
});

test('a hostile COMPOSE_PROJECT_NAME in the shell never reaches docker, and -p still pins every call', async () => {
  const f = fakeDocker();
  assert.equal(await f.run([], { env: { PATH: '/bin', COMPOSE_PROJECT_NAME: 'owner-stack', COMPOSE_FILE: 'owner.yml' } }), 0, f.logs.join('\n'));
  for (const e of f.envs) { assert.equal(e?.COMPOSE_PROJECT_NAME, undefined); assert.equal(e?.COMPOSE_FILE, undefined); }
  for (const c of composeCalls(f.calls)) assert.ok(c.includes('-p') && c[c.indexOf('-p') + 1] === P, c.join(' '));
});

test('a red smoke fails the run with the phase named, and still tears down', async () => {
  for (const [smokes, want] of [[[1, 0], /the smoke exited 1/], [[0, 1], /after the restart: the smoke exited 1/]] as Array<[number[], RegExp]>) {
    const f = fakeDocker({ smoke: smokes });
    assert.equal(await f.run(), 1);
    assert.ok(f.logs.some((l) => want.test(l)), f.logs.join('\n'));
    assert.ok(!f.logs.some((l) => /PASS/.test(l)));
    assert.ok(f.calls.some((c) => c.includes('down')), 'still torn down');
    assert.ok(!f.isUp());
  }
});

test('a smoke that passed but whose down failed is a FAIL that names both', async () => {
  const f = fakeDocker({ down: 1 });
  assert.equal(await f.run(), 1);
  assert.ok(f.logs.some((l) => /FAIL: the smoke passed but down exited 1/.test(l)), f.logs.join('\n'));
  assert.ok(f.logs.some((l) => l.includes(downCommand(P))), 'the clean-up command is printed');
  assert.ok(!f.logs.some((l) => /PASS/.test(l)));
});

test('up failed and the down after it failed too: non-zero, logs shown, both errors kept', async () => {
  const f = fakeDocker({ up: 1, down: 1 });
  assert.equal(await f.run(), 1);
  assert.ok(f.calls.some((c) => c.includes('logs')), 'the failing machines\' logs are shown');
  assert.ok(f.logs.some((l) => /compose up exited 1/.test(l)));
  assert.ok(f.logs.some((l) => /down exited 1/.test(l)));
  assert.ok(!f.calls.some((c) => c.includes('run')), 'no smoke on machines that never came up');
});

test('runE2E refuses without compose', async () => {
  const none = (cmd: string, args: string[]) => (args[1] === 'version' ? { status: 1, stdout: '', stderr: 'no plugin' } : { status: 0, stdout: '' });
  const logs: string[] = [];
  assert.equal(await runE2E({ argv: [], spawn: none as never, log: (s: string) => logs.push(s), env: {}, onSignal: () => {}, project: P }), 1);
  assert.match(logs[0]!, /docker compose is not available/);
});

test('--keep publishes loopback ports, leaves the rig up and prints both ways in and the down that ends it', async () => {
  const f = fakeDocker();
  assert.equal(await f.run(['--keep']), 0, f.logs.join('\n'));
  assert.ok(!f.calls.some((c) => c.includes('down')), '--keep: no down');
  assert.ok(f.isUp());
  for (const c of composeCalls(f.calls)) assert.deepEqual(c.slice(4, 8), ['-f', 'docker/validator/compose.yaml', '-f', 'docker/validator/compose.keep.yaml'], c.join(' '));
  assert.ok(f.logs.some((l) => l.includes(`network ${P}_tmm`)), f.logs.join('\n'));
  assert.ok(f.logs.some((l) => /gw-a\s+ws:\/\/gw-a:9899\s+ws:\/\/127\.0\.0\.1:32761\s+token tok-gw-a/.test(l)), 'the in-network address, the loopback port read back from docker, the token');
  assert.ok(f.logs.some((l) => l.includes(downCommand(P, true))), 'how to end it');
  assert.ok(!f.logs.some((l) => /after this failure/.test(l)), 'a pass is not a failure');
});

test('--keep after a FAILURE says the machines are still up and how to end them', async () => {
  const f = fakeDocker({ smoke: [1] });
  assert.equal(await f.run(['--keep']), 1);
  assert.ok(f.logs.some((l) => l.includes(`--keep: the machines stay up after this failure; end them with ${downCommand(P, true)}`)), f.logs.join('\n'));
  assert.ok(f.isUp());
});

test('a signal mid-run tears down (unless --keep) and exits 130; a down that fails there names the clean-up', async () => {
  for (const [argv, down, expectDown] of [[[], 0, true], [['--keep'], 0, false], [[], 1, true]] as Array<[string[], number, boolean]>) {
    let handler: ((sig: string) => void) | undefined;
    let afterHandler: string[] = [];
    const f = fakeDocker({ down, onRestart: () => { handler?.('SIGTERM'); afterHandler = [...f.logs]; } });
    const exits: number[] = [];
    const realExit = process.exit;
    (process as unknown as { exit: (c: number) => void }).exit = (c: number) => { exits.push(c); };
    try {
      await f.run(argv, { onSignal: (h: (sig: string) => void) => { handler = h; } });
    } finally {
      process.exit = realExit;
    }
    assert.deepEqual(exits, [130], JSON.stringify(argv));
    const at = afterHandler.findIndex((l) => /\[e2e:docker\] SIGTERM/.test(l));
    assert.ok(at >= 0);
    const fromHandler = afterHandler.slice(at);
    assert.equal(fromHandler.some((l) => /compose down \(SIGTERM\)/.test(l)), expectDown, `${JSON.stringify(argv)}: ${fromHandler.join('\n')}`);
    if (down) assert.ok(fromHandler.some((l) => l.includes(`down exited 1; the environment may be left behind — ${downCommand(P)}`)), fromHandler.join('\n'));
  }
});

// ── Board #138: the smoke's half, in the rig's network ──

test('the smoke logs in to each gateway BY NAME on the rig\'s network and judges what the host read', async () => {
  const urls: string[] = [];
  const login = async (url: string, token: string) => { urls.push(`${url} ${token}`); return { machineId: `m-${url.slice(5, 9).slice(-1)}`, sessions: ['demo'] }; };
  const getUi = async (url: string) => { urls.push(url); return { status: 200, html: true }; };
  const agents = { agents: [{ name: 'kiro', managed: true, state: 'running' }] };
  const machines = SERVICES.map((name) => ({ name, token: `tok-${name}`, fileId: `m-${name.slice(-1)}`, agents }));
  const probe = { hostAddr: '240.11.0.1', control: { status: 0, stdout: '{"projects":[]}', stderr: '' }, host: { status: 2, stdout: '', stderr: 'tmm: server not reachable at ws://240.11.0.1:9899' } };
  const logs: string[] = [];
  assert.deepEqual(await smoke({ machines, probe }, { login, getUi, log: (l: string) => logs.push(l) }), [], logs.join('\n'));
  assert.deepEqual(urls, SERVICES.flatMap((n) => [`ws://${n}:9899 tok-${n}`, `http://${n}:9899/`]));
  // Each judgement still holds: a wrong id, a shared token, a host that answered.
  const wrong = await smoke({ machines: [{ ...machines[0]!, fileId: 'm-z' }] }, { login, getUi, log: () => {} });
  assert.match(wrong[0]!, /gw-a: login says machine m-a, the container's file says m-z/);
  const shared = await smoke({ machines: [machines[0]!, { ...machines[1]!, token: 'tok-gw-a' }] }, { login, getUi, log: () => {} });
  assert.deepEqual(shared, ['gw-b and gw-a share a token']);
  const reached = await smoke({ machines: [], probe: { ...probe, host: { status: 0, stdout: '{"projects":[]}', stderr: '' } } }, { login, getUi, log: () => {} });
  assert.match(reached[0]!, /LISTED the host gateway/);
  const dead = await smoke({ machines: [machines[0]!] }, { login: async () => { throw new Error('ws://gw-a:9899: websocket error (nothing listening, or not a websocket)'); }, getUi, log: () => {} });
  assert.deepEqual(dead, ['gw-a: ws://gw-a:9899: websocket error (nothing listening, or not a websocket)'], 'a gateway that does not answer is a problem, not a crash');
});

test('phase 2: the restarted machine keeps its id and its token', async () => {
  const getUi = async () => ({ status: 200, html: true });
  const agents = { agents: [{ name: 'kiro', managed: true, state: 'running' }] };
  const after = { name: 'gw-b', token: 'tok-gw-b', fileId: 'm-b', agents };
  const before = { name: 'gw-b', fileId: 'm-b', token: 'tok-gw-b' };
  const same = async () => ({ machineId: 'm-b', sessions: ['demo'] });
  assert.deepEqual(await smoke({ machines: [after], before }, { login: same, getUi, log: () => {} }), []);
  const other = async () => ({ machineId: 'm-new', sessions: ['demo'] });
  const moved = await smoke({ machines: [{ ...after, fileId: 'm-new' }], before }, { login: other, getUi, log: () => {} });
  assert.deepEqual(moved, ['gw-b: machine_id changed across a restart (m-b → m-new)']);
  const retok = await smoke({ machines: [{ ...after, token: 'tok-new' }], before }, { login: same, getUi, log: () => {} });
  assert.deepEqual(retok, ['gw-b: token changed across a restart']);
  const lost = await smoke({ machines: [{ ...after, agents: { agents: [] } }], before }, { login: same, getUi, log: () => {} });
  assert.match(lost[0]!, /^gw-b after restart: no agent "kiro"/);
});

// ── Board #368 review P2-C: the image has no .git, so it is handed the revision ──

test('the e2e image is handed the checkout\'s PUBLIC source revision as build args, so a build at commit A can differ from a UI built at B', async () => {
  const dockerfile = await read('docker/validator/Dockerfile');
  const yaml = await read(composeFile);
  // Both stages that bake an identity (vite for the UI, cargo for build.rs) take it.
  assert.equal(dockerfile.match(/^ARG SOURCE_COMMIT=$/gm)?.length, 2);
  assert.equal(dockerfile.match(/^ARG SOURCE_TIME=$/gm)?.length, 2);
  assert.equal(dockerfile.match(/^ENV SOURCE_COMMIT=\$SOURCE_COMMIT SOURCE_TIME=\$SOURCE_TIME$/gm)?.length, 2);
  assert.ok(dockerfile.indexOf('ENV SOURCE_COMMIT') < dockerfile.indexOf('RUN pnpm exec vite build'), 'set before the UI build runs');
  assert.ok(dockerfile.lastIndexOf('ENV SOURCE_COMMIT') < dockerfile.indexOf('cargo build'), 'and before cargo does');
  assert.match(yaml, /args:\s*\n\s+SOURCE_COMMIT: \$\{SOURCE_COMMIT:-\}\s*\n\s+SOURCE_TIME: \$\{SOURCE_TIME:-\}/u);
  // Still no way to carry a .git or a host path in: the context and ignore file are as before.
  assert.doesNotMatch(dockerfile, /COPY[^\n]*\.git\b/u);
  const ignore = await read('.dockerignore');
  assert.match(ignore, /^\.git$/m, '.git stays out of the context');
});

test('sourceRevisionEnv: the checkout\'s short commit and the UTC minute; the caller\'s own win; git failing adds no commit', () => {
  const at = new Date('2026-10-14T07:40:59.999Z');
  const ok = (cmd: string, args: string[]) => ({ status: 0, stdout: '46392f16\n' });
  assert.deepEqual(sourceRevisionEnv({ PATH: '/bin' }, ok as any, at), { PATH: '/bin', SOURCE_COMMIT: '46392f16', SOURCE_TIME: '2026-10-14 07:40' });
  // The git call is the plain short-hash one, in the checkout.
  let seen: unknown[] = [];
  sourceRevisionEnv({}, ((...a: unknown[]) => { seen = a; return { status: 0, stdout: 'abcdef12' }; }) as any, at);
  assert.deepEqual(seen.slice(0, 2), ['git', ['rev-parse', '--short=8', 'HEAD']]);
  // "Build the image as commit A": the caller's value is kept, git is not even asked.
  const asked: string[] = [];
  const kept = sourceRevisionEnv({ SOURCE_COMMIT: 'aaaaaaaa', SOURCE_TIME: '2025-01-01 00:00' }, (() => { asked.push('git'); return { status: 0, stdout: 'ffffffff' }; }) as any, at);
  assert.deepEqual([kept.SOURCE_COMMIT, kept.SOURCE_TIME, asked.length], ['aaaaaaaa', '2025-01-01 00:00', 0]);
  // git missing/failing: no commit at all (the build says dev), the time is still the clock.
  const none = sourceRevisionEnv({}, (() => ({ status: 128, stdout: '' })) as any, at);
  assert.deepEqual(none, { SOURCE_TIME: '2026-10-14 07:40' });
  const junk = sourceRevisionEnv({ SOURCE_COMMIT: 'not a hash; rm -rf /' }, (() => ({ status: 0, stdout: 'zzz' })) as any, at);
  assert.equal(junk.SOURCE_COMMIT, undefined, 'a value that is not a hash never reaches a build arg');
});

test('--inside outside the smoke image refuses BEFORE it reads its facts or opens anything, and says how the smoke is started', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'e2e-inside-'));
  try {
    let read = false;
    const stdin = { async *[Symbol.asyncIterator]() { read = true; yield '{"machines":[]}'; } };
    const logs: string[] = [];
    assert.equal(await inside({ stdin, log: (l: string) => logs.push(l), marker: join(dir, 'absent') }), 96);
    assert.equal(read, false, 'the facts on stdin are not read');
    assert.match(logs.join('\n'), /REFUSED.*smoke container.*pnpm run test:e2e:docker/su);
    assert.ok(!logs.some((l) => /smoke\] ok/.test(l)), 'never "ok"');
    // Marked (the image's file): it reads its facts and judges them.
    writeFileSync(join(dir, 'marker'), '');
    const marked: string[] = [];
    assert.equal(await inside({ stdin, log: (l: string) => marked.push(l), marker: join(dir, 'marker') }), 0);
    assert.equal(read, true);
    assert.deepEqual(marked, ['[e2e:smoke] ok']);
  } finally { rmSync(dir, { recursive: true, force: true }); }
});


// Board #250: the cross-machine pairing's verdict. Needles are made at run time (NOLIT).
test('the pairing passes only on the device road with no token, a refusal after the revoke, and no secret said (#250)', async () => {
  const { judgePairing } = await import('./e2e-docker.mjs');
  const { randomBytes } = await import('node:crypto');
  const code = randomBytes(24).toString('base64url'), key = randomBytes(32).toString('base64url');
  const ok = () => ({
    before: { status: 3, stdout: '', stderr: 'auth rejected' },
    pair: { status: 0, stdout: 'paired with ws://gw-b:9899 as device ab12', stderr: '' },
    over: { status: 0, stdout: '{"projects":[{"name":"demo"}]}', stderr: '' },
    after: { status: 3, stdout: '', stderr: 'ws://gw-b:9899 refused this device: it was revoked' },
    device: 'ab12',
    secrets: [code, key],
    controls: { code: true, key: true },
    said: ['a line', 'gw-b log'],
  });
  assert.deepEqual(judgePairing(ok()), []);
  const bad = [
    [(f) => { f.before.status = 0; }, /before the pairing/u],
    [(f) => { f.pair.status = 1; }, /setup --pair/u],
    [(f) => { f.over.stdout = '{"projects":[]}'; }, /device road/u],
    [(f) => { f.device = ''; }, /no device/u],
    [(f) => { f.after.status = 0; }, /after the revoke/u],
    [(f) => { f.said.push(`gateway: pair=${code}`); }, /secret 0/u],
    [(f) => { f.said.push(key); }, /secret 1/u],
    [(f) => { f.controls.code = false; }, /positive control/u],
    [(f) => { f.secrets.push(''); }, /too short/u],
  ];
  // A verdict is a fixed sentence: a step whose stderr holds the code fails with a verdict that does not
  // hold it, nor any of the tool's words (validator-2 on 58f90099; leader).
  const leaky = ok(); leaky.pair.status = 1; leaky.pair.stderr = `tmm: bad link http://gw-b/#?pair=${code} xyzzy`;
  const said = judgePairing(leaky);
  assert.ok(said.some((p) => /setup --pair on gw-a exited 1: another error/u.test(p)), said.join('; '));
  assert.ok(said.every((p) => !p.includes(code) && !p.includes('xyzzy')), 'no verdict quotes the tool');
  for (const [spoil, want] of bad) {
    const f = ok(); spoil(f);
    assert.ok(judgePairing(f).some((p) => want.test(p)), String(want));
  }
});
