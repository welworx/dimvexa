// SPDX-License-Identifier: MIT OR Apache-2.0
//! The difference unit that goes with a unit of a scale that has a point and a step: `delta_degC`
//! for `degC`, and the interval unit a config declares for a unit of its own (ADR-036).

use crate::kind::Kind;
use crate::registry::Registry;
use crate::unit::Unit;

impl Registry {
    /// The difference unit of `unit`, if there is one. Only a plain (unprefixed) unit has one.
    ///
    /// An absolute temperature has `delta_<id>` when that is registered, of kind temperature
    /// difference and the same dimension and factor. A unit of your own has the interval unit its
    /// config named with `difference`.
    pub(crate) fn difference_of(&self, unit: &Unit, unprefixed: bool) -> Option<String> {
        if !unprefixed {
            return None;
        }
        if unit.kind() != Kind::AbsoluteTemperature {
            return unit.difference_unit().map(str::to_string);
        }
        self.get(&format!("delta_{}", unit.id()))
            .filter(|d| {
                d.kind() == Kind::TemperatureDifference
                    && d.dim() == unit.dim()
                    && d.factor() == unit.factor()
            })
            .map(|d| d.id().to_string())
    }
}
