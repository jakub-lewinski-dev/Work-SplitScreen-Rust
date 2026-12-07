//! Parser wyrażeń matematycznych do wykresów (port `compileExpression`).
//!
//! Operatory: + - * / ^ ; funkcje: sin cos tan sqrt abs ln log exp ;
//! stałe: pi, e ; zmienna: x ; mnożenie domyślne: 2x, 2(x+1), 3sin(x).
//! Nie wykonuje żadnego kodu – to zwykły parser rekurencyjny.

#[derive(Debug, Clone)]
pub enum Expr {
    Num(f64),
    X,
    Const(f64),
    Neg(Box<Expr>),
    Bin(char, Box<Expr>, Box<Expr>),
    Func(Func, Box<Expr>),
}

#[derive(Debug, Clone, Copy)]
pub enum Func { Sin, Cos, Tan, Sqrt, Abs, Ln, Log, Exp }

impl Expr {
    pub fn eval(&self, x: f64) -> f64 {
        match self {
            Expr::Num(n) | Expr::Const(n) => *n,
            Expr::X => x,
            Expr::Neg(e) => -e.eval(x),
            Expr::Bin(op, a, b) => {
                let (a, b) = (a.eval(x), b.eval(x));
                match op {
                    '+' => a + b,
                    '-' => a - b,
                    '*' => a * b,
                    '/' => a / b,
                    _ => a.powf(b),
                }
            }
            Expr::Func(f, e) => {
                let v = e.eval(x);
                match f {
                    Func::Sin => v.sin(),
                    Func::Cos => v.cos(),
                    Func::Tan => v.tan(),
                    Func::Sqrt => v.sqrt(),
                    Func::Abs => v.abs(),
                    Func::Ln => v.ln(),
                    Func::Log => v.log10(),
                    Func::Exp => v.exp(),
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Tok { Num(f64), Ident(String), Sym(char) }

fn tokenize(src: &str) -> Result<Vec<Tok>, String> {
    let c: Vec<char> = src.chars().collect();
    let mut i = 0;
    let mut out = vec![];
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() {
            i += 1;
        } else if ch.is_ascii_digit() {
            let s = i;
            while i < c.len() && c[i].is_ascii_digit() { i += 1; }
            if i < c.len() && c[i] == '.' {
                i += 1;
                while i < c.len() && c[i].is_ascii_digit() { i += 1; }
            }
            // wykładnik tylko, gdy po 'e' są cyfry (inaczej "2e" = 2·e)
            if i < c.len() && (c[i] == 'e' || c[i] == 'E') {
                let mut j = i + 1;
                if j < c.len() && (c[j] == '+' || c[j] == '-') { j += 1; }
                if j < c.len() && c[j].is_ascii_digit() {
                    while j < c.len() && c[j].is_ascii_digit() { j += 1; }
                    i = j;
                }
            }
            let text: String = c[s..i].iter().collect();
            out.push(Tok::Num(text.parse().map_err(|_| format!("Nieprawidłowa liczba: {text}"))?));
        } else if ch.is_ascii_alphabetic() {
            let s = i;
            while i < c.len() && c[i].is_ascii_alphabetic() { i += 1; }
            out.push(Tok::Ident(c[s..i].iter().collect()));
        } else if "()+-*/^".contains(ch) {
            out.push(Tok::Sym(ch));
            i += 1;
        } else {
            return Err(format!("Nieprawidłowy znak: {ch}"));
        }
    }
    Ok(out)
}

struct Parser { t: Vec<Tok>, i: usize }

type R = Result<Expr, String>;

impl Parser {
    fn peek(&self) -> Option<&Tok> { self.t.get(self.i) }
    fn next(&mut self) -> Option<Tok> { let t = self.t.get(self.i).cloned(); self.i += 1; t }
    fn peek_sym(&self, s: char) -> bool { self.peek() == Some(&Tok::Sym(s)) }

    fn close(&mut self) -> Result<(), String> {
        if self.next() == Some(Tok::Sym(')')) { Ok(()) } else { Err("Brak zamykającego nawiasu".into()) }
    }

    fn primary(&mut self) -> R {
        match self.next() {
            None => Err("Niepełne wyrażenie".into()),
            Some(Tok::Sym('(')) => { let v = self.sum()?; self.close()?; Ok(v) }
            Some(Tok::Num(n)) => Ok(Expr::Num(n)),
            Some(Tok::Ident(id)) => {
                let name = id.to_lowercase();
                match name.as_str() {
                    "x" => return Ok(Expr::X),
                    "pi" => return Ok(Expr::Const(std::f64::consts::PI)),
                    "e" => return Ok(Expr::Const(std::f64::consts::E)),
                    _ => {}
                }
                let f = match name.as_str() {
                    "sin" => Func::Sin, "cos" => Func::Cos, "tan" => Func::Tan,
                    "sqrt" => Func::Sqrt, "abs" => Func::Abs, "ln" => Func::Ln,
                    "log" => Func::Log, "exp" => Func::Exp,
                    _ => return Err(format!("Nieznana funkcja: {name}")),
                };
                if self.next() != Some(Tok::Sym('(')) {
                    return Err(format!("Po {name} wpisz nawias, np. sin(x)"));
                }
                let arg = self.sum()?;
                self.close()?;
                Ok(Expr::Func(f, Box::new(arg)))
            }
            Some(Tok::Sym(s)) => Err(format!("Nieoczekiwany element: {s}")),
        }
    }

    // -x^2 = -(x^2)
    fn unary(&mut self) -> R {
        if self.peek_sym('-') { self.i += 1; return Ok(Expr::Neg(Box::new(self.unary()?))); }
        if self.peek_sym('+') { self.i += 1; return self.unary(); }
        self.power()
    }

    // potęgowanie prawostronne, wykładnik może mieć minus (2^-x)
    fn power(&mut self) -> R {
        let base = self.primary()?;
        if self.peek_sym('^') {
            self.i += 1;
            let exp = self.unary()?;
            return Ok(Expr::Bin('^', Box::new(base), Box::new(exp)));
        }
        Ok(base)
    }

    fn implicit(&self) -> bool {
        matches!(self.peek(), Some(Tok::Sym('(')) | Some(Tok::Ident(_)))
    }

    fn product(&mut self) -> R {
        let mut left = self.unary()?;
        while self.peek_sym('*') || self.peek_sym('/') || self.implicit() {
            let op = if self.peek_sym('*') || self.peek_sym('/') {
                match self.next() { Some(Tok::Sym(c)) => c, _ => unreachable!() }
            } else { '*' };
            let right = self.unary()?;
            left = Expr::Bin(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn sum(&mut self) -> R {
        let mut left = self.product()?;
        while self.peek_sym('+') || self.peek_sym('-') {
            let op = match self.next() { Some(Tok::Sym(c)) => c, _ => unreachable!() };
            let right = self.product()?;
            left = Expr::Bin(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }
}

pub fn compile(src: &str) -> Result<Expr, String> {
    let t = tokenize(src)?;
    if t.is_empty() {
        return Err("Wpisz funkcję".into());
    }
    let mut p = Parser { t, i: 0 };
    let e = p.sum()?;
    if p.i != p.t.len() {
        return Err(match &p.t[p.i] {
            Tok::Num(n) => format!("Nieoczekiwany element: {n}"),
            Tok::Ident(s) => format!("Nieoczekiwany element: {s}"),
            Tok::Sym(c) => format!("Nieoczekiwany element: {c}"),
        });
    }
    Ok(e)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ev(s: &str, x: f64) -> f64 { compile(s).unwrap().eval(x) }

    #[test]
    fn precedence_and_unary() {
        assert_eq!(ev("-x^2", 3.0), -9.0);
        assert_eq!(ev("2^3^2", 0.0), 512.0);
        assert_eq!(ev("2^-1", 0.0), 0.5);
        assert_eq!(ev("1+2*3", 0.0), 7.0);
    }
    #[test]
    fn implicit_multiplication() {
        assert_eq!(ev("2x", 4.0), 8.0);
        assert_eq!(ev("2(x+1)", 2.0), 6.0);
        assert_eq!(ev("x(x+1)", 2.0), 6.0);
        assert!((ev("3sin(x)", std::f64::consts::FRAC_PI_2) - 3.0).abs() < 1e-12);
        assert!((ev("2e", 0.0) - 2.0 * std::f64::consts::E).abs() < 1e-12);
        assert_eq!(ev("2e2", 0.0), 200.0);
    }
    #[test]
    fn errors() {
        assert!(compile("").is_err());
        assert!(compile("foo(x)").is_err());
        assert!(compile("sin x").is_err());
        assert!(compile("(x+1").is_err());
        assert!(compile("x $ 2").is_err());
        assert!(compile("x )").is_err());
    }
}
