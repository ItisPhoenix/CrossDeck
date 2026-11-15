<script lang="ts">
  import type { Component } from 'svelte';
  import { ChevronRight } from '@lucide/svelte';

  interface Props {
    title: string;
    kicker?: string;
    status: string;
    description?: string;
    icon: Component;
    badge?: string;
    actionLabel?: string;
    disabled?: boolean;
    active?: boolean;
    onclick?: () => void;
  }

  let {
    title,
    kicker = '',
    status,
    description = '',
    icon: IconComponent,
    badge = '',
    actionLabel = 'Open',
    disabled = false,
    active = false,
    onclick = () => {},
  }: Props = $props();
</script>

<button
  type="button"
  class="live-tile"
  class:disabled
  class:active
  {disabled}
  {onclick}
  aria-label={`${title} - ${status}`}
>
  <div class="tile-header">
    <div class="icon-bubble" class:active-bubble={active}>
      <IconComponent size={22} />
    </div>
    <div class="tile-badges">
      {#if badge}
        <span class="badge status-badge">{badge}</span>
      {/if}
      <span class="badge action-badge">
        {actionLabel}
        <ChevronRight size={12} />
      </span>
    </div>
  </div>

  <div class="tile-body">
    {#if kicker}
      <p class="kicker">{kicker}</p>
    {/if}
    <h3 class="tile-title">{title}</h3>
    <p class="tile-status">{status}</p>
    {#if description}
      <p class="tile-desc">{description}</p>
    {/if}
  </div>
</button>

<style>
  .live-tile {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    padding: 20px;
    min-height: 150px;
    border: 1px solid var(--line);
    border-radius: var(--radius-card, 20px);
    background: var(--glass);
    backdrop-filter: blur(20px) saturate(135%);
    -webkit-backdrop-filter: blur(20px) saturate(135%);
    color: var(--text);
    text-align: left;
    cursor: pointer;
    transition: all 0.18s cubic-bezier(0.16, 1, 0.3, 1);
    box-shadow: 0 4px 16px rgba(0, 0, 0, 0.04);
    position: relative;
    overflow: hidden;
  }

  .live-tile::before {
    content: '';
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    height: 1px;
    background: linear-gradient(90deg, rgba(255, 255, 255, 0.25), transparent);
    opacity: 0.6;
  }

  .live-tile:hover:not(.disabled) {
    transform: translateY(-2px);
    border-color: color-mix(in srgb, var(--accent) 45%, var(--line));
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.08);
  }

  .live-tile:active:not(.disabled) {
    transform: scale(0.98);
  }

  .live-tile.disabled {
    cursor: default;
    opacity: 0.8;
  }

  .tile-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    width: 100%;
  }

  .icon-bubble {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    border-radius: 14px;
    background: var(--soft);
    color: var(--accent);
    border: 1px solid var(--line);
    transition: all 0.2s ease;
  }

  .active-bubble {
    background: color-mix(in srgb, var(--accent) 20%, var(--soft));
    color: var(--accent);
  }

  .tile-badges {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .badge {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 4px 10px;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 600;
  }

  .status-badge {
    background: var(--soft);
    border: 1px solid var(--line);
    color: var(--muted);
  }

  .action-badge {
    background: transparent;
    color: var(--accent);
    opacity: 0.8;
  }

  .live-tile:hover .action-badge {
    opacity: 1;
    transform: translateX(2px);
    transition: all 0.15s ease;
  }

  .tile-body {
    margin-top: 14px;
  }

  .kicker {
    margin: 0 0 4px;
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 1.2px;
    color: var(--accent);
    text-transform: uppercase;
  }

  .tile-title {
    margin: 0;
    font-size: 17px;
    font-weight: 650;
    letter-spacing: -0.3px;
    color: var(--text);
  }

  .tile-status {
    margin: 4px 0 0;
    font-size: 13px;
    color: var(--muted);
    font-weight: 500;
  }

  .tile-desc {
    margin: 6px 0 0;
    font-size: 11px;
    color: var(--muted);
    opacity: 0.85;
    line-height: 1.4;
  }

  @media (prefers-reduced-motion: reduce) {
    .live-tile, .live-tile:hover, .live-tile:active {
      transform: none !important;
      transition: none !important;
    }
  }
</style>
