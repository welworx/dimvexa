// SPDX-License-Identifier: MIT OR Apache-2.0
//! Generates one enum per unit group from the compiled unit table (ADR-032).
//!
//! The table in `dimvexa-data` is the only source of truth: a unit added there becomes a new
//! variant without a code change. The build fails, with the unit named, when a table unit has
//! a dimension that no group below covers, when two units of one group give the same variant
//! name, or when an excluded id is not in the table.

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::PathBuf;

use dimvexa_core::UnitDef;
use dimvexa_data::UNITS;

/// `(type name, group name, dimension [kg, m, s, A, K, mol, cd], temperature difference)`.
/// The group names are the ones of `dimvexa units --groups`; a test in `dimvexa-cli` compares
/// them. Temperature points and differences share one dimension and are two types (ADR-032).
type Group = (&'static str, &'static str, [i8; 7], bool);

const GROUPS: &[Group] = &[
    ("Length", "length", [0, 1, 0, 0, 0, 0, 0], false),
    ("Mass", "mass", [1, 0, 0, 0, 0, 0, 0], false),
    ("Time", "time", [0, 0, 1, 0, 0, 0, 0], false),
    (
        "ElectricCurrent",
        "electric_current",
        [0, 0, 0, 1, 0, 0, 0],
        false,
    ),
    ("Temperature", "temperature", [0, 0, 0, 0, 1, 0, 0], false),
    (
        "TemperatureDifference",
        "temperature_difference",
        [0, 0, 0, 0, 1, 0, 0],
        true,
    ),
    (
        "AmountOfSubstance",
        "amount_of_substance",
        [0, 0, 0, 0, 0, 1, 0],
        false,
    ),
    (
        "LuminousIntensity",
        "luminous_intensity",
        [0, 0, 0, 0, 0, 0, 1],
        false,
    ),
    (
        "Dimensionless",
        "dimensionless",
        [0, 0, 0, 0, 0, 0, 0],
        false,
    ),
    ("Illuminance", "illuminance", [0, -2, 0, 0, 0, 0, 1], false),
    (
        "CatalyticActivity",
        "catalytic_activity",
        [0, 0, -1, 0, 0, 1, 0],
        false,
    ),
    (
        "AbsorbedDose",
        "absorbed_dose",
        [0, 2, -2, 0, 0, 0, 0],
        false,
    ),
    ("Area", "area", [0, 2, 0, 0, 0, 0, 0], false),
    ("Volume", "volume", [0, 3, 0, 0, 0, 0, 0], false),
    ("Speed", "speed", [0, 1, -1, 0, 0, 0, 0], false),
    (
        "Acceleration",
        "acceleration",
        [0, 1, -2, 0, 0, 0, 0],
        false,
    ),
    ("Frequency", "frequency", [0, 0, -1, 0, 0, 0, 0], false),
    ("Force", "force", [1, 1, -2, 0, 0, 0, 0], false),
    ("Pressure", "pressure", [1, -1, -2, 0, 0, 0, 0], false),
    (
        "DynamicViscosity",
        "dynamic_viscosity",
        [1, -1, -1, 0, 0, 0, 0],
        false,
    ),
    (
        "KinematicViscosity",
        "kinematic_viscosity",
        [0, 2, -1, 0, 0, 0, 0],
        false,
    ),
    ("Energy", "energy", [1, 2, -2, 0, 0, 0, 0], false),
    ("Power", "power", [1, 2, -3, 0, 0, 0, 0], false),
    (
        "ElectricCharge",
        "electric_charge",
        [0, 0, 1, 1, 0, 0, 0],
        false,
    ),
    ("Voltage", "voltage", [1, 2, -3, -1, 0, 0, 0], false),
    ("Resistance", "resistance", [1, 2, -3, -2, 0, 0, 0], false),
    ("Capacitance", "capacitance", [-1, -2, 4, 2, 0, 0, 0], false),
    ("Conductance", "conductance", [-1, -2, 3, 2, 0, 0, 0], false),
    (
        "MagneticFlux",
        "magnetic_flux",
        [1, 2, -2, -1, 0, 0, 0],
        false,
    ),
    (
        "MagneticFluxDensity",
        "magnetic_flux_density",
        [1, 0, -2, -1, 0, 0, 0],
        false,
    ),
    ("Inductance", "inductance", [1, 2, -2, -2, 0, 0, 0], false),
];

/// Table units that get no variant, with the reason. Recorded in `docs/known-limitations.md`.
const EXCLUDED: &[(&str, &str)] = &[(
    "ton_refrigeration",
    "KL-37: a power, but easily read as a mass ton, and not needed (ADR-032, decision 6)",
)];

/// The variant name of a unit id: `cal_th` is `CalTh`, `degC` is `DegC`.
fn variant(id: &str) -> Result<String, String> {
    // ids that are not a word: the percent sign (ADR-033)
    if id == "%" {
        return Ok("Percent".to_string());
    }
    let mut out = String::new();
    for part in id.split('_').filter(|p| !p.is_empty()) {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.extend(first.to_uppercase());
            out.push_str(chars.as_str());
        }
    }
    let ok = out.chars().all(|c| c.is_ascii_alphanumeric())
        && out.chars().next().is_some_and(|c| c.is_ascii_uppercase());
    if ok {
        Ok(out)
    } else {
        Err(format!(
            "unit id '{id}' does not give a valid variant name ('{out}')"
        ))
    }
}

fn mode(name: &str) -> Result<&'static str, String> {
    match name {
        "none" => Ok("None"),
        "si" => Ok("Si"),
        "si_binary" => Ok("SiAndBinary"),
        other => Err(format!("unknown prefix mode '{other}'")),
    }
}

