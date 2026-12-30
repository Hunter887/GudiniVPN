<script lang="ts">
  import { cubicOut } from 'svelte/easing';
  import { fly } from 'svelte/transition';
  import AppIcon from './AppIcon.svelte';
  import PingSignal from './PingSignal.svelte';
  import FlagBadge from './FlagBadge.svelte';
  import GlassDropdown from './GlassDropdown.svelte';
  import ImpactPopover from './ImpactPopover.svelte';
  import type { AssetUrlCache } from '../lib/api';
  import {
    CLASSIC_ACCENTS,
    formatBytes,
    formatExpiry,
    latencyColor,
    pluralNodes,
    stripFlagEmojis,
  } from '../lib/format';
  import type {
    AdviceAction,
    AdvisorReportDto,
    AppEntry,
    AutopilotPhase,
    ClashFlow,
    CoreBinaryStatusDto,
    ExitCheckReport,
    LogEntry,
    NetworkDiagnosis,
    Preferences,
    ProTab,
    ProfileDto,
    RepairReport,
    ServerItemDto,
    ServiceProbeResult,
    SmartPreset,
  } from '../lib/types';

  interface Props {
    version: string;
    lite: boolean;
    mixedPort?: number | null;
    activeTab: ProTab;
    onSelectTab: (tab: ProTab) => void;
    profiles: ProfileDto[];
    servers: ServerItemDto[];
    apps: AppEntry[];
    flows: ClashFlow[];
    logs: LogEntry[];
    diagnosis: NetworkDiagnosis | null;
    lastRepair: RepairReport | null;
    servicePulse: ServiceProbeResult[];
    probingServices: boolean;
    exitReport: ExitCheckReport | null;
    checkingExit: boolean;
    coreBinaries: CoreBinaryStatusDto[];
    advisorReport: AdvisorReportDto | null;
    applyingAdviceId: string | null;
    pingMethod: string | null;
    pingWarning: string | null;
    prefs: Preferences | null;
    assetCache: AssetUrlCache;
    animate: boolean;
    pinging: boolean;
    onSelectProfile: (index: number) => void;
    onSelectServer: (index: number) => void;
    onToggleFavorite: (index: number) => void;
    onRefreshProfile: (index: number) => Promise<void>;
    onRenameProfile: (index: number, alias: string) => Promise<void>;
    onDeleteProfile: (index: number) => Promise<void>;
    onImportInput: (input: string, alias?: string) => Promise<void>;
    onShowQr: (title: string, payload: string) => void;
    onPingServer: (s: ServerItemDto) => Promise<void>;
    onPingAll: () => void;
    onApplyPreset: (preset: SmartPreset, selectedApps: string[]) => void;
    onRefreshApps: () => void;
    onPickExe: () => Promise<void>;
    onUpsertRule: (kind: string, target: string, action: string, title?: string) => Promise<void>;
    onRemoveRule: (kind: string, target: string) => Promise<void>;
    onSelectRouteProfile: (index: number) => Promise<void>;
    onRefreshConnections: () => void;
    onProbeServices: () => void;
    onRefreshLogs: () => void;
    onRefreshAdvisor: () => void;
    onApplyAdvice: (action: AdviceAction, adviceId: string) => void;
    onRefreshCores: () => void;
    onOpenCoreFolder: () => void;
    onDiagnose: () => void;
    onCheckExitIp: () => void;
    onRepair: () => void;
    onExportBackup: () => Promise<string | null>;
    onImportBackup: () => Promise<string | null>;
    onCopyTerminalProxy: (shell: 'powershell' | 'cmd' | 'bash' | 'git') => void;
    onNotify: (msg: string) => void;
    onUpdatePrefs: (next: Preferences) => void;
  }

  let {
    version,
    lite,
    mixedPort,
    activeTab,
    onSelectTab,
    profiles,
    servers,
    apps,
    flows,
    logs,
    diagnosis,
    lastRepair,
    servicePulse,
    probingServices,
    exitReport,
    checkingExit,
    coreBinaries,
    advisorReport,
    applyingAdviceId,
    pingMethod,
    pingWarning,
    prefs,
    assetCache,
    animate,
    pinging,
    onSelectProfile,
    onSelectServer,
    onToggleFavorite,
    onRefreshProfile,
    onRenameProfile,
    onDeleteProfile,
    onImportInput,
    onShowQr,
    onPingServer,
    onPingAll,
    onApplyPreset,
    onRefreshApps,
    onPickExe,
    onUpsertRule,
    onRemoveRule,
    onSelectRouteProfile,
    onRefreshConnections,
    onProbeServices,
    onRefreshLogs,
    onRefreshAdvisor,
    onApplyAdvice,
    onRefreshCores,
    onOpenCoreFolder,
    onDiagnose,
    onCheckExitIp,
    onRepair,
    onExportBackup,
    onImportBackup,
    onCopyTerminalProxy,
    onNotify,
    onUpdatePrefs,
  }: Props = $props();

  let serverQuery = $state('');
  let serverView = $state<'countries' | 'all' | 'favorites'>('countries');
  let serverSort = $state<'ping' | 'country' | 'order'>('order');
  let expandedCountries = $state<Record<string, boolean>>({});
  let importText = $state('');
  let importError = $state<string | null>(null);
  let importing = $state(false);
  let refreshingProfile = $state(false);
  let renamingProfileIndex = $state<number | null>(null);
  let renameDraft = $state('');

  let routingSubtab = $state<'apps' | 'domains'>('apps');
  let appQuery = $state('');
  let appFilter = $state<'all' | 'active' | 'running'>('all');
  let domainInput = $state('');
  let domainAction = $state<'vpn' | 'direct' | 'block'>('vpn');
  let ruleError = $state<string | null>(null);
  let copiedHint = $state<string | null>(null);

  const tabs: { id: ProTab; label: string }[] = [
    { id: 'servers', label: 'Локации' },
    { id: 'routing', label: 'Маршруты' },
    { id: 'connections', label: 'Потоки' },
    { id: 'system', label: 'Система' },
  ];

  function autopilotPhaseLabel(phase: AutopilotPhase): string {
    switch (phase) {
      case 'monitoring':
        return 'Мониторинг';
      case 'degraded_confirming':
        return 'Подтверждение';
      case 'cooldown':
        return 'Кулдаун';
      case 'waiting_for_internet':
        return 'Ожидание сети';
      case 'circuit_breaker_open':
        return 'Лимит переключений';
      case 'escalated_tls_fragment':
        return 'Включён TLS Fragment';
      default:
        return 'Ожидание';
    }
  }

  const builtinServices: { id: string; label: string; desc: string }[] = [
    { id: 'Discord', label: 'Discord', desc: 'Голос и чат' },
    { id: 'YouTube', label: 'YouTube', desc: 'Видео и стримы' },
    { id: 'Telegram', label: 'Telegram', desc: 'Мессенджер' },
    { id: 'OpenAI', label: 'OpenAI', desc: 'ChatGPT и API' },
    { id: 'Netflix', label: 'Netflix', desc: 'Кино и сериалы' },
    { id: 'TikTok', label: 'TikTok', desc: 'Короткие видео' },
  ];

  let activeTabIndex = $derived(Math.max(0, tabs.findIndex((t) => t.id === activeTab)));
  let activeProfile = $derived(profiles.find((p) => p.active) ?? null);
  let activeProfileExpiry = $derived(activeProfile ? formatExpiry(activeProfile.expires) : null);
  let activeProfileIsSub = $derived(Boolean(activeProfile && /^https?:\/\//i.test(activeProfile.input)));
  let activeTrafficUsed = $derived(activeProfile ? activeProfile.upload + activeProfile.download : 0);
  let activeTrafficPct = $derived(
    activeProfile && activeProfile.total > 0
      ? Math.min(100, (activeTrafficUsed / activeProfile.total) * 100)
      : 0,
  );

  let pingSuffix = $derived(pingMethod === 'core_204' ? '204' : pingMethod === 'tls' ? 'TLS' : '');

  let sortedFilteredServers = $derived.by(() => {
    const q = serverQuery.trim().toLowerCase();
    const list = servers.filter((s) => {
      if (serverView === 'favorites' && !s.favorite) return false;
      if (!q) return true;
      return (
        s.name.toLowerCase().includes(q) ||
        s.host.toLowerCase().includes(q) ||
        s.country_code.toLowerCase().includes(q) ||
        s.country_name.toLowerCase().includes(q) ||
        s.protocol.toLowerCase().includes(q)
      );
    });
    const copy = [...list];
    if (serverSort === 'ping') {
      copy.sort((a, b) => (a.latency_ms ?? 9e9) - (b.latency_ms ?? 9e9) || a.index - b.index);
    } else if (serverSort === 'country') {
      copy.sort(
        (a, b) =>
          a.country_name.localeCompare(b.country_name, 'ru') ||
          (a.latency_ms ?? 9e9) - (b.latency_ms ?? 9e9),
      );
    }
    return copy;
  });

  let countryGroups = $derived.by(() => {
    const map = new Map<
      string,
      { code: string; name: string; items: ServerItemDto[]; bestLatency: number | null; bestIndex: number }
    >();
    for (const s of sortedFilteredServers) {
      const code = s.country_code || 'XX';
      let g = map.get(code);
      if (!g) {
        g = {
          code,
          name: code === 'XX' ? 'Другие' : s.country_name || code,
          items: [],
          bestLatency: null,
          bestIndex: s.index,
        };
        map.set(code, g);
      }
      g.items.push(s);
      if (s.latency_ms !== null && (g.bestLatency === null || s.latency_ms < g.bestLatency)) {
        g.bestLatency = s.latency_ms;
        g.bestIndex = s.index;
      }
    }
    const groups = Array.from(map.values());
    if (serverSort === 'ping') {
      groups.sort((a, b) => (a.bestLatency ?? 9e9) - (b.bestLatency ?? 9e9));
    } else if (serverSort === 'country') {
      groups.sort((a, b) => (a.code === 'XX' ? 1 : b.code === 'XX' ? -1 : a.name.localeCompare(b.name, 'ru')));
    }
    return groups;
  });

  let currentRouteProfile = $derived(
    prefs?.Routing?.profiles?.[prefs.Routing.current] ?? prefs?.Routing?.defaults ?? null,
  );
  let routeEntries = $derived(currentRouteProfile?.entries ?? []);

  let activeAppRulesMap = $derived.by(() => {
    const map = new Map<string, 'vpn' | 'direct' | 'block'>();
    for (const r of routeEntries) {
      if (r.kind === 'app' || r.kind === 'process') map.set(r.target.toLowerCase(), r.action);
    }
    return map;
  });

  let activeServiceRulesMap = $derived.by(() => {
    const map = new Map<string, 'vpn' | 'direct' | 'block'>();
    for (const r of routeEntries) {
      if (r.kind === 'set') map.set(r.target.toLowerCase(), r.action);
    }
    return map;
  });

  let customDomainRules = $derived(
    routeEntries.filter((r) => ['domain', 'keyword', 'cidr', 'geosite', 'geoip'].includes(r.kind)),
  );

  let mergedApps = $derived.by(() => {
    const q = appQuery.trim().toLowerCase();
    const list = apps.filter((a) => {
      const ruleAction = activeAppRulesMap.get(a.file_name.toLowerCase());
      if (appFilter === 'active' && !ruleAction) return false;
      if (appFilter === 'running' && !a.running) return false;
      if (!q) return true;
      return a.name.toLowerCase().includes(q) || a.file_name.toLowerCase().includes(q);
    });
    return [...list].sort((a, b) => {
      const ar = activeAppRulesMap.has(a.file_name.toLowerCase()) ? 1 : 0;
      const br = activeAppRulesMap.has(b.file_name.toLowerCase()) ? 1 : 0;
      if (ar !== br) return br - ar;
      if (a.running !== b.running) return a.running ? -1 : 1;
      return a.name.toLowerCase().localeCompare(b.name.toLowerCase());
    });
  });

  function showHint(text: string) {
    copiedHint = text;
    onNotify(text);
    setTimeout(() => {
      if (copiedHint === text) copiedHint = null;
    }, 2000);
  }

  const resolvers = ['Авто', 'Cloudflare', 'Google', 'Яндекс', 'Системный'];

  let themeModeIndex = $derived(prefs?.Light ? 2 : prefs?.Black ? 1 : 0);
  let isLightTheme = $derived(Boolean(prefs?.Light && !prefs?.Black));
  let accentModeIndex = $derived(
    prefs?.Accent === 'dynamic:flag' ? 1 : prefs?.Accent === 'dynamic:telemetry' ? 2 : 0,
  );
  let aiServerOptions = $derived([
    { value: '', label: 'Основной сервер VPN', sublabel: 'Использовать текущее подключение' },
    ...servers.map((s) => ({
      value: s.favorite_key,
      label: `${s.country_name} · ${stripFlagEmojis(s.name) || s.host}`,
      sublabel: s.protocol,
      countryCode: s.country_code,
      latencyMs: s.latency_ms,
      udpOnly: s.udp_only,
    })),
  ]);
  const domainActionOptions = [
    { value: 'vpn', label: 'VPN' },
    { value: 'direct', label: 'Прямо' },
    { value: 'block', label: 'Блок' },
  ];

  function setBaseTheme(mode: 'dark' | 'oled' | 'light') {
    patchPrefs((p) => {
      if (mode === 'dark') {
        p.Light = false;
        p.Black = false;
      } else if (mode === 'oled') {
        p.Light = false;
        p.Black = true;
      } else {
        p.Light = true;
        p.Black = false;
      }
    });
  }

  function patchNetwork(mutator: (net: Preferences['Network']) => void) {
    patchPrefs((draft) => {
      mutator(draft.Network);
      if (draft.Network.AutoNetwork) {
        draft.Network.Tun = true;
        draft.Network.Proxy = false;
        draft.Network.Lan = false;
      }
      if (!draft.Network.Tun) draft.Network.Kill = false;
      if (draft.Network.Kill) draft.Network.Lan = false;
    });
  }

  function isGroupOpen(code: string): boolean {
    if (serverQuery.trim().length > 0) return true;
    return Boolean(expandedCountries[code]);
  }

  function toggleCountry(code: string) {
    expandedCountries = { ...expandedCountries, [code]: !expandedCountries[code] };
  }

  async function handleImport() {
    if (importing || !importText.trim()) return;
    importError = null;
    importing = true;
    try {
      await onImportInput(importText);
      importText = '';
      showHint('Импортировано');
    } catch (err) {
      importError = err instanceof Error ? err.message : String(err);
    } finally {
      importing = false;
    }
  }

  async function handleRefreshActiveProfile() {
    if (!activeProfile || refreshingProfile) return;
    refreshingProfile = true;
    importError = null;
    try {
      await onRefreshProfile(activeProfile.index);
      showHint('Подписка обновлена');
    } catch (err) {
      importError = err instanceof Error ? err.message : String(err);
    } finally {
      refreshingProfile = false;
    }
  }

  async function commitRename() {
    if (renamingProfileIndex === null) return;
    const idx = renamingProfileIndex;
    const val = renameDraft.trim();
    renamingProfileIndex = null;
    if (!val) return;
    await onRenameProfile(idx, val);
    showHint('Переименовано');
  }

  async function setAppAction(filePath: string, name: string, action: 'auto' | 'vpn' | 'direct' | 'block') {
    ruleError = null;
    try {
      if (action === 'auto') await onRemoveRule('app', filePath);
      else await onUpsertRule('app', filePath, action, name);
    } catch (err) {
      ruleError = err instanceof Error ? err.message : String(err);
    }
  }

  async function setServiceAction(id: string, label: string, action: 'auto' | 'vpn' | 'direct' | 'block') {
    ruleError = null;
    try {
      if (action === 'auto') await onRemoveRule('set', id);
      else await onUpsertRule('set', id, action, label);
    } catch (err) {
      ruleError = err instanceof Error ? err.message : String(err);
    }
  }

  async function addCustomDomainRule() {
    const raw = domainInput.trim();
    if (!raw) return;
    ruleError = null;
    const kind = raw.includes('/') && /\d/.test(raw) ? 'cidr' : 'domain';
    const target = raw.replace(/^\*\./, '');
    try {
      await onUpsertRule(kind, target, domainAction, raw);
      domainInput = '';
      showHint('Правило добавлено');
    } catch (err) {
      ruleError = err instanceof Error ? err.message : String(err);
    }
  }

  function selectedAppsForPreset(): string[] {
    return routeEntries.filter((r) => r.kind === 'app' || r.kind === 'process').map((r) => r.target);
  }

  function copyLogs() {
    const text = logs
      .map((l) => `[${new Date(l.timestamp_ms).toLocaleTimeString()}] ${l.source}: ${l.message}`)
      .join('\n');
    void navigator.clipboard?.writeText(text);
    showHint('Логи скопированы');
  }

  function patchPrefs(mutator: (draft: Preferences) => void) {
    if (!prefs) return;
    const copy: Preferences = JSON.parse(JSON.stringify(prefs));
    mutator(copy);
    onUpdatePrefs(copy);
  }
</script>

<!-- Frameless Spatial Layer: единое чистое полотно со световой нитью-разделителем -->
<div class="flex h-full min-w-0 flex-1 flex-row">
  <div class="vertical-hairline my-4 shrink-0"></div>
  <div class="flex h-full min-w-0 flex-1 flex-col pl-5 pr-4 pb-3">
  <!-- Невесомая pill-навигация (sentence case) -->
  <nav class="flex shrink-0 items-center justify-between gap-3 pt-1 pb-4">
    <div class="seg-track relative grid w-full max-w-[560px] grid-cols-4 rounded-full p-1">
      <div
        class="seg-pill pointer-events-none absolute top-1 bottom-1 left-1 rounded-full"
        style:width="calc((100% - 8px) / 4)"
        style:transform={`translate3d(${activeTabIndex * 100}%, 0, 0)`}
        style:transition={animate ? 'transform 300ms cubic-bezier(0.22, 1, 0.36, 1), background 380ms ease, border-color 380ms ease, box-shadow 380ms ease' : 'none'}
      ></div>
      {#each tabs as tab (tab.id)}
        <button
          type="button"
          onclick={() => onSelectTab(tab.id)}
          class="relative z-10 cursor-pointer rounded-full py-1.5 text-[11.5px] font-semibold transition-colors"
          style:color={activeTab === tab.id ? 'var(--accent-ink)' : 'var(--text-muted)'}
        >
          {tab.label}
        </button>
      {/each}
    </div>

    {#if copiedHint}
      <span class="shrink-0 text-[11px] font-medium" style:color="var(--accent-strong)">
        {copiedHint}
      </span>
    {/if}
  </nav>

  <div class="pro-content thin-scroll min-h-0 flex-1 overflow-y-auto pr-2 pb-6">
    {#key activeTab}
      <div
        in:fly={{ y: 8, duration: animate ? 200 : 0, easing: cubicOut }}
        class="flex min-h-full w-full flex-col gap-4"
      >
        {#if activeTab === 'servers'}
          <!-- Шапка подписки: воздух, тонкая линия трафика, действия без коробок -->
          {#if activeProfile}
            <div class="flex flex-col gap-2.5">
              <div class="flex flex-wrap items-center justify-between gap-2">
                <div class="flex flex-wrap items-baseline gap-2.5">
                  {#each profiles as p (p.index)}
                    <button
                      type="button"
                      onclick={() => onSelectProfile(p.index)}
                      class="font-display cursor-pointer text-[19px] font-semibold tracking-[-0.03em] transition-opacity"
                      style:color={p.active ? 'var(--text-primary)' : 'var(--text-muted)'}
                      style:opacity={p.active ? 1 : 0.55}
                    >
                      {p.name}
                    </button>
                  {/each}
                  <span class="font-mono-num text-[11.5px] text-[var(--text-muted)]">
                    {pluralNodes(activeProfile.server_count)}
                    {#if activeProfileExpiry} · до {activeProfileExpiry}{/if}
                  </span>
                </div>

                <div class="flex items-center gap-1">
                  <button
                    type="button"
                    onclick={() => onShowQr(activeProfile.name, activeProfile.input)}
                    class="spatial-btn flex h-7 w-7 cursor-pointer items-center justify-center"
                    title="QR-код подписки"
                    aria-label="QR-код подписки"
                  >
                    <svg width="13" height="13" viewBox="0 0 24 24" fill="none">
                      <rect x="3" y="3" width="7" height="7" rx="1.2" stroke="currentColor" stroke-width="2" />
                      <rect x="14" y="3" width="7" height="7" rx="1.2" stroke="currentColor" stroke-width="2" />
                      <rect x="3" y="14" width="7" height="7" rx="1.2" stroke="currentColor" stroke-width="2" />
                      <path d="M14 14h3v3h-3zM18 18h3v3h-3z" stroke="currentColor" stroke-width="2" />
                    </svg>
                  </button>
                  {#if activeProfileIsSub}
                    <button
                      type="button"
                      disabled={refreshingProfile}
                      onclick={handleRefreshActiveProfile}
                      class="spatial-btn flex h-7 w-7 cursor-pointer items-center justify-center text-xs disabled:opacity-50"
                      title="Обновить подписку"
                      aria-label="Обновить подписку"
                    >
                      <span class={refreshingProfile ? 'orb-ring-spin inline-block' : ''}>↻</span>
                    </button>
                  {/if}
                  <button
                    type="button"
                    onclick={() => {
                      renamingProfileIndex = activeProfile.index;
                      renameDraft = activeProfile.name;
                    }}
                    class="spatial-btn flex h-7 w-7 cursor-pointer items-center justify-center text-[11px]"
                    title="Переименовать"
                    aria-label="Переименовать"
                  >
                    ✎
                  </button>
                  <button
                    type="button"
                    onclick={() => void onDeleteProfile(activeProfile.index)}
                    class="flex h-7 w-7 cursor-pointer items-center justify-center rounded-full text-sm text-[var(--text-muted)] transition hover:bg-rose-500/20 hover:text-rose-300"
                    title="Удалить профиль"
                    aria-label="Удалить профиль"
                  >
                    ×
                  </button>
                </div>
              </div>

              {#if activeProfile.total > 0}
                <div class="flex items-center gap-3">
                  <div class="h-1 flex-1 overflow-hidden rounded-full bg-white/[0.08]">
                    <div
                      class="accent-transition h-full rounded-full"
                      style:width={`${activeTrafficPct.toFixed(1)}%`}
                      style:background-color="var(--accent)"
                    ></div>
                  </div>
                  <span class="font-mono-num shrink-0 text-[10.5px] text-[var(--text-muted)]">
                    {formatBytes(activeTrafficUsed)} из {formatBytes(activeProfile.total)}
                  </span>
                </div>
              {/if}

              {#if renamingProfileIndex !== null}
                <div class="flex gap-2">
                  <input
                    type="text"
                    bind:value={renameDraft}
                    onkeydown={(e) => {
                      if (e.key === 'Enter') void commitRename();
                      if (e.key === 'Escape') renamingProfileIndex = null;
                    }}
                    class="spatial-input min-w-0 flex-1 rounded-full px-3.5 py-1.5 text-xs"
                  />
                  <button
                    type="button"
                    onclick={() => void commitRename()}
                    class="cursor-pointer rounded-full px-3.5 py-1.5 text-[11px] font-semibold"
                    style:background-color="var(--accent)"
                    style:color="var(--accent-fg)"
                  >
                    Сохранить
                  </button>
                </div>
              {/if}
            </div>
          {/if}

          <!-- Поиск + импорт + пинг в одной воздушной линии -->
          <div class="flex flex-wrap items-center gap-2">
            <input
              type="text"
              bind:value={serverQuery}
              placeholder="Найти страну, город или протокол…"
              class="spatial-input min-w-[170px] flex-1 rounded-full px-4 py-2 text-[12.5px]"
            />
            <button
              type="button"
              disabled={pinging || servers.length === 0}
              onclick={onPingAll}
              class="spatial-btn cursor-pointer px-4 py-2 text-[11.5px] font-medium disabled:opacity-50"
            >
              {pinging ? 'Замер…' : 'Пинг'}
            </button>
          </div>

          {#if pingWarning}
            <p class="text-[11px] leading-snug text-amber-200/85">
              {pingWarning}
            </p>
          {/if}

          <!-- Минималистичная строка фильтров и сортировки -->
          <div class="flex flex-wrap items-center justify-between gap-2 text-[11.5px]">
            <div class="flex items-center gap-3">
              {#each [
                { id: 'countries', label: 'По странам' },
                { id: 'all', label: 'Все' },
                { id: 'favorites', label: 'Избранное' },
              ] as v (v.id)}
                <button
                  type="button"
                  onclick={() => (serverView = v.id as 'countries' | 'all' | 'favorites')}
                  class="cursor-pointer font-medium transition-colors"
                  style:color={serverView === v.id ? 'var(--accent-strong)' : 'var(--text-muted)'}
                >
                  {v.label}
                </button>
              {/each}
            </div>
            <div class="flex items-center gap-3">
              {#each [
                { id: 'ping', label: 'По пингу' },
                { id: 'country', label: 'По стране' },
                { id: 'order', label: 'По порядку' },
              ] as s (s.id)}
                <button
                  type="button"
                  onclick={() => (serverSort = s.id as 'ping' | 'country' | 'order')}
                  class="cursor-pointer font-medium transition-colors"
                  style:color={serverSort === s.id ? 'var(--accent-strong)' : 'var(--text-muted)'}
                >
                  {s.label}
                </button>
              {/each}
            </div>
          </div>

          <!-- Frameless список стран / узлов (Arc / Raycast style: подсветка только при hover) -->
          {#if serverView === 'countries'}
            <div class="location-grid flex flex-col gap-0.5">
              {#each countryGroups as group (group.code)}
                <div>
                  <div class="spatial-row flex items-center justify-between gap-3 px-2.5 py-2.5">
                    <button
                      type="button"
                      onclick={() => toggleCountry(group.code)}
                      class="flex min-w-0 flex-1 cursor-pointer items-center gap-3 text-left"
                    >
                      <FlagBadge code={group.code} {assetCache} size="sm" showFlags={prefs?.Flags ?? true} />
                      <span class="truncate text-[14px] font-medium text-[var(--text-primary)]">
                        {group.name}
                      </span>
                      <span class="text-[11px] text-[var(--text-muted)]">
                        {group.items.length}
                      </span>
                    </button>

                    <div class="flex shrink-0 items-center gap-2.5">
                      {#if group.bestLatency !== null}
                        <span class="font-mono-num text-[11.5px] font-semibold" style:color={latencyColor(group.bestLatency, isLightTheme)}>
                          {group.bestLatency} ms
                        </span>
                      {/if}
                      <button
                        type="button"
                        onclick={() => onSelectServer(group.bestIndex)}
                        class="spatial-btn cursor-pointer px-2.5 py-1 text-[10.5px] font-medium"
                      >
                        Лучший
                      </button>
                      <button
                        type="button"
                        onclick={() => toggleCountry(group.code)}
                        class="cursor-pointer px-1 text-xs text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                        aria-label="Раскрыть"
                      >
                        {isGroupOpen(group.code) ? '▾' : '›'}
                      </button>
                    </div>
                  </div>

                  {#if isGroupOpen(group.code)}
                    <div class="mb-1 ml-9 flex flex-col gap-0.5 border-l border-[var(--surface-hairline)] pl-3">
                      {#each group.items as s (s.index)}
                        <div class="spatial-row flex items-center justify-between gap-2 px-2.5 py-1.5 {s.active ? 'spatial-row-active' : ''}">
                          <button
                            type="button"
                            onclick={() => onSelectServer(s.index)}
                            class="flex min-w-0 flex-1 cursor-pointer items-baseline gap-2 text-left"
                          >
                            <span class="truncate text-[12.5px] font-medium text-[var(--text-primary)]">
                              {stripFlagEmojis(s.name) || s.host}
                            </span>
                            <span class="shrink-0 text-[10px] text-[var(--text-muted)]">{s.protocol}</span>
                          </button>

                          <div class="flex shrink-0 items-center gap-2">
                            {#if prefs?.Bars ?? true}
                              {#key s.favorite_key}
                                <PingSignal server={s} {pinging} {onPingServer} light={isLightTheme} />
                              {/key}
                            {/if}
                            <span
                              class="font-mono-num min-w-[46px] text-right text-[11px] font-medium"
                              style:color={s.udp_only ? 'var(--accent-strong)' : latencyColor(s.latency_ms, isLightTheme)}
                            >
                              {s.udp_only ? 'UDP' : s.latency_ms !== null ? `${s.latency_ms} ms` : '—'}
                            </span>
                            <button
                              type="button"
                              onclick={() => onShowQr(stripFlagEmojis(s.name) || s.host, s.raw_uri)}
                              class="cursor-pointer p-1 text-[var(--text-muted)] hover:text-[var(--accent-strong)]"
                              title="QR"
                              aria-label="QR"
                            >
                              <svg width="11" height="11" viewBox="0 0 24 24" fill="none">
                                <rect x="3" y="3" width="7" height="7" rx="1" stroke="currentColor" stroke-width="2" />
                                <rect x="14" y="3" width="7" height="7" rx="1" stroke="currentColor" stroke-width="2" />
                                <rect x="3" y="14" width="7" height="7" rx="1" stroke="currentColor" stroke-width="2" />
                                <path d="M14 14h3v3h-3zM18 18h3v3h-3z" stroke="currentColor" stroke-width="2" />
                              </svg>
                            </button>
                            <button
                              type="button"
                              onclick={() => onToggleFavorite(s.index)}
                              class="cursor-pointer px-1 text-xs"
                              style:color={s.favorite ? 'var(--accent-strong)' : 'var(--text-muted)'}
                              aria-label="Избранное"
                            >
                              {s.favorite ? '★' : '☆'}
                            </button>
                          </div>
                        </div>
                      {/each}
                    </div>
                  {/if}
                </div>
              {:else}
                <p class="py-8 text-center text-xs text-[var(--text-muted)]">
                  Нет серверов — вставьте ссылку подписки ниже.
                </p>
              {/each}
            </div>
          {:else}
            <div class="location-grid flex flex-col gap-0.5">
              {#each sortedFilteredServers as s (s.index)}
                <div class="spatial-row flex items-center justify-between gap-3 px-2.5 py-2 {s.active ? 'spatial-row-active' : ''}">
                  <button
                    type="button"
                    onclick={() => onSelectServer(s.index)}
                    class="flex min-w-0 flex-1 cursor-pointer items-center gap-3 text-left"
                  >
                    <FlagBadge code={s.country_code} {assetCache} size="sm" showFlags={prefs?.Flags ?? true} />
                    <div class="min-w-0 flex-1">
                      <p class="truncate text-[13px] font-medium text-[var(--text-primary)]">
                        {stripFlagEmojis(s.name) || s.host}
                      </p>
                      <p class="truncate text-[10.5px] text-[var(--text-muted)]">
                        {s.country_name} · {s.protocol}
                      </p>
                    </div>
                  </button>
                  <div class="flex shrink-0 items-center gap-2">
                    <span
                      class="font-mono-num text-[11px] font-semibold"
                      style:color={s.udp_only ? 'var(--accent-strong)' : latencyColor(s.latency_ms, isLightTheme)}
                    >
                      {s.udp_only ? 'UDP' : s.latency_ms !== null ? `${s.latency_ms} ms${pingSuffix ? ` ${pingSuffix}` : ''}` : '—'}
                    </span>
                    <button
                      type="button"
                      onclick={() => onShowQr(stripFlagEmojis(s.name) || s.host, s.raw_uri)}
                      class="cursor-pointer p-1 text-[var(--text-muted)] hover:text-[var(--accent-strong)]"
                      aria-label="QR"
                    >
                      <svg width="11" height="11" viewBox="0 0 24 24" fill="none">
                        <rect x="3" y="3" width="7" height="7" rx="1" stroke="currentColor" stroke-width="2" />
                        <rect x="14" y="3" width="7" height="7" rx="1" stroke="currentColor" stroke-width="2" />
                        <rect x="3" y="14" width="7" height="7" rx="1" stroke="currentColor" stroke-width="2" />
                        <path d="M14 14h3v3h-3zM18 18h3v3h-3z" stroke="currentColor" stroke-width="2" />
                      </svg>
                    </button>
                    <button
                      type="button"
                      onclick={() => onToggleFavorite(s.index)}
                      class="cursor-pointer px-1 text-xs"
                      style:color={s.favorite ? 'var(--accent-strong)' : 'var(--text-muted)'}
                      aria-label="Избранное"
                    >
                      {s.favorite ? '★' : '☆'}
                    </button>
                  </div>
                </div>
              {:else}
                <p class="py-8 text-center text-xs text-[var(--text-muted)]">Ничего не найдено.</p>
              {/each}
            </div>
          {/if}

          <!-- Ненавязчивая строка добавления новой подписки -->
          <div class="flex items-center gap-2 border-t border-[var(--surface-hairline)] pt-4">
            <input
              type="text"
              bind:value={importText}
              onkeydown={(e) => {
                if (e.key === 'Enter') void handleImport();
              }}
              placeholder="Вставьте https:// подписку или vless:// ключ…"
              class="spatial-input min-w-0 flex-1 rounded-full px-4 py-2 text-xs"
            />
            <button
              type="button"
              disabled={importing || !importText.trim()}
              onclick={handleImport}
              class="cursor-pointer rounded-full px-4 py-2 text-[11px] font-semibold transition hover:brightness-110 active:scale-95 disabled:opacity-45"
              style:background-color="var(--accent)"
              style:color="var(--accent-fg)"
            >
              {importing ? 'Загрузка…' : 'Добавить'}
            </button>
          </div>
          {#if importError}
            <p class="text-[11px] text-rose-300">{importError}</p>
          {/if}

        {:else if activeTab === 'routing'}
          <!-- Профили маршрутизации + быстрый пресет -->
          {#if prefs && prefs.Routing.profiles.length > 0}
            <div class="flex flex-wrap items-center justify-between gap-3">
              <div class="flex flex-wrap items-center gap-4">
                {#each prefs.Routing.profiles as rp, i (i)}
                  <button
                    type="button"
                    onclick={() => void onSelectRouteProfile(i)}
                    class="font-display cursor-pointer text-[15px] font-semibold transition-colors"
                    style:color={prefs.Routing.current === i ? 'var(--text-primary)' : 'var(--text-muted)'}
                  >
                    {rp.name}
                  </button>
                {/each}
              </div>
              <div class="flex items-center gap-1.5">
                <button
                  type="button"
                  onclick={() => onApplyPreset('bypass_lan_and_ru' as SmartPreset, selectedAppsForPreset())}
                  class="spatial-btn cursor-pointer px-3 py-1 text-[11px] font-medium"
                >
                  Обход LAN и РФ
                </button>
                <ImpactPopover
                  title="Обход LAN и РФ"
                  whenOn="Если банки, Госуслуги и локальные устройства в Wi-Fi должны работать напрямую без VPN."
                  whenOff="Если нужен полный туннель для всего ПК без исключений (например, в чужой сети)."
                  chips={[
                    { label: 'Банки/РФ', value: 'быстрее', tone: 'good' },
                    { label: 'Приватность', value: 'сплит', tone: 'neutral' },
                    { label: 'CPU/RAM', value: '~0%', tone: 'good' },
                  ]}
                  {animate}
                />
              </div>
            </div>
          {/if}

          <div class="flex items-center justify-between border-b border-[var(--surface-hairline)] pb-2.5">
            <div class="flex items-center gap-4 text-[12px] font-medium">
              <button
                type="button"
                onclick={() => (routingSubtab = 'apps')}
                class="cursor-pointer transition-colors"
                style:color={routingSubtab === 'apps' ? 'var(--accent-strong)' : 'var(--text-muted)'}
              >
                Приложения
              </button>
              <button
                type="button"
                onclick={() => (routingSubtab = 'domains')}
                class="cursor-pointer transition-colors"
                style:color={routingSubtab === 'domains' ? 'var(--accent-strong)' : 'var(--text-muted)'}
              >
                Сервисы и домены
              </button>
            </div>
            {#if routingSubtab === 'apps'}
              <div class="flex items-center gap-2">
                <button
                  type="button"
                  onclick={() => void onPickExe()}
                  class="cursor-pointer text-[11.5px] font-medium"
                  style:color="var(--accent-strong)"
                >
                  + Добавить .exe
                </button>
                <button
                  type="button"
                  onclick={onRefreshApps}
                  class="spatial-btn cursor-pointer px-3 py-1 text-[11px]"
                >
                  Обновить
                </button>
              </div>
            {/if}
          </div>

          {#if ruleError}
            <p class="text-[11px] text-rose-300">{ruleError}</p>
          {/if}

          {#if routingSubtab === 'apps'}
            <div class="flex flex-wrap items-center gap-3">
              <input
                type="text"
                bind:value={appQuery}
                placeholder="Поиск приложения…"
                class="spatial-input min-w-[160px] flex-1 rounded-full px-4 py-1.5 text-xs"
              />
              <div class="flex items-center gap-3 text-[11px]">
                {#each [
                  { id: 'all', label: `Все (${apps.length})` },
                  { id: 'active', label: `Правила (${activeAppRulesMap.size})` },
                  { id: 'running', label: 'Запущенные' },
                ] as f (f.id)}
                  <button
                    type="button"
                    onclick={() => (appFilter = f.id as 'all' | 'active' | 'running')}
                    class="cursor-pointer font-medium transition-colors"
                    style:color={appFilter === f.id ? 'var(--accent-strong)' : 'var(--text-muted)'}
                  >
                    {f.label}
                  </button>
                {/each}
              </div>
            </div>

            <div class="flex flex-col gap-0.5">
              {#each mergedApps as app (app.path_hash)}
                <div class="spatial-row flex items-center justify-between gap-3 px-2.5 py-2 {activeAppRulesMap.has(app.file_name.toLowerCase()) ? 'spatial-row-active' : ''}">
                  <div class="flex min-w-0 items-center gap-2.5">
                    <AppIcon pathHash={app.path_hash} fileName={app.file_name} {assetCache} />
                    <div class="min-w-0">
                      <div class="flex items-center gap-1.5">
                        <p class="truncate text-[13px] font-medium text-[var(--text-primary)]">{app.name}</p>
                        {#if app.running}
                          <span class="h-1.5 w-1.5 shrink-0 rounded-full bg-emerald-400"></span>
                        {/if}
                      </div>
                      <p class="truncate text-[10px] text-[var(--text-muted)]">{app.file_name}</p>
                    </div>
                  </div>
                  <div class="flex shrink-0 items-center gap-1 text-[10.5px]">
                    {#each [
                      { id: 'auto', label: 'Авто' },
                      { id: 'vpn', label: 'VPN' },
                      { id: 'direct', label: 'Прямо' },
                      { id: 'block', label: 'Блок' },
                    ] as opt (opt.id)}
                      <button
                        type="button"
                        onclick={() => void setAppAction(app.file_name, app.name, opt.id as 'auto' | 'vpn' | 'direct' | 'block')}
                        class="cursor-pointer rounded-full px-2 py-0.5 font-medium transition-colors"
                        style:background-color={(activeAppRulesMap.get(app.file_name.toLowerCase()) ?? 'auto') === opt.id ? 'var(--accent-soft)' : 'transparent'}
                        style:color={(activeAppRulesMap.get(app.file_name.toLowerCase()) ?? 'auto') === opt.id ? 'var(--accent-strong)' : 'var(--text-muted)'}
                      >
                        {opt.label}
                      </button>
                    {/each}
                  </div>
                </div>
              {:else}
                <p class="py-8 text-center text-xs text-[var(--text-muted)]">Приложения не найдены.</p>
              {/each}
            </div>
          {:else}
            <div class="flex flex-col gap-0.5">
              {#each builtinServices as svc (svc.id)}
                <div class="spatial-row flex items-center justify-between gap-3 px-2.5 py-2.5">
                  <div>
                    <p class="text-[13.5px] font-medium text-[var(--text-primary)]">{svc.label}</p>
                    <p class="text-[11px] text-[var(--text-muted)]">{svc.desc}</p>
                  </div>
                  <div class="flex shrink-0 items-center gap-1 text-[10.5px]">
                    {#each [
                      { id: 'auto', label: 'Авто' },
                      { id: 'vpn', label: 'VPN' },
                      { id: 'direct', label: 'Прямо' },
                      { id: 'block', label: 'Блок' },
                    ] as opt (opt.id)}
                      <button
                        type="button"
                        onclick={() => void setServiceAction(svc.id, svc.label, opt.id as 'auto' | 'vpn' | 'direct' | 'block')}
                        class="cursor-pointer rounded-full px-2.5 py-1 font-medium transition-colors"
                        style:background-color={(activeServiceRulesMap.get(svc.id.toLowerCase()) ?? 'auto') === opt.id ? 'var(--accent-soft)' : 'transparent'}
                        style:color={(activeServiceRulesMap.get(svc.id.toLowerCase()) ?? 'auto') === opt.id ? 'var(--accent-strong)' : 'var(--text-muted)'}
                      >
                        {opt.label}
                      </button>
                    {/each}
                  </div>
                </div>
              {/each}
            </div>

            <div class="flex items-center gap-2 pt-2">
              <input
                type="text"
                bind:value={domainInput}
                onkeydown={(e) => {
                  if (e.key === 'Enter') void addCustomDomainRule();
                }}
                placeholder="example.com, *.ru или 10.0.0.0/8"
                class="spatial-input min-w-0 flex-1 rounded-full px-4 py-2 text-xs"
              />
              <GlassDropdown
                options={domainActionOptions}
                value={domainAction}
                compact
                isLight={isLightTheme}
                {animate}
                ariaLabel="Действие правила"
                onChange={(v) => (domainAction = v as 'vpn' | 'direct' | 'block')}
              />
              <button
                type="button"
                onclick={() => void addCustomDomainRule()}
                class="cursor-pointer rounded-full px-4 py-2 text-[11px] font-semibold"
                style:background-color="var(--accent)"
                style:color="var(--accent-fg)"
              >
                Добавить
              </button>
            </div>

            {#if customDomainRules.length > 0}
              <div class="flex flex-col gap-0.5">
                {#each customDomainRules as r (`${r.kind}:${r.target}`)}
                  <div class="spatial-row flex items-center justify-between gap-2 px-2.5 py-2 text-xs">
                    <span class="font-mono-num truncate text-[var(--text-primary)]">{r.target}</span>
                    <div class="flex items-center gap-2">
                      <span class="text-[11px] font-medium" style:color="var(--accent-strong)">{r.action}</span>
                      <button
                        type="button"
                        onclick={() => void onRemoveRule(r.kind, r.target)}
                        class="cursor-pointer px-1 text-sm text-[var(--text-muted)] hover:text-rose-300"
                      >
                        ×
                      </button>
                    </div>
                  </div>
                {/each}
              </div>
            {/if}
          {/if}

        {:else if activeTab === 'connections'}
          <div class="flex flex-col gap-3">
            <div class="flex items-center justify-between">
              <h3 class="font-display text-[15px] font-semibold text-[var(--text-primary)]">Доступность сервисов</h3>
              <button
                type="button"
                disabled={probingServices}
                onclick={onProbeServices}
                class="spatial-btn cursor-pointer px-3.5 py-1.5 text-[11px] font-medium disabled:opacity-50"
              >
                {probingServices ? 'Проверка…' : 'Проверить'}
              </button>
            </div>

            {#if servicePulse.length > 0}
              <div class="flex flex-col gap-0.5">
                {#each servicePulse as item (item.name)}
                  <div class="spatial-row flex items-center justify-between px-2.5 py-2">
                    <div class="flex items-center gap-2.5">
                      <span
                        class="h-2 w-2 rounded-full"
                        style:background-color={item.ok ? '#6ee7b7' : '#fb7185'}
                      ></span>
                      <span class="text-[13px] font-medium text-[var(--text-primary)]">{item.name}</span>
                    </div>
                    <span class="font-mono-num text-[11.5px] text-[var(--text-secondary)]">
                      {item.latency_ms !== null ? `${item.latency_ms} ms` : 'Недоступен'}
                    </span>
                  </div>
                {/each}
              </div>
            {:else}
              <p class="text-[12px] text-[var(--text-muted)]">
                Проверяет YouTube, Discord, ChatGPT, GitHub и Telegram Web.
              </p>
            {/if}
          </div>

          <div class="flex flex-col gap-2 border-t border-[var(--surface-hairline)] pt-4">
            <div class="flex items-center justify-between">
              <h3 class="font-display text-[15px] font-semibold text-[var(--text-primary)]">
                Активные потоки ({flows.length})
              </h3>
              <button
                type="button"
                onclick={onRefreshConnections}
                class="spatial-btn cursor-pointer px-3.5 py-1.5 text-[11px] font-medium"
              >
                Обновить
              </button>
            </div>

            <div class="flex flex-col gap-0.5">
              {#each flows as flow, i (i)}
                <div class="spatial-row flex items-center justify-between gap-2 px-2.5 py-2 text-xs">
                  <div class="min-w-0">
                    <p class="truncate font-medium text-[var(--text-primary)]">
                      {flow.metadata.host || `${flow.metadata.destinationIP}:${flow.metadata.destinationPort}`}
                    </p>
                    <p class="truncate text-[10.5px] text-[var(--text-muted)]">
                      {flow.metadata.process || 'Система'} · {flow.metadata.network.toUpperCase()}
                    </p>
                  </div>
                  <div class="font-mono-num shrink-0 text-right text-[11px] text-[var(--text-secondary)]">
                    ↓ {formatBytes(flow.download)}
                  </div>
                </div>
              {:else}
                <p class="py-4 text-[12px] text-[var(--text-muted)]">
                  Нет активных потоков.
                </p>
              {/each}
            </div>
          </div>

        {:else}
          <!-- Система: Умный советник и Автопилот + 4 логические карточки -->
          {#if prefs}
            <section class="settings-card flex items-center justify-between gap-3">
              <div>
                <h3 class="font-display text-[13.5px] font-semibold text-[var(--text-primary)]">Gudini {version}</h3>
                <p class="text-xs text-[var(--text-secondary)]">Автоматическая проверка при запуске</p>
              </div>
              <button class="rounded-xl bg-[var(--surface-hover)] px-4 py-2 text-[13px] font-semibold text-[var(--accent-strong)]" onclick={() => window.dispatchEvent(new Event('gudini-check-update'))}>Проверить</button>
            </section>
            <!-- Карточка 0: Умный советник и Автопилот -->
            <section class="settings-card settings-card-accent flex flex-col gap-3">
              <div class="flex flex-wrap items-center justify-between gap-2">
                <div class="flex items-center gap-2">
                  <svg width="15" height="15" viewBox="0 0 24 24" fill="none" style:color="var(--accent-strong)" aria-hidden="true">
                    <path d="M12 3l1.9 5.1L19 10l-5.1 1.9L12 17l-1.9-5.1L5 10l5.1-1.9L12 3z" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" />
                  </svg>
                  <h3 class="font-display text-[13.5px] font-semibold text-[var(--text-primary)]">Умный советник и Автопилот</h3>
                </div>
                <div class="flex items-center gap-1.5">
                  {#if advisorReport && !advisorReport.autopilot.enabled}
                    <button
                      type="button"
                      onclick={() => onApplyAdvice({ kind: 'switch_to_autopilot' }, 'autopilot-enable')}
                      class="cursor-pointer rounded-full px-2.5 py-1 text-[10.5px] font-semibold transition hover:brightness-110"
                      style:background-color="var(--accent)"
                      style:color="var(--accent-fg)"
                    >
                      Включить Автопилот
                    </button>
                  {/if}
                  <button
                    type="button"
                    onclick={onRefreshAdvisor}
                    class="spatial-btn cursor-pointer px-2.5 py-1 text-[10.5px] font-medium"
                  >
                    Обновить анализ
                  </button>
                </div>
              </div>

              {#if advisorReport}
                <div
                  class="flex flex-wrap items-center justify-between gap-2 rounded-2xl px-3 py-2 text-[11px]"
                  style:background-color="var(--well-bg)"
                >
                  <div class="flex items-center gap-2">
                    <span
                      class="h-2 w-2 rounded-full"
                      style:background-color={advisorReport.autopilot.enabled ? '#34d399' : 'var(--text-muted)'}
                    ></span>
                    <span class="font-medium text-[var(--text-primary)]">
                      {advisorReport.autopilot.enabled ? autopilotPhaseLabel(advisorReport.autopilot.phase) : 'Режим «Авто» выключен'}
                    </span>
                  </div>
                  <span class="font-mono-num text-[10px] text-[var(--text-muted)]">
                    Анти-флаппинг: 3 замера · 90s кулдаун · {advisorReport.autopilot.switches_last_10m}/3 за 10м
                  </span>
                </div>
                {#if advisorReport.autopilot.last_action}
                  <p class="text-[11px] text-[var(--text-secondary)]">
                    {advisorReport.autopilot.last_action}
                  </p>
                {/if}

                {#if advisorReport.advices.length > 0}
                  <div class="flex flex-col gap-2">
                    {#each advisorReport.advices as adv (adv.id)}
                      <div
                        class="flex flex-col gap-1.5 rounded-2xl border border-[var(--surface-hairline)] p-3"
                        style:background-color="var(--control-bg)"
                      >
                        <div class="flex flex-wrap items-start justify-between gap-2">
                          <div class="min-w-0 flex-1">
                            <div class="flex items-center gap-1.5">
                              <span
                                class="rounded-full px-1.5 py-0.5 text-[9.5px] font-semibold"
                                style:background-color={adv.severity === 'critical' ? 'rgba(244,63,94,0.16)' : adv.severity === 'warning' ? 'rgba(245,158,11,0.16)' : 'var(--accent-soft)'}
                                style:color={adv.severity === 'critical' ? (isLightTheme ? '#be123c' : '#fb7185') : adv.severity === 'warning' ? (isLightTheme ? '#b45309' : '#fbbf24') : 'var(--accent-strong)'}
                              >
                                {adv.category}
                              </span>
                              <p class="truncate text-[12px] font-semibold text-[var(--text-primary)]">{adv.title}</p>
                            </div>
                            <p class="mt-1 text-[10.5px] leading-snug text-[var(--text-secondary)]">{adv.symptom}</p>
                            <p class="mt-0.5 text-[10.5px] leading-snug text-[var(--text-muted)]">{adv.impact}</p>
                          </div>
                          <button
                            type="button"
                            disabled={applyingAdviceId === adv.id}
                            onclick={() => onApplyAdvice(adv.action, adv.id)}
                            class="shrink-0 cursor-pointer rounded-full px-3 py-1.5 text-[10.5px] font-semibold transition hover:brightness-110 active:scale-95 disabled:opacity-50"
                            style:background-color="var(--accent)"
                            style:color="var(--accent-fg)"
                          >
                            {applyingAdviceId === adv.id ? 'Применяю…' : adv.action_label}
                          </button>
                        </div>
                      </div>
                    {/each}
                  </div>
                {:else}
                  <p class="text-[11.5px] text-emerald-400">
                    ✓ Конфликтов и узких мест не обнаружено — конфигурация оптимальна.
                  </p>
                {/if}
              {/if}
            </section>

            <!-- Карточка 1: Палитра и Пространство -->
            <section class="settings-card flex flex-col gap-3">
              <div class="flex flex-wrap items-center justify-between gap-2">
                <div class="flex items-center gap-2">
                  <svg width="15" height="15" viewBox="0 0 24 24" fill="none" style:color="var(--accent-strong)" aria-hidden="true">
                    <circle cx="12" cy="12" r="9" stroke="currentColor" stroke-width="1.75" />
                    <circle cx="9" cy="10" r="1.4" fill="currentColor" />
                    <circle cx="14.5" cy="9" r="1.4" fill="currentColor" />
                    <circle cx="15" cy="14" r="1.4" fill="currentColor" />
                  </svg>
                  <h3 class="font-display text-[13.5px] font-semibold text-[var(--text-primary)]">Палитра и пространство</h3>
                </div>

                <!-- Взаимоисключающий Segmented Control базовой темы: Тёмная | OLED | Светлая -->
                <div
                  class="seg-track relative grid w-[216px] grid-cols-3 rounded-full p-0.5 text-[10.5px] font-semibold"
                  role="group"
                  aria-label="Базовая тема"
                >
                  <div
                    class="seg-pill pointer-events-none absolute top-0.5 bottom-0.5 left-0.5 rounded-full"
                    style:width="calc((100% - 4px) / 3)"
                    style:transform={`translate3d(${themeModeIndex * 100}%, 0, 0)`}
                    style:transition={animate ? 'transform 260ms cubic-bezier(0.22, 1, 0.36, 1), background 380ms ease, border-color 380ms ease, box-shadow 380ms ease' : 'none'}
                  ></div>
                  {#each [
                    { id: 'dark', label: 'Тёмная', idx: 0 },
                    { id: 'oled', label: 'OLED', idx: 1 },
                    { id: 'light', label: 'Светлая', idx: 2 },
                  ] as t (t.id)}
                    <button
                      type="button"
                      onclick={() => setBaseTheme(t.id as 'dark' | 'oled' | 'light')}
                      class="relative z-10 cursor-pointer rounded-full py-1 transition-colors"
                      style:color={themeModeIndex === t.idx ? 'var(--accent-ink)' : 'var(--text-muted)'}
                    >
                      {t.label}
                    </button>
                  {/each}
                </div>
              </div>

              <!-- Режим акцента: Классика | Цвет флага | Пульс сети -->
              <div
                class="seg-track relative grid w-full grid-cols-3 rounded-full p-0.5 text-[10.5px] font-semibold"
                role="group"
                aria-label="Режим акцента"
              >
                <div
                  class="seg-pill pointer-events-none absolute top-0.5 bottom-0.5 left-0.5 rounded-full"
                  style:width="calc((100% - 4px) / 3)"
                  style:transform={`translate3d(${accentModeIndex * 100}%, 0, 0)`}
                  style:transition={animate ? 'transform 260ms cubic-bezier(0.22, 1, 0.36, 1), background 380ms ease, border-color 380ms ease, box-shadow 380ms ease' : 'none'}
                ></div>
                {#each [
                  { id: 'lavender', label: 'Классика', idx: 0 },
                  { id: 'dynamic:flag', label: 'Цвет флага', idx: 1 },
                  { id: 'dynamic:telemetry', label: 'Пульс сети', idx: 2 },
                ] as mode (mode.id)}
                  <button
                    type="button"
                    onclick={() => patchPrefs((p) => (p.Accent = mode.id))}
                    class="relative z-10 cursor-pointer rounded-full py-1 transition-colors"
                    style:color={accentModeIndex === mode.idx ? 'var(--accent-ink)' : 'var(--text-muted)'}
                  >
                    {mode.label}
                  </button>
                {/each}
              </div>

              {#if !prefs.Accent.startsWith('dynamic:')}
                <div class="grid grid-cols-5 gap-1.5">
                  {#each CLASSIC_ACCENTS as c (c.id)}
                    <button
                      type="button"
                      onclick={() => patchPrefs((p) => (p.Accent = c.id))}
                      class="toggle-chip flex-col justify-center gap-1 rounded-2xl px-1.5 py-2 text-[10.5px] font-medium {prefs.Accent === c.id ? 'toggle-chip-on' : ''}"
                      aria-pressed={prefs.Accent === c.id}
                    >
                      <span
                        class="h-4 w-4 rounded-full"
                        style:background={`oklch(0.72 0.18 ${c.hue})`}
                        style:box-shadow={prefs.Accent === c.id ? `0 0 12px oklch(0.72 0.18 ${c.hue} / 0.9)` : 'none'}
                      ></span>
                      <span class="truncate">{c.label}</span>
                    </button>
                  {/each}
                </div>
              {/if}

              <div class="flex flex-col divide-y divide-[var(--surface-hairline)] pt-0.5">
                <div class="flex flex-col gap-2 py-3">
                  <div class="flex items-center justify-between gap-2">
                    <p class="text-[12.5px] font-medium text-[var(--text-primary)]">Производительность</p>
                    <span class="text-[11px] text-[var(--accent-strong)]">{lite ? 'Lite' : 'Полный режим'}</span>
                  </div>
                  <div role="group" aria-label="Производительность" class="seg-track grid grid-cols-3 rounded-full p-0.5">
                    {#each ['auto', 'lite', 'full'] as mode, i}
                      <button
                        type="button"
                        class="perf-option"
                        aria-pressed={(prefs.PerformanceMode ?? 'auto') === mode}
                        onclick={() => patchPrefs((p) => (p.PerformanceMode = mode as Preferences['PerformanceMode']))}
                      >{['Авто', 'Lite', 'Полный'][i]}</button>
                    {/each}
                  </div>
                  <p class="text-[11px] leading-relaxed text-[var(--text-muted)]">
                    Авто включает Lite при 8 ГБ оперативной памяти или меньше. Lite отключает 3D, размытие и анимации.
                  </p>
                </div>
                {#if !lite}
                <div class="setting-row">
                  <div>
                    <p class="text-[12.5px] font-medium text-[var(--text-primary)]">Анимации и 3D-сфера</p>
                    <p class="text-[10.5px] text-[var(--text-muted)]">Космическая плазма WebGL2 и туманность</p>
                  </div>
                  <button
                    type="button"
                    role="switch"
                    aria-checked={prefs.Animate}
                    aria-label="Анимации и 3D-сфера"
                    onclick={() => patchPrefs((p) => (p.Animate = !p.Animate))}
                    class="ios-switch {prefs.Animate ? 'ios-switch-on' : ''}"
                  ><span class="ios-switch-thumb"></span></button>
                </div>

                <div class="setting-row">
                  <div>
                    <p class="text-[12.5px] font-medium text-[var(--text-primary)]">Северное сияние</p>
                    <p class="text-[10.5px] text-[var(--text-muted)]">Деликатные волны Aurora Borealis и мягкое боке</p>
                  </div>
                  <button
                    type="button"
                    role="switch"
                    aria-checked={prefs.Art}
                    aria-label="Северное сияние"
                    onclick={() => patchPrefs((p) => (p.Art = !p.Art))}
                    class="ios-switch {prefs.Art ? 'ios-switch-on' : ''}"
                  ><span class="ios-switch-thumb"></span></button>
                </div>

                {/if}
                <div class="setting-row">
                  <div>
                    <p class="text-[12.5px] font-medium text-[var(--text-primary)]">Палитра команд Ctrl+K</p>
                    <p class="text-[10.5px] text-[var(--text-muted)]">Быстрый переход к серверам и режимам</p>
                  </div>
                  <button
                    type="button"
                    role="switch"
                    aria-checked={prefs.Hotkeys}
                    aria-label="Палитра команд Ctrl+K"
                    onclick={() => patchPrefs((p) => (p.Hotkeys = !p.Hotkeys))}
                    class="ios-switch {prefs.Hotkeys ? 'ios-switch-on' : ''}"
                  ><span class="ios-switch-thumb"></span></button>
                </div>
              </div>
            </section>

            <!-- Карточка 2: Gemini, AI Studio & Antigravity Unlock -->
            <section class="settings-card settings-card-accent flex flex-col gap-2.5">
              <div class="flex items-start justify-between gap-3">
                <div class="min-w-0">
                  <div class="flex items-center gap-2">
                    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" style:color="var(--accent-strong)" aria-hidden="true">
                      <path d="M12 2l2.4 6.6L21 11l-6.6 2.4L12 20l-2.4-6.6L3 11l6.6-2.4L12 2z" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" />
                    </svg>
                    <h3 class="font-display text-[13.5px] font-semibold text-[var(--text-primary)]">Gemini & Antigravity Unlock</h3>
                    <ImpactPopover
                      title="Gemini & Antigravity Unlock"
                      whenOn="Если открываете Gemini, AI Studio, Antigravity, Claude или ChatGPT и видите ошибку региона."
                      whenOff="Если не пользуетесь ИИ-сервисами или ваш основной сервер уже в США/Европе без блокировок."
                      chips={[
                        { label: 'Обход региона', value: '+++', tone: 'good' },
                        { label: 'Пинг', value: 'без влияния', tone: 'good' },
                        { label: 'CPU/RAM', value: '~0%', tone: 'good' },
                      ]}
                      {animate}
                    />
                    {#if prefs.Network.Ai}
                      <span
                        class="rounded-full px-2 py-0.5 text-[9.5px] font-semibold"
                        style:background-color="var(--accent-soft)"
                        style:color="var(--accent-strong)"
                      >
                        Активен
                      </span>
                    {/if}
                  </div>
                  <p class="mt-1 text-[11px] leading-snug text-[var(--text-secondary)]">
                    Форсированный DoH IPv4 без ECS для AI Studio, Gemini, Antigravity (<span class="font-mono-num">cloudcode-pa</span>), Claude и ChatGPT.
                  </p>
                </div>
                <button
                  type="button"
                  role="switch"
                  aria-checked={prefs.Network.Ai}
                  aria-label="Gemini & Antigravity Unlock"
                  onclick={() => patchNetwork((n) => (n.Ai = !n.Ai))}
                  class="ios-switch mt-0.5 {prefs.Network.Ai ? 'ios-switch-on' : ''}"
                ><span class="ios-switch-thumb"></span></button>
              </div>

              {#if prefs.Network.Ai}
                <div class="flex items-center justify-between gap-3 border-t border-[var(--surface-hairline)] pt-2.5">
                  <span class="shrink-0 text-[11.5px] font-medium text-[var(--text-secondary)]">Выделенный AI-узел</span>
                  <div class="min-w-0 max-w-[270px] flex-1">
                    <GlassDropdown
                      options={aiServerOptions}
                      value={prefs.Network.AiServer ?? ''}
                      searchable
                      {assetCache}
                      showFlags={prefs?.Flags ?? true}
                      isLight={isLightTheme}
                      {animate}
                      ariaLabel="Выделенный AI-узел"
                      onChange={(val) => patchNetwork((n) => (n.AiServer = val || null))}
                    />
                  </div>
                </div>
              {/if}
            </section>

            <!-- Карточка 3: Защита от ТСПУ и Утечек -->
            <section class="settings-card flex flex-col gap-2">
              <div class="flex items-center gap-2 pb-1">
                <svg width="15" height="15" viewBox="0 0 24 24" fill="none" style:color="var(--accent-strong)" aria-hidden="true">
                  <path d="M12 3l7 3v5c0 4.5-3 8.5-7 10-4-1.5-7-5.5-7-10V6l7-3z" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round" />
                  <path d="M9.5 12l1.8 1.8 3.5-3.8" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" />
                </svg>
                <h3 class="font-display text-[13.5px] font-semibold text-[var(--text-primary)]">Защита от ТСПУ и утечек</h3>
              </div>

              <div class="flex flex-col divide-y divide-[var(--surface-hairline)]">
                <div class="setting-row">
                  <div>
                    <p class="flex items-center gap-1.5 text-[12.5px] font-medium text-[var(--text-primary)]">
                      <span>Zero-Leak Shield</span>
                      <ImpactPopover
                        title="Zero-Leak Shield"
                        whenOn="В большинстве сетей (особенно в публичном Wi-Fi) для защиты DNS, WebRTC и IPv6 от утечек."
                        whenOff="Только при отладке локальных корпоративных DNS на порту 853."
                        chips={[
                          { label: 'Утечки', value: 'блок 100%', tone: 'good' },
                          { label: 'Пинг', value: 'без влияния', tone: 'good' },
                          { label: 'CPU/RAM', value: '~0%', tone: 'good' },
                        ]}
                        {animate}
                      />
                    </p>
                    <p class="text-[10.5px] text-[var(--text-muted)]">Блок DoT:853, защита WebRTC STUN и IPv4-only DNS</p>
                  </div>
                  <button
                    type="button"
                    role="switch"
                    aria-checked={prefs.Network.StrictShield}
                    aria-label="Zero-Leak Shield"
                    onclick={() => patchNetwork((n) => (n.StrictShield = !n.StrictShield))}
                    class="ios-switch {prefs.Network.StrictShield ? 'ios-switch-on' : ''}"
                  ><span class="ios-switch-thumb"></span></button>
                </div>

                <div class="setting-row">
                  <div>
                    <p class="flex items-center gap-1.5 text-[12.5px] font-medium text-[var(--text-primary)]">
                      <span>TLS Fragmentation (Anti-ТСПУ)</span>
                      <ImpactPopover
                        title="TLS Fragmentation"
                        whenOn="На домашнем Ростелекоме/МТС или мобильном интернете, если сайты открываются через раз."
                        whenOff="Если всё и так летает с пингом 40 ms — сэкономите 10–15 ms на первом открытии сайта."
                        chips={[
                          { label: 'Обход ТСПУ', value: '+++', tone: 'good' },
                          { label: 'Пинг старта', value: '+10–15 ms', tone: 'warn' },
                          { label: 'CPU/RAM', value: '~0%', tone: 'good' },
                        ]}
                        {animate}
                      />
                    </p>
                    <p class="text-[10.5px] text-[var(--text-muted)]">Разбиение ClientHello SNI в sing-box и Xray</p>
                  </div>
                  <button
                    type="button"
                    role="switch"
                    aria-checked={prefs.Network.TlsFragment}
                    aria-label="TLS Fragmentation"
                    onclick={() => patchNetwork((n) => (n.TlsFragment = !n.TlsFragment))}
                    class="ios-switch {prefs.Network.TlsFragment ? 'ios-switch-on' : ''}"
                  ><span class="ios-switch-thumb"></span></button>
                </div>

                <div class="setting-row">
                  <div>
                    <p class="flex items-center gap-1.5 text-[12.5px] font-medium text-[var(--text-primary)]">
                      <span>Multiplex (smux + padding)</span>
                      <ImpactPopover
                        title="Multiplex (smux)"
                        whenOn="При высокой задержке (>150 ms) и множестве коротких HTTPS-запросов, чтобы уменьшить число рукопожатий."
                        whenOff="В играх (UDP) и на быстрых узлах VLESS Reality/Vision или Hysteria2."
                        chips={[
                          { label: 'Маскировка', value: '++', tone: 'good' },
                          { label: 'Пинг в играх', value: '+джиттер', tone: 'warn' },
                          { label: 'CPU/RAM', value: '+1%', tone: 'neutral' },
                        ]}
                        {animate}
                      />
                    </p>
                    <p class="text-[10.5px] text-[var(--text-muted)]">Маскировка потока и быстрые соединения</p>
                  </div>
                  <button
                    type="button"
                    role="switch"
                    aria-checked={prefs.Network.Mux}
                    aria-label="Multiplex smux"
                    onclick={() => patchNetwork((n) => (n.Mux = !n.Mux))}
                    class="ios-switch {prefs.Network.Mux ? 'ios-switch-on' : ''}"
                  ><span class="ios-switch-thumb"></span></button>
                </div>

                <div class="setting-row">
                  <span class="flex items-center gap-1.5 text-[12px] font-medium text-[var(--text-secondary)]">
                    <span>uTLS отпечаток</span>
                    <ImpactPopover
                      title="uTLS отпечаток"
                      whenOn="Всегда оставляйте Chrome или Random — провайдер видит обычный браузерный TLS."
                      whenOff="Переключайте на Firefox/Chrome, если редкий CDN режет случайный fingerprint."
                      chips={[
                        { label: 'Обход ТСПУ', value: '++', tone: 'good' },
                        { label: 'Пинг', value: 'без влияния', tone: 'good' },
                        { label: 'CPU/RAM', value: '~0%', tone: 'good' },
                      ]}
                      {animate}
                    />
                  </span>
                  <div class="flex gap-1">
                    {#each [
                      { id: 'chrome', label: 'Chrome' },
                      { id: 'firefox', label: 'Firefox' },
                      { id: 'randomized', label: 'Random' },
                    ] as fp (fp.id)}
                      <button
                        type="button"
                        onclick={() => patchNetwork((n) => (n.UtlsFingerprint = fp.id))}
                        class="toggle-chip cursor-pointer px-2.5 py-1 text-[10.5px] font-medium {prefs.Network.UtlsFingerprint === fp.id ? 'toggle-chip-on' : ''}"
                      >
                        {fp.label}
                      </button>
                    {/each}
                  </div>
                </div>

                <div class="setting-row">
                  <div>
                    <p class="flex items-center gap-1.5 text-[12.5px] font-medium text-[var(--text-primary)]">
                      <span>Резервный сетевой адаптер</span>
                    </p>
                    <p class="max-w-[360px] text-[11px] text-[var(--text-secondary)]">
                      Если VPN-пинг не проходит, повторить его через Ethernet или Wi-Fi и использовать успешный маршрут для этого сервера. Это может обойти другой VPN.
                    </p>
                  </div>
                  <button type="button" role="switch" aria-label="Резервный сетевой адаптер" aria-checked={prefs.Network.AdapterFallback}
                    onclick={() => patchNetwork(n => (n.AdapterFallback = !n.AdapterFallback))}
                    class="ios-switch {prefs.Network.AdapterFallback ? 'ios-switch-on' : ''}"><span class="ios-switch-thumb"></span></button>
                </div>
                <div class="setting-row">
                  <div>
                    <p class="flex items-center gap-1.5 text-[12.5px] font-medium text-[var(--text-primary)]">
                      <span>Kill Switch</span>
                      <ImpactPopover
                        title="Kill Switch"
                        whenOn="Блокирует новые подключения вне TUN при остановке ядра. Для снятия защиты отключите VPN. Защита действует, пока работает служба или Portable."
                        whenOff="Если при сбое VPN важнее сохранить обычный интернет и доступ к локальной сети."
                        chips={[
                          { label: 'Приватность', value: '+++', tone: 'good' },
                          { label: 'LAN', value: 'блокируется', tone: 'warn' },
                          { label: 'CPU/RAM', value: '~0%', tone: 'good' },
                        ]}
                        {animate}
                      />
                    </p>
                    <p class="text-[10.5px] text-[var(--text-muted)]">Блокировка трафика при обрыве TUN</p>
                  </div>
                  <button
                    type="button"
                    role="switch"
                    disabled={!prefs.Network.Tun}
                    aria-checked={prefs.Network.Kill}
                    aria-label="Kill Switch"
                    onclick={() => patchNetwork((n) => (n.Kill = !n.Kill))}
                    class="ios-switch {prefs.Network.Kill ? 'ios-switch-on' : ''}"
                  ><span class="ios-switch-thumb"></span></button>
                </div>

                <div class="setting-row">
                  <div>
                    <p class="flex items-center gap-1.5 text-[12.5px] font-medium text-[var(--text-primary)]">
                      <span>Обход РФ (.ru / .рф)</span>
                      <ImpactPopover
                        title="Обход РФ (.ru / .рф)"
                        whenOn="Для быстрого доступа к банкам, маркетплейсам и Госуслугам без капч."
                        whenOff="Если хотите направлять даже российские домены через зарубежный сервер."
                        chips={[
                          { label: 'Скорость РФ', value: '+++', tone: 'good' },
                          { label: 'Капчи', value: 'минимум', tone: 'good' },
                          { label: 'CPU/RAM', value: '~0%', tone: 'good' },
                        ]}
                        {animate}
                      />
                    </p>
                    <p class="text-[10.5px] text-[var(--text-muted)]">Ускорение локальных сайтов и банков</p>
                  </div>
                  <button
                    type="button"
                    role="switch"
                    aria-checked={prefs.Network.Ru}
                    aria-label="Обход РФ"
                    onclick={() => patchNetwork((n) => (n.Ru = !n.Ru))}
                    class="ios-switch {prefs.Network.Ru ? 'ios-switch-on' : ''}"
                  ><span class="ios-switch-thumb"></span></button>
                </div>

                <div class="setting-row">
                  <div>
                    <p class="flex items-center gap-1.5 text-[12.5px] font-medium text-[var(--text-primary)]">
                      <span>Доступ из локальной сети (LAN)</span>
                      <ImpactPopover
                        title="Доступ из LAN"
                        whenOn="Чтобы раздать прокси на телефон, ТВ или второй ПК в домашнем Wi-Fi."
                        whenOff="В общественных Wi-Fi (кафе, отель, аэропорт)."
                        chips={[
                          { label: 'Удобство', value: '+++', tone: 'good' },
                          { label: 'Безопасность', value: 'только дом', tone: 'warn' },
                          { label: 'CPU/RAM', value: '~0%', tone: 'good' },
                        ]}
                        {animate}
                      />
                    </p>
                    <p class="text-[10.5px] text-[var(--text-muted)]">Общий прокси для устройств в Wi-Fi</p>
                  </div>
                  <button
                    type="button"
                    role="switch"
                    disabled={prefs.Network.Kill}
                    aria-checked={prefs.Network.Lan}
                    aria-label="Доступ из локальной сети"
                    onclick={() => patchNetwork((n) => (n.Lan = !n.Lan))}
                    class="ios-switch {prefs.Network.Lan ? 'ios-switch-on' : ''}"
                  ><span class="ios-switch-thumb"></span></button>
                </div>
              </div>

              <div class="flex flex-wrap items-center gap-1.5 border-t border-[var(--surface-hairline)] pt-2.5 text-[11px]">
                <span class="mr-1 text-[var(--text-muted)]">DNS:</span>
                {#each resolvers as rName, rIdx (rIdx)}
                  <button
                    type="button"
                    onclick={() => patchNetwork((n) => (n.Resolver = rIdx))}
                    class="toggle-chip cursor-pointer px-2.5 py-0.5 text-[10.5px] font-medium {prefs.Network.Resolver === rIdx ? 'toggle-chip-on' : ''}"
                    aria-pressed={prefs.Network.Resolver === rIdx}
                  >
                    {rName}
                  </button>
                {/each}
              </div>
            </section>

            <!-- Карточка 4: Автоматизация, Ядра, Бэкап и Диагностика -->
            <section class="settings-card flex flex-col gap-3">
              <div class="flex items-center gap-2">
                <svg width="15" height="15" viewBox="0 0 24 24" fill="none" style:color="var(--accent-strong)" aria-hidden="true">
                  <path d="M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8z" stroke="currentColor" stroke-width="1.7" />
                  <path d="M12 2v3M12 19v3M4.9 4.9l2.1 2.1M17 17l2.1 2.1M2 12h3M19 12h3M4.9 19.1L7 17M17 7l2.1-2.1" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" />
                </svg>
                <h3 class="font-display text-[13.5px] font-semibold text-[var(--text-primary)]">Автоматизация, ядра и бэкап</h3>
              </div>

              <div class="flex flex-col divide-y divide-[var(--surface-hairline)]">
                <div class="setting-row">
                  <span class="text-[12px] font-medium text-[var(--text-primary)]">Проверять пинг каждую минуту при открытом окне</span>
                  <button type="button" role="switch" aria-label="Автопинг" aria-checked={prefs.AutoPing}
                    onclick={() => patchPrefs(p => (p.AutoPing = !p.AutoPing))}
                    class="ios-switch {prefs.AutoPing ? 'ios-switch-on' : ''}"><span class="ios-switch-thumb"></span></button>
                </div>
                <div class="setting-row">
                  <span class="text-[12px] font-medium text-[var(--text-primary)]">Измерение пинга</span>
                  <div class="flex flex-wrap gap-1">
                    {#each ['TLS', 'VPN · повторный', 'VPN · новый'] as label, i}
                      <button type="button" aria-pressed={prefs.PingMethod === i}
                        class="rounded-full px-2 py-1 text-[11px] {prefs.PingMethod === i ? 'bg-[var(--accent)] text-black' : 'text-[var(--text-secondary)]'}"
                        onclick={() => patchPrefs(p => (p.PingMethod = i))}>{label}</button>
                    {/each}
                  </div>
                </div>
                <div class="setting-row">
                  <span class="text-[12px] font-medium text-[var(--text-primary)]">Автоподключение при запуске</span>
                  <button
                    type="button"
                    role="switch"
                    aria-checked={prefs.AutoConnect}
                    aria-label="Автоподключение при запуске"
                    onclick={() => patchPrefs((p) => (p.AutoConnect = !p.AutoConnect))}
                    class="ios-switch {prefs.AutoConnect ? 'ios-switch-on' : ''}"
                  ><span class="ios-switch-thumb"></span></button>
                </div>
                <div class="setting-row">
                  <span class="text-[12px] font-medium text-[var(--text-primary)]">Автообновление подписок</span>
                  <button
                    type="button"
                    role="switch"
                    aria-checked={prefs.AutoSubscriptions}
                    aria-label="Автообновление подписок"
                    onclick={() => patchPrefs((p) => (p.AutoSubscriptions = !p.AutoSubscriptions))}
                    class="ios-switch {prefs.AutoSubscriptions ? 'ios-switch-on' : ''}"
                  ><span class="ios-switch-thumb"></span></button>
                </div>
                <div class="setting-row">
                  <span class="text-[12px] font-medium text-[var(--text-primary)]">Сворачивать в трей (0 МБ WebView)</span>
                  <button
                    type="button"
                    role="switch"
                    aria-checked={prefs.ToTray}
                    aria-label="Сворачивать в трей"
                    onclick={() => patchPrefs((p) => (p.ToTray = !p.ToTray))}
                    class="ios-switch {prefs.ToTray ? 'ios-switch-on' : ''}"
                  ><span class="ios-switch-thumb"></span></button>
                </div>
              </div>

              <div class="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--surface-hairline)] pt-2.5">
                <div class="flex flex-wrap items-center gap-2.5 text-[11px]">
                  <span class="text-[var(--text-muted)]">Ядра:</span>
                  {#each coreBinaries as cb (cb.name)}
                    <span class="font-mono-num flex items-center gap-1 text-[10.5px] text-[var(--text-secondary)]">
                      <span
                        class="h-1.5 w-1.5 rounded-full"
                        style:background-color={cb.status === 'valid' ? '#6ee7b7' : cb.status === 'mismatch' ? '#fcd34d' : 'var(--text-muted)'}
                      ></span>
                      {cb.name.replace('.exe', '')}
                    </span>
                  {/each}
                </div>
                <div class="flex gap-1.5">
                  <button type="button" onclick={onRefreshCores} class="spatial-btn cursor-pointer px-2.5 py-1 text-[10.5px] font-medium">
                    Проверить
                  </button>
                  <button type="button" onclick={onOpenCoreFolder} class="spatial-btn cursor-pointer px-2.5 py-1 text-[10.5px] font-medium">
                    Папка core
                  </button>
                </div>
              </div>

              <div class="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--surface-hairline)] pt-2.5">
                <div class="flex flex-wrap gap-1.5">
                  <button
                    type="button"
                    onclick={() => void onExportBackup().then((p) => p && showHint('Бэкап сохранён'))}
                    class="spatial-btn cursor-pointer px-2.5 py-1 text-[10.5px] font-medium"
                  >
                    Сохранить .gudini
                  </button>
                  <button
                    type="button"
                    onclick={() => void onImportBackup().then((p) => p && showHint('Бэкап восстановлен'))}
                    class="spatial-btn cursor-pointer px-2.5 py-1 text-[10.5px] font-medium"
                  >
                    Восстановить
                  </button>
                </div>
                {#if mixedPort}
                  <span class="font-mono-num text-xs">127.0.0.1:{mixedPort}</span>
                {/if}
                <div class="flex flex-wrap gap-1">
                  {#each [
                    { id: 'powershell', label: 'PS' },
                    { id: 'cmd', label: 'CMD' },
                    { id: 'bash', label: 'Bash' },
                    { id: 'git', label: 'Git' },
                  ] as sh (sh.id)}
                    <button
                      type="button"
                      onclick={() => {
                        onCopyTerminalProxy(sh.id as 'powershell' | 'cmd' | 'bash' | 'git');
                      }}
                      class="spatial-btn font-mono-num cursor-pointer px-2 py-1 text-[10px] font-medium"
                    >
                      {sh.label}
                    </button>
                  {/each}
                </div>
              </div>
            </section>
          {/if}

          <section class="settings-card flex flex-col gap-2.5">
            <div class="flex flex-wrap items-center justify-between gap-2">
              <h3 class="font-display text-[13.5px] font-semibold text-[var(--text-primary)]">Диагностика и DNS Leak</h3>
              <div class="flex flex-wrap gap-1.5">
                <button type="button" onclick={onDiagnose} class="spatial-btn cursor-pointer px-2.5 py-1 text-[10.5px] font-medium">
                  Проверить
                </button>
                <button type="button" disabled={checkingExit} onclick={onCheckExitIp} class="spatial-btn cursor-pointer px-2.5 py-1 text-[10.5px] font-medium disabled:opacity-50">
                  {checkingExit ? 'Проверка…' : 'DNS Leak & IP'}
                </button>
                <button
                  type="button"
                  onclick={onRepair}
                  class="danger-btn cursor-pointer px-2.5 py-1 text-[10.5px] font-medium"
                >
                  Починить сеть
                </button>
              </div>
            </div>

            {#if diagnosis}
              <p class="font-mono-num text-[10.5px] text-[var(--text-secondary)]">
                Прокси: {diagnosis.windows_proxy_enabled ? (diagnosis.windows_proxy_server ?? 'вкл') : 'выкл'} · Guard: {diagnosis.orphaned_proxy_guard ? 'найден' : 'чисто'} · Env: {diagnosis.env_proxy_vars.length === 0 ? 'нет конфликтов' : diagnosis.env_proxy_vars.map(([k]) => k).join(', ')}
              </p>
            {/if}
            {#if exitReport}
              <div class="font-mono-num flex flex-col gap-0.5 text-[10.5px] text-[var(--text-secondary)]">
                {#if exitReport.error}
                  <span class="text-rose-400">{exitReport.error}</span>
                {:else}
                  <p>
                    IP: <span class="text-[var(--text-primary)]">{exitReport.ip ?? '—'}</span> · {exitReport.country ?? ''} · {exitReport.org ?? ''}
                  </p>
                  {#if exitReport.dns_leak_summary}
                    <p style:color={exitReport.dns_leak_detected ? '#fb7185' : '#34d399'}>
                      {exitReport.dns_leak_summary}{#if exitReport.dns_resolvers?.length}{' · '}{exitReport.dns_resolvers.join(', ')}{/if}
                    </p>
                  {/if}
                {/if}
              </div>
            {/if}
            {#if lastRepair}
              <p class="text-[10.5px] text-emerald-400">
                Сброс выполнен (прокси: {lastRepair.proxy_reset ? 'OK' : '—'}, DNS: {lastRepair.dns_flushed ? 'OK' : '—'})
              </p>
            {/if}
          </section>

          <section class="flex min-h-[130px] flex-1 flex-col gap-2 pt-1">
            <div class="flex items-center justify-between">
              <h3 class="font-display text-[13.5px] font-semibold text-[var(--text-primary)]">Журнал</h3>
              <div class="flex gap-1.5">
                <button type="button" onclick={copyLogs} class="spatial-btn cursor-pointer px-2.5 py-1 text-[10.5px] font-medium">
                  Копировать
                </button>
                <button type="button" onclick={onRefreshLogs} class="spatial-btn cursor-pointer px-2.5 py-1 text-[10.5px] font-medium">
                  Обновить
                </button>
              </div>
            </div>
            <div
              class="thin-scroll font-mono-num flex-1 overflow-y-auto rounded-2xl p-3.5 text-[10.5px] leading-relaxed text-[var(--text-secondary)]"
              style:background-color="var(--well-bg)"
            >
              {#each logs as entry, i (i)}
                <div class="truncate">
                  <span class="text-[var(--text-muted)]">[{entry.source}]</span> {entry.message}
                </div>
              {:else}
                <div class="text-[var(--text-muted)]">Событий пока нет.</div>
              {/each}
            </div>
          </section>
        {/if}
      </div>
    {/key}
  </div>
  </div>
</div>
