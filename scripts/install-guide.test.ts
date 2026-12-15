import './test-preload.mjs'; // first: the host refusal before any body (board #282)
// Board #216 (acceptance 3): INSTALL.md is the one install guide, and an agent follows it word for word, so the
// guide cannot drift from the product silently. Every `tmm` command it names is a command `tmm --help` lists, every
// flag it passes is one tmm knows, the team file it points at exists, and the token is never read by the agent.
import test from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readlinkSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { assetFor } from './release.mjs';

const guide = readFileSync('INSTALL.md', 'utf8');
const tmm = readFileSync('src-tauri/src/bin/tmm.rs', 'utf8');
const usage = /const USAGE: &str = r#"([\s\S]*?)"#;/u.exec(tmm)?.[1] ?? '';

/** Every `tmm …` invocation in the guide: in code blocks (a line, or after `;`/`&&`) and in inline code. */
function invocations(text: string): string[] {
  const out: string[] = [];
  for (const block of text.matchAll(/```bash\n([\s\S]*?)```/gu)) {
    for (const line of block[1]!.split('\n')) {
      for (const m of line.replace(/#.*$/u, '').matchAll(/(?:^|[;&|(]\s*)(tmm(?: [^;&|#)]*)?)/gu)) out.push(m[1]!.trim());
    }
  }
  for (const m of text.matchAll(/`(tmm [^`]*)`/gu)) out.push(m[1]!);
  return out;
}
/** The verb path of an invocation: the words before its first flag, quote, path or placeholder. */
const verb = (inv: string) => inv.split(/\s+/u).slice(1).filter((_, i, a) => a.slice(0, i + 1).every((w) => /^[a-z][a-z-]*$/u.test(w))).join(' ');

test('the guide names only tmm commands that tmm --help lists (#216)', () => {
  assert.ok(usage.length > 1000, 'the usage text is found');
  const verbs = [...new Set(invocations(guide).map(verb))];
  assert.ok(verbs.includes('teams save') && verbs.includes('spawn') && verbs.includes('gateway status'), verbs.join(', '));
  // An ENTRY of the usage: `tmm <verb>` followed by its arguments (`<`, `[`, `-`, `|`), its description (two spaces)
  // or the line's end, so `tmm project` (a group) is not taken for `tmm project start`.
  // A last word may be one of an entry's alternatives (`tmm prompt show|path`).
  const listed = (v: string) => {
    if (!v) return false;
    const words = v.split(' '), last = words.pop()!, head = words.length ? `${words.join(' ')} ` : '';
    return new RegExp(`^\\s*tmm ${head}(?:[a-z-]+\\|)*${last}(?:\\|[a-z-]+)*(?=\\s+[<\\[|-]|\\s{2,}|\\s*$)`, 'mu').test(usage);
  };
  for (const v of verbs) {
    // Trailing words can be the command's own arguments (`tmm project up first`): the longest prefix tmm lists counts.
    const words = v.split(' ');
    const found = words.map((_, i) => words.slice(0, words.length - i).join(' ')).find(listed);
    assert.ok(found, `tmm ${v} is not in tmm --help`);
  }
});

test('every flag the guide passes to tmm is one tmm knows (#216)', () => {
  for (const inv of invocations(guide)) {
    for (const f of inv.matchAll(/(?:^|\s)--([a-z][a-z-]*)/gu)) {
      assert.match(tmm, new RegExp(`"${f[1]}"|--${f[1]}\\b`, 'u'), `${inv}: --${f[1]}`);
    }
  }
});

test('the team file the guide saves exists, and tmm reads it itself, with no Node (#216, ruling 216-1 (iv); #232, ruling 232-3 (1))', () => {
  assert.match(guide, /assets\/teams\/dev\.json/u);
  assert.ok(existsSync('assets/teams/dev.json'));
  assert.match(guide, /^teammux_ours && tmm teams save --name dev --file ~\/\.teammux-tools\/dev-team\.json &&$/mu);
  assert.match(guide, /^teammux_team_file\(\) \{ read -r road base _ < ~\/\.teammux-tools\/road; if \[ "\$road" = release \]; then echo "\$HOME\/\.teammux-tools\/release\/\$\{base##\*\/\}\/teams\/dev\.json"; else echo "\$HOME\/teammux\/assets\/teams\/dev\.json"; fi; \}$/mu, 'the release\u2019s copy on the release road');
  assert.match(guide, /do not overwrite it; ask the person/u, 'an existing team named dev is not overwritten (ruling 216-2)');
});

test('the agent never reads the token, and the gateway listens on this machine unless the person says otherwise (#216, ruling 216-1 (v), (vii))', () => {
  for (const block of guide.matchAll(/```bash\n([\s\S]*?)```/gu)) assert.doesNotMatch(block[1]!, /--show-token/u, 'no code block runs it');
  const lines = guide.split('\n').filter((l) => l.includes('--show-token'));
  assert.ok(lines.length > 0);
  for (const l of lines) assert.match(l, /Never run|do not read it yourself|their own/u, l);
  // Ruling 216-8 (validator note 31): tmm sets the host; the guide never writes config.toml itself.
  assert.match(guide, /^   addr=127\.0\.0\.1   # the address the person decided[^\n]*\n   out=\$\(tmm setup --host "\$addr" 2>&1\); echo "\$out"; tmm gateway status \| grep -E '\^\(config\|listen\) '$/mu);
  // An existing install's address is the person's: nothing is set there at all (216-16, withdrawing 216-9's branch).
  assert.match(guide, /Both other answers: that TeamMux is the person's\. Write nothing to it and run no `tmm setup` and no `tmm gateway`\n {5}command that starts, stops, installs or uninstalls anything\. \*\*PERSON \(decision\):\*\*/u);
  for (const block of [...guide.matchAll(/```bash\n([\s\S]*?)```/gu)].map((m) => m[1]!)) {
    // The one mention: item 2's existence test, which reads nothing.
    // #232: the release road's own fresh files (the sums, the download) are made with mktemp in its own directories.
    const own = block.replace('[ -e "$root/config.toml" ]', '').replaceAll('mktemp "$T/release/SHA256SUMS.XXXXXX"', '').replaceAll('mktemp "$dir/download.XXXXXX"', '');
    assert.doesNotMatch(own, /config\.toml|\$cfg|printf 'host|mktemp/u, `a block that writes or reads the config itself:\n${block}`);
  }
  // Ruling 222-3 (2): the person decides the address BEFORE the one setup that creates the config; no --replace road.
  assert.match(guide, /3\. \*\*PERSON \(decision\)\*\* first: ask whether a phone or another computer must reach this machine/u);
  assert.doesNotMatch(guide.slice(guide.indexOf('### 4. Start the gateway'), guide.indexOf('### 5. ')), /--replace/u);
});

test('INSTALL.md is the one install guide: the old file is gone and README points at it (#216, ruling 216-1 (ii))', () => {
  assert.equal(existsSync('docs/reference/install.md'), false);
  assert.match(readFileSync('README.md', 'utf8'), /\[INSTALL\.md\]\(INSTALL\.md\)/u);
  assert.match(readFileSync('AGENTS.md', 'utf8'), /\]\(INSTALL\.md\)/u);
  assert.match(readFileSync('docs/conventions/development.md', 'utf8'), /^### Switching a dev host to the gateway$/mu, 'the dev-host runbook moved');
});

test('Node: kept when 22+ is on the PATH; a downloaded archive is unpacked only on a SHA-256 match, and a mismatch is its own branch that ends the block non-zero before pnpm (#216, rulings 216-4 (1))', () => {
  const block = [...guide.matchAll(/```bash\n([\s\S]*?)```/gu)].map((m) => m[1]!).find((b) => b.includes('SHASUMS256')) ?? '';
  assert.match(block, /tar -xf "\/tmp\/\$file" -C "\$T\/node"/u, 'into the install\u2019s own prefix, never the person\u2019s ~/.local (216-5 P2-3)');
  assert.ok(block, 'the Node block');
  assert.match(block, /^if node -e 'process\.exit\(\+process\.versions\.node\.split\("\."\)\[0\] >= 22 \? 0 : 1\)' 2>\/dev\/null && command -v corepack >\/dev\/null; then$/mu, 'keep the person\u2019s Node only with its corepack (216-9 (2))');
  assert.doesNotMatch(block, /curl[^\n]*\|\s*tar/u, 'never piped straight into tar');
  assert.match(block, /if \[ -n "\$want" \] && \[ "\$got" = "\$want" \]; then\n\s*mkdir -p "\$T\/node" && tar -xf/u, 'unpacked only on a match');
  assert.match(block, /echo "NODE CHECKSUM MISMATCH: \$\{file:-no archive\} want=\$\{want:-none\} got=\$\{got:-none\}"; false\n\s*fi\nfi\n?$/u, 'its own branch: names the archive and both sums, and the block ends non-zero');
  assert.doesNotMatch(block, /corepack enable/u, 'pnpm is a later block');
  assert.match(guide, /`NODE CHECKSUM MISMATCH` \(it then ends with a non-zero exit\)[^\n]*\n[^\n]*stop here and tell the person[^\n]*Do not go on to pnpm,\nand do not try another address\./u);
});

test('step 6 continues on the same own-unverified exception as step 7 (#216, ruling 216-4 (2), 216-3)', () => {
  assert.match(guide, /Continue when at least one row is ready, or when your own\n  CLI's row is `unverified` \(step 7, rule 1/u);
  assert.match(guide, /Whether it works for an agent the\n   gateway starts is proved only by the first answer at the end of this step/u, 'the first answer is named as the proof (216-5 P2-1)');
});

// The #216 rig (codex installing, 2026-12-08): the guide's success check `tmm --version` printed the usage and exited 5,
// so the agent stopped there. A check the guide names must be one tmm answers.
test('the guide never checks the build with a tmm flag tmm does not have (#216 rig)', () => {
  assert.doesNotMatch(guide, /tmm --version|tmm help\b|tmm --help/u, 'none of these exits 0 (measured: exit 5)');
  assert.match(guide, /test -x src-tauri\/target\/release\/tmm && echo built/u);
});

// Ruling 216-5 P1 / 216-7 (1), validator notes 15 and 19: the status's listen line read the config FILE, so #216
// checked the KERNEL; board #222 makes that line the running gateway's own answer, and the kernel listing goes
// (ruling 222-1 (3): one mechanism). The detached fallback starts the way the service does (file-only).
test('step 4 checks the running gateway\u2019s own listen line, starts detached as the service does, and stops on anything else (#216, #222)', () => {
  const step4 = guide.slice(guide.indexOf('### 4. Start the gateway'), guide.indexOf('### 5. '));
  // Validator note 29: the check printed TOKEN's value into the agent's output; it names the variables only.
  // Ruling 216-11 (P2): presence, so an exported-but-empty value is named too, and no value is ever expanded.

  assert.doesNotMatch(guide, /env \| grep|printenv TOKEN|echo "?\$TOKEN/u, 'no command of the guide prints a variable\u2019s value');
  assert.match(step4, /setsid -f tmm gateway start --service /u, 'the file-only start');
  // Board #222: the check is the status's listen line with nothing after the address but an optional ' (TLS)': tmm
  // has compared the bound address with the config (parsed), so a difference always leaves a tail.
  // Ruling 222-3 (2), validator note 7: a file changed to 0.0.0.0 between item 3 and the start printed BOUND and exit 0.
  // The bound address is compared (as addresses) with the one THIS run set, recorded with its decision AS PASSED TO
  // SETUP (validator note 17: a status reread after setup recorded a file another process had changed meanwhile).
  assert.doesNotMatch(step4, /listen %s\\n' "\$r" "\$\(/u, 'never a later status value');
  assert.match(step4, /got=\$\(printf '%s\\n' "\$st" \| sed -n 's\/\^listen  \*\\\(\[\^ \]\*\\\)\.\*\/\\1\/p'\); want=\$\(sed -n 's\/\^listen \/\/p' ~\/\.teammux-tools\/run 2>\/dev\/null\)/u);
  assert.match(step4, /if printf '%s\\n' "\$st" \| grep -q '\^gateway   answering' && printf '%s\\n' "\$st" \| grep -Eq '\^listen    \[\^ \]\+\( \\\(TLS\\\)\)\?\$' &&\n {5}\[ -n "\$want" \] && case \$want in \*:\*\) \[ "\$\{got%:\*\}" = "\[\$want\]" \];; \*\) \[ "\$\{got%:\*\}" = "\$want" \];; esac\n {3}then echo "BOUND: \$got"; else echo "NOT CONFIRMED: [^"]*"; false; fi/u, 'compared as text, no Node (232-3 (2))');
  assert.doesNotMatch(guide, /ss -ltnH|\/proc\/net\/tcp|0100007F|lsof -nP -iTCP:/u, 'no kernel listing left (one mechanism)');
  // The wording the guide quotes is the product's own (gateway/probe.rs listen_line).
  const probe = readFileSync('src-tauri/src/gateway/probe.rs', 'utf8');
  for (const words of ['(configured; no running gateway of ours said where it listens)', 'the address this gateway bound; config.toml says']) assert.ok(probe.includes(words), words);
  assert.match(step4, /`listen    127\.0\.0\.1:9899 \(configured; no running gateway of ours said where it listens\)`/u);
  // Ruling 216-11 (P1): a pattern kill matched two real gateways of one person; the stop names THIS install's.
  assert.doesNotMatch(guide, /\bpkill\b|\bkillall\b|kill -[0-9A-Z]* *\$\(pgrep|pgrep/u, 'no pattern kill anywhere');
  // Ruling 216-15 (1), validator note 60: two gateways of one person on 127.0.0.1:9911 and 127.0.0.2:9911, and a
  // port-only match with 'head -1' took the other one. The stop matches the listen line's ADDRESS and port, and
  // needs exactly one owner; none or several: nothing is signalled.
  // The one stop (ruling 216-19: step 4 and Removing both call it), in env.sh; step 4 calls it behind teammux_created.
  const stop = /^teammux_stop_listener\(\) \{\n([\s\S]*?)\n\}$/mu.exec(/cat > "\$T\/env\.sh" <<'EOF_ENV'\n([\s\S]*?)EOF_ENV/u.exec(guide)?.[1] ?? '')?.[1] ?? '';
  assert.match(step4, /^ {3}teammux_created && teammux_stop_listener$/mu);
  assert.equal([...guide.matchAll(/\bkill "/gu)].length, 1, 'one signal in the whole guide, inside the stop');
  assert.doesNotMatch(stop, /head -1|head -n/u, 'no first-of-the-candidates');
  assert.match(/cat > "\$T\/env\.sh" <<'EOF_ENV'\n([\s\S]*?)EOF_ENV/u.exec(guide)?.[1] ?? '', /^teammux_listen\(\) \{ tmm gateway status \| sed -n 's\/\^listen  \*\\\(\[\^ \]\*\\\)\.\*\/\\1\/p'; \}$/mu, 'the listen line\u2019s first word, one definition');
  assert.match(stop, /lst=\$\(teammux_listen\); host=\$\{lst%:\*\}; port=\$\{lst##\*:\}; host=\$\{host#\[\}; host=\$\{host%\]\}/u, 'the listen line\u2019s address (IPv6 out of its brackets) and port');
  assert.match(stop, /ss -ltnpH "sport = :\$port" \| awk -v a="\$addr" '\$4 == a' \| grep -o 'pid=\[0-9\]\*' \| cut -d= -f2 \| sort -u/u, 'every owner of that exact address');
  assert.match(stop, /lsof -nP -iTCP@"\$addr" -sTCP:LISTEN -t \| sort -u/u);
  assert.match(stop, /if \[ "\$n" = 1 \] && \[ "\$cmd" = "tmm gateway start --service" \]; then kill "\$pids"/u, 'one owner, and its command line is the gateway\u2019s');
  assert.match(stop, /else echo "NOT STOPPED: [^"]*"; false; fi/u, 'otherwise signal nothing');
  // Ruling 216-12 (a): the list is numbered in order in the text the agent reads.
  assert.deepEqual([...step4.matchAll(/^(\d)\. /gmu)].map((m) => m[1]), ['1', '2', '3', '4', '5', '6']);
  assert.doesNotMatch(guide, /gateway\.pid/u);
  assert.doesNotMatch(step4, /tmm gateway start(?! --service)/u, 'never the environment-reading foreground start');
  assert.match(step4, /\*\*Check where the running gateway listens\.\*\*/u);
  assert.match(step4, /\*\*On any other address than the one the person decided: stop the gateway and tell the person\*\*; go no further\./u);
  assert.doesNotMatch(step4, /Success: `tmm gateway status` has a line `gateway   answering at/u, 'the dialled address is not the check');
});

// Ruling 216-7 (2), validator note 19: a failed clone never leads to a build in whatever was already there.
test('step 3 builds only in a directory it just cloned or the person chose, each command after the last succeeded (#216)', () => {
  const block = [...guide.matchAll(/```bash\n([\s\S]*?)```/gu)].map((m) => m[1]!).find((b) => b.includes('git clone')) ?? '';
  assert.match(block, /^\. ~\/\.teammux-tools\/env\.sh\nread -r road tag _ < ~\/\.teammux-tools\/road; \[ "\$road" = source \] &&\ngit clone --depth 1 --branch "\$tag" https:\/\/github\.com\/maxlumo\/teammux\.git ~\/teammux && [^\n]*&&\ncd ~\/teammux && pnpm install --frozen-lockfile && pnpm run build:server &&\ntest -x src-tauri\/target\/release\/tmm && echo built\n$/u, 'the source road only, from the release\u2019s own tag (232-2 (1))');
  assert.match(guide, /Anything else at `~\/teammux`: stop and ask; never build in a\ndirectory this step did not just clone or the person chose\./u);
});

// Ruling 216-5 P2-2/P2-3: the install edits none of the person's shell files, overwrites nothing of theirs, and
// Removing lists everything it added.
test('rustup edits no shell file and runs only without cargo; Removing lists everything the install added (#216)', () => {
  assert.match(guide, /if ! command -v cargo >\/dev\/null; then\n\s*curl -fsSL https:\/\/sh\.rustup\.rs \| sh -s -- -y --profile minimal --no-modify-path/u);
  assert.doesNotMatch(guide, /rustup\.rs \| sh -s -- -y --profile minimal(?! --no-modify-path)/u);
  assert.match(guide, /None of them edits the person's\nshell startup files\./u);
  const removing = guide.slice(guide.indexOf('## Removing'));
  for (const item of ['checkout ~/teammux', '~/.teammux-tools', 'rustup self uninstall', 'disable-linger', 'tmm project delete first', 'tmm gateway uninstall']) {
    assert.ok(removing.includes(item), item);
  }
});

// Ruling 216-8 (validator note 29): the guide never runs a command whose OUTPUT can carry a secret's value: what an
// agent's command prints goes into its transcript, and so to its model provider.
test('no code block of the guide prints a secret: no env listing, no printed variable, no token, no config line (#216)', () => {
  const blocks = [...guide.matchAll(/```bash\n([\s\S]*?)```/gu)].map((m) => m[1]!);
  const inline = [...guide.matchAll(/`([^`\n]*)`/gu)].map((m) => m[1]!).filter((c) => /^(for |env|printenv|grep|cat|tmm|awk) ?/u.test(c))
    // The person's own command, named in prose (another row pins that the agent never runs it).
    .filter((c) => c !== 'tmm gateway status --show-token');
  for (const code of [...blocks, ...inline]) {
    const lines = code.split('\n').map((l) => l.replace(/#.*$/u, ''));
    for (const l of lines) {
      // The one allowed env reading: sed keeps the NAME of each TMM_ variable and drops its value.
      const named = l.replace(/env \| sed -n 's\/\^\\\(TMM_\[A-Za-z0-9_\]\*\\\)=\.\*\/\\1( is set)?\/p'/gu, '');
      assert.doesNotMatch(named, /(^|[;&|($]\s*)env(\s*$|\s*\|)/u, `an env listing: ${l}`);
      assert.doesNotMatch(l.replace(/printenv (?:"\$n"|XDG_CONFIG_HOME) >\/dev\/null/gu, ''), /printenv/u, `a printed variable: ${l}`);
      assert.doesNotMatch(l, /\$\{?TOKEN\b/u, `TOKEN expanded: ${l}`);
      assert.doesNotMatch(l, /--show-token/u, `the token: ${l}`);
      // The config is read only by tmm, or copied into the private temp file, never to the output.
      assert.doesNotMatch(l.replace(/cat "\$cfg"; \} > "\$tmp"/gu, ''), /\bcat\b[^|>]*(config\.toml|\$cfg)/u, `the config printed: ${l}`);
      assert.doesNotMatch(l, /\bgrep\b(?! -q)[^|]*(config\.toml|"\$cfg")/u, `a config line printed: ${l}`);
    }
  }
  assert.match(guide, /\(names only, presence only, even when empty; never print a value: a\ntoken is a secret\)/u);
});

// Ruling 216-10: step 7 states ONE rule, in step 6's words.
test('step 7 states one rule for which CLIs count, the same as step 6 (#216)', () => {
  assert.doesNotMatch(guide, /use only rows whose `state` is/u);
  assert.match(guide, /use the rows whose `state` is `ready`\nor `answered`, and your own CLI when its row is `unverified`/u);
});

// Ruling 216-13 (validator note 48): with TMM_SERVER/TMM_TOKEN inherited, the install's writes reached ANOTHER gateway.
test('the install runs in one shell without any variable by which tmm picks a server, a token or an identity, and checks it reaches this install before writing (#216)', () => {
  const config = readFileSync('src-tauri/src/config.rs', 'utf8');
  const overrides = /pub const ENV_OVERRIDES: &\[&str\] = &\[([^\]]*)\]/u.exec(config)?.[1]!.match(/"([A-Z_]+)"/gu)!.map((q) => q.slice(1, -1));
  assert.ok(overrides.includes('TOKEN') && overrides.includes('HOST'), 'the product\u2019s list');
  const step1 = guide.slice(guide.indexOf('### 1. Check what is here'), guide.indexOf('### 2. '));
  const named = /for n in ([A-Z_ ]+); do printenv "\$n" >\/dev\/null && echo "\$n is set"; done/u.exec(step1)?.[1]!.split(' ');
  assert.deepEqual([...named].sort(), [...overrides].sort(), 'step 1 names exactly the product\u2019s config overrides');
  assert.match(step1, /env \| sed -n 's\/\^\\\(TMM_\[A-Za-z0-9_\]\*\\\)=\.\*\/\\1 is set\/p'/u, 'and every TMM_ variable, by name');
  // Every TMM_ variable the tmm binary reads is covered by that prefix (a new one cannot be missed).
  const bin = ['src-tauri/src/bin/tmm.rs', ...['backends_cmd', 'setup_cmd', 'log_search', 'dashboard_cmd'].map((m) => `src-tauri/src/bin/tmm/${m}.rs`)].map((f) => readFileSync(f, 'utf8')).join('\n');
  const reads = new Set([...bin.matchAll(/env(?:::var(?:_os)?)?\("([A-Z_]+)"\)/gu)].map((m) => m[1]!).filter((n) => /^TMM_|^TOKEN$|^HOST$|^PORT$/u.test(n)));
  for (const n of reads) assert.ok(n.startsWith('TMM_') || overrides.includes(n), n);
  const envsh = /cat > "\$T\/env\.sh" <<'EOF_ENV'\n([\s\S]*?)EOF_ENV/u.exec(guide)?.[1] ?? '';
  assert.match(envsh, new RegExp(`^unset ${overrides.join(' ')}$`, 'mu'), 'env.sh unsets the same list');
  assert.match(envsh, /^unset \$\(env \| sed -n 's\/\^\\\(TMM_\[A-Za-z0-9_\]\*\\\)=\.\*\/\\1\/p'\)$/mu, 'and every TMM_ variable');
  // From env.sh on, every block begins in that shell.
  const after = guide.slice(guide.indexOf("cat > \"$T/env.sh\""), guide.indexOf('## For a person'));
  const blocks = [...after.matchAll(/```bash\n([\s\S]*?)```/gu)].map((m) => m[1]!).slice(1);
  assert.ok(blocks.length >= 8);
  for (const b of blocks) assert.match(b, /^\s*\. ~\/\.teammux-tools\/env\.sh\n/u, b);
  // The positive check, before step 5's first write.
  const step5 = guide.slice(guide.indexOf('### 5. A project'), guide.indexOf('### 6. '));
  assert.ok(step5.indexOf('tmm prompt path') < step5.indexOf('tmm project create'), 'checked before the first write');
  assert.match(step5, /if \[ -n "\$here" \] && \[ "\$there" = "\$here\/AGENTS\.md" \]; then echo "tmm reaches this install"\nelse echo "NOT THIS INSTALL: [^"]*"; false; fi/u);
  assert.match(step5, /On `NOT THIS INSTALL`: stop and tell the person; write nothing/u);
});

// Rulings 216-15 (2) and 216-16, validator notes 60, 68 and 70: an inherited XDG_CONFIG_HOME naming another, running
// TeamMux let 'project create' write into its database; a token-only existing config got its host written while its
// gateway stayed on 0.0.0.0, and the guide then told the agent to uninstall that gateway. The install is 'ours' only
// when 'tmm setup --host' CREATED the config, or the person said yes to the TeamMux already there.
test('the guide decides new or existing before any write; every write needs the created-or-person\u2019s-yes fact, and only a created install is started or stopped (#216)', () => {
  const step1 = guide.slice(guide.indexOf('### 1. Check what is here'), guide.indexOf('### 2. '));
  assert.match(step1, /printenv XDG_CONFIG_HOME >\/dev\/null && echo "XDG_CONFIG_HOME is set: it decides where TeamMux keeps its configuration"/u);
  const envsh = /cat > "\$T\/env\.sh" <<'EOF_ENV'\n([\s\S]*?)EOF_ENV/u.exec(guide)?.[1] ?? '';
  // Ruling 216-18 (validator note 79): a 'created' marker left by an earlier run let this run's guards pass with no
  // consent in this run. The guards read THIS RUN's decision only; step 1 clears it; the receipt is Removing's.
  assert.match(envsh, /^teammux_created\(\) \{ [^\n]*grep -qsxF "created \$r" ~\/\.teammux-tools\/run && return 0;[^\n]*return 1; \}$/mu, 'started or stopped: created or continued in this run');
  assert.match(envsh, /^teammux_ours\(\) \{ [^\n]*grep -qsxF -e "created \$r" -e "team \$r" ~\/\.teammux-tools\/run && return 0;[^\n]*return 1; \}$/mu);
  assert.match(envsh, /^teammux_receipt\(\) \{ [^\n]*grep -qsxF "\$r" ~\/\.teammux-tools\/created && return 0;[^\n]*return 1; \}$/mu);
  for (const f of ['teammux_created', 'teammux_ours']) {
    assert.doesNotMatch(/^[^\n]*$/mu.exec(envsh.slice(envsh.indexOf(`${f}() {`)))![0], /\/created\b/u, `${f} never reads the receipt`);
  }
  // Ruling 216-21 (validator note 90): with an unwritable tools directory 'rm -f' failed and the block still returned
  // 0, so the old decision stayed. The clear is CHECKED, first, and the step goes no further without it.
  assert.match(step1, /```bash\nrm -f ~\/\.teammux-tools\/run; if \[ -e ~\/\.teammux-tools\/run \]; then echo "NOT CLEARED: [^"]*"; false\nelse uname -sm; command -v [^\n]*; fi\n```/u, 'step 1 clears this run\u2019s decision first, checked');
  // Rulings 216-19/216-20: the 'continue an earlier run' road is gone: two writes, each checked (216-21).
  const writes = [...guide.matchAll(/[^\n]*> ~\/\.teammux-tools\/run\b[^\n]*/gu)].map((m) => m[0]);
  assert.equal(writes.length, 2, 'written only at the gate: created by this run, the team only');
  for (const w of writes) assert.match(w, /\} 2>\/dev\/null \|\| \{ echo "NOT RECORDED: [^"]*"; false; \}/u, `a write that failed stops: ${w}`);
  assert.doesNotMatch(guide, /echo "created \$\(teammux_root\)"|continue that install|RESUME/u);
  assert.match(guide, /The guide never deletes, moves or rewrites a\n {5}configuration directory\./u);
  assert.doesNotMatch(guide, /rm -rf -- "\$r"|rm -rf "\$r"|rm -rf "\$\(teammux_root\)"/u, 'no config directory removal');
  const step4 = guide.slice(guide.indexOf('### 4. Start the gateway'), guide.indexOf('### 5. '));
  const decide = step4.indexOf('echo "EXISTING: a TeamMux already lives in $root"');
  assert.ok(decide > 0 && decide < step4.indexOf('tmm setup --host'), 'decided before the first write');
  assert.match(step4, /elif \[ -e "\$root\/config\.toml" \] \|\| tmm gateway status \| grep -q '\^gateway   answering'; then/u, 'a config or an answering gateway');
  // 'created' is recorded only on the door's Created line, whose words are the product's.
  const setup = readFileSync('src-tauri/src/gateway/setup.rs', 'utf8');
  assert.ok(setup.includes('HostSet::Created => println!("\u2713 wrote {} with host = \\"{host}\\" and a new token (not shown)"'), 'the product\u2019s Created line');
  assert.match(step4, /case \$out in \*'and a new token \(not shown\)'\*\) r=\$\(teammux_root\); \{ printf 'created %s\\nlisten %s\\n' "\$r" "\$addr" > ~\/\.teammux-tools\/run && echo "\$r" >> ~\/\.teammux-tools\/created; \} 2>\/dev\/null \|\| \{ echo "NOT RECORDED: [^"]*"; false; \};; \*\) echo "NOT CREATED: stop"; false;; esac/u);
  // EARLIER RUN and EXISTING are offered the same two things: the team as it is, or leave (rulings 216-19, 216-20).
  assert.match(step4, /\*\*The team in it, as it is:\*\*[\s\S]{0,300}`\. ~\/\.teammux-tools\/env\.sh; \{ echo "team \$\(teammux_root\)" > ~\/\.teammux-tools\/run; \}[^`]*`\.\n {5}- \*\*Leave it\*\* \(or no answer\): stop\.\n/u);
  // Every command of the agent's section that writes a config, starts, stops or removes a gateway runs behind
  // teammux_created; every write to the install's data behind teammux_ours, chained so a refusal stops the rest.
  // Ruling 216-17 (P2-1, the reviewer's note 78): Removing is read too; an agent asked to remove the install would
  // otherwise uninstall the service of an existing TeamMux it only added a team to.
  const agent = guide.slice(guide.indexOf('### 4. Start the gateway'), guide.indexOf('## For a person')) + guide.slice(guide.indexOf('## Removing'));
  // Runnable code: the blocks, and the inline commands that begin in the install's shell (prose names commands too).
  const code = [...[...agent.matchAll(/```bash\n([\s\S]*?)```/gu)].map((m) => m[1]!),
    ...[...agent.matchAll(/`([^`\n]*)`/gu)].map((m) => m[1]!).filter((c) => c.startsWith('. ~/.teammux-tools/env.sh;'))]
    .map((c) => c.replace(/^ {3}/gmu, '').replace(/  +#[^\n']*$/gmu, '').replace(/&&\n/gu, '&& '));
  const gated = (re: RegExp, gate: string) => {
    let seen = 0;
    for (const c of code) {
      // A block whose one command is 'gate && { … }' is gated whole.
      const whole = new RegExp(`^\\. ~/\\.teammux-tools/env\\.sh\\n${gate} && \\{\\n[\\s\\S]*\\n\\}\\n$`, 'u').test(c);
      for (const l of c.split('\n')) {
        if (!re.test(l) || l.includes('out=$(tmm setup --host "$addr" 2>&1); echo "$out"')) continue; // item 3's creating call records the fact
        seen++;
        const head = l.slice(0, l.search(re));
        assert.ok(whole || (head.includes(`${gate} && `) && !/;|\|\|/u.test(head.slice(head.lastIndexOf(gate)))), `${gate} before: ${l}`);
      }
    }
    return seen;
  };
  // Removing keys on the RECEIPT (a later run has no decision of its own); everything before it on this run's.
  const removing = guide.slice(guide.indexOf('## Removing'));
  const before = code.filter((c) => !removing.includes(c.trim().split('\n').pop()!));
  const after = code.filter((c) => removing.includes(c.trim().split('\n').pop()!));
  const gatedIn = (cs: string[], re: RegExp, gate: string) => { const keep = code.splice(0, code.length, ...cs); try { return gated(re, gate); } finally { code.splice(0, code.length, ...keep); } };
  assert.ok(gatedIn(before, /tmm setup --host|tmm gateway(?: uninstall| *$)|setsid -f tmm gateway start|teammux_stop_listener/u, 'teammux_created') >= 4, 'the start, the detached start, the stop, the uninstall');
  assert.ok(gatedIn(before, /tmm project (?:create|up)|tmm teams save|tmm spawn|tmm send/u, 'teammux_ours') >= 3, 'the project, the team and its agents, the first message');
  assert.ok(gatedIn(after, /tmm gateway uninstall|teammux_stop_listener/u, 'teammux_receipt') >= 2, 'Removing: the service and the detached gateway only of an install this guide created');
  assert.ok(gatedIn(after, /tmm project delete/u, 'grep -qxF "project first $(teammux_root)" ~/.teammux-tools/added.txt') >= 1, 'Removing: the project only when added.txt lists it');
  assert.match(removing, /its service, its gateway and its configuration are\nthe person's: leave them/u);
  // The receipt alone grants nothing: the decide block reads it only inside the EXISTING branch, to tell the person.
  const decideBlock = [...step4.matchAll(/```bash\n([\s\S]*?)```/gu)].map((m) => m[1]!).find((b) => b.includes('EXISTING:')) ?? '';
  assert.match(decideBlock, /elif \[ -e "\$root\/config\.toml" \] [^\n]*; then\n\s*if grep -qsxF "\$root" ~\/\.teammux-tools\/created; then echo "EARLIER RUN: [^"]*"\n\s*else echo "EXISTING: [^"]*"; fi; false\n/u);
  assert.doesNotMatch(guide, /RESUME/u);
});

// Board #232: the release road, RUN as the guide writes it (bash, a private HOME, file:// as the download base, so
// nothing leaves the machine). Rulings 232-1 and 232-2: the road is decided in step 1 from the guide's own release
// line; a mismatch stops and never falls back; an unreachable or absent release takes the source road and says so.
const blocks = [...guide.matchAll(/```bash\n([\s\S]*?)```/gu)].map((m) => m[1]!);
const roadBlock = blocks.find((b) => b.includes('THE RELEASE LINE')) ?? '';
const releaseBlock = blocks.find((b) => b.includes('RELEASE CHECKSUM MISMATCH')) ?? '';
const boundBlock = blocks.find((b) => b.includes('echo "BOUND: $got"')) ?? '';

function rig() {
  const home = mkdtempSync(join(tmpdir(), 'tmm-232-guide-'));
  mkdirSync(join(home, '.teammux-tools/bin'), { recursive: true });
  writeFileSync(join(home, '.teammux-tools/env.sh'), `export PATH="${home}/.teammux-tools/bin:$PATH"\n`);
  const sh = (script: string) => spawnSync('bash', ['-c', script], { env: { PATH: process.env.PATH!, HOME: home }, encoding: 'utf8' });
  return { home, sh, done: () => rmSync(home, { recursive: true, force: true }) };
}
/** A release directory with this machine's asset (a tarball whose tmm prints 'fake tmm') and its SHA256SUMS. */
function release(dir: string, corrupt = false) {
  const asset = assetFor(...(spawnSync('uname', ['-s']).stdout.toString().trim() + ' ' + spawnSync('uname', ['-m']).stdout.toString().trim()).split(' ') as [string, string]);
  const stage = join(dir, 'stage');
  mkdirSync(join(stage, 'teams'), { recursive: true });
  writeFileSync(join(stage, 'tmm'), '#!/bin/sh\necho fake tmm\n', { mode: 0o755 });
  writeFileSync(join(stage, 'LICENSE'), 'MIT\n');
  writeFileSync(join(stage, 'teams/dev.json'), '{"name":"dev","members":[]}\n');
  spawnSync('tar', ['-czf', join(dir, asset!), '-C', stage, 'tmm', 'LICENSE', 'teams/dev.json']);
  const sum = createHash('sha256').update(readFileSync(join(dir, asset!))).digest('hex');
  writeFileSync(join(dir, 'SHA256SUMS'), `${corrupt ? '0'.repeat(64) : sum}  ${asset}\n`);
  return asset!;
}
const stamp = (base: string) => roadBlock.replace("release_base=''", `release_base='${base}'`);

test('step 1 decides the road from the guide\u2019s own release line, before anything else is written (#232, ruling 232-2 (1))', () => {
  const step1 = guide.slice(guide.indexOf('### 1. Check what is here'), guide.indexOf('### 2. '));
  assert.ok(step1.includes(roadBlock) && roadBlock.startsWith("release_base=''   # THE RELEASE LINE"), 'in step 1, its first line');
  const r = rig();
  try {
    let out = r.sh(roadBlock);
    assert.equal(out.status, 0, out.stderr);
    assert.match(out.stdout, /^road: source \(this guide belongs to no release\)$/mu, 'the repository\u2019s guide: source');
    assert.equal(readFileSync(join(r.home, '.teammux-tools/road'), 'utf8'), 'source main\n');
    const dir = join(r.home, 'v2.0.0-r20261209.5d12acb5');
    mkdirSync(dir);
    const asset = release(dir);
    out = r.sh(stamp(`file://${dir}`));
    assert.match(out.stdout, new RegExp(`^road: release \\(its ${asset.replaceAll('.', '\\.')}\\)$`, 'mu'), out.stdout + out.stderr);
    assert.match(readFileSync(join(r.home, '.teammux-tools/road'), 'utf8'), new RegExp(`^release file://${dir} ${asset.replaceAll('.', '\\.')} ${r.home}/\\.teammux-tools/release/SHA256SUMS\\.[A-Za-z0-9]{6}\n$`, 'u'), 'the sums in a file this run made');
    out = r.sh(stamp(`file://${dir}-gone`));
    assert.match(out.stdout, /^road: source \(the release could not be downloaded\)$/mu);
    assert.equal(readFileSync(join(r.home, '.teammux-tools/road'), 'utf8'), 'source v2.0.0-r20261209.5d12acb5-gone\n', 'its own tag, for the clone');
    writeFileSync(join(dir, 'SHA256SUMS'), `${'a'.repeat(64)}  tmm-other.tar.gz\n`);
    assert.match(r.sh(stamp(`file://${dir}`)).stdout, /^road: source \(the release lists no tmm-[a-z0-9_-]+\.tar\.gz\)$/mu);
  } finally { r.done(); }
});

test('step 3 unpacks the release only on a SHA-256 match; a mismatch stops with nothing installed (#232, ruling 232-1)', () => {
  const r = rig();
  try {
    const dir = join(r.home, 'v2.0.0-r20261209.5d12acb5');
    mkdirSync(dir);
    release(dir);
    assert.equal(r.sh(stamp(`file://${dir}`)).status, 0);
    let out = r.sh(releaseBlock);
    assert.equal(out.status, 0, out.stdout + out.stderr);
    assert.match(out.stdout, /\/\.teammux-tools\/bin\/tmm\nroad: release v2\.0\.0-r20261209\.5d12acb5\n$/u);
    assert.equal(r.sh('. ~/.teammux-tools/env.sh; tmm').stdout, 'fake tmm\n', 'the link runs the unpacked tmm');
    assert.ok(existsSync(join(r.home, '.teammux-tools/release/v2.0.0-r20261209.5d12acb5/teams/dev.json')), 'the team file beside it');
    assert.match(readFileSync(join(r.home, '.teammux-tools/added.txt'), 'utf8'), /^release \S+\/\.teammux-tools\/release\/v2\.0\.0-r20261209\.5d12acb5$/mu, 'Removing\u2019s list');
    // A mismatch: the published sum is not the download's.
    const r2 = rig();
    try {
      const d2 = join(r2.home, 'v2.0.0-r20261209.5d12acb5');
      mkdirSync(d2);
      const asset = release(d2, true);
      assert.equal(r2.sh(stamp(`file://${d2}`)).status, 0);
      out = r2.sh(releaseBlock);
      assert.notEqual(out.status, 0);
      assert.match(out.stdout, new RegExp(`^RELEASE CHECKSUM MISMATCH: ${asset.replaceAll('.', '\\.')} want=0{64} got=[0-9a-f]{64}$`, 'mu'));
      assert.equal(existsSync(join(r2.home, '.teammux-tools/bin/tmm')), false, 'no tmm linked');
      assert.equal(existsSync(join(r2.home, `.teammux-tools/release/v2.0.0-r20261209.5d12acb5/${asset}`)), false, 'the download removed');
      assert.equal(existsSync(join(r2.home, '.teammux-tools/release/v2.0.0-r20261209.5d12acb5/tmm')), false, 'never unpacked');
    } finally { r2.done(); }
    // The source road does not run this block at all.
    writeFileSync(join(r.home, '.teammux-tools/road'), 'source main\n');
    out = r.sh(releaseBlock);
    assert.notEqual(out.status, 0);
    assert.match(out.stdout, /^NOT THE RELEASE ROAD: step 1 chose source; take the source road below$/mu);
  } finally { r.done(); }
  assert.match(guide, /- `RELEASE CHECKSUM MISMATCH` \(it then ends with a non-zero exit\): the download is not the file the release\n {2}published\. Stop here and tell the person what you ran and that line\. Do not build from source instead, do not try\n {2}another address, and do not run the file\./u);
});

// Ruling 232-5 (1), validator note 20: a re-run repointed an earlier install's tmm link, and curl followed a link that
// was already there and overwrote another file. The release road writes only into a directory THIS run creates.
test('step 3 touches nothing it did not create in this run: an earlier install stops it, the same release goes on (#232, ruling 232-5 (1))', () => {
  const r = rig();
  try {
    const dir = join(r.home, 'v2.0.0-r20261209.5d12acb5');
    mkdirSync(dir);
    const asset = release(dir);
    assert.equal(r.sh(stamp(`file://${dir}`)).status, 0);
    const T = join(r.home, '.teammux-tools');
    // An earlier install of ANOTHER release: its link stays as it is.
    mkdirSync(join(T, 'release/v1-old'), { recursive: true });
    writeFileSync(join(T, 'release/v1-old/tmm'), '#!/bin/sh\necho old\n', { mode: 0o755 });
    symlinkSync(join(T, 'release/v1-old/tmm'), join(T, 'bin/tmm'));
    let out = r.sh(releaseBlock);
    assert.notEqual(out.status, 0);
    assert.match(out.stdout, /^EARLIER INSTALL: \S+\/\.teammux-tools\/bin\/tmm is \S+\/release\/v1-old\/tmm; nothing was changed$/mu);
    assert.equal(readlinkSync(join(T, 'bin/tmm')), join(T, 'release/v1-old/tmm'), 'not repointed');
    assert.equal(existsSync(join(T, 'release/v2.0.0-r20261209.5d12acb5')), false, 'nothing made');
    rmSync(join(T, 'bin/tmm'));
    // A directory of this tag that this run did not make, holding a link to a file of the person's: untouched.
    const theirs = join(r.home, 'theirs.txt');
    writeFileSync(theirs, 'mine\n');
    mkdirSync(join(T, 'release/v2.0.0-r20261209.5d12acb5'));
    symlinkSync(theirs, join(T, `release/v2.0.0-r20261209.5d12acb5/${asset}`));
    out = r.sh(releaseBlock);
    assert.match(out.stdout, /^EARLIER INSTALL: \S+\/release\/v2\.0\.0-r20261209\.5d12acb5 is there; nothing was changed$/mu);
    assert.equal(readFileSync(theirs, 'utf8'), 'mine\n', 'never written through');
    rmSync(join(T, 'release/v2.0.0-r20261209.5d12acb5'), { recursive: true });
    // Ruling 232-8 (1), validator note 30: a real directory of this tag and a link to its tmm, but no receipt of this
    // guide: an EARLIER INSTALL, and its tmm is never run.
    mkdirSync(join(T, 'release/v2.0.0-r20261209.5d12acb5'));
    writeFileSync(join(T, 'release/v2.0.0-r20261209.5d12acb5/tmm'), '#!/bin/sh\necho UNCHECKED-RAN > "$HOME/ran"\n', { mode: 0o755 });
    symlinkSync(join(T, 'release/v2.0.0-r20261209.5d12acb5/tmm'), join(T, 'bin/tmm'));
    out = r.sh(releaseBlock);
    assert.notEqual(out.status, 0, out.stdout);
    assert.match(out.stdout, /^EARLIER INSTALL: \S+\/release\/v2\.0\.0-r20261209\.5d12acb5 is there, and \S+\/bin\/tmm is \S+\/release\/v2\.0\.0-r20261209\.5d12acb5\/tmm; nothing was changed$/mu);
    assert.equal(existsSync(join(r.home, 'ran')), false, 'its tmm never ran');
    rmSync(join(T, 'bin/tmm'));
    rmSync(join(T, 'release/v2.0.0-r20261209.5d12acb5'), { recursive: true });
    // A clean run, then the same run again: already installed, nothing changed.
    out = r.sh(releaseBlock);
    assert.equal(out.status, 0, out.stdout);
    const added = readFileSync(join(T, 'added.txt'), 'utf8');
    out = r.sh(releaseBlock);
    assert.equal(out.status, 0, out.stdout);
    assert.match(out.stdout, /^ALREADY INSTALLED: release v2\.0\.0-r20261209\.5d12acb5\n\S+\/\.teammux-tools\/bin\/tmm$/mu, 'the guide\u2019s own path');
    assert.equal(readFileSync(join(T, 'added.txt'), 'utf8'), added, 'no second receipt');
    // Validator note 37: the receipt and the link are right but the tmm they name is gone (an interrupted clean-up):
    // not ALREADY INSTALLED (a tmm further down the PATH would answer); an EARLIER INSTALL, nothing changed.
    rmSync(join(T, 'release/v2.0.0-r20261209.5d12acb5/tmm'));
    out = r.sh(releaseBlock);
    assert.notEqual(out.status, 0, out.stdout);
    assert.doesNotMatch(out.stdout, /ALREADY INSTALLED/u);
    assert.match(out.stdout, /^BROKEN INSTALL: this guide's receipt names \S+\/release\/v2\.0\.0-r20261209\.5d12acb5, but \S+\/tmm is not an executable file; nothing was changed$/mu, 'which condition failed (232-9)');
    assert.equal(readFileSync(join(T, 'added.txt'), 'utf8'), added, 'the receipt kept, nothing written');
    writeFileSync(join(T, 'release/v2.0.0-r20261209.5d12acb5/tmm'), '#!/bin/sh\n', { mode: 0o755 });
    rmSync(join(T, 'bin/tmm'));
    symlinkSync(join(r.home, 'elsewhere-tmm'), join(T, 'bin/tmm'));
    assert.match(r.sh(releaseBlock).stdout, /^BROKEN INSTALL: [^\n]* but \S+\/bin\/tmm is not a link to \S+\/tmm; nothing was changed$/mu);
    assert.equal(readlinkSync(join(T, 'bin/tmm')), join(r.home, 'elsewhere-tmm'), 'not repointed');
  } finally { r.done(); }
});

// Ruling 232-5 (3), validator note 21: with no curl, step 1 concluded 'the release could not be downloaded'.
test('the road is decided only once curl is there (#232, ruling 232-5 (3))', () => {
  const r = rig();
  try {
    const bin = join(r.home, 'nocurl');
    mkdirSync(bin);
    for (const t of ['mkdir', 'mktemp', 'uname', 'grep', 'rm', 'cat']) {
      const w = spawnSync('sh', ['-c', `command -v ${t}`], { encoding: 'utf8' }).stdout.trim();
      if (w) symlinkSync(w, join(bin, t));
    }
    const dir = join(r.home, 'v2.0.0-r20261209.5d12acb5');
    mkdirSync(dir);
    release(dir);
    const out = spawnSync('/bin/bash', ['-c', stamp(`file://${dir}`)], { env: { PATH: bin, HOME: r.home }, encoding: 'utf8' });
    assert.notEqual(out.status, 0);
    assert.match(out.stdout, /^NO CURL: the road cannot be decided without curl$/mu);
    assert.equal(existsSync(join(r.home, '.teammux-tools/road')), false, 'no road recorded');
    assert.match(r.sh(stamp(`file://${dir}`)).stdout, /^road: release /mu, 'with curl: release');
  } finally { r.done(); }
});

test('step 4 compares the bound address with this run\u2019s as text, failing closed (#232, ruling 232-3 (2))', () => {
  const check = (listen: string, want: string | null) => {
    const r = rig();
    try {
      writeFileSync(join(r.home, '.teammux-tools/bin/tmm'), `#!/bin/sh\nprintf 'gateway   answering at ws://x (this machine)\\nlisten    %s\\n' '${listen}'\n`, { mode: 0o755 });
      if (want !== null) writeFileSync(join(r.home, '.teammux-tools/run'), `created /x\nlisten ${want}\n`);
      return r.sh(boundBlock.replace(/^ {3}/gmu, '')).stdout.split('\n').pop() || r.sh(boundBlock.replace(/^ {3}/gmu, '')).stdout;
    } finally { r.done(); }
  };
  const last = (listen: string, want: string | null) => check(listen, want).trim().split('\n').pop();
  assert.equal(last('127.0.0.1:9899', '127.0.0.1'), 'BOUND: 127.0.0.1:9899');
  assert.equal(last('[::1]:9899', '::1'), 'BOUND: [::1]:9899', 'IPv6 in brackets');
  assert.match(last('0.0.0.0:9899', '127.0.0.1')!, /^NOT CONFIRMED: /u, 'another address');
  assert.match(last('[::1]:9899', '0:0:0:0:0:0:0:1')!, /^NOT CONFIRMED: /u, 'an unusual spelling fails closed');
  assert.match(last('127.0.0.1:9899', null)!, /^NOT CONFIRMED: [^\n]*this run set nothing$/u, 'no record');
});

test('Node is only the source road\u2019s, and every block is bash 3.2 syntax (the Mac\u2019s /bin/bash) (#232, ruling 232-3)', () => {
  const step2 = guide.slice(guide.indexOf('### 2. '), guide.indexOf('### 3. '));
  const sourcePart = step2.slice(step2.indexOf('On the release road that is all of step 2'));
  for (const b of blocks) {
    if (/\bnode -e\b|\bpnpm (?:install|run)\b|\bcargo --version\b|rustup/u.test(b) && !sourcePart.includes(b)) {
      assert.ok(b.includes('git clone') || b.includes('target/release/tmm'), `outside the source road:\n${b}`);
    }
    assert.doesNotMatch(b, /\[\[|\$\{[a-z_]+(,,|\^\^)|\bmapfile\b|\breadarray\b|\bdeclare -A\b|&>|\|&|;;&|\$\{[a-z_]+@/u, `bash 4 syntax:\n${b}`);
    const n = spawnSync('bash', ['-n', '-c', b], { encoding: 'utf8' });
    assert.equal(n.status, 0, `${n.stderr}\n${b}`);
  }
  assert.match(guide, /- Release road: tmux, curl and git \(step 5 makes the team's project a git repository; `tar` and a SHA-256 tool are\n {2}part of every supported system\)\./u);
});
