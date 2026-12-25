//! Matemáticas escritas como en el cuaderno: «sqrt(x)/2» o «2sen(x) = 1».
//! Sin incógnitas da el resultado; con ellas, la fórmula en LaTeX.

use crate::{calc, plain};
use std::f64::consts;

#[derive(Debug, PartialEq)]
pub enum Math {
    Value(String),
    Tex(String),
}

const MAX_CHARS: usize = 500;
const MAX_DEPTH: u8 = 40;

type Function = (&'static str, &'static str, fn(f64) -> f64);

/// Nombre, cómo se escribe y cuánto vale. `sqrt`, `abs` y `exp` tienen dibujo propio.
const FUNCTIONS: &[Function] = &[
    ("sqrt", "", f64::sqrt),
    ("raiz", "", f64::sqrt),
    ("abs", "", f64::abs),
    ("exp", "", f64::exp),
    ("ln", r"\ln", f64::ln),
    ("log", r"\log", f64::log10),
    ("sen", r"\operatorname{sen}", sin),
    ("sin", r"\sin", sin),
    ("cos", r"\cos", cos),
    ("tan", r"\tan", |x| sin(x) / cos(x)),
    ("tg", r"\operatorname{tg}", |x| sin(x) / cos(x)),
    ("cot", r"\cot", |x| cos(x) / sin(x)),
    ("sec", r"\sec", |x| 1.0 / cos(x)),
    ("csc", r"\csc", |x| 1.0 / sin(x)),
    ("arcsen", r"\operatorname{arcsen}", f64::asin),
    ("arcsin", r"\arcsin", f64::asin),
    ("arccos", r"\arccos", f64::acos),
    ("arctan", r"\arctan", f64::atan),
    ("senh", r"\operatorname{senh}", f64::sinh),
    ("sinh", r"\sinh", f64::sinh),
    ("cosh", r"\cosh", f64::cosh),
    ("tanh", r"\tanh", f64::tanh),
];
const SQRT: &Function = &FUNCTIONS[0];

const SYMBOLS: &[(&str, char, &str)] = &[
    ("alpha", 'α', r"\alpha"),
    ("beta", 'β', r"\beta"),
    ("gamma", 'γ', r"\gamma"),
    ("delta", 'δ', r"\delta"),
    ("epsilon", 'ε', r"\varepsilon"),
    ("theta", 'θ', r"\theta"),
    ("lambda", 'λ', r"\lambda"),
    ("mu", 'μ', r"\mu"),
    ("rho", 'ρ', r"\rho"),
    ("sigma", 'σ', r"\sigma"),
    ("phi", 'φ', r"\varphi"),
    ("omega", 'ω', r"\omega"),
    ("Delta", 'Δ', r"\Delta"),
    ("infinito", '∞', r"\infty"),
];

/// El seno de π no llega a cero por el redondeo; sin esto, tan(π/2) daría un número enorme.
fn tidy(v: f64) -> f64 {
    if v.abs() < 1e-14 { 0.0 } else { v }
}
fn sin(x: f64) -> f64 {
    if x.abs() < 1.0 { x.sin() } else { tidy(x.sin()) }
}
fn cos(x: f64) -> f64 {
    tidy(x.cos())
}

