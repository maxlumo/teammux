// Board #132 (design record #131, leader's ruling 3): the Hub opens its drawer (Files,
// Terminal, Board) BESIDE the chat only when the chat keeps its head's minimum and the drawer
// its own; otherwise the drawer buttons open those pages, as the compact Hub already does.
//
// The variable is the available WIDTH, not the viewport's ratio or a breakpoint: at 776×717
// (a foldable's inner screen held landscape) every page fitted except Chat with its drawer
// open, because the grid let the chat column fall to 280 px while its head needs these
// minimums to keep the project name, its chevron, the path and the tools whole (measured in
// Chromium 148 on main 91538aff, #131 notes 1-2).

/** The chat head's minimum with a fine pointer (28 px tools). */
export const CHAT_HEAD_MIN_FINE = 324;
/** The chat head's minimum under a coarse pointer (44 px tools). */
export const CHAT_HEAD_MIN_COARSE = 414;
/** The drawer's own minimum with a fine pointer: its SideHandle's clamp (Drawer.svelte). */
export const DRAWER_MIN_FINE = 320;
/** Under a coarse pointer the drawer is never narrower than its own head with every control
 * whole (#153, leader note 12): the board head's Dashboard · Kanban switch (172 px in English)
 * + three 44 px buttons (132) + four 4 px gaps (16) + 2 × 5 px padding (10) = 330 px of row,
 * and the drawer's 1 px border, so 331; 332 as ruled. Measured in Chromium 148 with
 * any-pointer: coarse at drawer 320: head client 319, content 330, Close clipped by 11 px. */
export const DRAWER_MIN_COARSE = 332;

export const drawerMin = (coarse: boolean): number => (coarse ? DRAWER_MIN_COARSE : DRAWER_MIN_FINE);

export const chatHeadMin = (coarse: boolean): number => (coarse ? CHAT_HEAD_MIN_COARSE : CHAT_HEAD_MIN_FINE);

/** Does the drawer fit beside the chat? `content` is the Hub's own width, `sidebar` the project
 * sidebar's width as it is now (0 collapsed). An unmeasured width claims no room. */
export function drawerFits({ content, sidebar, coarse }: { content: number; sidebar: number; coarse: boolean }): boolean {
  if (!(content > 0)) return false;
  return content - Math.max(0, sidebar) - chatHeadMin(coarse) >= drawerMin(coarse);
}
