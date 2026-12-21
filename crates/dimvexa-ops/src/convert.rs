// SPDX-License-Identifier: MIT OR Apache-2.0
//! `convert`: one exact conversion, its facts and its JSON document (`dimvexa.convert/3`).

use crate::json::{configs_json, f64_text, json_list, json_string, schema_id};
use crate::load::Loaded;
use dimvexa::{Conversion, Dim, Error, Exactness, Ratio, UnitExpr};
use dimvexa_config::{Density, DensityError};

/// Everything computed for a successful conversion, before formatting.
#[derive(Debug, Clone)]
pub struct Outcome {
    /// The value as the caller wrote it.
    pub value: String,
    /// `(origin, hash)` of each config in effect.
    pub configs: Vec<(String, String)>,
    /// What a later config replaced from an earlier one.
    pub warnings: Vec<String>,
    /// The density the conversion went through, if it needed one.
    pub density: Option<Density>,
    /// The unit converted from.
    pub from: UnitExpr,
    /// The unit converted to.
    pub to: UnitExpr,
    /// The conversion between them.
    pub conv: Conversion,
    /// The exact result.
    pub exact: Ratio,
    /// The exact result rounded once to the nearest `f64` (the exact path is always used).
    pub approx: f64,
}

/// Converts `value` from `from` to `to` on the exact path. A density is used only when asked for
/// and only when the plain conversion is refused for lack of one; otherwise the ordinary exact
/// conversion stands.
///
/// # Errors
///
/// The library's error: a bad number or unit, an ambiguous symbol, a dimension mismatch,
/// overflow.
///
/// # Examples
///
/// ```
/// let loaded = dimvexa_ops::load::load(&[])?;
/// let o = dimvexa_ops::convert::compute(&loaded, "5", "gal_us", "L", None)?;
/// assert_eq!(o.exact.to_fraction_string(), "473176473/25000000");
/// # Ok::<(), dimvexa::Error>(())
/// ```
pub fn compute(
    loaded: &Loaded,
    value: &str,
    from: &str,
    to: &str,
    density: Option<&Density>,
) -> Result<Outcome, Error> {
    let reg = &loaded.lib.reg;
    let number = Ratio::parse_expression(value, dimvexa::CONSTANTS)?;
    let from = reg.parse(from)?;
    let to = reg.parse(to)?;
    let (conv, used) = match (Conversion::between(&from, &to), density) {
        (Ok(conv), _) => (conv, None),
        (Err(Error::DimensionMismatch { .. }), Some(d)) => (d.conversion(&from, &to)?, Some(d)),
        (Err(e), _) => return Err(e),
    };
    let exact = conv.apply_exact(number)?;
    let approx = exact.to_f64()?;
    Ok(Outcome {
        value: value.to_string(),
        configs: loaded.configs.clone(),
        warnings: loaded.lib.warnings.clone(),
        density: used.cloned(),
        from,
        to,
        conv,
        exact,
        approx,
    })
}

/// What the decimal of a result is, so a text can say it truthfully.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Digits {
    /// The whole value: it ends within 15 digits (`0.25`).
    Whole,
    /// The first 15 digits of a longer expansion, cut off and not rounded (`1/36` is
    /// `0.027777777777777`); the exact fraction is the whole value.
    CutOff,
    /// The exact value rounded once to the nearest `f64`: the value has pi or a power of ten,
    /// which has no finite expansion in the fraction.
    FromF64,
}

/// The decimal of the result (15 digits) and what kind of decimal it is.
///
/// # Errors
///
/// The library's error when the exact value has no decimal and no `f64` fallback applies.
///
/// # Examples
///
/// ```
/// use dimvexa_ops::convert::{Digits, compute, decimal};
/// let loaded = dimvexa_ops::load::load(&[])?;
/// let o = compute(&loaded, "1", "in", "yd", None)?;
/// assert_eq!(decimal(&o)?, ("0.027777777777777".to_string(), Digits::CutOff));
/// // a tiny value is never shown as zero
/// let ev = compute(&loaded, "1", "eV", "J", None)?;
/// assert_eq!(decimal(&ev)?, ("1.602176634e-19".to_string(), Digits::FromF64));
/// # Ok::<(), dimvexa::Error>(())
/// ```
pub fn decimal(o: &Outcome) -> Result<(String, Digits), Error> {
    match o.exact.to_decimal(15) {
        Ok((text, true)) => Ok((text, Digits::Whole)),
        // 15 digits cut off a tiny value (`1 eV` is 1.6e-19 J) leave only zeros: show the
        // value rounded to f64 instead of a nonzero value that reads as zero.
        Ok((text, false))
            if !o.exact.is_zero() && !text.bytes().any(|b| matches!(b, b'1'..=b'9')) =>
        {
            Ok((f64_text(o.approx), Digits::FromF64))
        }
        Ok((text, false)) => Ok((text, Digits::CutOff)),
        Err(_) if o.exact.pi_exp() != 0 || o.exact.ten_exp() != 0 => {
            Ok((f64_text(o.approx), Digits::FromF64))
        }
        Err(e) => Err(e),
    }
}

