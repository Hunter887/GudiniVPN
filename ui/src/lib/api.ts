import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWindow, LogicalSize } from '@tauri-apps/api/window';
import type {
  AppEntry,
  AppSnapshot,
  ClashFlow,
  ClipboardCandidate,
  CoreBinaryStatusDto,
  ExitCheckReport,
  LogEntry,
  NetworkDiagnosis,
  PingBatchResponse,
  Preferences,
  ProfileDto,
  RepairReport,
  ServerItemDto,
  ServiceProbeResult,
  SmartPreset,
  AdviceAction,
  AdvisorReportDto,
  SmartAdvice,
} from './types';

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauriRuntime()) {
    throw new Error('Запущено вне среды Tauri');
  }
  return invoke<T>(cmd, args);
}

// ---------- Браузерный mock-режим для визуальной проверки (только вне Tauri) ----------

const MOCK_COUNTRIES: {
  code: string;
  name: string;
  hex: string;
  cities: string[];
  baseMs: number;
  flagSvg: string;
}[] = [
  { code: 'DE', name: 'Германия', hex: '#F59E0B', cities: ['Франкфурт', 'Берлин', 'Мюнхен', 'Нюрнберг', 'Дюссельдорф', 'Гамбург', 'Кёльн', 'Штутгарт'], baseMs: 42, flagSvg: '<rect width="32" height="8" fill="#18181b"/><rect y="8" width="32" height="8" fill="#dc2626"/><rect y="16" width="32" height="8" fill="#facc15"/>' },
  { code: 'NL', name: 'Нидерланды', hex: '#38BDF8', cities: ['Амстердам', 'Роттердам', 'Эйндховен', 'Гаага', 'Утрехт', 'Гронинген'], baseMs: 46, flagSvg: '<rect width="32" height="8" fill="#dc2626"/><rect y="8" width="32" height="8" fill="#f8fafc"/><rect y="16" width="32" height="8" fill="#2563eb"/>' },
  { code: 'FI', name: 'Финляндия', hex: '#60A5FA', cities: ['Хельсинки', 'Тампере', 'Эспоо', 'Турку'], baseMs: 38, flagSvg: '<rect width="32" height="24" fill="#f8fafc"/><rect x="8" width="6" height="24" fill="#1d4ed8"/><rect y="9" width="32" height="6" fill="#1d4ed8"/>' },
  { code: 'PL', name: 'Польша', hex: '#FB7185', cities: ['Варшава', 'Краков', 'Гданьск', 'Вроцлав'], baseMs: 51, flagSvg: '<rect width="32" height="12" fill="#f8fafc"/><rect y="12" width="32" height="12" fill="#dc2626"/>' },
  { code: 'SE', name: 'Швеция', hex: '#FACC15', cities: ['Стокгольм', 'Гётеборг', 'Мальмё'], baseMs: 49, flagSvg: '<rect width="32" height="24" fill="#1d4ed8"/><rect x="8" width="5" height="24" fill="#facc15"/><rect y="9.5" width="32" height="5" fill="#facc15"/>' },
  { code: 'AT', name: 'Австрия', hex: '#F43F5E', cities: ['Вена', 'Зальцбург', 'Грац'], baseMs: 54, flagSvg: '<rect width="32" height="8" fill="#e11d48"/><rect y="8" width="32" height="8" fill="#f8fafc"/><rect y="16" width="32" height="8" fill="#e11d48"/>' },
  { code: 'CH', name: 'Швейцария', hex: '#EF4444', cities: ['Цюрих', 'Женева', 'Базель'], baseMs: 57, flagSvg: '<rect width="32" height="24" fill="#dc2626"/><rect x="13" y="5" width="6" height="14" fill="#f8fafc"/><rect x="9" y="9" width="14" height="6" fill="#f8fafc"/>' },
  { code: 'FR', name: 'Франция', hex: '#818CF8', cities: ['Париж', 'Марсель', 'Лион'], baseMs: 63, flagSvg: '<rect width="11" height="24" fill="#1d4ed8"/><rect x="11" width="10" height="24" fill="#f8fafc"/><rect x="21" width="11" height="24" fill="#dc2626"/>' },
  { code: 'GB', name: 'Великобритания', hex: '#A78BFA', cities: ['Лондон', 'Манчестер', 'Эдинбург'], baseMs: 68, flagSvg: '<rect width="32" height="24" fill="#1e3a8a"/><path d="M0 0L32 24M32 0L0 24" stroke="#f8fafc" stroke-width="4.5"/><path d="M0 0L32 24M32 0L0 24" stroke="#dc2626" stroke-width="2"/><rect x="13" width="6" height="24" fill="#f8fafc"/><rect y="9" width="32" height="6" fill="#f8fafc"/><rect x="14" width="4" height="24" fill="#dc2626"/><rect y="10" width="32" height="4" fill="#dc2626"/>' },
  { code: 'RS', name: 'Сербия', hex: '#C084FC', cities: ['Белград', 'Нови-Сад'], baseMs: 74, flagSvg: '<rect width="32" height="8" fill="#dc2626"/><rect y="8" width="32" height="8" fill="#1d4ed8"/><rect y="16" width="32" height="8" fill="#f8fafc"/>' },
  { code: 'US', name: 'США', hex: '#60A5FA', cities: ['Нью-Йорк', 'Чикаго'], baseMs: 138, flagSvg: '<rect width="32" height="24" fill="#f8fafc"/><rect width="32" height="3" fill="#dc2626"/><rect y="6" width="32" height="3" fill="#dc2626"/><rect y="12" width="32" height="3" fill="#dc2626"/><rect y="18" width="32" height="3" fill="#dc2626"/><rect width="14" height="12" fill="#1e3a8a"/>' },
  { code: 'JP', name: 'Япония', hex: '#FB7185', cities: ['Токио', 'Осака'], baseMs: 186, flagSvg: '<rect width="32" height="24" fill="#f8fafc"/><circle cx="16" cy="12" r="6" fill="#dc2626"/>' },
];

