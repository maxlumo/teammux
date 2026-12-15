// The reading filter's cases of test:browser (board #195; the owner, 2026-12-06: clearing "only this agent"
// jumped far back). Each case reads mid-history (or at the tail), switches the filter the way Hub does, and
// MEASURES where the message being read is: within 2 px of where it was.
const LAYOUTS = [
  { name: 'desktop-1280', width: 1280, height: 900, touch: false },
  { name: 'phone-390', width: 390, height: 844, touch: true },
];
const STEPS = ['off-on-kept', 'off-on-survivor', 'off-on-none-visible', 'on-off', 'round-trip', 'per-frame', 'long-reply', 'tail'];
export const READING_CASES = LAYOUTS.flatMap((l) => STEPS.map((s) => ({ ...l, step: s, id: `${l.name}/${s}` })));
const TOLERANCE = 2;
/** The fixture's rule for alice's messages (reading-filter-entry.js). */
const ALICE = (i) => i % 5 === 0 && i % 7 !== 3 && (i < 100 || i > 124);

/** In the page: the helpers every case reads with. Offsets are from the feed's top edge, unrounded. */
const HELPERS = `(() => {
  const feed = () => document.querySelector('.feed');
  const row = (id) => feed().querySelector('[data-msg="' + id + '"]');
  const sticky = (e) => getComputedStyle(e).position === 'sticky';
  window.__off = (id) => { const e = row(id); return e ? e.getBoundingClientRect().top - feed().getBoundingClientRect().top : null; };
  window.__place = (id, off) => { const f = feed(); f.scrollTop += window.__off(id) - off; f.dispatchEvent(new Event('scroll')); };
  window.__visible = () => { const f = feed(), r = f.getBoundingClientRect();
    return [...f.querySelectorAll('[data-msg]')].filter((e) => !sticky(e)).filter((e) => { const q = e.getBoundingClientRect(); return q.bottom > r.top + 1 && q.top < r.bottom; })
      .map((e) => e.dataset.msg); };
  // Every message row on screen with its offset and how many of its pixels are on screen.
  window.__shown = () => { const f = feed(), r = f.getBoundingClientRect();
    return [...f.querySelectorAll('[data-msg]')].filter((e) => !sticky(e)).map((e) => { const q = e.getBoundingClientRect();
      return { id: e.dataset.msg, offset: q.top - r.top, px: Math.max(0, Math.min(q.bottom, r.bottom) - Math.max(q.top, r.top)) }; }).filter((x) => x.px > 0); };
  window.__expand = (id) => { const b = row(id)?.querySelector('.m-unfold'); if (b && !b.querySelector('.flip.on')) b.click(); return !!b; };
  window.__pinned = () => [...feed().querySelectorAll('[data-ask]')].filter(sticky).map((e) => e.dataset.msg);
  window.__tailGap = () => { const f = feed(); return f.scrollHeight - f.scrollTop - f.clientHeight; };
  window.__toTail = () => { const f = feed(); f.scrollTop = f.scrollHeight; f.dispatchEvent(new Event('scroll')); };
  window.__sample = (id) => { const seen = []; let on = true; const tick = () => { if (!on) return; seen.push(window.__off(id)); requestAnimationFrame(tick); }; requestAnimationFrame(tick); return () => { on = false; return seen; }; };
  return true; })()`;

/** The spec (ruling 195-3): of the rows on screen that the switch keeps, the one with the most pixels on
 * screen holds its offset; ties go to the upper row. `keeps` says which ids the target view shows. */
const holder = (shown, keeps) => shown.filter((r) => keeps(r.id)).reduce((best, r) => (!best || r.px > best.px ? r : best), null);
const keptBy = (name) => (id) => !name || ALICE(Number(id.slice(1)));
const near = (a, b) => a !== null && b !== null && Math.abs(a - b) <= TOLERANCE;
const fmt = (v) => (v === null ? 'gone' : `${Math.round(v * 10) / 10} px`);

