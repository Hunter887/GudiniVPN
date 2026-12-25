//! Кольцевой буфер логов фиксированной ёмкости (по строкам и байтам)
//! с обязательным маскированием приватных ключей, UUID, паролей и токенов.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

pub const DEFAULT_LOG_MAX_LINES: usize = 250;
pub const DEFAULT_LOG_MAX_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogEntry {
    pub timestamp_ms: u64,
    pub source: String,
    pub message: String,
}

const URI_SCHEMES: &[&str] = &[
    "vless://",
    "vmess://",
    "trojan://",
    "ss://",
    "hy2://",
    "hysteria2://",
    "wg://",
    "wireguard://",
    "awg://",
    "amneziawg://",
];

fn is_uuid_at(s: &str, start: usize) -> bool {
    let bytes = s.as_bytes();
    if start + 36 > bytes.len() {
        return false;
    }
    let slice = &bytes[start..start + 36];
    for (i, &b) in slice.iter().enumerate() {
        let expected_dash = matches!(i, 8 | 13 | 18 | 23);
        if expected_dash {
            if b != b'-' {
                return false;
            }
        } else if !b.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}

fn mask_uris(input: &str) -> String {
    let mut out = input.to_owned();
    for scheme in URI_SCHEMES {
        let mut search_from = 0usize;
        while search_from < out.len() {
            let lower = out[search_from..].to_ascii_lowercase();
            let Some(rel) = lower.find(scheme) else {
                break;
            };
            let start = search_from + rel;
            let end = out[start..]
                .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ')' | ']' | ','))
                .map(|off| start + off)
                .unwrap_or(out.len());
            let replacement = format!("{scheme}***");
            out.replace_range(start..end, &replacement);
            search_from = start + replacement.len();
        }
    }
    out
}

fn mask_uuids(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < input.len() {
        if is_uuid_at(input, i) {
            out.push_str("***");
            i += 36;
        } else {
            if let Some(ch) = input[i..].chars().next() {
                out.push(ch);
                i += ch.len_utf8();
            } else {
                break;
            }
        }
    }
    out
}

fn mask_key_values(input: &str) -> String {
    const KEYS: &[&str] = &[
        "bearer ",
        "x-hwid=",
        "x-hwid:",
        "x-hwid\":",
        "password=",
        "password:",
        "password\":",
        "private-key=",
        "private-key:",
        "private-key\":",
        "private_key=",
        "private_key:",
        "private_key\":",
        "secret=",
        "secret:",
        "secret\":",
    ];

    let mut out = input.to_owned();
    for key in KEYS {
        let mut search_from = 0usize;
        while search_from < out.len() {
            let lower = out[search_from..].to_ascii_lowercase();
            let Some(rel) = lower.find(key) else {
                break;
            };
            let key_start = search_from + rel;
            let mut val_start = key_start + key.len();
            // Пропускаем пробелы и открывающую кавычку после `:`/`=`.
            while val_start < out.len() {
                let Some(ch) = out[val_start..].chars().next() else {
                    break;
                };
                if ch == ' ' || ch == '\t' || ch == '"' || ch == '\'' {
                    val_start += ch.len_utf8();
                } else {
                    break;
                }
            }
            let val_end = out[val_start..]
                .find(|c: char| {
                    c.is_whitespace() || matches!(c, '"' | '\'' | ',' | ';' | '&' | '}' | ')')
                })
                .map(|off| val_start + off)
                .unwrap_or(out.len());
            if val_end > val_start {
                out.replace_range(val_start..val_end, "***");
                search_from = val_start + 3;
            } else {
                search_from = val_start;
            }
        }
    }
    out
}

/// Маскирует приватные данные (URI, UUID, Bearer-токены, x-hwid, пароли, ключи) как `***`.
pub fn redact_log_line(line: &str) -> String {
    let step1 = mask_uris(line);
    let step2 = mask_uuids(&step1);
    mask_key_values(&step2)
}

/// Кольцевой буфер логов с ограничением и по количеству строк, и по суммарному размеру в байтах.
#[derive(Debug, Clone)]
pub struct LogRingBuffer {
    max_lines: usize,
    max_bytes: usize,
    total_bytes: usize,
    entries: VecDeque<LogEntry>,
}

impl Default for LogRingBuffer {
    fn default() -> Self {
        Self::new(DEFAULT_LOG_MAX_LINES, DEFAULT_LOG_MAX_BYTES)
    }
}

impl LogRingBuffer {
    pub fn new(max_lines: usize, max_bytes: usize) -> Self {
        Self {
            max_lines: max_lines.max(1),
            max_bytes: max_bytes.max(16),
            total_bytes: 0,
            entries: VecDeque::with_capacity(max_lines.min(256)),
        }
    }

    pub fn push(&mut self, source: impl Into<String>, message: &str, timestamp_ms: u64) {
        let src = source.into();
        let mut redacted = redact_log_line(message);
        if redacted.len() > self.max_bytes {
            // Обрезаем по границе символа UTF-8.
            let mut cut = self.max_bytes;
            while cut > 0 && !redacted.is_char_boundary(cut) {
                cut -= 1;
            }
            redacted.truncate(cut);
        }
        let entry_bytes = src.len() + redacted.len();

        while self.entries.len() >= self.max_lines
            || (!self.entries.is_empty() && self.total_bytes + entry_bytes > self.max_bytes)
        {
            if let Some(removed) = self.entries.pop_front() {
                self.total_bytes = self
                    .total_bytes
                    .saturating_sub(removed.source.len() + removed.message.len());
            } else {
                break;
            }
        }

        self.total_bytes += entry_bytes;
        self.entries.push_back(LogEntry {
            timestamp_ms,
            source: src,
            message: redacted,
        });
    }

    pub fn entries(&self) -> Vec<LogEntry> {
        self.entries.iter().cloned().collect()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn byte_size(&self) -> usize {
        self.total_bytes
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.total_bytes = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_uris_uuids_tokens_and_passwords() {
        let raw = "connect vless://11111111-2222-4444-8888-555555555555@example.org:443?pbk=abc Authorization: Bearer tok12345 x-hwid: deadbeef \"password\":\"mysecret\"";
        let clean = redact_log_line(raw);
        assert!(!clean.contains("11111111-2222-4444-8888-555555555555"));
        assert!(!clean.contains("example.org"));
        assert!(!clean.contains("tok12345"));
        assert!(!clean.contains("deadbeef"));
        assert!(!clean.contains("mysecret"));
        assert!(clean.contains("vless://***"));
        assert!(clean.contains("Bearer ***"));
    }

    #[test]
    fn ring_buffer_enforces_line_and_byte_limits() {
        let mut buf = LogRingBuffer::new(3, 40);
        buf.push("sb", "1234567890", 1);
        buf.push("sb", "abcdefghij", 2);
        buf.push("sb", "klmnopqrst", 3);
        assert_eq!(buf.len(), 3);
        buf.push("sb", "uvwxyz1234", 4);
        assert_eq!(buf.len(), 3);
        assert!(buf.byte_size() <= 40);
        assert_eq!(buf.entries()[0].timestamp_ms, 2);
        assert_eq!(buf.entries()[2].timestamp_ms, 4);
    }
}
