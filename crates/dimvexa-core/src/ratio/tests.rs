// SPDX-License-Identifier: MIT OR Apache-2.0
//! Unit tests of [`Ratio`].

use core::cmp::Ordering;

use super::*;

fn r(n: i128, d: i128) -> Ratio {
    Ratio::new(n, d).unwrap()
}

#[test]
fn canonical_form() {
    assert_eq!(r(2, 4), r(1, 2));
    assert_eq!(r(-2, -4), r(1, 2));
    assert_eq!(r(2, -4), r(-1, 2));
    assert_eq!(r(0, -7), Ratio::ZERO);
    assert_eq!(r(0, 5).den(), 1);
    assert_eq!(Ratio::new(1, 0), Err(Error::DivisionByZero));
    assert!(Ratio::new(i128::MIN, -1).is_err());
}

#[test]
fn arithmetic() {
    assert_eq!(r(1, 3).checked_add(r(1, 6)), Ok(r(1, 2)));
    assert_eq!(r(1, 3).checked_sub(r(1, 3)), Ok(Ratio::ZERO));
    assert_eq!(r(2, 3).checked_mul(r(3, 4)), Ok(r(1, 2)));
    assert_eq!(r(2, 3).checked_div(r(4, 3)), Ok(r(1, 2)));
    assert_eq!(r(2, 3).checked_div(Ratio::ZERO), Err(Error::DivisionByZero));
    assert_eq!(r(2, 3).checked_pow(3), Ok(r(8, 27)));
    assert_eq!(r(2, 3).checked_pow(-2), Ok(r(9, 4)));
    assert_eq!(r(2, 3).checked_pow(0), Ok(Ratio::ONE));
    assert_eq!(Ratio::ZERO.checked_pow(-1), Err(Error::DivisionByZero));
}

#[test]
fn overflow_reports_error() {
    let big = Ratio::from_int(i128::MAX);
    assert!(big.checked_add(Ratio::ONE).is_err());
    assert!(big.checked_mul(Ratio::from_int(2)).is_err());
    // a power of ten stays in the exponent (ADR-028); digits that do not fit still overflow
    assert!(Ratio::from_int(10).checked_pow(39).is_ok());
    assert!(Ratio::from_int(10).checked_pow(38).is_ok());
    assert!(big.checked_pow(2).is_err());
    assert!(Ratio::from_int(7).checked_pow(46).is_err());
    assert!(big.checked_sub(Ratio::from_int(-1)).is_err());
}

#[test]
fn display_and_parse_round_trip() {
    for (n, d) in [(0, 1), (1, 2), (-3, 7), (36, 1), (381, 1250), (5463, 20)] {
        let x = r(n, d);
        assert_eq!(x.to_string().parse::<Ratio>(), Ok(x));
    }
    assert_eq!(r(36, 1).to_fraction_string(), "36/1");
    assert_eq!(r(36, 1).to_string(), "36");
}

#[test]
fn parse_decimals() {
    assert_eq!("0.3048".parse::<Ratio>(), Ok(r(381, 1250)));
    assert_eq!("-1.25e-3".parse::<Ratio>(), Ok(r(-1, 800)));
    assert_eq!("+5".parse::<Ratio>(), Ok(r(5, 1)));
    assert_eq!("1e3".parse::<Ratio>(), Ok(r(1000, 1)));
    assert_eq!("6/4".parse::<Ratio>(), Ok(r(3, 2)));
    assert_eq!("1E2".parse::<Ratio>(), Ok(r(100, 1)));
    assert_eq!(".5".parse::<Ratio>(), Ok(r(1, 2)));
    assert_eq!("-.25".parse::<Ratio>(), Ok(r(-1, 4)));
    for bad in [
        "", "abc", "1.", "1/0x", "--1", "1e", "1 ", "0x10", "1/2/3", "1e99999",
    ] {
        assert!(bad.parse::<Ratio>().is_err(), "{bad:?} should not parse");
    }
    assert_eq!("1/0".parse::<Ratio>(), Err(Error::DivisionByZero));
}

