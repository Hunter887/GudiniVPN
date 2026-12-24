<script lang="ts">
  import type { ConnectionStatus } from '../lib/types';

  interface Props {
    status: ConnectionStatus;
    proMode: boolean;
    onSetMode: (pro: boolean) => void;
    onOpenPalette: () => void;
    onMinimize: () => void;
    onClose: () => void;
  }

  let { status, proMode, onSetMode, onOpenPalette, onMinimize, onClose }: Props = $props();

  let dotColor = $derived(
    status === 'connected'
      ? 'var(--accent-strong)'
      : status === 'connecting' || status === 'reconnecting' || status === 'disconnecting'
        ? '#f5c451'
        : status === 'error'
          ? '#fb7185'
          : 'var(--accent)',
  );
</script>

<header
  data-tauri-drag-region
  class="relative z-20 flex h-12 shrink-0 items-center justify-between px-4"
>
  <div data-tauri-drag-region class="flex items-center gap-2">
    <span class="relative flex h-2 w-2 items-center justify-center">
      <span
        class="accent-transition absolute inset-0 rounded-full blur-[3px]"
        style:background-color={dotColor}
        style:opacity={status === 'connected' ? 0.85 : 0.35}
      ></span>
      <span
        class="accent-transition relative h-1.5 w-1.5 rounded-full"
        style:background-color={dotColor}
      ></span>
    </span>
    <span
      data-tauri-drag-region
      class="font-display text-[12.5px] font-semibold tracking-[-0.02em] text-[var(--text-primary)]"
    >
      Gudini
    </span>
  </div>

  <div class="flex items-center gap-1.5">
    <button
      type="button"
      onclick={onOpenPalette}
      class="font-mono-num cursor-pointer rounded-full px-2 py-1 text-[10px] text-[var(--text-secondary)] transition hover:bg-white/[0.08] hover:text-[var(--text-primary)]"
      title="Палитра команд (Ctrl+K)"
    >
      Ctrl K
    </button>

    <!-- Двухпозиционный свитч Компакт | Pro (подсвечен реально активный режим) -->
    <div
      class="seg-track relative grid grid-cols-2 rounded-full p-0.5 text-[10.5px] font-semibold"
      role="group"
      aria-label="Режим окна"
    >
      <div
        class="seg-pill pointer-events-none absolute top-0.5 bottom-0.5 left-0.5 rounded-full"
        style:width="calc((100% - 4px) / 2)"
        style:transform={`translate3d(${proMode ? 100 : 0}%, 0, 0)`}
        style:transition="transform 260ms cubic-bezier(0.22, 1, 0.36, 1), background 350ms ease, border-color 350ms ease, box-shadow 350ms ease"
      ></div>
      <button
        type="button"
        onclick={() => onSetMode(false)}
        class="relative z-10 cursor-pointer rounded-full px-2.5 py-0.5 transition-colors"
        style:color={!proMode ? 'var(--accent-ink)' : 'var(--text-muted)'}
        title="Компактный режим"
      >
        Компакт
      </button>
      <button
        type="button"
        onclick={() => onSetMode(true)}
        class="relative z-10 cursor-pointer rounded-full px-2.5 py-0.5 transition-colors"
        style:color={proMode ? 'var(--accent-ink)' : 'var(--text-muted)'}
        title="Расширенный режим"
      >
        Pro
      </button>
    </div>

    <button
      type="button"
      onclick={onMinimize}
      class="flex h-7 w-7 cursor-pointer items-center justify-center rounded-full text-[var(--text-muted)] transition hover:bg-white/[0.08] hover:text-[var(--text-primary)]"
      aria-label="Свернуть"
    >
      <svg width="11" height="11" viewBox="0 0 12 12" fill="none">
        <path d="M2 6h8" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
      </svg>
    </button>

    <button
      type="button"
      onclick={onClose}
      class="flex h-7 w-7 cursor-pointer items-center justify-center rounded-full text-[var(--text-muted)] transition hover:bg-rose-500/20 hover:text-rose-300"
      aria-label="Закрыть в трей"
    >
      <svg width="11" height="11" viewBox="0 0 12 12" fill="none">
        <path d="M2.5 2.5l7 7M9.5 2.5l-7 7" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
      </svg>
    </button>
  </div>
</header>
