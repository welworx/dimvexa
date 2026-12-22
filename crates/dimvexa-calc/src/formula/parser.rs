// SPDX-License-Identifier: MIT OR Apache-2.0
//! The recursive descent over the tokens, evaluating as it reads.

use dimvexa_core::{Error, Kind, Result};

use super::functions::{IMPLEMENTED, function_list, implemented_names};
use super::lexer::Tok;
use super::{Formula, MAX_DEPTH, next, parse_error};
use crate::Number;

pub(super) struct Parser<'a, 'r> {
    pub(super) src: &'a str,
    pub(super) toks: Vec<(usize, Tok)>,
    pub(super) pos: usize,
    pub(super) depth: usize,
    pub(super) f: &'a Formula<'r>,
    /// The names the equation read.
    pub(super) used: Vec<String>,
    /// The text the token positions index (the input after `normalise`).
    pub(super) norm: Vec<char>,
    /// How many powers are being read (`2^3^2` is two).
    pub(super) pow_depth: usize,
    /// The unit written after the exponent of the outermost power (`2^3 m`), with its position.
    pub(super) tail_unit: Option<(String, usize)>,
    /// The unit of a `(a + b).to(UNIT)` being read: temperature points of other scales in the
    /// sum are converted to it first.
    pub(super) sum_target: Option<String>,
}

