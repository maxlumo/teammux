// Every RPC this client can make, declared ONCE.
//
// `createWsApi(connection)` binds the whole surface to one Connection: each
// wrapper closes over that handle, so a call cannot wander to whichever
// connection happens to be current when its promise settles. The wire — method
// names, parameter shapes, per-call timeouts, return types — is the server's
// contract (docs/requirements/api-contracts/websocket-rpc.md) and is not
// this split's business to change (board #335 ①).
//
// Shapes mirror the Rust structs (src-tauri/src/tmux.rs). If a field changes
// server-side, change it here — every consumer then fails to type-check
// instead of silently reading `undefined`.
import type { AgentLabel } from '../hub/names.ts';
import type { ProjectRow } from '../projects/projects.ts';
import type { BackendInfo } from './agents.ts';
import type { SystemStatus as SystemStatusReading } from '../system/system.ts';
import type { Connection, TeamMessage } from './connection.ts';
import { createLane, fileBytesFor, previewBytes, readPieces } from './file-bytes.ts';
import { AGENT_TEAM, BACKEND_SETTINGS, BOARD_AGREEMENT, BOARD_BLOCKS, BOARD_DISPATCH, CapError, HUB_FILES, MCP_MASKED, OMP_TOOLS, SPAWN_JOIN, holdForLogin, requireCap } from './login-caps.ts';

// ─── Protocol types ──────────────────────────────────────────────────────

/** A Files answer, checked at the door (board #432 review). A server that predates Files mode
 * ignores `files: true` and answers `{ messages }`; that must reach the caller as "this server
 * cannot list files", never as an empty list. The error carries `code: 'files-unsupported'`. */
export function filesAnswer(raw: unknown): { files: FileMention[]; next: number | null; scanned: number } {
  const r = raw as { files?: unknown; next?: unknown; scanned?: unknown } | null;
  const row = (f: unknown) => !!f && typeof f === 'object'
    && typeof (f as FileMention).path === 'string' && (f as FileMention).path !== '' && typeof (f as FileMention).room === 'string'
    && typeof (f as FileMention).id === 'string' && Number.isInteger((f as FileMention).seq)
    && Number.isInteger((f as FileMention).count) && (f as FileMention).count >= 1;
  if (!r || typeof r !== 'object' || !Array.isArray(r.files) || !r.files.every(row)
    || (r.next !== null && !(Number.isInteger(r.next) && (r.next as number) > 0))
    || !(Number.isInteger(r.scanned) && (r.scanned as number) >= 0)) {
    throw Object.assign(new Error('this server does not list files: its hub_search answered without a file page'), { code: 'files-unsupported' });
  }
  return r as { files: FileMention[]; next: number | null; scanned: number };
}

/** One file a room's messages mention (board #432, Files mode), as `hub_search` with `files`
 * answers: the NEWEST mention names the row (`id`/`seq`/`ts`/`from`/`room`, to jump to it);
 * `count` is its mentions in the scanned range only. */
export interface FileMention {
  path: string;
  line: number | null;
  col: number | null;
  room: string;
  id: string;
  seq: number;
  ts: number;
  from: string;
  count: number;
}

export interface TmuxSession {
  name: string;
  windows: number;
  attached: boolean;
  created: string;
  last_opened?: number;
}
export interface TmuxPane {
  session: string;
  window: number;
  pane: number;
  width: number;
  height: number;
  current_command: string;
  window_name: string;
  pane_title: string;
  current_path: string;
  active: boolean;
  child_cmd?: string; // omitted when the pane runs a bare shell
  /** The agent CLI the pane's processes run (backend name, board #260);
   * omitted for anything else. The server's one verdict — never re-derive it. */
  agent?: string;
}

// Project hub (agents-v2): per-project chat + derived agent states + spawn.
// Same desktop-only degradation contract as project_* / team_*. Chat pushes
// ride the existing team_message channel (each message carries its room —
// a project's room is `proj:<session>`).
export interface HubAgent {
  window: number;
  /** The PHYSICAL name (window, home, every key the client holds; board #20). */
  name: string;
  /** What is shown and typed for it (board #20/#21); the physical name when it
   * has none. Absent on an older server. */
  label?: string;
  /** Its previous labels, which still reach it. */
  aliases?: string[];
  command: string;
  agent: string | null;
  /** True when the window is a MANAGED agent — spawned from the registry into
   * an isolated home under `<workspace>/.tmm/agents/<name>/`. Only these are
   * chat participants; direct windows (shells, agents the user started by
   * hand) exist in the terminal drawer only. */
  managed: boolean;
  /** The configured team path this window was started as part of (board #74);
   * null for a solo agent. The roster groups by root path; hover/ARIA retain
   * the full sub-team identity. */
  team?: string | null;
  /** In `team` by a runtime JOIN, not by the team's definition (board #382):
   * a team restart leaves it as it is, a team stop stops it. Absent on older
   * servers. */
  joined?: boolean;
  /** …but a fork of a member that team still defines (board #311): a team
   * restart restarts it too. Absent on older servers, which do not. */
  restarts_with_team?: boolean;
  state: string;
  detail: string;
  since: number;
  /** queue|steer the session RUNS now, derived from its pane (board #271);
   * null where the backend has no such choice. */
  input_mode?: 'queue' | 'steer' | null;
  /** The soonest pending wake addressed to this agent (board #275): when
   * (unix seconds), who set it, how many more follow; null when none. */
  wake?: HubWake | null;
}
export interface HubWake { due_at: number; from: string; more: number }
/** A room's unread summary above the reader's watermark (board #322): the
 * messages `rooms::news_kind` calls news. A room with none is absent. */
export interface RoomUnread { count: number; first_seq: number; last_seq: number }
/** The watermark per room: the last read seq, or a legacy ts. */
export type ReadMark = { seq: number } | { ts: number };
/** The server's PERSISTED read mark of a room (board #334). */
export interface ServerMark { seq: number; ts: number }
/** What `hub_board_save` answers (board #377). `dispatch` is absent unless the
 * request asked for a hand-off AND there was somebody to tell: `sent` (typed
 * into a pane), `offline` (saved, nothing typed to anyone) or `failed` (saved,
 * and the post itself failed: an answer, never an error, because the issue
 * exists and a retry must not file it twice). */
export interface BoardSaveAnswer {
  ok: boolean;
  id: number;
  /** The server's `updated_at` this save wrote (board #148; absent from an older server). */
  updated_at?: number;
  dispatch?: 'sent' | 'offline' | 'failed';
  dispatch_error?: string;
  /** `hub_post`'s own rows (#347): which names no pane received, and why. */
  offline?: { name: string; why: string }[];
}

/** One page of the chat page's light list (board #269): each issue's number, its ref (the gateway's
 * `projects::issue_ref`) and status; `next` is where the next page begins, absent at the end. */
export interface BoardRefsPage {
  issues: { id: number; ref: string; status: string }[];
  next?: number;
}

/** The project task board: session-scoped issues in four fixed columns.
 * Humans write issues here; agents read and update them via `tmm board`. */
