// Board #249 (ruling 249-1): a preview prepared across origins gets its references made absolute against the scope;
// on the same origin nothing changes. The browser half (the frame really loads them under the app's CSP, and the
// srcset reading agrees with the browser's on the web-platform-tests vectors) is test:browser's.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { JSDOM } from 'jsdom';
import { preparePreview, preparePreviewHere } from './file-preview.ts';
import { doorRebaser, parseSrcset, rebaseSrcset } from './preview-rebase.ts';
import { rewriteCss } from './preview-css.ts';
import { httpOriginForWs } from '../core/ws-api.ts';

const SCOPE = { url: 'http://gw.lan:9899/dl/s/1700000000/abcd/pp/', prefix: 'http://gw.lan:9899/dl/s/' };
const parser = () => new new JSDOM('').window.DOMParser();
const PAGE = `<!doctype html><html><head><title>t</title><style>body{background:url(bg.png)} @import "theme.css";</style><link rel="stylesheet" href="sub/a.css"><link rel="icon" href="icon.svg"></head><body>
<img id="a" src="logo.png"><img id="b" src="sub/pic.png" srcset="x1.png 1x, sub/x2.png 2x"><img id="c" src="data:,a"><img id="d" src="../../other/x.png"><img id="e" src="http://elsewhere/x.png"><img id="f" src="//gw.lan:9899/dl/s/1700000000/abcd/pp/abs.png">
<div style="background-image:url('deco.svg')">t</div><svg><image href="pic.svg"/><use href="#x"/></svg><video src="v.mp4" poster="p.png"></video><a href="page.html">link</a></body></html>`;

test('on the same origin the prepared document is byte-identical to preparePreview\'s', async () => {
  // The links' nonce differs per call, so the comparison takes the nonce out.
  const same = await preparePreviewHere(PAGE, SCOPE, 'http://gw.lan:9899', undefined, { parser: parser() });
  const plain = preparePreview(PAGE, SCOPE, parser());
  assert.equal(same.html.replaceAll(same.links.nonce, 'N'), plain.html.replaceAll(plain.links.nonce, 'N'));
});

