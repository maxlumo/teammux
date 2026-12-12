// Board #55 (owner, 2026-11-06 15:07): live checks with real agent CLIs run only in Docker. The
// rig proves it left this host alone by hashing an ALLOW-LIST of the user's config, credential and
// link paths before and after (orchestrator 15:15: not "everything minus exclusions", which the
// user's own CLIs' session and history writes would turn into false alarms).
import './test-git-env.mjs'; // first: no inherited GIT_ variable reaches this file's git (board #253)
import assert from 'node:assert/strict';
import { chmodSync, copyFileSync, mkdirSync, mkdtempSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { randomBytes } from 'node:crypto';
import { fileURLToPath } from 'node:url';
import test from 'node:test';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { spawn as spawnChild, spawnSync } from 'node:child_process';
import { FIELDS, TEMPLATES, grammar, stepNames } from '../docker/live/kiro-export.mjs';
import { TREE_STATUS, commitWord, imageOf, treeWord } from './live-docker.mjs';
import { catalogueName, hostChanges, hostSnapshot, liveRunArgs, mountArg, stagedCatalogues, stagedCredentials, stagedKiro, unmountable, CREDENTIALS_PREFIX, ENTRY, KILL_GRACE_S, LIFETIME_S, CLIENT_DEADLINE_MS, LINE_CAP, NUMBER_DIGITS, exitLine, lineFilter, prefixOf, runFiltered, scriptsOf, sharedState, vocabulary } from './live-docker.mjs';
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
  // Board #281: restore-evidence's body is its own file, sourced by its branch; its lines are judged with the script's.
  const moved = readFileSync(new URL('../docker/live/restore-evidence.sh', import.meta.url), 'utf8');
  const code = `${sh}\n${moved}`.split('\n').map((l, i) => [i + 1, l.replace(/(^|\s)#.*$/u, '')] as const);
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
  assert.ok(sh.slice(start, close).includes('if [ "$check" = restore-evidence ]; then\n  . /usr/local/lib/teammux-live/restore-evidence.sh\nfi\n'), 'the branch sources the moved body');
  const block = `${sh.slice(start, close)}\n${moved}`.split('\n').map((l) => l.replace(/(^|\s)#.*$/u, ''));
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
// The text a general check's container runs (board #285: live-check.sh and the long-echo body it sources; board #281:
// the restore-evidence body too).
const checkText = scriptsOf('smoke').map((f) => readFileSync(join(repoRoot, f), 'utf8')).join('\n');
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
  const base = ['docker/live/live-check.sh', 'docker/live/long-echo.sh', 'docker/live/long-echo-lib.sh', 'docker/live/restore-evidence.sh'];
  assert.deepEqual(scriptsOf('smoke'), base);
  assert.deepEqual(scriptsOf('kiro-v3'), [...base, 'docker/live/kiro-v3.sh', 'docker/live/kiro-export.mjs']);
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
// A write completes (its callback is called): a clean verdict waits for the writes already begun (284-2 (2)).
const sink = () => { const got: string[] = []; return Object.assign(new EventEmitter(), { got, write: (t: string, cb?: () => void) => { if (t !== '') got.push(t); if (cb) setImmediate(cb); return true; } }); };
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
  assert.ok(/const stop = onSignal\(\);/u.test(main) && /for \(const sig of Object\.keys\(SIGNAL_EXITS\)\) process\.on\(sig, stop\)/u.test(main), 'an interrupted runner ends its container by name, through the run\'s one ending');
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

// ---- Ruling 284-1: THE SHUTDOWN ROAD. One function gives a process up; its rows are GENERATED.
// THE TABLE, every process the runner starts and every stream it holds from it (a source row below counts the spawn
// calls against it, so a new process is red until it has a row here):
//   process                          | streams the runner holds             | given up how
//   the docker client (docker run)   | stdout, stderr (read by the filter)  | giveUp(): SIGKILL, both destroyed, unref
//   the kill helper (docker kill)    | none (stdio 'ignore')                | giveUp() at its deadline or its error
//   docker build                     | none (spawnSync, stdio inherited)    | NO BOUND (ruling 284-1 (4)): it runs before
//     any container and any credential, a hanging build has not been observed, and a signal to the group ends it.
//   git, twice (board #281, 281-1 (b)): | none after it returns (spawnSync,   | NO BOUND, as docker build: both run before
//     rev-parse (sourceRevisionEnv,     |   its output read whole)            |   the build, and the git-env helper keeps
//     given the runner's git) and the   |                                     |   GIT_DIR and its kin out
//     tree's status, one call site
// The signal handler starts no process of its own (ruling 284-2 (1), note 33): it takes the run's one ending.
test('284-1 (2) THE TABLE: the runner starts exactly the processes the table names, each with the streams it says', () => {
  const src = readFileSync(join(repoRoot, 'scripts/live-docker.mjs'), 'utf8');
  const ROWS: [string, RegExp][] = [
    ['the docker client', /spawn\('docker', args, \{ stdio: \['ignore', 'pipe', 'pipe'\] \}\)/gu],
    ['the kill helper', /spawn\('docker', args, \{ stdio: 'ignore' \}\)/gu],
    ['docker build', /spawnSync\('docker', \['build'[^\n]*stdio: 'inherit' \}\)/gu],
    ['git', /spawnSync\('git', args, \{ cwd: repo, encoding: 'utf8', env: withoutRedirects\(\) \}\)/gu],
  ];
  for (const [label, re] of ROWS) assert.equal((src.match(re) ?? []).length, 1, label);
  assert.equal((src.match(/\bspawn(?:Sync)?\(/gu) ?? []).length, ROWS.length, 'no process the table does not name');
  // Board #281 (281-1 (b), the reviewer's note 18): a process started INSIDE an imported function is not a spawn call
  // of this file. The import list is pinned, and for each imported function its OWN source says whether it starts a
  // process (a spawn call, or a call of a run it was given): a new import is red until it has a line here.
  // Ruling 281-2 (3), 281-3 (3): EVERY 'import' the file holds is one the two lists classify, or import.meta, and the
  // lists are pinned IN ORDER, every occurrence: a default or namespace import, a list over several lines, a dynamic
  // import without await, a second import of a module already listed (or the word in a comment) fails here.
  const STATIC = [
    'node:crypto: createHash',
    'node:fs: lstatSync, mkdtempSync, readdirSync, readFileSync, readlinkSync, rmSync',
    'node:path: isAbsolute, join',
    './e2e-docker.mjs: sourceRevisionEnv',
    './git-env.mjs: withoutRedirects',
  ];
  const DYNAMIC = ['node:child_process', 'node:os', 'node:url', 'node:url'];
  const inventory = (t: string) => {
    const imports = [...t.matchAll(/^import \{ ([^}]+) \} from '([^']+)';$/gmu)].map((m) => `${m[2]}: ${m[1]}`);
    const dynamic = [...t.matchAll(/await import\('([^']+)'\)/gu)].map((m) => m[1]);
    const metas = (t.match(/\bimport\.meta\b/gu) ?? []).length;
    return { imports, dynamic, all: (t.match(/\bimport\b/gu) ?? []).length === imports.length + dynamic.length + metas };
  };
  const holds = (t: string) => { const v = inventory(t); return v.all && JSON.stringify(v.imports) === JSON.stringify(STATIC) && JSON.stringify(v.dynamic) === JSON.stringify(DYNAMIC); };
  const now = inventory(src);
  assert.deepEqual(now.imports, STATIC);
  assert.deepEqual(now.dynamic, DYNAMIC, 'every dynamic import, in order');
  assert.ok(now.all, 'every import is classified');
  for (const spelling of ["const { tmpdir: t2 } = await import('node:os');", "import x from './a.mjs';", "import * as x from './a.mjs';", "import {\n  a,\n} from './a.mjs';", "const x = import('./a.mjs');", "import './a.mjs';", "import { join } from 'node:path';"]) {
    assert.ok(!holds(`${src}\n${spelling}\n`), `the control sees: ${spelling.split('\n')[0]}`);
  }
  const body = (file: string, name: string) => {
    const text = readFileSync(join(repoRoot, file), 'utf8');
    const at = text.indexOf(`export function ${name}(`);
    assert.ok(at >= 0, name);
    return text.slice(at, text.indexOf('\n}\n', at));
  };
  const starts = (b: string) => (b.match(/\bspawn(?:Sync)?\(|\brun\(/gu) ?? []).length;
  assert.equal(starts(body('scripts/e2e-docker.mjs', 'sourceRevisionEnv')), 1, 'sourceRevisionEnv starts ONE process, through its run');
  assert.match(src, /sourceRevisionEnv\(\{\}, \(_cmd, args\) => git\(args\)\)/u, 'and the runner gives it its own git, the call site the table counts');
  assert.equal(starts(body('scripts/git-env.mjs', 'withoutRedirects')), 0, 'withoutRedirects starts none');
});

// The exit line by the runner's clock (284-1 (6) as amended, notes 9 and 10): both figures always, the elapsed one
// rounded down; the clock only EXCLUDES. Each boundary, for 124 and 137, as literal lines.
test('284-1 (6) THE EXIT LINE at every boundary: the clock excludes, it never names the limit as the cause', () => {
  const T = '124 is also given by an inner timeout of the check, if one ends it (by source none does since #281)';
  const K = '137 is also given by a docker kill, or the kernel (out of memory)';
  const ROWS: [number, number, string][] = [
    [124, 5_000, `[live] exit 124 after 5 s; limit 2700 s, kill 30 s after: not the time limit; ${T}`],
    [124, 2_699_999, `[live] exit 124 after 2699 s; limit 2700 s, kill 30 s after: not the time limit; ${T}`],
    [124, 2_700_000, `[live] exit 124 after 2700 s; limit 2700 s, kill 30 s after: at or past the time limit: the limit can have ended it; ${T}`],
    [124, 2_715_500, `[live] exit 124 after 2715 s; limit 2700 s, kill 30 s after: at or past the time limit: the limit can have ended it; ${T}`],
    [124, 2_730_000, `[live] exit 124 after 2730 s; limit 2700 s, kill 30 s after: at or past the time limit: the limit can have ended it; ${T}`],
    [137, 2_699_999, `[live] exit 137 after 2699 s; limit 2700 s, kill 30 s after: not the time limit; ${K}`],
    [137, 2_700_000, `[live] exit 137 after 2700 s; limit 2700 s, kill 30 s after: not the time limit's kill; ${K}`],
    [137, 2_729_999, `[live] exit 137 after 2729 s; limit 2700 s, kill 30 s after: not the time limit's kill; ${K}`],
    [137, 2_730_000, `[live] exit 137 after 2730 s; limit 2700 s, kill 30 s after: at or past the time limit: the limit can have ended it; ${K}`],
    [137, 2_731_000, `[live] exit 137 after 2731 s; limit 2700 s, kill 30 s after: at or past the time limit: the limit can have ended it; ${K}`],
    [125, 1_000, '[live] exit 125: docker, or the time limit\'s runner, failed before the check (the daemon, the arguments, or timeout itself)'],
    [126, 1_000, '[live] exit 126: the entry could not be invoked'],
    [127, 1_000, '[live] exit 127: the entry was not found (docker or timeout)'],
  ];
  for (const [code, ms, line] of ROWS) assert.equal(exitLine(code, ms), line, `${code} after ${ms} ms`);
  for (const code of [0, 1, 2, 130, 143]) assert.equal(exitLine(code, 3_000_000), null, `${code}: no host line`);
});

// The FAKE family: event orders, every deadline fired by the row itself through injected timers (no row sleeps).
const KILL_MS = 50;
const DRAIN_MS = 60;
const CLIENT_MS = 100;
const fakeTimers = () => {
  const armed: { fn: () => void; ms: number; live: boolean }[] = [];
  const fire = (ms: number) => {
    const t = armed.find((x) => x.live && x.ms === ms);
    assert.ok(t, `a live timer of ${ms} ms`);
    t.live = false;
    t.fn();
  };
  const set = (fn: () => void, ms: number) => { const t = { fn, ms, live: true }; armed.push(t); return t; };
  const clear = (t?: { live: boolean }) => { if (t) t.live = false; };
  return { armed, fire, set, clear };
};
type Fake = ReturnType<typeof fakeProc>;
const fakeProc = () => Object.assign(new EventEmitter(), { stdout: new PassThrough(), stderr: new PassThrough(), killed: '', unrefd: false, kill(sig: string) { this.killed = sig; }, unref() { this.unrefd = true; } });
// This process's output in the fake rows: its writes complete ('ok'), fail late ('fails': the callback's EPIPE after
// the write was accepted, validator-2's control), or never complete ('never').
const outSink = (mode: 'ok' | 'fails' | 'never' = 'ok') => {
  const got: string[] = [];
  const write = (t: string, cb?: (e?: Error) => void) => {
    if (t !== '') got.push(t);
    if (cb && mode !== 'never') setImmediate(() => cb(mode === 'fails' ? new Error('EPIPE') : undefined));
    return true;
  };
  return Object.assign(new EventEmitter(), { got, write });
};
type Ctx = { child: Fake; out: ReturnType<typeof outSink>; err: ReturnType<typeof outSink>; clock: { t: number }; timers: ReturnType<typeof fakeTimers> };
const ends = (c: Fake, code: number | null) => { c.emit('exit', code); c.emit('close', code); };
const throwing = (what: 'push' | 'end') => (o: Parameters<typeof lineFilter>[0]) => ({ ...lineFilter(o), [what]: () => { throw new Error('inert'); } });
const failed = (why: string) => `[live] FAIL: the run failed (${why}): everything after it is withheld`;
const NO_START = '[live] FAIL: docker could not be spawned; no container was started';
const COUNTED_OF = ' of what the filters had read when the run failed (an unterminated last line and what stayed in the pipes are not counted)';
// A client road: how it ends; and its oracle, from the rulings: started, clean, given up (the kill asked with no close
// waited for), the exit line's words or none, the signal line, its FAIL line as a literal (284-2 (4)), whether the row's
// own admitted line before the end must be written (the positive control of the silence oracle), whether the count
// line carries its qualifier (only where the filters had not ended: 284-3 (2)), and the lines it counts.
type Road = { label: string; spawnThrows?: true; noSpawn?: true; filterOf?: unknown; out?: 'fails' | 'never'; act: (x: Ctx) => void | Promise<void>; started: boolean; clean: boolean; givenUp: boolean; exit: string | null; signal?: true; fail: string | null; control: boolean; qualified?: true; withheld?: number };
const at = (ms: number) => (x: Ctx) => { x.clock.t = ms; };
const ROADS: Road[] = [
  { label: 'a clean zero exit', act: (x) => ends(x.child, 0), started: true, clean: true, givenUp: false, exit: null, fail: null, control: true },
  { label: 'a plain failed check (exit 1)', act: (x) => ends(x.child, 1), started: true, clean: false, givenUp: false, exit: null, fail: null, control: true },
  { label: 'a client ended by a signal', act: (x) => ends(x.child, null), started: true, clean: false, givenUp: false, exit: null, signal: true, fail: null, control: true },
  { label: '124 before the limit', act: (x) => { at(2_699_999)(x); ends(x.child, 124); }, started: true, clean: false, givenUp: false, exit: 'after 2699 s; limit 2700 s, kill 30 s after: not the time limit;', fail: null, control: true },
  { label: '124 at the limit', act: (x) => { at(2_700_000)(x); ends(x.child, 124); }, started: true, clean: false, givenUp: false, exit: 'after 2700 s; limit 2700 s, kill 30 s after: at or past the time limit: the limit can have ended it;', fail: null, control: true },
  { label: '137 within the grace', act: (x) => { at(2_700_000)(x); ends(x.child, 137); }, started: true, clean: false, givenUp: false, exit: 'after 2700 s; limit 2700 s, kill 30 s after: not the time limit\'s kill;', fail: null, control: true },
  { label: '137 past the grace', act: (x) => { at(2_730_000)(x); ends(x.child, 137); }, started: true, clean: false, givenUp: false, exit: 'after 2730 s; limit 2700 s, kill 30 s after: at or past the time limit: the limit can have ended it;', fail: null, control: true },
  { label: '125', act: (x) => ends(x.child, 125), started: true, clean: false, givenUp: false, exit: 'exit 125: docker, or the time limit', fail: null, control: true },
  { label: '126', act: (x) => ends(x.child, 126), started: true, clean: false, givenUp: false, exit: 'exit 126: the entry could not be invoked', fail: null, control: true },
  { label: '127', act: (x) => ends(x.child, 127), started: true, clean: false, givenUp: false, exit: 'exit 127: the entry was not found', fail: null, control: true },
  { label: 'the client\'s error after its start', act: (x) => { x.child.emit('error', new Error('inert')); }, started: true, clean: false, givenUp: true, exit: null, fail: failed('the docker client failed after its start'), control: true , qualified: true },
  { label: 'an error before the start', noSpawn: true, act: (x) => { x.child.emit('error', new Error('ENOENT')); }, started: false, clean: false, givenUp: false, exit: null, fail: NO_START, control: true },
  { label: 'a spawn that throws', spawnThrows: true, noSpawn: true, act: () => {}, started: false, clean: false, givenUp: false, exit: null, fail: NO_START, control: false },
  { label: 'a write error on this process\'s stdout', act: (x) => { x.out.emit('error', new Error('EPIPE')); }, started: true, clean: false, givenUp: true, exit: null, fail: failed('a write to this process\'s output failed'), control: true , qualified: true },
  { label: 'a write error on this process\'s stderr', act: (x) => { x.err.emit('error', new Error('EPIPE')); }, started: true, clean: false, givenUp: true, exit: null, fail: failed('a write to this process\'s output failed'), control: true , qualified: true },
  { label: 'an exception in the filter (stdout)', filterOf: throwing('push'), act: async (x) => { x.child.stdout.write('live-check: codex: ready\n'); await tick(); }, started: true, clean: false, givenUp: true, exit: null, fail: failed('an exception in the filter'), control: false , qualified: true },
  { label: 'an exception in the filter (stderr)', filterOf: throwing('push'), act: async (x) => { x.child.stderr.write('live-check: codex: ready\n'); await tick(); }, started: true, clean: false, givenUp: true, exit: null, fail: failed('an exception in the filter'), control: false , qualified: true },
  { label: 'a read error on stdout', act: (x) => { x.child.stdout.emit('error', new Error('inert')); }, started: true, clean: false, givenUp: true, exit: null, fail: failed('a read error on a pipe'), control: true , qualified: true },
  { label: 'a read error on stderr', act: (x) => { x.child.stderr.emit('error', new Error('inert')); }, started: true, clean: false, givenUp: true, exit: null, fail: failed('a read error on a pipe'), control: true , qualified: true },
  { label: 'an exception at the close', filterOf: throwing('end'), act: (x) => ends(x.child, 0), started: true, clean: false, givenUp: true, exit: null, fail: failed('an exception at the close'), control: true , qualified: true },
  { label: 'the client\'s deadline', act: (x) => x.timers.fire(CLIENT_MS), started: true, clean: false, givenUp: true, exit: null, fail: failed('the docker client outlived its deadline'), control: true , qualified: true },
  { label: 'ROAD (3): an exit whose pipes stay open', act: (x) => { x.child.emit('exit', 0); x.timers.fire(DRAIN_MS); }, started: true, clean: false, givenUp: true, exit: null, fail: failed('the docker client exited and its pipes stayed open'), control: true , qualified: true },
  { label: 'an accepted write that fails after the close', out: 'fails', act: async (x) => { ends(x.child, 0); await tick(); await tick(); }, started: true, clean: false, givenUp: false, exit: null, fail: failed('a write to this process\'s output failed'), control: true },
  { label: 'an unterminated last line, then an accepted write that fails after the close (validator-2)', out: 'fails', act: async (x) => { x.child.stdout.write('live-check: codex: unfinished'); await tick(); ends(x.child, 0); await tick(); await tick(); }, started: true, clean: false, givenUp: false, exit: null, fail: failed('a write to this process\'s output failed'), control: true, withheld: 1 },
  { label: 'a write that never completes', out: 'never', act: (x) => { ends(x.child, 0); x.timers.fire(DRAIN_MS); }, started: true, clean: false, givenUp: false, exit: null, fail: failed('a write to this process\'s output did not complete within 0.06 s'), control: true },
];
// What follows the road's end: each must change nothing, and NOTHING more is written (284-2 (3)):
// an admitted line without the token is counted as a write as much as one carrying it.
const FOLLOWS: [string, (x: Ctx) => void][] = [
  ['nothing', () => {}],
  ['a late close', (x) => ends(x.child, 0)],
  ['a late error', (x) => { x.child.emit('error', new Error('late')); }],
  ['late container lines, admitted and carrying the token', (x) => {
    for (const st of [x.child.stdout, x.child.stderr]) {
      st.write('live-check: codex: PASS (answered ready)\n');
      st.write(`live-check: codex: PASS ${INERT}\n`);
    }
  }],
  ['a second output error', (x) => { x.out.emit('error', new Error('EPIPE')); x.out.emit('error', new Error('EPIPE')); }],
];
// The kill's answers, by event order, with the words its line must carry (literals from the ruling).
const KILLS: [string, ('error' | number)[] | 'never' | 'throws', string][] = [
  ['close 0', [0], 'docker answered exit 0;'],
  ['close 1', [1], 'docker answered exit 1;'],
  ['error alone', ['error'], 'docker answered no answer: the kill failed;'],
  ['error then close (the hang of a390574b)', ['error', 1], 'docker answered no answer: the kill failed;'],
  ['close then error', [0, 'error'], 'docker answered exit 0;'],
  ['close twice', [0, 1], 'docker answered exit 0;'],
  ['never answers', 'never', 'docker answered no answer within 0.05 s;'],
  ['cannot be started', 'throws', 'docker answered nothing: the kill could not be started;'],
];
const CONTROL = 'live-check: codex: PASS (answered ready)\n';

test('284-1 (7) GENERATED, FAKE: every client road x what follows x every answer of the kill: 1000 rows, by the oracle', async () => {
  const counted = { roads: new Map<string, number>(), follows: new Map<string, number>(), kills: new Map<string, number>() };
  let rows = 0;
  for (const road of ROADS) for (const [follow, after] of FOLLOWS) for (const [kname, answers, words] of KILLS) {
    const row = `${road.label} / then ${follow} / kill ${kname}`;
    const child = fakeProc();
    // A spawn that throws hands the runner no child: what follows is emitted on a process nobody holds.
    if (road.spawnThrows) child.on('error', () => {});
    const kills: Fake[] = [];
    const asks: string[][] = [];
    const spawn = (_c: string, a: string[]) => {
      if (a[0] !== 'kill') {
        if (road.spawnThrows) throw new Error('EAGAIN');
        return child;
      }
      asks.push(a);
      if (answers === 'throws') throw new Error('ENOENT');
      const k = fakeProc();
      kills.push(k);
      if (answers !== 'never') setImmediate(() => { for (const e of answers) e === 'error' ? k.emit('error', new Error('inert')) : k.emit('close', e); });
      return k;
    };
    const out = outSink(road.out);
    const err = outSink(road.out);
    // Nor does it listen on this process's output then (it returns before): an error there is nobody's.
    if (road.spawnThrows) out.on('error', () => {});
    const said: string[] = [];
    const x: Ctx = { child, out, err, clock: { t: 0 }, timers: fakeTimers() };
    const filterOf = (road.filterOf ?? lineFilter) as typeof lineFilter;
    const done = runFiltered({ args: NAME, check: 'smoke', repo: repoRoot, spawn: spawn as never, out, err, log: (l: string) => said.push(l), killDeadlineMs: KILL_MS, drainDeadlineMs: DRAIN_MS, writeDeadlineMs: DRAIN_MS, clientDeadlineMs: CLIENT_MS, filterOf, timers: x.timers, now: () => x.clock.t });
    if (!road.noSpawn) child.emit('spawn');
    child.stdout.write(CONTROL);
    await tick();
    assert.deepEqual(out.got, road.control ? [CONTROL] : [], `${row}: the positive control, written before the end`);
    await road.act(x);
    const asked = road.started && !road.clean;
    if (road.givenUp) {
      assert.equal(asks.length, 1, `${row}: the kill asked at once, with no close`);
      assert.equal(child.killed, 'SIGKILL', `${row}: the client killed`);
      assert.ok(child.stdout.destroyed && child.stderr.destroyed && child.unrefd, `${row}: both streams destroyed, let go`);
    }
    const written = [out.got.length, err.got.length];
    // What follows comes while the ending is under way (its kill may be pending) and again after the run settled. A
    // clean road's ending waits for this process's writes, so an output error then is not late: it comes after only.
    if (!road.clean) after(x);
    if (answers === 'never') for (let i = 0; i < 4 && !kills.length && asked; i++) await tick();
    if (answers === 'never' && kills.length) x.timers.fire(KILL_MS);
    assert.equal(await settle(done), road.clean ? 0 : 1, `${row}: the code`);
    after(x);
    await tick();
    assert.deepEqual([out.got.length, err.got.length], written, `${row}: NOTHING written after the end`);
    assert.deepEqual(asks, asked ? [['kill', 'tmm-live-test']] : [], `${row}: the kill asked ${asked ? 'once, by the exact name' : 'never'}`);
    const clean = said.filter((l) => l.startsWith('[live] not a clean end:'));
    assert.equal(clean.length, asked ? 1 : 0, `${row}: the one line`);
    if (asked) {
      assert.ok(clean[0].includes('\'docker kill tmm-live-test\'') && clean[0].includes(words) && clean[0].endsWith(`time limit of ${LIFETIME_S} s`), `${row}: ${clean[0]}`);
      assert.ok(!/gone|still running|failed to end|could not be ended/u.test(clean[0]), `${row}: infers nothing`);
    }
    const counts = said.filter((l) => l.startsWith('[live] the filter withheld'));
    assert.equal(counts.length, road.started ? 1 : 0, `${row}: the count line ${road.started ? 'once' : 'never'}`);
    if (road.started) {
      const plain = `[live] the filter withheld ${road.withheld ?? 0} non-empty line(s) and 0 token(s) of the container's output`;
      assert.equal(counts[0], road.qualified ? plain + COUNTED_OF : plain, `${row}: the count line says what it counts`);
    }
    if (asked) assert.ok(said.indexOf(counts[0]) < said.indexOf(clean[0]), `${row}: the count before the kill's line`);
    const exitLines = said.filter((l) => /^\[live\] exit \d+/u.test(l));
    assert.equal(exitLines.length, road.exit ? 1 : 0, `${row}: the exit line`);
    if (road.exit) assert.ok(exitLines[0].includes(road.exit), `${row}: ${exitLines[0]}`);
    assert.equal(once(said, /ended by a signal/u), road.signal ? 1 : 0, `${row}: the signal line`);
    assert.deepEqual(said.filter((l) => l.startsWith('[live] FAIL')), road.fail ? [road.fail] : [], `${row}: the FAIL line, whole`);
    assert.ok(![...out.got, ...err.got].join('').includes(INERT), `${row}: the inert token never written`);
    assert.ok(x.timers.armed.every((t) => !t.live), `${row}: no deadline left armed`);
    rows++;
    for (const [m, k] of [[counted.roads, road.label], [counted.follows, follow], [counted.kills, kname]] as const) m.set(k, (m.get(k) ?? 0) + 1);
  }
  assert.equal(rows, 1000, 'the table: 25 roads x 5 follows x 8 answers');
  assert.deepEqual([counted.roads.size, counted.follows.size, counted.kills.size], [25, 5, 8]);
  for (const [m, n] of [[counted.roads, 40], [counted.follows, 200], [counted.kills, 125]] as const) for (const [k, v] of m) assert.equal(v, n, `class ${k}`);
});

// The REAL family: inert node programs stand in for docker (no docker, no credential). Each runner is its own node
// process; a row passes when THAT process has exited by itself (a row's own timeout is its failure, never a figure
// of speed) and the runner's direct children are gone. The pipe-keeping descendants are this test's to end.
// The inert program: argv how (exit0, exit1, never, late0: answers 0 after 1 s, loud: many admitted lines then exit 0),
// keep (a child that keeps every stream it was given), the record file, then docker's own arguments.
const INERT_PROGRAM = [
  'const [how, keep, file, ...rest] = process.argv.slice(1);',
  'const fs = require("fs");',
  'process.on("SIGTERM", () => {});',
  'fs.appendFileSync(file, `pid ${process.pid} ${rest.join(" ")}\\n`);',
  'if (keep === "yes") {',
  '  const c = require("child_process").spawn(process.execPath, ["-e", "process.on(\'SIGTERM\', () => {}); setInterval(() => {}, 1000)"], { stdio: "inherit" });',
  '  fs.appendFileSync(file, `descendant ${c.pid}\\n`);',
  '}',
  'if (how === "loud") process.stdout.write("live-check: codex: ready\\n".repeat(20000), () => process.exit(0));',
  'else process.stdout.write("live-check: codex: ready\\n");',
  'if (how === "exit0") process.exit(0);',
  'if (how === "exit1") process.exit(1);',
  'if (how === "late0") setTimeout(() => process.exit(0), 1000);',
  'setInterval(() => {}, 1000);',
].join('\n');
type Cell = {
  client: 'exit0' | 'exit1' | 'never' | 'abort' | 'filter' | 'loud';
  keep: 'yes' | 'no';
  kill: 'exit0' | 'exit1' | 'never' | 'late0';
  signals?: ('SIGINT' | 'SIGTERM' | 'SIGHUP')[];
  when?: 'running' | 'in flight' | 'answered' | 'waiting for its writes';
  out?: 'fails late' | 'succeeds late' | 'blocked pipe' | 'read pipe';
};
// The driver is a runner: runFiltered, then exitWhenWritten as main's bootstrap ends it; onSignal registered as main
// does. Its log goes to its stdout (read by the row) and to the record file. 'ready' tells the row the state a signal
// is to arrive in has been reached.
const DRIVER = (cell: Cell, file: string) => `
  import { runFiltered, onSignal, SIGNAL_EXITS, exitWhenWritten } from ${JSON.stringify(join(repoRoot, 'scripts/live-docker.mjs'))};
  import { spawn as real } from 'node:child_process';
  import { EventEmitter } from 'node:events';
  import { Writable } from 'node:stream';
  import { Socket } from 'node:net';
  import { appendFileSync } from 'node:fs';
  const cell = ${JSON.stringify(cell)};
  const file = ${JSON.stringify(file)};
  const INERT = ${JSON.stringify(INERT_PROGRAM)};
  const late = (e) => new Writable({ write(_c, _e, cb) { setTimeout(() => cb(e), 50); } });
  const out = cell.out === 'fails late' ? late(new Error('EPIPE')) : cell.out === 'succeeds late' ? late() : cell.out ? new Socket({ fd: 3, readable: false }) : Object.assign(new EventEmitter(), { write: (_t, cb) => { cb?.(); return true; } });
  const ready = () => console.log('ready');
  // The runner's output bound, its own figure in the blocked cells, so the row can see it armed and fired.
  const W = cell.out === 'blocked pipe' ? 3000 : 300;
  const mark = (what) => { console.log(what); appendFileSync(file, what + '\\n'); };
  const timers = {
    set: (fn, ms) => {
      if (ms === W) mark('write bound armed');
      return setTimeout(() => { if (ms === W) mark('write bound fired'); fn(); }, ms);
    },
    clear: (t) => clearTimeout(t),
  };
  const log = (l) => {
    console.log(l);
    appendFileSync(file, 'log ' + l + '\\n');
    if (cell.when === 'in flight' && l.startsWith('[live] the filter withheld')) ready();
  };
  const ac = new AbortController();
  const spawn = (_c, args, opts) => {
    const kill = args[0] === 'kill';
    const how = kill ? cell.kill : ['exit0', 'exit1', 'loud'].includes(cell.client) ? cell.client : 'never';
    const keep = kill ? (cell.kill === 'never' ? 'yes' : 'no') : cell.keep;
    const p = real(process.execPath, ['-e', INERT, how, keep, file, ...args], kill || cell.client !== 'abort' ? opts : { ...opts, signal: ac.signal });
    // The road is taken once the client has written its first line, which it does after its descendant exists.
    if (!kill) p.stdout.once('data', () => setImmediate(() => {
      if (cell.client === 'abort') ac.abort();
      if (cell.client === 'filter') out.emit('error', new Error('EPIPE'));
      if (cell.when === 'running') ready();
    }));
    return p;
  };
  if (cell.signals) {
    const stop = onSignal();
    for (const s of Object.keys(SIGNAL_EXITS)) process.on(s, stop);
  }
  const done = await runFiltered({ args: ['run', '--name', 'tmm-live-test'], check: 'smoke', repo: ${JSON.stringify(repoRoot)}, spawn, out, err: out, log, killDeadlineMs: 1500, drainDeadlineMs: 250, writeDeadlineMs: W, timers, clientDeadlineMs: cell.client === 'never' && !cell.signals ? 2000 : 60000 });
  log('settled ' + done);
  if (cell.when === 'answered') { ready(); setInterval(() => {}, 1000); } else await exitWhenWritten(done, { streams: [out], ms: W, timers });
`;
// Gone: the pid absent, or a zombie (killed, not yet reaped). A /proc that cannot be read observes nothing: it FAILS
// by name, never counts as gone (284-2 (5)).
const gone = (pid: number) => {
  let stat: string;
  try { stat = readFileSync(`/proc/${pid}/stat`, 'utf8'); } catch (e) {
    if ((e as NodeJS.ErrnoException).code === 'ENOENT') return true;
    throw new Error(`/proc/${pid}/stat cannot be read (${(e as NodeJS.ErrnoException).code}): whether the process is gone is not observed`);
  }
  return /^\d+ \(.*\) Z/u.test(stat);
};
type Result = { status: number | null; signal: string | null; guarded: boolean; lines: string[]; rec: string[]; direct: number[]; descendants: number[] };
const realCell = (cell: Cell, dir: string, n: number) => new Promise<Result>((resolve) => {
  const file = join(dir, `cell-${n}`);
  writeFileSync(file, '');
  const p = spawnChild(process.execPath, ['--input-type=module', '-e', DRIVER(cell, file)], { stdio: ['ignore', 'pipe', 'inherit', 'pipe'] });
  // The runner's own output for the (2) cells: a real pipe whose reader reads, or STOPS reading ('blocked pipe').
  const fd3 = p.stdio[3] as NodeJS.ReadableStream;
  if (cell.out === 'blocked pipe') fd3.pause();
  else fd3.resume();
  let text = '';
  let guarded = false;
  // The row's own timeout is its failure: the runner did not exit by itself.
  const guard = setTimeout(() => { guarded = true; p.kill('SIGKILL'); }, 20_000);
  p.stdout!.setEncoding('utf8');
  let armed = false;
  let second = false;
  p.stdout!.on('data', (c: string) => {
    const before = text.split('\n').filter((l) => l === 'ready').length;
    text += c;
    // The first signal at the state's fact; a second only once the first is taken (its line is written): two signals
    // pending at once are delivered in the kernel's own order, so 'the first' would not be defined.
    if (cell.signals && before === 0 && text.split('\n').includes('ready')) p.kill(cell.signals[0]);
    if (cell.signals?.[1] && !second && text.includes('[live] interrupted by')) {
      second = true;
      p.kill(cell.signals[1]);
    }
    // 284-3 (1): the blocked cells' own guard, armed when the run's write bound is: between one bound and two for the
    // plain cell (two waits fail the row), under one after a signal (the signal ends the wait at once).
    if (cell.out === 'blocked pipe' && !armed && text.split('\n').includes('write bound armed')) {
      armed = true;
      if (cell.when === 'waiting for its writes') p.kill(cell.signals![0]);
      setTimeout(() => { guarded = true; p.kill('SIGKILL'); }, cell.signals ? 1500 : 4500);
    }
  });
  p.on('exit', (status, signal) => {
    clearTimeout(guard);
    const rec = readFileSync(file, 'utf8').split('\n');
    const pids = (what: string) => rec.filter((l) => l.startsWith(`${what} `)).map((l) => Number(l.split(' ')[1]));
    resolve({ status, signal, guarded, lines: text.split('\n').filter(Boolean), rec, direct: pids('pid'), descendants: pids('descendant') });
  });
});

test('284-1 (7) + 284-2 GENERATED, REAL: client x descendant x kill, the signals by state, the runner\'s own output: 55 runner processes exit by themselves', async () => {
  const CELLS: Cell[] = [];
  for (const client of ['exit0', 'exit1', 'never', 'abort', 'filter'] as const) for (const keep of ['no', 'yes'] as const) for (const kill of ['exit0', 'exit1', 'never'] as const) CELLS.push({ client, keep, kill });
  // 284-2 (1): each signal x the state it arrives in x the kill's answer; and a second signal, the same or another,
  // while the kill is in flight. 'in flight' and 'answered' runs are plain failed checks, so a kill is asked.
  for (const sig of ['SIGINT', 'SIGTERM', 'SIGHUP'] as const) {
    for (const when of ['running', 'in flight', 'answered'] as const) for (const kill of when === 'in flight' ? (['late0', 'never'] as const) : (['exit0', 'never'] as const)) CELLS.push({ client: when === 'running' ? 'never' : 'exit1', keep: 'no', kill, signals: [sig], when });
  }
  for (const second of ['SIGTERM', 'SIGINT'] as const) CELLS.push({ client: 'exit1', keep: 'no', kill: 'never', signals: ['SIGTERM', second], when: 'in flight' });
  // 284-3 (1): a signal while the ending waits for its writes to a blocked pipe: the kill's deadline is the one bound.
  CELLS.push({ client: 'loud', keep: 'no', kill: 'exit0', signals: ['SIGTERM'], when: 'waiting for its writes', out: 'blocked pipe' });
  // 284-2 (2): the runner's own output: a late failing write (validator-2's control), its positive control (each write
  // completes 50 ms late), a real pipe whose reader stops reading while 20,000 admitted lines are written to it, and
  // the same pipe read.
  for (const out of ['fails late', 'succeeds late', 'blocked pipe', 'read pipe'] as const) CELLS.push({ client: out.endsWith('pipe') ? 'loud' : 'exit0', keep: 'no', kill: 'exit0', out });
  assert.equal(CELLS.length, 55);
  const NAMED: [string, (c: Cell) => boolean][] = [
    ['validator-2 #283 note 58', (c) => !c.signals && !c.out && c.client === 'exit1' && c.kill === 'never'],
    ['validator-2 #283 note 60', (c) => c.client === 'abort' && c.keep === 'yes'],
    ['the reviewer\'s R1', (c) => c.client === 'filter' && c.keep === 'yes'],
    ['road (3)', (c) => (c.client === 'exit0' || c.client === 'exit1') && c.keep === 'yes'],
    ['validator-2 #284 signal while running', (c) => c.when === 'running'],
    ['validator-2 #284 signal while the kill is in flight', (c) => c.when === 'in flight'],
    ['validator-2 #284 a late failing write', (c) => c.out === 'fails late'],
    ['the blocked pipe of ruling 284-2 note 27', (c) => c.out === 'blocked pipe' && !c.signals],
    ['ruling 284-3 (1): a signal while the ending waits for its writes', (c) => c.when === 'waiting for its writes'],
  ];
  for (const [label, is] of NAMED) assert.ok(CELLS.some(is), label);
  const proc = readFileSync('/proc/self/stat', 'utf8');
  assert.ok(proc.startsWith(`${process.pid} `), 'this host has a readable /proc: the gone witness can observe');
  const dir = mkdtempSync(join(tmpdir(), 'tmm-284-'));
  const results: Result[] = [];
  try {
    for (let i = 0; i < CELLS.length; i += 6) results.push(...await Promise.all(CELLS.slice(i, i + 6).map((c, j) => realCell(c, dir, i + j))));
  } finally {
    // The test's own leftovers: every descendant, and the direct children of a runner its guard had to kill (284-2 (6)).
    for (const r of results) for (const pid of [...r.descendants, ...(r.guarded ? r.direct : [])]) { try { process.kill(pid, 'SIGKILL'); } catch { /* gone */ } }
    rmSync(dir, { recursive: true, force: true });
  }
  for (const [i, cell] of CELLS.entries()) {
    const r = results[i];
    const row = JSON.stringify(cell);
    const named = NAMED.filter(([, is]) => is(cell)).map(([l]) => l).join(', ');
    assert.ok(!r.guarded && r.signal === null, `${row} ${named}: the runner exited by itself, not by the row's own timeout`);
    const logs = r.rec.filter((l) => l.startsWith('log ')).map((l) => l.slice(4));
    const asked = r.rec.filter((l) => l.startsWith('pid ') && l.endsWith(' kill tmm-live-test'));
    const counts = logs.filter((l) => l.startsWith('[live] the filter withheld'));
    if (cell.signals) {
      const [sig] = cell.signals;
      const code = { SIGINT: 130, SIGTERM: 143, SIGHUP: 129 }[sig];
      assert.equal(r.status, code, `${row}: the first signal's code`);
      assert.equal(asked.length, 1, `${row}: the kill asked exactly once, by the exact name`);
      assert.equal(counts.length, 1, `${row}: the count line once`);
      assert.deepEqual(logs.filter((l) => l.startsWith('[live] interrupted')), [`[live] interrupted by ${sig}: the runner exits ${code} when its ending completes`], `${row}: the signal's line once`);
      assert.ok(logs.indexOf(counts[0]) < logs.findIndex((l) => l.startsWith('[live] interrupted')), `${row}: the count line before the signal's line`);
      if (cell.when === 'in flight') assert.equal(logs.filter((l) => l.startsWith('[live] not a clean end:')).length, 1, `${row}: the kill in flight answered or reached its deadline, its line written`);
      if (cell.when === 'waiting for its writes') assert.deepEqual(r.rec.filter((l) => l.startsWith('write bound')), ['write bound armed'], `${row}: the signal ended the wait; its bound never fired`);
    } else {
      const clean = cell.out ? cell.out === 'succeeds late' || cell.out === 'read pipe' : cell.client === 'exit0' && cell.keep === 'no';
      assert.equal(r.status, clean ? 0 : 1, `${row} ${named}: the runner's code: ${r.lines.join(' | ')}`);
      assert.ok(logs.includes(`settled ${clean ? 0 : 1}`), `${row} ${named}: settled`);
      assert.equal(asked.length, clean ? 0 : 1, `${row}: the kill asked ${clean ? 'never' : 'once, by the exact name'}`);
      assert.equal(counts.length, 1, `${row}: the count line once`);
      const killAt = logs.findIndex((l) => l.startsWith('[live] not a clean end:'));
      assert.equal(killAt >= 0, !clean, `${row}: the kill's line`);
      if (!clean) assert.ok(logs.indexOf(counts[0]) < killAt && killAt < logs.indexOf('settled 1'), `${row}: count, kill, settle in order`);
      if (cell.out === 'fails late') assert.ok(logs.includes('[live] FAIL: the run failed (a write to this process\'s output failed): everything after it is withheld'), row);
      if (cell.out === 'blocked pipe') {
        const fail = '[live] FAIL: the run failed (a write to this process\'s output did not complete within 3 s): everything after it is withheld';
        assert.deepEqual(logs.filter((l) => l.startsWith('[live] FAIL')), [fail], `${row}: one FAIL line, the bound's`);
        assert.deepEqual(r.rec.filter((l) => l.startsWith('write bound')), ['write bound armed', 'write bound fired'], `${row}: ONE bound, armed and fired once: the exit did not wait again`);
        assert.ok(r.rec.indexOf('write bound fired') < r.rec.indexOf(`log ${fail}`), `${row}: the bound, then its FAIL line`);
      }
    }
    // A descendant that keeps the pipes existed BEFORE the runner gave up or ended (read from the one record).
    if (cell.keep === 'yes') {
      const first = r.rec.findIndex((l) => l.startsWith('log '));
      assert.ok(r.rec.findIndex((l) => l.startsWith('descendant ')) < first && first >= 0, `${row}: the descendant came first`);
    }
    for (const pid of r.direct) {
      // A KILL is delivered at once but not reaped at once: read the fact again until it holds (the row's own bound).
      for (let left = 0; !gone(pid) && left < 500; left++) await new Promise((res) => setTimeout(res, 10));
      assert.ok(gone(pid), `${row}: the runner's direct child ${pid} is gone`);
    }
  }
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
  // Board #285: the block's body is its own file, sourced by live-check.sh's long-echo branch and copied into the image;
  // ruling 285-6 (a): it sources its shared part, long-echo-lib.sh, where it stood (the rows read the two as one text).
  const main = readFileSync(join(repoRoot, 'docker/live/long-echo.sh'), 'utf8');
  const block = readFileSync(join(repoRoot, 'docker/live/long-echo-lib.sh'), 'utf8') + main;
  const live = readFileSync(join(repoRoot, 'docker/live/live-check.sh'), 'utf8');
  assert.ok(live.includes('if [ "$check" = long-echo ]; then\n  . /usr/local/lib/teammux-live/long-echo.sh\nfi\n') && main.includes('\n  . /usr/local/lib/teammux-live/long-echo-lib.sh\n'), 'the branch sources the body, the body its shared part');
  assert.equal(readFileSync(join(repoRoot, 'docker/validator/Dockerfile'), 'utf8').match(/^COPY [^\n]*docker\/live\/long-echo(-lib)?\.sh [^\n]*\/usr\/local\/lib\/teammux-live\/$/gmu)?.length, 2, 'the image holds both');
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
    // Board #285: the 'verdict' mode as the driver calls it, end to end on inert files: the run's lines beside the
    // body file, a read-only state.db with the window's prompt rows after the point, the snapshot it reads.
    {
      const { DatabaseSync } = await import('node:sqlite');
      const le = join(dir, 'le');
      mkdirSync(join(le, 'tap'), { recursive: true });
      const own = 'LE279-codex-1500-one-t02';
      const line = `@lecodex ${own} reply with the single word ok`;
      writeFileSync(join(le, `${own}.line`), line);
      writeFileSync(join(le, 'LE279-codex-1500-one-t01.line'), 'an earlier line t01n00001');
      const prompt = `[tmm chat 2026-12-12 06:30] human: ${line}`;
      writeFileSync(join(le, 'tap', '0.json'), JSON.stringify({ hook_event_name: 'UserPromptSubmit', prompt }));
      const db = new DatabaseSync(join(le, 'state.db'));
      db.exec("CREATE TABLE activity (id INTEGER PRIMARY KEY, win TEXT, kind TEXT, text TEXT, via TEXT)");
      db.prepare('INSERT INTO activity (id, win, kind, text, via) VALUES (?, ?, ?, ?, ?)').run(4, 'lecodex', 'prompt', 'before the point', 'local');
      db.prepare('INSERT INTO activity (id, win, kind, text, via) VALUES (?, ?, ?, ?, ?)').run(7, 'lecodex', 'prompt', prompt, 'app');
      db.close();
      const mode = (...args: string[]) => spawnSync(process.execPath, [file, ...args], { encoding: 'utf8' }).stdout;
      assert.equal(mode('snapshot', join(le, 'tap'), join(le, 'snap')), 'ok');
      const args = (since: string) => ['verdict', join(le, 'snap'), join(le, `${own}.line`), own, '02', 'settled', join(le, 'state.db'), 'lecodex', since, 'codex'];
      assert.equal(mode(...args('5')), "whole; prompts of another line 0; prompts without a word of the check 0; the bounded cross-check agrees: texts 1, the CLI's own by count 0");
      assert.equal(mode(...args('0')), 'not-measured witness: a prompt row the tap does not hold, of 2 rows and 1 tapped prompts', 'a row before the point is not this cell\'s');
      const unread = [...args('5')]; unread[6] = join(le, 'no-such.db');
      assert.equal(mode(...unread), 'not-measured witness: the prompt rows could not be read', 'a store it cannot read: not measured, by name');
      // Ruling 285-3 (2): validator's fixture, a state.db that is not a database.
      writeFileSync(join(le, 'bad.db'), 'not a database');
      const bad = [...args('5')]; bad[6] = join(le, 'bad.db');
      assert.equal(mode(...bad), 'not-measured witness: the prompt rows could not be read');
      // Ruling 285-3 (1): the line in a Stop payload only is no prompt; it is counted on its own word.
      mkdirSync(join(le, 'stop'));
      writeFileSync(join(le, 'stop', '0.json'), JSON.stringify({ hook_event_name: 'Stop', prompt }));
      const stop = [...args('5')]; stop[1] = join(le, 'stop'); stop[5] = 'reported';
      assert.equal(mode(...stop), 'not-measured witness: a prompt row the tap does not hold, of 1 rows and 0 tapped prompts', 'the row is not the Stop payload\'s');
      const none = [...stop]; none[8] = '7';
      assert.equal(mode(...none), 'the tap holds no prompt; prompts of another line 0; prompts without a word of the check 0; other events with text 1; the bounded cross-check agrees: texts 0, the CLI\'s own by count 0');
      // Rulings 285-3 (2), 285-4: EVERY reader of the store, cut out of the file and run on a state.db that is not a
      // database, answers 2 (its read failed): never settled, reported or a count. On a real store each reads its rows.
      const fn = (name: string) => {
        const one = block.split('\n').find((l) => l.startsWith(`  ${name}() {`));
        if (one?.trimEnd().endsWith('}')) return one;
        const at = block.indexOf(`  ${name}() {\n`);
        assert.ok(at >= 0, name);
        return block.slice(at, block.indexOf('\n  }\n', at) + 4);
      };
      const readers = ['num', 'pending', 'owed', 'warned', 'point', 'settled', 'line_settled', 'reported_as', 'said', 'done_or_said'].map(fn).join('\n');
      const ask = (store: string) => spawnSync('bash', ['-c', `cfg=${store}\nagain_store=0\n${readers}\nfor q in "settled lecodex" "line_settled lecodex m" "said lecodex m" "reported_as lecodex unconfirmed m" "num point" "done_or_said lecodex m"; do r=0; $q || r=$?; echo "$q $r"; done`], { encoding: 'utf8' }).stdout;
      mkdirSync(join(le, 'badcfg')); writeFileSync(join(le, 'badcfg', 'state.db'), 'not a database');
      assert.equal(ask(join(le, 'badcfg')), 'settled lecodex 2\nline_settled lecodex m 2\nsaid lecodex m 2\nreported_as lecodex unconfirmed m 2\nnum point 2\ndone_or_said lecodex m 2\n', 'a store it cannot read');
      const good = new DatabaseSync(join(le, 'state.db'));
      good.exec('CREATE TABLE deliveries (win TEXT, line TEXT)');
      good.close();
      assert.equal(ask(le), 'settled lecodex 0\nline_settled lecodex m 0\nsaid lecodex m 1\nreported_as lecodex unconfirmed m 1\nnum point 0\ndone_or_said lecodex m 0\n', 'a store it reads');
      // Ruling 285-4: a wait's end names its LAST poll; a failed poll a later one replaced is counted, never a reason.
      // The real await, pace, the poll and fact, cut out of the file, over stand-in readers that answer from a list
      // ('x' a failed read; the last answer repeats). THE CLOCK IS THE ROW'S (#285 note 129): the wait's deadline is far
      // (1000) and its 'sleep' is a function of its own shell that steps SECONDS by 400, so a wait to its deadline makes
      // EXACTLY four polls (at 0, 400, 800, 1200 s) and a deadline of 0 exactly one. SECONDS is unset first, so it is a
      // plain variable that never ticks (an assigned special SECONDS goes on counting the wall clock: validator's jump).
      const waits = ['await', 'again', 'say', 'num', 'line_settled', 'reported_as', 'said', 'done_or_said', 'idle', 'pace', 'gone', 'fact'].map(fn).join('\n');
      const stand = (answers: Record<string, string>, run: string) => {
        const d = mkdtempSync(join(dir, 'w285-'));
        for (const [k, v] of Object.entries(answers)) writeFileSync(join(d, k), `${v}\n`);
        const pre = `D=${d}; ok() { echo "ok $1"; }; again_store=0; again_room=0; pace_secs=1000
unset SECONDS; SECONDS=0; sleep() { SECONDS=$((SECONDS + 400)); }
next() { local a; a=$(head -n1 "$D/$1"); [ "$(wc -l < "$D/$1")" -gt 1 ] && sed -i 1d "$D/$1"; [ "$a" = x ] && return 1; echo "$a"; }
owed() { next owed; }; warned() { next "warned-$2"; }; tmm() { local a; a=$(next room) || return 1; echo "lecodex [x] $a"; }`;
        return spawnSync('bash', ['-c', `set -euo pipefail\n${pre}\n${waits}\n${run}`], { encoding: 'utf8' }).stdout.split('\n').filter((l) => l && !l.startsWith('ok ')).join('\n');
      };
      const cell = 'r=0; await "$T" "the line" store done_or_said lecodex m || r=$?; echo "$r $again_store $again_room$(again)"';
      // A read that fails once and then reads until a true timeout: no outcome, the count 1.
      assert.equal(stand({ owed: 'x\n1', 'warned-unconfirmed': '0', 'warned-undelivered': '0' }, `T=1000; ${cell}`), '1 1 0; store reads asked again 1');
      // The same answers when the first poll is the last (deadline 0, the state of note 126's red): could not be read, none replaced.
      assert.equal(stand({ owed: 'x\n1', 'warned-unconfirmed': '0', 'warned-undelivered': '0' }, `T=0; ${cell}`), '2 0 0');
      // Ruling 285-8: the stand-in's own prelude makes SECONDS an ordinary variable: a letter assigned to it reads back
      // as the letter (bash's special SECONDS would make it a number), so nothing but the stand-in's sleep moves it.
      assert.equal(stand({}, 'SECONDS=x; echo "$SECONDS"'), 'x');
      // The last poll: the row reads 'not settled' and a report read fails: could not be read, never 'no outcome'.
      assert.equal(stand({ owed: '1', 'warned-unconfirmed': 'x', 'warned-undelivered': '0' }, `T=0; ${cell}`), '2 0 0');
      // A store failure early, then healthy: the outcome plus the count.
      assert.equal(stand({ owed: 'x\n0', 'warned-unconfirmed': '0', 'warned-undelivered': '0' }, `T=1000; ${cell}`), '0 1 0; store reads asked again 1');
      // The row unread, a report read that gives the outcome: the outcome, and the failed read counted.
      assert.equal(stand({ owed: 'x', 'warned-unconfirmed': '1', 'warned-undelivered': '0' }, `T=0; ${cell}`), '0 1 0; store reads asked again 1');
      // said's own arm: the first report kind fails, the second gives the outcome: the outcome, the failed read counted.
      assert.equal(stand({ owed: '1', 'warned-unconfirmed': 'x', 'warned-undelivered': '1' }, `T=0; ${cell}`), '0 1 0; store reads asked again 1');
      // THE TOOL'S OWN LINES (ruling 285-5): the driver's wait for the outcome and its pace, cut out of the file (their
      // 400 s deadline made the row's far 1000 s), with its own not_measured, over the stand-ins: every ending carries
      // this stage's count, printed; the cells' file keeps the word alone. (At 391b691e this row asserted a line the TEST composed from gone
      // and again, so it passed while the tool printed no count on a not-measured line.)
      const from = block.indexOf('      r=0; await 400 ');
      const driverEnds = block.slice(from, block.indexOf('\n', block.indexOf('      if [ $r != 0 ]; then not_measured "$b" "$(gone $r room not-idle)', from)) + 1);
      assert.equal(driverEnds.split('\n').filter((l) => l && !l.trim().startsWith('#')).length, 4, driverEnds);
      const nm = ['not_measured', 'verdict_line'].map(fn).join('\n');
      const printed = (answers: Record<string, string>) => stand(answers, `cells=$D/cells; : > "$cells"; ok() { echo "line $1"; }; codex() { echo v; }\n${nm}\nb=codex; w=lecodex; marker=m; len=1500; shape=one\nfor _ in 1; do\n${driverEnds.replace('await 400 ', 'await 1000 ')}done\necho "file $(cat "$cells")"`)
        .split('\n').filter((l) => !l.startsWith('line timed out')).join(' | ');
      // The true timeout after one replaced poll: no-outcome, with the count 1.
      assert.equal(printed({ owed: 'x\n1', 'warned-unconfirmed': '0', 'warned-undelivered': '0' }), 'line codex (v): not-measured no-outcome after its 1500 one line; store reads asked again 1 | file not-measured codex no-outcome after its 1500 one line');
      // The busy room after a store failure: not-idle, with the store's count, never the room's.
      assert.equal(printed({ owed: 'x\n0', 'warned-unconfirmed': '0', 'warned-undelivered': '0', room: 'busy' }), 'line codex (v): not-measured not-idle after its 1500 one line; store reads asked again 1 | file not-measured codex not-idle after its 1500 one line');
      // The last poll unread (the row 'not settled', a report read failing): could not be read, with the three polls before it.
      assert.match(printed({ owed: '1', 'warned-unconfirmed': 'x', 'warned-undelivered': '0' }), /^line codex \(v\): not-measured the store could not be read after its 1500 one line; store reads asked again 3 \| file not-measured codex the store could not be read after its 1500 one line$/u);
      // The await's own 'timed out' line goes through the one place too.
      assert.match(stand({ owed: 'x\n1', 'warned-unconfirmed': '0', 'warned-undelivered': '0' }, `ok() { echo "line $1"; }\nT=1000; ${cell} >/dev/null`), /^line timed out after 1000s: the line; store reads asked again 1$/u);
      // The counts start at the TOP of each backend's turn and each cell (the reviewer's (i)): a cell with a count, then a
      // cell that ends before its send: its line carries none.
      const loop = block.slice(block.indexOf('  for b in codex'), block.indexOf('\n  done\n', block.indexOf('  for b in codex')));
      const firsts = (head: string) => loop.slice(loop.indexOf(head) + head.length).split('\n').map((l) => l.trim()).filter((l) => l && !l.startsWith('#'))[0];
      assert.equal(firsts('for b in codex claude pi omp dsh; do\n'), 'again_store=0; again_room=0', 'the first statement of a backend\'s turn');
      assert.equal(firsts('"65536 one" "65536 many"; do\n'), 'again_store=0; again_room=0', 'the first statement of a cell');
      assert.equal(stand({}, `cells=$D/cells; ok() { echo "line $1"; }; codex() { echo v; }\n${nm}\nagain_store=3\n${firsts('"65536 one" "65536 many"; do\n')}\nnot_measured codex "no-tap before its 1500 one line"`), 'line codex (v): not-measured no-tap before its 1500 one line');
      // The one place, counted from the file: no line of a backend's turn is printed but through say.
      assert.ok(!/\bok "/u.test(loop), 'no ok in the loop');
      assert.ok(fn('verdict_line').includes(' say "') && fn('not_measured').includes('verdict_line') && fn('await').includes('say "timed out'), 'verdict_line, not_measured and the wait print through say');
      // A store failure early and a room that reads busy to the deadline: 'not idle', never 'the room could not be read'.
      const pace = 'r=0; pace lecodex || r=$?; echo "$r $again_store $again_room $(gone $r room not-idle)$(again)"';
      assert.equal(stand({ owed: 'x\n0', 'warned-unconfirmed': '0', 'warned-undelivered': '0', room: 'busy' }, `T=1000; ${cell} >/dev/null; ${pace}`), '1 1 0 not-idle; store reads asked again 1');
      // A room failure, then ready: the cell goes on with the count; one that fails on its last poll: the room.
      assert.equal(stand({ room: 'x\nidle' }, pace), '0 0 1 not-idle; room reads asked again 1');
      assert.equal(stand({ room: 'x' }, `pace_secs=0; ${pace}`), '2 0 0 the room could not be read');
      // A failure of a final read: not measured by name; a healthy one: its fact, and no new word.
      assert.equal(stand({ owed: 'x' }, 'r=0; fact line_settled lecodex m || r=$?; echo "$r"'), '2');
      assert.equal(stand({ owed: '0', 'warned-unconfirmed': '0', 'warned-undelivered': '0' }, 'fact line_settled lecodex m; echo "$FACT$(again)"'), 'yes');
      // Ruling 285-3 (2): no other assignment from a command in the driver can end the check bare: every one outside a
      // function (where a failure is the function's answer) answers its failure on its own line, but the tag's printf.
      const driver = block.slice(0, block.indexOf("<<'JS'\n")) + block.slice(block.indexOf('\nJS\n'));
      const bare = driver.split('\n').filter((l) => /\b[a-z_]+=\$\((?!\()/u.test(l) && !/\(\) \{/u.test(l) && !/\|\|/u.test(l) && !/tag=\$\(printf '%02d' "\$n"\)/u.test(l));
      assert.deepEqual(bare, [], 'every command assignment answers its failure');
      // Ruling 285-3 (3): a tap path the helper or sed would read is refused by name.
      const tapFns = block.split('\n').filter((l) => /^\s*tapped\(\) \{/u.test(l)).join('') + '\n' + block.slice(block.indexOf('  put_tap() {\n'), block.indexOf('\n  }\n', block.indexOf('  put_tap() {\n')) + 4);
      const refused = spawnSync('bash', ['-c', `${tapFns}\nhelper=/nonexistent tap='/tmp/a|b' put_tap`], { encoding: 'utf8' });
      assert.equal(refused.status, 1);
      assert.equal(refused.stdout, "live-check: long-echo: the tap's path holds a character it does not support\n");
    }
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
      // Board #285, step A: the copy's and the witness's own not-measured words, a late prompt's verdict, the witness.
      ...['snapshot in its 1500 one line', 'witness: the prompt rows could not be read in its 1500 one line', 'the store could not be read', 'the store could not be read before its 65536 many line', 'the store could not be read after its 8192 one line', 'the store could not be read in its 1500 many line', 'the room could not be read', 'the room could not be read after its 16384 one line', 'witness: a prompt row the tap does not hold, of 3 rows and 2 tapped prompts in its 16384 one line', 'witness: 1 tapped prompts for 0 rows the CLI submitted itself, of 2 rows in its 8192 one line']
        .map((why) => `live-check: long-echo: codex (codex-cli 0.166.0): not-measured ${why}`),
      "live-check: long-echo: codex 8192 one: body 8192 characters: whole; prompts of another line 1; prompts without a word of the check 0; late cell 6 prefix 34 of 43 last word 1; the bounded cross-check agrees: texts 2, the CLI's own by count 0; settled yes; unconfirmed report no; undelivered no",
      `live-check: long-echo: ${end('backend a\ncell a whole; x; late cell 6 other unknown-cell\n').line}`,
      'live-check: long-echo: claude 1500 one: body 1500 characters: whole; prompts of another line 2; prompts without a word of the check 0; late cell 6 whole 2 times; other events with text 1; the bounded cross-check agrees: texts 1, the CLI\'s own by count 0; settled yes; unconfirmed report no; undelivered no',
      "live-check: long-echo: the tap's path holds a character it does not support",
      // Ruling 285-4 (4): a failed poll a later one replaced, said by its count on the cell's or the control's line.
      'live-check: long-echo: codex 1500 one: body 1500 characters: whole; prompts of another line 0; prompts without a word of the check 0; the bounded cross-check agrees: texts 1, the CLI\'s own by count 0; settled yes; unconfirmed report no; undelivered no; store reads asked again 1; room reads asked again 2',
      'live-check: long-echo: codex (codex-cli 0.166.0): measured, the control line reached the tap; room reads asked again 1',
      'live-check: long-echo: codex (codex-cli 0.166.0): not-measured the tap could not be read',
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
  assert.ok(/r=0; await 400 [^\n]* store done_or_said "\$w" "\$marker" \|\| r=\$\?\n\s*if \[ \$r != 0 \]; then not_measured "\$b" "\$\(gone \$r store no-outcome\) after its \$len \$shape line"; break; fi/u.test(shell), 'no outcome: not measured, by its last poll');
  assert.ok(!/\bunread\b/u.test(shell), 'no flag carries a read across reads or stages (285-4 (1))');
  assert.ok(!/done_or_said \|\| true/u.test(shell), 'that wait is not swallowed');
  assert.ok(/result=\$\(node \/work\/le\/long-echo\.mjs end "\$cells"\) \|\| rc=1/u.test(shell) && /\n  exit \$rc\n/u.test(shell), 'the end decides the exit');
  // Board #285, ruling 285-2 (1), (3): the tap's copy fails closed through the comparator's own snapshot (no copy whose
  // failure is swallowed), and every cell's verdict is read with the window's prompt rows since a point taken BEFORE
  // its send.
  assert.ok(!/cp "\$tap"/u.test(shell), 'the shell copies no tap itself');
  // Ruling 285-3 (2): no reader's OUTPUT is compared bare (a failed read printed nothing); the cell's last reads end
  // in its own not-measured line when any failed.
  assert.ok(!/\[ "\$\((pending|owed|warned|point)\b|"\$\(node [^)]*long-echo\.mjs count/u.test(shell), 'no bare comparison of a reader\'s output (the snapshot\'s is to ok: a failed one is not ok)');
  for (const f of ['fact line_settled "$w" "$marker"', 'fact reported_as "$w" unconfirmed "$marker"', 'fact reported_as "$w" undelivered "$marker"']) {
    assert.ok(shell.includes(`${f} || { not_measured "$b" "the store could not be read in its $len $shape line"; continue; }`), `the last read answers its failure: ${f}`);
  }
  assert.ok(/\[ "\$\(node \/work\/le\/long-echo\.mjs snapshot "\$tap" "\$snap"\)" = ok \] \|\| \{ not_measured "\$b" "snapshot in its \$len \$shape line"; continue; \}/u.test(shell), 'the copy fails closed');
  const send = shell.indexOf('tmm send --project live "@$w $(cat');
  assert.ok(send > 0 && shell.lastIndexOf('num point ||', send) > shell.lastIndexOf('for cell in', send), 'the point is taken in the cell, before its send');
  assert.ok(/long-echo\.mjs verdict "\$snap" "\/work\/le\/\$marker\.line" "\$marker" "\$tag" "\$outcome" "\$cfg\/state\.db" "\$w" "\$since" "\$b"\)/u.test(shell), 'the verdict reads the witness');
  const nm = shell.split('\n').find((l) => /^\s*not_measured\(\) \{/u.test(l));
  assert.ok(nm && nm.includes('>> "$cells"'), 'every not-measured is a line of the cells file');
  const pace = block.split('\n').find((l) => /^\s*pace\(\) \{/u.test(l));
  assert.ok(pace, 'one pace');
  assert.ok(/^\s*pace_secs=300$/mu.test(block), 'a CLI gets 300 s to be idle again');
  const awaitFn = block.slice(block.indexOf('  await() {\n'), block.indexOf('\n  }\n', block.indexOf('  await() {\n')) + 4);
  const busy = spawnSync('bash', ['-c', `ok() { :; }; again_store=0; again_room=0; pace_secs=1; idle() { false; }; ${awaitFn}\n${pace}\nr=0; pace w || r=$?; echo "rc $r"`], { encoding: 'utf8' });
  assert.equal(busy.stdout.trim(), 'rc 1', 'a CLI never idle: pace answers false at its deadline');
  const quiet = spawnSync('bash', ['-c', `ok() { :; }; again_store=0; again_room=0; pace_secs=1; idle() { true; }; ${awaitFn}\n${pace}\nr=0; pace w || r=$?; echo "rc $r"`], { encoding: 'utf8' });
  assert.equal(quiet.stdout.trim(), 'rc 0');
});

// Board #280 (rulings 280-1 (2), 280-3): restore-evidence's resume judge is one function over one argument list, with a
// GENERATED self-test the check runs first. The row runs that self-test as the script holds it (the product's own forms
// per backend, the two sources, the per-backend program test), checks that the block calls both self-tests before it
// measures, and each mutant must fail the self-test.
test('restore-evidence\'s resume judge passes its generated self-test, the block runs it first, and each mutant fails it (#280)', () => {
  // Board #281: the block's body is its own file, sourced by live-check.sh's restore-evidence branch and copied into
  // the image.
  const text = readFileSync(join(repoRoot, 'docker/live/restore-evidence.sh'), 'utf8');
  assert.ok(/^COPY [^\n]*docker\/live\/restore-evidence\.sh [^\n]*\/usr\/local\/lib\/teammux-live\/$/mu.test(readFileSync(join(repoRoot, 'docker/validator/Dockerfile'), 'utf8')), 'the image holds it');
  const fn = (name: string) => {
    const at = text.indexOf(`  ${name}() {`);
    assert.ok(at >= 0, name);
    return text.slice(at, text.indexOf('\n  }\n', at) + 4);
  };
  const judge = ['args_form', 'args_after', 'args_into', 'subst_id', 'form_selftest'].map(fn).join('\n');
  const run = (src: string) => spawnSync('bash', ['-c', `say() { echo "$*"; }\n${src}\nform_selftest; echo "rc $?"`], { encoding: 'utf8' });
  const sound = run(judge);
  assert.equal(sound.stdout.trim().split('\n').at(-1), 'rc 0', sound.stdout);
  const block = text;
  const first = block.indexOf('  form_selftest || { say FAIL; exit 1; }\n  shell_selftest || { say FAIL; exit 1; }');
  assert.ok(first > 0 && first < block.indexOf('  measure r '), 'both self-tests run before the first cell');
  const MUTANTS: [string, string, string][] = [
    ['a prefix taken for the id', 'elif [ "$op" = "$id" ]; then echo "resume of the recorded id"', 'elif [[ $id == "$op"* ]]; then echo "resume of the recorded id"'],
    ['no continue word', '[ "$cont" = 1 ] && { echo "continue"; return; }', ''],
    ['codex: any resume word a resume', '[ "${a[i + 1]}" = "$id" ] && { echo "resume of the recorded id"; return; }', '{ echo "resume of the recorded id"; return; }'],
    ['the substitution: a substring replaced', 'word = re.compile(r"(?<![A-Za-z0-9._-])" + re.escape(rid) + r"(?![A-Za-z0-9._-])")', 'word = re.compile(re.escape(rid))'],
    ['the substitution: zero occurrences allowed', 'if n != 1: sys.exit(1)', 'if n > 1: sys.exit(1)'],
    ['the substitution: two occurrences allowed', 'if n != 1: sys.exit(1)', 'if n == 0: sys.exit(1)'],
    ['a second resume flag not counted', 'flags=$((flags + 1)); op=""', 'flags=1; op=""'],
  ];
  for (const [label, from, to] of MUTANTS) {
    assert.ok(judge.includes(from), `${label}: the mutated text is in the judge`);
    const r = run(judge.replace(from, to));
    assert.equal(r.stdout.trim().split('\n').at(-1), 'rc 1', `${label}: the self-test fails: ${r.stdout.slice(0, 400)}`);
  }
});

// Board #280 (the leader's handoff check of 95f25329): the filter admits printable ASCII and the non-ASCII characters
// the checks' own scripts hold, so a character added anywhere in them, a comment included, widens what EVERY check's
// output may carry. The set is pinned whole: eight, as on main 5601d30b; a ninth fails here by name.
test('the non-ASCII characters every check\'s filter admits are exactly the eight its scripts held on 5601d30b (#280)', () => {
  const checks = [...checkText.matchAll(/^case "\$check" in ([a-z0-9|-]+)\)/gmu)][0][1].split('|');
  const chars = new Set<string>();
  for (const check of checks) for (const c of vocabulary(scriptsOf(check).map((f) => readFileSync(join(repoRoot, f), 'utf8'))).chars) chars.add(c);
  const points = [...chars].map((c) => `U+${c.codePointAt(0)!.toString(16).toUpperCase().padStart(4, '0')}`).sort();
  assert.deepEqual(points, ['U+00B7', 'U+2014', 'U+2022', 'U+2026', 'U+203A', 'U+2192', 'U+2502', 'U+276F']);
});

// ---- Board #281 (ruling 281-1, delivery B): the image the run uses, the tree it was built from, the pins. ----

// 281-1 (b): the tree's word, decided positively, by the runner's own command on real scratch repositories.
test('281-1 (b) the tree the build reads is clean, dirty or could not be read: never an empty read as clean', () => {
  const root = mkdtempSync(join(tmpdir(), 'tree281-'));
  try {
    const repo = join(root, 'repo');
    mkdirSync(join(repo, 'public'), { recursive: true });
    const g = (...a: string[]) => spawnSync('git', a, { cwd: repo, encoding: 'utf8' });
    assert.equal(g('init', '-q').status, 0);
    writeFileSync(join(repo, 'public', 'kept.txt'), 'x\n');
    g('add', '.'); assert.equal(g('-c', 'user.name=t', '-c', 'user.email=t@t', 'commit', '-qm', 'one').status, 0);
    assert.equal(treeWord(g(...TREE_STATUS)), 'clean', 'a clean scratch repository');
    writeFileSync(join(repo, 'public', 'example.txt'), 'untracked\n');
    assert.equal(treeWord(g(...TREE_STATUS)), 'dirty', 'an untracked file under a copied directory');
    g('config', 'status.showUntrackedFiles', 'no');
    assert.equal(treeWord(g(...TREE_STATUS)), 'dirty', 'the mode on the command wins over the config');
    assert.equal(treeWord(g('status', '--porcelain')), 'clean', 'the control: without it the config hides the file');
    const outside = join(root, 'not-a-repo'); mkdirSync(outside);
    const none = spawnSync('git', TREE_STATUS, { cwd: outside, encoding: 'utf8', env: { ...process.env, GIT_CEILING_DIRECTORIES: root } });
    assert.notEqual(none.status, 0); assert.equal(none.stdout, '', 'a git that answers non-zero with no output');
    assert.equal(treeWord(none), 'the tree\'s state could not be read');
    assert.equal(treeWord(spawnSync(join(root, 'no-git-here'), TREE_STATUS, { encoding: 'utf8' })), 'the tree\'s state could not be read', 'a git that could not be started');
    assert.equal(commitWord({ SOURCE_TIME: 't' }), 'the commit could not be read');
    assert.equal(commitWord({ SOURCE_COMMIT: 'abcdef12' }), 'commit abcdef12');
  } finally { rmSync(root, { recursive: true, force: true }); }
});

// 281-1 (3): the run's image IS the string the build's id file held, made here at run time (no 64-hex literal).
test('281-1 (3) the run uses the image id the build wrote, its form checked first', () => {
  const id = `sha256:${randomBytes(32).toString('hex')}`;
  assert.equal(imageOf(id), id);
  const { args } = liveRunArgs({ image: imageOf(id), env: { UST_API_KEY: 'x' }, check: 'smoke' });
  const at = args.indexOf(id);
  assert.ok(at > 0 && args.indexOf(id, at + 1) < 0, 'the id is the one image argument');
  assert.equal(args.at(-1), 'smoke', 'the check is the last argument');
  for (const bad of ['', `${id}\n`, ` ${id}`, id.slice(0, -1), id.toUpperCase(), id.replace('sha256', 'sha512'), `tmm-live:${id.slice(7, 15)}`]) assert.equal(imageOf(bad), null, JSON.stringify(bad.slice(0, 12)));
  const src = readFileSync(join(repoRoot, 'scripts/live-docker.mjs'), 'utf8');
  assert.doesNotMatch(src, /tmm-live:local/u, 'no shared tag runs');
  assert.match(src, /'--iidfile', join\(ids, 'id'\), '\.'\]/u, 'the build writes the id into the runner\'s own directory, and tags nothing (281-2 (5))');
  assert.doesNotMatch(src, /'-t',/u, 'no tag: an old image is dangling, and a plain prune removes it');
  const read = src.indexOf('imageOf(readFileSync'); const branch = src.indexOf('if (code === 0) {', read);
  assert.ok(read > 0 && branch > read && src.indexOf('liveRunArgs({ image, env: process.env, need:') > branch, 'the run\'s arguments are built only once the id was read');
  assert.match(src, /image = imageOf\(readFileSync\(join\(ids, 'id'\), 'utf8'\)\)[^\n]*finally \{ rmSync\(ids, \{ recursive: true, force: true \}\); \}/u, 'read once, removed on every road');
});

// 281-1 (2): pi's and omp's versions are declared ONCE in the Dockerfile, used by the install line, exported to the
// image; no script holds a version of either.
test('281-1 (2) the pins: one build argument each, the install line uses it, the image exports it', () => {
  const docker = readFileSync(join(repoRoot, 'docker/validator/Dockerfile'), 'utf8');
  const live = docker.slice(docker.indexOf('FROM node:22-trixie-slim AS live'));
  for (const [arg, pkg, env] of [['PI_VERSION', '@earendil-works/pi-coding-agent', 'TMM_LIVE_PI_VERSION'], ['OMP_VERSION', '@oh-my-pi/pi-coding-agent', 'TMM_LIVE_OMP_VERSION']]) {
    assert.equal((live.match(new RegExp(`^ARG ${arg}=[0-9][0-9A-Za-z.-]*$`, 'gmu')) ?? []).length, 1, `${arg} declared once`);
    assert.ok(live.includes(` ${pkg}@\${${arg}} `), `the install line uses ${arg}`);
    assert.equal((live.match(new RegExp(`${pkg}@`, 'gu')) ?? []).length, 1, `${pkg} installed once`);
    assert.match(live, new RegExp(`^ENV [^#]*\\b${env}=\\$${arg}\\b`, 'msu'), `${env} exported`);
  }
  for (const f of scriptsOf('smoke')) assert.doesNotMatch(readFileSync(join(repoRoot, f), 'utf8'), /pi-coding-agent@|npm install/u, `${f} installs no CLI`);
});

// THE VERSION READ (281-1 (4); rulings 281-2 (1), (8), 281-3, 281-4 with notes 97, 98) on REAL private processes and
// inert packages, through pane_answer's own program ('--pids' gives it the processes a pane's foreground group would):
// who is the CLI (the image's interpreter by its resolved path; the script position's three classes; pi's title and
// its own '_'), whose package (the nearest named manifest, parsed, a regular file only), and the one closed answer.
test('281-4 the version is read only from the CLI\'s own process and package, as one closed answer', async () => {
  const text = readFileSync(join(repoRoot, 'docker/live/live-check.sh'), 'utf8');
  const fn = (name: string) => { const at = text.indexOf(`\n${name}() {`); assert.ok(at >= 0, name); return text.slice(at + 1, text.indexOf('\n}\n', at) + 2); };
  const defs = ['pane_answer', 'pane_note'].map(fn).join('\n');
  const root = mkdtempSync(join(tmpdir(), 'ver281-'));
  const kids: ReturnType<typeof spawnChild>[] = [];
  const PATH = `${dirname(process.execPath)}:${process.env.PATH ?? ''}`;
  try {
    const PI = '@earendil-works/pi-coding-agent';
    // A package directory (under node_modules) holding dist/cli.js, with a manifest of the given text.
    // The stand-ins' script says it runs (281-5: a fact, not a clock): with RAN set it writes that file once loaded.
    const STAND = 'if (process.env.RAN) require("fs").writeFileSync(process.env.RAN, "");\nsetInterval(() => {}, 1000);\n';
    const pkgAt = (dir: string, manifest: string, script = STAND) => {
      mkdirSync(join(dir, 'dist'), { recursive: true }); writeFileSync(join(dir, 'package.json'), manifest); writeFileSync(join(dir, 'dist', 'cli.js'), script); return join(dir, 'dist', 'cli.js');
    };
    const piPkg = (where: string, version: string) => pkgAt(join(root, where, 'node_modules', '@earendil-works', 'pi-coding-agent'), JSON.stringify({ name: PI, version }));
    const cli = piPkg('a', '9.8.7');
    const start = (cmd: string, args: string[], opts: { env?: Record<string, string>; cwd?: string; stdin?: boolean } = {}) => {
      const k = spawnChild(cmd, args, { cwd: opts.cwd, stdio: [opts.stdin ? 'pipe' : 'ignore', 'ignore', 'ignore'], env: { PATH, ...(opts.env ?? {}) } }); kids.push(k); return k.pid as number;
    };
    const node = (args: string[], opts = {}) => start(process.execPath, args, opts);
    const answer = (pids: number[], pin = '9.8.7', backend = 'pi') => spawnSync('bash', ['-c', `set -euo pipefail\ncheck=vt\n${defs}\npane_answer ${backend} ${pin} --pids ${pids.join(' ')}`], { encoding: 'utf8', timeout: 20_000, env: { PATH } });
    const word = (pids: number[], pin?: string) => { const r = answer(pids, pin); assert.equal(r.status, 0, r.stderr); return r.stdout; };
    // The titled stand-ins are read only once the kernel shows their title (a fact, polled with a deadline).
    const titledJs = join(root, 'titled.js'); writeFileSync(titledJs, 'process.title = "pi"; setInterval(() => {}, 1000);\n');
    const shown = (pid: number) => { try { const v = readFileSync(`/proc/${pid}/cmdline`, 'latin1').split('\0'); return v[0] === 'pi' && v.slice(1).every((x) => x === ''); } catch { return false; } };
    const titled = async (env: Record<string, string>) => {
      const pid = node([titledJs], { env });
      for (const end = Date.now() + 10_000; !shown(pid) && Date.now() < end;) await new Promise((r) => setTimeout(r, 50));
      assert.ok(shown(pid), 'each titled stand-in shows exactly the title before it is read');
      return pid;
    };
    const other = join(root, 'other.js'); writeFileSync(other, 'setInterval(() => {}, 1000);\n');
    const sleeper = join(root, 'sleeper.sh'); writeFileSync(sleeper, 'sleep 30\n');
    // An ELF of another content under the name node (a copy of bash), running a pi package's script, which bash runs.
    mkdirSync(join(root, 'fake')); copyFileSync(spawnSync('bash', ['-c', 'command -v bash'], { encoding: 'utf8' }).stdout.trim(), join(root, 'fake', 'node')); chmodSync(join(root, 'fake', 'node'), 0o755);
    const bashScript = pkgAt(join(root, 'b', 'node_modules', '@earendil-works', 'pi-coding-agent'), JSON.stringify({ name: PI, version: '9.8.7' }), 'sleep 30\n');
    const elsewhere = join(root, 'elsewhere'); mkdirSync(join(elsewhere, 'dist'), { recursive: true }); writeFileSync(join(elsewhere, 'dist', 'cli.js'), 'setInterval(() => {}, 1000);\n');
    const pkgDir = dirname(dirname(cli));
    const CELLS: [string, () => number | Promise<number>, string][] = [
      ['the real CLI shape: the image\'s node running the package\'s absolute script', () => node([cli]), 'pin ["9.8.7"]'],
      ['bash with the package\'s path as a later argument', () => start('bash', ['-c', 'sleep 30', 'x', cli]), 'none []'],
      ['bash running another script, the package\'s path as its third argument (validator-2)', () => start('bash', [sleeper, cli]), 'none []'],
      ['node running a script in no package, the package\'s path after it', () => node([other, cli]), 'none []'],
      ['another program under the name node, pi\'s script as its second word (281-4 (7))', () => start(join(root, 'fake', 'node'), [bashScript]), 'none []'],
      ['node titled as pi, its own underscore the package\'s absolute script', () => titled({ _: cli }), 'pin ["9.8.7"]'],
      ['node titled as pi, its own underscore the interpreter, as a shell would set it', () => titled({ _: process.execPath }), 'none []'],
      ['node titled as pi, its own underscore RELATIVE (281-4 (5))', () => titled({ _: 'dist/cli.js' }), 'relative []'],
      ['node with an option in the script position, its underscore in the package (281-4 (6))', () => node(['-e', 'setInterval(() => {}, 1000)'], { env: { _: cli } }), 'none []'],
      ['node with no argument at all, its underscore in the package', () => node([], { env: { _: cli }, stdin: true }), 'none []'],
      ['a bare relative script, run in another directory (validator-2, note 91)', () => node(['dist/cli.js'], { cwd: elsewhere }), 'relative []'],
      ['a ./ relative script run inside pi\'s package', () => node(['./dist/cli.js'], { cwd: pkgDir }), 'relative []'],
      ['a bare relative entry run inside pi\'s package', () => node(['dist/cli.js'], { cwd: pkgDir }), 'relative []'],
    ];
    for (const [label, make, want] of CELLS) { const pid = await make(); assert.equal(word([pid]), `${want}\n`, label); }
    // Whose package: each a real node process running a script under the arranged manifests.
    // node itself reads the manifests of the script it starts, so each process starts under a GOOD manifest and the
    // arrangement under test is made once it runs (its /proc entry is there): what the read meets is the arrangement.
    let ranN = 0;
    const loaded = async (script: string) => {
      const ran = join(root, `ran-${ranN++}`); const pid = node([script], { env: { RAN: ran } });
      for (const end = Date.now() + 10_000; !existsSync(ran) && Date.now() < end;) await new Promise((r) => setTimeout(r, 50));
      assert.ok(existsSync(ran), 'the stand-in says it runs (its manifests read)');
      return pid;
    };
    const at = async (dir: string, manifest: string, between?: (distDir: string) => void) => {
      const s = pkgAt(dir, JSON.stringify({ name: PI, version: '9.8.7' })); const pid = await loaded(s);
      writeFileSync(join(dir, 'package.json'), manifest); if (between) between(dirname(s));
      return word([pid]);
    };
    const g = (tag: string) => join(root, `g-${tag}`, 'node_modules', '@earendil-works', 'pi-coding-agent');
    const good = JSON.stringify({ name: PI, version: '9.8.7' });
    assert.equal(await at(join(pkgDir, 'node_modules', 'helper'), '{"name": "helper", "version": "1.0.0"}'), 'none []\n', 'a package nested inside pi\'s is its own');
    assert.equal(await at(join(pkgDir, 'node_modules', '@x', 'y'), '{"name": "@x/y", "version": "1.0.0"}'), 'none []\n', 'a scoped nested package is its own');
    assert.equal(await at(join(root, 'c', 'node_modules', 'other'), JSON.stringify({ name: 'other', version: '1.0.0', helper: { name: PI } })), 'none []\n', 'pi\'s name only in a nested field');
    assert.equal(await at(g('misnamed'), JSON.stringify({ name: 'other', helper: { name: PI }, version: '9.8.7' })), 'none []\n', 'pi\'s directory whose manifest names another');
    for (const [tag, json] of [['unparsable', '{"name": '], ['noversion', JSON.stringify({ name: PI })], ['numversion', JSON.stringify({ name: PI, version: 1 })], ['list', '[]'], ['null', 'null'], ['namenull', '{"name": null}'], ['name7', '{"name": 7}']]) {
      assert.equal(await at(g(tag), json), 'unreadable []\n', tag);
    }
    const put = (json: string) => (d: string) => writeFileSync(join(d, 'package.json'), json);
    assert.equal(await at(g('marker'), good, put('{"type": "module"}')), 'pin ["9.8.7"]\n', 'a nameless marker between is walked past');
    assert.equal(await at(g('inner'), good, put('{"name": "inner", "version": "1.0.0"}')), 'none []\n', 'a named other package between stops the walk');
    assert.equal(await at(g('badmarker'), good, put('{"type": ')), 'unreadable []\n', 'an unparsable file between');
    assert.equal(await at(g('dangling'), good, (d) => symlinkSync(join(root, 'no-such-file'), join(d, 'package.json'))), 'unreadable []\n', 'a link to nothing between');
    assert.equal(await at(g('selflink'), good, (d) => symlinkSync(join(d, 'package.json'), join(d, 'package.json'))), 'unreadable []\n', 'a link to itself between (ELOOP)');
    assert.equal(await at(g('dir'), good, (d) => mkdirSync(join(d, 'package.json'))), 'unreadable []\n', 'a directory named package.json');
    // A FIFO, and a link to one, are never opened: the read RETURNS (the spawn's 20 s deadline fails the row by name).
    assert.equal(await at(g('fifo'), good, (d) => assert.equal(spawnSync('mkfifo', [join(d, 'package.json')]).status, 0)), 'unreadable []\n', 'a FIFO named package.json');
    assert.equal(await at(g('fifolink'), good, (d) => { assert.equal(spawnSync('mkfifo', [join(root, 'a-fifo')]).status, 0); symlinkSync(join(root, 'a-fifo'), join(d, 'package.json')); }), 'unreadable []\n', 'a link to a FIFO');
    // A script removed after its start (281-4 (8)).
    const gone = piPkg('gone', '9.8.7'); const goneCopy = join(dirname(gone), 'run.js'); copyFileSync(gone, goneCopy);
    const goneP = await loaded(goneCopy); rmSync(goneCopy);
    assert.equal(word([goneP]), 'unreadable []\n', 'a script that cannot be resolved');
    // An absolute path holding a line break is a value, read whole (one program; nothing is framed by lines).
    const lf = piPkg('l\nf', '9.8.7');
    assert.equal(word([node([lf]), node([cli])]), 'pin ["9.8.7"]\n', 'a line break in a path changes no answer');
    // Agreement and the protocol's words as versions (281-4 (4)): compared whole, never taken for a word.
    const v6 = piPkg('v6', '9.8.6');
    assert.equal(word([node([cli]), node([cli])]), 'pin ["9.8.7"]\n', 'two processes of the pin');
    assert.equal(word([node([cli]), node([v6])]), 'several ["9.8.7","9.8.6"]\n', 'two versions');
    for (const v of ['none', 'unreadable', 'several', 'pin', 'other']) assert.equal(word([node([cli]), node([piPkg(`w-${v}`, v)])]), `several ["9.8.7","${v}"]\n`, `a version spelt '${v}' beside the pin`);
    assert.equal(word([node([piPkg('w-alone', 'pin')])], 'pin'), 'pin ["pin"]\n', 'compared whole with the pin, whatever it spells');
    const brokenS = pkgAt(g('broken'), JSON.stringify({ name: PI, version: '9.8.7' })); const brokenP = await loaded(brokenS);
    writeFileSync(join(g('broken'), 'package.json'), '{"name": ');
    assert.equal(word([node([cli]), brokenP]), 'unreadable ["9.8.7"]\n', 'an unreadable peer is never outvoted');
    assert.equal(word([node(['dist/cli.js'], { cwd: elsewhere }), node([cli])]), 'relative ["9.8.7"]\n', 'nor a relative one');
    assert.equal(word([]), 'none []\n', 'no process');
    assert.equal(answer([node([cli])], '9.8.7', 'omp').stdout, 'none []\n', 'a node process is not omp (bun is its interpreter)');
    // pane_note (ruling 281-5, the cap applied): ONE printed line of what the read answered and the pin, and success
    // whatever the answer, a failed read included: no check's exit depends on it.
    const pin = { TMM_LIVE_PI_VERSION: '9.8.7' };
    const note = (ans: string, env: Record<string, string>) => spawnSync('bash', ['-c', `set -euo pipefail\ncheck=vt\n${defs}\npane_answer() { echo '${ans}'; }\npane_note ag pi "after x" 4242\necho "rc $?"`], { encoding: 'utf8', env: { PATH, ...env } });
    for (const [ans, shown] of [['pin ["9.8.7"]', 'pin ["9.8.7"]'], ['other ["9.8.6"]', 'other ["9.8.6"]'], ['several ["9.8.7","9.8.6"]', 'several ["9.8.7", "9.8.6"]'], ['unreadable []', 'unreadable []'], ['relative []', 'relative []'], ['none []', 'none []']]) {
      const r = note(ans, pin);
      assert.equal(r.status, 0, ans);
      assert.deepEqual(r.stdout.trim().split('\n'), [`live-check: vt: pi after x: pane read, not a verdict: ${shown}; the pin 9.8.7`, 'rc 0'], ans);
    }
    // 281-5, note 139: the blank goes only BETWEEN the list's items, never inside a version (a quote in a JSON string is
    // escaped, so '","' is only ever a separator).
    assert.equal(note('several ["a\\",\\"b","c"]', pin).stdout.split('\n')[0], 'live-check: vt: pi after x: pane read, not a verdict: several ["a\\",\\"b", "c"]; the pin 9.8.7');
    const nopin = note('pin ["9.8.7"]', {});
    assert.equal(nopin.status, 1, 'an image that names no pin ENDS the check (281-5 (f)), whoever calls it');
    assert.deepEqual(nopin.stdout.trim().split('\n'), ['live-check: vt: FAIL (ag: the image names no pi version)']);
    const failing = spawnSync('bash', ['-c', `set -euo pipefail\ncheck=vt\n${defs}\npane_answer() { return 3; }\npane_note ag pi "after x" 4242\necho "rc $?"`], { encoding: 'utf8', env: { PATH, ...pin } });
    assert.deepEqual(failing.stdout.trim().split('\n'), ['live-check: vt: pi after x: pane read, not a verdict: unreadable []; the pin 9.8.7', 'rc 0'], 'a read that itself fails changes no exit');
    assert.doesNotMatch(text.slice(text.indexOf('\npane_note() {'), text.indexOf('\n}\n', text.indexOf('\npane_note() {'))), /\b(proves|verified|runs)\b/u, 'the line says what the read found, never what the pane ran');
    assert.equal(spawnSync('bash', ['-c', `set -euo pipefail\ncheck=vt\n${defs}\npane_note ag codex "after x" 1\necho "rc $?"`], { encoding: 'utf8', env: { PATH } }).stdout, 'rc 0\n', 'codex: nothing read, nothing printed');
    // A BARE call under set -euo pipefail, the real read, a failing tmux: its line, then the check goes on.
    const bare = spawnSync('bash', ['-c', `set -euo pipefail\ncheck=vt\n${defs}\ntmux() { return 1; }\npane_note ag pi "after x"\necho after`], { encoding: 'utf8', env: { PATH, ...pin } });
    assert.equal(bare.status, 0);
    assert.deepEqual(bare.stdout.trim().split('\n'), ['live-check: vt: pi after x: pane read, not a verdict: none []; the pin 9.8.7', 'after']);
  } finally {
    for (const k of kids) k.kill('SIGKILL');
    rmSync(root, { recursive: true, force: true });
  }
  // Every pi and omp check but one reads it, after a named fact; the #220 checks pass their own socket's pid. TWELVE OF
  // THIRTEEN (ruling 281-2 (4)): long-echo runs pi and omp cells and reads no pane's version yet (whoever lands second of
  // #285's step A and this ticket's delivery C adds its line, and turns this row round).
  const READS = [['pi', 2], ['pi-tools', 1], ['asks', 1], ['pi-paste', 1], ['pi-start', 2], ['page', 1], ['write-guard', 1], ['omp-tools', 2], ['omp-resume', 2], ['restore-pi', 2], ['ctx-echo', 1]] as const;
  for (const [check, n] of READS) {
    const at = text.indexOf(`if [ "$check" = ${check} ]; then`);
    const block = text.slice(at, text.indexOf('\nfi\n', at));
    assert.equal((block.match(/\bpane_note /gu) ?? []).length, n, check);
    assert.doesNotMatch(block, /pane_note [^\n]*\|\|/u, `${check}: the read's line decides nothing`);
  }
  const ev = readFileSync(join(repoRoot, 'docker/live/restore-evidence.sh'), 'utf8');
  assert.match(ev, /pane_read\(\) \{ pane_note "\$1" "\$2" "\$3" "\$\(T display-message -p -t "\$\(pane "\$1"\)" '#\{pane_pid\}' 2>\/dev\/null\)"; \}/u, 'the #220 wrapper reads in its own socket');
  assert.doesNotMatch(ev, /pane_proves/u, 'the wrapper no longer says proves');
  assert.equal(READS.length + 1, 12, 'eleven blocks in live-check.sh and restore-evidence: twelve');
  assert.doesNotMatch(readFileSync(join(repoRoot, 'docker/live/long-echo.sh'), 'utf8'), /\bpane_note\b/u, 'long-echo: the one without the read, said in the docs');
  for (const f of ['docker/live/live-check.sh', 'docker/live/restore-evidence.sh']) assert.doesNotMatch(readFileSync(join(repoRoot, f), 'utf8'), /cell2|want_pi|want_omp/u, `${f}: cell 2 is gone`);
});

// 281-5 (e), note 125: the pane read's printed line, BUILT FROM THE CALL SITES, passes the runner's filter WHOLE for
// its check: every call of pane_note in live-check.sh (and of restore-evidence's wrapper), counted from the files, with
// that call's own backend and phrase as written there (a call whose arguments are not literal words fails by name),
// for each of the six answers, the versions as printed and both pins. The line names the backend, never an agent.
test('281-5 (e) every pane read line, from its own call site, is admitted whole by the filter for its check', () => {
  const live = readFileSync(join(repoRoot, 'docker/live/live-check.sh'), 'utf8');
  const ev = readFileSync(join(repoRoot, 'docker/live/restore-evidence.sh'), 'utf8');
  const sites: { check: string; backend: string; phrase: string }[] = [];
  const starts = [...live.matchAll(/^if \[ "\$check" = ([a-z0-9-]+) \]; then$/gmu)].map((m) => ({ at: m.index ?? 0, check: m[1] }));
  const checkAt = (i: number) => [...starts].reverse().find((x) => x.at < i)?.check ?? '';
  const def = live.indexOf('\npane_note() {');
  let calls = 0;
  for (const m of live.matchAll(/\bpane_note ([^\n;]*)/gu)) {
    if ((m.index ?? 0) === def + 1) continue;
    const at = m.index ?? 0;
    // Note 127: the PHRASE must be a literal at the call; the backend is the literal where one is written, and where it
    // is a variable the line is built for both pi and omp (the function prints only for those two).
    const args = /^"?\$?[A-Za-z0-9_]+"? (pi|omp|"\$[A-Za-z_]+") "([^"$`\\]+)"( "\$\(T display-message [^\n]*)?\s*$/u.exec(m[1]);
    assert.ok(args, `a call whose phrase is not a literal (or whose backend is neither a literal nor a variable): ${m[0]}`);
    calls++;
    for (const backend of args[1].startsWith('"') ? ['pi', 'omp'] : [args[1]]) sites.push({ check: checkAt(at), backend, phrase: args[2] });
  }
  assert.equal(calls, 16, 'every call of pane_note in live-check.sh counted');
  assert.equal((ev.match(/\bpane_note /gu) ?? []).length, 1, 'one call in the wrapper');
  const wrapped = [...ev.matchAll(/\bpane_read "\$n" "\$B" "([^"$`\\]+)"/gu)].map((m) => m[1]);
  assert.equal((ev.match(/\bpane_read /gu) ?? []).length, 2, 'the wrapper\'s two callers, and no other');
  assert.deepEqual(wrapped, ['at its first launch', 'after the restart']);
  for (const phrase of wrapped) for (const backend of ['pi', 'omp']) sites.push({ check: 'restore-evidence', backend, phrase });
  assert.deepEqual([...new Set(sites.map((x) => x.check))].sort(), ['asks', 'ctx-echo', 'omp-resume', 'omp-tools', 'page', 'pi', 'pi-paste', 'pi-start', 'pi-tools', 'restore-evidence', 'restore-pi', 'write-guard']);
  // The tail as pane_note PRINTS it (its own blank between versions), for each answer as pane_answer gives it, made
  // once by the real function; every site's line is then that site's backend and phrase with that tail.
  const defs = ['pane_note'].map((name) => { const at = live.indexOf(`\n${name}() {`); return live.slice(at + 1, live.indexOf('\n}\n', at) + 2); }).join('\n');
  const VERSIONS = ['[]', '["1.7.0"]', '["1.5.0"]', '["18.22.2"]', '["18.15.0"]', '["1.7.0","1.5.0"]', '["18.22.2","18.15.0"]', '["1.7.0","1.5.0","1.6.0"]'];
  const tails: string[] = [];
  for (const word of ['pin', 'other', 'several', 'none', 'unreadable', 'relative']) for (const versions of VERSIONS) for (const pin of ['1.7.0', '18.22.2']) {
    const r = spawnSync('bash', ['-c', `set -euo pipefail\ncheck=vt\n${defs}\npane_answer() { printf '%s\\n' "$ANS"; }\npane_note ag pi "after x" 1`], { encoding: 'utf8', env: { PATH: process.env.PATH ?? '', TMM_LIVE_PI_VERSION: pin, ANS: `${word} ${versions}` } });
    const line = r.stdout.trim();
    const head = 'live-check: vt: pi after x: ';
    assert.ok(line.startsWith(head), line);
    tails.push(line.slice(head.length));
  }
  assert.ok(tails.includes('pane read, not a verdict: several ["18.22.2", "18.15.0"]; the pin 18.22.2'), 'two omp versions are two tokens');
  for (const { check, backend, phrase } of sites) {
    const vocab = vocabulary(scriptsOf(check).map((f) => readFileSync(join(repoRoot, f), 'utf8')));
    for (const tail of tails) {
      const line = `live-check: ${check}: ${backend} ${phrase}: ${tail}\n`;
      assert.equal(run([line], prefixOf(check), vocab).text, line, `${check}: ${line.trim()}`);
    }
  }
  // NAMED LIMIT of the filter, held as cut: a SINGLE version of more than eight digits is one token over the bound.
  const vocab = vocabulary(scriptsOf('pi').map((f) => readFileSync(join(repoRoot, f), 'utf8')));
  assert.equal(run(['live-check: pi: pi after its first answer: pane read, not a verdict: other ["123456.789"]; the pin 1.7.0\n'], prefixOf('pi'), vocab).text, 'live-check: pi: pi after its first answer: pane read, not a verdict: other … the pin 1.7.0\n', 'the token with the list\'s semicolon is cut whole');
});

// 281-1 (5): pi-start's two readers decode UTF-8 across chunks; an answer that cannot be parsed fails by name, once.
test('281-1 (5) pi-start reads UTF-8 across chunks and fails by name on a log it cannot parse', () => {
  const text = readFileSync(join(repoRoot, 'docker/live/live-check.sh'), 'utf8');
  const at = text.indexOf('if [ "$check" = pi-start ]; then');
  const block = text.slice(at, text.indexOf('\nfi\n', at));
  const line = (name: string) => block.split('\n').find((l) => l.startsWith(`  ${name}() {`)) ?? '';
  assert.match(line('users'), /process\.stdin\.setEncoding\("utf8"\)/u);
  const start = block.indexOf('  answered() {');
  const answered = block.slice(start, block.indexOf('\n  }\n', start) + 4);
  assert.match(answered, /process\.stdin\.setEncoding\("utf8"\)/u);
  const run = (log: string) => spawnSync('bash', ['-c', `rc=0\nbad() { echo "FAIL ($1)"; rc=1; }\ntmm() { printf '%s' "$LOG"; }\n${answered}\nanswered ps1 start1; echo "a $?"; answered ps1 start1; echo "b $? rc $rc"`], { encoding: 'utf8', env: { PATH: process.env.PATH ?? '', LOG: log } });
  // A U+FF20 cut across the pipe's chunks is the #278 case; here the reader is fed whole, and the decoding is pinned above.
  assert.equal(run(JSON.stringify([{ from: 'ps1', body: '\uff20human start1' }])).stdout, 'a 0\nb 0 rc 0\n');
  assert.equal(run(JSON.stringify([{ from: 'ps1', body: 'other' }])).stdout, 'a 1\nb 1 rc 0\n', 'not yet is not a failure');
  assert.equal(run('{"messages": [').stdout, 'FAIL (the room\'s log could not be parsed as JSON while waiting for ps1)\na 1\nb 1 rc 1\n', 'said once, and the check fails');
  // Ruling 281-2 (2): valid JSON of another shape is the same once-only named FAIL; an empty list is 'not yet'.
  const SHAPE = 'FAIL (the room\'s log is not a list of messages with a string from and body, while waiting for ps1)\na 1\nb 1 rc 1\n';
  for (const log of ['null', '7', '"x"', '{}', '{"messages":{}}', '{"messages":null}', '[1]', '[null]', '[[]]', '[{}]', '[{"from":"ps1"}]', '[{"from":"ps1","body":7}]', '[{"from":1,"body":"start1"}]', '{"messages":[{"from":"ps1","body":null}]}']) {
    assert.equal(run(log).stdout, SHAPE, log);
  }
  for (const log of ['[]', '{"messages":[]}', '{"messages":[{"from":"x","body":"y"}],"has_more":false}']) assert.equal(run(log).stdout, 'a 1\nb 1 rc 0\n', `${log}: not yet`);
  assert.equal(run(JSON.stringify({ messages: [{ from: 'ps1', body: 'start1', seq: 1 }] })).stdout, 'a 0\nb 0 rc 0\n', 'the product\'s own shape');
  // users() (ruling 281-2 (2), the same question): a session line that is valid JSON but not an object is said, never a
  // crash that reads as no user message; content of another shape is said too.
  const users = line('users');
  const sess = join(tmpdir(), `users281-${randomBytes(4).toString('hex')}`);
  try {
    mkdirSync(join(sess, 'live/.tmm/agents/ps1/sessions/s'), { recursive: true });
    const read = (lines: string[]) => {
      writeFileSync(join(sess, 'live/.tmm/agents/ps1/sessions/s/a.jsonl'), `${lines.join('\n')}\n`);
      const src = users.replace('/work/live/', `${sess}/live/`);
      return spawnSync('bash', ['-c', `${src}\nusers ps1`], { encoding: 'utf8', env: { PATH: process.env.PATH ?? '' } }).stdout;
    };
    const msg = (c: unknown) => JSON.stringify({ type: 'message', message: { role: 'user', content: c } });
    assert.equal(read([msg('hi'), msg([{ type: 'text', text: 'a' }, { type: 'image' }, { type: 'text', text: 'b' }])]), '"hi"\n"ab"\n');
    assert.equal(read(['null', '7', msg('ok')]), '"(a session line that is not a JSON object)"\n"(a session line that is not a JSON object)"\n"ok"\n');
    assert.equal(read([msg(7)]), '"(a user message whose content is neither text nor a list)"\n');
    assert.equal(read([JSON.stringify({ type: 'message', message: null }), msg('ok')]), '"ok"\n', 'a message that is not an object is no user message');
    assert.equal(read(['{"type":"mess', msg('ok')]), '"ok"\n', 'a line cut by a write in progress is skipped, as before');
  } finally { rmSync(sess, { recursive: true, force: true }); }
});

// 281-1 (6): codex-limit's two codex turns each end with a FAIL line of their own (step, exit, seconds), with stand-in
// codex and inert homes; the clock only excludes.
test('281-1 (6) codex-limit: a turn that does not end with 0 is its own FAIL, never a bare end; the clock only excludes', () => {
  const text = readFileSync(join(repoRoot, 'docker/live/live-check.sh'), 'utf8');
  const fn = (name: string) => { const at = text.indexOf(`  ${name}() {`); assert.ok(at >= 0, name); return text.slice(at, text.indexOf('\n  }\n', at) + 4); };
  const defs = `${fn('step_failed')}\n${fn('honoured')}`;
  const root = mkdtempSync(join(tmpdir(), 'lim281-'));
  try {
    const home = join(root, 'home'); mkdirSync(join(home, '.codex'), { recursive: true }); writeFileSync(join(home, '.codex', 'config.toml'), 'x = 1\n');
    const bin = join(root, 'bin'); mkdirSync(bin);
    // The stand-in: exits with FIRST for a first turn, SECOND for a resume; prints one line; no network, no key.
    writeFileSync(join(bin, 'codex'), '#!/bin/bash\ncase " $* " in *" resume "*) echo again; exit "${SECOND:-0}" ;; *) echo ready; exit "${FIRST:-0}" ;; esac\n', { mode: 0o755 });
    const run = (env: Record<string, string>) => spawnSync('bash', ['-c', `set -euo pipefail\n${defs}\nhonoured`], { encoding: 'utf8', env: { PATH: `${bin}:${process.env.PATH ?? ''}`, HOME: home, TMPDIR: root, ...env } });
    const first = run({ FIRST: '124' });
    assert.equal(first.status, 1);
    // The seconds are bash's SECONDS, whole and read at two moments: a step can straddle a second (measured: 1 s once), so
    // the figure is matched as a number under the limit, never as a literal 0.
    const lines = first.stdout.trim().split('\n');
    assert.equal(lines.length, 2);
    for (const [i, lim] of [[0, '2000'], [1, 'none']] as const) assert.match(lines[i], new RegExp(`^live-check: codex-limit: FAIL \\(profile limit ${lim}, the first turn: exit 124 after [0-9] s; under the 240 s limit: not the limit\\)$`, 'u'));
    const second = run({ SECOND: '7' });
    assert.equal(second.status, 1);
    assert.match(second.stdout, /^live-check: codex-limit: FAIL \(profile limit 2000, the second turn: exit 7 after [0-9] s; under the 240 s limit: not the limit\)$/mu, 'the quoted assignment\'s status is its substitution\'s');
    assert.doesNotMatch(second.stdout, /compactions/u, 'no verdict on a turn that failed');
    const ok = run({});
    assert.match(ok.stdout, /^live-check: codex-limit: profile limit 2000: compactions 0; codex said: ready  \/ again $/mu);
    assert.match(ok.stdout, /FAIL \(the profile's limit was not taken\)/u, 'the stand-in compacts nothing: the existing verdict stands');
    const at = (secs: number) => spawnSync('bash', ['-c', `${fn('step_failed')}\nstep_failed 2000 "the first turn" 124 ${secs}`], { encoding: 'utf8' }).stdout.trim();
    assert.equal(at(239), 'live-check: codex-limit: FAIL (profile limit 2000, the first turn: exit 124 after 239 s; under the 240 s limit: not the limit)');
    assert.equal(at(240), 'live-check: codex-limit: FAIL (profile limit 2000, the first turn: exit 124 after 240 s; at or past the 240 s limit: the limit can have ended it)');
  } finally { rmSync(root, { recursive: true, force: true }); }
});
