// SPDX-License-Identifier: MIT OR Apache-2.0
//! The `convert` tool (ADR-034): one conversion, with a config that lives for this call only.
//!
//! The steps are the CLI's (`dimvexa convert`): parse the value and both units, convert exactly,
//! fall back to a density the caller supplied when mass and volume meet. The `full` output is
//! the `dimvexa.convert/3` object byte for byte, and a test compares it with the CLI.
// Private module: `pub` here is crate-visible, and the two visibility lints disagree about it.
#![allow(unreachable_pub)]

use crate::json::{Value, quote, quote_list};
use crate::spec::{Kind, Param, ToolSpec};
use dimvexa::{Conversion, Error, Ratio, Registry, UnitExpr};
use dimvexa_config::{Config, Density, DensityError, Loaded};
use std::fmt::Write as _;

/// The schema id of the compact result.
pub const COMPACT_SCHEMA: &str = "dimvexa.mcp-convert/1";
/// The schema id of the full result (the CLI's).
const FULL_SCHEMA: &str = "dimvexa.convert/3";
/// The longest inline config, in bytes.
pub const MAX_CONFIG_BYTES: usize = 64 * 1024;

pub const SPEC: ToolSpec = ToolSpec {
    name: "convert",
    title: "Convert a value between units",
    params: &[
        Param {
            name: "value",
            kind: Kind::TextOrNumber,
            required: true,
            one_of: &[],
            max_chars: 256,
            max_items: 0,
            doc: "The number to convert, as a string or a JSON number: \"5\", \"0.1\", \"1/3\", \"pi/2\".",
        },
        Param {
            name: "from",
            kind: Kind::Text,
            required: true,
            one_of: &[],
            max_chars: 256,
            max_items: 0,
            doc: "The unit or unit expression to convert from: \"m/s\", \"kW*h\", \"psi\", \"gal_us\".",
        },
        Param {
            name: "to",
            kind: Kind::Text,
            required: true,
            one_of: &[],
            max_chars: 256,
            max_items: 0,
            doc: "The unit or unit expression to convert to.",
        },
        Param {
            name: "detail",
            kind: Kind::Text,
            required: false,
            one_of: &["result", "compact", "full"],
            max_chars: 16,
            max_items: 0,
            doc: "result: one line. compact (default): small JSON with the exact value and sources. full: the whole dimvexa.convert/3 object.",
        },
        Param {
            name: "profiles",
            kind: Kind::TextList,
            required: false,
            one_of: &[],
            max_chars: 64,
            max_items: 8,
            doc: "Names of shipped configs that fix ambiguous symbols, for example us-customary or imperial.",
        },
        Param {
            name: "density",
            kind: Kind::Text,
            required: false,
            one_of: &[],
            max_chars: 256,
            max_items: 0,
            doc: "A density, for mass <-> volume only: your own number \"998.2067kg/m3\", or the name of a constant such as water_25C (needs profiles:[\"water\"]).",
        },
        Param {
            name: "config",
            kind: Kind::Text,
            required: false,
            one_of: &[],
            max_chars: MAX_CONFIG_BYTES,
            max_items: 0,
            doc: "A config in TOML for this call only, nothing is stored: [map] mt = \"tonne\" names a unit; [[unit]] and [[constant]] define your own, each with a source.",
        },
    ],
};

/// The tool description: the manual an LLM reads, built from the data so it cannot go stale.
pub fn description() -> String {
    let profiles: Vec<&str> = dimvexa_config::BUNDLED.iter().map(|b| b.name).collect();
    format!(
        "Convert a value from one unit to another with exact, cited factors. Use this instead of \
doing the arithmetic yourself. An ambiguous symbol ('gal', 'ton') is an error that lists the \
candidate ids: ask the user, or pick an id only when the context settles it and say so; never \
guess. Mass <-> volume needs a density from the caller (density). profiles ({}) or config give \
this call its own vocabulary; nothing is stored and nothing is read from disk. detail 'result' \
returns one line, 'compact' (default) a small JSON object with the exact value and sources, \
'full' the dimvexa.convert/3 object. Tell the user every assumption that comes back (density, \
config, measured).",
        profiles.join(", ")
    )
}

/// How much to return.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Detail {
    Result,
    Compact,
    Full,
}

/// The checked arguments.
struct Args<'a> {
    value: &'a str,
    from: &'a str,
    to: &'a str,
    detail: Detail,
    profiles: Vec<&'a str>,
    density: Option<&'a str>,
    config: Option<&'a str>,
}

