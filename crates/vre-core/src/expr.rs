//! Arithmetic over named controls, written as `"=opening + 2 * pier"`.
//!
//! The language is deliberately small: numbers, names, `+ - * /`,
//! parentheses and a fixed set of functions. It has no variables to assign,
//! no loops, no side effects and no I/O, and every expression is bounded in
//! length, nesting and size. Angles in trigonometric functions are degrees,
//! like every rotation in VCL. Names may contain letters, digits and
//! underscores; `-` is always subtraction.
use crate::{Error, Result};
use std::collections::BTreeSet;

/// Longest accepted expression, in bytes, without its leading `=`.
pub const MAX_LENGTH: usize = 512;
const MAX_DEPTH: usize = 64;
const MAX_NODES: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
}

/// Functions available in expressions, with their arity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Function {
    Min,
    Max,
    Abs,
    Sqrt,
    Clamp,
    Floor,
    Ceil,
    Round,
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Atan2,
    Hypot,
    Pow,
    Lerp,
    Pi,
}

impl Function {
    fn named(name: &str) -> Option<Self> {
        Some(match name {
            "min" => Self::Min,
            "max" => Self::Max,
            "abs" => Self::Abs,
            "sqrt" => Self::Sqrt,
            "clamp" => Self::Clamp,
            "floor" => Self::Floor,
            "ceil" => Self::Ceil,
            "round" => Self::Round,
            "sin" => Self::Sin,
            "cos" => Self::Cos,
            "tan" => Self::Tan,
            "asin" => Self::Asin,
            "acos" => Self::Acos,
            "atan" => Self::Atan,
            "atan2" => Self::Atan2,
            "hypot" => Self::Hypot,
            "pow" => Self::Pow,
            "lerp" => Self::Lerp,
            "pi" => Self::Pi,
            _ => return None,
        })
    }

    /// Accepted number of arguments.
    fn arity(self) -> std::ops::RangeInclusive<usize> {
        match self {
            Self::Pi => 0..=0,
            Self::Min | Self::Max => 2..=16,
            Self::Atan2 | Self::Hypot | Self::Pow => 2..=2,
            Self::Clamp | Self::Lerp => 3..=3,
            _ => 1..=1,
        }
    }
}

/// A parsed expression.
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Number(f64),
    Name(String),
    Neg(Box<Expr>),
    Binary(Op, Box<Expr>, Box<Expr>),
    Call(Function, Vec<Expr>),
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Name(String),
    Symbol(u8),
}

fn fail(text: &str, at: usize, message: &str) -> Error {
    Error::document(format!("expression {text:?}: {message} at byte {at}"))
        .with_hint("write numbers, names, + - * /, parentheses and functions such as min, max, clamp, sqrt or sin (degrees)")
}

fn tokens(text: &str) -> Result<Vec<(usize, Token)>> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if c.is_ascii_whitespace() {
            i += 1;
        } else if c.is_ascii_digit()
            || (c == b'.' && bytes.get(i + 1).is_some_and(u8::is_ascii_digit))
        {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            if i < bytes.len() && matches!(bytes[i], b'e' | b'E') {
                let mark = i;
                i += 1;
                if i < bytes.len() && matches!(bytes[i], b'+' | b'-') {
                    i += 1;
                }
                if !(i < bytes.len() && bytes[i].is_ascii_digit()) {
                    return Err(fail(text, mark, "incomplete exponent"));
                }
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
            }
            let value: f64 = text[start..i]
                .parse()
                .map_err(|_| fail(text, start, "invalid number"))?;
            out.push((start, Token::Number(value)));
        } else if c.is_ascii_alphabetic() || c == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            out.push((start, Token::Name(text[start..i].to_owned())));
        } else if b"+-*/(),".contains(&c) {
            out.push((i, Token::Symbol(c)));
            i += 1;
        } else {
            return Err(fail(
                text,
                i,
                &format!("unexpected character {:?}", c as char),
            ));
        }
    }
    Ok(out)
}

struct Parser<'a> {
    text: &'a str,
    tokens: Vec<(usize, Token)>,
    pos: usize,
    nodes: usize,
}

