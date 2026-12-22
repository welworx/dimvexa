// SPDX-License-Identifier: MIT OR Apache-2.0
//! Checked arithmetic, equality and ordering of [`Ratio`].

use core::cmp::Ordering;

use super::{Ratio, gcd, overflow, unrepresentable};
use crate::error::{Error, Result};
use crate::wide::{mul_wide, mul10};

impl Ratio {
    /// The negation.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] if the numerator is `i128::MIN`.
    pub fn checked_neg(self) -> Result<Self> {
        Ok(Self {
            num: self
                .num
                .checked_neg()
                .ok_or_else(|| overflow("ratio neg"))?,
            ..self
        })
    }

    /// The reciprocal.
    ///
    /// # Errors
    ///
    /// [`Error::DivisionByZero`] for zero.
    pub fn checked_recip(self) -> Result<Self> {
        let err = || overflow("ratio exponent");
        let inv = Self::new(self.den, self.num)?;
        Ok(inv.with_exponents(
            self.ten.checked_neg().ok_or_else(err)?,
            self.pi.checked_neg().ok_or_else(err)?,
        ))
    }

    /// Sum, computed through the least common denominator to keep intermediates small.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] if an intermediate or the result does not fit in `i128`.
    /// [`Error::Unrepresentable`] if both numbers are non-zero and have different powers of pi
    /// (`1 + pi`). Different powers of ten are aligned (ADR-028): exact when the scaled digits
    /// fit, [`Error::Overflow`] when they do not.
    pub fn checked_add(self, rhs: Self) -> Result<Self> {
        let err = || overflow("ratio add");
        if self.is_zero() {
            return Ok(rhs);
        }
        if rhs.is_zero() {
            return Ok(self);
        }
        if self.pi != rhs.pi {
            return Err(unrepresentable("ratio add (different powers of pi)"));
        }
        if self.ten != rhs.ten {
            // First the way that always worked: fold each power of ten into its fraction.
            if let (Ok(x), Ok(y)) = (self.folded(), rhs.folded()) {
                if let Ok(sum) = x.checked_add(y) {
                    return Ok(sum);
                }
            }
            // Otherwise align (ADR-028): `a * 10^k + c * 10^j` with `k > j` is
            // `(a * 10^(k-j) + c) * 10^j`, exact whenever the scaled digits fit and `overflow`
            // when they do not. `6.62607015e-34 + 1e-34` has no folded form but this works.
            let (hi, lo) = if self.ten > rhs.ten {
                (self, rhs)
            } else {
                (rhs, self)
            };
            let diff = u32::try_from(i64::from(hi.ten).saturating_sub(i64::from(lo.ten)))
                .map_err(|_| err())?;
            let scaled = Self::plain(hi.num, hi.den)
                .times_ten_to(diff)?
                .with_exponents(lo.ten, hi.pi);
            return scaled.checked_add(lo);
        }
        let g = i128::try_from(gcd(self.den.unsigned_abs(), rhs.den.unsigned_abs()))
            .map_err(|_| err())?;
        let b = self.den.checked_div(g).ok_or_else(err)?;
        let d = rhs.den.checked_div(g).ok_or_else(err)?;
        let n = self
            .num
            .checked_mul(d)
            .and_then(|x| rhs.num.checked_mul(b).and_then(|y| x.checked_add(y)))
            .ok_or_else(err)?;
        let den = self.den.checked_mul(d).ok_or_else(err)?;
        Ok(Self::new(n, den)?.with_exponents(self.ten, self.pi))
    }

    /// Difference.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] if an intermediate or the result does not fit in `i128`.
    /// [`Error::Unrepresentable`] if both numbers are non-zero and have different powers of pi.
    pub fn checked_sub(self, rhs: Self) -> Result<Self> {
        let neg = rhs.checked_neg().map_err(|_| overflow("ratio sub"))?;
        self.checked_add(neg).map_err(|e| match e {
            Error::Unrepresentable { .. } => unrepresentable("ratio sub (different exponents)"),
            _ => overflow("ratio sub"),
        })
    }

