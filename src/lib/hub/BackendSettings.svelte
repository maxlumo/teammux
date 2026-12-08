<script>
  // A harness card's Settings block (board #207, design docs/exec-plans/2026-12-07-backend-settings.md §5):
  // the keys a person sets in the app for dsh and kiro (slice 1; not codex, ruling 207-2). Write-only: a row says the NAME and Set or Not
  // set, never a value, not even right after typing. Set and Replace open ui/Dialog with one masked input;
  // Remove asks through ui/ConfirmDialog. Each write names the revision the block was read on and the
  // destination the key is for, so a write typed for settings that changed meanwhile is refused by the
  // server. After a save the card runs its ONE Refresh (`onSaved`), and the block says how many running
  // agents keep the old setting until they restart.
  import { t } from '../core/i18n.svelte.ts';
  import { BACKEND_SETTINGS } from '../core/login-caps.ts';
  import CommandButton from '../ui/CommandButton.svelte';
  import ConfirmDialog from '../ui/ConfirmDialog.svelte';
  import Dialog from '../ui/Dialog.svelte';
  import { untrack } from 'svelte';

  let { runtime, backend, row = null, compact = false, onSaved = () => {} } = $props();

  let caps = $state.raw(undefined);
  let list = $state.raw(null);      // the server's backend_settings_list answer
  let loadError = $state('');
  let rereading = $state(false); // a read of the list is unanswered
  let readFailed = $state(false); // the latest read of the list was an error (the FACT; loadError holds its words)
  let editing = $state.raw(null);   // { name, backend, revision, destination, replace } while the Set / Replace dialog is open
  let removing = $state.raw(null);  // { name, backend, revision, destination } while the Remove confirmation is open
  let draft = $state('');
  let busy = $state(false);
  let error = $state('');
  let saved = $state('');           // the line after a save
  let gen = 0;

  const has = $derived(Array.isArray(caps) && caps.includes(BACKEND_SETTINGS));
  const fill = (key, vars) => Object.entries(vars).reduce((s, [k, v]) => s.replaceAll(`{${k}}`, String(v)), t(key));

  // Whether THIS socket is encrypted (board #207, reviewer P0): a key is typed and sent only then. Read again
  // whenever the login changes (a reconnect, a downgrade); the send itself is sealed as well (ws-api).
  let sealed = $state(false);
  // Only a backend that takes settings asks (codex and the rest never touch the connection's seal).
  const ask = (r) => !!row?.settings && !!r?.connection?.isSealed?.();
  $effect(() => {
    const r = runtime;
    caps = r?.connection?.getCaps?.();
    sealed = ask(r);
    // Any change of the login (a reconnect, a downgrade, another server) ends an open dialog and drops what was
    // typed: it was typed for the session and the settings read before (reviewer on d00ad88f).
    const off = r?.connection?.onCaps?.((c) => {
      if (runtime !== r) return;
      caps = c; sealed = ask(r); dropOpen();
      // Read again for the card on screen NOW; a late answer for another card or login is dropped (limit 207-10).
      if (Array.isArray(c) && c.includes(BACKEND_SETTINGS) && takes) {
        readList(r, backend, ++gen);
      }
    });
    return typeof off === 'function' ? off : undefined;
  });
  /** THE read of the list, every one (ruling 214-5 (1)): the first read for a card, a login change, a newer
   * revision, a refused save. Until it answers, and if
   * it fails, whether this login can save is not known (ruling 214-3 (4)), and a failure is said like a first
   * read's; an answer for another card, login or generation is dropped (limit 207-10). */
  function readList(r, b, mine) {
    rereading = true; readFailed = false; loadError = '';
    const ours = () => mine === gen && runtime === r && backend === b;
    r?.api?.backendSettingsList?.(b).then(
      (v) => { if (ours()) { list = v; rereading = false; readFailed = false; } },
      // A failure is a failure whatever its text: one with none still says so (validator note 34: Error("") re-enabled Set).
      (e) => { if (ours()) { readFailed = true; loadError = String(e?.message ?? e ?? '') || t('backendsSettingListFailed'); rereading = false; } },
    );
  }
  function dropOpen() {
    if (!editing && !removing) return;
    // A save already sent may or may not have landed: say so, and read the list again once logged in.
    const sent = busy;
    editing = null; removing = null; draft = ''; busy = false; gen++;
    error = t(sent ? 'backendsSettingOutcomeUnknown' : 'backendsSettingSessionChanged');
  }
  // The page learns of a newer revision on the SAME login (a re-read list, or the card's Refresh row): an open
  // dialog was typed for the one before, so it closes and drops its draft (reviewer on 130ad7f3).
  $effect(() => {
    const now = [list?.revision, row?.settings?.revision].filter((r) => typeof r === 'number');
    untrack(() => {
      const at = editing ?? removing;
      if (at && !busy && now.some((r) => r > at.revision)) {
        editing = null; removing = null; draft = '';
        error = t('backendsSettingRevisionChanged');
        // And the list is read again, so the rows show the settings that closed it (ruling 207-9 (a)).
        readList(runtime, at.backend, ++gen);
      }
    });
  });
  // Only a backend the server's check says takes settings (its row carries `settings`): codex keeps its own
  // sign-in step and shows no key row (ruling 207-2).
  const takes = $derived(!!row?.settings);
  $effect(() => {
    const b = backend, r = runtime, on = has && takes;
    // Another backend, runtime or seal: an open dialog and any answer still due belong to the one before.
    list = null; loadError = ''; rereading = false; readFailed = false; saved = ''; editing = null; removing = null; draft = ''; busy = false;
    askedFor = -1; // revisions are per backend: another card's re-read marker means nothing here (validator note 22)
    const mine = ++gen;
    if (!on || !r) return;
    untrack(() => readList(r, b, mine));
  });

  /** Why the app's key does not reach this backend's launch, from the server's plan (row.settings). */
  const WITHHELD = { env_base_url: 'backendsWithheldEnv' };
  const plan = $derived(row?.settings ?? null);
  const withheld = $derived(plan?.withheld && Object.hasOwn(WITHHELD, plan.withheld.code) ? fill(WITHHELD[plan.withheld.code], { b: backend, detail: plan.withheld.detail ?? '' }) : '');
  const shellSet = (name) => !!row?.vars?.find?.((v) => v.name === name && v.set === true);
  // Board #214 (ruling 214-1 (3)): THE one answer to "this login can save a key here": the block's Set, Replace
  // and Remove and the card's lead step (through `door`) all read it, so the two cannot disagree.
  const canSave = $derived(has && takes && sealed && !!list && !rereading && !readFailed);
  // And why not, in the same place (ruling 214-2 (1)): 'cannot' only when THIS login cannot save (a known cap list
  // without the door, or a socket that is not encrypted); 'unknown' while the caps or the list are not known (pending,
  // or the list read failed), when the card keeps today's step rather than naming a cause that may be wrong.
  const saveState = $derived(canSave ? 'can' : takes && ((Array.isArray(caps) && !has) || (has && !sealed)) ? 'cannot' : 'unknown');
  // The list read a NEWER revision than the card's readiness row describes (ruling 214-3 (3)): the card is asked to
  // read readiness again, once per list revision, so its lead and this block agree; until then it offers no Set.
  let askedFor = -1;
  $effect(() => {
    const at = list?.revision, row_at = row?.settings?.revision;
    if (typeof at !== 'number' || typeof row_at !== 'number' || at <= row_at || at === askedFor) return;
    askedFor = at;
    untrack(() => onSaved());
  });
  /** The card's door into this block (ruling 214-1 (4)): its Set opens the SAME dialog through openSet, pinned
   * to this login, backend, revision and destination like one opened here. */
  // Per name (validator note 10 on 8f14906e, measured): a Refresh row can describe an older revision than the list,
  // so the card offers Set only while THIS block's list says the name is unset at the revision its dialog pins; a
  // name the list says is set is 'unknown' to the card (the two reads disagree: it keeps today's step, and the block
  // offers Replace). Open re-checks at the click.
  const behind = $derived(typeof list?.revision === 'number' && typeof row?.settings?.revision === 'number' && list.revision > row.settings.revision);
  const unsetHere = (name) => !!list?.names?.some((n) => n.name === name && n.set === false);
  export const door = {
    state: (name) => (saveState === 'can' && (!unsetHere(name) || behind) ? 'unknown' : saveState),
    open: (name) => { if (unsetHere(name) && !behind) openSet(name, false); },
  };

  // A dialog is bound to what it was opened on: this backend, the revision and destination read then. Its
  // save names those, so a write typed before another client's save is refused by the server, not re-aimed.
  const opened = (name) => ({ name, backend, revision: list?.revision, destination: list?.destination });
  function openSet(name, replace) { if (!canSave) return; editing = { ...opened(name), replace }; draft = ''; error = ''; saved = ''; }
  function close() { if (busy) return; editing = null; removing = null; draft = ''; error = ''; }

  async function save(change) {
    if (busy || !list) return;
    if (!sealed) { editing = null; removing = null; draft = ''; error = t('backendsSettingNotSealed'); return; }
    busy = true; error = '';
    const at = editing ?? removing;
    if (!at || at.backend !== backend) { editing = null; removing = null; draft = ''; return; }
    const mine = ++gen;
    try {
      const next = await runtime.api.backendSettingsSave(at.backend, at.revision, at.destination, [change]);
      if (mine !== gen) return;
      list = next;
      draft = '';
      editing = null; removing = null;
      saved = next.running_old > 1 ? fill('backendsSettingSaved', { n: next.running_old, backend }) : next.running_old === 1 ? fill('backendsSettingSavedOne', { backend }) : t('backendsSettingSavedNone');
      askedFor = next.revision; // this save's own Refresh is the re-read (ruling 214-3 (3)), asked once
      onSaved();
    } catch (e) {
      if (mine !== gen) return;
      // The server's refusal names why and never the value (a stale dialog: "enter the key again"). The dialog
      // closes and its draft is dropped (ruling 207-6): a new one pins the settings as they are now.
      error = String(e?.message ?? e);
      editing = null; removing = null; draft = '';
      readList(runtime, at.backend, mine);
    } finally {
      if (mine === gen) busy = false;
    }
  }
