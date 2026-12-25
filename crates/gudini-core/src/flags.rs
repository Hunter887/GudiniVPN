//! Парсер бинарного файла `flags.bin` (flag-icons 7.8.0) и определение страны по имени узла.
//! Полная совместимость с `legacy/Profiles.cs`.

use std::collections::HashMap;
use std::fs;
use std::io::Cursor;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{GudiniError, Result};

/// Доминирующий насыщенный цвет флага для «живого акцента» (хамелеон-подсветки) UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlagAccent {
    pub hue: u16,
    pub rgb: [u8; 3],
    pub hex: String,
}

impl Default for FlagAccent {
    fn default() -> Self {
        Self {
            hue: 290,
            rgb: [182, 155, 255],
            hex: "#B69BFF".to_owned(),
        }
    }
}

fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let l = (max + min) * 0.5;
    let d = max - min;
    if d < f32::EPSILON {
        return (0.0, 0.0, l);
    }
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if (max - rf).abs() < f32::EPSILON {
        ((gf - bf) / d + if gf < bf { 6.0 } else { 0.0 }) * 60.0
    } else if (max - gf).abs() < f32::EPSILON {
        ((bf - rf) / d + 2.0) * 60.0
    } else {
        ((rf - gf) / d + 4.0) * 60.0
    };
    (h.rem_euclid(360.0), s, l)
}

/// Извлекает доминирующий насыщенный цвет из PNG-байтов флага.
/// Возвращает `None` для полностью ахроматичных или повреждённых изображений.
pub fn extract_dominant_accent(png_bytes: &[u8]) -> Option<FlagAccent> {
    let mut decoder = png::Decoder::new(Cursor::new(png_bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let buf_size = reader.output_buffer_size()?;
    let mut buf = vec![0u8; buf_size];
    let info = reader.next_frame(&mut buf).ok()?;
    let bytes = &buf[..info.buffer_size()];

    let stride = match info.color_type {
        png::ColorType::Rgba => 4usize,
        png::ColorType::Rgb => 3usize,
        png::ColorType::GrayscaleAlpha => 2usize,
        png::ColorType::Grayscale => 1usize,
        png::ColorType::Indexed => return None,
    };

    // 24 корзины оттенка по 15 градусов, взвешенные по насыщенности пикселя.
    let mut weights = [0.0f64; 24];
    let mut sum_r = [0.0f64; 24];
    let mut sum_g = [0.0f64; 24];
    let mut sum_b = [0.0f64; 24];

    for pixel in bytes.chunks_exact(stride) {
        let (r, g, b, a) = match stride {
            4 => (pixel[0], pixel[1], pixel[2], pixel[3]),
            3 => (pixel[0], pixel[1], pixel[2], 255),
            _ => continue,
        };
        if a < 128 {
            continue;
        }
        let (h, s, l) = rgb_to_hsl(r, g, b);
        if s < 0.20 || l < 0.15 || l > 0.90 {
            continue;
        }
        let bin = ((h / 15.0).floor() as usize).min(23);
        let w = (s as f64) * (1.0 - ((l - 0.5).abs() as f64));
        weights[bin] += w;
        sum_r[bin] += r as f64 * w;
        sum_g[bin] += g as f64 * w;
        sum_b[bin] += b as f64 * w;
    }

    let (best_bin, &best_weight) = weights
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))?;
    if best_weight <= 0.0 {
        return None;
    }

    let r = (sum_r[best_bin] / best_weight).round().clamp(0.0, 255.0) as u8;
    let g = (sum_g[best_bin] / best_weight).round().clamp(0.0, 255.0) as u8;
    let b = (sum_b[best_bin] / best_weight).round().clamp(0.0, 255.0) as u8;
    let (h, _, _) = rgb_to_hsl(r, g, b);
    Some(FlagAccent {
        hue: (h.round() as u16) % 360,
        rgb: [r, g, b],
        hex: format!("#{r:02X}{g:02X}{b:02X}"),
    })
}

const BUILTIN_ALIASES: &[(&str, &str)] = &[
    ("США", "US"),
    ("USA", "US"),
    ("UK", "GB"),
    ("Англия", "GB"),
    ("РФ", "RU"),
    ("ОАЭ", "AE"),
    ("Хельсинки", "FI"),
    ("Амстердам", "NL"),
    ("Франкфурт", "DE"),
    ("Лондон", "GB"),
    ("Варшава", "PL"),
    ("Москва", "RU"),
    ("Токио", "JP"),
    ("Нью-Йорк", "US"),
    ("Стокгольм", "SE"),
    ("Париж", "FR"),
    ("Берлин", "DE"),
    ("Стамбул", "TR"),
    ("Amsterdam", "NL"),
    ("Frankfurt", "DE"),
    ("London", "GB"),
    ("Paris", "FR"),
    ("Tokyo", "JP"),
    ("Helsinki", "FI"),
    ("Warsaw", "PL"),
];

