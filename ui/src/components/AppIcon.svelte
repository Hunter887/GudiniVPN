<script lang="ts">
  import type { AssetUrlCache } from '../lib/api';

  interface Props {
    pathHash: string;
    fileName: string;
    assetCache: AssetUrlCache;
  }

  let { pathHash, fileName, assetCache }: Props = $props();
  let url = $state<string | null>(null);

  $effect(() => {
    let alive = true;
    void assetCache.getIconUrl(pathHash, fileName).then((resolved) => {
      if (alive) url = resolved;
    });
    return () => {
      alive = false;
    };
  });
</script>

<div
  class="flex h-7 w-7 shrink-0 items-center justify-center overflow-hidden rounded-lg border border-white/[0.08] bg-white/[0.05]"
>
  {#if url}
    <img src={url} alt="" class="h-5 w-5 object-contain" loading="lazy" />
  {:else}
    <svg
      width="13"
      height="13"
      viewBox="0 0 24 24"
      fill="none"
      style:color="var(--accent)"
      class="opacity-75"
      aria-hidden="true"
    >
      <rect x="4" y="4" width="16" height="16" rx="4" stroke="currentColor" stroke-width="1.7" />
      <path d="M8.5 9.5h7M8.5 14.5h4.5" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" />
    </svg>
  {/if}
</div>
