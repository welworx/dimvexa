// SPDX-License-Identifier: MIT OR Apache-2.0
//! Reading a [`Ratio`] from text.

#[cfg(doc)]
use core::fmt;
use core::str::FromStr;

use super::{Ratio, overflow, pow10};
use crate::error::{Error, Result};

impl Ratio {
    /// Reads the text written by [`to_fraction_string`](Self::to_fraction_string) and
    /// [`Display`](fmt::Display): a coefficient (`3`, `1/2`, `-7/3`, or a decimal such as
    /// `1.5`) optionally followed by `10^k` and `pi` or `pi^m`, separated by spaces, for
    /// example `1/180 pi`, `1602176634 10^-28`, `-pi`. A coefficient of 1 may be left out
    /// when a factor follows.
    ///
    /// This is the notation of the unit tables and of exact results; it is not accepted as a
    /// value in a quantity (`2 pi rad` is not valid input).
    ///
    /// # Errors
    ///
    /// [`Error::InvalidNumber`] for any other text, [`Error::DivisionByZero`] for a zero
    /// denominator.
    ///
    /// # Examples
    ///
    /// ```
    /// use dimvexa_core::Ratio;
    /// let deg = Ratio::parse_symbolic("1/180 pi")?;
    /// assert_eq!((deg.num(), deg.den(), deg.ten_exp(), deg.pi_exp()), (1, 180, 0, 1));
    /// assert_eq!(Ratio::parse_symbolic("pi")?, Ratio::PI);
    /// assert_eq!(Ratio::parse_symbolic("3/4")?, Ratio::new(3, 4)?);
    /// assert_eq!(Ratio::parse_symbolic(&deg.to_string())?, deg);
    /// # Ok::<(), dimvexa_core::Error>(())
    /// ```
    pub fn parse_symbolic(s: &str) -> Result<Self> {
        let bad = || Error::InvalidNumber {
            input: s.to_string(),
        };
        let mut tokens: Vec<&str> = s.split_whitespace().collect();
        let first = *tokens.first().ok_or_else(bad)?;
        let (sign, unsigned) = first
            .strip_prefix('-')
            .map_or((1_i128, first), |rest| (-1_i128, rest));
        let starts_factor = |t: &str| t == "pi" || t.starts_with("pi^") || t.starts_with("10^");
        let coef = if starts_factor(unsigned) {
            // the coefficient is left out: the first token is already a factor
            if let Some(slot) = tokens.first_mut() {
                *slot = unsigned;
            }
            Self::from_int(sign)
        } else {
            tokens = tokens.iter().skip(1).copied().collect();
            first.parse::<Self>()?
        };
        let (mut ten, mut pi) = (None, None);
        for t in tokens {
            if let Some(k) = t.strip_prefix("10^") {
                if ten.replace(k.parse::<i32>().map_err(|_| bad())?).is_some() {
                    return Err(bad());
                }
            } else if t == "pi" || t.starts_with("pi^") {
                let m = t.strip_prefix("pi^").map_or(Ok(1), str::parse::<i32>);
                if pi.replace(m.map_err(|_| bad())?).is_some() {
                    return Err(bad());
                }
            } else {
                return Err(bad());
            }
        }
        // the coefficient may carry a power of ten of its own (`6.62607015e-34`, ADR-028): add
        let ten_total = coef.ten.checked_add(ten.unwrap_or(0)).ok_or_else(bad)?;
        let pi_total = coef.pi.checked_add(pi.unwrap_or(0)).ok_or_else(bad)?;
        Ok(coef.with_exponents(ten_total, pi_total))
    }

    /// Reads a decimal number from the start of `s` and returns it with the unread rest.
    ///
    /// Accepted syntax: optional sign, digits with an optional fraction, optional exponent
    /// (`1.5e3`). Whitespace is not skipped.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidNumber`] if `s` does not start with a number,
    /// [`Error::Overflow`] if the value does not fit.
    ///
    /// # Examples
    ///
    /// ```
    /// use dimvexa_core::Ratio;
    /// let (v, rest) = Ratio::parse_prefix("1.1 kW")?;
    /// assert_eq!(v, Ratio::new(11, 10)?);
    /// assert_eq!(rest, " kW");
    /// # Ok::<(), dimvexa_core::Error>(())
    /// ```
    pub fn parse_prefix(s: &str) -> Result<(Self, &str)> {
        let len = scan_decimal(s);
        let (head, rest) = s
            .split_at_checked(len)
            .ok_or_else(|| Error::InvalidNumber {
                input: s.to_string(),
            })?;
        if head.is_empty() {
            return Err(Error::InvalidNumber {
                input: s.to_string(),
            });
        }
        Ok((parse_decimal(head)?, rest))
    }
}

