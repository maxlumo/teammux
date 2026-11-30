<script lang="ts" generics="T extends string">
  // The ONE theme choice (board #189, owner 2026-11-30: "我看人家这种主题设置这里就很好"):
  // a theme option is SHOWN, not named. Each option is a card that paints a miniature of
  // the app in the look it stands for, and the miniature takes that look's OWN tokens:
  // `.theme-look` carries data-theme / data-style / data-accent, and every theme block of
  // app.css is a selector list `html[…], .theme-look[…]`, so the card re-declares the
  // same block on itself. A new style or accent is one CSS block and one option entry,
  // never a new drawing (design-language.md § The theme choice).
  // A radiogroup, the WAI-ARIA radio pattern: one tab stop (the checked card), the arrows,
  // Home and End move the choice and the focus, wrapping at the ends.

  /** One look: what `lib/app/theme.ts` resolves a choice to. */
  type Look = { theme: 'dark' | 'light'; style: string; accent: string };

  let {
    options,
    value,
    onchange,
    ariaLabel,
  }: {
    /** `looks` is one look, or two for Auto: light, then dark, split down the middle. */
    options: { value: T; label: string; looks: Look[] }[];
    value: T;
    onchange: (value: T) => void;
    /** The group's name for a screen reader (the visible label sits beside it). */
    ariaLabel: string;
  } = $props();

  // The balanced rows a group falls back to when one row does not fit its column (ruling
  // 189-3): four make 2 × 2, never 3 + 1; two or three stay one row and shrink.
  const rows = $derived(options.length === 4 ? [options.slice(0, 2), options.slice(2)] : [options]);
  // One tab stop: the checked card, or the first when no option matches the value.
  const chosen = $derived(options.some((o) => o.value === value));
  let group: HTMLDivElement | undefined = $state();

  const STEP: Record<string, number> = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 };
  function onkeydown(e: KeyboardEvent) {
    const at = options.findIndex((o) => o.value === value);
    const n = options.length;
    let next: number;
    if (e.key in STEP) next = (Math.max(at, 0) + STEP[e.key]! + n) % n;
    else if (e.key === 'Home') next = 0;
    else if (e.key === 'End') next = n - 1;
    else return;
    e.preventDefault();
    group?.querySelectorAll<HTMLElement>('[role=radio]')[next]?.focus();
    onchange(options[next]!.value);
  }
</script>

<div class="theme-options" role="radiogroup" tabindex="-1" aria-label={ariaLabel} style:--n={options.length} bind:this={group} {onkeydown}>
  {#each rows as row, r (r)}
  <span class="theme-row">
  {#each row as o (o.value)}
    {@const i = options.indexOf(o)}
    {@const checked = o.value === value}
    <button type="button" class="theme-option" class:checked role="radio" aria-checked={checked} tabindex={checked || (i === 0 && !chosen) ? 0 : -1}
      onclick={() => onchange(o.value)}>
      <span class="mini" aria-hidden="true">
        {#each o.looks as l, i (i)}
          <!-- The default style and accent set NO attribute, as applyTheme does (theme.ts):
               the brand blocks then apply untouched, and a `data-accent="cyan"` would
               wrongly take the accent wash block. -->
          <span class="theme-look" data-theme={l.theme} data-style={l.style === 'brand' ? undefined : l.style}
            data-accent={l.accent === 'cyan' ? undefined : l.accent}>
            <span class="bar"><span class="title"></span></span>
            <span class="bubble"><span class="line"></span><span class="line short"></span></span>
            <span class="sent"></span>
          </span>
        {/each}
      </span>
      <span class="name">{o.label}</span>
    </button>
  {/each}
  </span>
  {/each}
</div>

<style>
  /* One row when the column holds all --n cards, else each .theme-row takes a row of its
     own (ruling 189-3): a row's basis is 0 while the group's one-row width fits 100% and
     huge once it does not, so the rows wrap together and never leave an orphan. The group
     is as wide as its one row, capped by its column: a definite width, because a
     percentage basis has no reliable max-content and the column is sized by it. */
  .theme-options {
    --one-row: calc(var(--n) * var(--theme-option-w) + (var(--n) - 1) * var(--theme-option-gap));
    display: flex; flex-wrap: wrap; gap: var(--theme-option-gap); width: var(--one-row); max-width: 100%;
  }
  .theme-row { display: flex; gap: var(--theme-option-gap); min-width: 0; flex: 1 1 calc((var(--one-row) - 100%) * 999); }
  .theme-option {
    display: flex; flex-direction: column; align-items: center; gap: calc(var(--theme-option-gap) / 2);
    flex: 0 1 var(--theme-option-w); min-width: 0; min-height: var(--control-height); padding: 0;
    border: 0; background: transparent; color: var(--text2); cursor: pointer;
    font: var(--fs-ui)/var(--control-line-height) var(--font-ui);
    transition: color var(--t-fast);
  }
  .theme-option.checked { color: var(--text); font-weight: 600; }
  /* The chosen card's ring is the PAGE's accent line: it sits on .mini, outside every .theme-look. */
  .mini {
    position: relative; display: block; overflow: hidden;
    width: 100%; height: var(--theme-option-h);
    border-radius: var(--control-paint-radius);
    box-shadow: 0 0 0 1px var(--border);
    transition: box-shadow var(--t-fast);
  }
  .theme-option.checked .mini { box-shadow: 0 0 0 var(--theme-option-ring) var(--accent-line); }
  /* Inside a look, ONLY these tokens, each declared in the theme blocks (never a :root
     token, which would inherit the page's look): --bg, --hub-tab-frame, --border,
     --surface2, --text3, --accent. ThemeOption.source.test.ts pins the list. */
  .theme-look { position: absolute; inset: 0; background: var(--bg); }
  /* Auto: the dark look over the light one, its left half clipped away. */
  .theme-look + .theme-look { clip-path: inset(0 0 0 50%); }
  .bar { position: absolute; inset: 0 0 auto 0; height: 22%; background: var(--hub-tab-frame); border-bottom: 1px solid var(--border); }
  .title { position: absolute; left: 10%; top: 40%; width: 24%; height: 20%; background: var(--text3); }
  .bubble { position: absolute; left: 9%; top: 34%; width: 58%; height: 30%; background: var(--surface2); border-radius: var(--theme-option-micro); }
  .line { position: absolute; left: 10%; top: 26%; width: 76%; height: 16%; background: var(--text3); }
  .line.short { top: 58%; width: 46%; }
  .sent { position: absolute; right: 9%; bottom: 12%; width: 40%; height: 14%; background: var(--accent); border-radius: var(--theme-option-micro); }
  /* A phone: the group takes the full width and its cards share it. */
  @media (max-width: 760px) {
    .theme-options { width: 100%; }
    .theme-option { flex-grow: 1; }
  }
</style>
