// SPDX-License-Identifier: MIT OR Apache-2.0
//! `dimvexa mcp`: the MCP server on standard input and output (ADR-034).
//!
//! The server is `dimvexa_mcp::serve`; this module only hands it the streams. Standard output
//! carries the protocol and nothing else: a message for a person goes to standard error.
// Private module: `pub` here is crate-visible, and the two visibility lints disagree about it.
#![allow(unreachable_pub)]

use std::io::{BufRead, Write};

/// Runs the server until `input` ends; returns the exit code.
pub fn run_mcp<R: BufRead>(input: &mut R, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    match dimvexa_mcp::serve(input, out) {
        Ok(()) => 0,
        Err(e) => {
            let _ = writeln!(err, "error: dimvexa mcp: {e}");
            1
        }
    }
}
