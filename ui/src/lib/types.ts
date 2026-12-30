export type ConnectionStatus =
  | 'disconnected'
  | 'connecting'
  | 'connected'
  | 'interrupted'
  | 'disconnecting'
  | 'reconnecting'
  | 'error';

export type SmartPreset = 'gaming' | 'selected_apps_only' | 'bypass_lan_and_ru';

export type ProTab = 'servers' | 'routing' | 'connections' | 'system';

export interface SpeedPoint {
  timestamp_ms: number;
  down_bps: number;
  up_bps: number;
}

export interface AppSnapshot {
  version: string;
  status: ConnectionStatus;
  mode: string;
  active_server_name: string | null;
  active_country_code: string | null;
  active_accent_hue: number | null;
  active_accent_hex: string | null;
  active_latency_ms: number | null;
  connected_since_ms: number | null;
  down_total_bytes: number;
  up_total_bytes: number;
  speed_history: SpeedPoint[];
  to_tray: boolean;
  can_install_service?: boolean;
  lite_recommended?: boolean;
  mixed_port?: number | null;
  service_available: boolean;
  is_elevated: boolean;
  status_message: string | null;
}

export interface RouteRule {
  kind: string;
  target: string;
  action: 'vpn' | 'direct' | 'block';
  title?: string | null;
  server?: string | null;
}

export interface RouteProfile {
  name: string;
  custom: boolean;
  directDefault: boolean;
  ruVpn: boolean;
  entries: RouteRule[];
}

export interface RouteBook {
  current: number;
  profiles: RouteProfile[];
  defaults: RouteProfile;
}

export interface NetworkOptions {
  AutoNetwork: boolean;
  Tun: boolean;
  Proxy: boolean;
  Admin: boolean;
  Ai: boolean;
  Ru: boolean;
  Retry: boolean;
  Kill: boolean;
  Lan: boolean;
  AdapterFallback: boolean;
  Resolver: number;
  AiServer?: string | null;
  StrictShield: boolean;
  TlsFragment: boolean;
  UtlsFingerprint: string;
  Mux: boolean;
}

export interface Preferences {
  Quiet: boolean;
  AutoConnect: boolean;
  AutoSubscriptions: boolean;
  Hotkeys: boolean;
  Routing: RouteBook;
  Network: NetworkOptions;
  Light: boolean;
  Glass: boolean;
  Black: boolean;
  Cards: boolean;
  Animate: boolean;
  PerformanceMode?: 'auto' | 'lite' | 'full';
  Transparency: number;
  PingMethod: number;
  Accent: string;
  Photo: string;
  Avatar: string;
  Art: boolean;
  Flags: boolean;
  Bars: boolean;
  Compact: boolean;
  LongTimeout: boolean;
  ToTray: boolean;
  Notify: boolean;
  AutoPing: boolean;
  PauseHidden: boolean;
  RememberOrder: boolean;
  Reverse: boolean;
}

export interface ProfileDto {
  index: number;
  name: string;
  input: string;
  server_count: number;
  upload: number;
  download: number;
  total: number;
  expires: number;
  active: boolean;
}

export interface ServerItemDto {
  index: number;
  favorite_key: string;
  name: string;
  host: string;
  port: number;
  protocol: string;
  transport: string;
  country_code: string;
  country_name: string;
  raw_uri: string;
  accent_hex: string;
  latency_ms: number | null;
  udp_only: boolean;
  favorite: boolean;
  active: boolean;
}

export interface PingResult {
  index: number;
  latency_ms: number | null;
  udp_only: boolean;
  method?: string;
}

export interface PingBatchResponse {
  results: PingResult[];
  method: string;
  warning: string | null;
}

export interface AppEntry {
  file_name: string;
  name: string;
  running: boolean;
  path_hash: string;
}

export interface ClashConnectionMeta {
  network: string;
  host: string;
  destinationIP: string;
  destinationPort: string;
  process: string;
}

export interface ClashFlow {
  metadata: ClashConnectionMeta;
  download: number;
  upload: number;
}

export interface LogEntry {
  timestamp_ms: number;
  source: string;
  message: string;
}

export interface NetworkDiagnosis {
  env_proxy_vars: [string, string][];
  orphaned_proxy_guard: boolean;
  windows_proxy_enabled: boolean;
  windows_proxy_server: string | null;
}

export interface RepairReport {
  restored_from_guard: boolean;
  proxy_reset: boolean;
  dns_flushed: boolean;
  env_warnings: string[];
}

export interface ClipboardCandidate {
  raw: string;
  is_subscription: boolean;
  label: string;
}

export interface ServiceProbeResult {
  name: string;
  url: string;
  ok: boolean;
  status_code: number | null;
  latency_ms: number | null;
  error: string | null;
}

export interface ExitCheckReport {
  ip: string | null;
  country: string | null;
  org: string | null;
  via_proxy: boolean;
  dns_ok: boolean;
  dns_resolvers: string[];
  dns_leak_detected: boolean | null;
  dns_leak_summary: string | null;
  error: string | null;
}

export interface CoreBinaryStatusDto {
  name: string;
  present: boolean;
  valid_sha256: boolean | null;
  status: 'valid' | 'missing' | 'mismatch';
}

export type AutopilotPhase =
  | 'idle'
  | 'monitoring'
  | 'degraded_confirming'
  | 'cooldown'
  | 'waiting_for_internet'
  | 'circuit_breaker_open'
  | 'escalated_tls_fragment';

export interface AutopilotStatusDto {
  enabled: boolean;
  phase: AutopilotPhase;
  consecutive_failures: number;
  switches_last_10m: number;
  cooldown_remaining_secs: number;
  last_action: string | null;
  last_reason: string | null;
}

export type AdviceSeverity = 'info' | 'warning' | 'critical';

export type AdviceAction =
  | { kind: 'enable_tls_fragment' }
  | { kind: 'optimize_gaming' }
  | { kind: 'disable_overhead_mux' }
  | { kind: 'enable_ai_unlock' }
  | { kind: 'enable_strict_shield_safe_mtu' }
  | { kind: 'repair_network' }
  | { kind: 'install_service' }
  | { kind: 'switch_to_autopilot' };

export interface SmartAdvice {
  id: string;
  severity: AdviceSeverity;
  category: string;
  title: string;
  symptom: string;
  impact: string;
  action_label: string;
  action: AdviceAction;
}

export interface AdvisorReportDto {
  autopilot: AutopilotStatusDto;
  advices: SmartAdvice[];
}
