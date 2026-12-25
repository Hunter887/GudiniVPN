<script lang="ts">
  interface Props {
    value: string;
    animate?: boolean;
    class?: string;
  }

  let { value, animate = true, class: extraClass = '' }: Props = $props();

  const DIGITS = ['0', '1', '2', '3', '4', '5', '6', '7', '8', '9'];
  let chars = $derived(Array.from(value));
</script>

<span class="font-mono-num inline-flex items-baseline leading-none {extraClass}">
  {#each chars as ch, i (i)}
    {#if ch >= '0' && ch <= '9'}
      <span class="relative inline-block h-[1.15em] w-[0.62em] overflow-hidden align-bottom">
        <span
          class="flex flex-col items-center will-change-transform"
          style:transform={`translate3d(0, -${Number(ch) * 10}%, 0)`}
          style:transition={animate
            ? 'transform 420ms cubic-bezier(0.22, 1, 0.36, 1)'
            : 'none'}
        >
          {#each DIGITS as d (d)}
            <span class="block h-[1.15em] leading-[1.15em]">{d}</span>
          {/each}
        </span>
      </span>
    {:else}
      <span class="inline-block h-[1.15em] leading-[1.15em]">{ch}</span>
    {/if}
  {/each}
</span>
