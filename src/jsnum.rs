//! Formatowanie liczb zgodne z `String(Number(x.toPrecision(n)))` z JavaScriptu.

/// Zaokrągla do `digits` cyfr znaczących i zwraca napis jak `String(Number(v.toPrecision(digits)))`.
pub fn to_precision_string(v: f64, digits: usize) -> String {
    if !v.is_finite() {
        return if v.is_nan() { "NaN".into() } else if v > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    let rounded: f64 = format!("{:.*e}", digits.saturating_sub(1), v).parse().unwrap_or(v);
    js_to_string(rounded)
}

/// Odpowiednik `String(number)`.
pub fn js_to_string(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    let abs = v.abs();
    if abs >= 1e21 || abs < 1e-6 {
        let s = format!("{:e}", v); // np. 1e21, 1.5e-7
        return match s.split_once('e') {
            Some((m, e)) if !e.starts_with('-') => format!("{m}e+{e}"),
            _ => s,
        };
    }
    format!("{v}")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats() {
        assert_eq!(to_precision_string(0.1 + 0.2, 12), "0.3");
        assert_eq!(to_precision_string(1.0 / 3.0, 5), "0.33333");
        assert_eq!(to_precision_string(100.0, 5), "100");
        assert_eq!(js_to_string(-0.0), "0");
        assert_eq!(js_to_string(1e21), "1e+21");
        assert_eq!(js_to_string(1.5e-7), "1.5e-7");
    }
}
