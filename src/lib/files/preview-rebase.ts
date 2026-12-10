// Board #249 (ruling 249-1): a preview's subresource references made absolute against its signed scope, for the
// case where the UI's origin is not the gateway's. A srcdoc frame inherits the APP page's Content-Security-Policy,
// whose `base-uri 'self'` drops the frame's <base href=door> when the gateway is another origin (measured: 0 of 3
// pictures, no request; widening base-uri in a control: 3 of 3). The references are therefore resolved here, by
// the URL parser against the scope URL, and ONLY a result under the scope's own directory is ever written: a
// reference that climbs out with ../, names another origin, is a fragment or cannot be parsed stays exactly as the
// author wrote it (and, under the frame's own policy, loads nothing). Nothing here loosens a policy.

/** One srcset candidate's URL as the HTML standard's "parse a srcset attribute" finds it, and where that URL starts
 * in the attribute. Its descriptors are not read: the rewrite replaces the URL in place and leaves them to the engine. */
export interface SrcsetCandidate { url: string; at: number }

const WS = /[\t\n\f\r ]/u;

/** The HTML standard's algorithm (§ 4.8.4.3.10, "parse a srcset attribute"), its splitting loop and descriptor
 * tokenizer, without interpreting the descriptors: what the rewrite needs is where a URL starts and ends. Checked against the browser's own reading on the web-platform-tests vectors
 * (parse-a-srcset-attribute.html, BSD-3-Clause), in test:browser. */
export function parseSrcset(input: string): SrcsetCandidate[] {
  const out: SrcsetCandidate[] = [];
  let pos = 0;
  const n = input.length;
  for (;;) {
    // Splitting loop: whitespace and commas.
    while (pos < n && (WS.test(input[pos]!) || input[pos] === ',')) pos++;
    if (pos >= n) return out;
    const start = pos;
    while (pos < n && !WS.test(input[pos]!)) pos++;
    let url = input.slice(start, pos);
    if (url.endsWith(',')) {
      url = url.replace(/,+$/u, '');
      out.push({ url, at: start });
      continue;
    }
    // Descriptor tokenizer: up to a comma outside parentheses, or the end.
    let state: 'in descriptor' | 'in parens' | 'after descriptor' = 'in descriptor';
    while (pos < n) {
      const c = input[pos]!;
      if (state === 'in descriptor') {
        if (c === ',') break;
        if (c === '(') state = 'in parens';
        else if (WS.test(c)) state = 'after descriptor';
      } else if (state === 'in parens') {
        if (c === ')') state = 'in descriptor';
      } else if (!WS.test(c)) {
        state = 'in descriptor';
        continue;
      }
      pos++;
    }
    out.push({ url, at: start });
    if (pos < n && input[pos] === ',') pos++;
  }
}

/** A rewriter for one scope: `ref` resolved against `scopeUrl` when, and only when, the result lies under the
 * scope's own directory; null otherwise (the reference is left as it is). The scope is compared in the URL
 * parser's own form (`new URL(scopeUrl).href`: a lower-case host, no default port, a percent-encoded path), so a
 * scope written another way is still the door's (ruling 249-3); a scope the parser refuses throws our fixed
 * sentence, never the parser's error, which may name the signed URL (ruling 249-2). */
export function doorRebaser(scopeUrl: string): (ref: string) => string | null {
  let base: string;
  try { base = new URL(scopeUrl).href; } catch { throw new Error('the preview scope is not a URL'); }
  return (ref) => {
    const raw = ref.trim();
    if (!raw || raw.startsWith('#')) return null;
    let u: URL;
    // A reference the URL parser refuses stays as the author wrote it; its error (which may name the signed scope
    // URL) is dropped here, never passed on (ruling 249-2).
    try { u = new URL(raw, base); } catch { return null; }
    return u.href.startsWith(base) && u.href !== base ? u.href : null;
  };
}

/** A srcset attribute with each candidate URL `rebase` rewrites replaced IN PLACE (leader, #249 hand-over (i)):
 * every other byte (separators, descriptors, an invalid descriptor the engine drops a candidate for) stays as the
 * author wrote it, so the engine's own reading of the descriptors is untouched. Null when nothing is rewritten. */
export function rebaseSrcset(value: string, rebase: (ref: string) => string | null): string | null {
  let out = value;
  let changed = false;
  for (const c of parseSrcset(value).reverse()) {
    const to = rebase(c.url);
    if (to == null) continue;
    out = out.slice(0, c.at) + to + out.slice(c.at + c.url.length);
    changed = true;
  }
  return changed ? out : null;
}

/** The element attributes that name a subresource the frame loads, by element. */
const ATTRS: Array<[string, string[]]> = [
  ['img', ['src']], ['source', ['src']], ['video', ['src', 'poster']], ['audio', ['src']], ['track', ['src']],
  ['input', ['src']], ['link', ['href']], ['image', ['href', 'xlink:href']], ['feImage', ['href', 'xlink:href']],
];

/** Rewrite `doc`'s subresource references against the scope (attributes, srcset lists, and, through `css`, the
 * author's <style> blocks and style attributes). `css` is the lazily loaded CSS rewriter; without it CSS is left
 * as it is. */
export function rebaseDocument(doc: Document, scopeUrl: string, css: ((text: string, kind: 'stylesheet' | 'declarationList', rebase: (ref: string) => string | null) => string) | null): void {
  const rebase = doorRebaser(scopeUrl);
  for (const [tag, attrs] of ATTRS) {
    for (const el of doc.getElementsByTagName(tag)) {
      for (const a of attrs) {
        const v = el.getAttribute(a);
        if (v == null) continue;
        const to = rebase(v);
        if (to != null) el.setAttribute(a, to);
      }
    }
  }
  for (const el of doc.querySelectorAll('img[srcset], source[srcset]')) {
    const to = rebaseSrcset(el.getAttribute('srcset') ?? '', rebase);
    if (to != null) el.setAttribute('srcset', to);
  }
  if (!css) return;
  for (const el of doc.querySelectorAll('style')) {
    if (el.hasAttribute('data-tmm-base')) continue;
    el.textContent = css(el.textContent ?? '', 'stylesheet', rebase);
  }
  for (const el of doc.querySelectorAll('[style]')) el.setAttribute('style', css(el.getAttribute('style') ?? '', 'declarationList', rebase));
}

/** Does the parsed document carry author CSS the rewrite would have to read? (Then the CSS parser is loaded;
 * ruling 249-3: the parsed document is asked, as the HTML parser reads it, never a pattern over the raw text.) */
export const hasAuthorCss = (doc: Document): boolean => doc.querySelector('style:not([data-tmm-base]), [style]') != null;