/// Lee `s` si de verdad parece matemáticas. Con `sure`, la persona ya dijo que lo es.
pub fn read(s: &str, sure: bool) -> Option<Math> {
    let mut p = Parser::new(s)?;
    let mut sides = vec![(None, p.sum()?)];
    while let Some(Tok::Relation(r)) = p.peek() {
        let r = *r;
        p.i += 1;
        p.seen.operator = true;
        sides.push((Some(r), p.sum()?));
    }
    if p.i != p.toks.len() {
        return None;
    }
    let value = if sides.len() == 1 { sides[0].1.value() } else { None };
    if !p.seen.math(value.is_some()) && !(sure && p.seen.operator) {
        return None;
    }
    if let Some(v) = value.filter(|v| v.is_finite()) {
        return Some(Math::Value(calc::format(v)));
    }
    let tex: Vec<String> = sides.iter().map(|(r, n)| format!("{}{}", r.unwrap_or(""), n.tex().0)).collect();
    Some(Math::Tex(tex.join("")))
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Number(String),
    /// La letra, su subíndice y sus primas ya en LaTeX.
    Letter(char, String),
    Symbol(&'static str),
    Pi,
    Function(&'static Function, String),
    /// Un exponente escrito con superíndices: x².
    Raised(String),
    Relation(&'static str),
    Integral,
    /// «dx». Con `true`, cierra una integral.
    Differential(char, bool),
    Op(char),
}

/// Pistas de que el texto es matemático y no una nota corta como «si/no» o «PIN = 1234».
#[derive(Default)]
struct Seen {
    notation: bool,
    operator: bool,
    number: bool,
    pi: bool,
    unknown: bool,
    coefficient: bool,
    word: bool,
}

impl Seen {
    fn math(&self, constant: bool) -> bool {
        self.notation
            || constant && self.pi
            || self.operator && !self.word && (self.coefficient || self.unknown && self.number)
    }
}

struct Parser {
    /// Cada pieza, y si tenía un espacio delante.
    toks: Vec<(Tok, bool)>,
    i: usize,
    depth: u8,
    bars: bool,
    seen: Seen,
}

fn superscript(c: char) -> Option<char> {
    const FROM: &str = "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻ˣⁿ";
    FROM.chars().position(|x| x == c).and_then(|i| "0123456789+-xn".chars().nth(i))
}

fn subscript(c: char) -> Option<char> {
    "₀₁₂₃₄₅₆₇₈₉".chars().position(|x| x == c).and_then(|i| char::from_digit(i as u32, 10))
}

impl Parser {
    fn new(s: &str) -> Option<Self> {
        let c: Vec<char> = s.chars().collect();
        if c.len() > MAX_CHARS {
            return None;
        }
        let mut p = Parser { toks: Vec::new(), i: 0, depth: 0, bars: false, seen: Seen::default() };
        let (mut i, mut space) = (0, false);
        while i < c.len() {
            if c[i].is_whitespace() {
                (i, space) = (i + 1, true);
                continue;
            }
            let start = p.toks.len();
            i = p.token(&c, i)?;
            if let Some(first) = p.toks.get_mut(start) {
                first.1 = space;
            }
            space = false;
        }
        Some(p)
    }

    /// Lee la pieza que empieza en `i` y devuelve dónde sigue la siguiente.
    fn token(&mut self, c: &[char], mut i: usize) -> Option<usize> {
        let at = |i: usize| c.get(i).copied().unwrap_or(' ');
        let run = |from: usize, ok: fn(char) -> bool| from + c[from..].iter().take_while(|c| ok(**c)).count();
        let digit = |c: char| c.is_ascii_digit();
        let start = i;
        if digit(at(i)) || at(i) == '.' && digit(at(i + 1)) {
            i = run(i, digit);
            if matches!(at(i), '.' | ',') && digit(at(i + 1)) {
                i = run(i + 1, digit);
            }
            let sign = usize::from(matches!(at(i + 1), '+' | '-'));
            if matches!(at(i), 'e' | 'E') && digit(at(i + 1 + sign)) {
                i = run(i + 1 + sign, digit);
            }
            self.seen.number = true;
            self.push(Tok::Number(c[start..i].iter().collect::<String>().replace(',', ".")));
            return Some(i);
        }
        if let Some(&(.., tex)) = SYMBOLS.iter().find(|s| s.1 == at(i)) {
            self.push(Tok::Symbol(tex));
            return Some(i + 1);
        }
        if at(i) == 'π' {
            self.push(Tok::Pi);
            return Some(i + 1);
        }
        if at(i).is_alphabetic() && superscript(at(i)).is_none() {
            i = run(i, |c| {
                c.is_alphabetic() && c != 'π' && superscript(c).is_none() && SYMBOLS.iter().all(|s| s.1 != c)
            });
            return self.word(c, start, i);
        }
        if superscript(at(i)).is_some() {
            i = run(i, |c| superscript(c).is_some());
            self.push(Tok::Raised(c[start..i].iter().filter_map(|c| superscript(*c)).collect()));
            return Some(i);
        }
        let (tok, len) = match (at(i), at(i + 1)) {
            ('<', '=') | ('≤', _) => (Tok::Relation(r" \le "), 1 + usize::from(at(i) == '<')),
            ('>', '=') | ('≥', _) => (Tok::Relation(r" \ge "), 1 + usize::from(at(i) == '>')),
            ('!', '=') | ('≠', _) => (Tok::Relation(r" \ne "), 1 + usize::from(at(i) == '!')),
            ('≈', _) => (Tok::Relation(r" \approx "), 1),
            ('=', _) => (Tok::Relation(" = "), 1),
            ('<', _) => (Tok::Relation(" < "), 1),
            ('>', _) => (Tok::Relation(" > "), 1),
            ('+', '/') if at(i + 2) == '-' => (Tok::Op('±'), 3),
            ('*', '*') => (Tok::Op('^'), 2),
            ('*' | '×' | '·' | '⋅' | '∙', _) => (Tok::Op('*'), 1),
            ('/' | '÷' | '∕' | '⁄', _) => (Tok::Op('/'), 1),
            ('-' | '−' | '–', _) => (Tok::Op('-'), 1),
            ('√', _) => (Tok::Function(SQRT, String::new()), 1),
            ('∫', _) => (Tok::Integral, 1),
            (op @ ('+' | '±' | '^' | '_' | '(' | ')' | '|' | '°'), _) => (Tok::Op(op), 1),
            _ => return None,
        };
        self.push(tok);
        Some(i + len)
    }

    /// Una función, una letra griega o hasta tres incógnitas seguidas: el «ac» de 4ac.
    fn word(&mut self, c: &[char], start: usize, mut i: usize) -> Option<usize> {
        let text: String = c[start..i].iter().collect();
        let low = plain(&text);
        let find = |name: &str| FUNCTIONS.iter().find(|f| f.0 == name);
        if let Some(f) = find(&low) {
            let (sub, next) = subindex(c, i);
            let based =
                f.0 == "log" && !sub.is_empty() && (c[i] == '_' || !c[i].is_ascii_digit() || c.get(next) == Some(&'('));
            self.push(Tok::Function(f, if based { sub } else { String::new() }));
            return Some(if based { next } else { i });
        }
        // «senx» y «cosx», sin espacio.
        if let Some(f) = low.strip_suffix('x').and_then(find) {
            self.push(Tok::Function(f, String::new()));
            self.letter('x', String::new(), false);
            return Some(i);
        }
        if low == "pi" {
            self.push(Tok::Pi);
            return Some(i);
        }
        if let Some(&(.., tex)) = SYMBOLS.iter().find(|s| s.0 == text) {
            self.push(Tok::Symbol(tex));
            return Some(i);
        }
        let mut letters: Vec<char> = text.chars().collect();
        if letters.len() > 3 || !text.is_ascii() {
            return None;
        }
        // «dx» y «dy» son diferenciales, no dos incógnitas.
        let differential =
            letters.len() > 1 && letters[letters.len() - 2] == 'd' && matches!(letters[letters.len() - 1], 'r'..='z');
        let closes = differential && self.toks.iter().any(|t| t.0 == Tok::Integral);
        if differential && !closes && letters.len() == 2 {
            self.push(Tok::Differential(letters[1], false));
            return Some(i);
        }
        let end = if closes { letters.split_off(letters.len() - 2) } else { Vec::new() };
        self.seen.word |= letters.len() > 1 && !differential;
        self.seen.coefficient |= matches!(self.toks.last(), Some((Tok::Number(_), _))) && !c[start - 1].is_whitespace();
        let last = letters.pop();
        for l in letters {
            self.letter(l, String::new(), false);
        }
        if let Some(l) = last {
            let (sub, next) = if closes { (String::new(), i) } else { subindex(c, i) };
            i = next;
            let mut marks = if sub.is_empty() { sub } else { format!("_{{{sub}}}") };
            while let Some(prime) = c.get(i).filter(|c| matches!(c, '\'' | '′' | '″')) {
                marks += if *prime == '″' { "''" } else { "'" };
                self.seen.notation = true;
                i += 1;
            }
            self.letter(l, marks, true);
        }
        if let Some(l) = end.last() {
            self.push(Tok::Differential(*l, true));
        }
        Some(i)
    }

    fn letter(&mut self, l: char, marks: String, last: bool) {
        self.seen.unknown |= last && matches!(l, 'x'..='z');
        self.push(Tok::Letter(l, marks));
    }
    fn push(&mut self, t: Tok) {
        self.seen.pi |= t == Tok::Pi;
        self.seen.notation |= matches!(t, Tok::Function(..) | Tok::Raised(_) | Tok::Integral | Tok::Op('^' | '±'))
            || matches!(t, Tok::Relation(r) if r.contains('\\'));
        self.toks.push((t, false));
    }

    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.i).map(|t| &t.0)
    }
    fn take(&mut self, op: char) -> bool {
        let hit = self.peek() == Some(&Tok::Op(op));
        self.i += usize::from(hit);
        hit
    }

    fn sum(&mut self) -> Option<Node> {
        let mut left = self.term()?;
        while let Some(op) = ['+', '-', '±'].into_iter().find(|op| self.take(*op)) {
            self.seen.operator = true;
            left = Node::Sum(op, left.into(), self.term()?.into());
        }
        Some(left)
    }
    fn term(&mut self) -> Option<Node> {
        for sign in ['-', '±'] {
            if self.take(sign) {
                return Some(Node::Sign(sign, self.nested(Self::term)?.into()));
            }
        }
        self.product()
    }
    fn product(&mut self) -> Option<Node> {
        let mut left = self.power()?;
        loop {
            if self.take('*') {
                left = Node::Product(true, left.into(), self.factor()?.into());
            } else if self.take('/') {
                left = Node::Fraction(left.into(), self.factor()?.into());
            } else if self.implied() {
                left = Node::Product(false, left.into(), self.power()?.into());
                continue;
            } else {
                return Some(left);
            }
            self.seen.operator = true;
        }
    }
    /// ¿Sigue otro factor sin signo, como en 2x o x(x + 1)? Dos letras separadas por un
    /// espacio no: «voy a x» es una frase.
    fn implied(&self) -> bool {
        let Some((next, space)) = self.toks.get(self.i) else { return false };
        let letter = matches!(self.toks[self.i - 1].0, Tok::Letter(..) | Tok::Differential(_, false));
        match next {
            Tok::Letter(..) | Tok::Differential(_, false) => !(letter && *space),
            Tok::Symbol(_) | Tok::Pi | Tok::Function(..) | Tok::Integral | Tok::Differential(..) => true,
            Tok::Op(op) => *op == '(' || *op == '|' && !self.bars,
            _ => false,
        }
    }
    fn factor(&mut self) -> Option<Node> {
        if self.take('-') { Some(Node::Sign('-', self.nested(Self::factor)?.into())) } else { self.power() }
    }
    fn power(&mut self) -> Option<Node> {
        let mut base = self.nested(Self::atom)?;
        loop {
            if self.take('°') {
                base = Node::Degrees(base.into());
            } else if let Some(up) = self.exponent() {
                base = Node::Power(base.into(), up?.into());
            } else {
                return Some(base);
            }
        }
    }
    /// `None` si no hay exponente; `Some(None)` si está mal escrito.
    fn exponent(&mut self) -> Option<Option<Node>> {
        if let Some(Tok::Raised(s)) = self.peek() {
            let inner = Parser::new(s);
            self.i += 1;
            return Some(inner.and_then(|mut p| p.sum().filter(|_| p.i == p.toks.len())));
        }
        self.take('^').then(|| self.nested(Self::factor))
    }
    /// El límite evita desbordar la pila con cientos de paréntesis o signos.
    fn nested(&mut self, f: fn(&mut Self) -> Option<Node>) -> Option<Node> {
        if self.depth >= MAX_DEPTH {
            return None;
        }
        self.depth += 1;
        let n = f(self);
        self.depth -= 1;
        n
    }
    /// Lo que va entre paréntesis. Al final del texto se dan por cerrados, para que la vista
    /// previa no desaparezca a mitad de escribir.
    fn group(&mut self) -> Option<Node> {
        if self.take(')') {
            return Some(Node::Name(r"\square".into())); // un hueco por rellenar
        }
        let bars = std::mem::take(&mut self.bars);
        let n = self.sum()?;
        self.bars = bars;
        (self.take(')') || self.i == self.toks.len()).then_some(n)
    }

    fn atom(&mut self) -> Option<Node> {
        let (tok, _) = self.toks.get(self.i)?.clone();
        self.i += 1;
        Some(match tok {
            Tok::Number(n) => Node::Number(n),
            Tok::Pi => Node::Pi,
            Tok::Symbol(s) => Node::Name(s.into()),
            Tok::Differential(l, closes) => Node::Name(format!("{}d{l}", if closes { r"\," } else { "" })),
            Tok::Letter('e', marks) if marks.is_empty() => Node::E,
            Tok::Letter(l, marks) => {
                let name = format!("{l}{marks}");
                // f(x) es una función, no f por x.
                let applied = matches!(l, 'f' | 'g' | 'h' | 'F' | 'G' | 'H');
                if applied && self.toks.get(self.i) == Some(&(Tok::Op('('), false)) {
                    self.i += 1;
                    return Some(Node::Applied(name, self.group()?.into()));
                }
                Node::Name(name)
            }
            Tok::Function(f, base) => {
                let up = match self.exponent() {
                    Some(up) => Some(up?),
                    None => None,
                };
                let arg = if self.take('(') {
                    self.group()?
                } else if std::ptr::eq(f, SQRT) {
                    self.nested(Self::atom)?
                } else {
                    self.bare()?
                };
                let call = Node::Call(f, base, arg.into());
                match up {
                    Some(up) => Node::Power(call.into(), up.into()),
                    None => call,
                }
            }
            Tok::Integral => {
                let from = if self.take('_') { Some(self.nested(Self::atom)?.into()) } else { None };
                let to = match self.exponent() {
                    Some(up) => Some(up?.into()),
                    None => None,
                };
                Node::Integral(from, to, self.nested(Self::product)?.into())
            }
            Tok::Op('(') => self.group()?,
            Tok::Op('|') if !self.bars => {
                self.bars = true;
                let n = self.sum()?;
                self.bars = false;
                if !self.take('|') && self.i != self.toks.len() {
                    return None;
                }
                self.seen.notation = true;
                Node::Call(&FUNCTIONS[2], String::new(), n.into())
            }
            _ => return None,
        })
    }
    /// El argumento sin paréntesis: sen x, cos 2x, ln π. Con más letras sería una palabra.
    fn bare(&mut self) -> Option<Node> {
        let first = self.power()?;
        let more =
            matches!(first, Node::Number(_)) && matches!(self.peek(), Some(Tok::Letter(..) | Tok::Symbol(_) | Tok::Pi));
        let n = if more { Node::Product(false, first.into(), self.power()?.into()) } else { first };
        let glued = matches!(self.toks[self.i - 1].0, Tok::Letter(..))
            && matches!(self.toks.get(self.i), Some((Tok::Letter(..), false)));
        (!glued).then_some(n)
    }
}

/// El subíndice que sigue a un nombre: x1, x_1, x_{12} o x₁. Y dónde acaba.
fn subindex(c: &[char], i: usize) -> (String, usize) {
    let mut j = i + usize::from(c.get(i) == Some(&'_'));
    let braces = j > i && c.get(j) == Some(&'{');
    j += usize::from(braces);
    let s: String = c[j..]
        .iter()
        .map_while(|c| subscript(*c).or(Some(*c).filter(|c| c.is_ascii_digit() || j > i && c.is_ascii_alphabetic())))
        .collect();
    let end = j + s.chars().count();
    match (s.is_empty(), braces, c.get(end) == Some(&'}')) {
        (true, ..) | (_, true, false) => (String::new(), i),
        _ => (s, end + usize::from(braces)),
    }
}

type Part = Box<Node>;
#[derive(Debug)]
enum Node {
    Number(String),
    Name(String),
    Pi,
    E,
    Sign(char, Part),
    Degrees(Part),
    Sum(char, Part, Part),
    /// `true` si la persona escribió el signo.
    Product(bool, Part, Part),
    Fraction(Part, Part),
    Power(Part, Part),
    Call(&'static Function, String, Part),
    Applied(String, Part),
    Integral(Option<Part>, Option<Part>, Part),
}

impl Node {
    /// Cuánto vale, si no hay incógnitas.
    fn value(&self) -> Option<f64> {
        Some(match self {
            Node::Number(n) => n.parse().ok()?,
            Node::Pi => consts::PI,
            Node::E => consts::E,
            Node::Sign('-', n) => -n.value()?,
            Node::Degrees(n) => n.value()?.to_radians(),
            Node::Sum('+', a, b) => a.value()? + b.value()?,
            Node::Sum('-', a, b) => a.value()? - b.value()?,
            Node::Product(_, a, b) => a.value()? * b.value()?,
            Node::Fraction(a, b) => a.value()? / b.value()?,
            Node::Power(a, b) => a.value()?.powf(b.value()?),
            Node::Call(f, base, n) if base.is_empty() => (f.2)(n.value()?),
            Node::Call(_, base, n) => n.value()?.ln() / base.parse::<f64>().ok()?.ln(),
            Node::Name(_) | Node::Applied(..) | Node::Integral(..) | Node::Sign(..) | Node::Sum(..) => return None,
        })
    }

    /// En LaTeX, con cuánto se sostiene sin paréntesis: 1 suma, 2 producto, 3 potencia, 4 pieza.
    fn tex(&self) -> (String, u8) {
        let within = |n: &Node, min: u8| {
            let (s, strength) = n.tex();
            if strength < min { format!(r"\left({s}\right)") } else { s }
        };
        let sign = |c: char| {
            if c == '±' {
                r"\pm "
            } else if c == '-' {
                "-"
            } else {
                "+"
            }
        };
        match self {
            Node::Number(n) => match n.to_lowercase().split_once('e') {
                Some((m, up)) => (format!(r"{m} \cdot 10^{{{}}}", up.trim_start_matches('+')), 2),
                None => (n.clone(), 4),
            },
            Node::Name(n) => (n.clone(), 4),
            Node::Pi => (r"\pi".into(), 4),
            Node::E => ("e".into(), 4),
            Node::Sign(c, n) => (format!("{}{}", sign(*c), within(n, 2)), 1),
            Node::Degrees(n) => (format!(r"{}^{{\circ}}", within(n, 4)), 3),
            Node::Sum(c, a, b) => {
                let right = within(b, if matches!(**b, Node::Sum(..)) && *c == '+' { 1 } else { 2 });
                (format!("{} {} {right}", a.tex().0, sign(*c).trim()), 1)
            }
            Node::Product(written, a, b) => {
                let (a, b) = (within(a, 2), within(b, 2));
                let dot = *written || b.starts_with(|c: char| c.is_ascii_digit() || c == '.');
                (format!("{a}{}{b}", if dot { r" \cdot " } else { " " }), 2)
            }
            Node::Fraction(a, b) => (format!(r"\frac{{{}}}{{{}}}", a.tex().0, b.tex().0), 3),
            Node::Power(a, up) => {
                let up = up.tex().0;
                match &**a {
                    // sen²(x), como se escribe a mano.
                    Node::Call(f, base, n) if !f.1.is_empty() && base.is_empty() => {
                        (format!(r"{}^{{{up}}}\left({}\right)", f.1, n.tex().0), 3)
                    }
                    a => (format!("{}^{{{up}}}", within(a, 4)), 3),
                }
            }
            Node::Call(f, base, n) => {
                let n = n.tex().0;
                match f.0 {
                    "sqrt" | "raiz" => (format!(r"\sqrt{{{n}}}"), 4),
                    "abs" => (format!(r"\left|{n}\right|"), 4),
                    "exp" => (format!("e^{{{n}}}"), 3),
                    _ if base.is_empty() => (format!(r"{}\left({n}\right)", f.1), 4),
                    _ => (format!(r"{}_{{{base}}}\left({n}\right)", f.1), 4),
                }
            }
            Node::Applied(name, n) => (format!(r"{name}\left({}\right)", n.tex().0), 4),
            Node::Integral(from, to, n) => {
                let edge =
                    |mark, n: &Option<Part>| n.as_ref().map_or(String::new(), |n| format!("{mark}{{{}}}", n.tex().0));
                (format!(r"\int{}{} {}", edge("_", from), edge("^", to), n.tex().0), 2)
            }
        }
    }
}

#[test]
fn se_escribe_como_en_el_cuaderno() {
    let ok = [
        ("sqrt(x)/2", r"\frac{\sqrt{x}}{2}"),
        ("√x + 1", r"\sqrt{x} + 1"),
        ("x^2 - 3x + 2 = 0", r"x^{2} - 3 x + 2 = 0"),
        ("x² + y² = 25", r"x^{2} + y^{2} = 25"),
        ("(-b ± sqrt(b^2-4ac))/(2a)", r"\frac{-b \pm \sqrt{b^{2} - 4 a c}}{2 a}"),
        ("E = mc^2", r"E = m c^{2}"),
        ("e^(x/2) + sen(2x) = 3", r"e^{\frac{x}{2}} + \operatorname{sen}\left(2 x\right) = 3"),
        ("e^-x", r"e^{-x}"),
        ("sen^2(x) + cos²x = 1", r"\operatorname{sen}^{2}\left(x\right) + \cos^{2}\left(x\right) = 1"),
        ("sin x", r"\sin\left(x\right)"),
        ("cos 2x", r"\cos\left(2 x\right)"),
        ("tanx/x", r"\frac{\tan\left(x\right)}{x}"),
        ("log_2(x)", r"\log_{2}\left(x\right)"),
        ("log10(x)", r"\log_{10}\left(x\right)"),
        ("2x1 + 3x2 = 5", r"2 x_{1} + 3 x_{2} = 5"),
        ("x₁ - 2", r"x_{1} - 2"),
        ("1/2x + 1", r"\frac{1}{2} x + 1"),
        ("(x+1)(x-1)", r"\left(x + 1\right) \left(x - 1\right)"),
        ("(x+1)^2", r"\left(x + 1\right)^{2}"),
        ("(x/2)^2", r"\left(\frac{x}{2}\right)^{2}"),
        ("x - (y - 1)", r"x - \left(y - 1\right)"),
        ("x*3 + 1", r"x \cdot 3 + 1"),
        ("f(x) = 2x + 1", r"f\left(x\right) = 2 x + 1"),
        ("y'' + y = 0", r"y'' + y = 0"),
        ("dy/dx = 2x + 1", r"\frac{dy}{dx} = 2 x + 1"),
        ("pi r^2", r"\pi r^{2}"),
        ("|x - 3| <= 5", r"\left|x - 3\right| \le 5"),
        ("∫_0^1 x^2 dx", r"\int_{0}^{1} x^{2} \,dx"),
        ("∫ 2x dx", r"\int 2 x \,dx"),
        ("2sen(θ)", r"2 \operatorname{sen}\left(\theta\right)"),
        // A medio escribir.
        ("sqrt(x", r"\sqrt{x}"),
        ("(x+1)/()", r"\frac{x + 1}{\square}"),
        ("x^()", r"x^{\square}"),
    ];
    for (q, tex) in ok {
        assert_eq!(read(q, false), Some(Math::Tex(tex.into())), "{q}");
    }
}

#[test]
fn sin_incognitas_da_el_resultado() {
    let ok = [
        ("sqrt(16)", "4"),
        ("raíz(2)", "1.41421356237"),
        ("2^3 + √9", "11"),
        ("sen(30°)", "0.5"),
        ("sen(pi)", "0"),
        ("cos(π/3)", "0.5"),
        ("2π", "6.28318530718"),
        ("pi", "3.14159265359"),
        ("ln(e)", "1"),
        ("log(1000)", "3"),
        ("log_2(8)", "3"),
        ("-3²", "-9"),
        ("|2 - 5|", "3"),
        ("sqrt(0,25)", "0.5"),
        ("2*1e-6*sqrt(4)", "0.000004"),
    ];
    for (q, v) in ok {
        assert_eq!(read(q, false), Some(Math::Value(v.into())), "{q}");
    }
    // Sin resultado real se queda la fórmula, no un número falso.
    for q in ["sqrt(-1)", "tan(pi/2)", "ln(0)", "1/sen(0)"] {
        assert!(matches!(read(q, false), Some(Math::Tex(_))), "{q}");
    }
}

#[test]
fn lo_que_no_es_una_formula() {
    let no = [
        "",
        "hola",
        "x",
        "e",
        "a",
        "si/no",
        "y/o",
        "s/n",
        "PIN = 1234",
        "wifi = clave",
        "IVA=15",
        "covid-19",
        "usb-c",
        "mp3/mp4",
        "24/12 cena",
        "voy a x^2",
        "comprar 2x+1",
        "15 kg",
        "10 m2",
        "a + b",
        "sin ti",
        "sin luz",
        "log de errores",
        "beta-2",
        "1920x1080",
        "tel (8)",
        "v2.0",
        "x^",
        "2^",
        "sqrt(",
        "x+1)",
        "= 3",
        "x = ",
        "c++",
        "->",
        "sen",
        "2 3^2",
        "la 2^3",
        "a/b/c",
        "15%",
        "año^2",
        "a de x^2",
    ];
    for q in no {
        assert_eq!(read(q, false), None, "{q}");
    }
    for q in ["F = ma", "a/b", "IVA = p"] {
        assert!(matches!(read(q, true), Some(Math::Tex(_))), "{q}");
    }
    assert_eq!(read("1", true), None);
    for q in [
        "(".repeat(400) + "x^2",
        "-".repeat(400) + "x^2",
        "√".repeat(400) + "x",
        "x^".repeat(200) + "2",
        "x+".repeat(5000),
    ] {
        assert_eq!(read(&q, false), None);
    }
    assert!(read(&("x^2+".repeat(120) + "1"), false).is_some());
}
