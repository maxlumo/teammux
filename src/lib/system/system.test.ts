import { test } from 'node:test';
import assert from 'node:assert/strict';
import { fmtBytes, fmtPair, fmtPairFull, sysDetail, sysFit, sysParts, sysSlots, SYS_POLL_MS, SYS_POLL_MIN_MS } from './system.ts';

const G = 1024 ** 3;

test('fmtBytes: 1024 steps, one decimal under 10, degenerate → 0', () => {
  assert.equal(fmtBytes(0), '0');
  assert.equal(fmtBytes(-5), '0');
  assert.equal(fmtBytes(NaN), '0');
  assert.equal(fmtBytes(512), '512B');
  assert.equal(fmtBytes(3.1 * G), '3.1G');
  assert.equal(fmtBytes(16 * G), '16G');
  assert.equal(fmtBytes(1.2 * 1024 ** 4), '1.2T');
  // the trailing .0 is dropped, not shown
  assert.equal(fmtBytes(2 * G), '2G');
});

test('fmtPair: both numbers wear the TOTAL\'s unit, reading as a fraction', () => {
  assert.equal(fmtPair(210 * G, 473 * G), '210/473G');
  // used far below the total's unit stays IN that unit (a fraction, not two scales)
  assert.equal(fmtPair(0.5 * G, 2 * 1024 ** 4), '0/2T');
  // one decimal only under 10 — 15.3 rounds whole, 3.4 keeps its decimal
  assert.equal(fmtPair(3.4 * G, 15.3 * G), '3.4/15G');
  // degenerate totals say nothing
  assert.equal(fmtPair(5, 0), '');
  assert.equal(fmtPair(5, NaN), '');
  // negative used clamps to 0 instead of rendering a minus sign
  assert.equal(fmtPair(-1, 4 * G), '0/4G');
});

test('sysParts: null status and zero totals render NOTHING (verdict rule)', () => {
  assert.deepEqual(sysParts(null), []);
  assert.deepEqual(sysParts(undefined), []);
  assert.deepEqual(
    sysParts({ cpu_pct: null, mem_used: 0, mem_total: 0, disk_used: 0, disk_total: 0 }),
    [],
  );
});

test('sysParts: a first sample (cpu null) shows MEM/DISK and no CPU part', () => {
  const parts = sysParts({ cpu_pct: null, mem_used: 3 * G, mem_total: 16 * G, disk_used: 100 * G, disk_total: 500 * G });
  assert.deepEqual(parts.map((p) => p.k), ['MEM', 'DISK']);
});

test('sysParts: a full reading is CPU → MEM → DISK, cpu rounded and clamped', () => {
  const parts = sysParts({ cpu_pct: 12.6, mem_used: 3 * G, mem_total: 16 * G, disk_used: 210 * G, disk_total: 473 * G });
  assert.deepEqual(parts, [
    { k: 'CPU', v: '13%', widest: '100%' },
    { k: 'MEM', v: '3/16G', widest: '9.9/16G' },
    { k: 'DISK', v: '210/473G', widest: '473/473G' },
  ]);
  assert.equal(sysParts({ cpu_pct: 250, mem_used: 0, mem_total: 0, disk_used: 0, disk_total: 0 })[0]?.v, '100%');
  assert.equal(sysParts({ cpu_pct: -3, mem_used: 0, mem_total: 0, disk_used: 0, disk_total: 0 })[0]?.v, '0%');
});

test('the poll tempo is LOW and floored', () => {
  // The owner asked for a low refresh; the server computes CPU% over this
  // very interval, so a fast poll would be both cost and noise.
  assert.ok(SYS_POLL_MS >= 10000, `default ${SYS_POLL_MS} is a low-frequency tempo`);
  assert.ok(SYS_POLL_MIN_MS >= 2000, 'a floor exists so no caller wires a hot loop');
});

test('sysDetail: the hover card’s full reading — one decimal CPU, two-decimal fractions with a percentage', () => {
  assert.deepEqual(sysDetail({ cpu_pct: 23.46, mem_used: 12.5 * G, mem_total: 64 * G, disk_used: 210 * G, disk_total: 473 * G }), [
    { k: 'CPU', v: '23.5%' },
    { k: 'MEM', v: '12.50/64.00G · 20%' },
    { k: 'DISK', v: '210.00/473.00G · 44%' },
  ]);
  // Same drop rule as sysParts: no cpu on the first sample, nothing at all for null.
  assert.deepEqual(sysDetail(null), []);
  assert.equal(sysDetail({ cpu_pct: null, mem_used: G, mem_total: 2 * G, disk_used: 0, disk_total: 0 }).map((r) => r.k).join(','), 'MEM');
  assert.equal(fmtPairFull(5, 0), '');
});

