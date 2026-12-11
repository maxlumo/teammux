// Board #265, ruling 265-1 (3): the gateway keeps `fs_download` (one whole file in one frame) for apps older than
// #265, and THIS app has no caller of it: every file's bytes take core/file-bytes.ts (the door, or pieces within the
// frame bound). The row counts the callers at zero, so a new one is a diff someone reads. A control proves the
// pattern finds the old spelling.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile, readdir } from 'node:fs/promises';

const SRC = new URL('../../', import.meta.url);

async function walk(dir: URL): Promise<URL[]> {
  const out: URL[] = [];
  for (const e of await readdir(dir, { withFileTypes: true })) {
    const u = new URL(e.name + (e.isDirectory() ? '/' : ''), dir);
    if (e.isDirectory()) out.push(...await walk(u));
    else if (/\.(ts|js|svelte)$/u.test(e.name) && !/\.test\.|test-fixture|\.render\.ts$/u.test(e.name)) out.push(u);
  }
  return out;
}

/** A call of the whole-file socket read: the RPC's name as a literal, or the old API name as an identifier. */
const WHOLE = /['"`]fs_download['"`]|\bfsDownload\b(?!Http|Url|Range)/gu;

test('this app has no caller of the whole-file socket read (fs_download); file bytes go through core/file-bytes.ts', async () => {
  const hits: string[] = [];
  for (const u of await walk(SRC)) {
    const text = await readFile(u, 'utf8');
    for (const m of text.matchAll(WHOLE)) hits.push(`${u.pathname.split('/src/')[1]}: ${m[0]}`);
  }
  assert.deepEqual(hits, [], 'callers of fs_download');
  // The control: main's spellings are found.
  assert.equal(`const fsDownload = (path) => call('fs_download', { path }, 60000);`.match(WHOLE)?.length, 2);
  assert.equal(`fsDownloadHttp(path); call('fs_download_url'); call('fs_download_range')`.match(WHOLE), null);
  // The NAME wherever it appears, not only its call (reviewer, note 21): passed as a value, destructured, exported.
  for (const passed of ['    download: fsDownload,', 'const { fsDownload, fsDownloadHttp } = scope.runtime.api;', '  fsDownload: \'read\', fsDownloadUrl: \'read\',']) {
    assert.equal(passed.match(WHOLE)?.length, 1, passed);
  }
});

test('the preview\'s ceiling is the gateway\'s one figure (fs.rs MAX_READ_SIZE)', async () => {
  const { CEILING } = await import('./file-bytes.ts');
  const rust = await readFile(new URL('../../../src-tauri/src/fs.rs', import.meta.url), 'utf8');
  const m = /const MAX_READ_SIZE: u64 = (\d+) \* (\d+) \* (\d+);/u.exec(rust);
  assert.ok(m, 'MAX_READ_SIZE is spelled a * b * c');
  assert.equal(CEILING, Number(m![1]) * Number(m![2]) * Number(m![3]));
});

test('the app\'s piece is the gateway\'s one figure (fs.rs PIECE_MAX): a change on one side would refuse every pieced read', async () => {
  const { PIECE } = await import('./file-bytes.ts');
  const rust = await readFile(new URL('../../../src-tauri/src/fs.rs', import.meta.url), 'utf8');
  const m = /pub const PIECE_MAX: u64 = ([\d_]+);/u.exec(rust);
  assert.ok(m, 'PIECE_MAX is spelled as one literal');
  assert.equal(PIECE, Number(m![1]!.replaceAll('_', '')));
});

/** A call of the one function's api by a consumer: the call with its arguments (one level of parentheses inside);
 * a declaration (`name(…): Type`) is not a call. */
const CALL = /\b(?:filePreview|filePieces|context\.download|previewBytes|readPieces)\((?:[^()]|\([^()]*\))*\)(?!\s*:)/gu;
const consumerCalls = (file: string, text: string) => [...text.matchAll(CALL)].map((m) => `${file}: ${m[0]}`);
/** A call that passes no lifetime of its own: one argument (the default), or a predicate that is constant true. */
const lifetimeless = (call: string) => !/\(\s*[^,]+,/u.test(call.slice(call.indexOf('('))) || /,\s*\(\)\s*=>\s*\(?\s*true\s*\)?\s*[,)]/u.test(call);

test('every caller of a file\'s bytes passes its OWN lifetime, named here (#265, ruling 265-5; reviewer note 73)', async () => {
  // The table is the review: each call and the fact that ends it. A constant `() => true` would be a visible row.
  const expected = [
    // A preview's open: the file token, moved by another open, the list, a directory change and Files' teardown.
    'files/Files.svelte: filePreview(path, () => fileNav.isCurrentFile(my))',
    'files/Files.svelte: filePreview(path, () => fileNav.isCurrentFile(my))',
    // The Refresh: the same file still shown, while Files is alive.
    'files/Files.svelte: filePreview(file.path, () => alive && currentFile === file)',
    // Markdown's pictures: the render's file still shown, while the renderers are not disposed (Files' teardown).
    'files/file-preview.ts: context.download(fullPath, wanted)',
    // The save's fallback (Files' save and the viewer's download share it): not cancelled (Cancel, suspend, release).
    'files/save-file.ts: filePieces(path, () => !control.signal.aborted)',
  ];
  const hits: string[] = [];
  for (const u of await walk(SRC)) {
    const rel = u.pathname.split('/src/lib/')[1]!;
    if (rel === 'core/file-bytes.ts' || rel === 'core/ws-api.ts') continue; // the function and its binding, not consumers
    hits.push(...consumerCalls(rel, await readFile(u, 'utf8')));
  }
  assert.deepEqual(hits, expected);
  const preview = await readFile(new URL('../files/file-preview.ts', import.meta.url), 'utf8');
  assert.match(preview, /const wanted = \(\) => !disposed && context\.currentFile === file;/u, 'Markdown\'s lifetime');
  const files = await readFile(new URL('../files/Files.svelte', import.meta.url), 'utf8');
  assert.match(files, /\$effect\(\(\) => \(\) => \{[^\n]*fileNav\.nextFile\(\); \}\);/u, 'Files\' teardown retires the file token');
  // No call goes without a lifetime or passes a constant (note 80): a missing argument, a default or `() => true`.
  assert.deepEqual(hits.filter(lifetimeless), [], 'calls without a lifetime of their own');
  // The controls: each such call is found by name, and the table's own calls are not.
  assert.deepEqual(consumerCalls('x', 'filePieces(path); filePreview(p, () => true); readPieces(d, p, () => (true))').filter(lifetimeless),
    ['x: filePieces(path)', 'x: filePreview(p, () => true)', 'x: readPieces(d, p, () => (true))']);
  assert.deepEqual(expected.filter(lifetimeless), []);
});
