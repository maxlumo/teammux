#!/usr/bin/env node
// scripts/baseline-contract.mjs — each ratchet pin's BASELINE across two versions (board #159 B0;
// testing.md § the ratchet). The pins are PINS: the sleep pin's table and, since board #231, the
// printed-skip pin's, in the same form; each is judged on its own, and any broken one breaks it.
//
//   node scripts/baseline-contract.mjs <base-ref> [<tip-ref>]     (tip omitted: the working tree)
//
// A pin (src-tauri/src/sleep_pin_tests.rs, src-tauri/src/skip_pin_tests.rs) compares the source with the table of the SAME
// version, so a change that edits both passes it: #142 round 1 raised the pin's own row from 2 to
// 3 that way, caught only by the verifier's script. This judges the two TABLES, never the source
// (the pin stays the one scanner):
//   - an existing row whose count rises: broken, whatever the total;
//   - an existing row unchanged, lowered or removed: kept;
//   - a new row: a move, accepted only while the tip's total does not exceed the base's (without
//     identities a move cannot be paired line by line; the printed rows let a reader pair them).
// It also reports the cfg(test) statics in production files at both versions (#142 note 44 (c):
// a report, not a gate).
//
// Exit codes, the ONE table (also in testing.md):
//   0  the contract holds
//   1  the contract is broken (a row rose, or the total rose)
//   2  cannot tell (no git, an unreadable ref, no table, an unterminated or malformed table, a
//      duplicate row): never a pass
// An EMPTY table, its start and end both present with zero rows, is a stated fact (every row
// removed) and is judged like any other (ruling B5c-1, #159 note 180). Every pin is required at the
// tip, and the sleep pin at the base too (missing: cannot tell, as before #231). Only a pin marked
// `since` may be absent at the base: that is its introduction, and the tip's table is its start,
// said by its name (ruling 231-2, note 46: "nothing to judge" is never a success).
import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync, realpathSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

export const PINS = [
  { path: 'src-tauri/src/sleep_pin_tests.rs' },
  { path: 'src-tauri/src/skip_pin_tests.rs', since: '#231' },
];
const HEAD = 'const BASELINE: &[(&str, usize, &str)] = &[';
const ROW = /^\s*\("([^"\n]+)", (\d+), "([^"\n]*)"\),\s*$/u;

class CannotTell extends Error {}

function git(args) {
  const r = spawnSync('git', args, { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 });
  if (r.error) throw new CannotTell(`git cannot run (${r.error.code ?? r.error.message})`);
  return r;
}

/** The file at `ref`, or on disk when `ref` is null. */
function read(ref, path) {
  if (ref === null) {
    try { return readFileSync(path, 'utf8'); } catch (e) { throw new CannotTell(`cannot read ${path} in the working tree (${e.code})`); }
  }
  const r = git(['show', `${ref}:${path}`]);
  if (r.status !== 0) throw new CannotTell(`cannot read ${path} at ${ref}: ${r.stderr.trim().split('\n')[0]}`);
  return r.stdout;
}

/** The BASELINE rows of one version of the pin: Map path -> count. */
export function rows(text, where, pin = PINS[0].path) {
  const lines = text.split('\n');
  const start = lines.findIndex((l) => l.trim() === HEAD);
  if (start < 0) throw new CannotTell(`no BASELINE table in ${pin} at ${where}`);
  const out = new Map();
  for (let i = start + 1; ; i++) {
    if (i >= lines.length || (i === lines.length - 1 && lines[i] === '')) throw new CannotTell(`the BASELINE table has no end at ${where}`);
    const line = lines[i];
    if (line.trim() === '];') break;
    const m = ROW.exec(line);
    if (!m) throw new CannotTell(`line ${i + 1} of ${pin} is not a ("path", count, "label") row at ${where}: ${line.trim()}`);
    if (out.has(m[1])) throw new CannotTell(`${m[1]} is listed twice in the table at ${where}`);
    out.set(m[1], BigInt(m[2])); // exact: a usize past 2^53 must not round a rise away (validator-2, #159 note 12)
  }
  return out;
}

/** The verdict over two tables: { broken, lines }. Pure. */
export function judge(base, tip) {
  const lines = [];
  let broken = false, lowered = 0n, added = 0n;
  for (const [path, was] of base) {
    const now = tip.get(path) ?? 0n;
    if (now > was) { broken = true; lines.push(`ROSE ${path}: ${was} -> ${now}`); }
    else if (now < was) { lowered += was - now; lines.push(`${tip.has(path) ? 'lowered' : 'removed'} ${path}: ${was} -> ${now}`); }
  }
  for (const [path, now] of tip) if (!base.has(path)) { added += now; lines.push(`new ${path}: ${now}`); }
  const sum = (m) => [...m.values()].reduce((a, b) => a + b, 0n);
  const [was, now] = [sum(base), sum(tip)];
  if (now > was) { broken = true; lines.push(`TOTAL ROSE: ${was} -> ${now} (new rows ${added}, lowered ${lowered})`); }
  else lines.push(`${tip.size === 0 && base.size > 0 ? 'all rows removed, total' : 'total:'} ${was} -> ${now}`);
  return { broken, lines };
}

/** cfg(test) statics in production files: a `#[cfg(test)]` line whose next non-blank line is a
 * static or a thread_local!, in .rs files under src-tauri/src that are not *_tests.rs. */
export function statics(files) {
  let n = 0;
  for (const [path, text] of files) {
    if (!path.startsWith('src-tauri/src/') || !path.endsWith('.rs') || path.endsWith('_tests.rs')) continue;
    const lines = text.split('\n');
    for (let i = 0; i < lines.length; i++) {
      if (lines[i].trim() !== '#[cfg(test)]') continue;
      const next = lines.slice(i + 1).find((l) => l.trim() !== '')?.trim() ?? '';
      if (/^(pub(\([^)]*\))? )?static /u.test(next) || next.startsWith('thread_local!')) n++;
    }
  }
  return n;
}

