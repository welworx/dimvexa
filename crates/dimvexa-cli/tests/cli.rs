// SPDX-License-Identifier: MIT OR Apache-2.0
//! Integration and snapshot tests for the `dimvexa` binary (std::process, no extra crates).
//!
//! Snapshots live in `tests/snapshots/`. Set `DIMVEXA_UPDATE_SNAPSHOTS=1` to rewrite them,
//! then review the diff.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::panic,
    clippy::doc_markdown,
    clippy::format_push_string,
    clippy::indexing_slicing
)]

#[path = "support/json.rs"]
mod json;

use std::path::PathBuf;
use std::process::Command;

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

fn dimvexa(args: &[&str]) -> Run {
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

/// Runs the binary with `input` on its standard input.
fn dimvexa_with_input(args: &[&str], input: &str) -> Run {
    dimvexa_with_bytes(args, input.as_bytes())
}

/// Like [`dimvexa_with_input`], for input that need not be text.
fn dimvexa_with_bytes(args: &[&str], input: &[u8]) -> Run {
    use std::io::Write as _;
    use std::process::Stdio;
    let mut child = Command::new(env!("CARGO_BIN_EXE_dimvexa"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // a server that answers while it still reads must not block on a full pipe: write from a thread
    let mut stdin = child.stdin.take().unwrap();
    let data = input.to_vec();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&data);
    });
    let out = child.wait_with_output().unwrap();
    writer.join().unwrap();
    Run {
        code: out.status.code().unwrap(),
        stdout: String::from_utf8(out.stdout).unwrap(),
        stderr: String::from_utf8(out.stderr).unwrap(),
    }
}

