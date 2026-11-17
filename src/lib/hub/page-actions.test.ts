// Board #112 (owner 2026-11-11, approved 2026-11-17 08:54; leader note 4): a project page's
// action proposes a message to an agent. The envelope is assembled from the declared text and
// the form's fields at the gesture; the refusals and the recipients are read from the FINAL
// text by the one mention parser. Expected values are literal.
import test from 'node:test';
import assert from 'node:assert/strict';
import { JSDOM } from 'jsdom';
import { agentNames } from './names.ts';
import { assemble, formFields, formLines, PAGE_ACTION_MAX } from './page-actions.ts';

const roster = [
  { name: 'composer', managed: true, team: 'band/composer' },
  { name: 'mixer', managed: true, team: 'band/mixer' },
  { name: 'lead', managed: true, team: null },
  { name: 'manual', managed: false, team: null },
];
const labels = agentNames([{ agent: 'composer', label: 'Mozart', aliases: [] }]);

test('the limit is 4000 characters (leader note 4)', () => assert.equal(PAGE_ACTION_MAX, 4000));

test('a form gives its named fields as lines, in document order, as the person left them', () => {
  const d = new JSDOM(`<form id=f>
    <input name=mix value="4"><input value="no name"><textarea name=note>louder
bass</textarea>
    <select name=take><option>1</option><option selected>2</option></select>
    <input type=checkbox name=final value=yes checked><input type=checkbox name=extra value=x>
    <input type=radio name=pick value=a><input type=radio name=pick value=b checked>
    <input type=hidden name=h value=hidden><input type=submit name=go value=Go><input name=off value=z disabled>
  </form>`).window.document;
  assert.deepEqual(formLines(d.getElementById('f') as HTMLFormElement), ['mix: 4', 'note: louder\nbass', 'take: 2', 'final: yes', 'pick: b', 'h: hidden']);
  assert.deepEqual(formLines(null), []);
  // Board #162: what a Send acknowledges is every one of those fields, an unchecked box or radio too.
  assert.deepEqual(formFields(d.getElementById('f') as HTMLFormElement).map((el) => `${el.getAttribute('name')}=${el.value}`),
    ['mix=4', 'note=louder\nbass', 'take=2', 'final=yes', 'extra=x', 'pick=a', 'pick=b', 'h=hidden']);
  assert.deepEqual(formFields(null), []);
});

test('the envelope: the declared recipient, the text, the fields; every recipient the post reaches', () => {
  assert.deepEqual(assemble('@composer approve mix 4', [], roster, labels), { ok: true, recipients: ['composer'], text: '@composer approve mix 4' });
  assert.deepEqual(assemble('@Mozart approve', ['take: 2'], roster, labels), { ok: true, recipients: ['composer'], text: '@Mozart approve\ntake: 2' }, 'a label reaches its agent');
  // A field that mentions someone reaches them too, and the dialog names them.
  assert.deepEqual(assemble('@composer approve', ['note: tell @mixer'], roster, labels), { ok: true, recipients: ['composer', 'mixer'], text: '@composer approve\nnote: tell @mixer' });
  // A team: its managed members, as the composer's team target reaches them.
  assert.deepEqual(assemble('@band start', [], roster, labels), { ok: true, recipients: ['composer', 'mixer'], text: '@composer @mixer start' });
  assert.deepEqual(assemble('@all stop', [], roster, labels), { ok: true, recipients: ['composer', 'mixer', 'lead'], text: '@all stop' });
  // Only fields: the declared text may be the recipient alone.
  assert.deepEqual(assemble('@lead', ['mix: 4'], roster, labels), { ok: true, recipients: ['lead'], text: '@lead\nmix: 4' });
});

test('refused on the assembled text, before any dialog', () => {
  const why = (declared: string, lines: string[] = []) => { const r = assemble(declared, lines, roster, labels); return r.ok ? 'ok' : `${r.why}${r.name ? `:${r.name}` : ''}`; };
  assert.equal(why('approve mix 4'), 'recipient', 'no recipient first');
  assert.equal(why('@manual go'), 'recipient:manual', 'not a managed agent');
  assert.equal(why('@stranger go'), 'recipient:stranger');
  assert.equal(why('@human go'), 'recipient:human', 'the person is not an agent to send to');
  assert.equal(why('@lead /model x'), 'slash');
  assert.equal(why('@lead', ['cmd: /clear']), 'ok', 'only a text that BEGINS with / is a command');
  assert.equal(why('@lead'), 'empty');
  assert.equal(why('@lead   ', ['']), 'empty');
  assert.equal(why('@lead go', ['note: and @stranger']), 'beyond:stranger', 'a field cannot reach someone the composer cannot address');
  assert.equal(why('@lead go', ['cc: @manual']), 'beyond:manual');
  assert.equal(why('@lead go', ['mail: me@bob.dev']), 'ok', 'an email address names nobody');
  assert.equal(why('@lead go', ['who: @human']), 'ok', 'naming the person is not a recipient');
  assert.equal(why('@lead ' + 'x'.repeat(PAGE_ACTION_MAX)), 'long');
  // Round 3 (reviewer R3): a direction-control character would make the confirm READ differently
  // from the bytes sent: refused, never stripped, in the declared text or a field's value.
  assert.equal(why('@lead approve \u202Eexim'), 'bidi', 'in the declared text');
  assert.equal(why('@lead go', ['note: a\u2066b\u2069']), 'bidi', 'in a field value');
  assert.equal(why('@lead go \u200F'), 'ok', 'a plain direction MARK reorders nothing and stays');
  assert.equal(why('@lead ' + 'x'.repeat(PAGE_ACTION_MAX - 6)), 'ok', 'exactly the limit goes');
  assert.equal(why('@lead ' + '字'.repeat(PAGE_ACTION_MAX - 6)), 'ok', 'characters, not bytes');
});
