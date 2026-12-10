// Board #249 (ruling 249-1 (2)): the author CSS of a preview read by a real CSS parser, css-tree (MIT), loaded only
// when a preview is prepared across origins AND carries author CSS. Every url() reference, and the string an @import
// names, is passed to `rebase` (a custom property's value too, `--bg: url(x)` used by var(--bg): css-tree leaves
// that value raw unless asked, ruling 249-2); one it rewrites is replaced. When nothing is rewritten the text is returned as it was;
// otherwise the parser regenerates it (whitespace and comments are not kept; the rules are).
// The parser, walker and generator entry points alone: the package's main entry adds the lexer and its syntax data
// (the chunk measured 466 KB unminified with it), which a URL rewrite does not use.
import parse from 'css-tree/parser';
import walk from 'css-tree/walker';
import generate from 'css-tree/generator';

export function rewriteCss(text: string, kind: 'stylesheet' | 'declarationList', rebase: (ref: string) => string | null): string {
  let ast;
  try { ast = parse(text, { context: kind, parseValue: true, parseAtrulePrelude: true, parseCustomProperty: true, onParseError: () => {} }); } catch { return text; }
  let changed = false;
  walk(ast, {
    enter(node) {
      const inImport = this.atrule?.name.toLowerCase() === 'import' && this.atrulePrelude != null;
      if (node.type === 'Url' || (node.type === 'String' && inImport)) {
        const to = rebase(node.value);
        if (to != null) { node.value = to; changed = true; }
      }
    },
  });
  return changed ? generate(ast) : text;
}
