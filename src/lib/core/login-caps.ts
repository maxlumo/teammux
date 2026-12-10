/**
 * What a server announces it can do in its login answer's `caps` list (board
 * #377). A client that needs one checks it BEFORE it writes: an older server
 * announces no `caps` at all, and the answer to "can it?" is then a definite
 * no, not an unknown one.
 */

/** `hub_board_save` with `dispatch: true` hands the issue to its assignee. */
export const BOARD_DISPATCH = 'board_dispatch';
/** `hub_spawn` with `join` puts the new agent in a running team (board #382).
 * An older server ignores `join` and spawns the agent standalone, which reads
 * as a success; so a join is refused unless the server says it can. */
export const SPAWN_JOIN = 'spawn_join';
/** `hub_agent_set_team` exists (board #384): a running agent can be moved
 * into a team, or out, at runtime. An older server has no such verb, so the
 * Hub offers no move (drag targets and menu items disabled, with why). */
export const AGENT_TEAM = 'agent_team';

/** `hub_search` with `files: true` lists the files the messages mention (board #432). An older
 * server refuses an empty `grep` before it looks at `files` and answers a worded one with
 * messages, so the Files mode asks for this BEFORE it sends, not after reading an answer. */
export const HUB_FILES = 'hub_files';

/** The definition reads mask every MCP env/header value as `"<set>"`, and their saves keep the
 * stored value for it (board #451). An older server answers `mcp_list`, `registry_list` and
 * `teams_list` WITH the values (into a textarea) and would store the marker as a literal, so
 * none of those six calls is sent without this. */
export const MCP_MASKED = 'mcp_masked';

/** `backends_check` exists (board #492): the Agents page offers its Backends section. An older
 * server answers method-not-found, which must never read as "not installed", so the section is
 * offered only when this is announced, and is absent (not empty) when it is known not to be. */
export const BACKENDS_CHECK = 'backends_check';

/** `backend_settings_list` / `backend_settings_save` exist (board #207): a key for dsh or kiro is set in the
 * app. An older server has neither, so the Settings block is not offered without this. */
export const BACKEND_SETTINGS = 'backend_settings';

/** `hub_board_block` exists and `hub_board_save` keeps `blocked_by` on a create (board #43).
 * An older server ignores the key and files the issue with no edges, which reads as a success,
 * so the Board offers no edge edit without this. */
export const BOARD_BLOCKS = 'board_blocks';

/** `hub_board_note` keeps `agreement: true` and `hub_board_get` derives the current agreement
 * (board #44). An older server ignores the key and stores a plain note, which reads as a
 * success, so the Board offers no agreement without this. */
export const BOARD_AGREEMENT = 'board_agreement';

/** A definition keeps `omp_tools`, omp's own plan/ask/goal/out switch (board #72). An older
 * server ignores the key and saves the rest, which reads as a success while its omp keeps its
 * own defaults, so the switch is offered, and a save carrying it sent, only when announced. */
export const OMP_TOOLS = 'omp_tools';

/** `hub_dashboard` and `hub_ask_counts` exist (board #108): a project's one
 * derived summary and every board's open-ask count. Without it the Board
 * shows no ask chip and never asks. */
export const DASHBOARD = 'dashboard';

/** The project page's doors (board #111): `page_load` and the page head in
 * `hub_dashboard`. Without it the Dashboard draws no project page. */
export const DASHBOARD_PAGE = 'dashboard_page';

/** Board #112: `hub_post` honours `expect_to` (a project page's confirmed recipients). Without it
 * the project page offers no action: its buttons stay inert. */
export const PAGE_ACTIONS = 'page_actions';

/** An agent's question to the person, open until one explicit act closes it (boards #106, #107).
 * Without it the chat draws no ask affordance: an ask is then the plain message an older
 * client shows. */
export const ASKS = 'asks';

/** The gateway's devices (boards #237, #250): `devices_list`, `devices_dismiss` and the
 * `devices_changed` push. Without it the shell's bar reads no device notice. */
export const DEVICES = 'devices';

/** What an older server lacking a capability means for the person, per cap. */
const TOO_OLD: Record<string, string> = {
  [BACKEND_SETTINGS]: 'This server is older than the app. Update the server to set a key here.',
  [BOARD_DISPATCH]: 'This server is older than the app. Update the server to assign.',
  [BOARD_BLOCKS]: 'This server is older than the app. Update the server to edit blockers.',
  [BOARD_AGREEMENT]: 'This server is older than the app. Update the server to post an agreement.',
  [SPAWN_JOIN]: 'This server is older than the app. Update the server to start an agent inside a team.',
  [AGENT_TEAM]: 'This server is older than the app. Update the server to move an agent between teams.',
  [HUB_FILES]: 'This server is older than the app. Update the server to list files.',
  [MCP_MASKED]: 'This server is older than the app and shows MCP secrets. Update the server to see or edit agent, team and MCP definitions.',
  [OMP_TOOLS]: 'This server is older than the app. Update the server to choose omp\u2019s own tools.',
};

