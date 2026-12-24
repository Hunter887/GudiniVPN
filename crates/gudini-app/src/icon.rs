//! Генератор живой динамической иконки (64×64 RGBA с 2×2 supersampling SDF)
//! для системного трея и панели задач Windows.

use gudini_core::state::ConnectionStatus;
use tauri::{AppHandle, Manager};

const DEFAULT_ACCENT_HUE: f32 = 290.0;

/// Точная конвертация OKLCH(L, C, Hdeg) → sRGB `[u8; 3]`, совпадающая с CSS `--accent` и WebGL2-сферой.
pub fn oklch_to_srgb_u8(l_val: f32, c_val: f32, h_deg: f32) -> [u8; 3] {
    let rad = h_deg.to_radians();
    let a = c_val * rad.cos();
    let b = c_val * rad.sin();

    let l_ = l_val + 0.396_337_78 * a + 0.215_803_76 * b;
    let m_ = l_val - 0.105_561_35 * a - 0.063_854_17 * b;
    let s_ = l_val - 0.089_484_18 * a - 1.291_485_5 * b;

    let l = l_ * l_ * l_;
    let m = m_ * m_ * m_;
    let s = s_ * s_ * s_;

    let r_lin = 4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_93 * s;
    let g_lin = -1.268_438 * l + 2.609_757_4 * m - 0.341_319_4 * s;
    let b_lin = -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s;

    let to_srgb = |v: f32| -> u8 {
        let clamped = v.clamp(0.0, 1.0);
        let gamma = if clamped <= 0.003_130_8 {
            12.92 * clamped
        } else {
            1.055 * clamped.powf(1.0 / 2.4) - 0.055
        };
        (gamma * 255.0).round().clamp(0.0, 255.0) as u8
    };

    [to_srgb(r_lin), to_srgb(g_lin), to_srgb(b_lin)]
}

/// Вычисляет оттенок и RGB-цвет текущего акцента, синхронно с UI.
pub fn resolve_accent_rgb(
    accent_pref: &str,
    active_accent_hue: Option<u16>,
    status: ConnectionStatus,
    latency_ms: Option<i32>,
) -> [u8; 3] {
    let hue = if accent_pref == "dynamic:flag" {
        active_accent_hue.map(f32::from).unwrap_or(DEFAULT_ACCENT_HUE)
    } else if accent_pref == "dynamic:telemetry" {
        if status != ConnectionStatus::Connected {
            DEFAULT_ACCENT_HUE
        } else {
            match latency_ms {
                None => 165.0,
                Some(ms) if ms < 0 => 165.0,
                Some(ms) if ms < 80 => 155.0,
                Some(ms) if ms <= 180 => 68.0,
                Some(_) => 16.0,
            }
        }
    } else {
        match accent_pref {
            "emerald" => 162.0,
            "cyan" => 205.0,
            "amber" => 68.0,
            "rose" => 16.0,
            _ => DEFAULT_ACCENT_HUE,
        }
    };
    oklch_to_srgb_u8(0.74, 0.17, hue)
}

fn blend(dst: &mut [f32; 4], sr: f32, sg: f32, sb: f32, sa: f32) {
    if sa <= 0.0 {
        return;
    }
    let inv = 1.0 - sa;
    let out_a = sa + dst[3] * inv;
    if out_a <= 1e-6 {
        *dst = [0.0; 4];
        return;
    }
    dst[0] = (sr * sa + dst[0] * dst[3] * inv) / out_a;
    dst[1] = (sg * sa + dst[1] * dst[3] * inv) / out_a;
    dst[2] = (sb * sa + dst[2] * dst[3] * inv) / out_a;
    dst[3] = out_a;
}