#[derive(Debug, Clone, Default)]
pub struct FlagStore {
    images: HashMap<String, Vec<u8>>,
    country_names: HashMap<String, String>,
    regions: HashMap<String, String>,
    accents: HashMap<String, FlagAccent>,
}

fn read_i32_le(bytes: &[u8], cursor: &mut usize) -> Result<usize> {
    let end = cursor
        .checked_add(4)
        .filter(|&e| e <= bytes.len())
        .ok_or_else(|| GudiniError::Format("Неожиданный конец файла flags.bin.".to_owned()))?;
    let mut arr = [0u8; 4];
    arr.copy_from_slice(&bytes[*cursor..end]);
    *cursor = end;
    let val = i32::from_le_bytes(arr);
    usize::try_from(val)
        .map_err(|_| GudiniError::Format("Некорректная длина записи в flags.bin.".to_owned()))
}

fn read_slice<'a>(bytes: &'a [u8], cursor: &mut usize, len: usize) -> Result<&'a [u8]> {
    let end = cursor
        .checked_add(len)
        .filter(|&e| e <= bytes.len())
        .ok_or_else(|| GudiniError::Format("Повреждённая запись в flags.bin.".to_owned()))?;
    let slice = &bytes[*cursor..end];
    *cursor = end;
    Ok(slice)
}

fn extract_regional_indicator_flag(title: &str) -> Option<(String, String)> {
    let mut chars = title.char_indices().peekable();
    while let Some((start_idx, ch)) = chars.next() {
        if ('\u{1F1E6}'..='\u{1F1FF}').contains(&ch)
            && let Some(&(next_idx, next_ch)) = chars.peek()
                && ('\u{1F1E6}'..='\u{1F1FF}').contains(&next_ch) {
                    let c1 = (b'A' + (ch as u32 - 0x1F1E6) as u8) as char;
                    let c2 = (b'A' + (next_ch as u32 - 0x1F1E6) as u8) as char;
                    let code = format!("{c1}{c2}");
                    let end_idx = next_idx + next_ch.len_utf8();
                    let flag_slice = &title[start_idx..end_idx];
                    let cleaned = title.replace(flag_slice, "").trim().to_owned();
                    return Some((code, cleaned));
                }
    }
    None
}

const HOST_PREFIX_ALIASES: &[(&str, &str)] = &[
    ("serbrs", "RS"),
    ("serbia", "RS"),
    ("serb", "RS"),
    ("belgrade", "RS"),
    ("frankfurt", "DE"),
    ("germany", "DE"),
    ("fra", "DE"),
    ("amsterdam", "NL"),
    ("nether", "NL"),
    ("ams", "NL"),
    ("warsaw", "PL"),
    ("poland", "PL"),
    ("waw", "PL"),
    ("helsinki", "FI"),
    ("finland", "FI"),
    ("hel", "FI"),
    ("vienna", "AT"),
    ("austria", "AT"),
    ("vie", "AT"),
    ("stockholm", "SE"),
    ("sweden", "SE"),
    ("arn", "SE"),
    ("istanbul", "TR"),
    ("turkey", "TR"),
    ("ist", "TR"),
    ("london", "GB"),
    ("lon", "GB"),
    ("paris", "FR"),
    ("france", "FR"),
    ("cdg", "FR"),
    ("tokyo", "JP"),
    ("japan", "JP"),
    ("nrt", "JP"),
    ("singapore", "SG"),
    ("sin", "SG"),
];

const IGNORED_GENERIC_TLDS: &[&str] = &[
    "io", "me", "ai", "tv", "cc", "co", "gg", "to", "ly", "sh", "so", "nu", "ms", "vc", "ws",
    "fm", "im", "ag", "cx", "is", "la",
];

