<script lang="ts">
  interface Props {
    triggerKey: number;
    animate: boolean;
    isLight?: boolean;
  }

  let { triggerKey, animate, isLight = false }: Props = $props();

  let activeRun = $state(0);

  const sparks: {
    x: number;
    y: number;
    dx: number;
    dy: number;
    size: number;
    delay: number;
  }[] = [
    { x: 14, y: 74, dx: -26, dy: 16, size: 4, delay: 180 },
    { x: 22, y: 69, dx: -18, dy: 24, size: 3, delay: 300 },
    { x: 30, y: 63, dx: -30, dy: 12, size: 5, delay: 420 },
    { x: 38, y: 58, dx: -22, dy: 22, size: 3, delay: 540 },
    { x: 46, y: 52, dx: -28, dy: 14, size: 4, delay: 660 },
    { x: 54, y: 47, dx: -16, dy: 26, size: 3, delay: 780 },
    { x: 62, y: 42, dx: -28, dy: 18, size: 5, delay: 900 },
    { x: 70, y: 36, dx: -20, dy: 20, size: 3, delay: 1030 },
    { x: 78, y: 31, dx: -26, dy: 14, size: 4, delay: 1160 },
    { x: 86, y: 26, dx: -18, dy: 22, size: 3, delay: 1290 },
    { x: 34, y: 60, dx: -12, dy: -16, size: 3, delay: 480 },
    { x: 58, y: 44, dx: -14, dy: -14, size: 3, delay: 840 },
    { x: 74, y: 34, dx: -12, dy: -18, size: 4, delay: 1120 },
  ];

  $effect(() => {
    if (triggerKey <= 0 || !animate) return;
    activeRun = triggerKey;
    const timer = setTimeout(() => {
      if (activeRun === triggerKey) activeRun = 0;
    }, 2650);
    return () => clearTimeout(timer);
  });
</script>

{#if activeRun > 0 && animate}
  {#key activeRun}
    <div
      class="pointer-events-none absolute inset-0 z-30 overflow-hidden"
      style:mix-blend-mode={isLight ? 'normal' : 'screen'}
      aria-hidden="true"
    >
      <!-- Диагональный росчерк-след гиперперехода -->
      <div
        class="warp-beam absolute top-[48%] left-[-20%] h-[2px] w-[145%] origin-center"
        style:background="linear-gradient(90deg, transparent 0%, var(--accent) 32%, rgba(255,255,255,0.92) 55%, var(--accent-strong) 78%, transparent 100%)"
        style:box-shadow="0 0 18px var(--accent-glow)"
      ></div>

      <!-- Пролетающий искрящийся шаттл-комета -->
      <div class="warp-shuttle absolute top-0 left-0 will-change-transform">
        <div class="relative flex items-center" style="transform: rotate(-28deg);">
          <!-- Длинный шёлковый плазменный хвост -->
          <div
            class="h-[6px] w-[180px] rounded-full blur-[2px]"
            style:background="linear-gradient(90deg, transparent 0%, var(--accent-soft) 28%, var(--accent) 72%, rgba(255,255,255,0.95) 100%)"
            style:box-shadow="0 0 22px var(--accent-glow)"
          ></div>
          <!-- Минималистичный футуристичный шаттл -->
          <svg
            width="28"
            height="18"
            viewBox="0 0 28 18"
            fill="none"
            class="-ml-2 shrink-0 drop-shadow-[0_0_12px_rgba(255,255,255,0.9)]"
          >
            <path
              d="M27 9L4 2L9 9L4 16L27 9Z"
              fill={isLight ? 'var(--accent-strong)' : '#ffffff'}
              fill-opacity="0.96"
            />
            <path
              d="M24 9L8 5L11.5 9L8 13L24 9Z"
              fill="var(--accent)"
              fill-opacity="0.72"
            />
          </svg>
        </div>
      </div>

      <!-- Рассыпающиеся микро-искры вдоль траектории -->
      {#each sparks as sp, i (i)}
        <span
          class="warp-spark absolute rounded-full"
          style:left={`${sp.x}%`}
          style:top={`${sp.y}%`}
          style:width={`${sp.size}px`}
          style:height={`${sp.size}px`}
          style:background={i % 2 === 0 ? '#ffffff' : 'var(--accent-strong)'}
          style:box-shadow="0 0 10px var(--accent)"
          style:--spark-dx={`${sp.dx}px`}
          style:--spark-dy={`${sp.dy}px`}
          style:--spark-delay={`${sp.delay}ms`}
        ></span>
      {/each}

      <!-- Парящий бейдж активации -->
      <div class="warp-badge absolute top-11 left-1/2 -translate-x-1/2">
        <div
          class="font-display flex items-center gap-1.5 rounded-full border border-[var(--accent-border)] px-3.5 py-1 text-[10px] font-semibold tracking-[0.14em] whitespace-nowrap uppercase shadow-xl"
          style="background-color: var(--surface-elevated); backdrop-filter: blur(18px); color: var(--accent-strong);"
        >
          <span>✦</span>
          <span>Автопилот активирован</span>
        </div>
      </div>
    </div>
  {/key}
{/if}

<style>
  @keyframes shuttle-flight {
    0% {
      transform: translate3d(-190px, 86vh, 0) scale(0.92);
      opacity: 0;
    }
    12% {
      opacity: 1;
    }
    82% {
      opacity: 1;
    }
    100% {
      transform: translate3d(108vw, 10vh, 0) scale(1.06);
      opacity: 0;
    }
  }

  @keyframes beam-flash {
    0% {
      transform: rotate(-28deg) scaleX(0.15);
      opacity: 0;
    }
    30% {
      transform: rotate(-28deg) scaleX(1);
      opacity: 0.65;
    }
    100% {
      transform: rotate(-28deg) scaleX(1.06);
      opacity: 0;
    }
  }

  @keyframes spark-pop {
    0% {
      transform: translate3d(0, 0, 0) scale(1.1);
      opacity: 0;
    }
    18% {
      opacity: 1;
    }
    100% {
      transform: translate3d(var(--spark-dx, -20px), var(--spark-dy, 18px), 0) scale(0.15);
      opacity: 0;
    }
  }

  @keyframes badge-glide {
    0% {
      transform: translate3d(0, -10px, 0) scale(0.95);
      opacity: 0;
    }
    18% {
      transform: translate3d(0, 0, 0) scale(1);
      opacity: 1;
    }
    76% {
      transform: translate3d(0, 0, 0) scale(1);
      opacity: 1;
    }
    100% {
      transform: translate3d(0, -8px, 0) scale(0.97);
      opacity: 0;
    }
  }

  .warp-shuttle {
    animation: shuttle-flight 2100ms cubic-bezier(0.22, 0.85, 0.36, 1) forwards;
  }

  .warp-beam {
    animation: beam-flash 2200ms ease-out forwards;
  }

  .warp-spark {
    opacity: 0;
    animation: spark-pop 1300ms cubic-bezier(0.16, 1, 0.3, 1) var(--spark-delay, 0ms) forwards;
  }

  .warp-badge {
    opacity: 0;
    animation: badge-glide 2500ms cubic-bezier(0.22, 1, 0.36, 1) forwards;
  }
</style>
