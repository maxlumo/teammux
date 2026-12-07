// The project is Teammax (board #196), and before that Teammux (board #472). Each OLD
// name survives only where it is an identifier that something else reads, a project's
// own name, or dated history, and docs/reference/naming.md says which and why. This
// test is those two lists made executable: a new "tmux-mobile" or "Teammux" in prose, a
// UI string, a banner or a doc fails here and must either say Teammax or be allowed
// below WITH a reason. Allowed by CONTEXT (the shape of the word, or the line it is on),
// never by whole file (ruling 196-2), except for records and the lists themselves.
//
// The list SHRINKS: phase B (config dir, env vars, service names, crate) removes its
// rows as each identifier moves, and the owner's decisions (application id, folder,
// project name) remove the rest.
import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';

const OLD = /[\w./:@~$"'\-{}%]*(?:tmux[- ]?mobile|tmux_mobile|TMUX_MOBILE|TmuxMobile|vokako|cc\.voka)[\w./:@~\-]*/giu;

/** Files where any occurrence is expected: a record, generated, or the list itself. */
const FILES: Array<[RegExp, string]> = [
  [/^docs\/exec-plans\//u, 'dated plans: what each board saw under the name it had'],
  [/^src-tauri\/gen\/apple\//u, 'generated iOS project; iOS is not a target (naming.md)'],
  [/^src-tauri\/Cargo\.lock$/u, 'the crate name, until phase B'],
  [/^LICENSE$/u, 'the copyright holder, an owner decision'],
  [/^docs\/reference\/naming\.md$/u, 'the list itself'],
  [/^scripts\/naming\.test\.ts$/u, 'this file'],
  [/^src-tauri\/tests\/config_root_(?:cli|cache|cache_refusal|service)\.rs$/u, 'the test of which directory is the configuration root: the old name is its subject'],
];

/** The shape of the word around an occurrence. */
const WORDS: Array<[RegExp, string]> = [
  [/tmux-mobile-e2e/u, 'HKDF info strings of the encrypted handshake: a protocol constant'],
  [/tmux-mobile-agent-notify|tmux-mobile\.json/u, 'hook markers written into agents\' configs'],
  [/config\}?\/tmux-mobile|XDG_CONFIG_HOME\/tmux-mobile|^\$S\/tmux-mobile|^\/tmux-mobile\/?$|^tmux-mobile\/$|tmux-mobile\/(?:teams|system_prompt)/u, 'the config directory, until phase B'],
  [/tmux-mobile-(?:gateway|dev)/u, 'systemd units, until phase B'],
  [/cc\.voka\.tmux-mobile/u, 'the launchd label, an owner decision'],
  [/tmux_mobile::|libtmux_mobile|_tmux_mobile_test|tmux_mobile_cfg_test|Theme\.tmux_mobile/u, 'the Rust crate path, library and test scratch names, until phase B'],
  [/com[./]tmuxmobile|TmuxMobileTest|Download\/TmuxMobile/u, 'the Android and macOS identifiers and the downloads folder, owner decisions'],
  [/tmux-mobile_(?:iOS|macOS)|container:tmux-mobile|\/tmux-mobile\.apk$/u, 'generated project names and an artefact file name'],
  [/^proj:tmux-mobile|tmux-mobile:\d|projects\/tmux-mobile|260226_tmux_mobile|workplace\/tmux-mobile|\/work\/tmux-mobile$/u, 'a project key, a tmux target and checkout paths on real hosts'],
];

/** A bare `tmux-mobile` that is a project's NAME, a binary name, or a reference to history. */
const LINES: Array<[RegExp, RegExp, string]> = [
  [/^(?:AGENTS|CLAUDE)\.md$/u, /naming\.md/u, 'the link to this list'],
  [/^docs\/conventions\/development\.md$/u, /`tmux-mobile` bin|cargo clean -p tmux-mobile|libtmux_mobile/u, 'the Cargo bin and package, until phase B'],
  [/^docs\/design-docs\/features\/android-platform\.md$/u, /fullscreenEnabled|desktop `tmux-mobile`/u, 'the Android log tag and the Cargo bin'],
  [/^docs\/design-docs\/features\/hub-composer\.md$/u, /LingTing|tmux-mobile at/u, 'a measurement on the project named tmux-mobile'],
  [/^docs\/design-docs\/features\/hub-feed\.md$/u, /archivist/u, 'the project named tmux-mobile, in a dated owner quote'],
  [/^docs\/design-docs\/features\/pwa-install\.md$/u, /they said tmux-mobile/u, 'what the manifest said before the rename'],
  [/^docs\/design-docs\/features\/tmm-cli\.md$/u, /Contents\/MacOS/u, 'the bundle\'s binary names'],
  [/^docs\/reference\/config\.md$/u, /behavior\(s\)|reverse_proxy/u, 'steps against the owner\'s live CloudFront and Caddy, worded as they show'],
  [/^docs\/reference\/install\.md$/u, /TmuxMobile\.app/u, 'the move from the old app bundle'],
  [/^scripts\/(?:dev-ports|dev-stack|gateway-update)\.mjs$/u, /_LEGACY = 'TMUX_MOBILE_|`TMUX_MOBILE_/u, 'the legacy names of the renamed variables, still read (B2)'],
  [/^scripts\/env-names\.mjs$/u, /tmux-mobile|TMUX_MOBILE_/u, 'the module that reads the legacy names'],
  [/^scripts\/env-names\.test\.ts$/u, /TMUX_MOBILE_/u, 'the test of the legacy names'],
  [/^docs\/(?:conventions\/development|reference\/install)\.md$/u, /TMUX_MOBILE_/u, 'one sentence saying the old names are still read'],
  [/^src-tauri\/src\/main\.rs$/u, /TMUX_MOBILE_TEST_12345/u, 'a test sentinel string'],
  [/^src-tauri\/src\/lib\.rs$/u, /<Downloads>\/TmuxMobile\//u, 'the Android downloads folder, an owner decision'],
  [/^src\/lib\/files\/Files\.mount\.test\.ts$/u, /TmuxMobile\\\//u, 'the Android downloads folder in a test'],
  [/^\.gitignore$/u, /\/tmuxmobile\.svg/u, 'an ignore entry for a stray file'],
  [/^src\/lib\/app\/servers\.test\.ts$/u, /tmuxmobile-/u, 'sample CloudFront paths'],
  [/^scripts\/restore-acceptance\.sh$/u, /bad\/tmux-mobile/u, 'a rig path under the config dir name'],
  [/^scripts\/test-rust\.test\.ts$/u, /TMM_PROJECT/u, 'a sample project name'],
  [/^scripts\/wry-chrome-client(?:\.test)?\.(?:mjs|ts)$/u, /tmuxmobile\/dev/u, 'the Kotlin package path'],
  [/^src-tauri\/Cargo\.toml$/u, /name = "tmux-mobile"|name = "tmux_mobile"|default-run|cargo clean/u, 'the crate, lib and bin, until phase B'],
  [/^src-tauri\/gen\/android\/app\/\.gitignore$/u, /tmuxmobile/u, 'the Kotlin package path'],
  [/FullscreenChromeClient\.kt$/u, /Log\.w\("tmux-mobile"/u, 'the logcat tag people filter on'],
  [/^src-tauri\/src\/backends\/kiro\.rs$/u, /GIT_EXCLUDE_MARK/u, 'the dedup key of an existing .git/info/exclude'],
  [/^src-tauri\/src\/config\.rs$/u, /./u, 'the root resolver and its tests: the old directory name an install made before the rename keeps (B1)'],
  [/^src-tauri\/src\/gateway\/service(?:_tests)?\.rs$/u, /join\("tmux-mobile"\)|\["teammux", "tmux-mobile"\]/u, 'test fixtures for the old directory name'],
  [/^docs\/reference\/config\.md$/u, /`tmux-mobile`/u, 'the table of which directory is chosen'],
  [/^src-tauri\/src\/projects\/spawn\.rs$/u, /contains\("tmux-mobile"\)/u, 'the hook marker'],
  [/^src-tauri\/tests\/(?:local_socket_cli|setup_cli|project_archive_cli)\.rs$/u, /tmux-mobile/u, 'the config directory and a project name in a CLI rig'],
  [/^src\/App\.shell\.mount\.test\.ts$/u, /tmux-mobile/u, 'a project named tmux-mobile in a saved-state fixture'],
  [/^src\/lib\/hub\/AgentsPage\.mount\.test\.ts$/u, /dsh-1 .{0,3}tmux-mobile/u, 'a project name in an alert'],
  [/^src\/lib\/hub\/sidebar\.ts$/u, /archivist/u, 'the project named tmux-mobile, in a dated owner quote'],
  [/^scripts\/isolated(?:\.test)?\.(?:mjs|ts)$/u, /tmux-mobile/u, 'the old config directory name, which the isolated runner must keep invisible as well as the new one'],
  [/^vite\.config\.js$/u, /#393/u, 'a board reference in a comment; editing it would restart the supervised dev server'],
];

const TMUX_MOBILE: Table = { old: OLD, files: FILES, words: WORDS, lines: LINES };

/** The second rename (board #196): Teammux -> Teammax. What a person reads says Teammax;
 * these keep the old word, each for its reason (naming.md, second table). */
export const TEAMMUX: Table = {
  byOccurrence: true,
  old: /[\w./:@~$"'\-{}%]*teammux[\w./:@~\-]*/giu,
  files: [
    [/^docs\/exec-plans\//u, 'dated plans: what each board saw under the name it had'],
    [/^docs\/reference\/naming\.md$/u, 'the list itself'],
    [/^scripts\/naming\.test\.ts$/u, 'this file'],
  ],
  words: [
    [/TEAMMUX_[A-Z_]*/u, 'the TEAMMUX_* variables, kept under their names: a person or a unit sets each (ruling 196-1)'],
    [/(?:^|[/'"(])(?:\.?config\}?|xdg-config|cfg|XDG_CONFIG_HOME)\/teammux(?:[/'")]|$)|^~\/\.config\/teammux|HOME\/\.config\/teammux|^\.config\/teammux/u, 'the config directory a fresh install uses (config.rs ROOT_NAME)'],
    [/^teammux\.(?:run|worktree)=?/u, 'the docker labels heavy-slot --status finds runner containers by'],
    [/^\.teammux-prepared-set$/u, 'the receipt inside every prepared mac/browser set on disk'],
    [/^\/?(?:etc\/)?teammux-(?:e2e-smoke|live-rig)/u, 'markers baked into built images'],
    [/^\/opt\/dlami\/nvme\/work\/teammux\//u, 'prepared data on this host'],
    [/^teammux-hover-guard$/u, 'an internal postcss plugin id, shown to nobody'],
    [/^(?:\/work\/teammux|~\/work\/projects\/teammux|.*projects\/teammux)$/u, 'the checkout path on this host'],
    [/^teammux-gateway-test\.service$/u, 'a unit name in a test rig'],
  ],
  lines: [
    [/./u, /rename to Teammux|The name Teammux|say Teammux; they said|became Teammux|Teammux or tmux-mobile|`Teammux\.app` \(the rename to Teammax|`Teammux gateway` before it|`TmuxMobile\.app` or `Teammux\.app`/u, 'the history of the first rename'],
    [/^package\.json$/u, /"name": "teammux"/u, 'the package identifier, never displayed'],
    [/^src-tauri\/src\/config\.rs$/u, /"teammux"|join\("teammux|teammux\/config|`teammux`|choose_teammux|is teammux|<base>\/teammux|"\$\{?\w*\}?\/teammux/u, 'the root resolver: the directory name teammux'],
    [/^src-tauri\/src\/bin\/tmm\.rs$/u, /a fresh one uses teammux/u, 'the directory a fresh install uses'],
    [/^src-tauri\/src\/gateway\/service_tests\.rs$/u, /\["teammux", "tmux-mobile"\]/u, 'both directory names in a fixture'],
    [/^src-tauri\/tests\/config_root_(?:cli|cache|cache_refusal|service)\.rs$/u, /teammux/u, 'the test of which directory is the configuration root: the directory name is its subject'],
    [/^scripts\/isolated(?:\.test)?\.(?:mjs|ts)$/u, /\['teammux', 'tmux-mobile'\]|uses teammux/u, 'both config directory names, which the runner keeps invisible'],
    [/^scripts\/scratch-env\.mjs$/u, /'teammux'/u, 'the config directory in the scratch rig'],
    [/^scripts\/scratch-env\.test\.ts$/u, /artex, teammux|'teammux'|\/teammux\/u|TMM_PROJECT=teammux/u, 'the config directory in the scratch rig, and the tmux session and project named teammux on this host in incident rows'],
    [/^scripts\/live-docker(?:\.test)?\.(?:mjs|ts)$/u, /'teammux'/u, 'the config directory in the live rig'],
    [/^docker\/live\/live-check\.sh$/u, /\.config\/teammux/u, 'the config directory'],
    [/^docs\/reference\/config\.md$/u, /`teammux`|<base>\/teammux/u, 'the table of which directory is chosen'],
    [/^docs\/conventions\/development\.md$/u, /xdg-config\/teammux/u, 'the config directory in the scratch rig'],
    [/^docs\/design-docs\/features\/tmm-cli\.md$/u, /piled up in teammux/u, 'the session named teammux, in a measurement'],
    [/^docs\/design-docs\/features\/hub-feed\.md$/u, /teammux with its worktrees/u, 'the checkout, in a measurement'],
    [/^docs\/design-docs\/features\/agent-status\.md$/u, /token-porta, teammux and sound-factory/u, 'the sessions named on this host in a dated measurement'],
    [/^docs\/design-docs\/features\/agents-overview\.md$/u, /我们的 teammux 里/u, 'the owner\'s dated quote'],
    [/^src-tauri\/src\/projects\/page_tests\.rs$/u, /"teammux"|teammux's page|teammux has no page/u, 'a sample project name'],
    [/^src-tauri\/src\/projects\/vitals\.rs$/u, /projects\/teammux/u, 'a sample pane line with the checkout path'],
    [/^src\/lib\/files\/path-find\.test\.ts$/u, /'teammux'/u, 'a sample session name'],
    [/^src\/lib\/hub\/AgentsPage\.mount\.test\.ts$/u, /\\?\(teammux\\?\)/u, 'a project name in an alert'],
    [/^scripts\/browser-check\.test\.ts$/u, /\(teammux\)/u, 'a project name in an alert'],
    [/^scripts\/browser\/agents-save-entry\.js$/u, /\/work\/teammux/u, 'a sample project path'],
    [/^scripts\/e2e-docker\.test\.ts$/u, /teammux-e2e-smoke/u, 'the image marker'],
    [/^scripts\/env-names\.(?:mjs|test\.ts)$/u, /TEAMMUX_X|TEAMMUX_Y|`TEAMMUX_/u, 'placeholders for the variable names'],
  ],
};

function tracked(): string[] {
  return execFileSync('git', ['ls-files', '-z'], { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 }).split('\0').filter(Boolean);
}

/** A wordmark split by an inline element (`tmux<span class="accent">mobile</span>`)
 * is one word on screen, and the raw line never matches OLD: #472's sweep missed both
 * of the old two-tone marks that way (#489). So a `.svelte`/`.html` line is ALSO read
 * with its static tags removed, ON TOP of the raw read, which still sees attributes
 * (`placeholder`, `alt`, `aria-label`, `title`, `href`). The scope is one source line:
 * a mark split across lines, an entity or an expression is not a rendering this regex
 * does; the rendered brand is pinned by App.shell.mount.test.ts. */
const MARKUP = /\.(?:svelte|html)$/u;
const TAG = /<\/?[A-Za-z][^<>]*>/gu;

/** The old names themselves, for the span an occurrence is judged by. */
const CORE = /teammux|tmux[- ]?mobile|tmux_mobile|TmuxMobile|vokako|cc\.voka/iu;

/** One rename's list: the old word, and where it may still stand. */
type Table = { old: RegExp; files: Array<[RegExp, string]>; words: Array<[RegExp, string]>; lines: Array<[RegExp, RegExp, string]>; byOccurrence?: boolean };

/** Does one of `res`' matches on `text` cover the span [at, at + len)? (ruling 196-3: a line
 * pattern allows the occurrences INSIDE its own match, never the rest of the line). */
const covers = (res: RegExp[], text: string, at: number, len: number) =>
  res.some((re) => [...text.matchAll(new RegExp(re.source, re.flags.includes('g') ? re.flags : `${re.flags}g`))].some((m) => m.index! <= at && at + len <= m.index! + m[0].length));

export function strays(files: string[], read: (f: string) => string | null, table: Table = TMUX_MOBILE): string[] {
  const { old: OLD, files: FILES, words: WORDS, lines: LINES, byOccurrence = false } = table;
  const out: string[] = [];
  for (const f of files) {
    if (FILES.some(([re]) => re.test(f))) continue;
    const text = read(f);
    if (text === null) continue;
    text.split('\n').forEach((line, i) => {
      const lineRes = LINES.filter(([file]) => file.test(f)).map(([, re]) => re);
      // By occurrence (rulings 196-3/196-4): every old NAME inside a word is its own
      // occurrence (`teammux` in `teammux/config.toml`; a token holding it twice gives two), each
      // allowed only by a word-shape match or a line match that covers its own span.
      const words = (from: string) => [...from.matchAll(OLD)].flatMap((m) => {
        const word = m[0].replace(/^["']+|["']+$/gu, '');
        const lead = m[0].indexOf(word);
        if (!byOccurrence) return [{ word, wordAt: 0, at: m.index!, len: m[0].length, from }];
        return [...word.matchAll(new RegExp(CORE.source, 'giu'))].map((c) => ({ word, wordAt: c.index!, at: m.index! + lead + c.index!, len: c[0].length, from }));
      });
      const raw = words(line);
      // the tag-free reading adds only what the raw one could not see
      const stripped = MARKUP.test(f) ? words(line.replace(TAG, '')).filter((w) => !raw.some((r) => r.word === w.word && r.wordAt === w.wordAt)) : [];
      for (const { word, wordAt, at, len, from } of [...raw, ...stripped]) {
        if (byOccurrence ? covers(WORDS.map(([re]) => re), word, wordAt, len) : WORDS.some(([re]) => re.test(word))) continue;
        if (byOccurrence ? covers(lineRes, from, at, len) : lineRes.some((re) => re.test(line))) continue;
        out.push(`${f}:${i + 1}: ${word}`);
      }
    });
  }
  return out;
}

const read = (f: string): string | null => {
  try { return readFileSync(f, 'utf8'); } catch { return null; }
};

test('the old name appears only where naming.md says it must (board #472)', () => {
  const found = strays(tracked(), read);
  assert.deepEqual(found, [], `say Teammux, or list it in scripts/naming.test.ts with the reason:\n${found.join('\n')}`);
});

test('Teammux appears only where naming.md says it must (board #196)', () => {
  const found = strays(tracked(), read, TEAMMUX);
  assert.deepEqual(found, [], `say Teammax, or allow it in scripts/naming.test.ts's TEAMMUX table with the reason:\n${found.join('\n')}`);
});

test('the Teammux check is by context, not by file (ruling 196-2): prose, a UI string, a banner and the two-tone mark fail; an identifier passes', () => {
  const fake = (name: string, text: string) => strays([name], () => text, TEAMMUX);
  assert.equal(fake('README.md', 'Teammux connects those sessions').length, 1);
  assert.equal(fake('src/lib/core/i18n.svelte.ts', "installTitle: 'Install Teammux',").length, 1, 'a UI string');
  assert.equal(fake('src-tauri/src/server/mod.rs', 'println!("Teammux server listening")').length, 1, 'a banner');
  assert.equal(fake('src/App.svelte', '<span class="brand-text">Team<span class="brand-accent">mux</span></span>').length, 1, 'the old two-tone mark in the top bar');
  assert.equal(fake('src/lib/app/Settings.svelte', '<h2>Team<span class="accent">mux</span></h2>').length, 1, 'and on the connect card');
  assert.equal(fake('src/App.svelte', '<span class="brand-text">Team<span class="brand-accent">max</span></span>').length, 0, 'the new mark passes');
  assert.equal(fake('README.md', 'a token in `~/.config/teammux/config.toml`').length, 0, 'the config directory is an identifier');
  assert.equal(fake('README.md', 'set TEAMMUX_DEV_HOST=0.0.0.0').length, 0, 'a kept variable name');
  assert.equal(fake('docs/exec-plans/x.md', 'the Teammux server').length, 0, 'history keeps its name');
  // a file that holds an allowed row still fails on a new Teammux elsewhere in it
  const config = 'pub const ROOT_NAME: &str = "teammux";\n    eprintln!("Teammux: could not start");';
  const inConfig = fake('src-tauri/src/config.rs', config);
  assert.deepEqual(inConfig, ['src-tauri/src/config.rs:2: Teammux:'], `the banner line is named, the directory constant is not: ${inConfig}`);
  const pkg = '{\n  "name": "teammux",\n  "description": "Teammux on your phone"\n}';
  assert.deepEqual(fake('package.json', pkg), ['package.json:3: Teammux'], 'the package id passes; a description in the same file does not');
  // by OCCURRENCE, not by line (ruling 196-3): an allowed reference does not carry a second one on its line
  assert.deepEqual(fake('docs/reference/install.md', 'the rename to Teammux, board #472'), [], 'the history phrase alone passes');
  assert.deepEqual(fake('docs/reference/install.md', 'the rename to Teammux, board #472; open Teammux now'), ['docs/reference/install.md:1: Teammux'], 'a displayed Teammux beside it is red');
  assert.deepEqual(fake('package.json', '  "name": "teammux", "title": "Teammux"'), ['package.json:1: Teammux'], 'the package id and a title on ONE line');
  assert.deepEqual(fake('src-tauri/src/bin/tmm.rs', 'println!("a fresh one uses teammux; welcome to Teammux")'), ['src-tauri/src/bin/tmm.rs:1: Teammux'], 'the directory word and a banner on one line');
  // the repository is github.com/maxlumo/teammax since 2026-12-07: the old address is no exception
  assert.deepEqual(fake('src/lib/app/Preferences.svelte', '<a href="https://github.com/maxlumo/teammux">github.com/maxlumo/teammux</a>'), ['src/lib/app/Preferences.svelte:1: https://github.com/maxlumo/teammux', 'src/lib/app/Preferences.svelte:1: github.com/maxlumo/teammux'], 'the old address in About');
  // a doc allowed to name the lowercase project still fails on a displayed Teammux
  assert.deepEqual(fake('docs/design-docs/features/agent-status.md', 'measured on teammux, the Teammux app'), ['docs/design-docs/features/agent-status.md:1: teammux', 'docs/design-docs/features/agent-status.md:1: Teammux']);
  // no file-wide lowercase allowance (ruling 196-4): each allowed span is its own
  assert.deepEqual(fake('docs/design-docs/features/agent-status.md', '26 such rows across token-porta, teammux and sound-factory'), [], 'the measured session names');
  assert.deepEqual(fake('docs/design-docs/features/agent-status.md', 'install the teammux app'), ['docs/design-docs/features/agent-status.md:1: teammux'], 'new lowercase product copy');
  assert.deepEqual(fake('docs/design-docs/features/agents-overview.md', 'install the teammux app'), ['docs/design-docs/features/agents-overview.md:1: teammux']);
  assert.deepEqual(fake('docs/design-docs/features/agents-overview.md', 'it prints `teammux: dsh cannot run here`'), ['docs/design-docs/features/agents-overview.md:1: teammux:'], 'the dsh line with the old word');
  // a token holding the name twice is judged per occurrence
  assert.deepEqual(fake('README.md', 'see `~/.config/teammux/Teammux-notes.txt`'), ['README.md:1: ~/.config/teammux/Teammux-notes.txt'], 'the directory part passes, the second name in the same token does not');
  assert.deepEqual(fake('docs/design-docs/features/tmm-cli.md', '14 finished windows piled up in teammux, ~20 in Teammux'), ['docs/design-docs/features/tmm-cli.md:1: Teammux']);
});

test('the check sees what it should: prose, a UI string and a banner fail; an identifier passes', () => {
  const fake = (name: string, text: string) => strays([name], () => text);
  assert.equal(fake('README.md', 'tmux-mobile connects those sessions').length, 1);
  assert.equal(fake('src/lib/core/i18n.svelte.ts', "installTitle: 'Install tmux-mobile',").length, 1);
  assert.equal(fake('src-tauri/src/server/mod.rs', 'println!("tmux-mobile server listening")').length, 1);
  assert.equal(fake('README.md', 'a token in `~/.config/tmux-mobile/config.toml`').length, 0, 'a path is an identifier');
  assert.equal(fake('README.md', 'set TMUX_MOBILE_DEV_HOST=0.0.0.0').length, 1, 'the old variable names are legacy now: only the scripts that still read them, and one sentence, may name them');
  assert.equal(fake('scripts/dev-ports.mjs', "export const DEV_HOST_ENV_LEGACY = 'TMUX_MOBILE_DEV_HOST';").length, 0);
  assert.equal(fake('docs/exec-plans/x.md', 'the tmux-mobile server').length, 0, 'history keeps its name');
  // the old DISPLAY name in every spelling a person could type
  assert.equal(fake('README.md', 'TmuxMobile connects those sessions').length, 1, 'the CamelCase product name');
  assert.equal(fake('src/lib/core/i18n.svelte.ts', "installTitle: 'Install TmuxMobile',").length, 1);
  assert.equal(fake('index.html', '<title>TmuxMobile</title>').length, 1);
  assert.equal(fake('README.md', 'a Tmux Mobile server').length, 1, 'the spaced spelling');
  assert.equal(fake('README.md', 'the tmux mobile app').length, 1, 'and in lower case');
  assert.equal(fake('README.md', 'by vokako').length, 1, 'the old owner name');
  assert.equal(fake('src-tauri/src/server/mod.rs', 'println!("tmux_mobile server")').length, 1);
  assert.equal(fake('src/lib/core/i18n.svelte.ts', 'Android Settings > Apps > TmuxMobile > Permissions').length, 1);
  assert.equal(fake('src-tauri/gen/android/app/src/main/res/xml/file_paths.xml', 'path="Download/TmuxMobile"').length, 0, 'the downloads folder is an identifier');
  // a wordmark split by inline markup reads as one word on screen (#489)
  assert.equal(fake('src/App.svelte', '<span class="brand-text">tmux<span class="brand-accent">mobile</span></span>').length, 1, 'the two-tone mark in the top bar');
  assert.equal(fake('src/lib/app/Settings.svelte', '<h2>tmux<span class="accent">mobile</span></h2>').length, 1, 'the two-tone mark on the connect card');
  assert.equal(fake('index.html', '<b>Tmux</b> <i>Mobile</i>').length, 1, 'tags around each half, spaced');
  assert.equal(fake('src/App.svelte', '<span class="brand-text">Team<span class="brand-accent">max</span></span>').length, 0, 'the new mark passes');
  // and the raw read still sees what a tag holds (reviewer P1-A on 02c8f08a)
  assert.equal(fake('src/lib/app/X.svelte', '<input placeholder="TmuxMobile">').length, 1, 'a placeholder');
  assert.equal(fake('src/lib/app/X.svelte', '<img src="/a.svg" alt="TmuxMobile">').length, 1, 'an alt text');
  assert.equal(fake('src/lib/app/X.svelte', '<button aria-label="TmuxMobile" title="TmuxMobile">').length, 2, 'an accessible name and a tooltip');
  assert.equal(fake('index.html', '<a href="https://github.com/vokako/teammux">Teammax</a>').length, 1, 'an old href behind a right label');
  assert.equal(fake('index.html', '<b>TmuxMobile</b>').length, 1, 'one occurrence, read either way, is reported once');
});

// The rows that must NOT move in a sweep (naming.md). A rename that "helpfully" reaches
// one of these passes every other test, because client and server would change together
// and agree with each other; only an old peer, an old hook entry or an old install would
// notice. So each is pinned verbatim, and phase B changes a row HERE on purpose.
test('the kept identifiers are kept verbatim (board #472)', () => {
  const has = (file: string, ...needles: string[]) => {
    const text = readFileSync(file, 'utf8');
    for (const n of needles) assert.ok(text.includes(n), `${file} must still contain ${n}`);
  };
  const labels = ['tmux-mobile-e2e', 'tmux-mobile-e2e/v2/proof', 'tmux-mobile-e2e/v2/c2s', 'tmux-mobile-e2e/v2/s2c'];
  has('src-tauri/src/server/wire.rs', ...labels.map((l) => `b"${l}"`));
  has('src/lib/core/connection.ts', ...labels.map((l) => `'${l}'`));
  has('src/lib/core/connection.fixture.ts', ...labels.map((l) => `'${l}'`));
  has('src-tauri/src/agent_notifications.rs', 'OWNER_MARKER: &str = "tmux-mobile-agent-notify"');
  has('src-tauri/src/backends/kiro.rs', 'GIT_EXCLUDE_MARK: &str = "# tmux-mobile managed kiro entries (board #207)"');
  has('src-tauri/src/backends/grok.rs', 'join("tmux-mobile.json")');
  has('src-tauri/tauri.conf.json', '"identifier": "com.tmuxmobile.dev"');
  has('src-tauri/gen/android/app/build.gradle.kts', 'namespace = "com.tmuxmobile.dev"', 'applicationId = "com.tmuxmobile.dev"');
  has('src-tauri/src/config.rs', 'pub const ROOT_NAME: &str = "teammux";', 'pub const LEGACY_ROOT_NAME: &str = "tmux-mobile";');
  has('src-tauri/src/gateway/service.rs', 'LABEL: &str = "cc.voka.tmux-mobile"', 'UNIT: &str = "tmux-mobile-gateway.service"');
  has('src-tauri/Cargo.toml', 'name = "tmux-mobile"', 'name = "tmux_mobile"');
});

test('the web app metadata says Teammax (boards #472, #196)', () => {
  const manifest = JSON.parse(readFileSync('public/manifest.webmanifest', 'utf8')) as { name: string; short_name: string };
  assert.deepEqual([manifest.name, manifest.short_name], ['Teammax', 'Teammax']);
  assert.equal((JSON.parse(readFileSync('package.json', 'utf8')) as { name: string }).name, 'teammux');
});

test('the installed-app names say Teammax and the identifiers beside them did not move (boards #472, #196)', () => {
  const conf = JSON.parse(readFileSync('src-tauri/tauri.conf.json', 'utf8')) as { productName: string; identifier: string; app: { windows: Array<{ title: string }> } };
  assert.equal(conf.productName, 'Teammax');
  assert.equal(conf.app.windows[0]!.title, 'Teammax');
  assert.equal(conf.identifier, 'com.tmuxmobile.dev', 'the bundle id is what makes a new build an upgrade (owner decision Q1)');
  const strings = readFileSync('src-tauri/gen/android/app/src/main/res/values/strings.xml', 'utf8');
  assert.match(strings, /<string name="app_name">Teammax<\/string>/u);
  assert.match(strings, /<string name="main_activity_title">Teammax<\/string>/u);
});
