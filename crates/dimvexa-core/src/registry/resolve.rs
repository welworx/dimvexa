// SPDX-License-Identifier: MIT OR Apache-2.0
//! Reading names and expressions: prefixes, compounds and the errors for what does not resolve.

use super::{Registry, kinds_compatible};
use crate::dim::Dim;
use crate::error::{Error, Result};
use crate::expr::Expr;
use crate::kind::{Kind, Status};
use crate::prefix::{Prefix, PrefixFamily, all_prefixes};
use crate::ratio::Ratio;
use crate::unit::{Unit, UnitExpr};

const PREFIX_SOURCE: &str =
    "SI Brochure, 9th ed. (2019), SI prefixes; IEC 80000-13 (binary prefixes)";

/// How many units [`Registry::parse_as`] names in the error for a wrong dimension.
const SUGGESTION_LIMIT: usize = 8;

impl Registry {
    fn unit_expr(&self, text: &str, unit: &Unit, prefix: Option<Prefix>) -> Result<UnitExpr> {
        let (factor, mut sources) = match prefix {
            Some(p) => (
                // A unit that keeps a power of ten in its exponent (`eV`, `Da`, ADR-018) keeps a
                // decimal prefix there too, so `TeV.TeV` does not grow the fraction and overflow.
                // Every other unit multiplies the prefix into the fraction as before.
                if p.family == PrefixFamily::Si && unit.factor().ten_exp() != 0 {
                    unit.factor()
                        .checked_mul(Ratio::ONE.with_exponents(p.exp, 0))?
                } else {
                    unit.factor().checked_mul(p.factor()?)?
                },
                vec![PREFIX_SOURCE.to_string()],
            ),
            None => (unit.factor(), Vec::new()),
        };
        if !unit.source().is_empty() {
            sources.insert(0, unit.source().to_string());
        }
        let difference = self.difference_of(unit, prefix.is_none());
        Ok(UnitExpr::from_parts(
            Expr::Unit(text.to_string()),
            unit.dim(),
            unit.kind(),
            factor,
            unit.offset(),
            unit.exactness(),
            sources,
        )
        .with_difference(difference))
    }

