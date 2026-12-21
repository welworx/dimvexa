// SPDX-License-Identifier: MIT OR Apache-2.0
//! The tools `convert` and `convert_batch` (ADR-034).
//!
//! The conversion, its decimal, exactness, sources and the `dimvexa.convert/3` document are
//! `dimvexa_ops::convert` (ADR-035): this module only chooses how much to say and how to word a
//! failure for a model.
// Private module: `pub` here is crate-visible, and the two visibility lints disagree about it.
#![allow(unreachable_pub)]

use crate::json::Value;
use crate::shared::{CONFIG, Fail, PROFILES, arg, clean, load_args};
use crate::spec::{Kind, Param, ToolSpec};
use dimvexa::Error;
use dimvexa_config::Density;
use dimvexa_ops::convert::{
    Digits, Hint, Outcome, compute, decimal, density_label, density_value, exactness, hints,
    render_json, resolve_density, sources,
};
use dimvexa_ops::json::{json_error, json_list, json_string, schema_id};
use dimvexa_ops::load::Loaded;
use std::fmt::Write as _;

const VALUE: Param = Param {
    name: "value",
    kind: Kind::TextOrNumber,
    required: true,
    one_of: &[],
    max_chars: 256,
    max_items: 0,
    doc: "The number to convert, as a string or a JSON number: \"5\", \"0.1\", \"1/3\", \"pi/2\".",
};

const FROM: Param = Param {
    name: "from",
    kind: Kind::Text,
    required: true,
    one_of: &[],
    max_chars: 256,
    max_items: 0,
    doc: "The unit or unit expression to convert from: \"m/s\", \"kW*h\", \"psi\", \"gal_us\". Symbols are case-sensitive: L is the litre, l is not a unit.",
};

const TO: Param = Param {
    name: "to",
    kind: Kind::Text,
    required: true,
    one_of: &[],
    max_chars: 256,
    max_items: 0,
    doc: "The unit or unit expression to convert to. Symbols are case-sensitive (L, not l).",
};

const DETAIL: Param = Param {
    name: "detail",
    kind: Kind::Text,
    required: false,
    one_of: &["result", "compact", "full"],
    max_chars: 16,
    max_items: 0,
    doc: "result: the shortest text. compact (default): small JSON with the exact value and sources. full: the whole dimvexa.convert/3 object.",
};

const DENSITY: Param = Param {
    name: "density",
    kind: Kind::Text,
    required: false,
    one_of: &[],
    max_chars: 256,
    max_items: 0,
    doc: "A density, for mass <-> volume only: your own number \"998.2067kg/m3\", or the name of a constant such as water_25C (needs profiles:[\"water\"]).",
};

const ITEM: &[Param] = &[VALUE, FROM, TO];

pub const SPEC: ToolSpec = ToolSpec {
    name: "convert",
    title: "Convert a value between units",
    params: &[VALUE, FROM, TO, DETAIL, PROFILES, DENSITY, CONFIG],
};

pub const BATCH_SPEC: ToolSpec = ToolSpec {
    name: "convert_batch",
    title: "Convert many values under one config",
    params: &[
        Param {
            name: "items",
            kind: Kind::Objects(ITEM),
            required: true,
            one_of: &[],
            max_chars: 0,
            max_items: 1000,
            doc: "The conversions, each {value, from, to}. They share profiles, config and density.",
        },
        DETAIL,
        PROFILES,
        DENSITY,
        CONFIG,
    ],
};

/// The tool description: the manual a model reads, built from the data so it cannot go stale.
pub fn description() -> String {
    let profiles = dimvexa_ops::load::bundled_names().join(", ");
    format!(
        "Convert a value from one unit to another with exact, cited factors. Use this instead of \
doing the arithmetic yourself. An ambiguous symbol ('gal', 'ton') is an error that lists the \
candidate ids: ask the user, or pick an id only when the context settles it and say so; never \
guess. Mass <-> volume needs a density from the caller (density). profiles ({profiles}) or config \
give this call its own vocabulary; nothing is stored and nothing is read from disk. detail \
'result' returns one line, 'compact' (default) a small JSON object with the exact value and \
sources, 'full' the dimvexa.convert/3 object. Tell the user every assumption that comes back \
(density, config, measured)."
    )
}

