// SPDX-License-Identifier: MIT OR Apache-2.0
//! `configs`: what the shipped configs and a config contain, as JSON documents
//! (`dimvexa.configs/3`).

use crate::constants::constant_json;
use crate::json::{json_list, json_string, schema_id};
use dimvexa_config::Config;

/// The `dimvexa.configs/3` object that lists the shipped configs.
#[must_use]
pub fn configs_list_json() -> String {
    let items: Vec<String> = crate::load::shipped_configs()
        .into_iter()
        .filter_map(|(name, config)| {
            let c = config.ok()?;
            Some(format!(
                "{{\"name\":{},\"hash\":{},\"mappings\":{},\"units\":{},\"constants\":{}}}",
                json_string(name),
                json_string(c.hash()),
                c.mappings().len(),
                c.units().len(),
                c.constants().len()
            ))
        })
        .collect();
    format!(
        "{{\"schema\":{},\"ok\":true,\"configs\":[{}]}}",
        json_string(&schema_id("configs")),
        items.join(",")
    )
}

/// The `dimvexa.configs/3` object of one config: its names, units and constants.
#[must_use]
pub fn config_detail_json(c: &Config) -> String {
    let mappings: Vec<String> = c
        .mappings()
        .iter()
        .map(|m| {
            format!(
                "{{\"name\":{},\"unit\":{},\"line\":{}}}",
                json_string(&m.name),
                json_string(&m.target),
                m.line
            )
        })
        .collect();
    let units: Vec<String> = c
        .units()
        .iter()
        .map(|u| {
            format!(
                "{{\"id\":{},\"symbol\":{},\"name\":{},\"base\":{},\"factor\":{},\"offset\":{},\"exactness\":{},\"status\":{},\"source\":{},\"line\":{}}}",
                json_string(&u.id),
                u.symbol.as_deref().map_or_else(|| "null".to_string(), json_string),
                u.name.as_deref().map_or_else(|| "null".to_string(), json_string),
                json_string(&u.base),
                json_string(&u.factor.to_fraction_string()),
                json_string(&u.offset.to_fraction_string()),
                json_string(u.exactness.name()),
                json_string(u.status.name()),
                json_string(&u.source),
                u.line
            )
        })
        .collect();
    let constants: Vec<String> = c.constants().iter().map(constant_json).collect();
    format!(
        "{{\"schema\":{},\"ok\":true,\"config\":{{\"name\":{},\"hash\":{},\"mappings\":[{}],\"units\":[{}],\"constants\":[{}]}}}}",
        json_string(&schema_id("configs")),
        json_string(c.origin()),
        json_string(c.hash()),
        mappings.join(","),
        units.join(","),
        constants.join(",")
    )
}

/// The `dimvexa.mcp-validate/1` object of a config that loaded: what it is called, its hash, how
/// many names, units and constants it defines, and what it replaces from an earlier config.
#[must_use]
pub fn validate_json(c: &Config, warnings: &[String]) -> String {
    format!(
        "{{\"schema\":{},\"ok\":true,\"valid\":true,\"name\":{},\"hash\":{},\"mappings\":{},\"units\":{},\"constants\":{},\"warnings\":{}}}",
        json_string(&schema_id("mcp-validate")),
        json_string(c.origin()),
        json_string(c.hash()),
        c.mappings().len(),
        c.units().len(),
        c.constants().len(),
        json_list(warnings),
    )
}
