<script lang="ts">
  interface Props {
    state?: string;
    peerName?: string | null;
    peerAddress?: string | null;
    loading?: boolean;
  }

  let { state = 'Unpaired', peerName = null, peerAddress = null, loading = false }: Props = $props();

  const stateLabels: Record<string, string> = {
    Unpaired: 'Not paired',
    TrustedOffline: 'Paired · offline',
    Discovering: 'Looking nearby',
    Connecting: 'Reconnecting',
    Pairing: 'Verify both screens',
    Connected: 'Connected',
    Degraded: 'Needs attention',
  };

  let isConnected = $derived(state === 'Connected');
  let isPending = $derived(state === 'Discovering' || state === 'Pairing' || state === 'Connecting');
  let label = $derived(loading ? 'Starting…' : (stateLabels[state] ?? state));
</script>

<div
  class="connection-pill"
  class:connected={isConnected}
  class:pending={isPending}
  role="status"
  aria-live="polite"
  title={peerAddress ? `${peerName ?? 'Device'} (${peerAddress})` : label}
>
  <span class="status-indicator">
    <i class="dot"></i>
    {#if isConnected || isPending}
      <span class="pulse"></span>
    {/if}
  </span>
  <span class="label">
    {#if isConnected && peerName}
      <strong>{peerName}</strong> · Connected
    {:else}
      {label}
    {/if}
  </span>
</div>

<style>
  .connection-pill {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 6px 14px;
    border: 1px solid var(--line);
    border-radius: 999px;
    background: var(--soft);
    font-size: 12px;
    font-weight: 550;
    color: var(--text);
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.05);
    transition: all 0.2s cubic-bezier(0.16, 1, 0.3, 1);
    user-select: none;
  }

  .status-indicator {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 8px;
    height: 8px;
  }

  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: #8a93a5;
    transition: background 0.3s ease;
  }

  .connected .dot {
    background: #10b981;
  }

  .pending .dot {
    background: #f59e0b;
  }

  .pulse {
    position: absolute;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    opacity: 0.6;
    animation: ping 2s cubic-bezier(0, 0, 0.2, 1) infinite;
  }

  .connected .pulse {
    background: #10b981;
  }

  .pending .pulse {
    background: #f59e0b;
  }

  @keyframes ping {
    75%, 100% {
      transform: scale(2);
      opacity: 0;
    }
  }

  .label strong {
    font-weight: 650;
  }

  @media (prefers-reduced-motion: reduce) {
    .pulse {
      display: none;
    }
  }
</style>