/// Удаляет все Regional Indicator эмодзи флагов (`\u{1F1E6}..=\u{1F1FF}`) и схлопывает пробелы.
pub fn strip_flag_emojis(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut prev_space = false;
    for ch in text.chars() {
        if ('\u{1F1E6}'..='\u{1F1FF}').contains(&ch) {
            continue;
        }
        if ch.is_whitespace() {
            if !prev_space && !out.is_empty() {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out.trim_matches(|c: char| c.is_whitespace() || matches!(c, '|' | '·' | '-' | '–' | '—'))
        .to_owned()
}

fn is_segment_separator(ch: char) -> bool {
    matches!(
        ch,
        '·' | '|' | ',' | '/' | ':' | '#' | '(' | ')' | '[' | ']' | '•' | '–' | '—'
    )
}

impl FlagStore {
    pub fn from_file(path: &Path) -> Result<Self> {
        let bytes = fs::read(path)?;
        Self::from_bytes(&bytes)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let mut store = Self::default();
        let mut cursor = 0usize;

        while cursor < bytes.len() {
            let meta_len = read_i32_le(bytes, &mut cursor)?;
            let meta_bytes = read_slice(bytes, &mut cursor, meta_len)?;
            let meta = std::str::from_utf8(meta_bytes)
                .map_err(|_| GudiniError::Format("Некорректный UTF-8 в flags.bin.".to_owned()))?;
            let parts: Vec<&str> = meta.split('|').collect();
            let code = parts.first().copied().unwrap_or("").trim().to_ascii_uppercase();
            if let Some(ru_name) = parts.get(1)
                && !ru_name.is_empty() {
                    store.country_names.insert(code.clone(), (*ru_name).to_owned());
                }
            let png_len = read_i32_le(bytes, &mut cursor)?;
            let png_bytes = read_slice(bytes, &mut cursor, png_len)?;
            if let Some(accent) = extract_dominant_accent(png_bytes) {
                store.accents.insert(code.clone(), accent);
            }
            store.images.insert(code.clone(), png_bytes.to_vec());

            for part in parts {
                if part.chars().count() > 2 {
                    store.regions.insert(part.to_lowercase(), code.clone());
                }
            }
        }

        for &(alias, code) in BUILTIN_ALIASES {
            store.regions.insert(alias.to_lowercase(), code.to_owned());
        }

        Ok(store)
    }

    pub fn len(&self) -> usize {
        self.images.len()
    }

    pub fn is_empty(&self) -> bool {
        self.images.is_empty()
    }

    /// Возвращает PNG-байты флага с фоллбэком на `"XX"`.
    pub fn png_for(&self, code: &str) -> Option<&[u8]> {
        let upper = code.to_ascii_uppercase();
        self.images
            .get(&upper)
            .or_else(|| self.images.get("XX"))
            .map(Vec::as_slice)
    }

    /// Возвращает доминирующий насыщенный цвет флага (fallback — фирменный лавандовый `#A78BFA`).
    pub fn accent_for(&self, code: &str) -> FlagAccent {
        let upper = code.to_ascii_uppercase();
        self.accents.get(&upper).cloned().unwrap_or_default()
    }

    /// Возвращает русское название страны для кода (`"*"` -> `"Избранные"`).
    pub fn country_name(&self, code: &str) -> &str {
        if code == "*" {
            return "Избранные";
        }
        let upper = code.to_ascii_uppercase();
        if upper != "XX"
            && let Some(name) = self.country_names.get(&upper) {
                return name.as_str();
            }
        "Другие серверы"
    }

    /// Определяет 2-буквенный код страны и очищает флаг-эмодзи из названия узла.
    pub fn detect_country(&self, raw_title: &str) -> (String, String) {
        if let Some((code, cleaned)) = extract_regional_indicator_flag(raw_title) {
            return (code, cleaned);
        }

        for segment in raw_title
            .split(is_segment_separator)
            .flat_map(|s| s.split(" - "))
        {
            let key = segment.trim().to_lowercase();
            if let Some(code) = self.regions.get(&key) {
                return (code.clone(), raw_title.to_owned());
            }
        }

        // Поиск по буквенным словам (как `\p{L}+` в `legacy/Profiles.cs`).
        let mut word = String::new();
        let check_word = |w: &str| -> Option<String> {
            if w.is_empty() {
                return None;
            }
            let lower = w.to_lowercase();
            if let Some(code) = self.regions.get(&lower) {
                return Some(code.clone());
            }
            if w.len() == 2 && w.is_ascii() {
                let upper = w.to_ascii_uppercase();
                if self.images.contains_key(&upper) {
                    return Some(upper);
                }
            }
            None
        };

        for ch in raw_title.chars() {
            if ch.is_alphabetic() {
                word.push(ch);
            } else if !word.is_empty() {
                if let Some(code) = check_word(&word) {
                    return (code, raw_title.to_owned());
                }
                word.clear();
            }
        }
        if let Some(code) = check_word(&word) {
            return (code, raw_title.to_owned());
        }

        ("XX".to_owned(), raw_title.to_owned())
    }

    /// Определяет код страны по названию узла и дополнительному фоллбэку по `host` (TLD + поддомены),
    /// а также вырезает Unicode-флаги из отображаемого названия.
    pub fn detect_country_with_host(&self, raw_title: &str, host: &str) -> (String, String) {
        let (code, cleaned_raw) = self.detect_country(raw_title);
        let cleaned = strip_flag_emojis(&cleaned_raw);
        if code != "XX" {
            return (code, cleaned);
        }

        let host_clean = host
            .trim()
            .trim_start_matches('[')
            .trim_end_matches(']')
            .to_ascii_lowercase();

        if !host_clean.is_empty() {
            // 1. Проверяем TLD (например, .de, .nl, .pl, .at, .fi, .fr, .uk -> GB, .it -> IT)
            if let Some(tld) = host_clean.rsplit('.').next() {
                if tld == "uk" {
                    return ("GB".to_owned(), cleaned);
                }
                if tld.len() == 2
                    && tld.is_ascii()
                    && tld.chars().all(|c| c.is_ascii_alphabetic())
                    && !IGNORED_GENERIC_TLDS.contains(&tld)
                {
                    let upper = tld.to_ascii_uppercase();
                    if self.images.contains_key(&upper) {
                        return (upper, cleaned);
                    }
                }
            }

            // 2. Проверяем метки поддоменов (разделённые '.', '-', '_')
            for label in host_clean.split(['.', '-', '_']) {
                if label.is_empty() {
                    continue;
                }
                if let Some(found) = self.regions.get(label) {
                    return (found.clone(), cleaned);
                }
                for &(prefix, cc) in HOST_PREFIX_ALIASES {
                    if label.starts_with(prefix) || label == prefix {
                        return (cc.to_owned(), cleaned);
                    }
                }
                if label.len() == 2
                    && label.is_ascii()
                    && label.chars().all(|c| c.is_ascii_alphabetic())
                    && !IGNORED_GENERIC_TLDS.contains(&label)
                {
                    let upper = label.to_ascii_uppercase();
                    if upper != "XX" && self.images.contains_key(&upper) {
                        return (upper, cleaned);
                    }
                }
            }
        }

        ("XX".to_owned(), cleaned)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_real_flags_bin_and_detects_countries() {
        let bytes = include_bytes!("../../../flags.bin");
        let store = FlagStore::from_bytes(bytes).expect("flags.bin");
        assert!(store.len() >= 240, "expected >=240 flags, got {}", store.len());

        let de_png = store.png_for("DE").expect("DE flag");
        assert!(de_png.starts_with(b"\x89PNG"));

        let (code, cleaned) = store.detect_country("🇩🇪 Berlin");
        assert_eq!(code, "DE");
        assert_eq!(cleaned, "Berlin");

        let (code_ru, cleaned_ru) = store.detect_country("Франкфурт #1");
        assert_eq!(code_ru, "DE");
        assert_eq!(cleaned_ru, "Франкфурт #1");

        let (code_alias, _) = store.detect_country("Server - NL | Fast");
        assert_eq!(code_alias, "NL");

        let (code_unknown, cleaned_unknown) = store.detect_country("Unknown Node");
        assert_eq!(code_unknown, "XX");
        assert_eq!(cleaned_unknown, "Unknown Node");

        assert_eq!(store.country_name("*"), "Избранные");
        assert_eq!(store.country_name("XX"), "Другие серверы");
    }

    #[test]
    fn rejects_truncated_flags_bin() {
        assert!(FlagStore::from_bytes(&[10, 0, 0, 0, b'D', b'E']).is_err());
    }

    #[test]
    fn extracts_dominant_accent_from_real_flags() {
        let bytes = include_bytes!("../../../flags.bin");
        let store = FlagStore::from_bytes(bytes).expect("flags.bin");

        let jp = store.accent_for("JP");
        assert!(jp.hex.starts_with('#') && jp.hex.len() == 7);
        assert!(jp.hue < 360);
        // Красный круг на флаге Японии: hue около 0 / 350.
        assert!(jp.hue <= 30 || jp.hue >= 330, "unexpected JP hue: {}", jp.hue);

        let xx = store.accent_for("XX");
        assert_eq!(xx, FlagAccent::default());
    }
}
