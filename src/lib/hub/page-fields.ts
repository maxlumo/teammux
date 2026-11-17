// Board #112 (leader note 1, notes 4 (3) and 15 (F2, F3)): what the person typed into a project page
// survives the host no longer being drawn (the Hub drawer when the window narrows or a phone
// folds: its Board unmounts). ONE record per host, server and project, holding the revision the
// values were typed into and each control's WHOLE state in fieldSnapshot's one representation
// (every selected option, every box and radio), written back only into that same revision.
import type { FieldSnapshot } from './project-page.ts';

export type FieldRecord = { rev: number; names: string[]; states: FieldSnapshot };

const records = new Map<string, FieldRecord>();

export const pageFieldsKey = (host: string, server: string, session: string): string => `${host}\u0000${server}\u0000${session}`;
export const pageFields = {
  get: (key: string): FieldRecord | undefined => records.get(key),
  set: (key: string, record: FieldRecord): void => { records.set(key, record); },
  delete: (key: string): void => { records.delete(key); },
};