export interface BoardIssue {
  /** Session-local durable number: every project starts at 1; the DB row key is hidden. */
  id: number;
  title: string;
  body: string;
  status: string;
  assignee: string;
  created_by: string;
  created_at: number;
  updated_at: number;
  /** Original title/body may change only while unassigned and before any Agent activity. */
  editable: boolean;
  /** A count in the list; the thread in `hub_board_get` (board #44: in row-id
   * order, `n` its position, `agreement` declared at write, `superseded_by`
   * the next agreement's `n` for an earlier one). */
  notes: number | { author: string; body: string; at: number; n?: number; agreement?: boolean; superseded_by?: number | null }[];
  /** Board #44: the newest agreement note, derived by the server; null when
   * there is none. Absent on an older server. */
  agreement?: { n: number; author: string; body: string; at: number } | null;
  /** Board #43: the blockers' numbers, in order, and whether ANY is not done
   * (derived by the server on every read). Absent on an older server. */
  blocked_by?: number[];
  blocked?: boolean;
}
/** Per-column counts on every returned row (server-side zero-filled over the
 * four fixed statuses) plus an explicit total — "is this board empty" is one
 * field, never a client-side sum. */
export interface BoardCountRow {
  todo: number;
  doing: number;
  review: number;
  done: number;
  total: number;
}
export interface HubActivityEvent {
  ts: number;      // epoch ms — merges directly with chat message timestamps
  /** The window NAME — the agent's identity (board #120; it was the tmux
   * window index, which renumber-windows reassigns). */
  window: string;
  /** tool = a hook tool call, status = `tmm status`, notif = a lifecycle hook,
   * prompt = a prompt the agent accepted (userPromptSubmit), warn = a line we
   * typed that the agent never echoed back, steered = lines typed into a busy
   * steer-mode turn, which owe no echo (board #276; `deliveries[].msg` names
   * them). */
  kind: 'tool' | 'status' | 'notif' | 'prompt' | 'warn' | 'steered';
  /** For `tool` events this is the ARGUMENT (a path, a command); the tool's
   * name is `tool`. For every other kind it is the whole line. */
  text: string;
  /** `tool` events only: the tool's name ("Edit", "execute_bash"). */
  tool?: string;
  /** `prompt` events only: 'app' when the text is the line this app typed into
   * the pane (the delivery receipt), 'local' when typed at the keyboard,
   * 'cli' when the CLI submitted it by itself (board #13; `text` is then the
   * summary the server chose to show). */
  via?: 'app' | 'local' | 'cli';
  /** The delivery rows this event is about (board #249): the rows a `prompt`
   * echo settled, or the one row a `warn` reported. `id` is the row (the one
   * correlation key); `msg` the chat message it carries, where one exists.
   * Absent when there are none and on rows before v24. */
  deliveries?: { id: number; msg?: string }[];
  /** `status` events only: the state the agent declared. The `text` is its note
   * — what it says it is doing — which is the half a human reads. */
  state?: 'working' | 'waiting' | 'blocked';
  /** The durable log's row id — half of the paging cursor (ts, id): a busy
   * turn writes several events in one millisecond, so ts alone cannot
   * address a position (board #9). Absent on rows from pre-paging servers. */
  id?: number;
}
export interface RegAgent {
  name: string;
  backend: string;
  model: string;
  effort?: string;
  /** What a line typed while it is busy does (board #245); absent = queue.
   * `steer` only on a backend whose `backends_list` entry has `input_modes`. */
  input_mode?: 'queue' | 'steer';
  /** omp's own plan, ask, goal and out tools (board #72); absent = off. */
  omp_tools?: boolean;
  system: string;
  skills: string;
  mcp: string;
}
/** An agent TEAM (board #74): each member is a bare coding agent configured
 * inline, a custom registry agent inherited through `base`, or a sub-team. */
export interface TeamMember {
  name: string;
  base: string;
  /** Another team included whole (nesting); `role` is then a brief for all
   * of its members. name/base/agent are ignored for this kind. */
  team?: string;
  role: string;
  /** Model / effort / input-mode overrides for a derived member; empty = the
   * base's (input mode: board #254, `queue` | `steer`). */
  model?: string;
  effort?: string;
  input_mode?: '' | 'queue' | 'steer';
  /** Complete definition for the bare source. Registry/sub-team sources leave
   * this null and inherit their prompt, Skills and MCP unchanged. */
  agent?: RegAgent | null;
}
export interface RegTeam {
  name: string;
  description: string;
  members: string;
  /** Board #155: the server's revision of the stored team (a read), or the one a save was read
   * at (`base`); an older server sends none. */
  rev?: string;
  base?: string;
}
// Central skills / MCP assets — referenced from agent defs by name.
export interface RegSkill {
  name: string;
  source: string;
  description: string;
  synced_at?: number;
}
export interface RegMcpServer {
  name: string;
  def: string;
}

export function httpOriginForWs(url: string): string {
  const parsed = new URL(url);
  const protocol = parsed.protocol === 'wss:' ? 'https:' : 'http:';
  const path = parsed.pathname.replace(/\/+$/, '');
  const downloadBasePath = path.endsWith('/ws') ? path.slice(0, -3) : path;
  return `${protocol}//${parsed.host}${downloadBasePath}`;
}

