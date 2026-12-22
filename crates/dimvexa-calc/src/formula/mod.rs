// SPDX-License-Identifier: MIT OR Apache-2.0
//! Equations as text, evaluated with units (ADR-030): `"0.61 * 10 cm2 * sqrt(2 * 50 kPa / 998 kg/m3)"`,
//! or an equation over named values, `"Cd * A * sqrt(2 * dp / rho)"`.
//!
//! ```
//! use dimvexa_calc::Formula;
//!
//! let reg = dimvexa::registry()?;
//!
//! // quantities written in the equation
//! let f = Formula::new(&reg);
//! let m = f.eval("2 kip/ft * (20 ft)^2 / 8")?;
//! assert_eq!(f.f64_in(&m, "kN*m")?, 135.581_794_833_140_04);
//!
//! // or an equation over named values
//! let f = Formula::new(&reg).var("dp", "50 kPa")?.var("rho", "998 kg/m^3")?;
//! let v = f.eval("sqrt(2 * dp / rho)")?;
//! assert!(!v.is_exact()); // an approximate value, shown with ≈ (ADR-029)
//! assert!((f.f64_in(&v, "m/s")? - (100_000.0_f64 / 998.0).sqrt()).abs() < 1e-12);
//! assert!(f.eval("sqrt(4 * dp / dp)")?.is_exact());
//! # Ok::<(), dimvexa_core::Error>(())
//! ```
//!
//! # Grammar
//!
//! * **Numbers** (`2`, `0.5`, `1e-3`), **quantities** (a number and a unit: `10 cm2`,
//!   `998 kg/m3`, `8.314 J/(mol*K)`, `20 degC`), **names** of values given with
//!   [`Formula::var`], the constant `pi`, the SI constants and, with [`Formula::from_loaded`],
//!   the constants of the configs.
//! * `+ - * /`, a unary minus, parentheses, and the power `^` with an exact number without a
//!   unit as exponent, written as a number, a name or an expression: `L^4`, `v^-2`, `x^0.5`,
//!   `R^(2/3)`, `x^n`, `2^(1+1)` (`2^3^2` is `2^(3^2)`). `2 pi`, `2 pi r` and `pi r^2` multiply.
//!   `m²`, `m³`, `s⁻¹`, `·`, `×`, `÷`, `−`, tabs and newlines are read.
//! * The functions `sqrt`, `cbrt`, `abs`, `hypot(x, y)`, `min(x, y, ...)`, `max(x, y, ...)`,
//!   `pow(x, y)` (the same as `x^y`), `floor`, `ceil`, `round` (to a whole number, the unit stays),
//!   `ln`, `exp`, `log10` (`lg`), `log2` (`lb`), `log(x, base)`, `sin`, `cos`, `tan`, `asin`,
//!   `acos`, `atan`, `atan2(y, x)`, `sinh`, `cosh`,
//!   `tanh`, `asinh`, `acosh` and `atanh`.
//!   `log(x)` alone is ambiguous and refused. Any other well-known function (`pow`, `floor`,
//!   `round`) is a `refused` error that says `'floor' is not implemented`, and how to write it
//!   where there is a way (`x^p`); an unknown name says `unknown function`.
//!
//! **A unit is the text that follows a number without a space inside it**: `998 kg/m3` is one
//! quantity, and `50 kPa / 998 kg/m3` is a quotient of two. So write a space on both sides of
//! an operator between quantities, and no space inside a unit (`J/(mol*K)`, not `J / (mol * K)`).
//! A `*` or `/` that is directly followed by a unit symbol belongs to the unit; one followed by
//! a digit does not (`50 kPa/998 kg/m3` is also a quotient).
//!
//! Every step is an operation of [`Math`], so a result is exact whenever the mathematics is exact
//! and an explicitly approximate [`Number`] otherwise (ADR-029). Read it in a unit with
//! [`Formula::f64_in`] or [`Formula::to_unit`]; [`Formula::eval_exact`] refuses an approximate
//! result. The input is bounded (`MAX_EQUATION_CHARS`, `MAX_DEPTH`): hostile text is an error.

mod functions;
mod lexer;
mod parser;

use dimvexa_core::{Error, Quantity, Ratio, Registry, Result, UnitExpr};

use crate::{Math, Number};

use lexer::{Tok, lex, normalise, number_over_quantity};
use parser::Parser;