/// The description of `convert_batch`.
pub fn batch_description() -> String {
    "Convert many values in one call, under one config: the profiles, config and density are \
applied once and shared by all items. A failed item does not stop the others: it is reported in \
its place and counted in `failed`. detail 'result' gives one line per item, 'compact' (default) \
a list of small results with the sources and config assumptions once, 'full' the \
dimvexa.convert/3 object of each item. Use convert for a single value."
        .to_string()
}

/// How much to return.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Detail {
    Result,
    Compact,
    Full,
}

fn detail_of(args: &Value) -> Detail {
    match arg(args, "detail") {
        Some("result") => Detail::Result,
        Some("full") => Detail::Full,
        _ => Detail::Compact,
    }
}

/// One thing the reader must know about a result: a short form for the one-line result and a
/// long one for the compact object.
struct Note {
    short: String,
    long: String,
}

/// What a config in effect says about every result: the configs and what they replaced.
fn config_notes(configs: &[(String, String)], warnings: &[String]) -> Vec<Note> {
    let mut out: Vec<Note> = configs
        .iter()
        .map(|(origin, hash)| Note {
            short: format!("config {}", clean(origin)),
            long: format!("config {} {hash}", clean(origin)),
        })
        .collect();
    out.extend(warnings.iter().map(|w| Note {
        short: clean(w),
        long: clean(w),
    }));
    out
}

/// What is true of this result only: the density it went through (or that one was given and not
/// needed), and a decimal that is not the whole value.
fn item_notes(o: &Outcome, digits: Digits, density_given: bool) -> Vec<Note> {
    let mut out = Vec::new();
    if let Some(d) = &o.density {
        let (name, value) = (density_label(d), density_value(d));
        out.push(Note {
            short: format!("density {name} {value} kg/m3"),
            // its source is in `sources`, once (ops::convert::sources)
            long: format!("density {name} {value} kg/m3; {}", clean(&d.conditions)),
        });
    } else if density_given {
        out.push(Note {
            short: "density not used".to_string(),
            long: "the density was not used: both units have the same dimension".to_string(),
        });
    }
    match digits {
        Digits::Whole => {}
        Digits::CutOff => out.push(Note {
            short: "cut off after 15 digits".to_string(),
            long: "the decimal is the first 15 digits of the value, cut off and not rounded; \
`exact` is the whole value"
                .to_string(),
        }),
        Digits::FromF64 => out.push(Note {
            short: "rounded".to_string(),
            long: "the decimal is the exact value rounded once to f64 (the value has pi or a \
power of ten)"
                .to_string(),
        }),
        // a kind added later is not the whole value until this says otherwise
        _ => out.push(Note {
            short: "approximate decimal".to_string(),
            long: "the decimal is not the whole value; `exact` is".to_string(),
        }),
    }
    out
}

/// `   [measured; density ...]` when a result is not a plain defined conversion, so a bare number
/// never hides an assumption; empty otherwise.
fn marker(o: &Outcome, notes: &[&Note]) -> String {
    let mut marks: Vec<&str> = Vec::new();
    let name = exactness(o).name();
    if name != "defined" {
        marks.push(name);
    }
    marks.extend(notes.iter().map(|n| n.short.as_str()));
    if marks.is_empty() {
        String::new()
    } else {
        format!("   [{}]", marks.join("; "))
    }
}

fn resolve(loaded: &Loaded, args: &Value) -> Result<Option<Density>, Fail> {
    arg(args, "density")
        .map(|spec| resolve_density(loaded, spec, "density: ").map_err(Fail::refusal))
        .transpose()
}

/// A failed conversion, with a hint that tells the model what to do next. Free text.
fn failure(e: &Error, loaded: &Loaded, from: &str, to: &str, density_given: bool) -> Fail {
    let mut parts: Vec<String> = Vec::new();
    if let Error::AmbiguousSymbol { symbol, .. } = e {
        if !e.candidates().is_empty() {
            let named: Vec<String> = e
                .candidates()
                .iter()
                .map(|id| {
                    loaded
                        .lib
                        .reg
                        .get(id)
                        .map_or_else(|| id.clone(), |u| format!("{id} ({})", clean(u.name())))
                })
                .collect();
            parts.push(format!(
                "'{}' is ambiguous: {}. Ask the user which one, or use an id; profiles can set a \
default ({}).",
                clean(symbol),
                named.join(", "),
                dimvexa_ops::load::bundled_names().join(", ")
            ));
        }
    }
    for hint in hints(e, from, to) {
        match hint {
            Hint::TemperatureScale { word } => {
                let (what, fix) = if word == "F" {
                    ("farad", "degF or °F")
                } else {
                    ("coulomb", "degC or °C")
                };
                parts.push(format!(
                    "'{word}' alone is the {what}, not a temperature scale; for the scale write {fix}."
                ));
            }
            Hint::NeedsDensity if !density_given => parts.push(
                "mass and volume need a density: pass your own number, density: \"998.2067kg/m3\", \
or a named one: profiles: [\"water\"], density: \"water_25C\"."
                    .to_string(),
            ),
            _ => {}
        }
    }
    let hint = (!parts.is_empty()).then(|| parts.join(" "));
    Fail::lib(e).with_hint(hint)
}

