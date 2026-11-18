// Server system vitals, client half — board #56 「服务端系统状态显示」.
// Pure types + formatting only: the component renders what these functions
// say, and the tests exercise the words without a DOM.

/** Wire shape of the `system_status` RPC (system_status.rs is the authority).
 * Bytes everywhere; `cpu_pct` is null on the server's first-ever sample
 * (no delta window yet — the next poll fills it in). */
export interface SystemStatus {
  cpu_pct: number | null;
  mem_used: number;
  mem_total: number;
  disk_used: number;
  disk_total: number;
  /** The server's NVIDIA GPUs (board #102), absent/null when it has none or
   * cannot read them: VRAM summed, utilization the HIGHEST card's. */
  gpu?: GpuSummary | null;
  /** One entry per GPU, for the hover card; may be absent. */
  gpus?: GpuReading[] | null;
}

export interface GpuReading {
  name: string;
  /** 0..=100, null when the card did not report it. */
  util_pct: number | null;
  mem_used: number;
  mem_total: number;
}

export interface GpuSummary extends GpuReading {
  count: number;
}

/** How often the corner refreshes. The owner asked for a LOW rate ("可以不用
 * 很高刷新率 大概看个数就行") — 20s keeps the number honest while costing one
 * tiny RPC per interval. */
export const SYS_POLL_MS = 20000;

/** The floor no caller may go under: the server computes CPU% over the poll
 * interval itself, so a sub-second poll would both hammer the wire and make
 * the reading noise. */
export const SYS_POLL_MIN_MS = 5000;

const UNITS = ['B', 'K', 'M', 'G', 'T', 'P'] as const;

/** One byte count, humanised: unit steps of 1024, one decimal under 10 so
 * "3.1G" stays informative while "473G" stays short. Negative or unreadable
 * inputs render as '0'. */
export function fmtBytes(n: number): string {
  if (!Number.isFinite(n) || n <= 0) return '0';
  let v = n;
  let u = 0;
  while (v >= 1024 && u < UNITS.length - 1) {
    v /= 1024;
    u++;
  }
  const num = v < 10 && u > 0 ? v.toFixed(1).replace(/\.0$/u, '') : String(Math.round(v));
  return `${num}${UNITS[u]}`;
}

/** used/total wearing ONE unit — the TOTAL's unit — so the pair reads as a
 * fraction ("210/473G"), never as two differently-scaled numbers. */
export function fmtPair(used: number, total: number): string {
  if (!Number.isFinite(total) || total <= 0) return '';
  let v = total;
  let u = 0;
  while (v >= 1024 && u < UNITS.length - 1) {
    v /= 1024;
    u++;
  }
  const scale = 1024 ** u;
  const one = (x: number) => {
    const s = x / scale;
    return s < 10 && u > 0 ? s.toFixed(1).replace(/\.0$/u, '') : String(Math.round(s));
  };
  return `${one(Math.max(0, used))}/${one(total)}${UNITS[u]}`;
}

/** The parts of the strip, in their one order (board #167, the owner 2026-11-18 09:08: "gpu 应该写的
 *还是和核心的利用率更合理", VRAM "用 VMEM 单独写出来"). */
export type SysKey = 'CPU' | 'MEM' | 'GPU' | 'VMEM' | 'DISK';
export interface SysPart {
  k: SysKey;
  /** What the strip shows now. */
  v: string;
  /** The widest string this part can show for the reported totals (#167 rule 3): the fit is
   * decided on it, so a changing number never changes what fits. */
  widest: string;
}

/** The widest pair fmtPair can print for one total: the total over itself, or a one-decimal used
 * value (`9.9/60G`) when the total's unit has decimals and that string is longer. Mono digits are
 * one width, so the longer string is the wider one. */
function widestPair(total: number): string {
  const whole = fmtPair(total, total);
  let scale = 1;
  while (total / scale >= 1024 && scale < 1024 ** (UNITS.length - 1)) scale *= 1024;
  const decimal = scale > 1 ? fmtPair(Math.min(total, 9.9 * scale), total) : whole;
  return decimal.length > whole.length ? decimal : whole;
}

const pctText = (v: number) => `${Math.round(clampPct(v))}%`;

/** What the corner CAN SAY, in the strip's order CPU, MEM, GPU, VMEM, DISK (#167). Null/absent
 * readings yield [] (the verdict rule: render nothing rather than a row of zeros); each unknowable
 * field drops its part: a first sample has no CPU, a card without utilization no GPU, a GPU without
 * a VRAM total neither GPU nor VMEM (#167 rule 4). Which of them the strip shows is `sysFit`'s. */
export function sysParts(s: SystemStatus | null | undefined): SysPart[] {
  if (!s) return [];
  const parts: SysPart[] = [];
  if (isPct(s.cpu_pct)) parts.push({ k: 'CPU', v: pctText(s.cpu_pct), widest: '100%' });
  if (s.mem_total > 0) parts.push({ k: 'MEM', v: fmtPair(s.mem_used, s.mem_total), widest: widestPair(s.mem_total) });
  const g = s.gpu;
  if (g && g.mem_total > 0) {
    // The summary's utilization is the highest card's, its VRAM the sum (system_status.rs).
    if (isPct(g.util_pct)) parts.push({ k: 'GPU', v: pctText(g.util_pct), widest: '100%' });
    parts.push({ k: 'VMEM', v: pctText((Math.max(0, g.mem_used) / g.mem_total) * 100), widest: '100%' });
  }
  if (s.disk_total > 0) parts.push({ k: 'DISK', v: fmtPair(s.disk_used, s.disk_total), widest: widestPair(s.disk_total) });
  return parts;
}

