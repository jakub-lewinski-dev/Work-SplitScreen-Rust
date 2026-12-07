//! Logika kalkulatora (port 1:1 z `initCalculator`).
use crate::jsnum::{js_to_string, to_precision_string};

pub const ERR: &str = "Błąd";

#[derive(Default, Clone, Debug)]
pub struct Calc {
    pub current: String,
    previous: Option<f64>,
    operator: Option<char>,
    reset: bool,
}

impl Calc {
    pub fn new() -> Self {
        Self { current: "0".into(), ..Default::default() }
    }

    fn num(&self) -> f64 {
        self.current.parse().unwrap_or(0.0)
    }

    fn compute(a: f64, b: f64, op: char) -> Option<f64> {
        match op {
            '+' => Some(a + b),
            '-' => Some(a - b),
            '*' => Some(a * b),
            '/' => if b == 0.0 { None } else { Some(a / b) },
            _ => Some(b),
        }
    }

    pub fn digit(&mut self, d: char) {
        if self.current == ERR {
            self.current = "0".into();
        }
        if self.current == "0" || self.reset {
            self.current = d.to_string();
            self.reset = false;
        } else if self.current.chars().count() < 15 {
            self.current.push(d);
        }
    }

    pub fn clear(&mut self) {
        *self = Self::new();
    }

    pub fn backspace(&mut self) {
        if self.reset || self.current == ERR {
            self.current = "0".into();
            self.reset = false;
        } else if self.current.chars().count() > 1 {
            self.current.pop();
        } else {
            self.current = "0".into();
        }
    }

    pub fn decimal(&mut self) {
        if self.reset || self.current == ERR {
            self.current = "0".into();
            self.reset = false;
        }
        if !self.current.contains('.') {
            self.current.push('.');
        }
    }

    pub fn sign(&mut self) {
        if self.current != "0" && self.current != ERR {
            self.current = js_to_string(-self.num());
        }
    }

    pub fn operator(&mut self, op: char) {
        if self.current == ERR {
            return;
        }
        if let (Some(prev), Some(cur_op)) = (self.previous, self.operator) {
            if !self.reset {
                match Self::compute(prev, self.num(), cur_op).filter(|r| r.is_finite()) {
                    Some(r) => self.current = to_precision_string(r, 12),
                    None => {
                        self.current = ERR.into();
                        self.previous = None;
                        self.operator = None;
                        self.reset = true;
                        return;
                    }
                }
            }
        }
        self.previous = Some(self.num());
        self.operator = Some(op);
        self.reset = true;
    }

    pub fn equals(&mut self) {
        if let (Some(op), Some(prev)) = (self.operator, self.previous) {
            self.current = match Self::compute(prev, self.num(), op).filter(|r| r.is_finite()) {
                Some(r) => to_precision_string(r, 12),
                None => ERR.into(),
            };
            self.previous = None;
            self.operator = None;
            self.reset = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn press(c: &mut Calc, s: &str) {
        for ch in s.chars() {
            match ch {
                '0'..='9' => c.digit(ch),
                '+' | '-' | '*' | '/' => c.operator(ch),
                '=' => c.equals(),
                '.' => c.decimal(),
                _ => {}
            }
        }
    }
    #[test]
    fn arithmetic() {
        let mut c = Calc::new();
        press(&mut c, "12+30=");
        assert_eq!(c.current, "42");
        let mut c = Calc::new();
        press(&mut c, "0.1+0.2=");
        assert_eq!(c.current, "0.3");
        let mut c = Calc::new();
        press(&mut c, "5/0=");
        assert_eq!(c.current, ERR);
        let mut c = Calc::new();
        press(&mut c, "2+3*4=");
        assert_eq!(c.current, "20"); // kalkulator liczy od lewej, jak oryginał
    }
    #[test]
    fn edit_keys() {
        let mut c = Calc::new();
        press(&mut c, "123");
        c.backspace();
        assert_eq!(c.current, "12");
        c.sign();
        assert_eq!(c.current, "-12");
        c.clear();
        assert_eq!(c.current, "0");
    }
}