/// A conversion that worked, with its decimal.
struct Done {
    outcome: Outcome,
    decimal: String,
    digits: Digits,
    /// The `dimvexa.convert/3` object, built only for `detail: full`.
    full: Option<String>,
    density_given: bool,
}

impl Done {
    /// Every note of this result: the configs, then what is true of it only.
    fn notes(&self) -> Vec<Note> {
        let o = &self.outcome;
        let mut notes = config_notes(&o.configs, &o.warnings);
        notes.extend(item_notes(o, self.digits, self.density_given));
        notes
    }
}

/// Converts one value completely: the result, its decimal and, for `full`, its document. Any of
/// these failing is a failure of this conversion.
fn convert_one(
    loaded: &Loaded,
    (value, from, to): (&str, &str, &str),
    density: Option<&Density>,
    detail: Detail,
) -> Result<Done, Fail> {
    let fail = |e: &Error| failure(e, loaded, from, to, density.is_some());
    let outcome = compute(loaded, value, from, to, density).map_err(|e| fail(&e))?;
    let (decimal, digits) = decimal(&outcome).map_err(|e| fail(&e))?;
    let full = if detail == Detail::Full {
        Some(render_json(&outcome).map_err(|e| fail(&e))?)
    } else {
        None
    };
    Ok(Done {
        outcome,
        decimal,
        digits,
        full,
        density_given: density.is_some(),
    })
}

/// The compact object of one conversion.
fn compact(d: &Done) -> String {
    let o = &d.outcome;
    let notes = d.notes();
    let long: Vec<&str> = notes.iter().map(|n| n.long.as_str()).collect();
    format!(
        "{{\"schema\":{},\"ok\":true,\"result\":{},\"exact\":{},\"exactness\":{},\"sources\":{},\
\"assumptions\":{},\"data_version\":{}}}",
        json_string(&schema_id("mcp-convert")),
        json_string(&format!("{} {}", d.decimal, o.to)),
        json_string(&o.exact.to_fraction_string()),
        json_string(exactness(o).name()),
        json_list(&sources(o)),
        json_list(&long),
        json_string(&dimvexa::data_version()),
    )
}

/// The one line of a conversion.
fn line(d: &Done) -> String {
    let notes = d.notes();
    let refs: Vec<&Note> = notes.iter().collect();
    format!(
        "{} {}{}",
        d.decimal,
        d.outcome.to,
        marker(&d.outcome, &refs)
    )
}

fn run_one(args: &Value, detail: Detail) -> Result<String, Fail> {
    let loaded = load_args(args)?;
    let density = resolve(&loaded, args)?;
    let get = |k: &str| arg(args, k).unwrap_or_default();
    let done = convert_one(
        &loaded,
        (get("value"), get("from"), get("to")),
        density.as_ref(),
        detail,
    )?;
    Ok(match detail {
        Detail::Result => line(&done),
        Detail::Compact => compact(&done),
        Detail::Full => done.full.unwrap_or_default(),
    })
}

/// Runs `convert` on checked arguments: the text to return and whether it is an error.
pub fn run(args: &Value) -> (String, bool) {
    let detail = detail_of(args);
    match run_one(args, detail) {
        Ok(text) => (text, false),
        Err(f) if detail == Detail::Full => (
            json_error(
                "convert",
                &f.code,
                &f.message,
                &f.candidates,
                &f.suggestions,
            ),
            true,
        ),
        Err(f) => (f.render("mcp-convert"), true),
    }
}