/// The longest equation accepted, in characters.
pub const MAX_EQUATION_CHARS: usize = 4096;

/// The most names one [`Formula`] binds (besides the built-in constants): binding is linear in their number, and an
/// equation of 4096 characters cannot use more than a few hundred.
pub const MAX_VARS: usize = 512;

/// How deeply parentheses and function calls may nest.
const MAX_DEPTH: usize = 64;

/// The step of [`Formula::calculate`] that failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalcStep {
    /// Reading and evaluating the equation (and describing the result).
    Expression,
    /// The conversion to the unit asked for.
    Unit,
    /// The choice of an SI prefix.
    Prefix,
}

/// A failure of [`Formula::calculate`]: the step, and the error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalcError {
    /// Which step failed.
    pub step: CalcStep,
    /// The error, with its stable code.
    pub error: Error,
}

/// A set of named quantities and an evaluator for equations over them.
#[derive(Debug)]
pub struct Formula<'r> {
    reg: &'r Registry,
    math: Math<'r>,
    vars: Vec<(String, Number)>,
    /// How many of `vars` are built in (`pi` and the SI constants), before any the caller binds.
    builtin: usize,
    /// The names the caller bound, in order.
    given: Vec<String>,
    warnings: Vec<String>,
}

fn parse_error(input: &str, position: usize, message: &str) -> Error {
    Error::Parse {
        input: input.to_owned(),
        position,
        message: message.to_owned(),
    }
}

const fn next(i: usize) -> usize {
    i.saturating_add(1)
}

impl<'r> Formula<'r> {
    /// An evaluator with the built-in names: `pi` and the constants of `dimvexa constants`
    /// (`planck_constant`, `elementary_charge`, `boltzmann_constant`, `avogadro_constant`,
    /// `speed_of_light`, `molar_gas_constant`), each with its unit, exact.
    #[must_use]
    pub fn new(reg: &'r Registry) -> Self {
        let pi = Number::from(Quantity::new(Ratio::PI, UnitExpr::unity()));
        let mut vars = vec![("pi".to_owned(), pi)];
        for def in dimvexa_data::CONSTANTS.iter().filter(|c| c.id != "pi") {
            let bound = def
                .value()
                .and_then(|v| Ok(Quantity::new(v, reg.parse(def.unit)?)));
            if let Ok(q) = bound {
                vars.push((def.id.to_owned(), Number::from(q)));
            }
        }
        Self {
            reg,
            math: Math::new(reg),
            builtin: vars.len(),
            vars,
            given: Vec::new(),
            warnings: Vec::new(),
        }
    }

    /// With `true` a sum with no exact value (`1 + pi`) is `unrepresentable`; by default it is
    /// approximate (`≈`).
    #[must_use]
    pub const fn exact_only(mut self, on: bool) -> Self {
        self.math = self.math.exact_only(on);
        self
    }

    /// An evaluator over the registry of `loaded` (the configs' units and names) whose built-in
    /// names are `pi` and every constant in effect: the built-in ones and those of the configs
    /// (`water_25C`, your own `[[constant]]`), each exact and with its unit. A later config's
    /// constant replaces an earlier one of the same name.
    #[must_use]
    pub fn from_loaded(loaded: &'r dimvexa_config::Loaded) -> Self {
        let mut formula = Self::new(&loaded.reg);
        for c in loaded.constants.iter().filter(|c| c.id != "pi") {
            // `dimvexa_config::load` has checked that every constant's unit exists
            let Ok(unit) = loaded.reg.parse(&c.unit) else {
                continue;
            };
            let number = Number::from(Quantity::new(c.value, unit));
            match formula.vars.iter().position(|(n, _)| *n == c.id) {
                Some(i) => {
                    if let Some(slot) = formula.vars.get_mut(i) {
                        *slot = (c.id.clone(), number);
                    }
                }
                None => formula.vars.push((c.id.clone(), number)),
            }
        }
        formula.builtin = formula.vars.len();
        formula
    }