function files(ref) {
  // The working tree includes files not yet added (validator-2, #159 note 12), ignored ones not.
  // NUL-separated: a newline listing C-quotes a non-ASCII path ("src/\347…"), which the .rs filter
  // then dropped (validator-2, #159 note 19).
  const r = ref === null ? git(['ls-files', '-z', '--cached', '--others', '--exclude-standard', '--', 'src-tauri/src']) : git(['ls-tree', '-r', '-z', '--name-only', ref, '--', 'src-tauri/src']);
  if (r.status !== 0) throw new CannotTell(`cannot list src-tauri/src at ${ref ?? 'the working tree'}`);
  return r.stdout.split('\0').filter((p) => p.endsWith('.rs')).map((p) => {
    if (ref !== null) return [p, read(ref, p)];
    try { return [p, readFileSync(p, 'utf8')]; } catch { return [p, '']; } // deleted in the working tree
  });
}

/** Whether `path` exists at `ref` (on disk when `ref` is null); an unreadable ref is cannot-tell. */
function present(ref, path) {
  if (ref === null) return existsSync(path);
  const r = git(['ls-tree', '--name-only', ref, '--', path]);
  if (r.status !== 0) throw new CannotTell(`cannot read ${path} at ${ref}: ${r.stderr.trim().split("\n")[0]}`);
  return r.stdout.trim() !== '';
}

function main(argv) {
  const [base, tip = null] = argv;
  if (!base || argv.length > 2) throw new CannotTell('usage: node scripts/baseline-contract.mjs <base-ref> [<tip-ref>]');
  const where = tip ?? 'the working tree';
  let broken = false;
  for (const { path: pin, since } of PINS) {
    console.log(`== ${pin}`);
    // Required at the tip; at the base too, unless this is the pin's introduction.
    const tipRows = rows(read(tip, pin), where, pin);
    if (since && !present(base, pin)) { console.log(`new pin ${pin} (introduced by ${since}): ${tipRows.size} rows, total ${[...tipRows.values()].reduce((a, b) => a + b, 0n)}; its history starts at ${where}`); continue; }
    const verdict = judge(rows(read(base, pin), base, pin), tipRows);
    for (const l of verdict.lines) console.log(l);
    if (verdict.broken) console.log(`BROKEN in ${pin}`);
    broken ||= verdict.broken;
  }
  const [s0, s1] = [statics(files(base)), statics(files(tip))];
  console.log(`cfg(test) statics in production files: base ${s0}, tip ${s1} (${s1 - s0 >= 0 ? '+' : ''}${s1 - s0})`);
  console.log(broken ? `BROKEN: the baseline rose between ${base} and ${where}` : `ok: the baseline did not rise between ${base} and ${where}`);
  return broken ? 1 : 0;
}

// Run as a command: compare real paths, not URL spellings. `file://${argv[1]}` differs from
// import.meta.url for a path with a space, a non-ASCII character or a symlink, and then main never
// ran and the process exited 0 (reviewer and validator-2, #159).
const invoked = (() => { try { return realpathSync(process.argv[1] ?? '') === realpathSync(fileURLToPath(import.meta.url)); } catch { return false; } })();
if (invoked) {
  try {
    process.exitCode = main(process.argv.slice(2));
  } catch (e) {
    // Anything this script did not foresee is "cannot tell" too: an uncaught error would exit 1,
    // which reads as a broken contract, and nothing here may read as a verdict it did not reach.
    console.error(`baseline-contract: cannot tell: ${e instanceof CannotTell ? e.message : e?.stack ?? e}`);
    process.exitCode = 2;
  }
}
