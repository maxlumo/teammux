# System Status (server vitals) — requirements

Board #56. Owner (2026-09-01): 「可以在系统端左下角 显示系统 cpu mem disk容量
状态 可以不用很高刷新率 大概看个数就行」.

## What

The connected client shows three numbers about the MACHINE THE SERVER RUNS ON
(not the phone or browser process). They are always present in the desktop
primary sidebar and appear at the bottom of an open primary side drawer on a
phone:

- **CPU** — whole-machine usage percent.
- **MEM** — used/total, one shared unit (e.g. `3.4/16G`).
- **DISK** — used/total of the root filesystem, one shared unit.

**GPU** (board #102, owner 2026-11-10: "系统资源状态那里如果是我们这种gpu机器要显示状态 显存利用
率"; board #167, owner 2026-11-18: "gpu 应该写的还是和核心的利用率更合理", VRAM "用 VMEM
单独写出来"): on a server with an NVIDIA GPU two more parts exist: **GPU**, the
core utilization in percent (several GPUs: the highest card's), and **VMEM**,
the VRAM used as a percentage of the total (several GPUs: summed). A card that
reports no utilization has no GPU part and VMEM still shows; no VRAM total,
neither. The hover card spells every reading: CPU, MEM, DISK, and one line per
GPU, numbers first and the name last (`37.0% · 16.13/22.49G (72%) · NVIDIA L4`:
utilization to one decimal, VRAM as a two-decimal fraction and its percentage),
labelled by position (`GPU 0`, `GPU 1`) when there are several, so cards of the
same model stay distinct. The position is `nvidia-smi`'s index only when no
earlier card failed to read.

**One row (board #167, owner 2026-11-18: "这里一行能放下，就不用分拆两行了，一行就
行").** On every layout the strip is one 24 px row: the server's name (in
Aggregate), then CPU, MEM, GPU, VMEM, DISK in that order, each whole, as many as
fit. What fits is decided on each part's widest form for the reported totals
(`100%`, `100/128G`), never on the current numbers, so a changing number never
changes the row or which parts show; only a width change or a change in what the
server reports does. What does not fit is in the hover card, opened by hover
with a mouse and by a tap with a finger (#124). The strip is two rows (48 px)
only when not even CPU fits beside the name: the name alone, then the parts.
The cost, measured: at the default sidebar (240 px) in Aggregate a GPU machine
shows the name, CPU and MEM; on a phone a GPU machine's DISK is in the card; the
name `seoul` shares the row with CPU, MEM, GPU and VMEM from a sidebar of about
330 px. Without a GPU, or when the reading fails, the parts are the three above.

## Behaviour

- **Sidebar-only on both layouts.** On a connected desktop the reading
  occupies reserved space at the bottom of the primary sidebar
  (`--sidebar-w`) after the icon rail. On touch it stays hidden until the
  current page's shared side drawer opens, then occupies that drawer's bottom
  row above the safe area. It never draws or reserves a row under the main
  terminal/content area.
- **Compact, quiet monitor treatment.** The strip is one 24px row, two
  (48px) only when not even CPU fits beside a shown server name (#167). The
  parts keep their natural widths and flow left — never three equal
  columns. They form one unboxed readout with only restrained 4px
  accent/purple/green (and, with a GPU, orange for GPU and purple for VMEM) dots, muted labels, and clear mono values. There are no
  per-metric coloured cards, borders, or fills competing with project work.
- **Low refresh.** One reading every ~20 seconds. This is a glanceable
  number, not a monitor; the tempo is also the CPU measurement window (see
  design doc).
- **Fail-soft, both directions.** A failed poll keeps the last reading; a
  server that cannot answer (mobile server, older server without the RPC)
  means the corner simply never appears. The corner must never affect the
  connection, the terminal, or any other feature.
- **First sample has no CPU.** CPU% needs a delta window, so the first-ever
  reading shows MEM/DISK only and CPU appears on the next tick — never a
  fabricated 0%.
- **Nothing renders before the first successful reading** (the app-wide
  verdict rule: no flash of zeros).

## API

`system_status` (no params) →

```json
{ "cpu_pct": 12.5, "mem_used": 0, "mem_total": 0, "disk_used": 0, "disk_total": 0,
  "gpu": { "name": "NVIDIA L4", "count": 1, "util_pct": 100.0, "mem_used": 0, "mem_total": 0 },
  "gpus": [{ "name": "NVIDIA L4", "util_pct": 100.0, "mem_used": 0, "mem_total": 0 }] }
```

Bytes everywhere; `cpu_pct` is `null` on the server's first sample. `gpu`
and `gpus` (#102) are `null` on a machine without an NVIDIA GPU or driver;
`gpu` sums VRAM over the cards and takes the highest utilization, `gpus`
has one entry per card, and a card's `util_pct` is `null` when it does not
report one. Older clients ignore both. The
method is desktop-only (Android/iOS report method-not-found, same contract as
`project_*`).
