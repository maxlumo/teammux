import test from 'node:test';
import assert from 'node:assert/strict';

// Board #148 (rulings 13, 16, 19): ONE working copy per editor, in the server's state. Unit shim for
// a .svelte.ts module (testing.md): `$state` is the identity, so the records are read as plain values.
(globalThis as any).$state = (v: unknown) => v;
const { createBoardDrafts } = await import('./board-drafts.svelte.ts');

const base = { title: 'Keep this issue', body: 'Body', status: 'todo', assignee: '' };
const img = (n: number) => ({ key: `k${n}`, path: `/w/.tmm/uploads/${n}.webp`, kind: 'image' as const, name: `${n}.webp`, n, thumb: `blob:${n}` });
function store() { const revoked: string[] = []; return { d: createBoardDrafts((u: string) => revoked.push(u)), revoked }; }

test('every edit goes through its part and bumps that part\'s revision only', () => {
  const { d } = store();
  d.editIssue('p', 1, base, 'edit', (r) => { r.draft.title = 'Edited'; });
  d.editIssue('p', 1, base, 'note', (r) => { r.note = 'A note'; });
  d.editIssue('p', 1, base, 'note', (r) => { r.agreement = true; });
  const r = d.peekIssue('p', 1)!;
  assert.deepEqual([r.draft.title, r.base.title, r.editRev, r.noteRev], ['Edited', 'Keep this issue', 1, 2]);
  d.editNew('p', (n) => { n.title = 'New'; });
  assert.deepEqual([d.peekNew('p')!.title, d.peekNew('p')!.rev, d.dirtyNew('p'), d.dirtyIssue('p', 1)], ['New', 1, true, true]);
});

test('a Save resets the edit only while it is what was sent; the base moves to the saved text either way', () => {
  const { d, revoked } = store();
  d.editIssue('p', 1, base, 'edit', (r) => { r.draft.title = 'Sent'; r.bodyImages = [img(1)]; });
  const sent = d.sentIssue('p', 1, 'edit');
  d.saved('p', 1, { title: 'Sent' }, sent);
  assert.deepEqual([d.peekIssue('p', 1)!.draft.title, d.peekIssue('p', 1)!.base.title, d.peekIssue('p', 1)!.bodyImages, revoked], ['Sent', 'Sent', [], ['blob:1']]);
  d.editIssue('p', 1, base, 'edit', (r) => { r.draft.title = 'Sent again'; });
  const sent2 = d.sentIssue('p', 1, 'edit');
  d.editIssue('p', 1, base, 'edit', (r) => { r.draft.body = 'typed after the send'; });
  d.saved('p', 1, { title: 'Sent again' }, sent2);
  const r = d.peekIssue('p', 1)!;
  assert.deepEqual([r.base.title, r.draft.title, r.draft.body], ['Sent again', 'Sent again', 'typed after the send'], 'the newer work stays, on the moved base');
});

test('a note post and a Create clear only what they sent (an agreement or an image after the send stays)', () => {
  const { d } = store();
  d.editIssue('p', 1, base, 'note', (r) => { r.note = 'Sent note'; });
  const sent = d.sentIssue('p', 1, 'note');
  d.editIssue('p', 1, base, 'note', (r) => { r.agreement = true; });
  d.posted('p', 1, sent);
  assert.deepEqual([d.peekIssue('p', 1)!.note, d.peekIssue('p', 1)!.agreement], ['Sent note', true], 'newer intent: nothing cleared');
  d.posted('p', 1, d.sentIssue('p', 1, 'note'));
  assert.deepEqual([d.peekIssue('p', 1)!.note, d.peekIssue('p', 1)!.agreement], ['', false]);
  d.editNew('p', (n) => { n.title = 'Created'; });
  d.editNew('p', (n) => { n.body = 'typed after the send'; });
  d.created('p', { ...d.sentNew('p')!, rev: d.sentNew('p')!.rev - 1 });
  assert.equal(d.peekNew('p')!.body, 'typed after the send', 'newer text stays');
  const sentNew = d.sentNew('p');
  d.created('p', sentNew);
  assert.deepEqual([d.peekNew('p'), d.dirtyNew('p')], [undefined, false], 'created: the form\'s record goes');
});

