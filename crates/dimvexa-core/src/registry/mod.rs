// SPDX-License-Identifier: MIT OR Apache-2.0
//! The unit registry: symbol lookup, prefix resolution and expression resolving.

mod quantity;
mod resolve;
#[cfg(test)]
mod tests;

use std::collections::HashMap;

use crate::dim::Dim;
use crate::error::{Error, Result};
use crate::expr::is_valid_symbol;
use crate::kind::Kind;
use crate::prefix::{Prefix, PrefixMode, all_prefixes};
use crate::unit::{AmbiguousDef, Unit, UnitDef};

/// A set of units that can parse and resolve unit expressions and prepare conversions.
///
/// Lookup order for a bare symbol, all case-sensitive:
///
/// 1. symbols declared ambiguous are rejected with their candidates,
/// 2. exact symbol or alias match,
/// 3. one prefix followed by a prefixable unit (`km`, `MWh`); a prefix whose remainder is an
///    ambiguous symbol (`kcal`) is rejected with prefixed candidates.
///
/// Every successful result is the same however often it is requested: the registry holds
/// no cache and no mutable state after loading.
///
/// # Examples
///
/// ```
/// use dimvexa_core::{Dim, PrefixMode, Ratio, Registry, Unit};
///
/// let mut reg = Registry::new();
/// reg.register(Unit::linear("m", Dim::M, Ratio::ONE)?.with_prefixes(PrefixMode::Si))?;
/// reg.register(Unit::linear("s", Dim::S, Ratio::ONE)?)?;
/// reg.register(Unit::linear("h", Dim::S, Ratio::from_int(3600))?)?;
///
/// let c = reg.conversion("km/h", "m/s")?;
/// assert_eq!(c.factor(), Ratio::new(5, 18)?);
/// assert_eq!(c.apply(36.0), 10.0);
/// # Ok::<(), dimvexa_core::Error>(())
/// ```
#[derive(Debug, Clone, Default)]
pub struct Registry {
    units: Vec<Unit>,
    by_symbol: HashMap<String, usize>,
    ambiguous: HashMap<String, Vec<String>>,
    /// Lower-cased name -> original spellings, for case-insensitive suggestions without a scan.
    lowered: HashMap<String, Vec<String>>,
}

/// Whether a unit of kind `have` may stand where kind `want` is required: the same rule as
/// [`Conversion::between`](crate::conversion::Conversion::between) (ADR-020). An angle or a cycle also fits a plain place (`Hz` for
/// `1/s`, `deg` for `1`) and the other way round, but an angle never fits a cycle.
fn kinds_compatible(have: Kind, want: Kind) -> bool {
    have == want
        || (have.is_angular() != want.is_angular() && (have == Kind::Plain || want == Kind::Plain))
}

/// One spelling of a registered unit, from [`Registry::units_of`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitSpelling<'a> {
    /// The text a caller writes: `W`, `kW`.
    pub spelling: String,
    /// The registered unit it reads as.
    pub unit: &'a Unit,
    /// The prefix, `None` for the unit itself.
    pub prefix: Option<Prefix>,
}

impl Registry {
    /// An empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Builds a registry from compiled tables.
    ///
    /// # Errors
    ///
    /// Any [`Error::InvalidDefinition`] or [`Error::DuplicateSymbol`] raised by
    /// [`register`](Self::register) or [`declare_ambiguous`](Self::declare_ambiguous).
    pub fn from_defs(units: &[UnitDef], ambiguous: &[AmbiguousDef]) -> Result<Self> {
        let mut reg = Self::new();
        for a in ambiguous {
            reg.declare_ambiguous(a)?;
        }
        for def in units {
            reg.register(Unit::from_def(def)?)?;
        }
        Ok(reg)
    }

    /// Number of registered units.
    #[must_use]
    pub fn len(&self) -> usize {
        self.units.len()
    }

