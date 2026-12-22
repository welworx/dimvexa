// SPDX-License-Identifier: MIT OR Apache-2.0
//! Exact rational numbers over checked `i128` (ADR-004).

mod arith;
mod exponent;
mod float;
mod format;
mod parse;
#[cfg(test)]
mod tests;

use crate::error::{Error, Result};

const fn overflow(operation: &'static str) -> Error {
    Error::Overflow { operation }
}

const fn unrepresentable(operation: &'static str) -> Error {
    Error::Unrepresentable { operation }
}

/// Greatest common divisor by Euclid's algorithm. `gcd(0, 0) == 0`.
///
/// Stein's binary algorithm was tried and measured 30 to 40 percent slower on `u128` in M0
/// (see docs/benchmarks/history/M0.md), so the simple algorithm stays (plan section 6.2).
const fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let t = match a.checked_rem(b) {
            Some(t) => t,
            None => 0,
        };
        a = b;
        b = t;
    }
    a
}

/// An exact number `num/den * 10^k * pi^m` with `i128` numerator and denominator and small
/// integer exponents `k` and `m` (ADR-018).
///
/// Invariants, enforced by every constructor and operation: the denominator is positive,
/// the fraction is fully reduced, and zero is stored as `0/1` with both exponents 0. A number
/// built with [`Ratio::new`], parsed from a decimal or computed from such numbers without pi
/// has both exponents 0 and is an ordinary fraction. Multiplication, division and powers add
/// and scale the exponents, so a power of ten or of pi never enters the numerator or the
/// denominator and cannot overflow them.
///
/// Addition, subtraction and ordering of two non-zero numbers with different exponents are
/// refused with [`Error::Unrepresentable`]: they would need a value that cannot be written
/// exactly (`1 + pi`), and the library never approximates. That is not an overflow, which is
/// reserved for the bounds of the integers. Equality (`==`) compares the stored
/// representation, so `5` and `1/2 * 10^1` are different to `==` although they are the same
/// number ([`checked_eq`](Self::checked_eq) compares values); the exponents only come from
/// tables, from pi, or from products of such numbers.
///
/// All arithmetic is checked. Overflow is reported as [`Error::Overflow`] and never wraps
/// (see ADR-004 for the measured consequences).
///
/// # Examples
///
/// ```
/// use dimvexa_core::Ratio;
///
/// let a = Ratio::new(1, 3)?;
/// let b = Ratio::new(1, 6)?;
/// assert_eq!(a.checked_add(b)?, Ratio::new(1, 2)?);
/// assert_eq!("0.1".parse::<Ratio>()?.to_string(), "1/10");
/// assert_eq!(Ratio::new(2, -4)?.to_string(), "-1/2");
/// # Ok::<(), dimvexa_core::Error>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Ratio {
    num: i128,
    den: i128,
    ten: i32,
    pi: i32,
}

impl Ratio {
    /// The rational number 0.
    pub const ZERO: Self = Self::plain(0, 1);
    /// The rational number 1.
    pub const ONE: Self = Self::plain(1, 1);
    /// The number pi, exactly (`1 * pi^1`).
    pub const PI: Self = Self {
        num: 1,
        den: 1,
        ten: 0,
        pi: 1,
    };

    /// A number with both exponents 0; the arguments must already be canonical.
    const fn plain(num: i128, den: i128) -> Self {
        Self {
            num,
            den,
            ten: 0,
            pi: 0,
        }
    }

    /// Builds `num / den` in canonical form.
    ///
    /// # Errors
    ///
    /// [`Error::DivisionByZero`] if `den` is zero, [`Error::Overflow`] if normalising the sign
    /// overflows (only possible with `i128::MIN`).
    pub fn new(num: i128, den: i128) -> Result<Self> {
        if den == 0 {
            return Err(Error::DivisionByZero);
        }
        let (n, d) = if den < 0 {
            (
                num.checked_neg().ok_or_else(|| overflow("ratio sign"))?,
                den.checked_neg().ok_or_else(|| overflow("ratio sign"))?,
            )
        } else {
            (num, den)
        };
        let g = gcd(n.unsigned_abs(), d.unsigned_abs());
        let g = i128::try_from(g).map_err(|_| overflow("ratio reduce"))?;
        let n = n.checked_div(g).ok_or_else(|| overflow("ratio reduce"))?;
        let d = d.checked_div(g).ok_or_else(|| overflow("ratio reduce"))?;
        Ok(Self::plain(n, d))
    }

