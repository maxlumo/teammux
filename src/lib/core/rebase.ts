/** The ONE three-way rebase of an edit copy over a newer server copy (board #11 for an issue
 * draft, board #155 for a team definition). Per field: one the person did NOT touch (draft equals
 * base) follows the server, one they touched keeps their edit. A field absent from a copy is
 * `undefined` there, so a field the server added or removed, untouched, follows the server, and
 * one the person added or removed stays as they left it. `same` compares two values of a field. */
export function rebaseFields<V>(
  keys: readonly string[],
  draft: Readonly<Record<string, V | undefined>>,
  base: Readonly<Record<string, V | undefined>>,
  server: Readonly<Record<string, V | undefined>>,
  same: (a: V | undefined, b: V | undefined) => boolean = (a, b) => a === b,
): Record<string, V | undefined> {
  const next: Record<string, V | undefined> = {};
  for (const k of keys) next[k] = same(draft[k], base[k]) ? server[k] : draft[k];
  return next;
}
