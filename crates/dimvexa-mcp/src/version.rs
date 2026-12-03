// SPDX-License-Identifier: MIT OR Apache-2.0
//! The tool `version` (ADR-034): which build answers, for citing a result.
// Private module: `pub` here is crate-visible, and the two visibility lints disagree about it.
#![allow(unreachable_pub)]

use crate::spec::ToolSpec;

pub const SPEC: ToolSpec = ToolSpec {
    name: "version",
    title: "Version of the build",
    params: &[],
};

/// The description of `version`.
pub fn description() -> String {
    "The version of dimvexa, the version and hash of its unit table (data_version) and the schema \
ids it writes. Use it to cite which table a result came from. Returns a dimvexa.version/1 object."
        .to_string()
}

/// Runs `version`.
pub fn run() -> (String, bool) {
    (dimvexa_ops::version::version_json(), false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_names_the_table() {
        let (text, is_error) = run();
        assert!(!is_error);
        assert!(text.contains("\"data_version\":\"v"), "{text}");
        assert!(text.contains("dimvexa.mcp-convert/1"), "{text}");
    }
}
