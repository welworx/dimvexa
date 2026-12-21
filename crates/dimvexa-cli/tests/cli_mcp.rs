// SPDX-License-Identifier: MIT OR Apache-2.0
//! Integration tests of the `dimvexa` binary: `dimvexa mcp`.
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
use support::{Run, dimvexa, guide, readme_section};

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
