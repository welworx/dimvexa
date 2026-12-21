// SPDX-License-Identifier: MIT OR Apache-2.0
//! The MCP protocol over the public API (ADR-034): the handshake, the errors, and hostile input.
//! A client can send anything; the server answers and carries on.

use dimvexa_mcp::{MAX_LINE_BYTES, PROTOCOL_VERSION, handle_line, serve_to_string};

fn reply(line: &str) -> String {
    handle_line(line).unwrap_or_default()
}

fn call(args: &str) -> String {
    call_tool("convert", args)
}

fn call_tool(tool: &str, args: &str) -> String {
    reply(&format!(
        r#"{{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{{"name":"{tool}","arguments":{args}}}}}"#
    ))
}

const TOOLS: [&str; 8] = [
    "convert",
    "convert_batch",
    "find_unit",
    "describe_unit",
    "list_profiles",
    "validate_config",
    "calc",
    "version",
];

#[test]
fn a_session_from_handshake_to_conversion() {
    let input = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}"#,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#,
        r#"{"jsonrpc":"2.0","id":"four","method":"tools/call","params":{"name":"convert","arguments":{"value":"1","from":"in","to":"mm","detail":"result"}}}"#,
    ]
    .join("\n");
    let out = serve_to_string(input.as_bytes()).unwrap();
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 4, "a notification gets no reply: {out}");
    assert!(lines[0].contains(&format!("\"protocolVersion\":\"{PROTOCOL_VERSION}\"")));
    assert!(lines[0].contains("\"instructions\""));
    assert!(lines[1].contains("\"id\":2") && lines[1].contains("\"result\":{}"));
    assert!(lines[2].contains("\"name\":\"convert\""));
    assert!(lines[2].contains("\"readOnlyHint\":true"));
    assert!(lines[2].contains("\"additionalProperties\":false"));
    assert!(lines[3].contains("\"id\":\"four\"") && lines[3].contains("25.4 mm"));
    assert!(lines[3].contains("\"isError\":false"));
}

#[test]
fn an_older_protocol_version_is_answered_as_asked() {
    let r = reply(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}"#,
    );
    assert!(r.contains("\"protocolVersion\":\"2024-11-05\""));
    let r = reply(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"1999"}}"#,
    );
    assert!(r.contains(&format!("\"protocolVersion\":\"{PROTOCOL_VERSION}\"")));
}

