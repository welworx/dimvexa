// SPDX-License-Identifier: MIT OR Apache-2.0
//! Names that are refused on purpose, with the reason (ADR-021 gas volumes, ADR-023 gauge pressure).

use crate::error::Error;
use crate::prefix::all_prefixes;
use crate::registry::Registry;

/// Gas volumes at stated reference conditions (normal, standard, ...). They are not units of
/// this library (ADR-021): relating them to an actual volume, to another reference state or to
/// a mass or an amount needs an equation of state or a gas model (ADR-001).
const OUT_OF_SCOPE_GAS_VOLUMES: [&str; 17] = [
    "Nm3", "Nm\u{b3}", "Sm3", "Sm\u{b3}", "scf", "Mscf", "MMscf", "Bscf", "Tscf", "scfd", "scfm",
    "scfh", "Mscfd", "MMscfd", "MMSCFD", "NM3", "SCF",
];

/// Gauge pressure units, with or without an SI prefix (`psig`, `barg`, `kPag`). They are not
/// units of this library (ADR-023): a gauge reading is measured from an ambient pressure that
/// only the caller knows.
const OUT_OF_SCOPE_GAUGE_PRESSURES: [&str; 3] = ["psig", "barg", "Pag"];

fn is_gauge_pressure_name(symbol: &str) -> bool {
    OUT_OF_SCOPE_GAUGE_PRESSURES
        .iter()
        .any(|g| symbol == *g || all_prefixes().any(|p| symbol.strip_prefix(p.symbol) == Some(*g)))
}

impl Registry {
    /// The error for a name that is not implemented on purpose (ADR-021, ADR-023), and why.
    pub(crate) fn out_of_scope(symbol: &str) -> Option<Error> {
        if is_gauge_pressure_name(symbol) {
            return Some(Error::Refused {
                reason: format!(
                    "'{symbol}' is not implemented: a gauge pressure is measured from the ambient \
                     pressure, which varies with altitude and weather, so it cannot become an \
                     absolute pressure without a number only you know (ADR-023). Define your own \
                     gauge unit with an offset in a config (examples/configs/ambient.toml), then \
                     convert it to bar, psi or Pa"
                ),
                suggestions: Vec::new(),
            });
        }
        if !OUT_OF_SCOPE_GAS_VOLUMES.contains(&symbol) {
            return None;
        }
        Some(Error::Refused {
            reason: format!(
                "'{symbol}' is not implemented: it is a gas volume at stated reference conditions, \
                 and relating it to an actual volume, to another reference state or to a mass or \
                 an amount of gas needs an equation of state or a gas model, which dimvexa does not \
                 include and will not (ADR-001, ADR-021). Do that step in an engineering tool with \
                 your own gas model and conditions, then convert the resulting actual volume here \
                 (m3, L, ft3, ...)"
            ),
            suggestions: Vec::new(),
        })
    }
}
