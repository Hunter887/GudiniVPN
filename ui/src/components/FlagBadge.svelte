<script lang="ts">
  import type { AssetUrlCache } from '../lib/api';

  interface Props {
    code: string;
    assetCache: AssetUrlCache;
    size?: 'sm' | 'md' | 'drop';
    showFlags?: boolean;
  }

  let { code, assetCache, size = 'sm', showFlags = true }: Props = $props();

  let normCode = $derived((code ?? '').trim().toUpperCase());
  let validCode = $derived(normCode.length === 2 && normCode !== 'XX');
  let url = $state<string | null>(null);

  $effect(() => {
    let alive = true;
    if (!showFlags || !validCode) {
      url = null;
      return;
    }
    void assetCache.getFlagUrl(normCode).then((resolved) => {
      if (alive) url = resolved;
    });
    return () => {
      alive = false;
    };
  });

  let boxClass = $derived(
    size === 'drop'
      ? 'h-8 w-8 rounded-full shadow-[0_6px_18px_-4px_rgba(0,0,0,0.55)]'
      : size === 'md'
        ? 'h-9 w-9 rounded-full'
        : 'h-6 w-8 rounded-[6px]',
  );
</script>

<div
  class="flex shrink-0 items-center justify-center overflow-hidden bg-white/[0.07] {boxClass}"
>
  {#if url && showFlags && validCode}
    <img src={url} alt={normCode} class="h-full w-full object-cover" loading="lazy" />
  {:else}
    <svg
      width={size === 'sm' ? 13 : 16}
      height={size === 'sm' ? 13 : 16}
      viewBox="0 0 24 24"
      fill="none"
      style:color="var(--accent)"
      class="opacity-85"
      aria-hidden="true"
    >
      <circle cx="12" cy="12" r="9" stroke="currentColor" stroke-width="1.6" />
      <ellipse cx="12" cy="12" rx="4" ry="9" stroke="currentColor" stroke-width="1.4" />
      <path d="M3.5 9.5h17M3.5 14.5h17" stroke="currentColor" stroke-width="1.4" />
    </svg>
  {/if}
</div>
