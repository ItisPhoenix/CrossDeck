<script lang="ts">
  import { Check } from '@lucide/svelte';

  interface Props {
    selectedAccent: string;
    onselect: (accent: string) => void;
  }

  let { selectedAccent = $bindable('#4568DC'), onselect }: Props = $props();

  const palette = [
    { name: 'CrossDeck Blue', hex: '#4568DC' },
    { name: 'Electric Cyan', hex: '#00A3FF' },
    { name: 'Emerald Teal', hex: '#10B981' },
    { name: 'Sky Blue', hex: '#0284C7' },
    { name: 'Royal Violet', hex: '#8B5CF6' },
    { name: 'Sunset Ember', hex: '#F97316' },
    { name: 'Vivid Rose', hex: '#F43F5E' },
    { name: 'Solar Amber', hex: '#D97706' },
  ];
</script>

<div class="accent-picker" role="radiogroup" aria-label="Accent color">
  {#each palette as item}
    <button
      type="button"
      class="swatch"
      class:active={selectedAccent.toLowerCase() === item.hex.toLowerCase()}
      style:--swatch={item.hex}
      onclick={() => { selectedAccent = item.hex; onselect(item.hex); }}
      role="radio"
      aria-checked={selectedAccent.toLowerCase() === item.hex.toLowerCase()}
      title={item.name}
      aria-label={item.name}
    >
      {#if selectedAccent.toLowerCase() === item.hex.toLowerCase()}
        <Check size={14} color="#ffffff" strokeWidth={3} />
      {/if}
    </button>
  {/each}
</div>

<style>
  .accent-picker {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
    padding: 6px 0;
  }

  .swatch {
    position: relative;
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: 50%;
    border: 2px solid transparent;
    background: var(--swatch);
    cursor: pointer;
    box-shadow: 0 2px 6px rgba(0, 0, 0, 0.15);
    transition: all 0.18s cubic-bezier(0.16, 1, 0.3, 1);
  }

  .swatch:hover {
    transform: scale(1.12);
  }

  .swatch:active {
    transform: scale(0.95);
  }

  .swatch.active {
    border-color: #ffffff;
    outline: 2px solid var(--swatch);
    outline-offset: 2px;
    box-shadow: 0 0 12px color-mix(in srgb, var(--swatch) 60%, transparent);
  }

  @media (prefers-reduced-motion: reduce) {
    .swatch:hover, .swatch:active {
      transform: none !important;
    }
  }
</style>
