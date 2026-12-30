<script lang="ts">
  import { cubicOut } from 'svelte/easing';
  import { fly } from 'svelte/transition';
  import AutopilotWarpOverlay from './components/AutopilotWarpOverlay.svelte';
  import CommandPalette from './components/CommandPalette.svelte';
  import CompactPane from './components/CompactPane.svelte';
  import CosmosBackdrop from './components/CosmosBackdrop.svelte';
  import FestiveOverlay from './components/FestiveOverlay.svelte';
  import AppUpdate from './components/AppUpdate.svelte';
  import ProTabs from './components/ProTabs.svelte';
  import QrModal from './components/QrModal.svelte';
  import Titlebar from './components/Titlebar.svelte';
  import { AssetUrlCache, api } from './lib/api';
  import { resolveAccentHue } from './lib/format';
  import type {
    AdviceAction,
    AdvisorReportDto,
    AppEntry,
    AppSnapshot,
    ClashFlow,
    ClipboardCandidate,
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
  } from './lib/types';

  const fallbackSnapshot: AppSnapshot = {
    version: '2.0.6',
    status: 'disconnected',
    mode: 'TUN',
    active_server_name: null,
    active_country_code: null,
    active_accent_hue: null,
    active_accent_hex: null,
    active_latency_ms: null,
    connected_since_ms: null,
    down_total_bytes: 0,
    up_total_bytes: 0,
    speed_history: [],
    to_tray: true,
    service_available: false,
    is_elevated: false,
    status_message: null,
  };

  const assetCache = new AssetUrlCache();

  let snapshot = $state<AppSnapshot>(fallbackSnapshot);
  let prefs = $state<Preferences | null>(null);
  let profiles = $state<ProfileDto[]>([]);
  let servers = $state<ServerItemDto[]>([]);
  let apps = $state<AppEntry[]>([]);
  let flows = $state<ClashFlow[]>([]);
  let logs = $state<LogEntry[]>([]);
  let diagnosis = $state<NetworkDiagnosis | null>(null);
  let lastRepair = $state<RepairReport | null>(null);
  let servicePulse = $state<ServiceProbeResult[]>([]);
  let probingServices = $state(false);
  let exitReport = $state<ExitCheckReport | null>(null);
  let checkingExit = $state(false);
  let coreBinaries = $state<CoreBinaryStatusDto[]>([]);
  let advisorReport = $state<AdvisorReportDto | null>(null);
  let applyingAdviceId = $state<string | null>(null);
  let autopilotBurstKey = $state(0);
  let pingMethod = $state<string | null>(null);
  let pingWarning = $state<string | null>(null);
  let feedbackToast = $state<string | null>(null);
  let feedbackTimer: ReturnType<typeof setTimeout> | null = null;
  let clipboardCandidate = $state<ClipboardCandidate | null>(null);
  let dismissedClipboardRaw = $state<string | null>(null);
  let importingClipboard = $state(false);

  let proMode = $state(false);
  // WebView dimensions already account for Windows display scaling.
  let viewportWidth = $state(window.innerWidth);
  let viewportHeight = $state(window.innerHeight);
  let layoutScale = $derived(Math.max(1, Math.min(
    3, viewportWidth / (proMode ? 1200 : 420), viewportHeight / 700,
  )));
  let activeTab = $state<ProTab>('servers');
  let paletteOpen = $state(false);
  let qrModal = $state<{ title: string; payload: string } | null>(null);
  let busy = $state(false);
  let pinging = $state(false);
  let nowMs = $state(Date.now());
  let timerActive = $derived(snapshot.status === 'connected');

  let accentHue = $derived(resolveAccentHue(prefs?.Accent ?? 'lavender', snapshot));
  let lite = $derived(
    prefs?.PerformanceMode === 'lite' ||
      ((prefs?.PerformanceMode ?? 'auto') === 'auto' && Boolean(snapshot.lite_recommended)),
  );
  let animate = $derived(Boolean(prefs?.Animate) && !lite);
  let rootThemeClass = $derived(
    prefs?.Light ? 'theme-light' : prefs?.Black ? 'theme-oled' : '',
  );
  let stateClass = $derived(
    snapshot.status === 'connected'
      ? 'is-connected'
      : snapshot.status === 'connecting' || snapshot.status === 'reconnecting'
        ? 'is-connecting'
        : '',
  );
  let animateClass = $derived(animate ? '' : 'no-animate');

  let activeServerLatency = $derived(
    servers.find((s) => s.active)?.latency_ms ?? snapshot.active_latency_ms ?? null,
  );

  $effect(() => {
    document.documentElement.style.setProperty('--accent-hue', String(accentHue));
  });

  function handleGlobalKeydown(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
      if (prefs && !prefs.Hotkeys) return;
      e.preventDefault();
      paletteOpen = !paletteOpen;
    }
  }

  async function refreshCatalog() {
    try {
      const [p, s, snap] = await Promise.all([
        api.getProfiles(),
        api.getServers(),
        api.getSnapshot(),
      ]);
      profiles = p;
      servers = s;
      snapshot = snap;
    } catch {
      // ignore
    }
  }

  function notify(msg: string) {
    feedbackToast = msg;
    if (feedbackTimer) clearTimeout(feedbackTimer);
    feedbackTimer = setTimeout(() => {
      feedbackToast = null;
    }, 2200);
  }

  async function setWindowModeExplicit(nextPro: boolean) {
    if (proMode === nextPro) return;
    proMode = nextPro;
    await api.setWindowMode(nextPro);
  }

  async function toggleProMode(targetTab?: ProTab) {
    if (targetTab) {
      activeTab = targetTab;
      if (!proMode) {
        proMode = true;
        await api.setWindowMode(true);
      }
      return;
    }
    await setWindowModeExplicit(!proMode);
  }

  async function handleToggleConnection() {
    if (busy) return;
    busy = true;
    try {
      if (snapshot.status === 'connected' || snapshot.status === 'connecting' || snapshot.status === 'interrupted') {
        await api.disconnect();
      } else {
        await api.connect();
      }
    } catch (err) {
      snapshot = {
        ...snapshot,
        status: 'error',
        status_message: err instanceof Error ? err.message : String(err),
      };
    } finally {
      try {
        snapshot = await api.getSnapshot();
      } catch {
        // ignore
      }
      busy = false;
    }
  }

  async function handleSetMode(mode: 'tun' | 'proxy' | 'local') {
    try {
      await api.setNetworkMode(mode);
      snapshot = await api.getSnapshot();
      prefs = await api.getSettings();
      if (mode === 'local') {
        autopilotBurstKey += 1;
      }
      void handleRefreshAdvisor();
    } catch {
      // ignore
    }
  }

  async function handleImport(input: string, alias?: string) {
    const trimmed = input.trim();
    dismissedClipboardRaw = trimmed;
    clipboardCandidate = null;
    await api.importSubscription(trimmed, alias);
    await refreshCatalog();
  }

  async function handleImportFromClipboard() {
    if (!clipboardCandidate || importingClipboard) return;
    importingClipboard = true;
    const raw = clipboardCandidate.raw;
    try {
      await handleImport(raw);
    } catch (err) {
      snapshot = {
        ...snapshot,
        status: 'error',
        status_message: err instanceof Error ? err.message : String(err),
      };
    } finally {
      importingClipboard = false;
    }
  }

  async function handleSelectProfile(index: number) {
    await api.selectProfile(index);
    await refreshCatalog();
  }

  async function handleSelectServer(index: number) {
    await api.selectServer(index);
    await refreshCatalog();
    const s = servers.find((x) => x.index === index);
    if (s) notify(`Выбран ${s.name}`);
  }

  async function handleToggleFavorite(index: number) {
    try {
      const nowFav = await api.toggleFavorite(index);
      servers = servers.map((s) => (s.index === index ? { ...s, favorite: nowFav } : s));
    } catch {
      // ignore
    }
  }

  async function handleRefreshProfile(index: number) {
    await api.refreshProfile(index);
    await refreshCatalog();
  }

  async function handleRenameProfile(index: number, alias: string) {
    await api.renameProfile(index, alias);
    await refreshCatalog();
  }

  async function handleDeleteProfile(index: number) {
    await api.deleteProfile(index);
    await refreshCatalog();
  }

  async function pingServer(server: ServerItemDto) {
    const method = prefs?.PingMethod;
    const { results } = await api.pingAllServers(server).catch(() => {
      notify('Не удалось измерить пинг');
      return { results: [] };
    });
    const result = results.find(r => r.index === server.index);
    if (!result || pinging || method !== prefs?.PingMethod) return;
    servers = servers.map(s =>
      s.index === server.index && s.favorite_key === server.favorite_key
        ? { ...s, latency_ms: result.latency_ms, udp_only: result.udp_only }
        : s,
    );
  }

  async function handlePingAll() {
    if (pinging || !servers.length) return;
    const keys = servers.map(s => s.favorite_key);
    const method = prefs?.PingMethod;
    pinging = true;
    try {
      const batch = await api.pingAllServers();
      if (method !== prefs?.PingMethod) return;
      pingMethod = batch.method;
      pingWarning = batch.warning;
      const map = new Map(batch.results.map((r) => [r.index, r]));
      servers = servers.map((s, i) => {
        const res = map.get(s.index);
        return res && keys[i] === s.favorite_key ? { ...s, latency_ms: res.latency_ms, udp_only: res.udp_only } : s;
      });
      snapshot = await api.getSnapshot();
    } catch {
      notify('Не удалось измерить пинг');
    } finally {
      pinging = false;
    }
  }

  async function handleApplyPreset(preset: SmartPreset, selectedApps: string[]) {
    await api.applySmartPreset(preset, selectedApps);
    prefs = await api.getSettings();
  }

  async function handleUpsertRule(kind: string, target: string, action: string, title?: string) {
    prefs = await api.upsertRouteRule(kind, target, action, title);
  }

  async function handleRemoveRule(kind: string, target: string) {
    prefs = await api.removeRouteRule(kind, target);
  }

  async function handleSelectRouteProfile(index: number) {
    prefs = await api.selectRouteProfile(index);
  }

  async function handlePickExe() {
    const picked = await api.pickExeFile();
    if (!picked) return;
    if (!apps.some((a) => a.path_hash === picked.path_hash)) {
      apps = [picked, ...apps];
    }
    await handleUpsertRule('app', picked.file_name, 'direct', picked.name);
  }

  async function handleUpdatePrefs(next: Preferences) {
    const previous = prefs;
    prefs = next;
    try {
      await api.saveSettings(next);
      if (previous?.PingMethod !== next.PingMethod) {
        pingMethod = null;
        pingWarning = null;
        await refreshCatalog();
      }
    } catch {
      prefs = previous;
      notify('Не удалось сохранить настройки');
      return;
    }
    try {
      snapshot = await api.getSnapshot();
    } catch {
      // Telemetry will refresh the snapshot.
    }
  }

  async function handleRefreshApps() {
    apps = await api.listRunningApps();
  }

  async function handleRefreshConnections() {
    flows = await api.getConnections();
  }

  async function handleProbeServices() {
    probingServices = true;
    try {
      servicePulse = await api.probeServices();
    } finally {
      probingServices = false;
    }
  }

  async function handleRefreshLogs() {
    logs = await api.getLogs();
  }

  async function handleDiagnose() {
    diagnosis = await api.diagnoseNetwork();
  }

  async function handleCheckExitIp() {
    checkingExit = true;
    try {
      exitReport = await api.checkExitIp();
    } finally {
      checkingExit = false;
    }
  }

  async function handleRefreshCores() {
    coreBinaries = await api.getCoreBinariesStatus();
    const ready = coreBinaries.filter((c) => c.status === 'valid').length;
    notify(`Ядра: найдено ${ready} из ${coreBinaries.length}`);
  }

  async function handleOpenCoreFolder() {
    try {
      await api.openCoreFolder();
      notify('Открыта папка core/');
    } catch {
      notify('Не удалось открыть core/');
    }
  }

  async function handleRepair() {
    lastRepair = await api.repairNetwork();
    await handleDiagnose();
    snapshot = await api.getSnapshot();
    notify('Сеть сброшена');
  }

  async function handleImportBackup(): Promise<string | null> {
    const res = await api.importBackupGudini();
    if (res) {
      prefs = await api.getSettings();
      await refreshCatalog();
    }
    return res;
  }

  async function handleRefreshAdvisor() {
    try {
      advisorReport = await api.getAdvisorReport();
    } catch {
      // ignore
    }
  }

  async function copyProxy(shell: 'powershell' | 'cmd' | 'bash' | 'git') {
    try {
      await api.copyTerminalProxy(shell);
      notify("Прокси для " + shell + " скопирован");
    } catch (err) {
      notify(String(err));
    }
  }

  async function handleApplyAdvice(action: AdviceAction, adviceId: string) {
    applyingAdviceId = adviceId;
    try {
      prefs = await api.applyAdviceAction(action);
      if (action.kind === 'switch_to_autopilot') {
        autopilotBurstKey += 1;
        snapshot = await api.getSnapshot();
      }
      await handleRefreshAdvisor();
      notify('Рекомендация применена');
    } catch (err) {
      notify(String(err));
    } finally {
      applyingAdviceId = null;
    }
  }

  $effect(() => {
    let alive = true;
    let unlistenTelemetry: (() => void) | undefined;
    let unlistenClipboard: (() => void) | undefined;
    let unlistenCatalog: (() => void) | undefined;
    const pingTimer = setInterval(() => {
      if (prefs?.AutoPing && !document.hidden && !pinging) void handlePingAll();
    }, 60_000);

    (async () => {
      try {
        const [snap, loadedPrefs, p, s] = await Promise.all([
          api.getSnapshot(),
          api.getSettings(),
          api.getProfiles(),
          api.getServers(),
        ]);
        if (!alive) return;
        snapshot = snap;
        prefs = loadedPrefs;
        profiles = p;
        servers = s;
        void api.getAdvisorReport().then((report) => {
          if (alive) advisorReport = report;
        }).catch(() => {});
        const initialClip = await api.checkClipboard();
        clipboardCandidate =
          initialClip && initialClip.raw !== dismissedClipboardRaw ? initialClip : null;
      } catch {
        // ignore
      }
      if (!alive) return;
      unlistenCatalog = await api.onCatalogChanged(() => void refreshCatalog());
      if (!alive) { unlistenCatalog(); return; }
      void refreshCatalog();
      unlistenTelemetry = await api.onTelemetryTick((next) => {
        snapshot = next;
      });
      unlistenClipboard = await api.onClipboardCandidate((candidate) => {
        if (candidate.raw !== dismissedClipboardRaw) {
          clipboardCandidate = candidate;
        }
      });
    })();

    return () => {
      alive = false;
      clearInterval(pingTimer);
      unlistenCatalog?.();
      unlistenTelemetry?.();
      unlistenClipboard?.();
      assetCache.revokeAll();
    };
  });

  $effect(() => {
    if (!timerActive) return;
    nowMs = Date.now();
    const ticker = setInterval(() => { if (!document.hidden) nowMs = Date.now(); }, 1000);
    return () => clearInterval(ticker);
  });

  $effect(() => {
    if (!proMode) return;
    if (activeTab === 'routing' && apps.length === 0) void handleRefreshApps();
    if (activeTab === 'connections') void handleRefreshConnections();
    if (activeTab === 'system') {
      void handleRefreshLogs();
      void handleDiagnose();
      void handleRefreshAdvisor();
      void api.getCoreBinariesStatus().then((list) => (coreBinaries = list));
    }
  });
