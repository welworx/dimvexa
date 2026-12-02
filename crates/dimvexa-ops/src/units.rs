// SPDX-License-Identifier: MIT OR Apache-2.0
//! `units`: the table of units, a group or one unit, and their JSON documents
//! (`dimvexa.units/5`); and the search the MCP server offers.

use crate::convert::density_json;
use crate::json::{configs_json, json_error, json_list, json_string, schema_id};
use crate::load::Loaded;
use dimvexa::{Dim, Error, Registry, Unit};
use dimvexa_config::{ConfigUnit, Mapping};

/// Quantity group of a dimension (`[kg, m, s, A, K, mol, cd]` exponents), for listing.
/// Presentation only: it never takes part in a conversion.
#[must_use]
pub fn group_name(dim: Dim) -> String {
    let name = match dim.exponents() {
        [0, 1, 0, 0, 0, 0, 0] => "length",
        [1, 0, 0, 0, 0, 0, 0] => "mass",
        [0, 0, 1, 0, 0, 0, 0] => "time",
        [0, 0, 0, 1, 0, 0, 0] => "electric_current",
        [0, 0, 0, 0, 1, 0, 0] => "temperature",
        [0, 0, 0, 0, 0, 1, 0] => "amount_of_substance",
        [0, 0, 0, 0, 0, 0, 1] => "luminous_intensity",
        [0, 0, 0, 0, 0, 0, 0] => "dimensionless",
        [0, -2, 0, 0, 0, 0, 1] => "illuminance",
        [0, 0, -1, 0, 0, 1, 0] => "catalytic_activity",
        [0, 2, -2, 0, 0, 0, 0] => "absorbed_dose",
        [0, 2, 0, 0, 0, 0, 0] => "area",
        [0, 3, 0, 0, 0, 0, 0] => "volume",
        [0, 1, -1, 0, 0, 0, 0] => "speed",
        [0, 1, -2, 0, 0, 0, 0] => "acceleration",
        [0, 0, -1, 0, 0, 0, 0] => "frequency",
        [1, 1, -2, 0, 0, 0, 0] => "force",
        [1, -1, -2, 0, 0, 0, 0] => "pressure",
        [1, -1, -1, 0, 0, 0, 0] => "dynamic_viscosity",
        [0, 2, -1, 0, 0, 0, 0] => "kinematic_viscosity",
        [1, 2, -2, 0, 0, 0, 0] => "energy",
        [1, 2, -3, 0, 0, 0, 0] => "power",
        [0, 0, 1, 1, 0, 0, 0] => "electric_charge",
        [1, 2, -3, -1, 0, 0, 0] => "voltage",
        [1, 2, -3, -2, 0, 0, 0] => "resistance",
        [-1, -2, 4, 2, 0, 0, 0] => "capacitance",
        [-1, -2, 3, 2, 0, 0, 0] => "conductance",
        [1, 2, -2, -1, 0, 0, 0] => "magnetic_flux",
        [1, 0, -2, -1, 0, 0, 0] => "magnetic_flux_density",
        [1, 2, -2, -2, 0, 0, 0] => "inductance",
        _ => return format!("dimension[{dim}]"),
    };
    name.to_string()
}

/// The ambiguous symbols to list: all of them, or with a group the ones that have a
/// candidate in it.
#[must_use]
pub fn select_ambiguous(
    units: &[(String, &Unit)],
    filtered: bool,
) -> Vec<&'static dimvexa::AmbiguousDef> {
    dimvexa::AMBIGUOUS
        .iter()
        .filter(|a| {
            !filtered
                || a.candidates
                    .iter()
                    .any(|c| units.iter().any(|(_, u)| u.id() == *c))
        })
        .collect()
}

/// The config unit that defines `id`, if the unit comes from a `--config` file.
#[must_use]
pub fn user_unit<'a>(user: &'a [ConfigUnit], id: &str) -> Option<&'a ConfigUnit> {
    user.iter().find(|u| u.id == id)
}

