// SPDX-License-Identifier: MIT OR Apache-2.0
//! Helpers shared by the `cli_*` test files: running the binary and comparing snapshots.
//!
//! Snapshots live in `tests/snapshots/`. Set `DIMVEXA_UPDATE_SNAPSHOTS=1` to rewrite them,
//! then review the diff.
// A test file that uses only some of them must not fail on the others. `unreachable_pub` and
// `clippy::redundant_pub_crate` contradict each other for a helper module, so the first is off.
#![allow(
    dead_code,
    unreachable_pub,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::panic,
    clippy::doc_markdown,
    clippy::format_push_string,
    clippy::indexing_slicing
)]

pub mod json;

use std::path::PathBuf;
use std::process::Command;

pub struct Run {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

pub fn dimvexa(args: &[&str]) -> Run {
    let out = Command::new(env!("CARGO_BIN_EXE_dimvexa"))
        .args(args)
        .output()
        .unwrap();
    Run {
        code: out.status.code().unwrap(),
        stdout: String::from_utf8(out.stdout).unwrap(),
        stderr: String::from_utf8(out.stderr).unwrap(),
    }
}

pub fn snapshot(name: &str, actual: &str) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/snapshots")
        .join(name);
    if std::env::var_os("DIMVEXA_UPDATE_SNAPSHOTS").is_some() {
        std::fs::write(&path, actual).unwrap();
        return;
    }
    let expected =
        std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("missing snapshot {name}"));
    assert_eq!(
        actual, expected,
        "snapshot {name} differs (DIMVEXA_UPDATE_SNAPSHOTS=1 to update)"
    );
}

/// Normalises the data version and every content hash so snapshots survive a table or config
/// update (the version and the hashes have their own tests, and a hex digest can contain
/// letters that the spell checker takes for typos).
pub fn stable(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find("fnv1a64:") {
        let tail = &rest[i..];
        let len = tail.find(['"', ')', '\n', '\t']).unwrap_or(tail.len());
        let mut head = rest[..i].to_string();
        // Mask "v<digits>+" in front of the hash as well.
        if head.ends_with('+') {
            head.pop();
            while head.ends_with(|c: char| c.is_ascii_digit()) {
                head.pop();
            }
            if head.ends_with('v') {
                head.pop();
            }
            head.push_str("v<N>+");
        }
        out.push_str(&head);
        out.push_str("fnv1a64:<hash>");
        rest = &tail[len..];
    }
    out.push_str(rest);
    out
}

/// A command line split into words like a shell does: on spaces, with `"` quoting a part of a
/// word (`--var dp="50 kPa"` is two words). Enough for the examples of the help pages.
pub fn shell_words(line: &str) -> Vec<String> {
    let (mut words, mut word, mut quoted, mut started) = (Vec::new(), String::new(), false, false);
    for c in line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            c if c.is_whitespace() && !quoted => {
                if started {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            c => {
                word.push(c);
                started = true;
            }
        }
    }
    if started {
        words.push(word);
    }
    words
}

/// The user guide, `docs/guide.md`: the detailed CLI documentation moved out of the README.
pub fn guide() -> String {
    std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/guide.md"))
        .unwrap()
}

/// The text of the README or guide section that starts with `heading`, up to the next `## ` heading.
pub fn readme_section(readme: &str, heading: &str) -> String {
    let start = readme
        .find(heading)
        .unwrap_or_else(|| panic!("no section {heading}"));
    let body = readme[start..].strip_prefix(heading).unwrap();
    let end = body.find("\n## ").unwrap_or(body.len());
    body[..end].to_string()
}

/// Writes a config file under the test target directory and returns its path.
pub fn config_file(name: &str, text: &str) -> String {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::write(&path, text).unwrap();
    path.to_str().unwrap().to_string()
}

pub const TRADE: &str = "# trade vocabulary\n[map]\nmt = \"tonne\"\nton = \"ton_short\"\n";

pub const WATER_CFG: &str = "examples/configs/water.toml";

pub fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Runs the binary from the repository root, as the documented commands do.
pub fn dimvexa_at_root(args: &[&str]) -> Run {
    let out = Command::new(env!("CARGO_BIN_EXE_dimvexa"))
        .args(args)
        .current_dir(repo_root())
        .output()
        .unwrap();
    Run {
        code: out.status.code().unwrap(),
        stdout: String::from_utf8(out.stdout).unwrap(),
        stderr: String::from_utf8(out.stderr).unwrap(),
    }
}

pub const OIL_CFG: &str = "examples/configs/oil.toml";

pub fn calc(args: &[&str]) -> Run {
    let mut all = vec!["calc"];
    all.extend_from_slice(args);
    dimvexa(&all)
}
