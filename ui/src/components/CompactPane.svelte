<script lang="ts">
  import { cubicOut } from 'svelte/easing';
  import { fade, fly } from 'svelte/transition';
  import FlagBadge from './FlagBadge.svelte';
  import ShaderOrb from './ShaderOrb.svelte';
  import Sparkline from './Sparkline.svelte';
  import type { AssetUrlCache } from '../lib/api';
  import { formatUptime, latencyColor, pluralNodes, splitSpeed, stripFlagEmojis } from '../lib/format';
  import type {
    AdvisorReportDto,
    AppSnapshot,
    ClipboardCandidate,
    Preferences,
    ServerItemDto,
  } from '../lib/types';

  interface Props {
    lite: boolean;
    snapshot: AppSnapshot;
    prefs: Preferences | null;
    servers: ServerItemDto[];
    assetCache: AssetUrlCache;
    accentHue: number;
    activeServerLatency: number | null;
    pingMethod: string | null;
    nowMs: number;
    busy: boolean;
    proMode: boolean;
    clipboardCandidate: ClipboardCandidate | null;
    importingClipboard: boolean;
    advisorReport: AdvisorReportDto | null;
    onToggleConnection: () => void;
    onSetMode: (mode: 'tun' | 'proxy' | 'local') => void;
    onSelectServer: (index: number) => void;
    onOpenServers: () => void;
    onOpenSystem: () => void;
    onInstallService: () => void;
    onImportClipboard: () => void;
    onDismissClipboard: () => void;
  }

  let {
    lite,
    snapshot,
    prefs,
    servers,
    assetCache,
    accentHue,
    activeServerLatency,
    pingMethod,
    nowMs,
    busy,
    proMode,
    clipboardCandidate,
    importingClipboard,
    advisorReport,
    onToggleConnection,
    onSetMode,
    onSelectServer,
    onOpenServers,
    onOpenSystem,
    onInstallService,
    onImportClipboard,
    onDismissClipboard,
  }: Props = $props();

  let sheetOpen = $state(false);

  let animate = $derived(Boolean(prefs?.Animate) && !lite);
  let isConnected = $derived(snapshot.status === 'connected');
  let lastPoint = $derived(snapshot.speed_history[snapshot.speed_history.length - 1]);
  let downBps = $derived(lastPoint?.down_bps ?? 0);
  let upBps = $derived(lastPoint?.up_bps ?? 0);
  let downSplit = $derived(splitSpeed(downBps));
  let upSplit = $derived(splitSpeed(upBps));
  let trafficIntensity = $derived(
    !isConnected || downBps <= 0 ? 0 : Math.min(1, Math.log10(downBps / 1024 + 1) / 4.2),
  );

  let activeServer = $derived(servers.find((s) => s.active) ?? null);
  let rawCode = $derived((snapshot.active_country_code ?? activeServer?.country_code ?? '').toUpperCase());
  let displayCode = $derived(rawCode && rawCode !== 'XX' ? rawCode : '');
  let countryTitle = $derived(
    activeServer && activeServer.country_code !== 'XX'
      ? activeServer.country_name
      : stripFlagEmojis(snapshot.active_server_name ?? '') || 'Выбрать локацию',
  );
  let citySub = $derived(
    activeServer ? stripFlagEmojis(activeServer.name) : '',
  );

  let resolvedLatency = $derived(activeServerLatency ?? snapshot.active_latency_ms);
  let hasLatency = $derived(resolvedLatency !== null && resolvedLatency !== undefined);
  let pingText = $derived(hasLatency ? `${resolvedLatency}` : '');
  let pingTag = $derived(
    pingMethod === 'core_204' ? '204' : pingMethod === 'tls' ? 'TLS' : '',
  );
  let isLight = $derived(Boolean(prefs?.Light && !prefs?.Black));

  const statusTextMap: Record<AppSnapshot['status'], string> = {
    interrupted: 'Соединение прервано',
    disconnected: 'Отключено',
    connecting: 'Соединяем…',
    connected: 'Защищено',
    disconnecting: 'Отключаем…',
    reconnecting: 'Повторное подключение',
    error: 'Ошибка подключения',
  };

  const modeOptions: { id: 'tun' | 'proxy' | 'local'; label: string }[] = [
    { id: 'tun', label: 'TUN' },
    { id: 'proxy', label: 'Прокси' },
    { id: 'local', label: 'Авто' },
  ];

  let activeModeId = $derived<'tun' | 'proxy' | 'local'>(
    snapshot.mode === 'Прокси' ? 'proxy' : snapshot.mode === 'Локальный' ? 'local' : 'tun',
  );
  let activeModeIndex = $derived(
    activeModeId === 'proxy' ? 1 : activeModeId === 'local' ? 2 : 0,
  );

  let needsServiceBanner = $derived(
    activeModeId === 'tun' && !snapshot.service_available && !snapshot.is_elevated,
  );

  // Группы стран для выдвижной шторки (Bottom Sheet)
  let quickCountries = $derived.by(() => {
    const map = new Map<string, { code: string; name: string; count: number; bestMs: number | null; bestIndex: number }>();
    for (const s of servers) {
      const code = s.country_code || 'XX';
      let g = map.get(code);
      if (!g) {
        g = { code, name: code === 'XX' ? 'Другие' : s.country_name || code, count: 0, bestMs: null, bestIndex: s.index };
        map.set(code, g);
      }
      g.count += 1;
      if (s.latency_ms !== null && (g.bestMs === null || s.latency_ms < g.bestMs)) {
        g.bestMs = s.latency_ms;
        g.bestIndex = s.index;
      }
    }
    return Array.from(map.values()).sort(
      (a, b) => (a.bestMs ?? Number.MAX_SAFE_INTEGER) - (b.bestMs ?? Number.MAX_SAFE_INTEGER),
    );
  });

  function handleLocationClick() {
    if (proMode) {
      onOpenServers();
    } else if (servers.length > 0) {
      sheetOpen = true;
    } else {
      onOpenServers();
    }
  }
