// SPDX-License-Identifier: MIT OR Apache-2.0
//! `cargo xtask check-size`: no Rust file grows past 1000 lines.
//!
//! A long file hides several concerns in one place, and the review of 0.13.0 found that rules
//! spread over such files (temperature kinds, approximation) drifted apart. The limit is
//! [`MAX_LINES`]. The files that were already longer when the limit was introduced are listed
//! in `docs/size-baseline.txt` with a ceiling; a ceiling only ever goes down (the file may not
//! grow), and an entry is removed once its file is under the limit.
//!
//! Baseline format, one file per line: `path | ceiling | what the file is split into`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// The line limit of one Rust file.
pub const MAX_LINES: usize = 1000;

const BASELINE: &str = "docs/size-baseline.txt";
const ROOTS: [&str; 3] = ["crates", "xtask", "bindings"];
const SKIP_DIRS: [&str; 5] = ["target", "node_modules", "pkg", "dist", ".git"];

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            if !SKIP_DIRS.iter().any(|s| name == *s) {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn baseline(root: &Path, errors: &mut Vec<String>) -> BTreeMap<String, usize> {
    let mut map = BTreeMap::new();
    let Ok(text) = fs::read_to_string(root.join(BASELINE)) else {
        errors.push(format!("{BASELINE} is missing"));
        return map;
    };
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split('|').map(str::trim);
        let (Some(path), Some(ceiling), Some(plan)) = (parts.next(), parts.next(), parts.next())
        else {
            errors.push(format!(
                "{BASELINE}:{}: expected `path | ceiling | plan`",
                i.saturating_add(1)
            ));
            continue;
        };
        match ceiling.parse::<usize>() {
            Ok(c) if c > MAX_LINES && !plan.is_empty() => {
                map.insert(path.to_string(), c);
            }
            _ => errors.push(format!(
                "{BASELINE}:{}: the ceiling must be a number above {MAX_LINES} and the plan not empty",
                i.saturating_add(1)
            )),
        }
    }
    map
}

/// Every problem found, empty when the tree is within the limit.
pub fn run(root: &Path) -> Vec<String> {
    let mut errors = Vec::new();
    let base = baseline(root, &mut errors);
    let mut files = Vec::new();
    for r in ROOTS {
        rust_files(&root.join(r), &mut files);
    }
    let mut seen: Vec<String> = Vec::new();
    for path in files {
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let lines = fs::read_to_string(&path).map_or(0, |t| t.lines().count());
        match base.get(&rel) {
            Some(&ceiling) => {
                seen.push(rel.clone());
                if lines > ceiling {
                    errors.push(format!(
                        "{rel} has {lines} lines, above its ceiling of {ceiling}: move code out instead of adding to it"
                    ));
                } else if lines <= MAX_LINES {
                    errors.push(format!(
                        "{rel} has {lines} lines, within the limit: remove it from {BASELINE}"
                    ));
                }
            }
            None if lines > MAX_LINES => errors.push(format!(
                "{rel} has {lines} lines, above the limit of {MAX_LINES}: split it by concern (see docs/size-baseline.txt for how the existing ones are planned)"
            )),
            None => {}
        }
    }
    for path in base.keys() {
        if !seen.contains(path) {
            errors.push(format!("{BASELINE} lists {path}, which does not exist"));
        }
    }
    errors
}
