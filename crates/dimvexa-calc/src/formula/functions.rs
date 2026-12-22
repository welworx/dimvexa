// SPDX-License-Identifier: MIT OR Apache-2.0
//! The names of the functions the evaluator implements.

/// The functions the evaluator implements (ADR-029), with the number of arguments: `0` means
/// two or more (`min`, `max`).
pub(super) const IMPLEMENTED: [(&str, usize); 30] = [
    ("sqrt", 1),
    ("cbrt", 1),
    ("abs", 1),
    ("hypot", 2),
    ("pow", 2),
    ("floor", 1),
    ("ceil", 1),
    ("round", 1),
    ("min", 0),
    ("max", 0),
    ("ln", 1),
    ("exp", 1),
    ("log10", 1),
    ("lg", 1),
    ("log2", 1),
    ("lb", 1),
    ("log", 2),
    ("sin", 1),
    ("cos", 1),
    ("tan", 1),
    ("asin", 1),
    ("acos", 1),
    ("atan", 1),
    ("atan2", 2),
    ("sinh", 1),
    ("cosh", 1),
    ("tanh", 1),
    ("asinh", 1),
    ("acosh", 1),
    ("atanh", 1),
];

pub(super) fn function_list() -> String {
    let names: Vec<&str> = IMPLEMENTED.iter().map(|(name, _)| *name).collect();
    names.join(", ")
}

pub(super) fn implemented_names() -> Vec<String> {
    IMPLEMENTED
        .iter()
        .map(|(name, _)| (*name).to_owned())
        .collect()
}