fn snapshot(name: &str, actual: &str) {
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
fn stable(s: &str) -> String {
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

#[test]
fn text_output_and_shorthand() {
    let r = dimvexa(&["convert", "10", "m/s", "km/h"]);
    assert_eq!(
        (r.code, r.stdout.as_str(), r.stderr.as_str()),
        (0, "36 km/h\n", "")
    );
    assert_eq!(dimvexa(&["10", "m/s", "km/h"]).stdout, "36 km/h\n");
    assert_eq!(
        dimvexa(&["convert", "10", "m/s", "km/h", "--exact"]).stdout,
        "36 km/h\n"
    );
    assert_eq!(
        dimvexa(&["--exact", "convert", "1", "psi", "Pa"]).stdout,
        "8896443230521/1290320000 = 6894.757293168362 Pa\n"
    );
    assert_eq!(
        dimvexa(&["convert", "1", "psi", "Pa"]).stdout,
        "6894.757293168362 Pa\n"
    );
    assert_eq!(dimvexa(&["convert", "0", "degC", "K"]).stdout, "273.15 K\n");
    assert_eq!(
        dimvexa(&["convert", "-40", "degF", "degC"]).stdout,
        "-40 degC\n"
    );
    assert_eq!(
        dimvexa(&["convert", "1", "kWh", "MJ", "--exact"]).stdout,
        "18/5 = 3.6 MJ\n"
    );
    assert_eq!(dimvexa(&["convert", "1.5e3", "m", "km"]).stdout, "1.5 km\n");
    assert_eq!(
        dimvexa(&["convert", "1", "atm", "mmHg"]).stdout,
        "759.9998917256113 mmHg\n"
    );
}

#[test]
fn snapshots_of_successful_json() {
    for (name, args) in [
        (
            "json_m_s_km_h.json",
            vec!["convert", "10", "m/s", "km/h", "--json"],
        ),
        (
            "json_degc_degf.json",
            vec!["convert", "100", "degC", "degF", "--json"],
        ),
        (
            "json_psi_pa.json",
            vec!["convert", "1", "psi", "Pa", "--json"],
        ),
        (
            "json_third.json",
            vec!["convert", "1", "min", "h", "--json"],
        ),
    ] {
        let r = dimvexa(&args);
        assert_eq!((r.code, r.stderr.as_str()), (0, ""), "{name}");
        snapshot(name, &stable(&r.stdout));
        let v = json::parse(&r.stdout).unwrap();
        json::check_convert_schema(&v);
    }
}

#[test]
fn json_fields_have_the_documented_values() {
    let r = dimvexa(&["convert", "10", "m/s", "km/h", "--json"]);
    let v = json::parse(&r.stdout).unwrap();
    assert_eq!(v.get("schema").unwrap().as_str(), "dimvexa.convert/3");
    assert!(v.get("ok").unwrap().as_bool());
    assert_eq!(v.get("input").unwrap().get("value").unwrap().as_str(), "10");
    assert_eq!(v.get("input").unwrap().get("unit").unwrap().as_str(), "m/s");
    assert_eq!(
        v.get("output").unwrap().get("value").unwrap().as_str(),
        "36"
    );
    assert_eq!(
        v.get("output").unwrap().get("unit").unwrap().as_str(),
        "km/h"
    );
    assert!((v.get("output").unwrap().get("f64").unwrap().as_f64() - 36.0).abs() < 1e-12);
    assert_eq!(
        v.get("exact").unwrap().get("value").unwrap().as_str(),
        "36/1"
    );
    assert_eq!(
        v.get("exact").unwrap().get("factor").unwrap().as_str(),
        "18/5"
    );
    assert_eq!(v.get("exactness").unwrap().as_str(), "defined");
    assert_eq!(v.get("kind").unwrap().as_str(), "linear");
    assert_eq!(v.get("dimension").unwrap().as_array().len(), 7);
    assert!(
        v.get("data_version")
            .unwrap()
            .as_str()
            .contains("+fnv1a64:")
    );
    // Third: a non-terminating decimal is flagged, the exact fraction stays exact.
    let v = json::parse(&dimvexa(&["convert", "1", "min", "h", "--json"]).stdout).unwrap();
    assert_eq!(
        v.get("exact").unwrap().get("value").unwrap().as_str(),
        "1/60"
    );
    assert!(v.get("output").unwrap().get("truncated").unwrap().as_bool());
}

#[test]
fn every_error_code_has_a_cli_test() {
    // (args, library error code, exit code)
    let cases: Vec<(&[&str], &str, i32)> = vec![
        (&["convert", "1", "ton", "kg"], "ambiguous_symbol", 1),
        (&["convert", "1", "zork", "m"], "unknown_unit", 1),
        (&["convert", "1", "m", "s"], "dimension_mismatch", 1),
        (&["convert", "20", "degC", "delta_degC"], "kind_mismatch", 1),
        (&["convert", "1", "m/", "m"], "parse_error", 1),
        (&["convert", "abc", "m", "km"], "invalid_number", 1),
        (
            &["convert", "1", "J/mol.K", "J/mol/K"],
            "ambiguous_expression",
            1,
        ),
        (&["convert", "1", "psig", "psi"], "refused", 1),
        (&["convert", "1", "ly3", "m3"], "overflow", 1),
        (&["convert", "1", "m"], "usage", 2),
        // `calc` reaches the codes of a sum and a quotient (ADR-030)
        (&["calc", "1 + pi", "--exact"], "unrepresentable", 1),
        (&["calc", "1 m / 0 s"], "division_by_zero", 1),
        (&["calc", "1 m + 1 s"], "dimension_mismatch", 1),
        (&["calc", "1 +"], "parse_error", 1),
        (&["calc", "(1 ly)^3"], "overflow", 1),
        (&["calc", "log(100)"], "refused", 1),
        (&["calc"], "usage", 2),
    ];
    for (args, code, exit) in cases {
        // text mode: message on stderr, nothing on stdout
        let r = dimvexa(args);
        assert_eq!((r.code, r.stdout.as_str()), (exit, ""), "{args:?}");
        assert!(
            r.stderr.starts_with(&format!("error[{code}]: ")),
            "{args:?}: {}",
            r.stderr
        );
        // json mode: JSON error on stdout, same exit code, nothing on stderr
        let mut with_json = args.to_vec();
        with_json.push("--json");
        let r = dimvexa(&with_json);
        assert_eq!((r.code, r.stderr.as_str()), (exit, ""), "{with_json:?}");
        let v =
            json::parse(&r.stdout).unwrap_or_else(|e| panic!("{with_json:?}: {e}: {}", r.stdout));
        assert!(!v.get("ok").unwrap().as_bool());
        assert_eq!(
            v.get("error").unwrap().get("code").unwrap().as_str(),
            code,
            "{with_json:?}"
        );
        assert_ne!(v.get("error").unwrap().get("message").unwrap().as_str(), "");
    }
    // every documented library code is covered by the table above
    for code in dimvexa::Error::ALL_CODES {
        let covered = [
            "ambiguous_symbol",
            "unknown_unit",
            "dimension_mismatch",
            "kind_mismatch",
            "parse_error",
            "invalid_number",
            "ambiguous_expression",
            "refused",
            "overflow",
            "division_by_zero",
            "unrepresentable",
        ];
        // Codes that need a malformed registry or internal state cannot be triggered from the CLI.
        let not_reachable = ["length_mismatch", "invalid_definition", "duplicate_symbol"];
        // Raised only by a library call (`Registry::parse_as`); no CLI command has a field with
        // a required dimension. Tested in `crates/dimvexa-units/tests/units.rs`.
        let library_only = ["unexpected_dimension"];
        assert!(
            covered.contains(code) || not_reachable.contains(code) || library_only.contains(code),
            "uncovered error code {code}"
        );
    }
}

#[test]
fn error_snapshots() {
    let mut text = String::new();
    for args in [
        vec!["convert", "1", "ton", "kg", "--json"],
        vec!["convert", "1", "gal", "L"],
        vec!["convert", "1", "kcal", "J", "--json"],
        vec!["convert", "1", "H", "s", "--json"],
        vec!["convert", "1", "m", "s", "--json"],
        vec!["convert", "1", "J/mol.K", "J/mol/K"],
        vec!["convert", "20", "degC", "delta_degC"],
        vec!["convert", "5", "K", "delta_degF", "--json"],
        vec!["convert", "1", "degC/s", "K/s", "--json"],
        vec!["convert", "1", "cwt", "1"],
        vec!["convert", "1", "m"],
    ] {
        let r = dimvexa(&args);
        text.push_str(&format!(
            "$ dimvexa {}\n[exit {}]\n--- stdout\n{}--- stderr\n{}\n",
            args.join(" "),
            r.code,
            r.stdout,
            r.stderr
        ));
    }
    snapshot("errors.txt", &text);
}

/// A command line split into words like a shell does: on spaces, with `"` quoting a part of a
/// word (`--var dp="50 kPa"` is two words). Enough for the examples of the help pages.
fn shell_words(line: &str) -> Vec<String> {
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

/// The help pages: the overview and one per command, by every spelling that reaches them.
const HELP_PAGES: [&[&str]; 8] = [
    &["--help"],
    &["convert", "--help"],
    &["calc", "--help"],
    &["units", "--help"],
    &["configs", "--help"],
    &["constants", "--help"],
    &["update", "--help"],
    &["mcp", "--help"],
];

/// Every command in the `Examples:` section of every help page works as typed, from any
/// directory: a reader copies it into a terminal in whatever folder they are in. It must exit
/// 0 and print something, so an example that needs a file of the repository cannot slip in.
#[test]
fn help_examples_run_from_an_empty_directory() {
    let dir = std::env::temp_dir().join(format!("dimvexa-help-examples-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for page in HELP_PAGES {
        let help = dimvexa(page).stdout;
        let section: Vec<&str> = help
            .lines()
            .skip_while(|l| *l != "Examples:")
            .skip(1)
            .take_while(|l| l.starts_with("  dimvexa "))
            .collect();
        assert!(!section.is_empty(), "no examples in `{page:?}`");
        assert!(
            page != ["update", "--help"] || section.len() == 1,
            "the update page's examples are not run (network): keep it to one"
        );
        for line in section {
            // `update` talks to GitHub: the tests build and run offline.
            if line.starts_with("  dimvexa update") {
                continue;
            }
            // `mcp` reads standard input and prints nothing when it ends (tested below).
            if line.starts_with("  dimvexa mcp") {
                continue;
            }
            let args: Vec<String> = shell_words(line).into_iter().skip(1).collect();
            let out = Command::new(env!("CARGO_BIN_EXE_dimvexa"))
                .args(&args)
                .current_dir(&dir)
                .output()
                .unwrap();
            assert_eq!(
                out.status.code(),
                Some(0),
                "help example `{line}` failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            assert!(
                !out.stdout.is_empty(),
                "help example `{line}` printed nothing"
            );
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// `dimvexa help COMMAND`, `COMMAND --help` and `--help COMMAND` show the same page, which is
/// not the overview; an unknown topic is a usage error.
#[test]
fn per_command_help() {
    let overview = dimvexa(&["--help"]).stdout;
    for cmd in [
        "convert",
        "calc",
        "units",
        "configs",
        "constants",
        "update",
        "mcp",
    ] {
        let page = dimvexa(&[cmd, "--help"]);
        assert_eq!(page.code, 0, "{cmd}");
        assert!(
            page.stdout.starts_with(&format!("dimvexa {cmd} - ")),
            "{cmd}"
        );
        assert_ne!(page.stdout, overview, "{cmd}");
        assert_eq!(dimvexa(&["help", cmd]).stdout, page.stdout, "{cmd}");
        assert_eq!(dimvexa(&["--help", cmd]).stdout, page.stdout, "{cmd}");
        assert!(
            overview.contains(&format!("  {cmd} ")),
            "overview lacks {cmd}"
        );
        snapshot(&format!("help-{cmd}.txt"), &page.stdout);
    }
    assert_eq!(
        dimvexa(&["10", "m", "km", "--help"]).stdout,
        dimvexa(&["convert", "--help"]).stdout
    );
    assert_eq!(dimvexa(&["help"]).stdout, overview);
    let r = dimvexa(&["help", "frobnicate"]);
    assert_eq!(r.code, 2, "{}", r.stderr);
    assert!(
        r.stderr.contains("no help for 'frobnicate'"),
        "{}",
        r.stderr
    );
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            for d in chars.by_ref() {
                if d == 'm' {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Colour only wraps text: help pages and listings painted with `--color always` read back as
/// the plain text once the escapes are removed, headings and names are actually painted, and
/// `--color never`, JSON and a pipe carry no escape.
#[test]
fn help_and_listings_are_coloured_without_changing_the_text() {
    let pages: &[&[&str]] = &[
        &["--help"],
        &["convert", "--help"],
        &["units", "--help"],
        &["configs", "--help"],
        &["update", "--help"],
        &["units"],
        &["units", "--groups"],
        &["units", "psi"],
        &["configs"],
        &["configs", "water"],
    ];
    for page in pages {
        let plain = dimvexa(page);
        assert!(
            !plain.stdout.contains('\x1b'),
            "{page:?}: piped output has colour"
        );
        let mut with: Vec<&str> = page.to_vec();
        with.extend(["--color", "always"]);
        let coloured = dimvexa(&with);
        assert_eq!(coloured.code, plain.code, "{page:?}");
        assert!(
            coloured.stdout.contains("\x1b["),
            "{page:?}: nothing painted"
        );
        assert_eq!(strip_ansi(&coloured.stdout), plain.stdout, "{page:?}");
        with.truncate(page.len());
        with.extend(["--color", "never"]);
        assert!(!dimvexa(&with).stdout.contains('\x1b'), "{page:?}");
    }
    let help = dimvexa(&["--help", "--color", "always"]).stdout;
    for painted in [
        "\x1b[1mUsage:\x1b[0m",
        "\x1b[1mExamples:\x1b[0m",
        "\x1b[36munits\x1b[0m",
        "\x1b[36m--exact\x1b[0m",
    ] {
        assert!(help.contains(painted), "missing {painted:?}");
    }
    let json = dimvexa(&["units", "--json", "--color", "always"]).stdout;
    assert!(!json.contains('\x1b'));
}

/// `--help` beats a mistyped option, the first of `--help` and `--version` wins, and `help`
/// takes exactly one command.
#[test]
fn help_precedence_and_arity() {
    let overview = dimvexa(&["--help"]).stdout;
    let r = dimvexa(&["--help", "--bogus"]);
    assert_eq!((r.code, r.stdout.as_str()), (0, overview.as_str()));
    assert_eq!(dimvexa(&["--bogus", "--help"]).stdout, overview);
    assert_eq!(dimvexa(&["--help", "--version"]).stdout, overview);
    assert!(
        dimvexa(&["--version", "--help"])
            .stdout
            .starts_with("dimvexa 0.")
    );
    assert_eq!(dimvexa(&["--bogus"]).code, 2);
    let r = dimvexa(&["help", "units", "extra"]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(
        r.stderr.contains("'help' takes one command"),
        "{}",
        r.stderr
    );
}

/// The labels of a unit's detail view are all painted, including `quantity kind`.
#[test]
fn detail_labels_are_all_painted() {
    let plain = dimvexa(&["units", "psi"]).stdout;
    let coloured = dimvexa(&["units", "psi", "--color", "always"]).stdout;
    for line in plain.lines().filter(|l| l.starts_with("  ")) {
        let label = line[2..16].trim();
        assert!(
            coloured.contains(&format!("\x1b[36m{label}\x1b[0m")),
            "label {label:?} is not painted"
        );
    }
}

/// Text from a user's config that is not ASCII is painted without a panic or a change.
#[test]
fn colour_handles_non_ascii_config_text() {
    let dir = std::env::temp_dir().join(format!("dimvexa-colour-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("ü.toml");
    std::fs::write(
        &file,
        "[[unit]]\nid = \"wä\"\nbase = \"m\"\nfactor = \"2\"\nexactness = \"defined\"\nsource = \"Quelle — 25 °C --é --«x»\"\n",
    )
    .unwrap();
    let path = file.to_str().unwrap();
    let plain = dimvexa(&["configs", path]);
    let coloured = dimvexa(&["configs", path, "--color", "always"]);
    assert_eq!(plain.code, 0, "{}", plain.stderr);
    assert_eq!(strip_ansi(&coloured.stdout), plain.stdout);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// `--help` stays readable in a default 80-column terminal: no line wraps.
#[test]
fn help_lines_fit_80_columns() {
    for page in HELP_PAGES {
        let help = dimvexa(page).stdout;
        for line in help.lines() {
            assert!(
                line.chars().count() <= 80,
                "too wide ({}): {line}",
                line.chars().count()
            );
        }
    }
    let usage_error = dimvexa(&["convert", "1", "m", "--bogus"]);
    assert!(
        usage_error.stderr.lines().count() < 20,
        "{}",
        usage_error.stderr
    );
}

#[test]
fn help_and_version() {
    let r = dimvexa(&["--help"]);
    assert_eq!(r.code, 0);
    assert!(
        r.stdout
            .starts_with(&format!("dimvexa {} - ", env!("CARGO_PKG_VERSION")))
    );
    snapshot(
        "help.txt",
        &r.stdout.replacen(env!("CARGO_PKG_VERSION"), "VERSION", 1),
    );
    let r = dimvexa(&["--version"]);
    assert!(
        r.stdout.contains("License:    MIT OR Apache-2.0"),
        "{}",
        r.stdout
    );
    assert!(r.stdout.contains("Website:    https://dimvexa.com"));
    assert_eq!(r.code, 0);
    assert!(
        r.stdout
            .starts_with(&format!("dimvexa {} (data v", env!("CARGO_PKG_VERSION")))
            && r.stdout.contains("+fnv1a64:"),
        "{}",
        r.stdout
    );
}

#[test]
fn ambiguous_candidates_are_listed_in_json() {
    let v = json::parse(&dimvexa(&["convert", "1", "oz", "g", "--json"]).stdout).unwrap();
    let cands: Vec<String> = v
        .get("error")
        .unwrap()
        .get("candidates")
        .unwrap()
        .as_array()
        .iter()
        .map(|c| c.as_str().to_string())
        .collect();
    assert_eq!(cands, ["oz_av", "oz_troy", "fl_oz_us", "fl_oz_imp"]);
}

#[test]
fn units_lists_every_table_entry_by_group() {
    let n = dimvexa_data::registry().unwrap().len();
    let r = dimvexa(&["units"]);
    assert_eq!(r.code, 0);
    // Unit rows have nine tab-separated columns; the ambiguous rows have four.
    let rows = r.stdout.lines().filter(|l| l.split('\t').count() == 9);
    assert_eq!(rows.count(), n);
    assert!(r.stdout.lines().any(|l| l == "## volume"));
    assert!(r.stdout.lines().any(|l| l.starts_with("psi\t")));
    assert!(r.stdout.lines().any(|l| l.starts_with("ton\tton_short, ")));
    snapshot("units.txt", &r.stdout);

    let j = dimvexa(&["units", "--json"]);
    assert_eq!(j.code, 0);
    let v = json::parse(&j.stdout).unwrap();
    json::check_units_schema(&v);
    assert_eq!(v.get("units").unwrap().as_array().len(), n);
    snapshot("units.json", &stable(&j.stdout));
}

#[test]
fn units_can_be_narrowed_to_a_group() {
    let r = dimvexa(&["units", "Volume"]);
    assert_eq!(r.code, 0);
    snapshot("units_volume.txt", &r.stdout);
    for sym in ["L\t", "gal_us\t", "pt_imp\t", "gal\t", "pt\t"] {
        assert!(r.stdout.lines().any(|l| l.starts_with(sym)), "{sym}");
    }
    assert!(!r.stdout.contains("psi\t") && !r.stdout.contains("ton\t"));
    let v = json::parse(&dimvexa(&["units", "mass", "--json"]).stdout).unwrap();
    json::check_units_schema(&v);
    assert_eq!(v.get("group").unwrap().as_str(), "mass");
    // A narrowed listing still names every group in JSON.
    assert!(v.get("groups").unwrap().as_array().len() > 5);
    for u in v.get("units").unwrap().as_array() {
        assert_eq!(u.get("group").unwrap().as_str(), "mass");
    }
}

#[test]
fn units_groups_lists_only_the_groups() {
    let r = dimvexa(&["units", "--groups"]);
    assert_eq!(r.code, 0);
    snapshot("units_groups.txt", &r.stdout);
    assert!(r.stdout.lines().any(|l| l == "volume\t32"));
    assert!(!r.stdout.contains("psi\t"));
    let v = json::parse(&dimvexa(&["units", "--groups", "--json"]).stdout).unwrap();
    json::check_units_schema(&v);
    assert_eq!(v.get("units").unwrap().as_array(), []);
    assert!(v.get("group").is_some());
}

/// ADR-032: the groups of `dimvexa-units` are the groups of `dimvexa units --groups`, with the
/// same number of units. The CLI has one `temperature` group; the crate splits points and
/// differences.
#[test]
fn units_groups_match_the_dimvexa_units_crate() {
    let r = dimvexa(&["units", "--groups"]);
    assert_eq!(r.code, 0);
    let mut cli: Vec<(String, usize)> = r
        .stdout
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| {
            let (name, n) = l.split_once('\t').unwrap();
            (name.to_string(), n.parse().unwrap())
        })
        .collect();
    cli.sort();
    let mut crate_groups: Vec<(String, usize)> = Vec::new();
    for g in dimvexa_units::GROUPS {
        let name = if g.group == "temperature_difference" {
            "temperature"
        } else {
            g.group
        };
        match crate_groups.iter_mut().find(|(n, _)| n == name) {
            Some((_, n)) => *n += g.ids.len(),
            None => crate_groups.push((name.to_string(), g.ids.len())),
        }
    }
    crate_groups.sort();
    assert_eq!(cli, crate_groups);
}

#[test]
fn units_shows_the_details_of_one_unit() {
    let r = dimvexa(&["units", "psi"]);
    assert_eq!(r.code, 0);
    snapshot("units_psi.txt", &r.stdout);
    let v = json::parse(&dimvexa(&["units", "psi", "--json"]).stdout).unwrap();
    let u = v.get("unit").unwrap();
    assert_eq!(v.get("schema").unwrap().as_str(), "dimvexa.units/5");
    assert_eq!(u.get("id").unwrap().as_str(), "psi");
    assert_eq!(u.get("group").unwrap().as_str(), "pressure");
    assert_eq!(
        u.get("factor").unwrap().as_str(),
        "8896443230521/1290320000"
    );
    assert_eq!(u.get("offset").unwrap().as_str(), "0/1");
    assert_eq!(u.get("dimension").unwrap().as_array().len(), 7);
    assert_ne!(u.get("sources").unwrap().as_array(), []);
    // An alias finds the table unit; a prefixed unit and a compound expression resolve too.
    let c = json::parse(&dimvexa(&["units", "\u{b0}C", "--json"]).stdout).unwrap();
    assert_eq!(c.get("unit").unwrap().get("id").unwrap().as_str(), "degC");
    let km = json::parse(&dimvexa(&["units", "km", "--json"]).stdout).unwrap();
    assert_eq!(
        km.get("unit").unwrap().get("factor").unwrap().as_str(),
        "1000/1"
    );
    assert!(
        dimvexa(&["units", "m/s"])
            .stdout
            .contains("group         speed")
    );
}

#[test]
fn units_unknown_and_ambiguous_names_are_loud_errors() {
    for (name, code) in [("zork", "unknown_unit"), ("ton", "ambiguous_symbol")] {
        let r = dimvexa(&["units", name, "--json"]);
        assert_eq!(r.code, 1, "{name}");
        let v = json::parse(&r.stdout).unwrap();
        assert_eq!(v.get("schema").unwrap().as_str(), "dimvexa.units/5");
        assert!(!v.get("ok").unwrap().as_bool());
        assert_eq!(v.get("error").unwrap().get("code").unwrap().as_str(), code);
        assert!(
            dimvexa(&["units", name])
                .stderr
                .starts_with(&format!("error[{code}]"))
        );
    }
    let v = json::parse(&dimvexa(&["units", "ton", "--json"]).stdout).unwrap();
    let s = v
        .get("error")
        .unwrap()
        .get("suggestions")
        .unwrap()
        .as_array();
    assert!(s.iter().any(|x| x.as_str() == "tonne"));
}

#[test]
fn units_misuse_is_a_usage_error_in_the_units_schema() {
    for args in [
        &["units", "length", "mass"][..],
        &["units", "--groups", "psi"],
        &["units", "--exact"],
    ] {
        let mut a = args.to_vec();
        a.push("--json");
        let r = dimvexa(&a);
        assert_eq!(r.code, 2, "{args:?}");
        let v = json::parse(&r.stdout).unwrap();
        assert_eq!(v.get("schema").unwrap().as_str(), "dimvexa.units/5");
        assert!(!v.get("ok").unwrap().as_bool());
        assert_eq!(
            v.get("error").unwrap().get("code").unwrap().as_str(),
            "usage"
        );
        assert!(dimvexa(args).stderr.starts_with("error[usage]"));
    }
    // 'units' is a command only on its own; after 'convert' it is a missing-argument error.
    let r = dimvexa(&["convert", "units"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("expected VALUE FROM TO"));
    // --groups belongs to 'units' only.
    assert_eq!(dimvexa(&["1", "m", "km", "--groups"]).code, 2);
}

fn readme() -> String {
    std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../README.md"))
        .unwrap()
}

/// The user guide, `docs/guide.md`: the detailed CLI documentation moved out of the README.
fn guide() -> String {
    std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/guide.md"))
        .unwrap()
}

/// Every `$ dimvexa ...` line in the README's console blocks that is followed by output shows
/// exactly what the CLI prints (stdout, then stderr), and every command there runs.
#[test]
fn readme_console_examples_are_real() {
    let readme = readme();
    let mut checked = 0;
    for block in readme.split("```console\n").skip(1) {
        let block = block.split("```").next().unwrap();
        let mut lines = block.lines().peekable();
        while let Some(line) = lines.next() {
            let Some(cmd) = line.strip_prefix("$ dimvexa ") else {
                continue;
            };
            let cmd = cmd.split(" #").next().unwrap().trim_end();
            let words = shell_words(cmd);
            let args: Vec<&str> = words.iter().map(String::as_str).collect();
            let r = dimvexa_at_root(&args);
            let mut shown = String::new();
            while let Some(out) = lines.next_if(|l| !l.starts_with('$')) {
                shown.push_str(out);
                shown.push('\n');
            }
            if shown.is_empty() {
                assert_eq!(r.code, 0, "README command fails: {cmd}\n{}", r.stderr);
            } else {
                assert_eq!(
                    shown,
                    format!("{}{}", r.stdout, r.stderr),
                    "README output of {cmd}"
                );
            }
            checked += 1;
        }
    }
    assert!(checked >= 8, "only {checked} README commands found");
}

/// The text of the README or guide section that starts with `heading`, up to the next `## ` heading.
fn readme_section(readme: &str, heading: &str) -> String {
    let start = readme
        .find(heading)
        .unwrap_or_else(|| panic!("no section {heading}"));
    let body = readme[start..].strip_prefix(heading).unwrap();
    let end = body.find("\n## ").unwrap_or(body.len());
    body[..end].to_string()
}

/// Asserts that the text shows `dimvexa <args>` with exactly the output the CLI prints
/// (stdout, or stderr when the command fails).
fn assert_readme_shows(readme: &str, args: &[&str]) {
    let r = dimvexa(args);
    let output = if r.code == 0 { &r.stdout } else { &r.stderr };
    let shown = format!("$ dimvexa {}\n{output}", args.join(" "));
    assert!(
        readme.contains(&shown),
        "the docs do not show this exact output:\n{shown}"
    );
}

/// The guide's "Supported units" table is exactly `dimvexa units`: every group in order,
/// every symbol in order, no stale or extra row.
#[test]
fn guide_supported_units_table_is_exactly_the_cli_table() {
    let section = readme_section(&guide(), "## Supported units");
    let actual: Vec<&str> = section.lines().filter(|l| l.starts_with("| ")).collect();

    let v = json::parse(&dimvexa(&["units", "--json"]).stdout).unwrap();
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    for u in v.get("units").unwrap().as_array() {
        let (g, s) = (
            u.get("group").unwrap().as_str().to_string(),
            u.get("id").unwrap().as_str().to_string(),
        );
        match groups.iter_mut().find(|(name, _)| *name == g) {
            Some((_, syms)) => syms.push(s),
            None => groups.push((g, vec![s])),
        }
    }
    let mut expected = vec!["| Group | Unit ids |".to_string()];
    for (g, syms) in &groups {
        // Squares and cubes of a length that the guide lists first in their group.
        let powers: &[&str] = match g.as_str() {
            "area" => &["m2", "dm2", "cm2", "mm2", "km2", "in2", "ft2", "yd2", "mi2"],
            "volume" => &["m3", "dm3", "cm3", "mm3", "km3", "in3", "ft3", "yd3"],
            _ => &[],
        };
        for p in powers {
            assert_eq!(dimvexa(&["units", p]).code, 0, "{p}");
        }
        let cells: Vec<String> = powers
            .iter()
            .copied()
            .chain(syms.iter().map(String::as_str))
            .map(|s| format!("`{s}`"))
            .collect();
        expected.push(format!("| {g} | {} |", cells.join(", ")));
    }
    assert_eq!(actual, expected);
}

/// The prefix claim in the guide ("`km`, `mg` and `kPa` work") and the group names it uses.
#[test]
fn guide_prefix_examples_and_commands_work() {
    let readme = guide();
    assert!(readme.contains("`km`, `mg` and `kPa` work"));
    for unit in ["km", "mg", "kPa"] {
        assert_eq!(dimvexa(&["units", unit]).code, 0, "{unit}");
        assert_eq!(dimvexa(&["convert", "1", unit, unit]).code, 0, "{unit}");
    }
    // Every command shown in the 'Finding a unit' overview runs.
    for args in [
        &["units", "--groups"][..],
        &["units", "mass"],
        &["units", "tonne"],
        &["units", "--json"],
    ] {
        assert_eq!(dimvexa(args).code, 0, "{args:?}");
    }
}

/// The ton example in the guide is real output, and its factor table matches the data.
#[test]
fn guide_ton_example_is_real_output() {
    let readme = guide();
    let section = readme_section(&readme, "### Example: which \"ton\"?");
    assert_readme_shows(&section, &["convert", "1", "ton", "kg"]);
    assert_readme_shows(&section, &["units", "ton_short"]);
    // US ton to SI tonne, rounded and exact, and the long ton for contrast.
    assert_readme_shows(&section, &["convert", "1", "ton_short", "tonne"]);
    assert_readme_shows(&section, &["convert", "1", "ton_short", "tonne", "--exact"]);
    assert_readme_shows(&section, &["convert", "1", "ton_short", "kg"]);
    assert_readme_shows(&section, &["convert", "1", "ton_long", "tonne"]);
    for to in ["mt", "t", "mtonne"] {
        assert_readme_shows(&section, &["convert", "1", to, "kg"]);
    }
    // The factor table agrees with the unit data.
    for (sym, factor) in [
        ("tonne", "1000/1"),
        ("ton_short", "45359237/50000"),
        ("ton_long", "317514659/312500"),
    ] {
        let v = json::parse(&dimvexa(&["units", sym, "--json"]).stdout).unwrap();
        assert_eq!(
            v.get("unit").unwrap().get("factor").unwrap().as_str(),
            factor,
            "{sym}"
        );
        assert!(section.contains(&format!("`{factor}`")), "{sym}: {factor}");
    }
    // The example claims 'ton' is ambiguous between exactly these three.
    let r = dimvexa(&["units", "ton", "--json"]);
    let v = json::parse(&r.stdout).unwrap();
    let c: Vec<&str> = v
        .get("error")
        .unwrap()
        .get("suggestions")
        .unwrap()
        .as_array()
        .iter()
        .map(json::V::as_str)
        .collect();
    assert_eq!(c, ["ton_short", "ton_long", "tonne"]);
}

/// `mt` is milli-tonne in SI but "metric ton" in trade usage: a silent factor of 1000 either
/// way, so it is refused like `ton`, and the explicit spellings work.
#[test]
fn mt_is_ambiguous_and_the_explicit_spellings_work() {
    let r = dimvexa(&["convert", "1", "mt", "kg"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stderr
            .starts_with("error[ambiguous_symbol]: 'mt' is ambiguous")
    );
    assert!(r.stderr.contains("tonne"));
    assert_eq!(dimvexa(&["convert", "1", "t", "kg"]).stdout, "1000 kg\n");
    assert_eq!(
        dimvexa(&["convert", "1", "tonne", "kg"]).stdout,
        "1000 kg\n"
    );
    assert_eq!(dimvexa(&["convert", "1", "mtonne", "kg"]).stdout, "1 kg\n");
    assert_eq!(dimvexa(&["convert", "1", "Mt", "t"]).stdout, "1000000 t\n");
    // A prefixed spelling is caught as well, and names the explicit form.
    let r = dimvexa(&["convert", "1", "kmt", "kg"]);
    assert_eq!(r.code, 1);
    assert!(r.stderr.contains("ktonne"));
    let v = json::parse(&dimvexa(&["units", "mt", "--json"]).stdout).unwrap();
    let c = v
        .get("error")
        .unwrap()
        .get("suggestions")
        .unwrap()
        .as_array();
    assert_eq!(c.len(), 1);
    assert_eq!(c[0].as_str(), "tonne");
}

/// Writes a config file under the test target directory and returns its path.
fn config_file(name: &str, text: &str) -> String {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::write(&path, text).unwrap();
    path.to_str().unwrap().to_string()
}

const TRADE: &str = "# trade vocabulary\n[map]\nmt = \"tonne\"\nton = \"ton_short\"\n";

#[test]
fn config_resolves_names_the_table_refuses() {
    let cfg = config_file("trade.toml", TRADE);
    // Without a config the names stay refused.
    assert_eq!(dimvexa(&["convert", "1", "mt", "kg"]).code, 1);
    // With it they resolve; both spellings of the flag work, before or after the arguments.
    assert_eq!(
        dimvexa(&["convert", "1", "mt", "kg", "--config", &cfg]).stdout,
        "1000 kg\n"
    );
    assert_eq!(
        dimvexa(&[&format!("--config={cfg}"), "1", "ton", "kg"]).stdout,
        "907.18474 kg\n"
    );
    // Only the mapped names change: every other ambiguous symbol is still an error.
    let r = dimvexa(&["convert", "1", "gal", "L", "--config", &cfg]);
    assert_eq!(r.code, 1);
    assert!(r.stderr.starts_with("error[ambiguous_symbol]"));
    // Explicit spellings are unaffected.
    assert_eq!(
        dimvexa(&["convert", "1", "ton_long", "tonne", "--config", &cfg]).stdout,
        "1.0160469088 tonne\n"
    );
}

#[test]
fn json_records_the_config_used() {
    let cfg = config_file("trade_json.toml", TRADE);
    let hash = dimvexa_config::Config::parse(TRADE, &cfg)
        .unwrap()
        .hash()
        .to_string();
    let r = dimvexa(&["convert", "1", "mt", "kg", "--json", "--config", &cfg]);
    let v = json::parse(&r.stdout).unwrap();
    json::check_convert_schema(&v);
    let used = v.get("config").unwrap().as_array();
    assert_eq!(used.len(), 1);
    assert_eq!(used[0].get("file").unwrap().as_str(), cfg);
    assert_eq!(used[0].get("hash").unwrap().as_str(), hash);
    // No config: the field is there and empty.
    let v = json::parse(&dimvexa(&["convert", "1", "t", "kg", "--json"]).stdout).unwrap();
    assert_eq!(v.get("config").unwrap().as_array(), []);
}

#[test]
fn a_later_config_overrides_an_earlier_one() {
    let a = config_file("first.toml", "[map]\nton = \"ton_short\"\n");
    let b = config_file("second.toml", "[map]\nton = \"ton_long\"\n");
    let r = dimvexa(&["convert", "1", "ton", "kg", "--config", &a, "--config", &b]);
    assert_eq!(r.stdout, "1016.0469088 kg\n");
    let r = dimvexa(&["convert", "1", "ton", "kg", "--config", &b, "--config", &a]);
    assert_eq!(r.stdout, "907.18474 kg\n");
}

#[test]
fn a_config_can_never_redefine_an_existing_symbol() {
    let cfg = config_file("redefine.toml", "[map]\nmt = \"tonne\"\nt = \"kg\"\n");
    for args in [
        &["convert", "1", "t", "kg"][..],
        &["units"],
        &["units", "--groups"],
    ] {
        let mut a = args.to_vec();
        a.extend(["--config", cfg.as_str()]);
        let r = dimvexa(&a);
        assert_eq!(r.code, 1, "{args:?}");
        assert!(
            r.stderr.starts_with("error[invalid_definition]"),
            "{}",
            r.stderr
        );
        assert!(r.stderr.contains("redefine.toml:3"), "{}", r.stderr);
        assert!(r.stderr.contains("already means a unit"), "{}", r.stderr);
    }
    // In JSON the failure uses the schema of the command.
    let v = json::parse(&dimvexa(&["convert", "1", "t", "kg", "--json", "--config", &cfg]).stdout)
        .unwrap();
    assert_eq!(v.get("schema").unwrap().as_str(), "dimvexa.convert/3");
    assert_eq!(
        v.get("error").unwrap().get("code").unwrap().as_str(),
        "invalid_definition"
    );
    let v = json::parse(&dimvexa(&["units", "--json", "--config", &cfg]).stdout).unwrap();
    assert_eq!(v.get("schema").unwrap().as_str(), "dimvexa.units/5");
    // Unknown targets, unknown sections and bad syntax are errors too.
    for (name, text, needle) in [
        (
            "target.toml",
            "[map]\nfoo = \"nope\"\n",
            "not a unit symbol or alias",
        ),
        (
            "section.toml",
            "[unit]\n",
            "reads [map], [[unit]] and [[constant]]",
        ),
        ("syntax.toml", "[map]\nfoo = tonne\n", "quoted string"),
    ] {
        let path = config_file(name, text);
        let r = dimvexa(&["convert", "1", "m", "km", "--config", &path]);
        assert_eq!(r.code, 1, "{name}");
        assert!(r.stderr.contains(needle), "{name}: {}", r.stderr);
    }
}

#[test]
fn config_usage_errors_exit_2() {
    let r = dimvexa(&["convert", "1", "m", "km", "--config"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("'--config' needs a value"));
    let r = dimvexa(&[
        "convert",
        "1",
        "m",
        "km",
        "--config",
        "/nonexistent/dimvexa.toml",
    ]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.starts_with("error[usage]: cannot read config"),
        "{}",
        r.stderr
    );
    let v =
        json::parse(&dimvexa(&["units", "--json", "--config", "/nonexistent/dimvexa.toml"]).stdout)
            .unwrap();
    assert_eq!(v.get("schema").unwrap().as_str(), "dimvexa.units/5");
    assert_eq!(
        v.get("error").unwrap().get("code").unwrap().as_str(),
        "usage"
    );
}

#[test]
fn units_shows_where_a_mapped_name_comes_from() {
    let cfg = config_file("trade_units.toml", TRADE);
    let r = dimvexa(&["units", "mass", "--config", &cfg]);
    assert_eq!(r.code, 0);
    assert!(r.stdout.contains("## config mappings"));
    assert!(r.stdout.lines().any(|l| l == format!("mt\ttonne\t{cfg}:3")));
    // The refused row says it is resolved now.
    assert!(
        r.stdout
            .lines()
            .any(|l| l.starts_with("mt\t") && l.contains("resolved by config as tonne"))
    );
    // Without a config there is no such section.
    assert!(
        !dimvexa(&["units", "mass"])
            .stdout
            .contains("config mappings")
    );

    let v = json::parse(&dimvexa(&["units", "--json", "--config", &cfg]).stdout).unwrap();
    json::check_units_schema(&v);
    let m = v.get("mappings").unwrap().as_array();
    assert_eq!(m.len(), 2);
    assert_eq!(m[0].get("name").unwrap().as_str(), "mt");
    assert_eq!(m[0].get("unit").unwrap().as_str(), "tonne");
    assert_eq!(m[0].get("file").unwrap().as_str(), cfg);
    assert_eq!(v.get("config").unwrap().as_array().len(), 1);
    // The details of a mapped name are those of its unit.
    let d = json::parse(&dimvexa(&["units", "mt", "--json", "--config", &cfg]).stdout).unwrap();
    assert_eq!(d.get("unit").unwrap().get("id").unwrap().as_str(), "tonne");
}

/// The `--config` section of the guide: its TOML block and every command it shows are real.
#[test]
fn guide_config_example_is_real() {
    let readme = guide();
    let section = readme_section(&readme, "## Names and densities: `--config`");
    let toml = section
        .split("```toml\n")
        .nth(1)
        .and_then(|b| b.split("```").next())
        .unwrap();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("readme_config");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("trade.toml"), toml).unwrap();
    let run = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_dimvexa"))
            .args(args)
            .current_dir(&dir)
            .output()
            .unwrap();
        (
            out.status.code().unwrap(),
            String::from_utf8(out.stdout).unwrap(),
            String::from_utf8(out.stderr).unwrap(),
        )
    };
    for args in [
        &["convert", "1", "mt", "kg", "--config", "trade.toml"][..],
        &["convert", "1", "ton", "kg", "--config", "trade.toml"],
        &["convert", "1", "gal", "L", "--config", "trade.toml"],
    ] {
        let (code, stdout, stderr) = run(args);
        let output = if code == 0 { stdout } else { stderr };
        let shown = format!("$ dimvexa {}\n{output}", args.join(" "));
        assert!(section.contains(&shown), "guide does not show:\n{shown}");
    }
    let (code, stdout, _) = run(&["units", "mass", "--config", "trade.toml"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("## config mappings"));
    assert!(section.contains("$ dimvexa units mass --config trade.toml"));
    // The rules the guide states.
    assert_eq!(
        run(&["convert", "1", "kmt", "t", "--config", "trade.toml"]).1,
        "1000 t\n"
    );
    std::fs::write(dir.join("bad.toml"), "[map]\nt = \"kg\"\n").unwrap();
    let (code, _, stderr) = run(&["convert", "1", "t", "kg", "--config", "bad.toml"]);
    assert_eq!(code, 1);
    assert!(stderr.contains("bad.toml:2") && stderr.contains("already means a unit"));
}

const WATER_CFG: &str = "examples/configs/water.toml";

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Runs the binary from the repository root, as the documented commands do.
fn dimvexa_at_root(args: &[&str]) -> Run {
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

#[test]
fn a_density_gives_the_mass_of_a_litre_of_water() {
    let w = ["--config", WATER_CFG, "--const", "water_20C"];
    let args = |base: &[&'static str]| -> Vec<&'static str> {
        let mut a = base.to_vec();
        a.extend(w);
        a
    };
    // Without the density it is refused, and the error says how to proceed.
    let r = dimvexa_at_root(&["convert", "1", "L", "kg"]);
    assert_eq!(r.code, 1);
    assert!(r.stderr.starts_with("error[dimension_mismatch]"));
    assert!(r.stderr.contains("hint: mass and volume need a density"));
    // A config alone does not turn a density on.
    let r = dimvexa_at_root(&["convert", "1", "L", "kg", "--config", WATER_CFG]);
    assert_eq!(r.code, 1);
    // With it: exact, and the assumption is printed next to the result.
    let r = dimvexa_at_root(&args(&["convert", "1", "L", "kg"]));
    assert_eq!((r.code, r.stdout.as_str()), (0, "0.9982067 kg\n"));
    assert!(
        r.stderr.contains("used density water_20C (998.2067 kg/m3;"),
        "{}",
        r.stderr
    );
    assert!(
        r.stderr
            .contains("air-free water of SMOW isotopic composition, 20 degC")
    );
    assert!(r.stderr.contains("Tanaka") && r.stderr.contains("water.toml:9"));
    let r = dimvexa_at_root(&args(&["convert", "1", "L", "kg", "--exact"]));
    assert_eq!(r.stdout, "9982067/10000000 = 0.9982067 kg\n");
    // Both directions, other units, and per time.
    assert_eq!(
        dimvexa_at_root(&args(&["convert", "1000", "kg", "m3"])).stdout,
        "1.0017965217023688 m^3\n"
    );
    assert_eq!(
        dimvexa_at_root(&args(&["convert", "2", "L/h", "kg/h", "--exact"])).stdout,
        "9982067/5000000 = 1.9964134 kg/h\n"
    );
    // Same-dimension conversions ignore the density; other mismatches stay errors.
    let r = dimvexa_at_root(&args(&["convert", "1", "m", "km"]));
    assert_eq!(r.stdout, "0.001 km\n");
    assert!(
        r.stderr.contains("density water_20C was not needed"),
        "{}",
        r.stderr
    );
    assert_eq!(dimvexa_at_root(&args(&["convert", "1", "L", "m"])).code, 1);
    assert_eq!(
        dimvexa_at_root(&args(&["convert", "1", "degC", "kg"])).code,
        1
    );
}

#[test]
fn density_json_records_the_assumption_and_marks_the_result_measured() {
    let r = dimvexa_at_root(&[
        "convert",
        "1",
        "L",
        "kg",
        "--json",
        "--config",
        WATER_CFG,
        "--const",
        "water_20C",
    ]);
    assert_eq!(r.code, 0);
    assert_eq!(r.stderr, "", "JSON mode keeps stderr clean");
    let v = json::parse(&r.stdout).unwrap();
    json::check_convert_schema(&v);
    let b = v.get("density").unwrap();
    assert_eq!(b.get("name").unwrap().as_str(), "water_20C");
    assert_eq!(b.get("value").unwrap().as_str(), "9982067/10000");
    assert_eq!(b.get("unit").unwrap().as_str(), "kg/m3");
    assert!(b.get("conditions").unwrap().as_str().contains("20 degC"));
    assert_eq!(b.get("file").unwrap().as_str(), WATER_CFG);
    assert_eq!(v.get("exactness").unwrap().as_str(), "measured");
    assert_eq!(
        v.get("output").unwrap().get("value").unwrap().as_str(),
        "0.9982067"
    );
    assert_eq!(
        v.get("exact").unwrap().get("value").unwrap().as_str(),
        "9982067/10000000"
    );
    assert!(
        v.get("sources")
            .unwrap()
            .as_array()
            .iter()
            .any(|s| s.as_str().contains("Tanaka") && s.as_str().contains("water_20C"))
    );
    // Without a density the field is present and null, and exactness is not downgraded.
    let v = json::parse(&dimvexa(&["convert", "1", "m", "km", "--json"]).stdout).unwrap();
    assert!(matches!(v.get("density").unwrap(), json::V::Null));
    assert_eq!(v.get("exactness").unwrap().as_str(), "defined");
}

#[test]
fn density_misuse_is_loud() {
    // Unknown name, with and without any density loaded; also when the conversion would not need it.
    let r = dimvexa_at_root(&["convert", "1", "m", "km", "--const", "water_20C"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("no loaded config has a [[constant]]"),
        "{}",
        r.stderr
    );
    let r = dimvexa_at_root(&[
        "convert", "1", "L", "kg", "--config", WATER_CFG, "--const", "nope",
    ]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("loaded densities: water_20C"),
        "{}",
        r.stderr
    );
    let r = dimvexa_at_root(&[
        "convert", "1", "L", "kg", "--config", WATER_CFG, "--const", "nope", "--json",
    ]);
    let v = json::parse(&r.stdout).unwrap();
    assert_eq!(
        v.get("error").unwrap().get("code").unwrap().as_str(),
        "usage"
    );
    // --const needs a value and belongs to convert, not to units.
    assert_eq!(dimvexa(&["convert", "1", "L", "kg", "--const"]).code, 2);
    assert_eq!(dimvexa(&["units", "--const", "x"]).code, 2);
    // A density missing its conditions or source is refused when the config is loaded.
    for (name, text, needle) in [
        (
            "nocond.toml",
            "[[constant]]\nid = \"dens\"\nname = \"dens\"\nvalue = \"1000\"\nunit = \"kg/m3\"\nexactness = \"measured\"\nsource = \"s\"\n",
            "'conditions'",
        ),
        (
            "nosrc.toml",
            "[[constant]]\nid = \"dens\"\nname = \"dens\"\nvalue = \"1000\"\nunit = \"kg/m3\"\nexactness = \"measured\"\nconditions = \"c\"\n",
            "'source'",
        ),
        (
            "zero.toml",
            "[[constant]]\nid = \"dens\"\nname = \"dens\"\nvalue = \"0\"\nunit = \"kg/m3\"\nexactness = \"measured\"\nconditions = \"c\"\nsource = \"s\"\n",
            "must be positive",
        ),
    ] {
        let path = config_file(name, text);
        let r = dimvexa(&["convert", "1", "m", "km", "--config", &path]);
        assert_eq!(r.code, 1, "{name}");
        assert!(r.stderr.contains(needle), "{name}: {}", r.stderr);
    }
}

#[test]
fn units_lists_the_densities_of_a_config() {
    let r = dimvexa_at_root(&["units", "mass", "--config", WATER_CFG]);
    assert_eq!(r.code, 0);
    assert!(r.stdout.contains("## config densities"));
    assert!(
        r.stdout
            .lines()
            .any(|l| l.starts_with("water_20C\tdensity\t9982067/10000\tkg/m3\t"))
    );
    assert!(
        !dimvexa(&["units", "mass"])
            .stdout
            .contains("config densities")
    );
    let v =
        json::parse(&dimvexa_at_root(&["units", "--json", "--config", WATER_CFG]).stdout).unwrap();
    json::check_units_schema(&v);
    assert_eq!(v.get("densities").unwrap().as_array().len(), 1);
}

/// The guide's shipped-config examples: every command and its output is real.
#[test]
fn guide_shipped_configs_are_real() {
    let readme = guide();
    let section = readme_section(&readme, "## Names and densities: `--config`");
    for args in [
        &["convert", "1", "ton", "kg", "--config", "us-customary"][..],
        &["convert", "1", "ton", "kg", "--config", "imperial"],
        &["convert", "1", "mt", "kg", "--config", "metric-trade"],
        &["convert", "1", "yr", "d", "--config", "year-julian"],
        &["convert", "1", "oz", "g", "--config", "us-customary"],
    ] {
        let r = dimvexa_at_root(args);
        let output = if r.code == 0 { r.stdout } else { r.stderr };
        let expected = format!("$ dimvexa {}\n{output}", args.join(" "));
        assert!(
            section.contains(&expected),
            "guide does not show:\n{expected}"
        );
    }
}

/// The guide's ambient-pressure example (ADR-022): the TOML is the example file, and the commands
/// are real.
#[test]
fn guide_ambient_example_is_real() {
    let readme = guide();
    let section = readme_section(
        &readme,
        "### Example: gauge pressure with your own ambient pressure",
    );
    let shown = section
        .split("```toml\n")
        .nth(1)
        .and_then(|b| b.split("```").next())
        .unwrap();
    let file = std::fs::read_to_string(repo_root().join("examples/configs/ambient.toml")).unwrap();
    assert_eq!(shown, file);
    for args in [
        &[
            "convert",
            "2",
            "barg_site",
            "bar",
            "--config",
            "examples/configs/ambient.toml",
        ][..],
        &[
            "convert",
            "3.01325",
            "bar",
            "barg_site",
            "--config",
            "examples/configs/ambient.toml",
        ],
    ] {
        let r = dimvexa_at_root(args);
        assert_eq!(r.code, 0, "{}", r.stderr);
        let expected = format!("$ dimvexa {}\n{}", args.join(" "), r.stdout);
        assert!(
            section.contains(&expected),
            "guide does not show:\n{expected}"
        );
    }
}

/// The guide's water example: the TOML is the example file, and every command is real.
#[test]
fn guide_water_example_is_real() {
    let readme = guide();
    let section = readme_section(
        &readme,
        "### Example: how much does a litre of water weigh?",
    );
    let shown = section
        .split("```toml\n")
        .nth(1)
        .and_then(|b| b.split("```").next())
        .unwrap();
    let file = std::fs::read_to_string(repo_root().join(WATER_CFG)).unwrap();
    for line in file
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
    {
        assert!(shown.contains(line), "guide TOML lacks: {line}");
    }
    for args in [
        &["convert", "1", "L", "kg", "--const", "998.2067kg/m3"][..],
        &[
            "convert",
            "1",
            "L",
            "kg",
            "--config",
            "water",
            "--const",
            "water_25C",
        ],
        &["convert", "1", "L", "kg"][..],
        &[
            "convert",
            "1",
            "L",
            "kg",
            "--config",
            WATER_CFG,
            "--const",
            "water_20C",
        ],
        &[
            "convert",
            "1",
            "gal_us",
            "tonne",
            "--config",
            WATER_CFG,
            "--const",
            "water_20C",
            "--exact",
        ],
    ] {
        let r = dimvexa_at_root(args);
        let output = if r.code == 0 {
            format!("{}{}", r.stdout, r.stderr)
        } else {
            r.stderr
        };
        let expected = format!("$ dimvexa {}\n{output}", args.join(" "));
        assert!(
            section.contains(&expected),
            "guide does not show:\n{expected}"
        );
    }
}

const OIL_CFG: &str = "examples/configs/oil.toml";

#[test]
fn a_config_can_define_a_unit() {
    let r = dimvexa_at_root(&["convert", "1", "bbl_oil", "L"]);
    assert_eq!(r.code, 1, "not defined without the config");
    assert!(r.stderr.starts_with("error[unknown_unit]"));
    let r = dimvexa_at_root(&["convert", "1", "bbl_oil", "L", "--config", OIL_CFG]);
    assert_eq!((r.code, r.stdout.as_str()), (0, "158.987294928 L\n"));
    let r = dimvexa_at_root(&[
        "convert", "1", "Mbbl_oil", "m3", "--exact", "--config", OIL_CFG,
    ]);
    assert_eq!(r.stdout, "9936705933/62500 = 158987.294928 m^3\n");
    // It combines with a density from another config: barrels of water in kilograms.
    let r = dimvexa_at_root(&[
        "convert",
        "1",
        "bbl_oil",
        "kg",
        "--config",
        OIL_CFG,
        "--config",
        WATER_CFG,
        "--const",
        "water_20C",
    ]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.starts_with("158.7021"), "{}", r.stdout);
    // The unit is a volume, not a mass.
    assert_eq!(
        dimvexa_at_root(&["convert", "1", "bbl_oil", "kg", "--config", OIL_CFG]).code,
        1
    );
}

#[test]
fn units_shows_which_units_are_yours() {
    let r = dimvexa_at_root(&["units", "volume", "--config", OIL_CFG]);
    assert_eq!(r.code, 0);
    assert!(
        r.stdout
            .lines()
            .any(|l| l.starts_with("bbl_oil\t")
                && l.contains("[yours: examples/configs/oil.toml:10]"))
    );
    assert!(
        !r.stdout
            .lines()
            .any(|l| l.starts_with("L\t") && l.contains("[yours"))
    );
    assert!(!dimvexa(&["units", "volume"]).stdout.contains("bbl_oil"));
    // The group table counts it too.
    let g = dimvexa_at_root(&["units", "--groups", "--config", OIL_CFG]);
    let base = dimvexa(&["units", "--groups"]);
    assert!(g.stdout.lines().any(|l| l == "volume\t33"));
    assert!(base.stdout.lines().any(|l| l == "volume\t32"));

    let v =
        json::parse(&dimvexa_at_root(&["units", "--json", "--config", OIL_CFG]).stdout).unwrap();
    json::check_units_schema(&v);
    let units = v.get("units").unwrap().as_array();
    let mine: Vec<_> = units
        .iter()
        .filter(|u| !matches!(u.get("origin").unwrap(), json::V::Null))
        .collect();
    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0].get("symbol").unwrap().as_str(), "bbl_oil");
    assert_eq!(
        mine[0].get("origin").unwrap().get("file").unwrap().as_str(),
        OIL_CFG
    );
    assert_eq!(mine[0].get("namespace").unwrap().as_str(), "user");
    let d =
        json::parse(&dimvexa_at_root(&["units", "bbl_oil", "--json", "--config", OIL_CFG]).stdout)
            .unwrap();
    json::check_units_schema(&d);
    let line = d
        .get("unit")
        .unwrap()
        .get("origin")
        .unwrap()
        .get("line")
        .unwrap();
    assert!((line.as_f64() - 10.0).abs() < f64::EPSILON);
}

#[test]
fn a_config_unit_that_takes_an_existing_name_is_refused() {
    for (name, symbol, base) in [
        ("m.toml", "m", "kg"),
        ("mm.toml", "mm", "kg"),
        ("ton.toml", "ton", "kg"),
    ] {
        let text = format!(
            "[[unit]]\nid = \"{symbol}\"\nbase = \"{base}\"\nfactor = \"2\"\nexactness = \"defined\"\nsource = \"s\"\n"
        );
        let path = config_file(name, &text);
        let r = dimvexa(&["convert", "1", "m", "km", "--config", &path]);
        assert_eq!(r.code, 1, "{symbol}");
        assert!(
            r.stderr.starts_with("error[invalid_definition]"),
            "{}",
            r.stderr
        );
        assert!(r.stderr.contains(&format!("{name}:1")), "{}", r.stderr);
    }
}

/// The guide's unit example: the TOML is the example file and the output is real.
#[test]
fn guide_unit_example_is_real() {
    let readme = guide();
    let section = readme_section(&readme, "### Example: a unit of your own");
    let shown = section
        .split("```toml\n")
        .nth(1)
        .and_then(|b| b.split("```").next())
        .unwrap();
    let file = std::fs::read_to_string(repo_root().join(OIL_CFG)).unwrap();
    for line in file
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
    {
        assert!(shown.contains(line), "guide TOML lacks: {line}");
    }
    for args in [
        &["convert", "1", "bbl_oil", "L", "--config", OIL_CFG][..],
        &[
            "convert", "1", "Mbbl_oil", "m3", "--config", OIL_CFG, "--exact",
        ],
        &["units", "bbl_oil", "--config", OIL_CFG],
    ] {
        let r = dimvexa_at_root(args);
        assert_eq!(r.code, 0);
        let expected = format!("$ dimvexa {}\n{}", args.join(" "), r.stdout);
        assert!(
            section.contains(&expected),
            "guide does not show:\n{expected}"
        );
    }
}

#[test]
fn units_name_says_when_the_name_is_yours() {
    let cfg = config_file("mine_detail.toml", TRADE);
    let r = dimvexa(&["units", "mt", "--config", &cfg]);
    assert_eq!(r.code, 0);
    assert!(r.stdout.starts_with("tonne\n"), "{}", r.stdout);
    assert!(
        r.stdout
            .contains("your name     'mt' means this unit in your config"),
        "{}",
        r.stdout
    );
    assert!(r.stdout.contains(&format!("{cfg}:3")));
    let v = json::parse(&dimvexa(&["units", "mt", "--json", "--config", &cfg]).stdout).unwrap();
    json::check_units_schema(&v);
    let m = v.get("unit").unwrap().get("mapping").unwrap();
    assert_eq!(m.get("name").unwrap().as_str(), "mt");
    assert_eq!(m.get("file").unwrap().as_str(), cfg);
    // The shipped name is not marked, and without the config there is no mapping.
    let v = json::parse(&dimvexa(&["units", "tonne", "--json", "--config", &cfg]).stdout).unwrap();
    assert!(matches!(
        v.get("unit").unwrap().get("mapping").unwrap(),
        json::V::Null
    ));
    assert!(!dimvexa(&["units", "tonne"]).stdout.contains("your name"));
}

#[test]
fn option_values_are_checked() {
    // An option is not a value: `--config --json` is a missing file name, reported as JSON.
    let r = dimvexa(&["convert", "1", "m", "km", "--config", "--exact"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("'--config' needs a value"),
        "{}",
        r.stderr
    );
    let r = dimvexa(&["convert", "1", "m", "km", "--json", "--config", "--exact"]);
    assert_eq!(r.code, 2);
    let v = json::parse(&r.stdout).unwrap();
    assert_eq!(
        v.get("error").unwrap().get("code").unwrap().as_str(),
        "usage"
    );
    // Two densities are an error, not silently the last one.
    let r = dimvexa(&["convert", "1", "L", "kg", "--const", "a", "--const=b"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("'--const' is given twice"),
        "{}",
        r.stderr
    );
}

#[test]
fn an_unneeded_density_is_mentioned_not_silent() {
    let r = dimvexa_at_root(&[
        "convert",
        "1",
        "kg",
        "g",
        "--config",
        WATER_CFG,
        "--const",
        "water_20C",
    ]);
    assert_eq!((r.code, r.stdout.as_str()), (0, "1000 g\n"));
    assert!(
        r.stderr.contains("density water_20C was not needed"),
        "{}",
        r.stderr
    );
    // JSON says it with a null density and stays quiet on stderr.
    let r = dimvexa_at_root(&[
        "convert",
        "1",
        "kg",
        "g",
        "--json",
        "--config",
        WATER_CFG,
        "--const",
        "water_20C",
    ]);
    assert_eq!(r.stderr, "");
    let v = json::parse(&r.stdout).unwrap();
    assert!(matches!(v.get("density").unwrap(), json::V::Null));
}

#[test]
fn a_density_does_not_apply_to_other_dimensions_that_differ_by_a_density() {
    for (from, to) in [("kg/L", "m"), ("kg/m2", "mm"), ("kg", "m3/s")] {
        let r = dimvexa_at_root(&[
            "convert",
            "1",
            from,
            to,
            "--config",
            WATER_CFG,
            "--const",
            "water_20C",
        ]);
        assert_eq!(r.code, 1, "{from} -> {to}");
        assert!(
            r.stderr.starts_with("error[dimension_mismatch]"),
            "{}",
            r.stderr
        );
        assert!(
            !r.stderr.contains("hint:"),
            "no density hint for {from} -> {to}"
        );
    }
}

#[test]
fn a_prefix_on_an_ambiguous_name_is_refused_even_with_a_config() {
    let cfg = config_file("kcal.toml", "[map]\nkcal = \"cal_th\"\n");
    let r = dimvexa(&["convert", "1", "kcal", "J", "--config", &cfg]);
    assert_eq!(r.code, 1);
    assert!(
        r.stderr.starts_with("error[invalid_definition]"),
        "{}",
        r.stderr
    );
    assert!(
        r.stderr.contains("'kcal'") && r.stderr.contains("kcal.toml:2"),
        "{}",
        r.stderr
    );
    // The bare name can be resolved, and then its prefixed forms follow it.
    let cfg = config_file("cal.toml", "[map]\ncal = \"cal_th\"\n");
    assert_eq!(
        dimvexa(&["convert", "1", "kcal", "J", "--config", &cfg]).stdout,
        "4184 J\n"
    );
}

/// KL-10: `units tonne` does not list the names your config gives the unit.
#[test]
fn known_limitation_kl_10_shipped_name_lookup_does_not_list_your_names() {
    let cfg = config_file("kl10.toml", TRADE);
    let v = json::parse(&dimvexa(&["units", "tonne", "--json", "--config", &cfg]).stdout).unwrap();
    let aliases = v.get("unit").unwrap().get("aliases").unwrap().as_array();
    let aliases: Vec<&str> = aliases.iter().map(json::V::as_str).collect();
    assert_eq!(aliases, ["t"], "KL-10 fixed? then `mt` is listed for tonne");
}

/// KL-12: the density hint is in the text error only; the JSON error has none.
#[test]
fn known_limitation_kl_12_density_hint_is_text_only() {
    let text = dimvexa(&["convert", "1", "L", "kg"]);
    assert!(text.stderr.contains("hint: mass and volume need a density"));
    let json_err = dimvexa(&["convert", "1", "L", "kg", "--json"]);
    assert!(
        !json_err.stdout.contains("hint"),
        "KL-12 fixed? then the JSON carries the hint"
    );
}

/// A usage error carries the schema of the command word, whatever the options are called
/// (this used to be KL-3: any argument equal to `units` flipped the schema).
#[test]
fn a_usage_error_follows_the_command_word_not_an_option_value() {
    let r = dimvexa(&[
        "convert", "1", "m", "km", "--const", "units", "--config", "--json",
    ]);
    assert_eq!(r.code, 2);
    let v = json::parse(&r.stdout).unwrap();
    assert_eq!(v.get("schema").unwrap().as_str(), "dimvexa.convert/3");
}

/// KL-28: US customary units that need a primary source are not shipped.
#[test]
fn known_limitation_kl_28_us_customary_units_without_a_source_are_unknown() {
    for unit in ["hogshead", "bbl_us_liquid", "ton_force_short", "pottle"] {
        let r = dimvexa(&["convert", "1", unit, "L"]);
        assert_eq!(
            r.code, 1,
            "KL-28 fixed? then {unit} ships: update the entry"
        );
    }
}

/// KL-29: no printer's point or pica (two different points exist).
#[test]
fn known_limitation_kl_29_points_and_picas_are_unknown() {
    for unit in ["pica", "point_dtp"] {
        let r = dimvexa(&["convert", "1", unit, "mm"]);
        assert_eq!(
            r.code, 1,
            "KL-29 fixed? then {unit} ships: update the entry"
        );
    }
}

/// KL-30: no US survey league.
#[test]
fn known_limitation_kl_30_us_survey_league_is_unknown() {
    let r = dimvexa(&["convert", "1", "league_us_survey", "m"]);
    assert_eq!(
        r.code, 1,
        "KL-30 fixed? then the survey league ships: update the entry"
    );
}

/// ADR-026: a unit has a status; the units built on the US survey foot are legacy.
#[test]
fn units_show_their_status() {
    let status = |id: &str| {
        let r = dimvexa(&["units", id, "--json"]);
        assert_eq!(r.code, 0, "{id}");
        json::parse(&r.stdout)
            .unwrap()
            .get("unit")
            .unwrap()
            .get("status")
            .unwrap()
            .as_str()
            .to_string()
    };
    assert_eq!(status("m"), "current");
    assert_eq!(status("ft"), "current");
    for id in [
        "ft_us_survey",
        "mi_us_survey",
        "acre_us_survey",
        "chain_us_survey",
    ] {
        assert_eq!(status(id), "legacy", "{id}");
    }
    // a prefixed unit is current
    assert_eq!(status("km"), "current");
    let text = dimvexa(&["units", "ft_us_survey"]).stdout;
    assert!(
        text.lines()
            .any(|l| l.trim_end() == "  status        legacy")
    );
    // the list has a status column, and every row has a status
    let list = dimvexa(&["units"]).stdout;
    assert!(list.contains("exactness, status, prefixes"));
    let json = json::parse(&dimvexa(&["units", "--json"]).stdout).unwrap();
    let legacy = json
        .get("units")
        .unwrap()
        .as_array()
        .iter()
        .filter(|u| u.get("status").unwrap().as_str() == "legacy")
        .count();
    assert!(legacy >= 12, "{legacy}");
}

/// ADR-026: a config unit has a status too; it defaults to current and shows in `configs`.
#[test]
fn config_units_show_their_status() {
    let cfg = config_file(
        "status.toml",
        "[[unit]]\nid = \"oldchain\"\nbase = \"m\"\nfactor = \"20\"\nexactness = \"defined\"\nstatus = \"legacy\"\nsource = \"s\"\nnote = \"legacy: kept for old plans\"\n\n[[unit]]\nid = \"newchain\"\nbase = \"m\"\nfactor = \"21\"\nexactness = \"defined\"\nsource = \"s\"\n",
    );
    let r = dimvexa(&["configs", &cfg, "--json"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let v = json::parse(&r.stdout).unwrap();
    let units = v.get("config").unwrap().get("units").unwrap().as_array();
    let status = |i: usize| units[i].get("status").unwrap().as_str().to_string();
    assert_eq!(
        (status(0).as_str(), status(1).as_str()),
        ("legacy", "current")
    );
    let text = dimvexa(&["configs", &cfg]).stdout;
    assert!(text.contains("exactness, status, source"));
    let r = dimvexa(&["units", "oldchain", "--config", &cfg]);
    assert!(
        r.stdout
            .lines()
            .any(|l| l.trim_end() == "  status        legacy")
    );
    // a legacy unit still converts
    assert_eq!(
        dimvexa(&["convert", "1", "oldchain", "m", "--config", &cfg]).stdout,
        "20 m\n"
    );
    // without a reason it is refused
    let bad = config_file(
        "status_bad.toml",
        "[[unit]]\nid = \"x\"\nbase = \"m\"\nfactor = \"2\"\nexactness = \"defined\"\nstatus = \"legacy\"\nsource = \"s\"\n",
    );
    let r = dimvexa(&["convert", "1", "x", "m", "--config", &bad]);
    assert_eq!(r.code, 1);
    assert!(r.stderr.contains("must say why"), "{}", r.stderr);
}

/// `docs/known-limitations.md` lists every limitation these tests pin, and each pinned entry
/// has a test named after it somewhere in the workspace.
#[test]
fn known_limitations_document_lists_the_pinned_entries() {
    let doc = std::fs::read_to_string(repo_root().join("docs/known-limitations.md")).unwrap();
    let mut sources = String::new();
    for dir in ["crates/dimvexa-cli/tests", "crates/dimvexa-testkit/tests"] {
        for entry in std::fs::read_dir(repo_root().join(dir)).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "rs") {
                sources.push_str(&std::fs::read_to_string(path).unwrap());
            }
        }
    }
    for id in PINNED_LIMITATIONS {
        assert!(
            doc.contains(&format!("| KL-{id} |")),
            "docs/known-limitations.md lacks KL-{id}"
        );
        assert!(
            sources.contains(&format!("fn known_limitation_kl_{id}_")),
            "no test is named known_limitation_kl_{id}_..."
        );
    }
}

/// The entries of `docs/known-limitations.md` that a test pins.
const PINNED_LIMITATIONS: [u32; 18] = [
    1, 4, 6, 7, 8, 9, 10, 12, 14, 15, 16, 17, 18, 24, 25, 28, 29, 30,
];

/// Real outputs validate against the schema files in `docs/schemas/`, not only against the
/// hand-written checks in `support/json.rs`.
#[test]
fn outputs_validate_against_the_schema_files() {
    let schema = |name: &str| {
        json::parse(&std::fs::read_to_string(repo_root().join("docs/schemas").join(name)).unwrap())
            .unwrap()
    };
    let (convert, units, configs, constants, calc) = (
        schema("dimvexa.convert-3.schema.json"),
        schema("dimvexa.units-5.schema.json"),
        schema("dimvexa.configs-3.schema.json"),
        schema("dimvexa.constants-1.schema.json"),
        schema("dimvexa.calc-1.schema.json"),
    );
    let cfg = config_file("schema_check.toml", TRADE);
    let w = ["--config", WATER_CFG, "--const", "water_20C"];
    let o = ["--config", OIL_CFG];
    let cases: Vec<(&json::V, Vec<&str>)> = vec![
        (&convert, vec!["convert", "10", "m/s", "km/h", "--json"]),
        (&convert, vec!["convert", "100", "degC", "degF", "--json"]),
        // ADR-018: pi and powers of ten in exact numbers
        (&convert, vec!["convert", "90", "deg", "rad", "--json"]),
        (&convert, vec!["convert", "1", "rad", "deg", "--json"]),
        (&convert, vec!["convert", "1", "TeV^2", "J^2", "--json"]),
        (&units, vec!["units", "deg", "--json"]),
        (&units, vec!["units", "eV", "--json"]),
        (
            &convert,
            [&["convert", "1", "L", "kg", "--json"][..], &w].concat(),
        ),
        (
            &convert,
            [&[
                "convert",
                "1",
                "bbl_oil",
                "kg",
                "--json",
                "--config",
                OIL_CFG,
                "--config",
                WATER_CFG,
                "--const",
                "water_20C",
            ][..]]
            .concat(),
        ),
        (&convert, vec!["convert", "1", "ton", "kg", "--json"]),
        (&convert, vec!["convert", "1", "m", "--json"]),
        (
            &convert,
            vec!["convert", "1", "mt", "kg", "--json", "--config", &cfg],
        ),
        (
            &convert,
            vec!["convert", "1", "L", "kg", "--json", "--const", "nope"],
        ),
        (&units, vec!["units", "--json"]),
        (&units, vec!["units", "--groups", "--json"]),
        (&units, vec!["units", "mass", "--json", "--config", &cfg]),
        (&units, [&["units", "--json"][..], &w[..2], &o].concat()),
        (&units, vec!["units", "psi", "--json"]),
        (&units, vec!["units", "mt", "--json", "--config", &cfg]),
        (
            &units,
            vec!["units", "bbl_oil", "--json", "--config", OIL_CFG],
        ),
        (&units, vec!["units", "zork", "--json"]),
        (&units, vec!["units", "a", "b", "--json"]),
        (
            &convert,
            vec![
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
            &convert,
            vec![
                "convert",
                "1",
                "L",
                "kg",
                "--json",
                "--config",
                "water",
                "--const",
                "water_25C",
            ],
        ),
        (
            &convert,
            vec![
                "convert",
                "1",
                "ton",
                "kg",
                "--json",
                "--config",
                "us-customary",
            ],
        ),
        (&units, vec!["units", "--json", "--config", "imperial"]),
        (&configs, vec!["configs", "--json"]),
        (&configs, vec!["configs", "us-customary", "--json"]),
        (&configs, vec!["configs", "water", "--json"]),
        (&configs, vec!["configs", OIL_CFG, "--json"]),
        (&configs, vec!["configs", "nope", "--json"]),
        (&configs, vec!["configs", "a", "b", "--json"]),
        (&constants, vec!["constants", "--json"]),
        (&constants, vec!["constants", "planck_constant", "--json"]),
        (&constants, vec!["constants", "--json", "--config", "water"]),
        (&constants, vec!["constants", "nope", "--json"]),
        (&constants, vec!["constants", "a", "b", "--json"]),
        // `calc`: exact, approximate, with names, with a config, and every kind of failure
        (&calc, vec!["calc", "2 m * 3 m", "--json"]),
        (&calc, vec!["calc", "sqrt(2 m2)", "--to", "cm", "--json"]),
        (
            &calc,
            vec![
                "calc",
                "a * sqrt(2 * dp / rho)",
                "--var",
                "a=10 cm2",
                "--var",
                "dp=50 kPa",
                "--var",
                "rho=998 kg/m3",
                "--to",
                "L/s",
                "--json",
            ],
        ),
        (
            &calc,
            vec![
                "calc",
                "1 ton * 1 g_n",
                "--json",
                "--config",
                "us-customary",
            ],
        ),
        (&calc, vec!["calc", "1 m + 1 s", "--json"]),
        (&calc, vec!["calc", "1 +", "--json"]),
        (&calc, vec!["calc", "--json"]),
        (&calc, vec!["calc", "1 m", "--var", "bad", "--json"]),
    ];
    for (schema, args) in cases {
        let r = dimvexa_at_root(&args);
        let v = json::parse(&r.stdout).unwrap_or_else(|e| panic!("{args:?}: {e}\n{}", r.stdout));
        if let Some(m) = json::schema_mismatch(schema, &v, "$") {
            panic!("{args:?} does not match its schema: {m}\n{}", r.stdout);
        }
    }
}

/// KL-14: a mapping target must be a symbol or alias, not a prefixed form such as `kg`.
#[test]
fn known_limitation_kl_14_a_mapping_target_cannot_be_a_prefixed_form() {
    let cfg = config_file("kl14.toml", "[map]\nPallet = \"kg\"\n");
    let r = dimvexa(&["convert", "1", "Pallet", "g", "--config", &cfg]);
    assert_eq!(r.code, 1, "KL-14 fixed? then Pallet = \"kg\" works");
    assert!(
        r.stderr.contains("'kg' is not a unit symbol or alias"),
        "{}",
        r.stderr
    );
}

/// KL-15: a config must be a regular file of at most 1 MiB.
#[test]
fn known_limitation_kl_15_config_files_are_capped() {
    let big = config_file("kl15.toml", &"# padding\n".repeat(120_000));
    let r = dimvexa(&["convert", "1", "m", "km", "--config", &big]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("larger than 1048576 bytes"),
        "{}",
        r.stderr
    );
    let dir = env!("CARGO_TARGET_TMPDIR");
    let r = dimvexa(&["convert", "1", "m", "km", "--config", dir]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("not a regular file"), "{}", r.stderr);
}

/// KL-16: the candidates offered for an ambiguous prefixed name include forms that do not
/// exist (`Mitonne`: tonne takes no binary prefixes). Present before the config layer.
#[test]
fn known_limitation_kl_16_prefixed_ambiguity_candidates_are_not_all_valid() {
    let r = dimvexa(&["convert", "1", "Miton", "kg"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stderr.contains("Mitonne"),
        "KL-16 fixed? then only valid forms are offered: {}",
        r.stderr
    );
}

/// KL-17: a user unit named like a group is listed by `units GROUP`, not looked up.
#[test]
fn known_limitation_kl_17_a_unit_named_like_a_group_is_shadowed_by_the_group() {
    let cfg = config_file(
        "kl17.toml",
        "[[unit]]\nid = \"volume\"\nbase = \"L\"\nfactor = \"2\"\nexactness = \"defined\"\nsource = \"s\"\n",
    );
    let r = dimvexa(&["units", "volume", "--config", &cfg]);
    assert_eq!(r.code, 0);
    assert!(
        r.stdout.contains("## volume") && !r.stdout.starts_with("volume\n"),
        "KL-17 fixed? then the unit's details are shown"
    );
    assert_eq!(
        dimvexa(&["convert", "1", "volume", "L", "--config", &cfg]).stdout,
        "2 L\n"
    );
}

/// KL-18: `--` ends the options (fixed with `calc`, so an expression may be `-h`), but an
/// unknown short option is still read as a value.
#[test]
fn known_limitation_kl_18_end_of_options_and_short_options() {
    assert_eq!(
        dimvexa(&["convert", "1", "m", "km", "--"]).stdout,
        "0.001 km\n"
    );
    assert_eq!(
        dimvexa(&["convert", "--", "-40", "degC", "degF"]).stdout,
        "-40 degF\n"
    );
    let r = dimvexa(&["-x", "m", "km"]);
    assert_eq!(
        (r.code, r.stderr.starts_with("error[invalid_number]")),
        (1, true)
    );
}

#[test]
fn a_density_note_never_misstates_the_density() {
    let tiny = config_file(
        "tiny.toml",
        "[[constant]]\nid = \"tiny\"\nname = \"tiny\"\nvalue = \"1/1000000000000000000000\"\nunit = \"kg/m3\"\nexactness = \"measured\"\nconditions = \"c\"\nsource = \"s\"\n",
    );
    let r = dimvexa(&[
        "convert", "1", "kg", "m3", "--config", &tiny, "--const", "tiny",
    ]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stderr
            .contains("1/1000000000000000000000 (about 0.000000000000000)"),
        "{}",
        r.stderr
    );
    let third = config_file(
        "third.toml",
        "[[constant]]\nid = \"third\"\nname = \"third\"\nvalue = \"1000/3\"\nunit = \"kg/m3\"\nexactness = \"measured\"\nconditions = \"c\"\nsource = \"s\"\n",
    );
    let r = dimvexa(&[
        "convert", "3", "L", "kg", "--config", &third, "--const", "third", "--exact",
    ]);
    assert!(
        r.stderr.contains("1000/3 (about 333.333333333333333)"),
        "{}",
        r.stderr
    );
    // A short exact decimal is shown plainly, and control characters in the config text are cleaned.
    let cfg = config_file(
        "ctl.toml",
        "[[constant]]\nid = \"dens\"\nname = \"dens\"\nvalue = \"998.2067\"\nunit = \"kg/m3\"\nexactness = \"measured\"\nconditions = \"a\tb\"\nsource = \"s\"\n",
    );
    let r = dimvexa(&[
        "convert", "1", "L", "kg", "--config", &cfg, "--const", "dens",
    ]);
    assert!(r.stderr.contains("(998.2067 kg/m3; a b;"), "{}", r.stderr);
}

#[test]
fn units_json_marks_the_ambiguous_names_a_config_resolves() {
    let cfg = config_file("resolved.toml", TRADE);
    let v = json::parse(&dimvexa(&["units", "--json", "--config", &cfg]).stdout).unwrap();
    json::check_units_schema(&v);
    let amb = v.get("ambiguous").unwrap().as_array();
    let by = |sym: &str| {
        amb.iter()
            .find(|a| a.get("symbol").unwrap().as_str() == sym)
            .unwrap()
    };
    assert_eq!(
        by("mt")
            .get("resolved_by")
            .unwrap()
            .get("unit")
            .unwrap()
            .as_str(),
        "tonne"
    );
    assert!(matches!(
        by("gal").get("resolved_by").unwrap(),
        json::V::Null
    ));
    let text = dimvexa(&["units", "mass", "--config", &cfg]).stdout;
    assert!(text.contains("refused unless your config resolves them"));
}

/// KL-19 is closed (ADR-018): the angle units carry pi as a symbol, so they are exact.
#[test]
fn angle_units_are_exact_with_pi_kept_symbolic() {
    let r = dimvexa(&["convert", "180", "deg", "rad", "--exact"]);
    assert_eq!(
        (r.code, r.stdout.as_str()),
        (0, "pi = 3.141592653589793 rad\n")
    );
    // Half a turn in other units, exactly, and the decimal stays the default output.
    assert_eq!(
        dimvexa(&["convert", "90", "deg", "rad", "--exact"]).stdout,
        "1/2 pi = 1.5707963267948966 rad\n"
    );
    assert_eq!(
        dimvexa(&["convert", "90", "deg", "rad"]).stdout,
        "1.5707963267948966 rad\n"
    );
    assert_eq!(
        dimvexa(&["convert", "1", "rad", "deg", "--exact"]).stdout,
        "180 pi^-1 = 57.29577951308232 deg\n"
    );
    assert_eq!(
        dimvexa(&["convert", "60", "arcmin", "deg", "--exact"]).stdout,
        "1 deg\n"
    );
    assert_eq!(
        dimvexa(&["convert", "1", "grad", "arcsec", "--exact"]).stdout,
        "3240 arcsec\n"
    );
    // The JSON carries the symbolic value and the rounded decimal.
    let r = dimvexa(&["convert", "90", "deg", "rad", "--json"]);
    let v = json::parse(&r.stdout).unwrap();
    json::check_convert_schema(&v);
    let exact = v.get("exact").unwrap();
    assert_eq!(exact.get("value").unwrap().as_str(), "1/2 pi");
    assert_eq!(exact.get("decimal").unwrap().as_str(), "1.5707963267948966");
    assert_eq!(exact.get("factor").unwrap().as_str(), "1/180 pi");
    assert_eq!(v.get("exactness").unwrap().as_str(), "defined");
    let out = v.get("output").unwrap();
    assert_eq!(out.get("value").unwrap().as_str(), "1.5707963267948966");
    assert!(out.get("truncated").unwrap().as_bool());
}

/// The guide's angle examples (`2 pirad`, `turn`) run against the shipped example config.
#[test]
fn guide_angle_examples_are_real() {
    const CFG: &str = "examples/configs/angle.toml";
    let section = readme_section(&guide(), "## Angles and pi");
    for (args, out) in [
        (
            &["convert", "2", "pirad", "deg", "--config", CFG][..],
            "360 deg",
        ),
        (
            &["convert", "1", "turn", "rad", "--config", CFG][..],
            "6.283185307179586 rad",
        ),
    ] {
        let r = dimvexa_at_root(args);
        assert_eq!((r.code, r.stdout.trim_end()), (0, out), "{}", r.stderr);
        assert!(section.contains(&format!("$ dimvexa {}\n   {out}", args.join(" "))));
    }
    for (args, out) in [
        (&["convert", "4pi", "rad", "deg"][..], "720 deg"),
        (&["convert", "pi/2", "rad", "deg"][..], "90 deg"),
        (
            &["convert", "4pi", "m", "m", "--exact"][..],
            "4 pi = 12.566370614359172 m",
        ),
    ] {
        let r = dimvexa_at_root(args);
        assert_eq!((r.code, r.stdout.trim_end()), (0, out), "{}", r.stderr);
        assert!(section.contains(&format!("$ dimvexa {}\n   {out}", args.join(" "))));
    }
    let r = dimvexa_at_root(&["convert", "2", "pirad", "deg", "--config", CFG, "--exact"]);
    assert_eq!(r.stdout.trim_end(), "360 deg");
    // `turn` is exactly 2 pi rad (the config defines it as 360 deg).
    let r = dimvexa_at_root(&["convert", "1", "turn", "rad", "--config", CFG, "--exact"]);
    assert_eq!(r.stdout.trim_end(), "2 pi = 6.283185307179586 rad");
    assert_eq!(
        dimvexa(&["convert", "1", "deg", "1"]).stdout,
        "0.017453292519943295 1\n"
    );
    assert_eq!(
        dimvexa(&["convert", "6.283185307179586", "rad", "deg"]).stdout,
        "360 deg\n"
    );
}

/// ADR-020 (KL-21 fixed): an angle per time and a cycle rate are different kinds, so
/// `rad/s` and `Hz` do not convert; each still converts to a plain `1/s`.
#[test]
fn an_angle_rate_and_a_cycle_rate_do_not_convert() {
    for (from, to) in [("rad/s", "Hz"), ("Hz", "rad/s"), ("deg/s", "kHz")] {
        let r = dimvexa(&["convert", "1", from, to]);
        assert_eq!(r.code, 1, "{from} -> {to}: {}", r.stderr);
        assert!(r.stderr.contains("kind_mismatch"), "{}", r.stderr);
        assert!(r.stderr.contains("2 pi"), "{}", r.stderr);
    }
    // Same kind, and angular or cycle to a plain unit, still convert.
    for (from, to, want) in [
        ("rad/s", "1/s", "1 1/s\n"),
        ("Hz", "1/s", "1 1/s\n"),
        ("Hz", "Bq", "1 Bq\n"),
        ("kHz", "Hz", "1000 Hz\n"),
    ] {
        assert_eq!(
            dimvexa(&["convert", "1", from, to]).stdout,
            want,
            "{from} -> {to}"
        );
    }
}

/// ADR-018 step 3 (KL-20 fixed): pi and operators in a value, exact.
#[test]
fn a_value_may_contain_pi_and_operators() {
    for (value, want) in [
        ("4pi", "720 deg"),
        ("4π", "720 deg"),
        ("4 pi", "720 deg"),
        ("4*pi", "720 deg"),
        ("pi/2", "90 deg"),
        ("1/2*pi", "90 deg"),
        ("pi ^ 2 / pi", "180 deg"),
        ("1/(2*pi)", "9.118906527810399 deg"),
        ("-pi", "-180 deg"),
        ("(pi)^2/pi", "180 deg"),
    ] {
        let r = dimvexa(&["convert", value, "rad", "deg"]);
        assert_eq!(r.code, 0, "{value}: {}", r.stderr);
        assert_eq!(r.stdout.trim_end(), want, "{value}");
    }
    // the value written with spaces is several words on the command line
    for words in [
        &["4", "pi", "rad", "deg"][..],
        &["4", "pi", "rad", "to", "deg"],
        &["4", "*", "pi", "rad", "deg"],
        &["2", "*", "pi", "rad", "deg"][..],
        &["pi", "^", "2", "/", "pi", "rad", "deg"],
        &["4", "pi/2", "rad", "deg"],
        &["4", "*pi", "rad", "deg"],
        &["pi", "^2", "rad", "deg"],
    ] {
        let mut args = vec!["convert"];
        args.extend_from_slice(words);
        let r = dimvexa(&args);
        assert_eq!(r.code, 0, "{words:?}: {}", r.stderr);
        assert!(r.stdout.ends_with(" deg\n"), "{words:?}");
    }
    assert_eq!(dimvexa(&["4", "pi", "rad", "deg"]).stdout, "720 deg\n");
    // a unit written with an operator is not folded into the value
    assert_eq!(
        dimvexa(&["convert", "5", "1/s", "to", "Hz"]).stdout,
        "5 Hz\n"
    );
    // pi into a temperature scale with an offset is refused with its own message
    let r = dimvexa(&["convert", "pi", "degC", "degF"]);
    assert!(r.stderr.starts_with("error[refused]"), "{}", r.stderr);
    // pi is not rounded in the input: 2 pi rad is exactly a turn
    let r = dimvexa_at_root(&[
        "convert",
        "2pi",
        "rad",
        "turn",
        "--config",
        "examples/configs/angle.toml",
        "--exact",
    ]);
    assert_eq!(r.stdout.trim_end(), "1 turn");
    // the exact result keeps pi, the decimal is rounded once
    let r = dimvexa(&["convert", "720", "deg", "rad", "--exact"]);
    assert_eq!(r.stdout.trim_end(), "4 pi = 12.566370614359172 rad");
    let r = dimvexa(&["convert", "4pi", "m", "m", "--exact"]);
    assert_eq!(r.stdout.trim_end(), "4 pi = 12.566370614359172 m");
}

#[test]
fn a_value_with_a_bad_constant_or_operator_is_loud() {
    for (value, code) in [
        ("2*tau", "invalid_number"),
        ("2+3", "invalid_number"),
        ("pi/", "invalid_number"),
        ("(pi", "invalid_number"),
        ("pi/0", "division_by_zero"),
        ("2*planck_constant", "refused"),
        ("1/2pi", "ambiguous_expression"),
        ("1/2 pi", "ambiguous_expression"),
        ("2e", "invalid_number"),
        ("2*boltzmann_constant", "refused"),
    ] {
        let r = dimvexa(&["convert", value, "rad", "deg"]);
        assert_eq!(r.code, 1, "{value}");
        assert!(
            r.stderr.starts_with(&format!("error[{code}]")),
            "{value}: {}",
            r.stderr
        );
    }
}

// ---- one --config for shipped names and paths, --const, `configs` (ADR-014) ----

#[test]
fn config_takes_a_shipped_name_or_a_path() {
    // A bare name is a shipped config; the result records it as bundled:NAME with a hash.
    let r = dimvexa(&[
        "convert",
        "1",
        "ton",
        "kg",
        "--config",
        "us-customary",
        "--json",
    ]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let v = json::parse(&r.stdout).unwrap();
    let cfg = &v.get("config").unwrap().as_array()[0];
    assert_eq!(cfg.get("file").unwrap().as_str(), "bundled:us-customary");
    assert!(cfg.get("hash").unwrap().as_str().starts_with("fnv1a64:"));
    // Left to right, later wins: imperial after us gives the long ton.
    let r = dimvexa(&[
        "convert",
        "1",
        "ton",
        "kg",
        "--config",
        "us-customary",
        "--config",
        "imperial",
    ]);
    assert_eq!(r.stdout, "1016.0469088 kg\n");
    // A bare word is never a file, even when a file of that name exists: ./name is the file.
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("bare_name");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("us-customary"), "[map]\nton = \"tonne\"\n").unwrap();
    let run = |spec: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_dimvexa"))
            .args(["convert", "1", "ton", "kg", "--config", spec])
            .current_dir(&dir)
            .output()
            .unwrap();
        String::from_utf8(out.stdout).unwrap()
    };
    assert_eq!(
        run("us-customary"),
        "907.18474 kg\n",
        "the shipped one, not the file"
    );
    assert_eq!(run("./us-customary"), "1000 kg\n", "the file");
    // An unknown name lists the shipped ones and exits 2 (a usage error).
    let r = dimvexa(&["convert", "1", "ton", "kg", "--config", "uss"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("no config named 'uss'"), "{}", r.stderr);
    assert!(
        r.stderr
            .contains("us-customary, us-survey, imperial, metric-trade"),
        "{}",
        r.stderr
    );
    // Without any config the strict names stay refused.
    assert_eq!(dimvexa(&["convert", "1", "ton", "kg"]).code, 1);
}

#[test]
fn the_shipped_configs_resolve_their_names() {
    for (cfg, args, want) in [
        ("us-customary", ["1", "gal", "L"], "3.785411784 L\n"),
        ("imperial", ["1", "gal", "L"], "4.54609 L\n"),
        ("us-customary", ["1", "mile", "km"], "1.609344 km\n"),
        ("metric-trade", ["1", "mt", "kg"], "1000 kg\n"),
        ("year-julian", ["1", "yr", "d"], "365.25 d\n"),
        ("year-civil", ["1", "year", "d"], "365 d\n"),
    ] {
        let r = dimvexa(&[&["convert"][..], &args, &["--config", cfg]].concat());
        assert_eq!(
            (r.code, r.stdout.as_str()),
            (0, want),
            "{cfg}: {}",
            r.stderr
        );
    }
    // oz is refused in both: a mass or a volume in each country.
    for cfg in ["us-customary", "imperial"] {
        let r = dimvexa(&["convert", "1", "oz", "g", "--config", cfg]);
        assert_eq!(r.code, 1);
        assert!(
            r.stderr.starts_with("error[ambiguous_symbol]"),
            "{}",
            r.stderr
        );
    }
}

#[test]
fn a_density_is_a_name_or_the_callers_own_number() {
    // The caller's own number: any unit of mass per volume, converted exactly.
    for (density, want) in [
        ("998.2067kg/m3", "0.9982067 kg\n"),
        ("998.2067 kg/m3", "0.9982067 kg\n"),
        ("0.9982067 g/cm3", "0.9982067 kg\n"),
        ("0.9982067 kg/L", "0.9982067 kg\n"),
    ] {
        let r = dimvexa(&["convert", "1", "L", "kg", "--const", density]);
        assert_eq!(
            (r.code, r.stdout.as_str()),
            (0, want),
            "{density}: {}",
            r.stderr
        );
        assert!(r.stderr.contains("supplied by the caller"), "{}", r.stderr);
        assert!(r.stderr.contains("source: none"), "{}", r.stderr);
    }
    // JSON: a `density` object with the caller's number and no source.
    let r = dimvexa(&[
        "convert",
        "1",
        "L",
        "kg",
        "--const",
        "998.2067kg/m3",
        "--json",
    ]);
    let v = json::parse(&r.stdout).unwrap();
    json::check_convert_schema(&v);
    assert_eq!(v.get("exactness").unwrap().as_str(), "measured");
    let d = v.get("density").unwrap();
    assert_eq!(d.get("value").unwrap().as_str(), "9982067/10000");
    assert_eq!(d.get("file").unwrap().as_str(), "--const");
    // A named density from a shipped config carries its conditions and source.
    let r = dimvexa(&[
        "convert",
        "1",
        "L",
        "kg",
        "--config",
        "water",
        "--const",
        "water_25C",
    ]);
    assert_eq!((r.code, r.stdout.as_str()), (0, "0.99704702 kg\n"));
    assert!(r.stderr.contains("VSMOW water, 25 degC"), "{}", r.stderr);
    assert!(r.stderr.contains("Tanaka"), "{}", r.stderr);
    // Exponent form and a sign are part of the number; an `e` that starts a unit is not.
    for (density, want) in [
        ("1e3 kg/m3", "1000 kg\n"),
        ("1E3kg/m3", "1000 kg\n"),
        ("1e-3 kg/L", "1 kg\n"),
        ("+5 kg/m3", "5 kg\n"),
        ("1/2 kg/m3", "0.5 kg\n"),
    ] {
        let r = dimvexa(&["convert", "1", "m3", "kg", "--const", density]);
        assert_eq!(
            (r.code, r.stdout.as_str()),
            (0, want),
            "{density}: {}",
            r.stderr
        );
    }
    // A name that no config defines is a usage error (exit 2) with the known names.
    for (density, needle) in [
        ("kg/m3", "no density named"),
        ("nope", "no density named 'nope'"),
    ] {
        let r = dimvexa(&["convert", "1", "L", "kg", "--const", density]);
        assert_eq!(r.code, 2, "{density}: {}", r.stderr);
        assert!(r.stderr.contains(needle), "{density}: {}", r.stderr);
    }
    // The caller's own number that the library refuses keeps the library's error code, exits 1
    // and says it came from --const.
    for (density, code, needle) in [
        ("998", "invalid_definition", "not a density"),
        ("0 kg/m3", "invalid_definition", "must be positive"),
        ("-5 kg/m3", "invalid_definition", "must be positive"),
        ("5 m", "invalid_definition", "not a unit of density"),
        ("5 degC", "invalid_definition", "not a unit of density"),
        ("8.34lb/gal", "ambiguous_symbol", "'gal' is ambiguous"),
        ("2e kg/m3", "parse_error", "--const:"),
    ] {
        let r = dimvexa(&["convert", "1", "L", "kg", "--const", density]);
        assert_eq!(r.code, 1, "{density}: {}", r.stderr);
        assert!(
            r.stderr.starts_with(&format!("error[{code}]: --const: ")),
            "{density}: {}",
            r.stderr
        );
        assert!(r.stderr.contains(needle), "{density}: {}", r.stderr);
    }
    let r = dimvexa(&["convert", "1", "L", "kg", "--const", "8.34lb/gal", "--json"]);
    let v = json::parse(&r.stdout).unwrap();
    let e = v.get("error").unwrap();
    assert_eq!(e.get("code").unwrap().as_str(), "ambiguous_symbol");
    assert!(e.get("message").unwrap().as_str().starts_with("--const: "));
    assert_eq!(e.get("candidates").unwrap().as_array().len(), 2);
    // The density only takes part when the plain conversion is refused.
    let r = dimvexa(&["convert", "1", "L", "mL", "--const", "998kg/m3"]);
    assert_eq!(r.stdout, "1000 mL\n");
    assert!(r.stderr.contains("was not needed"), "{}", r.stderr);
}

#[test]
fn a_removed_option_is_an_unknown_option() {
    for old in ["--profile", "--bridge", "--density"] {
        let r = dimvexa(&["convert", "1", "ton", "kg", old, "us-customary"]);
        assert_eq!(r.code, 2, "{old}");
        assert!(
            r.stderr.contains(&format!("unknown option '{old}'")),
            "{}",
            r.stderr
        );
    }
}

#[test]
fn configs_lists_and_shows_what_is_included() {
    let r = dimvexa(&["configs"]);
    assert_eq!(r.code, 0);
    snapshot("configs.txt", &stable(&r.stdout));
    let r = dimvexa(&["configs", "us-customary"]);
    assert_eq!(r.code, 0);
    snapshot("configs_us.txt", &stable(&r.stdout));
    assert!(r.stdout.contains("ton\tton_short"));
    assert!(
        !r.stdout.contains("## densities"),
        "only water carries densities"
    );
    let r = dimvexa(&["configs", "water"]);
    assert!(
        r.stdout
            .contains("water_25C\tWater density at 25 degC\t997.04702\tkg/m3\tmeasured\t")
    );
    snapshot("configs_water.txt", &stable(&r.stdout));
    let r = dimvexa(&["configs", "year-julian"]);
    assert!(!r.stdout.contains("## densities"));
    // A path shows your own file, validated like any config.
    let r = dimvexa(&["configs", OIL_CFG_PATH_FROM_ROOT]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("## units") && r.stdout.contains("bbl_oil\t-\t-\tgal_us\t42"));
    // Errors: unknown name (usage), several arguments, options that do not apply.
    let r = dimvexa(&["configs", "nope"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("no config named 'nope'"), "{}", r.stderr);
    assert_eq!(dimvexa(&["configs", "a", "b"]).code, 2);
    assert_eq!(dimvexa(&["configs", "--exact"]).code, 2);
    assert_eq!(dimvexa(&["configs", "--config", "us-customary"]).code, 2);
    // JSON validates and carries the sources.
    let r = dimvexa(&["configs", "water", "--json"]);
    let v = json::parse(&r.stdout).unwrap();
    assert_eq!(v.get("schema").unwrap().as_str(), "dimvexa.configs/3");
    let d = v
        .get("config")
        .unwrap()
        .get("constants")
        .unwrap()
        .as_array();
    assert_eq!(d.len(), 2);
    for x in d {
        assert_ne!(x.get("conditions").unwrap().as_str(), "");
        assert!(x.get("source").unwrap().as_str().contains("Tanaka"));
    }
}

const OIL_CFG_PATH_FROM_ROOT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../examples/configs/oil.toml"
);

#[test]
fn a_user_file_overrides_a_shipped_density_and_a_shipped_name() {
    let cfg = config_file(
        "override_water.toml",
        "[map]\nton = \"tonne\"\n\n[[constant]]\nid = \"water_25C\"\nname = \"water_25C\"\nvalue = \"1000\"\nunit = \"kg/m3\"\nexactness = \"measured\"\nconditions = \"mine\"\nsource = \"mine\"\n",
    );
    let r = dimvexa(&[
        "convert",
        "1",
        "L",
        "kg",
        "--config",
        "water",
        "--config",
        &cfg,
        "--const",
        "water_25C",
    ]);
    assert_eq!((r.code, r.stdout.as_str()), (0, "1 kg\n"), "{}", r.stderr);
    assert!(r.stderr.contains("mine"), "{}", r.stderr);
    // Replacing is allowed but never silent, and says what it replaced.
    assert!(
        r.stderr.contains("warning: constant 'water_25C' (")
            && r.stderr.contains("replaces the one from bundled:water:7"),
        "{}",
        r.stderr
    );
    // The same file twice replaces itself without a warning.
    let r = dimvexa(&[
        "convert",
        "1",
        "ton",
        "kg",
        "--config",
        "us-customary",
        "--config",
        "us-customary",
    ]);
    assert!(!r.stderr.contains("warning"), "{}", r.stderr);
    let r = dimvexa(&[
        "convert",
        "1",
        "ton",
        "kg",
        "--config",
        "us-customary",
        "--config",
        &cfg,
    ]);
    assert_eq!(r.stdout, "1000 kg\n");
    // the other way round the shipped one wins
    let r = dimvexa(&[
        "convert",
        "1",
        "ton",
        "kg",
        "--config",
        &cfg,
        "--config",
        "us-customary",
    ]);
    assert_eq!(r.stdout, "907.18474 kg\n");
    let r = dimvexa(&["configs", ".toml"]);
    assert_eq!(r.code, 2, "a bare .toml is a path, not a name");
    assert!(
        r.stderr.contains("cannot read config '.toml'"),
        "{}",
        r.stderr
    );
}

#[test]
fn units_lists_the_names_and_densities_of_a_shipped_config() {
    let r = dimvexa(&["units", "--config", "us-customary", "--config", "water"]);
    assert_eq!(r.code, 0);
    assert!(r.stdout.contains("## config mappings"));
    assert!(
        r.stdout.contains("\nton\tton_short\tbundled:us-customary:"),
        "{}",
        r.stdout
    );
    assert!(r.stdout.contains("## config densities"));
    assert!(r.stdout.contains("water_25C\tdensity\t"));
}

/// `update` needs the network, so only its command line is tested here; the flow is tested
/// against a fake release in `src/update.rs`.
#[test]
fn update_command_line_is_checked_before_any_network_use() {
    for args in [
        &["update", "now"][..],
        &["update", "--json"],
        &["update", "--exact"],
        &["update", "--config", "us-customary"],
        &["update", "--const", "1kg/m3"],
        &["update", "--bogus"],
    ] {
        let r = dimvexa(args);
        assert_eq!(r.code, 2, "{args:?}: {}", r.stderr);
        assert!(
            r.stderr.starts_with("error[usage]:"),
            "{args:?}: {}",
            r.stderr
        );
        assert!(r.stdout.is_empty(), "{args:?}: {}", r.stdout);
    }
    // --check and -y mean nothing outside `update`.
    for args in [
        &["--check", "1", "m", "km"][..],
        &["convert", "1", "m", "km", "-y"],
    ] {
        let r = dimvexa(args);
        assert_eq!(r.code, 2, "{args:?}");
        assert!(
            r.stderr.contains("only apply to 'update'"),
            "{args:?}: {}",
            r.stderr
        );
    }
    let r = dimvexa(&["--help"]);
    assert!(r.stdout.contains("dimvexa update [--check] [-y]"));
}

/// ADR-022: a config unit with an `offset` is an affine scale of your own, here a gauge reading
/// with the user's own ambient pressure, and it shows in `configs`.
#[test]
fn a_config_offset_converts_a_gauge_reading_with_your_own_ambient_pressure() {
    let cfg = config_file(
        "site_ambient.toml",
        "[[unit]]\nid = \"barg_site\"\nbase = \"bar\"\nfactor = \"1\"\n\
         offset = \"1.01325\"\nexactness = \"defined\"\nsource = \"my site\"\n",
    );
    assert_eq!(
        dimvexa(&["convert", "2", "barg_site", "bar", "--config", &cfg]).stdout,
        "3.01325 bar\n"
    );
    assert_eq!(
        dimvexa(&["convert", "3.01325", "bar", "barg_site", "--config", &cfg]).stdout,
        "2 barg_site\n"
    );
    // The built-in gauge names are not implemented (ADR-023).
    let r = dimvexa(&["convert", "1", "barg", "bar", "--config", &cfg]);
    assert_eq!(r.code, 1, "{}", r.stderr);
    assert!(r.stderr.contains("is not implemented"), "{}", r.stderr);
    let list = dimvexa(&["configs", &cfg]);
    assert_eq!(list.code, 0, "{}", list.stderr);
    assert!(
        list.stdout.contains("factor, offset, exactness"),
        "{}",
        list.stdout
    );
    assert!(list.stdout.contains("4053/4000"), "{}", list.stdout);
    let j = dimvexa(&["configs", &cfg, "--json"]);
    assert!(
        j.stdout.contains("\"offset\":\"4053/4000\""),
        "{}",
        j.stdout
    );
}

/// ADR-020: an angle and a cycle cannot be mixed in one expression, and an angle cancels itself.
#[test]
fn an_angle_and_a_cycle_do_not_mix_in_one_expression() {
    let r = dimvexa(&["convert", "1", "rad.Hz", "1/s"]);
    assert_eq!(r.code, 1, "{}", r.stderr);
    assert!(r.stderr.contains("error[refused]"), "{}", r.stderr);
    assert!(r.stderr.contains("different angular kind"), "{}", r.stderr);
    // The same angle cancels to a plain number, so it converts to `1`.
    let r = dimvexa(&["convert", "1", "deg/rad", "1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
}

/// ADR-021: a gas volume at stated reference conditions (`Nm3`, `scf`, ...) is not implemented. The
/// error says why and that the step belongs in an engineering tool; it is not "unknown unit".
#[test]
fn gas_volumes_at_reference_conditions_are_not_implemented() {
    for (from, to) in [
        ("Nm3", "m3"),
        ("Nm^3/h", "m3/h"),
        ("Nm\u{b3}", "m3"),
        ("scf", "ft3"),
        ("MMscf/d", "m3/d"),
        ("m3", "Sm3"),
    ] {
        let r = dimvexa(&["convert", "1", from, to]);
        assert_eq!(r.code, 1, "{from} -> {to}: {}", r.stderr);
        assert!(r.stderr.contains("error[refused]"), "{}", r.stderr);
        assert!(r.stderr.contains("is not implemented"), "{}", r.stderr);
        assert!(r.stderr.contains("equation of state"), "{}", r.stderr);
        assert!(r.stderr.contains("engineering tool"), "{}", r.stderr);
    }
    // A name of your own in a config is still yours.
    let cfg = config_file(
        "own_scf.toml",
        "[[unit]]\nid = \"scf\"\nbase = \"ft3\"\nfactor = \"1\"\n\
         exactness = \"defined\"\nsource = \"test\"\n",
    );
    let r = dimvexa(&["convert", "1", "scf", "ft3", "--config", &cfg]);
    assert_eq!(r.code, 0, "{}", r.stderr);
}

/// A single prefixed unit is named from its prefix and its table unit (ADR-017); a compound is not.
#[test]
fn units_names_a_prefixed_unit_from_its_two_parts() {
    let get = |q: &str| {
        let v = json::parse(&dimvexa(&["units", q, "--json"]).stdout).unwrap();
        json::check_unit_detail_schema(&v);
        v.get("unit").unwrap().clone()
    };
    let km = get("km");
    assert_eq!(km.get("name").unwrap().as_str(), "Kilometre");
    assert_eq!(km.get("symbol").unwrap().as_str(), "km");
    let prefix = km.get("prefix").unwrap();
    assert_eq!(prefix.get("name").unwrap().as_str(), "kilo");
    assert_eq!(prefix.get("exp").unwrap().as_f64(), 3.0);
    assert_eq!(prefix.get("family").unwrap().as_str(), "si");
    assert_eq!(km.get("base").unwrap().get("id").unwrap().as_str(), "m");
    assert_eq!(
        km.get("base").unwrap().get("name").unwrap().as_str(),
        "Metre"
    );
    // Every input form of micro prints as the micro sign.
    let upa = get("uPa");
    assert_eq!(upa.get("symbol").unwrap().as_str(), "\u{b5}Pa");
    assert_eq!(upa.get("name").unwrap().as_str(), "Micropascal");
    // A compound and a plain table unit have no prefix or base.
    for q in ["km/h", "psi"] {
        let u = get(q);
        assert!(u.get("prefix").unwrap().is_null(), "{q}");
        assert!(u.get("base").unwrap().is_null(), "{q}");
    }
    assert!(get("km/h").get("name").unwrap().is_null());
}

// ---- ADR-018 step 2: the constants table

/// The built-in constants, with their exact values written the way the source prints them.
#[test]
fn constants_lists_the_built_in_table_with_exact_values_units_and_sources() {
    let r = dimvexa(&["constants"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let rows: Vec<Vec<&str>> = r
        .stdout
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| l.split('\t').collect())
        .collect();
    let names: Vec<&str> = rows.iter().map(|c| c[0]).collect();
    assert_eq!(
        names,
        [
            "pi",
            "planck_constant",
            "elementary_charge",
            "boltzmann_constant",
            "avogadro_constant",
            "speed_of_light",
            "molar_gas_constant"
        ]
    );
    snapshot("constants.txt", &r.stdout);
    snapshot("constants.json", &dimvexa(&["constants", "--json"]).stdout);
    let get = |n: &str| rows.iter().find(|c| c[0] == n).unwrap().clone();
    // id, name, value, unit, exactness, conditions, source, origin
    assert_eq!(get("pi")[1..5], ["Pi", "pi", "1", "defined"]);
    assert_eq!(
        get("planck_constant")[1..5],
        ["Planck constant", "6.62607015e-34", "J*s", "defined"]
    );
    assert_eq!(get("elementary_charge")[2..4], ["1.602176634e-19", "C"]);
    assert_eq!(
        get("boltzmann_constant")[1..4],
        ["Boltzmann constant", "1.380649e-23", "J/K"]
    );
    assert_eq!(get("avogadro_constant")[2..4], ["6.02214076e23", "1/mol"]);
    for c in &rows {
        assert_eq!(c.len(), 8, "{c:?}");
        assert_eq!(c[5], "none (defined)", "{}", c[0]);
        assert!(
            c[6].contains("BIPM") || c[6].contains("ISO"),
            "{}: {}",
            c[0],
            c[6]
        );
        assert_eq!(c[7], "built-in");
    }
}

#[test]
fn constants_shows_one_constant_with_its_note_and_refuses_an_unknown_name() {
    let r = dimvexa(&["constants", "planck_constant"]);
    assert_eq!(r.code, 0);
    assert!(
        r.stdout
            .contains("planck_constant\tPlanck constant\t6.62607015e-34\tJ*s"),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.contains("# exact by the 2019 SI redefinition"),
        "{}",
        r.stdout
    );
    assert!(!r.stdout.contains("boltzmann_constant"), "{}", r.stdout);
    let r = dimvexa(&["constants", "nope"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr
            .contains("no constant named 'nope'; known: pi, planck_constant, elementary_charge, boltzmann_constant, avogadro_constant, speed_of_light, molar_gas_constant"),
        "{}",
        r.stderr
    );
    assert_eq!(dimvexa(&["constants", "a", "b"]).code, 2);
    assert_eq!(dimvexa(&["constants", "--exact"]).code, 2);
    assert_eq!(dimvexa(&["constants", "--const", "x"]).code, 2);
}

#[test]
fn constants_json_carries_the_exact_value_as_a_string() {
    let r = dimvexa(&["constants", "planck_constant", "--json"]);
    let v = json::parse(&r.stdout).unwrap();
    assert_eq!(v.get("schema").unwrap().as_str(), "dimvexa.constants/1");
    let c = &v.get("constants").unwrap().as_array()[0];
    assert_eq!(c.get("value").unwrap().as_str(), "662607015 10^-42");
    assert_eq!(c.get("unit").unwrap().as_str(), "J*s");
    assert_eq!(c.get("exactness").unwrap().as_str(), "defined");
    assert_eq!(c.get("file").unwrap().as_str(), "built-in");
}

#[test]
fn constants_lists_those_of_a_config_after_the_built_in_ones() {
    let r = dimvexa(&["constants", "--config", "water"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let names: Vec<&str> = r
        .stdout
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| l.split('\t').next().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "pi",
            "planck_constant",
            "elementary_charge",
            "boltzmann_constant",
            "avogadro_constant",
            "speed_of_light",
            "molar_gas_constant",
            "water_25C",
            "water_max_density"
        ]
    );
    assert!(
        r.stdout
            .contains("water_25C\tWater density at 25 degC\t997.04702\tkg/m3\tmeasured"),
        "{}",
        r.stdout
    );
}

/// `pi` cannot be redefined by a config: a user-defined pi would silently change every angle.
#[test]
fn a_config_cannot_redefine_a_built_in_constant() {
    for name in [
        "pi",
        "planck_constant",
        "elementary_charge",
        "boltzmann_constant",
        "avogadro_constant",
        "speed_of_light",
        "molar_gas_constant",
    ] {
        let cfg = config_file(
            &format!("redefine_{name}.toml"),
            &format!(
                "[[constant]]\nid = \"{name}\"\nname = \"{name}\"\nvalue = \"3\"\nunit = \"1\"\nexactness = \"defined\"\nconditions = \"none (defined)\"\nsource = \"mine\"\n"
            ),
        );
        for args in [
            vec!["convert", "1", "m", "m", "--config", &cfg],
            vec!["constants", "--config", &cfg],
        ] {
            let r = dimvexa(&args);
            assert_eq!(r.code, 1, "{name}: {args:?}");
            assert!(
                r.stderr.contains("cannot be redefined"),
                "{name}: {}",
                r.stderr
            );
        }
    }
    let cfg = config_file(
        "redefine_pi_message.toml",
        "[[constant]]\nid = \"pi\"\nname = \"pi\"\nvalue = \"3\"\nunit = \"1\"\nexactness = \"defined\"\nconditions = \"c\"\nsource = \"s\"\n",
    );
    let r = dimvexa(&["constants", "--config", &cfg]);
    assert!(
        r.stderr.contains("silently change every angle"),
        "{}",
        r.stderr
    );
}

#[test]
fn a_config_constant_of_any_unit_is_listed_but_only_a_density_feeds_const() {
    let cfg = config_file(
        "gas_constant.toml",
        "[[constant]]\nid = \"gas_R\"\nname = \"gas_R\"\nvalue = \"8.314462618\"\nunit = \"J/(mol*K)\"\nexactness = \"measured\"\ncodata = \"CODATA 2022\"\nconditions = \"none\"\nsource = \"CODATA 2022\"\n",
    );
    let r = dimvexa(&["constants", "gas_R", "--config", &cfg]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout
            .contains("gas_R\tgas_R\t8.314462618\tJ/(mol*K)\tmeasured"),
        "{}",
        r.stdout
    );
    let r = dimvexa(&["constants", "gas_R", "--config", &cfg, "--json"]);
    assert!(
        r.stdout.contains("\"codata\":\"CODATA 2022\""),
        "{}",
        r.stdout
    );
    // --const supplies a density; a constant of another dimension is refused, not guessed.
    for name in ["gas_R", "planck_constant"] {
        let r = dimvexa(&["convert", "1", "L", "kg", "--config", &cfg, "--const", name]);
        assert_eq!(r.code, 2, "{name}");
        assert!(r.stderr.contains("not a density"), "{name}: {}", r.stderr);
    }
    // A constant whose unit is unknown is a loud error when the config is loaded.
    let bad = config_file(
        "unknown_unit_constant.toml",
        "[[constant]]\nid = \"x\"\nname = \"x\"\nvalue = \"1\"\nunit = \"Zorp\"\nexactness = \"defined\"\nconditions = \"c\"\nsource = \"s\"\n",
    );
    let r = dimvexa(&["constants", "--config", &bad]);
    assert_eq!(r.code, 1);
    assert!(r.stderr.contains("unit 'Zorp'"), "{}", r.stderr);
}

/// A constant of a non-SI density unit is converted to kg/m3 exactly.
#[test]
fn a_density_constant_in_g_per_cm3_gives_the_same_result_as_kg_per_m3() {
    let mk = |name: &str, value: &str, unit: &str| {
        config_file(
            name,
            &format!(
                "[[constant]]\nid = \"dens\"\nname = \"dens\"\nvalue = \"{value}\"\nunit = \"{unit}\"\nexactness = \"measured\"\nconditions = \"c\"\nsource = \"s\"\n"
            ),
        )
    };
    let (a, b) = (
        mk("w_kgm3.toml", "998.2067", "kg/m3"),
        mk("w_gcm3.toml", "0.9982067", "g/cm3"),
    );
    let ra = dimvexa(&[
        "convert", "1", "L", "kg", "--exact", "--config", &a, "--const", "dens",
    ]);
    let rb = dimvexa(&[
        "convert", "1", "L", "kg", "--exact", "--config", &b, "--const", "dens",
    ]);
    assert_eq!(ra.code, 0, "{}", ra.stderr);
    assert_eq!(ra.stdout, rb.stdout);
}

/// `configs PATH` applies the same checks as loading the config for a conversion.
#[test]
fn configs_path_refuses_a_redefined_built_in_constant() {
    let cfg = config_file(
        "configs_redefine_pi.toml",
        "[[constant]]\nid = \"pi\"\nname = \"pi\"\nvalue = \"3\"\nunit = \"1\"\nexactness = \"defined\"\nconditions = \"c\"\nsource = \"s\"\n",
    );
    let r = dimvexa(&["configs", &cfg]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(r.stderr.contains("cannot be redefined"), "{}", r.stderr);
}

/// A density is a stated plain number: never `defined`, never with pi or a power of ten.
#[test]
fn a_config_density_is_measured_and_a_plain_number() {
    let mk = |name: &str, value: &str, exactness: &str| {
        config_file(
            name,
            &format!(
                "[[constant]]\nid = \"rho\"\nname = \"rho\"\nvalue = \"{value}\"\nunit = \"kg/m3\"\nexactness = \"{exactness}\"\nconditions = \"c\"\nsource = \"s\"\n"
            ),
        )
    };
    let a = mk("rho_defined.toml", "1000", "defined");
    let r = dimvexa(&[
        "convert", "1", "L", "kg", "--config", &a, "--const", "rho", "--json",
    ]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.contains("\"exactness\":\"measured\""),
        "{}",
        r.stdout
    );
    for value in ["1/1 pi", "1 10^40"] {
        let b = mk("rho_symbolic.toml", value, "measured");
        let r = dimvexa(&["convert", "1", "L", "kg", "--config", &b, "--const", "rho"]);
        assert_eq!(r.code, 1, "{value}: {}", r.stdout);
        assert!(
            r.stderr.contains("a density is a plain number"),
            "{}",
            r.stderr
        );
    }
}

/// Replacing an entry of an earlier config is reported in the JSON too, so a script sees it.
#[test]
fn json_output_lists_what_a_later_config_replaced() {
    let cfg = config_file(
        "json_override_water.toml",
        "[[constant]]\nid = \"water_25C\"\nname = \"water_25C\"\nvalue = \"1000\"\nunit = \"kg/m3\"\nexactness = \"measured\"\nconditions = \"mine\"\nsource = \"mine\"\n",
    );
    let twice = ["--config", "water", "--config", &cfg];
    for args in [
        [
            &["convert", "1", "L", "kg", "--json", "--const", "water_25C"][..],
            &twice,
        ]
        .concat(),
        [&["units", "--json"][..], &twice].concat(),
        [&["units", "m", "--json"][..], &twice].concat(),
        [&["constants", "--json"][..], &twice].concat(),
    ] {
        let r = dimvexa(&args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        let v = json::parse(&r.stdout).unwrap();
        let w = v.get("warnings").unwrap().as_array();
        assert_eq!(w.len(), 1, "{args:?}: {}", r.stdout);
        assert!(
            w[0].as_str().contains("constant 'water_25C'")
                && w[0]
                    .as_str()
                    .contains("replaces the one from bundled:water:7"),
            "{}",
            w[0].as_str()
        );
    }
    // Nothing replaced: an empty array, never absent.
    let r = dimvexa(&["constants", "--json"]);
    assert_eq!(
        json::parse(&r.stdout)
            .unwrap()
            .get("warnings")
            .unwrap()
            .as_array()
            .len(),
        0
    );
}

// ----- dimvexa calc (ADR-030) ---------------------------------------------------------------

fn calc(args: &[&str]) -> Run {
    let mut all = vec!["calc"];
    all.extend_from_slice(args);
    dimvexa(&all)
}

/// The result of an equation, exact when the mathematics is exact, with the unit asked for.
#[test]
fn calc_prints_an_exact_result_like_convert_and_an_approximate_one_with_a_sign() {
    let r = calc(&["2 kip/ft * (20 ft)^2 / 8", "--to", "kN*m"]);
    assert_eq!(
        (r.code, r.stdout.as_str(), r.stderr.as_str()),
        (0, "135.58179483314004 kN*m\n", "")
    );
    assert_eq!(calc(&["sqrt(9 m2)"]).stdout, "3 m\n");
    assert_eq!(
        calc(&["100 kg * 1 g_n * sin(30 deg)", "--to", "N"]).stdout,
        "490.3325 N\n"
    );
    // not a fraction: approximate, and labelled
    let r = calc(&["sqrt(2 m2)"]);
    assert_eq!(r.stdout, "≈ 1.4142135623730951 m\n");
    // a plain number has no unit to print
    assert_eq!(calc(&["3 m / 2 m"]).stdout, "1.5\n");
    assert_eq!(calc(&["20 degC + 5 K"]).stdout, "25 degC\n");
    assert_eq!(calc(&["2 * pi * 1 rad", "--to", "deg"]).stdout, "360 deg\n");
}

/// Quantities written in the equation and the same equation over `--var` names agree, and
/// several words are one expression.
#[test]
fn calc_inline_quantities_and_named_values_give_the_same_result() {
    let inline = calc(&[
        "0.61 * 10 cm2 * sqrt(2 * 50 kPa / 998 kg/m3)",
        "--to",
        "L/s",
    ]);
    let named = calc(&[
        "Cd * A * sqrt(2 * dp / rho)",
        "--var",
        "Cd=0.61",
        "--var",
        "A=10 cm2",
        "--var",
        "dp=50 kPa",
        "--var",
        "rho=998 kg/m3",
        "--to",
        "L/s",
    ]);
    assert_eq!(inline.code, 0, "{}", inline.stderr);
    assert_eq!(inline.stdout, "≈ 6.106109165276735 L/s\n");
    assert_eq!(named.stdout, inline.stdout);
    // `--var=NAME=VALUE`, a name used twice (the later wins) and a mix of both styles
    let mixed = calc(&[
        "Cd * 10 cm2 * sqrt(2 * dp / 998 kg/m3)",
        "--var=Cd=0.61",
        "--var",
        "dp=1 kPa",
        "--var",
        "dp=50 kPa",
        "--to",
        "L/s",
    ]);
    assert_eq!(mixed.stdout, inline.stdout);
    // words that the shell split are joined with spaces
    assert_eq!(
        dimvexa(&["calc", "2", "m", "*", "3", "m", "--to", "cm2"]).stdout,
        "60000 cm^2\n"
    );
}

#[test]
fn calc_x_to_the_one_half_is_the_square_root() {
    for expr in ["x^0.5", "x^(1/2)", "sqrt(x)"] {
        let r = calc(&[expr, "--var", "x=9 m2"]);
        assert_eq!(r.stdout, "3 m\n", "{expr}");
    }
    assert_eq!(calc(&["y^(1/3)", "--var", "y=8"]).stdout, "2\n");
    assert_eq!(calc(&["y^(2/3)", "--var", "y=8"]).stdout, "4\n");
}

#[test]
fn calc_exact_adds_the_fraction_of_an_exact_result() {
    assert_eq!(
        calc(&["1 m / 3", "--exact"]).stdout,
        "1/3 = 0.3333333333333333… m\n"
    );
    assert_eq!(calc(&["3 m / 3", "--exact"]).stdout, "1 m\n");
    // an approximate result has no fraction
    assert_eq!(
        calc(&["sqrt(2 m2)", "--exact"]).stdout,
        "≈ 1.4142135623730951 m\n"
    );
}

#[test]
fn calc_json_has_the_documented_fields() {
    let v = json::parse(&calc(&["sqrt(8 m2)", "--to", "cm", "--json"]).stdout).unwrap();
    assert_eq!(v.get("schema").unwrap().as_str(), "dimvexa.calc/1");
    assert!(v.get("ok").unwrap().as_bool());
    let result = v.get("result").unwrap();
    assert!(!result.get("exact").unwrap().as_bool());
    assert_eq!(result.get("fraction").unwrap(), &json::V::Null);
    assert_eq!(result.get("unit").unwrap().as_str(), "cm");
    assert_eq!(result.get("kind").unwrap().as_str(), "plain");
    assert_eq!(result.get("dimension").unwrap().as_array().len(), 7);
    // an exact result carries its fraction
    let v = json::parse(&calc(&["1 m / 3", "--json"]).stdout).unwrap();
    let result = v.get("result").unwrap();
    assert!(result.get("exact").unwrap().as_bool());
    assert_eq!(result.get("fraction").unwrap().as_str(), "1/3");
    // the names are listed in the order given
    let v = json::parse(&calc(&["a + b", "--var", "a=1 m", "--var", "b=2 m", "--json"]).stdout)
        .unwrap();
    let vars = v.get("variables").unwrap().as_array();
    assert_eq!(vars.len(), 2);
    assert_eq!(vars[0].get("name").unwrap().as_str(), "a");
    assert_eq!(vars[1].get("value").unwrap().as_str(), "2 m");
    assert_eq!(
        v.get("result").unwrap().get("value").unwrap(),
        &json::V::Num(3.0)
    );
    // --pretty is the same document, indented
    let pretty = calc(&["1 m + 1 m", "--pretty"]);
    assert_eq!(pretty.code, 0);
    assert!(pretty.stdout.lines().count() > 5, "{}", pretty.stdout);
}

#[test]
fn calc_failures_use_the_library_codes_and_exit_1() {
    for (expr, code, needle) in [
        ("1 m + 1 s", "dimension_mismatch", "cannot be converted"),
        ("5 PSI", "parse_error", "did you mean the unit psi?"),
        ("5 foo", "parse_error", "not a unit and not a variable"),
        ("nothing * 2", "parse_error", "'nothing' is not a variable"),
        ("1 +", "parse_error", "a value is expected"),
        ("(1 ly)^3", "overflow", "overflow"),
        ("1 m / 0 s", "division_by_zero", "division by zero"),
        ("log(100)", "refused", "ambiguous"),
        ("sqrt(4 m)", "refused", "KL-32"),
        ("frobnicate(1)", "refused", "unknown function"),
    ] {
        let r = calc(&[expr]);
        assert_eq!((r.code, r.stdout.as_str()), (1, ""), "{expr}");
        assert!(
            r.stderr.starts_with(&format!("error[{code}]: ")),
            "{expr}: {}",
            r.stderr
        );
        assert!(r.stderr.contains(needle), "{expr}: {}", r.stderr);
    }
    // a wrong unit for --to, and a wrong value for --var, say which option
    let r = calc(&["1 m", "--to", "s"]);
    assert_eq!(r.code, 1);
    assert!(r.stderr.contains("--to s: "), "{}", r.stderr);
    let r = calc(&["1 m", "--var", "a=5 foo"]);
    assert_eq!(r.code, 1);
    assert!(r.stderr.contains("--var a: "), "{}", r.stderr);
}

#[test]
fn calc_usage_errors_exit_2() {
    for (args, needle) in [
        (vec!["calc"], "needs an EXPRESSION"),
        (vec!["calc", "1 m", "--var"], "'--var' needs a value"),
        (vec!["calc", "1 m", "--var", "novalue"], "takes NAME=VALUE"),
        (vec!["calc", "1 m", "--var", "=5 m"], "takes NAME=VALUE"),
        (vec!["calc", "1 m", "--var", "a="], "takes NAME=VALUE"),
        (
            vec!["calc", "1 m", "--to", "m", "--to", "cm"],
            "given twice",
        ),
        (vec!["calc", "1 m", "--const", "x"], "takes only EXPRESSION"),
        (vec!["calc", "1 m", "--groups"], "takes only EXPRESSION"),
        (
            vec!["convert", "1", "m", "km", "--var", "a=1 m"],
            "only apply to 'calc'",
        ),
        (vec!["units", "--to", "m"], "only apply to 'calc'"),
    ] {
        let r = dimvexa(&args);
        assert_eq!((r.code, r.stdout.as_str()), (2, ""), "{args:?}");
        assert!(
            r.stderr.starts_with("error[usage]: "),
            "{args:?}: {}",
            r.stderr
        );
        assert!(r.stderr.contains(needle), "{args:?}: {}", r.stderr);
    }
    // in JSON a usage error has the schema of the command
    let v = json::parse(&dimvexa(&["calc", "--json"]).stdout).unwrap();
    assert_eq!(v.get("schema").unwrap().as_str(), "dimvexa.calc/1");
    assert_eq!(
        v.get("error").unwrap().get("code").unwrap().as_str(),
        "usage"
    );
}

/// A config adds the user's names and units to an equation, as for `convert`.
#[test]
fn calc_uses_the_configs_of_convert() {
    // `ton` is ambiguous without a config
    let r = calc(&["1 ton * 1 g_n", "--to", "N"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stderr.starts_with("error[ambiguous_symbol]"),
        "{}",
        r.stderr
    );
    let r = calc(&["1 ton * 1 g_n", "--to", "N", "--config", "us-customary"]);
    assert_eq!(
        (r.code, r.stdout.as_str()),
        (0, "8896.443230521 N\n"),
        "{}",
        r.stderr
    );
    // a config file: the names of a design office
    let r = dimvexa_at_root(&[
        "calc",
        "60 mph + 10 kph",
        "--to",
        "km/h",
        "--config",
        "examples/configs/engineering.toml",
    ]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(r.stdout, "106.56064 km/h\n", "{}", r.stdout);
}

/// Hostile text is an error, never a panic or a hang.
#[test]
fn calc_hostile_expressions_are_errors() {
    let deep = format!("{}1{}", "(".repeat(5000), ")".repeat(5000));
    let long = "1 + ".repeat(2000);
    for expr in [
        deep.as_str(),
        long.as_str(),
        "1e999999999 m",
        "1 @ 2",
        "sqrt(",
        "((",
        "))",
    ] {
        let r = calc(&[expr]);
        assert_eq!(r.code, 1, "{}", &expr[..expr.len().min(20)]);
        assert!(r.stderr.starts_with("error["), "{}", r.stderr);
        assert!(!r.stderr.contains("panicked"), "{}", r.stderr);
    }
}

/// The examples of the guide's `dimvexa calc` section print exactly what it says.
#[test]
fn guide_calc_examples_are_what_the_cli_prints() {
    let section = readme_section(&guide(), "### Equations: `dimvexa calc`");
    for (expr, args, out) in [
        (
            "2 kip/ft * (20 ft)^2 / 8",
            vec!["--to", "kN*m"],
            "135.58179483314004 kN*m",
        ),
        ("sqrt(9 m2)", vec![], "3 m"),
        (
            "100 kg * 1 g_n * sin(30 deg)",
            vec!["--to", "N"],
            "490.3325 N",
        ),
        ("sqrt(2 m2)", vec![], "≈ 1.4142135623730951 m"),
    ] {
        assert!(section.contains(&format!("{out}\n")), "{out}");
        let mut a = vec![expr];
        a.extend(args);
        assert_eq!(calc(&a).stdout, format!("{out}\n"), "{expr}");
    }
}

/// `--` ends the options, so an expression may look like one.
#[test]
fn calc_double_dash_lets_an_expression_start_like_an_option() {
    let r = dimvexa(&["calc", "--var", "h=3 m", "--", "-h"]);
    assert_eq!((r.code, r.stdout.as_str()), (0, "-3 m\n"), "{}", r.stderr);
    assert_eq!(
        dimvexa(&["calc", "--", "-y + 4 m", "--var", "y=3 m"]).code,
        1
    );
    assert_eq!(
        dimvexa(&["calc", "--var", "y=3 m", "--", "-y + 4 m"]).stdout,
        "1 m\n"
    );
    // an empty unit is a usage error, as is a name that is not an identifier
    let r = dimvexa(&["calc", "1 m", "--to", ""]);
    assert_eq!(r.code, 2, "{}", r.stderr);
}

/// The README's `dimvexa calc` examples print what it says.
#[test]
fn readme_calc_examples_are_what_the_cli_prints() {
    let readme =
        std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../README.md"))
            .unwrap();
    for expr in [
        "2 kip/ft * (20 ft)^2 / 8 --to kN*m",
        "sqrt(9 m2)",
        "sqrt(2 m2)",
    ] {
        let (e, to) = expr
            .split_once(" --to ")
            .map_or((expr, None), |(e, t)| (e, Some(t)));
        let mut args = vec!["calc", e];
        if let Some(t) = to {
            args.extend(["--to", t]);
        }
        let r = dimvexa(&args);
        assert_eq!(r.code, 0, "{expr}: {}", r.stderr);
        assert!(
            readme.contains(&format!("{}\n", r.stdout.trim_end())),
            "{expr}"
        );
        assert!(
            readme.contains(&format!("$ dimvexa calc \"{e}\"")),
            "{expr}"
        );
    }
}

/// An exact result that the printed number does not equal is marked with `…`; one that it
/// equals is not; an exact value beyond `f64` is printed from the exact value.
#[test]
fn calc_marks_rounded_exact_results_and_prints_values_beyond_f64() {
    for (expr, text) in [
        ("1 m / 3", "0.3333333333333333… m"),
        ("1 ft + 1 m", "4.2808398950131235… ft"),
        ("0.1 + 0.2", "0.3"),
        ("1 m / 8", "0.125 m"),
        ("3 m / 3", "1 m"),
        ("1e300 * 1e300 m", "1e600 m"),
        ("1e-400 m", "1e-400 m"),
        ("1e300 m * 1e300", "1e600 m"),
        ("sqrt(2 m2)", "≈ 1.4142135623730951 m"),
    ] {
        let r = calc(&[expr]);
        assert_eq!(
            (r.code, r.stdout.as_str()),
            (0, format!("{text}\n").as_str()),
            "{expr}: {}",
            r.stderr
        );
    }
    let v = json::parse(&calc(&["1 m / 3", "--json"]).stdout).unwrap();
    assert!(v.get("result").unwrap().get("rounded").unwrap().as_bool());
    let v = json::parse(&calc(&["1e300 * 1e300 m", "--json"]).stdout).unwrap();
    let result = v.get("result").unwrap();
    assert_eq!(result.get("value").unwrap(), &json::V::Null);
    assert_eq!(result.get("fraction").unwrap().as_str(), "10^600");
    // the stated range of an approximate result is still an error, with a clear message
    let r = calc(&["exp(1000)"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stderr.contains("outside the range of an f64"),
        "{}",
        r.stderr
    );
}

/// `sin` and `cos` take one angle unit: not `deg*deg`, not `1/rad`.
#[test]
fn calc_trig_needs_one_angle_unit() {
    for expr in ["sin(30 deg * 30 deg)", "sin(1 / (1 rad))", "cos(30)"] {
        let r = calc(&[expr]);
        assert!(
            r.stderr.starts_with("error[refused]"),
            "{expr}: {}",
            r.stderr
        );
    }
    assert_eq!(calc(&["sin(pi/6 * 1 rad)"]).stdout, "0.5\n");
    // plain numbers over `6 rad` give the angle of the whole term
    assert_eq!(calc(&["sin(pi/6 rad)"]).stdout, "0.5\n");
    assert_eq!(calc(&["sin(30 deg)"]).stdout, "0.5\n");
    assert_eq!(calc(&["cos(2 * 30 deg)"]).stdout, "0.5\n");
}

/// A name that is also a unit written in the equation is refused, not guessed.
#[test]
fn calc_refuses_a_name_that_is_also_a_unit_in_the_equation() {
    for (expr, var) in [
        ("0.5 h", "h=3 m"),
        ("2 m", "m=3 kg"),
        ("2 m3", "m=3 kg"),
        ("1 kg/m", "m=3 kg"),
    ] {
        let r = calc(&[expr, "--var", var]);
        assert_eq!(r.code, 1, "{expr}");
        assert!(
            r.stderr.starts_with("error[invalid_definition]: "),
            "{expr}: {}",
            r.stderr
        );
        assert!(r.stderr.contains("is also a unit"), "{}", r.stderr);
    }
    // standing alone, or as a different symbol, the name is the value
    assert_eq!(calc(&["h * 2", "--var", "h=3 m"]).stdout, "6 m\n");
    assert_eq!(calc(&["m * 2 cm", "--var", "m=3"]).stdout, "6 cm\n");
    assert_eq!(calc(&["0.5 h + hh", "--var", "hh=3 h"]).stdout, "3.5 h\n");
}

/// The SI constants are names in every equation; a `--var` that replaces one is warned about.
#[test]
fn calc_knows_the_si_constants_and_warns_when_a_name_replaces_one() {
    assert_eq!(
        calc(&["boltzmann_constant * 300 K"]).stdout,
        "4.141947e-21 J\n"
    );
    assert_eq!(
        calc(&["planck_constant * speed_of_light / 500 nm", "--to", "J"]).stdout,
        "3.972891714297857e-19… J\n",
    );
    assert_eq!(
        calc(&["molar_gas_constant", "--to", "J/(mol*K)"]).stdout,
        "8.31446261815324 J/(mol*K)\n"
    );
    let r = calc(&["elementary_charge * 2", "--var", "elementary_charge=3 C"]);
    assert_eq!((r.code, r.stdout.as_str()), (0, "6 C\n"));
    assert_eq!(
        r.stderr,
        "warning: the name 'elementary_charge' replaces the constant elementary_charge; the value you gave is used\n"
    );
    let r = calc(&["x", "--var", "x=1 m", "--var", "x=2 m"]);
    assert_eq!(r.stdout, "2 m\n");
    assert!(r.stderr.contains("'x' is given twice"), "{}", r.stderr);
    let v = json::parse(
        &calc(&[
            "elementary_charge",
            "--var",
            "elementary_charge=3 C",
            "--json",
        ])
        .stdout,
    )
    .unwrap();
    assert_eq!(v.get("warnings").unwrap().as_array().len(), 1);
    // pi cannot be replaced
    assert_eq!(calc(&["pi", "--var", "pi=3"]).code, 1);
}

/// `tan` and the inverse functions: exact at the special values, approximate otherwise.
#[test]
fn calc_inverse_trigonometry_returns_an_angle() {
    assert_eq!(calc(&["tan(45 deg)"]).stdout, "1\n");
    assert_eq!(
        calc(&["atan2(1 m, 100 cm)", "--to", "deg"]).stdout,
        "45 deg\n"
    );
    assert_eq!(calc(&["acos(0.5)", "--to", "deg"]).stdout, "60 deg\n");
    assert_eq!(
        calc(&["asin(0.5)", "--exact"]).stdout,
        "1/6 pi = 0.5235987755982989… rad\n"
    );
    // the platform's libm decides the last digit (Linux 63.434948822922, macOS
    // 63.43494882292202): compare the number, not the text
    let out = calc(&["atan(2)", "--to", "deg"]).stdout;
    let number: f64 = out
        .strip_prefix("≈ ")
        .and_then(|rest| rest.strip_suffix(" deg\n"))
        .and_then(|digits| digits.parse().ok())
        .unwrap_or(f64::NAN);
    assert!((number - 63.434_948_822_922_01).abs() < 1e-12, "{out}");
    for expr in [
        "tan(90 deg)",
        "asin(2)",
        "atan2(1 m, 1 s)",
        "atan2(0 m, 0 m)",
        "tan(1)",
    ] {
        let r = calc(&[expr]);
        assert!(
            r.stderr.starts_with("error[refused]"),
            "{expr}: {}",
            r.stderr
        );
    }
}

/// Units are merged and cancelled, never renamed.
#[test]
fn calc_merges_and_cancels_the_unit_but_never_renames_it() {
    for (expr, text) in [
        ("1 m * 1 m", "1 m^2"),
        ("10 kWh/100km * 250 km", "25 kWh"),
        ("8.314 J/(mol*K) * 300 K * 1 mol / 1 m3", "2494.2 J/m^3"),
        ("1 J / 1 N", "1 J/N"),
        ("2 km * 3 m", "6 km*m"),
    ] {
        assert_eq!(calc(&[expr]).stdout, format!("{text}\n"), "{expr}");
    }
}

/// `molar_gas_constant` is exactly `avogadro_constant * boltzmann_constant`, and the ideal gas law reads as written.
#[test]
fn calc_ideal_gas_constant_is_n_a_times_k_b_and_runs_the_gas_law() {
    assert_eq!(
        calc(&[
            "avogadro_constant * boltzmann_constant - molar_gas_constant",
            "--to",
            "J/(mol*K)"
        ])
        .stdout,
        "0 J/(mol*K)\n"
    );
    // p = n R T / V: 1 mol at 273.15 K in 22.414 L
    let r = calc(&[
        "1 mol * molar_gas_constant * 273.15 K / 22.414 L",
        "--to",
        "kPa",
    ]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.starts_with("101.32"), "{}", r.stdout);
    // a radius called R replaces the constant, with a warning
    let r = calc(&["2 * molar_gas_constant", "--var", "molar_gas_constant=3 m"]);
    assert_eq!(r.stdout, "6 m\n");
    assert!(
        r.stderr
            .contains("replaces the constant molar_gas_constant"),
        "{}",
        r.stderr
    );
}

#[test]
fn calc_c_is_the_speed_of_light() {
    assert_eq!(
        calc(&["speed_of_light", "--to", "km/s"]).stdout,
        "299792.458 km/s\n"
    );
    // E = m c^2 is exact (89875517873681764 J); the f64 shown is marked as rounded
    let r = calc(&["1 kg * speed_of_light^2", "--to", "J", "--exact"]);
    assert_eq!(r.stdout, "89875517873681764 J\n");
    assert_eq!(
        calc(&["1 kg * speed_of_light^2", "--to", "J"]).stdout,
        "8.987551787368176e16… J\n"
    );
}

/// Config constants are names in equations; `x.to(UNIT)` converts inside an equation; `2 pi r`, `x^n`
/// and the engineer's notation are read.
#[test]
fn calc_reads_config_constants_to_pi_names_exponents_and_notation() {
    let r = calc(&["1 L * water_25C", "--config", "water", "--to", "kg"]);
    assert_eq!(
        (r.code, r.stdout.as_str()),
        (0, "0.99704702 kg\n"),
        "{}",
        r.stderr
    );
    // without the config the name does not exist
    assert_eq!(calc(&["water_25C"]).code, 1);
    // pV = nRT with T in degrees Celsius
    let r = calc(&[
        "n * molar_gas_constant * T.to(K) / V",
        "--var",
        "n=2 mol",
        "--var",
        "T=20 degC",
        "--var",
        "V=50 L",
        "--to",
        "kPa",
    ]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.starts_with("97.4953886604649"), "{}", r.stdout);
    assert_eq!(calc(&["68 degF.to(K)"]).stdout, "293.15 K\n");
    assert_eq!(calc(&["5 m.to(K)"]).code, 1);
    // pi after a number and before a name
    assert_eq!(
        calc(&["2 pi r", "--var", "r=3 m"]).stdout,
        "18.84955592153876… m\n"
    );
    assert_eq!(calc(&["2 pi"]).stdout, "6.283185307179586…\n");
    // exponents are exact expressions
    assert_eq!(calc(&["2^3^2"]).stdout, "512\n");
    assert_eq!(
        calc(&["x^n", "--var", "x=9 m2", "--var", "n=0.5"]).stdout,
        "3 m\n"
    );
    assert_eq!(calc(&["2^sqrt(2)"]).code, 1);
    // superscripts, dots, crosses, any whitespace
    assert_eq!(calc(&["10 m² · 3 m"]).stdout, "30 m^3\n");
    assert_eq!(calc(&["1 kg·m/s²"]).stdout, "1 kg*m/s^2\n");
    assert_eq!(calc(&["3 × 4 m"]).stdout, "12 m\n");
    assert_eq!(calc(&["2 m\t*\n3 m"]).stdout, "6 m^2\n");
}

/// A number before a variable that is not a unit multiplies (`2 r`); before a name that is also
/// a unit (`0.5 h`) it is refused, and the error only says "unit" when the name is one.
#[test]
fn calc_a_number_before_a_variable_multiplies_unless_the_name_is_a_unit() {
    assert_eq!(calc(&["2 r", "--var", "r=3 m"]).stdout, "6 m\n");
    // `r2` is a name, not `r^2`: the square is written with ^
    assert_eq!(calc(&["2 r^2", "--var", "r=3 m"]).stdout, "18 m^2\n");
    let r = calc(&["2 r2", "--var", "r=3 m"]);
    assert!(
        r.stderr
            .contains("'r2' in '2 r2' is not a unit and not a variable"),
        "{}",
        r.stderr
    );
    // after a division `2 r` has two readings: the user writes the operator or parentheses
    let r = calc(&["10 m / 2 r", "--var", "r=3 s"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stderr.contains("can be read (a / 2) * r or a / (2 * r)"),
        "{}",
        r.stderr
    );
    assert_eq!(
        calc(&["10 m / (2 r)", "--var", "r=3 s"]).stdout,
        "1.6666666666666667… m/s\n"
    );
    assert_eq!(calc(&["10 m / 2 * r", "--var", "r=3 s"]).stdout, "15 m*s\n");
    assert_eq!(calc(&["10 m * 2 r", "--var", "r=3 s"]).stdout, "60 m*s\n");

    // no variable: an unknown unit, never a claim about a variable
    let r = calc(&["2 r"]);
    assert!(r.stderr.starts_with("error[parse_error]"), "{}", r.stderr);
    assert!(
        r.stderr.contains("not a unit and not a variable"),
        "{}",
        r.stderr
    );
    // a name that is also a unit is refused, and says so
    let r = calc(&["0.5 h", "--var", "h=3 m"]);
    assert!(
        r.stderr.contains("the name 'h' is also a unit"),
        "{}",
        r.stderr
    );
    assert!(
        !calc(&["2 r", "--var", "r=3 m"])
            .stderr
            .contains("not a unit")
    );
}

/// `r` and `r2` are two names: `2 r2` is the number times the variable `r2`, and the square of
/// `r` is written `r^2`.
#[test]
fn calc_r_and_r2_are_different_names() {
    for order in [["r=3 m", "r2=5 m"], ["r2=5 m", "r=3 m"]] {
        let r = calc(&["2 r2 + r", "--var", order[0], "--var", order[1]]);
        assert_eq!(
            (r.code, r.stdout.as_str()),
            (0, "13 m\n"),
            "{order:?}: {}",
            r.stderr
        );
        // the square of r is written with ^: 2 * 9 m2 / 5 m
        assert_eq!(
            calc(&["2 r^2 / r2", "--var", order[0], "--var", order[1]]).stdout,
            "3.6 m\n"
        );
    }
    // a variable that the equation does not read is an error, not ignored
    let r = calc(&["2 r2", "--var", "r=3 m", "--var", "r2=5 m"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stderr
            .contains("the variable 'r' is not used in the equation '2 r2'"),
        "{}",
        r.stderr
    );
    assert_eq!(calc(&["2 r2", "--var", "r2=5 m"]).stdout, "10 m\n");
    assert_eq!(
        calc(&["v1 + v10", "--var", "v1=1 m", "--var", "v10=2 m"]).stdout,
        "3 m\n"
    );
    // a name is letters, digits and underscores
    for bad in ["r-2=1 m", "r.2=1 m", "r 2=1 m", "2x=1 m"] {
        let r = calc(&["1 m", "--var", bad]);
        assert!(
            r.stderr.starts_with("error[invalid_definition]"),
            "{bad}: {}",
            r.stderr
        );
    }
}

/// Review round 3: a name after `^`, negative temperature points, exact quarter-turn reduction,
/// roots beyond f64, large plain powers, `--pretty` with `--`.
#[test]
fn calc_review_round_three_regressions() {
    // `x^2 n` must not silently read `2 n` as the exponent
    let r = calc(&["x^2 n", "--var", "x=10 m", "--var", "n=2"]);
    assert_eq!(r.code, 1);
    assert!(r.stderr.contains("after '^' is ambiguous"), "{}", r.stderr);
    assert_eq!(
        calc(&["x^2 * n", "--var", "x=10 m", "--var", "n=2"]).stdout,
        "200 m^2\n"
    );
    assert_eq!(
        calc(&["x^(2 n)", "--var", "x=10 m", "--var", "n=2"]).stdout,
        "10000 m^4\n"
    );
    // a negative temperature point
    assert_eq!(calc(&["-40 degC"]).stdout, "-40 degC\n");
    assert_eq!(calc(&["-40 degF", "--to", "degC"]).stdout, "-40 degC\n");
    assert_eq!(calc(&["-40 degC + 10 delta_degC"]).stdout, "-30 degC\n");
    assert_eq!(calc(&["-3 m"]).stdout, "-3 m\n");
    // degree trigonometry keeps its digits near the quarter turns (exact angle reduction)
    for (expr, want) in [
        ("sin(179.9999999 deg)", 1.745_329_251_994_329_6e-9),
        ("sin(359.99999999 deg)", -1.745_329_251_994_329_6e-10),
        ("cos(90.0000001 deg)", -1.745_329_251_994_329_6e-9),
        ("tan(89.9999999 deg)", 572_957_795.130_823_2),
    ] {
        let out = calc(&[expr]).stdout;
        let got: f64 = out.trim().trim_start_matches("≈ ").parse().unwrap();
        assert!(((got - want) / want).abs() < 1e-15, "{expr}: {out}");
    }
    // roots of values beyond f64, and plain numbers to large powers
    let out = calc(&["hypot(1e200, 1e200)"]).stdout;
    let got: f64 = out.trim().trim_start_matches("≈ ").parse().unwrap();
    assert!(
        ((got / 1.414_213_562_373_095e200) - 1.0).abs() < 1e-15,
        "{out}"
    );
    assert_eq!(calc(&["1^128"]).stdout, "1\n");
    assert_eq!(calc(&["10^-400"]).stdout, "1e-400\n");
    assert_eq!(calc(&["-2.5e-400"]).stdout, "-25e-401\n");
    // --pretty with --, and options only before it
    let r = calc(&["--pretty", "--", "1 m / 3"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.lines().count() > 5, "{}", r.stdout);
    // a defined variable swallowed by a unit says so
    let r = calc(&["2 m/r", "--var", "r=3 s"]);
    assert!(
        r.stderr.contains("'r' is a variable, not part of the unit"),
        "{}",
        r.stderr
    );
    assert!(r.stderr.contains("as in '2 m / r'"), "{}", r.stderr);
    // an unknown name with a close unit still says it may be a variable
    let r = calc(&["2 v"]);
    assert!(
        r.stderr
            .contains("not a unit and not a variable (did you mean the unit V?)"),
        "{}",
        r.stderr
    );
}

/// `a / 2 pi` and `a / pi r^2` are refused (two readings); with parentheses or an operator they
/// are fine, and so is a product that is not after a division.
#[test]
fn calc_a_division_before_an_implicit_pi_product_is_refused() {
    for expr in ["10 m / 2 pi", "10 m / pi r^2"] {
        let r = calc(&[expr, "--var", "r=2 m"]);
        assert_eq!(r.code, 1, "{expr}");
        assert!(
            r.stderr
                .contains("can be read (a / 2) * pi or a / (2 * pi)"),
            "{}",
            r.stderr
        );
    }
    assert_eq!(calc(&["10 m / (2 pi)"]).stdout, "1.5915494309189533… m\n");
    assert_eq!(calc(&["10 m / 2 * pi"]).stdout, "15.707963267948966… m\n");
    assert_eq!(calc(&["10 m * 2 pi"]).stdout, "62.83185307179586… m\n");
    assert_eq!(
        calc(&["2 pi r", "--var", "r=3 m"]).stdout,
        "18.84955592153876… m\n"
    );
}

/// A kelvin value scales by a plain number (both orders); a Celsius point does not; a spaced
/// superscript belongs to the unit before it.
#[test]
fn calc_a_converted_temperature_scales_and_a_spaced_superscript_is_part_of_the_unit() {
    assert_eq!(calc(&["2 * 20 degC.to(K)"]).stdout, "586.3 K\n");
    assert_eq!(calc(&["20 degC.to(K) * 2"]).stdout, "586.3 K\n");
    assert_eq!(calc(&["20 degC.to(K) / 2"]).stdout, "146.575 K\n");
    assert_eq!(
        calc(&["molar_gas_constant * 20 degC.to(K) * 2"]).stdout,
        "4874.769433023244… J/mol\n"
    );
    assert_eq!(calc(&["2 * 300 K"]).stdout, "600 K\n");
    assert_eq!(calc(&["2 * 20 degC"]).code, 1);
    // 2 m ², 2 m² and 2m2 are one quantity
    for expr in ["2 m ²", "2 m²", "2m2", "2 m^2"] {
        assert_eq!(calc(&[expr]).stdout, "2 m^2\n", "{expr}");
    }
}

/// `x.to(UNIT)` converts inside an equation; the dimension must match, and a computed
/// temperature converts to K and degC, also with `--to`.
#[test]
fn calc_dot_to_converts_inside_an_equation_and_checks_the_dimension() {
    for (expr, text) in [
        ("20 degC.to(K)", "293.15 K\n"),
        ("(20 degC).to(K)", "293.15 K\n"),
        ("(5 m + 3 ft).to(cm)", "591.44 cm\n"),
        ("-40 degC.to(K)", "233.15 K\n"),
        ("20 degC.to(K).to(degF)", "68 degF\n"),
        ("5 N.m.to(J)", "5 J\n"),
        ("20 °C.to(K)", "293.15 K\n"),
        ("68 degF.to(degC)", "20 degC\n"),
        ("3 m.to(ft)", "9.84251968503937… ft\n"),
        ("(10 kW * 2 h).to(kW*h)", "20 kW*h\n"),
        ("1000 kg/m3.to(g/cm3)", "1 g/cm^3\n"),
        ("(2 pi * 1 rad).to(deg)", "360 deg\n"),
    ] {
        assert_eq!(calc(&[expr]).stdout, text, "{expr}");
    }
    // a computed temperature converts directly, with --to and with to()
    let gas = "1 atm * 22.414 L / (1 mol * molar_gas_constant)";
    assert_eq!(calc(&[gas, "--to", "K"]).stdout, "273.1503711426203… K\n");
    assert_eq!(
        calc(&[&format!("({gas}).to(degC)")]).stdout,
        calc(&[gas, "--to", "degC"]).stdout
    );
    // the units are checked against what the user wrote
    for (expr, code) in [
        ("5 m.to(K)", "dimension_mismatch"),
        ("5 delta_K.to(K)", "kind_mismatch"),
        ("3 m.to(foo)", "unknown_unit"),
    ] {
        let r = calc(&[expr]);
        assert!(
            r.stderr.starts_with(&format!("error[{code}]")),
            "{expr}: {}",
            r.stderr
        );
    }
    for expr in ["3 m.to()", "3 m.to( )"] {
        let r = calc(&[expr]);
        assert!(
            r.stderr.starts_with("error[parse_error]"),
            "{expr}: {}",
            r.stderr
        );
    }
    // there is no function `to`: a conversion is written `x.to(UNIT)`
    let r = calc(&["to(3 m, ft)"]);
    assert!(
        r.stderr
            .starts_with("error[refused]: refused: unknown function 'to'"),
        "{}",
        r.stderr
    );
}

/// `2^3 m` is `(2^3) m`: the exponent is the number, the unit multiplies the power.
#[test]
fn calc_a_unit_after_an_exponent_multiplies_the_power() {
    for (expr, text) in [
        ("2^3 m", "8 m\n"),
        ("2^3 m^2", "8 m^2\n"),
        ("2^-1 m", "0.5 m\n"),
        ("2^3^2 m", "512 m\n"),
        ("-2^3 m", "-8 m\n"),
        ("10 m / 2^3 m", "1.25\n"),
        ("2^3 * 4 m", "32 m\n"),
    ] {
        assert_eq!(calc(&[expr]).stdout, text, "{expr}");
    }
    assert_eq!(calc(&["x^2 m", "--var", "x=3"]).stdout, "9 m\n");
    // a name could be the exponent (`x^(2 n)`), so it stays refused
    let r = calc(&["x^2 n", "--var", "x=3", "--var", "n=2 m"]);
    assert!(r.stderr.contains("after '^' is ambiguous"), "{}", r.stderr);
}

/// The short constant symbols of `examples/configs/engineering.toml` equal the built-in constants
/// exactly, and the equation reads as an engineer writes it.
#[test]
fn engineering_config_short_symbols_equal_the_built_in_constants() {
    let config = ["--config", "examples/configs/engineering.toml"];
    for (short, long) in [
        ("R", "molar_gas_constant"),
        ("c", "speed_of_light"),
        ("k_B", "boltzmann_constant"),
        ("N_A", "avogadro_constant"),
        ("h_P", "planck_constant"),
        ("q_e", "elementary_charge"),
    ] {
        let mut a = vec!["--exact", short];
        let mut b = vec!["--exact", long];
        a.splice(0..0, ["calc"]);
        b.splice(0..0, ["calc"]);
        a.extend(config);
        b.extend(config);
        // the same exact value and unit, character for character
        let (x, y) = (dimvexa_at_root(&a), dimvexa_at_root(&b));
        assert_eq!((x.code, y.code), (0, 0), "{short}: {}", x.stderr);
        assert_eq!(x.stdout, y.stdout, "{short} vs {long}");
    }
    let r = dimvexa_at_root(&[
        "calc",
        "n * R * T.to(K) / V",
        "--var",
        "n=2 mol",
        "--var",
        "T=20 degC",
        "--var",
        "V=50 L",
        "--to",
        "kPa",
        "--config",
        "examples/configs/engineering.toml",
    ]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.starts_with("97.4953886604649"), "{}", r.stdout);
}

/// Small leftovers: trailing zeros of a value beyond f64 belong to the power of ten, one over
/// kelvin works, a temperature scale in a compound unit is the interval.
#[test]
fn calc_small_leftovers() {
    assert_eq!(calc(&["1e308 * 10"]).stdout, "1e309\n");
    assert_eq!(calc(&["2 / (300 K)"]).stdout, "0.006666666666666667… 1/K\n");
    assert_eq!(
        calc(&["alpha * 100 K", "--var", "alpha=1.2e-5 1/K"]).stdout,
        "0.0012\n"
    );
    assert_eq!(calc(&["2 / 0 K"]).code, 1);
    // a specific heat per degree Celsius
    let r = calc(&[
        "cp * m * dT",
        "--var",
        "cp=4.186 kJ/(kg*degC)",
        "--var",
        "m=2 kg",
        "--var",
        "dT=10 delta_degC",
        "--to",
        "kJ",
    ]);
    assert_eq!(
        (r.code, r.stdout.as_str()),
        (0, "83.72 kJ\n"),
        "{}",
        r.stderr
    );
    assert_eq!(
        dimvexa(&["convert", "4.186", "kJ/(kg*degC)", "J/(kg*K)"]).stdout,
        "4186 J/(kg*K)\n"
    );
}

/// `--sci` writes the number as `1.5e3`; `--sci=N` gives N significant digits; the unit, the
/// `≈` and the exact fraction stay; only calc takes it.
#[test]
fn calc_sci_writes_the_number_in_scientific_notation() {
    for (args, text) in [
        (vec!["1500 m", "--sci"], "1.5e3 m\n"),
        (vec!["1500 m", "--sci=3"], "1.50e3 m\n"),
        (vec!["1 m / 3", "--sci"], "3.333333333333333e-1… m\n"),
        (vec!["1 m / 3", "--sci=4"], "3.333e-1 m\n"),
        (vec!["1 m / 3", "--sci=4", "--exact"], "1/3 = 3.333e-1 m\n"),
        (vec!["sqrt(2 m2)", "--sci=5"], "≈ 1.4142e0 m\n"),
        (vec!["3 m / 2 m", "--sci"], "1.5e0\n"),
        (vec!["1e300 m * 1e300", "--sci"], "1e600 m\n"),
        (vec!["2.5e-400", "--sci"], "2.5e-400\n"),
        (vec!["-0.00025 m", "--sci"], "-2.5e-4 m\n"),
    ] {
        let r = calc(&args);
        assert_eq!(
            (r.code, r.stdout.as_str()),
            (0, text),
            "{args:?}: {}",
            r.stderr
        );
    }
    // JSON keeps the number as a number
    let v = json::parse(&calc(&["1500 m", "--sci", "--json"]).stdout).unwrap();
    assert_eq!(
        v.get("result").unwrap().get("value").unwrap(),
        &json::V::Num(1500.0)
    );
    for bad in ["--sci=0", "--sci=18", "--sci=x", "--sci="] {
        let r = calc(&["1 m", bad]);
        assert_eq!(r.code, 2, "{bad}");
        assert!(
            r.stderr.contains("'--sci=N' takes 1 to 17"),
            "{bad}: {}",
            r.stderr
        );
    }
    let r = dimvexa(&["convert", "1", "m", "cm", "--sci"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("only apply to 'calc'"), "{}", r.stderr);
}

/// `--autoprefix` picks the SI prefix (a power of 1000) that puts the number between 1 and 1000.
#[test]
fn calc_autoprefix_chooses_the_si_prefix() {
    for (expr, text) in [
        ("1500 m", "1.5 km\n"),
        ("0.0025 m", "2.5 mm\n"),
        ("-1500 m", "-1.5 km\n"),
        ("2500000 m2", "2.5 km^2\n"),
        ("2500 m2", "2500 m^2\n"),
        ("1e-9 s", "1 ns\n"),
        ("1e9 Pa", "1 GPa\n"),
        ("2000 kPa", "2 MPa\n"),
        ("1500 W", "1.5 kW\n"),
        ("2e9 Hz", "2 GHz\n"),
        ("0.001 rad", "1 mrad\n"),
        ("0.5 L", "500 mL\n"),
        ("1500 mg", "1.5 g\n"),
        ("0.0015 kg", "1.5 g\n"),
        ("1 m / 3", "333.3333333333333… mm\n"),
        ("0 m", "0 m\n"),
        // unchanged: compound units, units without prefixes, temperatures, the kilogram
        ("3 m/s", "3 m/s\n"),
        ("5000 ft", "5000 ft\n"),
        ("5 min", "5 min\n"),
        ("20 degC", "20 degC\n"),
        ("300 K", "300 K\n"),
        ("1500 kg", "1500 kg\n"),
        ("1500 g", "1.5 kg\n"),
        ("0.5 t", "500 kg\n"),
        ("0.0005 t", "500 g\n"),
        ("1500 t", "1.5 kt\n"),
    ] {
        let r = calc(&[expr, "--autoprefix"]);
        assert_eq!(
            (r.code, r.stdout.as_str()),
            (0, text),
            "{expr}: {}",
            r.stderr
        );
    }
    // with --sci, and the JSON carries the prefixed unit and value
    assert_eq!(
        calc(&["1500 m", "--autoprefix", "--sci"]).stdout,
        "1.5 km\n"
    );
    let v = json::parse(&calc(&["1500 m", "--autoprefix", "--json"]).stdout).unwrap();
    let result = v.get("result").unwrap();
    assert_eq!(result.get("unit").unwrap().as_str(), "km");
    assert_eq!(result.get("value").unwrap(), &json::V::Num(1.5));
    // --autoprefix chooses the unit, so --to is refused (the code Python and WebAssembly give
    // too); only calc takes the option
    let r = calc(&["1500 m", "--autoprefix", "--to", "cm"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stderr.starts_with("error[refused]: --autoprefix: "),
        "{}",
        r.stderr
    );
    assert_eq!(
        dimvexa(&["convert", "1", "m", "cm", "--autoprefix"]).code,
        2
    );
}

/// Found while testing `--autoprefix`: an approximate number scaled a Celsius point silently
/// (`sqrt(2) * 20 degC`), and an approximate kelvin value could not be converted.
#[test]
fn calc_approximate_temperatures_follow_the_exact_rules() {
    for expr in [
        "sqrt(2) * 20 degC",
        "20 degC / sqrt(2)",
        "sqrt(2) * 68 degF",
    ] {
        let r = calc(&[expr]);
        assert!(
            r.stderr.starts_with("error[refused]"),
            "{expr}: {}",
            r.stderr
        );
        assert!(
            r.stderr.contains("cannot be scaled by a plain number"),
            "{}",
            r.stderr
        );
    }
    // a kelvin value scales and converts, approximate or not
    assert_eq!(
        calc(&["sqrt(2) * 300 K", "--to", "K"]).stdout,
        "≈ 424.26406871192853 K\n"
    );
    assert_eq!(
        calc(&["(sqrt(2) * 300 K).to(mK)"]).stdout,
        "≈ 424264.06871192856 mK\n"
    );
    assert!(
        calc(&["sqrt(2) * 20 degC.to(K)", "--to", "degC"])
            .stdout
            .starts_with("≈ 141.4267")
    );
    assert_eq!(calc(&["sqrt(2) * 20 delta_degC"]).code, 0);
}

/// Review round 4: `^(n)` after a unit, autoprefix on the tonne, `--sci=N` from the exact value,
/// loud underflow, a temperature rate, clearer messages, more superscripts.
#[test]
fn calc_review_round_four_regressions() {
    // a power in parentheses belongs to the unit (it used to raise the whole quantity)
    for (expr, text) in [
        ("2 m^(2)", "2 m^2\n"),
        ("2 m^(-1)", "2 m^-1\n"),
        ("2 kg/m^(3)", "2 kg/m^3\n"),
        ("2 m^(2).to(cm2)", "20000 cm^2\n"),
    ] {
        assert_eq!(calc(&[expr]).stdout, text, "{expr}");
    }
    assert_eq!(calc(&["2 r^(2)", "--var", "r=3 m"]).stdout, "18 m^2\n");
    // autoprefix never turns a valid result into an error: the unit stays when the prefix
    // would read as another unit (`mt`, `ft`, `pt`); a tonne below 1 t reads in kg and g
    for (expr, text) in [
        ("0.5 t", "500 kg\n"),
        ("1e-12 t", "1 \u{b5}g\n"),
        ("1e-15 t", "1 ng\n"),
        ("1500 t", "1.5 kt\n"),
    ] {
        let r = calc(&[expr, "--autoprefix"]);
        assert_eq!(
            (r.code, r.stdout.as_str()),
            (0, text),
            "{expr}: {}",
            r.stderr
        );
    }
    // --sci=N rounds the exact value, halves away from zero, as round() does
    for (args, text) in [
        (vec!["9.995", "--sci=3"], "1.00e1\n"),
        (vec!["0.15", "--sci=1"], "2e-1\n"),
        (vec!["2.5", "--sci=1"], "3e0\n"),
        (vec!["-2.5", "--sci=1"], "-3e0\n"),
        (vec!["0.1 + 0.2", "--sci=17"], "3.0000000000000000e-1\n"),
        (vec!["999.5", "--sci=3"], "1.00e3\n"),
        (vec!["1e600 m", "--sci=3"], "1.00e600 m\n"),
        (vec!["0", "--sci=3"], "0.00e0\n"),
        (vec!["-0.0001235", "--sci=3"], "-1.24e-4\n"),
    ] {
        assert_eq!(calc(&args).stdout, text, "{args:?}");
    }
    assert_eq!(calc(&["round(2.5)"]).stdout, "3\n");
    // an approximate result that would become 0 or a subnormal is an overflow, as loud as a huge one
    for expr in [
        "exp(-746)",
        "exp(710)",
        "sqrt(2) * 1e-200 * 1e-200",
        "sqrt(2) / 1e300 / 1e300",
        "(sqrt(2) * 1e-200)^2",
    ] {
        let r = calc(&[expr]);
        assert!(
            r.stderr.starts_with("error[overflow]"),
            "{expr}: {}",
            r.stderr
        );
    }
    assert_eq!(calc(&["sqrt(2) - sqrt(2)"]).stdout, "≈ 0\n");
    assert_eq!(calc(&["exp(-700)"]).code, 0);
    // a point divided by something that is not a number is a rate; in a product or a
    // denominator it is ambiguous and refused
    assert_eq!(calc(&["20 degC / 2 s"]).stdout, "10 delta_degC/s\n");
    assert_eq!(calc(&["20 degC / 2 s", "--to", "K/s"]).stdout, "10 K/s\n");
    assert_eq!(calc(&["20 degC / 5 m", "--to", "K/m"]).stdout, "4 K/m\n");
    for expr in [
        "R * 27 degC",
        "2 kg * 20 degF",
        "1 J / 20 degC",
        "20 degC * 3 m",
    ] {
        let r = calc(&[expr, "--var", "R=8.314 J/(mol*K)"]);
        assert!(r.stderr.contains("is ambiguous"), "{expr}: {}", r.stderr);
    }
    let r = calc(&["(20 degC)^2"]);
    assert!(
        r.stderr.contains("cannot be raised to a power"),
        "{}",
        r.stderr
    );
    // clearer messages
    let r = calc(&["2 sin(30 deg)"]);
    assert!(
        r.stderr.contains("needs an operator: write 2 * sin(...)"),
        "{}",
        r.stderr
    );
    let r = calc(&["1 m.TO(ft)"]);
    assert!(r.stderr.contains("in lower case"), "{}", r.stderr);
    // superscripts of any size
    assert_eq!(calc(&["1 m⁴"]).stdout, "1 m^4\n");
    assert_eq!(calc(&["5 s⁻²"]).stdout, "5 s^-2\n");
    assert_eq!(calc(&["3 m¹⁰"]).stdout, "3 m^10\n");
    // the usage line lists the options; warnings are not lost in a JSON error
    let r = calc(&["--json"]);
    assert!(r.stdout.contains("\"ok\":false"), "{}", r.stdout);
    let r = calc(&[
        "molar_gas_constant + 1",
        "--var",
        "molar_gas_constant=1 m",
        "--json",
    ]);
    assert!(
        r.stderr
            .contains("warning: the name 'molar_gas_constant' replaces the constant"),
        "{}",
        r.stderr
    );
}

/// `2 r r` is two names in a row: the error says to write the product with `*`.
#[test]
fn calc_two_names_in_a_row_need_an_operator() {
    let r = calc(&["2 r r", "--var", "r=3 m"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stderr
            .contains("two names or values in a row need an operator"),
        "{}",
        r.stderr
    );
    assert_eq!(calc(&["2 r * r", "--var", "r=3 m"]).stdout, "18 m^2\n");
}

/// A variable may not take the name of an ambiguous unit symbol either (`ton`).
#[test]
fn calc_a_variable_named_like_an_ambiguous_unit_is_refused() {
    let r = calc(&["2 ton", "--var", "ton=3"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stderr.starts_with("error[invalid_definition]: "),
        "{}",
        r.stderr
    );
    assert!(r.stderr.contains("'ton' is also a unit"), "{}", r.stderr);
}

/// A warning is shown when the calculation fails too, in text as in JSON.
#[test]
fn calc_warnings_are_not_lost_when_the_calculation_fails() {
    for json in [false, true] {
        let mut args = vec!["speed_of_light * 1 s", "--to", "m"];
        args.extend(["--var", "speed_of_light=3"]);
        if json {
            args.push("--json");
        }
        let r = calc(&args);
        assert_eq!(r.code, 1);
        assert!(
            r.stderr
                .contains("warning: the name 'speed_of_light' replaces"),
            "json={json}: {}",
            r.stderr
        );
    }
}

/// `--autoprefix` reads a repeated unit as its power: `0.5 m * 1 m` is `0.5 m2`.
#[test]
fn calc_autoprefix_prefixes_a_power_that_comes_from_a_product() {
    for (expr, text) in [
        ("0.5 m * 1 m", "500000 mm^2\n"),
        ("0.5 t * 1 t", "500000 kg^2\n"),
        ("1 m * 1 m * 1 m * 0.001", "1000000 mm^3\n"),
        ("3 m * 2 s", "6 m*s\n"),
    ] {
        assert_eq!(calc(&[expr, "--autoprefix"]).stdout, text, "{expr}");
    }
}

/// Errors about a number or a name quote the equation and say what is wrong.
#[test]
fn calc_syntax_errors_quote_the_equation_and_name_the_problem() {
    for (expr, needle) in [
        ("1..5", "cannot parse '1..5' at position 0"),
        ("1.2.3 m", "cannot parse '1.2.3 m' at position 0"),
        ("5. m", "cannot parse '5. m' at position 0"),
        ("x", "'x' is not a variable of this equation"),
        ("1 m/s / s", "'s' is a unit, and a unit needs a number"),
        ("2 x y", "unexpected 'y'"),
    ] {
        let r = if expr == "2 x y" {
            calc(&[expr, "--var", "x=3", "--var", "y=4"])
        } else {
            calc(&[expr])
        };
        assert_eq!(r.code, 1, "{expr}");
        assert!(r.stderr.contains(needle), "{expr}: {}", r.stderr);
    }
}

/// A sum with different powers of pi is approximate (`≈`), and refused when `--exact` is given.
#[test]
fn calc_a_sum_with_pi_is_approximate_unless_exact_is_asked() {
    assert_eq!(calc(&["1 + pi"]).stdout, "≈ 4.141592653589793\n");
    assert_eq!(
        calc(&["2 * pi * 1 m + 3 m"]).stdout,
        "≈ 9.283185307179586 m\n"
    );
    let r = calc(&["1 + pi", "--exact"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stderr.starts_with("error[unrepresentable]"),
        "{}",
        r.stderr
    );
}

/// `--sci` with `--autoprefix` needs no exponent, and the prefix comes from the rounded number.
#[test]
fn calc_sci_with_autoprefix_writes_no_exponent() {
    for (expr, option, text) in [
        ("1500 m", "--sci", "1.5 km\n"),
        ("1500 m", "--sci=3", "1.50 km\n"),
        ("999.9996 m", "--sci=3", "1.00 km\n"),
        ("0.9999996 mm", "--sci=3", "1.00 mm\n"),
        ("15 m", "--sci=3", "15.0 m\n"),
        ("-1500 m", "--sci=2", "-1.5 km\n"),
        ("2500000 m2", "--sci=3", "2.50 km^2\n"),
    ] {
        assert_eq!(calc(&[expr, "--autoprefix", option]).stdout, text, "{expr}");
    }
    // without --autoprefix the exponent stays
    assert_eq!(calc(&["1500 m", "--sci"]).stdout, "1.5e3 m\n");
}

/// A term of plain numbers over `N unit` has the unit as a whole; a unit after any other
/// value belongs to its own number and divides.
#[test]
fn calc_the_unit_after_a_division_follows_one_rule() {
    // plain numbers (and pi) before the `/`: the unit is the unit of the term
    for (expr, text) in [
        ("10/2 s", "5 s\n"),
        ("1/2 kg", "0.5 kg\n"),
        ("-1 / 2 s", "-0.5 s\n"),
        ("5 * 1 / 2 s", "2.5 s\n"),
        ("3 * 10/2 s", "15 s\n"),
        ("1 / -2 s", "-0.5 s\n"),
        ("2 / 3 / 4 s", "0.16666666666666666… s\n"),
        ("(2 / 3) / 4 s", "0.16666666666666666… s\n"),
        ("2^3 / 4 s", "2 s\n"),
        ("1/2 m^2", "0.5 m^2\n"),
        ("(1/2 s)", "0.5 s\n"),
    ] {
        assert_eq!(calc(&[expr]).stdout, text, "{expr}");
    }
    // anything else divides by the quantity
    for (expr, text) in [
        ("10 m / 2 s", "5 m/s\n"),
        ("6 m / 3 / 2 s", "1 m/s\n"),
        ("10/(2 s)", "5 1/s\n"),
        ("10/2 1/s", "5 1/s\n"),
        ("10/2 s^-1", "5 s^-1\n"),
        ("20/100 1/s", "0.2 1/s\n"),
        ("5 1/s", "5 1/s\n"),
        ("60 1/min", "60 1/min\n"),
    ] {
        assert_eq!(calc(&[expr]).stdout, text, "{expr}");
    }
    // a name or a function is not a plain number
    assert_eq!(calc(&["x / 2 s", "--var", "x=4 m"]).stdout, "2 m/s\n");
    assert_eq!(calc(&["a / 2 s", "--var", "a=1"]).stdout, "0.5 1/s\n");
}

/// A temperature point over a temperature is refused (the temperature or a difference?).
#[test]
fn calc_a_point_over_a_temperature_is_refused() {
    let r = calc(&["1 - 20 degC / 300 K"]);
    assert_eq!((r.code, r.stdout.as_str()), (1, ""));
    assert!(r.stderr.starts_with("error[refused]"), "{}", r.stderr);
    assert!(r.stderr.contains("20 degC.to(K)"), "{}", r.stderr);
    assert_eq!(calc(&["1 - 20 degC.to(K) / 300 K"]).code, 0);
    // over something that is not a temperature it is the rate of the interval
    assert_eq!(calc(&["20 degC / 2 s"]).stdout, "10 delta_degC/s\n");
}

/// Cases of the last review: `.to` after a fraction, `^` after `2 x`, min/max with pi, the
/// digits of `--sci` when no prefix is chosen, the tonne with digits, and wording.
#[test]
fn calc_final_review_regressions() {
    // a point never moves to the result: it divides, and that is refused
    for expr in ["1/2 degC", "10/2 degF", "1 / 20 degC"] {
        let r = calc(&[expr]);
        assert_eq!(r.code, 1, "{expr}");
        assert!(r.stderr.contains("ambiguous"), "{expr}: {}", r.stderr);
    }
    assert_eq!(calc(&["1/2 km.to(m)"]).stdout, "500 m\n");
    let r = calc(&["2 * 20 degC"]);
    assert!(r.stderr.starts_with("error[refused]"), "{}", r.stderr);
    // `2 x ^ 2` is ambiguous, `2 x^2` and `2 * x ^ 2` are not
    let with_x = |e: &str| calc(&[e, "--var", "x=3"]);
    assert_eq!(with_x("2 x ^ 2").code, 1);
    assert!(with_x("2 x ^ 2").stderr.contains("ambiguous"));
    assert_eq!(with_x("2 x^2").stdout, "18\n");
    assert_eq!(with_x("2 * x ^ 2").stdout, "18\n");
    // min and max with different powers of pi compare the numbers and keep the winner
    assert_eq!(calc(&["max(1, pi)"]).stdout, "3.141592653589793…\n");
    assert_eq!(
        calc(&["min(10 m, pi * 1 m)"]).stdout,
        "3.141592653589793… m\n"
    );
    assert_eq!(calc(&["max(1, pi)", "--exact"]).code, 1);
    // --sci keeps its exponent when the prefix did not take it
    for (expr, text) in [
        ("1234567 kg", "1.23e6 kg\n"),
        ("123456789 ft", "1.23e8 ft\n"),
        ("1e30 g", "1.00e27 kg\n"),
        ("1500 kg", "1.50e3 kg\n"),
        ("0.99996 t", "1.00 t\n"),
        ("0.5 t", "500. kg\n"),
    ] {
        let r = calc(&[expr, "--autoprefix", "--sci=3"]);
        assert_eq!(
            r.stdout,
            if expr == "0.5 t" { "500 kg\n" } else { text },
            "{expr}"
        );
    }
    // a name that is an ambiguous unit symbol says so
    let r = calc(&["2 * cal"]);
    assert!(r.stderr.contains("ambiguous unit symbol"), "{}", r.stderr);
    // plain numbers in a term after `,` or in a sum
    assert_eq!(calc(&["(10+20)/1 s"]).stdout, "30 s\n");
    assert_eq!(calc(&["max(1/2 kg, 400 g)"]).stdout, "0.5 kg\n");
    assert_eq!(calc(&["pi/2 rad"]).stdout, "1.5707963267948966… rad\n");
    assert_eq!(calc(&["1 + 1/2 kg"]).code, 1);
}

/// Compound units take the prefix on their one numerator unit; the others stay.
#[test]
fn calc_autoprefix_prefixes_the_numerator_of_a_compound_unit() {
    for (expr, text) in [
        ("1500 m/s", "1.5 km/s\n"),
        ("0.0025 m/s", "2.5 mm/s\n"),
        ("3 m/s", "3 m/s\n"),
        ("2500 J/(kg*K)", "2.5 kJ/(kg*K)\n"),
        ("2500000 m2/s", "2.5 km^2/s\n"),
        ("0.5 t/h", "500 kg/h\n"),
        ("0.5 mol/L", "500 mmol/L\n"),
        ("1500 kg*m", "1500 kg*m\n"),
        ("1500 1/s", "1500 1/s\n"),
        ("1500 degC/s", "1500 delta_degC/s\n"),
    ] {
        assert_eq!(calc(&[expr, "--autoprefix"]).stdout, text, "{expr}");
    }
    assert_eq!(
        calc(&["1500 m/s", "--autoprefix", "--sci=3"]).stdout,
        "1.50 km/s\n"
    );
}

/// The options behave the same in every front end: a repeated `--sci` is an error like `--to`.
#[test]
fn calc_a_repeated_sci_is_a_usage_error() {
    let r = calc(&["1 m", "--sci=3", "--sci=4"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("'--sci' is given twice"), "{}", r.stderr);
}

/// Temperature points: the sign and the magnitude keep the scale; a sum of points in two scales
/// needs `.to(UNIT)` around it, which converts both first.
#[test]
fn calc_temperature_points_negate_abs_and_sum_with_a_target_scale() {
    for (expr, text) in [
        ("-(40 degC)", "-40 degC\n"),
        ("abs(-40 degC)", "40 degC\n"),
        ("abs(-(40 degC))", "40 degC\n"),
        ("(20 degC + 41 degF).to(degC)", "25 degC\n"),
        ("(20 degC + 41 degF).to(degF)", "109 degF\n"),
        ("(20 degC + 30 degC)", "50 degC\n"),
    ] {
        assert_eq!(calc(&[expr]).stdout, text, "{expr}");
    }
    let r = calc(&["20 degC + 41 degF"]);
    assert_eq!(r.code, 1);
    assert!(r.stderr.starts_with("error[refused]"), "{}", r.stderr);
    assert!(r.stderr.contains(".to(degC)"), "{}", r.stderr);
}

#[test]
fn percent_per_mille_ratio_and_ppm_are_plain_numbers() {
    assert_eq!(dimvexa(&["5", "%", "ppm"]).stdout.trim(), "50000 ppm");
    assert_eq!(dimvexa(&["3", "permille", "%"]).stdout.trim(), "0.3 %");
    assert_eq!(dimvexa(&["0.9", "ratio", "%"]).stdout.trim(), "90 %");
    assert_eq!(dimvexa(&["1", "ppm", "%"]).stdout.trim(), "0.0001 %");
    assert_eq!(dimvexa(&["1", "ppm", "mg/kg"]).stdout.trim(), "1 mg/kg");
    assert_eq!(dimvexa(&["1", "\u{2030}", "ppm"]).stdout.trim(), "1000 ppm");
    // the basis (mass, volume, mole) is not part of a unit symbol (ADR-033)
    for name in ["ppmw", "ppmv", "ppmmol"] {
        assert_eq!(dimvexa(&["1", name, "%"]).code, 1, "{name}");
    }
    // a number glued to % is not a power
    let r = dimvexa(&["1", "%2", "1"]);
    assert_eq!(r.code, 1);
    assert!(r.stderr.contains("not a power"), "{}", r.stderr);
    assert_eq!(dimvexa(&["1", "%^2", "1"]).stdout.trim(), "0.0001 1");
}

#[test]
fn calc_accepts_percent_and_per_mille_as_units() {
    assert_eq!(dimvexa(&["calc", "50 %"]).stdout.trim(), "50 %");
    assert_eq!(
        dimvexa(&["calc", "10 \u{2030}"]).stdout.trim(),
        "10 \u{2030}"
    );
    assert_eq!(dimvexa(&["calc", "5 % * 2"]).stdout.trim(), "10 %");
    assert_eq!(dimvexa(&["calc", "5 %.to(ppm)"]).stdout.trim(), "50000 ppm");
    assert_eq!(dimvexa(&["calc", "5 ppm.to(%)"]).stdout.trim(), "0.0005 %");
    assert_eq!(dimvexa(&["calc", "10 \u{2030}.to(%)"]).stdout.trim(), "1 %");
    // there is no modulo: a number glued to % is an error, never a power
    for expr in ["10%3", "2 %3 + 1"] {
        assert_eq!(dimvexa(&["calc", expr]).code, 1, "{expr}");
    }
}

/// `dimvexa mcp` (ADR-034): a real process, a real pipe, a real MCP session. Standard output
/// carries the protocol and nothing else, standard error stays empty, and the server ends with
/// its input.
#[test]
fn mcp_serves_a_session_over_standard_input_and_output() {
    let input = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}"#,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"convert","arguments":{"value":"5","from":"gal_us","to":"L","detail":"result"}}}"#,
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"find_unit","arguments":{"query":"kN","limit":1}}}"#,
        "not json at all",
        r#"{"jsonrpc":"2.0","id":5,"method":"ping"}"#,
    ]
    .join("\n")
        + "\n";
    let r = dimvexa_with_input(&["mcp"], &input);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(r.stderr, "", "nothing but the protocol is written");
    let lines: Vec<&str> = r.stdout.lines().collect();
    assert_eq!(lines.len(), 6, "a notification gets no reply: {}", r.stdout);
    for l in &lines {
        assert!(l.starts_with(r#"{"jsonrpc":"2.0","id":"#), "{l}");
    }
    assert!(lines[0].contains("\"protocolVersion\":\"2025-06-18\""));
    for tool in [
        "convert",
        "convert_batch",
        "find_unit",
        "describe_unit",
        "list_profiles",
        "validate_config",
        "calc",
        "version",
    ] {
        assert!(lines[1].contains(&format!("\"name\":\"{tool}\"")), "{tool}");
    }
    assert!(lines[2].contains("18.92705892 L"), "{}", lines[2]);
    assert!(lines[3].contains(r#"\"id\":\"kN\""#), "{}", lines[3]);
    assert!(
        lines[4].contains("-32700"),
        "a bad line is an error, not the end"
    );
    assert!(lines[5].contains("\"id\":5"));
}

/// The server ends with its input, and a session that never started is not an error.
#[test]
fn mcp_ends_when_its_input_does() {
    let r = dimvexa_with_input(&["mcp"], "");
    assert_eq!((r.code, r.stdout.as_str(), r.stderr.as_str()), (0, "", ""));
    // the last request may lack its newline
    let r = dimvexa_with_input(&["mcp"], r#"{"jsonrpc":"2.0","id":9,"method":"ping"}"#);
    assert_eq!(r.code, 0);
    assert!(r.stdout.contains("\"id\":9"), "{}", r.stdout);
}

/// `mcp` takes no arguments and no options: a config is passed with each call to a tool.
#[test]
fn mcp_takes_no_arguments_and_no_options() {
    for args in [
        &["mcp", "extra"][..],
        &["mcp", "--json"],
        &["mcp", "--exact"],
        &["mcp", "--config", "us-customary"],
        &["mcp", "--const", "998kg/m3"],
        &["mcp", "--groups"],
        &["mcp", "--var", "x=1"],
        &["mcp", "--to", "m"],
        &["mcp", "--sci"],
        &["mcp", "--autoprefix"],
        &["mcp", "--check"],
    ] {
        let r = dimvexa(args);
        assert_eq!(r.code, 2, "{args:?}: {}", r.stderr);
        assert!(r.stdout.lines().count() <= 1, "{args:?}");
        // either the message of `mcp` itself, or the one for an option of another command
        let said = |text: &str| {
            text.contains("'mcp' takes no arguments") || text.contains("only apply to")
        };
        assert!(
            said(&r.stderr) || said(&r.stdout),
            "{args:?}: {} {}",
            r.stdout,
            r.stderr
        );
    }
}

/// The guide's `dimvexa mcp` example is what the binary prints.
#[test]
fn guide_mcp_example_is_real() {
    let request = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"convert","arguments":{"value":"5","from":"gal_us","to":"L","detail":"result"}}}"#;
    let answer = r#"{"jsonrpc":"2.0","id":1,"result":{"content":[{"type":"text","text":"18.92705892 L"}],"isError":false}}"#;
    let section = readme_section(&guide(), "## An LLM client: `dimvexa mcp`");
    assert!(
        section.contains(&format!("$ echo '{request}' | dimvexa mcp\n{answer}\n")),
        "the guide's example differs"
    );
    let r = dimvexa_with_input(&["mcp"], &format!("{request}\n"));
    assert_eq!((r.code, r.stdout.trim_end()), (0, answer), "{}", r.stderr);
}

/// Standard output is the protocol and nothing else, whatever the terminal options: colour never
/// reaches it, and standard error stays empty.
#[test]
fn mcp_standard_output_is_only_the_protocol_with_colour_forced() {
    let ping = r#"{"jsonrpc":"2.0","id":5,"method":"ping"}"#;
    for args in [
        &["mcp"][..],
        &["--color", "always", "mcp"],
        &["--color=always", "mcp"],
    ] {
        let r = dimvexa_with_input(args, &format!("{ping}\n"));
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        assert_eq!(
            r.stdout, "{\"jsonrpc\":\"2.0\",\"id\":5,\"result\":{}}\n",
            "{args:?}"
        );
        assert_eq!(r.stderr, "", "{args:?}");
    }
}

/// `--json` and `--pretty` have no meaning for `mcp`: a usage error, in text, on standard error,
/// never a document of another command on standard output.
#[test]
fn mcp_refuses_json_and_pretty_in_text() {
    for args in [&["mcp", "--json"][..], &["mcp", "--pretty"]] {
        let r = dimvexa(args);
        assert_eq!(r.code, 2, "{args:?}");
        assert_eq!(r.stdout, "", "{args:?}: {}", r.stdout);
        assert!(
            r.stderr.contains("'mcp' takes no arguments"),
            "{args:?}: {}",
            r.stderr
        );
    }
}

/// A line over 1 MiB and a line that is not UTF-8 are answered with an error and the server
/// carries on with the next request.
#[test]
fn mcp_survives_an_oversized_line_and_invalid_utf8() {
    let ping = r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#;
    let mut input: Vec<u8> = vec![b'x'; (1 << 20) + 100];
    input.push(b'\n');
    input.extend_from_slice(&[0xff, 0xfe, b'\n']);
    input.extend_from_slice(ping.as_bytes());
    input.push(b'\n');
    let r = dimvexa_with_bytes(&["mcp"], &input);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let lines: Vec<&str> = r.stdout.lines().collect();
    assert_eq!(lines.len(), 3, "{}", r.stdout);
    assert!(
        lines[0].contains("-32600") && lines[0].contains("longer than"),
        "{}",
        lines[0]
    );
    assert!(lines[1].contains("-32700"), "{}", lines[1]);
    assert!(lines[2].contains("\"id\":2"), "{}", lines[2]);
}

/// `dimvexa update` reads its answer from the standard input that `main` already holds: it must
/// be handed that stream, not lock it a second time (that waits forever). With no `curl` on the
/// path it fails at once, so the test needs no network.
#[test]
fn update_does_not_wait_for_standard_input_it_already_holds() {
    use std::process::Stdio;
    let mut child = Command::new(env!("CARGO_BIN_EXE_dimvexa"))
        .args(["update", "--check"])
        .env("PATH", "")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let start = std::time::Instant::now();
    loop {
        if child.try_wait().unwrap().is_some() {
            return;
        }
        if start.elapsed() > std::time::Duration::from_secs(20) {
            let _ = child.kill();
            let _ = child.wait();
            panic!("`dimvexa update --check` did not finish: it waits for a lock it holds");
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}
