// SPDX-License-Identifier: MIT OR Apache-2.0
//! Writing a [`Ratio`] as text: fraction, symbolic and decimal forms.

use core::fmt;
#[cfg(doc)]
use core::str::FromStr;

use super::{Ratio, overflow, unrepresentable};
#[cfg(doc)]
use crate::error::Error;
use crate::error::Result;

impl Ratio {
    /// The exact value as text. Without exponents it is always `numerator/denominator`,
    /// including for integers (`36/1`); with a power of ten or pi after the fraction an integer
    /// coefficient is written without `/1` (`2 pi`, `320435326800` when the power of ten folds). A power of ten is multiplied into the fraction when it
    /// fits, so a result reads as it always did; what remains is written after the fraction:
    /// `1/2 pi`, `pi`, `2 pi`, `1/180 pi^2`, `180 pi^-1`, `1602176634 10^-28`. A coefficient of
    /// 1 is left out when a factor follows, and the denominator 1 is left out beside pi.
    /// [`parse_symbolic`](Self::parse_symbolic) reads the text back.
    #[must_use]
    pub fn to_fraction_string(self) -> String {
        if !self.has_exponents() {
            return format!("{}/{}", self.num, self.den);
        }
        self.folded().unwrap_or(self).symbolic(true)
    }

    /// `coefficient factors` with the coefficient as `n/d`, `n` or omitted when it is 1.
    fn symbolic(self, drop_unit_den: bool) -> String {
        let mut out = String::new();
        let one = self.num == 1 && self.den == 1;
        let minus_one = self.num == -1 && self.den == 1;
        let any_factor = self.has_exponents();
        if minus_one && any_factor {
            out.push('-');
        } else if !(one && any_factor) {
            out.push_str(&self.num.to_string());
            if self.den != 1 || !drop_unit_den {
                out.push('/');
                out.push_str(&self.den.to_string());
            }
        }
        let mut factor = |text: String| {
            if !out.is_empty() && !out.ends_with('-') {
                out.push(' ');
            }
            out.push_str(&text);
        };
        if self.ten != 0 {
            factor(format!("10^{}", self.ten));
        }
        match self.pi {
            0 => {}
            1 => factor("pi".to_string()),
            m => factor(format!("pi^{m}")),
        }
        out
    }

    /// Decimal expansion truncated toward zero after at most `max_fraction_digits` digits.
    /// Trailing zeros are removed. The flag is true if the expansion is exact.
    ///
    /// A power of ten is multiplied in first. A number with a power of pi has no finite
    /// decimal expansion.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] on internal overflow (denominators close to `i128::MAX`) and for a
    /// power of ten that does not fit. [`Error::Unrepresentable`] for any power of pi (an
    /// irrational number has no finite decimal).
    ///
    /// # Examples
    ///
    /// ```
    /// use dimvexa_core::Ratio;
    /// assert_eq!(Ratio::new(99, 8)?.to_decimal(10)?, ("12.375".to_string(), true));
    /// assert_eq!(Ratio::new(-1, 3)?.to_decimal(4)?, ("-0.3333".to_string(), false));
    /// assert!(Ratio::PI.to_decimal(4).is_err());
    /// # Ok::<(), dimvexa_core::Error>(())
    /// ```
    pub fn to_decimal(self, max_fraction_digits: u32) -> Result<(String, bool)> {
        let err = || overflow("ratio to decimal");
        if self.pi != 0 {
            return Err(unrepresentable("ratio to decimal (power of pi)"));
        }
        let this = self.folded().map_err(|_| err())?;
        let negative = this.num < 0;
        let d = this.den.unsigned_abs();
        let n = this.num.unsigned_abs();
        let int_part = n.checked_div(d).ok_or_else(err)?;
        let mut rem = n.checked_rem(d).ok_or_else(err)?;
        let mut out = String::new();
        if negative {
            out.push('-');
        }
        out.push_str(&int_part.to_string());
        let mut frac = String::new();
        let mut count = 0_u32;
        while rem != 0 && count < max_fraction_digits {
            rem = rem.checked_mul(10).ok_or_else(err)?;
            let digit = rem.checked_div(d).ok_or_else(err)?;
            rem = rem.checked_rem(d).ok_or_else(err)?;
            frac.push(
                char::from_digit(u32::try_from(digit).map_err(|_| err())?, 10).ok_or_else(err)?,
            );
            count = count.checked_add(1).ok_or_else(err)?;
        }
        if !frac.is_empty() {
            out.push('.');
            out.push_str(&frac);
        }
        Ok((out, rem == 0))
    }
}

impl fmt::Display for Ratio {
    /// Integers print as `n`, everything else as `n/d`, followed by the factors `10^k` and
    /// `pi` or `pi^m` when there are any (`1/180 pi`). The exponents are printed as stored.
    /// [`FromStr`] reads the forms without exponents back, and
    /// [`Ratio::parse_symbolic`] reads all of them.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.has_exponents() {
            f.write_str(&self.symbolic(true))
        } else if self.den == 1 {
            write!(f, "{}", self.num)
        } else {
            write!(f, "{}/{}", self.num, self.den)
        }
    }
}
