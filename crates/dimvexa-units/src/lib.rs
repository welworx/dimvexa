// SPDX-License-Identifier: MIT OR Apache-2.0
//! Typed unit enums for **dimvexa**: [`Power`], [`Energy`], [`Mass`], [`Temperature`] and one
//! enum for every other unit group of the unit table (ADR-032).
//!
//! `Power` is a **unit type**, not a quantity: `Power::W` is the watt, not an amount of watts.
//! The crate path says so: `dimvexa_units::Power`. A type with a value is not part of this
//! crate (ADR-032, decision 9).
//!
//! The enums are generated at build time from the audited table in `dimvexa-data`, one variant
//! per unit, named after the unit id (`cal_th` is [`Energy::CalTh`], `degC` is
//! [`Temperature::DegC`]). The crate holds no factor and no conversion logic of its own: every
//! conversion is the core's, with its documented accuracy (linear at most 1 ulp, affine at
//! most 2 ulp).
//!
//! A prefix is not a variant. `kW` is [`Power::W`] with the SI prefix kilo, through
//! [`Prefixed`]; a unit that takes no prefixes (`Power::HpMech`) refuses one.
//!
//! ```
//! use dimvexa_units::{Energy, Mass, Power, Temperature, find_prefix};
//!
//! let kilo = find_prefix("k").expect("a known prefix");
//!
//! // One kilowatt hour in joules: a prefix on the watt hour.
//! let kwh = Energy::Wh.prefixed(kilo)?;
//! assert_eq!(kwh.convert(Energy::J, 1.0)?, 3_600_000.0);
//!
//! // The mass table is keyed by the gram, so a kilogram is the gram with kilo.
//! let kg = Mass::G.prefixed(kilo)?;
//! assert_eq!(kg.to_string(), "kg");
//! assert!((kg.convert(Mass::Lb, 1.0)? - 2.204_622_621_848_776).abs() < 1e-12);
//!
//! // Temperatures convert as points (offsets apply).
//! assert!((Temperature::DegC.convert(Temperature::K, 25.0)? - 298.15).abs() < 1e-9);
//!
//! // The same spelling parses back; a unit without prefixes refuses one.
//! assert_eq!("kW".parse::<dimvexa_units::Prefixed<Power>>()?, Power::W.prefixed(kilo)?);
//! assert!(Power::HpMech.prefixed(kilo).is_err());
//! # Ok::<(), dimvexa_units::Error>(())
//! ```
//!
//! Failures keep the stable codes of the core ([`Error::code`]): an ambiguous name such as
//! `ton` is `ambiguous_symbol`, a unit of another group is `refused`.
#![forbid(unsafe_code)]
#![doc(
    html_logo_url = "https://raw.githubusercontent.com/welworx/dimvexa/main/docs/brand/icon-256.png",
    html_favicon_url = "https://raw.githubusercontent.com/welworx/dimvexa/main/docs/brand/icon-32.png"
)]

use std::fmt;
use std::str::FromStr;
use std::sync::OnceLock;

pub use dimvexa_core::{Conversion, Error, Prefix, PrefixFamily, PrefixMode, Ratio};
use dimvexa_core::{Registry, all_prefixes};

/// The result type of this crate: the core's [`Error`].
pub type Result<T> = std::result::Result<T, Error>;

/// One unit group: its name, the name of its enum and the ids of its units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct GroupInfo {
    /// The group name, as `dimvexa units --groups` prints it (`power`).
    pub group: &'static str,
    /// The name of the enum (`Power`).
    pub type_name: &'static str,
    /// The ids of the units of the group, in table order.
    pub ids: &'static [&'static str],
}

/// What every unit enum of this crate offers. Implemented by the generated enums only.
pub trait UnitType: Copy + Eq + 'static {
    /// The group name (`power`).
    const GROUP: &'static str;
    /// Every unit of the group, in table order.
    const ALL: &'static [Self];
    /// The ASCII id the parser accepts (`degC`).
    fn id(self) -> &'static str;
    /// The symbol to print (`°C`).
    fn symbol(self) -> &'static str;
    /// The full name (`Degree Celsius`).
    fn name(self) -> &'static str;
    /// Which prefixes the unit takes.
    fn prefix_mode(self) -> PrefixMode;
    /// The unit with this id, if the group has one.
    fn from_id(id: &str) -> Option<Self>;
}

/// The core registry, built once.
fn registry() -> Result<&'static Registry> {
    static REGISTRY: OnceLock<Result<Registry>> = OnceLock::new();
    REGISTRY
        .get_or_init(dimvexa_data::registry)
        .as_ref()
        .map_err(Clone::clone)
}

/// The prefix with this symbol (`k`, `m`, `u`, `Mi`), if there is one.
///
/// ```
/// assert_eq!(dimvexa_units::find_prefix("k").map(|p| p.exp), Some(3));
/// assert!(dimvexa_units::find_prefix("x").is_none());
/// ```
#[must_use]
pub fn find_prefix(symbol: &str) -> Option<Prefix> {
    all_prefixes().find(|p| p.symbol == symbol)
}

