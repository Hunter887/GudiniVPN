<script lang="ts">
  import type { SpeedPoint } from '../lib/types';

  interface Props {
    points: SpeedPoint[];
    connected: boolean;
  }

  let { points, connected }: Props = $props();

  const W = 380;
  const H = 36;
  const MAX_POINTS = 60;

  let padded = $derived.by(() => {
    const src = points.slice(-MAX_POINTS);
    if (src.length >= 2) return src;
    return [
      { timestamp_ms: 0, down_bps: 0, up_bps: 0 },
      { timestamp_ms: 1, down_bps: src[0]?.down_bps ?? 0, up_bps: src[0]?.up_bps ?? 0 },
    ];
  });

  let maxVal = $derived.by(() => {
    let m = 1024 * 64;
    for (const p of padded) {
      if (p.down_bps > m) m = p.down_bps;
      if (p.up_bps > m) m = p.up_bps;
    }
    return m * 1.18;
  });

  function buildPath(values: number[]): string {
    const step = W / Math.max(1, values.length - 1);
    return values
      .map((v, i) => {
        const x = i * step;
        const y = H - 3 - Math.min(1, v / maxVal) * (H - 8);
        return `${i === 0 ? 'M' : 'L'}${x.toFixed(1)},${y.toFixed(1)}`;
      })
      .join(' ');
  }

  let downLine = $derived(buildPath(padded.map((p) => p.down_bps)));
  let downArea = $derived(`${downLine} L${W},${H} L0,${H} Z`);
</script>

<svg
  viewBox={`0 0 ${W} ${H}`}
  preserveAspectRatio="none"
  class="h-9 w-full overflow-visible"
  aria-label="Нить скорости трафика"
>
  <defs>
    <linearGradient id="gudini-thread-fill" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="var(--accent)" stop-opacity={connected ? '0.28' : '0.07'} />
      <stop offset="100%" stop-color="var(--accent)" stop-opacity="0" />
    </linearGradient>
    <linearGradient id="gudini-thread-stroke" x1="0" y1="0" x2="1" y2="0">
      <stop offset="0%" stop-color="var(--accent)" stop-opacity="0.08" />
      <stop offset="50%" stop-color="var(--accent)" stop-opacity={connected ? '0.78' : '0.28'} />
      <stop offset="100%" stop-color="var(--accent-strong)" stop-opacity={connected ? '1' : '0.42'} />
    </linearGradient>
  </defs>

  <path d={downArea} fill="url(#gudini-thread-fill)" />
  <path
    d={downLine}
    fill="none"
    stroke="url(#gudini-thread-stroke)"
    stroke-width="1.6"
    stroke-linecap="round"
    stroke-linejoin="round"
    class="accent-transition"
  />
</svg>
