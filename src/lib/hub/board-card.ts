// The Board's card and text helpers, moved unchanged out of Board.svelte (board #148 pays its
// growth): what a card and a note show of an issue's text, its hover card and its age.
import type { BoardIssue } from '../core/ws.ts';
import { t } from '../core/i18n.svelte.ts';
import { localWhen, splitImages } from './hub.ts';

/** Body/note text and its images (the feed's own parser). Text without an
 * image is returned BYTE-FOR-BYTE — history is shown verbatim (#28/#11);
 * only a text that carries images is split. */
export function withImages(text: string): { text: string; images: string[] } {
  const parts = splitImages(text);
  return parts.images.length ? parts : { text, images: [] };
}

/** A card never shows a path (board #329): image refs leave the preview,
 * and a body that was ONLY images reads as the localized word for one. */
export function cardText<I extends { id?: number; title?: string; body?: string }>(i: I): I {
  if (!i.body) return i;
  const parts = withImages(i.body);
  if (!parts.images.length) return i;
  // The shared parser keeps a bare path INSIDE a sentence in the text (the
  // feed shows it as prose and the picture below); a card shows the word.
  let text = parts.text;
  for (const src of parts.images) text = text.split(src).join(`[${t('hubImage')}]`);
  return { ...i, body: text || `[${t('hubImage')}]` };
}

/** The card's hover card (motion.md principle 16; board #284, owner
 * 2026-09-30: "不要做重复内容展示"): ONLY what the card does not say. The
 * card already shows the title, the body preview, #N, reporter, assignee,
 * the note count and the age; the column is the status. What it lacks is
 * WHEN: it gives the update as a relative age and the creation not at all,
 * so the hover gives both as absolute local times (`localWhen`, the wake
 * row's form), the update only when it differs. A clamped body needs no
 * hover: the card is the door to the detail (the preview's own rule). No
 * time, nothing to say: no card. */
export function cardInfo(i: BoardIssue) {
  if (!i.created_at) return null;
  const lines = [{ label: t('boardHoverCreated'), value: localWhen(i.created_at) }];
  if (i.updated_at > i.created_at) lines.push({ label: t('boardHoverUpdated'), value: localWhen(i.updated_at) });
  return { lines };
}

export const ago = (ts: number) => {
  const d = Math.max(0, Date.now() / 1000 - ts);
  return d < 3600 ? `${Math.max(1, Math.round(d / 60))}m` : d < 86400 ? `${Math.round(d / 3600)}h` : `${Math.round(d / 86400)}d`;
};
