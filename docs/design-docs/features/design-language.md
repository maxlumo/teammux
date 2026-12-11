# The design language

One normative reference for every surface — layout, type, colour, controls,
menus, motion, touch. Written on owner request (2026-08-25: "你重新梳理我们ui
的设计语言…设定好一套规范 让以后的新功能也能完美和谐统一。注意当前我整体比
较满意，不要大变样") — so this codifies what the app already is, and new work
matches it instead of inventing. Deep rationale lives with each feature
(`tmm-cli.md` §Conversation visual language, `ui-unification.md`, `fonts.md`);
this file is the contract. `src/lib/ui/tokens.source.test.ts` and
`src/lib/ui/sidebar.source.test.ts` enforce the mechanizable parts.

**Configuration rollout (2026-09-10, owner-approved #154).** The concrete
control contract below ships in #155; Settings and Agent-family adoption
and draft workflows ship in #156, Files tools in #157. Approval does not
mean every legacy consumer has already migrated. Keep existing mechanisms
and replace their consumers explicitly; do not retune Terminal geometry
through the legacy `--ui-control-height` token.

**Compact revision (2026-09-10, #160/#161).** The owner selected the compact
comparison, not the large boxed appearance of #155. #161 replaces shared
control paint and pointer geometry; Settings, Agent editors and Files
composition follow separately in #162-#164. The functional contracts of
#155-#157 remain. The dated owner quotes and reason are in Rules below.
Settings adopts the compact composition in #162. Its three font roles and
brand/canvas defaults remain: the prototype's `font-display=font-ui` was a
comparison shortcut, not a decision to replace user font preferences.

**Chat strip revision (2026-09-11, #168).** The owner's request to place
working agents above the input and stop them individually is recorded verbatim
in [hub-composer.md](hub-composer.md#one-roster-above-the-input-one-stop-operation-board-168-2026-09-11).
One roster replaces the old delivery chip and delayed card menu. Selection
uses the existing accent fill/border with `aria-pressed`, not an additional
check glyph; body mentions use one `@` glyph, not a dashed card ring.
Attach/send use shared `CommandButton` paint and native 28px pointer /
44px coarse targets; the card's Stop is the `danger` icon command in a 28px
`compact-tools` slot standing ON the state dot while the card is hovered or
focused on a fine pointer, never on touch (#205, owner 2026-09-20: "终止按钮应该
是红色的吧，更符合语义，而且默认不显示"; #195's resident quiet `--text2` Stop and the
#173 amber `warn` variant are history, see hub-composer.md). Stop response is
recoverable interruption, not the destructive process-stop confirmation. Status remains `.live-dot` /
`stateDotColor`; no extra busy-colour family or permanent stop-spinner.
The owner's 07:09 final selection (quoted in hub-composer.md) is single-line,
without visible state words. One chevron reveals the same list in flow, with
1/2/4 columns at 360/720px roster-container thresholds and a maximum height of
`min(240px, 32dvh / --ui-zoom)`, scrolling internally. Native targets remain
28/44px; the original 20px avatars, 6px card gaps and 4px internal gaps
replaced the provisional two-line geometry. State stays available in hover/ARIA, turn-level activity order
places team groups by their highest-ranked member, and long names may wrap in
expanded cells.
An empty mention/unread slot reserves width only in the horizontal strip;
expanded grid cells already have stable widths and release that space to names.

**Team tab group (2026-09-23, #238).** A launched team with at least two live
members is one contiguous Chrome-style group in the roster; individual member
tabs and 28/44px targets stay native. The owner's Chrome group screenshot
supersedes the first thin upper marker: a native team-name button keeps the
existing 28/44px targets and, since 2026-09-24, no pill — the block read too
large beside the tabs, so the name is ink alone (`--text2`, `--text` when
hovered or chosen). A neutral
`--text2` 1px baseline occupies the bottom pixel of the GROUP only
(`calc(var(--roster-gap) / 2)`). A selected member uses `--text2` on the
existing raised tab edge; its bubble fill covers the baseline under that
tab and still opens into the composer band. No tray-wide line or extra row
height. Compact limits the label's visible width but preserves its full
accessible name; tapping it addresses only the current managed members and
lights one team enclosure, not each internal border. An individual card
narrows the recipient, All broadens it. The expanded list closes a selected
team's border rather than pretending to join the band. Under All the group
baseline and contour yield to the destinations' single enclosure; solo and
one-member teams have no group chrome. The screenshot's green is intentionally
not copied: group membership is not agent status. No nested frame, second
delivery path or new motion tempo. Reason, ordering and measurements:
[hub-composer.md](hub-composer.md#one-roster-above-the-input-one-stop-operation-board-168-2026-09-11).

**Outward tab feet (owner, 2026-09-23).** The first inward lower radii were
reversed (owner 10:39). Every lit enclosure — a tab, a team group, All —
keeps its `--ui-radius-row` top corners (17:19: the panel radius "半圆半径变
大了…稍微小一点显得更加精致"; 12px is the card tier and the 24px context ring's
own curvature) and opens into the band through
the SAME pair of outward feet (`--roster-foot-radius` 8px; a 4px arc read
as jagged). Since 2026-09-27 the whole silhouette — foot, side, top
corners, side, foot — is ONE vector path filled once and stroked once
(`.tab-shape`, `hub/tab-shape.ts`), Chrome's own construction: the side
turns into the floor tangentially on half-pixel centres, and no piece can
land beside another at a fractional scale. The feet take no pointer and reach into a neighbour's empty bottom
corner; tab gaps stay `--roster-gap`. The band's top edge is the strip's
floor line: a full-width `--bubble-line` pixel painted as the strip's
background, which each lit enclosure breaks and its feet turn into.
Expanded list cards keep their closed row radius and no feet; a row that
fits has nothing to expand, so it offers no chevron and keeps the strip's
tab whatever the remembered preference (#266,
[reason](hub-composer.md#expanding-exists-only-when-the-row-overflows-board-266-2026-09-28)). In the
collapsed row the tab chain stretches to the strip's height: a tab is
attached to the floor, so its box reaches it however tall the strip is.
The lit enclosure is ONE travelling marker (`.slide-pill.tab`, placed by
`slideIndicator`, motion principle 14): fill, edge, feet and join glide
from the old destination to the new one; no card lights in place in the
strip. The band under it has equal 6px/3px air above and below the field
and square lower corners against the sidebar and drawer. The All crowd
has a named 20px icon metric, not avatar size plus a spacing token, so
the group symbol stays legible when flex gaps change. No added row height
or paint over another target. Switching tabs crossfades paint colour
on `--t-move`, but the joining inset/corner geometry switches immediately;
the selected, collapsed, non-All tab has a 2px opaque floor in its own
`--bubble-in` fill, so the group baseline cannot flash through during the
colour fade. See [hub-composer.md](hub-composer.md) for the frame evidence.

**Compact tab floor (owner, 2026-09-23).** The 44px target is the floor.
Remove empty scrollport/disclosure space above the tabs, not the field's 3px
top inset. Compact button contents sit lower inside their unchanged hit box
so the open selected paint has less unused space below the text; the context
ring sits WITH its avatar inside the same positioned `.avatar-slot`, never
separately centred against the card. A shared 18px avatar and 24px ring
preserve the 1px image gap and 2px stroke. The compact selected tab's paint
starts at `--roster-gap` instead of the coarse control inset; Chrome-smooth
top corners took `--ui-radius-panel` until the owner's 17:19 correction
(now `--ui-radius-row`, like the group label pill). No second radius scale or altered hit box. The
three-head All glyph stays legible at its named 20px roster size, independent
of the gap between tabs; rendering it at the reduced avatar size blurred it.
The coarse strip was 44px high against the desktop's 34 until 2026-09-24,
when the owner asked the phone to match the desktop ("手机对齐一下桌面…tab 栏高
度比桌面预留的还要大…'发送给所有人'的按钮预留的都要宽"): the roster now sets the
desktop's 2px paint inset on coarse too, so the row is 36px and the All, +
and disclosure commands are 36px squares — a scoped exception to the 44px
touch floor like `.compact-tools`, and the content shove that lowered
compact button contents is gone with the gutter it compensated. The tab-to-band junction,
All enclosure and 44px native controls are unchanged. Measurements and the
superseded 1px field inset: [hub-composer.md](hub-composer.md).

**Strip density correction (2026-09-12, #176).** The owner's screenshot and
verbatim correction are in hub-composer.md. Card borders/backgrounds, not
their native hit boxes, use the shared 2px pointer / 6px coarse paint inset;
ordinary card paint is 24/32px and the strip is 32/48px. No global control
height, font or avatar size is reduced. The context meter is 3px, retaining
`ctxColor`. All moves after individual identities and uses neutral icon-only
resting chrome when collapsed; its selected state and expanded label remain.
The radius policy stays here in app.css, including the card paint's inherited
corner shape.

Actual horizontal overflow can use `.edge-fade` with `ui/scroll-edges.ts`.
Its 16px alpha edge is present only where content remains outside the
scrollport; it disappears at the corresponding end and is disabled for an
expanded grid or while a descendant is `:focus-visible`. This specific scroll cue never replaces width constraints,
intercepts input or shades fully visible final controls. Use native scroll,
not an extra pagination menu, overlay or independent animation.

## 1 · Tokens (app.css `:root` — never restate a value)

**Avatar capacity rings (#180, 2026-09-12).** The owner's 14:26 correction
and superseded choices are recorded verbatim in hub-composer.md. Card width
must not be the scale of a capacity reading: every circular 18px avatar now
has the same 24px outer meter, 1px image gap and 2px stroke. Pointer/coarse
card paint is 30/34px, with existing inset paint around unchanged 28/44px
native commands. Cards size to actual content; only busy Stop occupies an
action slot, Watch remains in ContextMenu, and expanded cards wrap rather
than stretch. There is no hover-time width change. Exact percentage remains
in hover/ARIA and expanded cards. The ONE `ctxColor` maps <50 / 50-69 / 70-84 /
>=85 to existing green/yellow/orange/red tokens without interpolating hues.
The earlier edge-bar and ground-fill designs are historical, not alternatives
to retain in production.

**Plain interruption commands (2026-09-11, #173; revised 2026-09-13, #195).**
The owner rejected the card's black Stop square and circular ground (#173:
"还有终止按钮，不要圆形的阴影了，还有这个黑方块看着不知道是停止的意思，是不是换个颜色？让我能更容易够理解这个按钮的含义。").
#173 answered with a `warn` variant of `CommandButton` — `--status-warn` mixed
80/20 with `--text` (raw amber failed the 3:1 glyph floor on a selected light
card; Chromium 152 measured 3.42:1 light / 10.26:1 dark), no ground at rest,
hover or press. Two days later the owner found that ink ugly and the slot too
big (#195: "尤其是停止按钮，又大颜色也不好看"), so the `warn` variant is GONE whole
(type, class, rules, tests): Stop is the ordinary `icon` variant — `--text2`
ink, the normal icon hover/press wash — in a `compact-tools` slot (28px
pointer / 32px touch). The 3:1 guard stays and now checks `--text2` against
every card/theme combination. Keyboard focus ring, controlled ARIA and the
pending/disabled contract are unchanged. The card's colour is its state dot;
Stop is a quiet action beside it. Interruption is recoverable; kill/remove keep
danger semantics.

- **Type scale, six chrome steps**: `--fs-micro 9 · --fs-meta 10.5 · --fs-sub
  11.5 · --fs-ui 12.5 · --fs-body 13.5 · --fs-title 15`. Connect card only:
  `--fs-hero/--fs-display`. `--ui-font-control: var(--fs-sub)` remains the
  legacy alias; configuration values use `--fs-body`, command labels use
  `--fs-ui`, and help uses `--fs-sub`. A raw px font-size anywhere is a regression (guarded).
  `--fs-input-touch: 16px` is a BEHAVIOUR (iOS focus auto-zoom), not a step,
  and is gated `@supports (-webkit-touch-callout: none)`.
- **Three font roles** (`fonts.md`, all three user-overridable per device):
  `--font-ui` (Inter Variable) = content: prose, inputs, documents.
  `--font-display` (Space Grotesk Variable) = identity: page titles, `.side-h`
  headers, names, the brand, and every `button` that is chrome.
  `--font-mono` = data: terminal, code, paths, ids, readings, window chips.
  Every mono surface wears `var(--font-mono)` — no private `ui-monospace`
  stack — and no rule anywhere sets a raw `font-feature-settings`: a
  `cvNN`/`ssNN` tag means something different in every fallback font, and
  Inter's l/I alternates on `body` made PingFang SC draw Traditional
  punctuation and glyphs in every bubble for two weeks (#97; fonts.md "The
  feature that was the bug"). Font-specific features live in
  `@font-feature-values` for one family; generic needs use `font-variant-*`.
  A data-carrying button (file row, dropdown value) opts back out of the
  button rule with an explicit font-family.
- **Radius scale**: `--ui-radius-control 10` (buttons, inputs, selects) ·
  `--ui-radius-row 12` (cards, rows) · `--ui-radius-panel 14` (menus, panels)
  · specials: bubbles 18/6, composer 16/15, dialogs 18 · true pills
  (`--ui-radius-pill`) only for micro tags, the switch track and historical
  non-configuration chips. **Every button is a rounded rectangle** (board
  #218, owner 2026-09-20: "这个图标按钮应该都用圆角矩形，不要用圆圈…除了 agent 自己的原型
  logo，发送按钮以外，都要圆角矩形的按钮设计，还有像 file 里什么的…弹出窗口确认的按键等等"):
  a command's PAINT — the inset layer inside its hit box — takes
  `--control-paint-radius 7`, icon squares, text commands and the segmented
  track alike (on a 24px paint square `--ui-radius-control 10` or
  `--control-radius 12` IS a circle, which is what the owner stopped); a
  dense `.compact-tools` group paints 20px squares and scales the corner to
  5px with them (#219 — 7 on 20 read as circles in the Files toolbar). A frame
  around ONE control is concentric with its paint: its radius is the paint radius +
  the paint inset + its border (7 + 2 + 1 = `--control-radius` 10), never the
  menu's `--control-menu-radius` 16, which is a LIST's corner and on a 30px box is a
  ring around the button (#190, the door's floating Copy in chat, owner 2026-11-30). A theme
  card's miniature (`ui/ThemeOption`, #189) is an 88×56 paint on
  `--control-paint-radius 7`, and the drawing inside it takes the micro step
  `--theme-option-micro 3`; #176's 10px colour swatch in `ui/Segmented` is gone
  with its `--swatch-*` tokens (a theme option is shown, not named). The
  circle/capsule exceptions, by reason: agent avatars, the composer's Send
  (`CommandButton round`, its only wearer), the switch knob/track, tags and
  chips (day pills, count badges, `.pick`/AgentChip membership), dots (including `MediaRange`'s thumb, #453),
  spinners, progress bars. The list is
  the allowlist of `tokens.source.test.ts` — a new circle or capsule on a
  button fails it. A field's corner IS the control step: `--control-radius`
  is an alias of `--ui-radius-control` since #97 (one scale); menu/dialog
  radii stay `--control-menu-radius 16`, `--control-dialog-radius 22`.
- **Text fields are ONE family** (board #97, owner 2026-11-09 05:14: "应用里还有
  很多风格不一致的情况，比如查找的输入框还有设置里的一些输入框的框线的圆角和 chat 输入框
  不一样"). Measured in Chromium before: four paints — the composer (corner
  10, a 1px line, focus = the line turning `--accent-line`), `.config-input`
  (corner 12/14, a fill and no line, focus = a 2px outline), the config
  textareas (corner 12 with a line) and private rules (the Sessions pill
  search, ConnectFields with a glow, the create-project, brief, review
  note, folder-name and commit fields with `--accent` borders); the Hub
  search painted only 14px tall on a phone. Now every field a person types
  into wears `.config-input`, defined once in app.css with the composer as
  the reference: the `--control-field-bg` fill, a 1px `--field-line`
  (`--border`) edge, the control corner, `--control-height` per breakpoint
  (a single-line field paints inside its hit box: transparent inset border,
  the edge an inset line on the paint, so 28px paint in a 44px touch box),
  and the composer's focus mark. **Two focus marks, by kind**: a TEXT field
  shows focus by its edge turning `--accent-line` (no outline: a ring around
  a typing field is a second edge); every non-text control (buttons,
  selects, switches) keeps the 2px `--accent-ink` focus-visible ring, a
  button that borrows the field's look included (the shortcut recorder, an
  address choice: round 1, validator note 10, the text-field rule had
  caught 32 shortcut buttons and taken their ring). The
  exceptions, named in `ui/fields.source.test.ts` with their reasons: the
  composer's own textarea (its shell is the reference), in-place document
  editors that keep their look and take only the focus mark (Hub title
  rename, Board title/body/note, the file editor; orchestrator D3), and a
  select-only value, which reads by its chevron (#161). The same test
  allow-lists every literal px corner left in `src/lib`, each a non-field
  case with its reason.
  These replace the migrated controls' 10/14/18px treatment, not the legacy
  terminal, bubble or card geometry. Configuration boolean/multiple choices
  still use Switch/CheckboxGroup, never `.pick` membership pills.
- **Colour**: theme tokens only — `--bg*`, `--surface*`, `--text*`, `--border*`,
  `--accent*` (`--accent-fill`/`--accent-fill-ink` for solid CTAs, `--accent-ink`
  for readable selected text, `--accent-line` for selection borders,
  `--accent-bg` for washes), `--danger/-bg`. ONE progressive
  status language everywhere a state shows: accent = in motion, `--status-ok`
  = ended well, `--status-warn` = needs a person / a turn cut short,
  `--status-danger` = failed/destructive, grey = at rest. A literal colour is
  wrong; compute expressions with `color-mix` over tokens (`ctxColor`).
- **The connection QR code paints a literal black on white, in every theme —
  the one exception to "a literal colour is wrong"** (board #403, 2026-10-16).
  A scanner reads dark modules on a light ground, and an inverted code (light
  modules on a dark ground, which is what a theme token would give in the dark
  theme) fails on many scanners; the code must be dark on light in every theme,
  so it cannot follow `--text`/`--bg`. Two named tokens carry it,
  `--qr-ink: #000` and `--qr-paper: #fff`, defined ONCE in `app.css`'s
  theme-independent `:root` block beside the backend identity colours, and used
  by `ui/QrDialog.svelte` alone (`qr.source.test.ts` pins the definition, the
  single user, and that the dialog builds no HTML and never sees the link). The
  exception is the code's two colours and nothing around them: the dialog, its
  text and its buttons are ordinary tokens.
- **The theme choice: a mode, a style per mode, an accent; the brand is the
  default** (board #176, owner 2026-11-25: "外观里增加主题配置，可以配置不同的主题色，
  注意我们的logo icon也要能跟着变颜色，有不同风格深色和浅色，比如深色模式要一个背景纯黑的，
  可以更加省电"). ONE set of tokens, selected by three attributes on `html`, set by
  ONE module, `lib/app/theme.ts` (App.svelte only calls it):
  - `data-theme` = `dark`|`light`, as before (Settings → Theme: Auto / Light / Dark,
    localStorage `tmux_theme`, read unchanged).
  - `data-style` = `black` (dark) or `paper` (light), present ONLY for a non-brand
    style (`tmux_theme_dark` = `brand`|`black`, `tmux_theme_light` = `brand`|`paper`).
    Auto follows the system between the chosen dark style and the chosen light style.
  - `data-accent` = `blue`|`violet`|`magenta`, present ONLY for a non-brand accent
    (`tmux_accent`, `cyan` = the brand). An unknown stored value is the default.
  With no attribute the two original blocks apply untouched, so the default is
  today's look by construction, and measured: all 165 custom properties of
  `app.css` read from `html` were equal to e5f6b42d's in dark, light, Auto (both
  system modes) and an empty store (#176 A1, Chromium). The ONE deliberate change:
  `<meta name="theme-color">` follows the computed `--bg` in every style, so the
  default light browser bar is now #f5f5f7 instead of #0a0a0f (leader's ruling R4).
  A style block replaces only the canvas family; an accent block names the accent,
  its fill and its ink, and derives the washes with `color-mix` at the brand's
  alphas; in dark its line is the brand's 70% mix, taken from the ink. Each accent
  colour is stated ONCE, as `--palette-*` per mode, which the accent blocks and the
  Settings accent cards both read. The brand mark is ONE file, `assets/icon.svg`, drawn
  as a CSS mask painted with `--accent` (`.brand-mark`: the top bar, the rail, the
  connect card); light keeps the top bar's `brightness(0.7)`, and the glow is a
  `color-mix` of `--accent` at the old alphas. A mask clips everything its own box
  paints, a shadow included, so the glow is on a WRAPPER around the mark (the top
  bar's `.logo`, the card's `.icon`); on the mark itself it rendered nothing
  (#176, validator-2 note 15, measured by pixels). The one literal kept: the
  terminal's selection toolbar in dark is a raised grey (rgba(20,20,28,.95)) that
  no token holds and no mix of tokens meets; on pure black that grey is what keeps
  it visible. In Settings the default style is labelled Default / 默认 (the stored
  value is `brand`). The terminal
  takes `--bg` and `--accent` (`terminal/terminal-theme.ts`; color-adaptation.md). On
  Android the shell is edge-to-edge, so the system bars show `--bg` through the
  WebView (inferred from `enableEdgeToEdge()`; the device check is the owner's).

- **The brand's own colours and its animated mark** (board #197; owner, 2026-12-08). Outside the
  app's themes the brand is ink `#0b0b0c` and a cream-to-gold sheen (`#fffaf0` … `#d2bf9c` …
  `#fbf4e6`). The repository's head shows them: `assets/icon-animated.svg` (the mark drawing
  itself, in the sheen, for a dark page) with `assets/icon-animated-light.svg` (in ink, for a
  light page), over the wordmark `assets/logo.svg` / `assets/logo-light.svg` ("Team" + "Mux",
  the second word in the sheen from the M on; Instrument Serif Regular, SIL OFL 1.1, written
  out as outlines). The README picks each pair with `<picture>` and `prefers-color-scheme`.
  **The animation draws the mark itself.** Its line follows the centre line traced from
  `assets/icon.svg` and uncovers that same outline, so the line and the shape it settles into
  cannot differ (the earlier file drew a geometric route, then cross-faded into the
  hand-drawn glyph: two shapes; owner: "这个图的动画和最后生成的这两个形状不一致"). It
  rises from the left strand with a flat front, no pen dot; each stroke uncovers only its
  own piece of the mark (the mark is four woven pieces) and stops at its side of the gap the
  mark leaves at a crossing; the last stroke runs over the starting point, so the mark is
  whole the moment the line arrives (owner: no dot, no gap that is filled afterwards).
  5.2 s: 0.2–2.0 s the line, settle, hold, fade; with reduced motion it rests. The four
  files are generated, and the generator (the traced centre line and two scripts) is NOT in
  the repository yet: it comes with #197's next step, which makes the icon set from the
  same source. Until then `scripts/brand-assets.test.ts` pins what must hold (the animated
  outline IS `assets/icon.svg`'s, no dot, the reduced-motion rule, the README's two pairs).
  Checked in Chrome 148 with the animation paused at 23 times: nothing shows ahead of the
  line, nothing behind it stays dark, and at arrival every pixel of the resting glyph is
  lit. Not checked: Safari, GitHub's own rendering, a phone. **Not changed here:** the
  app's mark (the mask above, in `--accent`), the app icons and the in-app wordmark, and
  any loading indicator: that is #197's next step, with its own design note.

  | style | `--bg` | `--bg2` | `--bg3` | `--hub-tab-frame` | ink / other |
  |---|---|---|---|---|---|
  | dark brand (default) | #0a0a0f | #0f0f18 | #12121a | #06060a | — |
  | dark pure black | #000000 | #000000 | #000000 | #000000 (nothing is darker) | `--bubble-in` 11% white; `--border` .075, `--border2` .05, `--surface` .035, `--surface2` .075 (each the least that keeps today's step); `--nav-bg` #000000; brand `--text3` |
  | light brand (default) | #f5f5f7 | #eeeef0 | #e8e8ec | #e2e2e8 | — |
  | light paper | #f8f6f1 | #f1eee7 | #ebe7df | #e7e3d9 | `--text` #26211b, `--text2` #5f5850, `--text3` #aaa7a2; warm controls; `--surface` white .8 |

  | accent | dark accent / fill / ink | light accent / fill / ink | ΔE to the nearest agent or status ink (dark · light) |
  |---|---|---|---|
  | cyan (brand, default) | #00d4ff / #056f87 / #00d4ff | #0088cc / #0074ad / #006699 | 8.9 (agent-1) · 28.4 (agent-1): the bar |
  | blue | #3b82f6 / #2563eb / #3b82f6 | #3b62b0 / same | 23.0 (agent-2) · 37.8 (agent-1) |
  | violet | #8b5cf6 / #7c3aed / #a885f8 | #8050a5 / same | 29.5 (agent-2) · 36.5 (agent-6) |
  | magenta | #e040fb / #a21caf / #e040fb | #9d1fa8 / same | 49.4 (agent-2) · 32.5 (agent-2) |

  **The accent rule** (leader's ruling 2 on #176): an offered accent is at least as
  far (CIE76 ΔE in Lab) from every agent ink and every `--status-*` of its mode as
  the brand accent is from its nearest one, agent-1 (dark 8.9, light 28.4): one bar,
  the app's own practice. Green, amber, orange, red and
  grey are never offered: the accent means "in motion". A sweep over HSL (hue 3°,
  saturation .5–1, lightness .2–.85) against the stricter first bar ("as far as two
  agent inks", 31.3/28.4) found no dark blue or violet and only near-black navy and
  plum in light; teal clears the bar in dark (#1b9878) but no light teal both clears
  it and meets the glyph floor, so teal and pink (pink was agent-5's exact ink) are
  not offered.

  **Contrast** (#176 A2, measured: every colour resolved by the browser on the
  rendered page, translucent ones composited on `--bg`; Chromium for all 16 mode ×
  style × accent cells, WebKit for the 8 dark cells with equal numbers). A pair
  passes at its floor, or at no worse than the same pair today (brand style, brand
  accent, same mode; leader's ruling R2). Dividers and surface steps are compared
  with today, never floored. Zero failures. The cells that pass by the second clause:

  | pair (floor) | today dark | pure black | today light | paper |
  |---|---|---|---|---|
  | `--text3` on every surface (4.5) | 3.26 | 3.33 | 1.83 | 1.87 |
  | `--danger-ink` on every surface (4.5) | ≥ 4.5 | ≥ 4.5 | 4.19 | 4.22 |
  | `--status-warn` on `--bg` (3) | ≥ 3 | ≥ 3 | 2.70 | 2.72 |
  | `--status-sleep` on `--bg` (3) | ≥ 3 | ≥ 3 | 2.50 | 2.52 |

  Every accent glyph (≥ 3), accent ink (≥ 4.5), white on accent fill (≥ 4.5) and
  accent line (≥ 3) passes at its floor in every style; the agent inks pass 4.5 on
  every surface of every style; on pure black every step (`--border*`, `--surface*`,
  `--control-surface`, band vs frame) is at least today's.
  The full 512-row table is #176's evidence (`temp/176/a2-table.tsv`).

  **Pure black is black everywhere, panels included** (board #260, owner 2026-12-10:
  "pure black的聊天页面背景还有侧边栏好像并没有纯黑呀"). #176 kept `--bg2` #06060c and
  `--bg3` #0a0a12 to keep the brand's panel step, and every side panel, drawer, the
  desktop Files page and the whole phone Settings list paint `--bg2`, and the chat feed
  paints `--chat-canvas` (a mix of `--bg` and `--bg2`, ≈ #020205): measured on the real
  app at 390 and 1280, the largest areas on screen were lit. Now the style sets `--bg`,
  `--bg2`, `--bg3`, `--hub-tab-frame` and `--nav-bg` all #000000, so every canvas, panel
  and bar computes 0, 0, 0. **Where the edge comes from**, measured on the real app under
  pure black (computed border, and the pixel across each boundary: 19, 19, 19 between
  0, 0, 0 on both sides): on the desktop, each sidebar's own `--border` right edge, the
  rail's, the Hub's right drawer's left edge, the scratch panel's top edge, the dialog's
  four. On the phone the shared drawer rule (`.side-sheet`) drops its border, and its
  fill, shadow and scrim are all black on black, so an open drawer had no edge (reviewer,
  #260 note 10); under this style ALONE the open sheet and the tool strip beneath it wear
  1px of `--border` on the right (one rule beside the black block, app.css), the whole
  844 px of its height. The phone's dialog rises as a bottom sheet with its top edge; the
  composer's command menu, every `menu-surface` popover (the search results, menus, the
  hover card) and the notice bar wear a border on every side (the notice bar measured on
  test:browser's real ShellNotice page, as the rig's plain login is not offered device
  notices). The open search bar takes the head row's place and keeps the head's bottom
  edge. What is
  raised keeps a step by the washes above, measured against #000 (WCAG ratio; the
  default dark, on its own sidebar, in brackets): a hovered row (`--surface2`) 1.130
  (1.140), `--border` 1.130, `--surface` 1.055 (1.061), an open row, the composer and a
  roster tab (`--bubble-in`) 1.232, the selected project row (`--accent-bg`) 1.168
  (1.232), the step the rail's active button already had on black: left as it is
  (ruling 260-1; a per-accent wash is another change). **Named limits:** three things
  that are not panels paint these tokens. Settings' address grip (`.addr-grip:hover`)
  fills with `--bg3`, so under pure black its hover has no fill; its ink still steps
  (`--text3` → `--text2`). The scan dialog's camera box (`.scan-view`, `--bg3`) is an
  unmarked black area until the camera's picture arrives, inside the dialog's own edge.
  The Hub's title field (`.h1-edit`, `--bg2`) is black and keeps its accent border.
  Pointing any of them at another token would change every style, so they stay.
  `src/lib/ui/canvas-panels.source.test.ts` holds the measured table: each of its 21
  rules paints its canvas token and no literal (the first rule of that exact selector
  that paints a background; a later override or a new panel is not seen). test:browser's
  pure black cases (`scripts/browser/pure-black.mjs`) read the real Hub as parsed
  channels: under black its sidebar, feed and the tokens exactly 0, 0, 0; the composer,
  an open row, a hovered row and the phone drawer's edge at their measured values; and
  the other three styles' opaque tokens exactly main's (the feed's mix and `--nav-bg`'s
  alpha within one channel of rounding).

  **A theme option is shown, not named** (board #189, owner 2026-11-30, with another
  product's theme settings as the reference: "我看人家这种主题设置这里就很好，你学习学习").
  Incident: #176 offered the choice as four Segmented rows of WORDS (Theme, Dark style,
  Light style, Accent with a 10px swatch), so a person could not see what Paper, Pure
  black or Violet looked like before choosing. Settings → Appearance now has three rows
  of preview cards, ONE atom, `ui/ThemeOption`: Theme (Auto split light | dark in the
  chosen styles, Light, Dark), Style (one row with a Light sub-row and a Dark sub-row,
  both always choosable, because Auto uses both) and Accent (the look in effect, each card
  with its own accent). Each card paints a miniature of the app (canvas, top bar, an
  incoming bubble with two lines, the accent on the sent line); the chosen card has a
  `--theme-option-ring` ring in the PAGE's `--accent-line` and its label in ink at 600.
  It is a radiogroup, the WAI-ARIA radio pattern: one tab stop, arrows, Home and End move
  the choice. A group that cannot fit one row wraps to balanced rows, four as 2 × 2 (§ the
  `ThemeOption` row); on a phone the cards fill the width.
  **The miniature wears its look's own tokens**: `.theme-look` carries
  data-theme / data-style / data-accent (by theme.ts's rule: none for the brand style or
  cyan), and every theme block above is a selector LIST, `html[…], .theme-look[…]`, so
  the card re-declares the same block on itself and its washes and mixes compute from
  its own `--bg` and `--accent`. A new style or accent is one block and one option entry,
  never a drawing. Inside a look only `--bg`, `--hub-tab-frame`, `--border`,
  `--surface2`, `--text3` and `--accent` may paint, each declared in the theme blocks: a
  `:root` token (`--bubble-in`) is computed on html and would carry the PAGE's look
  into every card. `ThemeOption.source.test.ts` pins the list, the twin of every block
  and the radio roles. The html half keeps its specificity and order, so the page is
  unchanged: measured in Chromium 148, 169 custom properties read from html in 34 states
  (no attribute and 16 looks, each under both system schemes) were equal to 23cb868b's,
  and the 6 look tokens of all 16 card looks equal the page's own in that look (#189).
- **Agent name inks are identity, the one exception to "one hue"** (board #292,
  owner 2026-10-01: "名字多个颜色更好看，可以的"). Six theme-aware tokens
  `--agent-1..6` in each theme block, chosen by ONE pure function,
  `agentHue(name)` in hub.ts (FNV-1a hash of the name mod 6, so the same name
  wears the same ink everywhere, with no table to maintain; the human and
  `@all` keep `--accent`). It is applied through one variable, `--who-ink`,
  in four places: the feed's name header, the sysline's who, a live roster
  card's name, and an `@mention` (`.m-to`, still mixed 62% toward `--text`).
  Nowhere else, and never on a state: dots, badges and rings keep the
  status language. A component that names `--agent-3` by hand fails
  `tokens.source.test.ts`. Contrast is WCAG, measured on the real surfaces (feed
  canvas, incoming and outgoing bubble, roster tab frame, `--surface2` hover):

  | token | dark | min ratio | light | min ratio |
  |---|---|---|---|---|
  | `--agent-1` | #22d3ee | 8.3 | #0e6a82 | 4.70 |
  | `--agent-2` | #a78bfa | 5.5 | #6d28d9 | 5.41 |
  | `--agent-3` | #4ade80 | 8.7 | #166c34 | 4.95 |
  | `--agent-4` | #fbbf24 | 9.0 | #9a4a08 | 4.76 |
  | `--agent-5` | #f472b6 | 5.7 | #be185d | 4.59 |
  | `--agent-6` | #60a5fa | 5.9 | #1d4ed8 | 5.10 |

  A board card's assignee is the agent's BACKEND icon in the `.ava` atom
  (board #327 replaced #293's lettered tile in this ink: an avatar is the
  agent's own face, never an invented letter); its running dot is the status
  language's `.live-dot`, drawn only in the doing column.
  `--backend-*` stays the avatar fill and is NOT text ink: grok's #e2e8f0
  vanishes on the light canvas and codex's #94a3b8 reads as meta grey.
- **The at-rest grey is ACHROMATIC, and "in motion" is not colour alone**: the
  two states you most need to tell apart are running and idle, and at 5–7px a
  dot's hue is not enough — the owner reported them as indistinguishable twice
  (2026-08-26, again 2026-08-29). Two rules answer it. `--status-sleep` carries
  no hue: a blue-leaning grey next to the blue-cyan accent is the SAME family at
  lower chroma (in light theme the two sat 3° apart), so its channels stay
  equal-ish. And an in-motion dot wears the app-wide `.live-dot` cue (app.css) —
  full-strength fill, a `color-mix` halo over the dot's own `--live-hue`, and the
  `dot-breathe` scale loop. The halo is the load-bearing half: it gives a live
  dot ~3× the visual mass of a resting one, which survives greyscale, a 5px dot
  and `prefers-reduced-motion` (that only stills the loop). A state dot may
  NEVER animate opacity — the retired `s-pulse` faded running toward the card
  and its trough measured 22 L* points DARKER than the idle grey, so half of
  every cycle the running dot read as the less alive of the two. ONE mechanism,
  one class; `stateIsLive()` is the single definition of which states wear it,
  and `ui/statusdot.source.test.ts` pins all of this.
- **Motion**: `--t-fast 120ms` = micro feedback (hover, border, colour);
  `--t-move 200ms` = things that move or resize (drawer, bars, width).
  Spinner tempos are semantic, not tokens: 0.6s = loading,
  breathe ≈ 1.3–5s (presence). The former 2.2s send-button turn spinner was
  removed with the send/interrupt dual mode in #168. Every looping animation
  stills under `prefers-reduced-motion`. **Micro-motion** (owner, 2026-09-03:
  a state change is a movement, not a swap): a glyph that reads two ways
  TURNS (`.chev`/`.flip`/`.quarter-turn`), a chosen navigation tab's icon
  settles into its own pose and back (`.tab-glyph`, #240), things that enter fade or rise in (`.appear*`),
  a control's selected clothes cross-fade (`.state-ctl`), a keyed list
  reorders with `animate:flip` on `moveMs()`; exits are cuts, layout is never
  animated, `svelte/transition` is not used. The full principles, vocabulary
  and the 2026-09-03 plan: [motion.md](motion.md); `ui/motion.source.test.ts`
  pins it. **No stylesheet names a transition duration, or `transition: all`** (board #392, the
  validator's finding on #391: `transition: all 300ms` on a control passed every test, so the next
  component would have re-grown its own speed): `ui/tokens.source.test.ts` scans every
  `<style>` and `.css` in `src` for a time literal in `transition`/`transition-duration`, and each
  exception is ONE declaration in ONE rule, bound to its file, selector and value and counted once, listed there
  by reason — the 0.3s THEME cross-fade (app.css `body` and scrollbar thumb, App.svelte `main, nav`) and the fade
  of xterm's own overlay scrollbar — so the same value on a new control, or twice, is a new tempo and fails.
  Delays (stagger) are not tempo.
- **Navigation motion grammar** (owner, 2026-08-25: "对于交互动效也应该有
  规范，大家都共同遵守"): ONE slide language, 120ms linear translateX(40%),
  for every navigation — no fades, no scales, no second tempo. Direction is
  meaning: going DEEPER (opening Settings, a drill-down category, an editor)
  enters from the RIGHT; going BACK (back gesture, back button, closing
  Settings) enters from the LEFT; lateral tab switches slide in the
  direction of travel. Page-level slides are TOUCH-ONLY (`slidePage` in App
  — desktop tabs are a rail with no motion behind them, owner rule);
  compact drill-downs animate under 760px via the shared `drill-in-right`/
  `drill-in-left` keyframe pair (Settings, Agents). SHEETS (sidebar
  slide-overs, phone dialogs) instead slide on `--t-move` with a scrim: a
  side sheet transitions its transform, a phone DIALOG sheet (ConfirmDialog)
  rises through the shared `sheet-up` keyframe (app.css) while `.dlg-backdrop`
  fades in — and the DESKTOP dialog only fades (`fade-in` on `--t-fast`),
  because it is centred BY a transform that no keyframe may fight. A
  sheet's directional shadow belongs to its OPEN state only: a parked
  `translateX(-100%)` layer is still painted, so a persistent blur leaks back
  onto the page's left edge. POPOVERS (menus, selects, pickers, the hover
  card) are placed and measured invisible, THEN grow from their anchor corner
  on `--t-fast` (`.pop-layer`, owner 2026-09-04 #86; before that they did not
  animate at all). A transform hint (`will-change`) may exist only
  WHILE a slide runs:
  a resting transform turns the page into a containing block and breaks
  every fixed popover. A SHEET is the one sanctioned standing hint, and it is
  `will-change: opacity`, never transform: the Android System WebView drops a
  sheet's compositor layer at transitionend (open = `transform: none`) and
  blinks a blank frame while it re-rasterizes (board #21 — Android Chrome
  hides the seam, the APK does not), so the sheet keeps a standing layer
  (the side sheets and ConfirmDialog's `.dlg.sheet` all wear it); but
  the hint must stay OUTSIDE the containing-block family
  (transform/perspective/filter), because a sheet's TREE contains fixed
  overlays (Sessions' dialogs) that must keep the viewport. Opacity promotes
  without re-anchoring anything — it adds only a stacking context, which
  `position: fixed` + z-index already gave the sheet.
- **Interactive edge-swipe** (Files is the reference): the drag IS the
  animation — content follows the finger with damping (×0.4, capped ~96px,
  inline transform, no transition), an intent lock keeps diagonal scrolls
  vertical (|dx| > 1.2·|dy| after 8px), release under the 60px commit
  threshold springs back on `--t-fast`, and a commit plays the shared
  drill-back slide. The transform exists only while the finger does.
- **History discipline for drill layers**: a navigation that OPENS a layer
  (entering Settings, a compact drill-down) pushes its history entry AT OPEN
  TIME, and the pop that peels it SPENDS that entry (no re-push). Reason:
  the browser's predictive-back preview slides in a SCREENSHOT of the entry
  being returned to, captured when it was last current — entries pushed only
  at tab switches made backing out of a Settings level flash an unrelated
  page for a beat (owner, 2026-08-25: "疑似闪一下其他页面"). Pushed at open,
  every preview shows the true destination. Two fallbacks keep the stack
  honest: an open that pushed nothing (reload landed there; drill opened
  outside compact) closes DIRECTLY instead of calling history.back() into
  the stack-bottom re-push guard. Layers that only PEEL state without a
  matching open-time push (Hub menus, dialogs) keep the consume-and-re-push
  model.

A clamp's LINE COUNT (`line-clamp: n`) is a per-component unitless integer,
not a token and not a raw px value (leader, #109 note 88): HubSearch 2,
TurnRail 3, the Board's card title 2 and body 4, the Dashboard's compact ask
question 3.

## 2 · Layout skeletons

- A page = optional LEFT SIDEBAR (`var(--sidebar-w)` grid column, `--bg2`,
  1px `--border` right) + main column headed by `.page-head` (h1 in
  `--font-display` at `--fs-title`; actions as `.icon-btn`, right-aligned).
- The ONE compact breakpoint is **760px**. Under it a page picks ONE of two
  patterns, never a third: the sidebar becomes a slide-over SHEET
  (Chat, Terminal — scrim + `--t-move` slide), or the page DRILLS DOWN
  (Agents, Settings — the list is the first screen, the opened thing takes
  the whole screen, a chevron-left `.icon-btn` and the back gesture return).
- Every page registers `onGoBack` (Files' contract) and peels its layers in
  tap-outside order; a consumed pop re-pushes. A page never installs its own
  popstate listener.
- Sidebar internals are the SHARED atoms in app.css (`.side-h`, `.side-row`,
  `.side-age`, `.side-win*`): components may position them, never restyle
  them (guarded). A named variant lives with the atom in app.css:
  `.side-win-name.whole` drops the 16ch cap where the name identifies its
  row (the Dashboard's agent rows, #109).
- `.page` must never become a containing block (no resting transform/
  will-change/filter): every fixed popover assumes the VIEWPORT. Any fixed
  sheet pads with `var(--sat)/var(--sab)`, never raw `env()` (0 in the APK).
  Overlay vh/vw sizes divide by `--ui-zoom`.

## 3 · Control dialects (reuse, never invent)

**Chat signature controls (#186, 2026-09-12).** The owner's 15:39 words and
the #168/#180 layout reversal are recorded in hub-composer.md. Text uses the
full textarea width; All/Attach/Send share its last line when their measured
rectangle is clear, otherwise one control-height bottom band is reserved.
A clipped native-text mirror uses the actual computed font and line boxes;
there is no character-count estimate, permanent right column or new token.
Scroll-capped text retains full width and a bottom action band. All remains
the circular shared pressed command with its guarded ContextMenu, not a
second solid CTA; all managed cards now expose the aggregate selection.
Native 28/44px targets, the one popup/focus owner and #180 measurement guards
remain unchanged.

### Configuration controls (#155, revised by #161, 2026-09-10)

The audit found 24px Settings commands, 28x26px editor commands, 29px fields,
38px member commands and 26px pill choices. Shared CSS names alone did not
establish common states or touch reach. The replacement is one component
per job, using the following shared CSS tokens; the legacy 24px token is
unchanged until its consumers migrate.

| Metric | Pointer | Touch input |
|---|---:|---:|
| `--control-height`, native hit height | 28px | 44px |
| Icon command hit box | 28x28px | 44x44px |
| Command/segmented painted height | 24px | 32px |
| Native single-line field painted height | 24px | 28px |
| `--control-paint-inset` (each vertical side) | 2px | 6px |
| `--control-field-inset` (each vertical side) | 2px | 8px |
| `--control-icon-size` | 16px | 17px |
| `compact-tools` paint height (#164) / pitch (#192, #193, #309) | 20px inside 28px target | 26px inside 30px target |
| `--config-header-height` (minimum) | 48px | 56px |
| `--config-nav-height` (minimum row) | 40px | 44px |
| `config-compact` header / navigation minimum (#162) | 44 / 36px | 56 / 44px |
| `--config-padding` | 24px | 16px on compact |
| Menu/option row minimum (#165) | 28px | 44px |
| Label / field / section gaps | 8 / 16 / 24px | same |
| `config-compact` label / field / section gaps (#162) | 6 / 12 / 20px | same |
| `config-entity` short-row minimum / vertical inset (#163) | 44 / 2px | same; 44px control makes a 49px row |
| `config-entity` writing-surface minimum (#163) | 128px | 140px |

Input capability, not a narrow viewport alone, selects touch sizes.

**Dense tool groups on the phone sit on a 30px pitch** (boards #192/#193/#309,
owner 2026-09-13: "文件浏览器的尤其是手机上的按钮可以紧凑一些，现在按钮太大了，在手机上
体验不好空间利用不够", then "最上边一行能显示全，不要...折叠了"). This is the ONE
deliberate exception to the 44px icon hit box, scoped to `.compact-tools`
under `(any-pointer: coarse)`: the 17px icon is unchanged, the paint is 26px
inside the 30px pitch. Measured on Files: nine toolbar commands needed a
More menu at 44 (412px at 390); #192's 36px let nine fit at 390 but the APK
has TEN (Git, Downloads) — 390px, still 8 + More on a 360–384px phone; at 32
the ten took 338px and fit at 360 (348 available), but the owner's phone is a
347px viewport (2026-10-04, #309: 335 available, 3px short, so "…" appeared
where it looked as if everything fit); at 30 the ten take 318px and fit from
a 330px viewport. A 1px-margin fix (the toolbar inset 6→4) was rejected: the
next tool would fold again. Three inline row tools
136 → 96px; toolbar 48 → 36, path row 52 → 40, the list starts at 76 instead
of 100. The file row itself keeps its 44px `--files-row-height`.
`controls.source.test.ts` pins the metric and which Files groups carry the
class. **The Chat head and the composer's two controls wear it on the phone
too** (board #228, owner 2026-09-21: "chat在手机上的按钮间的间距小一些，更紧凑一些，
右上角的按钮 发送区的按钮，还有chat的标题要能够放下更宽的标题 下箭头右边不用留这么大间距"):
`Hub`'s `.chat-head` takes `class:compact-tools={compact}` — menu, name caret
and the three partition toggles all on the 32px pitch, the toggles grouped
in `.head-tools` at the tool gap — and `Composer`'s `.composer-actions`
likewise. Measured on a 390px phone (coarse tokens): the three toggles
280/314/348 instead of 240/288/336 (100px, was 140), the caret's box
32 wide so its glyph sits 7px off the name's end instead of 13, attach+send
66px instead of 90 (the field keeps the difference), and a long name gets
193px before it ellipsizes (was ~178). The `.title-group`'s 60% cap is for
the PATH beside it, which the phone does not render, so
`.hub-root.compact .title-group { max-width: none }` lets the name run up to
the tool group. **The notification centre's head is a dense group too**
(board #423, owner 2026-10-19: "all to me 的按钮样式…稍微有点大"): its All | To
me `Segmented` and the Mute toggle sit in one `.nc-tools.compact-tools`, so
on touch the head holds a 30px pitch instead of a 44px control inside a menu
heading (the paint is 26px), and on a pointer the 20px paint inside 28. The
same exception, a new member of it, no new size.
Single-line controls are border-box sized with an 18px line box. Layout,
hover, pending icons and disabled states cannot resize them. Command
labels use display/ui-step 500; values/options use the content face;
code/numeric readouts use mono. Configuration letter spacing is zero.
Commands paint through an inert inset pseudo-element inside the native
button: a rounded rectangle on `--control-paint-radius` for icon squares and
text commands alike (#218 — they were circles and capsules until the owner
asked for rounded rectangles everywhere but Send and the avatars). A
command's INK is `--text2` at rest and `--text` on hover — the `.icon-btn` /
rail grammar (board #220, owner 2026-09-20: "这些按钮上显示的线条太黑了，甚至有点喧宾
夺主…tab 上的文字，其实都没有那么黑"; rest had been `--text`, so every 2px stroke
outweighed the words beside it): tab `--text3` < command `--text2` < body
`--text`. Solid keeps its fill ink, danger its red, engaged its accent, in
every state. Hit rectangles remain in flow, nonoverlapping, and active even
outside the paint.
Native fields use transparent vertical borders and `background-clip:
padding-box`, retaining the same input/button as the click, focus and menu
anchor. The outer vertical radius includes the inset, so the painted inner
radius remains 12px rather than becoming square as the border grows.
Select-only values use text and a chevron without a filled field box;
editable values retain the quiet field surface. Textareas stay full writing
surfaces, not inset single-line targets.

Migrated controls use round arcs in the one global corner policy. The legacy
continuous-corner list is a zero-specificity default, so its most complex
selector cannot override a round variant. Checkbox marks retain their 16px
size and 4px corners, inside full labelled targets; switches retain their
existing thumb/track. No blanket pill conversion of cards, rows or fields.

| Component | Contract |
|---|---|
| `CommandButton` | Required accessible label; primary, secondary, icon or danger variant. Icon-only commands use the shared hover card, not another native title. Pending requires a reserved icon slot, blocks activation and retains its label, box and contrast. |
| `Switch` | A boolean, with native button activation, switch role and checked state; controlled by its caller. Thumb position communicates state without relying on colour. |
| `CheckboxGroup` | Labelled native checkbox inputs for independent membership choices. Changing one choice preserves unlisted values. Provisional native state resets to the caller value until that caller commits the intent. |
| `Stepper` | Named minus/plus commands, mono value, clamped limits and disabled end stops. |
| `Slider` | Native range keyboard/input semantics, visible value and a named reset command. Provisional native values reset until the caller commits. Set min/max/step before value: Chromium otherwise rounds a fractional initial value against its default integer step. |
| `MediaRange` | The media position bar (#453): a native range (arrows, Home/End, PageUp/Down, assistive adjust; min/max/step before value; `aria-valuetext` "m:ss of m:ss") over one painted track of buffered spans and the played part. A pointer previews on input and commits ONCE on release; a cancel or lost capture cancels; keyboard and AT commit on change. Each input is one transaction whose id rides every callback; a host `epoch` bump, a cancel or a lost capture kills the open one, and the physical press (tracked by pointer id) owns its inputs until that pointer really lifts. Its keydown stops, so a host's own arrow keys never double the step. `touch-action: none`; the dot is painted by the atom from the same `--p` as the played line, over the track inset by the dot's radius, and the browser's thumb is that size and unpainted (#462: one value, one geometry); the dot is an allowlisted round non-button. Not a settings `Slider`: no value text, no reset. |
| `Select` | One fixed measured popover, native 28/44px trigger with 24/28px field paint; unique combobox/list relationships, active-descendant cursor and focus return. IME keys do not select/commit; disabling closes its menu and blocks queued choices. Uses its full border-box height, 6px trigger gap and 8px viewport inset. `dense` only retains the legacy text-size role, never another height. |
| `Segmented` | A theme choice is never a Segmented row: it is shown, by `ui/ThemeOption` (board #189, which removed #176's colour swatch). One quiet neutral track, equal option targets and one travelling selection surface (`.slide-pill.control`), all on `--control-paint-radius` (a rounded rectangle since #218, not a capsule); selected text also has weight 600. No independently framed option buttons or unused tail inside the group. Every cell is at least as wide as its label in BOTH weights (a hidden zero-height copy at 400 and at 600), so no text leaves its cell and no cell moves when the selection does; when equal one-line cells do not fit, the label wraps inside its equal cell, a long word included, and the cell grows taller (#172). The travelling pill matches the chosen cell to within one layout pixel per edge (#172 ruling 2): `ui/indicator.ts` places it from integer `offset*` values on purpose (a client rect carries every transform, the root zoom included, #345), so a cell on a fractional position is met only to a whole layout pixel. Measured in #172 round 1: Chromium within half a layout pixel; WebKit at UI zoom 1.8 up to 1.22 layout px (761 and 776 real px, the same on main) and 1.06 (1280, Notify about), an open finding of the indicator, not of this control. |
| `ThemeOption` | Every theme choice (board #189): a radiogroup of preview cards, the WAI-ARIA radio pattern (one tab stop on the checked card, arrows/Home/End move the choice and the focus, wrapping). Each card's miniature is `.theme-look`, which wears its look's own theme block (§ The theme choice); the chosen card has a `--theme-option-ring` ring in `--accent-line` and a 600 ink label, the others `--text2`. A group is ONE row when its column holds every card (`--theme-option-w`×`--theme-option-h`); when it cannot (a narrow desktop column, a large UI zoom, a phone) it wraps to balanced rows for its count, 4 → 2 × 2, 3 → 3, 2 → 2, never an orphan (ruling 189-3: validator-2 measured Accent at 3 + 1 at 761 px). The mechanism is inside the atom: the options are split into those rows, and each row's flex basis is 0 while the group's one-row width fits and huge once it does not, so they wrap together; the group is as wide as that one row, capped by its column. On a phone the cards share the full width. Measured (Chromium 148): one row per group at 1280; Accent 2 × 2 and the others one row at 761 × 850 and at 860 with UI zoom 1.8, and at 390. |
| `Dialog` | The ONE modal shell (#317): scrim, card, phone sheet, `aria-modal` with the caller's role and label, IME-safe Escape, Tab wrapping over the dialog's fields and buttons, focus in on open and back to the opener on close, and the one motion. Escape is CONSUMABLE — the caller's `escapeGuard` peels its innermost open step first and the dialog closes only when nothing consumed it; the scrim is not routed through it. Only the top modal answers keys; a busy dialog neither cancels nor resubmits. Callers pass WORDS and actions as children — there is no `class` prop, and the confirmation's circular corners are keyed off `[role="alertdialog"]`. Back stays with the host's layer chain. |
| `ConfirmDialog` | Same confirmation mechanism, shared command buttons; caller supplies the verb, icon and failure text. Danger is severity, not a trash-icon classifier. Starts on Cancel, traps Tab inside, restores connected trigger focus, and does not cancel or resubmit while busy. Only the active modal handles keys. |

### Confirmation outcomes (#167, 2026-09-12)

Owner, 2026-09-11 03:00:
> 还有全局的一些消息通知规范，比如删除停止的提示。删除这类高危按钮的样式都统一。保证我们交互统一，注意我们的规范。

Interrupting a response remains immediate, plain amber and unconfirmed.
Stopping/closing a process is a red confirmed action with a stop/x glyph;
deleting/removing keeps trash. The caller names the captured object and what
is lost or retained. A local-copy deletion must not claim the server original
is deleted. Discard is neutral, with Keep editing and Discard.

The existing `ConfirmDialog` owns presentation and keyboard focus, never
the RPC. `confirmIcon` is independent of `danger`; a caller's `error` appears
inside the dialog as an alert and its accessible description, in the shared
error text role. Names and errors wrap within the existing scroll-capped
dialog/sheet. While busy, focus parks on the dialog itself: Chromium 152
otherwise dropped the disabled command's focus to BODY in 15 measured async
scenarios. The initial return target and listener lifetime are retained;
busy transitions do not re-register the modal or replace its return target.
Error text does not expire or animate in. A rejection remains
retryable on the captured object; successful mutation closes the matching
view, while a later read failure retries the read, not the mutation.

The shared component's mounted regressions were red before the independent
icon/error slots. Consumer execution and Back ownership are migrated in
separate #167 commits; this component change alone does not prove those paths.

### Local operation feedback (#167 batch 2, 2026-09-12)

`ui/OperationFeedback` is the one presentation for local success, error,
progress and actionable results. Files and Terminal both adopt it; their
private toast paint and flash animation are removed. It reuses `menu-surface`,
the shared error text role and CommandButton. Callers own position and actions;
the component owns no transport, timer, queue or notification policy.
The message flexes from its intrinsic width beside actions; a percentage-based
minimum made short copy errors wrap Close onto a second row in shrink-to-fit
popovers. Long text wraps inside the message column instead.

`feedback-lifetime.ts` owns `COMPLETION_FEEDBACK_MS = 1500` and the completion
scheduler. A local instance captures an attempt before awaiting and accepts
only that attempt's outcome. A queued expiry also checks the displayed
instance, so identical text does not make an old expiry current. Context exit
and disposal invalidate callbacks and cancel their timer.

Only an ordinary success/Copied notice expires. Errors and progress persist.
A result offering Open/Close is an actionable prompt, not a notice: it persists
until acted on or its operation context is replaced/exited. This qualifier was
approved on 2026-09-12 at 18:08; shortening the old download result to 1.5 seconds
would hide an action before it could be used. Unrelated jobs have separate local
slots, so copying cannot erase a download prompt or a connection error.
Plain success/progress does not gain a redundant Close button.
The progress glyph is `refresh`, turning only while the percent is unknown; a value with `glyph: 'download'` (Files' download path, board #307) wears `downloading` instead: a dashed ring that turns for the whole progress phase, known percent or not, around a still arrow into a tray (only `.dl-ring` animates, about its own centre; reduced motion holds it still).

A percentage reports measured transfer bytes only. Unknown Content-Length and
the write phase are indeterminate, not a synthetic ramp. A browser download
request does not claim that a file has been saved; a confirmed native write can.
Copy reports success only after `core/clipboard` returns true, retaining its
insecure-context fallback. Git errors do not expire as short success notices.

Feed and Board share the existing message-action generation model, lifted
mechanically before adoption, and use the common completion scheduler.
Message identity, never body equality, owns the checkmark and expiry.
Copy errors use the same OperationFeedback, anchored to the live Copy trigger
by `feedback-position` through `menuPlacement`/`menuHeightLimit`. The box wears
`.pop-layer`, is measured before showing, and is bounded by the message/notes
scrollport so it flips above inputs. Local resize/scroll tracking is disposed
with the box; the existing caller still owns dismissal. This replaces fixed
corner placement that Chromium measured over short-tail Copy/Raw and Board
input controls. It adds no flow row, reading-layout change or global listener.
Content bounds and the actual scroller are distinct: Board's `.notes` is
clipped and tracked through its `.detail` ancestor. The vertical anchor can
include an adjacent timestamp/tool row while retaining the Copy trigger's
horizontal origin. Unmeasured or off-scrollport boxes are inert as well as
not ready; opacity alone had left an invisible Close in the Tab sequence.

**Controlled icon tools (#157, 2026-09-10):** `CommandButton` accepts optional
`pressed`, `expanded` and `controls`, reflected as native `aria-pressed`,
`aria-expanded` and `aria-controls`. Explicit false remains `"false"`; absent
props omit the attributes. For `variant="icon"`, a pressed or expanded tool
keeps the shared neutral control surface and readable accent ink through
hover/press (#161 visual revision).
The caller owns mode/disclosure state and the controlled element's ID; clicks
only emit intent, and disabled/pending tools cannot activate. Ordinary command
styling is unchanged. Boolean preferences still use `Switch`, not tool buttons.

Modal ownership comes from the visible modal DOM through `activeModal`, not
listener registration order or copied open flags. The Hub drawer's earlier
Escape listener and desktop shell shortcuts yield before acting; stopping
propagation in a later dialog listener cannot undo an earlier action. Hidden
retained pages do not own keys; a modal still entering at opacity zero does.
This does not install a new global Back/history handler.

No control owns persistence or a second copy of committed application state.
Callers set pending synchronously before an asynchronous operation and enforce
its request/identity guard; the entity-level rules are below.
Do not use an always-enabled Save as the primary-colour demonstration.

Primary is solid fill; secondary has a quiet neutral surface without an outline;
icon commands are borderless; danger is quiet red until a destructive
confirmation uses solid red. Selected is a wash/marker, never a primary CTA.
Enabled uses readable ink; unavailable uses native disabled semantics at
0.4 opacity. Pending blocks input but retains normal contrast. The shared
disabled-opacity token can keep submitted form values readable while locked.
Focus-visible is a 2px readable accent-ink ring with 2px offset. Commands
outline their painted surface; native fields outline their full target.
Hover/press change paint only:
solid controls use 4% white / 6% black overlays, never press scaling.
Status and action are distinct roles.

| Role token | Light | Dark |
|---|---|---|
| `--accent-fill` / `--accent-fill-ink` | `#0074ad` / white | `#056f87` / white |
| `--accent-ink` | `#006699` | `#00d4ff` |
| `--text2` | `#5f636b` | `#a7abb3` |
| `--text3` | `#a8a8b1` | `#6b6e74` |
| `--control-border` | `#7a808a` | `#727884` |
| `--control-surface` | `#ededf2` | `#2a2a30` |
| `--control-hover` | `#e4e5eb` | `#393940` |
| `--control-selected` | white | `#494950` |
| `--control-field-bg` | `#f0f0f5` | `#28282e` |
| `--danger-fill` | `#c33535` | `#c33535` |
| `--danger-ink` | `#c33535` | `#ff5050` |

Brand accents and canvas colours remain unchanged in #161. Control boundaries differ
from decorative dividers: normal text pairs need 4.5:1 and essential boundary
marks 3:1. The fill/white-ink pairs remain above 4.5:1 even on hover.
Do not put necessary labels in the faint decorative `--text3` role.
Every ink token is OPAQUE (board #321, owner 2026-10-09: "左侧大侧边栏的灰色 icon
图标…拐折处的那一点比较亮"). `--text3` was `rgba(226,232,240,0.45)` /
`rgba(26,26,46,0.35)`; an icon's separate strokes each composite that alpha, so
where two meet (the files fold on its outline, the board divider's caps, a plus's
crossing) the overlap read 0.69 / 0.58 instead of 0.45 / 0.35 — measured on 36
of the 76 Icon.svelte glyphs, so the cause is the ink, not a few paths. The
opaque value is the old ink composited on `--bg`, so the two are identical on
`--bg` only; on any other ground (a `--surface` lift, an accent tint) the opaque
grey no longer takes on the ground's colour. A translucent ink token is a regression; tint with
`color-mix` or a surface, not an alpha ink.

The shared `config-*` atoms establish an 860px left-aligned canvas, aligned
header/body leading edges, field roles and 8/16/24px rhythm for #156 consumers.
`config-compact` explicitly opts a surface into the tighter rhythm above,
12px form leading inset and weight-500 field labels. The type roles and
user-overridable font stacks are unchanged. Other surfaces adopt it through
their own reviewed migration; it is not a global legacy-token change.

Preference rows use one shared owner: above 760px a grid with a minimum-110px
flexible label and a maximum-260px value, with 16px between. Compact rows use
a 108px label basis and the remaining width for the value, separated by 12px.
The value's intrinsic `max-content` width decides whether it fits beside the
label; unusually wide content wraps to the next line, without the former
arbitrary 240px floor. Segmented uses equal native grid columns, so its
intrinsic width budgets for the longest option in every equal track, not
the sum of unequal label widths.
On the desktop grid a row holding a segmented control lets its value column
grow up to the control's max-content, so its equal cells stay on one line
where the row allows; when even that line is too narrow, a label wraps inside
its equal cell (#172). The column's floor is the 260px cap or what the row
leaves beside the label's 110px minimum and the 16px gap, whichever is less.
A floor of the cap alone is 386px with the label and gap, and fix round 1 of
#172 measured why that is not enough: on web and Android the UI zoom is CSS
zoom on the root while the 760px query reads the real viewport, so a real
776px at zoom 1.8 keeps the desktop grid with a row of about 353 layout px,
and every segmented row left it. The band is real widths from 761px to
about 835px at zoom 1.8 and to about 789px at 1.7 (a stacked row is the
layout width less 78px). The Tauri desktop zooms the webview instead of the
root, so its query should follow; that is read from the code, not measured.
Two steps are left out on purpose. A desktop
step where the control takes its own line (the compact row's step) would be a
second row layout for one measured cell, and under a coarse pointer a
two-line label fits the 44px cell at no cost in height. A step of unequal,
content-width cells cannot be ordered between equal cells and wrapping in
CSS (a grid track's minimum is either a label's one-line width or its longest
word), and alone it overflows English at 320px (256px of labels in a 242px
line). This is where #162's "fall back without clipping" (below) first
reached the desktop row: before #172 it held only for the compact one.
The
owner's frame of 2026-11-20 is the reason: "To me + progress" needs 113px and
three equal cells in 260px are 86.7px each, so it ran 34px past its cell,
because the option's fixed `min-width` had replaced the grid's content
minimum. Known trade-off, measured: at a 776px desktop window the English
notify level wraps "To me + progress" onto two lines (the 110px label column
keeps its minimum); under a coarse pointer two lines fit the 44px cell at no
cost in height. A grown control's left edge no longer sits on the 260px
column line.

The UI zoom never makes the layout narrower than 320 px, the app's smallest
designed width (board #174). At 320 real px and zoom 1.8 the layout was 178 px:
a stepper (three touch targets) and the server list's check mark left their
Settings rows and the content scrolled sideways (#173, measured on main too),
and no wrap can fit three targets in a row of about 100 px. So the largest step
offered is `uiZoomCap(realWidth)` (`ui-zoom.ts`): the largest tenth with
realWidth / step ≥ 320, never below 100%; the zoom applied and shown is the
stored one clamped to it, and the stored value is never rewritten by the cap.
The real width is `innerWidth` on web and Android (CSS zoom on the root leaves
it unchanged: measured in Chromium and WebKit) and `innerWidth` × the applied
zoom on the Tauri desktop, whose webview zoom shrinks it (inferred, not measured
on a device). One module owns the zoom (`ui-zoom.svelte.ts`) and is the one
writer of `tmux_ui_zoom`.

Every text command button that `Preferences.svelte` itself renders takes the
command button's one wrapping form (`wrap`): where one line does not fit, its
label wraps inside the button, which never leaves its row and never makes the
content scroll sideways (#173; at 390px and UI zoom 1.8, "Send a test
notification", "Restore all defaults" and "Share connection link" left their
rows). One line looks as before; icon-only commands have no label and keep
their square. The Agent pages that Settings embeds (`AgentsPage`,
`BackendsSection`) keep their own rules and were not measured by #173.

The row minimum is 48px with 5px vertical insets; a 44px touch control
naturally makes it 55px including the divider. Labels and error/status text
wrap rather than clipping; the control column has no inherited 240px floor.
Font values use quiet unfilled Selects and standalone switches align right.
The last row drops its separator.
Entity forms opt into `config-entity` alongside `config-compact` (#163).
Short input/Select labels share a 110px-minimum flexible label and a value
capped at 360px, with the same 16px gap. Their multi-field groups become
one column; groups of checkbox choices keep their existing layout. Under
760px, short rows use the same 108px label basis and 12px gap as preferences.
Choice buttons wrap when their intrinsic label needs it. Native inputs and
editable Selects use the remaining width, not the input's default 20-character
intrinsic size; their existing horizontal editing behavior handles long text.
Textarea labels remain
above their writing surface, never inheriting a horizontal label basis.
The 128/140px editor minimum does not replace native rows, auto-growth,
vertical resizing or the existing maximum-height/scroll rules.
Neither the grid nor the compact tokens create a containment ancestor for
fixed Select popovers.
Terminal cells, cursor metrics and gesture coordinates are outside this scope.

### Configuration forms and persistence (#156, 2026-09-10)

Settings and Agent/Team/Skill/MCP/global-instruction editors use the shared
canvas and controls above. Page sections are unframed; a team member is a
repeated object, so its single frame remains. Remove the replaced 720px
centered Settings cards, 980px Team editor and private field/command sizing.
Category and object lists wear `config-navigation`, including the initial
list before an editor is open. Their touch floor is a real row rectangle,
not overlapping hit-area overlays.
Header titles wrap at a 160px flexible basis and may grow the header; commands
remain one right-aligned group. Never shrink type or elide the object name to
preserve decoration. In a collapsed editor, one left Back replaces right
Cancel; both use the same draft guard.
Member sources and team-member summaries are readable metadata (`--fs-sub`,
`--text2`), not micro decoration. Redundant file labels do not take width from
the category name; the global document is already named in its own object row.
Font-preview Selects change family, not size: they use the same body step as
other configuration values, without the legacy `dense` option.
Skill descriptions keep that body step in both reading and editing states.
The click-to-edit reading target respects the shared minimum height; built-in
descriptions are plain read-only text, without a misleading edit action.
Entity failures use the same `config-error` text role and alert semantics as
Settings; a page-local error frame does not introduce another state style.

The Agent page retains categories, rows and editor as logical levels. A root
ResizeObserver reads the actual container and requested sidebar/row widths;
`--config-editor-width: 480px` is the editor budget. If three columns cannot
fit, rows and editor alternate beside categories. If two cannot fit, levels
drill in one column. Saved divider preferences are not overwritten by this
adaptation. This is not a CSS containment ancestor for fixed Select menus.
The list stays mounted, preserving its scroll position on an editor return.

Only two persistence models exist:

- **Immediate preference:** independently valid, reversible local settings
  apply immediately. They do not get Save/Cancel. Commands and asynchronous
  validation show their own pending/error state.
- **Draft entity:** Agent, Team, Skill, MCP and global instructions use an
  original fingerprint and a working copy. Save requires a valid new/dirty
  value and no pending operation. The same payload definition measures dirty
  state and builds the write; team disclosure is not data, while unknown
  references and inline MCP objects remain data. Built-in skills and existing
  identifiers are read-only, not dimmed to imitate disabled fields.

Agent-family Save and Ctrl/Cmd+Enter enter one handler; IME key events do not
submit. Capture payload and editor generation before awaiting. Lock the
submitted fields without dimming their values, block duplicate activation,
retain text on failure and return to the originating list/category on success.
An unnamed skill import returns to its list too, rather than opening the first
imported definition as a different editing task.

Cancel, Escape, in-pane Back, object/category picks, external editor requests and the
Settings host's category exit use one guard. Dirty exits use ConfirmDialog;
Keep editing preserves the draft. Confirmations use the shared bottom-sheet
form below the compact breakpoint and the centered form otherwise. A single
bounded exit intent received while saving waits for the operation and is then
rechecked against the current draft.
Settings registers this guard instead of copying dirty/pending flags. Hiding an
already-mounted page on a global tab switch preserves the draft. No global
desktop Back/popstate or reload trap is added.

Global instructions cannot be saved from an unfinished or failed read.
Every opening has its own generation, including reopening the same document;
an old reply cannot replace the newer text. Skill refresh also guards dirty
work and freezes its target before awaiting. Skill file and file-list requests
have their own sequence so a pre-refresh reply for the same path cannot
overwrite the refreshed preview. Select and modal key handling precede the
editor's Escape guard.

### File tools (#157, 2026-09-10)

Files tools adopt the shared command metrics and state contract too.
#164 (owner, 2026-09-11) refines dense tool groups through the shared
`compact-tools` inset, without changing CommandButton state/activation or
28/44px native targets. The toolbar stays one row and measures whether a
trailing More menu is necessary; it is not a fixed device-specific cutoff.
The listing is a
content surface, not a navigation sidebar. It fills an unused preview area,
then uses its own SideHandle width beside an open preview. Names wrap in full,
with size on the right in the same row, superseding #157's secondary-line
rule. Ordinary files/folders share one row minimum; long names may grow.
See [file-handling.md](file-handling.md) for the verbatim owner correction,
measurements, width bounds and unchanged routing/Back contract.

### Chat command adoption (#166, 2026-09-12)

Owner, 2026-09-11 03:00 (verbatim):
> 还有 chat 界面里的一些按钮风格都帮我也检查都统一一下。

The remaining Chat commands still used private/legacy button paint and
negative-inset touch overlays. Their native layout boxes did not describe
their hit regions; Raw/window selection also existed only as a CSS class.
Hub header, Drawer commands, filter exit and picker footer now use
`CommandButton`. Native targets occupy 28/44px in flow; the paint keeps the
already-approved compact inset. No invisible hit region crosses another
command. `hub-atoms.css` owns the matching Chat/Drawer header line: 42px
minimum, the shared 2px tool vertical inset, 10px inline inset and 4px gap.
Coarse targets can grow both headers together without a second row.

Desktop partition commands expose controlled expanded state and their
region relationship. Compact page-navigation commands do not pretend to
expand hidden drawers. The title remains selectable, with its menu beside
it; rename and all project verbs keep the same captured action list.
Window chips remain native choices, not command buttons or a second roster:
their selected state is `aria-pressed`, their 28/44px native box retains the
shared vertical paint inset, and dots keep the one status language.

Copy/Raw are icon commands with accessible names and the shared hover card.
The existing `.m-acts` overlay owns position only, offset by half the actual
target height; CommandButton owns all paint and focus. Board's identical
note Copy adopts it too, so the old button recipe is removed whole.
Incoming tools use safe end alignment: a very short bubble falls back to
its left edge instead of sending Copy outside the scrollport. Outgoing tools
remain right-aligned. The empty alignment track passes pointer input through;
only the native commands intercept it. Compact Feed reserves half a target
in its existing bottom padding before any action opens, so last-message tools
do not create scrollable overflow or get clipped by the composer.
Board's notes container reserves the same half-target before its note input;
otherwise the Copy command took 14px of that input's native hit region.
Quiet painted icon tools can expose the same controlled selected wash as
borderless icon tools. Ordinary text/primary/danger commands are unchanged.
No permanent row, message context menu or new toast is introduced.

Inline prose folds, timestamps and data rows retain their content roles;
the shared `.to-tail`, Roster/Composer commands, RPC payloads and capture
listener order are unchanged. Interrupt remains plain amber and recoverable;
process stop, removal and project deletion remain red shared menu actions
with their existing confirmations. Operation feedback and confirmation
policy changes belong to #167, not this control adoption.

Chromium 152.0.7977.64 measured two 9x42px overlapping header hit regions
at 390px in the baseline and none after adoption. Seven general variants
(desktop/390px, both themes, reduced motion and wide touch) pass the
shared target/state checks; four edge variants add 360px, 1000px splits,
short incoming/outgoing tail messages and Board note/input boundaries.
Restoring only the old 6px bottom padding reproduces 16px extra scrollable
height; restoring only right-alignment sends short-message Copy 6.53px
outside the left edge. Both negative controls fail and recover after removal.
This is a real-component, controlled-RPC browser fixture, not a native APK
or full App safe-area/assistive-technology acceptance pass.

### Legacy consumers during migration

The following records explain existing non-migrated atoms and historical
owner decisions. Their 24px/28x26px/pill configuration variants are replaced
by the contract above, not extended by new page-local overrides.

- `.chip-btn` — bordered text chip; `.primary` accent wash; lone `.danger`
  quiet until hover. `.chip-btn.primary.danger` = SOLID red with white ink,
  reserved for the confirming button of a destructive dialog.
- `.icon-btn` — BORDERLESS icon square (28×26), the page-head action dialect;
  the rail's grammar, not the chip's (owner, 2026-08-28: icon-only actions
  drop the thin frame, "类似…选项卡图标的风格"): hover = `--surface2` wash,
  press/toggled-on = `--accent-bg` + accent ink, disabled = 0.4 opacity (the
  border used to carry visibility). Label goes in `title` + `aria-label`.
  `.danger` reds its ink and tints the wash. Files' `.tool-btn` and Sessions'
  pill variant wear the same skin at their own touch sizes. Editor heads
  (AgentsPage) speak it too — save/cancel/delete/refresh are icon-only with
  the label on hover (owner, 2026-08-28: "能用图标就不用文字了…鼠标移在上边
  才有小的文字alt标签"); the confirming action is `.go`, the same borderless
  button — and when a `.go` is CLICKABLE it is a FILLED button: solid
  accent, page-background ink, hover by brightness (app.css, one app-wide
  rule). The owner could not spot the armed ✓ (board #98), and round two
  settled the shape: "可以用带背景色的按钮…不要用单独的线条了，颜色也调回
  以前的颜色" — the solid-fill-for-the-confirming-action grammar
  `.chip-btn.primary.danger` already speaks, in the accent instead of a new
  colour. Disabled it drops to the shared quiet grey. `.go` is worn by
  CONFIRMS only — the boardNew `+` opens a form and stays a plain
  `.icon-btn` (owner: "加号按钮不用调整"). No page redefines the go colour
  locally (the old AgentsPage accent ink retired into this rule) — emphasis
  by colour, not by a
  frame. Dialog CTAs keep their text chips: a destructive confirm must read
  its consequence.
- `.side-row` — sidebar list row; hover `--surface2`; open/selected is the
  CHAT's selected pair, the `--bubble-in` fill the Hub's selected card wears
  (Roster `.acard.sel`) with `--text` ink, against neighbours in `--text2`
  (the chat's own pair: a team name rests in `--text2` and is `--text` when
  chosen; #96 round 1, reviewer note 10: the ink half was missing, every row
  wore `--text`, measured selected and neighbour both rgb(226,232,240)
  dark); the fill is ONE rule in app.css beside the resting-ink rule
  `.side-row:not(.proj-row)` (a project row keeps its ink, its sidebar's
  travelling marker is the mark there), in every
  sidebar and at every width (compact Settings' own `--control-surface` open
  paint from #162 is gone); a `.proj-row` yields it to its sidebar's
  `.slide-pill.soft`. History: #94 added an inset 1px `--accent-line` to the
  12%/8% accent wash, because the wash alone was 1.23:1 / 1.10:1 against
  `--bg2` (owner 2026-11-09 04:16: "左边的选中的标签没有高亮"). The owner
  rejected the stroke (05:14: "选中的样式应该是背景色的样式吧，不是画一个线条
  框，要和 chat 风格一致"), so #96 took the chat's fill instead. That fill is
  1.14:1 (dark) / 1.07:1 (light) against `--bg2`; the 3:1-by-fill floor
  yielded to "same as chat" (orchestrator, #96 note 2). If it is still too
  faint on a device, `--bubble-in` itself gets stronger, so chat and
  sidebar move together; a sidebar-only paint is a second species.
- A resting CARD on the page canvas (agent cards, the connect card) wears
  `--surface` + 1px `--border`: dark-theme elevation is the surface lift,
  never a black drop shadow alone — `--bg`-on-`--bg` with a black shadow
  reads flat on the near-black canvas (owner, 2026-09-05: "第一次启动的
  时候，选项的卡片后面没有阴影"). A drop shadow may ride along for the
  light theme, where it does show.
- The Hub roster's agent TAB (board #236) — the one Chrome-tab selection
  idiom, reserved for the destination strip above the composer: at rest a
  card is a bare name (no paint, no line), hover is the `--surface2` wash,
  and the SELECTED card and the composer BAND below are ONE ENCLOSURE wearing
  the AGENT BUBBLE's own paint — `--bubble-in` fill, `--bubble-line` edge
  (owner, 2026-09-22: "和 Agent 返回给我的消息框的亮度色彩差不多就可以…整体加
  一个稍微淡白色的边"). The contrast comes from the strip's `--hub-tab-frame`
  going DARKER beneath (per-theme opaque, dark `#06060a`, light `#e2e2e8`),
  never from a brighter tab ("会不会有点过亮了？…把其他地方变得更暗的方式来解
  决"). The lit tab's fill overlaps the floor line and the band's top edge by
  1px through a join layer of its own (the paint box and its strokes end at
  the floor), so the outline breaks exactly at the junction. The band's top edge is the
  strip's faint floor line, which the lit enclosure breaks and its outward
  feet turn into (2026-09-23; the earlier "中间分隔的横线不要有" was about a
  line that also crossed under the lit tab). MULTI-SELECT IS ONE ENCLOSURE: under All (and while All previews)
  the DESTINATIONS GROUP (`.tabs` — the All tab plus the live agents, sized to
  its content) is the lit tab — one fill, one edge, zero lines between
  siblings ("就用一个大的包边…不要有很多线拐来拐去") — and per-card paint
  switches off. The `+`, a stopped identity and the space behind them stay
  OUTSIDE it: they are not destinations ("不要把加号后面的这些区域也都框出来"). An inactive
  tab's LABEL dims to `--text2`, two signals for one state; avatars, status
  dots and context rings keep their colours because they are live facts. Top
  corners `--ui-radius-control`, fill down to the strip's floor in the
  single-row strip; the wrapped expanded list keeps closed rounded boxes. The
  swap animates on `--t-move`. A second wearer of this idiom needs a recorded
  reason — and has one since #365 (below).
- THE TAB STRIP (#365, owner 2026-10-14: "Terminal 上方的 Tab 栏和 Chat 上方的
  Tab 栏，样式需要做得更加一致一些"): the roster TAB above is now ONE atom for
  every row of mutually exclusive DESTINATIONS — the Chat roster's agents and
  the Terminal's windows — in app.css: `.tab-strip` (the `--hub-tab-frame`
  frame and its floor line), `.tab-group` (the destinations group that holds
  the one marker), `.strip-tab` (a destination: bare name at rest, the
  `--surface2` wash on hover, label dimmed to `--text2` while another is
  current), `.slide-pill.tab` + `.tab-shape` (`ui/tab-shape.ts`, the one
  travelling outline). Height, inset and foot are the strip's tokens
  (`--tab-paint-height` 30/32px, `--tab-foot` 8px; coarse: 36px targets, the
  2px paint inset — the owner's 2026-09-24 exception to the 44px floor holds
  for every tab strip). What a strip opens INTO is its own: `--tab-fill` /
  `--tab-line` — the Chat composer band (`--bubble-in` / `--bubble-line`), the
  Terminal's terminal (`--bg` / the head `--border` the floor line replaces).
  Content is the strip's: avatars, rings, team clusters and Stop in Chat; the
  backend mark and `index:name` in the Terminal, with its `+` and
  split/close/collapse commands after the group. The LABEL's type is the
  atom's, not the content's: the Chat tab name's display face, `--fs-ui`,
  600, on both — the whole `index:name` wears it, because a second face
  inside one label would be the inconsistency the owner asked to remove. A
  scrolled strip fades at its clipped edges (`.edge-fade` + `scrollEdges`,
  the roster's), so a cut label never butts against the title. What the lit
  tab is filled with is what it opens into, by design: Chat's lit tab is the
  composer band's `--bubble-in`, the Terminal's is the terminal's `--bg`. In
  the dark theme `--bg` is close to the frame, so the Terminal's lit tab
  reads by its outline, its full ink and its join into the terminal, not by
  a brighter fill; a lighter fill there would make the tab a block of a
  different colour from the terminal it opens into. The phone Terminal
  head is 44px (main: 43): the 8px head padding plus the 36px tab standing
  on the floor line that replaced the 1px border; recovering 43 would need a
  raw 7px inset (orchestrator, 2026-10-14: keep 44).
  Why tabs and not the old accent pills (orchestrator ruling): one current
  item among many reads as tabs with ONE marker; accent pills read as
  toggles, which is what `AgentChip` is kept for (MRU chips, the pane
  picker, the collapsed and split-cell badges). A page re-declaring the tab
  paint, a second marker, or a pill strip for destinations is a regression;
  `Terminal.source.test.ts` pins both wearers to the atom. Measured on the
  branch: the Chat roster at 1280 is box-for-box identical to main; the
  Terminal strip is 42px at 1280 (tabs 34px) and 44px at 390 touch (tabs
  36px), and the marker glides on `--t-move` to the picked, added or
  remaining window.
- `.pick` / `.agent-pick` / `.pchip` — stadium toggle chips for MEMBERSHIP
  (skills, roster picks); selected = `--accent-line` border + `--accent-bg`.
- Inputs — the dense field dialect: `--input-bg`, 1px `--input-border`,
  `--ui-radius-control`, `--fs-ui`, padding 6px 9px; focus = accent border.
  `ui/Select` is the ONE dropdown (its `editable` mode is the one combobox);
  a native `<select>`/`<datalist>` is a regression.
- Segmented rows / steppers (Preferences) — `--ui-control-height`,
  `--ui-radius-control`, `--ui-font-control`. A segmented row is
  `ui/Segmented` (`options` / `value` / `onchange`), never hand-rolled: the
  accent wash + ring is ONE `.slide-pill` that travels to the chosen option
  (motion.md §1.14), the buttons keep only their ink (`.state-ctl` cross-fade)
  and the chosen one drops its own border so the pill's ring shows.
  `ui/segmented.source.test.ts` pins it.
- Dialogs — `ui/Dialog` is the shell of EVERY modal (#317: four copies had
  drifted into three shapes, two of them with no Escape, Tab trap or focus
  restore), and `ui/ConfirmDialog` is the one confirm inside it; phone =
  bottom sheet with 44px buttons that rises on `sheet-up` under a fading
  scrim, desktop = a centred card that fades. The content dialect (`.dlg h2`,
  `.dlg-note`, `.dlg-error`, `.dlg-actions`) lives in app.css because the
  children belong to the caller. Solid red confirm per above.
  The phone sheet rests on the SHELL's bottom edge, `bottom: 100% - --app-height`
  (#56's one keyboard state), not on the layout viewport's (board #59, the
  owner's phone: the agent-rename box under the keyboard). A WebView from M139
  shrinks only the visual viewport for the keyboard, so a fixed `bottom: 0`
  sat under it. With the keyboard up the sheet drops its safe-area padding
  (`--sab: 0px` under `html.keyboard-open`, so the existing padding rule
  applies), and the one dialog `max-height` is the shell's height, never the
  screen's. No new geometry values are added. Measured in Chromium (Docker) in both
  keyboard modes; `dialog.source.test.ts` pins the rule.
- The `Select` trigger's chevron is a `.flip` that turns 180° while the list
  is open (both the button and the combobox mode — the combobox puts the
  rotation on an inner wrapper so its own centring transform stays put); the
  list itself does not animate beyond the "invisible until measured" guard.

## 4 · Hover / active, two families only

Configuration commands use the scoped state matrix in §3; the legacy
press-scale/brightness details below do not override it.

**Hover is a pointer's paint; a finger gets the same paint while it presses, and only then (board
#392, 2026-10-16).** Owner: "应用里还是有很多按钮，点击的时候背景不太对。背景应该只是按钮的这个区域，现在经常点击
下去，背景就是一片非常大的方框，看起来非常丑，尤其是在设置页面". Two causes, both measured in Chromium with
touch emulation (`hover: none`, `any-pointer: coarse`) on 14–16 phone pages (Chat, Board, Files, Terminal,
all of Settings, the project drawer): **(1)** a tap sets `:hover` and nothing clears it until the next
tap elsewhere — a Settings `.side-row` still had `:hover` true and its `--surface2` wash on the whole
374×44 row 1.5 s after the finger lifted (the family-2 wash was correct for a pointer and a stuck slab
for a finger); **(2)** the browser's own tap flash, `rgba(0,0,0,.18)` over the control's whole border
box, square-cornered, on every control that had not declared `-webkit-tap-highlight-color` itself — it
had been added class by class in 54 places, and each control added after them flashed: the Settings
segmented controls (`.state-ctl`, 79–119×44), the server rows (`.sm-pick.menu-item`, 266×80), the address
row (358×44), the chat's agent rows (`.start-row`, 370×44), the composer field, the Files breadcrumb, the
About link. Before, over 271 controls: 36 flashed (11 classes), 142 held a hover paint (15 classes, the
widest 374×44). After, over 276: 0 and 0, and 155 (not 114) paint on press. The rule, in two places:
`html { -webkit-tap-highlight-color: transparent }` in app.css, inherited by everything, and no stylesheet
re-declares it (the 54 copies are gone); and `scripts/hover-guard.mjs`, a PostCSS plugin on every
stylesheet (app.css and each component's `<style>`), which wraps a `:hover` rule in
`@media (hover: hover), (pointer: none)` — a pointer that can hover, or no pointing device at all, which is
what a headless browser reports (`hover: none`, `pointer: none`; measured) and a test rig drives with synthetic
hovers: guarded on `hover: hover` alone, every hover in a headless Chromium disappeared and a live check of a
hover wash read as a regression; a phone reports `pointer: coarse` and is in neither branch — and,
when the rule only repaints its subject (colour, background, border colour, shadow, filter, a paint
variable) and the selector has no `:active` rule of its own, adds the same declarations under `:active`
right after. A list is split (`:is(:hover, .cur)` keeps `.cur` everywhere); a rule that reveals or moves
something (`opacity`, `display`) is guarded and given no press. Selectors and media conditions are READ WITH
css-tree's parser (a first-match regex rewriter let four shapes through the review; the parser is the fix, not a
longer list of examples). Accepted: exactly one `:hover` per selector, either in a plain compound or as a member of
ONE flat `:is()`/`:where()` that is a direct part of the selector, whose alternatives are plain classes and
argument-less pseudo-classes of the same weight as `:hover` (so splitting cannot lower the hover arm's
specificity). Everything else throws at build time naming the selector: `:hover` inside `:not()`, `:has()`,
`:nth-child(of)` or a nested group, a second `:hover`, an id / type / attribute / combinator alternative. An escape
(`.a\:b:hover`) is read by the parser and is fine. The press twin renames the real `:hover` node, so
`[data-x=":hover"]:hover` keeps its attribute. A media rule counts as an existing guard only when it IS one
(`(hover: hover)`, `(any-hover: hover)` or ours); a negation, an OR with another query or any other condition is not
trusted and the hover inside it is guarded again, which is always correct. `scripts/hover-guard.test.ts` asserts the
OUTPUT'S meaning, not just that a guard is present: each rewritten selector is run in jsdom with the pseudo-class
turned into a class by the parser, every element must match with the same specificity as before, and the press twin
must equal the hover arm exactly. So a control is written ONCE, as the pointer's hover,
and a finger's press is its twin: nothing authors the pair and nothing can drift. Also pinned there: every stylesheet
in `src` (as Svelte compiles it) comes out with no `:hover` outside the guard, and no copy of the tap rule. A row that
contains a button still washes whole while ITS button is pressed (the row is the target; `.proj-row`, `.side-row` —
the family-2 rule), for as long as the press lasts.

**The rule, and its stated limit (orchestrator ruling on #392, 2026-10-16: no code).** The gate follows the
PRIMARY input's capability, the platform's standard signal, not the latest input: `hover: hover` is true on a
touch laptop, so a tap there can still leave a hover until the mouse moves, and a tablet or a phone with a mouse
attached (`hover: none` primary) gets no hover wash from the mouse. Both are accepted: the owner's report is a
phone, which the gate covers, and tracking the latest input in JS would be a second mechanism for a rare case.
The measurements above are the pure-touch profile (`pointer: coarse`) and claim nothing wider. The
`(pointer: none)` clause is policy too: a device with no pointing device at all has nothing that can tap, so
showing hover paints there is harmless and keeps a synthetic-hover test rig honest; a phone reports
`pointer: coarse` and is in neither branch.

- CONTROLS (text chips, inputs, select triggers — anything wearing a drawn
  border): border → `--accent`, text → `--accent` (danger controls red
  instead). No fills. Icon-only buttons are NOT here: borderless, they hover
  in the wash family below (like the rail).
- ROWS & MENU ITEMS (side rows, menu buttons, list rows): background →
  `--surface2`, text → `--text`; toned verbs keep their tone and tint their
  wash (`color-mix` 14%).
- Solid CTAs brighten (`filter: brightness(1.07)`); pressing scales 0.93–0.95.
  All at `--t-fast`. Hover is never the only affordance (phones exist): a
  hover-revealed control must have a tap/long-press route.
- ONE exception, named: an icon command standing ON a surface that already
  carries the hover takes `CommandButton`'s `bare` modifier — no rest, hover
  or press paint, the glyph is the control; hit box, focus ring, pending and
  disabled unchanged, and never on solid paint. A wash there would be a
  second layer of the same hover. Today the roster card's Stop only (board
  #211, owner 2026-09-20: "停止按钮就不用加背景了，就红色方块我直接点就行"); a
  toolbar's icon commands stay in the wash family.
- A command whose label may run to several lines takes `CommandButton`'s
  `wrap` modifier (board #107 F6: an ask's options): the label wraps, the
  button grows by its lines and keeps the one-line command's own space above
  and below the text (`padding-block: (--control-height −
  --control-line-height) / 2`), so every line stays inside the inset paint
  at every control height (touch 44 with a 6 inset). Restyling a button's
  height around the atom is not this; every other command stays one line.
- A command with no icon of its own that can still go pending takes the
  `reserve` modifier (board #107: an ask's options): the atom keeps an EMPTY
  icon slot, nothing drawn at rest, the pending spinner in that same slot, so
  the label never moves and the pending contract (contrast, aria-busy) holds.

**A prose link is accent at rest and underlined only on hover (board #478, 2026-10-28).** Owner: "这里链接，不要高亮
下划线显示了，只是鼠标放上去才有下划线，减少注意力分散". The browser's default underline on every path and URL in a
message, a skill doc, a file preview and a tool row was a second mark on top of the colour, repeated in every line
that held one. ONE pair of rules in app.css carries the look for all four surfaces: `.md a`, `.md-render a`,
`.step .st-text a` and the Show-the-rest control `.m-unfold` are `--accent` with `text-decoration: none`, and their
`:hover` arm adds `text-decoration: underline` at `text-underline-offset: 2px`. The hover guard (above) wraps that
arm in the PRIMARY input's capability, `(hover: hover), (pointer: none)`. What was measured is the pure-touch
profile (`hover: none`, `pointer: coarse`, Chromium touch emulation at 390): no underline at rest and none after a
tap, so the colour alone says "link" there, as on every inline link (the tool row's path included; its target is
its text, #488). The stated limit
of the rule above applies unchanged: on a touch laptop (`hover: hover`) a tap can leave the underline until the mouse
moves, and a phone with a mouse attached gets no underline from the mouse. A component declares no link colour
or underline of its own: a new prose surface joins the two lists in app.css, and `.m-unfold` keeps only its layout
and font. No new token, no new tempo, no layout. Pinned by `controls.source.test.ts` (both rules and their
members, their order, the real guard, and no per-surface link paint in FilePreview, Feed or AgentsPage). Not
covered: a link that is a control with its own paint (Settings' About link), which is a command, not prose.

## 5 · Menus & popovers

- **Trigger-anchored scroll ownership (#180, 2026-09-12).** A ContextMenu
  with a rect anchor and connected trigger closes only when a container of
  that trigger scrolls, through `scrollMovesTrigger` in placement.ts, the
  same predicate PanePicker uses. Sibling feed/terminal output does not move
  the trigger and must not dismiss an action menu mid-choice. Pointer anchors,
  trigger-less menus and detached triggers retain broad outside-scroll
  dismissal. Own-list scrolling remains exempt; no new listener is installed.
  A mounted regression first reproduced the All menu disappearing on Feed
  scroll, then pins sibling/own/ancestor paths and the pointer-anchor control.
- **Shared popup chrome (#165, 2026-09-12).** Owner, 2026-09-11:
  "对了右键的菜单风格都检查统一。" The later compact correction
  ("很多卡片按钮什么的，不要这么傻大的", 2026-09-12) is the reason to
  use 28px pointer rows rather than enlarging every action menu to the old
  36px Select rows; coarse rows remain 44px.
  `menu-surface` owns only background, border, the 16px round panel and the
  softer shadow derived from `--control-shadow`. ContextMenu, Select,
  PanePicker and HoverCard share this paint without sharing roles or content
  layout. `menu-list` opts list-shaped content into 5px padding and 2px gaps;
  `menu-item` owns 4px/10px padding, 8px content gaps, 12px row corners,
  UI-face text (12.5px pointer / 13.5px coarse), hover/cursor and disabled paint.
  These metrics live in app.css, not repeated component styles. Font-preview
  option text still uses its requested family; data headings/hints keep mono.
  Long labels/headings wrap; hints yield width to labels. One optional leading
  icon column aligns a mixed list without reserving it for an icon-free list.
  Menu actions are explicitly non-submit buttons. ContextMenu keeps
  menuitem/menuitemcheckbox, Select keeps options, PanePicker keeps its
  dialog/chip composition, and HoverCard remains a non-interactive tooltip.
  Width/height/position and dismissal stay with their existing owners.
  ContextMenu uses `width: max-content` before its viewport cap: once labels
  wrapped, auto shrink-to-fit width depended on the already-clamped left
  position, creating a ResizeObserver feedback loop at the right edge.
  Warning **text** mixes 60% `--status-warn` with `--text`, reaching 5.42:1
  on light background and 4.76:1 on its 14% warning hover wash; raw dot amber
  failed 4.5:1. Destructive text uses `--danger-ink`. This derives readable
  menu ink from existing semantics, not a new status palette or a change to
  the Stop glyph's separate 3:1 contract.
  Chromium 152.0.7977.64 verifies 96 corner/zoom/theme/input cases without the
  width/position feedback loop, plus real Hub/Files menu consumers. The measured
  warning-text floor is 4.75:1 including hover. This paint adoption does not
  claim that unrelated picker or keyboard behavior is already corrected.
- **Keyboard cursor boundaries (#165, 2026-09-12).** ContextMenu and Select
  use `ui/menu-navigation.ts`: the first Up enters at the last enabled item,
  Down at the first, and Home/End use the same edges. Applying modulo to an
  unseated `-1` cursor previously skipped the last item on Up. Moving the
  active-descendant alone also left Select's End choice outside its viewport;
  each view now reveals the chosen row through native `scrollIntoView`.
  ContextMenu has one tab stop, closes on Tab without stealing the next focus,
  and ignores keys owned by a foreign field. Select focuses its native
  trigger on opening and likewise ignores foreign focus. Existing IME,
  disabled, modal and activation gates remain; no global navigation trap.
- **Rich picker boundaries (#165, 2026-09-12).** The server chooser is a
  non-modal dialog with native Tab-navigable controls, not a menu with nested
  editing controls. Its explicit switch/rename decision and focus/IME rules
  live in websocket-client.md. It adopts the same frame/list paint, with a
  two-line row budget derived from two control line boxes and padding.
  PanePicker and HoverCard also measure border boxes and constrain width in
  zoom-corrected viewport space. The tooltip remains non-interactive: no
  scrollable clipping is added to hide facts. PanePicker preserves its
  terminal-aware ancestor-scroll rule and yields Escape to an active modal.
- **ContextMenu activation contract (#164, 2026-09-11):** checked view/tool
  choices announce `menuitemcheckbox` and `aria-checked`; ordinary verbs remain
  `menuitem`. Disabled entries reject queued activation too. Its dimensions
  include borders, its height is bounded inside the same 8px viewport inset,
  and internal scrolling remains exempt from outside-scroll dismissal.
  The focused menu announces its keyboard cursor through active-descendant
  IDs and scrolls that item into view inside the bounded list.
  Coarse pointers get 44px rows even on wide screens. Opening moves focus into
  the menu so earlier territory-based Escape listeners see the correct owner;
  active modals keep their keyboard priority. Connected focus is restored
  before invoking an action, so a following dialog inherits the live origin,
  and cleanup never steals focus from a newer control. Earlier Hub capture
  handling yields to menu territory instead of closing the drawer below it.
  These are shared prerequisites,
  not a second Files menu or a global history trap; #165 supplies the shared paint.
- ONE popover mechanism: `position: fixed` layer placed by `menuPlacement`
  (`anchorOf`/`pointAnchor` divide by `--ui-zoom`), styled `--bg` surface,
  1px `--border`, the shared `menu-surface` frame and `menu-item` rows;
  invisible until measured. Dismissal set: outside pointerdown, Escape, any
  ancestor scroll, resize, and the phone's Back where the app owns it
  (`ui/popover-back.ts`, board #157: registered by the popover itself, never
  by its caller; app-shell.md § The phone's BACK gesture) — and every transient layer auto-hides after its
  job (owner rule, 2026-08-22). "Ancestor scroll" is a CAPTURE listener on
  window, which also hears the layer's own list scrolling — each layer spares
  itself (a long Select closed the moment it was scrolled; review 2026-09-03;
  `ui/popover.source.test.ts`).
- **A popover placed BESIDE its anchor, for the rail (2026-10-09, #326).**
  `menuPlacement` takes `side: 'below' | 'right'` and returns the ROOM it
  found with the position (`{x, y, maxW, maxH}`). The desktop rail's bell and
  server switcher sit in the bottom-left corner, so a menu placed below them
  flipped up and clamped onto the 8px margin — i.e. over the rail, hiding the
  buttons the reader wanted next (owner: "小窗口就把上面的区域覆盖住了 导致我
  没办法再去点其他按钮"). With `side: 'right'`, `x` is the anchor's right edge
  plus the gap and is NEVER clamped back; a narrow window shrinks `maxW`
  instead, and the caller caps itself with `--pop-maxw`/`--pop-maxh` and
  scrolls inside. The box to clear is the CALLER's: App composes a rail
  control's vertical span with the RAIL's right edge (`popoverFrom`, derived
  from `el.closest('.rail')`), so the popover clears the whole 46px column and
  the same `centre` store opened from the Hub's header bell still drops below.
  The rail is not gated on 760px — a forced Desktop layout shows it in a
  narrow window — so the guarantee is by construction, not by breakpoint.
  `popOrigin` takes the same `side`: a beside-right popover grows from its
  left edge, and both rail popovers resolve position, room and origin from ONE
  `popoverFrom` answer, so an intro can never start at a corner the popover
  was not placed against.
  An ICON-ONLY segmented option (the scratch panel's two edges) carries its
  name on the shared hover card, never a native `title`: a second tooltip
  species beside the one card is the regression this section exists to
  prevent. A row is iconic only when EVERY option has an icon; a mixed row
  draws text for all of them, because the travelling pill cannot cross cells
  of two shapes.
- **A click trigger may opt into staying clear (2026-09-11, #173).**
  `ContextMenu` accepts `at.keepTriggerClear` with a rect anchor. The shared
  `menuHeightLimit` caps height to the larger space above/below, rounded down
  for integer `offsetHeight`; existing `menuPlacement` still owns the flip.
  This preserves the stopped card's native second click even when a full
  menu fits on neither side. Point menus and other callers are unchanged.
  Pure vectors include fractional anchors; Chromium at 1440x240 measured a
  100px internally scrolling menu ending 6px above its trigger. Without the
  cap the viewport-only clamp can cover the trigger again.
- A pick-one over a control that is NOT a field (an icon toggle, a header
  pill) is `ui/ContextMenu` with `checked` on the current row — Select's own
  trailing check, so a menu and a dropdown say "you are here" in one glyph;
  `hint` is Select's secondary text. Pass the opener as `at.trigger` so its
  click toggles instead of closing-and-reopening.
- Double-click and a finger's double-tap are ONE gesture too (board #484):
  `ui/double-tap` holds the app's one pair rule (`createDoubleTapDetector`:
  two clean taps within `DOUBLE_TAP_MS` 300 and `DOUBLE_TAP_SLOP_PX` 40;
  the terminal and the Feed's held bubble use it) and a `doubletap` action
  for an element that also has a `dblclick`. A tap is a press released
  within longpress's `SLOP_PX` 10 and before its `HOLD_MS` 500, so one timing
  vocabulary covers hold and double-tap. The action is FINGER-only: a mouse
  and a pen keep `dblclick`, since a pen also drags cards (`ui/press-drag`
  starts at 6px). The second tap's compatibility click is swallowed once, and
  the next press or key clears that guard. A pair is one person's two taps
  on one thing in one context (review): a press elsewhere, a second finger
  anywhere and a scroll of the page or an ancestor break it (window capture
  listeners, removed on teardown), and the action's `scope` (the Roster
  passes its room) retires a pending tap when it changes, even if the element
  survives.
- Right-click and long-press are ONE gesture (`ui/ContextMenu` +
  `ui/longpress`), offering the verbs the surface already has elsewhere.
  **They anchor differently** (board #196, owner 2026-09-13: "手机上展开选项卡不是
  以点击焦点展开选项卡，是以元素的左对齐展开，手机长按之类的也类似，和鼠标操作不一样"): a
  right-click opens with its corner at the POINTER (the OS convention), a hold
  opens at the ELEMENT held — left-aligned to it, the element kept clear
  (`keepTriggerClear`) — the same reading a control that opens its own menu
  gets (the All button, a stopped card, the title caret). `ui/longpress`
  decides this once for every long-press menu: it hands
  `{ anchor: anchorOf(node), align: 'left', trigger: node, keepTriggerClear }`
  plus the finger's `x, y`; only a SURFACE with no element to align to (the
  Files directory background) strips it back to the point. A menu opened by a
  TAP on an already-selected object is element-anchored on both inputs.
  **Desktop browser chrome never surfaces**: App installs one capture-phase
  `contextmenu` guard; a surface with app verbs opens its shared ContextMenu,
  and a surface without one simply does nothing instead of showing the browser
  menu. The guard yields to touch/pen (including legacy synthetic mouse events
  with `firesTouchEvents`) so native selection is untouched.
  **Selectable prose is the exception**: a touch/pen hold belongs to native
  text selection (never `preventDefault` its `contextmenu`); only mouse/
  keyboard contextmenu opens the app menu, and selection beats the tail click.
- Menu ORDER = rising consequence: read/constructive verbs first, configure
  next, amber interrupt-class verbs after, red destructive verbs LAST.
  Tones sit on the verb at rest, not only on hover.

## 6 · Touch

- Primary actions ≥ 44px hit area — small visual boxes grow an invisible
  `::before/::after` overlay. Menu rows ≥ 40–44px on compact. Keyboard
  equivalents (Enter/Space) on anything with role=button. A scrolling
  record's back-to-tail action is always global `.to-tail` (board #49), with
  component CSS limited to placement — never a page-specific redraw.
- **The 44px floor is for CONTROLS, not for inline text links** (board #488,
  owner 2026-11-01: "为什么工具调用现在多了很多空行 … 链接点击和那个规则不一样，
  对话内容里的链接点击也没加高"). Buttons, tabs, menu rows and disclosure
  commands take `--control-height`. A link inside running text (`.md a`,
  `.md-render a`, a path in a tool row's argument) is a word, and its target is
  its text, on touch too: growing it grows the line it sits in. #475 gave the
  tool row's path link the control target; because the link sits in the row,
  every row on touch became 44px tall and the run read as blank lines. It was
  removed whole. A tool row has one pitch on every pointer.
- Keyboard reach: the ONE focus ring is app.css `button/input/textarea:
  focus-visible` (accent outline, 2px offset); a text field's mark is its
  edge turning `--accent-line` instead (#97, § Radius scale above). Navigation never opts out of
  the Tab order with `tabindex="-1"`; only a container that is focused
  programmatically (a `role=menu`/`listbox` layer) may carry it.

## 7 · Copy is a label, not a tutorial

The interface explains itself through hierarchy, state, placement and familiar
controls. Visible copy names the object, value, state or consequence; it does
not narrate the design or teach ordinary gestures. `Click: address`,
`Right-click: menu`, “tap again”, implementation details about panes/hooks,
and a subtitle that merely repeats the controls beside it are regressions.

- Hover cards report live facts (state, model, path, shortcut), never a footer
  explaining click/right-click/long-press.
- Settings rows need a label and their value/control. Persistent helper text is
  reserved for an actual warning, validation failure or non-obvious constraint.
- Empty states are verdicts (`No messages`, `No issues`), not onboarding prose.
- Form help may state an input format briefly. Storage/materialization details
  belong in docs, not below the field.
- Destructive confirmations are the exception: say concisely what is lost and
  what survives. Accessibility labels remain even when visible prose is cut.

## 8 · Data honesty (the "verdict" rule)

"Empty" and states are VERDICTS, not defaults: render nothing until the first
answer arrives (`roomReady`, `listReady`), keep last-known data on a failed
poll ("could not ask" ≠ "there is nothing"), and cache-restore on switches so
nothing flashes.

## 9 · New-feature checklist

sizes from `--fs-*` · fonts by role · colours by token · radius from the scale
· controls from §3 · hover from §4 · popovers from §5 · 760 compact + onGoBack
· 44px touch · transitions from `--t-*` · reduced-motion for loops · no new
species without retiring the old one — and update THIS file when a rule earns
an exception.

## Rules and their reasons

Each entry is a decision with the reason it was made; treat them as normative. They lived in the root `CLAUDE.md` until 2026-09-02 (board #73), when that file became an index and the rules moved next to the design they belong to.

### Configuration controls share behavior, not just paint (2026-09-10, #155)

The 32px pointer / full-height painted boxes below are historical measurement;
#161 supersedes their appearance, not their functional tests.

Owner-approved #154 replaces the inconsistent configuration dialects with
the §3 contracts. Node mount tests execute keyboard, IME, controlled values,
pending guards and modal ownership; source tests enforce tokens and contrast.
Chromium 152.0.7977.64 measures 32px pointer / 44px touch controls in six
desktop/390px/wide-touch light/dark/reduced-motion variants. The fixture mounts
real Settings and Agent views plus a shared-control specimen; it does not
prove their still-unmigrated form workflow or every global-token consumer.
Those forms follow in #156, and the owner's actual browser/APK acceptance
remains a separate gate. Restoring old pending, IME, native-value and modal
handling fails the corresponding tests; restoring the range attribute order
reproduces Chromium's fractional-value rounding.

### Compact paint does not shrink the input target (2026-09-10, #160/#161)

Owner, 14:19, verbatim:
> 我看到都改变了 但是这个设计语言不好看 有点古老 不够现代 我希望是更现代化一些的 不要那么大的按钮方块 更圆润精致一些 和苹果设计一样

Owner, 14:58, selecting the real-page compact comparison, verbatim:
> 是的，紧凑方案好，而且紧凑方案可以下拉框高度更低一些，不要那么笨大。还有圆角设计也统一，不要很多还是方框，还有一些在文件上的功能按键，尽量紧凑，不要浪费空间

The cause was equating target size with painted size and outlining every
control/group. Change that at the shared control layer, not through page-local
skins or by shrinking touch reach. Keep native fields, modal/draft ownership,
disabled pristine Save, controlled tools and the existing selection indicator.
The compact prototype is the visual reference; it is not shipped as an override
stylesheet. Its page composition, font/canvas refinements and Files action gaps
belong to the following surface issues, not this foundational control revision.

Chromium 152.0.7977.64 also exposed the old global `:is(...)` corner list
borrowing `(0,3,0)` specificity from one Sessions selector: later round
variants lost. `:where(...)` makes the same list a default; round variants
remain in the same global owner, including the existing Sessions icon variant.
The 1440x900/390x844 light/dark matrix plus wide-touch and reduced-motion spots
measures 28/44px native targets, 24/32px command paint and 24/28px Select paint.
Clicks on the transparent target margin still focus/open the native trigger;
menu width, 6px gap, Escape/focus return and the single selection marker stay
correct. Removing the field inset restores the excessive painted height;
restoring `:is` restores square-looking corners. Both fail the browser checks.

Token tests check actual neutral-surface text and focus-ring pairs; the retained
`--control-border` test only covers outlined controls such as checkbox/switch,
not the deliberately borderless compact field. These measurements are not a
full accessibility certification. Native WebView/IME rendering, other legacy
consumers and owner-build acceptance remain separate from this fixture.

### Compact Settings fixes the row budget, not the touch target (2026-09-10, #162)

The owner's 14:19 rejection and 14:58 compact selection are quoted verbatim
in the preceding #160/#161 rule. The 160px label + 24px gap + 240px minimum
control budget forced every ordinary 390px Settings row to stack. Smaller
button paint alone could not fix that structural waste.

Replace the row budget in its existing `app.css` owner; Preferences only opts
into `config-compact` when its accepted category is not an embedded Agent
page. A pending/rejected Agent exit cannot change the editor's metrics;
the existing mount scenario checks this before and after the guard applies.
No handler, persistence, font preference or history mechanism changes.
The prototype's temporary font-role collapse and canvas overrides are an
intentional comparison difference, confirmed by lead review at 15:20; three
font roles and the existing palette remain visible in the candidate screenshots.

Chromium 152.0.7977.64 measures ordinary 390px Appearance rows at 55px
(last row 54px without its divider), down from 85.5px. The last row ends at
508px instead of 757px, matching the chosen compact reference. Restoring
the old row budget makes the narrow-screen geometry check fail. Check all
Settings categories, menu/focus alignment, recorder and error states, not
only the initial Appearance view; actual device acceptance remains open.
Independent review caught a second boundary: 360px English/custom-font
content could exceed the fixed 208px value track. Shrinking that grid track
did not fix equal-segment text overflow. Content-aware wrapping plus the
Segmented grid's honest intrinsic width preserves the ordinary 390px reference
and lets wide labels/commands fall back without clipping. Its existing
indicator, state callbacks and native touch targets are unchanged.

### Compact entity forms and unframed identity (2026-09-11, #163)

This adopts the owner's 2026-09-10 14:19/14:58 compact choice quoted above
for Agent, Team, Skill, MCP and global-instruction editors. The shared
controls were already compact, but the page still used the old stacked
labels and 280px-column budget. `app.css` owns the replacement short rows
and writing-surface metrics; the page opts in, without a private skin.
The existing three font roles, canvas palette and shared 6/12/20px rhythm
remain, as in #162; the prototype's temporary font/canvas overrides are not
production decisions. Checkbox legends now inherit the shared label gap
and weight, with unchanged defaults outside configuration forms.
In the 360px fixture, using native input `max-content` put even a short model
value on a second line (78.5px row). The editable-field basis therefore
shrinks to available space; this does not require text-width estimation or
another geometry observer.

Owner, 2026-09-11 03:00 (avatar excerpt, verbatim):
> 还有 agent team 配置里，agent 图标是一个小圆外边多了一个圆角矩形，这个边缘没必要，agent 图标用圆形没问题的。

Remove only the member avatar's extra shadow and 8px box. Its 32px desktop /
34px compact dimensions, backend asset/brand colour and fallback stay;
the avatar is circular and no longer opts into the global squircle list.
The member itself remains one framed repeated object, with its existing
summary, disclosure, actions and focus treatment.

This revision changes no editor handler, payload, draft, Save/Back guard,
request generation, geometry observer or selection mechanism. Native
28/44px targets and the shared Select anchor remain. Chromium 152.0.7977.64
measures ordinary short rows at 44px on desktop (formerly 53.5px) and 49px
at 390px coarse input (formerly 69.5px), with 360/238px value widths.
The 360px model row also stays 49px after correcting its native width basis.
Before/after fixtures cover both themes, 360px, a 500px embedded form,
wide touch, alternate mono text, reduced motion, real backend assets,
popover/focus placement and dirty/error/pending states. Removing the entity
opt-in restores stacked rows; restoring the avatar's box/shadow fails the
shape check. Owner acceptance on the merged browser/APK, including native
IME behavior, is separate from this controlled-RPC browser evidence.

### Configuration adoption is measured per state (2026-09-10, #156)

Chromium 152.0.7977.64 found that Settings font Selects still used 12.5px while
Agent values used 13.5px, and the initial touch Agent list still had 32-33px
rows. Sharing a component or testing only its height did not establish the
contract. Remove the legacy dense option, apply the navigation atom to initial
lists as well as editors, and inspect reading, pending, error and read-only
states. Real-component mount tests caught a second discard prompt between
Preferences and AgentsPage; the host's approved section is now accepted without
another guard. Late global and skill-preview reads, duplicate saves and held
exits have executable regressions and negative controls. The runtime matrix
covers both themes, pointer/touch layouts, reduced-motion spots and Chinese;
it does not substitute for native-platform or owner-build acceptance.

### The design language is a CONTRACT

(`docs/design-docs/features/design-language.md`, owner 2026-08-25: "设定好一套规范 让以后的新功能也能完美和谐统一"): six type steps + three font roles + the radius scale + the two hover families (bordered controls: accent border; rows/menu items: surface2 wash — icon-only buttons are BORDERLESS and hover in the wash family, like the rail; owner 2026-08-28) + ONE popover mechanism + rising-consequence menu order + `--t-fast/--t-move` motion + 760px compact with sheet-or-drilldown + 44px touch overlays. New surfaces REUSE the dialects in §3 or retire an old one — a new species is a regression. The doc lists what the source tests already enforce.

### Copy names facts; it never narrates the interaction

(board #87): labels, values, state, and consequence are UI copy. Ordinary
gestures and implementation mechanisms are not. Hover cards may add current
facts but never `Click: … / Right-click: …`; Settings does not put a subtitle
under a self-explanatory control; empty states stay verdicts. Brief format help
and destructive consequences remain, as do all accessibility labels.

### One dropdown, and it is ours

(`src/lib/ui/Select.svelte`): a native `<select>` pops the OS menu — its own font, palette, animation, and on desktop WKWebView a separate window — so every picker in the app is the shared component (owner, 2026-08-19: "尽量保证我们 ui 统一一致"), and a native `<datalist>` is the same violation with suggestions (the agent editor's model field wore one until the owner caught it, 2026-08-24: "模型选择下拉框明显不对") — Select's `editable` combobox mode replaces it: a real input in the trigger's exact clothes, the menu as the filtered suggestion list, free text preserved (`registry_save` stays the authority on bad ids). It reuses the popover mechanics of the Hub's agent menu: a `position: fixed` layer placed by `menuPlacement` (`src/lib/ui/placement.ts` — UI-level, so a `ui/` component never imports from `hub/`; `anchorOf` divides the client rect by `--ui-zoom`), because these fields sit inside scrolling panels that would clip an absolutely-positioned menu.

**Every fixed popover assumes the VIEWPORT is its containing block, so `.page` must never become one**: a permanent `will-change: transform` on `.page` made it exactly that, and on desktop — where the rail pads `.page` 46px right — every menu rendered 46px right of where the math put it (owner, 2026-08-25: "下拉框整体往右偏了"; the phone's `.page` starts at x=0, which is why nothing ever showed there). The hint now applies only WHILE the 120ms tab slide runs (no popover can be open mid-slide), and any fixed sheet that clears the status bar pads with `var(--sat)`, never raw `env()` — the APK's real inset arrives via MainActivity's inline override and `env()` reads 0 there. The menu is placed with the FIELD's width (`fieldW`), never a measured-back `clientWidth`, which excludes the border and — on classic-scrollbar desktops — the scrollbar. The trigger wears the app's INPUT dialect so it does not look like a different species next to a text field; rows take `--ui-font-control`, hover and the keyboard cursor are the SAME highlight (two would read as two selections), and dismissal is outside-pointerdown / Escape / any ancestor scroll / resize. Team's roster picker was the first hand-rolled one and is now the same component, not a second implementation. The 2026-09-03 review found four more hand-rolled `position:absolute` panels (each with a backdrop button, hard-coded offsets, no Escape/scroll/resize dismissal, clipping at the viewport edge) and each went through the same door: the split layout menu (App) → `ContextMenu` with `checked`; the pane picker (`sessions/PanePicker`, also mounted by Terminal) → a fixed layer placed by `menuPlacement` from its opener, whose scroll dismissal is scoped to scrollers that CONTAIN the opener (it hangs over live terminals whose viewports scroll on every output line); the Team switcher → `ContextMenu` left-aligned from its pill with `checked` + `hint`; the phone's roster-template picker (TeamTemplates) → `Select`, with "new template" as a button beside the field rather than a row inside a pick-one list. The Settings address-history list was NOT converted: it is an inline disclosure in the form's flow (no floating layer, nothing to clip, nothing for a scroll to leave behind), with a per-row delete a combobox has no place for. `--fs-input-touch` bumps are gated `@supports (-webkit-touch-callout: none)` — the focus auto-zoom they exist for is iOS-only, and on Android the blanket bump made fields disagree with the dense Selects beside them (owner, 2026-08-24: "字号还是偏大不一致").

**A click inside the menu is cancelled (board #75, 2026-11-07).** The menu renders where the Select is, so inside a configuration field's `<label>`. A pick closes the menu, and Svelte removes it before the click's default action runs. Chromium 141 (Playwright 1.56's `chromium-1194`) then no longer saw the option as interactive content of the label and forwarded the click to the label's control, the trigger, which reopened the menu: the value changed, the list stayed over the next field (Model's clicks landed on it), a trigger click toggled the wrong way, and Escape then reached the editor's discard prompt because the menu's state was one step behind. Measured in Docker on the agent editor: main shows all three on `chromium-1194`, none on `chromium-1252`; with the menu's `click` default prevented, both versions close once, Model takes the next click, and Escape closes only the menu. A pick needs no default action, so the menu cancels every click (`Select.mount.test.ts` pins it with a Select inside a label).

### At-rest is ACHROMATIC, and "in motion" is never colour alone

running vs idle is the one pair a reader must resolve at a glance, and a 5–7px dot cannot carry it on hue — the owner reported the two as indistinguishable twice (2026-08-26 "空闲是偏紫色 正在运行是蓝色 这些颜色太接近了", again 2026-08-29). Half the cause was the token: `--status-sleep` went indigo → blue-GREY, which is still the accent's own hue family at lower chroma (in light theme #94a0b0 sat 3° from #0088cc), so it is now equal-channel grey in both themes (measured ΔE(Lab) vs `--accent`: dark 42.9 → 49.6, light 36.1 → 41.5, while the gap to the composited `--text3` stays ~6 so a resting dot still reads as a STATE, not as disabled chrome). The other half was that the MOTION worked against the colour: `s-pulse` faded a running dot's OPACITY to 0.35, compositing it toward the card — on the dark card the trough measured L*=33.9 against idle's L*=55.7, i.e.

**22 points darker, so half of every 1.4 s cycle the running dot read as the less alive of the two** (light washed out the other way, L*=82). So an opacity keyframe on a state dot is BANNED, and the cue is now `.live-dot` in app.css: full-strength fill + a `color-mix` halo over the dot's own `--live-hue` + the `dot-breathe` SCALE loop (the presence tempo CollabGraph already speaks). The halo is the load-bearing half — ~3× the visual mass of a resting dot, which survives greyscale, 5px, and `prefers-reduced-motion` (that stills only the loop, and the old cue vanished entirely there). ONE mechanism, worn by class: the Hub sidebar chip, the roster card, the recipient picker and the tool lane's `.s-live` all add it, `stateIsLive()` (pure + tested) is the single definition of WHICH states get it (running + the legacy `working` — exactly the accent-coloured ones, pinned against `stateDotColor`), and Team's wider vocabulary reuses the same class with `--live-hue` overridden to its amber/orange states rather than re-implementing it. `--live-ring`/`--live-glow` shrink for the dense 5px sidebar chip so the glow does not sit on the name. `ui/statusdot.source.test.ts` pins the achromatic token, the halo+scale+reduced-motion shape, and that no component re-implements the cue or names the retired fade.

### Unread is accent ink; red is failure only (2026-10-09, board #322)

Owner, 2026-10-09: "现在的状态显示经常有红色的小点。比如网络断掉时，它就会显示这个红色的小点…如果这个红色小点没必要，我们甚至可以都不要了。或者你把它用来做通知提示". The red the owner saw was the roster's unread dot, painted `--status-danger`: after a reconnect the poll brings in the messages missed offline, they are newer than the read mark, and every agent that spoke lit red — which reads as "failed". Real failures are rare (15 `failed` turn ends in the whole live log by 2026-10-09) and come from the CLI's own failure edge (agent-status.md), never from the phone's connection, which shows the reconnect banner and keeps the last roster. One colour was carrying two meanings, so the grammar is now:

| meaning | paint | where |
|---|---|---|
| news you have not read | `--accent-ink`, STATIC (`.unread-dot`, `.side-unread`, `.to-tail.news::after`) | roster card, project row (dot + count), back-to-tail |
| in motion | `--accent` + `.live-dot` halo and breathe | state dots of running agents |
| needs a person / failed / at rest | `--status-warn` / `--status-danger` / `--status-sleep` | agent state dots and words only |
| destructive / error | `--danger*` | verbs, error text |

Unread never wears `--status-*` (it is not a state; `--status-ok` already means "ended well") and never the halo or breathe (those say a turn is open). Two labelled red uses stay outside the dot language: the Board sidebar's categorical `todo` count chip (with its word) and the context bar's >85% band. `Sidebar.source.test.ts` and `totail.source.test.ts` pin the tokens and the absence of `--status-`/`--danger`/animation on the unread atoms.

### A name never ellipsises to make room for its tag — the tag yields first (2026-10-13, board #359)

Owner, on #356's header: "那个 tag 放到名称底下，是按照模式来的吗？还是说，当发现
project 名称会被压缩成'...'时，你自动就把它放到底下？我发现在桌面上也需要这样的一个
功能。" Wherever a name carries a `ServerTag` (the Hub head; the Board, Terminal
and Files heads as they gain one), the two sit in ONE flex row
(`.title-stack`, nowrap since #369): the NAME LINE — the name and whatever is glued to it (the
Hub's chevron) — is one non-wrapping unit that hugs its text (`flex: 0 0
auto; max-width: 100%`), the tag is the item that moves, so the tag drops under
the name exactly when the two do not fit side by side — on any screen, at any
width, by fit and not by mode — and the name ellipsises only once the line
alone is wider than the whole group. A control that belongs to the name
(the chevron) is INSIDE the name line, never a sibling of the stack: a
sibling centres against the two-line block and floats mid-height beside a
hole (owner 2026-10-13 22:57). The wrapped form reuses the 2px stack rhythm.
(Pure CSS until #369: the fit decision is now one class set by one action, below.) The phone
stacks unconditionally (the stack is its complete form, #356), and there the
2px is measured from the NAME's text box to the tag (#363, owner 2026-10-14:
"标签和项目名中间的上下间隔有点大了，应该紧挨着"): a control in the name line
keeps its full hit box but lays out at its line height
(`margin-block: (--control-line-height − --control-height) / 2`, on top of
the tag), because the Hub's 30px chevron in a 19px name line had put the tag
7.5px under the name. Measured at 390 touch: Hub head 7.5px → 2px, the
Board head (no chevron) and the sidebar rows (`.p-main`) already 2px. The same
rule holds on the desktop's fit-wrap (#369, owner 2026-10-14 17:10, two
screenshots): it was scoped to the phone's `.stacked` and the wrapped desktop
form kept the 30px box — 6.5px under the name at 820, 2px after, one rule for
both forms; the wrapped head was 49.4px, now 42px like the inline one. The same
screenshot showed the path starting a tag's width right of the chevron, and
that one could NOT be fixed in CSS. A wrapping flex row keeps the width it had
on one line (a container's used width is fixed before its lines are broken), so
the stack stood a tag's width wider than its name line. Measured in Chrome 152
over 65 head widths × short/long name × short/long tag (260 cases): the
flex-wrap stack left a hole over 8px in 16 of them (worst 98.7px, long tag);
`inline-grid` with one max-content column, `repeat(auto-fit, minmax(min-content,
max-content))` and `width: min-content` put the tag under the name at EVERY
width; `inline-grid` with two columns never wraps and the tag overlaps the path
(up to 237px). Tuning the title group's shrink weight toward 0 only moved where
it wrapped (50px → 5px of hole over 40px of head width). So the stack is a
plain nowrap row, and `ui/title-fit.ts` — one action, worn by the Hub and the
Board head — decides which of its two forms it wears by toggling ONE class,
`fit-wrapped`; CSS draws the column form (the phone's `.stacked` is the same
form). It takes the class off, asks whether the row overflows itself (more than
1px: the title group still gives up a few hundredths while the path has room),
and puts it back — once per trigger, never polled. It judges from the same
posture every time (the class off, then one read), so a repeat on an unchanged
layout reads the same; that this settles rather than oscillates was observed in
the real browser, not proved: after a width change the class is written 2–4
times within a frame and then stays still (35 s of stillness: zero writes,
across the Hub's 20 s list refresh), and widening and narrowing through the
threshold in both directions lands on the same form at each width. Triggers: the
size of the stack's parent and of the head (one rAF-coalesced ResizeObserver);
a change in the CHILD SET of either (a control in the head appearing or
leaving changes the room without resizing the head or the group — the Board's
"new issue" button toggles with `!sel && !creating`; reviewer P1 on #369: at a
fixed 800px viewport the Board wrapped with the button present, returned to
inline when it left and wrapped again when it came back, no overlap at any
stage); and a changed name/tag/rename key. `update` with an unchanged key is
not a trigger; Svelte calls it whenever the options object is rebuilt, and the
Hub's list refresh rebuilds it every 20 s. It stores no width and writes no
style; on the phone it is a no-op (`.stacked`). Measured 260/260 within 8px — the path starts 2.7–4px
from the name line (wrapped) or from the tag (inline) — with the validator's
24-character fixture: 925px inline (path 56.8px), 910px wrapped with the path
at 91.7px (it was 55.4px behind a 40px hole). WebKit is unmeasured on this
host (no engine here); ResizeObserver and `scrollWidth` are the portable parts,
and the owner's Mac is the first WebKit check. A tag
that holds its place while the name truncates, a second mechanism that
measures the stack, or a stored width, is a
regression. Verified in a real browser at 1280 (85-char name whole, tag below;
short name inline) and 700 (tag wraps first, the name ellipsises after).

**The Terminal head wears the same stack (2026-10-16, board #390).** Owner, in several-server
mode: "位置不对：现在显示在右边，应该和 chat 页面一样显示在它的下方。样式不对：现在显示得非常大。"
The Terminal head had been given a bare `ServerTag` next to its `<h1>` — the "as they gain one"
above, done without the stack. In the expanded window strip (`.win-bar.tab-strip`, which stretches
its children) that tag, a child component's span that this page's scoped `align-self: center`
does not reach, stretched to the strip's height: **34px against its own 14px, measured in Chrome at
390×844** (the 9px text sat at the top of a grey capsule, to the right of the name). It now goes
where Chat and Board put it: the head's one `.title-stack` — a name line (`h1.win-title`) and the
tag — as one `{#snippet nameStack()}` rendered at the three places the page names itself (the
phone's lead-in after the hamburger, the desktop title, the collapsed desktop head). Stacked
unconditionally on a phone or a narrow viewport (`stackedHead`: the session-drawer door is present
or ≤760px, Hub's `compact` rule), fit-decided by `ui/title-fit.ts` otherwise. Measured after, same
rig: the tag is as wide as its text (35.5px for "alpha"; the validator's name gave 34) and 14.4px high
at 9px, with the pill radius and `--surface2` wash — Chat's tag, 2px under the name. The head does
NOT grow on a phone: under touch emulation (`any-pointer: coarse`) it is 44px with a tag and 44px
without one (Single), because the two-line stack (35.4px + the strip's 8px) fits the 44px touch head.
(The first draft of this note said "35×14" and "+1px, 43 against 42": both from a desktop Chrome
with the phone layout forced and a fine pointer, where the head is 42px and the stack makes it 43.4 —
a window no phone is; corrected on the validator's measurement, board #390 P3.) Single has no tag
and the stack is the name alone. The page keeps no paint of its own for
the stack or the tag. Pinned: `Terminal.source.test.ts` (one snippet, three renders, the shape
compared with the Hub's and the Board's, no flat h1 + tag pair, no private copy in the page's
style) and `Terminal.strip.mount.test.ts` (phone: stacked, the tag second in the stack and not a
child of the strip; desktop: not forced; Single: name only).

### One server tag, shown by the source set (2026-10-12, board #335 ③c-1)

Where several servers can show in one place — a page head, a union row, the
Hub head, a notification — the row's SOURCE is named by ONE atom,
`ui/ServerTag.svelte`: a micro tag in the existing vocabulary (the pill radius
that tags already keep, `--fs-micro`, `--text2` on `--surface2`). A server is
identity, not a state, so it never wears a status colour or an agent ink; and
it is not a button, so it is on the capsule allowlist of
`tokens.source.test.ts`, not an exception to it. WHEN it shows is one rule,
`app/server-tag.ts` (`serverTag(scope, id)`): more than one server INCLUDED —
the source set, not how many answered, so a member that is offline keeps the
others named — and never otherwise, which makes Single tag-free by
construction. ONE ruled exception, by a different rule (orchestrator
2026-10-13 02:28): the system status strip names the Aggregate focus ALWAYS,
one member included or many, because a reading without its machine is not a
reading; it uses the same atom (system-status.md). The atom decides nothing itself (`ServerTag.source.test.ts`
pins it to its tokens and to the absence of any mode logic); App computes the
scope once and hands each tree its name through its scope (`ServerScope`
`tag`, a live read). A page that computed its own "should I name the server"
would drift from the others, which is the one thing a tag must not do.

### One bar for a notice of the app or a server, two kinds (2026-12-08, board #211)

The app has ONE bar for a notice that is not about one page: `ui/NoticeBar`, the PWA install
banner's bar extracted unchanged (#387's width, wrap, surface, shadow and `--t-move` rise). It takes
ONE property, its kind, and its role and place follow from it, so no other combination can be drawn:

- an **offer** may be ignored and leaves by itself (the install offer): `role="dialog"`, at the
  bottom. It may sit over the input, because it goes;
- a **standing** notice stays until the person acts (a same-boot loss of the tmux server, #211;
  #218's enrolment and clone notices): `role="alert"`, at the top, just under the page head
  (`--sat + --page-head-h`), entering from the top edge with the same token mirrored. It covers no
  page-head control and nothing at the bottom (composer, tab bar, the terminal's key bar), because
  a notice that stays must not sit on what the person types into (measured at 390 on 4ece4313: the
  bottom place lay on the composer and the tab bar).

A standing notice always carries a dismiss that costs nothing, and it may lie over a page that
has no head (the Terminal at 390: over a TUI's first rows, measured on 84b167bc), because a tap
ends it and reserving its height would resize the pane and redraw every TUI under it. Never two
bars at once: the app shell (`app/ShellNotice`) shows a standing notice and holds the offer back. The gateway's device notices (board #250: enrolled, revoked, reuse, key_changed) are STANDING too, drawn with the loss notice's atoms; the order is the loss, then the most serious device notice (the gateway's key changed, then a key used out of turn, then the rest; newest within a kind; its time says its day when it is not today; '+N more' for the others), then the install offer. Only an answer changes it: a failed read keeps the notice that stood. Dismiss is offered only where the server's `devices_list` says the session is an admin and the notice is not about it; elsewhere the bar says where it is dismissed (`tmm gateway devices dismiss` on the gateway's host). Pinned by `ShellNotice.mount.test.ts` and `InstallPrompt.source.test.ts` (the bar's
rules, read from `NoticeBar`).

### One back-to-tail control across scrolling records

(board #49): Chat and Terminal both wear global `.to-tail` from app.css — 38px token-surface circle, quiet ink/accent hover, scale press, 44px `::before`, and the unread-ink (`--accent-ink`, board #322) `.news::after`; component-scoped `.to-bottom`/`.scroll-btn` rules may POSITION only (right/bottom/z), never redraw the box. The old Terminal glass square/span dot is retired.

## User-facing vocabulary (the contract; moved from tmm-cli.md, board #102)

One noun per concept, everywhere the USER reads: the tab is **Chat** (中文 "对话") — it was "Hub", a name that described the architecture, not the page; a **Project** (项目) is the container entity in the left column, and each project has one chat; the things that speak are **agents**. "Room" is the store's term (`proj:<session>`) and NEVER appears in UI copy — the no-recipient send is "leave a note in the chat". Internal identifiers (`hub_*` RPCs, component names, i18n keys) intentionally keep their names: they are API contracts, and renaming them buys migration risk, not clarity.