/// One item of a batch: its conversion, or why it failed, with what was asked.
struct Item {
    asked: (String, String, String),
    result: Result<Done, Fail>,
}

fn items_of(args: &Value, loaded: &Loaded, density: Option<&Density>, detail: Detail) -> Vec<Item> {
    let list = args.get("items").and_then(Value::as_array).unwrap_or(&[]);
    let mut seen: Vec<String> = Vec::new();
    list.iter()
        .map(|item| {
            let get = |k: &str| arg(item, k).unwrap_or_default();
            let (value, from, to) = (get("value"), get("from"), get("to"));
            let mut result = convert_one(loaded, (value, from, to), density, detail);
            // the same advice once is enough: a thousand items may share one symbol
            if let Err(f) = &mut result {
                if let Some(h) = f.hint.take() {
                    if !seen.contains(&h) {
                        seen.push(h.clone());
                        f.hint = Some(h);
                    }
                }
            }
            Item {
                asked: (value.to_string(), from.to_string(), to.to_string()),
                result,
            }
        })
        .collect()
}

fn batch_lines(items: &[Item], loaded: &Loaded, density_unused: bool) -> String {
    let mut out = String::new();
    let mut notes = config_notes(&loaded.configs, &loaded.lib.warnings);
    if density_unused {
        notes.push(unused_density_note());
    }
    if !notes.is_empty() {
        let shorts: Vec<&str> = notes.iter().map(|n| n.short.as_str()).collect();
        let _ = writeln!(out, "[{}]", shorts.join("; "));
    }
    for item in items {
        let (value, from, to) = &item.asked;
        match &item.result {
            Ok(d) => {
                let own = item_notes(&d.outcome, d.digits, false);
                let refs: Vec<&Note> = own.iter().collect();
                let _ = writeln!(
                    out,
                    "{} {} = {} {}{}",
                    clean(value),
                    clean(from),
                    d.decimal,
                    d.outcome.to,
                    marker(&d.outcome, &refs)
                );
            }
            Err(f) => {
                let _ = write!(
                    out,
                    "ERROR {} {} -> {}: {}: {}",
                    clean(value),
                    clean(from),
                    clean(to),
                    f.code,
                    f.message
                );
                if let Some(h) = &f.hint {
                    let _ = write!(out, " ({h})");
                }
                out.push('\n');
            }
        }
    }
    out.truncate(out.trim_end().len());
    out
}

fn unused_density_note() -> Note {
    Note {
        short: "density not used".to_string(),
        long: "the density was not used by any item: their units have the same dimension"
            .to_string(),
    }
}

/// The batch-level notes: what the configs say of every item, and a density no item needed.
fn batch_notes(loaded: &Loaded, density_unused: bool) -> Vec<Note> {
    let mut notes = config_notes(&loaded.configs, &loaded.lib.warnings);
    if density_unused {
        notes.push(unused_density_note());
    }
    notes
}

fn batch_compact(items: &[Item], loaded: &Loaded, density_unused: bool) -> String {
    let mut results: Vec<String> = Vec::new();
    let mut all_sources: Vec<String> = Vec::new();
    let mut failed = 0_usize;
    for item in items {
        match &item.result {
            Ok(d) => {
                let o = &d.outcome;
                let notes = item_notes(o, d.digits, false);
                let mut s = format!(
                    "{{\"ok\":true,\"result\":{},\"exact\":{},\"exactness\":{}",
                    json_string(&format!("{} {}", d.decimal, o.to)),
                    json_string(&o.exact.to_fraction_string()),
                    json_string(exactness(o).name())
                );
                if !notes.is_empty() {
                    let long: Vec<&str> = notes.iter().map(|n| n.long.as_str()).collect();
                    let _ = write!(s, ",\"assumptions\":{}", json_list(&long));
                }
                s.push('}');
                results.push(s);
                for src in sources(o) {
                    if !all_sources.contains(&src) {
                        all_sources.push(src);
                    }
                }
            }
            Err(f) => {
                failed = failed.saturating_add(1);
                results.push(format!("{{\"ok\":false,\"error\":{}}}", f.object()));
            }
        }
    }
    let notes = batch_notes(loaded, density_unused);
    let long: Vec<&str> = notes.iter().map(|n| n.long.as_str()).collect();
    format!(
        "{{\"schema\":{},\"ok\":true,\"failed\":{failed},\"results\":[{}],\"sources\":{},\
\"assumptions\":{},\"data_version\":{}}}",
        json_string(&schema_id("mcp-batch")),
        results.join(","),
        json_list(&all_sources),
        json_list(&long),
        json_string(&dimvexa::data_version()),
    )
}