impl Parser<'_> {
    fn at(&self) -> usize {
        self.tokens
            .get(self.pos)
            .map_or(self.text.len(), |(at, _)| *at)
    }
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos).map(|(_, t)| t)
    }
    fn symbol(&mut self, c: u8) -> bool {
        if self.peek() == Some(&Token::Symbol(c)) {
            self.pos += 1;
            true
        } else {
            false
        }
    }
    fn node(&mut self, expr: Expr) -> Result<Expr> {
        self.nodes += 1;
        if self.nodes > MAX_NODES {
            return Err(fail(self.text, self.at(), "expression has too many terms"));
        }
        Ok(expr)
    }
    fn deeper(&self, depth: usize) -> Result<usize> {
        if depth >= MAX_DEPTH {
            return Err(fail(self.text, self.at(), "expression nests too deeply"));
        }
        Ok(depth + 1)
    }

    fn sum(&mut self, depth: usize) -> Result<Expr> {
        let depth = self.deeper(depth)?;
        let mut left = self.product(depth)?;
        loop {
            let op = if self.symbol(b'+') {
                Op::Add
            } else if self.symbol(b'-') {
                Op::Sub
            } else {
                return Ok(left);
            };
            let right = self.product(depth)?;
            left = self.node(Expr::Binary(op, Box::new(left), Box::new(right)))?;
        }
    }

    fn product(&mut self, depth: usize) -> Result<Expr> {
        let depth = self.deeper(depth)?;
        let mut left = self.unary(depth)?;
        loop {
            let op = if self.symbol(b'*') {
                Op::Mul
            } else if self.symbol(b'/') {
                Op::Div
            } else {
                return Ok(left);
            };
            let right = self.unary(depth)?;
            left = self.node(Expr::Binary(op, Box::new(left), Box::new(right)))?;
        }
    }

    fn unary(&mut self, depth: usize) -> Result<Expr> {
        let depth = self.deeper(depth)?;
        if self.symbol(b'-') {
            let inner = self.unary(depth)?;
            return self.node(Expr::Neg(Box::new(inner)));
        }
        if self.symbol(b'+') {
            return self.unary(depth);
        }
        self.atom(depth)
    }

    fn atom(&mut self, depth: usize) -> Result<Expr> {
        let at = self.at();
        match self.peek().cloned() {
            Some(Token::Number(value)) => {
                self.pos += 1;
                self.node(Expr::Number(value))
            }
            Some(Token::Name(name)) => {
                self.pos += 1;
                if !self.symbol(b'(') {
                    return self.node(Expr::Name(name));
                }
                let function = Function::named(&name)
                    .ok_or_else(|| fail(self.text, at, &format!("unknown function {name}")))?;
                let mut args = Vec::new();
                if !self.symbol(b')') {
                    loop {
                        args.push(self.sum(depth)?);
                        if self.symbol(b')') {
                            break;
                        }
                        if !self.symbol(b',') {
                            return Err(fail(self.text, self.at(), "expected , or )"));
                        }
                    }
                }
                if !function.arity().contains(&args.len()) {
                    let range = function.arity();
                    return Err(fail(
                        self.text,
                        at,
                        &format!(
                            "{name} takes {} to {} arguments, found {}",
                            range.start(),
                            range.end(),
                            args.len()
                        ),
                    ));
                }
                self.node(Expr::Call(function, args))
            }
            Some(Token::Symbol(b'(')) => {
                self.pos += 1;
                let inner = self.sum(depth)?;
                if !self.symbol(b')') {
                    return Err(fail(self.text, self.at(), "expected )"));
                }
                Ok(inner)
            }
            _ => Err(fail(self.text, at, "expected a number, a name or (")),
        }
    }
}

impl Expr {
    /// Parse the text after the leading `=`.
    pub fn parse(text: &str) -> Result<Self> {
        if text.len() > MAX_LENGTH {
            return Err(Error::limit(format!(
                "expression exceeds {MAX_LENGTH} bytes"
            )));
        }
        let mut parser = Parser {
            text,
            tokens: tokens(text)?,
            pos: 0,
            nodes: 0,
        };
        let expr = parser.sum(0)?;
        if parser.pos != parser.tokens.len() {
            return Err(fail(
                text,
                parser.at(),
                "unexpected text after the expression",
            ));
        }
        Ok(expr)
    }

    /// The names an expression reads.
    pub fn names(&self, out: &mut BTreeSet<String>) {
        match self {
            Self::Number(_) => {}
            Self::Name(name) => {
                out.insert(name.clone());
            }
            Self::Neg(inner) => inner.names(out),
            Self::Binary(_, a, b) => {
                a.names(out);
                b.names(out);
            }
            Self::Call(_, args) => args.iter().for_each(|a| a.names(out)),
        }
    }