function mockFlagDataUrl(code: string): string | null {
  const c = MOCK_COUNTRIES.find((x) => x.code === code.toUpperCase());
  if (!c) return null;
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 24">${c.flagSvg}</svg>`;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

const mockProtocols = ['VLESS', 'VLESS', 'HY2', 'AWG', 'Trojan'];

function buildMockServers(): ServerItemDto[] {
  const out: ServerItemDto[] = [];
  let idx = 0;
  for (const c of MOCK_COUNTRIES) {
    for (let i = 0; i < c.cities.length; i += 1) {
      const proto = mockProtocols[(idx + i) % mockProtocols.length];
      const udpOnly = proto === 'HY2' || proto === 'AWG';
      out.push({
        index: idx,
        favorite_key: `mock-key-${idx}`,
        name: `${c.cities[i]} ${i + 1}`,
        host: `${c.code.toLowerCase()}-${i + 1}.snow.node`,
        port: proto === 'HY2' ? 8443 : 443,
        protocol: proto,
        transport: proto === 'VLESS' ? 'Reality' : proto === 'HY2' ? 'QUIC' : 'TLS',
        country_code: c.code,
        country_name: c.name,
        raw_uri: `vless://demo-uuid@${c.code.toLowerCase()}-${i + 1}.snow.node:443?security=reality#${encodeURIComponent(c.cities[i])}`,
        accent_hex: c.hex,
        latency_ms: udpOnly ? null : c.baseMs + ((idx * 7) % 19),
        udp_only: udpOnly,
        favorite: idx === 0 || idx === 8 || idx === 14,
        active: idx === 0,
      });
      idx += 1;
    }
  }
  return out;
}

const mockState = {
  servers: buildMockServers(),
  profiles: [
    {
      index: 0,
      name: 'Snow VPN',
      input: 'https://sub.snowvpn.example/demo',
      server_count: 43,
      upload: 24 * 1024 ** 3,
      download: 118 * 1024 ** 3,
      total: 500 * 1024 ** 3,
      expires: Math.floor(Date.now() / 1000) + 42 * 86400,
      active: true,
    },
  ] as ProfileDto[],
  prefs: {
    Quiet: false,
    AutoConnect: false,
    AutoSubscriptions: true,
    Hotkeys: true,
    Routing: {
      current: 0,
      profiles: [
        { name: 'Весь ПК', custom: false, directDefault: false, ruVpn: true, entries: [] },
        {
          name: 'Игровой режим',
          custom: true,
          directDefault: true,
          ruVpn: false,
          entries: [
            { kind: 'set', target: 'Discord', action: 'vpn', title: 'Discord' },
            { kind: 'set', target: 'YouTube', action: 'vpn', title: 'YouTube' },
            { kind: 'app', target: 'C:\\Games\\Steam\\steam.exe', action: 'direct', title: 'Steam' },
          ],
        },
        { name: 'Только выбранные', custom: true, directDefault: true, ruVpn: false, entries: [] },
      ],
      defaults: { name: 'Без профиля', custom: false, directDefault: false, ruVpn: true, entries: [] },
    },
    Network: {
      AutoNetwork: false,
      Tun: true,
      Proxy: false,
      Admin: true,
      Ai: false,
      Ru: false,
      Retry: true,
      Kill: false,
      Lan: true,
      AdapterFallback: false,
      Resolver: 0,
      AiServer: null,
      StrictShield: true,
      TlsFragment: false,
      UtlsFingerprint: 'chrome',
      Mux: false,
    },
    Light: false,
    Glass: true,
    Black: false,
    Cards: true,
    Animate: true,
    Transparency: 42,
    PingMethod: 1,
    Accent: 'lavender',
    Photo: '',
    Avatar: '',
    Art: false,
    Flags: true,
    Bars: true,
    Compact: false,
    LongTimeout: false,
    ToTray: true,
    Notify: true,
    AutoPing: false,
    PauseHidden: true,
    RememberOrder: true,
    Reverse: false,
  } as Preferences,
  snapshot: {
    version: '2.0.6',
    status: 'disconnected',
    mode: 'TUN',
    active_server_name: 'Франкфурт 1',
    active_country_code: 'DE',
    active_accent_hue: 38,
    active_accent_hex: '#F59E0B',
    active_latency_ms: 42,
    connected_since_ms: null,
    down_total_bytes: 0,
    up_total_bytes: 0,
    speed_history: Array.from({ length: 32 }, (_, i) => ({
      timestamp_ms: Date.now() - (32 - i) * 1000,
      down_bps: 0,
      up_bps: 0,
    })),
    to_tray: true,
    service_available: true,
    is_elevated: false,
    status_message: null,
  } as AppSnapshot,
  apps: [
    { file_name: 'C:\\Program Files\\Discord\\Discord.exe', name: 'Discord', running: true, path_hash: 'h1' },
    { file_name: 'C:\\Program Files\\Google\\Chrome\\chrome.exe', name: 'Google Chrome', running: true, path_hash: 'h2' },
    { file_name: 'C:\\Games\\Steam\\steam.exe', name: 'Steam', running: true, path_hash: 'h3' },
    { file_name: 'C:\\Program Files\\Telegram Desktop\\Telegram.exe', name: 'Telegram', running: true, path_hash: 'h4' },
    { file_name: 'C:\\Users\\Demo\\AppData\\Local\\Programs\\VSCode\\Code.exe', name: 'VS Code', running: false, path_hash: 'h5' },
  ] as AppEntry[],
  logs: [
    { timestamp_ms: Date.now() - 8000, source: 'core', message: 'GudiniVPN v2.0 (браузерное демо-превью)' },
    { timestamp_ms: Date.now() - 4000, source: 'flags', message: 'Загружен кэш флагов (демо SVG)' },
  ] as LogEntry[],
  listeners: new Set<(snap: AppSnapshot) => void>(),
  ticker: null as ReturnType<typeof setInterval> | null,
};

function startMockTelemetry() {
  if (mockState.ticker) return;
  mockState.ticker = setInterval(() => {
    if (mockState.snapshot.status !== 'connected') return;
    const wave = 0.55 + 0.45 * Math.sin(Date.now() / 1700);
    const down = Math.round((2.4 + wave * 9.8 + Math.random() * 2.2) * 1024 * 1024);
    const up = Math.round((0.4 + wave * 1.9 + Math.random() * 0.4) * 1024 * 1024);
    mockState.snapshot = {
      ...mockState.snapshot,
      down_total_bytes: mockState.snapshot.down_total_bytes + down,
      up_total_bytes: mockState.snapshot.up_total_bytes + up,
      speed_history: [
        ...mockState.snapshot.speed_history.slice(-59),
        { timestamp_ms: Date.now(), down_bps: down, up_bps: up },
      ],
    };
    for (const cb of mockState.listeners) cb(mockState.snapshot);
  }, 1000);
}

function syncMockActiveServer(index: number) {
  mockState.servers = mockState.servers.map((s) => ({ ...s, active: s.index === index }));
  const found = mockState.servers.find((s) => s.index === index);
  if (found) {
    mockState.snapshot = {
      ...mockState.snapshot,
      active_server_name: found.name,
      active_country_code: found.country_code,
      active_accent_hex: found.accent_hex,
      active_latency_ms: found.latency_ms,
      active_accent_hue:
        found.country_code === 'DE' ? 38 :
        found.country_code === 'NL' ? 210 :
        found.country_code === 'FI' ? 225 :
        found.country_code === 'PL' ? 355 :
        found.country_code === 'SE' ? 50 :
        found.country_code === 'JP' ? 350 : 290,
    };
  }
}

function makeMockQrSvg(payload: string): string {
  const size = 21;
  let hash = 2166136261;
  for (let i = 0; i < payload.length; i += 1) {
    hash ^= payload.charCodeAt(i);
    hash = Math.imul(hash, 16777619);
  }
  let d = '';
  for (let y = 0; y < size; y += 1) {
    for (let x = 0; x < size; x += 1) {
      const inCorner =
        (x < 7 && y < 7) || (x >= size - 7 && y < 7) || (x < 7 && y >= size - 7);
      let dark = false;
      if (inCorner) {
        const lx = x >= size - 7 ? x - (size - 7) : x;
        const ly = y >= size - 7 ? y - (size - 7) : y;
        dark =
          lx === 0 || lx === 6 || ly === 0 || ly === 6 || (lx >= 2 && lx <= 4 && ly >= 2 && ly <= 4);
      } else {
        hash = Math.imul(hash ^ (x * 31 + y * 17), 16777619);
        dark = (hash & 1) === 1;
      }
      if (dark) d += `M${x + 2},${y + 2}h1v1h-1z`;
    }
  }
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${size + 4} ${size + 4}" shape-rendering="crispEdges"><path fill="currentColor" d="${d}"/></svg>`;
}

// ---------- Публичный API ----------

export const api = {
  getSnapshot: async (): Promise<AppSnapshot> =>
    isTauriRuntime() ? call<AppSnapshot>('get_app_snapshot') : { ...mockState.snapshot },
  getProfiles: async (): Promise<ProfileDto[]> =>
    isTauriRuntime() ? call<ProfileDto[]>('get_profiles') : [...mockState.profiles],
  getServers: async (): Promise<ServerItemDto[]> =>
    isTauriRuntime() ? call<ServerItemDto[]>('get_servers') : [...mockState.servers],
  selectProfile: async (index: number): Promise<void> => {
    if (isTauriRuntime()) return call<void>('select_profile', { index });
    mockState.profiles = mockState.profiles.map((p) => ({ ...p, active: p.index === index }));
  },
  selectServer: async (index: number): Promise<void> => {
    if (isTauriRuntime()) return call<void>('select_server', { index });
    syncMockActiveServer(index);
  },
  toggleFavorite: async (index: number): Promise<boolean> => {
    if (isTauriRuntime()) return call<boolean>('toggle_favorite', { index });
    let next = false;
    mockState.servers = mockState.servers.map((s) => {
      if (s.index !== index) return s;
      next = !s.favorite;
      return { ...s, favorite: next };
    });
    return next;
  },
  refreshProfile: async (index: number): Promise<number> => {
    if (isTauriRuntime()) return call<number>('refresh_profile', { index });
    return mockState.servers.length;
  },
  renameProfile: async (index: number, alias: string): Promise<void> => {
    if (isTauriRuntime()) return call<void>('rename_profile', { index, alias });
    mockState.profiles = mockState.profiles.map((p) => (p.index === index ? { ...p, name: alias } : p));
  },
  deleteProfile: async (index: number): Promise<void> => {
    if (isTauriRuntime()) return call<void>('delete_profile', { index });
    mockState.profiles = mockState.profiles.filter((p) => p.index !== index);
  },
  importSubscription: async (input: string, alias?: string): Promise<number> => {
    if (isTauriRuntime()) return call<number>('import_subscription', { input, alias: alias ?? null });
    return mockState.servers.length;
  },
  connect: async (): Promise<void> => {
    if (isTauriRuntime()) return call<void>('connect_vpn');
    mockState.snapshot = { ...mockState.snapshot, status: 'connecting', status_message: null };
    for (const cb of mockState.listeners) cb(mockState.snapshot);
    await new Promise((r) => setTimeout(r, 650));
    mockState.snapshot = {
      ...mockState.snapshot,
      status: 'connected',
      mixed_port: 7897,
      connected_since_ms: Date.now(),
      status_message: null,
    };
    startMockTelemetry();
    for (const cb of mockState.listeners) cb(mockState.snapshot);
  },
  disconnect: async (): Promise<void> => {
    if (isTauriRuntime()) return call<void>('disconnect_vpn');
    mockState.snapshot = {
      ...mockState.snapshot,
      status: 'disconnected',
      mixed_port: null,
      connected_since_ms: null,
      speed_history: Array.from({ length: 32 }, (_, i) => ({
        timestamp_ms: Date.now() - (32 - i) * 1000,
        down_bps: 0,
        up_bps: 0,
      })),
    };
    for (const cb of mockState.listeners) cb(mockState.snapshot);
  },
  setNetworkMode: async (mode: 'tun' | 'proxy' | 'local'): Promise<void> => {
    if (isTauriRuntime()) return call<void>('set_network_mode', { mode });
    mockState.prefs.Network.AutoNetwork = mode === 'local';
    mockState.prefs.Network.Tun = mode === 'tun';
    mockState.prefs.Network.Proxy = mode === 'proxy';
    mockState.snapshot = {
      ...mockState.snapshot,
      mode: mode === 'proxy' ? 'Прокси' : mode === 'local' ? 'Авто' : 'TUN',
    };
  },
  applySmartPreset: async (preset: SmartPreset, selectedApps: string[]): Promise<void> => {
    if (isTauriRuntime()) return call<void>('apply_smart_preset', { preset, selectedApps });
    mockState.prefs.Routing.current = preset === 'gaming' ? 1 : preset === 'selected_apps_only' ? 2 : 0;
  },
  getSettings: async (): Promise<Preferences> =>
    isTauriRuntime() ? call<Preferences>('get_settings') : JSON.parse(JSON.stringify(mockState.prefs)),
  saveSettings: async (settings: Preferences): Promise<void> => {
    if (isTauriRuntime()) return call<void>('save_settings', { settings });
    mockState.prefs = JSON.parse(JSON.stringify(settings));
  },
  getLogs: async (): Promise<LogEntry[]> =>
    isTauriRuntime() ? call<LogEntry[]>('get_logs') : [...mockState.logs],
  getConnections: async (): Promise<ClashFlow[]> => {
    if (isTauriRuntime()) return call<ClashFlow[]>('get_connections');
    if (mockState.snapshot.status !== 'connected') return [];
    return [
      { metadata: { network: 'tcp', host: 'youtube.com', destinationIP: '142.250.1.1', destinationPort: '443', process: 'chrome.exe' }, download: 84_200_000, upload: 1_240_000 },
      { metadata: { network: 'udp', host: 'gateway.discord.gg', destinationIP: '162.159.135.232', destinationPort: '443', process: 'Discord.exe' }, download: 12_500_000, upload: 4_810_000 },
      { metadata: { network: 'tcp', host: 'api.github.com', destinationIP: '140.82.121.6', destinationPort: '443', process: 'Code.exe' }, download: 1_920_000, upload: 420_000 },
    ];
  },
  pingAllServers: async (only?: ServerItemDto): Promise<PingBatchResponse> => {
    if (isTauriRuntime()) return call<PingBatchResponse>('ping_all_servers', {
      onlyIndex: only?.index ?? null, expectedKey: only?.favorite_key ?? null,
    });
    await new Promise((r) => setTimeout(r, 420));
    const results = mockState.servers.filter(s => !only || s.index === only.index).map((s) => ({
      index: s.index,
      latency_ms: s.udp_only ? null : Math.max(29, (s.latency_ms ?? 60) + Math.round((Math.random() - 0.5) * 14)),
      udp_only: s.udp_only,
      method: s.udp_only ? 'udp' : 'tls',
    }));
    mockState.servers = mockState.servers.map((s) => ({
      ...s,
      latency_ms: results.find(r => r.index === s.index)?.latency_ms ?? s.latency_ms,
    }));
    return {
      results,
      method: 'tls',
      warning: 'Ядра в core/ не найдены — показан реальный TLS ServerHello отклик узлов.',
    };
  },
  listRunningApps: async (): Promise<AppEntry[]> =>
    isTauriRuntime() ? call<AppEntry[]>('list_running_apps') : [...mockState.apps],
  diagnoseNetwork: async (): Promise<NetworkDiagnosis> =>
    isTauriRuntime()
      ? call<NetworkDiagnosis>('diagnose_network_cmd')
      : { env_proxy_vars: [], orphaned_proxy_guard: false, windows_proxy_enabled: false, windows_proxy_server: null },
  repairNetwork: async (): Promise<RepairReport> =>
    isTauriRuntime()
      ? call<RepairReport>('repair_network_cmd')
      : { restored_from_guard: false, proxy_reset: true, dns_flushed: true, env_warnings: [] },
  checkClipboard: async (): Promise<ClipboardCandidate | null> =>
    isTauriRuntime() ? call<ClipboardCandidate | null>('check_clipboard_import') : null,
  copyTerminalProxy: async (shell: 'powershell' | 'cmd' | 'bash' | 'git'): Promise<string> => {
    if (isTauriRuntime()) return call<string>('copy_terminal_proxy', { shell });
    if (!mockState.snapshot.mixed_port) throw new Error('Сначала подключитесь к серверу Gudini.');
    const text = '$env:HTTP_PROXY="http://127.0.0.1:' + mockState.snapshot.mixed_port + '"';
    void navigator.clipboard?.writeText(text);
    return text;
  },
  installServiceElevated: async (): Promise<void> =>
    isTauriRuntime() ? call<void>('install_service_elevated') : undefined,
  generateQrSvg: async (payload: string): Promise<string> =>
    isTauriRuntime() ? call<string>('generate_qr_svg_cmd', { payload }) : makeMockQrSvg(payload),
  probeServices: async (): Promise<ServiceProbeResult[]> => {
    if (isTauriRuntime()) return call<ServiceProbeResult[]>('probe_services_cmd');
    await new Promise((r) => setTimeout(r, 380));
    return [
      { name: 'YouTube', url: 'https://www.youtube.com/generate_204', ok: true, status_code: 204, latency_ms: 49, error: null },
      { name: 'Discord', url: 'https://discord.com/api/v10/gateway', ok: true, status_code: 200, latency_ms: 63, error: null },
      { name: 'ChatGPT', url: 'https://chatgpt.com', ok: true, status_code: 200, latency_ms: 88, error: null },
      { name: 'GitHub', url: 'https://api.github.com', ok: true, status_code: 200, latency_ms: 54, error: null },
      { name: 'Telegram Web', url: 'https://web.telegram.org', ok: true, status_code: 200, latency_ms: 71, error: null },
    ];
  },
  checkExitIp: async (): Promise<ExitCheckReport> => {
    if (isTauriRuntime()) return call<ExitCheckReport>('check_exit_ip_cmd');
    await new Promise((r) => setTimeout(r, 320));
    return {
      ip: '185.214.12.84',
      country: 'Germany',
      org: 'Snow Cloud GmbH',
      via_proxy: mockState.snapshot.status === 'connected',
      dns_ok: true,
      dns_resolvers: ['Cloudflare (DE)', 'Google DoH (172.253.2.100)'],
      dns_leak_detected: false,
      dns_leak_summary: 'Утечек DNS не обнаружено',
      error: null,
    };
  },
  pickExeFile: async (): Promise<AppEntry | null> =>
    isTauriRuntime() ? call<AppEntry | null>('pick_exe_file_cmd') : null,
  exportBackupGudini: async (): Promise<string | null> =>
    isTauriRuntime() ? call<string | null>('export_backup_gudini_cmd') : 'Gudini-backup.gudini',
  importBackupGudini: async (): Promise<string | null> =>
    isTauriRuntime() ? call<string | null>('import_backup_gudini_cmd') : null,
  upsertRouteRule: async (kind: string, target: string, action: string, title?: string): Promise<Preferences> => {
    if (isTauriRuntime()) {
      return call<Preferences>('upsert_route_rule_cmd', { kind, target, action, title: title ?? null });
    }
    const p = mockState.prefs.Routing.profiles[mockState.prefs.Routing.current];
    const ex = p.entries.find((r) => r.kind === kind && r.target.toLowerCase() === target.toLowerCase());
    if (ex) {
      ex.action = action as 'vpn' | 'direct' | 'block';
    } else {
      p.entries.push({ kind, target, action: action as 'vpn' | 'direct' | 'block', title });
    }
    return JSON.parse(JSON.stringify(mockState.prefs));
  },
  removeRouteRule: async (kind: string, target: string): Promise<Preferences> => {
    if (isTauriRuntime()) return call<Preferences>('remove_route_rule_cmd', { kind, target });
    const p = mockState.prefs.Routing.profiles[mockState.prefs.Routing.current];
    p.entries = p.entries.filter((r) => !(r.kind === kind && r.target.toLowerCase() === target.toLowerCase()));
    return JSON.parse(JSON.stringify(mockState.prefs));
  },
  selectRouteProfile: async (index: number): Promise<Preferences> => {
    if (isTauriRuntime()) return call<Preferences>('select_route_profile_cmd', { index });
    mockState.prefs.Routing.current = index;
    return JSON.parse(JSON.stringify(mockState.prefs));
  },
  getCoreBinariesStatus: async (): Promise<CoreBinaryStatusDto[]> => {
    if (isTauriRuntime()) return call<CoreBinaryStatusDto[]>('get_core_binaries_status_cmd');
    return [
      { name: 'sing-box.exe', present: false, valid_sha256: null, status: 'missing' },
      { name: 'xray.exe', present: false, valid_sha256: null, status: 'missing' },
      { name: 'mihomo.exe', present: false, valid_sha256: null, status: 'missing' },
    ];
  },
  openCoreFolder: async (): Promise<void> => {
    if (isTauriRuntime()) return call<void>('open_core_folder_cmd');
  },
  getAdvisorReport: async (): Promise<AdvisorReportDto> => {
    if (isTauriRuntime()) return call<AdvisorReportDto>('get_advisor_report_cmd');
    const net = mockState.prefs.Network;
    const advices: SmartAdvice[] = [];
    if (!net.TlsFragment) {
      advices.push({
        id: 'tspu-tls-fragment',
        severity: 'critical',
        category: 'ТСПУ / DPI',
        title: 'Похоже на фильтрацию SNI со стороны ТСПУ',
        symptom: 'TCP-рукопожатие быстрое (46 ms), но HTTP 204 уходит в таймаут при выключенном TLS Fragmentation.',
        impact: 'Разбиение ClientHello помогает обойти блокировку SNI без смены сервера.',
        action_label: 'Включить в 1 клик',
        action: { kind: 'enable_tls_fragment' },
      });
    }
    if (net.Mux || !mockState.prefs.Routing.profiles[mockState.prefs.Routing.current]?.custom) {
      advices.push({
        id: 'gaming-jitter',
        severity: 'warning',
        category: 'Игры и пинг',
        title: 'Обнаружен Steam — можно снизить джиттер',
        symptom: 'В системе активен игровой лаунчер, при этом нет игрового сплит-маршрута.',
        impact: 'Отключение smux и игровой пресет убирают скачки пинга в UDP-матчах.',
        action_label: 'Оптимизировать под игру',
        action: { kind: 'optimize_gaming' },
      });
    }
    if (!net.Ai) {
      advices.push({
        id: 'ai-unlock',
        severity: 'warning',
        category: 'AI / Antigravity',
        title: 'Включите Gemini & Antigravity Unlock',
        symptom: 'Запущен Antigravity, но выделенный маршрут ИИ выключен.',
        impact: 'Форсированный DoH IPv4 без ECS стабилизирует Gemini, AI Studio и Antigravity.',
        action_label: 'Включить AI Unlock',
        action: { kind: 'enable_ai_unlock' },
      });
    }
    return {
      autopilot: {
        enabled: net.AutoNetwork,
        phase: net.AutoNetwork ? 'monitoring' : 'idle',
        consecutive_failures: 0,
        switches_last_10m: 0,
        cooldown_remaining_secs: 0,
        last_action: net.AutoNetwork ? 'Автопилот: TUN + Zero-Leak + Cloudflare DoH' : null,
        last_reason: net.AutoNetwork ? 'Канал стабилен (46 ms)' : null,
      },
      advices,
    };
  },
  applyAdviceAction: async (action: AdviceAction): Promise<Preferences> => {
    if (isTauriRuntime()) return call<Preferences>('apply_advice_action_cmd', { action });
    const p = mockState.prefs;
    if (action.kind === 'enable_tls_fragment') {
      p.Network.TlsFragment = true;
      p.Network.UtlsFingerprint = 'randomized';
    } else if (action.kind === 'optimize_gaming') {
      p.Network.Mux = false;
      p.Routing.current = Math.min(1, p.Routing.profiles.length - 1);
      if (p.Routing.profiles[p.Routing.current]) {
        p.Routing.profiles[p.Routing.current].custom = true;
      }
    } else if (action.kind === 'disable_overhead_mux') {
      p.Network.Mux = false;
    } else if (action.kind === 'enable_ai_unlock') {
      p.Network.Ai = true;
    } else if (action.kind === 'enable_strict_shield_safe_mtu') {
      p.Network.StrictShield = true;
      p.Network.Retry = true;
    } else if (action.kind === 'switch_to_autopilot') {
      p.Network.AutoNetwork = true;
      p.Network.StrictShield = true;
    }
    return JSON.parse(JSON.stringify(p));
  },
  onCatalogChanged: async (cb: () => void): Promise<UnlistenFn> => {
    if (!isTauriRuntime()) return () => {};
    return listen('catalog-changed', cb);
  },
  onTelemetryTick: async (cb: (snap: AppSnapshot) => void): Promise<UnlistenFn> => {
    if (!isTauriRuntime()) {
      mockState.listeners.add(cb);
      return () => {
        mockState.listeners.delete(cb);
      };
    }
    return listen<AppSnapshot>('telemetry-tick', (event) => cb(event.payload));
  },
  onClipboardCandidate: async (
    cb: (candidate: ClipboardCandidate) => void,
  ): Promise<UnlistenFn> => {
    if (!isTauriRuntime()) return () => {};
    return listen<ClipboardCandidate>('clipboard-candidate', (event) => cb(event.payload));
  },
  setWindowMode: async (pro: boolean): Promise<void> => {
    if (!isTauriRuntime()) return;
    const win = getCurrentWindow();
    if (await win.isMaximized() || await win.isFullscreen()) return;
    const size = pro ? new LogicalSize(920, 620) : new LogicalSize(380, 580);
    await win.setSize(size);
  },
  minimizeWindow: async (): Promise<void> => {
    if (!isTauriRuntime()) return;
    await getCurrentWindow().minimize();
  },
  closeWindowToTray: async (): Promise<void> => {
    if (!isTauriRuntime()) return;
    await getCurrentWindow().close();
  },
};

function toPngObjectUrl(raw: unknown): string | null {
  let bytes: Uint8Array | null = null;
  if (raw instanceof ArrayBuffer) {
    bytes = new Uint8Array(raw);
  } else if (raw instanceof Uint8Array) {
    bytes = raw;
  } else if (Array.isArray(raw)) {
    bytes = new Uint8Array(raw);
  }
  if (!bytes || bytes.byteLength === 0) return null;
  const copy = new Uint8Array(bytes.byteLength);
  copy.set(bytes);
  const blob = new Blob([copy], { type: 'image/png' });
  return URL.createObjectURL(blob);
}

/**
 * Единый кэш `ObjectURL` для бинарных PNG-флагов и иконок приложений.
 * В браузерном режиме отдаёт аккуратные inline SVG data-URL флаги.
 */
export class AssetUrlCache {
  private readonly urls = new Map<string, string>();
  private readonly inflight = new Map<string, Promise<string | null>>();

  async getFlagUrl(code: string): Promise<string | null> {
    const norm = code.toUpperCase();
    if (!isTauriRuntime()) {
      return mockFlagDataUrl(norm);
    }
    const key = `flag:${norm}`;
    return this.load(key, () => call<unknown>('get_flag_png', { code: norm }));
  }

  async getIconUrl(pathHash: string, exePath?: string): Promise<string | null> {
    if (!isTauriRuntime()) return null;
    const key = `icon:${pathHash}`;
    return this.load(key, () =>
      call<unknown>('get_app_icon_png', { pathHash, exePath: exePath ?? null }),
    );
  }

  private async load(key: string, fetcher: () => Promise<unknown>): Promise<string | null> {
    const cached = this.urls.get(key);
    if (cached) return cached;
    const pending = this.inflight.get(key);
    if (pending) return pending;

    const promise = (async () => {
      try {
        const raw = await fetcher();
        const url = toPngObjectUrl(raw);
        if (url) this.urls.set(key, url);
        return url;
      } catch {
        return null;
      } finally {
        this.inflight.delete(key);
      }
    })();

    this.inflight.set(key, promise);
    return promise;
  }

  revokeAll(): void {
    for (const url of this.urls.values()) {
      URL.revokeObjectURL(url);
    }
    this.urls.clear();
    this.inflight.clear();
  }
}
