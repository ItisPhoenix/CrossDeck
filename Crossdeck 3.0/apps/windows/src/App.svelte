<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { Link, Laptop, Grid2X2, SlidersHorizontal, ShieldCheck, Copy, Pin, Trash2, Send } from '@lucide/svelte';
  import brand from '../../../brand.json';
  import tokens from '../../../design/tokens.json';

  type Device = { id: string; name: string; address: string; state: string; trusted: boolean };
  type Snapshot = { device_id: string; name: string; state: string; local_addresses: string[]; devices: Device[]; pairing: null | { id: string; name: string; code: string; local_confirmed: boolean; expires_in_seconds: number }; error: string | null; discovery: { mdns: boolean; ble: boolean }; version: number };
  let snapshot = $state<Snapshot | null>(null);
  let error = $state('');
  let actionError = $state('');
  let loading = $state(true);
  let theme = $state<'system' | 'light' | 'dark'>('system');
  let systemDark = $state(window.matchMedia('(prefers-color-scheme: dark)').matches);
  let solid = $state(false);
  let page = $state('Devices');
  let address = $state('');
  let revoking = $state<Device | null>(null);
  let busy = $state(false);
  let revokeDialog = $state<HTMLDialogElement>();
  function closeRevoke(){revokeDialog?.close();revoking=null;}
  let autostart = $state(false);
  $effect(() => { if (revoking && revokeDialog && !revokeDialog.open) revokeDialog.showModal(); });
  const navigation = [{name:'Link',icon:Link},{name:'Devices',icon:Laptop},{name:'Deck',icon:Grid2X2},{name:'Settings',icon:SlidersHorizontal}];
  const stateLabels:Record<string,string>={Unpaired:'Not paired',TrustedOffline:'Paired · offline',Discovering:'Looking nearby',Connecting:'Reconnecting',Pairing:'Verify both screens',Connected:'Connected',Degraded:'Needs attention'};
  let dark = $derived(theme === 'dark' || (theme === 'system' && systemDark));
  let palette = $derived(dark ? tokens.dark : tokens.light);

  async function refresh() {
    try {
      const json = await invoke<string>('client_snapshot');
      snapshot = JSON.parse(json) as Snapshot;
      autostart = (JSON.parse(json) as {autostart?:boolean}).autostart ?? false;
      error = snapshot.error ?? '';
      loading = false;
    } catch (e) {
      error = `CrossDeck could not reach its local device service. ${String(e)}`;
      loading = false;
    }
  }
  async function command(value: Record<string, string>) {
    busy = true;
    try { await invoke('client_command', { json: JSON.stringify(value) }); actionError = ''; }
    catch (e) { actionError = `That action could not be completed. ${String(e)}`; }
    finally { busy = false; await refresh(); }
  }
  onMount(() => {
    const media=window.matchMedia('(prefers-color-scheme: dark)');
    const updateTheme=()=>{systemDark=media.matches;};media.addEventListener('change',updateTheme);
    void refresh();
    const timer = window.setInterval(() => void refresh(), 500);return () => {clearInterval(timer);media.removeEventListener('change',updateTheme);};
  });
  async function toggleAutostart() {
    try { await invoke('set_autostart',{enabled:!autostart});actionError='';await refresh(); }
    catch(e) {actionError=`Windows startup could not be changed. ${String(e)}`;}
  }

  type ClipboardSummary = {
    id: string;
    origin_device_id: string;
    kind: string;
    preview: string;
    byte_size: number;
    created_at_ms: number;
    pinned: boolean;
  };
  let clipItems = $state<ClipboardSummary[]>([]);
  let clipQuery = $state('');
  let clipFilter = $state<string>('');
  let clipPinnedOnly = $state(false);
  let clipSendText = $state('');
  let clipCopiedId = $state<string | null>(null);

  async function refreshClipboard() {
    try {
      const json = await invoke<string>('clipboard_history', {
        query: clipQuery,
        kind: clipFilter ? clipFilter : null,
        pinnedOnly: clipPinnedOnly,
        limit: 100,
      });
      clipItems = JSON.parse(json) as ClipboardSummary[];
    } catch (e) {
      console.error('Failed to load clipboard history:', e);
    }
  }

  async function sendClipText() {
    if (!clipSendText.trim()) return;
    try {
      await invoke('clipboard_send_text', { text: clipSendText.trim() });
      clipSendText = '';
      await refreshClipboard();
    } catch (e) {
      actionError = `Failed to send clipboard: ${String(e)}`;
    }
  }

  async function copyClip(id: string) {
    try {
      await invoke('clipboard_copy', { id });
      clipCopiedId = id;
      setTimeout(() => { if (clipCopiedId === id) clipCopiedId = null; }, 2000);
    } catch (e) {
      actionError = `Failed to copy: ${String(e)}`;
    }
  }

  async function pinClip(id: string, pinned: boolean) {
    try {
      await invoke('clipboard_pin', { id, pinned });
      await refreshClipboard();
    } catch (e) {
      actionError = `Failed to pin: ${String(e)}`;
    }
  }

  async function deleteClip(id: string) {
    try {
      await invoke('clipboard_delete', { id });
      await refreshClipboard();
    } catch (e) {
      actionError = `Failed to delete: ${String(e)}`;
    }
  }

  async function clearClipHistory() {
    try {
      await invoke('clipboard_clear', { keepPinned: true });
      await refreshClipboard();
    } catch (e) {
      actionError = `Failed to clear history: ${String(e)}`;
    }
  }

  $effect(() => {
    if (page === 'Link') {
      const _ = [clipQuery, clipFilter, clipPinnedOnly];
      void refreshClipboard();
    }
  });