/** One case on `page`; the reasons it failed (empty: it passed) and what it measured. */
async function runStep(page, step) {
  const ev = (e) => page.evaluate(e);
  const settle = () => page.until(`new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(() => r(true), 30))))`, 'the feed to settle');
  const filter = async (name) => { await ev(`window.__filter(${JSON.stringify(name)})`); await settle(); };
  const place = async (id, off) => { await ev(`window.__place(${JSON.stringify(id)}, ${off})`); await settle(); };
  const off = (id) => ev(`window.__off(${JSON.stringify(id)})`);
  await filter(''); await place('m60', 0);
  const why = [], seen = {};
  const holds = async (id, want, what) => { const got = await off(id); seen[what] = { id, want, got }; if (!near(got, want)) why.push(`${what}: ${id} is at ${fmt(got)}, not ${fmt(want)}`); };
  /** Switch to `to` from where the reader is; the row the spec says holds must be where it was. */
  const switchHolds = async (to, what) => {
    const h = holder(await ev('window.__shown()'), keptBy(to));
    if (!h) { why.push(`${what}: precondition: no kept row on screen`); return null; }
    await filter(to); await holds(h.id, h.offset, what); return h;
  };
  if (step === 'off-on-kept') {
    await place('m145', 40); await switchHolds('alice', 'everyone → alice');
  } else if (step === 'off-on-survivor') {
    // m144 (bob) is the top row; alice's rows below it survive.
    await place('m144', 30); await switchHolds('alice', 'everyone → alice');  } else if (step === 'off-on-none-visible') {
    // In m100-m124 alice is silent: nothing on screen survives, so the nearest kept row below (m125) takes the
    // place of the row read at the top.
    await place('m110', 20);
    const visible = await ev('window.__visible()');
    seen.visible = visible;
    if (visible.some((id) => ALICE(Number(id.slice(1))))) why.push(`precondition: an alice row is on screen (${visible.join(', ')})`);
    const top = await off(visible[0]);
    await filter('alice'); await holds('m125', top, `everyone → alice (in ${visible[0]}'s place)`);
  } else if (step === 'on-off') {
    await filter('alice'); await place('m145', 40); await switchHolds('', 'alice → everyone');
  } else if (step === 'round-trip') {
    // No scrolling between the two switches: the row the first one held is back where it was.
    await place('m145', 40); const h = await switchHolds('alice', 'everyone → alice'); await filter('');
    if (h) await holds(h.id, h.offset, 'everyone → alice → everyone');
  } else if (step === 'per-frame') {
    for (const [from, to] of [['', 'alice'], ['alice', '']]) {
      await filter(from); await place('m60', 0); await place('m145', 40);   // a scroll away first: a new reading, not a round trip
      const h = holder(await ev('window.__shown()'), keptBy(to));
      await ev(`window.__stopSampling = window.__sample(${JSON.stringify(h.id)})`);
      await ev(`window.__filter(${JSON.stringify(to)})`); await settle(); await settle();
      const frames = await ev('window.__stopSampling()');
      const worst = frames.reduce((w, v) => Math.max(w, v === null ? Infinity : Math.abs(v - h.offset)), 0);
      seen[`${from || "everyone"} → ${to || "everyone"}`] = { frames: frames.length, worst, at: frames.map((v) => (v === null ? null : Math.round(v))) };
      if (frames.length < 2 || worst > TOLERANCE) why.push(`${from || 'everyone'} → ${to || 'everyone'}: across ${frames.length} frames ${h.id} left its place by ${worst} px`);
    }
  } else if (step === 'long-reply') {
    // The reviewer's case (#195): alice's long reply, expanded, cut off at the top and filling the screen,
    // the next message beginning at the bottom. Both ways, the reply being read holds.
    for (const [from, to] of [['alice', ''], ['', 'alice']]) {
      await filter(from); await place('m170', 0); await ev(`window.__expand('m170')`); await settle();
      await place('m170', -200);
      const shown = await ev('window.__shown()');
      const reply = shown.find((r) => r.id === 'm170');
      seen[`${from || 'everyone'} screen`] = shown.map((r) => `${r.id}:${Math.round(r.px)}`).join(' ');
      if (!reply || reply.px < 300) why.push(`precondition: m170 does not fill the screen (${seen[`${from || 'everyone'} screen`]})`);
      else { await filter(to); await holds('m170', reply.offset, `${from || 'everyone'} → ${to || 'everyone'}: the expanded reply`); }
    }
  } else if (step === 'tail') {
    await ev('window.__toTail()'); await settle(); await ev('window.__append()'); await settle();
    seen.control = { afterNewMessage: await ev('window.__tailGap()') };
    for (const to of ['alice', '']) {
      await ev('window.__toTail()'); await settle();
      await filter(to);
      const gap = await ev('window.__tailGap()');
      await ev('window.__append()'); await settle();
      const after = await ev('window.__tailGap()');
      seen[`→ ${to || 'everyone'}`] = { gap, afterNewMessage: after };
      if (gap > TOLERANCE || after > TOLERANCE) why.push(`at the tail → ${to || 'everyone'}: ${gap} px from the tail, ${after} px after a new message (not following)`);
    }
  }
  seen.pinned = await ev('window.__pinned()');
  // #301 ruling 301-12 (5): the pinned row's top read from the flow equals its top without the hold (1 px: the
  // rounding the on-demand witness prints, hub-age.mjs --held-top).
  seen.heldTop = await ev('window.__heldTopCheck()');
  for (const h of seen.heldTop) if (Math.abs(h.diff) > 1) why.push(`the pinned ${h.id}'s top read from the flow is ${h.diff} px from its top without the hold`);
  return { why, seen };
}

/** Every reading-filter case on the page at `url`; one log line per case. Returns the failed case ids. */
export async function runReadingCases({ browser, url, log }) {
  const failed = [];
  for (const layout of LAYOUTS) {
    let page = null;
    try {
      page = await browser.page(layout);
      await page.goto(url);
      await page.until(`document.querySelectorAll('.feed [data-msg]').length >= 240`, 'the feed');
      await page.evaluate(HELPERS);
      for (const c of READING_CASES.filter((x) => x.name === layout.name)) {
        const { why, seen } = await runStep(page, c.step).catch((e) => ({ why: [`setup failed: ${e.message}`], seen: null }));
        log(`${why.length ? 'FAIL' : 'ok  '} ${c.id} ${JSON.stringify(seen)}${why.length ? ` — ${why.join('; ')}` : ''}`);
        if (why.length) failed.push(c.id);
      }
    } catch (e) {
      for (const c of READING_CASES.filter((x) => x.name === layout.name)) { failed.push(c.id); log(`FAIL ${c.id} — setup failed: ${e.message}`); }
    } finally {
      await page?.close().catch(() => {});
    }
  }
  return failed;
}
