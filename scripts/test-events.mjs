// Board #253 (ruling 253-6 (d)): a node:test reporter that writes what the in-suite witness (test-git.test.ts) reads,
// as data: one JSON line per failed test (its title, file and nesting, from node's own test:fail event, and for a
// file whose process ended on its own, that process's exit code: #282) and the run's
// final counts (the test:summary event that names no file). A test's own stdout never reaches it, so no line a row
// prints can pass for a failing row's title or a count.
//   node --test --test-reporter=<this file's URL> --test-reporter-destination=<file> ...
export default async function* events(source) {
  for await (const { type, data } of source) {
    if (type === 'test:fail') yield `${JSON.stringify({ type: 'fail', name: data.name, file: data.file ?? null, nesting: data.nesting, exitCode: data.details?.error?.exitCode ?? null })}\n`;
    else if (type === 'test:summary' && !data.file) yield `${JSON.stringify({ type: 'summary', counts: data.counts, success: data.success })}\n`;
  }
}
