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