</script>

<svelte:window bind:innerWidth={viewportWidth} bind:innerHeight={viewportHeight} onkeydown={handleGlobalKeydown} />

<div
  class="gudini-root relative flex h-full flex-col overflow-hidden rounded-[8px] {rootThemeClass} {stateClass} {animateClass} {lite ? 'lite' : ''}"
  style:zoom={layoutScale}
  style:--accent-hue={accentHue}
  style:background-color="var(--surface-bg)"
>
  {#if prefs && !lite}
    <CosmosBackdrop
      {accentHue}
      status={snapshot.status}
      {animate}
      isLight={Boolean(prefs?.Light && !prefs?.Black)}
      isOled={Boolean(prefs?.Black && !prefs?.Light)}
      {proMode}
    />
    <FestiveOverlay enabled={prefs?.Art ?? false} {animate} isLight={Boolean(prefs?.Light && !prefs?.Black)} />
    <AutopilotWarpOverlay
      triggerKey={autopilotBurstKey}
      {animate}
      isLight={Boolean(prefs?.Light && !prefs?.Black)}
    />
  {/if}

  <Titlebar
    status={snapshot.status}
    {proMode}
    onSetMode={(nextPro) => void setWindowModeExplicit(nextPro)}
    onOpenPalette={() => (paletteOpen = true)}
    onMinimize={() => void api.minimizeWindow()}
    onClose={() => void api.closeWindowToTray()}
  />

  <div class="relative z-10 flex min-h-0 flex-1 overflow-hidden">
    <div class={proMode ? 'connection-pane shrink-0' : 'mx-auto w-full max-w-[500px]'}>
      <CompactPane
        {lite}
        {snapshot}
        {prefs}
        {servers}
        {assetCache}
        {accentHue}
        {activeServerLatency}
        {pingMethod}
        {nowMs}
        {busy}
        {proMode}
        {clipboardCandidate}
        {importingClipboard}
        {advisorReport}
        onToggleConnection={() => void handleToggleConnection()}
        onSetMode={(m) => void handleSetMode(m)}
        onSelectServer={(i) => void handleSelectServer(i)}
        onOpenServers={() => void toggleProMode('servers')}
        onOpenSystem={() => void toggleProMode('system')}
        onInstallService={() => void api.installServiceElevated().catch((err) => notify(String(err)))}
        onImportClipboard={() => void handleImportFromClipboard()}
        onDismissClipboard={() => {
          dismissedClipboardRaw = clipboardCandidate?.raw ?? dismissedClipboardRaw;
          clipboardCandidate = null;
        }}
      />
    </div>

    {#if proMode}
      <div
        in:fly={{ x: 18, duration: animate ? 240 : 0, easing: cubicOut }}
        class="flex min-w-0 flex-1"
      >
        <ProTabs
          version={snapshot.version}
          {lite}
          mixedPort={snapshot.mixed_port}
          {activeTab}
          onSelectTab={(t) => (activeTab = t)}
          {profiles}
          {servers}
          {apps}
          {flows}
          {logs}
          {diagnosis}
          {lastRepair}
          {servicePulse}
          {probingServices}
          {exitReport}
          {checkingExit}
          {coreBinaries}
          {advisorReport}
          {applyingAdviceId}
          {pingMethod}
          {pingWarning}
          {prefs}
          {assetCache}
          {animate}
          {pinging}
          onSelectProfile={(i) => void handleSelectProfile(i)}
          onSelectServer={(i) => void handleSelectServer(i)}
          onToggleFavorite={(i) => void handleToggleFavorite(i)}
          onRefreshProfile={handleRefreshProfile}
          onRenameProfile={handleRenameProfile}
          onDeleteProfile={handleDeleteProfile}
          onImportInput={handleImport}
          onShowQr={(title, payload) => (qrModal = { title, payload })}
          onPingServer={pingServer}
          onPingAll={() => void handlePingAll()}
          onApplyPreset={(p, list) => void handleApplyPreset(p, list)}
          onRefreshApps={() => void handleRefreshApps()}
          onPickExe={handlePickExe}
          onUpsertRule={handleUpsertRule}
          onRemoveRule={handleRemoveRule}
          onSelectRouteProfile={handleSelectRouteProfile}
          onRefreshConnections={() => void handleRefreshConnections()}
          onProbeServices={() => void handleProbeServices()}
          onRefreshLogs={() => void handleRefreshLogs()}
          onRefreshAdvisor={() => void handleRefreshAdvisor()}
          onApplyAdvice={(action, id) => void handleApplyAdvice(action, id)}
          onRefreshCores={() => void handleRefreshCores()}
          onOpenCoreFolder={() => void handleOpenCoreFolder()}
          onDiagnose={() => void handleDiagnose()}
          onCheckExitIp={() => void handleCheckExitIp()}
          onRepair={() => void handleRepair()}
          onExportBackup={() => api.exportBackupGudini()}
          onImportBackup={handleImportBackup}
          onCopyTerminalProxy={copyProxy}
          onNotify={notify}
          onUpdatePrefs={(next) => void handleUpdatePrefs(next)}
        />
      </div>
    {/if}
  </div>

  {#if paletteOpen}
    <CommandPalette
          mixedPort={snapshot.mixed_port}
      {servers}
      {animate}
      onClose={() => (paletteOpen = false)}
      onSelectServer={(i) => void handleSelectServer(i)}
      onSetMode={(m) => void handleSetMode(m)}
      onSetAccent={(accentId) => {
        if (prefs) void handleUpdatePrefs({ ...prefs, Accent: accentId });
      }}
      onToggleOled={() => {
        if (prefs) void handleUpdatePrefs({ ...prefs, Black: !prefs.Black, Light: false });
      }}
      onToggleFestive={() => {
        if (prefs) void handleUpdatePrefs({ ...prefs, Art: !prefs.Art });
      }}
      onPingAll={() => void handlePingAll()}
      onCopyProxy={copyProxy}
    />
  {/if}

  {#if qrModal}
    <QrModal
      title={qrModal.title}
      payload={qrModal.payload}
      {animate}
      onClose={() => (qrModal = null)}
    />
  {/if}

  <!-- Единый невесомый мини-тост обратной связи (2.2s) -->
  <AppUpdate version={snapshot.version} />
  {#if feedbackToast}
    <div
      transition:fly={{ y: 12, duration: animate ? 200 : 0, easing: cubicOut }}
      class="floating-dock pointer-events-none absolute right-5 bottom-4 z-50 flex items-center gap-2 rounded-full px-3.5 py-1.5 text-[11.5px] font-medium text-[var(--text-primary)]"
    >
      <span style:color="var(--accent-strong)">✓</span>
      <span>{feedbackToast}</span>
    </div>
  {/if}
</div>
