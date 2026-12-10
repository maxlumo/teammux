// The fifth page test:browser opens (board #250): the REAL ShellNotice with the REAL stylesheet, against a
// mocked runtime. ?state= alone (one device notice, a token session: the host line, no button), loss (a
// standing loss AND a device notice: the loss is the one bar), more (three device notices: '+2 more').
import { mount } from 'svelte';
import ShellNotice from '../../src/lib/app/ShellNotice.svelte';
import '../../src/app.css';

const state = new URLSearchParams(location.search).get('state') ?? 'alone';
document.documentElement.setAttribute('data-theme', 'dark');
const at = Math.floor(Date.parse('2026-12-10T09:30:00Z') / 1000);
const notice = (id, device) => ({ id, at, kind: 'enrolled', device, by: 'host', dismissed_at: null });
const notices = state === 'more' ? [notice(3, 'd3'), notice(2, 'd2'), notice(1, 'd1')] : [notice(1, 'd1')];
const devices = [{ id: 'd1', name: 'laptop' }, { id: 'd2', name: 'phone' }, { id: 'd3', name: 'the build machine in the office' }];
const loss = state === 'loss' ? { at, gen: 1, projects: [{ name: 'alpha', windows: 2, agents: [] }, { name: 'beta', windows: 1, agents: [] }] } : null;
const runtime = () => ({
  api: {
    projectRestore: async () => ({}),
    restoreLoss: async () => ({ loss }),
    devicesList: async () => ({ devices, notices, you: { admin: false, device: null } }),
    devicesDismiss: async () => ({}),
  },
  connection: { getCaps: () => ['devices'], addDevicesChangedListener: () => {}, removeDevicesChangedListener: () => {} },
});
const page = document.createElement('main');
page.style.cssText = 'position:fixed;inset:0;padding:12px;';
page.textContent = 'page';
document.body.append(page);
mount(ShellNotice, { target: document.body, props: { runtime, server: 'A', connected: true, compact: innerWidth < 760 } });
