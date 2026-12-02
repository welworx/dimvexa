// SPDX-License-Identifier: MIT OR Apache-2.0
//! `dimvexa convert`: how the result is printed (text), and how a failure is. The conversion and
//! its JSON document are `dimvexa_ops::convert`.
// Private module: `pub` here is crate-visible, and the two visibility lints disagree about it.
#![allow(unreachable_pub)]

use crate::args::Args;
use crate::color::{BOLD_GREEN, CYAN, RESET};
use dimvexa::Error;
use dimvexa_ops::convert::{Hint, Outcome, hints};
use dimvexa_ops::json::{f64_text, json_error};
use std::io::Write;

pub fn render_text(o: &Outcome, exact: bool, color: bool) -> String {
    let value = if exact {
        // The symbolic exact value and the result rounded once to the nearest f64 (ADR-018).
        // A whole number is its own decimal, so it is printed once, without "/1".
        match o.exact.folded() {
            Ok(w) if w.is_integer() && !w.has_exponents() => w.num().to_string(),
            _ => format!("{} = {}", o.exact.to_fraction_string(), f64_text(o.approx)),
        }
    } else {
        f64_text(o.approx)
    };
    if color {
        format!("{BOLD_GREEN}{value}{RESET} {CYAN}{}{RESET}", o.to)
    } else {
        format!("{value} {}", o.to)
    }
}

pub fn fail(args: &Args, e: &Error, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    if args.json {
        let _ = writeln!(
            out,
            "{}",
            json_error(
                "convert",
                e.code(),
                &e.to_string(),
                e.candidates(),
                e.suggestions()
            )
        );
    } else {
        let _ = writeln!(err, "error[{}]: {e}", e.code());
        for hint in hints(e, &args.from, &args.to) {
            match hint {
                Hint::TemperatureScale { word } => {
                    let (what, fix) = if word == "F" {
                        ("farad", "degF or °F")
                    } else {
                        ("coulomb", "degC or °C")
                    };
                    let _ = writeln!(
                        err,
                        "hint: '{word}' alone is the {what}, not a temperature scale; for the scale write {fix}"
                    );
                }
                Hint::NeedsDensity if args.density.is_none() => {
                    let _ = writeln!(
                        err,
                        "hint: mass and volume need a density. Pass your own number, for example \
--const 998.2067kg/m3, or a named one: --config water --const water_25C \
(docs/adr/014-one-config-mechanism.md)"
                    );
                }
                _ => {}
            }
        }
    }
    1
}
