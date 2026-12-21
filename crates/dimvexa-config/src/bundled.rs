// SPDX-License-Identifier: MIT OR Apache-2.0
//! The configs that ship inside the binary (ADR-014) and the rule for telling a name from a path.

use crate::Config;
use dimvexa_core::Result;

/// A config that ships inside the binary (ADR-014): same format, same checks as a user file.
///
/// # Examples
///
/// ```
/// use dimvexa_config::{bundled, is_path};
/// let us = bundled("us-customary").expect("shipped");
/// let cfg = us.config()?;
/// assert_eq!(cfg.origin(), "bundled:us-customary");
/// assert!(cfg.mappings().iter().any(|m| m.name == "ton" && m.target == "ton_short"));
/// assert!(!is_path("us-customary") && is_path("./us") && is_path("mine.toml"));
/// # Ok::<(), dimvexa_core::Error>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bundled {
    /// The name given to `--config`, for example `us`.
    pub name: &'static str,
    /// The config text, as it is in `crates/dimvexa-config/configs/`.
    pub text: &'static str,
}

impl Bundled {
    /// The parsed config; its origin is `bundled:NAME`.
    ///
    /// # Errors
    ///
    /// [`dimvexa_core::Error::InvalidDefinition`] if the shipped text is malformed (a test keeps this from
    /// happening).
    pub fn config(&self) -> Result<Config> {
        Config::parse(self.text, &format!("bundled:{}", self.name))
    }
}

/// The configs that ship with dimvexa, in listing order.
pub const BUNDLED: &[Bundled] = &[
    Bundled {
        name: "us-customary",
        text: include_str!("../configs/us-customary.toml"),
    },
    Bundled {
        name: "us-survey",
        text: include_str!("../configs/us-survey.toml"),
    },
    Bundled {
        name: "imperial",
        text: include_str!("../configs/imperial.toml"),
    },
    Bundled {
        name: "metric-trade",
        text: include_str!("../configs/metric-trade.toml"),
    },
    Bundled {
        name: "year-julian",
        text: include_str!("../configs/year-julian.toml"),
    },
    Bundled {
        name: "year-civil",
        text: include_str!("../configs/year-civil.toml"),
    },
    Bundled {
        name: "water",
        text: include_str!("../configs/water.toml"),
    },
];

/// The shipped config called `name`, if there is one.
///
/// # Examples
///
/// ```
/// use dimvexa_config::{BUNDLED, bundled};
/// assert!(bundled("imperial").is_some() && bundled("nope").is_none());
/// assert!(BUNDLED.iter().all(|b| bundled(b.name) == Some(b)));
/// ```
#[must_use]
pub fn bundled(name: &str) -> Option<&'static Bundled> {
    BUNDLED.iter().find(|b| b.name == name)
}

/// Whether a `--config` value is a file path.
///
/// A path contains `/` or `\`, or ends in `.toml` in any letter case. Any other value is the
/// name of a shipped config; a local file called `us` is written `./us`.
///
/// # Examples
///
/// ```
/// use dimvexa_config::is_path;
/// assert!(is_path("./us") && is_path("mine.toml") && is_path("dir/mine") && is_path(".toml"));
/// assert!(!is_path("us-customary") && !is_path("metric-trade"));
/// ```
#[must_use]
pub fn is_path(spec: &str) -> bool {
    let bytes = spec.as_bytes();
    spec.contains('/')
        || spec.contains('\\')
        || bytes
            .len()
            .checked_sub(5)
            .and_then(|start| bytes.get(start..))
            .is_some_and(|tail| tail.eq_ignore_ascii_case(b".toml"))
}