/// A unit of one group with an optional prefix: `kW` is `Power::W` with kilo.
///
/// Build one with the `prefixed` method of a unit enum, from a plain unit with `From`, or by
/// parsing a registry spelling (`"kg"`). A prefix is checked: a unit that takes none, or a
/// spelling that the registry would read as another unit, is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Prefixed<T: UnitType> {
    unit: T,
    prefix: Option<Prefix>,
}

impl<T: UnitType> Prefixed<T> {
    /// `unit` with `prefix`.
    ///
    /// # Errors
    ///
    /// [`Error::Refused`] if the unit takes no prefix of that family, or if the spelling
    /// (`prefix` and `unit` together) is also a table unit or can be read in two ways, so the
    /// registry would not read it as this prefix and this unit.
    ///
    /// ```
    /// use dimvexa_units::{Length, Power, Prefixed, find_prefix};
    ///
    /// let kilo = find_prefix("k").expect("a known prefix");
    /// assert_eq!(Prefixed::new(Length::M, kilo)?.to_string(), "km");
    /// assert_eq!(Prefixed::new(Power::HpMech, kilo).unwrap_err().code(), "refused");
    /// # Ok::<(), dimvexa_units::Error>(())
    /// ```
    pub fn new(unit: T, prefix: Prefix) -> Result<Self> {
        let refuse = |why: &str| Error::Refused {
            reason: format!(
                "{} ({}) with the prefix {} ({}): {why}",
                unit.name(),
                unit.id(),
                prefix.name,
                prefix.symbol
            ),
            suggestions: Vec::new(),
        };
        if !unit.prefix_mode().accepts(prefix.family) {
            return Err(refuse("the unit does not take this prefix"));
        }
        let this = Self {
            unit,
            prefix: Some(prefix),
        };
        match registry()?.split_prefixed(&this.spelling()) {
            Some((p, u)) if p == prefix && u.id() == unit.id() => Ok(this),
            _ => Err(refuse(
                "the spelling would not read back as this prefix and unit",
            )),
        }
    }

    /// The unit without its prefix.
    #[must_use]
    pub const fn unit(self) -> T {
        self.unit
    }

    /// The prefix, if there is one.
    #[must_use]
    pub const fn prefix(self) -> Option<Prefix> {
        self.prefix
    }

    /// The registry spelling: the prefix symbol and the unit id (`kW`).
    fn spelling(self) -> String {
        self.prefix.map_or_else(
            || self.unit.id().to_string(),
            |p| format!("{}{}", p.symbol, self.unit.id()),
        )
    }

    /// The core conversion from this unit to `to`.
    ///
    /// # Errors
    ///
    /// The errors of the core registry: [`Error::Overflow`] if a factor does not fit. The
    /// dimension cannot differ, because both sides are units of one group.
    pub fn conversion(self, to: impl Into<Self>) -> Result<Conversion> {
        registry()?.conversion(&self.spelling(), &to.into().spelling())
    }

    /// Converts `value` to the unit `to` with the `f64` fast path.
    ///
    /// # Errors
    ///
    /// See [`conversion`](Self::conversion).
    pub fn convert(self, to: impl Into<Self>, value: f64) -> Result<f64> {
        Ok(self.conversion(to)?.apply(value))
    }

    /// Converts the exact `value` to the unit `to`.
    ///
    /// ```
    /// use dimvexa_units::{Energy, Ratio, find_prefix};
    ///
    /// let kilo = find_prefix("k").expect("a known prefix");
    /// let kwh = Energy::Wh.prefixed(kilo)?;
    /// assert_eq!(kwh.convert_exact(Energy::J, Ratio::ONE)?, Ratio::from_int(3_600_000));
    /// # Ok::<(), dimvexa_units::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// See [`conversion`](Self::conversion); also [`Error::Overflow`] and
    /// [`Error::Unrepresentable`] from the exact arithmetic.
    pub fn convert_exact(self, to: impl Into<Self>, value: Ratio) -> Result<Ratio> {
        self.conversion(to)?.apply_exact(value)
    }
}

impl<T: UnitType> From<T> for Prefixed<T> {
    /// The unit without a prefix.
    fn from(unit: T) -> Self {
        Self { unit, prefix: None }
    }
}

impl<T: UnitType> fmt::Display for Prefixed<T> {
    /// The registry spelling, which [`FromStr`] reads back.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.spelling())
    }
}

/// The error for a name that is a valid unit, but not one of this group.
fn not_in_group<T: UnitType>(text: &str) -> Error {
    Error::Refused {
        reason: format!(
            "'{text}' is not a unit of the group {} in this crate",
            T::GROUP
        ),
        suggestions: Vec::new(),
    }
}