test('a record made later under the same key is ANOTHER record: an old send never touches it (ruling 29)', () => {
  const { d } = store();
  d.editNew('p', (n) => { n.title = 'A'; });
  const a = d.sentNew('p')!;
  d.discardNew('p');
  d.editNew('p', (n) => { n.title = 'B'; });
  assert.equal(d.sentNew('p')!.rev, a.rev, 'the same revision number on the new record');
  d.created('p', a);
  assert.equal(d.peekNew('p')!.title, 'B', 'the late Create of A does not clear B');
  for (const name of ['constructor', '__proto__', 'toString']) {
    d.editNew(name, (n) => { n.title = name; });
    assert.equal(d.peekNew(name)!.title, name, `a project named ${name} is a project`);
  }
});

test('the base moves only forward, by the server\'s updated_at: an older answer is dropped, whoever asked', () => {
  const { d } = store();
  d.observe('p', 1, base, 100);
  d.editIssue('p', 1, base, 'edit', (r) => { r.draft.title = 'Mine'; });
  d.saved('p', 1, { body: 'Saved body' }, { ...d.sentIssue('p', 1, 'edit')!, rev: -1 });
  d.observe('p', 1, { ...base, body: 'Stale server body' }, 100);
  let r = d.peekIssue('p', 1)!;
  assert.deepEqual([r.base.body, r.draft.body, r.draft.title], ['Saved body', 'Saved body', 'Mine'], 'a read begun before the save (pre-save time) does not undo it');
  d.observe('p', 1, { ...base, body: 'Saved body', status: 'doing' }, 101);
  d.observe('p', 1, { ...base, body: 'Older' }, 99);
  r = d.peekIssue('p', 1)!;
  assert.deepEqual([r.base.body, r.base.status, r.draft.status], ['Saved body', 'doing', 'doing'], 'the newer answer moves it; an older one answered later is dropped; an untouched field follows');
});

test('a Discard resets in place; a delete removes the record; clean records are not pruned', () => {
  const { d } = store();
  d.editIssue('p', 1, base, 'edit', (r) => { r.draft.title = 'Edited'; });
  const r = d.peekIssue('p', 1)!;
  d.discardIssue('p', 1);
  assert.equal(d.peekIssue('p', 1), r, 'the same object');
  assert.deepEqual([r.draft.title, d.dirtyIssue('p', 1)], ['Keep this issue', false], 'clean, and kept');
  d.deleted('p', 1);
  assert.equal(d.peekIssue('p', 1), undefined);
  d.editIssue('p', 1, base, 'edit', (x) => { x.draft.title = 'late typing'; });
  d.observe('p', 1, base, 200);
  assert.deepEqual([d.peekIssue('p', 1), d.isGone('p', 1)], [undefined, true], 'nothing recreates a deleted issue\'s record');
});

test('a staged target writes its list and its text through the part, and removing an entry revokes its thumbnail', () => {
  const { d, revoked } = store();
  const t = d.newTarget('p');
  t.update((l) => [...l, img(1)]);
  t.setText('See [img:1]');
  assert.deepEqual([d.peekNew('p')!.images.length, d.peekNew('p')!.body, d.peekNew('p')!.rev], [1, 'See [img:1]', 2]);
  t.update(() => []);
  assert.deepEqual(revoked, ['blob:1']);
  const b = d.issueTarget('p', 1, base, 'note');
  b.setText('noted');
  assert.deepEqual([d.peekIssue('p', 1)!.note, d.peekIssue('p', 1)!.noteRev, d.peekIssue('p', 1)!.editRev], ['noted', 1, 0]);
});

test('each host remembers the editor it had open, per project', () => {
  const { d } = store();
  d.setOpen('drawer', 'p', 'new');
  d.setOpen('tab', 'p', 1);
  assert.deepEqual([d.openIn('drawer', 'p'), d.openIn('tab', 'p'), d.openIn('drawer', 'q')], ['new', 1, null]);
});