    /// Evaluate with `lookup` resolving names. Unknown names fail with
    /// `not_found`; a non-finite result, such as a division by zero, fails
    /// with `out_of_range`.
    pub fn eval(&self, lookup: &dyn Fn(&str) -> Option<f64>) -> Result<f64> {
        let value = match self {
            Self::Number(v) => *v,
            Self::Name(name) => lookup(name).ok_or_else(|| Error::not_found("parameter", name))?,
            Self::Neg(inner) => -inner.eval(lookup)?,
            Self::Binary(op, a, b) => {
                let (a, b) = (a.eval(lookup)?, b.eval(lookup)?);
                match op {
                    Op::Add => a + b,
                    Op::Sub => a - b,
                    Op::Mul => a * b,
                    Op::Div => a / b,
                }
            }
            Self::Call(function, args) => {
                let v: Vec<f64> = args.iter().map(|a| a.eval(lookup)).collect::<Result<_>>()?;
                match function {
                    Function::Min => v.iter().copied().fold(f64::INFINITY, f64::min),
                    Function::Max => v.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                    Function::Abs => v[0].abs(),
                    Function::Sqrt => v[0].sqrt(),
                    Function::Clamp => {
                        if v[1] > v[2] {
                            return Err(Error::range(
                                "clamp needs its lower bound below its upper bound",
                            ));
                        }
                        v[0].clamp(v[1], v[2])
                    }
                    Function::Floor => v[0].floor(),
                    Function::Ceil => v[0].ceil(),
                    Function::Round => v[0].round(),
                    Function::Sin => v[0].to_radians().sin(),
                    Function::Cos => v[0].to_radians().cos(),
                    Function::Tan => v[0].to_radians().tan(),
                    Function::Asin => v[0].asin().to_degrees(),
                    Function::Acos => v[0].acos().to_degrees(),
                    Function::Atan => v[0].atan().to_degrees(),
                    Function::Atan2 => v[0].atan2(v[1]).to_degrees(),
                    Function::Hypot => v[0].hypot(v[1]),
                    Function::Pow => v[0].powf(v[1]),
                    Function::Lerp => v[0] + (v[1] - v[0]) * v[2],
                    Function::Pi => std::f64::consts::PI,
                }
            }
        };
        if value.is_finite() {
            Ok(value)
        } else {
            Err(Error::range("expression produced a non-finite value"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ErrorCode;

    fn eval(text: &str) -> Result<f64> {
        let lookup = |name: &str| match name {
            "opening" => Some(2.0),
            "pier" => Some(0.5),
            _ => None,
        };
        Expr::parse(text)?.eval(&lookup)
    }

    #[test]
    fn precedence_signs_and_functions() {
        assert_eq!(eval("opening + 2 * pier").unwrap(), 3.0);
        assert_eq!(eval("(opening + 2) * pier").unwrap(), 2.0);
        assert_eq!(eval("-opening - -pier").unwrap(), -1.5);
        assert_eq!(eval("8 / 4 / 2").unwrap(), 1.0);
        assert_eq!(eval("1.5e2 + .5").unwrap(), 150.5);
        assert_eq!(eval("max(1, pier, 0.25)").unwrap(), 1.0);
        assert_eq!(eval("clamp(opening, 0, 1)").unwrap(), 1.0);
        assert!((eval("sin(30)").unwrap() - 0.5).abs() < 1e-12);
        assert!((eval("atan2(1, 1)").unwrap() - 45.0).abs() < 1e-12);
        assert_eq!(eval("lerp(0, 10, 0.25)").unwrap(), 2.5);
        assert!((eval("2 * pi()").unwrap() - std::f64::consts::TAU).abs() < 1e-12);
        let mut names = BTreeSet::new();
        Expr::parse("hypot(opening, pier) - opening")
            .unwrap()
            .names(&mut names);
        assert_eq!(
            names,
            BTreeSet::from(["opening".to_owned(), "pier".to_owned()])
        );
    }

    #[test]
    fn errors_name_their_cause_and_position() {
        let unknown = eval("opening + gap").unwrap_err();
        assert_eq!(unknown.code, ErrorCode::NotFound);
        assert_eq!(unknown.target.as_deref(), Some("gap"));
        assert_eq!(
            eval("1 / (pier - 0.5)").unwrap_err().code,
            ErrorCode::OutOfRange
        );
        assert_eq!(eval("sqrt(-1)").unwrap_err().code, ErrorCode::OutOfRange);
        for (text, needle) in [
            ("opening +", "expected a number"),
            ("2 ** 3", "expected a number"),
            ("min(1)", "min takes 2 to 16 arguments"),
            ("cube(2)", "unknown function cube"),
            ("opening pier", "unexpected text"),
            ("a-b @", "unexpected character"),
            ("(1 + 2", "expected )"),
            ("1e+", "incomplete exponent"),
        ] {
            let error = Expr::parse(text).unwrap_err();
            assert_eq!(error.code, ErrorCode::InvalidDocument, "{text}");
            assert!(error.message.contains(needle), "{text}: {}", error.message);
        }
        let deep = format!("{}1{}", "(".repeat(40), ")".repeat(40));
        assert!(
            Expr::parse(&deep)
                .unwrap_err()
                .message
                .contains("nests too deeply")
        );
        let long = vec!["1"; 300].join("+");
        assert_eq!(
            Expr::parse(&long).unwrap_err().code,
            ErrorCode::LimitExceeded
        );
        let many = vec!["1"; 200].join("+");
        assert!(
            Expr::parse(&many)
                .unwrap_err()
                .message
                .contains("too many terms")
        );
    }
}
