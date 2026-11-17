import type { RegAgent, RegSkill, TeamMember } from '../core/ws.ts';

export type AgentDraft = Omit<RegAgent, 'skills' | 'mcp'> & {
  skillSel: string[]; mcpSel: string[]; mcpExtra: unknown[];
};
export type TeamDraft = {
  name: string; description: string;
  /** Board #155: the server's rev of the team this copy was read from (none for a new team). */
  base?: string;
  /** Board #155 round 1: the team as read at `base` (the rebase's baseline). It is part of the one
   * working copy, so it moves with the edits between the Agents page's two hosts; never written. */
  read?: { description?: string; members?: string };
  members: (Omit<TeamMember, 'agent'> & { agent?: AgentDraft | null; expanded: boolean })[];
};
export type ConfigDraft =
  | { kind: 'agent'; value: AgentDraft }
  | { kind: 'team'; value: TeamDraft }
  | { kind: 'skill'; value: RegSkill }
  | { kind: 'mcp'; value: { name: string; defText: string } }
  | { kind: 'global'; value: { text: string; max_bytes: number; loading: boolean; failed?: boolean } };

function agentPayload(value: AgentDraft): RegAgent {
  return {
    name: value.name.trim(), backend: value.backend, model: value.model.trim(),
    effort: value.effort ?? '',
    // Saved as the draft holds it (board #245, validator 19:33): a payload
    // that consulted the capability list rewrote a saved steer to queue
    // whenever that list had not arrived. Only an explicit backend change in
    // the editor resets it; the server stays the authority.
    input_mode: value.input_mode === 'steer' ? 'steer' : 'queue',
    // Only when the draft holds a value (#72 R1): read from a server that keeps
    // it, or set by the switch it offers. An older server's draft has none, so
    // its saves carry none and still go.
    ...(typeof value.omp_tools === 'boolean' ? { omp_tools: value.omp_tools } : {}),
    system: value.system,
    skills: JSON.stringify(value.skillSel), mcp: JSON.stringify([...value.mcpSel, ...value.mcpExtra]),
  };
}

/** One member as a team save writes it (the payload's unit, and what a rebase compares). */
export function teamMemberPayload(m: TeamDraft['members'][number]) {
  return {
    name: m.team ? '' : m.name.trim(), base: m.team ? '' : m.base, team: m.team ?? '', role: m.role.trim(),
    model: m.base && !m.team ? (m.model ?? '').trim() : '', effort: m.base && !m.team ? (m.effort ?? '') : '',
    // A derived member's input-mode override (#254): '' = the base's.
    input_mode: m.base && !m.team ? (m.input_mode ?? '') : '',
    agent: m.base || m.team || !m.agent ? null : {
      ...agentPayload(m.agent), name: m.name.trim(),
    },
  };
}

/** The same payload defines dirty state and the write, never UI-only fields. */
export function configPayload(draft: ConfigDraft) {
  switch (draft.kind) {
    case 'agent': return agentPayload(draft.value);
    case 'team': return {
      name: draft.value.name.trim(), description: draft.value.description.trim(),
      members: JSON.stringify(draft.value.members.map(teamMemberPayload)),
      // Board #155: the rev the team was read at; the server refuses a save on an older one.
      ...(draft.value.base ? { base: draft.value.base } : {}),
    };
    case 'skill': return { name: draft.value.name.trim(), source: draft.value.source.trim(), description: draft.value.description };
    case 'mcp': return { name: draft.value.name.trim(), def: JSON.stringify(JSON.parse(draft.value.defText)) };
    case 'global': return { text: draft.value.text };
  }
}

export function configFingerprint(draft: ConfigDraft | null): string {
  if (!draft) return '';
  try { return JSON.stringify(configPayload(draft)); }
  catch {
    // Invalid JSON is still unsaved work; format-only edits of valid JSON are not.
    return JSON.stringify(draft.value);
  }
}

export function configValid(draft: ConfigDraft | null, isNew: boolean): boolean {
  if (!draft) return false;
  switch (draft.kind) {
    case 'agent': return !!draft.value.name.trim() && !!draft.value.backend;
    case 'team': return !!draft.value.name.trim() && draft.value.members.length > 0
      && draft.value.members.every(m => !!m.team || (!!m.name.trim() && (!!m.base || !!m.agent)))
      // A rev without what was read at it cannot be rebased: never saved as if everything were edited.
      && (!draft.value.base || !!draft.value.read);
    case 'skill': return draft.value.source !== 'builtin' && !!draft.value.source.trim()
      && (isNew || !!draft.value.name.trim());
    case 'mcp':
      if (!draft.value.name.trim()) return false;
      try { JSON.parse(draft.value.defText); return true; } catch { return false; }
    case 'global': return !draft.value.loading && !draft.value.failed
      && new TextEncoder().encode(draft.value.text.trim()).length <= draft.value.max_bytes;
  }
}