export function createWsApi(connection: Connection) {
  // A closure on the handle, not a method: `call` carries its connection with
  // it, which is the whole point of binding the API to one object.
  const { call } = connection;

  const listSessions = () => call<TmuxSession[]>('list_sessions');
  const listPanes = (session: string) => call<TmuxPane[]>('list_panes', { session });
  // Single round-trip alternative for callers (Sessions page) that need both
  // the session list AND all their panes — saves N+1 RPCs vs listSessions
  // followed by N × listPanes.
  const listSessionsWithPanes = () => call<{ sessions: TmuxSession[]; panes: TmuxPane[] }>('list_sessions_with_panes');
  const capturePane = (target: string, lines?: number) => call('capture_pane', { target, lines });
  const sendKeys = (target: string, keys: string, literal = true) => call('send_keys', { target, keys, literal });
  const pasteText = (target: string, text: string) => call('paste_text', { target, text });
  /** The scratch terminal's session (board #324): ensure it and get its pane
   * target, or kill it. The server decides ownership; a name held by anything
   * else is refused with the reason. */
  const scratchSession = () => call<{ session: string; target: string }>('scratch_session', {});
  const scratchKill = () => call<{ killed: boolean }>('scratch_kill', {});
  /** Board #337: free the reserved session name from the project holding it,
   * on the reader's confirmation. The project is the one the REFUSAL named
   * (its error data) — the server renames only if it still declares that
   * session, so what the reader approved is what happens. */
  const scratchRelease = (projectId: string, session: string) =>
    call<{ released: boolean; project: string; renamed_to: string }>('scratch_release', { projectId, session });
  const newSession = (name: string, path?: string, command?: string) => call('new_session', { name, path, command });
  const killSession = (name: string) => call('kill_session', { name });
  const newWindow = (session: string) => call('new_window', { session });
  const killWindow = (target: string) => call('kill_window', { target });
  const paneCommand = (target: string) => call('pane_command', { target });
  const resizePane = (target: string, cols: number, rows: number) => call('resize_pane', { target, cols, rows });
  const setSocket = (socket: string) => call('set_socket', { socket });
  const getBookmarks = () => call('get_bookmarks');
  const saveBookmarks = (bookmarks: string[]) => call('save_bookmarks', { bookmarks });
  const getPrefs = () => call('get_prefs');
  const setPref = (key: string, value: unknown) => call('set_pref', { key, value });

  // File system
  const fsCwd = (session: string) => call('fs_cwd', { session });
  const fsList = (path: string, show_hidden = false) => call('fs_list', { path, show_hidden });
  const fsStat = (path: string) => call('fs_stat', { path });
  /** Board #144: an agent's reference not found at the project root, searched where it ends
   * (the server derives the root from the session; capability `path_find`). */
  const fsFindTail = (session: string, ref: string) => call<{ root: string; matches: string[]; more: boolean; stopped?: 'time' | 'dirs' | 'unreadable' }>('fs_find_tail', { session, ref });
  const fsRead = (path: string) => call('fs_read', { path });
  const fsWrite = (path: string, content: string) => call('fs_write', { path, content });
  const fsMkdir = (path: string) => call('fs_mkdir', { path });
  const fsDelete = (path: string) => call('fs_delete', { path });
  const fsRename = (from: string, to: string) => call('fs_rename', { from, to });
  // A file's bytes take ONE road function (board #265, core/file-bytes.ts): the door or pieces of 96,000 B,
  // never the whole file in one frame (the gateway keeps fs_download for apps older than #265; this app has no caller).
  // One lane per connection: its pieces take turns with each other, never with another gateway's (reviewer note 57).
  const pieceLane = createLane();
  const fileRoads = () => fileBytesFor(connection, (path) => fsDownloadHttp(path), pieceLane);
  const filePreview = (path: string, wanted: () => boolean) => previewBytes(fileRoads(), path, wanted);
  const filePieces = (path: string, wanted: () => boolean) => readPieces(fileRoads(), path, wanted);

  /** `motion: true` asks for a Motion Photo's video window (board #133): the server finds it
   * and signs it with the stream lifetime; the client never names offsets.
   * `stream: true` asks for a media-lived signature — a `<video>` keeps
   * re-requesting the same URL for the whole playback (board #182); a plain
   * download URL is fetched at once and dies in a minute. */
  const fsDownloadUrl = (path: string, opts: { stream?: boolean; motion?: boolean } = {}) =>
    call<{ url: string; name: string }>('fs_download_url', opts.motion ? { path, motion: true } : opts.stream ? { path, stream: true } : { path });
  const fsConvert = (path: string, format = 'html') => call('fs_convert', { path, format });
  const gitCmd = (subcmd: string, args: string[] = [], cwd?: string) => call<{ code: number; stdout: string; stderr: string }>('git', { subcmd, args, cwd });

  // Declarative projects (desktop server only — state.db is not built for
  // mobile). Like team_*, these reject with method-not-found on a server without
  // support and the Projects section hides itself.
  const projectList = (includeArchived = false) =>
    call<{ projects: ProjectRow[] }>('project_list', { include_archived: includeArchived });
  const projectCreate = (path: string, opts: { name?: string; session?: string; agent?: string } = {}) =>
    call('project_create', { path, ...opts });
  const projectAdopt = (session: string, name?: string) => call('project_adopt', { session, name });
  const projectUp = (id: string) => call('project_up', { id });
  const projectDown = (id: string) => call('project_down', { id });
  /** Rename a project. The tmux SESSION follows the name (it is what the Terminal
   * and `tmux ls` show), except on an adopted project whose session name is its
   * owner's. `session` is the name it ended up with. The chat room does NOT move —
   * it is recorded on the project — and the previous session name keeps resolving,
   * so agents already running with `TMM_PROJECT` set are unaffected. */
  const projectRename = (id: string, name: string) =>
    call<{ id: string; name: string; session: string; session_renamed: boolean }>(
      'project_rename', { id, name },
    );
  const projectArchive = (id: string, archived = true) => call('project_archive', { id, archived });
  /** Forget a project: kills its session and deletes its agents' isolated homes.
   * `projectArchive` is the reversible "hide it" verb; this one is not. */
  const projectDelete = (id: string) => call('project_delete', { id });
  const projectAutostart = (id: string, autostart: boolean) => call('project_autostart', { id, autostart });
  /** The restore's manual door (board #422 round 4; its UI door, board #211): `run` restores what the
   * evidence names now, `dismiss` clears a same-boot loss notice and keeps the evidence, `show` reads. */
  const projectRestore = (action: 'show' | 'run' | 'dismiss', lossGen?: number, lossNames?: string[]) =>
    call<Record<string, unknown>>('project_restore', { action, ...(lossGen === undefined ? {} : { loss_gen: lossGen }), ...(lossNames ? { loss_names: lossNames } : {}) });
  /** The app shell's bar reads a standing loss here (board #211): a READ, so a server frozen on its
   * storage still shows it; one meta row when nothing is lost. */
  const restoreLoss = () => call<Record<string, unknown>>('project_restore', { action: 'loss' });
  /** The gateway's devices and their notices, and who asks (board #250; cap `devices`). */
  const devicesList = () => call<Record<string, unknown>>('devices_list', {});
  /** Dismiss the device notices up to `upto` (an admin only, never one about the caller). */
  const devicesDismiss = (upto: number) => call<Record<string, unknown>>('devices_dismiss', { upto });
  /** `re` (board #290): the id or seq of a message of this room to quote;
   * the server puts its quote token after the body's leading addresses. `expectTo` (board #112,
   * leader note 15 F4): a project page's post, delivered ONLY if the server resolves the body to
   * that set now; otherwise `{ recipients_changed }` and nothing stored. */
  const hubPost = (session: string, body: string, from = 'human', re?: string, expectTo?: readonly string[], id?: string) =>
    call<{ seq?: number; offline?: { name: string; why: string }[]; recipients_changed?: string[]; duplicate?: boolean }>('hub_post', {
      session, body, from, ...(re ? { re } : {}), ...(expectTo ? { expect_to: [...expectTo] } : {}), ...(id ? { id } : {}),
    });
  /** Type a slash command into an agent's pane VERBATIM — no stamp, no sender, no
   * @address. `/model`, `/clear`, `/compact` are interpreted by the agent's CLI and
   * only when they are the whole line, so they cannot go through hub_post's
   * delivery. `agent` is a window name or 'all'; the room records it as a lifecycle
   * line, not a message. */
  const hubCommand = (session: string, agent: string, text: string) =>
    call<{ sent: string[]; command: string }>('hub_command', { session, agent, text });
  /** Read the project chat. `sinceTs` (exclusive) is the incremental poll;
   * `beforeSeq` walks BACKWARDS one page at a time (board #9) — `seq` is the
   * bus's own stable cursor, carried on every message. The response hands back
   * `oldest_seq` (this page's cursor for the next walk) and `has_more`. */
  const hubLog = (session: string, sinceTs = 0, limit = 100, beforeSeq = 0) =>
    call<{ messages: TeamMessage[]; has_more?: boolean; oldest_seq?: number }>(
      'hub_log',
      beforeSeq > 0 ? { session, limit, before_seq: beforeSeq } : { session, since_ts: sinceTs, limit },
    );
  /** The page of a room AROUND one of its messages (board #322, the centre's
   * jump): `limit / 2` rows from `seq` on and the rest before it, plus
   * `newer_more` — newer rows exist, so this page is a history window, not the
   * tail. `oldest_seq` and `has_more` continue the backward walk as usual. */
  const hubLogAround = (session: string, seq: number, limit = 100) =>
    call<{ messages: TeamMessage[]; has_more?: boolean; newer_more?: boolean; oldest_seq?: number }>(
      'hub_log', { session, limit, around_seq: seq },
    );
  /** Search the room's FULL history (board #432): substring, ASCII-case-insensitive, over body and
   * sender. `all` = every term must match (the Hub's search box); the server's default, and `tmm
   * log --grep`, is any term. `global` = every room of this server; each hit names its `room`.
   * `from` = only the messages SENT by that name (the Hub's agent filter scopes its search by sender).
   * The newest `limit` hits come back oldest first, `more` = older hits exist. A server that
   * cannot read its store answers with an ERROR, which is not "no matches". */
  const hubSearch = (session: string, grep: string[], opts: { all?: boolean; global?: boolean; from?: string; limit?: number } = {}) =>
    call<{ messages: TeamMessage[]; more?: boolean }>('hub_search', {
      session, grep, ...(opts.all ? { all: true } : {}), ...(opts.global ? { global: true } : {}),
      ...(opts.from ? { from: opts.from } : {}), ...(opts.limit ? { limit: opts.limit } : {}),
    });
  /** The files the room's messages mention, newest first (board #432, Files mode): the same
   * `hub_search` door with `files`. `grep` narrows the PATHS and may be empty; `before` is the
   * cursor a previous page returned as `next` (null = nothing older). `limit` is a SOFT count of
   * distinct files: a page ends after the message that reaches it. Each row is the file's newest
   * mention; `count` is its mentions in the scanned range only. */
  const hubFiles = async (session: string, grep: string[], opts: { all?: boolean; global?: boolean; from?: string; limit?: number; before?: number } = {}) => {
    // The server must SAY it can (`hub_files`) before anything is sent: an older one refuses the
    // EMPTY query (the default way into Files) as a bad request and answers a worded one with
    // messages, and neither reads as "cannot list files" from the answer alone.
    await holdForLogin(connection);
    try { requireCap(connection, HUB_FILES); } catch (e) {
      if (e instanceof CapError && e.code === 'server_too_old') throw Object.assign(new Error('this server does not list files: its login answer lacks `hub_files`'), { code: 'files-unsupported' });
      throw e;
    }
    return filesAnswer(await call<unknown>('hub_search', {
      session, grep, files: true, ...(opts.all ? { all: true } : {}), ...(opts.global ? { global: true } : {}),
      ...(opts.from ? { from: opts.from } : {}), ...(opts.limit ? { limit: opts.limit } : {}),
      ...(opts.before ? { before_seq: opts.before } : {}),
    }));
  };
  /** Deleting a message is two steps. `hubMsgArchive` HIDES it — the message stays in
   * the room's store, so a restore costs nothing — and `hubMsgPurge` is the step that
   * forgets it for good. Only the second one destroys anything. */
  const hubMsgArchive = (session: string, ids: string[]) =>
    call<{ archived: number }>('hub_msg_archive', { session, ids });
  const hubMsgRestore = (session: string, ids: string[]) =>
    call<{ restored: number }>('hub_msg_restore', { session, ids });
  const hubMsgPurge = (session: string, ids: string[]) =>
    call<{ deleted: number }>('hub_msg_purge', { session, ids });
  /** Newest message timestamp (ms) per room: `{ "<room>": ts }`. One call for every
   * room, so the sidebar can order projects by conversation without asking per
   * project. */
  const hubRooms = () =>
    call<{ rooms: Record<string, number>; states?: Record<string, string> }>('hub_rooms', {});
  /** `marks` is the persisted server mark of every asked room that has one —
   * never the effective watermark the count was read from (board #334). */
  const hubUnread = (rooms: Record<string, ReadMark | Record<string, never>>) =>
    call<{ rooms: Record<string, RoomUnread>; marks?: Record<string, ServerMark> }>('hub_unread', { rooms });
  /** The human read these rooms (board #334): moves each room's ONE server
   * mark forward. The answer is the persisted marks — the ACK; a room absent
   * from it wrote nothing. Only the human's clients call this, never tmm. */
  const hubRead = (rooms: Record<string, ReadMark>) =>
    call<{ rooms: Record<string, ServerMark> }>('hub_read', { rooms });
  // ── Server system vitals (board #56) ────────────────────────────────────────
  /** One low-frequency reading of the machine the SERVER runs on (cpu/mem/root
   * disk — `src-tauri/src/system_status.rs` is the authority on the shape).
   * Null instead of a rejection on ANY failure: a mobile or older server
   * answers method-not-found, and the corner's contract is "a failed ask keeps
   * the last reading / nothing renders before the first" — an exception here
   * would be the one thing the fail-soft chain cannot absorb. */
  const systemStatus = (): Promise<SystemStatusReading | null> =>
    call<SystemStatusReading>('system_status', {}).catch(() => null);
  /** What is hidden in this room, newest first. Each row carries the message itself,
   * so the archive view needs no second lookup. */
  const hubArchive = (session: string) =>
    call<{ messages: TeamMessage[] }>('hub_archive', { session });
  /** `labels` (board #20): every agent of the project with a label, stopped
   * ones included, `[{agent, label, aliases}]`; absent on an older server. */
  const hubAgents = (session: string) =>
    call<{ agents: HubAgent[]; labels?: AgentLabel[] }>('hub_agents', { session });
  /** Without `opts`: every issue with its body (the Board page). With `view: 'refs'` (board #269): one page of the
   * light list, `{issues: [{id, ref, status}], next?}`, issues numbered above `after`; an older gateway ignores
   * the view and answers the full board, which `boardRefs` (hub/board-refs.ts) maps the same way. */
  function boardList(session: string): Promise<{ issues: BoardIssue[]; statuses: string[] }>;
  function boardList(session: string, opts: { view: 'refs'; after?: number }): Promise<BoardRefsPage>;
  function boardList(session: string, opts?: { view: 'refs'; after?: number }) {
    return call<{ issues: BoardIssue[]; statuses: string[] } | BoardRefsPage>('hub_board_list', { session, ...opts });
  }
  /** Issue counts for EVERY project's board in one call (board #39) — the Board
   * sidebar's grouped read, like hubRooms: no session param, answered before the
   * per-session gate. A project with an EMPTY board is ABSENT from the map
   * (absence = hide), so callers must not expect all-zeros rows. */
  const boardCounts = () =>
    call<{ counts: Record<string, BoardCountRow> }>('hub_board_counts', {});
  /** Every board's OPEN-ask count, keyed by the project's room, in one grouped
   * read (board #108, cap `dashboard`); a room with none is absent. */
  const askCounts = () =>
    call<{ counts: Record<string, number> }>('hub_ask_counts', {});
  /** One project's derived summary (board #108, cap `dashboard`). */
  const dashboard = (session: string) =>
    call<Record<string, unknown>>('hub_dashboard', { session });
  /** Board #107: the room's asks (board #106, cap `asks`), oldest first —
   * every one with `all`. The answer carries the project's labels. */
  const hubAskList = (session: string, all = true) =>
    call<{ asks: AskRow[]; labels?: unknown }>('hub_ask_list', { session, all });
  /** The person's answer: an option, text, or both. A closed ask is ANSWERED
   * `{applied: false, refused, ask}` with the winner's row, never an error. */
  const hubAskAnswer = (session: string, seq: number, option?: string, text?: string) =>
    call<AskClose>('hub_ask_answer', { session, seq, ...(option ? { option } : {}), ...(text ? { text } : {}) });
  const hubAskDismiss = (session: string, seq: number) =>
    call<AskClose>('hub_ask_dismiss', { session, seq });
  /** Board #298: the person closes the ask without a refusal (its own method: an older server
   * refuses it by name). */
  const hubAskSkip = (session: string, seq: number) =>
    call<AskClose>('hub_ask_skip', { session, seq });
  /** Board #296: the pending wakes, every project's (`all`), soonest first, each with its project's name;
   * the read `tmm wake list --all` makes. A store that could not be read is an error, never []. */
  const hubWakeList = (session: string, all = true) =>
    call<{ wakes: WakeRow[] }>('hub_wake_list', { session, all });
  /** Board #269 row 2: `page` asks for the thread in pages (view 'page'): the head with its newest notes, or with
   * `before` only the notes below that number (`{notes}`). An older gateway ignores the view and answers the whole
   * thread, which the Board shows as before. */
  const boardGet = (session: string, id: number, page?: { before?: number }) =>
    call<BoardIssue>('hub_board_get', page ? { session, id, view: 'page', ...(page.before ? { before: page.before } : {}) } : { session, id });
  /** Create (no id) or patch (id + only the fields to change). `who` records the
   * actor; the UI always says 'human'. */
  type BoardFields = { id?: number; title?: string; body?: string; status?: string; assignee?: string; dispatch?: boolean };
  const boardSave = Object.assign(
    async (session: string, fields: BoardFields) => {
      // A save that asks the server to hand the issue over (board #377) is the
      // ONE write that needs `board_dispatch`: an older server stores the label
      // and ignores the flag, which reads as a success nobody is told about.
      // The check is SYNCHRONOUS and sits in the same block as the write, so no
      // reconnect can slip between the answer it read and the socket it writes
      // to; an unanswered login is refused here, never treated as a yes.
      if (fields.dispatch) requireCap(connection, BOARD_DISPATCH);
      return call<BoardSaveAnswer>('hub_board_save', { session, who: 'human', ...fields });
    },
    {
      /** What the save must WAIT for before it can be sent: the current socket's
       * login, for a flagged save. The runtime's gate (`server-runtime.gateApi`)
       * runs this, and when the wait ends it re-checks ITS OWN right to write in
       * the same synchronous step that sends the frame — a runtime that detached
       * or froze while the write waited sends nothing, and the caller gets the
       * refusal. Nothing here retries a refused write. */
      hold: (_session: string, fields: BoardFields): Promise<void> | undefined =>
        fields.dispatch ? holdForLogin(connection) : undefined,
    },
  );
  /** A note, or (board #44) one DECLARED the issue's current agreement as it is
   * written. That needs `board_agreement` on the current socket's login (the
   * #377 gate: the runtime waits for an unanswered login, the check is
   * synchronous in the block that sends); a plain note needs nothing. */
  const boardNote = Object.assign(
    async (session: string, id: number, body: string, opts?: { agreement?: boolean }) => {
      if (opts?.agreement) requireCap(connection, BOARD_AGREEMENT);
      return call<{ ok: boolean }>('hub_board_note', { session, id, body, who: 'human', ...(opts?.agreement ? { agreement: true } : {}) });
    },
    {
      hold: (_session: string, _id: number, _body: string, opts?: { agreement?: boolean }): Promise<void> | undefined =>
        opts?.agreement ? holdForLogin(connection) : undefined,
    },
  );
  const boardDelete = (session: string, id: number) =>
    call<{ ok: boolean }>('hub_board_delete', { session, id });
  /** Add or remove blocking edges of one issue (board #43). Needs
   * `board_blocks` on the current socket's login (the #377 gate: the runtime
   * waits for an unanswered login, the check is synchronous in the block that
   * sends). The server refuses a cycle, a self-edge or another board's number
   * with nothing written. */
  const boardBlock = Object.assign(
    async (session: string, id: number, edit: { add?: number[]; remove?: number[] }) => {
      requireCap(connection, BOARD_BLOCKS);
      return call<{ ok: boolean; added: number[]; removed: number[]; issue?: BoardIssue | null }>('hub_board_block', { session, id, ...edit, who: 'human' });
    },
    { hold: (): Promise<void> | undefined => holdForLogin(connection) },
  );
  /** Read the activity feed. Newest page by default; `before` walks backwards
   * with the exact (ts, id) pair the previous page's `oldest` handed back. */
  const hubActivity = (
    session: string,
    sinceTs = 0,
    opts: { limit?: number; before?: { ts: number; id: number } } = {},
  ) =>
    call<{
      events: HubActivityEvent[];
      has_more?: boolean;
      oldest?: { ts: number; id: number } | null;
      total?: number;
      first_ts?: number;
    }>('hub_activity', {
      session,
      since_ts: sinceTs,
      ...(opts.limit ? { limit: opts.limit } : {}),
      ...(opts.before ? { before_ts: opts.before.ts, before_id: opts.before.id } : {}),
    });
  /** `join` (board #382): a team running in this project the agent joins at
   * runtime; '' = standalone. A JOIN needs `spawn_join` (reviewer P1-A on
   * 56a3ad44): an older server ignores the key and spawns the agent outside
   * the team, a success nobody asked for, so the join is refused here, before
   * anything is sent, unless the CURRENT socket's login announced it. The same
   * gate as a flagged board save (#377): the runtime waits for an unanswered
   * login (`hold`) and re-checks its own right to write in the step that
   * sends; the check itself is synchronous, in the block that writes. A
   * standalone spawn is not gated. */
  const hubSpawn = Object.assign(
    async (session: string, agent: string, brief = '', by = '', join = '') => {
      if (join) requireCap(connection, SPAWN_JOIN);
      return call<{ window_name: string; pane: string; backend: string; team?: string | null }>(
        'hub_spawn', { session, agent, brief, by, ...(join ? { join } : {}) });
    },
    {
      hold: (_session: string, _agent: string, _brief = '', _by = '', join = ''): Promise<void> | undefined =>
        join ? holdForLogin(connection) : undefined,
    },
  );
  /** Start a configured agent TEAM (board #74): every member spawns as an
   * ordinary managed agent with its role block; one failure does not stop the
   * others and comes back in `errors`. */
  const hubSpawnTeam = (session: string, team: string, brief = '', by = '') =>
    call<{ team: string; spawned: { name: string; window_name: string; pane: string | null }[]; errors: { name: string; error: string }[] }>(
      'hub_spawn_team', { session, team, brief, by }, 120000);
  /** Kill one agent's window. The declaration survives, so it can come back. */
  const hubAgentStop = (session: string, agent: string) =>
    call<{ stopped: string }>('hub_agent_stop', { session, agent });
  /** Eject an agent: stop it, drop its slot, delete its isolated home. */
  const hubAgentRemove = (session: string, agent: string) =>
    call<{ agent: string; slot_removed: boolean; home_removed: boolean }>('hub_agent_remove', { session, agent });
  /** Cancel the turn an agent is running (Escape into its pane, server-side, so
   * the CLI and the UI share one implementation). */
  const hubAgentInterrupt = (session: string, agent: string) =>
    call<{ interrupted: string }>('hub_agent_interrupt', { session, agent });
  /** Move a running agent's RUNTIME team (board #384): `team` = a team of
   * this project, '' to leave. Needs `agent_team` on the current socket's
   * login (the #377 gate: the runtime waits for an unanswered login, the
   * check is synchronous in the block that sends); an older server has no
   * such verb. */
  const hubAgentSetTeam = Object.assign(
    async (session: string, agent: string, team: string) => {
      requireCap(connection, AGENT_TEAM);
      return call<{ agent: string; team: string | null; left: string | null; changed: boolean; untold?: string[]; unread?: string | null }>('hub_agent_set_team', { session, agent, team });
    },
    { hold: (): Promise<void> | undefined => holdForLogin(connection) },
  );
  /** Switch a running agent's queue|steer mode for THIS session (board #271):
   * its CLI's own live toggle; a restart returns to the configured mode.
   * `changed` is false when it already ran `mode`. */
  const hubAgentInputMode = (session: string, agent: string, mode: 'queue' | 'steer') =>
    call<{ agent: string; mode: 'queue' | 'steer'; changed: boolean }>('hub_agent_input_mode', { session, agent, mode });
  /** Kill and bring back. `resumed` is false when the agent had to start a fresh
   * conversation because the project declaration did not have it yet. */
  const hubAgentRestart = (session: string, agent: string) =>
    call<{ restarted: string; resumed: boolean }>('hub_agent_restart', { session, agent }, 60000);
  /** End a restore hold (board #220): the person's word that the restored
   * conversation is right; its held lines are typed. Refused with the reason. */
  const hubAgentRelease = (session: string, agent: string) =>
    call<{ released: string[]; refused: { name: string; error: string }[] }>('hub_agent_release', { session, agent });
  /** Fork a RUNNING agent (board #383): a new agent with its effective
   * definition, a fresh home and conversation; the source is untouched.
   * `as` names it, otherwise the source's name is uniquified. */
  const hubAgentFork = (session: string, agent: string, as?: string) =>
    call<{ window_name: string; pane: string; backend: string; forked_from: string }>('hub_agent_fork', { session, agent, ...(as ? { as } : {}) }, 60000);
  /** Set an agent's label (board #20/#21): `label` null = back to its
   * physical name. Only the label changes; the server refuses a name that is
   * taken or reserved with the reason, and an older one answers -32601. */
  const hubAgentRename = (session: string, agent: string, label: string | null) =>
    call<AgentLabel>('hub_agent_rename', { session, agent, label });
  /** Board #95: remove every member of a team here; the definition stays.
   * `{ removed: {name, joined}[], refused: {name, error}[] }`. `only` retries
   * those names; `preview` (round 1) only answers who WOULD go,
   * `{ members: {name, joined, running}[] }`, from the server's one
   * membership rule, and changes nothing. */
  const hubTeamRemove = (session: string, team: string, opts: { only?: string[]; preview?: boolean } = {}) =>
    call<{ removed?: { name: string; joined?: boolean }[]; refused?: { name: string; error: string }[]; not_confirmed?: string[]; members?: { name: string; joined?: boolean; running?: boolean }[] }>(
      'hub_team_remove', { session, team, ...(opts.only ? { only: opts.only } : {}), ...(opts.preview ? { preview: true } : {}) }, 180000);
  /** Align a team with its CURRENT definition (board #286): restart the
   * members it still has, spawn those it gained, stop those it dropped. */
  const hubTeamRestart = (session: string, team: string, only?: string[]) =>
    call<{ team: string; restarted: string[]; stopped: string[]; spawned: string[]; kept?: string[]; errors: { name: string; error: string }[] }>(
      'hub_team_restart', only ? { session, team, only } : { session, team }, 180000);
  /** The six definition calls (board #451) go only to a server that masks MCP
   * env/header values and keeps the stored one for `"<set>"`: the #377 gate —
   * wait for an unanswered login, then check THIS socket's caps in the block
   * that sends. An older server would put the values in the answer. */
  // A save that carries omp's own-tools switch at all, on OR off, also needs a
  // server that keeps it (#72): an older one drops it and reports success while
  // its omp keeps its native defaults (all on).
  const masked = async <T>(method: string, params?: Record<string, unknown>, carriesOmpTools = false) => {
    await holdForLogin(connection);
    requireCap(connection, MCP_MASKED);
    if (carriesOmpTools) requireCap(connection, OMP_TOOLS);
    return call<T>(method, params);
  };
  const namesOmpTools = (def: object | null | undefined) => !!def && Object.hasOwn(def, 'omp_tools');
  /** A team's members JSON names the switch in any inline agent (parsed, never matched as text). */
  const membersNameOmpTools = (members: string) => {
    try { const list = JSON.parse(members); return Array.isArray(list) && list.some((m) => namesOmpTools(m?.agent)); } catch { return false; }
  };
  const registryList = () => masked<{ agents: RegAgent[] }>('registry_list');
  const registrySave = (def: RegAgent) => masked('registry_save', { def }, namesOmpTools(def));
  const registryDelete = (name: string) => call('registry_delete', { name });
  /** The app-wide agent instructions (`<config>/AGENTS.md`): prepended to every
   * managed agent's system prompt at spawn (tmm-cli.md § The app-wide instructions). */
  const globalPromptGet = () => call<{ text: string; path: string; max_bytes: number }>('global_prompt_get');
  const globalPromptSet = (text: string) => call('global_prompt_set', { text });
  const teamsList = () => masked<{ teams: RegTeam[] }>('teams_list');
  const teamsSave = (def: RegTeam) => masked('teams_save', { def }, membersNameOmpTools(def.members));
  const teamsDelete = (name: string) => call('teams_delete', { name });
  /** The backends this server can spawn, with the client's resource names for
   * each (name, avatar path, colour token, effort levels), first = default. */
  const backendsList = () => call<{ backends: BackendInfo[] }>('backends_list');
  /** Backend readiness (board #492): a Refresh, or with `test` an explicit
   * Test of the one backend the server says only a Test can decide. With
   * `{ first: true }` (board #7 round 2) the first readiness report: answered
   * at once when the server has one, else it waits for the ONE Refresh the
   * server's first registry list started (joined, never a second probe). The
   * waits sit above the server's own 15 s / 30 s budgets, which answer first. */
  const backendsCheck = (arg?: string | { first: true }) => {
    const test = typeof arg === 'string' ? arg : '';
    return call<unknown>('backends_check', test ? { test } : arg ? { first: true } : {}, test ? 35000 : 20000);
  };
  /** A backend's keys set in the app (board #207): each declared NAME, set or not, what it is for, the
   * revision, and how many running agents keep an older one. Never a value. */
  const backendSettingsList = async (backend: string) => {
    await holdForLogin(connection);
    requireCap(connection, BACKEND_SETTINGS);
    return call<BackendSettings>('backend_settings_list', { backend });
  };
  /** One revision of changes, typed for `expect_revision` and `destination`; answers the list. Sent only on an
   * E2E socket (`sealed`); the server also refuses it on a connection that is neither encrypted nor its local
   * socket. */
  const backendSettingsSave = async (backend: string, expect_revision: number, destination: string, changes: ({ name: string; value: string } | { name: string; remove: true })[]) => {
    await holdForLogin(connection);
    requireCap(connection, BACKEND_SETTINGS);
    // Board #207: sealed, so the key is never written on a socket without E2E (refused before the write).
    return call<BackendSettings>('backend_settings_save', { backend, expect_revision, destination, changes }, undefined, { sealed: true });
  };
  /** One backend's model catalogue (board #511): the declared ids with their
   * kind, and the baseline default, each with a fixed reason when absent. An
   * older server answers `{backend, models}` only (no `kind` key); the page
   * reads either through `models-view.ts`. */
  const modelsList = (backend: string) =>
    call<{ backend: string; models: string[] | null; kind?: 'authoritative' | 'suggestions' | null; complete?: boolean;
      list_reason?: string | null; default?: string | null; default_reason?: string | null }>('models_list', { backend });
  const skillsList = () => call<{ skills: RegSkill[] }>('skills_list');
  const skillsSave = (def: RegSkill) => call('skills_save', { def });
  const skillsDelete = (name: string) => call('skills_delete', { name });
  const skillsRefresh = (name: string) => call('skills_refresh', { name });
  const skillsRead = (name: string) => call<{ name: string; content: string }>('skills_read', { name });
  const skillsImport = (source: string) => call<{ ok: boolean; imported: string[]; skipped: string[] }>('skills_import', { source });
  const skillsFiles = (name: string) => call<{ name: string; files: { path: string; size: number }[] }>('skills_files', { name });
  const skillsFile = (name: string, path: string) => call<{ name: string; path: string; content: string }>('skills_file', { name, path });
  const mcpList = () => masked<{ mcp: RegMcpServer[] }>('mcp_list');
  const mcpSave = (def: RegMcpServer) => masked('mcp_save', { def });
  const mcpDelete = (name: string) => call('mcp_delete', { name });

  /** The signed HTTP URL for `path`, resolved against the origin of THIS
   * connection. The origin is read BEFORE the round trip: the signature comes
   * from one server, so the base it is appended to cannot be whatever
   * connection became interesting while we waited.
   *
   * Both ws:// and wss:// use the streaming HTTP /dl endpoint — the server
   * peeks the first bytes of every accepted (plain or TLS) connection and
   * branches HTTP vs WS. Streaming avoids the 50 MB cap and base64 overhead.
   * wss://host/prefix/ws → https://host/prefix. Only a trailing /ws proxy
   * segment is discarded; production parent prefixes remain intact. */
  function fsDownloadHttp(path: string, opts: { stream?: boolean; motion?: boolean } = {}) {
    const origin = connection.url(); // connect() set it before any RPC could run
    return fsDownloadUrl(path, opts).then(({ url, name }) => {
      const base = httpOriginForWs(origin!);
      return { url: base + url, name };
    });
  }

  /** The HTTP upload channel (board #23): begin fixes the destination and
   * size on the server and answers an id and a signed `/up/…` URL; resume
   * re-signs it and says how many bytes the server holds; abort removes the
   * part file. Each URL is made absolute against THIS connection's origin,
   * read before the round trip, as `fsDownloadHttp` does. */
  function fsUploadBegin(path: string, size: number) {
    const origin = connection.url();
    return call<{ id: string; url: string; chunk: number; received: number; done?: boolean }>('fs_upload_begin', { path, size })
      .then((r) => ({ ...r, url: r.url ? httpOriginForWs(origin!) + r.url : '' }));
  }
  function fsUploadResume(id: string) {
    const origin = connection.url();
    return call<{ url: string; received: number; chunk: number }>('fs_upload_resume', { id })
      .then((r) => ({ ...r, url: httpOriginForWs(origin!) + r.url }));
  }
  const fsUploadAbort = (id: string) => call<{ ok: boolean }>('fs_upload_abort', { id });

  /** Review annotations on a project's file (board #434). The server alone
   * resolves the project (by its stable `project_id`, or a `session`), the
   * verified root and the canonical relpath; `path` is absolute. */
  const reviewList = (target: ReviewTarget) => call<ReviewListing>('review_list', target);
  const reviewAdd = (target: ReviewTarget, range: ReviewRange, note: string, revision: string) =>
    call<ReviewAnnotation | { stale: true; revision: string }>('review_add', { ...target, range, note, revision });
  const reviewUpdate = (target: ReviewTarget, id: string, patch: { note?: string; status?: 'open' | 'resolved' }) =>
    call<ReviewAnnotation>('review_update', { ...target, id, ...patch });
  const reviewDelete = (target: ReviewTarget, id: string) => call<{ ok: boolean }>('review_delete', { ...target, id });
  const reviewFeedback = (target: ReviewTarget) =>
    call<{ project_id: string; path: string; revision: string; text: string; count: number }>('review_feedback', target);

  /** An HTML preview's base (board #433): a directory-scoped, signed /dl/s/
   * URL the server roots where IT decides, so the preview's relative
   * stylesheets, pictures and fonts load from the server they live on. Bound
   * to this connection's origin and proxy prefix, as a download is; the
   * door's prefix on this connection comes with it, so a proxy prefix that
   * itself holds `/dl/s/` is never mistaken for the door. */
  function fsPreviewBase(path: string) {
    const origin = connection.url();
    return call<{ base: string }>('fs_preview_base', { path }).then(({ base }) => {
      if (!base.startsWith('/dl/s/')) throw new Error('fs_preview_base: not a scope path');
      const http = httpOriginForWs(origin!);
      return { url: http + base, prefix: http + '/dl/s/' };
    });
  }

  /** The project page (board #111, cap `dashboard_page`): the current
   * revision, its document and its door, read and minted in ONE server
   * operation. The base gets this connection's origin and the door's prefix,
   * exactly as `fsPreviewBase`'s does. */
  function pageLoad(session: string, rev?: number) {
    const origin = connection.url();
    // Board #112: with `rev`, that revision while it is live; `{ gone: true }` when it is not.
    return call<{ page: null | { rev: number; by: string; at: number; html: string; dir: string; base: string }; gone?: boolean }>('page_load', rev == null ? { session } : { session, rev }).then(({ page, gone }) => {
      if (!page) return gone ? ({ gone: true } as const) : null;
      if (!page.base.startsWith('/dl/s/')) throw new Error('page_load: not a scope path');
      const http = httpOriginForWs(origin!);
      return { ...page, scope: { url: http + page.base, prefix: http + '/dl/s/' } };
    });
  }

  return {
    reviewList, reviewAdd, reviewUpdate, reviewDelete, reviewFeedback,
    listSessions, listPanes, listSessionsWithPanes, capturePane, sendKeys, pasteText,
    scratchSession, scratchKill, scratchRelease, newSession, killSession, newWindow, killWindow, paneCommand,
    resizePane, setSocket, getBookmarks, saveBookmarks, getPrefs, setPref, fsCwd, fsList,
    fsStat, fsFindTail, fsRead, fsWrite, fsMkdir, fsDelete, fsRename, filePreview, filePieces, fsDownloadUrl,
    fsUploadBegin, fsUploadResume, fsUploadAbort, fsConvert, gitCmd, projectList, projectCreate, projectAdopt, projectUp,
    projectDown, projectRename, projectArchive, projectDelete, projectAutostart, projectRestore, restoreLoss, devicesList, devicesDismiss, hubPost,
    hubCommand, hubLog, hubLogAround, hubSearch, hubFiles, hubMsgArchive, hubMsgRestore, hubMsgPurge, hubRooms,
    hubUnread, hubRead, systemStatus, hubArchive, hubAgents, boardList, boardCounts, askCounts, dashboard, hubAskList, hubAskAnswer, hubAskDismiss, hubAskSkip, hubWakeList,
    boardGet, boardSave, boardNote, boardDelete, boardBlock, hubActivity, hubSpawn, hubSpawnTeam,
    hubAgentStop, hubAgentRemove, hubAgentInterrupt, hubAgentInputMode, hubAgentSetTeam, hubAgentRestart, hubAgentRelease, hubAgentFork, hubAgentRename,
    hubTeamRestart, hubTeamRemove, registryList, registrySave, registryDelete, globalPromptGet,
    globalPromptSet, teamsList, teamsSave, teamsDelete, backendsList, backendsCheck, backendSettingsList, backendSettingsSave, modelsList, skillsList,
    skillsSave, skillsDelete, skillsRefresh, skillsRead, skillsImport, skillsFiles,
    skillsFile, mcpList, mcpSave, mcpDelete, fsDownloadHttp, fsPreviewBase, pageLoad,
  };
}

