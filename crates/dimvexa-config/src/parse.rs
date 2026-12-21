// SPDX-License-Identifier: MIT OR Apache-2.0
//! The TOML subset of a config file: section headers, `key = value` lines, comments and strings.

// Private module: `pub` here is crate-visible, and the two visibility lints disagree about it.
#![allow(unreachable_pub)]

/// A section header: `[name]` or `[[name]]`, with the name trimmed.
pub enum Header<'a> {
    Single(&'a str),
    Double(&'a str),
}

/// Reads a header line; `None` if it is not exactly a header (text after it, missing bracket).
pub fn section_header(content: &str) -> Option<Header<'_>> {
    if let Some(inner) = content.strip_prefix("[[") {
        return Some(Header::Double(inner.strip_suffix("]]")?.trim()));
    }
    Some(Header::Single(
        content.strip_prefix('[')?.strip_suffix(']')?.trim(),
    ))
}

/// Splits `key = value` at the first `=` outside a quoted key.
pub fn split_entry(content: &str) -> Option<(&str, &str)> {
    if content.starts_with('"') {
        let (mut escaped, mut close) = (false, None);
        for (i, c) in content.char_indices().skip(1) {
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => {
                    close = Some(i);
                    break;
                }
                _ => {}
            }
        }
        let end = close?.checked_add(1)?;
        let (key, rest) = (content.get(..end)?, content.get(end..)?);
        return Some((key, rest.trim_start().strip_prefix('=')?));
    }
    content.split_once('=')
}

/// Removes a `#` comment that is not inside a quoted string.
pub fn strip_comment(line: &str) -> &str {
    let (mut quoted, mut escaped) = (false, false);
    for (i, c) in line.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            '#' if !quoted => return line.get(..i).unwrap_or(line),
            _ => {}
        }
    }
    line
}

pub fn parse_key(key: &str) -> core::result::Result<String, String> {
    if key.starts_with('"') {
        return parse_string(key);
    }
    let bare = !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'));
    if bare {
        Ok(key.to_string())
    } else {
        Err(format!(
            "'{key}' is not a bare name (letters, digits, '_', '-'); quote it: \"{key}\""
        ))
    }
}

pub fn parse_string(text: &str) -> core::result::Result<String, String> {
    let inner = text
        .strip_prefix('"')
        .and_then(|t| t.strip_suffix('"'))
        .filter(|t| !t.is_empty() || text.len() == 2)
        .ok_or_else(|| format!("expected a quoted string, got '{text}'"))?;
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Err("unescaped quote inside a string".to_string()),
            '\\' => match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some(other) => return Err(format!("unsupported escape '\\{other}'")),
                None => return Err("dangling backslash".to_string()),
            },
            c => out.push(c),
        }
    }
    Ok(out)
}