#[test]
fn a_power_of_ten_that_does_not_fit_stays_in_the_exponent() {
    // Planck's constant: 9 digits and 10^-42, which does not fit a denominator (ADR-028).
    let h: Ratio = "6.62607015e-34".parse().unwrap();
    assert_eq!((h.num(), h.den(), h.ten_exp()), (662_607_015, 1, -42));
    assert_eq!(
        h.to_f64().unwrap().to_bits(),
        6.626_070_15e-34_f64.to_bits()
    );
    // numbers that fit are stored as before, with no exponent
    let k: Ratio = "1.5e-3".parse().unwrap();
    assert_eq!((k.num(), k.den(), k.ten_exp()), (3, 2000, 0));
    // sign, zero and a large positive exponent
    let m: Ratio = "-9.1093837015e-31".parse().unwrap();
    assert_eq!((m.num(), m.ten_exp()), (-91_093_837_015, -41));
    assert_eq!(
        m.to_f64().unwrap().to_bits(),
        (-9.109_383_701_5e-31_f64).to_bits()
    );
    assert_eq!("0e-9999".parse::<Ratio>().unwrap(), Ratio::ZERO);
    let big: Ratio = "1.5e300".parse().unwrap();
    assert_eq!(big.to_f64().unwrap().to_bits(), 1.5e300_f64.to_bits());
    // the digits themselves must still fit
    assert!(
        "1234567890123456789012345678901234567890e-5"
            .parse::<Ratio>()
            .is_err()
    );
}

#[test]
fn add_and_compare_align_powers_of_ten() {
    let one = Ratio::ONE;
    let tiny = pi_part(3, 1, -28, 0); // 3e-28
    let sum = one.checked_add(tiny).unwrap();
    assert!(
        sum.checked_eq(r(10_i128.pow(28) + 3, 10_i128.pow(28)))
            .unwrap()
    );
    assert_eq!(sum.checked_sub(tiny).unwrap().checked_eq(one), Ok(true));
    assert_eq!(sum.checked_cmp(one), Ok(Ordering::Greater));
    assert_eq!(one.checked_cmp(sum), Ok(Ordering::Less));
    assert_eq!(tiny.checked_cmp(one), Ok(Ordering::Less));
    // negative numbers reverse the order of the magnitudes
    let (neg_one, neg_tiny) = (one.checked_neg().unwrap(), tiny.checked_neg().unwrap());
    assert_eq!(neg_tiny.checked_cmp(neg_one), Ok(Ordering::Greater));
    assert_eq!(neg_one.checked_cmp(neg_tiny), Ok(Ordering::Less));
    assert_eq!(neg_one.checked_cmp(tiny), Ok(Ordering::Less));
    // Planck's constant plus a smaller number, both kept as digits and an exponent
    let h: Ratio = "6.62607015e-34".parse().unwrap();
    let t: Ratio = "1e-34".parse().unwrap();
    assert!(
        h.checked_add(t)
            .unwrap()
            .checked_eq("7.62607015e-34".parse().unwrap())
            .unwrap()
    );
    assert_eq!(h.checked_cmp(t), Ok(Ordering::Greater));
    assert!(h.checked_sub(h).unwrap().is_zero());
    // an ordering never overflows, however far apart the exponents are...
    let far: Ratio = "1e5000".parse().unwrap();
    assert_eq!(far.checked_cmp(one), Ok(Ordering::Greater));
    assert_eq!(one.checked_cmp(far), Ok(Ordering::Less));
    assert_eq!(
        far.checked_neg().unwrap().checked_cmp(one),
        Ok(Ordering::Less)
    );
    // ...but a sum needs the scaled digits to fit: 10^38 + 1e-30 has 69
    let big = r(10_i128.pow(38), 1);
    assert_eq!(
        big.checked_add(pi_part(1, 1, -30, 0)).unwrap_err().code(),
        "overflow"
    );
    assert_eq!(
        big.checked_cmp(pi_part(1, 1, -30, 0)),
        Ok(Ordering::Greater)
    );
}