</script>

<div class="relative flex h-full w-full flex-col overflow-hidden">
  <!-- Сбалансированный центральный гравитационный кластер -->
  <div class="my-auto flex flex-col items-center gap-1.5 px-4 pt-1 pb-0">
    <!-- Статус + крупный моноширинный таймер -->
    <div class="flex flex-col items-center gap-0.5">
      <span
        class="accent-transition text-[12px] font-medium tracking-[0.01em]"
        style:color={isConnected ? 'var(--accent-strong)' : 'var(--text-secondary)'}
      >
        {statusTextMap[snapshot.status]}
      </span>
      {#if isConnected}
        <span class="font-mono-num text-[21px] font-medium leading-none tracking-[-0.02em] text-[var(--text-primary)]">
          {formatUptime(snapshot.connected_since_ms, nowMs)}
        </span>
      {:else if snapshot.status_message}
        <p class="max-w-[290px] text-center text-[11px] leading-snug text-rose-300">
          {snapshot.status_message}
        </p>
      {:else}
        <span class="font-mono-num text-[19px] font-medium leading-none text-[var(--text-muted)] opacity-55">
          00:00:00
        </span>
      {/if}
    </div>

    {#if !prefs || lite}
      <div class="grid h-[clamp(196px,calc(100vh-360px),276px)] w-[276px] place-items-center">
        <button
          type="button"
          class="lite-orb {isConnected ? 'online' : ''}"
          disabled={busy || !prefs}
          aria-label={isConnected || snapshot.status === 'interrupted' ? 'Отключить' : 'Подключить'}
          onclick={onToggleConnection}
        >
          <svg width="84" height="84" viewBox="0 0 64 64" fill="none" stroke="currentColor"
            stroke-width="4.5" stroke-linecap="round" aria-hidden="true">
            <path d="M32 6v24M18 15a23 23 0 1 0 28 0" />
          </svg>
        </button>
      </div>
    {:else}
      <ShaderOrb
        status={snapshot.status}
        {accentHue}
        {trafficIntensity}
        {animate}
        {busy}
        {isLight}
        onClick={onToggleConnection}
      />
    {/if}

    <!-- Журнальная типографика текущей страны -->
    <div class="flex flex-col items-center gap-1">
      {#if needsServiceBanner && !snapshot.can_install_service}
        <span class="text-center text-[11px]">Для TUN запустите Gudini от администратора</span>
      {:else if needsServiceBanner}
        <button
          type="button"
          onclick={onInstallService}
          class="spatial-btn cursor-pointer px-3.5 py-1.5 text-[11px] font-medium"
          style:color="var(--accent-strong)"
        >
          Установить службу TUN
        </button>
      {/if}

      <button
        type="button"
        onclick={handleLocationClick}
        class="group flex max-w-full cursor-pointer flex-col items-center gap-1 rounded-3xl px-5 py-1.5 transition-colors hover:bg-white/[0.045]"
      >
        <div class="flex items-center gap-2.5">
          <FlagBadge code={displayCode} {assetCache} size="drop" showFlags={prefs?.Flags ?? true} />
          <span class="font-display truncate text-[23px] font-semibold tracking-[-0.03em] text-[var(--text-primary)]">
            {countryTitle}
          </span>
        </div>
        <div class="flex items-center gap-2.5 text-[12px] text-[var(--text-muted)]">
          {#if citySub && citySub !== countryTitle}
            <span class="max-w-[165px] truncate">{citySub}</span>
          {/if}
          {#if hasLatency}
            <span
              class="font-mono-num flex items-center gap-1.5 font-medium"
              style:color={latencyColor(resolvedLatency, isLight)}
            >
              <span class="flex items-baseline gap-0.5 leading-none">
                <span>{pingText}</span>
                <span class="text-[10px] opacity-65">ms</span>
              </span>
              {#if pingTag}
                <span class="rounded-full px-1.5 py-0.5 text-[9px] font-semibold text-[var(--text-secondary)]" style:background-color="var(--control-bg)">
                  {pingTag}
                </span>
              {/if}
            </span>
          {/if}
          <span class="text-[11px] opacity-40 transition group-hover:translate-x-0.5 group-hover:opacity-80">›</span>
        </div>
      </button>
    </div>
  </div>

  <!-- Нижняя зона: живая нить скорости на всю ширину + Floating Dock -->
  <div class="relative flex flex-col gap-1.5 pt-0.5 pb-2.5">
    <div class="pointer-events-none flex items-baseline justify-between px-5 text-[11px]">
      <div class="font-mono-num flex items-baseline gap-1 leading-none">
        <span style:color="var(--accent-strong)">↓</span>
        <span class="font-semibold text-[var(--text-primary)]">{downSplit.value}</span>
        <span class="text-[10px] text-[var(--text-muted)]">{downSplit.unit}</span>
      </div>
      <div class="font-mono-num flex items-baseline gap-1 leading-none">
        <span class="text-[var(--text-muted)]">↑</span>
        <span class="text-[var(--text-secondary)]">{upSplit.value}</span>
        <span class="text-[10px] text-[var(--text-muted)]">{upSplit.unit}</span>
      </div>
    </div>

    {#if !lite || isConnected}
      <div class="relative -mx-0.5">
        <Sparkline points={snapshot.speed_history} connected={isConnected} />
      </div>
    {/if}

    <!-- Одна парящая капсула (Floating Dock в стиле visionOS) -->
    <div class="flex justify-center px-5 pt-1">
      <div
        class="seg-track relative grid w-full max-w-[264px] grid-cols-3 rounded-full p-1 backdrop-blur-xl"
      >
        <div
          class="seg-pill pointer-events-none absolute top-1 bottom-1 left-1 rounded-full"
          style:width="calc((100% - 8px) / 3)"
          style:transform={`translate3d(${activeModeIndex * 100}%, 0, 0)`}
          style:transition={animate ? 'transform 320ms cubic-bezier(0.22, 1, 0.36, 1), background 380ms ease, border-color 380ms ease, box-shadow 380ms ease' : 'none'}
        ></div>
        {#each modeOptions as item (item.id)}
          <button
            type="button"
            onclick={() => onSetMode(item.id)}
            class="relative z-10 cursor-pointer rounded-full py-1.5 text-[11px] font-semibold transition-colors"
            style:color={activeModeId === item.id ? 'var(--accent-ink)' : 'var(--text-muted)'}
          >
            {item.label}
          </button>
        {/each}
      </div>
    </div>

    {#if advisorReport && (advisorReport.advices.length > 0 || advisorReport.autopilot.enabled)}
      <div class="flex justify-center px-5 pt-0.5">
        <button
          type="button"
          onclick={onOpenSystem}
          class="flex max-w-full cursor-pointer items-center gap-1.5 rounded-full border border-[var(--surface-hairline)] px-3 py-1 text-[10.5px] font-medium transition hover:border-[var(--accent-border)]"
          style:background-color="var(--control-bg)"
          style:color={advisorReport.advices.length > 0 ? 'var(--accent-strong)' : 'var(--text-secondary)'}
        >
          <span aria-hidden="true">✦</span>
          <span class="truncate">
            {#if advisorReport.advices.length > 0}
              Советник: {advisorReport.advices.length} {advisorReport.advices.length === 1 ? 'совет' : advisorReport.advices.length < 5 ? 'совета' : 'советов'}
            {:else}
              Автопилот активен
            {/if}
          </span>
          <span class="opacity-60">›</span>
        </button>
      </div>
    {/if}
  </div>

  <!-- Выдвижная нижняя шторка быстрого выбора страны (Bottom Sheet) -->
  {#if sheetOpen}
    <div
      transition:fade={{ duration: animate ? 160 : 0 }}
      class="absolute inset-0 z-30 flex flex-col justify-end bg-black/45 backdrop-blur-sm"
    >
      <button
        type="button"
        class="flex-1 cursor-default"
        onclick={() => (sheetOpen = false)}
        aria-label="Закрыть список стран"
      ></button>

      <div
        transition:fly={{ y: 260, duration: animate ? 280 : 0, easing: cubicOut }}
        class="floating-dock flex max-h-[68%] flex-col rounded-t-[28px] px-4 pt-2.5 pb-4"
      >
        <div class="mx-auto mb-3 h-1 w-10 rounded-full bg-white/20"></div>
        <div class="mb-2 flex items-center justify-between px-1">
          <span class="font-display text-sm font-semibold text-[var(--text-primary)]">Локации</span>
          <button
            type="button"
            onclick={() => {
              sheetOpen = false;
              onOpenServers();
            }}
            class="cursor-pointer text-[11px] font-medium transition hover:opacity-100"
            style:color="var(--accent-strong)"
          >
            Все узлы ›
          </button>
        </div>

        <div class="thin-scroll flex flex-col gap-0.5 overflow-y-auto pr-1 pb-2">
          {#each quickCountries as g (g.code)}
            <button
              type="button"
              onclick={() => {
                onSelectServer(g.bestIndex);
                sheetOpen = false;
              }}
              class="spatial-row flex w-full cursor-pointer items-center justify-between gap-3 px-2.5 py-2 text-left {displayCode === g.code ? 'spatial-row-active' : ''}"
            >
              <div class="flex min-w-0 items-center gap-3">
                <FlagBadge code={g.code} {assetCache} size="sm" showFlags={prefs?.Flags ?? true} />
                <div class="min-w-0">
                  <p class="truncate text-[13px] font-medium text-[var(--text-primary)]">{g.name}</p>
                  <p class="text-[10.5px] text-[var(--text-muted)]">{pluralNodes(g.count)}</p>
                </div>
              </div>
              <span class="font-mono-num text-[11px] font-medium" style:color={g.bestMs !== null ? latencyColor(g.bestMs, isLight) : 'var(--text-muted)'}>
                {g.bestMs !== null ? `${g.bestMs} ms` : 'UDP'}
              </span>
            </button>
          {/each}
        </div>
      </div>
    </div>
  {/if}

  <!-- Плавающий тост буфера обмена -->
  {#if clipboardCandidate}
    <div
      transition:fly={{ y: 20, duration: animate ? 260 : 0, easing: cubicOut }}
      class="floating-dock absolute right-4 bottom-16 left-4 z-40 flex items-center justify-between gap-2.5 rounded-2xl px-3.5 py-2.5"
    >
      <div class="min-w-0">
        <p class="text-[10px] font-medium" style:color="var(--accent-strong)">Буфер обмена</p>
        <p class="truncate text-[12px] text-[var(--text-primary)]">{clipboardCandidate.label}</p>
      </div>
      <div class="flex shrink-0 items-center gap-1.5">
        <button
          type="button"
          disabled={importingClipboard}
          onclick={onImportClipboard}
          class="cursor-pointer rounded-full px-3 py-1 text-[10.5px] font-semibold transition hover:brightness-110 active:scale-95 disabled:opacity-60"
          style:background-color="var(--accent)"
          style:color="var(--accent-fg)"
        >
          {importingClipboard ? 'Загрузка…' : 'Добавить'}
        </button>
        <button
          type="button"
          onclick={onDismissClipboard}
          class="flex h-6 w-6 cursor-pointer items-center justify-center rounded-full text-sm text-[var(--text-muted)] hover:bg-white/10 hover:text-[var(--text-primary)]"
          aria-label="Скрыть"
        >
          ×
        </button>
      </div>
    </div>
  {/if}
</div>