/// Рендерит SDF RGBA-иконку `64×64` с 2×2 антиалиасингом.
/// - `Idle`: тёмно-графитовое ядро с объёмным кольцом в цвете `accent_rgb`.
/// - `Connected`: яркая объёмная сфера в цвете `accent_rgb` + изумрудная статусная точка.
pub fn render_dynamic_app_icon(accent_rgb: [u8; 3], connected: bool) -> tauri::image::Image<'static> {
    const SIZE: usize = 64;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];
    let ar = accent_rgb[0] as f32 / 255.0;
    let ag = accent_rgb[1] as f32 / 255.0;
    let ab = accent_rgb[2] as f32 / 255.0;

    let offsets: [(f32, f32); 4] = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)];

    for y in 0..SIZE {
        for x in 0..SIZE {
            let mut acc = [0.0f32; 4];
            for (ox, oy) in offsets {
                let px = x as f32 + ox;
                let py = y as f32 + oy;
                let dx = px - 32.0;
                let dy = py - 32.0;
                let dist = (dx * dx + dy * dy).sqrt();
                let mut col = [0.0f32; 4];

                let outer_r = if connected { 27.0 } else { 25.5 };
                if dist < outer_r + 4.5 && connected {
                    // Мягкое внешнее свечение в Connected
                    let g = ((outer_r + 4.5 - dist) / 7.5).clamp(0.0, 1.0);
                    blend(&mut col, ar, ag, ab, g * g * 0.42);
                }

                // Основной диск (SDF сглаживание края ~1.2px)
                let mask = ((outer_r + 0.6 - dist) / 1.2).clamp(0.0, 1.0);
                if mask > 0.0 {
                    let nx = (dx / outer_r).clamp(-1.0, 1.0);
                    let ny = (dy / outer_r).clamp(-1.0, 1.0);
                    let nz = (1.0 - (nx * nx + ny * ny)).max(0.0).sqrt();
                    let light = (-0.35 * nx - 0.45 * ny + 0.85 * nz).max(0.0);
                    let spec = light.powf(12.0) * 0.55;
                    let rim = (1.0 - nz).powf(2.6);

                    if connected {
                        // Объёмная светящаяся сфера в цвете акцента
                        let base_mix = 0.25 + 0.75 * nz;
                        let sr = (ar * base_mix + spec + rim * (0.28 + ar * 0.72)).clamp(0.0, 1.0);
                        let sg = (ag * base_mix + spec + rim * (0.28 + ag * 0.72)).clamp(0.0, 1.0);
                        let sb = (ab * base_mix + spec + rim * (0.28 + ab * 0.72)).clamp(0.0, 1.0);
                        blend(&mut col, sr, sg, sb, mask);
                    } else {
                        // Тёмно-графитовое ядро + акцентное кольцо
                        let ring_w = 5.0;
                        let inner_r = outer_r - ring_w;
                        let ring_t = ((dist - inner_r + 0.8) / 1.6).clamp(0.0, 1.0);
                        let core_r = 0.075 + 0.06 * light;
                        let core_g = 0.075 + 0.06 * light;
                        let core_b = 0.115 + 0.08 * light;
                        let ring_r = (ar * (0.65 + 0.35 * light) + spec * 0.6).clamp(0.0, 1.0);
                        let ring_g = (ag * (0.65 + 0.35 * light) + spec * 0.6).clamp(0.0, 1.0);
                        let ring_b = (ab * (0.65 + 0.35 * light) + spec * 0.6).clamp(0.0, 1.0);
                        let sr = core_r * (1.0 - ring_t) + ring_r * ring_t;
                        let sg = core_g * (1.0 - ring_t) + ring_g * ring_t;
                        let sb = core_b * (1.0 - ring_t) + ring_b * ring_t;
                        blend(&mut col, sr, sg, sb, mask);
                    }
                }

                // Контрастная изумрудная статусная точка в Connected (50, 50)
                if connected {
                    let sdx = px - 50.0;
                    let sdy = py - 50.0;
                    let sdist = (sdx * sdx + sdy * sdy).sqrt();
                    let halo_mask = ((10.6 - sdist) / 1.2).clamp(0.0, 1.0);
                    blend(&mut col, 0.06, 0.06, 0.10, halo_mask);
                    let dot_mask = ((7.8 - sdist) / 1.2).clamp(0.0, 1.0);
                    blend(&mut col, 0.20, 0.88, 0.60, dot_mask);
                }

                acc[0] += col[0] * col[3];
                acc[1] += col[1] * col[3];
                acc[2] += col[2] * col[3];
                acc[3] += col[3];
            }

            let out_a = (acc[3] * 0.25).clamp(0.0, 1.0);
            let idx = (y * SIZE + x) * 4;
            if out_a > 1e-5 {
                rgba[idx] = ((acc[0] / acc[3]) * 255.0).round().clamp(0.0, 255.0) as u8;
                rgba[idx + 1] = ((acc[1] / acc[3]) * 255.0).round().clamp(0.0, 255.0) as u8;
                rgba[idx + 2] = ((acc[2] / acc[3]) * 255.0).round().clamp(0.0, 255.0) as u8;
                rgba[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    tauri::image::Image::new_owned(rgba, SIZE as u32, SIZE as u32)
}

/// Синхронно обновляет иконку в системном трее и на панели задач окна.
pub fn sync_dynamic_icons(app: &AppHandle, accent_rgb: [u8; 3], connected: bool) {
    let icon = render_dynamic_app_icon(accent_rgb, connected);
    if let Some(tray) = app.tray_by_id("gudini-tray") {
        let _ = tray.set_icon(Some(icon.clone()));
    }
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_icon(icon);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_64x64_dynamic_icons_for_idle_and_connected() {
        let rgb = resolve_accent_rgb("lavender", None, ConnectionStatus::Disconnected, None);
        let idle = render_dynamic_app_icon(rgb, false);
        assert_eq!(idle.width(), 64);
        assert_eq!(idle.height(), 64);
        assert_eq!(idle.rgba().len(), 64 * 64 * 4);

        let conn = render_dynamic_app_icon(rgb, true);
        // Пиксель центра статусной точки (50, 50) должен быть ярко-изумрудным в Connected
        let idx = (50 * 64 + 50) * 4;
        assert!(conn.rgba()[idx + 1] > 180);
        assert!(conn.rgba()[idx + 3] > 240);
    }
}
