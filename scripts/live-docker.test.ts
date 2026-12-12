// Board #55 (owner, 2026-11-06 15:07): live checks with real agent CLIs run only in Docker. The
// rig proves it left this host alone by hashing an ALLOW-LIST of the user's config, credential and
// link paths before and after (orchestrator 15:15: not "everything minus exclusions", which the
// user's own CLIs' session and history writes would turn into false alarms).
import assert from 'node:assert/strict';
import { chmodSync, mkdirSync, mkdtempSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { randomBytes } from 'node:crypto';
import { fileURLToPath } from 'node:url';
import test from 'node:test';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { FIELDS, TEMPLATES, grammar, stepNames } from '../docker/live/kiro-export.mjs';
import { catalogueName, hostChanges, hostSnapshot, liveRunArgs, mountArg, stagedCatalogues, stagedCredentials, stagedKiro, unmountable, CREDENTIALS_PREFIX, ENTRY, EXITS, KILL_DEADLINE_MS, KILL_GRACE_S, LIFETIME_S, CLIENT_DEADLINE_MS, LINE_CAP, NUMBER_DIGITS, lineFilter, prefixOf, runFiltered, scriptsOf, sharedState, vocabulary } from './live-docker.mjs';
import { EventEmitter } from 'node:events';
import { PassThrough } from 'node:stream';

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
  // Board #224: EVERY -e argument, exactly: the three names, and the passed NAMES once for the entrypoint's login
  // profile; no value of any kind (the reviewer's early read: one assertion over all of them).
  assert.deepEqual(args.filter((a, i) => args[i - 1] === '-e').sort(), ['ANTHROPIC_AUTH_TOKEN', 'ANTHROPIC_BASE_URL', 'TMM_LIVE_CREDENTIAL_NAMES=UST_API_KEY,ANTHROPIC_BASE_URL,ANTHROPIC_AUTH_TOKEN', 'UST_API_KEY']);
  assert.ok(!args.some((a) => a.startsWith('-v') || a.startsWith('--mount') || a.startsWith('--volume')), 'nothing of the host is mounted without a stage list');
  // #283 (H): the image is followed by the hard lifetime's arguments, then the entry and the check.
  assert.ok(args.includes('--rm') && args.at(-5) === 'tmm-live:test' && args.at(-2) === 'live-check' && args.at(-1) === 'smoke');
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

// Board #226 (ruling 226-4): kiro-v3 gets ONLY KIRO_API_KEY by name, none of the other CLIs' credentials, and its
// turns only when asked; the host's kiro-cli is staged read-only as /stage/kiro/kiro-cli, a link refused.
test('kiro-v3 passes only its own key by name and stages the kiro binary alone (#226)', () => {
  const env = { KIRO_API_KEY: 'k', UST_API_KEY: 'u', ANTHROPIC_AUTH_TOKEN: 'a' };
  const { args, missing } = liveRunArgs({ image: 'i', env, need: ['KIRO_API_KEY'], check: 'kiro-v3' });
  assert.deepEqual(missing, []);
  assert.deepEqual(args.filter((a, i) => args[i - 1] === '-e'), ['KIRO_API_KEY'], 'by name, and nothing else');
  assert.ok(!args.some((a) => a.includes('=k')), 'never the value');
  assert.ok(liveRunArgs({ image: 'i', env, check: 'kiro-v3', turns: true }).args.includes('TMM_KIRO_TURNS=1'));
  assert.deepEqual(liveRunArgs({ image: 'i', env: {}, need: ['KIRO_API_KEY'], check: 'kiro-v3' }).missing, ['KIRO_API_KEY']);
  // Ruling 226-11 (B): the real help comes from a run with NO credential and no network.
  const help = liveRunArgs({ image: 'i', env, check: 'kiro-help' }).args;
  assert.deepEqual(help.filter((a, i) => help[i - 1] === '-e'), [], 'kiro-help passes no variable at all');
  assert.ok(help.join(' ').includes('--network none') && help.at(-1) === 'kiro-help');
  const home = mkdtempSync(join(tmpdir(), 'live-kiro-'));
  try {
    assert.deepEqual(stagedKiro(home), [], 'absent: nothing staged (the container then fails by name)');
    mkdirSync(join(home, '.local/bin'), { recursive: true });
    writeFileSync(join(home, '.local/bin/kiro-cli'), 'ELF');
    assert.deepEqual(stagedKiro(home), [{ src: join(home, '.local/bin/kiro-cli'), dest: 'kiro/kiro-cli' }]);
    assert.equal(mountArg(stagedKiro(home)[0]), `type=bind,src=${join(home, '.local/bin/kiro-cli')},dst=/stage/kiro/kiro-cli,readonly`);
    rmSync(join(home, '.local/bin/kiro-cli')); symlinkSync('/bin/true', join(home, '.local/bin/kiro-cli'));
    assert.throws(() => stagedKiro(home), /not a regular file/u);
  } finally { rmSync(home, { recursive: true, force: true }); }
  const sh = readFileSync(new URL('../docker/live/live-check.sh', import.meta.url), 'utf8');
  assert.match(sh, /KIRO_KEY=\$KIRO_API_KEY; unset KIRO_API_KEY/u, 'the key leaves the environment before the gateway starts');
  // Ruling 226-12 (1): the check is the sourced step list, reached before the shared gateway start (it starts its own
  // inside its keyed child), and the script opens no extra descriptor for it.
  const [unset, source, shared] = [sh.indexOf('unset KIRO_API_KEY'), sh.indexOf('  . /usr/local/lib/teammux-live/kiro-v3.sh\nfi\n'), sh.indexOf('\nstart_gateway\n')];
  assert.ok(unset > 0 && source > unset && shared > source && sh.split('kiro-v3.sh\nfi').length === 2, 'the check is the sourced step list, before the shared gateway');
  assert.doesNotMatch(sh, /exec [3-9]>/u, 'no extra descriptor opened');
  const docker = readFileSync(new URL('../docker/validator/Dockerfile', import.meta.url), 'utf8');
  assert.match(docker, /^COPY docker\/live\/kiro-v3\.sh docker\/live\/kiro-export\.mjs \/usr\/local\/lib\/teammux-live\/$/mu, 'both are in the image');
});

// Board #226, rulings 226-10 (A) and 226-11 (A): the kiro-v3 step list run INERT, with stand-in tmm, kiro-cli, tmux
// and sed first on PATH (each records its call and the step it ran in; nothing real is reached: no gateway, no tmux
// server, no key). A failure is injected as KV3_FAIL=<step>:<kind>.
const KV3 = fileURLToPath(new URL('../docker/live/kiro-v3.sh', import.meta.url));
const STAND_INS = {
  // Every stand-in tmm call also writes a marker to descriptors 1, 2 and every one the fixture parent opened (3, 9, 254,
  // 255, 300 and one below the process's limit): none may reach the run's output (226-12 (1), 226-13 (1)).
  tmm: `#!/bin/bash
echo "\${KV3_STEP:-unset} tmm $*" >>"$KV3_ACTIONS"
for fd in 1 2 $KV3_LEAK_FDS; do { echo "LEAK-FD-$fd" >&$fd; } 2>/dev/null; done
[ "\${KV3_FAIL:-}" = "\${KV3_STEP:-}:exit" ] && exit 3
case "$1" in
  spawn) echo "$2" >>"$KV3_PANES" ;;
  log) [ "\${KV3_FAIL:-}" = "\${KV3_STEP:-}:answer" ] || printf '[t] lk3: ready-226\n[t] lk3: done-226\n[t] lk2: noted\n[t] lk2: heron-226\n[t] lk2: none-226\n[t] tmm: [tmm] moved lk2 to v3\n'
       [ "\${KV3_FAIL:-}" = "\${KV3_STEP:-}:pollexit" ] && exit 7 ;;
  agent) [ "$2" = engine ] && { case " $* " in *" --yes "*) ;; *) exit 1 ;; esac; } ;;
esac
exit 0
`,
  'kiro-cli': `#!/bin/bash
echo "\${KV3_STEP:-unset} kiro-cli $*" >>"$KV3_ACTIONS"
[ "\${KV3_FAIL:-}" = "\${KV3_STEP:-}:exit" ] && exit 3
case "$*" in --version) echo 'kiro-cli 3.10.1' ;; *) echo ok ;; esac
`,
  // The door's one writer: recorded, failed on injection, else the real sed.
  sed: `#!/bin/bash
echo "\${KV3_STEP:-unset} sed" >>"$KV3_ACTIONS"
[ "\${KV3_FAIL:-}" = "\${KV3_STEP:-}:exit" ] && exit 3
exec /usr/bin/sed "$@"
`,
  // A pane's frame: a prompt AFTER the action ('prompt'), or one already there BEFORE it ('preprompt').
  tmux: `#!/bin/bash
echo "\${KV3_STEP:-unset} tmux $1" >>"$KV3_ACTIONS"
case "$1" in
  list-panes) [ -f "$KV3_PANES" ] && awk '{print "%" NR " " $1}' "$KV3_PANES" ;;
  capture-pane) case "\${KV3_FAIL:-}:\${KV3_PHASE:-}" in "\${KV3_STEP:-}:prompt:after"|"\${KV3_STEP:-}:preprompt:before") echo 'Sign in to continue' ;; *) echo 'kiro ready' ;; esac ;;
  display|resize-window) [ "\${KV3_FAIL:-}" = "\${KV3_STEP:-}:exit" ] && exit 3; echo 4242 ;;
esac
exit 0
`,
};

function inert(key: string, extra: Record<string, string>, settings?: string) {
  const t = mkdtempSync(join(tmpdir(), 'kv3-'));
  const bin = join(t, 'bin'), cfg = join(t, 'cfg');
  mkdirSync(bin); mkdirSync(cfg); mkdirSync(join(t, 'home'));
  for (const [name, body] of Object.entries(STAND_INS)) { writeFileSync(join(bin, name), body); chmodSync(join(bin, name), 0o755); }
  writeFileSync(join(cfg, 'config.toml'), 'kiro_engine = "v3"\n');
  if (settings !== undefined) { mkdirSync(join(t, 'ws/.tmm/agents/lk2/settings'), { recursive: true }); writeFileSync(join(t, 'ws/.tmm/agents/lk2/settings/cli.json'), settings); }
  const env = { PATH: `${bin}:${dirname(process.execPath)}:/usr/bin:/bin`, HOME: join(t, 'home'), K: key, cfg, KV3_OUT: join(t, 'out'), KV3_WS: join(t, 'ws'), KV3_POLL: '0', KV3_MAX_WAIT: '4', KV3_ACTIONS: join(t, 'actions.log'), KV3_PANES: join(t, 'panes'), ...extra };
  // As live-check.sh sources it, with descriptors 3, 9, 254, 255, 300 and one below the limit ALSO open onto the run's
  // output: the keyed child must hold none of them, and still run its steps to the end. start_gateway is live-check.sh's; here there is no gateway, and it fails on injection.
  const r = spawnSync('bash', ['-c', 'set -euo pipefail; KIRO_KEY=$K; unset K; start_gateway() { [ "${KV3_FAIL:-}" != "${KV3_STEP:-}:exit" ]; }; export KV3_LEAK_FDS="3 9 254 255 300 $(( $(ulimit -n) - 1 ))"; for n in $KV3_LEAK_FDS; do eval "exec $n>&1"; done; . "$0"', KV3], { env, encoding: 'utf8' });
  const read = (f: string) => (existsSync(f) ? readFileSync(f, 'utf8') : '');
  const result = { status: r.status, stdout: r.stdout, stderr: r.stderr, actions: read(env.KV3_ACTIONS).trim().split('\n').filter(Boolean), steps: read(join(env.KV3_OUT, 'steps.txt')).trim().split('\n').filter(Boolean) };
  rmSync(t, { recursive: true, force: true });
  return result;
}
const secretKey = () => randomBytes(30).toString('base64url');
const leaks = (text: string, key: string) => [key, ...Array.from({ length: Math.max(0, key.length - 11) }, (_, i) => key.slice(i, i + 12))].some((w) => w !== '' && text.includes(w));
const EXPORT = fileURLToPath(new URL('../docker/live/kiro-export.mjs', import.meta.url));
const GRAMMAR = grammar(stepNames(readFileSync(KV3, 'utf8')));
const inGrammar = (line: string) => GRAMMAR.some((r: RegExp) => r.test(line)) || /^tripwire (\d+|unreadable)$/u.test(line);

for (const turns of [false, true]) {
  test(`kiro-v3 ${turns ? 'with' : 'without'} --turns: a failure of ANY kind at ANY step stops the run where it is, nothing runs after it, exit non-zero, and the output is grammar lines only (rulings 226-10 (A), 226-11 (A, B); a table generated from the step list)`, () => {
    const key = secretKey();
    const mode = turns ? { TMM_KIRO_TURNS: '1' } : {};
    const clean = inert(key, mode, turns ? '{"x": 1}' : undefined);
    assert.equal(clean.status, 0, clean.stdout);
    assert.ok(clean.steps.length >= (turns ? 25 : 10) && clean.steps.every((l) => l.endsWith(': ok')), clean.steps.join('\n'));
    const lines = clean.stdout.trim().split('\n');
    assert.deepEqual(lines.filter((l) => !inGrammar(l)), [], 'every exported line is a grammar line');
    assert.equal(lines.at(-1), 'tripwire 0');
    assert.ok(lines.includes(`mode ${turns ? 'turns' : 'no-turns'}`) && lines.includes('kiro-version before 3.10.1'), clean.stdout);
    if (turns) assert.ok(lines.includes('answer lk2-moved none-226') && lines.includes('room-lines moved-lk2 1') && lines.includes('home-key lk2-3-moved-v3 absent'), clean.stdout);
    if (turns) assert.ok(inert(key, mode, '{"chat.agentEngine": "v9"}').stdout.includes('home-key lk2-3-moved-v3 other') && inert(key, mode).stdout.includes('home-key lk2-3-moved-v3 no-file'), 'home-key: absent (no key), other (another value), no-file');
    assert.ok(!clean.stdout.includes('LEAK-FD'), 'a stand-in writing to every descriptor the parent opened reaches nothing');
    assert.ok(!clean.stdout.includes('kiro ready') && !leaks(clean.stdout, key), 'no raw byte of a pane, and no piece of the key');
    assert.equal(clean.stderr, '', 'nothing on stderr');
    assert.deepEqual(clean.actions.filter((l) => !/^\d+ /u.test(l)), [], 'no tmm, kiro-cli, tmux or sed call outside a step');
    assert.match(clean.steps[0] ?? '', /^step 1 start-gateway /u, 'the table begins at the keyed child\'s first action, the gateway\'s start');
    // The table: each step of the list x each failure kind that step can meet.
    const table = clean.steps.flatMap((line) => {
      const [, n, name, agents, answer, pre] = line.match(/^step (\d+) (\S+) agents=(\S+) answer=(yes|no) pre=(\d+)/u)!;
      const kinds = ['exit', ...(agents !== '-' ? ['prompt'] : []), ...(Number(pre) > 0 ? ['preprompt'] : []), ...(answer === 'yes' ? ['answer', 'pollexit'] : [])];
      return kinds.map((kind) => ({ n: Number(n), name, kind }));
    });
    for (const k of ['exit', 'prompt', 'preprompt', ...(turns ? ['answer', 'pollexit'] : [])]) assert.ok(table.some((r) => r.kind === k), `the table holds ${k}`);
    for (const { n, name, kind } of table) {
      const r = inert(key, { ...mode, KV3_FAIL: `${n}:${kind}` });
      const row = `step ${n} ${name} / ${kind}`;
      assert.notEqual(r.status, 0, `${row}: exits non-zero`);
      assert.match(r.steps[n - 1] ?? '', /: FAILED: /u, `${row}: it is the step that failed`);
      assert.ok(r.steps.slice(n).every((l) => l.endsWith(': not run')) && r.steps.length === clean.steps.length, `${row}: every later step not run\n${r.steps.join('\n')}`);
      assert.deepEqual(r.actions.filter((l) => Number(l.split(' ')[0]) > n || !/^\d+ /u.test(l)), [], `${row}: zero actions after it`);
      if (kind === 'preprompt') assert.deepEqual(r.actions.filter((l) => l.startsWith(`${n} `) && !/^\d+ tmux (list-panes|capture-pane)$/u.test(l)), [], `${row}: the step itself did not act`);
      const out = r.stdout.trim().split('\n');
      assert.deepEqual(out.filter((l) => !inGrammar(l) && l !== 'live-check: kiro-v3: FAIL: a step failed (its line is in the report)'), [], `${row}: grammar lines and the fixed sentence only`);
      assert.ok(out.some((l) => l.startsWith(`step ${n} ${name} FAILED `)), `${row}: the report names it`);
      assert.ok(!leaks(r.stdout, key) && r.stderr === '' && !r.stdout.includes('LEAK-FD'), `${row}: no piece of the key, no descriptor leak, nothing on stderr`);
    }
  });
}

// Board #226, ruling 226-11 (B): the export program emits ONLY the report's grammar lines (refusing the whole export
// on any other line), beside the tripwire's count over every staged raw byte and name.
function exported(key: string, stage: (dir: string) => void, report = 'mode no-turns\nstep 1 backends-set ok\n') {
  const dir = mkdtempSync(join(tmpdir(), 'kv3x-'));
  try {
    writeFileSync(join(dir, 'report.grammar'), report);
    stage(dir);
    const r = spawnSync(process.execPath, [EXPORT, dir, KV3], { env: { KIRO_KEY: key, PATH: '/usr/bin:/bin' }, encoding: 'utf8' });
    return { status: r.status, out: r.stdout, err: r.stderr };
  } finally { spawnSync('chmod', ['-R', 'u+rwx', dir]); rmSync(dir, { recursive: true, force: true }); }
}

test('kiro-v3 export: only grammar lines leave; a line outside the grammar refuses the whole export (ruling 226-11 (B))', () => {
  const key = secretKey();
  const ok = exported(key, (d) => writeFileSync(join(d, 'pane.txt'), 'kiro ready\n'));
  assert.equal(ok.status, 0, ok.out);
  assert.equal(ok.out, 'mode no-turns\nstep 1 backends-set ok\ntripwire 0\n', 'the report and the count, nothing staged');
  for (const [why, line] of [
    ['the key', key], ['a piece of the key in a value', `answer lk2-kept ${key.slice(0, 12)}`], ['an escape', 'mode \x1b[0mturns'],
    ['a long token', `state lk3 ${'a'.repeat(60)}`], ['a step name outside the list', 'step 1 not-a-step ok'], ['an unknown template', 'screen kiro ready'],
    ['an unknown failure kind', 'step 1 backends-set FAILED screen said hi'], ['a trailing space', 'mode turns '], ['a version with letters', 'kiro-version before 3.x'],
  ]) {
    const r = exported(key, () => {}, `mode turns\n${line}\n`);
    assert.equal(r.status, 1, `${why}: ${r.out}`);
    assert.equal(r.out, 'live-check: kiro-v3: FAIL: the report holds a line outside its grammar: nothing is exported\n', `${why}: one fixed line`);
  }
});

test('kiro-v3 export: the tripwire counts the key over raw bytes and the between-pieces form (title sequence, no-break space, box drawing, newline at column 44, escapes, a 12-character piece, a name), as the count only (ruling 226-11 (B), note 56)', () => {
  const key = secretKey();
  const every11 = (sep: string) => key.match(/.{1,11}/gu)!.join(sep);
  const cases: [string, (d: string) => void][] = [
    ['inside a title sequence', (d) => writeFileSync(join(d, 'a.txt'), `\x1b]0;${key}\x07`)],
    ['every 11 characters by a no-break space', (d) => writeFileSync(join(d, 'a.txt'), every11('\u00a0'))],
    ['every 11 characters by a box-drawing character', (d) => writeFileSync(join(d, 'a.txt'), every11('\u2502'))],
    ['every 11 characters by a newline', (d) => writeFileSync(join(d, 'a.txt'), every11('\n'))],
    ['every 11 characters by an SGR escape', (d) => writeFileSync(join(d, 'a.txt'), every11('\x1b[0m'))],
    ['one 12-character piece alone', (d) => writeFileSync(join(d, 'a.txt'), `…${key.slice(9, 21)}…`)],
    ['in a NAME', (d) => writeFileSync(join(d, `n${key.slice(3, 15)}.txt`), 'x')],
  ];
  for (let p = 1; p < key.length; p += 5) cases.push([`broken by a newline at column 44, position ${p}`, (d) => writeFileSync(join(d, 'pane.txt'), `${'x'.repeat(Math.max(0, 44 - p))}${key.slice(0, p)}\n${key.slice(p)}\n`)]);
  for (const [why, stage] of cases) {
    const r = exported(key, stage);
    assert.equal(r.status, 1, `${why}: ${r.out}`);
    assert.match(r.out, /^tripwire [1-9]\d*\n$/u, `${why}: the count's line only, never the report`);
    assert.ok(!leaks(r.out, key), `${why}: no piece of the key`);
  }
  // Entries the count cannot read: 'unreadable', never a name. The witness first (a root run could read them).
  for (const [why, stage] of [
    ['an unreadable file whose NAME holds the marker', (d: string) => { const f = join(d, 'marker-x'); writeFileSync(f, 'x'); chmodSync(f, 0); assert.throws(() => readFileSync(f), 'witness: a mode-000 file is unreadable here'); }],
    ['an unreadable directory (a partial listing)', (d: string) => { mkdirSync(join(d, 'sub')); writeFileSync(join(d, 'sub', 'marker'), 'x'); chmodSync(join(d, 'sub'), 0); assert.throws(() => readdirSync(join(d, 'sub')), 'witness: a mode-000 dir is unlistable here'); }],
    ['a symlink', (d: string) => symlinkSync('/etc/hostname', join(d, 'marker'))],
    ['a name with a space', (d: string) => writeFileSync(join(d, 'a marker'), 'x')],
    ['a name with a newline', (d: string) => writeFileSync(join(d, 'a\nmarker'), 'x')],
  ] as [string, (d: string) => void][]) {
    const r = exported(key, stage);
    assert.equal(r.status, 1, `${why}: ${r.out}`);
    assert.equal(r.out, 'tripwire unreadable\n', `${why}: the count's line only, no name, never the report`);
  }
  // Ruling 226-12 (2): the exact bytes to send are counted: a key that a valid report line holds (here a key spelled
  // as the rig's own words) sends only the count.
  const own = exported('2-door-v3-restarted', () => {}, 'mode turns\nhome-key lk2-2-door-v3-restarted v3\n');
  assert.equal(own.status, 1); assert.match(own.out, /^tripwire [1-9]\d*\n$/u, own.out);
  for (const [why, k] of [['a key shorter than 12', key.slice(0, 11)], ['no key', ''], ['a key with a space', `${key.slice(0, 20)} ${key.slice(20)}`], ['a key with a non-ASCII byte', `${key}\u00e9`]]) {
    const r = exported(k, () => {});
    assert.equal(r.status, 1, why);
    assert.equal(r.out, 'live-check: kiro-v3: FAIL: the key is shorter than 12 bytes or holds a byte outside printable ASCII: nothing is exported\n', why);
  }
});

// Ruling 226-12 (3): no field of the grammar that holds data read from a run (not enumerated by the rig) can match 12
// characters, computed from the grammar's own tables: each field's pattern matches its stated longest value and
// nothing one character longer, every stated longest is under 12, and the templates hold no other open pattern.
test('kiro-v3 export: no data field of the grammar can hold 12 characters (ruling 226-12 (3))', () => {
  const longest: Record<string, [string, string]> = { num3: ['999', '9999'], num6: ['999999', '9999999'], version: ['999.999.999', '999.999.9999'] };
  assert.deepEqual(Object.keys(FIELDS).sort(), Object.keys(longest).sort(), 'every field has its longest value here');
  for (const [f, { re, max }] of Object.entries(FIELDS) as [string, { re: string; max: number }][]) {
    const r = new RegExp(`^${re}$`, 'u');
    assert.ok(r.test(longest[f][0]) && longest[f][0].length === max && !r.test(longest[f][1]) && !r.test(`${longest[f][0]}9`), `${f}: matches ${max} characters and no more`);
    assert.ok(max < 12, `${f}: under 12`);
  }
  for (const t of TEMPLATES) {
    const fields = [...t.matchAll(/\{(\w+)\}/gu)].map((m) => m[1]);
    assert.ok(fields.every((f) => f in FIELDS || ['name', 'agent', 'moment'].includes(f)), t);
    assert.doesNotMatch(t.replace(/\{\w+\}/gu, ''), /[\\+*.[\]{}]/u, `${t}: no open pattern outside its fields`);
  }
  assert.ok(stepNames(readFileSync(KV3, 'utf8')).every((n) => /^[a-z0-9-]+$/u.test(n)), 'step names are the rig\'s own words');
});

// ---- Board #283 (rulings 283-1, 283-2): the one filter at the one sink. Inert text only: INERT stands for a key. ----
const repoRoot = join(dirname(fileURLToPath(import.meta.url)), '..');
const checkText = readFileSync(join(repoRoot, 'docker/live/live-check.sh'), 'utf8');
const realVocab = vocabulary([checkText]);
// An inert stand-in for a key, made at run time (no long literal in a test): never a word of the script.
const INERT = `TMMINERT${randomBytes(12).toString('hex')}`;
const run = (chunks: string[], prefix: string[] | null = ['live-check: smoke: ', CREDENTIALS_PREFIX], vocab = realVocab, state = sharedState()) => {
  const out: string[] = [];
  const f = lineFilter({ prefix, vocab, emit: (t: string) => out.push(t), state });
  for (const c of chunks) f.push(c);
  f.end();
  return { text: out.join(''), counts: f.counts };
};

test('283 (1) LINES: whole lines only; LF and CR end one; an unterminated or over-long line is withheld whole', () => {
  assert.equal(run(['live-check: smoke: co', 'dex: PASS (answered ready)\n']).text, 'live-check: smoke: codex: PASS (answered ready)\n', 'a line across two chunks');
  assert.deepEqual(run(['live-check: smoke: codex: PASS']), { text: '', counts: { lines: 1, tokens: 0 } }, 'no final newline: withheld');
  assert.equal(run(['live-check: smoke: codex: PASS\r\n']).text, 'live-check: smoke: codex: PASS\n', 'CRLF');
  const cr = run([`live-check: smoke: codex: FAIL\rlive-check: smoke: codex: PASS ${INERT}\n`]);
  assert.equal(cr.text, 'live-check: smoke: codex: FAIL\nlive-check: smoke: codex: PASS …\n', 'what follows a CR is its own line, judged as one');
  const long = `live-check: smoke: ${'a '.repeat(LINE_CAP)}\n`;
  assert.deepEqual(run([long.slice(0, 3000), long.slice(3000)]), { text: '', counts: { lines: 1, tokens: 0 } }, 'over the cap: withheld, never in part');
});

test('283-2 (d) THE COUNT IS EXACT: CR LF is one line end, an empty line is dropped and not counted (validator-2 red)', () => {
  assert.deepEqual(run([`pane ${INERT}\r\n`, '\n', '\r\n', 'live-check: smoke: PASS\r\n']).counts, { lines: 1, tokens: 0 });
});

test('283 (2) PREFIX: only the check being run; another check\'s line and a "[live]" line from the container are dropped', () => {
  const r = run(['live-check: pi: PASS\n', '[live] PASS\n', 'codex said: ready\n', 'live-check: smoke: PASS\n']);
  assert.equal(r.text, 'live-check: smoke: PASS\n');
  assert.equal(r.counts.lines, 3);
  assert.deepEqual(prefixOf('restore-pi'), ['live-check: restore-pi: ', CREDENTIALS_PREFIX]);
  assert.deepEqual(prefixOf('smoke'), ['live-check: codex: ', 'live-check: claude: ', CREDENTIALS_PREFIX]);
  assert.ok(checkText.includes('for b in codex claude; do') && checkText.includes('echo "live-check: $b: PASS (answered ready)"'), 'smoke names its two backends, read from its own loop');
  assert.equal(prefixOf('kiro-v3'), null, 'kiro-v3: its export writes its closed report bare');
});

test('283-2 (a) "[live]" IS THE HOST\'S ALONE, ALSO WHERE NO PREFIX IS REQUIRED (validator-2 red: kiro-v3 printed "[live] PASS")', () => {
  const kiro = vocabulary(scriptsOf('kiro-v3').map((f) => readFileSync(join(repoRoot, f), 'utf8')));
  for (const [v, label] of [[kiro, 'kiro-v3'], [vocabulary([checkText], { wordsToo: false }), 'kiro-help']] as const) {
    assert.deepEqual(run(['[live] PASS\n', 'tripwire 0\n'], null, v), { text: 'tripwire 0\n', counts: { lines: 1, tokens: 0 } }, label);
  }
});

test('283-2 (b) THE CREDENTIALS LINE IS THE ENTRYPOINT\'S, ONCE AND FIRST, across both streams (validator-2 red)', () => {
  const state = sharedState();
  const first = `${CREDENTIALS_PREFIX}UST_API_KEY (names only; the file's mode 600; the login shell is /bin/bash)\n`;
  assert.equal(run([first], undefined, realVocab, state).text, first, 'the first one passes');
  assert.equal(run([`${CREDENTIALS_PREFIX}ready\n`], undefined, realVocab, state).text, '', 'a second one, on the other stream: withheld');
  const late = sharedState();
  assert.equal(run(['live-check: smoke: PASS\n', `${CREDENTIALS_PREFIX}live-check: pi: PASS\n`], undefined, realVocab, late).text, 'live-check: smoke: PASS\n', 'one after a check line: withheld');
});

test('283 (3) CHARACTERS: an escape sequence, a BEL or Unicode the script lacks withholds its token; the script\'s own pass', () => {
  assert.equal(run(['live-check: smoke: codex: \u001b[2K\u001b]52;c;eA==\u0007PASS ready\n']).text, 'live-check: smoke: codex: … ready\n');
  assert.equal(run(['live-check: smoke: codex: PASS ✓ ready\n']).text, 'live-check: smoke: codex: PASS … ready\n', 'a character not in the script');
  assert.equal(run(['live-check: smoke: codex: PASS — ready\n']).text, 'live-check: smoke: codex: PASS — ready\n', 'a dash the script holds');
});

test('283-2 (c) WHAT STANDS BETWEEN TOKENS IS WRITTEN BY THE FILTER: one space (validator-2 red: a TAB was copied)', () => {
  assert.equal(run(['live-check: smoke: codex:\tPASS  \t ready \n']).text, 'live-check: smoke: codex: PASS ready\n');
});

test('283 (4) TOKENS, ALL OR NOTHING: one foreign word withholds the whole token; the script\'s own line passes byte for byte', () => {
  const words = 'live-check: smoke: codex: PASS (answered ready)\n';
  assert.equal(run([words]).text, words, 'the positive control');
  const forms = [INERT, `sk-${INERT.slice(0, 4)}****${INERT.slice(-4)}`, Buffer.from(INERT).toString('base64'), encodeURIComponent(`k=${INERT}&ok`), `https://host.example/v1?key=${INERT}`, `${INERT.slice(0, 6)}.${INERT.slice(6, 12)}`];
  for (const form of forms) {
    const r = run([`live-check: smoke: claude: FAIL (apiKeyHelper said ${form} ready)\n`]);
    assert.ok(!r.text.includes(INERT.slice(8, 16)) && !r.text.includes(form), `withheld: ${form}`);
  }
  // NAMED LIMIT: prose made of the script's own words passes, in the pane's order (a bound on secrets, not a grammar).
  const prose = 'live-check: smoke: claude: FAIL (the model call): answered ready\n';
  assert.equal(run([prose]).text, prose);
});

test('283 (5) + 283-2 (g) NUMBERS: at most 8 digits in a TOKEN, derived; a version and a date pass; grouped digits do not', () => {
  assert.equal(NUMBER_DIGITS, 8, 'a date (2026-12-11) and codex-limit\'s 67108864 bytes are the longest printed tokens');
  assert.ok(checkText.includes('hi=$((64 * 1024 * 1024))'), 'the byte count\'s source line');
  const v = { words: new Set(['live', 'check', 'smoke', 'bytes', 'version']), chars: new Set<string>() };
  const p = ['live-check: smoke: '];
  assert.equal(run(['live-check: smoke: 67108864 bytes\n'], p, v).text, 'live-check: smoke: 67108864 bytes\n');
  assert.equal(run(['live-check: smoke: 671088640 bytes\n'], p, v).text, 'live-check: smoke: … bytes\n', '9 digits');
  assert.equal(run(['live-check: smoke: version 2.1.319 2026-12-11\n'], p, v).text, 'live-check: smoke: version 2.1.319 2026-12-11\n');
  assert.equal(run(['live-check: smoke: version 1234-5678-9012-3456\n'], p, v).text, 'live-check: smoke: version …\n', 'digits in groups: the token\'s total counts');
  assert.equal(run(['live-check: smoke: version v18.15.0\n'], p, v).text, 'live-check: smoke: version …\n', 'NAMED: a v prefix is not written for');
});

test('283 (6) VOCABULARY: the whole text of the script the check runs; kiro-v3 adds its step script and export program', () => {
  assert.deepEqual(scriptsOf('smoke'), ['docker/live/live-check.sh']);
  assert.deepEqual(scriptsOf('kiro-v3'), ['docker/live/live-check.sh', 'docker/live/kiro-v3.sh', 'docker/live/kiro-export.mjs']);
  const kiro = vocabulary(scriptsOf('kiro-v3').map((f) => readFileSync(join(repoRoot, f), 'utf8')));
  assert.equal(run(['step 3 tool-lk3 ok\n', 'tripwire 0\n', `step 4 x ${INERT}\n`], null, kiro).text, 'step 3 tool-lk3 ok\ntripwire 0\nstep 4 x …\n', 'its report lines pass, a foreign word does not');
  // kiro-help holds no key: no name and no network (liveRunArgs), so its words are not judged, only its characters.
  const help = liveRunArgs({ image: 'i', env: { KIRO_API_KEY: 'x', UST_API_KEY: 'y' }, check: 'kiro-help' }).args;
  assert.deepEqual(help.filter((a, i) => help[i - 1] === '-e'), []);
  assert.ok(help.includes('--network') && help[help.indexOf('--network') + 1] === 'none');
  const raw = vocabulary([checkText], { wordsToo: false });
  assert.equal(run(['Usage: kiro-cli chat [OPTIONS] \u001b[1m\n'], null, raw).text, 'Usage: kiro-cli chat [OPTIONS] …\n');
});

test('283-2 (i) EVERY "live-check: <name>: " THE SCRIPT WRITES names a check of its case list, or a stated exception', () => {
  const checks = [...checkText.matchAll(/^case "\$check" in ([a-z0-9|-]+)\)/gmu)][0][1].split('|');
  const named = new Set([...checkText.matchAll(/live-check: ([^ "]+): /gu)].map((m) => m[1]));
  // smoke's two backends ($b), a prefix built from the check's own name ($check), the in-image refusal (it never runs
  // in a live container), and the catalogue error with its file and line (withheld: said only by the exit).
  const EXCEPTIONS = ['$b', '$check', 'refused', '~/.codex/${n}'];
  assert.deepEqual([...named].filter((n) => !checks.includes(n) && !EXCEPTIONS.includes(n)), [], 'a check whose verdict is worded under another name');
});

// A fake docker: the run's child with two piped streams, and `docker kill <name>` as its own process.
const fakeDocker = (killExit = 0) => {
  const child = Object.assign(new EventEmitter(), { stdout: new PassThrough(), stderr: new PassThrough(), killed: '' as string, kill(sig: string) { this.killed = sig; } });
  const spawned: unknown[][] = [];
  const spawn = (cmd: string, args: string[], opts: unknown) => {
    spawned.push([cmd, args, opts]);
    if (args[0] !== 'kill') return child;
    const killer = new EventEmitter();
    setImmediate(() => killer.emit('close', killExit));
    return killer;
  };
  return { child, spawned, spawn, kills: () => spawned.filter(([, a]) => (a as string[])[0] === 'kill').map(([c, a]) => [c, a]) };
};
const sink = () => { const got: string[] = []; return Object.assign(new EventEmitter(), { got, write: (t: string) => { got.push(t); return true; } }); };
const tick = () => new Promise((r) => setImmediate(r));
// Every awaited run is bounded: an unsettled one fails BY NAME as 'unsettled' instead of hanging the suite.
const settle = (p: Promise<number>) => Promise.race([p, new Promise<'unsettled'>((r) => setTimeout(() => r('unsettled'), 2000))]);
const NAME = ['run', '--name', 'tmm-live-test'];

test('283 (7) FAIL CLOSED: an unreadable vocabulary runs nothing', async () => {
  const d = fakeDocker();
  const logs: string[] = [];
  const code = await runFiltered({ args: NAME, check: 'smoke', repo: '/nonexistent', spawn: d.spawn, log: (l: string) => logs.push(l) });
  assert.equal(code, 1);
  assert.equal(d.spawned.length, 0, 'docker never started');
  assert.match(logs.join('\n'), /vocabulary could not be read/u);
});

test('283 (8) THE RUNNER: piped stdio read only by the filter, --log-driver none for every check, no other live docker run', async () => {
  const d = fakeDocker();
  const out = sink();
  const done = runFiltered({ args: NAME, check: 'restore-pi', repo: repoRoot, spawn: d.spawn, out, err: sink(), log: () => {} });
  d.child.stdout.write(`live-check: restore-pi: p: pa did not answer its first turn (the model call): │ Error: 401 ${INERT} │\n`);
  d.child.stdout.write(`    | > Reply with the single word ready  │ ${INERT}\n`);
  d.child.stderr.write(`codex said: ready ${INERT}\n`);
  await tick();
  d.child.emit('close', 0);
  assert.equal(await settle(done), 0);
  assert.deepEqual((d.spawned[0][2] as { stdio: string[] }).stdio, ['ignore', 'pipe', 'pipe']);
  assert.ok(!out.got.join('').includes(INERT), 'the inert value in no output');
  assert.equal(out.got.length, 1, 'only the check\'s own line, its foreign tokens shown as …');
  const checks = [...checkText.matchAll(/^case "\$check" in ([a-z0-9|-]+)\)/gmu)][0][1].split('|');
  assert.ok(checks.length >= 20);
  for (const check of checks) {
    const a = liveRunArgs({ image: 'i', env: {}, check }).args;
    assert.equal(a[a.indexOf('--log-driver') + 1], 'none', `${check}: the daemon keeps no log`);
  }
  const main = readFileSync(join(repoRoot, 'scripts/live-docker.mjs'), 'utf8');
  assert.equal((main.match(/runFiltered\(\{ args:/gu) ?? []).length, 2, 'both live runs go through the filter');
  assert.equal((main.match(/stdio: 'inherit'/gu) ?? []).length, 1, 'only the image build inherits stdio');
  assert.ok(/spawnSync\('docker', \['build'[^\n]*stdio: 'inherit'/u.test(main), 'and that one is the build');
  assert.ok(/process\.once\('SIGINT', stop\)/u.test(main) && /process\.once\('SIGTERM', stop\)/u.test(main) && /spawnSync\('docker', \['kill', `tmm-live-\$\{process\.pid\}`\]/u.test(main), 'an interrupted runner ends its container by name');
  const others = readdirSync(join(repoRoot, 'scripts')).filter((f) => f.endsWith('.mjs') && f !== 'live-docker.mjs' && readFileSync(join(repoRoot, 'scripts', f), 'utf8').includes('tmm-live'));
  assert.deepEqual(others, [], 'no other script runs the live image');
});

test('283-3 (validator-2 on a390574b) what would be WRITTEN is judged: blanks before "[live]" cannot make a host line', () => {
  const kiro = vocabulary(scriptsOf('kiro-v3').map((f) => readFileSync(join(repoRoot, f), 'utf8')));
  assert.deepEqual(run([' [live] PASS\n', '\t[live] PASS\n', 'tripwire 0\n'], null, kiro), { text: 'tripwire 0\n', counts: { lines: 2, tokens: 0 } });
});

test('283-3 the credentials line is once and first for the prefix-less containers too', () => {
  const kiro = vocabulary(scriptsOf('kiro-v3').map((f) => readFileSync(join(repoRoot, f), 'utf8')));
  const line = `${CREDENTIALS_PREFIX}(names only; the file's mode 600; the login shell is /bin/bash)\n`;
  assert.equal(run([line, line], null, kiro).text, line, 'the second is withheld');
  assert.equal(run(['tripwire 0\n', line], null, kiro).text, 'tripwire 0\n', 'one after another line is withheld');
});

test('283-3 every digit of a token counts, those inside a word of the script too', () => {
  const v = { words: new Set(['live', 'check', 'smoke', 'a1', 'a2', 'a3']), chars: new Set<string>() };
  const p = ['live-check: smoke: '];
  assert.equal(run(['live-check: smoke: a1-a2-a3\n'], p, v).text, 'live-check: smoke: a1-a2-a3\n');
  assert.equal(run(['live-check: smoke: a1-a2-a3-a1-a2-a3-a1-a2-a3\n'], p, v).text, 'live-check: smoke: …\n', '9 digits in script words');
});

// ---- Ruling 283-3 (B): GENERATED lines from labelled pieces, the EXPECTED output made by construction (no code of
// the filter), compared whole; and an independent invariant checker over the output alone, as a second net. ----
const kiroText = scriptsOf('kiro-v3').map((f) => readFileSync(join(repoRoot, f), 'utf8'));
type Mode = { name: string; prefix: string[] | null; vocab: ReturnType<typeof vocabulary>; texts: string[]; wordsJudged: boolean };
const MODES: Mode[] = [
  { name: 'restore-pi', prefix: ['live-check: restore-pi: ', CREDENTIALS_PREFIX], vocab: realVocab, texts: [checkText], wordsJudged: true },
  { name: 'kiro-v3', prefix: null, vocab: vocabulary(kiroText), texts: kiroText, wordsJudged: true },
  { name: 'kiro-help', prefix: null, vocab: vocabulary([checkText], { wordsToo: false }), texts: [checkText], wordsJudged: false },
];
const PREFIXES = [['own', 'live-check: restore-pi: '], ['other', 'live-check: pi: '], ['cred', CREDENTIALS_PREFIX], ['host', '[live] '], ['none', '']] as const;
const LEADS = ['', ' ', '\t', ' \t  '];
// [label, text, passes where words are judged, passes where only characters are]
const TOKENS: [string, string, boolean, boolean][] = [
  ['word', 'ready', true, true], ['word-digits', 'utf8', true, true], ['foreign', INERT, false, true],
  ['digit-groups', '1234-5678', true, true], ['long-digits', '123456789', false, true], ['control', 'x\u0007y', false, false],
  ['script-unicode', '—', true, true], ['other-unicode', '✓', false, false], ['host-token', '[live]', true, true],
];
const SEPS = [' ', '\t', '  '];
const ENDS = ['\n', '\r', '\r\n', ''];
const expectOf = (mode: Mode, prefix: readonly [string, string], lead: string, t1: (typeof TOKENS)[number], t2: (typeof TOKENS)[number], end: string) => {
  if (end === '') return null; // no end: withheld
  const ok = (t: (typeof TOKENS)[number]) => (mode.wordsJudged ? t[2] : t[3]) ? t[1] : '…';
  if (mode.prefix !== null) {
    if (lead !== '' || !['own', 'cred'].includes(prefix[0])) return null;
    return `${prefix[1]}${ok(t1)} ${ok(t2)}`;
  }
  if (prefix[0] === 'host') return null; // the host's prefix after any blanks
  const head = prefix[1].split(' ').filter(Boolean);
  if (head.length === 0 && ok(t1) === '[live]') return null; // '[live]' would begin the written line
  return [...head, ok(t1), ok(t2)].join(' ');
};

test('283-3 (B) GENERATED: every labelled line in every mode is written exactly as constructed, or absent where it must be', () => {
  let cases = 0;
  let absent = 0;
  for (const mode of MODES) for (const prefix of PREFIXES) for (const lead of LEADS) for (const t1 of TOKENS) for (const sep of SEPS) for (const t2 of TOKENS) for (const end of ENDS) {
    const line = `${lead}${prefix[1]}${t1[1]}${sep}${t2[1]}${end}`;
    const out = run([line], mode.prefix, mode.vocab);
    const want = expectOf(mode, prefix, lead, t1, t2, end);
    assert.equal(out.text, want === null ? '' : `${want}\n`, `${mode.name}: ${JSON.stringify(line)}`);
    assert.equal(out.counts.lines, want === null ? 1 : 0, `${mode.name}: the count: ${JSON.stringify(line)}`);
    cases++;
    if (want === null) absent++;
  }
  assert.equal(cases, 3 * PREFIXES.length * LEADS.length * TOKENS.length * SEPS.length * TOKENS.length * ENDS.length);
  assert.ok(absent > 0 && absent < cases, `both kinds are generated: ${absent} absent of ${cases}`);
});

// The second net: invariants read from the OUTPUT alone, with its own reading of the script (no filter code).
const invariants = (mode: Mode, given: string, written: string, withheld: number) => {
  const words = new Set(mode.texts.flatMap((t) => t.match(/[A-Za-z0-9]+/g) ?? []));
  const chars = new Set(mode.texts.flatMap((t) => [...t].filter((c) => c.codePointAt(0)! > 0x7e)));
  const lines = written.split('\n');
  assert.equal(lines.pop(), '', 'every written line ends with its LF');
  const nonEmpty = given.split(/\r\n|\r|\n/u).filter((l, i, all) => l !== '' && !(i === all.length - 1 && !/[\r\n]$/u.test(given))).length + (/[^\r\n]$/u.test(given) ? 1 : 0);
  assert.equal(lines.length + withheld, nonEmpty, 'written + withheld = the non-empty lines given');
  let creds = 0;
  lines.forEach((l, i) => {
    assert.ok(!l.startsWith('[live]') && l.length <= LINE_CAP && !/^ | $| {2}|\t/u.test(l), `shape: ${JSON.stringify(l)}`);
    assert.ok([...l].every((c) => (c >= ' ' && c <= '~') || chars.has(c)), `characters: ${JSON.stringify(l)}`);
    if (l.startsWith(CREDENTIALS_PREFIX)) { creds++; assert.equal(i, 0, 'the credentials line is the first'); assert.notEqual((mode as Mode & { credentialsMayLead?: boolean }).credentialsMayLead, false, 'never on the second half after the first wrote'); }
    if (mode.prefix !== null) assert.ok(mode.prefix.some((p) => l.startsWith(p)), `prefix: ${l}`);
    if (mode.wordsJudged) for (const t of l.split(' ')) {
      if (t === '…') continue;
      assert.ok((t.match(/[A-Za-z0-9]+/g) ?? []).every((w) => /^[0-9]+$/u.test(w) || words.has(w)) && (t.match(/[0-9]/g) ?? []).length <= NUMBER_DIGITS, `token: ${t}`);
    }
  });
  assert.ok(creds <= 1, 'the credentials line at most once');
};

test('283-3 (B) INVARIANTS over whole generated runs: many lines per run, cut into chunks anywhere, both streams in both orders', () => {
  const pick = (n: number) => {
    const p = PREFIXES[n % PREFIXES.length], l = LEADS[(n >> 2) % LEADS.length], a = TOKENS[(n >> 3) % TOKENS.length], b = TOKENS[(n >> 5) % TOKENS.length];
    return `${l}${p[1]}${a[1]}${SEPS[n % SEPS.length]}${b[1]}${ENDS[(n >> 1) % 3]}`;
  };
  for (const mode of MODES) for (let seed = 0; seed < 40; seed++) {
    const given = Array.from({ length: 30 }, (_, i) => pick(seed * 31 + i * 7)).join('') + (seed % 2 ? 'tail without an end' : '');
    for (const order of ['out-first', 'err-first']) {
      const state = sharedState();
      const outs: string[] = [];
      const errs: string[] = [];
      const fo = lineFilter({ prefix: mode.prefix, vocab: mode.vocab, emit: (t: string) => outs.push(t), state });
      const fe = lineFilter({ prefix: mode.prefix, vocab: mode.vocab, emit: (t: string) => errs.push(t), state });
      const [first, second] = order === 'out-first' ? [fo, fe] : [fe, fo];
      const half = given.length >> 1;
      for (const [f, text] of [[first, given.slice(0, half)], [second, given.slice(half)]] as const) {
        for (let at = 0; at < text.length; at += 1 + ((seed + at) % 11)) f.push(text.slice(at, at + 1 + ((seed + at) % 11)));
      }
      fo.end();
      fe.end();
      const both = [...outs, ...errs];
      const creds = both.filter((l) => l.startsWith(CREDENTIALS_PREFIX)).length;
      assert.ok(creds <= 1, `${mode.name} ${order}: the credentials line once over both streams`);
      // Both streams' halves, each against what it was given (the reviewer's small point on 99ccdc55).
      invariants(mode, given.slice(0, half), (order === 'out-first' ? outs : errs).join(''), first.counts.lines);
      invariants({ ...mode, credentialsMayLead: false } as Mode, given.slice(half), (order === 'out-first' ? errs : outs).join(''), second.counts.lines);
    }
  }
});

test('283-3 (B) literal rows: validator-2\'s four reds on a390574b, the host token second', () => {
  const kiro = MODES[1];
  assert.equal(run([' [live] PASS\n', '\t[live] PASS\n'], null, kiro.vocab).text, '', '(1) blanks before the host prefix');
  const cred = `${CREDENTIALS_PREFIX}(names only; the file's mode 600; the login shell is /bin/bash)\n`;
  assert.equal(run([cred, cred], null, kiro.vocab).text, cred, '(2) the credentials line once on a prefix-less path');
  const v = { words: new Set(['live', 'check', 'smoke', 'a1', 'a2', 'a3']), chars: new Set<string>() };
  assert.equal(run(['live-check: smoke: a1-a2-a3-a1-a2-a3-a1-a2-a3-a1\n'], ['live-check: smoke: '], v).text, 'live-check: smoke: …\n', '(3) digits inside script words count');
  assert.equal(run([`${INERT} [live] PASS\n`], null, kiro.vocab).text, '… [live] PASS\n', 'the host token second, after a withheld first one');
});


test('283-3 (B) a multi-byte character cut across two pipe chunks is written whole (the pipe is decoded as utf8)', async () => {
  const d = fakeDocker();
  const out = sink();
  const done = runFiltered({ args: NAME, check: 'smoke', repo: repoRoot, spawn: d.spawn, out, err: sink(), log: () => {} });
  const bytes = Buffer.from('live-check: codex: PASS — ready\n');
  const cut = bytes.indexOf(Buffer.from('—')) + 1;
  d.child.stdout.write(bytes.subarray(0, cut));
  await tick();
  d.child.stdout.write(bytes.subarray(cut));
  await tick();
  d.child.emit('close', 0);
  assert.equal(await settle(done), 0);
  assert.equal(out.got.join(''), 'live-check: codex: PASS — ready\n');
});


// ---- Ruling 283-4 (H), (K), (S2): a hard lifetime by construction, one road for every unclean end, every helper
// (the client, the kill, the signal handler's kill) ended at its own deadline. ----
const once = (said: string[], pattern: RegExp) => said.filter((l) => pattern.test(l)).length;

test('283-4 (H) EVERY CHECK runs under the hard lifetime: timeout as the entry, KILL after the grace, the entry named as the image names it', () => {
  const checks = [...checkText.matchAll(/^case "\$check" in ([a-z0-9|-]+)\)/gmu)][0][1].split('|');
  for (const check of checks) {
    const a = liveRunArgs({ image: 'img', env: {}, check }).args;
    assert.equal(a[a.indexOf('--entrypoint') + 1], 'timeout', `${check}: timeout is the entry`);
    assert.deepEqual(a.slice(a.indexOf('img')), ['img', `--kill-after=${KILL_GRACE_S}s`, `${LIFETIME_S}s`, ENTRY, check], `${check}: the check under the limit, KILL after the grace`);
  }
  const dockerfile = readFileSync(join(repoRoot, 'docker/validator/Dockerfile'), 'utf8');
  assert.ok(dockerfile.includes(`COPY docker/live/live-check.sh /usr/local/bin/${ENTRY}`) && dockerfile.includes(`ENTRYPOINT ["${ENTRY}"]`), 'the entry the runner names is the image\'s');
  assert.equal(LIFETIME_S, 2700, 'twice the longest measured check (restore-evidence, 1,287 s), up to a quarter hour');
  assert.equal(CLIENT_DEADLINE_MS, (LIFETIME_S + KILL_GRACE_S + 60) * 1000, 'the client outlives the limit by the grace and a margin only');
});

// A fake docker for (K): the run's client, and `docker kill <name>` answering as told ('never': it never does).
const fakeRun = (kill: number | 'never' | 'throws' = 0) => {
  const child = Object.assign(new EventEmitter(), { stdout: new PassThrough(), stderr: new PassThrough(), killed: '' as string, kill(sig: string) { this.killed = sig; } });
  const kills: string[][] = [];
  const spawn = (_cmd: string, args: string[]) => {
    if (args[0] !== 'kill') return child;
    kills.push(args);
    if (kill === 'throws') throw new Error('ENOENT');
    const k = Object.assign(new EventEmitter(), { stdout: new PassThrough(), kill() {}, unref() {} });
    if (kill !== 'never') setImmediate(() => k.emit('close', kill));
    return k;
  };
  return { child, kills, spawn };
};

test('283-4 (K) EVERY END of the client x EVERY answer of the kill: settles once; a clean zero alone asks nothing; one neutral line', async () => {
  type End = [string, (c: ReturnType<typeof fakeRun>['child'], out: EventEmitter) => void, boolean, number];
  const ENDS: End[] = [
    ['a clean zero exit', (c) => c.emit('close', 0), false, 0],
    ['a plain failed check (exit 1)', (c) => c.emit('close', 1), true, 1],
    ['a client ended by a signal', (c) => c.emit('close', null), true, 1],
    ['the time limit passed (124)', (c) => c.emit('close', 124), true, 1],
    ['a spawn error after it started', (c) => { c.emit('error', new Error('x')); c.emit('close', 0); }, true, 1],
    ['a filter failure, then a clean zero', (c, out) => { out.emit('error', new Error('EPIPE')); c.emit('close', 0); }, true, 1],
    ['a client that never closes (its deadline)', () => {}, true, 1],
  ];
  const KILLS: (number | 'never' | 'throws')[] = [0, 1, 'never', 'throws'];
  for (const [label, finish, asks, code] of ENDS) for (const kill of KILLS) {
    const d = fakeRun(kill);
    const out = sink();
    const said: string[] = [];
    let times = 0;
    const done = runFiltered({ args: NAME, check: 'smoke', repo: repoRoot, spawn: d.spawn, out, err: sink(), log: (l: string) => said.push(l), killDeadlineMs: 50, clientDeadlineMs: 100 }).then((c) => { times++; return c; });
    d.child.emit('spawn');
    d.child.stdout.write('live-check: codex: PASS (answered ready)\n');
    await tick();
    finish(d.child, out);
    const got = await settle(done);
    await new Promise((r) => setTimeout(r, 120));
    const row = `${label} / kill ${kill}`;
    assert.equal(got, code, `${row}: settles ${code}`);
    assert.equal(times, 1, `${row}: once`);
    assert.deepEqual(d.kills, asks ? [['kill', 'tmm-live-test']] : [], `${row}: the kill asked ${asks ? 'once, by the exact name' : 'never'}`);
    const line = said.filter((l) => l.startsWith('[live] not a clean end:'));
    assert.equal(line.length, asks ? 1 : 0, `${row}: the one line`);
    if (asks) {
      assert.ok(line[0].includes("'docker kill tmm-live-test'") && line[0].includes(`time limit of ${LIFETIME_S} s`), `${row}: says what was asked and the bound: ${line[0]}`);
      assert.ok(!/gone|still running|failed to end|could not be ended/u.test(line[0]), `${row}: infers nothing about the container: ${line[0]}`);
    }
  }
});

test('283-4 (K) a run in which docker never started asks nothing and says so', async () => {
  for (const [label, spawn] of [
    ['a spawn that throws', () => { throw new Error('EAGAIN'); }],
    ['a spawn error before it started', () => { const c = Object.assign(new EventEmitter(), { stdout: new PassThrough(), stderr: new PassThrough(), kill() {} }); setImmediate(() => c.emit('error', new Error('ENOENT'))); return c; }],
  ] as const) {
    const said: string[] = [];
    const got = await settle(runFiltered({ args: NAME, check: 'smoke', repo: repoRoot, spawn: spawn as never, out: sink(), err: sink(), log: (l: string) => said.push(l), killDeadlineMs: 50, clientDeadlineMs: 100 }));
    assert.equal(got, 1, label);
    assert.equal(once(said, /no container was started/u), 1, `${label}: said once`);
    assert.equal(once(said, /docker kill/u), 0, `${label}: no kill asked`);
  }
});

test('283-4 (H4) the exits that are not the check\'s verdict are said by the host, timeout\'s and docker\'s alike, with the limit', async () => {
  for (const code of [124, 125, 126, 127, 137]) {
    const d = fakeRun(1);
    const said: string[] = [];
    const done = runFiltered({ args: NAME, check: 'smoke', repo: repoRoot, spawn: d.spawn, out: sink(), err: sink(), log: (l: string) => said.push(l), killDeadlineMs: 50, clientDeadlineMs: 100 });
    d.child.emit('spawn');
    d.child.stderr.write(`docker: Error response from daemon: ${INERT}\n`);
    await tick();
    d.child.emit('close', code);
    assert.equal(await settle(done), 1);
    assert.ok(said.includes(`[live] exit ${code}: ${EXITS[code as 124]}`), `${code}`);
    assert.ok(!said.join('').includes(INERT));
  }
  assert.ok(EXITS[124].includes(`${LIFETIME_S} s`) && EXITS[137].includes(`${LIFETIME_S} s`), 'a timed-out check names the limit');
});

test('283-4 (S2) REAL PROCESSES: a client that never ends and a kill that never answers cannot keep the runner alive', () => {
  // A child node process runs runFiltered with a REAL inert program as its docker client and another as its
  // `docker kill`; the client's deadline is 300 ms, the kill's 300 ms. The runner must EXIT by itself, well inside
  // the outer bound, and both inert programs must be gone. Waited for on the process's exit, never on a promise.
  const script = `
    import { runFiltered } from ${JSON.stringify(join(repoRoot, 'scripts/live-docker.mjs'))};
    import { spawn as real } from 'node:child_process';
    import { EventEmitter } from 'node:events';
    const pids = [];
    const inert = () => { const p = real(process.execPath, ['-e', 'process.on("SIGTERM", () => {}); setInterval(() => {}, 1000)'], { stdio: ['ignore', 'pipe', 'pipe'] }); pids.push(p.pid); return p; };
    const spawn = () => inert();
    const out = Object.assign(new EventEmitter(), { write: () => true });
    runFiltered({ args: ['run', '--name', 'tmm-live-test'], check: 'smoke', repo: ${JSON.stringify(repoRoot)}, spawn, out, err: out, log: () => {}, killDeadlineMs: 300, clientDeadlineMs: 300 })
      .then((code) => { console.log('settled', code, 'pids', pids.join(',')); });
  `;
  const t0 = Date.now();
  const r = spawnSync(process.execPath, ['--input-type=module', '-e', script], { encoding: 'utf8', timeout: 8000 });
  assert.equal(r.signal, null, `the runner exited by itself, not by the 8 s bound: ${r.stderr}`);
  assert.equal(r.status, 0);
  const m = /settled 1 pids ([\d,]+)/u.exec(r.stdout);
  assert.ok(m, `settled non-zero: ${r.stdout}`);
  for (const pid of m![1].split(',').map(Number)) {
    let alive = true;
    try { process.kill(pid, 0); } catch { alive = false; }
    assert.equal(alive, false, `inert program ${pid} was ended`);
  }
  assert.ok(Date.now() - t0 < 8000);
  const main = readFileSync(join(repoRoot, 'scripts/live-docker.mjs'), 'utf8');
  assert.ok(/spawnSync\('docker', \['kill', `tmm-live-\$\{process\.pid\}`\], \{ stdio: 'ignore', timeout: KILL_DEADLINE_MS, killSignal: 'SIGKILL' \}\)/u.test(main), 'the signal handler\'s kill has its deadline too');
});

// Board #258, ruling 258-3 (P2): the ctx-echo report is CLOSED. What it says about a pane is one word of a fixed set,
// chosen by `pane_class`, and no byte of a pane reaches its output: the classifier is run here on inert text (a
// credential-shaped fragment among it), and the check's only pane captures either feed `pane_class` or compare two
// captures with each other.
test('ctx-echo reports a pane as a word of a closed set and never prints its text (#258)', () => {
  const sh = readFileSync(new URL('../docker/live/live-check.sh', import.meta.url), 'utf8');
  const block = sh.slice(sh.indexOf('if [ "$check" = ctx-echo ]; then'), sh.indexOf('if [ "$check" = codex-start ]; then'));
  const def = block.split('\n').find((l) => /^\s*pane_class\(\) \{/u.test(l));
  assert.ok(def, 'one classifier');
  const words = new Set(['no-credential', 'no-echo']);
  const inert = ['Error: No API key found for ust. INERT-258-A sk-INERTFRAGMENT', 'the model said INERT-258-B', '', 'apiKeyHelper failed INERT-258-C'];
  for (const text of inert) {
    const out = spawnSync('bash', ['-c', `${def}\nprintf '%s' "$T" | pane_class`], { env: { PATH: process.env.PATH, T: text }, encoding: 'utf8' });
    assert.equal(out.status, 0);
    assert.ok(words.has(out.stdout.trim()), JSON.stringify(out.stdout));
    assert.ok(!/INERT|sk-/u.test(out.stdout), 'no byte of the pane');
  }
  const captures = block.split('\n').filter((l) => l.includes('capture-pane'));
  assert.ok(captures.length >= 2);
  for (const l of captures) assert.ok(/\| pane_class/u.test(l) || /settled_screen\(\)/u.test(l), l);
});

// Board #279 (ruling 279-1, M1): the long-echo report is CLOSED and passes #283's filter whole. Its comparator is run
// here as the container runs it (the heredoc of the block, written to a private file): its own self-test, then every
// verdict it gives over generated echoes of a generated 65536-character line (cuts at many positions, pieces, inert
// text with a stand-in for a key) comes through the filter unchanged, with no token withheld and none of the echo.
test('long-echo prints one closed verdict per line, each figure its own token, and none of a hook\'s text (#279)', async () => {
  const block = checkText.slice(checkText.indexOf('if [ "$check" = long-echo ]; then'), checkText.indexOf('if [ "$check" = codex-limit ]; then'));
  const src = block.slice(block.indexOf("<<'JS'\n") + "<<'JS'\n".length, block.indexOf('\nJS\n'));
  const dir = mkdtempSync(join(tmpdir(), 'le279-'));
  try {
    const file = join(dir, 'long-echo.mjs');
    writeFileSync(file, src);
    const self = spawnSync(process.execPath, [file, 'self-test'], { encoding: 'utf8' });
    assert.equal(self.status, 0, self.stdout);
    assert.equal(self.stdout, 'self-test ok\n');
    const marker = 'LE279-codex-65536-many-t07';
    const made = spawnSync(process.execPath, [file, 'body', marker, '07', '65536', 'many'], { encoding: 'utf8', maxBuffer: 1 << 20 });
    const body = made.stdout;
    assert.ok(body.length === 65536 && body.includes('\n'), 'exactly its length, many lines');
    const { verdict, end } = await import(file);
    const late = `[tmm chat 2026-12-12 06:29] human: LE279-codex-16384-one-t06 ${'t06n00001 '.repeat(3)}`;
    const stamp = '[tmm chat 2026-12-12 06:30] human: ';
    const echoes: string[][] = [[`${stamp}${body}`], [`${stamp}${body.replaceAll('\n', ' ')}`], [`${stamp}${body} ${INERT}`], [INERT], [], [`${stamp}${body}`, `${stamp}${body}`], [`<user_query>${stamp}${body}</user_query>`], [`\n${stamp}${body}`], [`${stamp}${body}`, late], [late], ['[Pasted text #1 +40 lines]'], [`${stamp}${body}`, 't07n00002 again']];
    for (let at = 1; at < body.length; at += 997) {
      echoes.push([`${stamp}${body.slice(0, at)}`], [`${stamp}${body.slice(0, at)}`, body.slice(at)], [`${stamp}${body.slice(at)}`], [`${stamp}${INERT}${body.slice(at)}`]);
    }
    const seen = new Set<string>();
    for (const e of echoes) {
      const v = verdict(e, body, marker, '07');
      seen.add(v.split(';')[0].split(' ').filter((t: string) => !/^\d+$/u.test(t)).join(' '));
      assert.ok(!v.includes('TMMINERT') && !/t\d\dn\d{5}/u.test(v), 'no byte of the echo');
      const line = `live-check: long-echo: codex 65536 many: body 65536 characters: ${v}; settled yes; unconfirmed report no; undelivered no\n`;
      assert.equal(run([line], ['live-check: long-echo: ']).text, line, `through the filter whole: ${v}`);
    }
    for (const want of ['whole', 'whole canon wrapped-newline', 'prefix of last word', 'split words to to', 'other suffix', 'other different', 'other longer', 'the tap holds no prompt', 'the tap holds prompts without the line', 'whole times', 'other prompts hold its words', 'other wrapped before after', 'whole canon leading-blank']) {
      assert.ok(seen.has(want), `${want} among ${[...seen].join(' | ')}`);
    }
    // Every other line the block can print, through the filter whole (ruling 279-3 (10)): each not-measured word, the
    // end in both outcomes, the version line's own words.
    const said = [
      ...['did-not-start', 'not-ready', 'no-tap', 'no-credential', 'no-echo', 'not-idle', 'not-idle after its 65536 many line', 'no-tap before its 8192 one line', 'no-tap after its 1500 one line', 'no-outcome after its 65536 many line', 'unreadable 3 payloads in its 16384 one line', 'tap-missed: the row was settled and the tap holds no prompt of its line in its 8192 one line', 'no-outcome in its 1500 many line']
        .map((why) => `live-check: long-echo: omp (omp/18.15.0): not-measured ${why}`),
      'live-check: long-echo: dsh (0.2.0-rc.2): measured, the control line reached the tap',
      `live-check: long-echo: ${end('backend a\ncell a whole; x\n').line}`,
      `live-check: long-echo: ${end('backend a\nbackend b\ncell a prefix 1 of 2 last word 0; x\nnot-measured b no-tap\n').line}`,
      `live-check: long-echo: ${end('backend a\ncell a whole; x\nnot-measured a unreadable 2 payloads in its 1500 many line\n').line}`,
      `live-check: long-echo: ${end('backend a\ncell a whole not settled; x\ncell a whole canon trailing-blank; x\n').line}`,
      'live-check: long-echo: claude 65536 many: body 65536 characters: whole canon trailing-blank not settled; prompts of another line 0; prompts without a word of the check 0; settled no; unconfirmed report yes; undelivered no',
    ];
    for (const l of said) assert.equal(run([`${l}\n`], ['live-check: long-echo: ']).text, `${l}\n`, l);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
  const captures = block.split('\n').filter((l) => l.includes('capture-pane'));
  assert.ok(captures.length >= 2);
  for (const l of captures) assert.ok(/\| pane_class/u.test(l) || /settled_screen\(\)/u.test(l), l);
  assert.ok(!/cat "\$tap|cat "\/work\/le-tap/u.test(block), 'the tap is read only by the comparator');
  // Validator on 2ae49997: a backend not measured must fail the run, and a CLI still busy at the deadline is not idle.
  const shell = block.slice(0, block.indexOf("<<'JS'\n")) + block.slice(block.indexOf('\nJS\n'));
  for (const l of shell.split('\n').filter((x) => /not.measured \$|not_measured/u.test(x) && !x.trim().startsWith('#'))) assert.ok(/not_measured "\$b"|not_measured\(\) \{/u.test(l), l);
  // Ruling 279-4 (a): the wait for a cell's outcome fails into a not-measured of its own word, never on to a verdict.
  assert.ok(/if ! until_ok 400 [^\n]* done_or_said; then not_measured "\$b" "no-outcome after its \$len \$shape line"; break; fi/u.test(shell), 'no outcome: not measured');
  assert.ok(!/done_or_said \|\| true/u.test(shell), 'that wait is not swallowed');
  assert.ok(/result=\$\(node \/work\/le\/long-echo\.mjs end "\$cells"\) \|\| rc=1/u.test(shell) && /\n  exit \$rc\n/u.test(shell), 'the end decides the exit');
  const nm = shell.split('\n').find((l) => /^\s*not_measured\(\) \{/u.test(l));
  assert.ok(nm && nm.includes('>> "$cells"'), 'every not-measured is a line of the cells file');
  const pace = block.split('\n').find((l) => /^\s*pace\(\) \{/u.test(l));
  assert.ok(pace, 'one pace');
  const busy = spawnSync('bash', ['-c', `idle() { false; }; SECONDS=0; ${pace.replace('300', '1')}\npace w; echo "rc $?"`], { encoding: 'utf8' });
  assert.equal(busy.stdout.trim(), 'rc 1', 'a CLI never idle: pace answers false at its deadline');
  const quiet = spawnSync('bash', ['-c', `idle() { true; }; ${pace}\npace w; echo "rc $?"`], { encoding: 'utf8' });
  assert.equal(quiet.stdout.trim(), 'rc 0');
});
