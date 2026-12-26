<script lang="ts">
  import { cubicOut } from 'svelte/easing';
  import { fade, scale } from 'svelte/transition';
  import { CLASSIC_ACCENTS, stripFlagEmojis } from '../lib/format';
  import type { ServerItemDto } from '../lib/types';

  interface CommandItem {
    id: string;
    group: string;
    label: string;
    hint?: string;
    run: () => void;
  }

  interface Props {
    mixedPort?: number | null;
    servers: ServerItemDto[];
    animate: boolean;
    onClose: () => void;
    onSelectServer: (index: number) => void;
    onSetMode: (mode: 'tun' | 'proxy' | 'local') => void;
    onSetAccent: (accentId: string) => void;
    onToggleOled: () => void;
    onToggleFestive: () => void;
    onPingAll: () => void;
    onCopyProxy: (shell: 'powershell' | 'cmd' | 'bash' | 'git') => void;
  }

  let {
    mixedPort,
    servers,
    animate,
    onClose,
    onSelectServer,
    onSetMode,
    onSetAccent,
    onToggleOled,
    onToggleFestive,
    onPingAll,
    onCopyProxy,
  }: Props = $props();

  let query = $state('');
  let cursor = $state(0);
  let inputEl = $state<HTMLInputElement | null>(null);

  $effect(() => {
    inputEl?.focus();
  });

  let allItems = $derived.by((): CommandItem[] => {
    const actions: CommandItem[] = [
      { id: 'mode:tun', group: 'Режим', label: 'Переключить на TUN', hint: 'Весь ПК', run: () => onSetMode('tun') },
      { id: 'mode:proxy', group: 'Режим', label: 'Переключить на Системный прокси', hint: mixedPort ? String(mixedPort) : 'Авто', run: () => onSetMode('proxy') },
      { id: 'mode:local', group: 'Режим', label: 'Переключить на Авто / Локальный', run: () => onSetMode('local') },
      { id: 'act:ping', group: 'Действия', label: 'Запустить параллельный пинг', hint: 'Real Delay', run: onPingAll },
      { id: 'act:oled', group: 'Тема', label: 'Переключить OLED Чёрный', run: onToggleOled },
      { id: 'act:festive', group: 'Тема', label: 'Переключить новогоднее оформление', hint: '❄', run: onToggleFestive },
      { id: 'acc:flag', group: 'Тема', label: 'Акцент: Аура флага', hint: 'dynamic:flag', run: () => onSetAccent('dynamic:flag') },
      { id: 'acc:tel', group: 'Тема', label: 'Акцент: Пульс сети', hint: 'dynamic:telemetry', run: () => onSetAccent('dynamic:telemetry') },
      ...CLASSIC_ACCENTS.map((c) => ({
        id: `acc:${c.id}`,
        group: 'Тема',
        label: `Акцент: ${c.label}`,
        run: () => onSetAccent(c.id),
      })),
      { id: 'copy:ps', group: 'Прокси', label: 'Скопировать прокси для PowerShell', run: () => onCopyProxy('powershell') },
      { id: 'copy:cmd', group: 'Прокси', label: 'Скопировать прокси для CMD', run: () => onCopyProxy('cmd') },
      { id: 'copy:bash', group: 'Прокси', label: 'Скопировать прокси для Bash', run: () => onCopyProxy('bash') },
      { id: 'copy:git', group: 'Прокси', label: 'Скопировать прокси для Git', run: () => onCopyProxy('git') },
    ];

    const serverItems: CommandItem[] = servers.map((s) => ({
      id: `srv:${s.index}`,
      group: 'Серверы',
      label: `${stripFlagEmojis(s.name) || s.host}`,
      hint: `${s.country_name} · ${s.latency_ms !== null ? `${s.latency_ms} ms` : s.protocol}`,
      run: () => onSelectServer(s.index),
    }));

    return [...actions, ...serverItems];
  });

  let filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (!q) return allItems.slice(0, 40);
    return allItems
      .filter(
        (item) =>
          item.label.toLowerCase().includes(q) ||
          item.group.toLowerCase().includes(q) ||
          (item.hint ?? '').toLowerCase().includes(q),
      )
      .slice(0, 40);
  });

  $effect(() => {
    if (cursor >= filtered.length) {
      cursor = Math.max(0, filtered.length - 1);
    }
  });

  function execItem(item: CommandItem) {
    item.run();
    onClose();
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      onClose();
    } else if (e.key === 'ArrowDown') {
      e.preventDefault();
      if (filtered.length > 0) cursor = (cursor + 1) % filtered.length;
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      if (filtered.length > 0) cursor = (cursor - 1 + filtered.length) % filtered.length;
    } else if (e.key === 'Enter' && filtered[cursor]) {
      e.preventDefault();
      execItem(filtered[cursor]);
    }
  }