/// Sums and orderings of numbers with different powers of ten agree with the same sums and
/// orderings of the folded fractions (which are exact when they fit).
#[test]
fn aligned_sums_and_orderings_match_folded_fractions() {
    let mut x: u64 = 0x5eed_0028_cafe_f00d;
    let mut next = move |bound: u64| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x % bound
    };
    let mut compared = 0_u32;
    for _ in 0..20_000 {
        let make = |next: &mut dyn FnMut(u64) -> u64| {
            let sign = if next(2) == 0 { -1 } else { 1 };
            let num = sign * i128::from(next(1_000_000) + 1);
            let den = i128::from(next(1_000) + 1);
            let ten = i32::try_from(next(41)).unwrap() - 20;
            Ratio::new(num, den).unwrap().with_exponents(ten, 0)
        };
        let (a, b) = (make(&mut next), make(&mut next));
        let (Ok(fa), Ok(fb)) = (a.folded(), b.folded()) else {
            continue;
        };
        assert_eq!(a.checked_cmp(b), fa.checked_cmp(fb), "{a:?} {b:?}");
        if let Ok(want) = fa.checked_add(fb) {
            let got = a
                .checked_add(b)
                .unwrap_or_else(|e| panic!("{a:?} + {b:?}: {e}"));
            assert!(got.checked_eq(want).unwrap(), "{a:?} + {b:?}");
            compared += 1;
        }
    }
    assert!(compared > 10_000, "{compared}");
}

#[test]
fn a_decimal_that_differs_only_in_trailing_zeros_is_the_same_number() {
    for (a, b) in [
        ("1.0e-38", "1e-38"),
        ("1.50e-38", "1.5e-38"),
        ("100e-40", "1e-38"),
        ("6.620000e-34", "6.62e-34"),
        ("1.0e-100", "1e-100"),
    ] {
        let (a, b): (Ratio, Ratio) = (a.parse().unwrap(), b.parse().unwrap());
        assert_eq!(a, b, "{a:?} {b:?}");
    }
    // 1.5e38 fits an i128 now that the digits and the exponent are looked at together
    let x: Ratio = "1.5e38".parse().unwrap();
    assert_eq!(
        (x.num(), x.den(), x.ten_exp()),
        (15 * 10_i128.pow(37), 1, 0)
    );
}

#[test]
fn the_symbolic_form_keeps_the_exponent_of_a_far_decimal() {
    // parse_symbolic used to replace the exponent of the coefficient with the written one
    let h = Ratio::parse_symbolic("6.62607015e-34").unwrap();
    assert_eq!((h.num(), h.ten_exp()), (662_607_015, -42));
    let tiny = Ratio::parse_symbolic("1e-50").unwrap();
    assert_eq!((tiny.num(), tiny.ten_exp()), (1, -50));
    let with_pi = Ratio::parse_symbolic("1e50 pi").unwrap();
    assert_eq!((with_pi.ten_exp(), with_pi.pi_exp()), (50, 1));
    // a coefficient with an exponent and an explicit power of ten add up
    let both = Ratio::parse_symbolic("1e-50 10^7").unwrap();
    assert_eq!(both.ten_exp(), -43);
    // and what `Display` prints reads back as the same value
    for s in ["6.62607015e-34", "-9.1093837015e-31", "1e50", "1e-100"] {
        let r: Ratio = s.parse().unwrap();
        assert!(
            Ratio::parse_symbolic(&r.to_string())
                .unwrap()
                .checked_eq(r)
                .unwrap(),
            "{s}"
        );
    }
}

#[test]
fn parse_prefix_splits() {
    let (v, rest) = Ratio::parse_prefix("8 h").unwrap();
    assert_eq!((v, rest), (r(8, 1), " h"));
    let (v, rest) = Ratio::parse_prefix("1e").unwrap();
    assert_eq!((v, rest), (r(1, 1), "e"));
    assert!(Ratio::parse_prefix("kW").is_err());
}

