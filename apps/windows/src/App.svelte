<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import {
    Link,
    Laptop,
    Grid2X2,
    SlidersHorizontal,
    ShieldCheck,
    Copy,
    Pin,
    Trash2,
    Send,
    FolderSync,
    Smartphone,
    MonitorPlay,
    Bell,
    Lock,
    Eye,
    Check,
    Info,
    RotateCcw
  } from '@lucide/svelte';
  import brand from '../../../brand.json';
  import tokens from '../../../design/tokens.json';

  import ConnectionPill from './components/ConnectionPill.svelte';
  import LiveTile from './components/LiveTile.svelte';
  import Modal from './components/Modal.svelte';
  import SearchInput from './components/SearchInput.svelte';
  import AccentPicker from './components/AccentPicker.svelte';
  import EmptyState from './components/EmptyState.svelte';

  type Device = { id: string; name: string; address: string; state: string; trusted: boolean };
  type Snapshot = {
    device_id: string;
    name: string;
    state: string;
    local_addresses: string[];
    devices: Device[];
    pairing: null | { id: string; name: string; code: string; local_confirmed: boolean; expires_in_seconds: number };
    error: string | null;
    discovery: { mdns: boolean; ble: boolean };
    version: number;
    autostart?: boolean;
    explorer_integration?: boolean;
    download_dir?: string;
  };

  type TransferProgress = {
    transfer_id: string;
    direction: string;
    state: string;
    title: string;
    bytes_transferred: number;
    total_bytes: number;
    files_completed: number;
    total_files: number;
    current_file: string | null;
    speed_bps: number;
    eta_seconds: number | null;
    error: string | null;
    save_path: string | null;
  };

  type TransferHistoryRecord = {
    transfer_id: string;
    sender_device_id: string;
    receiver_device_id: string;
    direction: string;
    state: string;
    title: string;
    total_bytes: number;
    total_files: number;
    created_at: number;
    save_path: string | null;
    error: string | null;
  };

  let snapshot = $state<Snapshot | null>(null);
  let error = $state('');
  let actionError = $state('');
  let loading = $state(true);
  let busy = $state(false);

  // Appearance & Themes
  let theme = $state<'system' | 'light' | 'dark' | 'amoled'>('system');
  let selectedAccent = $state(brand.accent || '#4568DC');
  let systemDark = $state(window.matchMedia('(prefers-color-scheme: dark)').matches);
  let solid = $state(false);
  let page = $state<'Link' | 'Clipboard' | 'Files' | 'Devices' | 'Deck' | 'Settings'>('Link');
  let address = $state('');
  let autostart = $state(false);

  // File Transfer State (M3)
  let activeTransfer = $state<TransferProgress | null>(null);
  let activeTransferId = $state<string | null>(null);
  let transferHistory = $state<TransferHistoryRecord[]>([]);
  let transferPriority = $state<'normal' | 'high' | 'low'>('normal');
  let downloadDir = $state<string>('');
  let explorerIntegration = $state<boolean>(true);

  // Modals & Dialogs
  let revoking = $state<Device | null>(null);
  let inspectClip = $state<ClipboardSummary | null>(null);
  let confirmClearOpen = $state(false);

  // Settings Search
  let settingsQuery = $state('');

  const navigation = [
    { name: 'Link' as const, label: 'Link', icon: Link },
    { name: 'Clipboard' as const, label: 'Clipboard', icon: Copy },
    { name: 'Files' as const, label: 'Files', icon: FolderSync },
    { name: 'Devices' as const, label: 'Devices', icon: Laptop },
    { name: 'Deck' as const, label: 'Deck', icon: Grid2X2 },
    { name: 'Settings' as const, label: 'Settings', icon: SlidersHorizontal },
  ];

  let isDark = $derived(
    theme === 'amoled' || theme === 'dark' || (theme === 'system' && systemDark)
  );

  let palette = $derived(
    theme === 'amoled'
      ? tokens.amoled
      : isDark
        ? tokens.dark
        : tokens.light
  );

  let connectedDevice = $derived(
    snapshot?.devices?.find((d) => d.state === 'Connected' && d.trusted) ?? null
  );

  async function refresh() {
    try {
      const json = await invoke<string>('client_snapshot');
      snapshot = JSON.parse(json) as Snapshot;
      autostart = snapshot.autostart ?? false;
      error = snapshot.error ?? '';
      loading = false;
    } catch (e) {
      error = `CrossDeck could not reach its local device service: ${String(e)}`;
      loading = false;
    }
  }

  async function command(value: Record<string, string>) {
    busy = true;
    try {
      await invoke('client_command', { json: JSON.stringify(value) });
      actionError = '';
    } catch (e) {
      actionError = `Action could not be completed: ${String(e)}`;
    } finally {
      busy = false;
      await refresh();
    }
  }

  async function toggleAutostart() {
    try {
      await invoke('set_autostart', { enabled: !autostart });
      actionError = '';
      await refresh();
    } catch (e) {
      actionError = `Windows startup setting could not be changed: ${String(e)}`;
    }
  }

  // Clipboard State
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
      if (inspectClip?.id === id) inspectClip = null;
      await refreshClipboard();
    } catch (e) {
      actionError = `Failed to delete: ${String(e)}`;
    }
  }

  async function clearClipHistory() {
    try {
      await invoke('clipboard_clear', { keepPinned: true });
      confirmClearOpen = false;
      await refreshClipboard();
    } catch (e) {
      actionError = `Failed to clear history: ${String(e)}`;
    }
  }

  function formatBytes(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    const kb = bytes / 1024;
    if (kb < 1024) return `${kb.toFixed(1)} KB`;
    const mb = kb / 1024;
    if (mb < 1024) return `${mb.toFixed(1)} MB`;
    const gb = mb / 1024;
    return `${gb.toFixed(2)} GB`;
  }

  function formatSpeed(bps: number): string {
    const mbps = (bps * 8) / (1000 * 1000);
    const mBps = bps / (1024 * 1024);
    if (mBps >= 1.0) {
      return `${mBps.toFixed(1)} MB/s (${mbps.toFixed(1)} Mbps)`;
    } else {
      const kBps = bps / 1024;
      return `${kBps.toFixed(1)} KB/s`;
    }
  }

  async function refreshTransfers() {
    try {
      const historyJson = await invoke<string>('transfer_list', { limit: 50 });
      transferHistory = JSON.parse(historyJson) as TransferHistoryRecord[];

      if (activeTransferId) {
        const prog = await invoke<TransferProgress | null>('transfer_get_progress', { transferId: activeTransferId });
        activeTransfer = prog;
      } else {
        const active = transferHistory.find(t => t.state === 'in_progress' || t.state === 'paused' || t.state === 'pending');
        if (active) {
          activeTransferId = active.transfer_id;
          activeTransfer = await invoke<TransferProgress | null>('transfer_get_progress', { transferId: active.transfer_id });
        } else {
          activeTransfer = null;
        }
      }

      if (snapshot?.download_dir) {
        downloadDir = snapshot.download_dir;
      }
      if (snapshot?.explorer_integration !== undefined) {
        explorerIntegration = snapshot.explorer_integration;
      }
    } catch (e) {
      console.error('Failed to refresh transfers:', e);
    }
  }

  async function sendFilesFromInput(e: Event) {
    const input = e.target as HTMLInputElement;
    if (!input.files || input.files.length === 0 || !connectedDevice) return;
    const paths: string[] = [];
    for (let i = 0; i < input.files.length; i++) {
      const f = input.files[i] as any;
      if (f.path) paths.push(f.path);
    }
    if (paths.length === 0) return;
    try {
      const tid = await invoke<string>('transfer_send_files', {
        peerId: connectedDevice.id,
        paths,
        priority: transferPriority,
      });
      activeTransferId = tid;
      await refreshTransfers();
    } catch (err) {
      actionError = `Failed to send files: ${String(err)}`;
    }
  }

  async function pauseTransfer(id: string) {
    try {
      await invoke('transfer_pause', { transferId: id });
      await refreshTransfers();
    } catch (err) {
      actionError = `Failed to pause: ${String(err)}`;
    }
  }

  async function resumeTransfer(id: string) {
    try {
      await invoke('transfer_resume', { transferId: id });
      await refreshTransfers();
    } catch (err) {
      actionError = `Failed to resume: ${String(err)}`;
    }
  }

  async function cancelTransfer(id: string) {
    try {
      await invoke('transfer_cancel', { transferId: id, reason: 'Cancelled by user' });
      activeTransferId = null;
      activeTransfer = null;
      await refreshTransfers();
    } catch (err) {
      actionError = `Failed to cancel: ${String(err)}`;
    }
  }

  async function openFile(path: string) {
    try {
      await invoke('open_file', { path });
    } catch (err) {
      actionError = `Failed to open: ${String(err)}`;
    }
  }

  async function showInFolder(path: string) {
    try {
      await invoke('show_in_folder', { path });
    } catch (err) {
      actionError = `Failed to show in folder: ${String(err)}`;
    }
  }

  async function toggleExplorerIntegration(enabled: boolean) {
    try {
      await invoke('set_explorer_integration', { enabled });
      explorerIntegration = enabled;
      await refresh();
    } catch (err) {
      actionError = `Explorer integration error: ${String(err)}`;
    }
  }

  $effect(() => {
    if (page === 'Clipboard' || page === 'Link') {
      const _ = [clipQuery, clipFilter, clipPinnedOnly];
      void refreshClipboard();
    }
    if (page === 'Files' || page === 'Link') {
      void refreshTransfers();
    }
  });

  onMount(() => {
    const media = window.matchMedia('(prefers-color-scheme: dark)');
    const updateTheme = () => { systemDark = media.matches; };
    media.addEventListener('change', updateTheme);

    void refresh();
    void refreshClipboard();
    void refreshTransfers();
    const timer = window.setInterval(() => {
      void refresh();
      if (page === 'Clipboard' || page === 'Link') void refreshClipboard();
      if (page === 'Files' || page === 'Link') void refreshTransfers();
    }, 750);

    return () => {
      clearInterval(timer);
      media.removeEventListener('change', updateTheme);
    };
  });