/// JSON for where a unit was defined: `{"file":..,"line":..}` or `null`.
#[must_use]
pub fn origin_json(u: Option<&ConfigUnit>) -> String {
    u.map_or_else(
        || "null".to_string(),
        |u| {
            format!(
                "{{\"file\":{},\"line\":{}}}",
                json_string(&u.origin),
                u.line
            )
        },
    )
}

/// Every group of the whole table with its number of units, in table order. These are the
/// values `dimvexa units GROUP` accepts, whatever the current listing is narrowed to.
#[must_use]
pub fn group_counts(reg: &Registry) -> Vec<(String, usize)> {
    let mut groups: Vec<(String, usize)> = Vec::new();
    for u in reg.units() {
        let g = group_name(u.dim());
        match groups.iter_mut().find(|(name, _)| *name == g) {
            Some((_, n)) => *n = n.saturating_add(1),
            None => groups.push((g, 1)),
        }
    }
    groups
}

/// The `dimvexa.units/5` object of a listing: the groups, the units shown, the ambiguous
/// symbols and what the configs in effect add.
#[must_use]
pub fn units_json(
    groups: &[(String, usize)],
    units: &[(String, &Unit)],
    ambiguous: &[&dimvexa::AmbiguousDef],
    group: Option<&str>,
    loaded: &Loaded,
) -> String {
    let items: Vec<String> = units
        .iter()
        .map(|(g, u)| {
            let aliases: Vec<String> = u.aliases().iter().map(|a| json_string(a)).collect();
            let dims: Vec<String> = u.dim().exponents().iter().map(ToString::to_string).collect();
            format!(
                "{{\"id\":{},\"symbol\":{},\"name\":{},\"group\":{},\"aliases\":[{}],\"dimension\":[{}],\"quantity_kind\":{},\"exactness\":{},\"status\":{},\"prefixes\":{},\"namespace\":{},\"source\":{},\"origin\":{}}}",
                json_string(u.id()),
                json_string(u.symbol()),
                json_string(u.name()),
                json_string(g),
                aliases.join(","),
                dims.join(","),
                json_string(u.kind().name()),
                json_string(u.exactness().name()),
                json_string(u.status().name()),
                json_string(u.prefixes().name()),
                json_string(u.namespace()),
                json_string(u.source()),
                origin_json(user_unit(&loaded.lib.units, u.id())),
            )
        })
        .collect();
    let strs = |v: &[&str]| {
        v.iter()
            .map(|x| json_string(x))
            .collect::<Vec<_>>()
            .join(",")
    };
    let ambiguous: Vec<String> = ambiguous
        .iter()
        .map(|a| {
            format!(
                "{{\"symbol\":{},\"candidates\":[{}],\"planned\":[{}],\"note\":{},\"resolved_by\":{}}}",
                json_string(a.symbol),
                strs(a.candidates),
                strs(a.planned),
                json_string(a.note),
                loaded
                    .lib
                    .mappings
                    .iter()
                    .find(|m| m.name == a.symbol)
                    .map_or_else(
                        || "null".to_string(),
                        |m| format!(
                            "{{\"unit\":{},\"file\":{},\"line\":{}}}",
                            json_string(&m.target),
                            json_string(&m.origin),
                            m.line
                        )
                    )
            )
        })
        .collect();
    let group_list: Vec<String> = groups
        .iter()
        .map(|(g, n)| format!("{{\"name\":{},\"units\":{n}}}", json_string(g)))
        .collect();
    let mappings: Vec<String> = loaded
        .lib
        .mappings
        .iter()
        .map(|m| {
            format!(
                "{{\"name\":{},\"unit\":{},\"file\":{},\"line\":{}}}",
                json_string(&m.name),
                json_string(&m.target),
                json_string(&m.origin),
                m.line
            )
        })
        .collect();
    let group = group.map_or_else(
        || "null".to_string(),
        |g| json_string(&g.to_ascii_lowercase()),
    );
    format!(
        "{{\"schema\":{},\"ok\":true,\"data_version\":{},\"group\":{},\"groups\":[{}],\"units\":[{}],\"ambiguous\":[{}],\"config\":{},\"mappings\":[{}],\"densities\":[{}],\"warnings\":{}}}",
        json_string(&schema_id("units")),
        json_string(&dimvexa::data_version()),
        group,
        group_list.join(","),
        items.join(","),
        ambiguous.join(","),
        configs_json(&loaded.configs),
        mappings.join(","),
        loaded
            .lib
            .densities
            .iter()
            .map(density_json)
            .collect::<Vec<_>>()
            .join(","),
        json_list(&loaded.lib.warnings),
    )
}

