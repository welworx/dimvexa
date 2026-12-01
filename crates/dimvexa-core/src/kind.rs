// SPDX-License-Identifier: MIT OR Apache-2.0
//! Quantity kinds, conversion shapes and exactness flags.

use core::fmt;

/// The kind of a quantity on top of its dimension.
///
/// Two units with the same dimension but different kinds (for example `degC` and
/// `delta_degC`) are not interchangeable: a conversion between them is refused with
/// [`Error::KindMismatch`](crate::Error::KindMismatch). A temperature point (`degC`) converts to another point (`K`), and a
/// temperature difference (`delta_degF`) converts to another difference (`delta_K`). dimvexa
/// does not add or subtract quantities (ADR-014), so a kind has no arithmetic.
///
/// # Examples
///
/// ```
/// use dimvexa_core::Kind;
///
/// assert_eq!(Kind::from_name("absolute_temperature"), Some(Kind::AbsoluteTemperature));
/// assert_eq!(Kind::TemperatureDifference.name(), "temperature_difference");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum Kind {
    /// An ordinary quantity without special rules.
    #[default]
    Plain,
    /// A point on a temperature scale (`K`, `degC`, `degF`, `degR`).
    AbsoluteTemperature,
    /// An interval between two temperatures (`delta_K`, `delta_degC`, ...).
    TemperatureDifference,
    /// A plane angle (`rad`, `deg`, `arcmin`, ...). Angle stays dimensionless (ADR-007), but it
    /// does not convert to a cycle count (ADR-020): `rad/s` and `Hz` differ by a factor 2 pi.
    Angle,
    /// A count of cycles (`Hz`). It converts to `1/s` and `Bq`, but not to an angle per time
    /// (ADR-020).
    Cycle,
    /// A mass fraction (`ppmw`, `ppbw`, ...): mass of a component per mass of the mixture. It
    /// converts to a plain number (`ppmw` to `%` or `mg/kg`), but not to another composition
    /// kind: that needs composition data (ADR-001).
    MassFraction,
    /// A volume fraction (`ppmv`, ...): volume of a component per volume of the mixture. See
    /// [`Kind::MassFraction`].
    VolumeFraction,
    /// A mole fraction (`ppmmol`, ...): amount of substance of a component per amount of the
    /// mixture. See [`Kind::MassFraction`].
    MoleFraction,
}

impl Kind {
    /// True for the kinds whose power is tracked through compound units and that convert only
    /// to themselves or to a plain unit: [`Kind::is_angular`] and [`Kind::is_composition`].
    /// An angle and a composition never convert into each other.
    #[must_use]
    pub const fn is_tracked(self) -> bool {
        self.is_angular() || self.is_composition()
    }

    /// True for [`Kind::MassFraction`], [`Kind::VolumeFraction`] and [`Kind::MoleFraction`].
    /// Two different composition kinds never convert into each other (ADR-001), but each one
    /// converts to a plain dimensionless unit (`%`, `1`).
    ///
    /// # Examples
    ///
    /// ```
    /// use dimvexa_core::Kind;
    ///
    /// assert!(Kind::MassFraction.is_composition());
    /// assert!(!Kind::Angle.is_composition());
    /// ```
    #[must_use]
    pub const fn is_composition(self) -> bool {
        matches!(
            self,
            Self::MassFraction | Self::VolumeFraction | Self::MoleFraction
        )
    }

    /// True for [`Kind::Angle`] and [`Kind::Cycle`] (ADR-020). Their power is tracked through
    /// compound units, so `rad/s` is an angle per time and `rad/rad` is
    /// plain, but a unit of this kind still converts to a plain one (`deg` to `1`, `Hz` to `1/s`).
    #[must_use]
    pub const fn is_angular(self) -> bool {
        matches!(self, Self::Angle | Self::Cycle)
    }

