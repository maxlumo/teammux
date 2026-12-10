// Board #249: the three css-tree (MIT, no bundled types) entry points preview-css.ts uses.
declare module 'css-tree/parser' {
  import type { CssNode } from 'css-tree/walker';
  export default function parse(text: string, options?: { context?: string; parseValue?: boolean; parseAtrulePrelude?: boolean; parseCustomProperty?: boolean; onParseError?: (e: unknown) => void }): CssNode;
}
declare module 'css-tree/walker' {
  export interface CssNode { type: string; value: string; name?: string }
  export interface WalkContext { atrule: { name: string } | null; atrulePrelude: unknown | null }
  export default function walk(ast: CssNode, options: { enter: (this: WalkContext, node: CssNode) => void }): void;
}
declare module 'css-tree/generator' {
  import type { CssNode } from 'css-tree/walker';
  export default function generate(ast: CssNode): string;
}
