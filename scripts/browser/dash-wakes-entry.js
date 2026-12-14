// The Dashboard's Scheduled section (board #296), on the pure black page's OWN bundle (page/black/?dash=1, so no build
// of its own: pure-black-entry.js mounts this instead of the Hub): the REAL Dashboard with the REAL stylesheet in the
// Board's own container, against a mocked api. Its hub_wake_list is a list the case
// changes (`window.__wakes.set`); `__wakes.poll()` runs the view's own installed 20 s poll at once (the case owns its
// clock), so a case never waits for it; `__wakes.locale(l)` switches the language on the one load.
import { mount } from 'svelte';
import Dashboard from '../../src/lib/hub/Dashboard.svelte';
import { reactiveProps } from '../../src/lib/test/mount-reactive.svelte.ts';
import { setLocale } from '../../src/lib/core/i18n.svelte.ts';

export function mountDash() {
  document.documentElement.removeAttribute('data-style');
  document.documentElement.setAttribute('data-theme', 'dark');
  // THE CASE OWNS THE POLL'S CLOCK (ruling 296-2 (F5)): the Dashboard's one 20 s interval (core/poll.ts) is captured
  // here instead of being scheduled; `__wakes.poll()` runs it, as the interval would at its time. Other intervals run.
  const polls = [];
  const realInterval = window.setInterval.bind(window);
  window.setInterval = (fn, ms, ...rest) => (ms === 20000 ? (polls.push(fn), -polls.length) : realInterval(fn, ms, ...rest));
  const T = Math.floor(Date.now() / 1000);
  const wake = (id, session, sender, body, dueMin, project = null) => ({ id, session, sender, body, due_at: T + dueMin * 60, created_at: T - 3600, project });
  const LONG = '@dev read the deploy log of the night run, compare it with the last good one, and post what differs, file by file, with the line numbers\nthen restart the gateway only if nothing differs\nand say so in the room';
  let list = [
    wake(11, 'alpha', 'lead', '@dev check the build once it ends', -5),
    wake(3, 'alpha', 'lead', LONG, 25),
    wake(7, 'beta', 'ops', '@qa re-run the e2e suite on the new image', 50, 'web'),
    // Board #297: a repeating wake, its interval on its row.
    { ...wake(4, 'alpha', 'dev', '@dev next patrol of the queue', 90), every_secs: 1800, every: '30m', last_due: T - 1800, last_word: 'posted' },
    wake(9, 'alpha', 'lead', '@all standup: post where your work stands', 600),
    wake(5, 'alpha', 'qa', '@qa nightly check', 1400),
    wake(6, 'alpha', 'lead', '@lead weekly review', 6000),
  ];
  const dash = { asks: [], board: { counts: { todo: 2, doing: 1, review: 0, done: 4 }, oldest_doing: null }, agents: [], stopped: 0, finished: [], labels: [] };
  const api = {
    dashboard: async () => dash,
    hubLog: async () => ({ messages: [], has_more: false }),
    hubUnread: async () => ({ marks: {} }),
    hubAskList: async () => ({ asks: [] }),
    hubAskAnswer: async () => { throw new Error('unused'); },
    hubAskDismiss: async () => { throw new Error('unused'); },
    hubWakeList: async () => ({ wakes: [...list] }),
  };
  const box = document.createElement('div');
  box.style.cssText = 'position:fixed;inset:0;overflow-y:auto;container: board / inline-size;';
  document.body.append(box);
  const live = reactiveProps({ api, session: 'alpha', room: 'proj:alpha', visible: true, now: Date.now() });
  mount(Dashboard, { target: box, props: live.props });
  window.__wakes = {
    set: (next) => { list = next(list, wake); return true; },
    poll: () => { if (!polls.length) return false; for (const fn of polls) fn(); return true; },
    locale: (l) => (setLocale(l), true),
  };
}