    /// The stable lower-case name used in data files and JSON output.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::AbsoluteTemperature => "absolute_temperature",
            Self::TemperatureDifference => "temperature_difference",
            Self::Angle => "angle",
            Self::Cycle => "cycle",
            Self::MassFraction => "mass_fraction",
            Self::VolumeFraction => "volume_fraction",
            Self::MoleFraction => "mole_fraction",
        }
    }

    /// Reads a name produced by [`Kind::name`].
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "plain" => Some(Self::Plain),
            "absolute_temperature" => Some(Self::AbsoluteTemperature),
            "temperature_difference" => Some(Self::TemperatureDifference),
            "angle" => Some(Self::Angle),
            "cycle" => Some(Self::Cycle),
            "mass_fraction" => Some(Self::MassFraction),
            "volume_fraction" => Some(Self::VolumeFraction),
            "mole_fraction" => Some(Self::MoleFraction),
            _ => None,
        }
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// The shape of a conversion from a unit to its SI base: `base = factor * x + offset`.
///
/// M0 supports the two shapes that need no formulas. Logarithmic, reciprocal and formula
/// scales arrive in later milestones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Shape {
    /// `y = a * x`.
    Linear,
    /// `y = a * x + b` with a non-zero offset (temperature scales).
    Affine,
}

impl Shape {
    /// The stable lower-case name used in data files and JSON output.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Linear => "linear",
            Self::Affine => "affine",
        }
    }

    /// Reads a name produced by [`Shape::name`].
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "linear" => Some(Self::Linear),
            "affine" => Some(Self::Affine),
            _ => None,
        }
    }
}

impl fmt::Display for Shape {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Whether a factor is exact by definition or a measured value (ADR-002).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Exactness {
    /// Exact by definition (SI definition, statute, treaty or convention).
    Defined,
    /// A measured value, stored as the exact rational of the published decimal.
    Measured,
}

impl Exactness {
    /// The stable lower-case name used in data files and JSON output.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Defined => "defined",
            Self::Measured => "measured",
        }
    }

    /// Reads a name produced by [`Exactness::name`].
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "defined" => Some(Self::Defined),
            "measured" => Some(Self::Measured),
            _ => None,
        }
    }

    /// The weaker of two flags: `Measured` if either is measured.
    #[must_use]
    pub const fn combine(self, other: Self) -> Self {
        match (self, other) {
            (Self::Defined, Self::Defined) => Self::Defined,
            _ => Self::Measured,
        }
    }
}

/// Whether a unit is in current use or kept for historic data (ADR-026).
///
/// A `Legacy` unit still converts exactly like any other; the flag only tells a reader that the
/// unit is retired or superseded (for example the US survey foot, retired on 2023-01-01).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Status {
    /// In current use.
    Current,
    /// Retired or superseded; kept for historic data.
    Legacy,
}

impl Status {
    /// The stable lower-case name used in data files and JSON output.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Current => "current",
            Self::Legacy => "legacy",
        }
    }

    /// Reads a name produced by [`Status::name`].
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "current" => Some(Self::Current),
            "legacy" => Some(Self::Legacy),
            _ => None,
        }
    }
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl fmt::Display for Exactness {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Kind; 8] = [
        Kind::Plain,
        Kind::AbsoluteTemperature,
        Kind::TemperatureDifference,
        Kind::Angle,
        Kind::Cycle,
        Kind::MassFraction,
        Kind::VolumeFraction,
        Kind::MoleFraction,
    ];

    #[test]
    fn names_round_trip() {
        for k in ALL {
            assert_eq!(Kind::from_name(k.name()), Some(k));
        }
        assert_eq!(Kind::from_name("nope"), None);
        assert_eq!(Shape::from_name("affine"), Some(Shape::Affine));
        assert_eq!(Exactness::from_name("measured"), Some(Exactness::Measured));
    }

    #[test]
    fn exactness_combine() {
        assert_eq!(
            Exactness::Defined.combine(Exactness::Defined),
            Exactness::Defined
        );
        assert_eq!(
            Exactness::Defined.combine(Exactness::Measured),
            Exactness::Measured
        );
    }
}
