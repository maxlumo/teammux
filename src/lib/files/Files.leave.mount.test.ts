// Board #265 (validator note 70): a Files page that is DESTROYED has left its previews. A picture's read whose piece
// is answered after the page unmounted asks for no further piece, for the open and for the Refresh alike.
import test from 'node:test';
import assert from 'node:assert/strict';
import { compileMount } from '../test/mount.ts';
import { createLane, PIECE, previewBytes } from '../core/file-bytes.ts';

const compiled = compileMount(new URL('./Files.test.svelte', import.meta.url), [new URL('../core/ws.ts', import.meta.url)], { serverScope: true });
type App = Awaited<ReturnType<Awaited<typeof compiled>['mount']>>;
async function settle(app: App) { for (let i = 0; i < 10; i++) await app.flush(); }

const path = '/fixture/owned.png', size = PIECE + 1;
const piece = (offset: number) => ({ data: Buffer.alloc(offset ? 1 : PIECE, 65).toString('base64'), revision: 'v', name: 'owned.png', size, offset });

/** A gateway that holds the first piece of the next read once `hold` is on, until the test releases it. */
function gateway(holding: boolean) {
  let hold = holding, release!: () => void, started!: () => void, left = false;
  const heldOut = new Promise<void>((ok) => { started = ok; });
  const asked: { offset: number; left: boolean }[] = [];
  const deps = {
    lane: createLane(), isSealed: () => true, doorUrl: async () => ({ url: 'http://127.0.0.1/unused' }),
    range: (_p: string, offset: number) => {
      asked.push({ offset, left });
      if (offset === 0 && hold) { hold = false; started(); return new Promise<ReturnType<typeof piece>>((ok) => { release = () => ok(piece(0)); }); }
      return Promise.resolve(piece(offset));
    },
  };
  const rpc = {
    fsCwd: async () => ({ path: '/fixture' }),
    fsList: async () => ({ path: '/fixture', entries: [{ name: 'owned.png', path, type: 'file', size }] }),
    fsStat: async () => ({ path, is_text: false, writable: true, readable: true, size, mime_hint: 'image/png' }),
    getBookmarks: async () => ({ bookmarks: [] }), getPrefs: async () => ({}),
    gitCmd: async () => ({ code: 0, stdout: '.git' }), projectList: async () => ({ projects: [] }),
    getCaps: () => [], whenCaps: async () => [], saveBookmarks: async () => ({}), setPref: async () => ({}),
    filePreview: (p: string, wanted: () => boolean) => previewBytes(deps, p, wanted),
  };
  return { rpc, asked, heldOut, holdNext: () => { hold = true; }, release: () => release(), leave: () => { left = true; } };
}

async function openPicture(app: App) {
  await settle(app);
  const open = app.document.querySelector<HTMLButtonElement>('.file-row .file-main');
  assert.ok(open, 'the picture is listed');
  open.click();
}

test('Files unmounted while a picture\'s piece is out: no piece after the unmount', async (context) => {
  const g = gateway(true);
  const app = await (await compiled).mount(context, { props: { visible: true, session: 'fixture' }, modules: [g.rpc] });
  await openPicture(app);
  await g.heldOut;
  await app.close(); g.leave();
  g.release();
  for (let i = 0; i < 20; i++) await new Promise<void>((ok) => setImmediate(ok));
  assert.deepEqual(g.asked.filter((a) => a.left), [], 'no piece after Files is unmounted');
});

test('Files unmounted during a Refresh of a picture: no piece after the unmount', async (context) => {
  const g = gateway(false);
  const app = await (await compiled).mount(context, { props: { visible: true, session: 'fixture' }, modules: [g.rpc] });
  let closed = false;
  try {
    await openPicture(app);
    for (let i = 0; i < 50 && !app.document.querySelector('img[src^="data:image/png"]'); i++) await settle(app);
    assert.ok(app.document.querySelector('img[src^="data:image/png"]'), 'the open showed the picture');
    await settle(app);
    g.holdNext();
    const refresh = [...app.document.querySelectorAll<HTMLButtonElement>('button[aria-label="Refresh"]')].at(-1);
    assert.ok(refresh, 'the preview\'s Refresh');
    refresh.click();
    await g.heldOut;
    await app.close(); closed = true; g.leave();
    g.release();
    for (let i = 0; i < 20; i++) await new Promise<void>((ok) => setImmediate(ok));
    assert.deepEqual(g.asked.filter((a) => a.left), [], 'no piece after Files is unmounted');
  } finally { if (!closed) await app.close(); }
});