fn batch_full(items: &[Item]) -> String {
    let mut results: Vec<String> = Vec::new();
    let mut failed = 0_usize;
    for item in items {
        match &item.result {
            Ok(d) => results.push(d.full.clone().unwrap_or_default()),
            Err(f) => {
                failed = failed.saturating_add(1);
                results.push(json_error(
                    "convert",
                    &f.code,
                    &f.message,
                    &f.candidates,
                    &f.suggestions,
                ));
            }
        }
    }
    format!(
        "{{\"schema\":{},\"ok\":true,\"failed\":{failed},\"results\":[{}]}}",
        json_string(&schema_id("mcp-batch")),
        results.join(",")
    )
}

fn run_many(args: &Value, detail: Detail) -> Result<String, Fail> {
    let loaded = load_args(args)?;
    let density = resolve(&loaded, args)?;
    let items = items_of(args, &loaded, density.as_ref(), detail);
    // a density that was given and that no item went through
    let density_unused = density.is_some()
        && items.iter().all(|i| {
            i.result
                .as_ref()
                .map_or(true, |d| d.outcome.density.is_none())
        });
    Ok(match detail {
        Detail::Result => batch_lines(&items, &loaded, density_unused),
        Detail::Compact => batch_compact(&items, &loaded, density_unused),
        Detail::Full => batch_full(&items),
    })
}