/** A login answer's `caps`: the plain, non-empty strings in it, or `[]` for an
 * older server that sends none (or anything that is not a list). */
export function parseCaps(raw: unknown): string[] {
  if (!Array.isArray(raw)) return [];
  return raw.filter((c): c is string => typeof c === 'string' && c !== '');
}

/** True only when the server is KNOWN to lack `cap`: `caps` is undefined while
 * there is no authenticated socket, and an unanswered question is not a no. */
export function lacksCap(caps: string[] | undefined, cap: string): boolean {
  return Array.isArray(caps) && !caps.includes(cap);
}

/** Why a write that needs a server capability did not go (board #377). Both
 * carry a stable `code` so a page can say it in its own words. */
export type CapErrorCode = 'server_too_old' | 'login_pending';

export class CapError extends Error {
  readonly code: CapErrorCode;
  constructor(code: CapErrorCode, message: string) {
    super(message);
    this.name = 'CapError';
    this.code = code;
  }
}

/** Wait for the CURRENT socket's login to answer, if it has not (board #377).
 * Resolves at once when it has. A login that never answers is not waited on
 * forever: after `waitMs` it is `login_pending`. This is the only `await` of
 * the gate; the CHECK (`requireCap`) is a separate, synchronous step so the
 * write that follows it reads the same socket the check did. */
export async function holdForLogin(
  connection: { getCaps(): string[] | undefined; whenCaps(timeoutMs?: number): Promise<string[]> },
  waitMs = 5000,
): Promise<void> {
  if (connection.getCaps() !== undefined) return;
  try { await connection.whenCaps(waitMs); } catch {
    throw new CapError('login_pending', 'The server has not answered its login yet. Try again in a moment.');
  }
}

/** The ONE check for a write that only an up-to-date server can do, bound to
 * the CURRENT authenticated socket (board #377 review, P1-B): an unanswered
 * login is never a yes, and a login that answered without `cap` is a refusal,
 * before anything is sent. SYNCHRONOUS on purpose: the caller sends in the
 * same block that this returns in, so no reconnect can slip between the
 * answer it checked and the socket it writes to. */
export function requireCap(connection: { getCaps(): string[] | undefined }, cap: string): void {
  const caps = connection.getCaps();
  if (caps === undefined) throw new CapError('login_pending', 'The server has not answered its login yet. Try again in a moment.');
  if (!caps.includes(cap)) throw new CapError('server_too_old', TOO_OLD[cap] ?? 'This server is older than the app. Update the server.');
}

/** How long an upload waits for the connection to log in again before it fails as today (board #184).
 * Foreground recovery dials at once when the page is shown again, then backs off 0.5, 1, 1.5, 2, 2.5 s
 * and 3 s gaps (reconnect.ts): 15 s covers that dial and about five retries. */
export const ONLINE_WAIT_MS = 15000;

/** An upload's one wait for the connection (board #184, owner 2026-11-27 10:34: a file picked after the
 * picker sat open failed at once with 'not connected'). It reads ONLY the connection's login signal
 * (`getCaps()` is defined exactly while the current socket is logged in; `whenCaps` resolves when a
 * login answers): no second notion of connected, and it never dials, foreground recovery does
 * (websocket-client.md). Resolves at once when online. After `waitMs` it rejects with the error
 * `call()` gives today ('not connected', DISCONNECTED); on `signal` it rejects with an AbortError.
 * `onWaiting` is told only when it does wait. Not in `call()`: every poller and page goes through
 * that door, and an RPC there must still fail fast. */
export async function whenOnline(
  connection: { getCaps(): string[] | undefined; whenCaps(timeoutMs?: number): Promise<string[]> },
  signal?: AbortSignal, onWaiting?: () => void, waitMs = ONLINE_WAIT_MS,
): Promise<void> {
  if (connection.getCaps() !== undefined) return;
  const aborted = () => new DOMException('aborted', 'AbortError');
  if (signal?.aborted) throw aborted();
  onWaiting?.();
  let onAbort = () => {};
  const stop = new Promise<never>((_, reject) => { onAbort = () => reject(aborted()); signal?.addEventListener('abort', onAbort, { once: true }); });
  try {
    await Promise.race([connection.whenCaps(waitMs), stop]);
    // A login and a cancel can land in one turn (validator-2, #184 note 13): the cancel wins, so the
    // caller starts nothing for an upload that was retired while it waited.
    if (signal?.aborted) throw aborted();
  } catch (e) {
    if ((e as DOMException)?.name === 'AbortError') throw e;
    throw Object.assign(new Error('not connected'), { code: 'DISCONNECTED' });
  } finally { signal?.removeEventListener('abort', onAbort); }
}