</script>

{#if takes && Array.isArray(caps) && !has}
  <!-- Ruling 207-8: this server takes settings (its row says so) but did not offer the door to this login,
       which is neither encrypted nor its local socket: the heading and why, no rows, nothing asked. -->
  <section class="config-section b-settings" aria-label={t('backendsSettings')}>
    <span class="config-field-label">{t('backendsSettings')}</span>
    <p class="config-note" role="status">{t('backendsSettingNotSealed')}</p>
  </section>
{:else if has && takes && (list || readFailed)}
  <section class="config-section b-settings" aria-label={t('backendsSettings')}>
    <span class="config-field-label">{t('backendsSettings')}</span>
    {#if loadError}<p class="config-error" role="alert">{loadError}</p>{/if}
    {#if list}
      {#each list.names as n (n.name)}
        <div class="preference-row b-setting" aria-label={n.name}>
          <div class="pref-label"><span class="b-text">{n.name}</span>
            {#if n.set && shellSet(n.name)}<span class="config-note">{fill('backendsSettingOverrides', { NAME: n.name })}</span>{/if}
          </div>
          <div class="pref-control b-setting-act">
            <span class="b-setting-state">{t(n.set ? 'backendsSettingSet' : 'backendsSettingNotSet')}</span>
            {#if n.set}
              <CommandButton label={t('backendsSettingReplace')} disabled={busy || !canSave} onclick={() => openSet(n.name, true)} />
              <CommandButton label={t('backendsSettingRemove')} icon="trash" disabled={busy || !canSave} onclick={() => { if (!canSave) return; removing = opened(n.name); error = ''; saved = ''; }} />
            {:else}
              <CommandButton label={t('backendsSettingDoSet')} disabled={busy || !canSave} onclick={() => openSet(n.name, false)} />
            {/if}
          </div>
        </div>
      {/each}
      {#if !sealed}<p class="config-note" role="status">{t('backendsSettingNotSealed')}</p>{/if}
      {#if withheld}<p class="config-note" role="status">{withheld}</p>{/if}
      {#if plan?.beside && list.names.some((n) => n.set)}<p class="config-note">{fill('backendsBeside', { via: plan.beside, b: backend })}</p>{/if}
      {#if backend === 'dsh'}<p class="config-note">{t('backendsSettingDshNote')}</p>{/if}
      {#if saved}<p class="config-note" role="status">{saved}</p>{/if}
      {#if error && !editing && !removing}<p class="config-error" role="alert">{error}</p>{/if}
    {/if}
  </section>
{/if}

{#if editing}
  <Dialog {compact} label={`${editing.replace ? t('backendsSettingReplace') : t('backendsSettingDoSet')} · ${editing.name}`} {busy}
    describedby={error ? 'backend-setting-error' : undefined} oncancel={close}>
    <h2>{editing.replace ? t('backendsSettingReplace') : t('backendsSettingDoSet')} · {editing.name}</h2>
    <p class="dlg-note">{fill('backendsSettingDialog', { NAME: editing.name, backend })}</p>
    <!-- svelte-ignore a11y_autofocus -->
    <input class="config-input" type="password" autocomplete="off" autocapitalize="off" spellcheck="false" autofocus
      aria-label={t('backendsSettingValue')} disabled={busy} bind:value={draft} oninput={() => (error = '')}
      onkeydown={(e) => { if (e.key === 'Enter' && !e.isComposing && draft) { e.preventDefault(); void save({ name: editing.name, value: draft }); } }} />
    {#if error}<p id="backend-setting-error" class="dlg-error config-error appear" role="alert">{error}</p>{/if}
    <div class="dlg-actions">
      <CommandButton label={t('cancel')} disabled={busy} onclick={close} />
      <CommandButton variant="primary" icon="check" label={editing.replace ? t('backendsSettingReplace') : t('backendsSettingDoSet')} pending={busy}
        disabled={!draft} onclick={() => save({ name: editing.name, value: draft })} />
    </div>
  </Dialog>
{/if}

<ConfirmDialog open={!!removing} {busy} {compact}
  title={removing ? fill('backendsSettingRemoveTitle', { NAME: removing.name, backend }) : ''}
  note={t('backendsSettingRemoveNote')} confirmLabel={t('backendsSettingRemove')} confirmIcon="trash" error={removing ? error : ''}
  onconfirm={() => save({ name: removing.name, remove: true })} oncancel={close} />

<style>
  .b-settings { display: flex; flex-direction: column; gap: var(--config-label-gap); min-width: 0; }
  .b-settings p { margin: 0; }
  .b-setting .pref-label { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .b-setting-act { display: flex; align-items: center; justify-content: flex-end; flex-wrap: wrap; gap: 8px; }
  .b-setting-state { color: var(--text2); font-size: var(--fs-ui); }
  /* Compact (frames at 390, #207): a key NAME is one unbroken word, so its label keeps the name's own width
     (up to the row) and the state and actions wrap under it, instead of the name breaking mid-word. */
  @media (max-width: 760px) {
    .preference-row.b-setting > .pref-label { flex: 0 0 auto; max-width: 100%; }
    .b-setting-act { justify-content: flex-start; }
  }
  .b-text { min-width: 0; overflow-wrap: anywhere; user-select: text; -webkit-user-select: text; color: var(--text); font-family: var(--font-mono); }
</style>
