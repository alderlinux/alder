//! The launcher's calculator (`=` in `04-launcher`): a small, pure expression evaluator.
//!
//! Numbers, `+ - * / % ^`, parentheses and unary signs, nothing else: no names, no functions, no
//! `eval` of any kind. It is total: whatever the text, it returns a number or a [`CalcError`]
//! that the launcher shows in the row; it never panics and never returns a value that is not
//! finite. Nesting is limited, so a long run of `(` cannot exhaust the stack.

use std::fmt;

/// The deepest nesting of parentheses and signs that is evaluated.
pub const MAX_DEPTH: usize = 64;

/// Why a text is not a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalcError {
    /// Nothing to calculate.
    Empty,
    /// The text is not an expression.
    Syntax,
    /// Division or remainder by zero.
    DivideByZero,
    /// The result is too large to show, or not a number.
    OutOfRange,
    /// Nested too deeply.
    TooDeep,
}

impl fmt::Display for CalcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            CalcError::Empty => "Type a sum",
            CalcError::Syntax => "That is not a sum",
            CalcError::DivideByZero => "Cannot divide by zero",
            CalcError::OutOfRange => "The result is out of range",
            CalcError::TooDeep => "Too many brackets",
        })
    }
}

struct Parser {
    chars: Vec<char>,
    at: usize,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn skip_space(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.at = self.at.saturating_add(1);
        }
    }

    /// The next non-space character, without taking it.
    fn look(&mut self) -> Option<char> {
        self.skip_space();
        self.peek()
    }

    fn take(&mut self) {
        self.at = self.at.saturating_add(1);
    }

    fn finite(v: f64) -> Result<f64, CalcError> {
        if v.is_finite() {
            Ok(v)
        } else {
            Err(CalcError::OutOfRange)
        }
    }

    fn expr(&mut self, depth: usize) -> Result<f64, CalcError> {
        let mut left = self.term(depth)?;
        while let Some(op @ ('+' | '-')) = self.look() {
            self.take();
            let right = self.term(depth)?;
            left = Self::finite(if op == '+' {
                left + right
            } else {
                left - right
            })?;
        }
        Ok(left)
    }

    fn term(&mut self, depth: usize) -> Result<f64, CalcError> {
        let mut left = self.unary(depth)?;
        while let Some(op @ ('*' | '/' | '%' | '\u{d7}' | '\u{f7}')) = self.look() {
            self.take();
            let right = self.unary(depth)?;
            left = match op {
                '*' | '\u{d7}' => Self::finite(left * right)?,
                _ if right == 0.0 => return Err(CalcError::DivideByZero),
                '%' => Self::finite(left % right)?,
                _ => Self::finite(left / right)?,
            };
        }
        Ok(left)
    }

    fn unary(&mut self, depth: usize) -> Result<f64, CalcError> {
        let depth = depth.checked_add(1).filter(|d| *d <= MAX_DEPTH);
        let Some(depth) = depth else {
            return Err(CalcError::TooDeep);
        };
        match self.look() {
            Some('-') => {
                self.take();
                Ok(-self.unary(depth)?)
            }
            Some('+') => {
                self.take();
                self.unary(depth)
            }
            _ => self.power(depth),
        }
    }

    fn power(&mut self, depth: usize) -> Result<f64, CalcError> {
        let base = self.atom(depth)?;
        if self.look() == Some('^') {
            self.take();
            // Right to left: 2^3^2 is 2^(3^2); the exponent may carry a sign.
            let exponent = self.unary(depth)?;
            return Self::finite(base.powf(exponent));
        }
        Ok(base)
    }

    fn atom(&mut self, depth: usize) -> Result<f64, CalcError> {
        match self.look() {
            Some('(') => {
                self.take();
                let inner = self.expr(depth)?;
                if self.look() == Some(')') {
                    self.take();
                    Ok(inner)
                } else {
                    Err(CalcError::Syntax)
                }
            }
            Some(c) if c.is_ascii_digit() || c == '.' => self.number(),
            _ => Err(CalcError::Syntax),
        }
    }

    fn number(&mut self) -> Result<f64, CalcError> {
        let mut text = String::new();
        let mut dots = 0usize;
        while let Some(c) = self.peek() {
            if c == '.' {
                dots = dots.saturating_add(1);
            } else if !c.is_ascii_digit() && c != '_' {
                break;
            }
            if c != '_' {
                text.push(c);
            }
            self.take();
        }
        if dots > 1 || text == "." {
            return Err(CalcError::Syntax);
        }
        let v: f64 = text.parse().map_err(|_e| CalcError::Syntax)?;
        Self::finite(v)
    }
}