/// How firm the result is: the combination of both units and the density, if one was used.
#[must_use]
pub fn exactness(o: &Outcome) -> Exactness {
    let plain = o.from.exactness().combine(o.to.exactness());
    o.density
        .as_ref()
        .map_or(plain, |d| plain.combine(d.exactness()))
}

/// The primary sources of the result: both units, then the density.
#[must_use]
pub fn sources(o: &Outcome) -> Vec<String> {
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

/// The `dimvexa.convert/3` object of a successful conversion.
///
/// # Errors
///
/// As [`decimal`].
pub fn render_json(o: &Outcome) -> Result<String, Error> {
    let (decimal, digits) = decimal(o)?;
    let dims: Vec<String> =
        o.to.dim()
            .exponents()
            .iter()
            .map(ToString::to_string)
            .collect();
    let packs: Vec<&str> = dimvexa::PACKS.to_vec();
    Ok(format!(
        "{{\"schema\":{},\"ok\":true,\
\"input\":{{\"value\":{},\"unit\":{}}},\
\"output\":{{\"value\":{},\"unit\":{},\"f64\":{},\"truncated\":{}}},\
\"exact\":{{\"value\":{},\"decimal\":{},\"factor\":{},\"offset\":{}}},\
\"exactness\":{},\"dimension\":[{}],\"kind\":{},\"quantity_kind\":{},\
\"packs\":{},\"data_version\":{},\"sources\":{},\"config\":{},\"density\":{},\"warnings\":{}}}",
        json_string(&schema_id("convert")),
        json_string(&o.value),
        json_string(&o.from.to_string()),
        json_string(&decimal),
        json_string(&o.to.to_string()),
        f64_text(o.approx),
        digits != Digits::Whole,
        json_string(&o.exact.to_fraction_string()),
        json_string(&f64_text(o.approx)),
        json_string(&o.conv.factor().to_fraction_string()),
        json_string(&o.conv.offset().to_fraction_string()),
        json_string(exactness(o).name()),
        dims.join(","),
        json_string(o.conv.shape().name()),
        json_string(o.to.kind().name()),
        json_list(&packs),
        json_string(&dimvexa::data_version()),
        json_list(&sources(o)),
        configs_json(&o.configs),
        o.density
            .as_ref()
            .map_or_else(|| "null".to_string(), density_json),
        json_list(&o.warnings),
    ))
}

/// The JSON object describing a density: everything a reader needs to judge the assumption.
#[must_use]
pub fn density_json(b: &Density) -> String {
    format!(
        "{{\"name\":{},\"kind\":{},\"value\":{},\"unit\":{},\"conditions\":{},\"source\":{},\"file\":{},\"line\":{}}}",
        json_string(&b.name),
        json_string("density"),
        json_string(&b.value.to_fraction_string()),
        json_string("kg/m3"),
        json_string(&b.conditions),
        json_string(&b.source),
        json_string(&b.origin),
        b.line
    )
}

/// The value of a density as text: a short decimal, or the exact fraction when the decimal is
/// not the whole value, so a note never reads as a different number.
#[must_use]
pub fn density_value(b: &Density) -> String {
    match b.value.to_decimal(15) {
        Ok((decimal, true)) => decimal,
        Ok((decimal, false)) => format!("{} (about {decimal})", b.value.to_fraction_string()),
        Err(_) => b.value.to_fraction_string(),
    }
}

/// How to name a density in a sentence: the caller's own number (the library names it
/// `--const`) is "supplied by the caller", a named constant is its name.
#[must_use]
pub fn density_label(b: &Density) -> String {
    if b.name == "--const" {
        "supplied by the caller".to_string()
    } else {
        plain_text(&b.name)
    }
}

/// Why a density could not be had, in terms both front ends need.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// The stable error code, or `usage` for a name that is no density.
    pub code: String,
    /// What was wrong.
    pub message: String,
    /// Unit ids to choose from, for an ambiguous symbol in the caller's own number.
    pub candidates: Vec<String>,
    /// Close matches, or the densities that exist.
    pub suggestions: Vec<String>,
    /// A problem with the call (a name that is no density) rather than with the library's input:
    /// the command line exits 2 for it, 1 otherwise.
    pub usage: bool,
}

