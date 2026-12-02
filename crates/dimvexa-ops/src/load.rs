// SPDX-License-Identifier: MIT OR Apache-2.0
//! Building the registry with configs applied (ADR-009, ADR-014).
//!
//! Nothing here reads a file: the caller passes the text of a config (the CLI reads files, the
//! MCP server gets text from the client) or the name of a shipped one.

use dimvexa::{Error, registry};
use dimvexa_config::Config;

/// A registry with the configs applied, and which configs those were.
#[derive(Debug, Clone)]
pub struct Loaded {
    /// The registry, the names, units and constants in effect (shared with the bindings).
    pub lib: dimvexa_config::Loaded,
    /// `(origin, content hash)` of each config, in the order given. The origin is the file
    /// path, `inline` for text from a client, or `bundled:NAME` for a config that ships with
    /// dimvexa.
    pub configs: Vec<(String, String)>,
}

/// Why a shipped config could not be had.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProfileError {
    /// No shipped config has that name.
    Unknown {
        /// The name asked for.
        name: String,
        /// The names that exist.
        known: Vec<String>,
    },
    /// The shipped config was refused by the library.
    Lib(Error),
}

/// The names of the shipped configs.
#[must_use]
pub fn bundled_names() -> Vec<&'static str> {
    dimvexa_config::BUNDLED.iter().map(|b| b.name).collect()
}

/// The shipped configs by name, each parsed (a shipped config that fails to parse is an error
/// in its place).
#[must_use]
pub fn shipped_configs() -> Vec<(&'static str, Result<Config, Error>)> {
    dimvexa_config::BUNDLED
        .iter()
        .map(|b| (b.name, b.config()))
        .collect()
}

/// Parses config text. A built-in constant cannot be redefined: a user-defined `pi` would change
/// every angle.
///
/// # Errors
///
/// The library's error for a malformed config, or `invalid_definition` for a built-in constant.
///
/// # Examples
///
/// ```
/// let cfg = dimvexa_ops::load::parse_config("[map]\nmt = \"tonne\"\n", "inline")?;
/// assert_eq!(cfg.mappings().len(), 1);
/// # Ok::<(), dimvexa::Error>(())
/// ```
pub fn parse_config(text: &str, origin: &str) -> Result<Config, Error> {
    let config = Config::parse(text, origin)?;
    reject_builtin(&config)?;
    Ok(config)
}

/// A shipped config by name (never a path).
///
/// # Errors
///
/// [`ProfileError::Unknown`] for a name that is not shipped.
///
/// # Examples
///
/// ```
/// assert!(dimvexa_ops::load::bundled_config("us-customary").is_ok());
/// assert!(dimvexa_ops::load::bundled_config("./us-customary.toml").is_err());
/// ```
pub fn bundled_config(name: &str) -> Result<Config, ProfileError> {
    let Some(bundled) = dimvexa_config::bundled(name) else {
        return Err(ProfileError::Unknown {
            name: name.to_string(),
            known: bundled_names().into_iter().map(str::to_string).collect(),
        });
    };
    let config = bundled.config().map_err(ProfileError::Lib)?;
    reject_builtin(&config).map_err(ProfileError::Lib)?;
    Ok(config)
}

fn reject_builtin(config: &Config) -> Result<(), Error> {
    let builtin: Vec<&str> = dimvexa::CONSTANTS.iter().map(|c| c.id).collect();
    dimvexa_config::reject_builtin_constants(config, &builtin)
}

/// A fresh registry with `configs` applied, in order (a later one wins and is warned about).
///
/// # Errors
///
/// The library's error when the table or a config is refused.
///
/// # Examples
///
/// ```
/// let loaded = dimvexa_ops::load::load(&[])?;
/// assert!(loaded.configs.is_empty());
/// # Ok::<(), dimvexa::Error>(())
/// ```
pub fn load(configs: &[Config]) -> Result<Loaded, Error> {
    let reg = registry()?;
    let lib = dimvexa_config::load(reg, configs, dimvexa::CONSTANTS)?;
    let configs = configs
        .iter()
        .map(|c| (c.origin().to_string(), c.hash().to_string()))
        .collect();
    Ok(Loaded { lib, configs })
}
