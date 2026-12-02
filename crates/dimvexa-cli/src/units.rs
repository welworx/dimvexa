// SPDX-License-Identifier: MIT OR Apache-2.0
//! `dimvexa units`: the table of units, a group or one unit, as text or JSON.
// Private module: `pub` here is crate-visible, and the two visibility lints disagree about it.
#![allow(unreachable_pub)]

use crate::args::UnitsTarget;
use crate::load::{load, print_warnings, report_load_error};
use dimvexa::Unit;
use dimvexa_config::{ConfigUnit, Density, Mapping};
use dimvexa_ops::units::{
    Detail, detail_json, error_json, group_counts, group_name, known_group, select_ambiguous,
    unit_detail, units_json, user_unit,
};
use std::fmt::Write as _;
use std::io::Write;

/// A text-table field: tabs and line breaks would break the columns.
pub fn cell(s: &str) -> String {
    let t = dimvexa_ops::convert::plain_text(s);
    if t.is_empty() { "-".to_string() } else { t }
}

/// The group overview: one `group<TAB>units` row per group.
pub fn groups_text(groups: &[(String, usize)]) -> String {
    let mut s = String::from("# columns: group, units\n");
    for (g, n) in groups {
        let _ = writeln!(s, "{g}\t{n}");
    }
    s
}

pub fn units_text(
    units: &[(String, &Unit)],
    ambiguous: &[&dimvexa::AmbiguousDef],
    mappings: &[Mapping],
    densities: &[Density],
    user: &[ConfigUnit],
) -> String {
    let mut s = String::from(
        "# columns: id, symbol, name, quantity_kind, exactness, status, prefixes, aliases, source\n",
    );
    let mut current: Option<&str> = None;
    for (g, u) in units {
        if current != Some(g.as_str()) {
            let _ = writeln!(s, "\n## {g}");
            current = Some(g.as_str());
        }
        let _ = writeln!(
            s,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            cell(u.id()),
            cell(u.symbol()),
            cell(u.name()),
            u.kind().name(),
            u.exactness().name(),
            u.status().name(),
            u.prefixes().name(),
            cell(&u.aliases().join(", ")),
            cell(&user_unit(user, u.id()).map_or_else(
                || u.source().to_string(),
                |c| format!("{} [yours: {}:{}]", u.source(), c.origin, c.line)
            ))
        );
    }
    if !ambiguous.is_empty() {
        s.push_str(
            "\n## ambiguous symbols (refused unless your config resolves them)\n\
# columns: symbol, candidates, planned, note\n",
        );
        for a in ambiguous {
            let note = mappings.iter().find(|m| m.name == a.symbol).map_or_else(
                || a.note.to_string(),
                |m| {
                    format!(
                        "resolved by config as {} ({}); {}",
                        m.target, m.origin, a.note
                    )
                },
            );
            let _ = writeln!(
                s,
                "{}\t{}\t{}\t{}",
                cell(a.symbol),
                cell(&a.candidates.join(", ")),
                cell(&a.planned.join(", ")),
                cell(&note)
            );
        }
    }
    if !mappings.is_empty() {
        s.push_str(
            "\n## config mappings (names your --config files resolve)\n# columns: name, unit, file:line\n",
        );
        for m in mappings {
            let _ = writeln!(
                s,
                "{}\t{}\t{}:{}",
                cell(&m.name),
                cell(&m.target),
                cell(&m.origin),
                m.line
            );
        }
    }
    if !densities.is_empty() {
        s.push_str(
            "\n## config densities (constants of a density unit; use with --const NAME)\n\
# columns: name, kind, value, unit, conditions, source, file:line\n",
        );
        for b in densities {
            let _ = writeln!(
                s,
                "{}\tdensity\t{}\tkg/m3\t{}\t{}\t{}:{}",
                cell(&b.name),
                b.value.to_fraction_string(),
                cell(&b.conditions),
                cell(&b.source),
                cell(&b.origin),
                b.line
            );
        }
    }
    s
}

