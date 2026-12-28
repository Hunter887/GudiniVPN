<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { isTauriRuntime } from '../lib/api';

  let { version }: { version: string } = $props();
  type Offer = { version: string; size: number; portable: boolean };
  let modal: HTMLDialogElement;
  let offer = $state<Offer | null>(null);
  let progress = $state(0);
  let speed = $state<number | null>(null);
  const decimal = new Intl.NumberFormat('ru-RU', { maximumFractionDigits: 1 });
  function formatRate(bytes: number) {
    if (bytes >= 1048576) return decimal.format(bytes / 1048576) + ' МБ/с';
    if (bytes >= 1024) return decimal.format(bytes / 1024) + ' КБ/с';
    return bytes + ' Б/с';
  }
  let busy = $state(false);
  let checking = $state(false);
  let manual = false;
  let error = $state('');

  async function check(requested: boolean) {
    if (busy) return;
    if (requested) {
      manual = true;
      modal.showModal();
    }
    if (checking) return;
    checking = true;
    error = '';
    offer = null;
    try {
      if (isTauriRuntime()) offer = await invoke<Offer | null>('check_app_update', { manual: requested });
      if (offer && modal?.isConnected) modal.showModal();
    } catch (e) {
      if (manual) error = String(e);
    } finally {
      checking = false;
      manual = false;
    }
  }

  async function install() {
    if (!offer || busy) return;
    busy = true;
    progress = 0;
    speed = null;
    error = '';
    let stop: (() => void) | undefined;
    try {
      stop = await listen<{ percent: number; bytes_per_second: number }>('update-progress', ({ payload }) => {
        progress = payload.percent;
        speed = payload.bytes_per_second;
      });
      await invoke('install_app_update', { version: offer.version });
    } catch (e) {
      busy = false;
      error = String(e);
    } finally {
      stop?.();
    }
  }

  onMount(() => {
    const timer = setTimeout(() => void check(false), 1800);
    const request = () => { clearTimeout(timer); void check(true); };
    window.addEventListener('gudini-check-update', request);
    return () => {
      clearTimeout(timer);
      window.removeEventListener('gudini-check-update', request);
    };
  });
</script>

<dialog bind:this={modal} aria-labelledby="update-heading" oncancel={(e) => { if (busy) e.preventDefault(); }}>
  <div class="flex items-center gap-3">
    <span class="badge" aria-hidden="true">
      <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3v12m-5-5 5 5 5-5M4 16v4h16v-4"/></svg>
    </span>
    <div>
      <h2 id="update-heading" class="font-display text-[15px] font-semibold">
        {error ? 'Обновление не завершено' : checking ? 'Проверяем обновления…' : busy ? (progress === 100 ? 'Подготовка установки…' : 'Загружаем обновление') : offer ? 'Доступно обновление' : 'У вас последняя версия'}
      </h2>
      <p class="meta mt-1 text-[12px]">
        <span>Gudini {version}{#if offer} → {offer.version}{/if}</span>
        {#if offer}
          <span>· {decimal.format(offer.size / 1048576)} МБ</span>
          {#if busy && progress < 100}
            <strong>↓ {speed === null ? '…' : formatRate(speed)}</strong>
          {/if}
        {/if}
      </p>
    </div>
  </div>
  {#if error}
    <p role="alert" class="mt-4 text-[13px]">{error}</p>
  {:else if busy}
    <div class="mt-4 flex items-center gap-3 text-xs">
      <progress value={progress} max="100" aria-label="Загрузка"></progress>{progress}%
    </div>
  {:else if offer}
    <p class="mt-4 text-[13px] leading-relaxed">
      После загрузки Gudini отключит VPN, установит обновление и перезапустится.
      {#if !offer.portable}Windows запросит разрешение на установку.{/if}
    </p>
  {/if}
  {#if !busy}
    <div class="mt-5 flex justify-end gap-2">
      <button onclick={() => modal.close()}>{offer && !error ? 'Позже' : 'Закрыть'}</button>
      {#if error}
        <button class="primary" onclick={() => check(true)}>Проверить ещё раз</button>
      {:else if offer}
        <button class="primary" onclick={install}>Обновить</button>
      {/if}
    </div>
  {/if}
</dialog>

<style>
  dialog { margin: auto; width: min(420px, 94vw); border-radius: 22px; background: var(--surface-elevated); color: var(--text-primary); padding: 21px; border: 1px solid var(--surface-hairline); box-shadow: 0 20px 60px #0005; }
  dialog::backdrop { background: #07041299; }
  .badge { display: grid; place-items: center; flex: none; width: 42px; height: 42px; border-radius: 14px; color: var(--accent-strong); background: var(--surface-hover); }
  p { color: var(--text-secondary); overflow-wrap: anywhere; }
  .meta { display: flex; flex-wrap: wrap; gap: 2px 6px; font-variant-numeric: tabular-nums; }
  .meta > * { white-space: nowrap; }
  .meta strong { color: var(--accent-strong); }
  progress { flex: 1; min-width: 0; height: 7px; appearance: none; border-radius: 6px; overflow: hidden; }
  progress::-webkit-progress-bar { background: var(--surface-hairline); }
  progress::-webkit-progress-value { background: var(--accent-strong); border-radius: 6px; }
  button { padding: 9px 14px; border-radius: 12px; font-size: 13px; font-weight: 600; background: var(--surface-hover); }
  button:hover { filter: brightness(1.15); }
  .primary { background: var(--accent-strong); color: var(--surface-bg); }
</style>
