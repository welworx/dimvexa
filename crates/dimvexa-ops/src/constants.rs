// SPDX-License-Identifier: MIT OR Apache-2.0
//! `constants`: the named constants as JSON documents (`dimvexa.constants/1`).

use crate::json::{configs_json, json_list, json_string, schema_id};
use crate::load::Loaded;
use dimvexa_config::Constant;

/// The JSON object of a constant: everything a reader needs to judge the number.
#[must_use]
pub fn constant_json(c: &Constant) -> String {
    format!(
        "{{\"id\":{},\"name\":{},\"value\":{},\"unit\":{},\"exactness\":{},\"codata\":{},\"conditions\":{},\"source\":{},\"note\":{},\"file\":{},\"line\":{}}}",
        json_string(&c.id),
        json_string(&c.name),
        json_string(&c.value.to_fraction_string()),
        json_string(&c.unit),
        json_string(c.exactness.name()),
        json_string(&c.codata),
        json_string(&c.conditions),
        json_string(&c.source),
        json_string(&c.note),
        json_string(&c.origin),
        c.line
    )
}

/// The `dimvexa.constants/1` object of the constants shown.
#[must_use]
pub fn constants_json(shown: &[&Constant], loaded: &Loaded) -> String {
    let items: Vec<String> = shown.iter().map(|c| constant_json(c)).collect();
    format!(
        "{{\"schema\":{},\"ok\":true,\"data_version\":{},\"constants\":[{}],\"config\":{},\"warnings\":{}}}",
        json_string(&schema_id("constants")),
        json_string(&dimvexa::data_version()),
        items.join(","),
        configs_json(&loaded.configs),
        json_list(&loaded.lib.warnings),
    )
}