pub fn detail_text(d: &Detail) -> String {
    let none = |s: &str| {
        if s.is_empty() {
            "-".to_string()
        } else {
            s.to_string()
        }
    };
    let mut s = format!("{}\n", d.id);
    let mut line = |k: &str, v: String| {
        let _ = writeln!(s, "  {k:<14}{}", cell(&v));
    };
    // A user unit without a symbol or name of its own would only repeat the id.
    if let Some(n) = d.symbol.as_ref().filter(|n| **n != d.id) {
        line("symbol", n.clone());
    }
    if let Some(n) = d.name.as_ref().filter(|n| **n != d.id) {
        line("name", n.clone());
    }
    if let Some((sym, name, exp, family)) = &d.prefix {
        let base = if *family == "binary" { 2 } else { 10 };
        line("prefix", format!("{sym} ({name}, {base}^{exp})"));
    }
    if let Some((id, sym, name)) = &d.base {
        line("base unit", format!("{id} ({sym}, {name})"));
    }
    line("group", d.group.clone());
    line("aliases", none(&d.aliases.join(", ")));
    line("dimension", d.dim.to_string());
    line("quantity kind", d.quantity_kind.to_string());
    line("exactness", d.exactness.to_string());
    line("status", d.status.to_string());
    if let Some(p) = d.prefixes {
        line("prefixes", p.to_string());
    }
    if let Some(n) = &d.namespace {
        line("namespace", n.clone());
    }
    line("factor to SI", d.factor.clone());
    line("offset to SI", d.offset.clone());
    for src in &d.sources {
        line("source", src.clone());
    }
    if let Some(n) = d.note.as_deref().filter(|n| !n.is_empty()) {
        line("note", n.to_string());
    }
    if let Some((file, at)) = &d.mapping {
        line(
            "your name",
            format!(
                "'{query}' means this unit in your config ({file}:{at})",
                query = d.queried
            ),
        );
    }
    if let Some((file, at)) = &d.origin {
        line(
            "defined in",
            format!("{file}:{at} (your config, not the shipped table)"),
        );
    }
    s
}

/// Runs `dimvexa units`; returns the exit code.
pub fn run_units(
    target: &UnitsTarget,
    config_files: &[String],
    json: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let loaded = match load(config_files) {
        Ok(l) => l,
        Err(e) => return report_load_error(&e, json, "units", out, err),
    };
    print_warnings(&loaded, err);
    let reg = &loaded.lib.reg;
    let groups = group_counts(reg);
    let (selected, group) = match target {
        UnitsTarget::Groups => {
            let text = if json {
                units_json(&groups, &[], &[], None, &loaded)
            } else {
                groups_text(&groups)
            };
            let _ = write!(out, "{text}");
            if json {
                let _ = writeln!(out);
            }
            return 0;
        }
        UnitsTarget::All => (None, None),
        UnitsTarget::Query(q) => {
            if let Some(g) = known_group(reg, q) {
                (Some(g.clone()), Some(g))
            } else {
                return match unit_detail(reg, &loaded.lib.units, &loaded.lib.mappings, q) {
                    Ok(d) => {
                        let text = if json {
                            detail_json(&d, &loaded.lib.warnings)
                        } else {
                            detail_text(&d)
                        };
                        let _ = write!(out, "{text}");
                        if json {
                            let _ = writeln!(out);
                        }
                        0
                    }
                    Err(e) => {
                        let hint = if e.code() == "unknown_unit" {
                            "; it is not a group either (see 'dimvexa units --groups')"
                        } else {
                            ""
                        };
                        if json {
                            let _ = writeln!(out, "{}", error_json(&e, hint));
                        } else {
                            let _ = writeln!(err, "error[{}]: {e}{hint}", e.code());
                        }
                        1
                    }
                };
            }
        }
    };
    let units: Vec<(String, &Unit)> = reg
        .units()
        .iter()
        .map(|u| (group_name(u.dim()), u))
        .filter(|(g, _)| selected.as_ref().is_none_or(|want| g == want))
        .collect();
    let ambiguous = select_ambiguous(&units, group.is_some());
    if json {
        let _ = writeln!(
            out,
            "{}",
            units_json(&groups, &units, &ambiguous, group.as_deref(), &loaded)
        );
    } else {
        let _ = write!(
            out,
            "{}",
            units_text(
                &units,
                &ambiguous,
                &loaded.lib.mappings,
                &loaded.lib.densities,
                &loaded.lib.units,
            )
        );
    }
    0
}
