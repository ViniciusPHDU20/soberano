//! Pure-Rust recursive-descent scientific calculator & expression evaluator.
//! Supports +, -, *, /, %, ^ (right-associative), unary +/-, parentheses,
//! hex (`0x..`) & binary (`0b..`) literals, `X% of Y`, constants (`pi`, `e`, `tau`),
//! and functions (`sqrt`, `cbrt`, `abs`, `sin`, `cos`, `tan`, `asin`, `acos`, `atan`,
//! `ln`, `log`, `log10`, `log2`, `exp`, `floor`, `ceil`, `round`, `min`, `max`, `pow`).

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Num(f64),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    LParen,
    RParen,
    Comma,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CalcResult {
    pub value: f64,
    pub formatted: String,
    pub hex: Option<String>,
    pub bin: Option<String>,
}

/// Evaluates an expression when it looks like math. If `explicit` is false (Apps mode),
/// requires at least one operator, function call, hex/bin literal, or leading `=`, so
/// ordinary app searches like "1password" or "firefox" never trigger the calculator.
pub fn evaluate_query(input: &str, explicit: bool) -> Option<CalcResult> {
    let raw = input.trim();
    if raw.is_empty() {
        return None;
    }
    let (expr, had_eq) = if let Some(rest) = raw.strip_prefix('=') {
        (rest.trim(), true)
    } else {
        (raw, false)
    };
    if expr.is_empty() {
        return None;
    }

    // Handle natural percentage phrase: "15% of 240" or "15% de 240"
    let normalized = normalize_percent_of(expr);
    let tokens = tokenize(&normalized)?;
    if tokens.is_empty() {
        return None;
    }

    if !explicit && !had_eq {
        let has_op = tokens.iter().any(|t| {
            matches!(
                t,
                Token::Plus
                    | Token::Minus
                    | Token::Star
                    | Token::Slash
                    | Token::Percent
                    | Token::Caret
                    | Token::LParen
            )
        });
        let is_prefixed_radix =
            expr.starts_with("0x") || expr.starts_with("0X") || expr.starts_with("0b") || expr.starts_with("0B");
        if !has_op && !is_prefixed_radix {
            return None;
        }
        // Reject bare identifier + parens unless it's a known math function
        if let Token::Ident(name) = &tokens[0] {
            if !is_known_ident(name) {
                return None;
            }
        }
    }

    let mut parser = Parser { tokens: &tokens, pos: 0 };
    let val = parser.parse_expr()?;
    if parser.pos != parser.tokens.len() || !val.is_finite() {
        return None;
    }

    let cleaned = if val.abs() < 1e-12 { 0.0 } else { val };
    let formatted = format_number(cleaned);
    let (hex, bin) = if cleaned.fract().abs() < 1e-11
        && cleaned >= (i64::MIN as f64)
        && cleaned <= (i64::MAX as f64)
    {
        let n = cleaned.round() as i64;
        if n >= 0 {
            let u = n as u64;
            let b = if u <= 0xFFFF_FFFF {
                Some(format!("0b{u:b}"))
            } else {
                None
            };
            (Some(format!("0x{u:X}")), b)
        } else {
            (Some(format!("-0x{:X}", n.unsigned_abs())), None)
        }
    } else {
        (None, None)
    };

    Some(CalcResult {
        value: cleaned,
        formatted,
        hex,
        bin,
    })
}

fn normalize_percent_of(s: &str) -> String {
    let lower = s.to_ascii_lowercase();
    for sep in ["% of ", "% de "] {
        if let Some(idx) = lower.find(sep) {
            let left = s[..idx].trim();
            let right = s[idx + sep.len()..].trim();
            if !left.is_empty() && !right.is_empty() {
                return format!("(({left})/100)*({right})");
            }
        }
    }
    s.replace('×', "*")
        .replace('÷', "/")
        .replace('−', "-")
        .replace(',', ".")
}

fn is_known_ident(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "pi" | "e"
            | "tau"
            | "sqrt"
            | "cbrt"
            | "abs"
            | "sin"
            | "cos"
            | "tan"
            | "asin"
            | "acos"
            | "atan"
            | "ln"
            | "log"
            | "log10"
            | "log2"
            | "exp"
            | "floor"
            | "ceil"
            | "round"
            | "min"
            | "max"
            | "pow"
            | "deg"
            | "rad"
    )
}