#[test]
fn to_f64_matches_hardware_division() {
    // For operands exactly representable in f64 the IEEE division is correctly rounded.
    for (n, d) in [
        (1_i64, 3_i64),
        (5, 9),
        (2, 3),
        (1, 10),
        (-7, 11),
        (123_456_789, 1000),
        (1, 7),
    ] {
        let want = f64::from(i32::try_from(n).unwrap()) / f64::from(i32::try_from(d).unwrap());
        let got = Ratio::new(i128::from(n), i128::from(d))
            .unwrap()
            .to_f64()
            .unwrap();
        assert_eq!(got.to_bits(), want.to_bits(), "{n}/{d}");
    }
    assert_eq!(Ratio::ZERO.to_f64().unwrap().to_bits(), 0.0_f64.to_bits());
    assert_eq!(r(-1, 1).to_f64().unwrap().to_bits(), (-1.0_f64).to_bits());
}

#[test]
#[allow(clippy::cast_precision_loss)] // operands are below 2^53, so the casts are exact
fn frac_to_f64_matches_hardware_and_ignores_reduction() {
    // Operands below 2^53 are exact in f64, so IEEE division is the correctly rounded
    // answer; scaling numerator and denominator by k must not change the result.
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = move || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        state >> 11
    };
    for i in 0..20_000_u32 {
        // vary the magnitudes so both short and long quotients occur
        let n = next() >> (i % 40);
        let d = (next() >> ((i / 40) % 40)).max(1);
        let want = n as f64 / d as f64;
        if want == 0.0 || !want.is_normal() {
            continue;
        }
        let got = Ratio::frac_to_f64(i128::from(n), i128::from(d)).unwrap();
        assert_eq!(got.to_bits(), want.to_bits(), "{n}/{d}");
        let k = i128::from(next() >> 20).max(1);
        let scaled = Ratio::frac_to_f64(i128::from(n) * k, i128::from(d) * k).unwrap();
        assert_eq!(scaled.to_bits(), want.to_bits(), "{n}/{d} * {k}");
        let neg = Ratio::frac_to_f64(-i128::from(n), i128::from(d)).unwrap();
        assert_eq!(neg.to_bits(), (-want).to_bits(), "-{n}/{d}");
    }
}

#[test]
fn to_f64_large_and_tiny() {
    let max = Ratio::from_int(i128::MAX).to_f64().unwrap();
    assert_eq!(max.to_bits(), 2.0_f64.powi(127).to_bits());
    let tiny = Ratio::new(1, i128::MAX).unwrap().to_f64().unwrap();
    assert_eq!(tiny.to_bits(), 2.0_f64.powi(-127).to_bits());
    // 2^53 + 1 is a tie between 2^53 and 2^53 + 2: round to even gives 2^53.
    assert_eq!(
        Ratio::from_int((1 << 53) + 1).to_f64().unwrap().to_bits(),
        2.0_f64.powi(53).to_bits()
    );
    // 2^53 + 3 ties between 2^53 + 2 and 2^53 + 4: even mantissa is 2^53 + 4.
    assert_eq!(
        Ratio::from_int((1 << 53) + 3).to_f64().unwrap().to_bits(),
        (2.0_f64.powi(53) + 4.0).to_bits()
    );
    // Rounding carries into the next binade.
    assert_eq!(
        Ratio::from_int((1 << 54) - 1).to_f64().unwrap().to_bits(),
        2.0_f64.powi(54).to_bits()
    );
}

#[test]
fn from_f64_is_exact_and_round_trips() {
    for x in [
        0.0,
        1.0,
        -1.0,
        0.1,
        273.15,
        1e-10,
        1e15,
        -3.5e-7,
        f64::MIN_POSITIVE.max(1e-20),
    ] {
        if let Ok(q) = Ratio::from_f64(x) {
            assert_eq!(q.to_f64().unwrap().to_bits(), x.to_bits(), "{x}");
        }
    }
    assert!(Ratio::from_f64(f64::NAN).is_err());
    assert!(Ratio::from_f64(f64::INFINITY).is_err());
    assert!(Ratio::from_f64(1e300).is_err());
    assert_eq!(Ratio::from_f64(-0.0), Ok(Ratio::ZERO));
    assert_eq!(Ratio::from_f64(0.75), Ok(r(3, 4)));
}

