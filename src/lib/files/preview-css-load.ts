// Board #249: the ONE place the CSS rewriter is loaded, lazily (ruling 249-1 (2)): a page without author CSS, or a
// preview on the UI's own origin, never fetches the chunk. Its own module so a mount row can hold the load pending
// (ruling 249-3: a slow preparation with a refresh inside it).
import type { rewriteCss } from './preview-css.ts';

export async function loadCssRewriter(): Promise<typeof rewriteCss> {
  return (await import('./preview-css.ts')).rewriteCss;
}