/// Everything shown for one unit (a table unit, or an expression such as `km`).
#[derive(Debug, Clone)]
pub struct Detail {
    /// What was asked for (a symbol, an alias or a mapped name).
    pub queried: String,
    /// The id of the unit (or the expression asked for).
    pub id: String,
    /// The printed symbol.
    pub symbol: Option<String>,
    /// The full name.
    pub name: Option<String>,
    /// `(symbol, name, exponent, family)` of the prefix of a prefixed unit such as `km`.
    pub prefix: Option<(String, String, i32, &'static str)>,
    /// `(id, symbol, name)` of the table unit under the prefix.
    pub base: Option<(String, String, String)>,
    /// The quantity group (`length`, `mass`, ...).
    pub group: String,
    /// Other names that read as this unit.
    pub aliases: Vec<String>,
    /// The dimension.
    pub dim: Dim,
    /// The quantity kind (`plain`, ...).
    pub quantity_kind: &'static str,
    /// `defined` or `measured`.
    pub exactness: &'static str,
    /// `current` or `legacy` (ADR-026); a prefixed or user unit is `current`.
    pub status: &'static str,
    /// Only for a table unit.
    pub prefixes: Option<&'static str>,
    /// Where the unit comes from (`std`, `user`, ...); only for a table unit.
    pub namespace: Option<String>,
    /// The factor to the coherent SI unit, as a fraction.
    pub factor: String,
    /// The offset to the coherent SI unit, as a fraction.
    pub offset: String,
    /// The primary sources.
    pub sources: Vec<String>,
    /// The note of the table, if any.
    pub note: Option<String>,
    /// `(file, line)` of the config that defines the unit, if it is a user unit.
    pub origin: Option<(String, usize)>,
    /// `(file, line)` of the config `[map]` entry that makes the queried name mean this unit.
    pub mapping: Option<(String, usize)>,
}

/// Everything about one unit: a table symbol, an alias, or an expression such as `km`.
///
/// # Errors
///
/// The library's error for an unknown or ambiguous name.
///
/// # Examples
///
/// ```
/// let loaded = dimvexa_ops::load::load(&[])?;
/// let d = dimvexa_ops::units::unit_detail(&loaded.lib.reg, &[], &[], "psi")?;
/// assert_eq!(d.group, "pressure");
/// # Ok::<(), dimvexa::Error>(())
/// ```
pub fn unit_detail(
    reg: &Registry,
    user: &[ConfigUnit],
    mappings: &[Mapping],
    query: &str,
) -> Result<Detail, Error> {
    if let Some(u) = reg.get(query) {
        return Ok(Detail {
            queried: query.to_string(),
            id: u.id().to_string(),
            symbol: Some(u.symbol().to_string()),
            name: Some(u.name().to_string()),
            prefix: None,
            base: None,
            group: group_name(u.dim()),
            aliases: u.aliases().to_vec(),
            dim: u.dim(),
            quantity_kind: u.kind().name(),
            exactness: u.exactness().name(),
            status: u.status().name(),
            prefixes: Some(u.prefixes().name()),
            namespace: Some(u.namespace().to_string()),
            factor: u.factor().to_fraction_string(),
            offset: u.offset().to_fraction_string(),
            sources: vec![u.source().to_string()],
            note: Some(u.note().to_string()),
            origin: user_unit(user, u.id()).map(|c| (c.origin.clone(), c.line)),
            mapping: mappings
                .iter()
                .find(|m| m.name == query)
                .map(|m| (m.origin.clone(), m.line)),
        });
    }
    // Not a table symbol: a prefixed or compound expression such as km or kW*h, or an
    // error (unknown, ambiguous) that the library words.
    let e = reg.parse(query)?;
    // A single prefixed unit (`km`) is named from its two parts; a compound is not named yet.
    let split = reg.split_prefixed(query);
    Ok(Detail {
        queried: query.to_string(),
        id: query.to_string(),
        symbol: split.map(|(p, u)| format!("{}{}", p.display_symbol(), u.symbol())),
        name: split.map(|(p, u)| p.compose_name(u.name())),
        prefix: split.map(|(p, _)| {
            (
                p.display_symbol().to_string(),
                p.name.to_string(),
                p.exp,
                p.family.name(),
            )
        }),
        base: split.map(|(_, u)| {
            (
                u.id().to_string(),
                u.symbol().to_string(),
                u.name().to_string(),
            )
        }),
        group: group_name(e.dim()),
        aliases: Vec::new(),
        dim: e.dim(),
        quantity_kind: e.kind().name(),
        exactness: e.exactness().name(),
        status: "current",
        prefixes: None,
        namespace: None,
        factor: e.factor().to_fraction_string(),
        offset: e.offset().to_fraction_string(),
        sources: e.sources().to_vec(),
        note: None,
        origin: None,
        mapping: None,
    })
}

/// The `dimvexa.units/5` object of one unit.
#[must_use]
pub fn detail_json(d: &Detail, warnings: &[String]) -> String {
    let list = |v: &[String]| {
        v.iter()
            .map(|x| json_string(x))
            .collect::<Vec<_>>()
            .join(",")
    };
    let opt = |v: Option<&str>| v.map_or_else(|| "null".to_string(), json_string);
    let dims: Vec<String> = d.dim.exponents().iter().map(ToString::to_string).collect();
    format!(
        "{{\"schema\":{},\"ok\":true,\"data_version\":{},\"unit\":{{\"id\":{},\"symbol\":{},\"name\":{},\"prefix\":{},\"base\":{},\"group\":{},\"aliases\":[{}],\"dimension\":[{}],\"quantity_kind\":{},\"exactness\":{},\"status\":{},\"prefixes\":{},\"namespace\":{},\"factor\":{},\"offset\":{},\"sources\":[{}],\"note\":{},\"origin\":{},\"mapping\":{}}},\"warnings\":{}}}",
        json_string(&schema_id("units")),
        json_string(&dimvexa::data_version()),
        json_string(&d.id),
        opt(d.symbol.as_deref()),
        opt(d.name.as_deref()),
        d.prefix.as_ref().map_or_else(
            || "null".to_string(),
            |(sym, name, exp, family)| format!(
                "{{\"symbol\":{},\"name\":{},\"exp\":{exp},\"family\":{}}}",
                json_string(sym),
                json_string(name),
                json_string(family)
            ),
        ),
        d.base.as_ref().map_or_else(
            || "null".to_string(),
            |(id, sym, name)| format!(
                "{{\"id\":{},\"symbol\":{},\"name\":{}}}",
                json_string(id),
                json_string(sym),
                json_string(name)
            ),
        ),
        json_string(&d.group),
        list(&d.aliases),
        dims.join(","),
        json_string(d.quantity_kind),
        json_string(d.exactness),
        json_string(d.status),
        opt(d.prefixes),
        opt(d.namespace.as_deref()),
        json_string(&d.factor),
        json_string(&d.offset),
        list(&d.sources),
        opt(d.note.as_deref()),
        d.origin.as_ref().map_or_else(
            || "null".to_string(),
            |(f, l)| format!("{{\"file\":{},\"line\":{l}}}", json_string(f)),
        ),
        d.mapping.as_ref().map_or_else(
            || "null".to_string(),
            |(f, l)| {
                format!(
                    "{{\"name\":{},\"file\":{},\"line\":{l}}}",
                    json_string(&d.queried),
                    json_string(f)
                )
            },
        ),
        json_list(warnings),
    )
}

/// The quantity group called `name` (any letter case), if there is one: what `units GROUP` and the
/// `group` of a search accept.
#[must_use]
pub fn known_group(reg: &Registry, name: &str) -> Option<String> {
    let lower = name.to_ascii_lowercase();
    group_counts(reg)
        .into_iter()
        .map(|(g, _)| g)
        .find(|g| *g == lower)
}

/// The names of all quantity groups, in table order.
#[must_use]
pub fn group_names(reg: &Registry) -> Vec<String> {
    group_counts(reg).into_iter().map(|(g, _)| g).collect()
}

/// The units to try instead after an error about a unit: the candidates of an ambiguous symbol,
/// then the suggestions, each once.
#[must_use]
pub fn near(e: &Error) -> Vec<String> {
    let mut near = e.candidates().to_vec();
    for sug in e.suggestions() {
        if !near.contains(sug) {
            near.push(sug.clone());
        }
    }
    near
}

/// The `dimvexa.units/5` error document of a failed look-up of one unit; `note` is added to the
/// message (the command line says the name is no group either).
#[must_use]
pub fn error_json(e: &Error, note: &str) -> String {
    json_error("units", e.code(), &format!("{e}{note}"), &[], &near(e))
}

/// One unit in the result of [`find`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    /// What to type: the id of the unit, or the prefixed spelling asked for (`km`).
    pub id: String,
    /// The printed symbol.
    pub symbol: String,
    /// The full name.
    pub name: String,
    /// The quantity group.
    pub group: String,
}

