// SPDX-License-Identifier: MIT OR Apache-2.0
//! Integration tests of the `dimvexa` binary: `dimvexa update`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::panic,
    clippy::doc_markdown,
    clippy::format_push_string,
    clippy::indexing_slicing
)]

mod support;

use std::process::Command;
use support::dimvexa;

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