    fn suggestions(&self, symbol: &str) -> Vec<String> {
        let mut out: Vec<String> = self
            .lowered
            .get(&symbol.to_lowercase())
            .map(|names| {
                names
                    .iter()
                    .filter(|n| n.as_str() != symbol)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        out.sort();
        out.dedup();
        out.truncate(5);
        out
    }

    /// Splits a prefixed single unit such as `km` into its prefix and table unit.
    ///
    /// Returns `None` for a table symbol or alias (`m`), for a name that is declared ambiguous
    /// or that more than one prefix and unit pair could spell, and for anything that is not a
    /// prefixed table unit. It never guesses: it agrees with
    /// [`resolve_symbol`](Self::resolve_symbol).
    ///
    /// # Examples
    ///
    /// ```
    /// use dimvexa_core::{Registry, Unit, Dim, Ratio, PrefixMode};
    /// let mut reg = Registry::new();
    /// let metre = Unit::linear("m", Dim::new([0, 1, 0, 0, 0, 0, 0]), Ratio::ONE)?
    ///     .with_prefixes(PrefixMode::Si);
    /// reg.register(metre)?;
    /// let (p, u) = reg.split_prefixed("km").unwrap();
    /// assert_eq!((p.symbol, u.id()), ("k", "m"));
    /// assert!(reg.split_prefixed("m").is_none());
    /// # Ok::<(), dimvexa_core::Error>(())
    /// ```
    #[must_use]
    pub fn split_prefixed(&self, symbol: &str) -> Option<(Prefix, &Unit)> {
        if self.ambiguous.contains_key(symbol) || self.get(symbol).is_some() {
            return None;
        }
        self.resolve_symbol(symbol).ok()?;
        let mut hits = all_prefixes().filter_map(|p| {
            let rest = symbol.strip_prefix(p.symbol).filter(|r| !r.is_empty())?;
            if self.ambiguous.contains_key(rest) {
                return None;
            }
            let unit = self.get(rest).filter(|u| u.prefixes().accepts(p.family))?;
            Some((p, unit))
        });
        let first = hits.next()?;
        hits.next().is_none().then_some(first)
    }

    /// Resolves one symbol (with optional prefix) to a unit expression.
    ///
    /// # Errors
    ///
    /// [`Error::AmbiguousSymbol`] or [`Error::UnknownUnit`]; [`Error::Overflow`] if a prefix
    /// factor does not fit.
    pub fn resolve_symbol(&self, symbol: &str) -> Result<UnitExpr> {
        if let Some(c) = self.ambiguous.get(symbol) {
            return Err(Error::AmbiguousSymbol {
                symbol: symbol.to_string(),
                candidates: c.clone(),
            });
        }
        if let Some(unit) = self.get(symbol) {
            return self.unit_expr(symbol, unit, None);
        }
        let mut hits: Vec<(Prefix, &Unit)> = Vec::new();
        let mut ambiguous_rest: Vec<(Prefix, &Vec<String>)> = Vec::new();
        for p in all_prefixes() {
            let Some(rest) = symbol.strip_prefix(p.symbol).filter(|r| !r.is_empty()) else {
                continue;
            };
            if let Some(c) = self.ambiguous.get(rest) {
                ambiguous_rest.push((p, c));
            }
            if let Some(unit) = self.get(rest).filter(|u| u.prefixes().accepts(p.family)) {
                hits.push((p, unit));
            }
        }
        // A prefix on an ambiguous name stays ambiguous even when another reading exists, so a
        // later alias cannot turn `Miton` (mega + the ambiguous `ton`) into a quiet mega-`iton`.
        if let (false, Some((p, cands))) = (hits.is_empty(), ambiguous_rest.first()) {
            return Err(Error::AmbiguousSymbol {
                symbol: symbol.to_string(),
                candidates: cands.iter().map(|c| format!("{}{c}", p.symbol)).collect(),
            });
        }
        match hits.as_slice() {
            [(p, unit)] => self.unit_expr(symbol, unit, Some(*p)),
            [] => {
                if let Some((p, cands)) = ambiguous_rest.first() {
                    return Err(Error::AmbiguousSymbol {
                        symbol: symbol.to_string(),
                        candidates: cands.iter().map(|c| format!("{}{c}", p.symbol)).collect(),
                    });
                }
                if let Some(e) = Self::out_of_scope(symbol) {
                    return Err(e);
                }
                Err(Error::UnknownUnit {
                    symbol: symbol.to_string(),
                    suggestions: self.suggestions(symbol),
                })
            }
            many => Err(Error::AmbiguousSymbol {
                symbol: symbol.to_string(),
                candidates: many
                    .iter()
                    .map(|(p, u)| format!("{} + {}", p.symbol, u.id()))
                    .collect(),
            }),
        }
    }

    /// Resolves a parsed expression, composing all exact factors once.
    ///
    /// # Errors
    ///
    /// Any error of [`resolve_symbol`](Self::resolve_symbol), [`UnitExpr::mul`],
    /// [`UnitExpr::div`] or [`UnitExpr::pow`].
    pub fn resolve(&self, expr: &Expr) -> Result<UnitExpr> {
        match expr {
            Expr::One => Ok(UnitExpr::unity()),
            Expr::Unit(s) => self.resolve_symbol(s),
            Expr::Mul(a, b) => self.resolve_factor(a)?.mul(&self.resolve_factor(b)?),
            Expr::Div(a, b) => self.resolve_factor(a)?.div(&self.resolve_factor(b)?),
            Expr::Pow(a, n) => {
                // `Nm3` lexes as `Nm` to the power 3: say what it is, not "unknown unit Nm".
                if let Expr::Unit(s) = &**a {
                    let joined = format!("{s}{n}");
                    if self.get(&joined).is_none() && self.resolve_symbol(s).is_err() {
                        if let Some(e) = Self::out_of_scope(&joined) {
                            return Err(e);
                        }
                    }
                }
                if *n == 1 {
                    self.resolve(a)?.pow(*n)
                } else {
                    self.resolve_factor(a)?.pow(*n)
                }
            }
        }
    }

    /// A unit inside a compound unit (`kJ/(kg*degC)`). A temperature scale there is the interval
    /// of its degree, the way an engineer reads a specific heat per degree Celsius: `degC` is
    /// `delta_degC` (the same size as a kelvin). A unit with an offset that has no difference unit
    /// (a gauge scale of a config) stays refused.
    fn resolve_factor(&self, expr: &Expr) -> Result<UnitExpr> {
        let unit = self.resolve(expr)?;
        if !unit.offset().is_zero() {
            if let Some(difference) = unit.difference_symbol() {
                return self.resolve_symbol(difference);
            }
        }
        Ok(unit)
    }

    /// Parses and resolves a unit expression such as `km/h` or `kg*m/s2`.
    ///
    /// # Errors
    ///
    /// Parse errors from [`Expr::parse`] and resolution errors from
    /// [`resolve`](Self::resolve).
    pub fn parse(&self, input: &str) -> Result<UnitExpr> {
        self.resolve(&Expr::parse(input)?)
    }

    /// Parses a unit expression that must have the dimension `dim` and the kind `kind`, for
    /// example the unit of a field that is a power (`kg*m^2/s^3`, `W`, `kW`, `GJ/h`).
    ///
    /// A wrong dimension is [`Error::UnexpectedDimension`] and names the expected dimension,
    /// the dimension found and up to eight table units that fit (from
    /// [`units_of`](Self::units_of), unprefixed). The right dimension with another kind (a
    /// temperature difference where a point is required) is [`Error::KindMismatch`]. As in a
    /// conversion, an angle or a cycle unit also fits a plain place (`Hz` where `1/s` is
    /// required) and the other way round, but an angle never fits a cycle (ADR-020). The
    /// suggestions are current units only, in table order.
    ///
    /// # Errors
    ///
    /// Parse and resolution errors of [`parse`](Self::parse), [`Error::UnexpectedDimension`],
    /// [`Error::KindMismatch`].
    ///
    /// # Examples
    ///
    /// ```
    /// use dimvexa_core::{Dim, Kind, PrefixMode, Ratio, Registry, Unit};
    /// let mut reg = Registry::new();
    /// reg.register(Unit::linear("m", Dim::M, Ratio::ONE)?.with_prefixes(PrefixMode::Si))?;
    /// reg.register(Unit::linear("g", Dim::KG, Ratio::new(1, 1000)?)?.with_prefixes(PrefixMode::Si))?;
    /// assert!(reg.parse_as("km", Dim::M, Kind::Plain).is_ok());
    /// let e = reg.parse_as("kg", Dim::M, Kind::Plain).unwrap_err();
    /// assert_eq!(e.code(), "unexpected_dimension");
    /// assert_eq!(e.suggestions(), ["m"]);
    /// # Ok::<(), dimvexa_core::Error>(())
    /// ```
    pub fn parse_as(&self, input: &str, dim: Dim, kind: Kind) -> Result<UnitExpr> {
        let unit = self.parse(input)?;
        if unit.dim() != dim {
            let suggestions = self
                .units
                .iter()
                .filter(|u| {
                    u.dim() == dim
                        && u.status() == Status::Current
                        && kinds_compatible(u.kind(), kind)
                })
                .map(|u| u.id().to_string())
                .take(SUGGESTION_LIMIT)
                .collect();
            return Err(Error::UnexpectedDimension {
                input: input.to_string(),
                expected: dim,
                got: unit.dim(),
                suggestions,
            });
        }
        if !kinds_compatible(unit.kind(), kind) {
            // The delta unit only helps when a temperature difference is what is required.
            let suggestions = if kind == Kind::TemperatureDifference {
                unit.difference_symbol()
                    .map(str::to_string)
                    .into_iter()
                    .collect()
            } else {
                Vec::new()
            };
            return Err(Error::KindMismatch {
                from: unit.kind(),
                to: kind,
                operation: "parse_as",
                suggestions,
            });
        }
        Ok(unit)
    }
}