    /// What the caller should be told about: a name that replaces a built-in constant, or that
    /// is bound twice (the last value is used).
    #[must_use]
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    /// Binds `name` to the quantity written in `quantity` (`"998 kg/m^3"`); a second binding of
    /// the same name replaces the first.
    ///
    /// # Errors
    ///
    /// `invalid_definition` when `name` is not letters, digits and `_` starting with a letter or
    /// `_`, is `pi` (the constant cannot be redefined), or when more than [`MAX_VARS`] names
    /// are bound; the error of [`Registry::quantity`] when the text is not a quantity.
    pub fn var(mut self, name: &str, quantity: &str) -> Result<Self> {
        let mut chars = name.chars();
        let valid = chars.next().is_some_and(|c| c.is_alphabetic() || c == '_')
            && chars.all(|c| c.is_alphanumeric() || c == '_');
        let refuse = |message: &str| Error::InvalidDefinition {
            symbol: name.to_owned(),
            message: message.to_owned(),
        };
        if !valid {
            return Err(refuse(
                "a name is letters, digits and '_' and starts with a letter or '_'",
            ));
        }
        if name == "pi" {
            return Err(refuse("'pi' is the constant and cannot be redefined"));
        }
        let known = self.vars.iter().position(|(n, _)| n == name);
        if known.is_none() && self.vars.len() >= self.builtin.saturating_add(MAX_VARS) {
            return Err(refuse("too many names"));
        }
        let q = Number::from(self.reg.quantity(quantity)?);
        if let Some(i) = known {
            if self.given.iter().any(|n| n == name) {
                self.warnings.push(format!(
                    "the name '{name}' is given twice; the last value is used"
                ));
            } else if i < self.builtin {
                self.warnings.push(format!(
                    "the name '{name}' replaces the constant {name}; \
                     the value you gave is used"
                ));
            }
        }
        if !self.given.iter().any(|n| n == name) {
            self.given.push(name.to_owned());
        }
        match known {
            Some(i) => {
                if let Some(slot) = self.vars.get_mut(i) {
                    *slot = (name.to_owned(), q);
                }
            }
            None => self.vars.push((name.to_owned(), q)),
        }
        Ok(self)
    }

    /// Evaluates `formula`: exact where the mathematics is exact, an approximate [`Number`]
    /// otherwise; the unit is whatever the arithmetic produced.
    ///
    /// # Errors
    ///
    /// `parse_error` for a syntax error or an unknown variable, `unknown_unit` for a unit that
    /// does not exist, `refused` for an unknown or unimplemented function, and the error of the
    /// operation that failed (`dimension_mismatch`, `overflow`, ...). An exact operation that
    /// fails is never answered with an approximate value.
    pub fn eval(&self, formula: &str) -> Result<Number> {
        self.run(formula).map(|(number, _)| number)
    }

    /// Like [`eval`](Self::eval), and every name bound with [`var`](Self::var) must be used by
    /// the equation: a value that nothing reads is most likely a typo in the equation or in the
    /// name (`2 r2` with `r` and `r2` given), so it is an error, never ignored. The built-in
    /// constants need not be used.
    ///
    /// # Errors
    ///
    /// The errors of [`eval`](Self::eval), and `invalid_definition` naming the first unused
    /// variable.
    pub fn eval_strict(&self, formula: &str) -> Result<Number> {
        let (number, used) = self.run(formula)?;
        self.given
            .iter()
            .find(|name| !used.contains(name))
            .map_or(Ok(number), |name| {
                Err(Error::InvalidDefinition {
                    symbol: name.clone(),
                    message: format!(
                        "the variable '{name}' is not used in the equation '{formula}'"
                    ),
                })
            })
    }

    fn run(&self, formula: &str) -> Result<(Number, Vec<String>)> {
        let toks = self.names_after_numbers(formula, lex(formula)?)?;
        let mut p = Parser {
            src: formula,
            toks,
            pos: 0,
            depth: 0,
            f: self,
            used: Vec::new(),
            norm: normalise(formula),
            pow_depth: 0,
            tail_unit: None,
            sum_target: None,
        };
        let q = p.expr()?;
        if p.pos < p.toks.len() {
            let message = match p.toks.get(p.pos) {
                Some((_, Tok::Id(name))) => format!(
                    "unexpected '{name}': two names or values in a row need an operator, \
                     write the product with * between them"
                ),
                _ => "unexpected input".to_owned(),
            };
            return Err(parse_error(formula, p.here(), &message));
        }
        Ok((q, p.used))
    }