// Board #102 (owner 2026-11-10 17:15: "系统资源状态那里如果是我们这种gpu机器要显示状态 显存利用率") and
// #167 (owner 2026-11-18 09:08: "gpu 你这里写的是显存用量百分比，应该用 VMEM 单独写出来，gpu 应该写的还是和核心
// 的利用率更合理"): GPU is the utilization, VMEM the VRAM used, in that order between MEM and DISK.
// Values from this host's nvidia-smi: 1x NVIDIA L4, 16522/23034 MiB.
const M = 1024 ** 2;
const base = { cpu_pct: 12.4, mem_used: 11 * G, mem_total: 60 * G, disk_used: 900 * G, disk_total: 1900 * G };
const l4 = { name: 'NVIDIA L4', util_pct: 37, mem_used: 16522 * M, mem_total: 23034 * M };

test('GPU is the utilization and VMEM the VRAM used, between MEM and DISK (#167)', () => {
  const s = { ...base, gpu: { ...l4, count: 1 }, gpus: [l4] };
  assert.deepEqual(sysParts(s).map((p) => [p.k, p.v]), [['CPU', '12%'], ['MEM', '11/60G'], ['GPU', '37%'], ['VMEM', '72%'], ['DISK', '0.9/1.9T']],
    'GPU 37% is util_pct, VMEM 72% is 16522/23034 MiB');
  const card = sysDetail(s);
  assert.deepEqual(card.map((r) => r.k), ['CPU', 'MEM', 'DISK', 'GPU'], 'the card spells every one');
  assert.deepEqual(card.at(-1), { k: 'GPU', v: '37.0% · 16.13/22.49G (72%) · NVIDIA L4' }, 'the same two numbers, numbers first (#102 round 3)');
  // Full VRAM and a saturated core read 100%, never more.
  const full = sysParts({ ...base, gpu: { ...l4, count: 1, util_pct: 250, mem_used: l4.mem_total * 2 } });
  assert.deepEqual(full.filter((p) => p.k === 'GPU' || p.k === 'VMEM').map((p) => p.v), ['100%', '100%']);
});

test('GPU: absent, null, or a zero VRAM total changes nothing (#102, #167 rule 4)', () => {
  const today = sysParts(base);
  assert.deepEqual(today.map((p) => p.k), ['CPU', 'MEM', 'DISK']);
  assert.deepEqual(sysParts({ ...base, gpu: null }), today);
  assert.deepEqual(sysParts({ ...base, gpu: { ...l4, count: 1, mem_total: 0 } }), today, 'no VRAM total: neither part');
  assert.deepEqual(sysDetail({ ...base, gpu: null }), sysDetail(base));
});

test('GPU: several cards read as the summed VRAM and the highest utilization; the card lists each (#102)', () => {
  const a = { name: 'NVIDIA L4', util_pct: 40, mem_used: 4 * G, mem_total: 22 * G };
  const b = { name: 'NVIDIA L4', util_pct: 90, mem_used: 10 * G, mem_total: 22 * G };
  const s = { ...base, gpu: { name: 'NVIDIA L4', count: 2, util_pct: 90, mem_used: 14 * G, mem_total: 44 * G }, gpus: [a, b] };
  assert.deepEqual(sysParts(s).filter((p) => p.k === 'GPU' || p.k === 'VMEM').map((p) => p.v), ['90%', '32%'], 'the highest card; VRAM summed: 14/44G');
  const rows = sysDetail(s).filter((r) => r.k.startsWith('GPU'));
  assert.deepEqual(rows, [{ k: 'GPU 0', v: '40.0% · 4.00/22.00G (18%) · NVIDIA L4' }, { k: 'GPU 1', v: '90.0% · 10.00/22.00G (45%) · NVIDIA L4' }],
    'one line per GPU, each named by its index: the card keys its rows by label (round 2)');
  assert.equal(sysDetail({ ...s, gpus: undefined }).filter((r) => r.k === 'GPU').length, 1);
});

test('GPU: a card that reports no utilization has no GPU part; VMEM still shows (#167 rule 4)', () => {
  const s = { ...base, gpu: { ...l4, count: 1, util_pct: null }, gpus: [{ ...l4, util_pct: null }] };
  assert.deepEqual(sysParts(s).map((p) => p.k), ['CPU', 'MEM', 'VMEM', 'DISK']);
  assert.deepEqual(sysDetail(s).at(-1), { k: 'GPU', v: '16.13/22.49G (72%) · NVIDIA L4' });
});