/** Board #207: a backend's settings as the server lists them (websocket-rpc.md `backend_settings_list`). */
export type BackendSettings = {
  backend: string; revision: number; destination: string; running_old: number;
  names: { name: string; kind: 'secret'; set: boolean; bound_to: string; set_at: number | null }[];
};

/** Board #106's ask row as the server answers it (websocket-rpc.md `hub_ask`). */
export type AskOption = { key: string; label: string };
export type AskRow = {
  seq: number; room: string; ts: number; asker: string; question: string;
  options: AskOption[]; recommend: string | null; issue: number | null;
  state: 'open' | 'answered' | 'dismissed' | 'skipped' | 'withdrawn';
  closed_seq: number | null; closed_at: number | null; answer_key: string | null;
  said?: string | null; closing: string | null; delivery: string | null;
};
/** Board #275/#296: one pending wake as `hub_wake_list` answers it (unix SECONDS). */
export type WakeRow = {
  id: number; session: string; sender: string; body: string; due_at: number; created_at: number; project?: string | null;
  /** Board #297: a repeating wake's interval (seconds, and as tmm writes it), its last occurrence's time and word. */
  every_secs?: number | null; every?: string | null; last_due?: number | null; last_word?: string | null;
  /** Board #297b: a repeating COMMAND's argument list (its body is `task every-<id>`); absent or null for a message. */
  argv?: string[] | null;
};
export type AskClose = { applied: boolean; refused?: string; ask: AskRow; labels?: unknown };

