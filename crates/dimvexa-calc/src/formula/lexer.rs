// SPDX-License-Identifier: MIT OR Apache-2.0
//! Turning the text of an equation into tokens.

use dimvexa_core::Result;

use super::{MAX_EQUATION_CHARS, next, parse_error};

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Tok {
    /// A number without a unit.
    Num(String),
    /// A number and the unit written after it: `("998", "kg/m3")`.
    Qty(String, String),
    Id(String),
    Op(char),
    /// The multiplication in `2 pi`: no operator was written.
    Implicit,
}

/// The text of `chars[from..to]` (empty if the range is not valid).
fn text(chars: &[char], from: usize, to: usize) -> String {
    chars
        .get(from..to)
        .map(|s| s.iter().collect())
        .unwrap_or_default()
}

/// The end of the number that starts at `i`: digits, a point, and an exponent that has digits.
fn scan_number(chars: &[char], start: usize) -> usize {
    let mut i = start;
    while chars
        .get(i)
        .is_some_and(|d| d.is_ascii_digit() || *d == '.')
    {
        i = next(i);
    }
    if chars.get(i).is_some_and(|e| *e == 'e' || *e == 'E') {
        let mut j = next(i);
        if chars.get(j).is_some_and(|s| *s == '-' || *s == '+') {
            j = next(j);
        }
        if chars.get(j).is_some_and(char::is_ascii_digit) {
            while chars.get(j).is_some_and(char::is_ascii_digit) {
                j = next(j);
            }
            return j;
        }
    }
    i
}

/// A character that can start a unit symbol.
fn starts_unit(c: char) -> bool {
    c.is_alphabetic() || c == '_' || c == '°' || c == '%' || c == '\u{2030}'
}

/// Whether `c` continues a unit symbol or name after `prev`. A digit never follows `%` or
/// `\u{2030}` directly: `10%3` is not the power `%^3` (there is no modulo, and a silent wrong
/// number is worse than an error).
fn continues_unit(prev: Option<char>, c: char) -> bool {
    if c.is_ascii_digit() && matches!(prev, Some('%' | '\u{2030}')) {
        return false;
    }
    c.is_alphanumeric() || starts_unit(c)
}

/// Whether `.to(` starts at `dot`: the conversion `value.to(UNIT)`.
fn conversion_follows(chars: &[char], dot: usize) -> bool {
    chars.get(dot.saturating_add(1)..dot.saturating_add(4)) == Some(&['t', 'o', '('][..])
}

/// The end of `^(2)` or `^(-1)` that starts at `caret` (the index after the closing
/// parenthesis): a whole-number power written in parentheses.
fn power_in_parentheses(chars: &[char], caret: usize) -> Option<usize> {
    if chars.get(caret) != Some(&'^') || chars.get(next(caret)) != Some(&'(') {
        return None;
    }
    let mut j = next(next(caret));
    if chars.get(j) == Some(&'-') {
        j = next(j);
    }
    let digits = j;
    while chars.get(j).is_some_and(char::is_ascii_digit) {
        j = next(j);
    }
    (j > digits && chars.get(j) == Some(&')')).then(|| next(j))
}

/// A unit text with `^(2)` written as `^2` (the registry reads the second form).
fn plain_powers(unit: &str) -> String {
    let chars: Vec<char> = unit.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        if let Some(end) = power_in_parentheses(&chars, i) {
            out.push('^');
            let inside = i.saturating_add(2)..end.saturating_sub(1);
            out.extend(chars.get(inside).unwrap_or_default());
            i = end;
        } else {
            out.push(c);
            i = next(i);
        }
    }
    out
}

/// The end of the unit that starts at `start`: symbols, digits (`m3`), `^` powers, `.`, and a
/// `*` or `/` only when a unit symbol follows it; parentheses must balance. A space ends it.
fn scan_unit(chars: &[char], start: usize) -> usize {
    let mut j = start;
    let mut depth = 0_usize;
    while let Some(&c) = chars.get(j) {
        let following = chars.get(next(j)).copied();
        let atom = |n: Option<char>| n.is_some_and(|n| starts_unit(n) || n == '(');
        let take = match c {
            c if continues_unit(j.checked_sub(1).and_then(|k| chars.get(k)).copied(), c) => true,
            '(' => {
                depth = next(depth);
                true
            }
            ')' => {
                if depth > 0 {
                    depth = depth.saturating_sub(1);
                    true
                } else {
                    false
                }
            }
            '*' | '/' => atom(following),
            // `20 degC.to(K)`: the dot before `to(` is the conversion, not a product of units
            '.' => following.is_some_and(starts_unit) && !conversion_follows(chars, j),
            '^' => {
                // `m^2`, `m^-1` and `m^(2)`, `m^(-1)`: the power belongs to the unit
                if let Some(end) = power_in_parentheses(chars, j) {
                    j = end;
                    continue;
                }
                following.is_some_and(|n| n.is_ascii_digit() || n == '-')
            }
            '-' => j > start && chars.get(j.saturating_sub(1)) == Some(&'^'),
            _ => false,
        };
        if !take {
            break;
        }
        j = next(j);
    }
    j
}

