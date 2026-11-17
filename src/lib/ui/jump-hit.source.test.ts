// The ONE jump-landing mark (board #322; shared with Files by board #151): one rule, in app.css,
// with one duration (ui/motion.ts JUMP_HIT_MS) that every host uses. A second copy would drift.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readdir, readFile } from 'node:fs/promises';

const SRC = new URL('../../', import.meta.url);
async function sources(dir: URL): Promise<URL[]> {
  const out: URL[] = [];
  for (const e of await readdir(dir, { withFileTypes: true })) {
    const u = new URL(e.name + (e.isDirectory() ? '/' : ''), dir);
    if (e.isDirectory()) out.push(...await sources(u));
    else if (/\.(svelte|css)$/u.test(e.name)) out.push(u);
  }
  return out;
}

test('the jump mark is ONE rule, in app.css, and its hosts use the one duration', async () => {
  const rules: string[] = [];
  for (const f of await sources(SRC)) {
    const text = await readFile(f, 'utf8');
    for (const m of text.matchAll(/(?:^|[\s,}>])(?::global\()?\.jump-hit\)?\s*\{/gmu)) rules.push(f.pathname.slice(SRC.pathname.length) + '@' + m.index);
  }
  assert.equal(rules.length, 1, `one rule: ${rules.join(', ')}`);
  assert.match(rules[0]!, /^app\.css@/u);
  const app = await readFile(new URL('app.css', SRC), 'utf8');
  assert.match(app, /\.jump-hit \{ box-shadow: 0 0 0 2px var\(--accent-ink\); border-radius: var\(--ui-radius-control\); \}/u, 'the look, unchanged from Feed.svelte\'s rule');
  for (const host of ['lib/hub/Feed.svelte', 'lib/files/Files.svelte']) {
    const text = await readFile(new URL(host, SRC), 'utf8');
    assert.match(text, /JUMP_HIT_MS/u, `${host} times the mark with JUMP_HIT_MS`);
    assert.doesNotMatch(text, /setTimeout\([^)]*(?:hitId|markPath) = ''[^)]*\),\s*\d+\)/u, `${host} has no literal duration for it`);
  }
});
