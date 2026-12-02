// SPDX-License-Identifier: MIT OR Apache-2.0
//! Reading config files and building the registry that applies them.
// Private module: `pub` here is crate-visible, and the two visibility lints disagree about it.
#![allow(unreachable_pub)]

use dimvexa::Error;
use dimvexa_config::Config;
use dimvexa_ops::json::json_error;
use dimvexa_ops::load::ProfileError;
use std::io::Write;

pub use dimvexa_ops::load::Loaded;

/// Why the registry could not be built.
pub enum LoadError {
    /// A config file could not be read (a usage problem).
    Io(String),
    /// The table or a config was refused by the library.
    Lib(Error),
}

/// The largest config file we read: a config is a handful of lines, so anything bigger is
/// a mistake (or a device such as `/dev/zero`), not a config.
pub const MAX_CONFIG_BYTES: u64 = 1 << 20;

/// Reads a config file: a regular file of at most [`MAX_CONFIG_BYTES`], valid UTF-8.
pub fn read_config(file: &str) -> Result<String, LoadError> {
    use std::io::Read as _;
    let fail = |why: String| LoadError::Io(format!("cannot read config '{file}': {why}"));
    let meta = std::fs::metadata(file).map_err(|e| fail(e.to_string()))?;
    if !meta.is_file() {
        return Err(fail("not a regular file".to_string()));
    }
    let mut text = String::new();
    std::fs::File::open(file)
        .map_err(|e| fail(e.to_string()))?
        .take(MAX_CONFIG_BYTES.saturating_add(1))
        .read_to_string(&mut text)
        .map_err(|e| fail(e.to_string()))?;
    if u64::try_from(text.len()).map_or(true, |n| n > MAX_CONFIG_BYTES) {
        return Err(fail(format!("larger than {MAX_CONFIG_BYTES} bytes")));
    }
    Ok(text)
}

/// Reads one `--config` value: a shipped config by name, or a file by path (ADR-014). A bare
/// word is always a shipped name; a file called `us` is written `./us`.
pub fn read_spec(spec: &str) -> Result<Config, LoadError> {
    if dimvexa_config::is_path(spec) {
        let text = read_config(spec)?;
        return dimvexa_ops::load::parse_config(&text, spec).map_err(LoadError::Lib);
    }
    dimvexa_ops::load::bundled_config(spec).map_err(|e| match e {
        ProfileError::Lib(e) => LoadError::Lib(e),
        _ => LoadError::Io(format!(
            "no config named '{spec}'; shipped configs: {} (a file needs a path, for example ./{spec} or {spec}.toml)",
            bundled_names()
        )),
    })
}

pub fn bundled_names() -> String {
    dimvexa_ops::load::bundled_names().join(", ")
}

pub fn load(config_specs: &[String]) -> Result<Loaded, LoadError> {
    let mut parsed = Vec::new();
    for spec in config_specs {
        parsed.push(read_spec(spec)?);
    }
    dimvexa_ops::load::load(&parsed).map_err(LoadError::Lib)
}

/// Prints one `warning:` line per entry a later config replaced from an earlier one, on stderr
/// (replacing is allowed, never silent).
pub fn print_warnings(loaded: &Loaded, err: &mut dyn Write) {
    for w in &loaded.lib.warnings {
        let _ = writeln!(err, "warning: {w}");
    }
}

/// Prints a load failure for `schema` and returns the exit code.
pub fn report_load_error(
    e: &LoadError,
    json: bool,
    schema: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let (code, message, status) = match e {
        LoadError::Io(m) => ("usage", m.clone(), 2),
        LoadError::Lib(e) => (e.code(), e.to_string(), 1),
    };
    if json {
        let _ = writeln!(out, "{}", json_error(schema, code, &message, &[], &[]));
    } else {
        let _ = writeln!(err, "error[{code}]: {message}");
    }
    status
}
