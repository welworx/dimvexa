// SPDX-License-Identifier: MIT OR Apache-2.0
//! The tools the server offers, in the order `tools/list` shows them (ADR-034).
// Private module: `pub` here is crate-visible, and the two visibility lints disagree about it.
#![allow(unreachable_pub)]

use crate::json::Value;
use crate::spec::ToolSpec;
use crate::{calc, convert, profiles, units, version};

/// A tool: what it accepts, how it describes itself, and what it does.
pub struct Tool {
    pub spec: &'static ToolSpec,
    pub description: fn() -> String,
    /// Runs the tool on checked arguments: the text to return and whether it is an error.
    pub run: fn(&Value) -> (String, bool),
}

/// Every tool. All are read-only.
pub static TOOLS: [Tool; 8] = [
    Tool {
        spec: &convert::SPEC,
        description: convert::description,
        run: convert::run,
    },
    Tool {
        spec: &convert::BATCH_SPEC,
        description: convert::batch_description,
        run: convert::run_batch,
    },
    Tool {
        spec: &units::FIND_SPEC,
        description: units::find_description,
        run: units::run_find,
    },
    Tool {
        spec: &units::DESCRIBE_SPEC,
        description: units::describe_description,
        run: units::run_describe,
    },
    Tool {
        spec: &profiles::LIST_SPEC,
        description: profiles::list_description,
        run: profiles::run_list,
    },
    Tool {
        spec: &profiles::VALIDATE_SPEC,
        description: profiles::validate_description,
        run: profiles::run_validate,
    },
    Tool {
        spec: &calc::SPEC,
        description: calc::description,
        run: calc::run,
    },
    Tool {
        spec: &version::SPEC,
        description: version::description,
        run: |_| version::run(),
    },
];

/// The tool called `name`.
pub fn find(name: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|t| t.spec.name == name)
}

/// The names of the tools, for an error message.
pub fn names() -> Vec<&'static str> {
    TOOLS.iter().map(|t| t.spec.name).collect()
}
