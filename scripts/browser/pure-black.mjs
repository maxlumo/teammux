// The pure black style's cases of test:browser (board #260; the owner, 2026-12-10: "pure black的聊天页面背景还有
// 侧边栏好像并没有纯黑呀"). Measured on the real app before the fix: the chat feed painted --chat-canvas, about
// #020205, and every side panel --bg2, #06060c, because the black block kept --bg2/--bg3 off black. Each case
// reads the REAL Hub under a style as PARSED channels (a 1×1 canvas resolves any CSS colour, color-mix's
// color(srgb …) included, to r, g, b, a in 0-255):
//   black, at 1280 and 390: the Hub's sidebar (the phone's drawer, opened), the feed and the tokens every panel
//     reads (--bg, --bg2, --bg3, --nav-bg) are exactly 0, 0, 0, 255; and what is RAISED keeps its measured step
//     (the composer, an open .side-row, with a pointer a hovered project row, and on the phone the open drawer's
//     1px edge), so "make everything black" fails too;
//   brand, light, paper, at 1280 (the same page, its attributes switched): the tokens and the feed are main's
//     values (ac33cb19, read in this page), so the other styles stay as they were by a test, not by a diff
//     read once.
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const LAYOUTS = [
  { name: 'desktop-1280', width: 1280, height: 900, touch: false },
  { name: 'phone-390', width: 390, height: 844, touch: true },
];
/** main's canvas family per other style: --bg, --bg2, --bg3, --nav-bg, --hub-tab-frame, then the feed. */
export const OTHER_STYLES = {
  brand: { '--bg': [10, 10, 15, 255], '--bg2': [15, 15, 24, 255], '--bg3': [18, 18, 26, 255], '--nav-bg': [12, 12, 20, 242], '--hub-tab-frame': [6, 6, 10, 255], feed: [12, 12, 18, 255] },
  light: { '--bg': [245, 245, 247, 255], '--bg2': [238, 238, 240, 255], '--bg3': [232, 232, 236, 255], '--nav-bg': [246, 246, 247, 242], '--hub-tab-frame': [226, 226, 232, 255], feed: [242, 242, 244, 255] },
  paper: { '--bg': [248, 246, 241, 255], '--bg2': [241, 238, 231, 255], '--bg3': [235, 231, 223, 255], '--nav-bg': [248, 246, 241, 242], '--hub-tab-frame': [231, 227, 217, 255], feed: [245, 243, 237, 255] },
};
export const PURE_BLACK_CASES = [
  ...LAYOUTS.map((l) => ({ ...l, style: 'black', id: `${l.name}/black` })),
  ...Object.keys(OTHER_STYLES).map((s) => ({ ...LAYOUTS[0], style: s, id: `${LAYOUTS[0].name}/${s}` })),
];
const TOKENS = ['--bg', '--bg2', '--bg3', '--nav-bg', '--hub-tab-frame'];
const BLACK = [0, 0, 0, 255];

/** The build-time stand-in for core/ws.ts (as the mount harness's): every name reads the fixture's transport. */
export function transportStandIn() {
  const id = '\0pure-black-ws';
  return {
    name: 'pure-black-ws', enforce: 'pre',
    async resolveId(source, importer, options) {
      if (!/ws(\.ts)?$/u.test(source) || !importer) return null;
      const r = await this.resolve(source, importer, { ...options, skipSelf: true });
      return r && /[\\/]src[\\/]lib[\\/]core[\\/]ws\.ts$/u.test(r.id) ? id : null;
    },
    load(i) {
      if (i !== id) return null;
      return { code: 'export const transport = new Proxy({}, { get: (_, k) => globalThis.__pureBlackTransport?.[k] });', syntheticNamedExports: 'transport' };
    },
  };
}

const READ = `(() => { const c = document.createElement('canvas'); c.width = c.height = 1; const g = c.getContext('2d', { willReadFrequently: true });
  const parse = (css) => { g.clearRect(0, 0, 1, 1); g.fillStyle = '#010203'; g.fillStyle = css; g.fillRect(0, 0, 1, 1); return [...g.getImageData(0, 0, 1, 1).data]; };
  const bg = (sel) => { const e = document.querySelector(sel); return e && e.getClientRects().length ? parse(getComputedStyle(e).backgroundColor) : null; };
  const probe = document.createElement('div'); document.body.append(probe);
  const token = (n) => { probe.style.background = 'var(' + n + ')'; return parse(getComputedStyle(probe).backgroundColor); };
  const out = { sidebar: bg('.hub-root aside.sidebar'), feed: bg('.feed-wrap'), composer: bg('.compose-shell'), open: bg('#open-row'), hovered: bg('.hub-root .proj-row:not(.open):hover') };
  const sheet = document.querySelector('.hub-root aside.sidebar.side-sheet.open');
  if (sheet) { const st = getComputedStyle(sheet); out.edge = st.borderRightStyle === 'solid' ? { width: st.borderRightWidth, color: parse(st.borderRightColor) } : null; }
  for (const n of ${JSON.stringify(TOKENS)}) out[n] = token(n);
  probe.remove(); return out; })()`;

