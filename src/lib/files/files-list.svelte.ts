// Board #179 (owner, 2026-11-26 03:38: "文件浏览页面，在预览文件的时候，目录列表是不是也可以做成可以隐藏的"):
// beside an open view the desktop directory list can be hidden. This is Files's
// OWN per-device preference, never the shell's app-wide sidebar state (#200):
// hiding a file list must not collapse Chat's projects (#219 gave Files no
// shell toggle for that reason). The list view ignores it (the list view IS
// the list); it lasts until the person toggles it again.
import { tick } from 'svelte';
import { pinTrack, moveTrack } from '../hub/reveal.ts';

const KEY = 'tmux_files_list_hidden';

function read(): boolean {
  try { return localStorage.getItem(KEY) === '1'; } catch { return false; }
}

let hidden = $state(read());

export const filesList = {
  get hidden() { return hidden; },
  /** THE one writer of tmux_files_list_hidden: one storage write per toggle.
   * The rest state flips first (state never waits for motion, motion.md
   * principle 13); then the split's `--side-open` track moves over the list
   * pinned at its width, the Hub sidebar's one reveal mechanism (reveal.ts). */
  async toggle(split: HTMLElement | null, list: HTMLElement | null) {
    const next = !hidden;
    try { if (next) localStorage.setItem(KEY, '1'); else localStorage.removeItem(KEY); } catch { /* the choice still holds this session */ }
    if (!split || !list) { hidden = next; return; }
    // Hide: pinned at the width it has now, then the track shrinks over it.
    // Show: laid out at its final width first, then pinned and uncovered.
    const unpinFirst = next ? pinTrack(list, 'end') : null;
    hidden = next;
    await tick();
    const unpin = unpinFirst ?? pinTrack(list, 'end');
    await moveTrack(split, '--side-open', next ? 1 : 0);
    unpin();
  },
};
