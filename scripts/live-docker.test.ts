// Board #55 (owner, 2026-11-06 15:07): live checks with real agent CLIs run only in Docker. The
// rig proves it left this host alone by hashing an ALLOW-LIST of the user's config, credential and
// link paths before and after (orchestrator 15:15: not "everything minus exclusions", which the
// user's own CLIs' session and history writes would turn into false alarms).
import assert from 'node:assert/strict';
import { chmodSync, mkdirSync, mkdtempSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { catalogueName, hostChanges, hostSnapshot, liveRunArgs, mountArg, stagedCatalogues, stagedCredentials, unmountable } from './live-docker.mjs';

const fakeHome = (root: string) => {
  const home = join(root, 'home');
  for (const d of ['.codex', '.claude', '.local/bin', '.config/teammux', '.codex/sessions']) mkdirSync(join(home, d), { recursive: true });
  writeFileSync(join(home, '.codex', 'config.toml'), 'model = "x"\n');
  writeFileSync(join(home, '.codex', 'personal.config.toml'), 'p\n');
  writeFileSync(join(home, '.claude', 'settings.json'), '{}\n');
  writeFileSync(join(home, '.claude.json'), '{}\n');
  writeFileSync(join(home, '.config', 'teammux', 'config.toml'), 'port = 1\n');
  writeFileSync(join(home, '.local', 'bin', 'real-tool'), '#!/bin/sh\n');
  symlinkSync(join(home, '.local', 'bin', 'real-tool'), join(home, '.local', 'bin', 'claude'));
  return home;
};

test('the snapshot covers exactly the allow-list, with links recorded by target and absent paths as absent (#55)', () => {
  const root = mkdtempSync(join(tmpdir(), 'live-docker-test-'));
  try {
    const home = fakeHome(root);
    const snap = hostSnapshot(home);
    assert.deepEqual(Object.keys(snap).sort(), [
      '.claude.json', '.claude/settings.json', '.codex/.env', '.codex/auth.json', '.codex/config.toml', '.codex/personal.config.toml',
      '.config/teammux/config.toml', '.local/bin/claude',
    ].sort().map((p) => join(home, p)));
    assert.equal(snap[join(home, '.local/bin/claude')], `link → ${join(home, '.local/bin/real-tool')}`);
    assert.equal(snap[join(home, '.codex/.env')], null, 'absent is recorded as absent');
    assert.match(String(snap[join(home, '.codex/config.toml')]), /^sha256:[0-9a-f]{64}$/u);
  } finally { rmSync(root, { recursive: true, force: true }); }
});

test("the user's own CLI writing its sessions and history is not a change; a config, credential or link change is, by path (#55)", () => {
  const root = mkdtempSync(join(tmpdir(), 'live-docker-test-'));
  try {
    const home = fakeHome(root);
    const before = hostSnapshot(home);
    writeFileSync(join(home, '.codex', 'sessions', 'rollout.jsonl'), '{}\n');
    writeFileSync(join(home, '.codex', 'history.jsonl'), 'x\n');
    assert.deepEqual(hostChanges(before, hostSnapshot(home)), []);
    writeFileSync(join(home, '.codex', 'config.toml'), 'base_url = "http://127.0.0.1:19954/v1"\n');
    rmSync(join(home, '.local', 'bin', 'claude'));
    symlinkSync('/tmp/deleted/claude', join(home, '.local', 'bin', 'claude'));
    writeFileSync(join(home, '.codex', 'auth.json'), '{}\n');
    symlinkSync('/x', join(home, '.local', 'bin', 'codex'));
    assert.deepEqual(hostChanges(before, hostSnapshot(home)), [
      `${join(home, '.codex/auth.json')} appeared`,
      `${join(home, '.codex/config.toml')} changed`,
      `${join(home, '.local/bin/claude')} changed (link → ${join(home, '.local/bin/real-tool')} is now link → /tmp/deleted/claude)`,
      `${join(home, '.local/bin/codex')} appeared`,
    ]);
  } finally { rmSync(root, { recursive: true, force: true }); }
});

test('an unreadable path is a failure that names it, never absent or unchanged (#48 rule, #55)', { skip: process.getuid?.() === 0 ? 'root reads everything' : false }, () => {
  const root = mkdtempSync(join(tmpdir(), 'live-docker-test-'));
  try {
    const home = fakeHome(root);
    chmodSync(join(home, '.codex', 'config.toml'), 0o000);
    chmodSync(join(home, '.local', 'bin'), 0o000);
    try {
      assert.throws(() => hostSnapshot(home), (e: Error) => e.message.includes(join(home, '.codex/config.toml')) && e.message.includes(join(home, '.local/bin')) && e.message.includes('EACCES'));
    } finally {
      chmodSync(join(home, '.codex', 'config.toml'), 0o644);
      chmodSync(join(home, '.local', 'bin'), 0o755);
    }
  } finally { rmSync(root, { recursive: true, force: true }); }
});

// AC2: credentials enter only at `docker run`, by NAME: Docker copies each value from the caller's
// environment, so no value is ever in an argv, a log, the image or a file in the image.
test('docker run gets each allow-listed credential by NAME only, never its value, and an unset one is named (#55)', () => {
  const env = { UST_API_KEY: 'sk-SECRET-1', ANTHROPIC_AUTH_TOKEN: 'tok-SECRET-2', ANTHROPIC_BASE_URL: 'https://p.example', HOME: '/home/u', OTHER_SECRET: 'nope', UST_BASE_URL: 'https://not-passed' };
  const { args, missing } = liveRunArgs({ image: 'tmm-live:test', env, need: ['UST_API_KEY', 'ANTHROPIC_AUTH_TOKEN'], check: 'smoke' });
  const joined = args.join('\0');
  for (const v of ['sk-SECRET-1', 'tok-SECRET-2', 'https://p.example', 'nope', '/home/u', 'https://not-passed']) assert.ok(!joined.includes(v), `no value in the argv: ${v}`);
  assert.deepEqual(args.filter((a, i) => args[i - 1] === '-e').sort(), ['ANTHROPIC_AUTH_TOKEN', 'ANTHROPIC_BASE_URL', 'UST_API_KEY']);
  assert.ok(!args.some((a) => a.startsWith('-v') || a.startsWith('--mount') || a.startsWith('--volume')), 'nothing of the host is mounted without a stage list');
  assert.ok(args.includes('--rm') && args.at(-2) === 'tmm-live:test' && args.at(-1) === 'smoke');
  assert.deepEqual(missing, []);
  assert.deepEqual(liveRunArgs({ image: 'i', env: { UST_API_KEY: 'x' }, need: ['UST_API_KEY', 'ANTHROPIC_AUTH_TOKEN'], check: 'smoke' }).missing, ['ANTHROPIC_AUTH_TOKEN']);
  assert.deepEqual(liveRunArgs({ image: 'i', env: { UST_API_KEY: '' }, need: ['UST_API_KEY'], check: 'smoke' }).missing, ['UST_API_KEY'], 'an empty value is unset');
});

// Owner, 15:26: copy or map the credentials from this system. Only the measured files, each
// READ-ONLY into a staging dir; the container copies them into its own HOME, so a CLI writes only
// its copy and nothing can be written back.
test('only the staged credential files are mounted, each read-only, never a directory, HOME, the gateway config or a socket (#55)', () => {
  const root = mkdtempSync(join(tmpdir(), 'live-docker-test-'));
  try {
    const home = fakeHome(root);
    const stage = stagedCredentials(home);
    assert.deepEqual(stage.map((s) => s.dest), ['codex/config.toml', 'codex/personal.config.toml', 'claude/settings.json'], 'present files only; absent ones are not mounted');
    const { args } = liveRunArgs({ image: 'i', env: {}, check: 'smoke', stage });
    const mounts = args.filter((_, i) => args[i - 1] === '--mount');
    assert.deepEqual(mounts, stage.map((s) => `type=bind,src=${s.src},dst=/stage/${s.dest},readonly`));
    for (const m of mounts) assert.ok(!m.includes('.config/teammux') && !m.includes('.sock') && !m.endsWith(`src=${home},`), m);
    rmSync(join(home, '.codex', 'config.toml'));
    symlinkSync('/etc/passwd', join(home, '.codex', 'config.toml'));
    assert.throws(() => stagedCredentials(home), /config\.toml.*not a regular file/su, 'a link is never followed into a mount');
  } finally { rmSync(root, { recursive: true, force: true }); }
});

// validator-2 on e03f402a: a listable but unsearchable ~/.local/bin (0400) let readdir succeed and
// every lstat fail, and the failed lstat was taken for "not a link", so its links vanished from both
// snapshots and no change could be seen.
test('a listable but unsearchable link dir fails by path, never hides its links (#55)', { skip: process.getuid?.() === 0 ? 'root reads everything' : false }, () => {
  const root = mkdtempSync(join(tmpdir(), 'live-docker-test-'));
  try {
    const home = fakeHome(root);
    chmodSync(join(home, '.local', 'bin'), 0o400);
    try {
      assert.throws(() => hostSnapshot(home), (e: Error) => e.message.includes(join(home, '.local/bin/claude')) && e.message.includes('EACCES'));
    } finally { chmodSync(join(home, '.local', 'bin'), 0o755); }
  } finally { rmSync(root, { recursive: true, force: true }); }
});

// Board #166: codex 0.166's own catalogue has no gpt-6.2, so the user's config names one
// (model_catalog_json). The rig staged the config but not the file it names, and codex in the rig
// ended with "No such file or directory". Each catalogue a staged codex config names is staged with
// it, read-only, or the run is refused before docker, naming the config and the path.
const withCatalogues = (root: string) => {
  const home = fakeHome(root);
  const cat = join(home, '.codex', 'cat.json');
  writeFileSync(cat, '{"models":[{"slug":"m1"}]}\n');
  writeFileSync(join(home, '.codex', 'config.toml'), `model = "x"\n# model_catalog_json = "/commented/out.json"\nmodel_catalog_json = "${cat}"\n`);
  writeFileSync(join(home, '.codex', 'personal.config.toml'), `model_catalog_json = '${cat}'   # the same file, a literal string\n`);
  return { home, cat };
};
test('each catalogue a staged codex config names is staged once, read-only; a commented line is no assignment (#166)', () => {
  const root = mkdtempSync(join(tmpdir(), 'live-docker-test-'));
  try {
    const { home, cat } = withCatalogues(root);
    const stage = stagedCatalogues(home);
    assert.deepEqual(stage.map((s) => [s.src, s.dest]), [[cat, `codex-catalog/${catalogueName(cat)}`]], 'one path named by two configs: staged once; the commented one is not staged');
    assert.deepEqual(stage[0]!.configs, [join(home, '.codex/config.toml'), join(home, '.codex/personal.config.toml')]);
    assert.match(catalogueName(cat), /^[0-9a-f]{16}\.json$/u);
    const { args } = liveRunArgs({ image: 'i', env: {}, check: 'codex-models', stage });
    assert.ok(args.includes(`type=bind,src=${cat},dst=/stage/codex-catalog/${catalogueName(cat)},readonly`), 'read-only, under /stage, never at the path the config names');
    assert.ok(args.includes(`TMM_LIVE_CATALOGUES=${JSON.stringify([[cat, catalogueName(cat)]])}`), 'the pairs the host read, handed by value');
    assert.ok(!liveRunArgs({ image: 'i', env: {}, check: 'smoke', stage: stagedCredentials(home) }).args.some((a) => a.startsWith('TMM_LIVE_CATALOGUES')), 'none without a catalogue');
  } finally { rmSync(root, { recursive: true, force: true }); }
});

test('a named catalogue the rig cannot stage refuses the run before docker, naming the config and the path (#166)', () => {
  const cases: [string, (home: string, cat: string) => string, RegExp][] = [
    ['absent', (_h, cat) => { rmSync(cat); return `"${cat}"`; }, /absent/u],
    ['a link', (h, cat) => { const l = join(h, '.codex', 'link.json'); symlinkSync(cat, l); return `"${l}"`; }, /not a regular file/u],
    ['a directory', (h) => { const d = join(h, '.codex', 'dir.json'); mkdirSync(d); return `"${d}"`; }, /not a regular file/u],
    ['relative', () => '"cat.json"', /relative or ~ path/u],
    ['~', () => '"~/.codex/cat.json"', /relative or ~ path/u],
    ['not one string', () => '"a" + "b"', /not one plain string/u],
  ];
  for (const [what, make, why] of cases) {
    const root = mkdtempSync(join(tmpdir(), 'live-docker-test-'));
    try {
      const { home, cat } = withCatalogues(root);
      const value = make(home, cat);
      writeFileSync(join(home, '.codex', 'personal.config.toml'), `model_catalog_json = ${value}\n`);
      if (what !== 'absent') writeFileSync(join(home, '.codex', 'config.toml'), 'model = "x"\n');
      assert.throws(() => stagedCatalogues(home), (e: Error) => e.message.includes(join(home, '.codex/personal.config.toml')) && why.test(e.message) && e.message.includes('before docker'), what);
    } finally { rmSync(root, { recursive: true, force: true }); }
  }
});

test('an unreadable catalogue refuses by path (#166)', { skip: process.getuid?.() === 0 ? 'root reads everything' : false }, () => {
  const root = mkdtempSync(join(tmpdir(), 'live-docker-test-'));
  try {
    const { home, cat } = withCatalogues(root);
    chmodSync(cat, 0o000);
    try { assert.throws(() => stagedCatalogues(home), (e: Error) => e.message.includes(cat) && /unreadable|EACCES/u.test(e.message)); } finally { chmodSync(cat, 0o644); }
  } finally { rmSync(root, { recursive: true, force: true }); }
});

test('the host snapshot covers every catalogue a staged config names, so a change during the run fails it (#166)', () => {
  const root = mkdtempSync(join(tmpdir(), 'live-docker-test-'));
  try {
    const { home, cat } = withCatalogues(root);
    const before = hostSnapshot(home);
    assert.match(String(before[cat]), /^sha256:/u);
    assert.equal(Object.hasOwn(before, '/commented/out.json'), false);
    writeFileSync(cat, '{"models":[{"slug":"m2"}]}\n');
    assert.deepEqual(hostChanges(before, hostSnapshot(home)), [`${cat} changed`]);
  } finally { rmSync(root, { recursive: true, force: true }); }
});

// Ruling 1: ONE reader of the configs' grammar, the host. The entrypoint only replaces the literal
// paths it was handed and fails, naming the line, when an assignment in its copies names anything else.
test('the container replaces only the handed paths and fails on any other catalogue line; it computes no names (#166)', () => {
  const sh = readFileSync(new URL('../docker/live/live-check.sh', import.meta.url), 'utf8');
  const block = sh.slice(sh.indexOf('# Board #166: each model catalogue'), sh.indexOf("' || exit 2"));
  assert.match(block, /JSON\.parse\(process\.env\.TMM_LIVE_CATALOGUES \|\| "\[\]"\)/u);
  assert.match(block, /names a catalogue the rig did not stage/u);
  assert.match(block, /process\.exit\(bad \? 2 : 0\)/u);
  assert.doesNotMatch(sh, /sha256|createHash/u, 'no second derivation of the staged names');
});

// Round 1 (validator note 5, leader ruling 2): docker reads --mount as ONE CSV record, so a source
// path it cannot carry literally is refused at the one place the argument is built, for every
// staged source, naming the path (and a catalogue's config); the grammar was measured on this host.
test('a source path docker\'s --mount record cannot carry is refused, naming it; one it can is mounted literally (#166 round 1)', () => {
  for (const ch of [',', '"', '\n', '\r']) {
    assert.ok(unmountable(`/h/.codex/a${ch}b.json`), JSON.stringify(ch));
    assert.throws(() => mountArg({ src: `/h/.codex/a${ch}b.json`, dest: 'codex-catalog/x.json', configs: ['/h/.codex/config.toml'] }),
      (e: Error) => e.message.includes(`/h/.codex/a${ch}b.json`) && e.message.includes('/h/.codex/config.toml') && e.message.includes('before docker'), JSON.stringify(ch));
  }
  assert.ok(unmountable('/h/.codex/trailing '), 'trailing whitespace is trimmed by the record');
  for (const ok of ['/h/.codex/with space.json', '/h/.codex/with=equals.json', '/h/.codex/tab\tin.json', "/h/.codex/single'quote.json"]) {
    assert.equal(unmountable(ok), null, ok);
    assert.equal(mountArg({ src: ok, dest: 'codex-catalog/x.json' }), `type=bind,src=${ok},dst=/stage/codex-catalog/x.json,readonly`);
  }
});

test('the rule holds for every staged source: a catalogue, and a credential under a HOME the record cannot carry (#166 round 1)', () => {
  const root = mkdtempSync(join(tmpdir(), 'live-docker-test-'));
  try {
    const { home } = withCatalogues(root);
    const bad = join(home, '.codex', 'a,b.json');
    writeFileSync(bad, '{"models":[{"slug":"m"}]}\n');
    writeFileSync(join(home, '.codex', 'personal.config.toml'), `model_catalog_json = "${bad}"\n`);
    const stage = [...stagedCredentials(home), ...stagedCatalogues(home)];
    assert.throws(() => liveRunArgs({ image: 'i', env: {}, check: 'smoke', stage }), (e: Error) => e.message.includes(bad) && e.message.includes(join(home, '.codex/personal.config.toml')));
    const comma = join(root, 'ho,me');
    mkdirSync(join(comma, '.codex'), { recursive: true });
    writeFileSync(join(comma, '.codex', 'config.toml'), 'model = "x"\n');
    assert.throws(() => liveRunArgs({ image: 'i', env: {}, check: 'smoke', stage: stagedCredentials(comma) }), (e: Error) => e.message.includes(join(comma, '.codex/config.toml')));
  } finally { rmSync(root, { recursive: true, force: true }); }
});

// Board #209 (incident #192, P5): live-check.sh drives bare `tmux`, so outside its image it refuses
// before anything runs. Run with a recording stand-in `tmux` first on PATH and a private HOME, so a
// broken refusal reaches only the stand-in.
test('live-check refuses to run outside its container, before any tmux call or write (#209)', (t) => {
  if (existsSync('/etc/teammux-live-rig')) { t.skip('this is the live rig itself'); return; }
  const root = mkdtempSync(join(tmpdir(), 'live-check-209-'));
  try {
    const bin = join(root, 'bin');
    mkdirSync(bin);
    const calls = join(root, 'tmux-calls');
    writeFileSync(join(bin, 'tmux'), `#!/bin/sh\necho "$@" >> '${calls}'\nexit 1\n`);
    chmodSync(join(bin, 'tmux'), 0o755);
    const home = join(root, 'home');
    mkdirSync(home);
    const script = new URL('../docker/live/live-check.sh', import.meta.url).pathname;
    const r = spawnSync('bash', [script, 'smoke'], { env: { PATH: `${bin}:/usr/bin:/bin`, HOME: home }, encoding: 'utf8', timeout: 20_000 });
    assert.equal(r.status, 2, r.stderr);
    assert.match(r.stderr, /^live-check: refused: it runs only inside the Docker live rig/u);
    assert.equal(existsSync(calls), false, 'no tmux call');
    assert.deepEqual(readdirSync(home), [], 'nothing written to HOME');
  } finally { rmSync(root, { recursive: true, force: true }); }
});

// Board #220 round 1 (ruling 220-3; testing.md § #406): every tmux destroy in live-check.sh spells
// a socket the script created itself on its own line, `tmux -S "${S:?}" kill-…` (an empty S aborts
// the line); the script refuses to go on unless S is the path it set and its own server answers there.
// Probes in the #220 checks go through ONE wrapper `T` naming the same -S; no bare tmux there at all.
test('live-check never destroys tmux without its own -S socket on the line, and the #220 checks run tmux only on it (#220)', () => {
  const sh = readFileSync(new URL('../docker/live/live-check.sh', import.meta.url), 'utf8');
  const code = sh.split('\n').map((l, i) => [i + 1, l.replace(/(^|\s)#.*$/u, '')] as const);
  const destroys = code.filter(([, l]) => /\bkill-(server|session|window|pane)\b/u.test(l));
  const unsocketed = destroys.filter(([, l]) => !/(^\s*|[;&|(]\s*)tmux -S "\$\{S:\?\}" kill-(server|session|window|pane)\b/u.test(l));
  assert.deepEqual(unsocketed, [], 'every destroy is tmux -S "${S:?}" kill-… on its own line');
  assert.ok(destroys.length >= 5, 'the restore checks kill their own server and windows');
  const defs = code.filter(([, l]) => /\bT\(\)\s*\{/u.test(l));
  assert.equal(defs.length, 1, 'one probe wrapper');
  assert.match(defs[0][1], /S=\/work\/tmm-220\/sock; T\(\)\s*\{\s*command tmux -S "\$S" "\$@";\s*\}/u, 'its socket is a path of its own, in the container');
  assert.match(sh, /if \[ "\$S" != \/work\/tmm-220\/sock \] \|\| \[ ! -S "\$S" \] \|\| ! T has-session 2>\/dev\/null; then\n[^\n]*refused[^\n]*exit 2/u, 'it refuses to go on without its own server on S');
  const start = sh.indexOf('\nown_tmux() {');
  const end = sh.indexOf('\n', sh.indexOf('\nif [ "$check" = restore-pi ]; then') + 1);
  const close = sh.indexOf('\nfi\n', end);
  assert.ok(start > 0 && close > start, 'the #220 blocks are found');
  const block = sh.slice(start, close).split('\n').map((l) => l.replace(/(^|\s)#.*$/u, ''));
  const bare = block.filter((l) => /(^|[;&|({]\s*|\$\(\s*|\b(then|do|else)\s+)tmux\s/u.test(l) && !/command tmux -S "\$S"|tmux -S "\$\{S:\?\}" kill-/u.test(l));
  assert.deepEqual(bare, [], 'no bare tmux in the #220 checks');
});
