// SPDX-License-Identifier: MIT OR Apache-2.0
//! `version`: what this build is, as a JSON document (`dimvexa.version/1`).

use crate::json::{SCHEMAS, json_list, json_string, schema_id};

/// The `dimvexa.version/1` object: the version, the data table version, the packs and the schema
/// ids this build writes.
///
/// # Examples
///
/// ```
/// let v = dimvexa_ops::version::version_json();
/// assert!(v.contains("\"schema\":\"dimvexa.version/1\""));
/// assert!(v.contains("dimvexa.convert/3"));
/// ```
#[must_use]
pub fn version_json() -> String {
    let schemas: Vec<String> = SCHEMAS.iter().map(|(c, _)| schema_id(c)).collect();
    let packs: Vec<&str> = dimvexa::PACKS.to_vec();
    format!(
        "{{\"schema\":{},\"ok\":true,\"name\":{},\"version\":{},\"data_version\":{},\"packs\":{},\"schemas\":{}}}",
        json_string(&schema_id("version")),
        json_string(dimvexa::PROJECT_NAME),
        json_string(env!("CARGO_PKG_VERSION")),
        json_string(&dimvexa::data_version()),
        json_list(&packs),
        json_list(&schemas),
    )
}