/// One `match self` method that returns a string of the unit.
fn text_method(
    code: &mut String,
    name: &str,
    names: &[(String, &UnitDef)],
    pick: fn(&UnitDef) -> &str,
) {
    let _ = writeln!(
        code,
        "    fn {name}(self) -> &'static str {{\n        match self {{"
    );
    for (v, u) in names {
        let _ = writeln!(code, "            Self::{v} => {:?},", pick(u));
    }
    let _ = writeln!(code, "        }}\n    }}");
}

/// The enum, its `UnitType` impl and the `unit_methods!` call for one group.
fn group_code(
    code: &mut String,
    type_name: &str,
    group: &str,
    names: &[(String, &UnitDef)],
) -> Result<(), String> {
    let pretty = group.replace('_', " ");
    let doc = format!(
        "A unit of {pretty}: one variant per unit of the group in the unit table. \
         A prefix is not a variant; see [`Prefixed`]."
    );
    let _ = writeln!(
        code,
        "#[doc = {doc:?}]\n#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]\n\
         #[non_exhaustive]\npub enum {type_name} {{"
    );
    for (v, u) in names {
        let _ = writeln!(
            code,
            "    #[doc = {:?}]\n    {v},",
            format!("{} (id `{}`).", u.name, u.id)
        );
    }
    let _ = writeln!(code, "}}\n\nimpl UnitType for {type_name} {{");
    let _ = writeln!(code, "    const GROUP: &'static str = {group:?};");
    let all: Vec<String> = names.iter().map(|(v, _)| format!("Self::{v}")).collect();
    let _ = writeln!(
        code,
        "    const ALL: &'static [Self] = &[{}];",
        all.join(", ")
    );
    text_method(code, "id", names, |u| u.id);
    text_method(code, "symbol", names, |u| u.symbol);
    text_method(code, "name", names, |u| u.name);
    let _ = writeln!(
        code,
        "    fn prefix_mode(self) -> PrefixMode {{\n        match self {{"
    );
    for (v, u) in names {
        let _ = writeln!(
            code,
            "            Self::{v} => PrefixMode::{},",
            mode(u.prefixes.name())?
        );
    }
    let _ = writeln!(code, "        }}\n    }}");
    let _ = writeln!(
        code,
        "    fn from_id(id: &str) -> Option<Self> {{\n        match id {{"
    );
    for (v, u) in names {
        let _ = writeln!(code, "            {:?} => Some(Self::{v}),", u.id);
    }
    let _ = writeln!(code, "            _ => None,\n        }}\n    }}\n}}\n");
    let _ = writeln!(code, "unit_methods!({type_name});\n");
    Ok(())
}

fn is_difference(u: &UnitDef) -> bool {
    u.kind.name() == "temperature_difference"
}

fn group_of(u: &UnitDef) -> Option<usize> {
    GROUPS
        .iter()
        .position(|(_, _, dim, diff)| *dim == u.dim && *diff == is_difference(u))
}

fn is_excluded(id: &str) -> bool {
    EXCLUDED.iter().any(|(e, _)| *e == id)
}

/// The checks that make the build fail loudly (see the module documentation).
fn check_table() -> Result<(), String> {
    for (id, _) in EXCLUDED {
        if !UNITS.iter().any(|u| u.id == *id) {
            return Err(format!("excluded id '{id}' is not in the unit table"));
        }
    }
    for u in UNITS.iter().filter(|u| !is_excluded(u.id)) {
        if group_of(u).is_none() {
            return Err(format!(
                "unit '{}' has a dimension {:?} that no group of build.rs covers: add a group \
                 (and a decision in ADR-032) or exclude the unit",
                u.id, u.dim
            ));
        }
    }
    Ok(())
}

fn generate() -> Result<String, String> {
    check_table()?;
    let mut code = String::new();
    let mut infos = String::new();
    for (index, (type_name, group, _, _)) in GROUPS.iter().enumerate() {
        let mut names: Vec<(String, &UnitDef)> = Vec::new();
        for u in UNITS
            .iter()
            .filter(|u| !is_excluded(u.id) && group_of(u) == Some(index))
        {
            let v = variant(u.id)?;
            if names.iter().any(|(n, _)| *n == v) {
                return Err(format!(
                    "two units of group {group} give the variant name {v}"
                ));
            }
            names.push((v, u));
        }
        group_code(&mut code, type_name, group, &names)?;
        let ids: Vec<String> = names.iter().map(|(_, u)| format!("{:?}", u.id)).collect();
        let _ = writeln!(
            infos,
            "    GroupInfo {{ group: {group:?}, type_name: {type_name:?}, ids: &[{}] }},",
            ids.join(", ")
        );
    }
    let _ = writeln!(
        code,
        "/// Every group, with the ids of its units, in table order.\n\
         pub const GROUPS: &[GroupInfo] = &[\n{infos}];\n"
    );
    let ids: Vec<String> = EXCLUDED.iter().map(|(id, _)| format!("{id:?}")).collect();
    let _ = writeln!(
        code,
        "/// The table units that have no variant (ADR-032, decision 6).\n\
         pub const EXCLUDED: &[&str] = &[{}];",
        ids.join(", ")
    );
    Ok(code)
}

fn main() -> std::process::ExitCode {
    let _ = writeln!(std::io::stdout(), "cargo:rerun-if-changed=build.rs");
    match generate() {
        Ok(code) => {
            let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap_or_default());
            if let Err(e) = std::fs::write(out.join("units_generated.rs"), code) {
                let _ = writeln!(std::io::stderr(), "cannot write the generated enums: {e}");
                return std::process::ExitCode::FAILURE;
            }
            std::process::ExitCode::SUCCESS
        }
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "error: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}
