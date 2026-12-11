// The Hub's effects for `notifyNews` (moved unchanged out of Hub.svelte, board #259): the cue, the tray,
// the person's switches, and every bell message recorded in this server's notification centre.
import { alertOf, type Alert } from './notify-centre.svelte.ts';
import { playCue, systemNotify, notifyEnabled, notifyLevel, excerpt, type FeedMsg, type RecordFn } from './notifications.ts';

/** The Hub's `newsCtx` always names the server, the room, the session and the project. */
type HubCtx = Parameters<RecordFn>[1] & { server: string; room: string; session: string; project: string };

export const newsEffectsFor = (centre: { record(alert: Alert): void }) => ({
  cue: playCue, sys: systemNotify, enabled: notifyEnabled, level: notifyLevel,
  record: ((m: FeedMsg, c: HubCtx) => centre.record(alertOf(m, { server: c.server, room: c.room, session: c.session, project: c.project, kind: c.kind, viewed: !!c.viewed, excerpt: excerpt(m.body ?? '') }))) as RecordFn,
});
