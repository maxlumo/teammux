import test from 'node:test';
import assert from 'node:assert/strict';
import { compileMount } from '../test/mount.ts';

// ui/ThemeOption (board #189): a theme option is SHOWN, not named. One radiogroup of
// preview cards, the WAI-ARIA radio pattern: one tab stop, arrows/Home/End move the choice.
const compiled = compileMount(new URL('./ThemeOption.svelte', import.meta.url), []);
const dark = { theme: 'dark', style: 'brand', accent: 'cyan' };
const light = { theme: 'light', style: 'brand', accent: 'cyan' };
const options = [
  { value: 'system', label: 'Auto', looks: [light, dark] },
  { value: 'light', label: 'Light', looks: [light] },
  { value: 'dark', label: 'Dark', looks: [dark] },
];

test('a radiogroup of cards: one checked, one tab stop, a click chooses', async (context) => {
  const changes: string[] = [];
  const app = await (await compiled).mount(context, {
    props: { options, value: 'light', ariaLabel: 'Theme', onchange: (v: string) => changes.push(v) }, modules: [],
  });
  try {
    const group = app.document.querySelector('[role=radiogroup]');
    assert.equal(group?.getAttribute('aria-label'), 'Theme');
    const radios = [...app.document.querySelectorAll<HTMLElement>('[role=radio]')];
    assert.deepEqual(radios.map((r) => r.getAttribute('aria-checked')), ['false', 'true', 'false']);
    assert.deepEqual(radios.map((r) => r.tabIndex), [-1, 0, -1], 'only the checked card is a tab stop');
    assert.deepEqual(radios.map((r) => r.textContent?.trim()), ['Auto', 'Light', 'Dark'], 'the label names the card');
    radios[2]!.click();
    assert.deepEqual(changes, ['dark']);
  } finally { await app.close(); }
});

test('arrows, Home and End move the choice and the focus, wrapping at the ends', async (context) => {
  const changes: string[] = [];
  const app = await (await compiled).mount(context, {
    props: { options, value: 'dark', ariaLabel: 'Theme', onchange: (v: string) => changes.push(v) }, modules: [],
  });
  try {
    const radios = () => [...app.document.querySelectorAll<HTMLElement>('[role=radio]')];
    // The parent owns the value: it takes each choice, as Preferences does.
    const press = async (key: string) => {
      const ev = new app.window.KeyboardEvent('keydown', { key, bubbles: true, cancelable: true });
      app.document.activeElement!.dispatchEvent(ev);
      if (ev.defaultPrevented) await app.setProps({ value: changes.at(-1) });
      return ev.defaultPrevented;
    };
    radios()[2]!.focus();
    assert.equal(await press('ArrowRight'), true, 'an arrow is consumed (no page scroll)');
    assert.equal(app.document.activeElement, radios()[0], 'ArrowRight on the last wraps to the first');
    await press('ArrowLeft');
    assert.equal(app.document.activeElement, radios()[2], 'ArrowLeft on the first wraps to the last');
    await press('ArrowUp');
    assert.equal(app.document.activeElement, radios()[1]);
    await press('ArrowDown');
    assert.equal(app.document.activeElement, radios()[2]);
    await press('Home');
    assert.equal(app.document.activeElement, radios()[0]);
    await press('End');
    assert.equal(app.document.activeElement, radios()[2]);
    assert.deepEqual(changes, ['system', 'dark', 'light', 'dark', 'system', 'dark'], 'the selection follows the focus');
    assert.deepEqual(radios().map((r) => r.tabIndex), [-1, -1, 0], 'the tab stop moved with the choice');
    assert.equal(await press('a'), false, 'another key is left alone');
  } finally { await app.close(); }
});

test('each card wears the look it stands for; brand and cyan set no attribute, as theme.ts does', async (context) => {
  const app = await (await compiled).mount(context, {
    props: {
      options: [
        { value: 'system', label: 'Auto', looks: [light, dark] },
        { value: 'paper', label: 'Paper', looks: [{ theme: 'light', style: 'paper', accent: 'violet' }] },
      ],
      value: 'paper', ariaLabel: 'Style', onchange: () => {},
    }, modules: [],
  });
  try {
    const looks = (i: number) => [...app.document.querySelectorAll('[role=radio]')[i]!.querySelectorAll('.theme-look')]
      .map((l) => [l.getAttribute('data-theme'), l.getAttribute('data-style'), l.getAttribute('data-accent')]);
    assert.deepEqual(looks(0), [['light', null, null], ['dark', null, null]], 'Auto is split light | dark');
    assert.deepEqual(looks(1), [['light', 'paper', 'violet']]);
    assert.equal(app.document.querySelector('.mini')?.getAttribute('aria-hidden'), 'true', 'the miniature is decoration');
  } finally { await app.close(); }
});

test('four cards are two balanced rows, so a group that wraps makes 2 × 2, never 3 + 1 (ruling 189-3)', async (context) => {
  const look = { theme: 'dark', style: 'brand', accent: 'cyan' };
  const four = ['cyan', 'blue', 'violet', 'magenta'].map((v) => ({ value: v, label: v, looks: [look] }));
  for (const [opts, shape] of [[four, [2, 2]], [options, [3]], [four.slice(0, 2), [2]]] as const) {
    const app = await (await compiled).mount(context, { props: { options: opts, value: opts[0]!.value, ariaLabel: 'G', onchange: () => {} }, modules: [] });
    try {
      assert.deepEqual([...app.document.querySelectorAll('.theme-row')].map((r) => r.querySelectorAll('[role=radio]').length), shape, `${opts.length} options`);
      assert.equal(app.document.querySelector('.theme-options')!.getAttribute('style'), `--n: ${opts.length};`, 'the one-row width is computed from the count');
    } finally { await app.close(); }
  }
});