fn text(v: &Value) -> Option<&str> {
    match v {
        Value::String(s) | Value::Number(s) => Some(s),
        _ => None,
    }
}

impl<'a> Args<'a> {
    /// Reads arguments that already passed [`SPEC`]'s check.
    fn from_value(args: &'a Value) -> Self {
        let get = |k: &str| args.get(k).and_then(text).unwrap_or_default();
        Self {
            value: get("value"),
            from: get("from"),
            to: get("to"),
            detail: match get("detail") {
                "result" => Detail::Result,
                "full" => Detail::Full,
                _ => Detail::Compact,
            },
            profiles: args
                .get("profiles")
                .and_then(Value::as_array)
                .map(|items| items.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default(),
            density: args.get("density").and_then(Value::as_str),
            config: args.get("config").and_then(Value::as_str),
        }
    }
}

/// Why a conversion failed.
struct Fail {
    code: String,
    message: String,
    candidates: Vec<String>,
    suggestions: Vec<String>,
    hint: Option<String>,
}

impl Fail {
    fn lib(e: &Error) -> Self {
        Self {
            code: e.code().to_string(),
            message: e.to_string(),
            candidates: e.candidates().to_vec(),
            suggestions: e.suggestions().to_vec(),
            hint: None,
        }
    }

    fn usage(message: String, suggestions: Vec<String>) -> Self {
        Self {
            code: "usage".to_string(),
            message,
            candidates: Vec::new(),
            suggestions,
            hint: None,
        }
    }
}

/// One thing the reader must know about a result: a short form for the one-line result and a
/// long one for the compact object.
struct Note {
    short: String,
    long: String,
}

impl Note {
    fn same(text: String) -> Self {
        Self {
            short: text.clone(),
            long: text,
        }
    }
}

/// Everything computed for a successful conversion.
struct Outcome {
    value: String,
    configs: Vec<(String, String)>,
    warnings: Vec<String>,
    density: Option<Density>,
    from: UnitExpr,
    to: UnitExpr,
    conv: Conversion,
    exact: Ratio,
    approx: f64,
}

/// Runs the tool on checked arguments: the text to return and whether it is an error.
pub fn run(args: &Value) -> (String, bool) {
    let a = Args::from_value(args);
    match convert(&a) {
        Ok(o) => match render_ok(&o, a.detail) {
            Ok(text) => (text, false),
            Err(e) => (render_fail(&Fail::lib(&e), a.detail), true),
        },
        Err(f) => (render_fail(&f, a.detail), true),
    }
}

/// A fresh registry with the profiles and the inline config applied: this call's own, dropped
/// when it ends. Nothing is read from disk: a profile is a shipped name or an error.
fn load(profiles: &[&str], config: Option<&str>) -> Result<(Loaded, Vec<(String, String)>), Fail> {
    let reg = dimvexa::registry().map_err(|e| Fail::lib(&e))?;
    let mut parsed: Vec<Config> = Vec::new();
    for name in profiles {
        let Some(bundled) = dimvexa_config::bundled(name) else {
            let names = dimvexa_config::BUNDLED.iter().map(|b| b.name.to_string());
            return Err(Fail::usage(
                format!("no shipped profile named '{}'", clean(name)),
                names.collect(),
            ));
        };
        parsed.push(bundled.config().map_err(|e| Fail::lib(&e))?);
    }
    if let Some(text) = config {
        if text.len() > MAX_CONFIG_BYTES {
            return Err(Fail::usage(
                format!("config is larger than {MAX_CONFIG_BYTES} bytes"),
                Vec::new(),
            ));
        }
        parsed.push(Config::parse(text, "inline").map_err(|e| Fail::lib(&e))?);
    }
    let builtin: Vec<&str> = dimvexa::CONSTANTS.iter().map(|c| c.id).collect();
    for cfg in &parsed {
        dimvexa_config::reject_builtin_constants(cfg, &builtin).map_err(|e| Fail::lib(&e))?;
    }
    let configs = parsed
        .iter()
        .map(|c| (c.origin().to_string(), c.hash().to_string()))
        .collect();
    let loaded =
        dimvexa_config::load(reg, &parsed, dimvexa::CONSTANTS).map_err(|e| Fail::lib(&e))?;
    Ok((loaded, configs))
}

fn resolve_density(loaded: &Loaded, spec: &str) -> Result<Density, Fail> {
    loaded.resolve_density(spec).map_err(|e| match e {
        DensityError::Unknown { message, known } => Fail::usage(message, known),
        DensityError::Lib(e) => {
            let mut f = Fail::lib(&e);
            f.message = format!("density: {}", f.message);
            f
        }
        _ => Fail::usage("unusable density".to_string(), Vec::new()),
    })
}

fn convert(a: &Args<'_>) -> Result<Outcome, Fail> {
    let (loaded, configs) = load(&a.profiles, a.config)?;
    let density = a.density.map(|s| resolve_density(&loaded, s)).transpose()?;
    let with_hint = |e: &Error| {
        let mut f = Fail::lib(e);
        f.hint = hint(e, &loaded.reg, a.density.is_some());
        f
    };
    let value = Ratio::parse_expression(a.value, dimvexa::CONSTANTS).map_err(|e| with_hint(&e))?;
    let from = loaded.reg.parse(a.from).map_err(|e| with_hint(&e))?;
    let to = loaded.reg.parse(a.to).map_err(|e| with_hint(&e))?;
    // A density is used only when the plain conversion is refused for want of one.
    let (conv, used) = match (Conversion::between(&from, &to), &density) {
        (Ok(conv), _) => (conv, None),
        (Err(Error::DimensionMismatch { .. }), Some(d)) => (
            d.conversion(&from, &to).map_err(|e| with_hint(&e))?,
            Some(d.clone()),
        ),
        (Err(e), _) => return Err(with_hint(&e)),
    };
    let exact = conv.apply_exact(value).map_err(|e| with_hint(&e))?;
    let approx = exact.to_f64().map_err(|e| with_hint(&e))?;
    Ok(Outcome {
        value: a.value.to_string(),
        configs,
        warnings: loaded.warnings.clone(),
        density: used,
        from,
        to,
        conv,
        exact,
        approx,
    })
}

/// A sentence that tells the model what to do next. Free text: it may change between releases.
fn hint(e: &Error, reg: &Registry, density_given: bool) -> Option<String> {
    match e {
        Error::AmbiguousSymbol { symbol, .. } if !e.candidates().is_empty() => {
            let named: Vec<String> = e
                .candidates()
                .iter()
                .map(|id| {
                    reg.get(id)
                        .map_or_else(|| id.clone(), |u| format!("{id} ({})", clean(u.name())))
                })
                .collect();
            let profiles: Vec<&str> = dimvexa_config::BUNDLED.iter().map(|b| b.name).collect();
            Some(format!(
                "'{}' is ambiguous: {}. Ask the user which one, or use an id; profiles can set a \
default ({}).",
                clean(symbol),
                named.join(", "),
                profiles.join(", ")
            ))
        }
        Error::DimensionMismatch { from, to } if Density::density_needed(*from, *to) => {
            if density_given {
                None
            } else {
                Some(
                    "mass and volume need a density: pass your own number, density: \
\"998.2067kg/m3\", or a named one: profiles: [\"water\"], density: \"water_25C\"."
                        .to_string(),
                )
            }
        }
        _ => None,
    }
}

/// Replaces control characters, so text from a config cannot break a line or a marker.
fn clean(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

fn decimal_of(o: &Outcome) -> Result<(String, bool), Error> {
    // A value with pi has no finite expansion: the decimal is then the result rounded once to
    // the nearest f64, and the second item says it is not the whole value.
    match o.exact.to_decimal(15) {
        Ok(d) => Ok(d),
        Err(_) if o.exact.pi_exp() != 0 || o.exact.ten_exp() != 0 => {
            Ok((dimvexa_calc::format_f64(o.approx), false))
        }
        Err(e) => Err(e),
    }
}

fn density_value(d: &Density) -> String {
    match d.value.to_decimal(15) {
        Ok((decimal, true)) => decimal,
        Ok((decimal, false)) => format!("{} (about {decimal})", d.value.to_fraction_string()),
        Err(_) => d.value.to_fraction_string(),
    }
}

fn notes(o: &Outcome, complete: bool) -> Vec<Note> {
    let mut out = Vec::new();
    for (origin, hash) in &o.configs {
        out.push(Note {
            short: format!("config {}", clean(origin)),
            long: format!("config {} {hash}", clean(origin)),
        });
    }
    if let Some(d) = &o.density {
        let name = if d.name == "--const" {
            "supplied by the caller".to_string()
        } else {
            clean(&d.name)
        };
        let value = density_value(d);
        out.push(Note {
            short: format!("density {name} {value} kg/m3"),
            long: format!(
                "density {name} {value} kg/m3; {}; source: {}",
                clean(&d.conditions),
                clean(&d.source)
            ),
        });
    }
    for w in &o.warnings {
        out.push(Note::same(clean(w)));
    }
    if !complete {
        out.push(Note {
            short: "rounded".to_string(),
            long: "the decimal is the exact value rounded once to f64 (the value has pi or a \
power of ten)"
                .to_string(),
        });
    }
    out
}

fn sources(o: &Outcome) -> Vec<String> {
    let mut sources: Vec<String> = o.from.sources().to_vec();
    for s in o.to.sources() {
        if !sources.contains(s) {
            sources.push(s.clone());
        }
    }
    if let Some(b) = &o.density {
        sources.push(format!("{} (density {})", b.source, b.name));
    }
    sources
}

fn render_ok(o: &Outcome, detail: Detail) -> Result<String, Error> {
    let (decimal, complete) = decimal_of(o)?;
    let plain = o.from.exactness().combine(o.to.exactness());
    let exactness = o
        .density
        .as_ref()
        .map_or(plain, |d| plain.combine(d.exactness()));
    let notes = notes(o, complete);
    Ok(match detail {
        Detail::Result => {
            let mut line = format!("{decimal} {}", o.to);
            let mut marks: Vec<String> = Vec::new();
            if exactness.name() != "defined" {
                marks.push(exactness.name().to_string());
            }
            marks.extend(notes.iter().map(|n| n.short.clone()));
            if !marks.is_empty() {
                let _ = write!(line, "   [{}]", marks.join("; "));
            }
            line
        }
        Detail::Compact => {
            let long: Vec<&str> = notes.iter().map(|n| n.long.as_str()).collect();
            format!(
                "{{\"schema\":{},\"ok\":true,\"result\":{},\"exact\":{},\"exactness\":{},\
\"sources\":{},\"assumptions\":{},\"data_version\":{}}}",
                quote(COMPACT_SCHEMA),
                quote(&format!("{decimal} {}", o.to)),
                quote(&o.exact.to_fraction_string()),
                quote(exactness.name()),
                quote_list(&sources(o)),
                quote_list(&long),
                quote(&dimvexa::data_version()),
            )
        }
        Detail::Full => full_json(o, &decimal, complete, exactness.name()),
    })
}

/// The `dimvexa.convert/3` object, as `dimvexa convert --json` prints it.
fn full_json(o: &Outcome, decimal: &str, complete: bool, exactness: &str) -> String {
    let dims: Vec<String> =
        o.to.dim()
            .exponents()
            .iter()
            .map(ToString::to_string)
            .collect();
    let packs: Vec<&str> = dimvexa::PACKS.to_vec();
    let configs: Vec<String> = o
        .configs
        .iter()
        .map(|(f, h)| format!("{{\"file\":{},\"hash\":{}}}", quote(f), quote(h)))
        .collect();
    let density = o.density.as_ref().map_or_else(
        || "null".to_string(),
        |b| {
            format!(
                "{{\"name\":{},\"kind\":\"density\",\"value\":{},\"unit\":\"kg/m3\",\
\"conditions\":{},\"source\":{},\"file\":{},\"line\":{}}}",
                quote(&b.name),
                quote(&b.value.to_fraction_string()),
                quote(&b.conditions),
                quote(&b.source),
                quote(&b.origin),
                b.line
            )
        },
    );
    format!(
        "{{\"schema\":{},\"ok\":true,\
\"input\":{{\"value\":{},\"unit\":{}}},\
\"output\":{{\"value\":{},\"unit\":{},\"f64\":{},\"truncated\":{}}},\
\"exact\":{{\"value\":{},\"decimal\":{},\"factor\":{},\"offset\":{}}},\
\"exactness\":{},\"dimension\":[{}],\"kind\":{},\"quantity_kind\":{},\
\"packs\":{},\"data_version\":{},\"sources\":{},\"config\":[{}],\"density\":{},\"warnings\":{}}}",
        quote(FULL_SCHEMA),
        quote(&o.value),
        quote(&o.from.to_string()),
        quote(decimal),
        quote(&o.to.to_string()),
        dimvexa_calc::format_f64(o.approx),
        !complete,
        quote(&o.exact.to_fraction_string()),
        quote(&dimvexa_calc::format_f64(o.approx)),
        quote(&o.conv.factor().to_fraction_string()),
        quote(&o.conv.offset().to_fraction_string()),
        quote(exactness),
        dims.join(","),
        quote(o.conv.shape().name()),
        quote(o.to.kind().name()),
        quote_list(&packs),
        quote(&dimvexa::data_version()),
        quote_list(&sources(o)),
        configs.join(","),
        density,
        quote_list(&o.warnings),
    )
}

fn render_fail(f: &Fail, detail: Detail) -> String {
    let mut error = format!(
        "{{\"code\":{},\"message\":{}",
        quote(&f.code),
        quote(&f.message)
    );
    if !f.candidates.is_empty() {
        let _ = write!(error, ",\"candidates\":{}", quote_list(&f.candidates));
    }
    if !f.suggestions.is_empty() {
        let _ = write!(error, ",\"suggestions\":{}", quote_list(&f.suggestions));
    }
    if detail != Detail::Full {
        if let Some(h) = &f.hint {
            let _ = write!(error, ",\"hint\":{}", quote(h));
        }
    }
    let schema = if detail == Detail::Full {
        FULL_SCHEMA
    } else {
        COMPACT_SCHEMA
    };
    format!(
        "{{\"schema\":{},\"ok\":false,\"error\":{error}}}}}",
        quote(schema)
    )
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
            Some(COMPACT_SCHEMA)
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
        let candidates = e.get("candidates").and_then(Value::as_array).unwrap();
        assert!(candidates.len() >= 2);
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
        let v = parse(&text).unwrap();
        let e = v.get("error").unwrap();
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
    fn an_inline_config_applies_to_this_call_only() {
        let args = r#"{"value":"2","from":"mt","to":"kg","config":"[map]\nmt = \"tonne\"\n","detail":"result"}"#;
        let (text, is_error) = call(args);
        assert!(!is_error, "{text}");
        assert!(text.starts_with("2000 kg"), "{text}");
        assert!(text.contains("config inline"), "{text}");
        // The next call has no such name.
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
        let v = parse(&text).unwrap();
        assert!(v.get("error").unwrap().get("code").is_some());
    }

    #[test]
    fn the_description_names_the_shipped_profiles() {
        let d = description();
        assert!(d.contains("us-customary") && d.contains("imperial"));
    }

    /// `detail: full` is the CLI's `--json` output byte for byte, so the two flows cannot
    /// drift apart unseen (ADR-034, OPEN 3).
    #[test]
    fn full_is_what_the_cli_prints() {
        let cases: [(&str, &[&str]); 8] = [
            (
                r#"{"value":"5","from":"gal_us","to":"L","detail":"full"}"#,
                &["convert", "5", "gal_us", "L", "--json"],
            ),
            (
                r#"{"value":"1","from":"ton","to":"kg","profiles":["us-customary"],"detail":"full"}"#,
                &[
                    "convert",
                    "1",
                    "ton",
                    "kg",
                    "--json",
                    "--config",
                    "us-customary",
                ],
            ),
            (
                r#"{"value":"1","from":"L","to":"kg","density":"998.2067kg/m3","detail":"full"}"#,
                &[
                    "convert",
                    "1",
                    "L",
                    "kg",
                    "--json",
                    "--const",
                    "998.2067kg/m3",
                ],
            ),
            (
                r#"{"value":"pi/2","from":"rad","to":"deg","detail":"full"}"#,
                &["convert", "pi/2", "rad", "deg", "--json"],
            ),
            (
                r#"{"value":"100","from":"degC","to":"degF","detail":"full"}"#,
                &["convert", "100", "degC", "degF", "--json"],
            ),
            (
                r#"{"value":"1","from":"gal","to":"L","detail":"full"}"#,
                &["convert", "1", "gal", "L", "--json"],
            ),
            (
                r#"{"value":"1","from":"kg","to":"L","detail":"full"}"#,
                &["convert", "1", "kg", "L", "--json"],
            ),
            (
                r#"{"value":"1","from":"nosuchunit","to":"L","detail":"full"}"#,
                &["convert", "1", "nosuchunit", "L", "--json"],
            ),
        ];
        for (mcp, cli) in cases {
            let (text, _) = call(mcp);
            let (mut out, mut err) = (Vec::new(), Vec::new());
            dimvexa_cli::run(cli.iter().map(ToString::to_string), &mut out, &mut err);
            let cli_text = String::from_utf8(out).unwrap();
            assert_eq!(text, cli_text.trim_end(), "{mcp}");
        }
    }
}
