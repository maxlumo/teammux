// Board #269 (rulings 269-1 to 269-4): what the chat page knows of a board, to link `#id` and fill the `#`
// palette: each issue's number, name and whether it is open, read as the gateway's light list, page by page.
import type { BoardIssue, BoardRefsPage } from '../core/ws-api.ts';
import { issueRef } from './board.ts';
import type { IssueCandidate } from './hub.ts';

type Ask = (session: string, opts: { view: 'refs'; after?: number }) => Promise<BoardRefsPage | { issues: BoardIssue[] }>;

/** Every issue of `session`'s board, asked from the start and then after each page's `next` until there is none.
 * An older gateway ignores the view and answers the full board in one, without `next`: its issues carry a title
 * and a body instead of a ref, named by `issueRef`, the twin of the gateway's definition. A `next` that does not
 * move past the last cursor ends the read, so a wrong answer cannot loop. */
export async function boardRefs(ask: Ask, session: string): Promise<IssueCandidate[]> {
  const out: IssueCandidate[] = [];
  let after: number | undefined;
  for (;;) {
    const page = await ask(session, after === undefined ? { view: 'refs' } : { view: 'refs', after });
    for (const i of page.issues ?? []) out.push({ id: i.id, ref: 'ref' in i ? i.ref : issueRef(i), open: i.status !== 'done' });
    const next = 'next' in page ? page.next : undefined;
    if (typeof next !== 'number' || (after !== undefined && next <= after)) return out;
    after = next;
  }
}
