// Board #112 (leader notes 4 (3) and 15 (F3)): typed fields are kept as each control's WHOLE state
// in fieldSnapshot's one representation and written back exactly, control by control, onto the
// control with the same name; a table over the control kinds. Values are literal.
import test from 'node:test';
import assert from 'node:assert/strict';
import { JSDOM } from 'jsdom';
import { pageFields, pageFieldsKey } from './page-fields.ts';
import { fieldNames, fieldSnapshot, writeSnapshot } from './project-page.ts';

const PAGE = '<input name=a value=x><input value=nameless><textarea name=b></textarea><input type=radio name=r value=1><input type=radio name=r value=2>'
  + '<input type=checkbox name=c value=y><select name=s><option>p</option><option>q</option></select>'
  + '<select name=m multiple><option value=a>A</option><option value=b>B</option><option value=c>C</option></select>'
  + '<input type=range name=v min=0 max=10 value=5><input type=color name=col value="#000000"><input type=hidden name=h value=z><button name=go>go</button>';

test('every control kind comes back exactly: text, unnamed, textarea, radio, box, select, a MULTIPLE select, range, colour', () => {
  const one = new JSDOM(PAGE).window.document;
  (one.querySelector('[name=a]') as HTMLInputElement).value = 'typed';
  (one.querySelector('input:not([name])') as HTMLInputElement).value = 'also typed';
  (one.querySelector('[name=b]') as HTMLTextAreaElement).value = 'two\nlines';
  (one.querySelector('[name=r][value="2"]') as HTMLInputElement).checked = true;
  (one.querySelector('[name=c]') as HTMLInputElement).checked = true;
  (one.querySelector('[name=s]') as HTMLSelectElement).value = 'q';
  const m = one.querySelector('[name=m]') as HTMLSelectElement;
  m.options[0]!.selected = true; m.options[2]!.selected = true;
  (one.querySelector('[name=v]') as HTMLInputElement).value = '8';
  (one.querySelector('[name=col]') as HTMLInputElement).value = '#ff0000';
  const states = fieldSnapshot(one), names = fieldNames(one);
  const two = new JSDOM(PAGE).window.document;
  assert.equal(writeSnapshot(two, states, names), 10, 'every control but the hidden input and the button');
  assert.deepEqual(fieldSnapshot(two), states);
  assert.deepEqual([...(two.querySelector('[name=m]') as HTMLSelectElement).selectedOptions].map((o) => o.value), ['a', 'c'], 'every selected option (validator F3)');
  assert.equal((two.querySelector('input:not([name])') as HTMLInputElement).value, 'also typed');
});

test('a control whose name is not the one kept beside its state is left alone', () => {
  const one = new JSDOM('<input name=a value=x><input name=b value=y>').window.document;
  (one.querySelector('[name=a]') as HTMLInputElement).value = 'A';
  const two = new JSDOM('<input name=z value=x><input name=b value=y>').window.document;
  assert.equal(writeSnapshot(two, fieldSnapshot(one), fieldNames(one)), 1);
  assert.equal((two.querySelector('[name=z]') as HTMLInputElement).value, 'x');
});

test('one record per host, server and project', () => {
  const tab = pageFieldsKey('tab', 's1', 'p'), drawer = pageFieldsKey('drawer', 's1', 'p'), other = pageFieldsKey('tab', 's2', 'p');
  assert.equal(new Set([tab, drawer, other]).size, 3);
  pageFields.set(tab, { rev: 3, names: [], states: [] });
  assert.deepEqual(pageFields.get(tab), { rev: 3, names: [], states: [] });
  assert.equal(pageFields.get(drawer), undefined);
  pageFields.delete(tab);
  assert.equal(pageFields.get(tab), undefined);
});