/// Runs `convert_batch` on checked arguments: the text to return and whether it is an error.
pub fn run_batch(args: &Value) -> (String, bool) {
    match run_many(args, detail_of(args)) {
        Ok(text) => (text, false),
        Err(f) => (f.render("mcp-batch"), true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::parse;

    fn call(args: &str) -> (String, bool) {
        let v = parse(args).unwrap();
        SPEC.check(&v).unwrap();
        run(&v)
    }

    fn batch(args: &str) -> (String, bool) {
        let v = parse(args).unwrap();
        BATCH_SPEC.check(&v).unwrap();
        run_batch(&v)
    }

    #[test]
    fn a_plain_conversion_is_one_exact_line() {
        let (text, is_error) = call(r#"{"value":"5","from":"gal_us","to":"L","detail":"result"}"#);
        assert!(!is_error);
        assert_eq!(text, "18.92705892 L");
    }

    #[test]
    fn a_json_number_is_read_as_its_text() {
        let (text, _) = call(r#"{"value":0.1,"from":"m","to":"cm","detail":"result"}"#);
        assert_eq!(text, "10 cm");
    }

    #[test]
    fn compact_has_the_exact_value_and_sources() {
        let (text, is_error) = call(r#"{"value":"5","from":"gal_us","to":"L"}"#);
        assert!(!is_error);
        let v = parse(&text).unwrap();
        assert_eq!(
            v.get("schema").and_then(Value::as_str),
            Some("dimvexa.mcp-convert/1")
        );
        assert_eq!(
            v.get("result").and_then(Value::as_str),
            Some("18.92705892 L")
        );
        assert_eq!(
            v.get("exact").and_then(Value::as_str),
            Some("473176473/25000000")
        );
        assert_eq!(v.get("exactness").and_then(Value::as_str), Some("defined"));
        assert_ne!(v.get("sources").unwrap().to_json(), "[]");
        assert_eq!(v.get("assumptions").unwrap().to_json(), "[]");
    }

    #[test]
    fn an_ambiguous_symbol_lists_candidates_and_a_hint() {
        let (text, is_error) = call(r#"{"value":"1","from":"ton","to":"kg"}"#);
        assert!(is_error);
        let v = parse(&text).unwrap();
        let e = v.get("error").unwrap();
        assert_eq!(
            e.get("code").and_then(Value::as_str),
            Some("ambiguous_symbol")
        );
        assert!(e.get("candidates").and_then(Value::as_array).unwrap().len() >= 2);
        let hint = e.get("hint").and_then(Value::as_str).unwrap();
        assert!(hint.contains("ton_short") && hint.contains("Ask the user"));
    }

    #[test]
    fn a_profile_resolves_the_symbol_and_the_result_says_so() {
        let (text, is_error) = call(
            r#"{"value":"1","from":"ton","to":"kg","profiles":["us-customary"],"detail":"result"}"#,
        );
        assert!(!is_error);
        assert_eq!(text, "907.18474 kg   [config bundled:us-customary]");
    }

    #[test]
    fn a_density_is_never_hidden() {
        let (text, is_error) = call(
            r#"{"value":"1","from":"L","to":"kg","density":"998.2067kg/m3","detail":"result"}"#,
        );
        assert!(!is_error);
        assert_eq!(
            text,
            "0.9982067 kg   [measured; density supplied by the caller 998.2067 kg/m3]"
        );
    }

    #[test]
    fn mass_to_volume_without_a_density_says_what_to_pass() {
        let (text, is_error) = call(r#"{"value":"1","from":"kg","to":"L"}"#);
        assert!(is_error);
        let e = parse(&text).unwrap();
        let e = e.get("error").unwrap();
        assert_eq!(
            e.get("code").and_then(Value::as_str),
            Some("dimension_mismatch")
        );
        assert!(
            e.get("hint")
                .and_then(Value::as_str)
                .unwrap()
                .contains("density")
        );
    }

    #[test]
    fn a_bare_temperature_letter_is_explained() {
        let (text, _) = call(r#"{"value":"1","from":"F","to":"K"}"#);
        assert!(text.contains("farad"), "{text}");
    }

    #[test]
    fn an_inline_config_applies_to_this_call_only() {
        let args = r#"{"value":"2","from":"mt","to":"kg","config":"[map]\nmt = \"tonne\"\n","detail":"result"}"#;
        let (text, is_error) = call(args);
        assert!(!is_error, "{text}");
        assert!(text.starts_with("2000 kg"), "{text}");
        assert!(text.contains("config inline"), "{text}");
        let (text, is_error) = call(r#"{"value":"2","from":"mt","to":"kg"}"#);
        assert!(is_error, "{text}");
    }

    #[test]
    fn a_profile_is_a_shipped_name_never_a_path() {
        for name in ["./us-customary.toml", "/etc/passwd", "../x", "nope"] {
            let (text, is_error) = call(&format!(
                r#"{{"value":"1","from":"m","to":"cm","profiles":["{name}"]}}"#
            ));
            assert!(is_error, "{name}");
            assert!(text.contains("no shipped profile named"), "{text}");
        }
    }

    #[test]
    fn a_bad_config_is_an_error_with_a_code() {
        let (text, is_error) =
            call(r#"{"value":"1","from":"m","to":"cm","config":"[[unit]]\nid = \"x\"\n"}"#);
        assert!(is_error);
        assert!(
            parse(&text)
                .unwrap()
                .get("error")
                .unwrap()
                .get("code")
                .is_some()
        );
    }

    #[test]
    fn the_description_names_the_shipped_profiles() {
        let d = description();
        assert!(d.contains("us-customary") && d.contains("imperial"));
    }

    #[test]
    fn a_batch_converts_every_item_and_reports_the_failed_ones_in_place() {
        let (text, is_error) = batch(
            r#"{"items":[{"value":"1","from":"in","to":"mm"},{"value":"1","from":"gal","to":"L"},{"value":"2","from":"ft","to":"m"}],"detail":"result"}"#,
        );
        assert!(!is_error, "{text}");
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3, "{text}");
        assert_eq!(lines[0], "1 in = 25.4 mm");
        assert!(
            lines[1].starts_with("ERROR 1 gal -> L: ambiguous_symbol"),
            "{text}"
        );
        assert_eq!(lines[2], "2 ft = 0.6096 m");
    }

    #[test]
    fn a_batch_says_its_config_once() {
        let (text, is_error) = batch(
            r#"{"items":[{"value":"1","from":"ton","to":"kg"},{"value":"2","from":"ton","to":"kg"}],"profiles":["us-customary"]}"#,
        );
        assert!(!is_error, "{text}");
        let v = parse(&text).unwrap();
        assert_eq!(
            v.get("schema").and_then(Value::as_str),
            Some("dimvexa.mcp-batch/1")
        );
        assert_eq!(v.get("failed").map(Value::to_json).as_deref(), Some("0"));
        let results = v.get("results").and_then(Value::as_array).unwrap();
        assert_eq!(results.len(), 2);
        assert_eq!(
            results[1].get("result").and_then(Value::as_str),
            Some("1814.36948 kg")
        );
        assert_eq!(text.matches("us-customary").count(), 1, "{text}");
    }

    #[test]
    fn a_batch_hints_once_per_kind_of_problem() {
        let (text, _) = batch(
            r#"{"items":[{"value":"1","from":"gal","to":"L"},{"value":"2","from":"gal","to":"L"}]}"#,
        );
        assert_eq!(text.matches("Ask the user").count(), 1, "{text}");
        assert!(text.contains("\"failed\":2"));
    }

    #[test]
    fn a_batch_full_holds_the_convert_documents() {
        let (text, _) = batch(r#"{"items":[{"value":"1","from":"in","to":"mm"}],"detail":"full"}"#);
        assert!(text.contains("dimvexa.convert/3"), "{text}");
    }

    #[test]
    fn a_batch_without_a_valid_config_fails_as_a_whole() {
        let (text, is_error) =
            batch(r#"{"items":[{"value":"1","from":"in","to":"mm"}],"profiles":["nope"]}"#);
        assert!(is_error);
        assert!(text.contains("no shipped profile named"), "{text}");
    }

    #[test]
    fn a_cut_off_decimal_says_so_and_a_rounded_one_says_that() {
        let (text, _) = call(r#"{"value":"1","from":"in","to":"yd","detail":"result"}"#);
        assert_eq!(text, "0.027777777777777 yd   [cut off after 15 digits]");
        let (text, _) = call(r#"{"value":"1","from":"in","to":"yd"}"#);
        assert!(
            text.contains("cut off and not rounded") && text.contains("1/36"),
            "{text}"
        );
        assert!(!text.contains("rounded once"), "{text}");
        let (text, _) = call(r#"{"value":"1","from":"rad","to":"deg","detail":"result"}"#);
        assert!(
            text.contains("[rounded]") && !text.contains("cut off"),
            "{text}"
        );
    }

    #[test]
    fn a_density_that_was_not_needed_is_said() {
        let (text, is_error) = call(
            r#"{"value":"1","from":"m","to":"cm","density":"998.2067kg/m3","detail":"result"}"#,
        );
        assert!(!is_error);
        assert_eq!(text, "100 cm   [density not used]");
    }

    #[test]
    fn a_batch_names_the_items_that_used_the_density_and_a_density_none_used() {
        let (text, _) = batch(
            r#"{"items":[{"value":"1","from":"L","to":"kg"},{"value":"1","from":"m","to":"cm"}],"density":"998.2067kg/m3"}"#,
        );
        let v = parse(&text).unwrap();
        let results = v.get("results").and_then(Value::as_array).unwrap();
        assert!(
            results[0]
                .to_json()
                .contains("density supplied by the caller"),
            "{text}"
        );
        assert!(results[1].get("assumptions").is_none(), "{text}");
        assert_eq!(v.get("assumptions").unwrap().to_json(), "[]", "{text}");
        let (text, _) =
            batch(r#"{"items":[{"value":"1","from":"m","to":"cm"}],"density":"998.2067kg/m3"}"#);
        assert!(
            text.contains("the density was not used by any item"),
            "{text}"
        );
        let (text, _) = batch(
            r#"{"items":[{"value":"1","from":"m","to":"cm"}],"density":"998.2067kg/m3","detail":"result"}"#,
        );
        assert!(text.starts_with("[density not used]"), "{text}");
    }

    #[test]
    fn a_vanishing_value_is_never_shown_as_zero_in_any_detail() {
        // 1/(2^127 - 1): 15 digits cut off would show only zeros, so the decimal is the value
        // rounded to f64 (scientific notation), marked, and the fraction is the whole value
        let cfg = r#"[[unit]]\nid = \"tiny\"\nbase = \"m\"\nfactor = \"1/170141183460469231731687303715884105727\"\nexactness = \"defined\"\nsource = \"test\"\n"#;
        let items = r#"[{"value":"1","from":"in","to":"mm"},{"value":"1","from":"tiny","to":"m"}]"#;
        let (lines, _) = batch(&format!(
            r#"{{"items":{items},"config":"{cfg}","detail":"result"}}"#
        ));
        assert!(
            lines.contains("1 tiny = 5.877471754111438e-39 m   [rounded]"),
            "{lines}"
        );
        assert!(!lines.contains("0.000000000000000"), "{lines}");
        let (json, is_error) = batch(&format!(r#"{{"items":{items},"config":"{cfg}"}}"#));
        assert!(!is_error);
        assert!(
            json.contains("1/170141183460469231731687303715884105727"),
            "{json}"
        );
        assert!(json.contains("5.877471754111438e-39 m"), "{json}");
        assert!(json.contains("rounded once to f64"), "{json}");
    }

    #[test]
    fn a_batch_full_item_is_the_convert_document() {
        let (text, _) = batch(r#"{"items":[{"value":"1","from":"in","to":"mm"}],"detail":"full"}"#);
        let v = parse(&text).unwrap();
        let first = &v.get("results").and_then(Value::as_array).unwrap()[0];
        assert_eq!(
            first.get("schema").and_then(Value::as_str),
            Some("dimvexa.convert/3")
        );
        assert_eq!(first.get("ok"), Some(&Value::Bool(true)));
    }

    /// A value whose decimal overflows `u128` while its `f64` exists (about 0.5, with a
    /// denominator of 2^127 - 1): the conversion works, the 15 digits cannot be written.
    const NO_DECIMAL: &str =
        "85070591730234615865843651857942052863/170141183460469231731687303715884105727";

    #[test]
    fn an_item_whose_decimal_overflows_is_reported_in_place_and_the_others_survive() {
        let items = format!(
            r#"[{{"value":"1","from":"in","to":"mm"}},{{"value":"{NO_DECIMAL}","from":"m","to":"m"}},{{"value":"2","from":"in","to":"mm"}}]"#
        );
        // the single conversion fails as a whole, with a code
        let (text, is_error) = call(&format!(
            r#"{{"value":"{NO_DECIMAL}","from":"m","to":"m","detail":"result"}}"#
        ));
        assert!(is_error, "{text}");
        assert!(text.contains("\"code\":\"overflow\""), "{text}");
        for detail in ["result", "compact", "full"] {
            let (text, is_error) = batch(&format!(r#"{{"items":{items},"detail":"{detail}"}}"#));
            assert!(!is_error, "{detail}: the call as a whole works: {text}");
            assert!(
                text.contains("25.4") && text.contains("50.8"),
                "{detail}: {text}"
            );
            assert!(
                text.contains("overflow"),
                "{detail}: the item says why: {text}"
            );
        }
        let (text, _) = batch(&format!(r#"{{"items":{items}}}"#));
        assert!(text.contains("\"failed\":1"), "{text}");
        let v = parse(&text).unwrap();
        let results = v.get("results").and_then(Value::as_array).unwrap();
        assert_eq!(results[0].get("ok"), Some(&Value::Bool(true)));
        assert_eq!(results[1].get("ok"), Some(&Value::Bool(false)));
        assert_eq!(results[2].get("ok"), Some(&Value::Bool(true)));
    }

    #[test]
    fn the_density_source_is_said_once() {
        let (text, is_error) = call(
            r#"{"value":"2","from":"kg","to":"L","density":"water_25C","profiles":["water"]}"#,
        );
        assert!(!is_error, "{text}");
        assert_eq!(
            text.matches("Tanaka").count(),
            1,
            "the source is in `sources` only: {text}"
        );
        let v = parse(&text).unwrap();
        let assumptions = v.get("assumptions").unwrap().to_json();
        assert!(
            assumptions.contains("density water_25C 997.04702 kg/m3"),
            "{assumptions}"
        );
        assert!(
            assumptions.contains("101.325 kPa"),
            "the conditions stay: {assumptions}"
        );
        assert!(!assumptions.contains("source:"), "{assumptions}");
        let sources = v.get("sources").unwrap().to_json();
        assert!(
            sources.contains("Tanaka") && sources.contains("(density water_25C)"),
            "{sources}"
        );
    }

    #[test]
    fn the_unit_arguments_say_symbols_are_case_sensitive() {
        for spec in [&SPEC, &BATCH_SPEC] {
            let schema = spec.input_schema();
            assert!(schema.contains("case-sensitive"), "{}: {schema}", spec.name);
        }
        // and what the error says, so a model that wrote `l` corrects itself in one step
        let (text, is_error) = call(r#"{"value":"1","from":"m","to":"l"}"#);
        assert!(is_error && text.contains("did you mean: L"), "{text}");
    }
}
