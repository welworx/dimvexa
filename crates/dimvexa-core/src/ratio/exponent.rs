// SPDX-License-Identifier: MIT OR Apache-2.0
//! Moving powers of ten between the fraction and the exponent.

use super::{Ratio, overflow, pow10};
#[cfg(doc)]
use crate::error::Error;
use crate::error::Result;

impl Ratio {
    /// The same number with the power of ten multiplied into the fraction when the result fits
    /// `i128`, so it reads as `num/den * pi^m`.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] if `10^k` or the product does not fit `i128` fractions.
    pub fn folded(self) -> Result<Self> {
        if self.ten == 0 {
            return Ok(self);
        }
        let k = self.ten.unsigned_abs();
        let p = Self::from_int(pow10(k)?);
        let coef = Self::plain(self.num, self.den);
        // The plain fraction product: `checked_mul` may keep a power of ten in the exponent,
        // which is exactly what folding must not do.
        let coef = if self.ten > 0 {
            coef.mul_fraction(p)?
        } else {
            coef.mul_fraction(Self::new(1, p.num)?)?
        };
        Ok(coef.with_exponents(0, self.pi))
    }

    /// The same number with the factors of 10 of the numerator and of the denominator moved
    /// into the power of ten (`10^30` becomes `1 * 10^30`). Still reduced.
    pub(super) fn strip_tens(self) -> Result<Self> {
        let err = || overflow("ratio exponent");
        if self.num == 0 {
            return Ok(self);
        }
        let (mut num, mut den, mut ten) = (self.num, self.den, self.ten);
        while num.checked_rem(10) == Some(0) {
            num = num.checked_div(10).ok_or_else(err)?;
            ten = ten.checked_add(1).ok_or_else(err)?;
        }
        while den.checked_rem(10) == Some(0) {
            den = den.checked_div(10).ok_or_else(err)?;
            ten = ten.checked_sub(1).ok_or_else(err)?;
        }
        Ok(Self {
            num,
            den,
            ten,
            ..self
        })
    }

    /// A plain fraction times `10^e`, in steps that fit an `i128` and cross-reduce each time,
    /// so `1/10^34 * 10^42` is `10^8` although `10^42` alone does not fit.
    pub(super) fn times_ten_to(self, exp: u32) -> Result<Self> {
        let mut acc = self;
        let mut left = exp;
        while left > 0 {
            let step = left.min(38);
            acc = acc.mul_fraction(Self::from_int(pow10(step)?))?;
            left = left.saturating_sub(step);
        }
        Ok(acc)
    }
}
