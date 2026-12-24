<script lang="ts">
  import { cubicOut } from 'svelte/easing';
  import { fade, scale } from 'svelte/transition';
  import { api } from '../lib/api';

  interface Props {
    title: string;
    payload: string;
    animate: boolean;
    onClose: () => void;
  }

  let { title, payload, animate, onClose }: Props = $props();

  let svg = $state<string | null>(null);
  let error = $state<string | null>(null);
  let copied = $state(false);

  $effect(() => {
    let alive = true;
    svg = null;
    error = null;
    void api
      .generateQrSvg(payload)
      .then((res) => {
        if (alive) svg = res;
      })
      .catch((err) => {
        if (alive) error = err instanceof Error ? err.message : String(err);
      });
    return () => {
      alive = false;
    };
  });

  function copyPayload() {
    void navigator.clipboard?.writeText(payload);
    copied = true;
    setTimeout(() => (copied = false), 1600);
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') onClose();
  }
</script>

<svelte:window onkeydown={handleKeydown} />

<div
  transition:fade={{ duration: animate ? 160 : 0 }}
  class="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-md"
  role="dialog"
  aria-modal="true"
  aria-label={title}
>
  <button
    type="button"
    class="absolute inset-0 cursor-default"
    onclick={onClose}
    aria-label="Закрыть модальное окно"
  ></button>

  <div
    transition:scale={{ start: 0.94, duration: animate ? 200 : 0, easing: cubicOut }}
    class="glass-surface relative z-10 flex w-full max-w-[300px] flex-col items-center gap-3.5 rounded-[24px] p-5"
    style:background="linear-gradient(160deg, rgba(22, 18, 36, 0.96), rgba(12, 10, 20, 0.98))"
    style:border="1px solid var(--accent-border)"
  >
    <div class="flex w-full items-center justify-between gap-2">
      <div class="min-w-0">
        <span class="micro-label block" style:color="var(--accent-strong)">QR-шеринг</span>
        <h2 class="font-display truncate pt-1 text-sm font-bold text-white">{title}</h2>
      </div>
      <button
        type="button"
        onclick={onClose}
        class="flex h-7 w-7 cursor-pointer items-center justify-center rounded-full bg-white/[0.06] text-base text-white/70 transition hover:bg-white/[0.14] hover:text-white"
        aria-label="Закрыть"
      >
        ×
      </button>
    </div>

    <div
      class="flex h-[204px] w-[204px] items-center justify-center rounded-[20px] bg-white p-3 text-[#120d1d] shadow-[0_12px_32px_rgba(0,0,0,0.45)]"
    >
      {#if svg}
        <div class="h-full w-full [&>svg]:h-full [&>svg]:w-full">
          {@html svg}
        </div>
      {:else if error}
        <p class="px-3 text-center text-xs text-rose-600">{error}</p>
      {:else}
        <span class="text-xs text-slate-500">Генерация…</span>
      {/if}
    </div>

    <button
      type="button"
      onclick={copyPayload}
      class="w-full cursor-pointer rounded-full py-2 text-[10.5px] font-bold tracking-[0.14em] uppercase transition hover:brightness-110 active:scale-95"
      style:background-color="var(--accent)"
      style:color="var(--accent-fg)"
    >
      {copied ? 'Скопировано!' : 'Скопировать ключ'}
    </button>
  </div>
</div>