    /// Product, cross-reducing before multiplying.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] if the result does not fit in `i128` even with the factors of 10
    /// moved into the exponent.
    pub fn checked_mul(self, rhs: Self) -> Result<Self> {
        match self.mul_fraction(rhs) {
            // A factor of 10 in a fraction (`2e29`, or `10^-20` written out) may be all that
            // overflows the product while the value fits: move such factors into the exponent
            // and multiply again (exact). Without this the result of a product of several
            // numbers would depend on the order they are multiplied in (ADR-028).
            Err(Error::Overflow { .. }) => self.strip_tens()?.mul_fraction(rhs.strip_tens()?),
            other => other,
        }
    }

    /// Compares `|hi|` with `|lo|` for `hi.ten > lo.ten`: `a/b * 10^k` against `c/d * 10^j` is
    /// `a*d*10^(k-j)` against `c*b`, in 256 bits. A left side that outgrows 256 bits is larger
    /// than any right side, so no exponent can make the comparison overflow.
    fn compare_aligned(hi: Self, lo: Self) -> Result<Ordering> {
        let right = mul_wide(lo.num.unsigned_abs(), hi.den.unsigned_abs())
            .ok_or_else(|| overflow("ratio compare"))?;
        let Some(mut left) = mul_wide(hi.num.unsigned_abs(), lo.den.unsigned_abs()) else {
            return Ok(Ordering::Greater);
        };
        let mut steps = i64::from(hi.ten).saturating_sub(i64::from(lo.ten));
        while steps > 0 {
            let Some(next) = mul10(left) else {
                return Ok(Ordering::Greater);
            };
            left = next;
            steps = steps.saturating_sub(1);
        }
        Ok(left.cmp(&right))
    }

    pub(super) fn mul_fraction(self, rhs: Self) -> Result<Self> {
        let err = || overflow("ratio mul");
        let g1 = i128::try_from(gcd(self.num.unsigned_abs(), rhs.den.unsigned_abs()))
            .map_err(|_| err())?;
        let g2 = i128::try_from(gcd(rhs.num.unsigned_abs(), self.den.unsigned_abs()))
            .map_err(|_| err())?;
        let n1 = self.num.checked_div(g1).ok_or_else(err)?;
        let d2 = rhs.den.checked_div(g1).ok_or_else(err)?;
        let n2 = rhs.num.checked_div(g2).ok_or_else(err)?;
        let d1 = self.den.checked_div(g2).ok_or_else(err)?;
        let n = n1.checked_mul(n2).ok_or_else(err)?;
        let d = d1.checked_mul(d2).ok_or_else(err)?;
        let ten = self.ten.checked_add(rhs.ten).ok_or_else(err)?;
        let pi = self.pi.checked_add(rhs.pi).ok_or_else(err)?;
        // Already canonical, so no second gcd: both operands are reduced, g1 and g2 removed
        // the only possible common factors (n1/d2 and n2/d1 are coprime by construction,
        // n1/d1 and n2/d2 by the operands' own invariant), both denominators are positive,
        // and a zero operand gives 0/1 (its gcd with the other denominator is that
        // denominator). A zero product drops the exponents.
        Ok(Self {
            num: n,
            den: d,
            ten,
            pi,
        }
        .with_exponents(ten, pi))
    }

    /// Quotient.
    ///
    /// # Errors
    ///
    /// [`Error::DivisionByZero`] if `rhs` is zero, [`Error::Overflow`] on overflow.
    pub fn checked_div(self, rhs: Self) -> Result<Self> {
        self.checked_mul(rhs.checked_recip()?)
    }

    /// Integer power by repeated squaring. Negative exponents invert first. The exponents of
    /// ten and pi are multiplied by `exp`.
    ///
    /// # Errors
    ///
    /// [`Error::DivisionByZero`] for `0` to a negative power, [`Error::Overflow`] on overflow.
    pub fn checked_pow(self, exp: i32) -> Result<Self> {
        let mut base = if exp < 0 { self.checked_recip()? } else { self };
        let mut e = exp.unsigned_abs();
        let mut acc = Self::ONE;
        while e > 0 {
            if e & 1 == 1 {
                acc = acc.checked_mul(base)?;
            }
            e >>= 1;
            if e > 0 {
                base = base.checked_mul(base)?;
            }
        }
        Ok(acc)
    }

