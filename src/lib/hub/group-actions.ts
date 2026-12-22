// Group verbs on the roster's All button and on a team name (board #258).
//
// Owner, 2026-09-28 03:08: "右键点击 所有 agent 按钮或者 team 名字，应该也有选项卡，
// 比如可以一键重启全部，停止全部等等功能". A group verb is the per-agent verb run
// once per member: the same RPC an agent card's menu already calls, looped
// client-side, so there is no second server route to drift from the first.
// Which verbs a group offers, and which ask first, is decided here, purely.

import { ALL_TARGET, busyTargetsFor, targetMembers, targetTeam, teamRoot } from './hub-composer.ts';

interface ScopeAgent {
  name: string;
  managed: boolean;
  team?: string | null;
  /** In its team by a runtime join (board #382), not by the definition. */
  joined?: boolean;
  /** …but a fork of a member its team still defines (board #311): a team
   * restart restarts it. The server's own decision; absent on older servers. */
  restarts_with_team?: boolean;
  state?: string;
}

/** The members of a group target (`all` or `team:<root>`), split by what can
 * be done to them. `stopped` are the room's stopped agent identities; for a
 * team they count only when `stoppedTeams` (hub_agents' map, name → team
 * path) puts them in it. */
export interface GroupScope {
  live: string[];
  busy: string[];
  stopped: string[];
  /** Live members a TEAM restart leaves as they are (boards #382, #311): the
   * ones that joined at runtime and that the team does not define. A fork of
   * a member it defines is not one of them. A team stop still stops them. */
  kept: string[];
  /** The target is a TEAM (not All): only a team can be removed (#95). */
  team?: boolean;
}

export function groupScope(
  target: string,
  agents: readonly ScopeAgent[],
  stopped: readonly string[],
  stoppedTeams: Readonly<Record<string, string>> = {},
): GroupScope {
  const team = targetTeam(target);
  const live = targetMembers(target, agents);
  const busy = busyTargetsFor(target, agents);
  const idle = target === ALL_TARGET
    ? [...stopped]
    : team ? stopped.filter((name) => teamRoot(stoppedTeams[name]) === team) : [];
  const kept = team ? agents.filter((a) => a.joined && !a.restarts_with_team && live.includes(a.name)).map((a) => a.name) : [];
  return { live, busy, stopped: idle, kept, team: !!team };
}

export type GroupVerb = 'interrupt' | 'restart' | 'start' | 'stop' | 'remove';

export interface GroupAction {
  verb: GroupVerb;
  /** Who it runs on, captured when the menu is built. */
  names: string[];
  /** Ask first: a stop always does (it closes windows); a restart only when
   * it would cut a running turn. */
  confirm: boolean;
  danger: boolean;
}

/** The words of each verb's menu row, by scope (`all` or `team`): the only
 * difference between the two menus (moved unchanged out of Hub.svelte). */
export const groupWords = (scope: 'all' | 'team'): Record<GroupVerb, string> => ({
  interrupt: scope === 'all' ? 'hubAllInterrupt' : 'hubTeamInterrupt',
  restart: scope === 'all' ? 'hubAllRestart' : 'hubTeamRestart',
  start: 'hubGroupStart',
  stop: scope === 'all' ? 'hubAllStop' : 'hubTeamStop',
  remove: 'hubTeamRemove',
});
export const GROUP_ICONS: Record<GroupVerb, string> = { interrupt: 'stop', restart: 'refresh', start: 'refresh', stop: 'stop', remove: 'trash' };

/** The verbs in the menu's order — rising consequence, destructive last (the
 * agent menu's rule, owner 2026-08-25). A verb with nobody to act on is not
 * offered at all. Remove is a TEAM's verb only (board #95, owner 2026-11-09:
 * "整个 team 我没办法在界面上全部 remove 掉"): every member, running or stopped,
 * always confirmed, and last; All never removes everyone. It runs as ONE
 * server step (`hub_team_remove`), not this client loop. */
export function groupActions(scope: GroupScope): GroupAction[] {
  const out: GroupAction[] = [];
  const kept = scope.kept ?? [];
  const restart = scope.live.filter((name) => !kept.includes(name));
  if (scope.busy.length) out.push({ verb: 'interrupt', names: scope.busy, confirm: false, danger: false });
  if (restart.length) out.push({ verb: 'restart', names: restart, confirm: scope.busy.some((name) => restart.includes(name)), danger: false });
  if (scope.stopped.length) out.push({ verb: 'start', names: scope.stopped, confirm: false, danger: false });
  if (scope.live.length) out.push({ verb: 'stop', names: scope.live, confirm: true, danger: true });
  const members = [...scope.live, ...scope.stopped];
  if (scope.team && members.length) out.push({ verb: 'remove', names: members, confirm: true, danger: true });
  return out;
}

/** Run one verb over its members, all at once. Every member is tried once;
 * a failure never stops the others and a success is never retried. Returns
 * the names that failed, in member order. */
export async function runGroup(names: readonly string[], one: (name: string) => Promise<unknown>): Promise<string[]> {
  const results = await Promise.allSettled(names.map((name) => one(name)));
  return names.filter((_name, i) => results[i]!.status === 'rejected');
}

/** What a team restart answers about each agent it dealt with. */
export interface TeamAnswer {
  restarted?: string[];
  spawned?: string[];
  stopped?: string[];
  kept?: string[];
  errors?: { name: string }[];
}

/** Restart a group; the names that failed. A TEAM is aligned with its
 * current definition in one server step (board #286: the members it
 * dropped stop, the ones it gained start, the rest restart from it), so an
 * edited team takes effect. All restarts each live member. A retry runs
 * only the names that failed (#258: a success is never retried). */
export async function restartNames(names: readonly string[], team: string | null | undefined, retry: boolean, align: (only?: string[]) => Promise<TeamAnswer>, one: (name: string) => Promise<unknown>): Promise<string[]> {
  if (!team) return runGroup(names, one);
  const r = await align(retry ? [...names] : undefined);
  return (r.errors ?? []).map((e) => e.name);
}

/** Start a team nobody of which is running (boards #287, #313): `align` is
 * the team restart, which starts the team as its definition has it now; the
 * agents counted that its answer does not name (a runtime joiner, a fork the
 * person stopped) are then started one by one, as their own cards would.
 * Returns the names that failed; it throws, having started nobody one by
 * one, when the restart itself did: the server may still be at it. */
export async function startStoppedTeam(names: readonly string[], align: () => Promise<TeamAnswer>, one: (name: string) => Promise<unknown>): Promise<string[]> {
  const r = await align();
  const failed = (r.errors ?? []).map((e) => e.name);
  const named = new Set([...failed, ...[r.restarted, r.spawned, r.stopped, r.kept].flatMap((list) => list ?? [])]);
  return [...failed, ...await runGroup(names.filter((name) => !named.has(name)), one)];
}