/// A symbol with several meanings that matches the query exactly: refused until the caller
/// chooses one of the candidates (ADR-006).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AmbiguousHit {
    /// The ambiguous symbol.
    pub symbol: String,
    /// The explicit unit ids to choose from.
    pub candidates: Vec<String>,
    /// Why it is ambiguous.
    pub note: String,
}

/// A name that the configs in effect make mean one unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    /// The name asked for.
    pub name: String,
    /// The unit it means.
    pub unit: String,
    /// The config that says so.
    pub origin: String,
    /// The line in it.
    pub line: usize,
}

/// The result of [`find`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// How many units match (the hits may be fewer: a limit applies).
    pub total: usize,
    /// The best matches first.
    pub hits: Vec<Hit>,
    /// The query is an ambiguous symbol that no config resolves.
    pub ambiguous: Option<AmbiguousHit>,
    /// The query is a name that a config maps to a unit (so it is not ambiguous in this call).
    pub resolved: Option<Resolved>,
}

/// How well a unit matches a query, best (0) first. Letter case matters because symbols depend on
/// it (`kN` is not `kn`, `T` is not `t`).
fn rank(u: &Unit, group: &str, exact: &str, lower: &str) -> Option<u8> {
    let mut names: Vec<&str> = vec![u.id(), u.symbol()];
    names.extend(u.aliases().iter().map(String::as_str));
    let name = u.name().to_lowercase();
    let lowered: Vec<String> = names.iter().map(|n| n.to_lowercase()).collect();
    Some(if names.contains(&exact) {
        0
    } else if lowered.iter().any(|n| n == lower) {
        1
    } else if name == lower {
        2
    } else if lowered.iter().chain([&name]).any(|n| n.starts_with(lower)) {
        3
    } else if lowered.iter().chain([&name]).any(|n| n.contains(lower)) {
        4
    } else if group == lower {
        5
    } else {
        return None;
    })
}

