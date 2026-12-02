// SPDX-License-Identifier: MIT OR Apache-2.0
//! An MCP server for dimvexa (ADR-034): exact, cited unit conversion for LLM clients.
//!
//! **Beta.** The server speaks the Model Context Protocol (JSON-RPC 2.0, one message per line)
//! over any reader and writer; `dimvexa mcp` wires it to standard input and output. It has no
//! conversion logic of its own, no dependency outside the workspace, and every tool is
//! read-only: it reads no file, writes none, and keeps nothing between calls. A config the
//! client supplies (`profiles`, `density`, `config`) lives for one call.
//!
//! The first tool is `convert`. Its compact result has the versioned schema
//! `dimvexa.mcp-convert/1` (`docs/schemas/dimvexa.mcp-convert-1.schema.json`).
//!
//! ```
//! let request = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"convert","arguments":{"value":"5","from":"gal_us","to":"L","detail":"result"}}}"#;
//! let reply = dimvexa_mcp::handle_line(request).unwrap_or_default();
//! assert!(reply.contains("18.92705892 L"));
//! ```

mod convert;
mod json;
mod spec;

use json::{Value, quote};
use std::io::{self, BufRead, Read, Write};

/// The newest protocol version the server speaks.
pub const PROTOCOL_VERSION: &str = "2025-06-18";

/// The versions the server answers with the version the client asked for.
const SUPPORTED_VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

/// The longest request line, in bytes. A longer one is refused and skipped.
pub const MAX_LINE_BYTES: usize = 1 << 20;

/// What the server tells the model about itself (the `instructions` of `initialize`).
const INSTRUCTIONS: &str = "Dimvexa converts units with exact, cited factors and refuses to \
guess. Do not do unit arithmetic yourself: call convert. Pass numbers as strings or JSON numbers. \
If a symbol is ambiguous (gal, ton) the error lists candidate ids: ask the user, or choose only \
when their context settles it, and say which you chose. Report every assumption that comes back \
(density, config, measured). Never invent a source. A config you pass applies to that one call.";

const PARSE_ERROR: i32 = -32700;
const INVALID_REQUEST: i32 = -32600;
const METHOD_NOT_FOUND: i32 = -32601;
const INVALID_PARAMS: i32 = -32602;

/// Serves MCP over a reader and a writer until the reader ends.
///
/// One request per line. A line longer than [`MAX_LINE_BYTES`] or not valid UTF-8 is answered
/// with an error and skipped; nothing a client sends makes the server stop.
///
/// # Errors
///
/// An I/O error from the reader or the writer.
pub fn serve<R: BufRead, W: Write>(mut input: R, mut output: W) -> io::Result<()> {
    let mut line: Vec<u8> = Vec::new();
    loop {
        let reply = match read_line(&mut input, &mut line)? {
            Line::End => return Ok(()),
            Line::TooLong => Some(error_reply(
                "null",
                INVALID_REQUEST,
                &format!("request longer than {MAX_LINE_BYTES} bytes"),
            )),
            Line::Text => std::str::from_utf8(&line).map_or_else(
                |_| {
                    Some(error_reply(
                        "null",
                        PARSE_ERROR,
                        "the request is not valid UTF-8",
                    ))
                },
                handle_line,
            ),
        };
        if let Some(reply) = reply {
            output.write_all(reply.as_bytes())?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
    }
}

enum Line {
    End,
    Text,
    TooLong,
}

/// Reads one line into `line` (at most [`MAX_LINE_BYTES`]); skips the rest of a longer one.
fn read_line<R: BufRead>(input: &mut R, line: &mut Vec<u8>) -> io::Result<Line> {
    line.clear();
    let limit = u64::try_from(MAX_LINE_BYTES).unwrap_or(u64::MAX);
    let read = input
        .by_ref()
        .take(limit.saturating_add(1))
        .read_until(b'\n', line)?;
    if read == 0 {
        return Ok(Line::End);
    }
    if line.last() == Some(&b'\n') {
        return Ok(Line::Text);
    }
    if line.len() <= MAX_LINE_BYTES {
        return Ok(Line::Text); // the last line, without a newline
    }
    let mut rest: Vec<u8> = Vec::new();
    loop {
        rest.clear();
        let n = input.by_ref().take(limit).read_until(b'\n', &mut rest)?;
        if n == 0 || rest.last() == Some(&b'\n') {
            return Ok(Line::TooLong);
        }
    }
}

/// Answers one request line: the reply, or `None` for a notification or an empty line.
#[must_use]
pub fn handle_line(line: &str) -> Option<String> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    let request = match json::parse(line) {
        Ok(v) => v,
        Err(e) => {
            return Some(error_reply(
                "null",
                PARSE_ERROR,
                &format!("parse error: {e}"),
            ));
        }
    };
    if request.as_object().is_none() {
        return Some(error_reply(
            "null",
            INVALID_REQUEST,
            "a request is one JSON object (batches are not supported)",
        ));
    }
    let id = match request.get("id") {
        None => None,
        Some(v @ (Value::String(_) | Value::Number(_))) => Some(v.to_json()),
        Some(_) => {
            return Some(error_reply(
                "null",
                INVALID_REQUEST,
                "the id must be a string or a number",
            ));
        }
    };
    let Some(method) = request.get("method").and_then(Value::as_str) else {
        return Some(error_reply(
            id.as_deref().unwrap_or("null"),
            INVALID_REQUEST,
            "a request needs a method",
        ));
    };
    // A notification has no id and gets no answer, whatever it says.
    let id = id?;
    let params = request.get("params");
    Some(match method {
        "initialize" => result_reply(&id, &initialize(params)),
        "ping" => result_reply(&id, "{}"),
        "tools/list" => result_reply(&id, &tools_list()),
        "tools/call" => match tools_call(params) {
            Ok(result) => result_reply(&id, &result),
            Err(message) => error_reply(&id, INVALID_PARAMS, &message),
        },
        other => error_reply(
            &id,
            METHOD_NOT_FOUND,
            &format!("unknown method `{}`", shorten(other)),
        ),
    })
}

