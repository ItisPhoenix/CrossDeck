<script lang="ts">
  import type { Component } from 'svelte';

  interface Props {
    title: string;
    description: string;
    icon?: Component;
    actionLabel?: string;
    onaction?: () => void;
  }

  let { title, description, icon: IconComponent, actionLabel = '', onaction }: Props = $props();
</script>

<div class="empty-state">
  <div class="icon-frame">
    {#if IconComponent}
      <IconComponent size={28} />
    {:else}
      <span class="default-glyph">◇</span>
    {/if}
  </div>
  <h3 class="empty-title">{title}</h3>
  <p class="empty-desc">{description}</p>
  {#if actionLabel && onaction}
    <button type="button" class="empty-action" onclick={onaction}>
      {actionLabel}
    </button>
  {/if}
</div>

<style>
  .empty-state {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    padding: 48px 24px;
    text-align: center;
    border: 1px dashed var(--line);
    border-radius: var(--radius-card, 20px);
    background: var(--soft);
    margin: 16px 0;
  }

  .icon-frame {
    display: grid;
    place-items: center;
    width: 56px;
    height: 56px;
    border-radius: 18px;
    background: color-mix(in srgb, var(--accent) 12%, transparent);
    color: var(--accent);
    margin-bottom: 16px;
    border: 1px solid var(--line);
  }

  .default-glyph {
    font-size: 26px;
  }

  .empty-title {
    margin: 0;
    font-size: 16px;
    font-weight: 650;
    color: var(--text);
  }

  .empty-desc {
    margin: 6px 0 0;
    font-size: 13px;
    color: var(--muted);
    max-width: 380px;
    line-height: 1.45;
  }

  .empty-action {
    margin-top: 18px;
    padding: 8px 16px;
    border-radius: 10px;
    border: 1px solid var(--line);
    background: var(--glass);
    color: var(--text);
    font-size: 13px;
    font-weight: 600;
    cursor: pointer;
    transition: all 0.15s ease;
  }

  .empty-action:hover {
    border-color: var(--accent);
    color: var(--accent);
  }
</style>
