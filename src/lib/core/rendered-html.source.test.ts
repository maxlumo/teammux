// Board #238 (S8; ruling 218-6: no script the product did not ship runs in the app's origin; plan
// docs/exec-plans/2026-12-08-per-device-login.md § 3.3). Two invariants of the source, so a new site fails BY NAME:
//   1. every markup sink in src/ is COUNTED per file (the TABLE below), and each site's escape is PROBED with
//      hostile input where it runs in node;
//   2. no frame that shows agent- or file-written content has both allow-scripts and the app's origin: every
//      <iframe> in src/, read from the Svelte compiler's parse, has an attribute named exactly sandbox with a
//      static value that never holds allow-scripts with allow-same-origin.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { join, relative } from 'node:path';
import hljs from 'highlight.js';
import { parseFragment } from 'parse5';
import { parse } from 'svelte/compiler';
import { renderMarkdown } from './markdown.ts';
import { highlightCode, highlightLine, renderCsv } from '../files/file-preview.ts';
import { markIssueRefs, markMentions } from '../hub/hub.ts';

const SRC = new URL('../../', import.meta.url).pathname;
const source = (rel: string) => readFileSync(join(SRC, rel), 'utf8');
function files(dir = SRC): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
    const p = join(dir, e.name);
    if (e.isDirectory()) return e.name === 'test' ? [] : files(p);
    return /\.(svelte|ts|js)$/u.test(e.name) && !/\.test\.|\.render\.ts$/u.test(e.name) ? [relative(SRC, p)] : [];
  });
}

// What a hostile author would put in a body, a file, a cell or a label.
const HOSTILE = '<img src=x onerror="alert(1)"><script>alert(2)</script><svg onload=alert(3)>';
/** The output parsed as the browser would (parse5, the HTML standard's parser): no element the hostile input
 * named, and no handler attribute on any element. Text that merely READS "onerror=" is not markup. */
type Node = { nodeName: string; attrs?: { name: string }[]; childNodes?: Node[]; content?: Node };
const noMarkup = (out: string, what: string) => {
  const walk = (n: Node): string[] => [
    ...(['img', 'script', 'svg'].includes(n.nodeName) ? [`<${n.nodeName}>`] : []),
    ...(n.attrs ?? []).filter((a) => /^on/iu.test(a.name)).map((a) => `${n.nodeName}[${a.name}]`),
    ...(n.childNodes ?? []).flatMap(walk), ...(n.content ? walk(n.content) : []),
  ];
  assert.deepEqual(walk(parseFragment(out) as unknown as Node), [], `${what} let markup through: ${out}`);
};
const labels = { resolve: (n: string) => n, shown: (n: string) => (n === 'a' ? HOSTILE : n), aliases: () => [] } as never;

