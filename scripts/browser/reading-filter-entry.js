// The second page test:browser opens (board #195): the REAL Feed with the REAL stylesheet, a room of 240
// messages from alice, bob and the person, and the reading filter switched the way Hub's one writer
// switches it (setFilter: the list swap inside Feed.withReadingAnchor). alice speaks every 5th message
// except in m100-m124, a stretch she is silent in; the person asks every 7th (an ask can pin); m170 is long.
import { mount } from 'svelte';
import Feed from '../../src/lib/hub/Feed.svelte';
import { filterBlocks } from '../../src/lib/hub/hub.ts';
import { heldTop } from '../../src/lib/hub/held-top.ts';
import { reactiveProps } from '../../src/lib/test/mount-reactive.svelte.ts';
import '../../src/app.css';

document.documentElement.setAttribute('data-theme', 'dark');
const t0 = Date.parse('2026-12-06T08:00:00Z');
const from = (i) => (i % 7 === 3 ? 'human' : i % 5 === 0 && (i < 100 || i > 124) ? 'alice' : 'bob');
const message = (i) => {
  const who = from(i);
  // m170 is alice's long reply (it folds; a case expands it to fill the screen: the reviewer's case, #195).
  const body = `${who} message ${i}. ${'A reply that wraps across a few lines of the feed. '.repeat(i === 170 ? 120 : 1 + ((i * 13) % 6))}`;
  return { type: 'msg', ts: t0 + i * 60_000, delivered: true, msg: { id: `m${i}`, from: who, to: who === 'human' ? ['bob'] : ['human'], body, ts: t0 + i * 60_000 } };
};
let all = Array.from({ length: 240 }, (_, i) => message(i));
let name = '';
const shown = () => (name ? filterBlocks(all, name, name) : all);
const box = document.createElement('div');
box.style.cssText = 'position:fixed;inset:0;display:flex;flex-direction:column;';
document.body.append(box);
const agents = [{ name: 'alice', window: 0, managed: true, agent: 'kiro', state: 'idle' }, { name: 'bob', window: 1, managed: true, agent: 'codex', state: 'idle' }];
const live = reactiveProps({ blocks: all, agents, managedNames: ['alice', 'bob'], selected: 'fixture', visible: true, roomReady: true, compact: innerWidth < 760 });
const feed = mount(Feed, { target: box, props: live.props });
/** The reading filter, switched as Hub's setFilter does for a reader (source 'user'). */
window.__filter = (next) => feed.withReadingAnchor(() => { name = next; live.set({ blocks: shown() }); }, null, true);
/** A new message at the tail, spoken by alice so her filter keeps it too; then the follow Hub asks for on
 * new content (scrollFeed → Feed.scrollToTail, which moves only a reader who is following). */
window.__append = () => { const m = message(all.length); all = [...all, { ...m, msg: { ...m.msg, from: 'alice' } }]; live.set({ blocks: shown() }); feed.scrollToTail(); };
/** #301 ruling 301-12 (5): the sticky row's top as the feed reads it (held-top.ts, in raw offsets as syncAsk passes them),
 * against the top it has with its hold's class absent; one entry per sticky row. */
window.__heldTopCheck = () => [...document.querySelectorAll('.feed .ask-top, .feed .ask-bottom')].map((el) => {
  const f = document.querySelector('.feed');
  const read = heldTop(el, f, el.offsetParent === f ? 0 : f.offsetTop + f.clientTop);
  const cls = el.classList.contains('ask-top') ? 'ask-top' : 'ask-bottom';
  el.classList.remove(cls); const plain = el.offsetTop; el.classList.add(cls);
  return { id: el.dataset.msg, held: el.classList.contains('held'), diff: read - plain };
});
