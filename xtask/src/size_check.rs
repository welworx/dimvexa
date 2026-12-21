// SPDX-License-Identifier: MIT OR Apache-2.0
//! `cargo xtask check-size`: no Rust file grows past 1000 lines.
//!
//! A long file hides several concerns in one place, and the review of 0.13.0 found that rules
//! spread over such files (temperature kinds, approximation) drifted apart. The limit is
//! [`MAX_LINES`]. The files that were already longer when the limit was introduced are listed
//! in `docs/size-baseline.txt` with a ceiling equal to their current length. A file may not grow,
//! and when it shrinks the ceiling must be lowered to the new length in the same change, so a
//! ceiling can only go down (a raised one shows in the diff of the baseline). An entry is removed
//! once its file is within the limit.
//!
//! Baseline format, one file per line: `path | ceiling | what the file is split into`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// The line limit of one Rust file.
pub const MAX_LINES: usize = 1000;

const BASELINE: &str = "docs/size-baseline.txt";
const ROOTS: [&str; 7] = [
    "crates",
    "xtask",
    "bindings",
    "benchmarks",
    "examples",
    "extras",
    "fuzz",
];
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
                if map.insert(path.to_string(), c).is_some() {
                    errors.push(format!("{BASELINE}:{}: {path} is listed twice", i.saturating_add(1)));
                }
            }
            _ => errors.push(format!(
                "{BASELINE}:{}: the ceiling must be a number above {MAX_LINES} and the plan not empty",
                i.saturating_add(1)
            )),
        }
    }
    map
}

/// The lines of a file, counted on bytes so a file that is not valid UTF-8 still counts.
fn count_lines(path: &Path) -> usize {
    fs::read(path).map_or(0, |b| {
        let segments = b.split(|&c| c == b'\n').count();
        if b.last().is_some_and(|&c| c != b'\n') {
            segments
        } else {
            segments.saturating_sub(1)
        }
    })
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
        let lines = count_lines(&path);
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
                } else if lines < ceiling {
                    errors.push(format!(
                        "{rel} shrank to {lines} lines: lower its ceiling in {BASELINE} to {lines}, so it cannot grow back"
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

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(files: &[(&str, usize)], baseline: &str) -> PathBuf {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("dimvexa-size-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("crates")).unwrap();
        fs::create_dir_all(dir.join("docs")).unwrap();
        for (name, lines) in files {
            fs::write(dir.join("crates").join(name), "x\n".repeat(*lines)).unwrap();
        }
        fs::write(dir.join(BASELINE), baseline).unwrap();
        dir
    }

    #[test]
    fn a_file_within_the_limit_passes() {
        let d = tree(&[("a.rs", 1000)], "");
        assert_eq!(run(&d), Vec::<String>::new());
    }

    #[test]
    fn a_new_file_above_the_limit_fails() {
        let d = tree(&[("b.rs", 1001)], "");
        assert!(run(&d)[0].contains("above the limit"));
    }

    #[test]
    fn a_listed_file_may_not_grow_and_must_lower_its_ceiling() {
        let d = tree(&[("c.rs", 1500)], "crates/c.rs | 1400 | split\n");
        assert!(run(&d)[0].contains("above its ceiling"));
        let d = tree(&[("d.rs", 1100)], "crates/d.rs | 1400 | split\n");
        assert!(run(&d)[0].contains("lower its ceiling"));
        let d = tree(&[("e.rs", 1400)], "crates/e.rs | 1400 | split\n");
        assert_eq!(run(&d), Vec::<String>::new());
    }

    #[test]
    fn a_stale_duplicate_or_missing_entry_fails() {
        let d = tree(&[("f.rs", 900)], "crates/f.rs | 1400 | split\n");
        assert!(run(&d)[0].contains("remove it"));
        let d = tree(&[], "crates/g.rs | 1400 | split\n");
        assert!(run(&d)[0].contains("does not exist"));
        let d = tree(
            &[("h.rs", 1400)],
            "crates/h.rs | 1400 | a\ncrates/h.rs | 1400 | b\n",
        );
        assert!(run(&d).iter().any(|e| e.contains("listed twice")));
    }
}
