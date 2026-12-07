//! Prosta transformacja operacyjna (OT) dla tekstu.
//!
//! Operacja = zamiana fragmentu: usuń `[from, to)` i wstaw `text`.
//! Pozycje liczone są w znakach Unicode (zgodnie z kursorem egui).
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Op {
    pub from: usize,
    pub to: usize,
    pub text: String,
}

/// Który z dwóch wstawień w to samo miejsce ma wylądować pierwszy.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Assoc {
    Before,
    After,
}

fn char_to_byte(text: &str, idx: usize) -> usize {
    text.char_indices().nth(idx).map(|(b, _)| b).unwrap_or(text.len())
}

pub fn apply_op(text: &str, op: &Op) -> String {
    let a = char_to_byte(text, op.from);
    let b = char_to_byte(text, op.to);
    let mut out = String::with_capacity(text.len() + op.text.len());
    out.push_str(&text[..a]);
    out.push_str(&op.text);
    out.push_str(&text[b..]);
    out
}

/// Najmniejsza operacja zamieniająca `before` w `after` (wspólny prefiks/sufiks).
pub fn diff_op(before: &str, after: &str) -> Option<Op> {
    if before == after {
        return None;
    }
    let (b, a) = (before.as_bytes(), after.as_bytes());
    let min = b.len().min(a.len());
    let mut start = 0;
    while start < min && b[start] == a[start] {
        start += 1;
    }
    while start > 0 && !before.is_char_boundary(start) {
        start -= 1;
    }
    let (mut eb, mut ea) = (b.len(), a.len());
    while eb > start && ea > start && b[eb - 1] == a[ea - 1] {
        eb -= 1;
        ea -= 1;
    }
    while eb < b.len() && (!before.is_char_boundary(eb) || !after.is_char_boundary(ea)) {
        eb += 1;
        ea += 1;
    }
    let from = before[..start].chars().count();
    let to = from + before[start..eb].chars().count();
    Some(Op { from, to, text: after[start..ea].to_string() })
}

fn delta(b: &Op) -> isize {
    b.text.chars().count() as isize - (b.to - b.from) as isize
}

/// Przesuwa pozycję `pos` po wykonaniu operacji `b`.
pub fn map_pos(pos: usize, b: &Op, assoc: Assoc) -> usize {
    let d = delta(b);
    if pos < b.from {
        return pos;
    }
    if pos > b.to {
        return (pos as isize + d) as usize;
    }
    if b.from == b.to {
        // czyste wstawienie dokładnie w pos
        return if assoc == Assoc::After { (pos as isize + d) as usize } else { pos };
    }
    if pos == b.to {
        return (pos as isize + d) as usize;
    }
    // pozycja wewnątrz usuniętego fragmentu (lub na jego początku)
    b.from + b.text.chars().count()
}

/// Przekształca `a` tak, by dało się ją wykonać PO `b` (obie z tego samego dokumentu).
/// `b_first` – przy remisie (wstawienia w to samo miejsce) tekst z `b` jest pierwszy.
pub fn transform_op(a: &Op, b: &Op, b_first: bool) -> Op {
    let assoc = if b_first { Assoc::After } else { Assoc::Before };
    let from = map_pos(a.from, b, assoc);
    let to = if a.from == a.to { from } else { from.max(map_pos(a.to, b, Assoc::Before)) };
    Op { from, to, text: a.text.clone() }
}

pub fn is_valid_op(op: &Op, len: usize) -> bool {
    op.from <= op.to && op.to <= len
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_apply_roundtrip() {
        for (a, b) in [("", "abc"), ("abc", ""), ("hello", "help!"), ("zażółć", "zażółcić"), ("aéb", "aèb"), ("xx", "xxx")] {
            let op = diff_op(a, b);
            let got = op.map(|o| apply_op(a, &o)).unwrap_or_else(|| a.to_string());
            assert_eq!(got, b, "{a:?} -> {b:?}");
        }
    }

    #[test]
    fn convergence_of_concurrent_inserts() {
        let doc = "abc";
        let a = Op { from: 1, to: 1, text: "X".into() };
        let b = Op { from: 1, to: 1, text: "Y".into() };
        // serwer: najpierw b, potem a przekształcone (b_first = true)
        let a2 = transform_op(&a, &b, true);
        let server = apply_op(&apply_op(doc, &b), &a2);
        // klient A: ma a lokalnie, dostaje b przekształcone (b_first = false)
        let b2 = transform_op(&b, &a, false);
        let client = apply_op(&apply_op(doc, &a), &b2);
        assert_eq!(server, client);
    }

    #[test]
    fn overlapping_deletes() {
        let doc = "0123456789";
        let a = Op { from: 2, to: 6, text: String::new() };
        let b = Op { from: 4, to: 8, text: String::new() };
        let s = apply_op(&apply_op(doc, &b), &transform_op(&a, &b, true));
        let c = apply_op(&apply_op(doc, &a), &transform_op(&b, &a, false));
        assert_eq!(s, c);
        assert_eq!(s, "0189");
    }
}
