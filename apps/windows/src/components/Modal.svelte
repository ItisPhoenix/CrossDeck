<script lang="ts">
  import { onMount } from 'svelte';
  import type { Snippet } from 'svelte';
  import { X } from '@lucide/svelte';

  interface Props {
    open: boolean;
    title: string;
    description?: string;
    onclose: () => void;
    children?: Snippet;
    actions?: Snippet;
  }

  let { open = $bindable(false), title, description = '', onclose, children, actions }: Props = $props();

  let dialogEl = $state<HTMLDialogElement | null>(null);

  $effect(() => {
    if (dialogEl) {
      if (open && !dialogEl.open) {
        dialogEl.showModal();
      } else if (!open && dialogEl.open) {
        dialogEl.close();
      }
    }
  });

  function handleCancel(e: Event) {
    e.preventDefault();
    open = false;
    onclose();
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<dialog
  bind:this={dialogEl}
  oncancel={handleCancel}
  onclick={(e) => { if (e.target === dialogEl) { open = false; onclose(); } }}
  aria-labelledby="modal-title"
  aria-describedby={description ? 'modal-desc' : undefined}
>
  <div class="modal-card">
    <div class="modal-header">
      <div>
        <h2 id="modal-title" class="modal-title">{title}</h2>
        {#if description}
          <p id="modal-desc" class="modal-desc">{description}</p>
        {/if}
      </div>
      <button type="button" class="close-btn" onclick={() => { open = false; onclose(); }} aria-label="Close dialog">
        <X size={16} />
      </button>
    </div>

    {#if children}
      <div class="modal-content">
        {@render children()}
      </div>
    {/if}

    {#if actions}
      <div class="modal-actions">
        {@render actions()}
      </div>
    {/if}
  </div>
</dialog>

<style>
  dialog {
    margin: auto;
    padding: 0;
    border: 0;
    background: transparent;
    max-width: min(520px, calc(100vw - 32px));
    width: 100%;
    overflow: visible;
  }

  dialog::backdrop {
    background: rgba(7, 16, 31, 0.65);
    backdrop-filter: blur(8px);
    -webkit-backdrop-filter: blur(8px);
  }

  .modal-card {
    padding: 24px 28px;
    border: 1px solid var(--line);
    border-radius: var(--radius-surface, 28px);
    background: var(--surface);
    color: var(--text);
    box-shadow: 0 24px 64px rgba(0, 0, 0, 0.28);
    position: relative;
    overflow: hidden;
  }

  .modal-card::before {
    content: '';
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    height: 1px;
    background: linear-gradient(90deg, rgba(255, 255, 255, 0.2), transparent);
  }

  .modal-header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
  }

  .modal-title {
    margin: 0;
    font-size: 19px;
    font-weight: 650;
    letter-spacing: -0.4px;
    color: var(--text);
  }

  .modal-desc {
    margin: 6px 0 0;
    font-size: 13px;
    color: var(--muted);
    line-height: 1.45;
  }

  .close-btn {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: 50%;
    border: 1px solid var(--line);
    background: var(--soft);
    color: var(--muted);
    cursor: pointer;
    flex-shrink: 0;
    transition: all 0.15s ease;
  }

  .close-btn:hover {
    color: var(--text);
    border-color: var(--text);
  }

  .modal-content {
    margin-top: 18px;
  }

  .modal-actions {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 10px;
    margin-top: 24px;
    padding-top: 16px;
    border-top: 1px solid var(--line);
  }
</style>
