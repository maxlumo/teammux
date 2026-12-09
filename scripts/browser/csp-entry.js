// The fourth page test:browser opens (board #238, S8): the served UI's Content-Security-Policy against what the
// product renders. The page's index.html holds the REAL index.html's inline script (csp.mjs builds it), and the
// door serves it under the policy ui.rs gives the served UI. Here: the renderers (markdown + KaTeX, mermaid,
// highlight.js, CSV, pdf.js and its worker, as file-preview.ts drives them), the REAL FilePreview HTML frame and
// the REAL Dashboard ProjectPage frame, each with an author <style>, a style attribute and a script that must
// not run; then window.__inject() puts the two ways a script could reach the page through rendered HTML into it.
import { mount } from 'svelte';
import { renderMarkdown } from '../../src/lib/core/markdown.ts';
import { createPreviewRenderers, renderCsv, highlightCode } from '../../src/lib/files/file-preview.ts';
import FilePreview from '../../src/lib/files/FilePreview.svelte';
import ProjectPage from '../../src/lib/hub/ProjectPage.svelte';
import { reactiveProps } from '../../src/lib/test/mount-reactive.svelte.ts';
import { PDF } from './csp-pdf.js';
import '../../src/app.css';

window.__violations = window.__violations || [];
document.addEventListener('securitypolicyviolation', (e) => window.__violations.push(`${e.effectiveDirective} ${e.blockedURI || ''} ${e.sample || ''}`.trim()));
// An author's page: its styles must apply, its script and handler must not run.
const AUTHOR = (who) => `<!doctype html><html><head><title>${who}</title><style>body{color:rgb(255, 0, 0)}</style></head><body><p id="p" style="font-weight:700">${who}</p><script>parent.__ran.push('${who} script')</script><img src="nothing.png" onerror="parent.__ran.push('${who} handler')"></body></html>`;
window.__ran = [];
const box = document.createElement('div');
document.body.append(box);
const frameState = (sel) => {
  const d = document.querySelector(sel)?.contentDocument;
  const p = d?.getElementById('p');
  return p ? { color: getComputedStyle(d.body).color, weight: getComputedStyle(p).fontWeight } : null;
};

async function run() {
  const md = document.createElement('div');
  md.innerHTML = renderMarkdown('# Title\n\nInline $a^2+b^2$ and display:\n\n$$\\int_0^1 x\\,dx$$\n\n```mermaid\ngraph TD; A-->B;\n```\n');
  box.append(md);
  const pdfBox = document.createElement('div');
  pdfBox.style.width = '300px';
  box.append(pdfBox);
  const r = createPreviewRenderers({ currentFile: { path: 'x' }, pdfContainer: pdfBox, htmlPreviewEl: null, download: async () => ({ data: '' }), onHighlight() {}, openPath() {} });
  await r.renderMermaidBlocks(md);
  const hljs = await r.loadHljs();
  const code = document.createElement('pre');
  code.innerHTML = highlightCode('const a = 1; // x', 'text/javascript', hljs);
  box.append(code);
  const csv = document.createElement('div');
  csv.innerHTML = renderCsv('a,b\n1,2');
  box.append(csv);
  await r.renderPdf(PDF);
  const preview = document.createElement('div');
  box.append(preview);
  mount(FilePreview, { target: preview, props: { currentFile: { name: 'a.html', path: '/w/a.html', stat: { mime_hint: 'text/html' }, content: AUTHOR('preview') }, fontSize: 13, wrapLines: true, hljs: null, showAllLines: false, previewLinkClick() {}, attachHtmlPreviewLinks() {}, previewBodyEl: null, previewEl: null, htmlPreviewEl: null, pdfContainer: null } });
  const page = document.createElement('div');
  box.append(page);
  const scope = { url: `${location.origin}/dl/s/9999999999/pp/`, prefix: `${location.origin}/dl/s/` };
  const live = reactiveProps({ api: { pageLoad: async () => ({ rev: 1, by: 'leader', at: Date.now(), html: AUTHOR('page'), dir: '', base: scope.url, scope }) }, session: 'fixture', head: { rev: 1, by: 'leader', at: Date.now() }, visible: true, now: Date.now() });
  mount(ProjectPage, { target: page, props: live.props });
  const wait = async (f) => { for (let i = 0; i < 400; i++) { const v = f(); if (v) return v; await new Promise((ok) => setTimeout(ok, 25)); } return null; };
  const previewFrame = await wait(() => frameState('iframe.html-preview'));
  const pageFrame = await wait(() => frameState('iframe.page-frame'));
  window.__done = {
    katex: !!md.querySelector('.katex'), mermaid: !!md.querySelector('.mermaid-block svg'), hljs: !!code.querySelector('span'),
    csv: !!csv.querySelector('td'), pdf: !!pdfBox.querySelector('canvas'), previewFrame, pageFrame,
  };
}
// The two roads a script could take through rendered HTML: a handler attribute in markup set by innerHTML, and
// a script element made at run time. Inline script typed into HTML that innerHTML sets never runs anyway.
window.__inject = () => {
  const d = document.createElement('div');
  d.innerHTML = '<img src="nothing.png" onerror="window.__ran.push(\'injected handler\')">';
  document.body.append(d);
  const s = document.createElement('script');
  s.textContent = "window.__ran.push('injected script')";
  document.body.append(s);
};
// Board #238 (ruling 238-3 (2)): a signed /dl URL is 'self'. Two scripts from the door's stand-in for it, typed
// application/octet-stream as the gateway types a download, one answered with nosniff and one without.
window.__dlDone = [];
window.__dl = () => {
  for (const which of ['nosniff', 'sniffed']) {
    const s = document.createElement('script');
    s.src = `./dl?${which}`;
    s.onload = () => window.__dlDone.push(`${which} loaded`);
    s.onerror = () => window.__dlDone.push(`${which} refused`);
    document.body.append(s);
  }
};
run().catch((e) => { window.__done = { error: String(e?.stack || e) }; });
