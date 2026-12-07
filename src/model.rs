//! Model plików, reguły nazw i walidacja pociągnięć (wspólne dla serwera i klienta).
use crate::protocol::{FileInfo, Stroke, StrokeTool};
use serde::{Deserialize, Serialize};

pub const MAX_FILES: usize = 200;
pub const MAX_NAME_LENGTH: usize = 100;
pub const MAX_TEXT_LENGTH: usize = 5 * 1024 * 1024;
pub const MAX_GRAPH_LENGTH: usize = 200 * 1024;
pub const MAX_IMAGE_LENGTH: usize = 15 * 1024 * 1024;
pub const MAX_STROKE_POINTS: usize = 20_000;
pub const MAX_STROKES_PER_FILE: usize = 20_000;
pub const MAX_OP_LOG: usize = 500;
pub const MAX_MESSAGE_BYTES: usize = 20 * 1024 * 1024;
pub const PAINT_WIDTH: u32 = 2000;
pub const PAINT_HEIGHT: u32 = 1400;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileKind { Text, Paint, Graph }

pub fn kind_from_name(name: &str) -> FileKind {
    match name.rsplit_once('.').map(|(_, e)| e.to_lowercase()) {
        Some(e) if e == "png" => FileKind::Paint,
        Some(e) if e == "graph" => FileKind::Graph,
        _ => FileKind::Text,
    }
}

pub fn is_forbidden_char(c: char) -> bool {
    (c as u32) < 0x20 || "<>:\"/\\|?*".contains(c)
}

pub fn is_valid_name(name: &str) -> bool {
    name == name.trim()
        && !name.is_empty()
        && name.chars().count() <= MAX_NAME_LENGTH
        && !name.chars().any(is_forbidden_char)
        && name != "."
        && name != ".."
}

pub fn sanitize_file_name(name: &str) -> String {
    let cleaned: String = name.chars().map(|c| if is_forbidden_char(c) { '_' } else { c }).collect();
    let cleaned: String = cleaned.trim().chars().take(MAX_NAME_LENGTH).collect();
    if cleaned.is_empty() { "plik".into() } else { cleaned }
}

/// "Notatka" + ".txt" -> pierwsza wolna nazwa "Notatka_1.txt", "Notatka_2.txt"...
pub fn free_file_name(base: &str, ext: &str, exists: impl Fn(&str) -> bool) -> String {
    let mut i = 1;
    loop {
        let c = format!("{base}_{i}{ext}");
        if !exists(&c) { return c; }
        i += 1;
    }
}

/// "plik.txt" -> "plik (2).txt", "plik (3).txt"...
pub fn unique_name(requested: &str, exists: impl Fn(&str) -> bool) -> String {
    if !exists(requested) { return requested.to_string(); }
    let (base, ext) = match requested.rfind('.') {
        Some(i) if i > 0 => (&requested[..i], &requested[i..]),
        _ => (requested, ""),
    };
    let mut n = 2;
    loop {
        let c = format!("{base} ({n}){ext}");
        if !exists(&c) { return c; }
        n += 1;
    }
}

fn valid_color(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|ch| ch.is_ascii_hexdigit())
}

/// Walidacja pociągnięcia (port `cleanStroke`).
pub fn clean_stroke(raw: &Stroke) -> Option<Stroke> {
    if raw.id.chars().count() > 64 { return None; }
    if !valid_color(&raw.color) { return None; }
    if !raw.size.is_finite() || raw.size < 1.0 || raw.size > 50.0 { return None; }
    if raw.points.is_empty() || raw.points.len() > MAX_STROKE_POINTS { return None; }
    if raw.points.iter().any(|p| !p[0].is_finite() || !p[1].is_finite()) { return None; }
    Some(raw.clone())
}

pub fn stroke_tool_color(s: &Stroke) -> &str {
    if s.tool == StrokeTool::Eraser { "#ffffff" } else { &s.color }
}

/// Usuwa prefiks `data:image/...;base64,` (stary format Electrona) – zostaje czyste base64.
pub fn strip_data_url(s: &str) -> &str {
    match s.split_once(";base64,") {
        Some((head, rest)) if head.starts_with("data:") => rest,
        _ => s,
    }
}

pub fn info_text(file_name: &str, content: &str, version: u64) -> FileInfo {
    FileInfo { file_name: file_name.into(), kind: FileKind::Text, content: Some(content.into()), version: Some(version), strokes: None, background: None }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        assert!(is_valid_name("Notatka_1.txt"));
        assert!(!is_valid_name(" x"));
        assert!(!is_valid_name("a/b"));
        assert!(!is_valid_name(".."));
        assert_eq!(kind_from_name("A.PNG"), FileKind::Paint);
        assert_eq!(kind_from_name("w.graph"), FileKind::Graph);
        assert_eq!(kind_from_name("noext"), FileKind::Text);
        let taken = ["a.txt", "a (2).txt"];
        assert_eq!(unique_name("a.txt", |n| taken.contains(&n)), "a (3).txt");
        assert_eq!(sanitize_file_name("a:b?c"), "a_b_c");
        assert_eq!(strip_data_url("data:image/jpeg;base64,AAAA"), "AAAA");
    }
}