/// The value of `text`.
pub fn eval(text: &str) -> Result<f64, CalcError> {
    if text.trim().is_empty() {
        return Err(CalcError::Empty);
    }
    let mut p = Parser {
        chars: text.chars().collect(),
        at: 0,
    };
    let v = p.expr(0)?;
    if p.look().is_some() {
        return Err(CalcError::Syntax);
    }
    Parser::finite(v)
}

/// A result as shown and copied: at most ten decimals, no trailing zeros, no exponent. `-0` is `0`.
pub fn show(v: f64) -> String {
    let mut s = format!("{v:.10}");
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s == "-0" { "0".to_owned() } else { s }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn is(text: &str, want: f64) {
        let got = eval(text);
        assert!(
            got.as_ref().is_ok_and(|g| (g - want).abs() < 1e-9),
            "{text}: {got:?}"
        );
    }

    #[test]
    fn the_usual_arithmetic() {
        is("1+2*3", 7.0);
        is("(1+2)*3", 9.0);
        is("10/4", 2.5);
        is("7 % 4", 3.0);
        is("2^3^2", 512.0);
        is("-2^2", -4.0);
        is("2*-3", -6.0);
        is(".5+.5", 1.0);
        is("1_000*3", 3000.0);
        is("6 \u{f7} 3 \u{d7} 2", 4.0);
    }

    #[test]
    fn what_is_not_a_sum_says_so() {
        assert_eq!(eval(""), Err(CalcError::Empty));
        assert_eq!(eval("  "), Err(CalcError::Empty));
        for bad in [
            "1+", "(1", "1)", "abc", "1 2", "1..2", ".", "2**3", "sqrt(4)",
        ] {
            assert_eq!(eval(bad), Err(CalcError::Syntax), "{bad}");
        }
        assert_eq!(eval("1/0"), Err(CalcError::DivideByZero));
        assert_eq!(eval("1%0"), Err(CalcError::DivideByZero));
        assert_eq!(eval("10^1000"), Err(CalcError::OutOfRange));
        assert_eq!(eval(&"(".repeat(100_000)), Err(CalcError::TooDeep));
    }

    #[test]
    fn results_are_shown_plainly() {
        assert_eq!(show(0.1 + 0.2), "0.3");
        assert_eq!(show(7.0), "7");
        assert_eq!(show(-0.0), "0");
        assert_eq!(show(2.5), "2.5");
    }

    proptest! {
        // Whatever is typed, the answer is a finite number or an error, never a panic.
        #[test]
        fn evaluation_is_total_and_finite(text in "\\PC{0,60}") {
            if let Ok(v) = eval(&text) {
                prop_assert!(v.is_finite());
            }
        }

        #[test]
        fn evaluation_is_total_on_calculator_characters(text in "[0-9+*/%^(). -]{0,40}") {
            if let Ok(v) = eval(&text) {
                prop_assert!(v.is_finite());
            }
        }

        // Adding is the same either way round.
        #[test]
        fn addition_commutes(a in -1.0e6f64..1.0e6, b in -1.0e6f64..1.0e6) {
            let l = eval(&format!("{a:.4}+{b:.4}"));
            let r = eval(&format!("{b:.4}+{a:.4}"));
            prop_assert_eq!(l, r);
        }

        // What is shown reads back as the same number, to the ten decimals it shows.
        #[test]
        fn a_shown_result_reads_back(v in -1.0e9f64..1.0e9) {
            let back = eval(&show(v));
            prop_assert!(back.is_ok_and(|b| (b - v).abs() <= 1e-9));
        }

        // Brackets around a whole expression change nothing.
        #[test]
        fn brackets_around_it_change_nothing(a in 0u32..1000, b in 1u32..1000) {
            let plain = format!("{a}*{b}+{a}/{b}");
            prop_assert_eq!(eval(&plain), eval(&format!("({plain})")));
        }
    }
}