test('across origins every subresource reference under the scope is absolute; nothing outside it is produced', async () => {
  const { html } = await preparePreviewHere(PAGE, SCOPE, 'http://tauri.localhost', undefined, { parser: parser() });
  const d = parser().parseFromString(html, 'text/html');
  const at = (id: string) => d.getElementById(id)!;
  assert.equal(at('a').getAttribute('src'), `${SCOPE.url}logo.png`);
  assert.equal(at('b').getAttribute('src'), `${SCOPE.url}sub/pic.png`);
  assert.equal(at('b').getAttribute('srcset'), `${SCOPE.url}x1.png 1x, ${SCOPE.url}sub/x2.png 2x`);
  assert.equal(at('c').getAttribute('src'), 'data:,a', 'data: left alone');
  assert.equal(at('d').getAttribute('src'), '../../other/x.png', 'climbing out of the scope: left alone');
  assert.equal(at('e').getAttribute('src'), 'http://elsewhere/x.png', 'another origin: left alone');
  assert.equal(at('f').getAttribute('src'), `${SCOPE.url}abs.png`);
  assert.equal(d.querySelector('link[rel=stylesheet]')!.getAttribute('href'), `${SCOPE.url}sub/a.css`);
  assert.equal(d.querySelector('link[rel=icon]')!.getAttribute('href'), `${SCOPE.url}icon.svg`);
  assert.equal(d.querySelector('image')!.getAttribute('href'), `${SCOPE.url}pic.svg`);
  assert.equal(d.querySelector('use')!.getAttribute('href'), '#x', 'a fragment stays');
  assert.equal(d.querySelector('video')!.getAttribute('src'), `${SCOPE.url}v.mp4`);
  assert.equal(d.querySelector('video')!.getAttribute('poster'), `${SCOPE.url}p.png`);
  const style = [...d.querySelectorAll('style')].find((s) => !s.hasAttribute('data-tmm-base') && s.textContent!.includes('bg.png'))!;
  assert.ok(style.textContent!.includes(`url(${SCOPE.url}bg.png)`), style.textContent!);
  assert.ok(style.textContent!.includes(`"${SCOPE.url}theme.css"`), style.textContent!);
  assert.ok(d.querySelector('div')!.getAttribute('style')!.includes(`${SCOPE.url}deco.svg`));
  // Every absolute URL in the output that names the gateway lies under the scope.
  for (const m of html.matchAll(/http:\/\/gw\.lan:9899[^"' )]*/gu)) assert.ok(m[0].startsWith(SCOPE.prefix), m[0]);
});

test('the frame\'s own policy and the app\'s policy are what they were (rulings 249-1 (3), (4))', async () => {
  const policy = (html: string) => parser().parseFromString(html, 'text/html').head.firstElementChild!.getAttribute('content');
  assert.equal(policy((await preparePreviewHere(PAGE, SCOPE, 'http://tauri.localhost', undefined, { parser: parser() })).html), policy(preparePreview(PAGE, SCOPE, parser()).html));
  const conf = JSON.parse(readFileSync(new URL('../../../src-tauri/tauri.conf.json', import.meta.url), 'utf8'));
  assert.equal(conf.app.security.csp, "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline' http: https:; img-src 'self' data: blob: http: https:; media-src 'self' blob: http: https:; font-src 'self' data: http: https:; connect-src 'self' ipc: http://ipc.localhost ws: wss: http: https:; worker-src 'self' blob:; frame-src 'self' blob: data:; object-src 'none'; base-uri 'self'", 'the app policy as on main 17234c1d');
});

test('the rebaser resolves by the URL parser and writes only under the scope', () => {
  const r = doorRebaser(SCOPE.url);
  assert.equal(r('a b.png'), `${SCOPE.url}a%20b.png`);
  assert.equal(r('./x/../y.png'), `${SCOPE.url}y.png`);
  assert.equal(r('..'), null);
  assert.equal(r(''), null);
  assert.equal(r('#top'), null);
  assert.equal(r('http://[bad'), null);
  assert.equal(r('javascript:alert(1)'), null);
});

test('parseSrcset finds each URL where the standard splits it; rebaseSrcset replaces only the URLs, in place', () => {
  assert.deepEqual(parseSrcset(' a.png 1x , b.png 2x,c.png,, d.png 100w'), [{ url: 'a.png', at: 1 }, { url: 'b.png', at: 12 }, { url: 'c.png', at: 21 }, { url: 'd.png', at: 29 }]);
  assert.deepEqual(parseSrcset('data:,a ( , data:,b 1x, ), data:,c'), [{ url: 'data:,a', at: 0 }, { url: 'data:,c', at: 27 }]);
  assert.deepEqual(parseSrcset('x.png,'), [{ url: 'x.png', at: 0 }]);
  const r = doorRebaser(SCOPE.url);
  // Separators and descriptors, an invalid one ('1q') and odd spacing included, are kept byte for byte.
  assert.equal(rebaseSrcset(' a.png 1x ,b.png 1q,,data:,c 2x', r), ` ${SCOPE.url}a.png 1x ,${SCOPE.url}b.png 1q,,data:,c 2x`);
  assert.equal(rebaseSrcset('data:,a 1x, http://elsewhere/b.png 2x', r), null, 'nothing rewritable: null');
});

test('the CSS rewrite reads with css-tree and leaves CSS without a rewritable reference byte for byte', () => {
  const r = doorRebaser(SCOPE.url);
  const plain = 'body { color: red } /* a comment */';
  assert.equal(rewriteCss(plain, 'stylesheet', r), plain);
  assert.equal(rewriteCss('a{background:url(data:,x)}', 'stylesheet', r), 'a{background:url(data:,x)}');
  assert.ok(rewriteCss('@import url(t.css); a{b:url("q w.png")}', 'stylesheet', r).includes(`@import url(${SCOPE.url}t.css)`));
  assert.equal(rewriteCss('not { css', 'stylesheet', r), 'not { css', 'unreadable CSS stays as it is');
  // A custom property's value (ruling 249-2): used through var(), its url() must point at the door too.
  assert.ok(rewriteCss('a{--bg:url(v.png);background:var(--bg)}', 'stylesheet', r).includes(`--bg:url(${SCOPE.url}v.png)`));
  assert.ok(rewriteCss("--bg: url('w.png'); background-image: var(--bg)", 'declarationList', r).includes(`url(${SCOPE.url}w.png)`));
});

test('an invalid scope fails with our fixed sentence, naming no input; an invalid reference stays as written (ruling 249-2)', async () => {
  const bad = { url: 'http://[sig-SECRET/dl/s/1700000000/abcd/pp/', prefix: 'http://[sig-SECRET/dl/s/' };
  await assert.rejects(preparePreviewHere(PAGE, bad, 'http://tauri.localhost', undefined, { parser: parser() }), (e: Error) => {
    assert.equal(e.message, 'the preview scope is not a URL');
    assert.equal(e.cause, undefined);
    assert.ok(!String(e.stack).includes('SECRET'), 'the scope URL is not in the stack either');
    return true;
  });
  const { html } = await preparePreviewHere('<img id="x" src="http://[bad/x.png"><img id="y" src="ok.png">', SCOPE, 'http://tauri.localhost', undefined, { parser: parser() });
  const d = parser().parseFromString(html, 'text/html');
  assert.equal(d.getElementById('x')!.getAttribute('src'), 'http://[bad/x.png');
  assert.equal(d.getElementById('y')!.getAttribute('src'), `${SCOPE.url}ok.png`);
});

test('a scope with an upper-case host, a default port and a non-ASCII folder is still the door\'s (ruling 249-3)', async () => {
  // As the product builds it: ws-api's origin for the WebSocket address, then the path the server sends
  // (every segment percent-encoded).
  const origin = httpOriginForWs('wss://GW.Lan:443/proxy/ws');
  const sent = { url: `${origin}/dl/s/1700000000/abcd/p%C3%A9/`, prefix: `${origin}/dl/s/` };
  assert.equal(doorRebaser(sent.url)('logo.png'), 'https://gw.lan/proxy/dl/s/1700000000/abcd/p%C3%A9/logo.png');
  // And written any other way: the rebaser compares in the URL parser's own form (new URL(scope).href).
  const raw = doorRebaser('http://GW.Lan:80/dl/s/1700000000/abcd/pé/');
  assert.equal(raw('sub/pic.png'), 'http://gw.lan/dl/s/1700000000/abcd/p%C3%A9/sub/pic.png');
  assert.equal(raw('../x.png'), null, 'climbing out is still refused');
  assert.equal(raw('http://gw.lan/dl/s/1700000000/abcd/p%C3%A9/a.png'), 'http://gw.lan/dl/s/1700000000/abcd/p%C3%A9/a.png');
  // On the gateway's own origin, written in either case, the preparation is the same-origin one.
  const same = await preparePreviewHere('<img src="a.png">', sent, 'https://gw.lan', undefined, { parser: parser() });
  assert.ok(!same.html.includes('src="https://gw.lan'), 'same origin: the reference is not rewritten');
  assert.throws(() => doorRebaser('http://[x'), { message: 'the preview scope is not a URL' });
});

test('the CSS parser is asked for by the PARSED document: a style attribute with no space before it counts (ruling 249-3)', async () => {
  const { html } = await preparePreviewHere('<div id="a"style="background:url(x.png)">t</div>', SCOPE, 'http://tauri.localhost', undefined, { parser: parser() });
  assert.ok(parser().parseFromString(html, 'text/html').getElementById('a')!.getAttribute('style')!.includes(`${SCOPE.url}x.png`));
});