/// The characters an engineer writes that mean something simpler: tabs, newlines and the
/// no-break space are spaces; `·`, `⋅` and `×` are `*`; `÷` is `/`; the minus sign `−` is `-`;
/// `²`, `³` and `⁻¹` are `^2`, `^3` and `^-1`. (An error position counts the characters after
/// this rewrite.)
pub(super) fn normalise(input: &str) -> Vec<char> {
    // a superscript digit, as its digit
    let superscript = |c: char| match c {
        '⁰' => Some('0'),
        '¹' => Some('1'),
        '²' => Some('2'),
        '³' => Some('3'),
        '⁴' => Some('4'),
        '⁵' => Some('5'),
        '⁶' => Some('6'),
        '⁷' => Some('7'),
        '⁸' => Some('8'),
        '⁹' => Some('9'),
        _ => None,
    };
    let mut out = Vec::new();
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if superscript(c).is_some() || c == '⁻' {
            // a superscript belongs to what stands before it, spaces or not: `2 m ²` is `2 m²`;
            // a run of superscripts (`s⁻²`, `m¹⁰`) is one power
            while out.last() == Some(&' ') {
                out.pop();
            }
            out.push('^');
            let mut current = c;
            loop {
                out.push(superscript(current).unwrap_or('-'));
                match chars.peek().copied() {
                    Some(n) if n == '⁻' || superscript(n).is_some() => {
                        chars.next();
                        current = n;
                    }
                    _ => break,
                }
            }
            continue;
        }
        match c {
            '\t' | '\n' | '\r' | '\u{a0}' | '\u{2009}' | '\u{202f}' => out.push(' '),
            '·' | '⋅' | '×' => out.push('*'),
            '÷' => out.push('/'),
            '−' => out.push('-'),
            c => out.push(c),
        }
    }
    out
}

pub(super) fn lex(input: &str) -> Result<Vec<(usize, Tok)>> {
    if input
        .chars()
        .take(MAX_EQUATION_CHARS.saturating_add(1))
        .count()
        > MAX_EQUATION_CHARS
    {
        return Err(parse_error(input, 0, "the equation is too long"));
    }
    let chars = normalise(input);
    if chars.len() > MAX_EQUATION_CHARS.saturating_mul(3) {
        return Err(parse_error(input, 0, "the equation is too long"));
    }
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        let start = i;
        if c.is_whitespace() {
            i = next(i);
        } else if c.is_ascii_digit()
            || (c == '.' && chars.get(next(i)).is_some_and(char::is_ascii_digit))
        {
            i = scan_number(&chars, i);
            let number = text(&chars, start, i);
            let mut after = i;
            while chars.get(after).is_some_and(|s| *s == ' ') {
                after = next(after);
            }
            // `2 pi` is 2 times the constant, not a quantity of the unit `pi`
            let mut word_end = after;
            while chars
                .get(word_end)
                .is_some_and(|d| d.is_alphanumeric() || *d == '_')
            {
                word_end = next(word_end);
            }
            if text(&chars, after, word_end) == "pi" {
                out.push((start, Tok::Num(number)));
                out.push((after, Tok::Implicit));
                out.push((after, Tok::Id("pi".to_owned())));
                i = word_end;
                continue;
            }
            // a unit starts with a symbol, or with a parenthesis that opens on one: `998 (kg/m3)`
            let opens_unit = chars.get(after) == Some(&'(')
                && chars.get(next(after)).copied().is_some_and(starts_unit);
            // a reciprocal unit: `5 1/s`, `60 1/min`
            let reciprocal = chars.get(after) == Some(&'1') && {
                let mut j = next(after);
                while chars.get(j) == Some(&' ') {
                    j = next(j);
                }
                let slash = chars.get(j) == Some(&'/');
                j = next(j);
                while chars.get(j) == Some(&' ') {
                    j = next(j);
                }
                slash
                    && chars
                        .get(j)
                        .copied()
                        .is_some_and(|c| starts_unit(c) || c == '(')
            };
            if chars.get(after).copied().is_some_and(starts_unit) || opens_unit || reciprocal {
                let end = scan_unit(&chars, after);
                out.push((
                    start,
                    Tok::Qty(number, plain_powers(&text(&chars, after, end))),
                ));
                i = end;
            } else {
                out.push((start, Tok::Num(number)));
            }
        } else if starts_unit(c) {
            while let Some(&d) = chars.get(i) {
                let prev = chars.get(i.saturating_sub(1)).copied();
                if !continues_unit(prev, d) {
                    break;
                }
                i = next(i);
            }
            out.push((start, Tok::Id(text(&chars, start, i))));
        } else if "+-*/^(),.".contains(c) {
            out.push((start, Tok::Op(c)));
            i = next(i);
        } else {
            return Err(parse_error(input, start, "unexpected character"));
        }
    }
    Ok(out)
}