/** The behavioural rows: each runs a site's escape on hostile markup (or pins it where it cannot run in node). */
const PROBES: Record<string, () => void> = {
  'the Feed chain': () => noMarkup(markIssueRefs(markMentions(renderMarkdown(`@a ${HOSTILE} #12`), ['a'], labels), new Set([12])), 'renderMarkdown → markMentions → markIssueRefs'),
  renderMarkdown: () => { noMarkup(renderMarkdown(HOSTILE), 'renderMarkdown'); noMarkup(renderMarkdown(`---\nname: x\n---\n${HOSTILE}`), 'renderMarkdown after front matter'); },
  'renderMarkdown spans': () => noMarkup(renderMarkdown(HOSTILE, { spans: true }), 'renderMarkdown spans'),
  renderCsv: () => noMarkup(renderCsv(`${HOSTILE},b\n1,${HOSTILE}`), 'renderCsv'),
  'pptx escape_html': () => {
    const rs = readFileSync(join(SRC, '../src-tauri/src/pptx.rs'), 'utf8');
    assert.match(rs, /fn escape_html\(s: &str\) -> String \{[\s\S]*?'&' => out\.push_str\("&amp;"\),\n\s*'<' => out\.push_str\("&lt;"\),/u, 'pptx.rs escapes & and <');
    assert.match(rs, /fn renders_tables_and_escapes_text\(\)/u, 'and its Rust row');
  },
  highlightLine: () => { noMarkup(highlightLine(HOSTILE, 'text/javascript', hljs), 'highlightLine'); noMarkup(highlightLine(HOSTILE, null, null), 'highlightLine fallback'); },
  highlightCode: () => { noMarkup(highlightCode(HOSTILE, 'text/javascript', hljs), 'highlightCode'); noMarkup(highlightCode(HOSTILE, null, hljs), 'highlightCode auto'); noMarkup(highlightCode(HOSTILE, null, null), 'highlightCode fallback'); },
  "mermaid securityLevel 'strict'": () => assert.match(source('lib/files/file-preview.ts'), /m\.default\.initialize\(\{ startOnLoad: false, theme: 'dark', securityLevel: 'strict' \}\);/u),
  'a constant and a read': () => {
    const ts = source('lib/files/file-preview.ts');
    assert.match(ts, /context\.pdfContainer\.innerHTML = '';/u, 'the pdf container is emptied with a constant');
    assert.match(ts, /const out = '<!DOCTYPE html>' \+ doc\.documentElement\.outerHTML;/u, 'outerHTML READS the inert preview document, shown only in the sandboxed frame');
  },
};

/**
 * THE TABLE (rulings 238-2 (3), 238-3, 238-4 (2); #229's lesson: count, do not match a spelling). Per file, every
 * markup sink with what it renders and the behavioural row that probes that renderer's escape:
 *   - a .svelte file's {@html} nodes, each by its EXPRESSION as the Svelte compiler's own parse gives it, so a
 *     renderer swapped for another (validator's control: one AskCard site's renderMarkdown replaced) fails by file
 *     and expression, and its new text has to be declared here beside a probe;
 *   - every occurrence of the WORDS innerHTML, outerHTML, insertAdjacentHTML and document.write in a file's text
 *     (reads and `+=` included), each by its line's statement, trimmed, as
 *       grep -rnoE 'innerHTML|outerHTML|insertAdjacentHTML|document\.write' src --include=*.ts --include=*.js --include=*.svelte
 *     finds them (tests excluded).
 * The count is the list's length: a site added or removed anywhere, even on a line already listed, fails naming
 * the file, the expected and the found. What it CANNOT see: markup set through a computed property name
 * (`el[k] = html`), a sink inside a dependency (mermaid writes its SVG, pdf.js its text layer), and a string handed
 * to `srcdoc` (a frame: the frame invariant below covers it).
 */
type Site = { expr?: string; line?: string; probe: string };
const TABLE: { file: string; sites: Site[] }[] = [
  { file: 'lib/hub/Feed.svelte', sites: [
    { expr: 'markIssueRefs(markMentions(renderMarkdown(folded ? foldBody(parts.text, !!quote) : parts.text), knownNames, names), issueSet)', probe: 'the Feed chain' },
  ] },
  { file: 'lib/hub/AskCard.svelte', sites: [
    { expr: 'renderMarkdown(ask.question)', probe: 'renderMarkdown' },
    { expr: 'renderMarkdown(ask.question)', probe: 'renderMarkdown' },
  ] },
  { file: 'lib/hub/AgentsPage.svelte', sites: [
    { expr: "renderMarkdown(skSel === 'SKILL.md' ? stripFrontmatter(skText) : skText)", probe: 'renderMarkdown' },
  ] },
  { file: 'lib/files/FilePreview.svelte', sites: [
    { expr: 'renderMarkdown(currentFile.content!, { spans: true })', probe: 'renderMarkdown spans' },
    { expr: 'renderCsv(currentFile.content)', probe: 'renderCsv' },
    { expr: 'currentFile.convertedHtml', probe: 'pptx escape_html' },
    { expr: "highlightLine(line, currentFile.stat?.mime_hint, hljs) || '\\u200b'", probe: 'highlightLine' },
  ] },
  { file: 'lib/files/Files.svelte', sites: [
    { expr: 'highlightCode(editContent, currentFile?.stat?.mime_hint, hljs)', probe: 'highlightCode' },
  ] },
  { file: 'lib/files/file-preview.ts', sites: [
    { line: "const out = '<!DOCTYPE html>' + doc.documentElement.outerHTML;", probe: 'a constant and a read' },
    { line: "context.pdfContainer.innerHTML = '';", probe: 'a constant and a read' },
    { line: 'div.innerHTML = svg;', probe: "mermaid securityLevel 'strict'" },
  ] },
];
const WORDS = /innerHTML|outerHTML|insertAdjacentHTML|document\.write/gu;

type SvelteNode = { type?: string; name?: string; start?: number; attributes?: { type: string; name?: string; value?: unknown }[] };
function nodes(file: string): SvelteNode[] {
  const out: SvelteNode[] = [];
  const walk = (n: unknown) => {
    if (!n || typeof n !== 'object') return;
    if (Array.isArray(n)) { n.forEach(walk); return; }
    const node = n as SvelteNode & Record<string, unknown>;
    if (typeof node.type === 'string') out.push(node);
    for (const [k, v] of Object.entries(node)) if (k !== 'parent' && k !== 'metadata') walk(v);
  };
  walk((parse(source(file), { modern: true }) as unknown as { fragment: unknown }).fragment);
  return out;
}
const lineOf = (file: string, at = 0) => source(file).slice(0, at).split('\n').length;

test('every markup sink in src/ is listed per file by what it renders, with the row that probes its escape (rulings 238-2 (3), 238-4 (2))', () => {
  const key = (x: Site) => (x.expr !== undefined ? `{@html ${x.expr}}` : `line: ${x.line}`);
  const found = new Map<string, string[]>();
  for (const f of files()) {
    const text = source(f);
    const sites = f.endsWith('.svelte') ? nodes(f).filter((n) => n.type === 'HtmlTag').map((n) => {
      const e = (n as unknown as { expression: { start: number; end: number } }).expression;
      return `{@html ${text.slice(e.start, e.end)}}`;
    }) : [];
    for (const l of text.split('\n')) for (const _ of l.matchAll(WORDS)) sites.push(`line: ${l.trim()}`);
    if (sites.length) found.set(f, sites.sort());
  }
  const problems: string[] = [];
  for (const row of TABLE) {
    const want = row.sites.map(key).sort();
    const got = found.get(row.file) ?? [];
    if (JSON.stringify(got) !== JSON.stringify(want)) problems.push(`${row.file}: expected ${want.length} sites ${JSON.stringify(want)}, found ${got.length} ${JSON.stringify(got)}`);
    for (const x of row.sites) if (!PROBES[x.probe]) problems.push(`${row.file}: no probe row named "${x.probe}"`);
  }
  for (const [f, got] of found) if (!TABLE.some((r) => r.file === f)) problems.push(`${f}: ${got.length} sites ${JSON.stringify(got)}, and no row in the table`);
  assert.deepEqual(problems, []);
});

test('each site\u2019s escape refuses hostile markup (probed in node) or is pinned where it lives', () => {
  for (const [name, probe] of Object.entries(PROBES)) {
    assert.ok(TABLE.some((r) => r.sites.some((x) => x.probe === name)), `${name} covers no site`);
    probe();
  }
});

test('no frame showing agent- or file-written content has both allow-scripts and the app\u2019s origin (frame invariant, ruling 238-2 (2))', () => {
  const frames: string[] = [];
  const problems: string[] = [];
  for (const f of files()) {
    if (f.endsWith('.svelte')) {
      for (const n of nodes(f).filter((n) => (n.type === 'RegularElement' && n.name === 'iframe') || n.type === 'SvelteElement')) {
        const at = `${f}:${lineOf(f, n.start)}`;
        if (n.type === 'SvelteElement') { problems.push(`${at}: a <svelte:element> may be a frame; this row cannot read it`); continue; }
        const attrs = n.attributes ?? [];
        if (attrs.some((a) => a.type === 'SpreadAttribute')) { problems.push(`${at}: an <iframe> with a spread: its sandbox cannot be read`); continue; }
        if (attrs.some((a) => a.type !== 'Attribute' && a.name === 'sandbox')) { problems.push(`${at}: a directive named sandbox on an <iframe>`); continue; }
        const sandbox = attrs.filter((a) => a.type === 'Attribute' && a.name === 'sandbox');
        if (sandbox.length !== 1) { problems.push(`${at}: an <iframe> without an attribute named exactly sandbox runs script in the app's origin`); continue; }
        const v = sandbox[0]!.value;
        const text = Array.isArray(v) && v.every((x: { type: string }) => x.type === 'Text') ? v.map((x: { data: string }) => x.data).join('') : null;
        if (text === null) { problems.push(`${at}: the sandbox value is not static`); continue; }
        const tokens = text.split(/\s+/u);
        if (tokens.includes('allow-scripts') && tokens.includes('allow-same-origin')) problems.push(`${at}: allow-scripts with allow-same-origin`);
        frames.push(`${f}: ${text}`);
      }
    }
    if (/createElement\(['"]iframe['"]\)/u.test(source(f))) problems.push(`${f}: a frame made at run time has no row here`);
  }
  assert.deepEqual(problems, []);
  assert.deepEqual(frames.sort(), ['lib/files/FilePreview.svelte: allow-same-origin', 'lib/hub/ProjectPage.svelte: allow-same-origin']);
});