/// Length in bytes of the decimal literal at the start of `s` (0 if none).
fn scan_decimal(s: &str) -> usize {
    let b = s.as_bytes();
    let at = |i: usize| b.get(i).copied();
    let mut i = 0_usize;
    let adv = |i: usize| i.saturating_add(1);
    if matches!(at(i), Some(b'+' | b'-')) {
        i = adv(i);
    }
    let int_start = i;
    while at(i).is_some_and(|c| c.is_ascii_digit()) {
        i = adv(i);
    }
    let mut digits = i.saturating_sub(int_start);
    if at(i) == Some(b'.') && at(adv(i)).is_some_and(|c| c.is_ascii_digit()) {
        i = adv(i);
        let frac_start = i;
        while at(i).is_some_and(|c| c.is_ascii_digit()) {
            i = adv(i);
        }
        digits = digits.saturating_add(i.saturating_sub(frac_start));
    }
    if digits == 0 {
        return 0;
    }
    if matches!(at(i), Some(b'e' | b'E')) {
        let mut j = adv(i);
        if matches!(at(j), Some(b'+' | b'-')) {
            j = adv(j);
        }
        if at(j).is_some_and(|c| c.is_ascii_digit()) {
            while at(j).is_some_and(|c| c.is_ascii_digit()) {
                j = adv(j);
            }
            i = j;
        }
    }
    i
}

fn parse_int(s: &str) -> Result<i128> {
    let bad = || Error::InvalidNumber {
        input: s.to_string(),
    };
    let (neg, digits) = s.strip_prefix('-').map_or_else(
        || (false, s.strip_prefix('+').unwrap_or(s)),
        |rest| (true, rest),
    );
    if digits.is_empty() || !digits.bytes().all(|c| c.is_ascii_digit()) {
        return Err(bad());
    }
    let mut acc: i128 = 0;
    for c in digits.bytes() {
        let d = i128::from(c.saturating_sub(b'0'));
        acc = acc
            .checked_mul(10)
            .and_then(|v| v.checked_add(d))
            .ok_or_else(|| overflow("integer parse"))?;
    }
    if neg {
        acc.checked_neg().ok_or_else(|| overflow("integer parse"))
    } else {
        Ok(acc)
    }
}

fn parse_decimal(s: &str) -> Result<Ratio> {
    let bad = || Error::InvalidNumber {
        input: s.to_string(),
    };
    let lower_split = s.find(['e', 'E']);
    let (mantissa, exp) = match lower_split {
        Some(i) => {
            let (m, e) = s.split_at_checked(i).ok_or_else(bad)?;
            (m, e.get(1..).ok_or_else(bad)?)
        }
        None => (s, "0"),
    };
    let exp: i32 = exp
        .strip_prefix('+')
        .unwrap_or(exp)
        .parse()
        .map_err(|_| bad())?;
    let (int_s, frac_s) = match mantissa.split_once('.') {
        Some((i, f)) => (i, f),
        None => (mantissa, ""),
    };
    if !frac_s.bytes().all(|c| c.is_ascii_digit()) {
        return Err(bad());
    }
    let neg = int_s.starts_with('-');
    let joined = format!("{int_s}{frac_s}");
    let mut num = parse_int(&joined)?;
    if neg && num == 0 {
        num = 0;
    }
    let frac_len = i32::try_from(frac_s.len()).map_err(|_| bad())?;
    if exp.unsigned_abs() > MAX_DECIMAL_EXPONENT {
        return Err(overflow("decimal exponent"));
    }
    // The value is `digits * 10^net`. Trailing zeros of the digits move into the exponent first,
    // so `1.0e-38` and `1e-38` are the same number in the same form (and `1.5e38` fits).
    let mut net = exp
        .checked_sub(frac_len)
        .ok_or_else(|| overflow("decimal exponent"))?;
    while num != 0 && num.checked_rem(10) == Some(0) {
        num = num
            .checked_div(10)
            .ok_or_else(|| overflow("decimal exponent"))?;
        net = net
            .checked_add(1)
            .ok_or_else(|| overflow("decimal exponent"))?;
    }
    if num == 0 {
        return Ok(Ratio::ZERO);
    }
    // It goes into the fraction when it fits, so every number that parsed before is stored
    // exactly as before.
    let folded = if net >= 0 {
        pow10(net.unsigned_abs())
            .ok()
            .and_then(|scale| num.checked_mul(scale))
            .map(|n| (n, 1))
    } else {
        pow10(net.unsigned_abs()).ok().map(|d| (num, d))
    };
    if let Some((n, d)) = folded {
        return Ratio::new(n, d);
    }
    // It does not fit beside the digits (`6.62607015e-34` needs a denominator of 10^42): keep the
    // digits as an integer and the power of ten in the exponent field (ADR-028).
    Ok(Ratio::new(num, 1)?.with_exponents(net, 0))
}

/// The largest power of ten a parsed decimal may name when it does not fit the fraction.
const MAX_DECIMAL_EXPONENT: u32 = 10_000;

impl FromStr for Ratio {
    type Err = Error;

    /// Parses `n`, `n/d` (integers) or a decimal such as `-1.25e-3`.
    fn from_str(s: &str) -> Result<Self> {
        if let Some((n, d)) = s.split_once('/') {
            return Self::new(parse_int(n)?, parse_int(d)?);
        }
        if scan_decimal(s) != s.len() {
            return Err(Error::InvalidNumber {
                input: s.to_string(),
            });
        }
        parse_decimal(s)
    }
}