    /// Builds the integer `n` as a rational.
    #[must_use]
    pub const fn from_int(n: i128) -> Self {
        Self::plain(n, 1)
    }

    /// This number with its exponents set to `10^ten * pi^pi` (replacing the current ones).
    /// Zero stays `0` with both exponents 0.
    ///
    /// # Examples
    ///
    /// ```
    /// use dimvexa_core::Ratio;
    /// // 1 deg in rad: pi / 180
    /// let deg = Ratio::new(1, 180)?.with_exponents(0, 1);
    /// assert_eq!(deg.to_string(), "1/180 pi");
    /// assert_eq!(deg.checked_mul(Ratio::from_int(180))?, Ratio::PI);
    /// # Ok::<(), dimvexa_core::Error>(())
    /// ```
    #[must_use]
    pub const fn with_exponents(self, ten: i32, pi: i32) -> Self {
        if self.num == 0 {
            Self::ZERO
        } else {
            Self { ten, pi, ..self }
        }
    }

    /// The numerator of the coefficient `num/den` (carries the sign). The exponents are not
    /// included: see [`ten_exp`](Self::ten_exp) and [`pi_exp`](Self::pi_exp).
    #[must_use]
    pub const fn num(self) -> i128 {
        self.num
    }

    /// The denominator of the coefficient (always positive).
    #[must_use]
    pub const fn den(self) -> i128 {
        self.den
    }

    /// The exponent `k` of `10^k`.
    #[must_use]
    pub const fn ten_exp(self) -> i32 {
        self.ten
    }

    /// The exponent `m` of `pi^m`.
    #[must_use]
    pub const fn pi_exp(self) -> i32 {
        self.pi
    }

    /// True if either exponent is not 0, so the value is not just the fraction `num/den`.
    #[must_use]
    pub const fn has_exponents(self) -> bool {
        self.ten != 0 || self.pi != 0
    }

    /// True for zero.
    #[must_use]
    pub const fn is_zero(self) -> bool {
        self.num == 0
    }

    /// True if the value is a mathematical integer, whatever its representation: `1/2 * 10^1`
    /// is 5, so it is an integer; `1/3 * 10^1` and `10^-1` are not. A number with a power of pi
    /// is never an integer (zero aside).
    #[must_use]
    pub const fn is_integer(self) -> bool {
        if self.num == 0 {
            return true;
        }
        if self.pi != 0 {
            return false;
        }
        if self.ten >= 0 {
            // `num/den` is reduced, so `den` must divide `10^ten`: only 2s and 5s, no more of
            // each than `ten`.
            let mut d = self.den.unsigned_abs();
            if d == 0 {
                return false;
            }
            let twos = d.trailing_zeros();
            d = match d.checked_shr(twos) {
                Some(v) => v,
                None => return false,
            };
            let mut fives: u32 = 0;
            while let (Some(0), Some(q)) = (d.checked_rem(5), d.checked_div(5)) {
                d = q;
                fives = fives.saturating_add(1);
            }
            let ten = self.ten.unsigned_abs();
            d == 1 && twos <= ten && fives <= ten
        } else {
            // `num / (den * 10^k)` with `num/den` reduced: `den` must be 1 and `10^k` must
            // divide `num`.
            if self.den != 1 {
                return false;
            }
            let mut n = self.num.unsigned_abs();
            let mut k = self.ten.unsigned_abs();
            while k > 0 {
                match (n.checked_rem(10), n.checked_div(10)) {
                    (Some(0), Some(q)) => {
                        n = q;
                        k = k.saturating_sub(1);
                    }
                    _ => return false,
                }
            }
            true
        }
    }

    /// Sign as -1, 0 or 1.
    #[must_use]
    pub const fn signum(self) -> i32 {
        if self.num > 0 {
            1
        } else if self.num < 0 {
            -1
        } else {
            0
        }
    }
}

fn pow10(e: u32) -> Result<i128> {
    10_i128
        .checked_pow(e)
        .ok_or_else(|| overflow("power of ten"))
}

impl From<i64> for Ratio {
    fn from(n: i64) -> Self {
        Self::from_int(i128::from(n))
    }
}
