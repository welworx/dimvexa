// SPDX-License-Identifier: MIT OR Apache-2.0
//! `calc`: an equation with units, exact where the mathematics is exact (ADR-030), and its JSON
//! document (`dimvexa.calc/1`).
//!
//! No calculation logic lives here: it builds a [`Formula`] over the registry of the configs in
//! effect, evaluates the expression and describes the result.

use crate::json::{configs_json, f64_text, json_list, json_string, schema_id};
use crate::load::Loaded;
use dimvexa::Error;
use dimvexa_calc::{CalcStep, Formula, Notation, Report};

/// What a calculation was asked to do.
#[derive(Debug, Clone)]
pub struct CalcRequest {
    /// The equation, as typed.
    pub expression: String,
    /// `NAME=VALUE` pairs, in the order given.
    pub vars: Vec<(String, String)>,
    /// The unit the result is shown in; without it the unit the arithmetic gave.
    pub to: Option<String>,
    /// Also keep the exact fraction of an exact result.
    pub exact: bool,
    /// How the number is written.
    pub notation: Notation,
    /// Use the SI prefix that puts the number between 1 and 1000 (`1.5 km`).
    pub autoprefix: bool,
}

/// Where in the request a calculation failed, so a front end can word it with its own option
/// names (`--var dp` on the command line, `vars.dp` in a tool call).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum FailureAt {
    /// The expression itself.
    Expression,
    /// A variable, by name.
    Var(String),
    /// The unit the result was to be shown in.
    To(String),
    /// The automatic SI prefix.
    Autoprefix,
}

/// A failed calculation: the library's error and where it happened.
#[derive(Debug, Clone)]
pub struct Failure {
    /// The error, with its stable code.
    pub error: Error,
    /// Where it happened.
    pub at: FailureAt,
}

/// The result (or the failure) and what to warn about: a name that replaces a constant, or that
/// is given twice.
pub fn evaluate(req: &CalcRequest, loaded: &Loaded) -> (Result<Report, Failure>, Vec<String>) {
    let mut formula = Formula::from_loaded(&loaded.lib).exact_only(req.exact);
    for (name, value) in &req.vars {
        formula = match formula.var(name, value) {
            Ok(f) => f,
            Err(error) => {
                let at = FailureAt::Var(name.clone());
                return (Err(Failure { error, at }), Vec::new());
            }
        };
    }
    let result = formula
        .calculate_in(
            &req.expression,
            req.to.as_deref(),
            req.autoprefix,
            req.notation,
        )
        .map_err(|e| {
            let at = match (e.step, &req.to) {
                (CalcStep::Unit, Some(unit)) => FailureAt::To(unit.clone()),
                (CalcStep::Prefix, _) => FailureAt::Autoprefix,
                _ => FailureAt::Expression,
            };
            Failure { error: e.error, at }
        });
    (result, formula.warnings().to_vec())
}

/// The warnings of a calculation: what the configs replaced, then what the formula noticed (a
/// name that replaces a constant, or is given twice).
#[must_use]
pub fn merged_warnings(loaded: &Loaded, formula: &[String]) -> Vec<String> {
    let mut all = loaded.lib.warnings.clone();
    all.extend(formula.iter().cloned());
    all
}

/// The `dimvexa.calc/1` object of a successful calculation.
#[must_use]
pub fn render_json(req: &CalcRequest, r: &Report, loaded: &Loaded, warnings: &[String]) -> String {
    let variables: Vec<String> = req
        .vars
        .iter()
        .map(|(n, v)| {
            format!(
                "{{\"name\":{},\"value\":{}}}",
                json_string(n),
                json_string(v)
            )
        })
        .collect();
    let dims: Vec<String> = r.dimension.iter().map(ToString::to_string).collect();
    let fraction = r
        .fraction
        .as_deref()
        .map_or_else(|| "null".to_string(), json_string);
    format!(
        "{{\"schema\":{},\"ok\":true,\"expression\":{},\"variables\":[{}],\
\"result\":{{\"value\":{},\"unit\":{},\"exact\":{},\"rounded\":{},\"fraction\":{},\"dimension\":[{}],\"kind\":{}}},\
\"data_version\":{},\"config\":{},\"warnings\":{}}}",
        json_string(&schema_id("calc")),
        json_string(&req.expression),
        variables.join(","),
        r.value.map_or_else(|| "null".to_string(), f64_text),
        json_string(&r.unit),
        r.exact,
        r.rounded,
        fraction,
        dims.join(","),
        json_string(&r.kind),
        json_string(&dimvexa::data_version()),
        configs_json(&loaded.configs),
        json_list(warnings),
    )
}