/// Resolves a density argument: the caller's own number or the name of a density constant.
///
/// The number is written `998.2067kg/m3`. `lib_prefix` is what the front end puts before the
/// library's message about a bad number (`--const: ` on the command line).
///
/// # Errors
///
/// A [`Refusal`] for a name that is no density, or a number the library refuses.
///
/// # Examples
///
/// ```
/// let loaded = dimvexa_ops::load::load(&[])?;
/// assert!(dimvexa_ops::convert::resolve_density(&loaded, "998.2067kg/m3", "").is_ok());
/// let r = dimvexa_ops::convert::resolve_density(&loaded, "water_25C", "").unwrap_err();
/// assert!(r.usage);
/// # Ok::<(), dimvexa::Error>(())
/// ```
pub fn resolve_density(loaded: &Loaded, spec: &str, lib_prefix: &str) -> Result<Density, Refusal> {
    loaded.lib.resolve_density(spec).map_err(|e| match e {
        DensityError::Unknown { message, known } => Refusal {
            code: "usage".to_string(),
            message,
            candidates: Vec::new(),
            suggestions: known,
            usage: true,
        },
        DensityError::Lib(e) => Refusal {
            code: e.code().to_string(),
            message: format!("{lib_prefix}{e}"),
            candidates: e.candidates().to_vec(),
            suggestions: e.suggestions().to_vec(),
            usage: false,
        },
        _ => Refusal {
            code: "usage".to_string(),
            message: "unusable density".to_string(),
            candidates: Vec::new(),
            suggestions: Vec::new(),
            usage: true,
        },
    })
}

/// Replaces control characters with spaces, so text from a config cannot break a line or a
/// table.
#[must_use]
pub fn plain_text(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// One line for people: the assumption behind a result that used a density. Text from the
/// config has its control characters replaced.
#[must_use]
pub fn density_note(b: &Density) -> String {
    let at = if b.line == 0 {
        plain_text(&b.origin)
    } else {
        format!("{}:{}", plain_text(&b.origin), b.line)
    };
    format!(
        "note: used density {} ({} {}; {}; source: {}; {})",
        plain_text(&b.name),
        density_value(b),
        "kg/m3",
        plain_text(&b.conditions),
        plain_text(&b.source),
        at
    )
}

/// A fact about a failed conversion that tells the caller what to do next. The front ends word
/// it with their own option names.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Hint {
    /// A bare `F` or `C` beside a temperature (or beside another bare `F` or `C`) is almost
    /// always a temperature scale: `F` alone is the farad, `C` the coulomb.
    TemperatureScale {
        /// `"F"` or `"C"`.
        word: &'static str,
    },
    /// Mass and volume need a density the caller supplies (ADR-001).
    NeedsDensity,
}

/// The hints for a failed conversion of `from_text` to `to_text`.
///
/// # Examples
///
/// ```
/// use dimvexa_ops::convert::{Hint, hints};
/// let loaded = dimvexa_ops::load::load(&[])?;
/// let err = dimvexa_ops::convert::compute(&loaded, "1", "kg", "L", None).unwrap_err();
/// assert_eq!(hints(&err, "kg", "L"), [Hint::NeedsDensity]);
/// # Ok::<(), dimvexa::Error>(())
/// ```
#[must_use]
pub fn hints(e: &Error, from_text: &str, to_text: &str) -> Vec<Hint> {
    let mut out = Vec::new();
    let Error::DimensionMismatch { from, to } = e else {
        return out;
    };
    let bare = |w: &str| match w {
        "F" => Some("F"),
        "C" => Some("C"),
        _ => None,
    };
    for (word, other, other_word) in [(to_text, *from, from_text), (from_text, *to, to_text)] {
        if let Some(w) = bare(word) {
            if other == Dim::K || bare(other_word).is_some() {
                out.push(Hint::TemperatureScale { word: w });
            }
        }
    }
    if Density::density_needed(*from, *to) {
        out.push(Hint::NeedsDensity);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// About 0.5 with a denominator of 2^127 - 1: the remainder times ten does not fit.
    const NO_DECIMAL: &str =
        "85070591730234615865843651857942052863/170141183460469231731687303715884105727";

    #[test]
    fn a_value_can_convert_and_still_have_no_decimal() {
        let loaded = crate::load::load(&[]).unwrap();
        let o = compute(&loaded, NO_DECIMAL, "m", "m", None).unwrap();
        assert!(
            (o.approx - 0.5).abs() < 1e-12,
            "the f64 exists: {}",
            o.approx
        );
        assert_eq!(decimal(&o).unwrap_err().code(), "overflow");
        // so the whole document cannot be written either, and says the same
        assert_eq!(render_json(&o).unwrap_err().code(), "overflow");
    }

    #[test]
    fn the_kinds_of_decimal_are_told_apart() {
        let loaded = crate::load::load(&[]).unwrap();
        let kind = |value: &str, from: &str, to: &str| {
            decimal(&compute(&loaded, value, from, to, None).unwrap())
                .unwrap()
                .1
        };
        assert_eq!(kind("1", "m", "cm"), Digits::Whole);
        assert_eq!(kind("1", "in", "yd"), Digits::CutOff);
        assert_eq!(kind("1", "rad", "deg"), Digits::FromF64);
    }
}