/** A literal token (a hex in a theme block) is compared EXACTLY. One channel of slack only where the browser
 * computes the value: the feed and --bubble-in are color-mix's results, --nav-bg and the washes are translucent
 * ('raised': the RAISED values below), and the canvas that parses
 * them stores colour premultiplied by alpha, so a channel can round by one (measured: light's --nav-bg,
 * #f5f5f7 at .95, reads 246, 246, 247, 242). */
const COMPUTED = new Set(['feed', '--nav-bg', 'raised']);
const same = (k, a, b) => !!a && a.every((v, i) => Math.abs(v - b[i]) <= (COMPUTED.has(k) ? 1 : 0));
/** What is RAISED under pure black, at the values measured on the real app (#260 note 3): --bubble-in (the
 * composer, an open row) and the --surface2 wash of a hovered row; on the phone, the open drawer's right edge,
 * 1px of --border (white .075). Each is computed (a color-mix, an alpha), so one channel of rounding slack. */
export const RAISED = { composer: [28, 28, 28, 255], open: [28, 28, 28, 255], hovered: [255, 255, 255, 19], edge: [255, 255, 255, 19] };

export function judge(c, s) {
  const why = [];
  if (c.style === 'black') {
    for (const k of ['sidebar', 'feed', '--bg', '--bg2', '--bg3', '--nav-bg']) if (!s[k] || s[k].join() !== BLACK.join()) why.push(`${k} is ${JSON.stringify(s[k])}, not black`);
    for (const k of ['composer', 'open', ...(c.touch ? [] : ['hovered'])]) if (!same('raised', s[k], RAISED[k])) why.push(`the raised ${k} is ${JSON.stringify(s[k])}, measured ${JSON.stringify(RAISED[k])}`);
    if (c.touch && (s.edge?.width !== '1px' || !same('raised', s.edge.color, RAISED.edge))) why.push(`the open drawer's edge is ${JSON.stringify(s.edge ?? null)}, not 1px of ${JSON.stringify(RAISED.edge)}`);
  } else {
    for (const [k, v] of Object.entries(OTHER_STYLES[c.style])) if (!same(k, s[k], v)) why.push(`${k} is ${JSON.stringify(s[k])}, main has ${JSON.stringify(v)}`);
  }
  return why;
}

/** A style on the loaded page, as theme.ts applies it: data-theme, and data-style only for a non-default one. */
const STYLE = { black: ['dark', 'black'], brand: ['dark', null], light: ['light', null], paper: ['light', 'paper'] };
const apply = (style) => { const [theme, look] = STYLE[style]; return `(() => { const h = document.documentElement; h.setAttribute('data-theme', ${JSON.stringify(theme)});
  ${look ? `h.setAttribute('data-style', ${JSON.stringify(look)});` : `h.removeAttribute('data-style');`} return true; })()`; };
const settled = `!document.getAnimations().some((x) => x.playState === 'running')`;

/** `more`: further cases on the same loaded pages, by layout name, before they close (the ask dock's, #259). */
export async function runPureBlackCases({ browser, base, frames, log, more = async () => [] }) {
  const failed = [];
  mkdirSync(frames, { recursive: true });
  // One page and ONE load of the Hub per layout (the tier is past 27 s, #250): its first case is black; each
  // other style is the same page with the theme's attributes switched, read once every transition has ended.
  const pages = new Map();
  for (const c of PURE_BLACK_CASES) {
    const t0 = Date.now();
    try {
      if (!pages.has(c.name)) {
        const page = await browser.page(c);
        pages.set(c.name, page);
        await page.goto(`${base}/black/?style=black`);
        await page.until(`document.querySelector('.feed-wrap') && document.querySelector('.compose-shell') && document.querySelectorAll('.proj-row').length === 2`, 'the Hub with its two projects');
        if (c.touch) {
          await page.evaluate(`document.querySelector('.hub-root [aria-label="Projects"]').click()`);
          await page.until(`document.querySelector('.hub-root aside.sidebar.open') && ${settled}`, 'the drawer, open');
        } else {
          const at = await page.evaluate(`(() => { const r = document.querySelector('.hub-root .proj-row:not(.open)').getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()`);
          await page.hover(...at);
          // The wash eases in (--t-fast): read it once the transition has ended.
          await page.until(`document.querySelector('.hub-root .proj-row:not(.open):hover') && ${settled}`, 'the hovered row, washed');
        }
      }
      const page = pages.get(c.name);
      await page.evaluate(apply(c.style));
      await page.until(`document.documentElement.getAttribute('data-theme') === ${JSON.stringify(STYLE[c.style][0])} && ${settled}`, `the ${c.style} style, settled`);
      const seen = await page.evaluate(READ);
      writeFileSync(join(frames, `black-${c.id.replace('/', '-')}.png`), await page.screenshot());
      const why = judge(c, seen);
      log(`${why.length ? 'FAIL' : 'ok  '} black ${c.id} in ${Date.now() - t0} ms ${JSON.stringify(seen)}${why.length ? ` — ${why.join('; ')}` : ''}`);
      if (why.length) failed.push(`black ${c.id}`);
    } catch (e) {
      failed.push(`black ${c.id}`); log(`FAIL black ${c.id} — ${e.message}`);
    }
  }
  failed.push(...await more(pages));
  for (const page of pages.values()) await page.close().catch(() => {});
  return failed;
}
