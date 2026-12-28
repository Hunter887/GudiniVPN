<script lang="ts">
  import { cubicOut } from 'svelte/easing';
  import { fly } from 'svelte/transition';
  import FlagBadge from './FlagBadge.svelte';
  import type { AssetUrlCache } from '../lib/api';
  import { latencyColor } from '../lib/format';

  export interface DropdownOption {
    value: string;
    label: string;
    sublabel?: string;
    countryCode?: string;
    latencyMs?: number | null;
    udpOnly?: boolean;
  }

  interface Props {
    options: DropdownOption[];
    value: string;
    placeholder?: string;
    searchable?: boolean;
    assetCache?: AssetUrlCache;
    showFlags?: boolean;
    isLight?: boolean;
    animate?: boolean;
    compact?: boolean;
    ariaLabel?: string;
    onChange: (val: string) => void;
  }

  let {
    options,
    value,
    placeholder = 'Выбрать…',
    searchable = false,
    assetCache,
    showFlags = true,
    isLight = false,
    animate = true,
    compact = false,
    ariaLabel = 'Выбор значения',
    onChange,
  }: Props = $props();

  let rootEl = $state<HTMLDivElement | null>(null);
  let searchEl = $state<HTMLInputElement | null>(null);
  let open = $state(false);
  let openUp = $state(false);
  let query = $state('');

  let selectedOption = $derived(options.find((o) => o.value === value) ?? null);

  let filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (!q) return options;
    return options.filter(
      (o) =>
        o.label.toLowerCase().includes(q) ||
        (o.sublabel ?? '').toLowerCase().includes(q) ||
        (o.countryCode ?? '').toLowerCase().includes(q),
    );
  });

  function toggleOpen() {
    if (open) {
      open = false;
      return;
    }
    if (rootEl) {
      const rect = rootEl.getBoundingClientRect();
      const scale = Number(getComputedStyle(rootEl.closest('.gudini-root') ?? document.body).zoom) || 1;
      openUp = rect.bottom + 240 * scale > window.innerHeight && rect.top > 200 * scale;
    } else {
      openUp = false;
    }
    query = '';
    open = true;
    if (searchable) {
      queueMicrotask(() => searchEl?.focus());
    }
  }

  function pick(opt: DropdownOption) {
    open = false;
    query = '';
    if (opt.value !== value) {
      onChange(opt.value);
    }
  }

  function handleWindowClick(e: MouseEvent) {
    if (!open || !rootEl) return;
    if (!rootEl.contains(e.target as Node)) {
      open = false;
    }
  }

  function handleWindowKeydown(e: KeyboardEvent) {
    if (open && e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      open = false;
    }
  }
</script>

<svelte:window onclick={handleWindowClick} onkeydown={handleWindowKeydown} />

<div bind:this={rootEl} class="relative {compact ? 'min-w-[104px]' : 'min-w-0 flex-1'}">
  <button
    type="button"
    onclick={toggleOpen}
    class="spatial-input flex w-full cursor-pointer items-center justify-between gap-2 rounded-full {compact ? 'px-3 py-1.5 text-[11.5px]' : 'px-3.5 py-1.5 text-[11.5px]'} text-left"
    style:border-color={open ? 'var(--accent-border-strong)' : undefined}
    aria-haspopup="listbox"
    aria-expanded={open}
    aria-label={ariaLabel}
  >
    <span class="flex min-w-0 items-center gap-2">
      {#if selectedOption?.countryCode && assetCache}
        <FlagBadge code={selectedOption.countryCode} {assetCache} size="sm" {showFlags} />
      {/if}
      <span class="truncate font-medium text-[var(--text-primary)]">
        {selectedOption ? selectedOption.label : placeholder}
      </span>
    </span>
    <svg
      width="12"
      height="12"
      viewBox="0 0 24 24"
      fill="none"
      class="shrink-0 text-[var(--text-muted)] transition-transform duration-200 {open ? 'rotate-180' : ''}"
      aria-hidden="true"
    >
      <path d="M6 9l6 6 6-6" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" />
    </svg>
  </button>

  {#if open}
    <div
      transition:fly={{ y: openUp ? 8 : -8, duration: animate ? 180 : 0, easing: cubicOut }}
      role="listbox"
      class="floating-dock absolute z-50 flex flex-col overflow-hidden rounded-2xl {openUp ? 'bottom-full mb-1.5' : 'top-full mt-1.5'} {compact ? 'right-0 min-w-[132px]' : 'right-0 left-0 min-w-[230px]'}"
      style:border="1px solid var(--accent-border)"
      style:backdrop-filter="blur(24px)"
    >
      {#if searchable}
        <div class="border-b border-[var(--surface-hairline)] p-2">
          <input
            bind:this={searchEl}
            type="text"
            bind:value={query}
            placeholder="Поиск узла…"
            class="spatial-input w-full rounded-full px-3 py-1 text-[11.5px]"
          />
        </div>
      {/if}

      <div class="thin-scroll flex max-h-[210px] flex-col gap-0.5 overflow-y-auto p-1.5">
        {#each filtered as opt (opt.value)}
          <button
            type="button"
            role="option"
            aria-selected={opt.value === value}
            onclick={() => pick(opt)}
            class="flex w-full cursor-pointer items-center justify-between gap-2 rounded-xl px-2.5 py-1.5 text-left text-[11.5px] transition-colors hover:bg-[var(--surface-hover)]"
            style:background-color={opt.value === value ? 'var(--accent-soft)' : undefined}
            style:color={opt.value === value ? 'var(--accent-ink)' : 'var(--text-primary)'}
          >
            <span class="flex min-w-0 items-center gap-2">
              {#if opt.countryCode && assetCache}
                <FlagBadge code={opt.countryCode} {assetCache} size="sm" {showFlags} />
              {/if}
              <span class="min-w-0">
                <span class="block truncate font-medium">{opt.label}</span>
                {#if opt.sublabel}
                  <span class="block truncate text-[10px] text-[var(--text-muted)]">{opt.sublabel}</span>
                {/if}
              </span>
            </span>

            {#if opt.udpOnly}
              <span class="font-mono-num shrink-0 text-[10px] font-medium" style:color="var(--accent-strong)">UDP</span>
            {:else if opt.latencyMs !== null && opt.latencyMs !== undefined}
              <span
                class="font-mono-num shrink-0 text-[10.5px] font-semibold"
                style:color={latencyColor(opt.latencyMs, isLight)}
              >
                {opt.latencyMs} ms
              </span>
            {/if}
          </button>
        {:else}
          <p class="px-3 py-4 text-center text-[11px] text-[var(--text-muted)]">Ничего не найдено</p>
        {/each}
      </div>
    </div>
  {/if}
</div>
