// Board #257 (round 3, after validator-2's note 59 and the reviewer's read of 4216b0c3): a person's act on a pending
// post's draft is recorded AT THE GESTURE (ruling 257-9). One forgotten door (the Reply, the readline keys) let a
// showing put an old draft back over the person's own change, so the doors are a COUNTED TABLE: every write of the
// composer's text, its quote and its attachments in Hub.svelte and Composer.svelte is named here, the PERSON'S (its
// function marks the edit: `pendingEdited = true` or `onedit()`) or the APP'S (with why). An unlisted write fails.
// Doors that write through the textarea itself (typing, paste, drop, IME and voice input) reach the Composer's
// `oninput={onedit}`, pinned below.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';

type Who = { who: 'person' } | { who: 'app'; why: string };
/** `file:function:target` → how many writes there are, and whose. */
const TABLE: Record<string, [number, Who]> = {
  'Hub.svelte:selectProject:composerText': [1, { who: 'app', why: 'a room change shows the room\'s stored draft' }],
  'Hub.svelte:selectProject:replyTo': [1, { who: 'app', why: 'a quote belongs to the room it was taken in' }],
  'Hub.svelte:send:composerText': [4, { who: 'app', why: 'a send empties the composer, and its failure puts the draft back' }],
  'Hub.svelte:send:stager.pending': [2, { who: 'app', why: 'a send detaches the attachments, and its failure puts them back' }],
  'Hub.svelte:send:replyTo': [2, { who: 'app', why: 'a send takes the quote, and its failure puts it back' }],
  'Hub.svelte:clearReply:replyTo': [1, { who: 'person' }],
  'Hub.svelte:applyPending:composerText': [1, { who: 'app', why: 'a confirmed post empties it, a pending post is put back' }],
  'Hub.svelte:applyPending:stager.pending': [1, { who: 'app', why: 'a confirmed post empties it, a pending post is put back' }],
  'Hub.svelte:applyPending:replyTo': [1, { who: 'app', why: 'a confirmed post empties it, a pending post is put back' }],
  'Hub.svelte:setText:composerText': [1, { who: 'app', why: 'the stager writes an attachment\'s token at the caret; the person\'s stage is marked at stageFiles' }],
  'Hub.svelte:append:composerText': [1, { who: 'person' }],
  'Hub.svelte:replyToMessage:replyTo': [1, { who: 'person' }],
  'Composer.svelte:acceptCompletion:composerText': [1, { who: 'person' }],
  'Composer.svelte:onComposerKey:composerText': [1, { who: 'person' }],
};
const TARGET = /\b(composerText|replyTo|stager\.pending)\s*=(?!=)/gu;
const FN = [/(?:async\s+)?function\s+(\w+)\s*\(/u, /^\s*(?!(?:if|for|while|switch|catch|else)\b)(\w+)\s*\([^)]*\)\s*\{\s*$/u, /\b(\w+)\s*:\s*\([^)]*\)\s*=>/u, /(?:const|let)\s+(\w+)\s*=\s*(?:async\s*)?\(/u];
const MARK = /pendingEdited = true|onedit\(\)/u;

/** Every write in a component's script, as `file:function:target`, with its function's text. Declarations and the
 * `$props()` defaults are not writes. */
export function writes(file: string, source: string) {
  const lines = source.slice(0, source.indexOf('</script>')).split('\n');
  // The `let { … } = $props();` block: its defaults are not writes.
  const propsEnd = lines.findIndex((l) => /\}\s*=\s*\$props\(\)/u.test(l));
  const propsStart = propsEnd < 0 ? -1 : lines.slice(0, propsEnd).map((l, i) => [l, i] as const).filter(([l]) => /^\s*let \{\s*$/u.test(l)).pop()?.[1] ?? -1;
  const found: { key: string; body: string }[] = [];
  lines.forEach((line, i) => {
    const text = line.trim();
    if (text.startsWith('//') || text.startsWith('*') || /^\s*(let|const)\s/u.test(line) && /\$state\(/u.test(line)) return;
    if (propsStart >= 0 && i >= propsStart && i <= propsEnd) return;
    const hits = [...line.matchAll(TARGET)];
    if (!hits.length) return;
    let at = i;
    let name = '?';
    for (; at >= 0; at--) { const hit = FN.map((re) => re.exec(lines[at]!)).find(Boolean); if (hit) { name = hit[1]!; break; } }
    let end = lines.length;
    for (let j = i + 1; j < lines.length; j++) if (FN.some((re) => re.test(lines[j]!))) { end = j; break; }
    for (const m of hits) found.push({ key: `${file}:${name}:${m[1]}`, body: lines.slice(Math.max(at, 0), end).join('\n') });
  });
  return found;
}

const read = (f: string) => readFileSync(new URL(`./${f}`, import.meta.url), 'utf8');

test('every write of the composer\'s text, quote and attachments is named the person\'s or the app\'s; the person\'s mark the edit (#257, round 3)', () => {
  const all = ['Hub.svelte', 'Composer.svelte'].flatMap((f) => writes(f, read(f)));
  const counted: Record<string, number> = {};
  for (const w of all) counted[w.key] = (counted[w.key] ?? 0) + 1;
  assert.deepEqual(Object.fromEntries(Object.entries(counted).sort()), Object.fromEntries(Object.entries(TABLE).map(([k, [n]]) => [k, n]).sort()),
    'a new write of the draft is a diff of this table: name it the person\'s (and mark the edit) or the app\'s, with why');
  for (const w of all) if (TABLE[w.key]?.[1].who === 'person') assert.match(w.body, MARK, `${w.key} is the person's: its function marks the edit`);
});

test('the textarea\'s own doors (typing, paste, drop, IME, voice) mark the edit through its input event (#257, round 3)', () => {
  assert.match(read('Composer.svelte'), /<textarea class="c-input"[^>]*\n\s*oninput=\{onedit\}/u);
});

test('the table\'s scan sees a planted write and its function (#257, its control)', () => {
  const planted = '<script>\n  function sneaky() {\n    replyTo = null;\n  }\n  const ok = () => {\n    composerText = "";\n  };\n</script>\n';
  assert.deepEqual(writes('X.svelte', planted).map((w) => w.key), ['X.svelte:sneaky:replyTo', 'X.svelte:ok:composerText']);
});