/// Searches the table by id, symbol, alias, name and group, best match first, with the configs
/// of the call in effect.
///
/// The order: an exact id, symbol or alias (letter case counts), the same without case, an exact
/// name, a prefix, a part of a name, and last the units of a group of that name. A prefixed
/// spelling such as `km`, and a name a config maps to a unit, come first. `group` narrows the
/// search to one quantity group; `limit` caps the hits, not `total`.
///
/// # Examples
///
/// ```
/// let loaded = dimvexa_ops::load::load(&[])?;
/// let found = dimvexa_ops::units::find(&loaded, "psi", None, 5);
/// assert_eq!(found.hits.first().map(|h| h.id.as_str()), Some("psi"));
/// let found = dimvexa_ops::units::find(&loaded, "kN", None, 5);
/// assert_eq!(found.hits.first().map(|h| h.id.as_str()), Some("kN"));
/// let found = dimvexa_ops::units::find(&loaded, "gal", None, 5);
/// assert!(found.ambiguous.is_some());
/// # Ok::<(), dimvexa::Error>(())
/// ```
#[must_use]
pub fn find(loaded: &Loaded, query: &str, group: Option<&str>, limit: usize) -> Found {
    let reg = &loaded.lib.reg;
    let exact = query.trim();
    let lower = exact.to_lowercase();
    let want = group.map(str::to_lowercase);
    let mut ranked: Vec<(u8, usize, Hit)> = Vec::new();
    for (n, u) in reg.units().iter().enumerate() {
        let g = group_name(u.dim());
        if want.as_ref().is_some_and(|w| *w != g) {
            continue;
        }
        if let Some(rank) = rank(u, &g, exact, &lower) {
            ranked.push((
                rank,
                n,
                Hit {
                    id: u.id().to_string(),
                    symbol: u.symbol().to_string(),
                    name: u.name().to_string(),
                    group: g,
                },
            ));
        }
    }
    ranked.sort_by_key(|(rank, n, _)| (*rank, *n));
    let mut hits: Vec<Hit> = ranked.into_iter().map(|(_, _, h)| h).collect();
    // What the query means in this call comes first: a prefixed spelling (`km`, `kN`), or a name
    // that a config maps to a unit.
    let detail = unit_detail(reg, &loaded.lib.units, &loaded.lib.mappings, exact).ok();
    // a name a config maps is not ambiguous in this call, whatever group is asked for
    let mapped = detail.as_ref().is_some_and(|d| d.mapping.is_some());
    let meant = detail.filter(|d| want.as_ref().is_none_or(|w| *w == d.group));
    if let Some(d) = &meant {
        let hit = Hit {
            symbol: d.symbol.clone().unwrap_or_else(|| d.id.clone()),
            name: d.name.clone().unwrap_or_else(|| d.id.clone()),
            group: d.group.clone(),
            id: d.id.clone(),
        };
        hits.retain(|h| h.id != hit.id);
        hits.insert(0, hit);
    }
    let resolved = meant.and_then(|d| {
        d.mapping.map(|(origin, line)| Resolved {
            name: exact.to_string(),
            unit: d.id,
            origin,
            line,
        })
    });
    let total = hits.len();
    hits.truncate(limit);
    let ambiguous = if mapped {
        None
    } else {
        dimvexa::AMBIGUOUS
            .iter()
            .find(|a| a.symbol == exact)
            .map(|a| AmbiguousHit {
                symbol: a.symbol.to_string(),
                candidates: a.candidates.iter().map(ToString::to_string).collect(),
                note: a.note.to_string(),
            })
    };
    Found {
        total,
        hits,
        ambiguous,
        resolved,
    }
}

