<script lang="ts">
  import { tick } from 'svelte';
  import { cubicOut } from 'svelte/easing';
  import { fly } from 'svelte/transition';

  export interface ImpactChip {
    label: string;
    value: string;
    tone?: 'good' | 'warn' | 'neutral';
  }

  interface Props {
    title: string;
    whenOn: string;
    whenOff: string;
    chips: ImpactChip[];
    animate?: boolean;
  }

  let { title, whenOn, whenOff, chips, animate = true }: Props = $props();

  const POPOVER_WIDTH = 276;

  let open = $state(false);
  let openUp = $state(false);
  let posLeft = $state(12);
  let posTop = $state(12);
  let posBottom = $state(12);
  let btnEl = $state<HTMLButtonElement | null>(null);
  let wrapEl = $state<HTMLSpanElement | null>(null);
  let popoverEl = $state<HTMLDivElement | null>(null);

  function portalToRoot(node: HTMLElement) {
    const target = document.querySelector('.gudini-root') ?? document.body;
    target.appendChild(node);
    return () => {
      node.remove();
    };
  }

  function updatePosition() {
    if (!btnEl) return;
    const rect = btnEl.getBoundingClientRect();
    const scale = Number(getComputedStyle(btnEl.closest('.gudini-root') ?? document.body).zoom) || 1;
    posLeft = Math.max(12, Math.min(rect.left / scale - 8, window.innerWidth / scale - POPOVER_WIDTH - 12));
    openUp = window.innerHeight - rect.bottom < 220 * scale && rect.top > 200 * scale;
    if (openUp) {
      posBottom = (window.innerHeight - rect.top) / scale + 8;
    } else {
      posTop = rect.bottom / scale + 8;
    }
  }

  async function toggle() {
    open = !open;
    if (open) {
      updatePosition();
      await tick();
      updatePosition();
    }
  }

  function handleWindowClick(e: MouseEvent) {
    const target = e.target as Node;
    if (open && wrapEl && !wrapEl.contains(target) && (!popoverEl || !popoverEl.contains(target))) {
      open = false;
    }
  }

  function handleKeydown(e: KeyboardEvent) {
    if (open && e.key === 'Escape') {
      open = false;
    }
  }

  $effect(() => {
    if (!open) return;
    const onScroll = () => {
      open = false;
    };
    window.addEventListener('scroll', onScroll, true);
    window.addEventListener('resize', updatePosition);
    return () => {
      window.removeEventListener('scroll', onScroll, true);
      window.removeEventListener('resize', updatePosition);
    };
  });

  function chipColor(tone?: 'good' | 'warn' | 'neutral'): string {
    if (tone === 'good') return '#10b981';
    if (tone === 'warn') return '#f59e0b';
    return 'var(--text-secondary)';
  }
</script>

<svelte:window onclick={handleWindowClick} onkeydown={handleKeydown} />

<span bind:this={wrapEl} class="relative inline-flex items-center align-middle">
  <button
    bind:this={btnEl}
    type="button"
    onclick={(e) => {
      e.stopPropagation();
      void toggle();
    }}
    aria-expanded={open}
    aria-label={`Подсказка: ${title}`}
    class="inline-flex h-4 w-4 cursor-pointer items-center justify-center rounded-full border border-[var(--surface-hairline)] text-[10px] font-semibold leading-none text-[var(--text-muted)] transition hover:border-[var(--accent-border)] hover:text-[var(--accent-strong)]"
    style:background-color="var(--control-bg)"
  >
    ?
  </button>

  {#if open}
    <div
      bind:this={popoverEl}
      {@attach portalToRoot}
      transition:fly={{ y: openUp ? 6 : -6, duration: animate ? 160 : 0, easing: cubicOut }}
      class="fixed z-[9999] rounded-2xl border border-[var(--surface-hairline)] p-3 text-left shadow-2xl"
      style:width={`${POPOVER_WIDTH}px`}
      style:left={`${posLeft}px`}
      style:top={openUp ? 'auto' : `${posTop}px`}
      style:bottom={openUp ? `${posBottom}px` : 'auto'}
      style="background-color: var(--surface-elevated); backdrop-filter: blur(24px); -webkit-backdrop-filter: blur(24px);"
      role="dialog"
      aria-label={title}
    >
      <div class="mb-2 flex items-center justify-between gap-2">
        <span class="font-display text-[11px] font-semibold text-[var(--text-primary)]">{title}</span>
        <button
          type="button"
          onclick={() => (open = false)}
          class="cursor-pointer text-xs text-[var(--text-muted)] hover:text-[var(--text-primary)]"
          aria-label="Закрыть подсказку"
        >
          ×
        </button>
      </div>

      <div class="flex flex-col gap-2 text-[10.5px] leading-snug">
        <div>
          <p class="font-semibold text-emerald-500">Когда включать</p>
          <p class="mt-0.5 text-[var(--text-secondary)]">{whenOn}</p>
        </div>
        <div>
          <p class="font-semibold text-amber-500">Когда лучше выключить</p>
          <p class="mt-0.5 text-[var(--text-secondary)]">{whenOff}</p>
        </div>
        <div class="flex flex-wrap gap-1 pt-1">
          {#each chips as chip (chip.label)}
            <span
              class="font-mono-num rounded-full border border-[var(--surface-hairline)] px-2 py-0.5 text-[9.5px] font-medium"
              style:background-color="var(--well-bg)"
              style:color={chipColor(chip.tone)}
            >
              {chip.label}: {chip.value}
            </span>
          {/each}
        </div>
      </div>
    </div>
  {/if}
</span>
