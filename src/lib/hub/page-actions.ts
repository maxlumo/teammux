// Board #112 (leader note 4): a project page's action, assembled at the gesture. The person
// sees and confirms exactly this text and everyone it reaches; nothing here sends.
import { mentionSpans, mentionedAgents } from './hub.ts';
import { teamRoot } from './hub-composer.ts';
import type { Names } from './names.ts';
import { controlUnavailable } from '../files/file-preview.ts';

/** The longest text a page action may send, in characters (leader note 4). */
export const PAGE_ACTION_MAX = 4000;
export const PAGE_ACTION_ALL = 'all';

type Agent = { name: string; managed: boolean; team?: string | null };
export type Assembled =
  | { ok: true; recipients: string[]; text: string }
  | { ok: false; why: 'recipient' | 'slash' | 'empty' | 'long' | 'beyond' | 'bidi'; name?: string };

/** Bidirectional control characters (reviewer R3, Trojan Source): they reorder what the confirm
 * SHOWS while the bytes sent stay in source order, so a text holding one is refused, never
 * stripped. A person does not type them. */
const BIDI = /[\u202A-\u202E\u2066-\u2069]/u;

/** A form's fields, in document order: its named, available controls (an unavailable one is
 * disabled, hidden or inert), checked or not; a button, submit, image or file input is none. This
 * is what a successful Send acknowledges (board #162): an unchecked box or radio gives no line, but
 * its state is part of what the form said. */
export function formFields(form: HTMLFormElement | null): (HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement)[] {
  if (!form) return [];
  return [...form.querySelectorAll<HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement>('input, textarea, select')].filter((el) => {
    if (!el.getAttribute('name') || el.disabled || controlUnavailable(el)) return false;
    return !['submit', 'button', 'reset', 'image', 'file'].includes((el.getAttribute('type') ?? '').toLowerCase());
  });
}

/** The fields whose lines enter an action, as they are NOW: every field but an unchecked box or radio. */
function formControls(form: HTMLFormElement | null): (HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement)[] {
  return formFields(form).filter((el) => {
    const type = (el.getAttribute('type') ?? '').toLowerCase();
    return !((type === 'checkbox' || type === 'radio') && !(el as HTMLInputElement).checked);
  });
}

/** Those controls as `name: value` lines. */
export function formLines(form: HTMLFormElement | null): string[] {
  return formControls(form).map((el) => `${el.getAttribute('name')}: ${el.value}`);
}

/** The envelope's text and recipients, or why it is refused. `declared` is the element's
 * data-tmm-send: `@recipient` (a managed agent of this project, by its name or label, a team of
 * it, or `all`) then the text; `lines` the form's fields. A team becomes its managed members'
 * addresses, as the composer's team target reaches them. Every address in the FINAL text (the
 * one parser, `mentionSpans`) must be one the composer could address; `@human` names the person
 * and reaches no pane. */
export function assemble(declared: string, lines: readonly string[], agents: readonly Agent[], names: Names): Assembled {
  const managed = agents.filter((a) => a.managed);
  const known = managed.map((a) => a.name);
  const src = declared.trim();
  const first = mentionSpans(src)[0];
  if (!first || first.at !== 0) return { ok: false, why: 'recipient' };
  const token = first.name;
  const name = names.resolve(token);
  let head = `@${token}`;
  if (token !== PAGE_ACTION_ALL && !known.includes(name)) {
    const members = managed.filter((a) => teamRoot(a.team) === token).map((a) => a.name);
    if (!members.length) return { ok: false, why: 'recipient', name: token };
    head = members.map((m) => `@${m}`).join(' ');
  }
  const words = src.slice(1 + token.length).trim();
  const rest = [words, ...lines].filter((l, i) => i === 0 ? l !== '' : true).join('\n');
  if (!rest.trim()) return { ok: false, why: 'empty' };
  if (words.startsWith('/')) return { ok: false, why: 'slash' };
  const text = words ? `${head} ${rest}` : `${head}\n${rest}`;
  if ([...text].length > PAGE_ACTION_MAX) return { ok: false, why: 'long' };
  if (BIDI.test(text)) return { ok: false, why: 'bidi' };
  for (const { name: t } of mentionSpans(text)) {
    if (t === PAGE_ACTION_ALL || t === 'human' || known.includes(names.resolve(t))) continue;
    return { ok: false, why: 'beyond', name: t };
  }
  return { ok: true, recipients: mentionedAgents(text, known, names), text };
}
