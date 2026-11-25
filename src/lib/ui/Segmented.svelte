<script lang="ts" generics="T extends string | number | boolean">
  // The ONE segmented control (design-language.md §3 "Segmented rows").
  // Preferences used to spell seven of these by hand — three buttons, a
  // class:active each — and the travelling highlight (motion.md §1.14) needs
  // a key and a pill PER INSTANCE, so the dialect became a component: the
  // pill (`.slide-pill.control`, compact neutral surface) glides on
  // `--t-move`; the buttons keep only their ink, which cross-fades on
  // `--t-fast` (`.state-ctl`). Values may be strings, numbers or booleans
  // (On/Off rows pass `true`/`false`).
  import { slideIndicator } from './indicator.ts';
  import Icon from './Icon.svelte';
  import { hoverInfo } from './hover.ts';

  let {
    options,
    value,
    onchange,
    ariaLabel = undefined,
    disabled = false,
  }: {
    /** An option with an `icon` draws that glyph instead of its text; the
     * `label` becomes its accessible name and the name on the ONE hover card
     * (board #326: two edges the owner wanted as icons — "上面的按钮不用写
     * 'bottom'之类的文字了 你用两个小图标去做状态切换"). A row is iconic only
     * when EVERY option has an icon — a MIXED row falls back to text for all
     * of them, because the travelling pill cannot cross cells of two
     * different shapes; `Segmented.mount.test.ts` pins that fallback.
     * A `swatch` (a colour TOKEN name, e.g. `--palette-blue`; board #176) draws a small
     * rounded square of that colour before the label; like `icon`, all options or none. */
    options: { value: T; label: string; icon?: string; swatch?: string }[];
    value: T;
    onchange: (value: T) => void;
    /** The row's name for a screen reader (the visible label sits beside it). */
    ariaLabel?: string;
    disabled?: boolean;
  } = $props();
  const iconic = $derived(options.every((o) => !!o.icon));
  const swatched = $derived(!iconic && options.every((o) => !!o.swatch));
</script>

<div class="segmented" class:iconic class:swatched role="group" aria-label={ariaLabel} use:slideIndicator={{ key: value, active: '.active' }}>
  <span class="slide-pill control" aria-hidden="true"></span>
  {#each options as o (String(o.value))}
    <button type="button" class="state-ctl" class:active={o.value === value} aria-pressed={o.value === value} {disabled}
      aria-label={iconic ? o.label : undefined} data-label={iconic ? undefined : o.label}
      use:hoverInfo={iconic ? () => ({ title: o.label }) : null}
      onclick={() => { if (!disabled) onchange(o.value); }}
    >{#if iconic}<Icon name={o.icon ?? ''} size={14} />{:else}{#if swatched}<span class="swatch" style:background={`var(${o.swatch})`} aria-hidden="true"></span>{/if}{o.label}{/if}</button>
  {/each}
</div>

<style>
  /* position: relative — the pill's containing block; the buttons sit above it. */
  .segmented {
    position: relative; display: grid; grid-auto-flow: column; grid-auto-columns: 1fr; gap: 0; flex-shrink: 0;
    /* Its height is its content's (board #172): one line is a --control-height
       cell, a wrapped label grows it. `max-content`, not auto, so a parent that
       stretches its items (a toolbar row) cannot make the cells taller. */
    height: max-content; min-height: var(--control-height); border-radius: var(--control-paint-radius);
  }
  .segmented::before {
    content: ''; position: absolute; inset: var(--control-paint-inset) 0;
    border-radius: inherit; background: var(--control-surface); pointer-events: none;
  }
  .segmented button {
    position: relative; z-index: 1;
    /* No fixed min-width (board #172): an explicit one replaces the grid's
       content minimum, and a 1fr track then shrank under its own text. The
       cell's minimum is its content again; the 4px block padding keeps two
       wrapped lines off the edges and one line at --control-height. */
    min-height: var(--control-height); padding: 4px 8px;
    border: 0; border-radius: var(--control-paint-radius);
    background: transparent; color: var(--text);
    font: var(--fs-body)/var(--control-line-height) var(--font-ui);
    /* The last step when even equal one-line cells do not fit (board #172):
       the label wraps inside its cell, at a space first and, for a word wider
       than the cell, inside the word. `anywhere` and not `break-word`: only
       `anywhere` counts those breaks in the min-content width, so a long word
       cannot hold a track wider than its share and push the grid out. */
    overflow-wrap: anywhere; cursor: pointer;
  }
  /* Weight complements the single moving surface when color is unavailable. */
  .segmented button.active { font-weight: 600; }
  /* The weight budget (board #172): a cell's width does not move when the
     selection does. The label is laid out twice more, invisibly and with no
     height, in both weights (this font's 600 is narrower than its 400 for some
     labels, so budgeting the bold form alone is not enough), and the cell is
     as wide as the widest of the three. The plain `content` comes first: an
     engine that does not parse the `/ ""` alternative text keeps it. */
  .segmented:not(.iconic) button::before, .segmented:not(.iconic) button::after {
    content: attr(data-label); content: attr(data-label) / "";
    display: block; height: 0; overflow: hidden; visibility: hidden;
  }
  .segmented.swatched button::before, .segmented.swatched button::after { padding-inline-start: calc(var(--swatch-size) + var(--swatch-gap)); }
  .segmented:not(.iconic) button::before { font-weight: 400; }
  .segmented:not(.iconic) button::after { font-weight: 600; }
  /* An icon row: square cells (the glyph carries the meaning, the accessible
     name carries the words) and the ink families the rest of the app uses for
     icon-only controls — at rest muted, chosen is full ink. */
  .segmented.iconic button { display: grid; place-items: center; padding: 0; color: var(--text2); min-width: var(--control-height); }
  .segmented.iconic button.active { color: var(--text); }
  .segmented button:active:not(:disabled) { color: var(--accent-ink); }
  /* A colour choice's mark (board #176, R6): a rounded SQUARE, because a circle is
     the status dot language and a colour choice is not a state. A 1px inset ring
     of the ink keeps a dark accent visible on the dark track. */
  .segmented .swatch {
    display: inline-block; width: var(--swatch-size); height: var(--swatch-size); border-radius: var(--swatch-radius);
    margin-inline-end: var(--swatch-gap); vertical-align: -1px;
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--text) 18%, transparent);
  }
  .segmented button:disabled { opacity: var(--control-disabled-opacity); cursor: default; }
</style>