#[test]
fn protocol_errors_have_the_standard_codes() {
    assert!(reply("{not json").contains("-32700"));
    assert!(reply("[]").contains("-32600"));
    assert!(reply(r#"[{"jsonrpc":"2.0","id":1,"method":"ping"}]"#).contains("-32600"));
    assert!(reply(r#"{"jsonrpc":"2.0","id":1}"#).contains("-32600"));
    assert!(reply(r#"{"jsonrpc":"2.0","id":{"a":1},"method":"ping"}"#).contains("-32600"));
    assert!(reply(r#"{"jsonrpc":"2.0","id":null,"method":"ping"}"#).contains("-32600"));
    assert!(reply(r#"{"jsonrpc":"2.0","id":1,"method":"nope"}"#).contains("-32601"));
    assert!(
        reply(r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"nope"}}"#)
            .contains("-32602")
    );
    assert!(
        reply(r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{}}"#).contains("-32602")
    );
    // A notification never gets an answer, even an unknown or broken one.
    assert_eq!(handle_line(r#"{"jsonrpc":"2.0","method":"nope"}"#), None);
    assert_eq!(handle_line("   "), None);
}

#[test]
fn bad_arguments_name_the_argument() {
    let r = call(r#"{"value":"1","from":"m"}"#);
    assert!(
        r.contains("-32602") && r.contains("missing required argument `to`"),
        "{r}"
    );
    let r = call(r#"{"value":"1","from":"m","to":"cm","speed":1}"#);
    assert!(r.contains("unknown argument `speed`"), "{r}");
    let r = call(r#"{"value":"1","from":"m","to":"cm","detail":"huge"}"#);
    assert!(r.contains("one of: result, compact, full"), "{r}");
    let r = call(r#"{"value":true,"from":"m","to":"cm"}"#);
    assert!(r.contains("`value` must be a string or a number"), "{r}");
}

#[test]
fn a_failed_conversion_is_a_result_the_model_can_read() {
    let r = call(r#"{"value":"1","from":"gal","to":"L"}"#);
    assert!(r.contains("\"isError\":true"), "{r}");
    assert!(
        r.contains("ambiguous_symbol") && r.contains("gal_us") && r.contains("gal_imp"),
        "{r}"
    );
    assert!(
        !r.contains("\"error\":{\"code\":-32"),
        "not a protocol error: {r}"
    );
}

#[test]
fn every_reply_is_one_line() {
    for r in [
        call(r#"{"value":"1","from":"gal","to":"L"}"#),
        call(r#"{"value":"1","from":"m","to":"cm","config":"a\nb\r\nc"}"#),
        reply("{bad\nline"),
    ] {
        assert!(!r.contains('\n') && !r.contains('\r'), "{r:?}");
    }
}

#[test]
fn hostile_json_is_an_error_not_a_crash_or_a_hang() {
    let deep = format!("{}1{}", "[".repeat(10_000), "]".repeat(10_000));
    let wide = format!("[{}]", vec!["1"; 20_000].join(","));
    let keys: Vec<String> = (0..1000).map(|i| format!("\"k{i}\":1")).collect();
    let many_keys = format!("{{{}}}", keys.join(","));
    for bad in [
        deep.as_str(),
        wide.as_str(),
        many_keys.as_str(),
        "\"\\ud800\"",
        "{\"a\":1,\"a\":2}",
        "\u{0}",
        "1e999999999999999999999999999999999999999999999999999999999999999999999",
    ] {
        let r = reply(bad);
        assert!(r.contains("\"error\""), "{}", &bad[..bad.len().min(40)]);
    }
}

#[test]
fn hostile_conversion_input_is_an_error_not_a_crash_or_a_hang() {
    let huge = "9".repeat(250);
    let cases = [
        format!(r#"{{"value":"{huge}","from":"m","to":"km"}}"#),
        r#"{"value":"1e999999999999","from":"m","to":"km"}"#.to_string(),
        r#"{"value":"1","from":"m^999999999999999999999","to":"km"}"#.to_string(),
        r#"{"value":"1","from":"m^99999999","to":"m^99999999"}"#.to_string(),
        r#"{"value":"1","from":"((((((((((((((((((((m))))))))))))))))))))","to":"m"}"#.to_string(),
        r#"{"value":"1/0","from":"m","to":"km"}"#.to_string(),
        r#"{"value":"","from":"","to":""}"#.to_string(),
        r#"{"value":"1","from":"m","to":"km","profiles":["\u0000","../../etc/passwd"]}"#.to_string(),
        r#"{"value":"1","from":"m","to":"km","density":"1e99999kg/m3"}"#.to_string(),
        r#"{"value":"1","from":"m","to":"km","config":"[[unit]]\nid=\"x\"\nbase=\"m^999999999999\"\nfactor=\"1/0\"\nsource=\"s\"\n"}"#.to_string(),
        r#"{"value":"1","from":"m","to":"km","config":"\u0000\u0001[[[["}"#.to_string(),
    ];
    for args in cases {
        let r = call(&args);
        assert!(r.contains("\"result\""), "no reply for {args}: {r}");
        assert!(!r.contains('\n'), "{r:?}");
    }
}

#[test]
fn an_inline_config_larger_than_the_cap_is_refused() {
    let big = "#".repeat(70 * 1024);
    let r = call(&format!(
        r#"{{"value":"1","from":"m","to":"km","config":"{big}"}}"#
    ));
    assert!(
        r.contains("longer than 65536") || r.contains("larger than"),
        "{}",
        &r[..r.len().min(200)]
    );
}

#[test]
fn an_oversized_line_is_refused_and_the_next_request_still_works() {
    let long = format!(
        r#"{{"jsonrpc":"2.0","id":1,"method":"{}"}}"#,
        "x".repeat(MAX_LINE_BYTES)
    );
    let ping = r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#;
    let input = format!("{long}\n{ping}\n");
    let out = serve_to_string(input.as_bytes()).unwrap();
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2, "{}", &out[..out.len().min(300)]);
    assert!(lines[0].contains("-32600") && lines[0].contains("longer than"));
    assert!(lines[1].contains("\"id\":2"));
}

#[test]
fn invalid_utf8_is_a_parse_error_and_the_server_carries_on() {
    let mut input: Vec<u8> = vec![0xff, 0xfe, b'\n'];
    input.extend_from_slice(br#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#);
    input.push(b'\n');
    let out = serve_to_string(input.as_slice()).unwrap();
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2, "{out}");
    assert!(lines[0].contains("-32700"));
    assert!(lines[1].contains("\"id\":2"));
}

#[test]
fn the_last_line_needs_no_newline() {
    let out = serve_to_string(r#"{"jsonrpc":"2.0","id":9,"method":"ping"}"#.as_bytes()).unwrap();
    assert!(out.contains("\"id\":9"));
}

#[test]
fn a_config_does_not_survive_its_call() {
    let with = call(
        r#"{"value":"1","from":"mt","to":"kg","config":"[map]\nmt = \"tonne\"\n","detail":"result"}"#,
    );
    assert!(with.contains("1000 kg"), "{with}");
    let without = call(r#"{"value":"1","from":"mt","to":"kg","detail":"result"}"#);
    assert!(without.contains("\"isError\":true"), "{without}");
}

#[test]
fn every_tool_is_listed_read_only_with_a_closed_schema() {
    let r = reply(r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#);
    for tool in TOOLS {
        assert!(
            r.contains(&format!("\"name\":\"{tool}\"")),
            "{tool} is not listed"
        );
    }
    assert_eq!(r.matches("\"readOnlyHint\":true").count(), TOOLS.len());
    assert_eq!(r.matches("\"destructiveHint\":false").count(), TOOLS.len());
    // one closed object per tool, and the items of a batch
    assert_eq!(
        r.matches("\"additionalProperties\":false").count(),
        TOOLS.len() + 1
    );
    assert!(!r.contains('\n'));
}

#[test]
fn every_tool_answers_a_plain_call() {
    let calls = [
        (
            "convert",
            r#"{"value":"1","from":"in","to":"mm"}"#,
            "25.4 mm",
        ),
        (
            "convert_batch",
            r#"{"items":[{"value":"1","from":"in","to":"mm"}],"detail":"result"}"#,
            "1 in = 25.4 mm",
        ),
        ("find_unit", r#"{"query":"psi"}"#, "\\\"id\\\":\\\"psi\\\""),
        ("describe_unit", r#"{"unit":"psi"}"#, "dimvexa.units/5"),
        ("list_profiles", "{}", "us-customary"),
        (
            "validate_config",
            r#"{"config":"[map]\nmt = \"tonne\"\n"}"#,
            "dimvexa.mcp-validate/1",
        ),
        (
            "calc",
            r#"{"expression":"sqrt(9 m2)","to":"m"}"#,
            "dimvexa.calc/1",
        ),
        ("version", "{}", "dimvexa.version/1"),
    ];
    for (tool, args, expect) in calls {
        let r = call_tool(tool, args);
        assert!(r.contains("\"isError\":false"), "{tool}: {r}");
        assert!(r.contains(expect), "{tool}: {r}");
        assert!(!r.contains('\n'), "{tool}");
    }
}

#[test]
fn every_tool_names_a_bad_argument() {
    for tool in TOOLS {
        let r = call_tool(tool, r#"{"nonsense":1}"#);
        assert!(r.contains("-32602"), "{tool}: {r}");
        assert!(r.contains("unknown argument `nonsense`"), "{tool}: {r}");
    }
}

#[test]
fn a_batch_is_capped_and_each_item_is_checked() {
    let item = r#"{"value":"1","from":"m","to":"cm"}"#;
    let many = vec![item; 1001].join(",");
    let r = call_tool("convert_batch", &format!(r#"{{"items":[{many}]}}"#));
    assert!(
        r.contains("-32602") && r.contains("more than 1000 entries"),
        "{}",
        &r[..r.len().min(200)]
    );
    let ok = vec![item; 1000].join(",");
    let r = call_tool(
        "convert_batch",
        &format!(r#"{{"items":[{ok}],"detail":"result"}}"#),
    );
    assert!(
        r.contains("\"isError\":false"),
        "{}",
        &r[..r.len().min(200)]
    );
    let r = call_tool("convert_batch", r#"{"items":[{"value":"1","from":"m"}]}"#);
    assert!(
        r.contains("`items[0]`") && r.contains("missing required argument `to`"),
        "{r}"
    );
}

#[test]
fn a_config_does_not_survive_its_call_in_any_tool() {
    let cfg = r#""config":"[map]\nmt = \"tonne\"\n""#;
    for (tool, with, without) in [
        (
            "describe_unit",
            format!(r#"{{"unit":"mt",{cfg}}}"#),
            r#"{"unit":"mt"}"#.to_string(),
        ),
        (
            "calc",
            format!(r#"{{"expression":"1 mt",{cfg}}}"#),
            r#"{"expression":"1 mt"}"#.to_string(),
        ),
        (
            "convert_batch",
            format!(
                r#"{{"items":[{{"value":"1","from":"mt","to":"kg"}}],"detail":"result",{cfg}}}"#
            ),
            r#"{"items":[{"value":"1","from":"mt","to":"kg"}],"detail":"result"}"#.to_string(),
        ),
    ] {
        assert!(
            call_tool(tool, &with).contains("\"isError\":false"),
            "{tool} with a config"
        );
        let r = call_tool(tool, &without);
        let failed = r.contains("\"isError\":true") || r.contains("ERROR");
        assert!(failed, "{tool} without it still knows mt: {r}");
    }
}

#[test]
fn a_tiny_result_is_never_shown_as_zero() {
    // 1 eV is 1.602176634e-19 J: 15 digits cut off were all zeros
    for detail in ["result", "compact"] {
        let text = call(&format!(
            r#"{{"value":"1","from":"eV","to":"J","detail":"{detail}"}}"#
        ));
        assert!(text.contains("1.602176634e-19 J"), "{detail}: {text}");
        assert!(!text.contains("0.000000000000000"), "{detail}: {text}");
    }
}