fn pi_part(n: i128, d: i128, ten: i32, pi: i32) -> Ratio {
    r(n, d).with_exponents(ten, pi)
}

#[test]
fn folded_never_keeps_a_power_of_ten_it_could_not_fold() {
    // 50/8302695333 * 10^37 does not fit i128: folding must fail, not drop the exponent
    let v = pi_part(50, 8_302_695_333, 37, 0);
    assert!(v.folded().is_err());
    assert_eq!(v.to_fraction_string(), "50/8302695333 10^37");
    assert_eq!(
        v.to_f64().unwrap().to_bits(),
        6.022_140_762_081_123e28_f64.to_bits()
    );
}

#[test]
fn mul_moves_tens_into_the_exponent_when_the_product_overflows() {
    let ev = pi_part(1_602_176_634, 1, -28, 0);
    let big = r(2_000_000_000_000_000_000_000_000_000_000, 1); // 2e30
    let p = big.checked_mul(ev).unwrap();
    assert!(
        p.checked_eq(r(3_204_353_268, 1).with_exponents(2, 0))
            .unwrap()
    );
    assert_eq!(
        p.to_f64().unwrap().to_bits(),
        3.204_353_268e11_f64.to_bits()
    );
    // plain fractions do the same now (ADR-028): 10^38 * 100 is 1 * 10^40, exactly
    let p = r(10_i128.pow(38), 1).checked_mul(r(100, 1)).unwrap();
    assert!(p.checked_eq(r(1, 1).with_exponents(40, 0)).unwrap());
    // a real overflow (digits, not a power of ten) is still an error
    let huge = r(i128::MAX, 1);
    assert!(huge.checked_mul(huge).is_err());
}

#[test]
fn exponents_add_on_mul_and_negate_on_div() {
    let deg = pi_part(1, 180, 0, 1);
    // 180 deg is exactly pi (not a fraction of it)
    assert_eq!(deg.checked_mul(Ratio::from_int(180)), Ok(Ratio::PI));
    // deg / deg is exactly 1: the exponents cancel
    assert_eq!(deg.checked_div(deg), Ok(Ratio::ONE));
    // rad per deg is 180/pi
    assert_eq!(Ratio::ONE.checked_div(deg), Ok(pi_part(180, 1, 0, -1)));
    // arcmin = deg / 60, arcmin / deg = 1/60 exactly
    let arcmin = deg.checked_div(Ratio::from_int(60)).unwrap();
    assert_eq!(arcmin.checked_div(deg), Ok(r(1, 60)));
    // powers scale the exponents; 10^k never enters the fraction
    let ev = pi_part(1_602_176_634, 1, -28, 0);
    let ev2 = ev.checked_pow(2).unwrap();
    assert_eq!(
        (ev2.num(), ev2.den(), ev2.ten_exp()),
        (2_566_969_966_535_569_956, 1, -56)
    );
    assert_eq!(ev.checked_pow(-1).unwrap().ten_exp(), 28);
    assert_eq!(ev.checked_pow(0), Ok(Ratio::ONE));
    assert_eq!(deg.checked_pow(3).unwrap().pi_exp(), 3);
    // zero has no exponents
    assert_eq!(deg.checked_mul(Ratio::ZERO), Ok(Ratio::ZERO));
    assert_eq!(pi_part(0, 1, 5, 5), Ratio::ZERO);
    // exponent overflow is an error, never a wrap
    let big = pi_part(1, 1, i32::MAX, 0);
    assert!(big.checked_mul(big).is_err());
    assert!(pi_part(1, 1, i32::MIN, 0).checked_recip().is_err());
}

