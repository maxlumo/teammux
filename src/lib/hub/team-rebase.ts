/** Board #155: a team save refused because the team changed since the editor read it. The
 * person's edit is kept and rebased over the newer team by the ONE three-way rule
 * (core/rebase.ts, the board's #11 rule): the rules text is one field, and each member is one
 * field keyed by its IDENTITY, its name (a sub-team member, which has no name of its own, by its
 * team). So a member added, removed or renamed underneath follows the server unless the person
 * touched that member; a member the person added, removed or edited stays as they left it. A
 * rename is a removal and an addition: a person's edit of the old name is kept beside the new.
 * The rebase also says what it did (leader ruling 11): `conflicts` are what the person touched
 * that also changed underneath, which their next Save overwrites; `loaded` are the changes
 * underneath they did not touch, now in the form. Each names the description, or a member and
 * the payload fields that differ (a bare member's agent fields as `agent.<field>`; none for a
 * member added or removed). */
import { rebaseFields } from '../core/rebase.ts';

export interface StoredTeam { description?: string; members?: string }
export interface TeamOps<E> {
  /** A stored member (the server's JSON) as the editor holds it. */
  toEditor(stored: Record<string, unknown>, index: number): E;
  /** A member as a save writes it: what is compared. */
  payload(member: E): unknown;
}

export type TeamChange = { description: true } | { member: string; team: boolean; fields: string[] };

/** The payload fields in which two members differ, one level into a bare member's agent. */
function fieldsBetween(a: unknown, b: unknown): string[] {
  if (!a || !b) return [];
  const x = a as Record<string, unknown>, y = b as Record<string, unknown>;
  const out: string[] = [];
  for (const k of [...new Set([...Object.keys(x), ...Object.keys(y)])]) {
    if (JSON.stringify(x[k]) === JSON.stringify(y[k])) continue;
    const inner = x[k] && y[k] && typeof x[k] === 'object' && typeof y[k] === 'object' ? fieldsBetween(x[k], y[k]) : [];
    out.push(...(inner.length ? inner.map((f) => `${k}.${f}`) : [k]));
  }
  return out;
}

export const memberKey = (m: { name?: unknown; team?: unknown }) =>
  (typeof m.team === 'string' && m.team ? `team:${m.team}` : `name:${String(m.name ?? '').trim()}`);

function stored(team: StoredTeam): Record<string, unknown>[] {
  try { const list = JSON.parse(team.members ?? '[]'); return Array.isArray(list) ? list : []; } catch { return []; }
}

export function rebaseTeam<E>(draft: { description: string; members: E[] }, base: StoredTeam, server: StoredTeam, ops: TeamOps<E>):
  { description: string; members: E[]; conflicts: TeamChange[]; loaded: TeamChange[] } {
  const keyed = (members: E[]) => {
    const out: Record<string, E> = {};
    for (const m of members) out[memberKey(ops.payload(m) as { name?: unknown; team?: unknown })] = m;
    return out;
  };
  const toEditor = (team: StoredTeam) => stored(team).map((m, i) => ops.toEditor(m, i));
  const mine = keyed(draft.members), was = keyed(toEditor(base)), now = keyed(toEditor(server));
  const same = (a: E | undefined, b: E | undefined) => JSON.stringify(a && ops.payload(a)) === JSON.stringify(b && ops.payload(b));
  // Server order first (its members as they are now), then what only the person has, in their order.
  const keys = [...new Set([...Object.keys(now), ...Object.keys(mine), ...Object.keys(was)])];
  const members = rebaseFields(keys, mine, was, now, same);
  const text = rebaseFields(['description'], { description: draft.description.trim() }, { description: (base.description ?? '').trim() }, { description: (server.description ?? '').trim() });
  const conflicts: TeamChange[] = [], loaded: TeamChange[] = [];
  const mineD = draft.description.trim(), wasD = (base.description ?? '').trim(), nowD = (server.description ?? '').trim();
  if (wasD !== nowD) (mineD === wasD ? loaded : mineD !== nowD ? conflicts : []).push({ description: true });
  for (const k of keys) {
    if (same(was[k], now[k])) continue;
    const who = (was[k] ?? now[k] ?? mine[k])!;
    const id = ops.payload(who) as { name?: unknown; team?: unknown };
    const team = typeof id.team === 'string' && !!id.team, member = String(team ? id.team : id.name ?? '').trim();
    const fields = fieldsBetween(was[k] && ops.payload(was[k]!), now[k] && ops.payload(now[k]!));
    if (same(mine[k], was[k])) { loaded.push({ member, team, fields }); continue; }
    if (same(mine[k], now[k])) continue;
    // The person's member is kept whole: what it overwrites is their fields it does not carry,
    // or the whole member when a side added or removed it.
    if (!was[k] || !mine[k] || !now[k]) { conflicts.push({ member, team, fields: [] }); continue; }
    const differs = fieldsBetween(ops.payload(mine[k]!), ops.payload(now[k]!));
    const lost = fields.filter((f) => differs.includes(f));
    if (lost.length) conflicts.push({ member, team, fields: lost });
  }
  return {
    description: text.description ?? '',
    members: keys.map((k) => members[k]).filter((m): m is E => m !== undefined),
    conflicts,
    loaded,
  };
}
