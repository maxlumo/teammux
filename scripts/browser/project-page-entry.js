// The third page test:browser opens (board #213): the REAL ProjectPage with the REAL stylesheet, against a
// mocked page_load. Its pictures come from the fixture server's own door (agents-save.mjs serveDoor):
// ok.png at once, held.png held until the case releases it, missing.png 404. Revision 1 is a page with ok.png; revision 2 adds
// a long tail and held.png as its LAST element (the owner's revision 52). ?first=2 loads revision 2 first.
// window.__adopt(2) publishes revision 2 under the open page, as the Dashboard's read does.
import { mount } from 'svelte';
import ProjectPage from '../../src/lib/hub/ProjectPage.svelte';
import { reactiveProps } from '../../src/lib/test/mount-reactive.svelte.ts';
import '../../src/app.css';

const q = new URLSearchParams(location.search);
document.documentElement.setAttribute('data-theme', q.get('theme') === 'light' ? 'light' : 'dark');
const para = (n, tag) => Array.from({ length: n }, (_, i) => `<p>${tag} paragraph ${i}: enough words to wrap across the frame and give the page its length.</p>`).join('');
const pages = {
  1: `<!doctype html><html><head><title>p1</title></head><body><h1>Revision 1</h1>${para(6, 'Early')}<img id="ok" src="ok.png" alt="ok"></body></html>`,
  // Revision 52's own head: an author colour scheme, by CSS and by meta (#213, ruling 213-1).
  3: `<!doctype html><html><head><title>p3</title><meta name="color-scheme" content="light dark"><style>:root { color-scheme: light dark; } body { font-family: Georgia, serif; }</style></head><body><h1>Revision 3</h1>${para(4, 'Themed')}</body></html>`,
  // Board #252: one picture that changes behind the door (agents-save.mjs serveDoor, fresh.png).
  4: `<!doctype html><html><head><title>p4</title></head><body><h1>Revision 4</h1><img id="fresh" src="fresh.png" alt="fresh"></body></html>`,
  2: `<!doctype html><html><head><title>p2</title><style>.wide img{width:100%}</style></head><body><h1>Revision 2</h1>${para(6, 'Early')}<img id="ok" src="ok.png" alt="ok">${para(30, 'Later')}<img id="gone" src="missing.png" alt="a picture that is not there"><div class="wide"><img id="held" src="held.png" alt="the last picture"></div></body></html>`,
};
const fixed = { url: `${location.origin}/dl/s/9999999999/pp/`, prefix: `${location.origin}/dl/s/` };
// ?fresh=1 (board #252): every load mints a NEW cap, as page_load does for the current revision (its exp moves
// with the clock), so a refresh's references are new URLs.
let mint = 0;
const capOf = () => (q.get('fresh') ? { url: `${location.origin}/dl/s/${++mint}/pp/`, prefix: `${location.origin}/dl/s/` } : fixed);
const api = { pageLoad: async (_s, rev) => { const r = rev ?? live.props.head.rev; await new Promise((ok) => setTimeout(ok, 0)); const scope = capOf(); return { rev: r, by: 'leader', at: Date.now(), html: pages[r], dir: '', base: scope.url, scope }; } };
const box = document.createElement('div');
box.style.cssText = 'position:fixed;inset:0;overflow-y:auto;padding:12px;';
document.body.append(box);
const live = reactiveProps({ api, session: 'fixture', head: { rev: Number(q.get('first') ?? 1), by: 'leader', at: Date.now() }, visible: true, now: Date.now() });
mount(ProjectPage, { target: box, props: live.props });
window.__adopt = (rev) => live.set({ head: { rev, by: 'leader', at: Date.now() }, now: Date.now() });