#[test]
fn add_and_compare_refuse_different_powers_of_pi() {
    let pi = Ratio::PI;
    let one = Ratio::ONE;
    assert_eq!(one.checked_add(pi).unwrap_err().code(), "unrepresentable");
    assert_eq!(one.checked_sub(pi).unwrap_err().code(), "unrepresentable");
    assert_eq!(one.checked_cmp(pi).unwrap_err().code(), "unrepresentable");
    let ev = pi_part(3, 1, -28, 0);
    assert_eq!(pi.checked_add(ev).unwrap_err().code(), "unrepresentable");
    // zero belongs to every exponent
    assert_eq!(pi.checked_add(Ratio::ZERO), Ok(pi));
    assert_eq!(Ratio::ZERO.checked_add(ev), Ok(ev));
    assert_eq!(Ratio::ZERO.checked_cmp(pi), Ok(Ordering::Less));
    assert_eq!(pi.checked_cmp(Ratio::ZERO), Ok(Ordering::Greater));
    // equal exponents add and compare like fractions
    let half_pi = pi_part(1, 2, 0, 1);
    assert_eq!(half_pi.checked_add(half_pi), Ok(pi));
    assert_eq!(half_pi.checked_sub(half_pi), Ok(Ratio::ZERO));
    assert_eq!(half_pi.checked_cmp(pi), Ok(Ordering::Less));
    // a sum that cancels drops the exponents
    assert_eq!(pi.checked_sub(pi).unwrap().pi_exp(), 0);
}

#[test]
fn value_equality_is_separate_from_representation() {
    let ev = pi_part(1_602_176_634, 1, -28, 0);
    let plain = r(801_088_317, 5_000_000_000_000_000_000_000_000_000);
    assert_ne!(ev, plain);
    assert_eq!(ev.checked_eq(plain), Ok(true));
    assert_eq!(plain.checked_eq(ev), Ok(true));
    assert_eq!(ev.checked_eq(pi_part(1_602_176_635, 1, -28, 0)), Ok(false));
    assert_eq!(Ratio::PI.checked_eq(Ratio::ONE), Ok(false));
    // a power of ten that cannot be folded is still decided exactly
    let tiny = pi_part(1, 1, -300, 0);
    assert_eq!(tiny.checked_eq(tiny), Ok(true));
    assert_eq!(tiny.checked_eq(pi_part(10, 1, -301, 0)), Ok(true));
    assert_eq!(tiny.checked_eq(pi_part(11, 1, -301, 0)), Ok(false));
    assert_eq!(ev.folded(), Ok(plain));
    assert_eq!(pi_part(1, 2, 3, 1).folded(), Ok(pi_part(500, 1, 0, 1)));
}

#[test]
fn symbolic_text_round_trips() {
    for (value, text) in [
        (pi_part(1, 2, 0, 1), "1/2 pi"),
        (Ratio::PI, "pi"),
        (pi_part(-1, 1, 0, 1), "-pi"),
        (pi_part(2, 1, 0, 1), "2 pi"),
        (pi_part(1, 32_400, 0, 2), "1/32400 pi^2"),
        (pi_part(180, 1, 0, -1), "180 pi^-1"),
        (pi_part(1_602_176_634, 1, -28, 0), "1602176634 10^-28"),
        (pi_part(1, 1, -28, 0), "10^-28"),
        (pi_part(3, 7, 2, -1), "3/7 10^2 pi^-1"),
        (r(36, 1), "36"),
        (r(-3, 7), "-3/7"),
    ] {
        assert_eq!(value.to_string(), text);
        assert_eq!(Ratio::parse_symbolic(text), Ok(value), "{text}");
    }
    // the fraction string folds a power of ten that fits and always writes num/den
    assert_eq!(r(36, 1).to_fraction_string(), "36/1");
    assert_eq!(
        pi_part(1_602_176_634, 1, -28, 0).to_fraction_string(),
        "801088317/5000000000000000000000000000"
    );
    assert_eq!(
        pi_part(1_602_176_634, 1, -56, 0).to_fraction_string(),
        "1602176634 10^-56"
    );
    assert_eq!(pi_part(1, 2, 0, 1).to_fraction_string(), "1/2 pi");
    assert_eq!(Ratio::PI.to_fraction_string(), "pi");
    // plain decimals and fractions are accepted as the coefficient
    assert_eq!(Ratio::parse_symbolic("1.5 pi"), Ok(pi_part(3, 2, 0, 1)));
    for bad in [
        "",
        "pi pi",
        "10^1 10^2",
        "2 3",
        "pi^x",
        "1/0 pi",
        "pi 2",
        "x",
        "-",
    ] {
        assert!(Ratio::parse_symbolic(bad).is_err(), "{bad:?}");
    }
    // user input never gets pi through the plain parser
    assert!("pi".parse::<Ratio>().is_err());
    assert!("2 pi".parse::<Ratio>().is_err());
    assert!("1/2 pi".parse::<Ratio>().is_err());
}