    /// What a name written after a number means. `2 r` with a variable `r` that is not a unit is
    /// `2 * r` (the text becomes `(2 * r)`, so `10 m / 2 r` is `10 m / (2 r)`); a name that is
    /// also a unit (`0.5 h` with a variable `h`) is ambiguous, because the reader sees one thing
    /// and the evaluator would take the other, and is refused.
    fn names_after_numbers(&self, src: &str, toks: Vec<(usize, Tok)>) -> Result<Vec<(usize, Tok)>> {
        let mut out: Vec<(usize, Tok)> = Vec::with_capacity(toks.len());
        let mut toks = toks.into_iter().peekable();
        while let Some((at, tok)) = toks.next() {
            let Tok::Qty(number, unit) = &tok else {
                out.push((at, tok));
                continue;
            };
            let mut symbol = String::new();
            let mut leading = true;
            let mut rewrite: Option<String> = None;
            for c in unit.chars().chain(std::iter::once(' ')) {
                if c.is_alphanumeric() || c == '_' {
                    symbol.push(c);
                    continue;
                }
                // `m3` and `m^3` are the unit `m` (a power of it): a name that equals the symbol
                // or the symbol without its trailing digits collides with a real unit
                let bare = symbol
                    .trim_end_matches(|d: char| d.is_ascii_digit())
                    .to_owned();
                let usable = |n: &&String| *n != "pi" && !n.is_empty();
                let named = |text: &str| {
                    self.vars
                        .iter()
                        .map(|(n, _)| n)
                        .filter(usable)
                        .find(|n| n.as_str() == text)
                };
                // an ambiguous symbol (`ton`, `cal`) is a unit name too: a variable may not take it
                let unit_name = |t: &str| {
                    matches!(
                        self.reg.parse(t),
                        Ok(_) | Err(Error::AmbiguousSymbol { .. })
                    )
                };
                if unit_name(&symbol) || unit_name(&bare) {
                    if let Some(name) = named(&symbol).or_else(|| named(&bare)) {
                        return Err(Error::InvalidDefinition {
                            symbol: name.clone(),
                            message: format!(
                                "the name '{name}' is also a unit in '{number} {unit}' of the \
                                 equation: rename the variable"
                            ),
                        });
                    }
                } else if leading && named(&symbol).is_some() {
                    // the whole symbol is a variable that is not a unit: `2 r`, `2 r2` and
                    // `2 r^2` are the number times the variable (`r2` is a name, not `r^2`)
                    rewrite = Some(unit.clone());
                }
                leading = false;
                symbol.clear();
            }
            // a temperature point (`degC`) is never moved to the result: `40/2 degC.to(K)` would
            // convert the `1 degC` alone; it divides by the point and is refused as ambiguous
            let point = self.reg.parse(unit).is_ok_and(|u| !u.offset().is_zero());
            if rewrite.is_none() && !point && number_over_quantity(&mut out, (number, unit), at) {
                continue;
            }
            match rewrite {
                Some(_) if matches!(out.last(), Some((_, Tok::Op('/')))) => {
                    // `a / 2 r` is (a / 2) * r or a / (2 * r)
                    return Err(parse_error(
                        src,
                        at,
                        &format!(
                            "a division followed by '{number} {unit}' can be read (a / {number}) \
                             * {unit} or a / ({number} * {unit}): write the parentheses, \
                             a / ({number} {unit}) or (a / {number}) * {unit}"
                        ),
                    ));
                }
                Some(_) if matches!(out.last(), Some((_, Tok::Op('^')))) => {
                    // `x^2 n` would read `2 n` as the exponent, and `x^2 * n` is what is meant
                    return Err(parse_error(
                        src,
                        at,
                        &format!(
                            "'{number} {unit}' after '^' is ambiguous: write ^{number} * {unit} \
                             for the power times {unit}, or ^({number} {unit}) for the exponent"
                        ),
                    ));
                }
                Some(_) if matches!(toks.peek(), Some((_, Tok::Op('^')))) => {
                    // `2 x ^ 2` would square the product `(2 * x)`, `2 * x ^ 2` is what is meant
                    return Err(parse_error(
                        src,
                        at,
                        &format!(
                            "'{number} {unit}' followed by '^' is ambiguous: write \
                             {number} * {unit}^... for the power times {number}, or \
                             ({number} {unit})^... for the power of the product"
                        ),
                    ));
                }
                Some(text) => {
                    out.push((at, Tok::Op('(')));
                    out.push((at, Tok::Num(number.clone())));
                    out.push((at, Tok::Op('*')));
                    out.extend(lex(&text)?.into_iter().map(|(_, t)| (at, t)));
                    out.push((at, Tok::Op(')')));
                }
                None => out.push((at, tok)),
            }
        }
        Ok(out)
    }

