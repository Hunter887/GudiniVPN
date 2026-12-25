import type { AppSnapshot } from './types';

export const DEFAULT_ACCENT_HUE = 290;

export const CLASSIC_ACCENTS: { id: string; label: string; hue: number }[] = [
  { id: 'lavender', label: 'Лаванда', hue: 290 },
  { id: 'emerald', label: 'Изумруд', hue: 162 },
  { id: 'cyan', label: 'Бирюза', hue: 205 },
  { id: 'amber', label: 'Янтарь', hue: 68 },
  { id: 'rose', label: 'Коралл', hue: 16 },
];

/**
 * Удаляет Regional Indicator эмодзи флагов, которые Windows рендерит как жёлтые квадраты.
 */
export function stripFlagEmojis(text: string): string {
  return text
    .replace(/[\u{1F1E6}-\u{1F1FF}\u{FE0F}\u{200D}]/gu, '')
    .replace(/\s{2,}/g, ' ')
    .replace(/^[\s|·\-–—]+|[\s|·\-–—]+$/g, '')
    .trim();
}

export function pluralNodes(count: number): string {
  const n = Math.abs(count) % 100;
  const n1 = n % 10;
  if (n > 10 && n < 20) return `${count} узлов`;
  if (n1 > 1 && n1 < 5) return `${count} узла`;
  if (n1 === 1) return `${count} узел`;
  return `${count} узлов`;
}

export function formatExpiry(unixSec: number): string | null {
  if (!Number.isFinite(unixSec) || unixSec <= 0) return null;
  const date = new Date(unixSec * 1000);
  if (Number.isNaN(date.getTime())) return null;
  return date.toLocaleDateString('ru-RU', {
    day: '2-digit',
    month: 'short',
    year: 'numeric',
  });
}

export function formatSpeed(bps: number): string {
  const { value, unit } = splitSpeed(bps);
  return `${value} ${unit}`;
}

export function splitSpeed(bps: number): { value: string; unit: string } {
  if (!Number.isFinite(bps) || bps <= 0) return { value: '0.0', unit: 'KB/s' };
  if (bps < 1024) return { value: String(Math.round(bps)), unit: 'B/s' };
  const kb = bps / 1024;
  if (kb < 1024) return { value: kb.toFixed(1), unit: 'KB/s' };
  const mb = kb / 1024;
  if (mb < 1024) return { value: mb.toFixed(2), unit: 'MB/s' };
  return { value: (mb / 1024).toFixed(2), unit: 'GB/s' };
}

export function protocolBadgeClass(_protocol: string): string {
  return 'bg-white/[0.06] text-[var(--text-secondary)]';
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 Б';
  const units = ['Б', 'КБ', 'МБ', 'ГБ', 'ТБ'];
  let val = bytes;
  let i = 0;
  while (val >= 1024 && i < units.length - 1) {
    val /= 1024;
    i += 1;
  }
  return `${val < 10 && i > 0 ? val.toFixed(2) : val.toFixed(1)} ${units[i]}`;
}

export function formatUptime(sinceMs: number | null, nowMs: number): string {
  if (!sinceMs || nowMs < sinceMs) return '00:00:00';
  const totalSec = Math.floor((nowMs - sinceMs) / 1000);
  const h = Math.floor(totalSec / 3600);
  const m = Math.floor((totalSec % 3600) / 60);
  const s = totalSec % 60;
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${pad(h)}:${pad(m)}:${pad(s)}`;
}

export function resolveAccentHue(accentPref: string, snapshot: AppSnapshot | null): number {
  if (accentPref === 'dynamic:flag') {
    return snapshot?.active_accent_hue ?? DEFAULT_ACCENT_HUE;
  }
  if (accentPref === 'dynamic:telemetry') {
    if (!snapshot || snapshot.status !== 'connected') {
      return DEFAULT_ACCENT_HUE;
    }
    const latency = snapshot.active_latency_ms;
    if (latency === null || latency === undefined) return 165;
    if (latency < 80) return 155;
    if (latency <= 180) return 68;
    return 16;
  }
  const preset = CLASSIC_ACCENTS.find((p) => p.id === accentPref);
  return preset ? preset.hue : DEFAULT_ACCENT_HUE;
}

export function computeTrafficBreathScale(downBps: number, connected: boolean): number {
  if (!connected || downBps <= 0) return 1;
  const norm = Math.min(1, Math.log10(downBps / 1024 + 1) / 4.5);
  return 1 + norm * 0.14;
}

export function latencyToneClass(ms: number | null, udpOnly: boolean): string {
  if (udpOnly) return 'border-[var(--accent-border)] bg-[var(--accent-soft)] text-[var(--accent-strong)]';
  if (ms === null) return 'border-white/[0.08] bg-white/[0.04] text-[var(--text-muted)]';
  if (ms < 100) return 'text-emerald-300 bg-emerald-500/12 border-emerald-400/25';
  if (ms < 200) return 'text-amber-300 bg-amber-500/12 border-amber-400/25';
  return 'text-rose-300 bg-rose-500/12 border-rose-400/25';
}

export function signalBarsCount(ms: number | null, udpOnly: boolean): number {
  if (udpOnly) return 3;
  if (ms === null) return 0;
  if (ms < 70) return 4;
  if (ms < 130) return 3;
  if (ms < 220) return 2;
  return 1;
}

export function latencyColor(ms: number | null | undefined, isLight = false): string {
  if (ms === null || ms === undefined) return 'var(--text-muted)';
  if (ms < 100) return isLight ? '#059669' : '#34d399';
  if (ms <= 250) return isLight ? '#d97706' : '#fbbf24';
  return isLight ? '#e11d48' : '#fb7185';
}

export function signalBarColor(ms: number | null, udpOnly: boolean): string {
  if (udpOnly) return 'var(--accent)';
  if (ms === null) return 'var(--text-muted)';
  if (ms < 100) return '#6ee7b7';
  if (ms < 200) return '#fcd34d';
  return '#fda4af';
}

/**
 * Точная конвертация OKLCH(L, C, Hdeg) → sRGB [0..1] для 100% совпадения цвета
 * WebGL2-сферы с CSS `oklch(L C H)`.
 */
export function oklchToSrgb(L: number, C: number, hDeg: number): [number, number, number] {
  const rad = (hDeg * Math.PI) / 180;
  const a = C * Math.cos(rad);
  const b = C * Math.sin(rad);

  const l_ = L + 0.3963377774 * a + 0.2158037573 * b;
  const m_ = L - 0.1055613458 * a - 0.0638541728 * b;
  const s_ = L - 0.0894841775 * a - 1.2914855480 * b;

  const l = l_ * l_ * l_;
  const m = m_ * m_ * m_;
  const s = s_ * s_ * s_;

  const rLin = 4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s;
  const gLin = -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s;
  const bLin = -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s;

  const toSrgb = (v: number) => {
    const c = Math.max(0, Math.min(1, v));
    return c <= 0.0031308 ? 12.92 * c : 1.055 * Math.pow(c, 1 / 2.4) - 0.055;
  };

  return [toSrgb(rLin), toSrgb(gLin), toSrgb(bLin)];
}
