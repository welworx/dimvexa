// SPDX-License-Identifier: MIT OR Apache-2.0
//! The operations behind the dimvexa commands, as library functions with their JSON documents.
//!
//! **Beta.** `convert`, `calc`, `units`, `configs` and `constants` each exist once, here. The
//! command-line front end (`dimvexa-cli`) and the MCP server (`dimvexa-mcp`) parse their own
//! input and print their own text, and call this crate for everything else, so they cannot
//! disagree with each other or with the library (ADR-035). It has no conversion logic of its
//! own: it calls `dimvexa`, `dimvexa-calc` and `dimvexa-config`, and it reads no file.
//!
//! ```
//! use dimvexa_ops::{convert, load};
//! let loaded = load::load(&[])?;
//! let outcome = convert::compute(&loaded, "5", "gal_us", "L", None)?;
//! let json = convert::render_json(&outcome)?;
//! assert!(json.contains("\"schema\":\"dimvexa.convert/3\""));
//! # Ok::<(), dimvexa::Error>(())
//! ```

pub mod calc;
pub mod configs;
pub mod constants;
pub mod convert;
pub mod json;
pub mod load;
pub mod units;
pub mod version;