/// Whether the token ends an operand (a number, a name, a quantity or a closing parenthesis).
const fn ends_operand(t: &Tok) -> bool {
    matches!(t, Tok::Num(_) | Tok::Qty(..) | Tok::Id(_) | Tok::Op(')'))
}

/// A term made only of plain numbers and `pi` followed by `/ N unit` has the unit as a whole:
/// `1 / 2 kg` is `0.5 kg`, `5 * 1 / 2 s` is `2.5 s`, `(2 / 3) / 4 s` and `1 / -2 s` too, written
/// as `((...) / N) * 1 unit`. Anywhere else (`10 m / 2 s`, `x / 2 s`, `sin(1) / 2 s`) a unit
/// belongs to its own number and divides. `true` when `out` was rewritten.
pub(super) fn number_over_quantity(
    out: &mut Vec<(usize, Tok)>,
    (number, unit): (&String, &String),
    at: usize,
) -> bool {
    // `/ N unit` or `/ -N unit`
    let negative = matches!(out.last(), Some((_, Tok::Op('-'))))
        && out
            .len()
            .checked_sub(2)
            .and_then(|i| out.get(i))
            .is_some_and(|(_, t)| *t == Tok::Op('/'));
    let slash = if negative {
        out.len().checked_sub(1)
    } else {
        Some(out.len())
    };
    let Some(slash) = slash else {
        return false;
    };
    let before = slash.checked_sub(1).and_then(|i| out.get(i));
    if !matches!(before, Some((_, Tok::Op('/')))) {
        return false;
    }
    // the start of the term: after the last `(`, `,` or binary `+`/`-` outside parentheses
    let mut start = 0;
    let mut depth = 0_usize;
    for (i, (_, t)) in out.iter().enumerate().take(slash).rev() {
        match t {
            Tok::Op(')') => depth = depth.saturating_add(1),
            Tok::Op('(' | ',') if depth == 0 => {
                start = next(i);
                break;
            }
            Tok::Op('(') => depth = depth.saturating_sub(1),
            Tok::Op('+' | '-') if depth == 0 => {
                let operand = i
                    .checked_sub(1)
                    .and_then(|j| out.get(j))
                    .is_some_and(|(_, p)| ends_operand(p));
                if operand {
                    start = next(i);
                    break;
                }
            }
            _ => {}
        }
    }
    let plain = out.get(start..slash).is_some_and(|term| {
        !term.is_empty()
            && term.iter().all(|(_, t)| match t {
                Tok::Num(_) | Tok::Implicit => true,
                Tok::Id(name) => name == "pi",
                Tok::Op(c) => "*/^+-()".contains(*c),
                Tok::Qty(..) => false,
            })
    });
    if !plain {
        return false;
    }
    let minus = negative.then(|| out.pop()).flatten();
    out.insert(start, (at, Tok::Op('(')));
    if let Some((_, sign)) = minus {
        out.push((at, sign));
    }
    for t in [
        Tok::Num(number.clone()),
        Tok::Op(')'),
        Tok::Op('*'),
        Tok::Qty("1".to_owned(), unit.clone()),
    ] {
        out.push((at, t));
    }
    true
}
