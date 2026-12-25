//! Aritmética: + - * / % ^ y paréntesis. `50%` es 0.5 y `10%3` es el resto.

pub fn eval(s: &str) -> Option<String> {
    let mut chars: Vec<char> = Vec::with_capacity(s.len());
    for c in s.chars() {
        chars.push(match c {
            '×' => '*',
            '÷' => '/',
            '−' => '-',
            ',' => '.',
            c if c.is_ascii_digit() || c.is_whitespace() || "+-*/%^().".contains(c) => c,
            _ => return None,
        });
    }
    if !chars.iter().any(char::is_ascii_digit) || is_date(s.trim()) {
        return None;
    }
    let mut p = Parser { c: chars, i: 0, depth: 0 };
    let v = p.sum()?;
    p.space();
    (p.i == p.c.len() && v.is_finite()).then(|| format(v))
}

/// 2026-12-24 y 24/12/2026 son fechas, no cuentas.
fn is_date(s: &str) -> bool {
    ['-', '/'].iter().any(|sep| {
        let p: Vec<&str> = s.split(*sep).collect();
        let digits = p.iter().all(|x| x.bytes().all(|b| b.is_ascii_digit()));
        let short = |x: &str| (1..=2).contains(&x.len());
        digits && matches!(p[..], [a, b, c] if short(b) && (a.len() == 4 && short(c) || short(a) && c.len() == 4))
    })
}

/// Doce cifras significativas esconden el ruido binario de 0.1 + 0.2.
pub(crate) fn format(v: f64) -> String {
    let r: f64 = format!("{v:.11e}").parse().unwrap_or(v);
    if r == 0.0 {
        "0".into()
    } else if r.abs() >= 1e15 || r.abs() < 1e-9 {
        format!("{r:e}")
    } else {
        r.to_string()
    }
}

struct Parser {
    c: Vec<char>,
    i: usize,
    depth: u8,
}

impl Parser {
    fn space(&mut self) {
        while self.c.get(self.i).is_some_and(|c| c.is_whitespace()) {
            self.i += 1;
        }
    }
    fn peek(&mut self) -> Option<char> {
        self.space();
        self.c.get(self.i).copied()
    }
    fn take(&mut self, c: char) -> bool {
        let hit = self.peek() == Some(c);
        self.i += usize::from(hit);
        hit
    }
    fn sum(&mut self) -> Option<f64> {
        let mut v = self.product()?;
        loop {
            if self.take('+') {
                v += self.product()?;
            } else if self.take('-') {
                v -= self.product()?;
            } else {
                return Some(v);
            }
        }
    }
    fn product(&mut self) -> Option<f64> {
        let mut v = self.unary()?;
        loop {
            if self.take('*') {
                v *= self.unary()?;
            } else if self.take('/') {
                v /= self.unary()?;
            } else if self.take('%') {
                v %= self.unary()?;
            } else {
                return Some(v);
            }
        }
    }
    /// El límite de anidamiento evita desbordar la pila con miles de paréntesis o signos.
    fn unary(&mut self) -> Option<f64> {
        if self.depth > 60 {
            return None;
        }
        self.depth += 1;
        let v = if self.take('-') { self.unary().map(|v| -v) } else { self.power() };
        self.depth -= 1;
        v
    }
    fn power(&mut self) -> Option<f64> {
        let mut v = self.atom()?;
        while self.peek() == Some('%') {
            let save = self.i;
            self.i += 1;
            if matches!(self.peek(), Some(c) if c.is_ascii_digit() || c == '(' || c == '.') {
                self.i = save;
                break;
            }
            v /= 100.0;
        }
        if self.take('^') { Some(v.powf(self.unary()?)) } else { Some(v) }
    }
    fn atom(&mut self) -> Option<f64> {
        if self.take('(') {
            let v = self.sum()?;
            return self.take(')').then_some(v);
        }
        self.space();
        let start = self.i;
        while self.c.get(self.i).is_some_and(|c| c.is_ascii_digit() || *c == '.') {
            self.i += 1;
        }
        self.c[start..self.i].iter().collect::<String>().parse().ok()
    }
}

#[test]
fn cuentas() {
    let ok = [
        ("2+3*4", "14"),
        ("2^3^2", "512"),
        ("-2^2", "-4"),
        ("10%3", "1"),
        ("50%", "0.5"),
        ("200*15%", "30"),
        ("0,1+0,2", "0.3"),
        ("12/2", "6"),
        ("1/3", "0.333333333333"),
        ("2 * -3", "-6"),
        ("10^20", "1e20"),
        ("1-1", "0"),
    ];
    for (q, a) in ok {
        assert_eq!(eval(q).as_deref(), Some(a), "{q}");
    }
    for bad in ["2+", "1/0", "(2", "2 3", "1.2.3", "()", "-", "2026-12-24", "hola"] {
        assert_eq!(eval(bad), None, "{bad}");
    }
    assert_eq!(eval(&"(".repeat(100_000)), None);
    assert_eq!(eval(&("-".repeat(100_000) + "1")), None);
}