    /// True if no unit is registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.units.is_empty()
    }

    /// All registered units in registration order.
    #[must_use]
    pub fn units(&self) -> &[Unit] {
        &self.units
    }

    /// The units of a dimension and kind with every spelling that reads back as that unit: the
    /// unit itself (`W`) and each prefixed form its prefix mode allows (`kW`, `MW`, ...), in
    /// registration order, then prefix order. A spelling that the registry would read as another
    /// unit or in two ways is left out, as [`split_prefixed`](Self::split_prefixed) decides.
    ///
    /// # Examples
    ///
    /// ```
    /// use dimvexa_core::{Dim, Kind, PrefixMode, Ratio, Registry, Unit};
    /// let mut reg = Registry::new();
    /// reg.register(Unit::linear("m", Dim::M, Ratio::ONE)?.with_prefixes(PrefixMode::Si))?;
    /// reg.register(Unit::linear("ft", Dim::M, Ratio::new(381, 1250)?)?)?;
    /// let all: Vec<String> = reg.units_of(Dim::M, Kind::Plain).map(|s| s.spelling).collect();
    /// assert!(all.contains(&"km".to_string()) && all.contains(&"ft".to_string()));
    /// assert!(!all.contains(&"kft".to_string()));
    /// # Ok::<(), dimvexa_core::Error>(())
    /// ```
    pub fn units_of(&self, dim: Dim, kind: Kind) -> impl Iterator<Item = UnitSpelling<'_>> + '_ {
        self.units
            .iter()
            .filter(move |u| u.dim() == dim && u.kind() == kind)
            .flat_map(move |unit| {
                let plain = core::iter::once(UnitSpelling {
                    spelling: unit.id().to_string(),
                    unit,
                    prefix: None,
                });
                let prefixed = all_prefixes()
                    .filter(move |p| unit.prefixes().accepts(p.family))
                    .filter_map(move |p| {
                        let spelling = format!("{}{}", p.symbol, unit.id());
                        match self.split_prefixed(&spelling) {
                            Some((q, u)) if q == p && u.id() == unit.id() => Some(UnitSpelling {
                                spelling,
                                unit,
                                prefix: Some(p),
                            }),
                            _ => None,
                        }
                    });
                plain.chain(prefixed)
            })
    }

    /// Whether `name` is free to be given a new meaning (see [`add_alias`](Self::add_alias)):
    /// it is not a symbol or alias, and it is either a bare name declared ambiguous (`ton`) or
    /// plainly unknown. A prefixed form of anything that exists is not free, including a
    /// prefix on an ambiguous name (`kcal`): defining it would silently drop the prefix.
    ///
    /// # Examples
    ///
    /// ```
    /// use dimvexa_core::{Dim, Ratio, Registry, Unit};
    /// let mut reg = Registry::new();
    /// reg.register(Unit::linear("g", Dim::KG, Ratio::new(1, 1000)?)?)?;
    /// assert!(reg.name_is_free("pallet"));
    /// assert!(!reg.name_is_free("g"));
    /// # Ok::<(), dimvexa_core::Error>(())
    /// ```
    #[must_use]
    pub fn name_is_free(&self, name: &str) -> bool {
        if self.by_symbol.contains_key(name) {
            return false;
        }
        // A name that is only "not implemented" (ADR-021) is free for a config to define.
        self.ambiguous.contains_key(name)
            || Self::out_of_scope(name).is_some()
            || matches!(self.resolve_symbol(name), Err(Error::UnknownUnit { .. }))
    }

    /// The first prefixed form of `name` that already means something, if any: with `mode`
    /// accepting `k`, a new `pallet` clashes with an existing `kpallet`. Giving `name` those
    /// prefixes would silently lose the prefixed reading, because an exact symbol always wins.
    ///
    /// # Examples
    ///
    /// ```
    /// use dimvexa_core::{Dim, PrefixMode, Ratio, Registry, Unit};
    /// let mut reg = Registry::new();
    /// reg.register(Unit::linear("kpallet", Dim::KG, Ratio::from_int(7))?)?;
    /// assert_eq!(reg.prefix_clash("pallet", PrefixMode::Si).as_deref(), Some("kpallet"));
    /// assert_eq!(reg.prefix_clash("pallet", PrefixMode::None), None);
    /// # Ok::<(), dimvexa_core::Error>(())
    /// ```
    #[must_use]
    pub fn prefix_clash(&self, name: &str, mode: PrefixMode) -> Option<String> {
        all_prefixes()
            .filter(|p| mode.accepts(p.family))
            .map(|p| format!("{}{name}", p.symbol))
            .find(|c| self.by_symbol.contains_key(c) || self.ambiguous.contains_key(c))
    }

    /// Makes `alias` another name of the registered unit `target`, so prefixes and compound
    /// expressions work with it (`kmt` is `ktonne` once `mt` names the tonne).
    ///
    /// This is the one extension point for callers that bring their own vocabulary (see
    /// ADR-009). It can resolve a name that is declared ambiguous or unknown (`mt`, `ton`);
    /// it can never redefine an existing symbol, alias or prefixed form (`t`, `m`, `km`), nor
    /// a prefix on an ambiguous name (`kcal`, which would silently lose its prefix), and
    /// it carries no factor: the alias means exactly what `target` means.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidDefinition`] if `alias` is malformed or already means a unit, or if
    /// `target` is not a symbol or alias of a registered unit.
    ///
    /// # Examples
    ///
    /// ```
    /// use dimvexa_core::{Dim, Ratio, Registry, Unit};
    /// let mut reg = Registry::new();
    /// reg.register(Unit::linear("kg", Dim::KG, Ratio::ONE)?)?;
    /// reg.register(Unit::linear("t", Dim::KG, Ratio::from_int(1000))?)?;
    /// reg.add_alias("metric_ton", "t")?;
    /// assert_eq!(reg.conversion("metric_ton", "kg")?.factor(), Ratio::from_int(1000));
    /// // An existing symbol cannot be redefined, and the target must exist.
    /// assert_eq!(reg.add_alias("kg", "t").unwrap_err().code(), "invalid_definition");
    /// assert_eq!(reg.add_alias("x", "nope").unwrap_err().code(), "invalid_definition");
    /// # Ok::<(), dimvexa_core::Error>(())
    /// ```
    pub fn add_alias(&mut self, alias: &str, target: &str) -> Result<()> {
        let bad = |symbol: &str, message: String| Error::InvalidDefinition {
            symbol: symbol.to_string(),
            message,
        };
        if !is_valid_symbol(alias) {
            return Err(bad(
                alias,
                format!("'{alias}' is not a well-formed unit name"),
            ));
        }
        if !self.name_is_free(alias) {
            return Err(bad(
                alias,
                format!("'{alias}' already means a unit and cannot be redefined"),
            ));
        }
        let Some(&index) = self.by_symbol.get(target) else {
            return Err(bad(
                alias,
                format!(
                    "'{target}' is not a unit symbol or alias known at this point (a target must be a table unit, a [[unit]], or a name mapped earlier)"
                ),
            ));
        };
        if let Some(clash) = self
            .units
            .get(index)
            .and_then(|u| self.prefix_clash(alias, u.prefixes()))
        {
            return Err(bad(
                alias,
                format!("'{alias}' would hide '{clash}', which already means something else"),
            ));
        }
        self.lowered
            .entry(alias.to_lowercase())
            .or_default()
            .push(alias.to_string());
        self.ambiguous.remove(alias);
        self.by_symbol.insert(alias.to_string(), index);
        Ok(())
    }

    /// Declares a bare symbol as ambiguous.
    ///
    /// # Errors
    ///
    /// [`Error::DuplicateSymbol`] if a unit already uses the symbol,
    /// [`Error::InvalidDefinition`] if the symbol is malformed.
    pub fn declare_ambiguous(&mut self, def: &AmbiguousDef) -> Result<()> {
        if !is_valid_symbol(def.symbol) {
            return Err(Error::InvalidDefinition {
                symbol: def.symbol.to_string(),
                message: "ambiguous symbol is not well-formed".to_string(),
            });
        }
        if self.by_symbol.contains_key(def.symbol) {
            return Err(Error::DuplicateSymbol {
                symbol: def.symbol.to_string(),
            });
        }
        let mut candidates: Vec<String> = def.candidates.iter().map(|c| (*c).to_string()).collect();
        candidates.extend(def.planned.iter().map(|p| format!("{p} (planned)")));
        self.lowered
            .entry(def.symbol.to_lowercase())
            .or_default()
            .push(def.symbol.to_string());
        self.ambiguous.insert(def.symbol.to_string(), candidates);
        Ok(())
    }

    /// Adds a unit.
    ///
    /// # Errors
    ///
    /// [`Error::DuplicateSymbol`] if the symbol or an alias is taken,
    /// [`Error::InvalidDefinition`] if it is declared ambiguous.
    pub fn register(&mut self, unit: Unit) -> Result<()> {
        let names: Vec<&str> = core::iter::once(unit.id())
            .chain(unit.aliases().iter().map(String::as_str))
            .collect();
        for (i, name) in names.iter().enumerate() {
            if self.ambiguous.contains_key(*name) {
                return Err(Error::InvalidDefinition {
                    symbol: (*name).to_string(),
                    message: "this bare symbol is declared ambiguous and cannot name a unit"
                        .to_string(),
                });
            }
            let repeated = names.iter().take(i).any(|n| n == name);
            if repeated || self.by_symbol.contains_key(*name) {
                return Err(Error::DuplicateSymbol {
                    symbol: (*name).to_string(),
                });
            }
        }
        let index = self.units.len();
        for name in names {
            self.by_symbol.insert(name.to_string(), index);
            self.lowered
                .entry(name.to_lowercase())
                .or_default()
                .push(name.to_string());
        }
        self.units.push(unit);
        Ok(())
    }

    /// Looks up a unit by exact symbol or alias (no prefixes, no ambiguity check).
    #[must_use]
    pub fn get(&self, symbol: &str) -> Option<&Unit> {
        self.by_symbol.get(symbol).and_then(|&i| self.units.get(i))
    }
}