impl Parser<'_, '_> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos).map(|(_, t)| t)
    }

    pub(super) fn here(&self) -> usize {
        self.toks.get(self.pos).map_or(self.src.len(), |(p, _)| *p)
    }

    const fn advance(&mut self) {
        self.pos = next(self.pos);
    }

    fn eat(&mut self, op: char) -> bool {
        if self.peek() == Some(&Tok::Op(op)) {
            self.advance();
            true
        } else {
            false
        }
    }

    /// Enters a parenthesis or a call; nesting is bounded.
    fn enter(&mut self) -> Result<()> {
        self.depth = next(self.depth);
        if self.depth > MAX_DEPTH {
            return Err(parse_error(self.src, self.here(), "nested too deeply"));
        }
        Ok(())
    }

    const fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    pub(super) fn expr(&mut self) -> Result<Number> {
        let mut acc = self.term()?;
        loop {
            if self.eat('+') {
                let rhs = self.term()?;
                let (a, b) = self.in_sum_scale(acc, rhs)?;
                acc = self.f.math.add(&a, &b)?;
            } else if self.eat('-') {
                let rhs = self.term()?;
                acc = self.f.math.sub(&acc, &rhs)?;
            } else {
                return Ok(acc);
            }
        }
    }

    /// Two temperature points of different scales in a `(a + b).to(UNIT)`: both in that unit.
    fn in_sum_scale(&self, a: Number, b: Number) -> Result<(Number, Number)> {
        let point = |n: &Number| !n.unit().offset().is_zero();
        match &self.sum_target {
            Some(unit)
                if point(&a) && point(&b) && a.unit().to_string() != b.unit().to_string() =>
            {
                Ok((
                    self.f.math.to_unit(&a, unit)?,
                    self.f.math.to_unit(&b, unit)?,
                ))
            }
            _ => Ok((a, b)),
        }
    }

    /// The unit of the `.to(UNIT)` that follows the token at `from`, if there is one.
    fn conversion_after(&self, from: usize) -> Option<String> {
        let at = |i: usize| self.toks.get(i).map(|(_, t)| t);
        if at(from) != Some(&Tok::Op('.'))
            || !matches!(at(next(from)), Some(Tok::Id(n)) if n == "to")
            || at(next(next(from))) != Some(&Tok::Op('('))
        {
            return None;
        }
        let start = next(next(next(from)));
        let mut depth = 0_usize;
        let mut end = start;
        while let Some(tok) = at(end) {
            match tok {
                Tok::Op('(') => depth = next(depth),
                Tok::Op(')') if depth == 0 => break,
                Tok::Op(')') => depth = depth.saturating_sub(1),
                _ => {}
            }
            end = next(end);
        }
        let first = self.toks.get(start).map(|(p, _)| *p)?;
        let last = self.toks.get(end).map(|(p, _)| *p)?;
        let unit: String = self.norm.get(first..last)?.iter().collect();
        Some(unit.trim().to_owned()).filter(|u| !u.is_empty())
    }

    /// The index of the `)` that closes the `(` before `from`.
    fn closing_paren(&self, from: usize) -> Option<usize> {
        let mut depth = 0_usize;
        for (i, (_, tok)) in self.toks.iter().enumerate().skip(from) {
            match tok {
                Tok::Op('(') => depth = next(depth),
                Tok::Op(')') if depth == 0 => return Some(i),
                Tok::Op(')') => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        None
    }

    fn term(&mut self) -> Result<Number> {
        let mut acc = self.unary()?;
        // the last operator of this chain was `/`: a product written without an operator right
        // after it (`a / 2 pi`) is read two ways, and is refused
        let mut divided = false;
        loop {
            if self.eat('*') {
                let rhs = self.unary()?;
                acc = self.f.math.mul(&acc, &rhs)?;
                divided = false;
            } else if self.eat('/') {
                let rhs = self.unary()?;
                acc = self.f.math.div(&acc, &rhs)?;
                divided = true;
            } else if self.peek() == Some(&Tok::Implicit) || self.after_pi_name() {
                // `2 pi`, `2 pi r` and `pi r^2`: pi multiplies the number or names around it
                if divided {
                    return Err(parse_error(
                        self.src,
                        self.here(),
                        "a division followed by a product written with `pi` and no operator \
                         (`a / 2 pi`) can be read (a / 2) * pi or a / (2 * pi): write the \
                         parentheses, a / (2 pi) or (a / 2) * pi",
                    ));
                }
                if self.peek() == Some(&Tok::Implicit) {
                    self.advance();
                }
                let rhs = self.unary()?;
                acc = self.f.math.mul(&acc, &rhs)?;
            } else {
                return Ok(acc);
            }
        }
    }

    /// Whether the next token is a name that follows a run of names that starts with `pi`.
    fn after_pi_name(&self) -> bool {
        if !matches!(self.peek(), Some(Tok::Id(_))) {
            return false;
        }
        let mut start = self.pos;
        while start > 0
            && matches!(
                self.toks.get(start.saturating_sub(1)).map(|(_, t)| t),
                Some(Tok::Id(_))
            )
        {
            start = start.saturating_sub(1);
        }
        start < self.pos && matches!(self.toks.get(start), Some((_, Tok::Id(n))) if n == "pi")
    }

    fn unary(&mut self) -> Result<Number> {
        let mut minus = 0_usize;
        while self.eat('-') {
            minus = next(minus);
        }
        // `-40 degC` is the point minus forty degrees Celsius, not the negation of a point
        if minus > 0 {
            if let Some(Tok::Qty(number, unit)) = self.peek().cloned() {
                let at = self.here();
                let positive = self
                    .f
                    .reg
                    .quantity(&format!("{number} {unit}"))
                    .map(Number::from)
                    .ok();
                let point = positive
                    .as_ref()
                    .is_some_and(|p| !p.unit().offset().is_zero());
                if point && !matches!(self.toks.get(next(self.pos)), Some((_, Tok::Op('^')))) {
                    self.advance();
                    let negative = self
                        .f
                        .reg
                        .quantity(&format!("-{number} {unit}"))
                        .map(Number::from)
                        .map_err(|e| match e {
                            Error::Parse { .. } => parse_error(self.src, at, "a value is expected"),
                            other => other,
                        })?;
                    let mut value = self.conversions(negative)?;
                    for _ in 1..minus {
                        value = self.f.math.neg(&value)?;
                    }
                    return Ok(value);
                }
            }
        }
        let mut value = self.power()?;
        for _ in 0..minus {
            value = self.f.math.neg(&value)?;
        }
        Ok(value)
    }

    /// The exponent after `^` as `(p, q)`: an exact dimensionless number written as a number
    /// (`3`, `-2`, `0.5`), a fraction in parentheses (`(2/3)`), a name (`n`) or any expression
    /// in parentheses (`(1 + 1)`); `2^3^2` is `2^(3^2)`.
    fn exponent(&mut self) -> Result<(i32, i32)> {
        let at = self.here();
        let negative = self.eat('-');
        let value = if let Some(Tok::Qty(number, unit)) = self.peek().cloned() {
            // `2^3 m` is `(2^3) m`: the exponent is the number, the unit belongs to the power
            // (a unit cannot be part of an exponent, so there is no other reading)
            self.advance();
            self.tail_unit = Some((unit, at));
            self.f
                .reg
                .quantity(&format!("{number} 1"))
                .map(Number::from)?
        } else {
            self.power()?
        };
        let (num, den) = self.exponent_parts(&value, at)?;
        Ok((if negative { num.saturating_neg() } else { num }, den))
    }

    /// The fraction `(p, q)` of an exponent that is an exact number without a unit.
    fn exponent_parts(&self, value: &Number, at: usize) -> Result<(i32, i32)> {
        let unit = value.unit();
        let ratio = match value {
            Number::Exact(q) if unit.kind() == Kind::Plain && unit.dim().is_dimensionless() => {
                q.value().checked_mul(unit.factor())?
            }
            Number::Exact(_) => {
                return Err(parse_error(
                    self.src,
                    at,
                    "the exponent must be a plain number without a unit",
                ));
            }
            Number::Approx(_) => {
                return Err(parse_error(
                    self.src,
                    at,
                    "the exponent must be exact (an approximate value such as sqrt(2) has no \
                     fraction)",
                ));
            }
        };
        // `1e-50` is stored as a digit and a power of ten: fold it before reading the fraction,
        // and refuse an exponent that has no `i32` fraction (it is never silently truncated)
        let ratio = ratio
            .folded()
            .ok()
            .filter(|r| r.pi_exp() == 0)
            .ok_or_else(|| {
                parse_error(
                    self.src,
                    at,
                    "the exponent must be a fraction: it is too large or too precise, or it has pi \
                     (an irrational exponent is not exact)",
                )
            })?;
        let num = i32::try_from(ratio.num())
            .map_err(|_| parse_error(self.src, at, "the exponent is too large"))?;
        let den = i32::try_from(ratio.den())
            .map_err(|_| parse_error(self.src, at, "the exponent is too precise"))?;
        Ok((num, den))
    }

    fn power(&mut self) -> Result<Number> {
        let base = self.atom()?;
        if !self.eat('^') {
            return Ok(base);
        }
        self.pow_depth = next(self.pow_depth);
        self.enter()?;
        let exponent = self.exponent();
        self.leave();
        self.pow_depth = self.pow_depth.saturating_sub(1);
        let (num, den) = exponent?;
        let power = if den == 1 {
            self.f.math.pow(&base, num)?
        } else {
            self.f.math.root(&base, num, den)?
        };
        // the unit after the exponent of the outermost power multiplies the whole power
        if self.pow_depth == 0 {
            if let Some((unit, at)) = self.tail_unit.take() {
                let one = self.quantity_of("1", &unit, at)?;
                return self.f.math.mul(&power, &one);
            }
        }
        Ok(power)
    }

    fn atom(&mut self) -> Result<Number> {
        let value = self.value()?;
        self.conversions(value)
    }

    fn value(&mut self) -> Result<Number> {
        let at = self.here();
        match self.peek().cloned() {
            Some(Tok::Num(text)) => {
                self.advance();
                self.f
                    .reg
                    .quantity(&format!("{text} 1"))
                    .map(Number::from)
                    .map_err(|e| match e {
                        Error::Parse { message, .. } => parse_error(
                            self.src,
                            at,
                            &format!("'{text}' is not a number ({message}); check the dots"),
                        ),
                        other => other,
                    })
            }
            Some(Tok::Qty(number, unit)) => {
                self.advance();
                self.quantity_of(&number, &unit, at)
            }
            Some(Tok::Id(name)) => {
                self.advance();
                if self.peek() == Some(&Tok::Op('(')) {
                    return self.call(&name);
                }
                let found = self
                    .f
                    .vars
                    .iter()
                    .find(|(n, _)| *n == name)
                    .map(|(_, q)| q.clone())
                    .ok_or_else(|| {
                        let ambiguous = match self.f.reg.parse(&name) {
                            Err(Error::AmbiguousSymbol { candidates, .. }) => Some(candidates),
                            _ => None,
                        };
                        let message = if let Some(candidates) = ambiguous {
                            format!(
                                "'{name}' is an ambiguous unit symbol ({}) and not a variable \
                                 of this equation (define it with --var {name}=VALUE)",
                                candidates.join(", ")
                            )
                        } else if self.f.reg.parse(&name).is_ok() {
                            format!(
                                "'{name}' is a unit, and a unit needs a number in front \
                                 of it (1 {name})"
                            )
                        } else {
                            format!(
                                "'{name}' is not a variable of this equation (define it with \
                                 --var {name}=VALUE) and not a unit"
                            )
                        };
                        parse_error(self.src, at, &message)
                    })?;
                if !self.used.contains(&name) {
                    self.used.push(name);
                }
                Ok(found)
            }
            Some(Tok::Op('(')) => {
                self.advance();
                self.enter()?;
                let target = self
                    .closing_paren(self.pos)
                    .and_then(|close| self.conversion_after(next(close)));
                let outer = self.sum_target.clone();
                if target.is_some() {
                    self.sum_target = target;
                }
                let inner = self.expr();
                self.sum_target = outer;
                let inner = inner?;
                self.leave();
                if self.eat(')') {
                    Ok(inner)
                } else {
                    Err(parse_error(self.src, self.here(), "')' is expected"))
                }
            }
            _ => Err(parse_error(self.src, at, "a value is expected")),
        }
    }

    /// The quantity `number unit`. A unit that does not exist is most likely a variable that was
    /// not defined: the error says what the text is not, never only "unknown unit".
    fn quantity_of(&self, number: &str, unit: &str, at: usize) -> Result<Number> {
        self.f
            .reg
            .quantity(&format!("{number} {unit}"))
            .map(Number::from)
            .map_err(|e| match e {
                // a name with no close unit is most likely a variable that was not
                // defined: say what it is not, never only "unknown unit"
                Error::UnknownUnit {
                    symbol,
                    suggestions,
                } => {
                    // as written: `r2`, not the `r` the unit parser stripped it to
                    let written = unit
                        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                        .find(|run| run.starts_with(symbol.as_str()))
                        .map_or_else(|| symbol.clone(), str::to_owned);
                    if self.f.vars.iter().any(|(n, _)| *n == written) {
                        // the name is defined: the unit text swallowed it (`2 m/r`)
                        let spaced = if unit.starts_with('(') {
                            format!("{number} * {unit}")
                        } else {
                            format!("{number} {}", unit.replace('/', " / ").replace('*', " * "))
                        };
                        return parse_error(
                            self.src,
                            at,
                            &format!(
                                "'{written}' is a variable, not part of the unit in \
                                         '{number} {unit}': write the operator with spaces, \
                                         as in '{spaced}'"
                            ),
                        );
                    }
                    let did_you_mean = if suggestions.is_empty() {
                        String::new()
                    } else {
                        format!(" (did you mean the unit {}?)", suggestions.join(" or "))
                    };
                    parse_error(
                        self.src,
                        at,
                        &format!(
                            "'{written}' in '{number} {unit}' is not a unit and not a \
                                     variable{did_you_mean}; a variable is defined with \
                                     --var {written}=VALUE"
                        ),
                    )
                }
                // `2 sin(30 deg)`: a function or name after a number is read as a unit
                Error::Parse { ref message, .. }
                    if message.contains("missing operator between units") =>
                {
                    let lower = unit.to_ascii_lowercase();
                    let advice = if lower.contains(".to(") && !unit.contains(".to(") {
                        "the conversion is written .to(UNIT), in lower case".to_owned()
                    } else {
                        let name = unit
                            .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                            .next()
                            .unwrap_or_default();
                        format!(
                            "a function or a name after a number needs an operator: \
                             write {number} * {name}(...)"
                        )
                    };
                    parse_error(self.src, at, &format!("'{number} {unit}': {advice}"))
                }
                // the registry quotes its own text (`..5 1`): quote the equation instead
                Error::Parse { message, .. } => parse_error(
                    self.src,
                    at,
                    &format!("this is not a number with a unit ({message}); check the dots (a conversion is written (3 m).to(UNIT))"),
                ),
                other => other,
            })
    }

    /// `value.to(UNIT)`, repeated: the value in another unit. The unit is written as it is
    /// everywhere else (`K`, `degC`, `kW*h`, `J/(mol*K)`), not as an expression. The dimension
    /// must match, so the user decides what the conversion is and the units are checked
    /// against it.
    fn conversions(&mut self, mut value: Number) -> Result<Number> {
        while self.peek() == Some(&Tok::Op('.')) {
            let named = matches!(self.toks.get(next(self.pos)), Some((_, Tok::Id(n))) if n == "to")
                && matches!(self.toks.get(next(next(self.pos))), Some((_, Tok::Op('('))));
            if !named {
                return Ok(value);
            }
            let at = self.here();
            self.advance(); // the '.'
            self.advance(); // `to`
            self.advance(); // the '('
            let start = self.pos;
            let mut depth = 0_usize;
            while let Some(tok) = self.peek() {
                match tok {
                    Tok::Op('(') => depth = next(depth),
                    Tok::Op(')') if depth == 0 => break,
                    Tok::Op(')') => depth = depth.saturating_sub(1),
                    _ => {}
                }
                self.advance();
            }
            let from = self.toks.get(start).map(|(p, _)| *p);
            let to = self.toks.get(self.pos).map(|(p, _)| *p);
            let unit: String = match (from, to) {
                (Some(from), Some(to)) => {
                    self.norm.get(from..to).unwrap_or_default().iter().collect()
                }
                _ => String::new(),
            };
            if unit.trim().is_empty() {
                return Err(parse_error(
                    self.src,
                    at,
                    "to takes a unit: 20 degC.to(K), (a + b).to(ft)",
                ));
            }
            self.advance(); // the ')'
            value = self.f.math.to_unit(&value, unit.trim())?;
        }
        Ok(value)
    }

    /// `name(argument, ...)`.
    fn call(&mut self, name: &str) -> Result<Number> {
        let Some((_, arity)) = IMPLEMENTED.iter().find(|(n, _)| *n == name) else {
            return Err(Error::Refused {
                reason: format!(
                    "unknown function '{name}' (the functions are {})",
                    function_list()
                ),
                suggestions: implemented_names(),
            });
        };
        let at = self.here();
        self.advance(); // the '('
        self.enter()?;
        let mut args = vec![self.expr()?];
        while self.eat(',') {
            args.push(self.expr()?);
        }
        self.leave();
        if !self.eat(')') {
            return Err(parse_error(self.src, self.here(), "')' is expected"));
        }
        if name == "log" && args.len() == 1 {
            // `log(x)` is the one name that is ambiguous in itself: natural or base 10?
            return Err(Error::Refused {
                reason: "log(x) is ambiguous (natural or base 10?): write ln(x) for the natural \
                         logarithm, lg(x) or log10(x) for base 10, lb(x) or log2(x) for base 2, \
                         or log(x, base)"
                    .to_owned(),
                suggestions: ["ln", "lg", "log10", "lb", "log2", "log"]
                    .map(str::to_owned)
                    .to_vec(),
            });
        }
        let wrong = match arity {
            0 => args.len() < 2,
            n => args.len() != *n,
        };
        if wrong {
            let wanted = if *arity == 0 {
                "two or more".to_owned()
            } else {
                arity.to_string()
            };
            return Err(parse_error(
                self.src,
                at,
                &format!("{name} takes {wanted} argument(s), not {}", args.len()),
            ));
        }
        self.apply(name, &args, at)
    }

    fn apply(&self, name: &str, args: &[Number], at: usize) -> Result<Number> {
        let math = self.f.math;
        let missing = || parse_error(self.src, at, "an argument is expected");
        let one = args.first().ok_or_else(missing)?;
        let two = args.get(1);
        match (name, two) {
            ("sqrt", _) => math.sqrt(one),
            ("cbrt", _) => math.cbrt(one),
            ("abs", _) => math.abs(one),
            ("ln", _) => math.ln(one),
            ("exp", _) => math.exp(one),
            ("log10" | "lg", _) => math.log10(one),
            ("log2" | "lb", _) => math.log2(one),
            ("sin", _) => math.sin(one),
            ("cos", _) => math.cos(one),
            ("tan", _) => math.tan(one),
            ("asin", _) => math.asin(one),
            ("acos", _) => math.acos(one),
            ("atan", _) => math.atan(one),
            ("atan2", Some(x)) => math.atan2(one, x),
            ("sinh", _) => math.sinh(one),
            ("cosh", _) => math.cosh(one),
            ("tanh", _) => math.tanh(one),
            ("asinh", _) => math.asinh(one),
            ("acosh", _) => math.acosh(one),
            ("atanh", _) => math.atanh(one),
            ("hypot", Some(other)) => math.hypot(one, other),
            ("pow", Some(exponent)) => {
                // the same as `x^y`: an exact exponent without a unit
                let (num, den) = self.exponent_parts(exponent, at)?;
                if den == 1 {
                    math.pow(one, num)
                } else {
                    math.root(one, num, den)
                }
            }
            ("floor", _) => math.floor(one),
            ("ceil", _) => math.ceil(one),
            ("round", _) => math.round(one),
            ("log", Some(base)) => math.log(one, base),
            ("min" | "max", _) => {
                let mut acc = one.clone();
                for following in args.iter().skip(1) {
                    acc = if name == "min" {
                        math.min(&acc, following)?
                    } else {
                        math.max(&acc, following)?
                    };
                }
                Ok(acc)
            }
            _ => Err(parse_error(
                self.src,
                at,
                "the function is not available here",
            )),
        }
    }
}