fn tokenize(s: &str) -> Option<Vec<Token>> {
    let bytes = s.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < bytes.len() {
        let c = bytes[i] as char;
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if c == '0' && i + 2 <= bytes.len() {
            let next = bytes.get(i + 1).copied().unwrap_or(0) as char;
            if next == 'x' || next == 'X' {
                i += 2;
                let start = i;
                while i < bytes.len()
                    && ((bytes[i] as char).is_ascii_hexdigit() || bytes[i] == b'_')
                {
                    i += 1;
                }
                if i == start {
                    return None;
                }
                let digits: String = s[start..i].chars().filter(|&ch| ch != '_').collect();
                let val = u64::from_str_radix(&digits, 16).ok()? as f64;
                out.push(Token::Num(val));
                continue;
            } else if next == 'b' || next == 'B' {
                i += 2;
                let start = i;
                while i < bytes.len() && (bytes[i] == b'0' || bytes[i] == b'1' || bytes[i] == b'_')
                {
                    i += 1;
                }
                if i == start {
                    return None;
                }
                let digits: String = s[start..i].chars().filter(|&ch| ch != '_').collect();
                let val = u64::from_str_radix(&digits, 2).ok()? as f64;
                out.push(Token::Num(val));
                continue;
            }
        }
        if c.is_ascii_digit() || (c == '.' && bytes.get(i + 1).is_some_and(|b| b.is_ascii_digit()))
        {
            let start = i;
            let mut seen_dot = false;
            while i < bytes.len() {
                let ch = bytes[i] as char;
                if ch.is_ascii_digit() || ch == '_' {
                    i += 1;
                } else if ch == '.' && !seen_dot {
                    seen_dot = true;
                    i += 1;
                } else {
                    break;
                }
            }
            if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
                let exp_pos = i;
                i += 1;
                if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
                    i += 1;
                }
                let dig_start = i;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
                if i == dig_start {
                    i = exp_pos;
                }
            }
            let num_str: String = s[start..i].chars().filter(|&ch| ch != '_').collect();
            let val = num_str.parse::<f64>().ok()?;
            out.push(Token::Num(val));
            continue;
        }
        if c.is_ascii_alphabetic() {
            let start = i;
            while i < bytes.len()
                && ((bytes[i] as char).is_ascii_alphanumeric() || bytes[i] == b'_')
            {
                i += 1;
            }
            out.push(Token::Ident(s[start..i].to_ascii_lowercase()));
            continue;
        }
        match c {
            '+' => out.push(Token::Plus),
            '-' => out.push(Token::Minus),
            '*' => {
                if bytes.get(i + 1) == Some(&b'*') {
                    out.push(Token::Caret);
                    i += 1;
                } else {
                    out.push(Token::Star);
                }
            }
            '/' => out.push(Token::Slash),
            '%' => out.push(Token::Percent),
            '^' => out.push(Token::Caret),
            '(' => out.push(Token::LParen),
            ')' => out.push(Token::RParen),
            ';' => out.push(Token::Comma),
            _ => return None,
        }
        i += 1;
    }
    Some(out)
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&'a Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<&'a Token> {
        let t = self.tokens.get(self.pos)?;
        self.pos += 1;
        Some(t)
    }

    fn parse_expr(&mut self) -> Option<f64> {
        let mut lhs = self.parse_term()?;
        while let Some(tok) = self.peek() {
            match tok {
                Token::Plus => {
                    self.next();
                    lhs += self.parse_term()?;
                }
                Token::Minus => {
                    self.next();
                    lhs -= self.parse_term()?;
                }
                _ => break,
            }
        }
        Some(lhs)
    }

    fn parse_term(&mut self) -> Option<f64> {
        let mut lhs = self.parse_power()?;
        while let Some(tok) = self.peek() {
            match tok {
                Token::Star => {
                    self.next();
                    lhs *= self.parse_power()?;
                }
                Token::Slash => {
                    self.next();
                    let rhs = self.parse_power()?;
                    if rhs == 0.0 {
                        return None;
                    }
                    lhs /= rhs;
                }
                Token::Percent => {
                    self.next();
                    // Allow postfix percent (`50%`) when not followed by a primary expression
                    if matches!(
                        self.peek(),
                        Some(Token::Num(_) | Token::Ident(_) | Token::LParen)
                    ) {
                        let rhs = self.parse_power()?;
                        if rhs == 0.0 {
                            return None;
                        }
                        lhs %= rhs;
                    } else {
                        lhs /= 100.0;
                    }
                }
                // Implicit multiplication: `2pi`, `2(3+4)`
                Token::LParen | Token::Ident(_) => {
                    lhs *= self.parse_power()?;
                }
                _ => break,
            }
        }
        Some(lhs)
    }

    fn parse_power(&mut self) -> Option<f64> {
        let base = self.parse_unary()?;
        if matches!(self.peek(), Some(Token::Caret)) {
            self.next();
            let exp = self.parse_power()?;
            Some(base.powf(exp))
        } else {
            Some(base)
        }
    }

    fn parse_unary(&mut self) -> Option<f64> {
        match self.peek() {
            Some(Token::Plus) => {
                self.next();
                self.parse_unary()
            }
            Some(Token::Minus) => {
                self.next();
                Some(-self.parse_unary()?)
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Option<f64> {
        match self.next()? {
            Token::Num(v) => Some(*v),
            Token::LParen => {
                let inner = self.parse_expr()?;
                match self.next() {
                    Some(Token::RParen) => Some(inner),
                    _ => None,
                }
            }
            Token::Ident(name) => match name.as_str() {
                "pi" => Some(std::f64::consts::PI),
                "e" => Some(std::f64::consts::E),
                "tau" => Some(std::f64::consts::TAU),
                fn_name => {
                    if !matches!(self.next(), Some(Token::LParen)) {
                        return None;
                    }
                    let mut args = Vec::new();
                    if !matches!(self.peek(), Some(Token::RParen)) {
                        args.push(self.parse_expr()?);
                        while matches!(self.peek(), Some(Token::Comma)) {
                            self.next();
                            args.push(self.parse_expr()?);
                        }
                    }
                    if !matches!(self.next(), Some(Token::RParen)) {
                        return None;
                    }
                    eval_fn(fn_name, &args)
                }
            },
            _ => None,
        }
    }
}

fn eval_fn(name: &str, args: &[f64]) -> Option<f64> {
    match (name, args) {
        ("sqrt", [x]) => (*x >= 0.0).then(|| x.sqrt()),
        ("cbrt", [x]) => Some(x.cbrt()),
        ("abs", [x]) => Some(x.abs()),
        ("sin", [x]) => Some(x.sin()),
        ("cos", [x]) => Some(x.cos()),
        ("tan", [x]) => Some(x.tan()),
        ("asin", [x]) => Some(x.asin()),
        ("acos", [x]) => Some(x.acos()),
        ("atan", [x]) => Some(x.atan()),
        ("ln", [x]) => (*x > 0.0).then(|| x.ln()),
        ("log" | "log10", [x]) => (*x > 0.0).then(|| x.log10()),
        ("log2", [x]) => (*x > 0.0).then(|| x.log2()),
        ("exp", [x]) => Some(x.exp()),
        ("floor", [x]) => Some(x.floor()),
        ("ceil", [x]) => Some(x.ceil()),
        ("round", [x]) => Some(x.round()),
        ("deg", [x]) => Some(x.to_degrees()),
        ("rad", [x]) => Some(x.to_radians()),
        ("min", [a, b]) => Some(a.min(*b)),
        ("max", [a, b]) => Some(a.max(*b)),
        ("pow", [a, b]) => Some(a.powf(*b)),
        _ => None,
    }
}

pub fn format_number(val: f64) -> String {
    if !val.is_finite() {
        return String::from("NaN");
    }
    if val.fract().abs() < 1e-11 && val.abs() < 1e15 {
        return format!("{}", val.round() as i64);
    }
    let s = format!("{val:.10}");
    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
    if trimmed == "-0" {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_and_precedence() {
        assert_eq!(evaluate_query("2 + 3 * 4", false).unwrap().formatted, "14");
        assert_eq!(evaluate_query("(2 + 3) * 4", false).unwrap().formatted, "20");
        assert_eq!(evaluate_query("2^3^2", false).unwrap().formatted, "512");
        assert_eq!(evaluate_query("1920 / 2", false).unwrap().formatted, "960");
    }

    #[test]
    fn functions_radix_and_percent() {
        assert_eq!(evaluate_query("sqrt(144) + 8", false).unwrap().formatted, "20");
        assert_eq!(evaluate_query("sin(pi / 2)", false).unwrap().formatted, "1");
        assert_eq!(evaluate_query("15% of 240", false).unwrap().formatted, "36");
        let hex = evaluate_query("0xff + 1", false).unwrap();
        assert_eq!(hex.formatted, "256");
        assert_eq!(hex.hex.as_deref(), Some("0x100"));
        assert_eq!(hex.bin.as_deref(), Some("0b100000000"));
    }

    #[test]
    fn ignores_non_math_in_apps_mode() {
        assert!(evaluate_query("firefox", false).is_none());
        assert!(evaluate_query("1password", false).is_none());
        assert!(evaluate_query("123", false).is_none());
        assert_eq!(evaluate_query("=123", false).unwrap().formatted, "123");
        assert_eq!(evaluate_query("123", true).unwrap().formatted, "123");
    }
}
