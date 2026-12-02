// SPDX-License-Identifier: MIT OR Apache-2.0
//! `dimvexa calc`: an equation with units, exact where the mathematics is exact (ADR-030).
//!
//! The command holds no calculation logic: `dimvexa_ops::calc` evaluates the expression and
//! describes the result; this module prints it.
// Private module: `pub` here is crate-visible, and the two visibility lints disagree about it.
#![allow(unreachable_pub)]

use std::io::Write;

use dimvexa_calc::{Notation, Report};
use dimvexa_ops::calc::{CalcRequest, Failure, FailureAt, evaluate, merged_warnings, render_json};
use dimvexa_ops::json::json_error;

use crate::color::{BOLD_GREEN, CYAN, RESET};
use crate::load::{load, print_warnings, report_load_error};

/// What `dimvexa calc` was asked to do: the calculation, and whether to print JSON.
pub struct CalcCommand {
    /// The calculation (shared with the MCP server).
    pub request: CalcRequest,
    /// `--json`.
    pub json: bool,
}

fn render_text(r: &Report, exact: bool, notation: Notation, color: bool) -> String {
    let (value, text) = (
        r.number_text_in(exact, notation),
        r.text_in(exact, notation),
    );
    match (color, r.unit.is_empty()) {
        (true, true) => format!("{BOLD_GREEN}{value}{RESET}"),
        (true, false) => format!("{BOLD_GREEN}{value}{RESET} {CYAN}{}{RESET}", r.unit),
        (false, _) => text,
    }
}

/// Prints a failed calculation (JSON on stdout, text on stderr); returns the exit code 1.
fn fail(json: bool, failure: &Failure, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let e = &failure.error;
    // what to say before the message, with the command-line option names
    let prefix = match &failure.at {
        FailureAt::Var(name) => format!("--var {name}: "),
        FailureAt::To(unit) => format!("--to {unit}: "),
        FailureAt::Autoprefix => "--autoprefix: ".to_string(),
        _ => String::new(),
    };
    let message = format!("{prefix}{e}");
    if json {
        let _ = writeln!(
            out,
            "{}",
            json_error("calc", e.code(), &message, e.candidates(), e.suggestions())
        );
    } else {
        let _ = writeln!(err, "error[{}]: {message}", e.code());
        // suggestions are units to use instead; a `refused` error already says what to write
        if e.code() != "refused" && !e.suggestions().is_empty() {
            let _ = writeln!(err, "hint: {}", e.suggestions().join(", "));
        }
    }
    1
}

/// Runs `dimvexa calc`; returns the exit code.
pub fn run_calc(
    cmd: &CalcCommand,
    config_files: &[String],
    color: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let (req, json) = (&cmd.request, cmd.json);
    let loaded = match load(config_files) {
        Ok(l) => l,
        Err(e) => return report_load_error(&e, json, "calc", out, err),
    };
    print_warnings(&loaded, err);
    let (result, formula_warnings) = evaluate(req, &loaded);
    match result {
        Ok(c) => {
            let text = if json {
                let all = merged_warnings(&loaded, &formula_warnings);
                render_json(req, &c, &loaded, &all)
            } else {
                for w in &formula_warnings {
                    let _ = writeln!(err, "warning: {w}");
                }
                render_text(&c, req.exact, req.notation, color)
            };
            let _ = writeln!(out, "{text}");
            0
        }
        Err(failure) => {
            // the error has no field for warnings: they go to stderr, so none is lost
            for w in &formula_warnings {
                let _ = writeln!(err, "warning: {w}");
            }
            fail(json, &failure, out, err)
        }
    }
}
