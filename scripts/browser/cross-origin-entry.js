// The sixth page test:browser opens (board #249): the REAL ProjectPage and the REAL FilePreview HTML frame where
// the UI's origin is NOT the gateway's, as in the apps (the UI at http://tauri.localhost under the app's CSP, the
// door at ?door=, http or https), both frames on one page. The author's page holds a PNG, an SVG,
// a picture in a subfolder, a CSS background by a style attribute, one by a <style> rule and one through a custom
// property (var(--bg), ruling 249-2).
import { mount } from 'svelte';
import FilePreview from '../../src/lib/files/FilePreview.svelte';
import ProjectPage from '../../src/lib/hub/ProjectPage.svelte';
import { reactiveProps } from '../../src/lib/test/mount-reactive.svelte.ts';
import { rebaseSrcset } from '../../src/lib/files/preview-rebase.ts';
import VECTORS from './srcset-vectors.json';
import '../../src/app.css';

const q = new URLSearchParams(location.search);
const door = q.get('door') ?? location.origin;
const scope = { url: `${door}/dl/s/9999999999/pp/`, prefix: `${door}/dl/s/` };
const AUTHOR = `<!doctype html><html><head><title>pictures</title><style>#ruled{width:20px;height:20px;background-image:url(rule-bg.png)}</style></head><body>
<img id="png" src="logo.png" alt="png"><img id="svg" src="logo.svg" alt="svg"><img id="sub" src="sub/pic.png" alt="sub">
<div id="styled" style="width:20px;height:20px;background-image:url('style-bg.png')"></div><div id="ruled"></div><div id="varred" style="--bg:url(var-bg.png);width:20px;height:20px;background-image:var(--bg)"></div></body></html>`;
// ?srcset=1 (ruling 249-1 (2), hand-over (i)): for every web-platform-tests srcset vector, the browser's own choice
// from the author's text against its choice from the attribute rebaseSrcset rewrites, with a rewrite that replaces
// EVERY URL it finds by a door URL naming it: mapped back, the same candidate, or the index is named. A URL the
// splitting finds where the engine does not, or a candidate whose boundaries move, shows as a difference.
if (q.get('srcset')) {
  const tag = `${scope.url}v/`;
  const all = (ref) => `${tag}${encodeURIComponent(ref)}`;
  const back = (src) => (src.startsWith(tag) ? new URL(decodeURIComponent(src.slice(tag.length)), location.href).href : src);
  const pick = async (srcset) => { const i = new Image(); i.srcset = srcset; document.body.append(i); await i.decode().catch(() => {}); const v = i.currentSrc; i.remove(); return v; };
  // Each image chooses alone, so the vectors are read side by side; `ms` is what the reading cost.
  const t0 = performance.now();
  const same = await Promise.all(VECTORS.vectors.map(async (v) => await pick(v) === back(await pick(rebaseSrcset(v, all) ?? v))));
  window.__srcset = { n: VECTORS.vectors.length, differ: same.flatMap((ok, n) => (ok ? [] : [n])), ms: Math.round(performance.now() - t0) };
}
const files = document.createElement('div');
const page = document.createElement('div');
document.body.append(files, page);
{
  mount(FilePreview, { target: files, props: { currentFile: { name: 'a.html', path: '/w/a.html', stat: { mime_hint: 'text/html' }, content: AUTHOR }, fontSize: 13, wrapLines: true, hljs: null, showAllLines: false, previewLinkClick() {}, attachHtmlPreviewLinks() {}, previewBodyEl: null, previewEl: null, htmlPreviewEl: null, pdfContainer: null, previewBase: async () => scope } });
}
{
  const live = reactiveProps({ api: { pageLoad: async () => ({ rev: 1, by: 'leader', at: Date.now(), html: AUTHOR, dir: '', base: scope.url, scope }) }, session: 'fixture', head: { rev: 1, by: 'leader', at: Date.now() }, visible: true, now: Date.now() });
  mount(ProjectPage, { target: page, props: live.props });
}
