<script lang="ts">
  import { Search, X } from '@lucide/svelte';

  interface Props {
    value: string;
    placeholder?: string;
    onchange?: (val: string) => void;
  }

  let { value = $bindable(''), placeholder = 'Search…', onchange }: Props = $props();

  function handleInput(e: Event) {
    const target = e.target as HTMLInputElement;
    value = target.value;
    if (onchange) onchange(value);
  }

  function handleClear() {
    value = '';
    if (onchange) onchange('');
  }
</script>

<div class="search-input-wrapper">
  <span class="search-icon" aria-hidden="true">
    <Search size={15} />
  </span>
  <input
    type="text"
    {value}
    {placeholder}
    oninput={handleInput}
    class="search-input"
    aria-label={placeholder}
  />
  {#if value}
    <button type="button" class="clear-btn" onclick={handleClear} aria-label="Clear search">
      <X size={13} />
    </button>
  {/if}
</div>

<style>
  .search-input-wrapper {
    position: relative;
    display: inline-flex;
    align-items: center;
    width: 100%;
    max-width: 340px;
  }

  .search-icon {
    position: absolute;
    left: 12px;
    color: var(--muted);
    pointer-events: none;
    display: grid;
    place-items: center;
  }

  .search-input {
    width: 100%;
    height: 38px;
    padding: 0 34px 0 36px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm, 10px);
    background: var(--soft);
    color: var(--text);
    font-size: 13px;
    transition: all 0.18s ease;
  }

  .search-input:focus {
    border-color: var(--accent);
    outline: none;
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent) 20%, transparent);
  }

  .search-input::placeholder {
    color: var(--muted);
    opacity: 0.7;
  }

  .clear-btn {
    position: absolute;
    right: 8px;
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    border: none;
    background: color-mix(in srgb, var(--muted) 20%, transparent);
    color: var(--text);
    cursor: pointer;
    transition: all 0.15s ease;
  }

  .clear-btn:hover {
    background: color-mix(in srgb, var(--muted) 40%, transparent);
  }
</style>