    /// Like [`eval`](Self::eval), but only an exact result is accepted.
    ///
    /// # Errors
    ///
    /// The errors of [`eval`](Self::eval), and `refused` for an approximate result.
    pub fn eval_exact(&self, formula: &str) -> Result<Quantity> {
        match self.eval(formula)? {
            Number::Exact(q) => Ok(q),
            Number::Approx(a) => Err(Error::Refused {
                reason: format!("{formula} is approximate ({a}), not exact"),
                suggestions: Vec::new(),
            }),
        }
    }

    /// `n` in `unit`; an exact number stays exact.
    ///
    /// # Errors
    ///
    /// The error of [`Math::to_unit`].
    pub fn to_unit(&self, n: &Number, unit: &str) -> Result<Number> {
        self.math.to_unit(n, unit)
    }

    /// Evaluates `expression` and describes the result, the whole of what `dimvexa calc` does:
    /// [`eval_strict`](Self::eval_strict), then the conversion to `to` (a unit symbol) or the
    /// SI prefix that suits the number when `autoprefix` is set (the two exclude each other).
    ///
    /// # Errors
    ///
    /// A [`CalcError`] with the step that failed and the errors of `eval_strict`,
    /// [`to_unit`](Self::to_unit) and [`autoprefix`](Self::autoprefix), and `refused` when both
    /// `to` and `autoprefix` are given.
    pub fn calculate(
        &self,
        expression: &str,
        to: Option<&str>,
        autoprefix: bool,
    ) -> std::result::Result<crate::Report, CalcError> {
        self.calculate_in(expression, to, autoprefix, crate::Notation::Plain)
    }

    /// As [`calculate`](Self::calculate) for a result that will be shown in `notation`: with
    /// `autoprefix` and significant digits the prefix is chosen from the rounded number
    /// (`999.9996 m` with 3 digits is `1.00 km`), and `Scientific` then needs no exponent.
    ///
    /// # Errors
    ///
    /// As [`calculate`](Self::calculate).
    pub fn calculate_in(
        &self,
        expression: &str,
        to: Option<&str>,
        autoprefix: bool,
        notation: crate::Notation,
    ) -> std::result::Result<crate::Report, CalcError> {
        let at = |step: CalcStep| move |error: Error| CalcError { step, error };
        let to = to.map(str::trim).filter(|u| !u.is_empty());
        if autoprefix && to.is_some() {
            return Err(CalcError {
                step: CalcStep::Prefix,
                error: Error::Refused {
                    reason: "autoprefix chooses the unit, so it cannot be used with a target unit"
                        .to_owned(),
                    suggestions: Vec::new(),
                },
            });
        }
        let mut number = self
            .eval_strict(expression)
            .map_err(at(CalcStep::Expression))?;
        if let Some(unit) = to {
            number = self.to_unit(&number, unit).map_err(at(CalcStep::Unit))?;
        } else if autoprefix {
            let digits = match notation {
                crate::Notation::Scientific(d) => d,
                crate::Notation::Plain => None,
            };
            number = self
                .math
                .autoprefix_in(&number, digits)
                .map_err(at(CalcStep::Prefix))?;
        }
        let report = crate::Report::new(&number).map_err(at(CalcStep::Expression))?;
        Ok(
            match self.math.prefix_power(&number).filter(|_| autoprefix) {
                Some(power) => report.with_prefix(power),
                None => report,
            },
        )
    }

    /// `n` with the SI prefix that puts its number between 1 and 1000 (`1500 m` is `1.5 km`).
    ///
    /// # Errors
    ///
    /// The error of [`Math::autoprefix`].
    pub fn autoprefix(&self, n: &Number) -> Result<Number> {
        self.math.autoprefix(n)
    }

    /// The value of `n` in `unit`, rounded once (exact) or converted exactly (approximate).
    ///
    /// # Errors
    ///
    /// The error of [`Math::to_f64_in`].
    pub fn f64_in(&self, n: &Number, unit: &str) -> Result<f64> {
        self.math.to_f64_in(n, unit)
    }
}
