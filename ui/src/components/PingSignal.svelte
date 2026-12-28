<script lang="ts">
  import { latencyColor, signalBarsCount } from '../lib/format';
  import type { ServerItemDto } from '../lib/types';

  let { server, pinging, onPingServer, light }: {
    server: ServerItemDto;
    pinging: boolean;
    onPingServer: (s: ServerItemDto) => Promise<void>;
    light: boolean;
  } = $props();

  let pending = $state(false);
  let busy = $derived(pending || pinging);
  let color = $derived(latencyColor(server.latency_ms, light));

  async function measure() {
    if (server.udp_only || busy) return;
    pending = true;
    try { await onPingServer(server); }
    finally { pending = false; }
  }
</script>

<button type="button" class="signal"
  aria-label={server.udp_only ? 'UDP · замер недоступен' : 'Обновить пинг · ' + server.name}
  aria-busy={pending}
  disabled={busy || server.udp_only}
  onclick={measure}
>
  {#each [1, 2, 3, 4] as bar}
    <span class="bar" style:height={bar * 2.5 + 1.5 + 'px'}
      style:background={bar <= signalBarsCount(server.latency_ms, server.udp_only)
        ? server.udp_only ? 'var(--accent)' : color : 'var(--text-muted)'}></span>
  {/each}
</button>

<style>
  .signal {
    position: relative; display: inline-flex; align-items: end; justify-content: center;
    width: 26px; height: 24px; padding-bottom: 6px; gap: 1.5px; margin: -4px -6px;
    border-radius: 8px; cursor: pointer;
  }
  .signal:disabled { cursor: default; }
  .signal[aria-busy=true] { background: var(--accent-soft); cursor: wait; }
  .bar { width: 2px; border-radius: 2px; }
</style>