/** The bound RPC surface of one connection. */
export type WsApi = ReturnType<typeof createWsApi>;

/** Board #434: a review request's target, and what the server answers. */
export type ReviewTarget = { project_id?: string; session?: string; path: string };
export type ReviewRange = { line: number; col: number; end_line: number; end_col: number };
export type ReviewAt = { state: 'located'; range: ReviewRange } | { state: 'missing' } | { state: 'ambiguous' };
export type ReviewAnnotation = ReviewRange & {
  id: string; quote: string; pre: string; suf: string; note: string; status: 'open' | 'resolved';
  revision: string; created: number; updated: number; by: string; at?: ReviewAt;
};
export type ReviewListing = { project_id: string; path: string; revision: string; annotations: ReviewAnnotation[] };

/**
 * What each wrapper does to its server: `read` asks, `write` changes it —
 * tmux (keys, panes, sessions), files, projects, the bus (posts, read marks,
 * agents), the board, the registry, skills, MCP, the server's own prefs
 * (board #335 ③a, orchestrator's P1-D ruling). A server whose app is blocked
 * on its storage keeps its reads — the lists, a download's re-sign — and
 * refuses NEW writes until Retry. `gitCmd` runs whatever subcommand it is
 * given, so it is a write; `resizePane` and `setSocket` change the server's
 * tmux, so they are too.
 *
 * Every wrapper is here (the `satisfies` makes a missing one a type error,
 * and app/server-runtime.frozen.test.ts a test failure): a new RPC cannot be added
 * without saying which it is, and there is no default.
 */