/** What the fit is decided on: the parts' widest forms, with CPU reserved while a reading lacks it
 * (the server's first sample), so its arrival a tick later changes no fit (#167). */
export function sysSlots(parts: readonly SysPart[]): { k: SysKey; widest: string }[] {
  if (!parts.length) return [];
  const slots = parts.map(({ k, widest }) => ({ k, widest }));
  return slots[0]!.k === 'CPU' ? slots : [{ k: 'CPU', widest: '100%' }, ...slots];
}

const isPct = (v: number | null | undefined): v is number => v !== null && v !== undefined && Number.isFinite(v);

/** Which parts the strip shows, and in how many rows (board #167, leader ruling 1 on the owner's
 * "这里一行能放下，就不用分拆两行了，一行就行"): on every layout ONE row holds the name (when shown) and
 * then the parts in order, each whole at its widest width, up to the first that does not fit; the
 * rest are the hover card's, which spells every reading (hover with a fine pointer, a tap with a
 * coarse one, #124). A second row exists only when not even the first part fits beside the name:
 * then the name alone, and under it the parts that fit a row of their own. The name is never cut
 * to fit the numbers (#103). `avail` 0 is a strip not laid out yet (hidden): everything, one row. */
export function sysFit(
  slots: readonly { k: string; w: number }[],
  { avail, gap, tag }: { avail: number; gap: number; tag: number | null },
): { rows: 1 | 2; keys: string[] } {
  if (!(avail > 0)) return { rows: 1, keys: slots.map((s) => s.k) };
  const lay = (start: number | null) => {
    const keys: string[] = [];
    let x = start;
    for (const s of slots) {
      const next = x === null ? s.w : x + gap + s.w;
      if (next > avail + 0.01) break; // a float sum's last digit is not a pixel
      keys.push(s.k);
      x = next;
    }
    return keys;
  };
  const beside = lay(tag);
  if (tag !== null && !beside.length && slots.length) return { rows: 2, keys: lay(null) };
  return { rows: 1, keys: beside };
}

const clampPct = (v: number) => Math.min(100, Math.max(0, v));

/** One row per byte quantity with two decimals in the total's unit — "12.33/64.00G". */
export function fmtPairFull(used: number, total: number): string {
  if (!Number.isFinite(total) || total <= 0) return '';
  let v = total;
  let u = 0;
  while (v >= 1024 && u < UNITS.length - 1) {
    v /= 1024;
    u++;
  }
  const scale = 1024 ** u;
  const one = (x: number) => (u > 0 ? (x / scale).toFixed(2) : String(Math.round(x / scale)));
  return `${one(Math.max(0, used))}/${one(total)}${UNITS[u]}`;
}

/** The FULL reading for the hover card (motion.md §1.16): what the compact
 * corner abbreviates, spelled out — CPU to one decimal, memory and disk as a
 * two-decimal fraction plus the percentage. Same keys as `sysParts`, same
 * drop-the-unknowable rule, so the two never disagree about what exists. */
export function sysDetail(s: SystemStatus | null | undefined): { k: string; v: string }[] {
  if (!s) return [];
  const rows: { k: string; v: string }[] = [];
  if (s.cpu_pct !== null && s.cpu_pct !== undefined && Number.isFinite(s.cpu_pct)) {
    rows.push({ k: 'CPU', v: `${Math.min(100, Math.max(0, s.cpu_pct)).toFixed(1)}%` });
  }
  const pct = (used: number, total: number) => `${Math.round((Math.max(0, used) / total) * 100)}%`;
  if (s.mem_total > 0) rows.push({ k: 'MEM', v: `${fmtPairFull(s.mem_used, s.mem_total)} · ${pct(s.mem_used, s.mem_total)}` });
  if (s.disk_total > 0) rows.push({ k: 'DISK', v: `${fmtPairFull(s.disk_used, s.disk_total)} · ${pct(s.disk_used, s.disk_total)}` });
  // One line per GPU (board #102): name, utilization to one decimal, VRAM.
  // With several cards each line is named by its POSITION in the reading
  // ('GPU 0', 'GPU 1'), which matches nvidia-smi's index only when no earlier
  // card failed to read (leader note 25): the card's rows are keyed by label, and two
  // cards may share a name (round 2, validator note 19: each_key_duplicate).
  if (s.gpu && s.gpu.mem_total > 0) {
    const cards = s.gpus?.length ? s.gpus : [s.gpu];
    for (const [i, g] of cards.entries()) {
      if (!(g.mem_total > 0)) continue;
      // Numbers first, the name last (round 3, validator note 31, leader note
      // 33): the card's one-line ellipsis can then eat only a long name's tail.
      const util = isPct(g.util_pct) ? `${clampPct(g.util_pct).toFixed(1)}% · ` : '';
      rows.push({ k: cards.length > 1 ? `GPU ${i}` : 'GPU', v: `${util}${fmtPairFull(g.mem_used, g.mem_total)} (${pct(g.mem_used, g.mem_total)}) · ${g.name}` });
    }
  }
  return rows;
}