fn result_reply(id: &str, result: &str) -> String {
    format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{result}}}")
}

fn error_reply(id: &str, code: i32, message: &str) -> String {
    format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"error\":{{\"code\":{code},\"message\":{}}}}}",
        quote(message)
    )
}

fn shorten(s: &str) -> String {
    let mut out: String = s.chars().take(40).collect();
    if s.chars().count() > 40 {
        out.push_str("...");
    }
    out
}

fn initialize(params: Option<&Value>) -> String {
    let asked = params
        .and_then(|p| p.get("protocolVersion"))
        .and_then(Value::as_str);
    let version = asked
        .filter(|v| SUPPORTED_VERSIONS.contains(v))
        .unwrap_or(PROTOCOL_VERSION);
    format!(
        "{{\"protocolVersion\":{},\"capabilities\":{{\"tools\":{{\"listChanged\":false}}}},\
\"serverInfo\":{{\"name\":\"dimvexa\",\"title\":\"Dimvexa unit conversion\",\"version\":{}}},\
\"instructions\":{}}}",
        quote(version),
        quote(env!("CARGO_PKG_VERSION")),
        quote(INSTRUCTIONS)
    )
}

fn tools_list() -> String {
    let spec = &convert::SPEC;
    format!(
        "{{\"tools\":[{{\"name\":{},\"title\":{},\"description\":{},\"inputSchema\":{},\
\"annotations\":{{\"title\":{},\"readOnlyHint\":true,\"destructiveHint\":false,\
\"idempotentHint\":true,\"openWorldHint\":false}}}}]}}",
        quote(spec.name),
        quote(spec.title),
        quote(&convert::description()),
        spec.input_schema(),
        quote(spec.title)
    )
}

/// A tool call: the `result` object, or the message of an invalid-params error. A conversion
/// that fails is a result with `isError`, not a protocol error: the model can read it and retry.
fn tools_call(params: Option<&Value>) -> Result<String, String> {
    let name = params
        .and_then(|p| p.get("name"))
        .and_then(Value::as_str)
        .ok_or_else(|| "tools/call needs a tool name".to_string())?;
    if name != convert::SPEC.name {
        return Err(format!(
            "unknown tool `{}`; the tools are: {}",
            shorten(name),
            convert::SPEC.name
        ));
    }
    let empty = Value::Object(Vec::new());
    let args = params.and_then(|p| p.get("arguments")).unwrap_or(&empty);
    convert::SPEC.check(args)?;
    let (text, is_error) = convert::run(args);
    Ok(format!(
        "{{\"content\":[{{\"type\":\"text\",\"text\":{}}}],\"isError\":{is_error}}}",
        quote(&text)
    ))
}

/// Reads all of `input` as one request per line and returns the replies, for tests and
/// scripts.
///
/// # Errors
///
/// An I/O error from the reader.
pub fn serve_to_string<R: Read>(input: R) -> io::Result<String> {
    let mut out: Vec<u8> = Vec::new();
    serve(io::BufReader::new(input), &mut out)?;
    Ok(String::from_utf8_lossy(&out).into_owned())
}