export const RPC_KIND = {
  reviewList: 'read', reviewFeedback: 'read', reviewAdd: 'write', reviewUpdate: 'write', reviewDelete: 'write',
  listSessions: 'read', listPanes: 'read', listSessionsWithPanes: 'read', capturePane: 'read',
  sendKeys: 'write', pasteText: 'write',
  scratchSession: 'write', scratchKill: 'write', scratchRelease: 'write',
  newSession: 'write', killSession: 'write', newWindow: 'write', killWindow: 'write',
  paneCommand: 'read', resizePane: 'write', setSocket: 'write',
  getBookmarks: 'read', saveBookmarks: 'write', getPrefs: 'read', setPref: 'write',
  fsCwd: 'read', fsList: 'read', fsStat: 'read', fsFindTail: 'read', fsRead: 'read',
  fsWrite: 'write', fsMkdir: 'write', fsDelete: 'write', fsRename: 'write',
  filePreview: 'read', filePieces: 'read', fsDownloadUrl: 'read', fsDownloadHttp: 'read', fsPreviewBase: 'read', pageLoad: 'read',
  fsUploadBegin: 'write', fsUploadResume: 'write', fsUploadAbort: 'write', fsConvert: 'read', gitCmd: 'write',
  projectList: 'read', projectCreate: 'write', projectAdopt: 'write', projectUp: 'write',
  projectDown: 'write', projectRename: 'write', projectArchive: 'write', projectDelete: 'write',
  projectAutostart: 'write', projectRestore: 'write', restoreLoss: 'read', devicesList: 'read', devicesDismiss: 'write',
  hubPost: 'write', hubCommand: 'write', hubLog: 'read', hubLogAround: 'read', hubSearch: 'read', hubFiles: 'read',
  hubMsgArchive: 'write', hubMsgRestore: 'write', hubMsgPurge: 'write',
  hubRooms: 'read', hubUnread: 'read', hubRead: 'write', systemStatus: 'read',
  hubArchive: 'write', hubAgents: 'read',
  boardList: 'read', boardCounts: 'read', askCounts: 'read', dashboard: 'read', boardGet: 'read',
  hubAskList: 'read', hubAskAnswer: 'write', hubAskDismiss: 'write', hubAskSkip: 'write', hubWakeList: 'read',
  boardSave: 'write', boardNote: 'write', boardDelete: 'write', boardBlock: 'write',
  hubActivity: 'read', hubSpawn: 'write', hubSpawnTeam: 'write',
  hubAgentStop: 'write', hubAgentRemove: 'write', hubAgentInterrupt: 'write', hubAgentInputMode: 'write', hubAgentSetTeam: 'write',
  hubAgentRestart: 'write', hubAgentRelease: 'write', hubAgentFork: 'write', hubAgentRename: 'write', hubTeamRestart: 'write', hubTeamRemove: 'write',
  registryList: 'read', registrySave: 'write', registryDelete: 'write',
  globalPromptGet: 'read', globalPromptSet: 'write',
  teamsList: 'read', teamsSave: 'write', teamsDelete: 'write',
  backendsList: 'read', backendsCheck: 'read', backendSettingsList: 'read', backendSettingsSave: 'write', modelsList: 'read',
  skillsList: 'read', skillsSave: 'write', skillsDelete: 'write', skillsRefresh: 'write',
  skillsRead: 'read', skillsImport: 'write', skillsFiles: 'read', skillsFile: 'read',
  mcpList: 'read', mcpSave: 'write', mcpDelete: 'write',
} as const satisfies Record<keyof WsApi, 'read' | 'write'>;
export type RpcKind = (typeof RPC_KIND)[keyof typeof RPC_KIND];
