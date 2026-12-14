// Board #296: the Scheduled section's rows, from literal wakes.
import test from 'node:test';
import assert from 'node:assert/strict';
const { wakeRows, LATE_MS } = await import('./wakes.ts');

const NOW = new Date(2026, 11, 14, 10, 0, 0).getTime();
const s = (h: number, m = 0) => new Date(2026, 11, 14, h, m, 0).getTime() / 1000;
const w = (id: number, session: string, body: string, due_at: number, project: string | null = null) => ({ id, session, sender: 'lead', body, due_at, created_at: s(9), project });

test('a row: its time, how far away, whom it wakes (each once), the first line, and another project by name', () => {
  const [a, b, c] = wakeRows([
    w(4, 'alpha', '@dev check the deploy log\nand the second line', s(12, 30)),
    w(2, 'beta', '@dev @qa @dev re-run the e2e suite', s(13), 'web'),
    w(9, 'gamma', '@all standup', s(14)),
  ], 'alpha', NOW);
  assert.deepEqual([a!.id, b!.id, c!.id], [4, 2, 9], 'the server\'s order is kept');
  assert.deepEqual([a!.when, a!.rel, a!.late, a!.to, a!.first, a!.other, a!.setAt], ['12:30', '2h', false, ['dev'], '@dev check the deploy log', '', '09:00']);
  assert.equal(a!.whole, '@dev check the deploy log\nand the second line');
  assert.deepEqual([b!.to, b!.other], [['dev', 'qa'], 'web'], 'each name once; another project by its NAME');
  assert.equal(c!.other, 'gamma', 'a session with no project name reads as itself');
});

test('a pending wake past its time by more than the server\'s late figure reads late; within it, not', () => {
  const [late, now] = wakeRows([w(1, 'alpha', '@dev x', (NOW - LATE_MS - 1000) / 1000), w(2, 'alpha', '@dev y', (NOW - 30_000) / 1000)], 'alpha', NOW);
  assert.deepEqual([late!.late, late!.rel], [true, '']);
  assert.deepEqual([now!.late, now!.rel], [false, 'now']);
});

test('board #297: a repeating wake shows its interval as the server writes it, and its last occurrence once it had one', () => {
  const [every, first, once] = wakeRows([
    { ...w(5, 'alpha', '@dev check the queue', s(14, 30)), every_secs: 1800, every: '30m', last_due: s(9, 30), last_word: 'skipped: its project is not up' },
    { ...w(6, 'alpha', '@dev new', s(15)), every_secs: 3600, every: '1h', last_due: null, last_word: null },
    w(7, 'alpha', '@dev once', s(16)),
  ], 'alpha', NOW);
  assert.deepEqual([every!.every, every!.last], ['30m', { when: '09:30', word: 'skipped: its project is not up' }]);
  assert.deepEqual([first!.every, first!.last], ['1h', null], 'no occurrence yet');
  assert.deepEqual([once!.every, once!.last], ['', null], 'a one-shot');
});

test('board #297b: a repeating command reads as its task and its argument list, and an address in an argument wakes nobody', () => {
  const [cmd] = wakeRows([
    { ...w(8, 'alpha', 'task every-8', s(2)), every_secs: 86400, every: '1d', argv: ['sh', '-c', 'tmm send "@dev done"'], last_due: s(9), last_word: 'not started: its directory is gone' },
  ], 'alpha', NOW);
  assert.deepEqual([cmd!.first, cmd!.whole, cmd!.to, cmd!.every], ['task every-8: sh -c tmm send "@dev done"', 'task every-8: sh -c tmm send "@dev done"', [], '1d']);
  assert.deepEqual(cmd!.last, { when: '09:00', word: 'not started: its directory is gone' });
});
