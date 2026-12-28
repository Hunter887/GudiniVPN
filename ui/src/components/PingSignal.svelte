<script lang="ts">
  import { onDestroy } from 'svelte';
  import { latencyColor, signalBarsCount } from '../lib/format';
  import type { ServerItemDto } from '../lib/types';

  let { server, pinging, onPingServer, light }: {
    server: ServerItemDto;
    pinging: boolean;
    onPingServer: (s: ServerItemDto) => Promise<void>;
    light: boolean;
  } = $props();

  let pending = $state(false);
  let failed = $state(false);
  let visible = $state(false);
  let below = $state(false);
  let timer = $state<ReturnType<typeof setTimeout> | undefined>();
  let lastAttempt = 0;
  let busy = $derived(pending || pinging);
  let color = $derived(latencyColor(server.latency_ms, light));
  let label = $derived(server.udp_only ? 'UDP · замер недоступен'
    : busy ? 'Измеряем…'
    : failed ? 'Ошибка замера'
    : server.latency_ms !== null ? server.latency_ms + ' мс'
    : timer ? 'Измеряем…' : 'Нет ответа');

  async function measure() {
    clearTimeout(timer);
    timer = undefined;
    if (server.udp_only || busy) return;
    pending = true;
    failed = false;
    lastAttempt = Date.now();
    try { await onPingServer(server); }
    catch { failed = true; }
    finally { pending = false; }
  }

  function show(button: HTMLButtonElement) {
    const rect = button.getBoundingClientRect();
    const top = button.closest('.pro-content')?.getBoundingClientRect().top ?? 0;
    below = rect.top - top < rect.height * 2;
    visible = true;
    if (!busy && !server.udp_only && server.latency_ms === null && Date.now() - lastAttempt > 10000) {
      clearTimeout(timer);
      timer = setTimeout(measure, 300);
    }
  }

  function hide() {
    visible = false;
    clearTimeout(timer);
    timer = undefined;
  }

  onDestroy(() => clearTimeout(timer));
</script>

<button type="button" class={["signal", { visible }]}
  aria-label={`Пинг · ${server.name} · ${label}`}
  aria-disabled={busy || server.udp_only}
  onmouseenter={e => show(e.currentTarget)}
  onmouseleave={hide}
  onfocus={e => { if (e.currentTarget.matches(':focus-visible')) show(e.currentTarget); }}
  onblur={hide}
  onkeydown={e => { if (e.key === 'Escape') hide(); }}
  onclick={e => { show(e.currentTarget); void measure(); }}
>
  {#each [1, 2, 3, 4] as bar}
    <span class="bar" style:height={bar * 2.5 + 1.5 + 'px'}
      style:background={bar <= signalBarsCount(server.latency_ms, server.udp_only)
        ? server.udp_only ? 'var(--accent)' : color : 'var(--text-muted)'}></span>
  {/each}
  {#if visible}
    <span class={["tip", { below }]} role="tooltip">
      {#if !server.udp_only}<span>Пинг</span>{/if}
      <strong style:color={!failed && !busy && server.latency_ms !== null ? color : 'var(--text-primary)'}>{label}</strong>
    </span>
  {/if}
</button>

<style>
  .signal {
    position: relative; display: inline-flex; align-items: end; justify-content: center;
    width: 26px; height: 24px; padding-bottom: 6px; gap: 1.5px; margin: -4px -6px;
    border-radius: 8px; cursor: pointer;
  }
  .signal.visible { background: var(--accent-soft); z-index: 3; }
  .signal[aria-disabled=true] { cursor: default; }
  .bar { width: 2px; border-radius: 2px; }
  .tip {
    position: absolute; bottom: calc(100% + 5px); right: -24px;
    display: flex; align-items: center; gap: 7px; padding: 6px 10px;
    color: var(--text-secondary); background: #191824;
    border: 1px solid var(--accent-border); border-radius: 10px;
    box-shadow: 0 5px 16px #0003; font-size: 11px; line-height: 16px;
    white-space: nowrap; pointer-events: none;
  }
  :global(.theme-light) .tip { background: #fff; }
  .tip::after {
    content: ''; position: absolute; right: 32px; bottom: -5px;
    width: 8px; height: 8px; transform: rotate(45deg);
    background: inherit; border-right: inherit; border-bottom: inherit;
  }
  .tip.below { top: calc(100% + 5px); bottom: auto; }
  .tip.below::after { top: -5px; transform: rotate(225deg); }
  strong { font-size: 12px; font-variant-numeric: tabular-nums; }
</style>
