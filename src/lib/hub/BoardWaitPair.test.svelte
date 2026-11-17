<!-- Board #148: validator-2's host (paths adjusted only). -->
<script>
  // Board #148: the Board TAB and the Hub drawer's embedded board, two instances in one server's
  // state, each behind its own mount gate (the drawer's is #132's fit: a narrowed window, a fold)
  // and its own `visible`. Test-only.
  import Board from './Board.svelte';
  import { transferSlots } from '../files/transfers.ts';
  globalThis.__slots = transferSlots;
  let { tab = false, drawer = true, tabVisible = true, drawerVisible = true, session = 'fixture', createRequest = null, onCloseGuard = null } = $props();
</script>
<section class="tab-host">{#if tab}<Board {session} visible={tabVisible} guardPage="board" />{/if}</section>
<section class="drawer-host">{#if drawer}<Board {session} visible={drawerVisible} embedded={true} {createRequest} {onCloseGuard} guardPage="hub" />{/if}</section>