    /// Equality of the values, which `==` (a comparison of the stored representation) is not:
    /// `1602176634 * 10^-28` and `801088317/5000000000000000000000000000` are the same number.
    /// The powers of ten are multiplied into the fractions when they fit and the results are
    /// compared; the exponent of pi must match.
    ///
    /// # Errors
    ///
    /// None in practice: the comparison is exact and uses 256-bit products, so no finite value
    /// fails. The `Result` is kept so the signature stays stable.
    ///
    /// # Examples
    ///
    /// ```
    /// use dimvexa_core::Ratio;
    /// let ev = Ratio::new(1_602_176_634, 1)?.with_exponents(-28, 0);
    /// let plain = Ratio::new(801_088_317, 5_000_000_000_000_000_000_000_000_000)?;
    /// assert_ne!(ev, plain);
    /// assert!(ev.checked_eq(plain)?);
    /// # Ok::<(), dimvexa_core::Error>(())
    /// ```
    pub fn checked_eq(self, rhs: Self) -> Result<bool> {
        if self == rhs {
            return Ok(true);
        }
        // Zero is stored canonically, so a zero here differs from the other number. Pi is
        // transcendental, so numbers with different powers of pi are never equal.
        if self.signum() != rhs.signum() || self.pi != rhs.pi {
            return Ok(false);
        }
        // `a/b * 10^k == c/d * 10^j` with `k >= j` holds iff `a*d * 10^(k-j) == c*b`. Both
        // sides are computed in 256 bits, so nothing is folded and nothing overflows: a left
        // side that outgrows 256 bits is larger than any right side.
        let (hi, lo) = if self.ten >= rhs.ten {
            (self, rhs)
        } else {
            (rhs, self)
        };
        let Some(mut left) = mul_wide(hi.num.unsigned_abs(), lo.den.unsigned_abs()) else {
            return Ok(false);
        };
        let Some(right) = mul_wide(lo.num.unsigned_abs(), hi.den.unsigned_abs()) else {
            return Ok(false);
        };
        let mut steps = i64::from(hi.ten).saturating_sub(i64::from(lo.ten));
        while steps > 0 {
            let Some(next) = mul10(left) else {
                return Ok(false);
            };
            left = next;
            steps = steps.saturating_sub(1);
        }
        Ok(left == right)
    }

    /// Exact comparison.
    ///
    /// # Errors
    ///
    /// [`Error::Unrepresentable`] if two non-zero numbers have different powers of pi (they are
    /// never compared approximately). Powers of ten are aligned in 256 bits, like
    /// [`checked_eq`](Self::checked_eq). The cross products are formed in 256 bits, so ordinary
    /// fractions never overflow.
    pub fn checked_cmp(self, rhs: Self) -> Result<Ordering> {
        if self.pi != rhs.pi {
            if self.is_zero() || rhs.is_zero() {
                return Ok(self.signum().cmp(&rhs.signum()));
            }
            return Err(unrepresentable("ratio compare (different powers of pi)"));
        }
        let by_sign = self.signum().cmp(&rhs.signum());
        if by_sign != Ordering::Equal || self.is_zero() {
            return Ok(by_sign);
        }
        if self.ten != rhs.ten {
            let self_is_hi = self.ten > rhs.ten;
            let magnitude = if self_is_hi {
                Self::compare_aligned(self, rhs)?
            } else {
                Self::compare_aligned(rhs, self)?.reverse()
            };
            // `magnitude` compares |self| with |rhs|; negative numbers reverse it
            return Ok(if self.signum() < 0 {
                magnitude.reverse()
            } else {
                magnitude
            });
        }
        // Same sign, same exponents: compare `|a|*d` with `|c|*b` in 256 bits.
        let l = mul_wide(self.num.unsigned_abs(), rhs.den.unsigned_abs())
            .ok_or_else(|| overflow("ratio compare"))?;
        let r = mul_wide(rhs.num.unsigned_abs(), self.den.unsigned_abs())
            .ok_or_else(|| overflow("ratio compare"))?;
        let magnitude = l.cmp(&r);
        Ok(if self.signum() < 0 {
            magnitude.reverse()
        } else {
            magnitude
        })
    }
}
