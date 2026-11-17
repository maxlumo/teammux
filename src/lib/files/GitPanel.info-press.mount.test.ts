// Board #125 (F3): a changed file's hover card (what its status code means) reaches a finger by a
// long-press: the card alone in App's one popup, and the row's tap (open its diff) does not fire.
import test from 'node:test';
import assert from 'node:assert/strict';
import { compileMount } from '../test/mount.ts';
import { coarse, holdAndRelease, popupText } from '../test/press.ts';

const compiled = compileMount(new URL('./GitPanel.test.svelte', import.meta.url), [new URL('../core/ws.ts', import.meta.url)], { serverScope: true, hoverCard: true });
const ok = (stdout = '') => ({ code: 0, stdout, stderr: '' });

test('a long-pressed git file shows what its status means, alone, and its diff is not opened (#125)', async (context) => {
  const diffs: string[][] = [];
  const app = await (await compiled).mount(context, {
    props: { cwd: '/repo', onOpenFile() {}, onClose() {} },
    setup: coarse((w) => w.localStorage.setItem('tmux_locale', 'en')),
    modules: [{ gitCmd: (subcmd: string, args: string[]) => {
      if (subcmd === 'rev-parse') return Promise.resolve(ok('/repo\n'));
      if (subcmd === 'branch') return Promise.resolve(ok('main\n'));
      if (subcmd === 'status') return Promise.resolve(ok(' M first.txt\n'));
      if (subcmd === 'log') return Promise.resolve(ok(''));
      if (subcmd === 'diff' && !args.includes('--numstat')) diffs.push(args);
      return Promise.resolve(ok(''));
    } }],
  });
  try {
    for (let i = 0; i < 8 && !app.document.querySelector('.git-file'); i++) await app.flush();
    const p = popupText(await holdAndRelease(app, app.document.querySelector('.git-file')!));
    assert.deepEqual(p, { who: 'first.txt', info: 'Status modified, unstaged', solo: true, items: 0, role: 'dialog', name: 'first.txt' });
    assert.deepEqual(diffs, [], 'the row\u2019s tap (its diff) did not fire');
  } finally { await app.close(); }
});