</script>

<svelte:head><title>{brand.name} · Devices</title></svelte:head>
<div class="shell" class:solid style:--bg={palette.background} style:--surface={palette.surface} style:--text={palette.text} style:--muted={palette.muted} style:--accent={brand.accent} style:--warning={palette.warning} style:--success={palette.success}>
  <aside class="rail" aria-label="Main navigation">
    <a class="brand" href="#devices" onclick={() => page = 'Devices'}><span class="mark">C</span><span><strong>{brand.shortName}</strong><small>LINK</small></span></a>
    <nav aria-label="Sections">
      {#each navigation as item}
        <button class:active={page === item.name} disabled={item.name === 'Deck'} aria-current={page === item.name ? 'page' : undefined} onclick={() => page = item.name}>
          <span class="nav-icon" aria-hidden="true"><item.icon size={18}/></span>{item.name}{#if item.name === 'Deck'}<span class="soon">Later</span>{/if}
        </button>
      {/each}
    </nav>
    <div class="rail-bottom"><span class="privacy-mark" aria-hidden="true"><ShieldCheck size={20}/></span><span>Private by design<small>Devices stay on your network</small></span></div>
  </aside>

  <main>
    <header class="topbar">
      <div class="crumb">CrossDeck <span>/</span> {page}</div>
      <div class="top-actions">
        <span class="connection" role="status" aria-live="polite" class:connected={snapshot?.state === 'Connected'}><i></i>{snapshot ? (stateLabels[snapshot.state] ?? snapshot.state) : (loading ? 'Starting' : 'Unavailable')}</span>
        <label class="theme-control">Appearance
          <select bind:value={theme} aria-label="Appearance"><option value="system">System</option><option value="light">Light</option><option value="dark">Dark</option></select>
        </label>
        <button class="transparency" aria-pressed={solid} onclick={() => solid = !solid}>{solid ? 'Glass on' : 'Solid surfaces'}</button>
      </div>
    </header>

    {#if page === 'Settings'}
      <section class="page-head"><p class="kicker">PREFERENCES</p><h1>Settings</h1><p>Choose how CrossDeck looks on this PC.</p></section>
      <section class="settings-panel"><h2>Appearance</h2><p>System follows Windows. Solid surfaces reduce transparency effects.</p><div class="setting-row"><label for="appearance">Theme</label><select id="appearance" bind:value={theme}><option value="system">System</option><option value="light">Light</option><option value="dark">Dark</option></select></div><div class="setting-row"><span>Transparency</span><button aria-pressed={solid} onclick={() => solid = !solid}>{solid ? 'Use glass' : 'Use solid surfaces'}</button></div></section>
      <section class="settings-panel"><h2>Stay connected</h2><p>Start CrossDeck when you sign in to Windows so trusted devices reconnect without opening the app.</p><div class="setting-row"><span>Start with Windows</span><button aria-pressed={autostart} onclick={toggleAutostart}>{autostart?'Enabled':'Enable'}</button></div>{#if actionError}<p role="alert">{actionError}</p>{/if}</section>
    {:else if page === 'Link'}
      <section class="page-head"><p class="kicker">LINK · CLIPBOARD</p><h1>Live Clipboard</h1><p>Synchronize copied text, links, and images securely across your trusted devices.</p></section>
      {#if error || actionError}<div class="notice error" role="alert"><span aria-hidden="true">!</span><div><strong>Notice</strong><p>{actionError || error}</p><button class="text-button" onclick={() => {actionError='';void refreshClipboard();}}>Dismiss</button></div></div>{/if}

      <div class="notice privacy-notice" role="note">
        <span aria-hidden="true" class="privacy-icon"><ShieldCheck size={16}/></span>
        <div>
          <strong>Sensitive Data Protection</strong>
          <p>Passwords, payment cards, and clips flagged as sensitive by Windows or Android are automatically excluded.</p>
        </div>
      </div>

      <section class="clip-send-section">
        <form class="clip-send-form" onsubmit={(e) => { e.preventDefault(); void sendClipText(); }}>
          <label class="sr-only" for="clip-text-input">Send text to connected devices</label>
          <input id="clip-text-input" bind:value={clipSendText} placeholder="Type or paste text to send directly to devices..." />
          <button class="primary" type="submit" disabled={busy || !clipSendText.trim()}>
            <span class="btn-icon" aria-hidden="true"><Send size={14}/></span>Send
          </button>
        </form>
      </section>

      <section class="device-section" aria-labelledby="clip-history-title">
        <div class="section-heading">
          <div>
            <h2 id="clip-history-title">Clipboard History</h2>
            <p>Encrypted local storage. Pinned items are kept permanently.</p>
          </div>
          <button class="secondary" onclick={clearClipHistory} disabled={clipItems.length === 0}>Clear unpinned</button>
        </div>

        <div class="clip-controls">
          <input class="search-input" bind:value={clipQuery} placeholder="Search clips..." aria-label="Search clipboard history" />
          <div class="clip-pills">
            <button class:active={clipFilter === ''} onclick={() => clipFilter = ''}>All</button>
            <button class:active={clipFilter === 'text'} onclick={() => clipFilter = 'text'}>Text</button>
            <button class:active={clipFilter === 'link'} onclick={() => clipFilter = 'link'}>Links</button>
            <button class:active={clipFilter === 'image'} onclick={() => clipFilter = 'image'}>Images</button>
            <button class:active={clipFilter === 'files'} onclick={() => clipFilter = 'files'}>Files</button>
            <button class:active={clipPinnedOnly} onclick={() => clipPinnedOnly = !clipPinnedOnly}>
              <span class="btn-icon" aria-hidden="true"><Pin size={12}/></span>{clipPinnedOnly ? 'Pinned only' : 'Pinned'}
            </button>
          </div>
        </div>

        {#if clipItems.length === 0}
          <div class="empty">
            <span class="empty-glyph" aria-hidden="true">📋</span>
            <div>
              <strong>No clipboard items</strong>
              <p>{clipQuery ? 'No clips matched your search query.' : 'Copy text, links, or images on any paired device to sync instantly.'}</p>
            </div>
          </div>
        {:else}
          <div class="clip-grid">
            {#each clipItems as item (item.id)}
              <article class="clip-row" class:pinned-row={item.pinned}>
                <div class="clip-meta">
                  <span class="clip-badge {item.kind}">{item.kind}</span>
                  <span class="clip-size">{item.byte_size < 1024 ? item.byte_size + ' B' : (item.byte_size / 1024).toFixed(1) + ' KB'}</span>
                  <span class="clip-time">{new Date(item.created_at_ms).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' })}</span>
                </div>
                <div class="clip-content">
                  <p class="clip-preview">{item.preview}</p>
                </div>
                <div class="clip-row-actions">
                  <button class="icon-action" class:active-pin={item.pinned} title={item.pinned ? 'Unpin' : 'Pin'} onclick={() => pinClip(item.id, !item.pinned)}>
                    <Pin size={14} />
                  </button>
                  <button class="icon-action" title="Copy to clipboard" onclick={() => copyClip(item.id)}>
                    {#if clipCopiedId === item.id}
                      <span class="copied-badge">Copied</span>
                    {:else}
                      <Copy size={14} />
                    {/if}
                  </button>
                  <button class="icon-action delete-action" title="Delete" onclick={() => deleteClip(item.id)}>
                    <Trash2 size={14} />
                  </button>
                </div>
              </article>
            {/each}
          </div>
        {/if}
      </section>
    {:else}
      <section class="page-head"><p class="kicker">LINK</p><h1>Your devices</h1><p>Pair once. CrossDeck reconnects when both devices are available.</p></section>

      {#if error || actionError}<div class="notice error" role="alert"><span aria-hidden="true">!</span><div><strong>Connection needs attention</strong><p>{actionError || error}</p><button class="text-button" onclick={() => {actionError='';void refresh();}}>Try again</button></div></div>{/if}
      <p class="sr-only" role="status" aria-live="polite">{snapshot?.pairing?`Pairing request from ${snapshot.pairing.name}. Compare the verification code on both devices.`:''}</p>
      {#if snapshot?.pairing}
        <section class="verify-panel" aria-labelledby="verify-title"><div class="verify-head"><div><p class="kicker">VERIFY THIS DEVICE</p><h2 id="verify-title">Is this the same code?</h2></div><span class="expires">Expires in {snapshot.pairing.expires_in_seconds}s</span></div><p>Compare this code with <strong>{snapshot.pairing.name}</strong>. Confirm only if both screens match.</p><div class="code" aria-label={`Verification code ${snapshot.pairing.code}`}>{snapshot.pairing.code.split('').join(' ')}</div><div class="warning"><strong>Check both screens</strong><span>Never approve a code you cannot see on the other device.</span></div><div class="verify-actions"><button class="secondary" disabled={busy} onclick={() => command({action:'reject',id:snapshot!.pairing!.id})}>Reject</button><button class="primary" disabled={busy} onclick={() => command({action:'confirm',id:snapshot!.pairing!.id})}>Codes match · Confirm</button></div></section>
      {/if}

      <section class="device-section" aria-labelledby="paired-title"><div class="section-heading"><div><h2 id="paired-title">Paired devices</h2><p>Trusted devices can reconnect automatically.</p></div><button class="discover" disabled={busy || loading} onclick={() => command({action:'discover'})}><span aria-hidden="true">⌕</span> Find nearby</button></div>
        {#if loading}<div class="empty"><span class="spinner" aria-hidden="true"></span><div><strong>Checking device status</strong><p>Connecting to the local CrossDeck service…</p></div></div>
        {:else if snapshot && snapshot.devices.filter(d => d.trusted).length}<div class="device-list">{#each snapshot.devices.filter(d => d.trusted) as device}<article class="device-row"><div class="device-glyph" aria-hidden="true">▯</div><div class="device-info"><strong>{device.name}</strong><span>{device.address || 'Address available when online'}</span></div><span class="device-state" class:online={device.state === 'Connected'}><i></i>{stateLabels[device.state] ?? device.state}</span><button class="revoke" disabled={busy} onclick={() => revoking = device}>Remove</button></article>{/each}</div>
        {:else if snapshot}<div class="empty"><span class="empty-glyph" aria-hidden="true">▯</span><div><strong>No paired devices yet</strong><p>Find your phone nearby, then compare the code on both screens.</p></div></div>
        {:else if !error}<div class="empty"><strong>Waiting for device service</strong><p>Device status will appear here when the local service is ready.</p></div>{/if}
      </section>

      {#if snapshot && snapshot.devices.some(d => !d.trusted)}
        <section class="nearby" aria-labelledby="nearby-title"><div class="section-heading"><div><h2 id="nearby-title">Nearby</h2><p>Only devices currently advertising for pairing appear here.</p></div><span class="scan-state"><i></i>{snapshot.state === 'Discovering' ? 'Searching nearby' : 'Device found'}</span></div><div class="device-list">{#each snapshot.devices.filter(d => !d.trusted) as device}<article class="device-row"><div class="device-glyph phone" aria-hidden="true">▯</div><div class="device-info"><strong>{device.name}</strong><span>{device.address || 'Found on your local network'}</span></div><span class="device-state">Ready to pair</span><button class="primary small" disabled={busy} onclick={() => command({action:'pair',id:device.id})}>Pair</button></article>{/each}</div></section>
      {/if}

      <section class="manual"><div><h2>Connect by address</h2><p>Use this if your device does not appear in discovery.</p></div><form onsubmit={(e) => { e.preventDefault(); if (address.trim()) command({action:'connect',address:address.trim()}); }}><label class="sr-only" for="address">Device IP address</label><input id="address" bind:value={address} placeholder="192.168.1.20:45455" autocomplete="off" /><button class="secondary" disabled={busy || !address.trim()}>Connect</button></form></section>
    {/if}
    <footer><span>CrossDeck keeps pairing and connection data on your devices.</span><span>{snapshot?.name ?? 'Local device'}{snapshot?.local_addresses?.[0] ? ` · ${snapshot.local_addresses[0]}` : ''}</span></footer>
  </main>
</div>

{#if revoking}<dialog bind:this={revokeDialog} oncancel={(event) => {event.preventDefault();closeRevoke();}} aria-labelledby="remove-title" aria-describedby="remove-copy"><div class="dialog-mark" aria-hidden="true">!</div><h2 id="remove-title">Remove {revoking.name}?</h2><p id="remove-copy">This device will lose its trusted connection. You will need to pair it again to reconnect.</p><div class="verify-actions"><button class="secondary" onclick={closeRevoke}>Keep device</button><button class="danger" onclick={() => { const id = revoking!.id; closeRevoke(); void command({action:'revoke',id}); }}>Remove device</button></div></dialog>{/if}