#[test]
fn exponent_values_round_to_f64_once() {
    // pi/2 is the f64 constant FRAC_PI_2; 1/180 pi is the f64 nearest to pi/180
    assert_eq!(
        pi_part(1, 2, 0, 1).to_f64().unwrap().to_bits(),
        core::f64::consts::FRAC_PI_2.to_bits()
    );
    assert_eq!(
        Ratio::PI.to_f64().unwrap().to_bits(),
        core::f64::consts::PI.to_bits()
    );
    assert_eq!(
        pi_part(-1, 2, 0, 1).to_f64().unwrap().to_bits(),
        (-core::f64::consts::FRAC_PI_2).to_bits()
    );
    // a foldable power of ten is exact like the plain fraction
    assert_eq!(
        pi_part(1_602_176_634, 1, -28, 0)
            .to_f64()
            .unwrap()
            .to_bits(),
        1.602_176_634e-19_f64.to_bits()
    );
    // out of range is an error, not an infinity
    assert!(pi_part(1, 1, 400, 0).to_f64().is_err());
    assert!(pi_part(1, 1, 0, 700).to_f64().is_err());
}

#[test]
fn exponents_in_decimal_text_and_equality_keep_working() {
    assert_eq!(
        Ratio::PI.to_decimal(5).unwrap_err().code(),
        "unrepresentable"
    );
    assert_eq!(
        pi_part(1_602_176_634, 1, -28, 0).to_decimal(40).unwrap(),
        ("0.0000000000000000001602176634".to_string(), true)
    );
    assert!(!Ratio::PI.is_integer());
    assert!(!pi_part(1, 1, -1, 0).is_integer());
    assert!(pi_part(7, 1, 2, 0).is_integer());
    assert!(Ratio::PI.has_exponents() && !Ratio::ONE.has_exponents());
    assert_eq!((Ratio::PI.ten_exp(), Ratio::PI.pi_exp()), (0, 1));
}

#[test]
fn decimal_expansion() {
    assert_eq!(r(36, 1).to_decimal(5).unwrap(), ("36".to_string(), true));
    assert_eq!(r(1, 3).to_decimal(3).unwrap(), ("0.333".to_string(), false));
    assert_eq!(
        r(-99, 8).to_decimal(10).unwrap(),
        ("-12.375".to_string(), true)
    );
}

#[test]
fn compare() {
    assert_eq!(r(1, 3).checked_cmp(r(1, 2)), Ok(Ordering::Less));
    assert_eq!(r(1, 2).checked_cmp(r(2, 4)), Ok(Ordering::Equal));
    assert_eq!(r(-1, 2).signum(), -1);
    assert_eq!(
        Ratio::from_int(i128::MAX).checked_cmp(r(1, 2)),
        Ok(Ordering::Greater)
    );
}

#[test]
fn compare_does_not_overflow_on_large_fractions() {
    let a = r(
        100_000_000_000_000_000_000_000_000_007,
        100_000_000_000_000_000_000_000_000_003,
    );
    let b = r(
        100_000_000_000_000_000_000_000_000_009,
        100_000_000_000_000_000_000_000_000_001,
    );
    assert_eq!(a.checked_cmp(b), Ok(Ordering::Less));
    assert_eq!(b.checked_cmp(a), Ok(Ordering::Greater));
    assert_eq!(a.checked_cmp(a), Ok(Ordering::Equal));
    let n = a.checked_neg().unwrap();
    let m = b.checked_neg().unwrap();
    assert_eq!(n.checked_cmp(m), Ok(Ordering::Greater));
    assert_eq!(n.checked_cmp(b), Ok(Ordering::Less));
    assert_eq!(a.checked_cmp(Ratio::ZERO), Ok(Ordering::Greater));
    assert_eq!(Ratio::ZERO.checked_cmp(n), Ok(Ordering::Greater));
    let top = Ratio::from_int(i128::MAX);
    let near = r(i128::MAX - 1, 1);
    assert_eq!(top.checked_cmp(near), Ok(Ordering::Greater));
    assert_eq!(
        r(i128::MAX, i128::MAX - 1).checked_cmp(r(i128::MAX - 1, i128::MAX - 2)),
        Ok(Ordering::Less)
    );
}