/// Reads a plain unit of the group (no prefix): the registry decides what a name means.
fn parse_unit<T: UnitType>(text: &str) -> Result<T> {
    let reg = registry()?;
    if let Some(unit) = reg.get(text) {
        return T::from_id(unit.id()).ok_or_else(|| not_in_group::<T>(text));
    }
    // An unknown or ambiguous name gets the registry's own error; a prefixed spelling is
    // valid, but belongs to `Prefixed`.
    reg.resolve_symbol(text)?;
    Err(Error::Refused {
        reason: format!("'{text}' has a prefix: parse a `Prefixed` unit instead"),
        suggestions: Vec::new(),
    })
}

impl<T: UnitType> FromStr for Prefixed<T> {
    type Err = Error;

    /// Reads a registry spelling, with or without a prefix (`W`, `kW`, `kg`).
    fn from_str(text: &str) -> Result<Self> {
        let reg = registry()?;
        if reg.get(text).is_some() {
            return Ok(Self {
                unit: parse_unit(text)?,
                prefix: None,
            });
        }
        if let Some((prefix, unit)) = reg.split_prefixed(text) {
            let unit = T::from_id(unit.id()).ok_or_else(|| not_in_group::<T>(text))?;
            return Self::new(unit, prefix);
        }
        reg.resolve_symbol(text)?;
        Err(not_in_group::<T>(text))
    }
}

/// The methods every unit enum has, forwarded from [`UnitType`] so that no import is needed.
macro_rules! unit_methods {
    ($t:ident) => {
        impl $t {
            /// Every unit of the group, in table order.
            pub const ALL: &'static [Self] = <Self as UnitType>::ALL;

            /// The group name (`power`), as `dimvexa units --groups` prints it.
            pub const GROUP: &'static str = <Self as UnitType>::GROUP;

            /// The ASCII id the parser accepts (`degC`).
            #[must_use]
            pub fn id(self) -> &'static str {
                <Self as UnitType>::id(self)
            }

            /// The symbol to print (`°C`).
            #[must_use]
            pub fn symbol(self) -> &'static str {
                <Self as UnitType>::symbol(self)
            }

            /// The full name (`Degree Celsius`).
            #[must_use]
            pub fn name(self) -> &'static str {
                <Self as UnitType>::name(self)
            }

            /// Which prefixes the unit takes.
            #[must_use]
            pub fn prefix_mode(self) -> PrefixMode {
                <Self as UnitType>::prefix_mode(self)
            }

            /// This unit with an SI or binary prefix (`Mass::G` and kilo is `kg`).
            ///
            /// # Errors
            ///
            /// [`Error::Refused`] if the unit takes no such prefix; see [`Prefixed::new`].
            pub fn prefixed(self, prefix: Prefix) -> Result<Prefixed<Self>> {
                Prefixed::new(self, prefix)
            }

            /// The core conversion from this unit to `to`.
            ///
            /// # Errors
            ///
            /// See [`Prefixed::conversion`].
            pub fn conversion(self, to: impl Into<Prefixed<Self>>) -> Result<Conversion> {
                Prefixed::from(self).conversion(to)
            }

            /// Converts `value` to `to` with the `f64` fast path.
            ///
            /// # Errors
            ///
            /// See [`Prefixed::conversion`].
            pub fn convert(self, to: impl Into<Prefixed<Self>>, value: f64) -> Result<f64> {
                Prefixed::from(self).convert(to, value)
            }

            /// Converts the exact `value` to `to`.
            ///
            /// # Errors
            ///
            /// See [`Prefixed::convert_exact`].
            pub fn convert_exact(
                self,
                to: impl Into<Prefixed<Self>>,
                value: Ratio,
            ) -> Result<Ratio> {
                Prefixed::from(self).convert_exact(to, value)
            }
        }

        impl fmt::Display for $t {
            /// The id, which [`FromStr`] reads back.
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(UnitType::id(*self))
            }
        }

        impl FromStr for $t {
            type Err = Error;

            /// Reads a unit id or alias of the group. A name that is ambiguous (`ton`) or
            /// unknown gets the registry's error; a unit of another group, or one the crate
            /// leaves out, is `refused`.
            fn from_str(text: &str) -> Result<Self> {
                parse_unit(text)
            }
        }
    };
}

// The generated code is one enum per group; the table decides its size and the names.
#[allow(
    clippy::too_many_lines,
    clippy::match_same_arms,
    clippy::upper_case_acronyms,
    clippy::enum_variant_names
)]
mod generated {
    use super::{Conversion, Error, parse_unit};
    use super::{GroupInfo, Prefix, PrefixMode, Prefixed, Ratio, Result, UnitType};
    use std::fmt;
    use std::str::FromStr;
    include!(concat!(env!("OUT_DIR"), "/units_generated.rs"));
}

pub use generated::*;