// Board #167 (leader ruling, note 3): each part is judged at its WIDEST form, which follows the reported
// total and never the used value, so a changing number cannot change what fits.
test('the widest form follows the total, never the used value (#167 rule 3)', () => {
  const widest = (s: Parameters<typeof sysParts>[0]) => Object.fromEntries(sysParts(s).map((p) => [p.k, p.widest]));
  const s = { ...base, gpu: { ...l4, count: 1 } };
  assert.deepEqual(widest(s), { CPU: '100%', MEM: '9.9/60G', GPU: '100%', VMEM: '100%', DISK: '1.9/1.9T' });
  assert.deepEqual(widest({ ...s, cpu_pct: 100, mem_used: 59 * G, gpu: { ...l4, count: 1, util_pct: 0, mem_used: 0 } }), widest(s), 'other used values, same forms');
  assert.equal(widest({ ...base, mem_used: 100 * G, mem_total: 128 * G }).MEM, '128/128G', 'as wide as 100/128G');
  assert.equal(widest({ ...base, mem_total: 7.7 * G }).MEM, '7.7/7.7G');
  assert.equal(widest({ ...base, disk_total: 1000 * G }).DISK, '1000/1000G');
  assert.equal(widest({ ...base, mem_total: 512 }).MEM, '512/512B', 'bytes have no decimal');
});

test('sysSlots: CPU is reserved while its first sample is missing, so its arrival changes no fit (#167)', () => {
  const first = sysParts({ ...base, cpu_pct: null });
  assert.deepEqual(first.map((p) => p.k), ['MEM', 'DISK']);
  assert.deepEqual(sysSlots(first), [{ k: 'CPU', widest: '100%' }, { k: 'MEM', widest: '9.9/60G' }, { k: 'DISK', widest: '1.9/1.9T' }]);
  assert.deepEqual(sysSlots(sysParts(base)), sysSlots(first));
  assert.deepEqual(sysSlots([]), [], 'nothing to show reserves nothing');
});

// Widths measured in Chromium 148 / WebKit on e106c145 (#167 note 1, the larger of the two), gap 9 px.
const W = { CPU: 48.8, MEM: 64.2, GPU: 48.8, VMEM: 57.3, DISK: 68.1 };
const slots = (...ks: (keyof typeof W)[]) => ks.map((k) => ({ k, w: W[k] }));
const all = slots('CPU', 'MEM', 'GPU', 'VMEM', 'DISK');

test('sysFit: one row, the parts that fit whole and in order; the rest are the card\u2019s (#167 ruling 1)', () => {
  assert.deepEqual(sysFit(all, { avail: 201, gap: 9, tag: null }), { rows: 1, keys: ['CPU', 'MEM', 'GPU'] }, 'sidebar 240: 179.8 of 201');
  assert.deepEqual(sysFit(all, { avail: 286, gap: 9, tag: null }), { rows: 1, keys: ['CPU', 'MEM', 'GPU', 'VMEM'] }, 'sidebar 325: 246.1 of 286');
  assert.deepEqual(sysFit(all, { avail: 381, gap: 9, tag: null }), { rows: 1, keys: ['CPU', 'MEM', 'GPU', 'VMEM', 'DISK'] }, 'sidebar 420: 323.2');
  assert.deepEqual(sysFit(all, { avail: 286, gap: 9, tag: 51.6 }), { rows: 1, keys: ['CPU', 'MEM', 'GPU'] }, 'Aggregate at 325: name + 240.4 is one row');
  assert.deepEqual(sysFit(all, { avail: 201, gap: 9, tag: 51.6 }), { rows: 1, keys: ['CPU', 'MEM'] }, 'Aggregate at 240: 182.6');
  assert.deepEqual(sysFit(slots('CPU', 'MEM', 'DISK'), { avail: 199.1, gap: 9, tag: null }).keys, ['CPU', 'MEM', 'DISK'], 'an exact fit fits');
  assert.deepEqual(sysFit(slots('CPU', 'MEM', 'DISK'), { avail: 199, gap: 9, tag: null }).keys, ['CPU', 'MEM'], '0.1 px short does not');
  // In order: a narrower part after one that did not fit is not pulled forward.
  assert.deepEqual(sysFit([{ k: 'CPU', w: 10 }, { k: 'MEM', w: 100 }, { k: 'DISK', w: 5 }], { avail: 50, gap: 9, tag: null }).keys, ['CPU']);
});

test('sysFit: a second row only when not even CPU fits beside the name (#167 ruling 1)', () => {
  assert.deepEqual(sysFit(all, { avail: 141, gap: 9, tag: 90 }), { rows: 2, keys: ['CPU', 'MEM'] }, 'sidebar 180, a capped name: 147.8 > 141');
  assert.deepEqual(sysFit(all, { avail: 141, gap: 9, tag: 51.6 }), { rows: 1, keys: ['CPU'] }, 'remote-a + CPU: 109.4');
  assert.deepEqual(sysFit(slots('MEM', 'DISK'), { avail: 141, gap: 9, tag: 51.6 }), { rows: 1, keys: ['MEM'] });
});

test('sysFit: before the strip has a width, it lays everything in one row (#167 condition a)', () => {
  assert.deepEqual(sysFit(all, { avail: 0, gap: 9, tag: 90 }), { rows: 1, keys: ['CPU', 'MEM', 'GPU', 'VMEM', 'DISK'] });
  assert.deepEqual(sysFit([], { avail: 201, gap: 9, tag: 51.6 }), { rows: 1, keys: [] }, 'nothing to show: one row');
});