#[test]
fn equality_is_exact_without_folding() {
    let one = pi_part(1, 1, 100, 0);
    let two = pi_part(2, 1, 100, 0);
    assert_eq!(one.checked_eq(two), Ok(false));
    assert_eq!(one.checked_eq(one), Ok(true));
    assert_eq!(one.checked_eq(pi_part(10, 1, 99, 0)), Ok(true));
    assert_eq!(pi_part(10, 1, 99, 0).checked_eq(one), Ok(true));
    assert_eq!(one.checked_eq(pi_part(1, 10, 101, 0)), Ok(true));
    assert_eq!(one.checked_eq(pi_part(1, 1, -100, 0)), Ok(false));
    assert_eq!(one.checked_eq(pi_part(-1, 1, 100, 0)), Ok(false));
    assert_eq!(one.checked_eq(Ratio::ZERO), Ok(false));
    assert_eq!(Ratio::ZERO.checked_eq(Ratio::ZERO), Ok(true));
    // exponents so far apart that no coefficient could close the gap
    let far = pi_part(1, 1, i32::MAX, 0);
    let near = pi_part(i128::MAX, 1, i32::MIN, 0);
    assert_eq!(far.checked_eq(near), Ok(false));
    assert_eq!(near.checked_eq(far), Ok(false));
    // a different power of pi is never equal
    assert_eq!(
        pi_part(1, 1, 100, 1).checked_eq(pi_part(1, 1, 100, 2)),
        Ok(false)
    );
    assert_eq!(
        pi_part(1, 1, 100, 1).checked_eq(pi_part(10, 1, 99, 1)),
        Ok(true)
    );
}

#[test]
fn is_integer_tests_the_value_not_the_representation() {
    assert!(r(5, 1).is_integer());
    assert!(Ratio::ZERO.is_integer());
    assert!(pi_part(1, 2, 1, 0).is_integer()); // 5
    assert!(pi_part(1, 4, 2, 0).is_integer()); // 25
    assert!(pi_part(3, 8, 3, 0).is_integer()); // 375
    assert!(pi_part(1, 5, 1, 0).is_integer()); // 2
    assert!(pi_part(1, 10, 1, 0).is_integer()); // 1
    assert!(!pi_part(1, 4, 1, 0).is_integer()); // 5/2
    assert!(!pi_part(1, 3, 1, 0).is_integer());
    assert!(!pi_part(1, 8, 2, 0).is_integer()); // 25/2
    assert!(!pi_part(1, 25, 1, 0).is_integer()); // 2/5
    assert!(pi_part(1, 25, 2, 0).is_integer()); // 4
    assert!(!pi_part(1, 1, -300, 0).is_integer());
    assert!(pi_part(100, 1, -2, 0).is_integer()); // 1
    assert!(pi_part(1_200, 1, -2, 0).is_integer()); // 12
    assert!(!pi_part(150, 1, -2, 0).is_integer()); // 3/2
    assert!(!pi_part(1, 2, -1, 0).is_integer());
    assert!(!pi_part(100, 1, -3, 0).is_integer());
    assert!(!Ratio::PI.is_integer());
    assert!(!pi_part(2, 1, 0, 1).is_integer());
    assert!(!r(1, 2).is_integer());
    // huge exponents decide without constructing 10^k
    assert!(pi_part(1, 1, i32::MAX, 0).is_integer());
    assert!(!pi_part(1, 1, i32::MIN, 0).is_integer());
    assert!(pi_part(1, 2, i32::MAX, 0).is_integer());
    assert!(pi_part(-1, 2, 1, 0).is_integer());
}
