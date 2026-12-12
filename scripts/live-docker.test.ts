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
import { catalogueName, hostChanges, hostSnapshot, liveRunArgs, mountArg, stagedCatalogues, stagedCredentials, stagedKiro, unmountable } from './live-docker.mjs';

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