</script>

<svelte:window onkeydown={handleKeydown} />

<div
  transition:fade={{ duration: animate ? 140 : 0 }}
  class="fixed inset-0 z-50 flex items-start justify-center bg-black/55 px-4 pt-16 backdrop-blur-md"
  role="dialog"
  aria-modal="true"
  aria-label="Палитра команд"
>
  <button
    type="button"
    class="absolute inset-0 cursor-default"
    onclick={onClose}
    aria-label="Закрыть палитру команд"
  ></button>

  <div
    transition:scale={{ start: 0.96, duration: animate ? 180 : 0, easing: cubicOut }}
    class="floating-dock relative z-10 flex w-full max-w-[460px] flex-col overflow-hidden rounded-[22px]"
    style:background="var(--surface-elevated)"
    style:border="1px solid var(--accent-border)"
  >
    <div class="flex items-center gap-2.5 border-b border-[var(--surface-hairline)] px-4 py-3">
      <svg width="15" height="15" viewBox="0 0 24 24" fill="none" style:color="var(--accent-strong)">
        <circle cx="11" cy="11" r="7" stroke="currentColor" stroke-width="2" />
        <path d="M20 20l-3.5-3.5" stroke="currentColor" stroke-width="2" stroke-linecap="round" />
      </svg>
      <input
        bind:this={inputEl}
        type="text"
        bind:value={query}
        placeholder="Поиск сервера, страны, темы или команды…"
        class="min-w-0 flex-1 bg-transparent text-sm text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none"
      />
      <kbd
        class="font-mono-num rounded-md px-1.5 py-0.5 text-[10px] text-[var(--text-muted)]"
        style:background-color="var(--control-bg)"
      >
        ESC
      </kbd>
    </div>

    <div class="thin-scroll flex max-h-[300px] flex-col gap-0.5 overflow-y-auto p-2">
      {#each filtered as item, idx (item.id)}
        <button
          type="button"
          onmouseenter={() => (cursor = idx)}
          onclick={() => execItem(item)}
          class="flex w-full cursor-pointer items-center justify-between gap-2 rounded-[12px] px-3 py-2 text-left text-xs transition-colors"
          style:background-color={cursor === idx ? 'var(--accent-soft)' : 'transparent'}
          style:color={cursor === idx ? 'var(--accent-ink)' : 'var(--text-primary)'}
        >
          <div class="flex min-w-0 items-center gap-2">
            <span
              class="shrink-0 rounded-md px-1.5 py-0.5 text-[9px] font-semibold uppercase tracking-wider text-[var(--text-muted)]"
              style:background-color="var(--control-bg)"
            >
              {item.group}
            </span>
            <span class="truncate font-medium">{item.label}</span>
          </div>
          {#if item.hint}
            <span class="font-mono-num shrink-0 text-[10px] opacity-60">{item.hint}</span>
          {/if}
        </button>
      {:else}
        <p class="px-3 py-6 text-center text-xs text-[var(--text-muted)]">Ничего не найдено</p>
      {/each}
    </div>
  </div>
</div>
