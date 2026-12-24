<script lang="ts">
  import { cubicInOut, cubicOut } from 'svelte/easing';
  import type { TransitionConfig } from 'svelte/transition';

  interface Props {
    enabled: boolean;
    animate: boolean;
    isLight?: boolean;
  }

  let { enabled, animate, isLight = false }: Props = $props();

  function auroraReveal(
    _node: Element,
    params: { duration: number; yOffset: number; easing: (t: number) => number },
  ): TransitionConfig {
    return {
      duration: params.duration,
      easing: params.easing,
      css: (t, u) =>
        `opacity: ${t}; transform: translate3d(0, ${u * params.yOffset}px, 0) scale(${1 + u * 0.035}); filter: blur(${u * 6}px);`,
    };
  }

  const bokeh: { left: number; top: number; size: number; blur: number; op: number; delay: string }[] = [
    { left: 10, top: 14, size: 78, blur: 14, op: 0.20, delay: '0s' },
    { left: 32, top: 8, size: 54, blur: 10, op: 0.16, delay: '-2.5s' },
    { left: 56, top: 20, size: 96, blur: 16, op: 0.18, delay: '-4.2s' },
    { left: 78, top: 10, size: 68, blur: 12, op: 0.17, delay: '-1.3s' },
    { left: 88, top: 32, size: 62, blur: 12, op: 0.14, delay: '-3.8s' },
    { left: 20, top: 34, size: 48, blur: 9, op: 0.13, delay: '-5.1s' },
  ];
</script>

{#if enabled}
  <div
    in:auroraReveal={{ duration: animate ? 820 : 0, yOffset: -20, easing: cubicOut }}
    out:auroraReveal={{ duration: animate ? 520 : 0, yOffset: -14, easing: cubicInOut }}
    class="pointer-events-none absolute inset-0 z-[2] overflow-hidden"
    style:will-change="opacity, transform"
    style:mix-blend-mode={isLight ? 'normal' : 'screen'}
    aria-hidden="true"
  >
    <!-- Деликатные шёлковые волны Aurora Borealis в верхней трети -->
    <div
      class="absolute -top-12 -left-[12%] h-[230px] w-[124%] {animate ? 'aurora-ribbon-a' : ''}"
      style:opacity={isLight ? 0.20 : 0.30}
      style:filter="blur(42px)"
      style:background="linear-gradient(108deg, transparent 8%, rgba(52, 211, 153, 0.72) 32%, rgba(56, 189, 248, 0.65) 54%, var(--accent) 76%, transparent 94%)"
    ></div>

    <div
      class="absolute -top-6 -right-[16%] h-[190px] w-[112%] {animate ? 'aurora-ribbon-b' : ''}"
      style:opacity={isLight ? 0.14 : 0.24}
      style:filter="blur(48px)"
      style:background="linear-gradient(252deg, transparent 10%, var(--accent) 36%, rgba(45, 212, 191, 0.62) 62%, transparent 92%)"
    ></div>

    <!-- Мягкое расфокусированное микро-боке глубины резкости -->
    {#each bokeh as b, i (i)}
      <span
        class="absolute rounded-full {animate ? 'aurora-bokeh' : ''}"
        style:left={`${b.left}%`}
        style:top={`${b.top}%`}
        style:width={`${b.size}px`}
        style:height={`${b.size}px`}
        style:opacity={isLight ? b.op * 0.65 : b.op}
        style:filter={`blur(${b.blur}px)`}
        style:background={i % 2 === 0
          ? 'radial-gradient(circle, rgba(110, 231, 183, 0.72), transparent 72%)'
          : 'radial-gradient(circle, var(--accent-strong), transparent 72%)'}
        style:--bokeh-delay={b.delay}
      ></span>
    {/each}
  </div>
{/if}

<style>
  @keyframes aurora-sway-a {
    0% {
      transform: translate3d(-3%, -4%, 0) rotate(-3deg) scaleY(1);
    }
    50% {
      transform: translate3d(3%, 2%, 0) rotate(2deg) scaleY(1.14);
    }
    100% {
      transform: translate3d(-3%, -4%, 0) rotate(-3deg) scaleY(1);
    }
  }

  @keyframes aurora-sway-b {
    0% {
      transform: translate3d(3%, 0%, 0) rotate(3deg) scaleY(1.08);
    }
    50% {
      transform: translate3d(-3%, 4%, 0) rotate(-2deg) scaleY(0.92);
    }
    100% {
      transform: translate3d(3%, 0%, 0) rotate(3deg) scaleY(1.08);
    }
  }

  @keyframes bokeh-drift {
    0%, 100% {
      transform: translate3d(0, 0, 0) scale(1);
    }
    50% {
      transform: translate3d(6px, 8px, 0) scale(1.08);
    }
  }

  .aurora-ribbon-a {
    will-change: transform;
    animation: aurora-sway-a 16s ease-in-out infinite;
  }

  .aurora-ribbon-b {
    will-change: transform;
    animation: aurora-sway-b 20s ease-in-out infinite;
  }

  .aurora-bokeh {
    will-change: transform;
    animation: bokeh-drift 12s ease-in-out var(--bokeh-delay, 0s) infinite;
  }
</style>