</script>

<svelte:head>
  <title>{brand.name} · {page}</title>
</svelte:head>

<div
  class="shell"
  class:solid
  class:amoled={theme === 'amoled'}
  style:--bg={palette.background}
  style:--surface={palette.surface}
  style:--text={palette.text}
  style:--muted={palette.muted}
  style:--accent={selectedAccent}
  style:--warning={palette.warning}
  style:--success={palette.success}
>
  <!-- Navigation Rail -->
  <aside class="rail" aria-label="Main navigation">
    <a class="brand" href="#link" onclick={() => page = 'Link'}>
      <span class="mark">C</span>
      <span>
        <strong>{brand.shortName}</strong>
        <small>CONNECT</small>
      </span>
    </a>

    <nav aria-label="Sections">
      {#each navigation as item}
        <button
          type="button"
          class:active={page === item.name}
          aria-current={page === item.name ? 'page' : undefined}
          onclick={() => page = item.name}
        >
          <span class="nav-icon" aria-hidden="true"><item.icon size={18} /></span>
          {item.label}
          {#if item.name === 'Deck'}
            <span class="soon">Foundation</span>
          {/if}
        </button>
      {/each}
    </nav>

    <div class="rail-bottom">
      <span class="privacy-mark" aria-hidden="true"><ShieldCheck size={20} /></span>
      <span>
        Private by design
        <small>P2P encryption · No cloud</small>
      </span>
    </div>
  </aside>

  <!-- Main View -->
  <main>
    <!-- Topbar -->
    <header class="topbar">
      <div class="crumb">
        CrossDeck <span>/</span> <strong>{page}</strong>
      </div>

      <div class="top-actions">
        <!-- Always-visible Connection Pill -->
        <ConnectionPill
          state={snapshot?.state ?? 'Unpaired'}
          peerName={connectedDevice?.name}
          peerAddress={connectedDevice?.address}
          {loading}
        />

        <!-- Quick Theme Control -->
        <label class="theme-control">
          Theme
          <select bind:value={theme} aria-label="Theme selection">
            <option value="system">System</option>
            <option value="light">Light</option>
            <option value="dark">Dark</option>
            <option value="amoled">AMOLED</option>
          </select>
        </label>

        <!-- Quick Glass Toggle -->
        <button
          type="button"
          class="transparency"
          aria-pressed={solid}
          onclick={() => solid = !solid}
          title="Toggle glass transparency"
        >
          {solid ? 'Solid mode' : 'Glass mode'}
        </button>
      </div>
    </header>

    <!-- Notices & Errors -->
    {#if error || actionError}
      <div class="notice error" role="alert" style="margin-top: 16px;">
        <span aria-hidden="true">!</span>
        <div>
          <strong>System Notification</strong>
          <p>{actionError || error}</p>
          <button
            type="button"
            class="text-button"
            onclick={() => { actionError = ''; void refresh(); }}
          >
            Dismiss
          </button>
        </div>
      </div>
    {/if}

    <!-- SCREEN 1: LINK DASHBOARD -->
    {#if page === 'Link'}
      <section class="page-head">
        <p class="kicker">CROSSDECK LINK</p>
        <h1>Command Dashboard</h1>
        <p>Live status and fast access to all cross-device tools on your local network.</p>
      </section>

      <!-- Connection Summary Card -->
      <section class="device-section" style="margin-bottom: 24px;">
        <div class="section-heading">
          <div>
            <h2>Active Connection</h2>
            <p>
              {#if connectedDevice}
                Connected to <strong>{connectedDevice.name}</strong> ({connectedDevice.address || 'LAN'}). Mutual TLS 1.3 encrypted.
              {:else if snapshot?.state === 'Discovering'}
                Looking for trusted devices on your local network…
              {:else}
                No active device session. Pair or wake your Android phone to connect.
              {/if}
            </p>
          </div>
          <button
            type="button"
            class="discover"
            disabled={busy || loading}
            onclick={() => command({ action: 'discover' })}
          >
            <RotateCcw size={14} /> Scan Nearby
          </button>
        </div>
      </section>

      <!-- Live Tiles Grid -->
      <section aria-label="Feature modules">
        <div class="tile-grid">
          <!-- Clipboard Tile (M2 Functional) -->
          <LiveTile
            title="Clipboard Sync"
            kicker="M2 · ACTIVE"
            status={clipItems.length > 0 ? `${clipItems.length} clips stored` : 'Instant sync active'}
            description="Text, links, images and file metadata sync automatically with loop prevention."
            icon={Copy}
            badge="Live"
            actionLabel="Open Clips"
            active={true}
            onclick={() => page = 'Clipboard'}
          />

          <!-- Device Pairing Tile (M1 Functional) -->
          <LiveTile
            title="Device Management"
            kicker="M1 · ACTIVE"
            status={connectedDevice ? `${connectedDevice.name} online` : `${snapshot?.devices?.filter(d => d.trusted).length ?? 0} devices paired`}
            description="Bilateral verification codes with TLS 1.3 exporter and instant revocation."
            icon={Laptop}
            badge={connectedDevice ? 'Online' : 'Ready'}
            actionLabel="Manage"
            active={!!connectedDevice}
            onclick={() => page = 'Devices'}
          />

          <!-- Files Tile (M3 Active) -->
          <LiveTile
            title="File Transfer"
            kicker="M3 · ACTIVE"
            status={activeTransfer ? `${activeTransfer.title} (${Math.round((activeTransfer.bytes_transferred / (activeTransfer.total_bytes || 1)) * 100)}%)` : (transferHistory.length > 0 ? `${transferHistory.length} transfers logged` : 'Direct P2P transfer ready')}
            description="Drag & drop file staging, folder transfer, and Windows Shell extension."
            icon={FolderSync}
            badge="Live"
            actionLabel="Open Transfers"
            active={!!connectedDevice}
            disabled={false}
            onclick={() => page = 'Files'}
          />

          <!-- Phone Browser Tile (M4 Specification) -->
          <LiveTile
            title="Phone Browser"
            kicker="M4 · SPECIFICATION"
            status="Lazy virtual filesystem"
            description="Browse phone storage, Drop Edge transfer, and Phone Tray floating zone."
            icon={Smartphone}
            badge="M4"
            actionLabel="Preview"
            disabled={false}
            onclick={() => page = 'Settings'}
          />

          <!-- Screen Mirroring Tile (M6 Specification) -->
          <LiveTile
            title="Low-Latency Mirror"
            kicker="M6 · SPECIFICATION"
            status="1080p60 under 80 ms"
            description="Hardware-accelerated H.264 glass-to-glass rendering with touch injection."
            icon={MonitorPlay}
            badge="M6"
            actionLabel="Preview"
            disabled={false}
            onclick={() => page = 'Settings'}
          />

          <!-- Notifications & Proximity (M5 Specification) -->
          <LiveTile
            title="Smart Proximity"
            kicker="M5 · SPECIFICATION"
            status="Walk-away auto lock"
            description="Instant notification toast relays with inline reply and BLE range detection."
            icon={Lock}
            badge="M5"
            actionLabel="Preview"
            disabled={false}
            onclick={() => page = 'Settings'}
          />
        </div>
      </section>

    <!-- SCREEN 2: CLIPBOARD MANAGER (M2) -->
    {:else if page === 'Clipboard'}
      <section class="page-head">
        <p class="kicker">MILESTONE 2</p>
        <h1>Live Clipboard</h1>
        <p>Synchronize text, links, and images securely across your trusted devices in real time.</p>
      </section>

      <!-- Privacy Protection Badge -->
      <div class="notice privacy-notice" role="note">
        <span aria-hidden="true" class="privacy-icon"><ShieldCheck size={16} /></span>
        <div>
          <strong>Privacy & Sensitive Data Exclusion Active</strong>
          <p>Credit cards (Luhn validated), passwords, and OS-flagged confidential clips are blocked before transmission.</p>
        </div>
      </div>

      <!-- Quick Send Input -->
      <section class="clip-send-section">
        <form class="clip-send-form" onsubmit={(e) => { e.preventDefault(); void sendClipText(); }}>
          <label class="sr-only" for="clip-text-input">Send text to connected devices</label>
          <input
            id="clip-text-input"
            bind:value={clipSendText}
            placeholder="Type or paste text to broadcast to connected devices…"
          />
          <button class="primary" type="submit" disabled={busy || !clipSendText.trim()}>
            <Send size={14} style="margin-right: 6px; display: inline-block; vertical-align: middle;" />
            Send to Phone
          </button>
        </form>
      </section>

      <!-- Clipboard History & Search -->
      <section class="device-section" aria-labelledby="clip-history-title">
        <div class="section-heading">
          <div>
            <h2 id="clip-history-title">Clipboard History</h2>
            <p>AES-256-GCM encrypted database. Search index executes entirely in memory.</p>
          </div>
          <button
            type="button"
            class="secondary"
            onclick={() => confirmClearOpen = true}
            disabled={clipItems.length === 0}
          >
            Clear unpinned
          </button>
        </div>

        <div class="clip-controls">
          <SearchInput
            bind:value={clipQuery}
            placeholder="Search clips…"
            onchange={() => void refreshClipboard()}
          />

          <div class="clip-pills" role="toolbar" aria-label="Filter clipboard types">
            <button
              type="button"
              class:active={clipFilter === ''}
              onclick={() => clipFilter = ''}
            >
              All
            </button>
            <button
              type="button"
              class:active={clipFilter === 'text'}
              onclick={() => clipFilter = 'text'}
            >
              Text
            </button>
            <button
              type="button"
              class:active={clipFilter === 'link'}
              onclick={() => clipFilter = 'link'}
            >
              Links
            </button>
            <button
              type="button"
              class:active={clipFilter === 'image'}
              onclick={() => clipFilter = 'image'}
            >
              Images
            </button>
            <button
              type="button"
              class:active={clipFilter === 'files'}
              onclick={() => clipFilter = 'files'}
            >
              Files
            </button>
            <button
              type="button"
              class:active={clipPinnedOnly}
              onclick={() => clipPinnedOnly = !clipPinnedOnly}
            >
              <Pin size={12} style="margin-right: 4px;" />
              {clipPinnedOnly ? 'Pinned only' : 'Pinned'}
            </button>
          </div>
        </div>

        {#if clipItems.length === 0}
          <EmptyState
            title="No clipboard items found"
            description={clipQuery ? 'No items matched your query. Try another keyword or clear filters.' : 'Copy text, links, or images on this PC or your phone to sync instantly.'}
            icon={Copy}
          />
        {:else}
          <div class="clip-grid" role="feed" aria-label="Clipboard history items">
            {#each clipItems as item (item.id)}
              <article class="clip-row" class:pinned-row={item.pinned}>
                <div class="clip-meta">
                  <span class="clip-badge {item.kind}">{item.kind}</span>
                  <span class="clip-size">{item.byte_size < 1024 ? item.byte_size + ' B' : (item.byte_size / 1024).toFixed(1) + ' KB'}</span>
                  <span class="clip-time">{new Date(item.created_at_ms).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' })}</span>
                </div>

                <!-- Click preview to inspect -->
                <!-- svelte-ignore a11y_click_events_have_key_events -->
                <!-- svelte-ignore a11y_no_static_element_interactions -->
                <div class="clip-content" onclick={() => inspectClip = item} title="Click to view details">
                  <p class="clip-preview">{item.preview}</p>
                </div>

                <div class="clip-row-actions">
                  <button
                    type="button"
                    class="icon-action"
                    title="View item details"
                    onclick={() => inspectClip = item}
                    aria-label="Inspect clip"
                  >
                    <Eye size={14} />
                  </button>

                  <button
                    type="button"
                    class="icon-action"
                    class:active-pin={item.pinned}
                    title={item.pinned ? 'Unpin' : 'Pin to top'}
                    onclick={() => pinClip(item.id, !item.pinned)}
                    aria-label={item.pinned ? 'Unpin clip' : 'Pin clip'}
                  >
                    <Pin size={14} />
                  </button>

                  <button
                    type="button"
                    class="icon-action"
                    title="Copy to clipboard"
                    onclick={() => copyClip(item.id)}
                    aria-label="Copy to clipboard"
                  >
                    {#if clipCopiedId === item.id}
                      <span class="copied-badge"><Check size={12} /> Copied</span>
                    {:else}
                      <Copy size={14} />
                    {/if}
                  </button>

                  <button
                    type="button"
                    class="icon-action delete-action"
                    title="Delete clip"
                    onclick={() => deleteClip(item.id)}
                    aria-label="Delete clip"
                  >
                    <Trash2 size={14} />
                  </button>
                </div>
              </article>
            {/each}
          </div>
        {/if}
      </section>

    <!-- SCREEN: FILES & TRANSFERS (M3) -->
    {:else if page === 'Files'}
      <section class="page-head">
        <p class="kicker">MILESTONE 3</p>
        <h1>File Transfer & Staging</h1>
        <p>High-speed peer-to-peer file and folder transfer with auto-resume and cryptographic verification.</p>
      </section>

      <!-- Active Transfer Progress Panel -->
      {#if activeTransfer && (activeTransfer.state === 'in_progress' || activeTransfer.state === 'paused' || activeTransfer.state === 'pending')}
        <div class="active-transfer-panel">
          <div class="transfer-top-row">
            <div class="transfer-badge-col">
              <span class="status-badge {activeTransfer.direction}">{activeTransfer.direction.toUpperCase()}</span>
              <h3>{activeTransfer.title}</h3>
              {#if activeTransfer.current_file}
                <small class="muted-file">{activeTransfer.current_file}</small>
              {/if}
            </div>
            <div class="transfer-speed-col">
              <span class="speed-indicator">
                {activeTransfer.state === 'paused' ? 'Paused' : formatSpeed(activeTransfer.speed_bps)}
              </span>
              {#if activeTransfer.eta_seconds != null && activeTransfer.eta_seconds > 0}
                <small class="eta-indicator">ETA: {activeTransfer.eta_seconds}s</small>
              {/if}
            </div>
          </div>

          <!-- Progress Bar -->
          <div class="transfer-progress-track">
            <div
              class="transfer-progress-fill"
              style="width: {activeTransfer.total_bytes > 0 ? ((activeTransfer.bytes_transferred / activeTransfer.total_bytes) * 100).toFixed(1) : 0}%"
            ></div>
          </div>

          <div class="transfer-metrics-row">
            <span>{formatBytes(activeTransfer.bytes_transferred)} of {formatBytes(activeTransfer.total_bytes)} ({activeTransfer.total_bytes > 0 ? Math.round((activeTransfer.bytes_transferred / activeTransfer.total_bytes) * 100) : 0}%)</span>
            <span>{activeTransfer.files_completed} of {activeTransfer.total_files} files</span>
          </div>

          <div class="transfer-actions-row">
            {#if activeTransfer.state === 'in_progress'}
              <button type="button" class="ctrl-btn" onclick={() => activeTransfer && pauseTransfer(activeTransfer.transfer_id)}>
                Pause
              </button>
            {:else if activeTransfer.state === 'paused'}
              <button type="button" class="ctrl-btn accent" onclick={() => activeTransfer && resumeTransfer(activeTransfer.transfer_id)}>
                Resume
              </button>
            {/if}
            <button type="button" class="ctrl-btn danger" onclick={() => activeTransfer && cancelTransfer(activeTransfer.transfer_id)}>
              Cancel
            </button>
          </div>
        </div>
      {/if}

      <!-- Send Files Section -->
      <section class="device-section">
        <div class="section-heading">
          <div>
            <h2>Send Files & Folders</h2>
            <p>
              {#if connectedDevice}
                Transfer files directly to <strong>{connectedDevice.name}</strong> over mutual TLS 1.3 encrypted QUIC streams.
              {:else}
                Connect to a paired Android phone to initiate transfers.
              {/if}
            </p>
          </div>
          <div class="priority-selector">
            <span class="priority-label">Priority:</span>
            <button
              type="button"
              class="priority-chip"
              class:active={transferPriority === 'low'}
              onclick={() => transferPriority = 'low'}
            >Low</button>
            <button
              type="button"
              class="priority-chip"
              class:active={transferPriority === 'normal'}
              onclick={() => transferPriority = 'normal'}
            >Normal</button>
            <button
              type="button"
              class="priority-chip"
              class:active={transferPriority === 'high'}
              onclick={() => transferPriority = 'high'}
            >High</button>
          </div>
        </div>

        <div class="drop-zone" class:disabled={!connectedDevice}>
          <label class="file-drop-label">
            <input
              type="file"
              multiple
              disabled={!connectedDevice}
              onchange={sendFilesFromInput}
              style="display: none;"
            />
            <span class="drop-icon" aria-hidden="true"><FolderSync size={32} /></span>
            <strong>{connectedDevice ? 'Click to select files to send' : 'Device not connected'}</strong>
            <p>Select one or multiple files to stream at line speed with Blake3 and SHA-256 verification.</p>
          </label>
        </div>
      </section>

      <!-- Settings / Explorer Integration -->
      <section class="device-section">
        <div class="section-heading">
          <div>
            <h2>Storage & Explorer Integration</h2>
            <p>Local downloads folder and Windows Explorer right-click shell extension.</p>
          </div>
        </div>

        <div class="settings-panel">
          <div class="setting-item">
            <div class="setting-info">
              <strong>Downloads Location</strong>
              <span>{downloadDir || 'Default user downloads folder'}</span>
            </div>
            {#if downloadDir}
              <button
                type="button"
                class="mini-btn secondary"
                onclick={() => showInFolder(downloadDir)}
              >
                Open Folder
              </button>
            {/if}
          </div>

          <div class="setting-item">
            <div class="setting-info">
              <strong>Windows Explorer Context Menu</strong>
              <span>Adds "Send with CrossDeck" right-click option to files and folders in Explorer.</span>
            </div>
            <button
              type="button"
              class="toggle-btn"
              class:active={explorerIntegration}
              onclick={() => toggleExplorerIntegration(!explorerIntegration)}
            >
              {explorerIntegration ? 'Enabled' : 'Disabled'}
            </button>
          </div>
        </div>
      </section>

      <!-- Transfer History List -->
      <section class="device-section">
        <div class="section-heading">
          <div>
            <h2>Transfer History</h2>
            <p>Persistent encrypted SQLite transfer registry with completion verification.</p>
          </div>
        </div>

        {#if transferHistory.length === 0}
          <EmptyState
            icon={FolderSync}
            title="No transfers yet"
            description="Transfers will appear here with progress, verification hashes, and timestamps."
          />
        {:else}
          <div class="history-list">
            {#each transferHistory as item (item.transfer_id)}
              <div class="history-item">
                <div class="item-icon-col">
                  <span class="direction-badge {item.direction}">
                    {item.direction === 'outgoing' ? '↑' : '↓'}
                  </span>
                </div>
                <div class="item-info-col">
                  <strong>{item.title}</strong>
                  <div class="item-meta">
                    <span>{formatBytes(item.total_bytes)}</span>
                    <span>·</span>
                    <span class="status-text {item.state}">{item.state}</span>
                    <span>·</span>
                    <span>{new Date(item.created_at * 1000).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })}</span>
                  </div>
                </div>
                <div class="item-actions-col">
                  {#if item.state === 'completed' && item.save_path}
                    <button type="button" class="mini-btn" onclick={() => openFile(item.save_path!)}>
                      Open
                    </button>
                    <button type="button" class="mini-btn secondary" onclick={() => showInFolder(item.save_path!)}>
                      Show
                    </button>
                  {/if}
                </div>
              </div>
            {/each}
          </div>
        {/if}
      </section>

    <!-- SCREEN 3: DEVICES & PAIRING (M1) -->
    {:else if page === 'Devices'}
      <section class="page-head">
        <p class="kicker">MILESTONE 1</p>
        <h1>Device Pairing</h1>
        <p>Bilateral confirmation. Devices connect automatically over encrypted local transport.</p>
      </section>

      <!-- Active Pairing Challenge Banner -->
      {#if snapshot?.pairing}
        <section class="verify-panel" aria-labelledby="verify-title">
          <div class="verify-head">
            <div>
              <p class="kicker">SECURITY VERIFICATION</p>
              <h2 id="verify-title">Compare 6-Digit Code</h2>
            </div>
            <span class="expires">Expires in {snapshot.pairing.expires_in_seconds}s</span>
          </div>
          <p>
            Verify this code with <strong>{snapshot.pairing.name}</strong>. Both screens must display the exact same digits derived from the TLS 1.3 exporter.
          </p>
          <div class="code" aria-label={`Verification code ${snapshot.pairing.code}`}>
            {snapshot.pairing.code.split('').join(' ')}
          </div>
          <div class="warning">
            <strong>Security Notice:</strong>
            <span>Never confirm a code you cannot see directly on the other device's screen.</span>
          </div>
          <div class="verify-actions">
            <button
              type="button"
              class="secondary"
              disabled={busy}
              onclick={() => command({ action: 'reject', id: snapshot!.pairing!.id })}
            >
              Reject
            </button>
            <button
              type="button"
              class="primary"
              disabled={busy}
              onclick={() => command({ action: 'confirm', id: snapshot!.pairing!.id })}
            >
              Codes match · Confirm
            </button>
          </div>
        </section>
      {/if}

      <!-- Paired Devices List -->
      <section class="device-section" aria-labelledby="paired-title">
        <div class="section-heading">
          <div>
            <h2 id="paired-title">Paired Devices</h2>
            <p>Trusted devices retain bilateral authentication keys and reconnect with zero taps.</p>
          </div>
          <button
            type="button"
            class="discover"
            disabled={busy || loading}
            onclick={() => command({ action: 'discover' })}
          >
            <RotateCcw size={14} /> Find nearby
          </button>
        </div>

        {#if loading}
          <div class="empty">
            <span class="spinner" aria-hidden="true"></span>
            <div>
              <strong>Loading device status…</strong>
              <p>Communicating with CrossDeck session service.</p>
            </div>
          </div>
        {:else if snapshot && snapshot.devices.filter(d => d.trusted).length > 0}
          <div class="device-list">
            {#each snapshot.devices.filter(d => d.trusted) as device}
              <article class="device-row">
                <div class="device-glyph" aria-hidden="true">📱</div>
                <div class="device-info">
                  <strong>{device.name}</strong>
                  <span>{device.address || 'LAN IPv4 · Authenticated'}</span>
                </div>
                <span class="device-state" class:online={device.state === 'Connected'}>
                  <i class="dot" style="display:inline-block; width:8px; height:8px; border-radius:50%; background: {device.state === 'Connected' ? '#10b981' : '#8a93a5'}; margin-right:4px;"></i>
                  {device.state === 'Connected' ? 'Connected' : 'Offline'}
                </span>
                <button
                  type="button"
                  class="revoke"
                  disabled={busy}
                  onclick={() => revoking = device}
                >
                  Revoke
                </button>
              </article>
            {/each}
          </div>
        {:else}
          <EmptyState
            title="No paired devices yet"
            description="Open CrossDeck on your Android phone and click Find nearby to begin pairing."
            icon={Laptop}
          />
        {/if}
      </section>

      <!-- Nearby Devices Found -->
      {#if snapshot && snapshot.devices.some(d => !d.trusted)}
        <section class="nearby" aria-labelledby="nearby-title">
          <div class="section-heading">
            <div>
              <h2 id="nearby-title">Discovered Nearby</h2>
              <p>Devices currently broadcasting pairing beacons on your local subnet.</p>
            </div>
          </div>
          <div class="device-list">
            {#each snapshot.devices.filter(d => !d.trusted) as device}
              <article class="device-row">
                <div class="device-glyph" aria-hidden="true">📱</div>
                <div class="device-info">
                  <strong>{device.name}</strong>
                  <span>{device.address || 'Available on local network'}</span>
                </div>
                <span class="device-state">Ready to pair</span>
                <button
                  type="button"
                  class="primary small"
                  disabled={busy}
                  onclick={() => command({ action: 'pair', id: device.id })}
                >
                  Pair Device
                </button>
              </article>
            {/each}
          </div>
        </section>
      {/if}

      <!-- Connect by IP Address -->
      <section class="manual">
        <div>
          <h2>Connect by IP Address</h2>
          <p>Manual address entry for isolated subnets or direct connections.</p>
        </div>
        <form onsubmit={(e) => { e.preventDefault(); if (address.trim()) command({ action: 'connect', address: address.trim() }); }}>
          <label class="sr-only" for="address">Device IP address</label>
          <input
            id="address"
            bind:value={address}
            placeholder="192.168.1.50:45455"
            autocomplete="off"
          />
          <button type="submit" class="secondary" disabled={busy || !address.trim()}>
            Connect
          </button>
        </form>
      </section>

    <!-- SCREEN 4: DECK SCAFFOLD -->
    {:else if page === 'Deck'}
      <section class="page-head">
        <p class="kicker">CROSSDECK FOUNDATION</p>
        <h1>Macro Pad & Deck</h1>
        <p>Tactile action pads and programmable control dials for PC automation.</p>
      </section>

      <div class="notice" style="border-color: color-mix(in srgb, var(--accent) 30%, var(--line));">
        <span aria-hidden="true" style="background: var(--accent);"><Info size={16} /></span>
        <div>
          <strong>Deck Interaction Specification</strong>
          <p>This layout establishes the tactile visual grammar: spring press animations, high-contrast action iconography, and thumb reachability.</p>
        </div>
      </div>

      <section class="device-section">
        <div class="section-heading">
          <div>
            <h2>Interactive Pad Grid</h2>
            <p>Tap any macro action to preview tactile spring feedback.</p>
          </div>
        </div>

        <div class="deck-grid">
          <button type="button" class="deck-pad-key">
            <Copy size={24} color="var(--accent)" />
            <span class="deck-key-label">Paste Latest</span>
            <span class="deck-key-sub">Clipboard #1</span>
          </button>
          <button type="button" class="deck-pad-key">
            <MonitorPlay size={24} color="var(--accent)" />
            <span class="deck-key-label">Media Play</span>
            <span class="deck-key-sub">Toggle</span>
          </button>
          <button type="button" class="deck-pad-key">
            <Bell size={24} color="var(--accent)" />
            <span class="deck-key-label">Mute Audio</span>
            <span class="deck-key-sub">System</span>
          </button>
          <button type="button" class="deck-pad-key">
            <Lock size={24} color="var(--accent)" />
            <span class="deck-key-label">Lock PC</span>
            <span class="deck-key-sub">Win+L</span>
          </button>
        </div>
      </section>

    <!-- SCREEN 5: SETTINGS -->
    {:else if page === 'Settings'}
      <section class="page-head">
        <p class="kicker">PREFERENCES</p>
        <h1>Settings</h1>
        <p>Configure appearance, themes, startup behavior, and privacy rules.</p>
      </section>

      <div style="margin-bottom: 20px;">
        <SearchInput
          bind:value={settingsQuery}
          placeholder="Filter settings…"
        />
      </div>

      <!-- Appearance Panel -->
      <section class="settings-panel">
        <h2>Appearance & Theme</h2>
        <p>Customize the visual styling for CrossDeck across all windows.</p>

        <div class="setting-row">
          <div class="setting-info">
            <strong>Color Theme</strong>
            <span>Select light, dark, system-follow, or true AMOLED black.</span>
          </div>
          <select id="appearance" bind:value={theme} aria-label="Color theme">
            <option value="system">System (Automatic)</option>
            <option value="light">Light Surface</option>
            <option value="dark">Dark Obsidian</option>
            <option value="amoled">AMOLED Pitch Black</option>
          </select>
        </div>

        <div class="setting-row">
          <div class="setting-info">
            <strong>Accent Color Palette</strong>
            <span>Choose from 8 curated, WCAG AA compliant accent colors.</span>
          </div>
          <AccentPicker
            bind:selectedAccent
            onselect={(color) => selectedAccent = color}
          />
        </div>

        <div class="setting-row">
          <div class="setting-info">
            <strong>Glass Transparency</strong>
            <span>Disable frosted glass blur for solid, low-power surfaces.</span>
          </div>
          <button
            type="button"
            class="secondary"
            aria-pressed={solid}
            onclick={() => solid = !solid}
          >
            {solid ? 'Solid mode (Active)' : 'Glass mode (Active)'}
          </button>
        </div>
      </section>

      <!-- System Integration Panel -->
      <section class="settings-panel">
        <h2>System Integration</h2>
        <p>Background execution and automatic startup preferences.</p>

        <div class="setting-row">
          <div class="setting-info">
            <strong>Launch on Windows Sign-in</strong>
            <span>Start CrossDeck in system tray when signing into Windows.</span>
          </div>
          <button
            type="button"
            class={autostart ? 'primary' : 'secondary'}
            aria-pressed={autostart}
            onclick={toggleAutostart}
          >
            {autostart ? 'Enabled' : 'Enable'}
          </button>
        </div>
      </section>

      <!-- Privacy & Security Panel -->
      <section class="settings-panel">
        <h2>Privacy & Sensitive Content</h2>
        <p>Hardware and clipboard privacy filters.</p>

        <div class="setting-row">
          <div class="setting-info">
            <strong>Payment Card Filter (Luhn Algorithm)</strong>
            <span>Automatically detects and excludes credit card numbers from sync.</span>
          </div>
          <span class="badge status-badge" style="color: #10b981; font-weight: 600;">Always Active</span>
        </div>

        <div class="setting-row">
          <div class="setting-info">
            <strong>Windows Privacy Flag Filter</strong>
            <span>Respects CanIncludeInClipboardHistory and password manager flags.</span>
          </div>
          <span class="badge status-badge" style="color: #10b981; font-weight: 600;">Always Active</span>
        </div>
      </section>

      <!-- Device Information -->
      <section class="settings-panel">
        <h2>Device Information</h2>
        <p>Identifiers and network discovery telemetry.</p>
        <div class="setting-row">
          <div class="setting-info">
            <strong>Device Name</strong>
            <span>{snapshot?.name ?? 'Windows Host'}</span>
          </div>
          <span style="font-family: monospace; font-size: 12px; color: var(--muted);">{snapshot?.device_id?.slice(0, 16)}…</span>
        </div>
        <div class="setting-row">
          <div class="setting-info">
            <strong>Local Addresses</strong>
            <span>{snapshot?.local_addresses?.join(', ') || 'Discovering…'}</span>
          </div>
        </div>
      </section>
    {/if}

    <!-- Footer -->
    <footer>
      <span>CrossDeck keeps trust and clipboard data strictly on your devices.</span>
      <span>{snapshot?.name ?? 'Local Host'} · v3.0.0</span>
    </footer>
  </main>
</div>

<!-- Modal 1: Revoke Confirmation -->
<Modal
  open={revoking !== null}
  title={`Revoke ${revoking?.name ?? 'Device'}?`}
  description="This will remove this device's trusted cryptographic key and terminate the active connection."
  onclose={() => revoking = null}
>
  {#snippet actions()}
    <button type="button" class="secondary" onclick={() => revoking = null}>
      Cancel
    </button>
    <button
      type="button"
      class="danger"
      onclick={() => {
        const id = revoking!.id;
        revoking = null;
        void command({ action: 'revoke', id });
      }}
    >
      Revoke Trust
    </button>
  {/snippet}
</Modal>

<!-- Modal 2: Clear Unpinned Confirmation -->
<Modal
  open={confirmClearOpen}
  title="Clear Unpinned History?"
  description="All unpinned clipboard items will be permanently erased from the local encrypted database. Pinned clips are retained."
  onclose={() => confirmClearOpen = false}
>
  {#snippet actions()}
    <button type="button" class="secondary" onclick={() => confirmClearOpen = false}>
      Keep History
    </button>
    <button type="button" class="danger" onclick={clearClipHistory}>
      Clear History
    </button>
  {/snippet}
</Modal>

<!-- Modal 3: Clip Inspection Modal -->
<Modal
  open={inspectClip !== null}
  title={`Inspect ${inspectClip?.kind ?? 'Clip'}`}
  description={inspectClip ? `Created on ${new Date(inspectClip.created_at_ms).toLocaleString()} · ${inspectClip.byte_size} bytes` : ''}
  onclose={() => inspectClip = null}
>
  {#if inspectClip}
    <div style="max-height: 320px; overflow-y: auto; padding: 14px; background: var(--soft); border-radius: var(--radius-sm); border: 1px solid var(--line); font-family: monospace; font-size: 13px; line-height: 1.5; white-space: pre-wrap; word-break: break-all;">
      {inspectClip.preview}
    </div>
  {/if}

  {#snippet actions()}
    {#if inspectClip}
      <button
        type="button"
        class="secondary"
        onclick={() => { if (inspectClip) pinClip(inspectClip.id, !inspectClip.pinned); }}
      >
        <Pin size={13} style="margin-right: 4px;" />
        {inspectClip.pinned ? 'Unpin' : 'Pin'}
      </button>

      <button
        type="button"
        class="danger"
        onclick={() => { if (inspectClip) deleteClip(inspectClip.id); }}
      >
        <Trash2 size={13} style="margin-right: 4px;" />
        Delete
      </button>

      <button
        type="button"
        class="primary"
        onclick={() => { if (inspectClip) copyClip(inspectClip.id); }}
      >
        <Copy size={13} style="margin-right: 4px;" />
        Copy to Clipboard
      </button>
    {/if}
  {/snippet}
</Modal>