/// The `dimvexa.mcp-find/1` object of a search.
#[must_use]
pub fn find_json(query: &str, found: &Found, loaded: &Loaded) -> String {
    let hits: Vec<String> = found
        .hits
        .iter()
        .map(|h| {
            format!(
                "{{\"id\":{},\"symbol\":{},\"name\":{},\"group\":{}}}",
                json_string(&h.id),
                json_string(&h.symbol),
                json_string(&h.name),
                json_string(&h.group)
            )
        })
        .collect();
    let ambiguous = found.ambiguous.as_ref().map_or_else(
        || "null".to_string(),
        |a| {
            format!(
                "{{\"symbol\":{},\"candidates\":{},\"note\":{}}}",
                json_string(&a.symbol),
                json_list(&a.candidates),
                json_string(&a.note)
            )
        },
    );
    let resolved = found.resolved.as_ref().map_or_else(
        || "null".to_string(),
        |r| {
            format!(
                "{{\"name\":{},\"unit\":{},\"file\":{},\"line\":{}}}",
                json_string(&r.name),
                json_string(&r.unit),
                json_string(&r.origin),
                r.line
            )
        },
    );
    format!(
        "{{\"schema\":{},\"ok\":true,\"query\":{},\"total\":{},\"units\":[{}],\"ambiguous\":{},\"resolved\":{},\"config\":{},\"warnings\":{}}}",
        json_string(&schema_id("mcp-find")),
        json_string(query),
        found.total,
        hits.join(","),
        ambiguous,
        resolved,
        configs_json(&loaded.configs),
        json_list(&loaded.lib.warnings),
    )
}
