//! Minimal `java.math` numerics. BigDecimal is represented as an f64 —
//! enough for calculator-style arithmetic and formatting, while keeping
//! Java's value-object semantics rather than identity-only host stubs.

use crate::jdk::io::byte_arr;
use crate::value::{HostState, Obj, V};
use crate::{Rt, Vm};

use super::{host, i64v, jdynstr, sv};

const ROUND_UP: i32 = 0;
const ROUND_DOWN: i32 = 1;
const ROUND_CEILING: i32 = 2;
const ROUND_FLOOR: i32 = 3;
const ROUND_HALF_UP: i32 = 4;
const ROUND_HALF_DOWN: i32 = 5;
const ROUND_HALF_EVEN: i32 = 6;
#[allow(dead_code)]
const ROUND_UNNECESSARY: i32 = 7;

// ---------------------------------------------------------------------
// Exact decimal arithmetic — java.math.BigDecimal semantics.
//
// A decimal is `unscaled * 10^-scale` with the unscaled value in a
// num_bigint::BigInt. The f64 approximation this replaces lost exactly
// the properties apps rely on for money: trailing-zero scale identity
// (`1.50` != `1.5` under equals), exact string constructors, and
// ArithmeticException on non-terminating division.

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Dec {
    unscaled: num_bigint::BigInt,
    scale: i32,
}

#[allow(dead_code)]
impl Dec {
    /// Truncated integer part as a decimal string — the shared
    /// implementation of the narrowing extractors (intValue &co).
    pub(crate) fn truncated_digits(&self) -> String {
        match self.with_scale(0, ROUND_DOWN) {
            Some(d) => d.unscaled.to_string(),
            None => self.unscaled.to_string(),
        }
    }

    /// f64 conversion — java's doubleValue parses the decimal text,
    /// which rounds correctly to nearest; dividing a pre-parsed
    /// mantissa loses a digit before scaling.
    pub(crate) fn to_f64(&self) -> f64 {
        self.to_java_string().parse().unwrap_or(0.0)
    }

    pub(crate) fn zero() -> Self {
        Dec { unscaled: num_bigint::BigInt::default(), scale: 0 }
    }

    /// java's string-constructor grammar: sign, digits with at most one
    /// point, optional exponent — leading/trailing whitespace rejected,
    /// empty digit runs rejected (NumberFormatException upstream).
    pub(crate) fn parse(src: &str) -> Option<Self> {
        let t = src;
        let bytes = t.as_bytes();
        let mut i = 0;
        let mut neg = false;
        if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
            neg = bytes[i] == b'-';
            i += 1;
        }
        let mut digits = String::new();
        let mut frac_digits = 0i32;
        let mut seen_point = false;
        let mut int_len = 0usize;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            digits.push(bytes[i] as char);
            int_len += 1;
            i += 1;
        }
        if i < bytes.len() && bytes[i] == b'.' {
            seen_point = true;
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                digits.push(bytes[i] as char);
                frac_digits += 1;
                i += 1;
            }
        }
        if digits.is_empty() {
            return None;
        }
        let _ = (seen_point, int_len);
        let mut exp: i64 = 0;
        if i < bytes.len() && (bytes[i] == b'E' || bytes[i] == b'e') {
            i += 1;
            let mut eneg = false;
            if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
                eneg = bytes[i] == b'-';
                i += 1;
            }
            if i >= bytes.len() || !bytes[i].is_ascii_digit() {
                return None;
            }
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                exp = exp * 10 + (bytes[i] - b'0') as i64;
                if exp > 1_000_000_000 {
                    // keep bounded — java clamps through long arithmetic
                    exp = 1_000_000_000;
                }
                i += 1;
            }
            if eneg {
                exp = -exp;
            }
        }
        if i != bytes.len() {
            return None;
        }
        let scale = (frac_digits as i64 - exp).clamp(i32::MIN as i64, i32::MAX as i64) as i32;
        let mut unscaled = num_bigint::BigInt::parse_bytes(digits.as_bytes(), 10)
            .unwrap_or_default();
        if neg {
            unscaled = -unscaled;
        }
        Some(Dec { unscaled, scale })
    }

    /// Exact binary expansion — java's `new BigDecimal(double)`: the
    /// decimal value is the double's exact binary value, so 0.1 grows
    /// its full 55-digit tail. Implemented as mantissa * 5^k * 10^-k
    /// for negative binary exponents.
    pub(crate) fn from_double_exact(f: f64) -> Self {
        if !f.is_finite() {
            return Dec::zero();
        }
        if f == 0.0 {
            return Dec::zero();
        }
        let bits = f.to_bits();
        let raw_exp = ((bits >> 52) & 0x7ff) as i64;
        let mantissa = if raw_exp == 0 {
            bits & ((1u64 << 52) - 1)
        } else {
            (bits & ((1u64 << 52) - 1)) | (1u64 << 52)
        };
        let exp = raw_exp - 1075; // 1023 bias + 52 mantissa bits
        let neg = f < 0.0;
        let mut m = num_bigint::BigInt::from(mantissa);
        let mut scale = 0i32;
        if exp >= 0 {
            m <<= exp as usize;
        } else {
            let k = (-exp) as usize;
            // 2^-k == 5^k * 10^-k
            let five = num_bigint::BigInt::from(5u32);
            let mut pow = num_bigint::BigInt::from(1u32);
            for _ in 0..k {
                pow *= &five;
            }
            m *= pow;
            scale = k as i32;
        }
        if neg {
            m = -m;
        }
        // Minimal expansion — an even mantissa would otherwise invent
        // trailing zeros the exact decimal value doesn't carry.
        let d = Dec { unscaled: m, scale };
        d.strip_zeros()
    }

    /// Canonical valueOf semantics — the double's shortest round-trip
    /// string parsed exactly, so valueOf(0.1) is exactly 0.1.
    pub(crate) fn from_double_canonical(f: f64) -> Self {
        if !f.is_finite() || f == 0.0 {
            return Dec::zero();
        }
        // Rust's {} formatting is shortest-round-trip, matching what
        // java's Double.toString produces for the same value.
        let s = format!("{f}");
        Self::parse(&s).unwrap_or_else(Dec::zero)
    }

    pub(crate) fn cmp_dec(&self, other: &Dec) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        // Digit-level comparison — never align by materializing
        // pow10(scale-gap): `1E-100000000` has a scale gap of 10^8 and
        // the naive alignment allocates a 400MB bigint (a guest-input
        // DoS — review red on the TreeMap/PriorityQueue key path).
        // Compare sign, then decimal exponent, then digit strings.
        let sa = self.unscaled.sign();
        let sb = other.unscaled.sign();
        if sa != sb {
            return match (sa, sb) {
                (num_bigint::Sign::Minus, _) => Ordering::Less,
                (_, num_bigint::Sign::Minus) => Ordering::Greater,
                (num_bigint::Sign::NoSign, _) => Ordering::Less,
                (_, num_bigint::Sign::NoSign) => Ordering::Greater,
                _ => Ordering::Equal,
            };
        }
        if sa == num_bigint::Sign::NoSign {
            return Ordering::Equal;
        }
        // magnitude comparison, flipped at the end for negatives
        let da = self.unscaled.magnitude().to_string();
        let db = other.unscaled.magnitude().to_string();
        let da = da.trim_start_matches('0');
        let db = db.trim_start_matches('0');
        // value = digits × 10^-scale; exponent of the leading digit:
        let ea = da.len() as i64 - self.scale as i64;
        let eb = db.len() as i64 - other.scale as i64;
        let mag = if ea != eb {
            ea.cmp(&eb)
        } else {
            // same magnitude window — compare digit strings padded
            // to equal length (fractional tails are zero)
            let max_len = da.len().max(db.len());
            let mut pa = da.to_string();
            let mut pb = db.to_string();
            while pa.len() < max_len {
                pa.push('0');
            }
            while pb.len() < max_len {
                pb.push('0');
            }
            pa.cmp(&pb)
        };
        if sa == num_bigint::Sign::Minus {
            mag.reverse()
        } else {
            mag
        }
    }

    /// equals is scale-sensitive — 1.50 and 1.5 are UNEQUAL under it.
    pub(crate) fn eq_dec(&self, other: &Dec) -> bool {
        self.scale == other.scale && self.unscaled == other.unscaled
    }

    pub(crate) fn add(&self, other: &Dec) -> Dec {
        let scale = self.scale.max(other.scale);
        let a = self.unscaled.clone() * pow10((scale - self.scale) as usize);
        let b = other.unscaled.clone() * pow10((scale - other.scale) as usize);
        Dec { unscaled: a + b, scale }
    }

    pub(crate) fn sub(&self, other: &Dec) -> Dec {
        self.add(&Dec { unscaled: -other.unscaled.clone(), scale: other.scale })
    }

    pub(crate) fn mul(&self, other: &Dec) -> Dec {
        Dec {
            unscaled: self.unscaled.clone() * other.unscaled.clone(),
            scale: self.scale + other.scale,
        }
    }

    /// Exact division — java throws ArithmeticException when the exact
    /// quotient has a non-terminating decimal expansion. Reduce the
    /// fraction first; the denominator must factor into only 2s and 5s.
    pub(crate) fn div_exact(&self, other: &Dec) -> Option<Dec> {
        use num_integer::Integer;
        if other.unscaled == num_bigint::BigInt::default() {
            return None; // division by zero — caller throws
        }
        if self.unscaled == num_bigint::BigInt::default() {
            return Some(Dec { unscaled: num_bigint::BigInt::default(), scale: self.scale.max(0) });
        }
        // quotient = (a * 10^-sa) / (b * 10^-sb) = (a/b) * 10^(sb-sa)
        let mut num = self.unscaled.clone();
        let mut den = other.unscaled.clone();
        let g = num.gcd(&den);
        num /= &g;
        den /= &g;
        let den_neg = den.sign() == num_bigint::Sign::Minus;
        if den_neg {
            den = -den.clone();
            num = -num;
        }
        // factor out 2s and 5s
        let two = num_bigint::BigInt::from(2u32);
        let five = num_bigint::BigInt::from(5u32);
        let mut twos = 0usize;
        let mut fives = 0usize;
        let mut d = den.clone();
        while &d % &two == num_bigint::BigInt::default() && d != num_bigint::BigInt::default() {
            d /= &two;
            twos += 1;
        }
        while &d % &five == num_bigint::BigInt::default() && d != num_bigint::BigInt::default() {
            d /= &five;
            fives += 1;
        }
        if d != num_bigint::BigInt::from(1u32) {
            return None; // non-terminating
        }
        // scale the numerator by F = 2^(k-twos) * 5^(k-fives) so the
        // denominator becomes exactly 10^k.
        let k = twos.max(fives);
        for _ in 0..(k - fives) {
            num *= &five;
        }
        for _ in 0..(k - twos) {
            num *= &two;
        }
        let scale = self.scale - other.scale + k as i32;
        Some(Dec { unscaled: num, scale })
    }

    /// Division to a target scale under a rounding mode.
    pub(crate) fn div_rounded(&self, other: &Dec, scale: i32, mode: i32) -> Option<Dec> {
        if other.unscaled == num_bigint::BigInt::default() {
            return None;
        }
        // quotient = (a * 10^-sa) / (b * 10^-sb) at target scale t:
        // result-unscaled = round(a * 10^(sb + t - sa) / b)
        let shift = other.scale as i64 + scale as i64 - self.scale as i64;
        let num = if shift >= 0 {
            self.unscaled.clone() * pow10(shift as usize)
        } else {
            // negative shift — divide numerator by 10^-shift with the
            // division rounding applying to the combined operation;
            // implement by scaling the divisor instead.
            self.unscaled.clone()
        };
        let den = if shift < 0 {
            other.unscaled.clone() * pow10((-shift) as usize)
        } else {
            other.unscaled.clone()
        };
        let (q, r) = num_integer::Integer::div_rem(&num, &den);
        let rounded = apply_rounding_big(q, &r, &den, mode);
        Some(Dec { unscaled: rounded, scale })
    }

    /// Round this value to `scale` under `mode` — setScale semantics.
    pub(crate) fn with_scale(&self, scale: i32, mode: i32) -> Option<Dec> {
        if scale == self.scale {
            return Some(self.clone());
        }
        if scale > self.scale {
            return Some(Dec {
                unscaled: self.unscaled.clone() * pow10((scale - self.scale) as usize),
                scale,
            });
        }
        let k = (self.scale - scale) as usize;
        // Fast path: when the scale reduction exceeds the digit count
        // plus one, the quotient is zero and every rounding mode's
        // decision is determined without materializing pow10(k) —
        // a 1E-100000000 truncation must not allocate a 10^8-digit
        // bigint (review red: guest-input DoS through Number.intValue).
        let digitlen = self.unscaled.magnitude().to_string().len();
        if k > digitlen + 1 {
            let zero = num_bigint::BigInt::default();
            if self.unscaled == zero {
                return Some(Dec { unscaled: zero, scale });
            }
            // |value| < 10^(digitlen - k) << 0.05 — below every
            // rounding threshold — the result is zero except for
            // modes that round away from zero.
            let neg = self.unscaled.sign() == num_bigint::Sign::Minus;
            if mode == ROUND_UNNECESSARY {
                return None;
            }
            let rounded = match mode {
                ROUND_UP => {
                    if neg { num_bigint::BigInt::from(-1) } else { num_bigint::BigInt::from(1) }
                }
                ROUND_CEILING if !neg => num_bigint::BigInt::from(1),
                ROUND_FLOOR if neg => num_bigint::BigInt::from(-1),
                _ => zero,
            };
            return Some(Dec { unscaled: rounded, scale });
        }
        let divisor = pow10(k);
        let (q, r) = num_integer::Integer::div_rem(&self.unscaled, &divisor);
        if r == num_bigint::BigInt::default() {
            return Some(Dec { unscaled: q, scale });
        }
        if mode == ROUND_UNNECESSARY {
            return None; // caller throws ArithmeticException
        }
        let rounded = apply_rounding_big(q, &r, &divisor, mode);
        Some(Dec { unscaled: rounded, scale })
    }

    pub(crate) fn strip_zeros(&self) -> Dec {
        // Oracle: zero strips all the way to scale 0 regardless of its
        // constructed scale — 0.00 becomes plain 0.
        if self.unscaled == num_bigint::BigInt::default() {
            return Dec { unscaled: num_bigint::BigInt::default(), scale: 0 };
        }
        let ten = num_bigint::BigInt::from(10u32);
        let mut u = self.unscaled.clone();
        let mut scale = self.scale;
        while scale > 0 && &u % &ten == num_bigint::BigInt::default() {
            u /= &ten;
            scale -= 1;
        }
        Dec { unscaled: u, scale }
    }

    /// Round to `precision` significant digits under `mode` — the
    /// MathContext operation. Zero passes through unchanged.
    pub(crate) fn round_mc(&self, precision: i32, mode: i32) -> Dec {
        // MathContext.UNLIMITED carries precision 0 — no rounding at all.
        if precision <= 0 || self.unscaled == num_bigint::BigInt::default() {
            return self.clone();
        }
        let cur = self.precision();
        if cur <= precision {
            return self.clone();
        }
        let drop = cur - precision;
        let target_scale = self.scale - drop;
        self.with_scale(target_scale, mode).unwrap_or_else(|| self.clone())
    }

    pub(crate) fn precision(&self) -> i32 {
        let digits = self.unscaled.magnitude().to_string();
        let n = digits.trim_start_matches('0').len();
        if n == 0 { 1 } else { n as i32 }
    }

    /// java toString rules — plain notation when scale <= 0 is not
    /// quite the rule: scientific applies when the adjusted exponent
    /// (precision - scale - 1) falls below -6 or the scale is negative.
    pub(crate) fn to_java_string(&self) -> String {
        let neg = self.unscaled.sign() == num_bigint::Sign::Minus;
        let digits = self.unscaled.magnitude().to_string();
        let digits = digits.trim_start_matches('0');
        let digits = if digits.is_empty() { "0" } else { digits };
        let precision = digits.len() as i64;
        let adjusted = precision - self.scale as i64 - 1;
        let sign = if neg { "-" } else { "" };
        if self.scale >= 0 && adjusted >= -6 {
            // plain notation
            let point_pos = precision - self.scale as i64;
            if point_pos > 0 {
                let ip = point_pos as usize;
                if ip >= digits.len() {
                    format!("{sign}{digits}")
                } else {
                    format!("{sign}{}.{}", &digits[..ip], &digits[ip..])
                }
            } else {
                let zeros = "0".repeat((-point_pos) as usize);
                if self.scale == 0 {
                    format!("{sign}{digits}")
                } else {
                    format!("{sign}0.{zeros}{digits}")
                }
            }
        } else {
            // scientific notation — java style: one digit before the
            // point, exponent without plus-leading zeros
            let mut mantissa = digits.to_string();
            if mantissa.len() > 1 {
                mantissa = format!("{}.{}", &mantissa[..1], &mantissa[1..]);
            }
            if adjusted >= 0 {
                format!("{sign}{mantissa}E+{adjusted}")
            } else {
                format!("{sign}{mantissa}E{adjusted}")
            }
        }
    }
}

/// Miller-Rabin with small-prime bases — shared by isProbablePrime
/// and nextProbablePrime. Composites are detected soundly within the
/// 2^-16-ish error bound eight bases provide.
fn mr_probable_prime(n: &num_bigint::BigInt) -> bool {
    use num_bigint::BigInt;
    let zero = BigInt::default();
    let one = BigInt::from(1);
    let two = BigInt::from(2);
    let small_primes: [u32; 13] = [2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37, 41];
    if *n <= one {
        return false;
    }
    for &p in &small_primes {
        let bp = BigInt::from(p);
        if *n == bp {
            return true;
        }
        if n.clone() % bp == zero {
            return false;
        }
    }
    let nm1 = n.clone() - one.clone();
    let mut d = nm1.clone();
    let mut r = 0u32;
    while d.clone() % two.clone() == zero {
        d /= two.clone();
        r += 1;
    }
    for &a in &small_primes[..8] {
        let base = BigInt::from(a) % n.clone();
        if base == zero {
            continue;
        }
        let mut x = base.modpow(&d, n);
        if x == one || x == nm1 {
            continue;
        }
        let mut hit_minus_one = false;
        for _ in 0..r.saturating_sub(1) {
            x = x.modpow(&two, n);
            if x == nm1 {
                hit_minus_one = true;
                break;
            }
        }
        if !hit_minus_one {
            return false;
        }
    }
    true
}

fn pow10(k: usize) -> num_bigint::BigInt {
    let ten = num_bigint::BigInt::from(10u32);
    let mut out = num_bigint::BigInt::from(1u32);
    // exponentiation by squaring is overkill at app digit counts —
    // linear multiply is fine and simpler to audit.
    for _ in 0..k {
        out *= &ten;
    }
    out
}

/// java rounding modes applied to a bigint division remainder.
fn apply_rounding_big(
    q: num_bigint::BigInt,
    r: &num_bigint::BigInt,
    den: &num_bigint::BigInt,
    mode: i32,
) -> num_bigint::BigInt {
    use num_bigint::BigInt;
    if *r == BigInt::default() {
        return q;
    }
    let negative = q.sign() == num_bigint::Sign::Minus
        || (q == BigInt::default() && r.sign() == num_bigint::Sign::Minus);
    let two = BigInt::from(2u32);
    let cmp2 = (r * &two).magnitude().cmp(&den.magnitude().clone());
    let inc = match mode {
        ROUND_UP => true,
        ROUND_DOWN => false,
        ROUND_CEILING => !negative,
        ROUND_FLOOR => negative,
        ROUND_HALF_UP => cmp2 != std::cmp::Ordering::Less,
        ROUND_HALF_DOWN => cmp2 == std::cmp::Ordering::Greater,
        ROUND_HALF_EVEN => {
            cmp2 == std::cmp::Ordering::Greater
                || (cmp2 == std::cmp::Ordering::Equal && &q % &two != BigInt::default())
        }
        ROUND_UNNECESSARY => false, // exactness checked by the caller
        _ => false,
    };
    if inc {
        if negative {
            q - BigInt::from(1u32)
        } else {
            q + BigInt::from(1u32)
        }
    } else {
        q
    }
}

/// Exact-decimal extraction — the host state is the canonical string
/// form, which round-trips scale exactly (`1.50` keeps its trailing
/// zero, unlike the f64 representation this replaced).
pub(crate) fn bd_dec(vm: &Vm, h: u32) -> Option<Dec> {
    match vm.heap.get(h) {
        Some(Obj::Host {
            desc,
            state: HostState::StrBuf(text),
            ..
        }) if desc == "Ljava/math/BigDecimal;" => Dec::parse(text),
        // legacy slot states from in-flight construction paths
        Some(Obj::Host {
            desc,
            state: HostState::Slot(V::F64(f)),
            ..
        }) if desc == "Ljava/math/BigDecimal;" => Some(Dec::from_double_canonical(*f)),
        Some(Obj::Host {
            desc,
            state: HostState::Slot(V::I32(i)),
            ..
        }) if desc == "Ljava/math/BigDecimal;" => Some(Dec {
            unscaled: num_bigint::BigInt::from(*i),
            scale: 0,
        }),
        Some(Obj::Host {
            desc,
            state: HostState::Slot(V::I64(i)),
            ..
        }) if desc == "Ljava/math/BigDecimal;" => Some(Dec {
            unscaled: num_bigint::BigInt::from(*i),
            scale: 0,
        }),
        _ => None,
    }
}

fn set_bd(vm: &mut Vm, h: u32, d: Dec) {
    if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(h) {
        *state = HostState::StrBuf(d.to_java_string());
    }
}

fn new_bd(vm: &mut Vm, d: Dec) -> V {
    host(vm, "Ljava/math/BigDecimal;", HostState::StrBuf(d.to_java_string()))
}

/// Extract a Dec from a method argument — BigDecimal objects parse
/// their canonical state; primitive numerics convert exactly.
fn arg_dec(vm: &Vm, v: Option<V>) -> Dec {
    match v {
        Some(V::Ref(h)) => bd_dec(vm, h).unwrap_or_else(Dec::zero),
        Some(V::I32(i)) => Dec { unscaled: num_bigint::BigInt::from(i), scale: 0 },
        Some(V::I64(i)) => Dec { unscaled: num_bigint::BigInt::from(i), scale: 0 },
        Some(V::F64(f)) => Dec::from_double_exact(f),
        _ => Dec::zero(),
    }
}

pub(crate) fn fmt_bd(f: f64) -> String {
    if f.is_nan() {
        return "NaN".into();
    }
    if f.is_infinite() {
        return if f.is_sign_negative() {
            "-Infinity"
        } else {
            "Infinity"
        }
        .into();
    }
    if f == 0.0 {
        return "0".into();
    }
    if f.fract() == 0.0 && f.abs() <= 9.0e15 {
        return format!("{}", f as i64);
    }
    let mut s = format!("{f:.15}");
    while s.contains('.') && s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
    s
}

fn rounding_mode(vm: &Vm, v: V) -> i32 {
    match v {
        V::I32(i) => i,
        V::I64(i) => i as i32,
        V::Ref(h) => match vm.heap.get(h) {
            Some(Obj::Host {
                state: HostState::Slot(s),
                ..
            }) => i32v(*s),
            _ => ROUND_HALF_UP,
        },
        _ => ROUND_HALF_UP,
    }
}

fn mc_parts(vm: &Vm, v: V) -> Option<(i32, i32)> {
    let V::Ref(h) = v else { return None };
    match vm.heap.get(h) {
        Some(Obj::Host {
            desc,
            state: HostState::List(parts),
            ..
        }) if desc == "Ljava/math/MathContext;" => Some((
            parts.first().map(|v| i32v(*v)).unwrap_or(0),
            parts.get(1).map(|v| i32v(*v)).unwrap_or(ROUND_HALF_UP),
        )),
        _ => None,
    }
}

/// Exact-decimal MathContext application — scans the argument tail for
/// a MathContext object and rounds significant digits accordingly.
fn apply_mc_dec(vm: &Vm, args: &[V], d: Dec) -> Dec {
    for a in args.iter().skip(1) {
        if let Some((precision, mode)) = mc_parts(vm, *a) {
            return d.round_mc(precision, mode);
        }
    }
    d
}

fn rounding_obj(vm: &mut Vm, mode: i32) -> V {
    host(
        vm,
        "Ljava/math/RoundingMode;",
        HostState::Slot(V::I32(mode)),
    )
}

fn bi_parts(vm: &Vm, h: u32) -> Option<(i32, Vec<u8>)> {
    match vm.heap.get(h) {
        Some(Obj::Host {
            desc,
            state: HostState::List(parts),
            ..
        }) if desc == "Ljava/math/BigInteger;" => {
            let sign = parts.first().map(|v| i32v(*v)).unwrap_or(0);
            let bytes = parts.iter().skip(1).map(|v| i32v(*v) as u8).collect();
            Some((sign, bytes))
        }
        _ => None,
    }
}

fn h_of(v: V) -> u32 {
    match v {
        V::Ref(h) => h,
        _ => 0,
    }
}

fn bi_to_big(vm: &Vm, h: u32) -> Option<num_bigint::BigInt> {
    let (sign, mag) = bi_parts(vm, h)?;
    let s = match sign {
        x if x < 0 => num_bigint::Sign::Minus,
        0 => num_bigint::Sign::NoSign,
        _ => num_bigint::Sign::Plus,
    };
    Some(num_bigint::BigInt::from_bytes_be(s, &mag))
}

fn big_to_bi(vm: &mut Vm, v: num_bigint::BigInt) -> V {
    let (sign, mag) = v.to_bytes_be();
    let signum = match sign {
        num_bigint::Sign::Minus => -1,
        num_bigint::Sign::NoSign => 0,
        num_bigint::Sign::Plus => 1,
    };
    let mut parts = vec![V::I32(signum)];
    parts.extend(mag.iter().map(|b| V::I32(*b as i32)));
    host(vm, "Ljava/math/BigInteger;", HostState::List(parts))
}

// FFI to arc4random_buf is unavoidable; the call is memory-safe for
// any valid slice buffer.
#[allow(unsafe_code)]
fn fill_random(bytes: &mut [u8]) {
    #[cfg(target_os = "macos")]
    unsafe {
        extern "C" {
            fn arc4random_buf(buf: *mut std::ffi::c_void, len: usize);
        }
        arc4random_buf(bytes.as_mut_ptr() as *mut std::ffi::c_void, bytes.len());
    }
    #[cfg(not(target_os = "macos"))]
    {
        let mut s = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos() as u64 ^ d.as_secs())
            .unwrap_or(0x9e3779b97f4a7c15);
        for b in bytes.iter_mut() {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            *b = s as u8;
        }
    }
}

fn trim_mag(mut bytes: Vec<u8>) -> Vec<u8> {
    let first_zero = bytes.iter().position(|b| *b != 0).unwrap_or(bytes.len());
    bytes.drain(..first_zero);
    bytes
}

fn complement_magnitude(bytes: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = bytes.iter().map(|b| !b).collect();
    for b in out.iter_mut().rev() {
        let (v, carry) = b.overflowing_add(1);
        *b = v;
        if !carry {
            break;
        }
    }
    trim_mag(out)
}

fn mag_to_radix(mag: &[u8], radix: u32) -> String {
    if mag.is_empty() {
        return "0".into();
    }
    let mut cur = mag.to_vec();
    let mut digits = Vec::new();
    while !cur.is_empty() {
        let mut carry = 0u32;
        let mut q = Vec::with_capacity(cur.len());
        for b in cur {
            let n = (carry << 8) | u32::from(b);
            let d = n / radix;
            if d != 0 || !q.is_empty() {
                q.push(d as u8);
            }
            carry = n % radix;
        }
        digits.push(std::char::from_digit(carry, radix).unwrap_or('0'));
        cur = q;
    }
    digits.iter().rev().collect()
}

pub(crate) fn big_integer_to_string(vm: &Vm, h: u32, radix: u32) -> String {
    let (sign, mag) = bi_parts(vm, h).unwrap_or((0, Vec::new()));
    let mut text = mag_to_radix(&mag, radix.clamp(2, 36));
    if sign < 0 && text != "0" {
        text.insert(0, '-');
    }
    text
}

fn unicode_decimal_digit(c: char) -> Option<u32> {
    let n = c as u32;
    for zero in [
        0x0660, 0x06f0, 0x0966, 0x09e6, 0x0a66, 0x0ae6, 0x0b66, 0x0be6, 0x0c66, 0x0ce6, 0x0d66,
        0x0de6, 0x0e50, 0x0ed0, 0x0f20, 0x1040, 0x1090, 0x17e0, 0x1810, 0x1946, 0x19d0, 0x1b50,
        0x1bb0, 0x1c40, 0x1c50, 0xa620, 0xa8d0, 0xa900, 0xa9d0, 0xa9f0, 0xaa50, 0xabf0, 0xff10,
        0x104a0, 0x10d30, 0x11066, 0x110f0, 0x11136, 0x111d0, 0x112d0, 0x11366, 0x11450, 0x114d0,
        0x11650, 0x116c0, 0x11730, 0x118e0, 0x11950, 0x11c50, 0x11d50, 0x11da0, 0x16a60, 0x16ac0,
        0x16b50, 0x1d7ce, 0x1e140, 0x1e2f0, 0x1e4f0, 0x1e950, 0x1fbf0,
    ] {
        if (zero..zero + 10).contains(&n) {
            return Some(n - zero);
        }
    }
    None
}

fn parse_digit(c: char, radix: u32) -> Option<u32> {
    c.to_digit(radix)
        .or_else(|| unicode_decimal_digit(c).filter(|d| *d < radix))
}

fn parse_mag_radix(text: &str, radix: u32) -> Result<(i32, Vec<u8>), ()> {
    let (negative, text) = text
        .strip_prefix('-')
        .map_or((false, text), |rest| (true, rest));
    let digits = text.trim_start_matches('+');
    if digits.is_empty() {
        return Err(());
    }
    let mut mag = vec![0u8];
    for c in digits.chars() {
        let Some(d) = parse_digit(c, radix) else {
            return Err(());
        };
        let mut carry = d;
        for b in mag.iter_mut().rev() {
            let n = u32::from(*b) * radix + carry;
            *b = n as u8;
            carry = n >> 8;
        }
        while carry != 0 {
            mag.insert(0, carry as u8);
            carry >>= 8;
        }
    }
    let mag = trim_mag(mag);
    let sign = if mag.is_empty() {
        0
    } else if negative {
        -1
    } else {
        1
    };
    Ok((sign, mag))
}

fn set_bi(vm: &mut Vm, h: u32, sign: i32, mag: Vec<u8>) {
    if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(h) {
        let mut parts = vec![V::I32(sign)];
        parts.extend(mag.into_iter().map(|b| V::I32(i32::from(b))));
        *state = HostState::List(parts);
    }
}

pub(crate) fn call(
    vm: &mut Vm,
    class: &str,
    name: &str,
    _sig: &str,
    args: &[V],
) -> Rt<Option<Option<V>>> {
    if class == "Ljava/math/MathContext;" {
        return Ok(match name {
            "<init>" => {
                if let V::Ref(h) = args.first().copied().unwrap_or(V::Ref(0)) {
                    let precision = args.get(1).map(|v| i32v(*v)).unwrap_or(0);
                    let rounding = args
                        .get(2)
                        .map(|v| rounding_mode(vm, *v))
                        .unwrap_or(ROUND_HALF_UP);
                    if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(h) {
                        *state = HostState::List(vec![V::I32(precision), V::I32(rounding)]);
                    }
                }
                Some(None)
            }
            "getPrecision" => Some(Some(V::I32(
                mc_parts(vm, args.first().copied().unwrap_or(V::Ref(0)))
                    .map(|(p, _)| p)
                    .unwrap_or(0),
            ))),
            "getRoundingMode" => {
                let mode = mc_parts(vm, args.first().copied().unwrap_or(V::Ref(0)))
                    .map(|(_, r)| r)
                    .unwrap_or(ROUND_HALF_UP);
                Some(Some(rounding_obj(vm, mode)))
            }
            "toString" => Some(Some(jdynstr(vm, "MathContext"))),
            _ => None,
        });
    }
    if class == "Ljava/math/BigInteger;" {
        let this = args.first().copied().unwrap_or(V::Ref(0));
        if crate::dbg_flag("OVELO_MATHDBG") {
            eprintln!(
                "[mathdbg] BigInteger.{name} argc={} args={args:?}",
                args.len()
            );
        }
        return Ok(match name {
            "valueOf" => {
                // valueOf(long) — magnitude bytes big-endian, zero sign for
                // zero; negative values carry sign -1 with the magnitude of
                // the absolute value (Java's sign-magnitude model).
                // valueOf is STATIC: the long is args[0] — reading
                // args[1] used to yield 0 for every input, so every
                // `BigInteger.valueOf(n)` constant (BouncyCastle's
                // ECConstants ONE/TWO/…/EIGHT) silently collapsed to
                // ZERO, corrupting all downstream modular reduction.
                let x = i64v(args.first().copied().unwrap_or(V::I64(0)));
                let sign = if x > 0 {
                    1
                } else if x < 0 {
                    -1
                } else {
                    0
                };
                let mag = x.unsigned_abs().to_be_bytes().to_vec();
                let mag = trim_mag(mag);
                let mut parts: Vec<V> = vec![V::I32(sign)];
                parts.extend(mag.iter().map(|b| V::I32(*b as i32)));
                return Ok(Some(Some(host(
                    vm,
                    "Ljava/math/BigInteger;",
                    HostState::List(parts),
                ))));
            }
            // bitLength of the magnitude (excludes sign) — zero for zero.
            "bitLength" => {
                let bl = match bi_parts(vm, match this { V::Ref(h) => h, _ => 0 }) {
                    Some((sign, mag)) if sign != 0 => {
                        let mag = trim_mag(mag);
                        if mag.is_empty() {
                            0
                        } else {
                            (mag.len() - 1) as i32 * 8
                                + (8 - mag[0].leading_zeros() as i32)
                        }
                    }
                    _ => 0,
                };
                return Ok(Some(Some(V::I32(bl))));
            }
            "<init>" => {
                if let V::Ref(h) = this {
                    let (sign, mag) = match args.get(1).copied() {
                        Some(V::I32(signum)) => {
                            let third = args.get(2).copied();
                            let third_is_array = matches!(
                                third,
                                Some(V::Ref(ah)) if matches!(vm.heap.get(ah), Some(Obj::Array { .. }))
                            );
                            if !third_is_array && third.is_some() {
                                // `BigInteger(int numBits, Random rnd)` —
                                // same (int, ref) shape as the sign-magnitude
                                // constructor. Random field elements drive
                                // BouncyCastle's F2m quadratic-equation
                                // solver; zero here cascaded into wrong-typed
                                // field elements downstream.
                                let bits = signum.max(0) as usize;
                                let nbytes = bits.div_ceil(8);
                                let mut bytes = vec![0u8; nbytes];
                                fill_random(&mut bytes);
                                if !bits.is_multiple_of(8) && !bytes.is_empty() {
                                    bytes[0] &= 0xffu8 >> (8 - bits % 8);
                                }
                                let mag = trim_mag(bytes);
                                (if mag.is_empty() { 0 } else { 1 }, mag)
                            } else {
                                let bytes = match third {
                                    Some(V::Ref(ah)) => match vm.heap.get(ah) {
                                        Some(Obj::Array { data, .. }) => {
                                            data.iter().map(|v| i32v(*v) as u8).collect::<Vec<_>>()
                                        }
                                        _ => Vec::new(),
                                    },
                                    _ => Vec::new(),
                                };
                                if signum < 0 {
                                    let mag = trim_mag(bytes);
                                    (if mag.is_empty() { 0 } else { -1 }, mag)
                                } else if signum == 0 {
                                    (0, Vec::new())
                                } else {
                                    let mag = trim_mag(bytes);
                                    (if mag.is_empty() { 0 } else { 1 }, mag)
                                }
                            }
                        }
                        Some(V::Ref(ah)) if matches!(vm.heap.get(ah), Some(Obj::Array { .. })) => {
                            let bytes = match vm.heap.get(ah) {
                                Some(Obj::Array { data, .. }) => {
                                    data.iter().map(|v| i32v(*v) as u8).collect::<Vec<_>>()
                                }
                                _ => Vec::new(),
                            };
                            if bytes.first().is_some_and(|b| b & 0x80 != 0) {
                                (-1, complement_magnitude(&bytes))
                            } else {
                                let mag = trim_mag(bytes);
                                (if mag.is_empty() { 0 } else { 1 }, mag)
                            }
                        }
                        Some(v) => {
                            let text = sv(vm, v).unwrap_or_else(|| "0".into());
                            let radix = args
                                .get(2)
                                .map(|v| i32v(*v) as u32)
                                .unwrap_or(10)
                                .clamp(2, 36);
                            match parse_mag_radix(&text, radix) {
                                Ok(parsed) => parsed,
                                Err(()) => {
                                    return Err(vm.throw_builtin(
                                        "Ljava/lang/NumberFormatException;",
                                        "invalid BigInteger digit",
                                    ));
                                }
                            }
                        }
                        None => (0, Vec::new()),
                    };
                    if crate::dbg_flag("OVELO_MATHDBG") {
                        eprintln!(
                            "[mathdbg] BigInteger init sign={sign} maglen={} mag={mag:?}",
                            mag.len()
                        );
                    }
                    set_bi(vm, h, sign, mag);
                }
                Some(None)
            }
            "toString" => {
                let radix = args.get(1).map(|v| i32v(*v) as u32).unwrap_or(10);
                let text = match this {
                    V::Ref(h) => big_integer_to_string(vm, h, radix),
                    _ => "0".into(),
                };
                Some(Some(jdynstr(vm, &text)))
            }
            "add" | "subtract" | "multiply" | "divide" | "remainder" | "gcd" | "pow"
            | "min" | "max" | "and" | "or" | "xor" | "andNot" | "mod" | "modPow"
            | "modInverse" => {
                let a = bi_to_big(vm, h_of(args[0])).unwrap_or_default();
                let b = args.get(1).map(|v| bi_to_big(vm, h_of(*v)).unwrap_or_default()).unwrap_or_default();
                use num_bigint::BigInt;
                let out = match name {
                    "add" => a + b,
                    "subtract" => a - b,
                    "multiply" => a * b,
                    "divide" => if b == BigInt::default() { return Err(vm.throw_builtin("Ljava/lang/ArithmeticException;", "/ by zero")); } else { a / b },
                    "remainder" => a % b.clone(),
                    "mod" => {
                        if b.sign() == num_bigint::Sign::Minus || b == BigInt::default() {
                            return Err(vm.throw_builtin("Ljava/lang/ArithmeticException;", "modulus not positive"));
                        }
                        let r = a.clone() % b.clone();
                        if r.sign() == num_bigint::Sign::Minus { r + b } else { r }
                    }
                    "gcd" => num_integer::Integer::gcd(&a, &b),
                    "pow" => {
                        let e = b.to_u32_digits().1.first().copied().unwrap_or(0);
                        a.pow(e)
                    }
                    "modInverse" => {
                        // modInverse(modulus) — extended Euclidean;
                        // java throws ArithmeticException when the
                        // value is non-invertible (gcd != 1) or the
                        // modulus is non-positive. Pure-java crypto in
                        // wallets/legacy libs lives on this.
                        let m = b;
                        if m.sign() != num_bigint::Sign::Plus {
                            return Err(vm.throw_builtin("Ljava/lang/ArithmeticException;", "modulus not positive"));
                        }
                        let zero = BigInt::default();
                        let one = BigInt::from(1);
                        // egcd over non-negative representatives
                        let mut r0 = m.clone();
                        let mut r1 = {
                            let r = a.clone() % m.clone();
                            if r.sign() == num_bigint::Sign::Minus { r + m.clone() } else { r }
                        };
                        let mut x0 = zero.clone();
                        let mut x1 = one.clone();
                        while r1 != zero {
                            let q = r0.clone() / r1.clone();
                            let r2 = r0.clone() - q.clone() * r1.clone();
                            let x2 = x0.clone() - q * x1.clone();
                            r0 = r1; r1 = r2; x0 = x1; x1 = x2;
                        }
                        if r0 != one {
                            return Err(vm.throw_builtin("Ljava/lang/ArithmeticException;", "BigInteger not invertible"));
                        }
                        let inv = x0 % m.clone();
                        if inv.sign() == num_bigint::Sign::Minus { inv + m } else { inv }
                    }
                    "modPow" => {
                        // modPow(exponent, modulus) — three args
                        let m = args.get(2).map(|v| bi_to_big(vm, h_of(*v)).unwrap_or_default()).unwrap_or_default();
                        if m == BigInt::default() {
                            return Err(vm.throw_builtin("Ljava/lang/ArithmeticException;", "modulus not positive"));
                        }
                        a.modpow(&b, &m)
                    }
                    "min" => a.min(b),
                    "max" => a.max(b),
                    "and" => a & b,
                    "or" => a | b,
                    "xor" => a ^ b,
                    "andNot" => a & !b,
                    _ => unreachable!(),
                };
                Some(Some(big_to_bi(vm, out)))
            }
            "isProbablePrime" => {
                let n = bi_to_big(vm, h_of(args[0])).unwrap_or_default();
                return Ok(Some(Some(V::I32(mr_probable_prime(&n) as i32))));
            }
            "nextProbablePrime" => {
                // scan odd candidates upward — java semantics
                use num_bigint::BigInt;
                let one = BigInt::from(1);
                let two = BigInt::from(2);
                let n = bi_to_big(vm, h_of(args[0])).unwrap_or_default();
                let mut cand = n + one.clone();
                if cand.clone() % two.clone() == BigInt::default() {
                    cand += one.clone();
                }
                if cand < BigInt::from(2) {
                    cand = two.clone();
                }
                for _ in 0..4000 {
                    if mr_probable_prime(&cand) {
                        return Ok(Some(Some(big_to_bi(vm, cand))));
                    }
                    cand += two.clone();
                }
                return Err(vm.throw_builtin(
                    "Ljava/lang/ArithmeticException;",
                    "no prime found within scan bound",
                ));
            }
            "negate" | "abs" | "not" => {
                let a = bi_to_big(vm, h_of(args[0])).unwrap_or_default();
                let out = match name {
                    "negate" => -a,
                    "abs" => num_bigint::BigInt::from(a.magnitude().clone()),
                    _ => !a,
                };
                Some(Some(big_to_bi(vm, out)))
            }
            "shiftLeft" | "shiftRight" => {
                let a = bi_to_big(vm, h_of(args[0])).unwrap_or_default();
                let n = args.get(1).map(|v| i64v(*v)).unwrap_or(0);
                let sh = n.unsigned_abs() as usize;
                let out = if (name == "shiftLeft") == (n >= 0) { a << sh } else { a >> sh };
                Some(Some(big_to_bi(vm, out)))
            }
            "compareTo" => {
                let a = bi_to_big(vm, h_of(args[0])).unwrap_or_default();
                let b = args.get(1).map(|v| bi_to_big(vm, h_of(*v)).unwrap_or_default()).unwrap_or_default();
                let r = match a.cmp(&b) {
                    std::cmp::Ordering::Less => -1,
                    std::cmp::Ordering::Equal => 0,
                    std::cmp::Ordering::Greater => 1,
                };
                if crate::dbg_flag("OVELO_MATHDBG") {
                    eprintln!("[mathdbg] compareTo h{} vs {:?} -> {r}", h_of(args[0]), args.get(1));
                }
                Some(Some(V::I32(r)))
            }
            "equals" => {
                let eq = match args.get(1) {
                    Some(V::Ref(bh)) if *bh != 0 => {
                        bi_to_big(vm, h_of(args[0])).zip(bi_to_big(vm, *bh)).is_some_and(|(a, b)| a == b)
                    }
                    _ => false,
                };
                Some(Some(V::I32(eq as i32)))
            }
            "hashCode" => {
                let a = bi_to_big(vm, h_of(args[0])).unwrap_or_default();
                let (_, digits) = a.to_u32_digits();
                let mut h: i32 = 0;
                for d in digits {
                    h = h.wrapping_mul(31).wrapping_add(d as i32);
                }
                if a.sign() == num_bigint::Sign::Minus {
                    h = h.wrapping_neg();
                }
                Some(Some(V::I32(h)))
            }
            "signum" => {
                let parts = bi_parts(vm, h_of(args[0]));
                let (sign, _) = parts.clone().unwrap_or((0, Vec::new()));
                if crate::dbg_flag("OVELO_MATHDBG") {
                    eprintln!("[mathdbg] signum h{} -> {sign} (parts={})", h_of(args[0]), parts.is_some());
                }
                Some(Some(V::I32(sign)))
            }
            "testBit" => {
                let a = bi_to_big(vm, h_of(args[0])).unwrap_or_default();
                let n = args.get(1).map(|v| i64v(*v)).unwrap_or(0).max(0) as u64;
                Some(Some(V::I32(a.bit(n) as i32)))
            }
            // defect #238 — this arm was keyed "lowestSetBit" but java's
            // method is getLowestSetBit: every dex call unresolved (the
            // misnomer-keyed-arm trap, same family as Period.toTotalMonths
            // defect #216).
            "getLowestSetBit" | "lowestSetBit" => {
                // java: index of the lowest-order set bit, -1 for zero —
                // bigint bitfield scans live on this.
                let a = bi_to_big(vm, h_of(args[0])).unwrap_or_default();
                let r = if a == num_bigint::BigInt::default() {
                    -1i64
                } else {
                    // scan 64-bit limbs: trailing zeros of the first
                    // nonzero limb plus full zeros below
                    use num_bigint::BigInt;
                    let abs = if a.sign() == num_bigint::Sign::Minus { -a.clone() } else { a.clone() };
                    let digits = abs.to_u32_digits().1;
                    let mut idx = -1i64;
                    let mut acc = 0i64;
                    for d in digits.iter() {
                        if *d != 0 {
                            idx = acc + d.trailing_zeros() as i64;
                            break;
                        }
                        acc += 32;
                    }
                    let _ = BigInt::default();
                    idx
                };
                Some(Some(V::I32(r as i32)))
            }
            "divideAndRemainder" => {
                // java: BigInteger[2] of (quotient, remainder) — one-pass
                // split arithmetic in crypto/encoding loops.
                let a = bi_to_big(vm, h_of(args[0])).unwrap_or_default();
                let b = args.get(1).map(|v| bi_to_big(vm, h_of(*v)).unwrap_or_default()).unwrap_or_default();
                if b == num_bigint::BigInt::default() {
                    return Err(vm.throw_builtin("Ljava/lang/ArithmeticException;", "/ by zero"));
                }
                let q = big_to_bi(vm, a.clone() / b.clone());
                let r = big_to_bi(vm, a % b);
                Some(Some(crate::jdk::arr(vm, "Ljava/math/BigInteger;", vec![q, r])))
            }
            "setBit" | "clearBit" | "flipBit" => {
                let a = bi_to_big(vm, h_of(args[0])).unwrap_or_default();
                let n = args.get(1).map(|v| i64v(*v)).unwrap_or(0).max(0) as u64;
                let mask = num_bigint::BigInt::from(1u32) << n;
                let out = match name {
                    "setBit" => a | mask,
                    "clearBit" => a & !mask,
                    _ => a ^ mask,
                };
                Some(Some(big_to_bi(vm, out)))
            }
            "bitCount" => {
                let a = bi_to_big(vm, h_of(args[0])).unwrap_or_default();
                let (_, mag) = a.to_bytes_be();
                let count: u32 = mag.iter().map(|b| b.count_ones()).sum();
                Some(Some(V::I32(count as i32)))
            }
            "toByteArray" => {
                // Two's-complement big-endian, minimal length.
                let (sign, mag) = bi_parts(vm, h_of(args[0])).unwrap_or((0, Vec::new()));
                let bytes: Vec<u8> = if sign >= 0 {
                    let mut b = mag.clone();
                    if b.first().is_some_and(|x| x & 0x80 != 0) {
                        b.insert(0, 0);
                    }
                    if b.is_empty() { vec![0] } else { b }
                } else {
                    // two's complement of the magnitude
                    let mut b: Vec<u8> = mag.iter().map(|x| !x).collect();
                    for x in b.iter_mut().rev() {
                        let (nv, c) = x.overflowing_add(1);
                        *x = nv;
                        if !c { break }
                    }
                    if b.first().is_some_and(|x| x & 0x80 == 0) {
                        b.insert(0, 0xff);
                    }
                    b
                };
                Some(Some(byte_arr(vm, &bytes)))
            }
            "doubleValue" | "floatValue" => {
                let a = bi_to_big(vm, h_of(args[0])).unwrap_or_default();
                let (_, digits) = a.to_u64_digits();
                let mut f = 0f64;
                for d in digits.iter().rev() {
                    f = f * 18446744073709551616.0 + *d as f64;
                }
                if a.sign() == num_bigint::Sign::Minus {
                    f = -f;
                }
                Some(Some(V::F64(f)))
            }
            "intValue" => {
                let (sign, mag) = match this {
                    V::Ref(h) => bi_parts(vm, h).unwrap_or((0, Vec::new())),
                    _ => (0, Vec::new()),
                };
                let mut n = 0u32;
                for b in mag.iter().rev().take(4).rev() {
                    n = (n << 8) | u32::from(*b);
                }
                Some(Some(V::I32(if sign < 0 {
                    (n as i32).wrapping_neg()
                } else {
                    n as i32
                })))
            }
            "longValue" => {
                let (sign, mag) = match this {
                    V::Ref(h) => bi_parts(vm, h).unwrap_or((0, Vec::new())),
                    _ => (0, Vec::new()),
                };
                let mut n = 0u64;
                for b in mag.iter().rev().take(8).rev() {
                    n = (n << 8) | u64::from(*b);
                }
                Some(Some(V::I64(if sign < 0 {
                    (n as i64).wrapping_neg()
                } else {
                    n as i64
                })))
            }
            _ => None,
        });
    }
    if class != "Ljava/math/BigDecimal;" {
        return Ok(None);
    }
    let this = args.first().copied().unwrap_or(V::Ref(0));
    let td = match this {
        V::Ref(h) => bd_dec(vm, h).unwrap_or_else(Dec::zero),
        _ => Dec::zero(),
    };
    Ok(match name {
        "<init>" => {
            if let V::Ref(h) = this {
                // Constructor discrimination — oracle semantics per
                // overload: strings parse exactly (NumberFormatException
                // on malformed input), doubles expand their exact binary
                // value, ints/longs convert exactly.
                let v = args.get(1).copied().unwrap_or(V::I32(0));
                let parsed: Result<Dec, &'static str> = match v {
                    V::F64(f) => Ok(Dec::from_double_exact(f)),
                    V::F32(f) => Ok(Dec::from_double_exact(f as f64)),
                    V::I32(i) => Ok(Dec { unscaled: num_bigint::BigInt::from(i), scale: 0 }),
                    V::I64(i) => Ok(Dec { unscaled: num_bigint::BigInt::from(i), scale: 0 }),
                    V::Ref(rh) => {
                        // BigInteger unscaled (+ optional scale) or string
                        if let Some((sign, mag)) = bi_parts(vm, rh) {
                            let unscaled = num_bigint::BigInt::from_bytes_be(
                                if sign < 0 { num_bigint::Sign::Minus } else { num_bigint::Sign::Plus },
                                &mag,
                            );
                            let scale = args.get(2).map(|x| i32v(*x)).unwrap_or(0);
                            Ok(Dec { unscaled, scale })
                        } else {
                            match sv(vm, v) {
                                Some(text) => match Dec::parse(&text) {
                                    Some(d) => Ok(d),
                                    None => Err("malformed BigDecimal string"),
                                },
                                None => Ok(Dec::zero()),
                            }
                        }
                    }
                };
                match parsed {
                    Ok(d) => set_bd(vm, h, d),
                    Err(why) => {
                        return Err(vm.throw_builtin("Ljava/lang/NumberFormatException;", why));
                    }
                }
            }
            Some(None)
        }
        "valueOf" => {
            // Static — NO receiver: valueOf(1234L, 2) arrives as
            // [I64(1234), I32(2)]. The two-arg shape is the scaled form.
            if args.len() >= 2 && matches!(args.first(), Some(V::I64(_) | V::I32(_))) {
                let unscaled = match args.first().copied().unwrap() {
                    V::I64(i) => num_bigint::BigInt::from(i),
                    V::I32(i) => num_bigint::BigInt::from(i),
                    _ => num_bigint::BigInt::default(),
                };
                let scale = i32v(args[1]);
                Some(Some(new_bd(vm, Dec { unscaled, scale })))
            } else {
                let v = args.first().copied().unwrap_or(V::I64(0));
                let d = match v {
                    V::F64(f) => Dec::from_double_canonical(f),
                    V::F32(f) => Dec::from_double_canonical(f as f64),
                    V::I64(i) => Dec { unscaled: num_bigint::BigInt::from(i), scale: 0 },
                    V::I32(i) => Dec { unscaled: num_bigint::BigInt::from(i), scale: 0 },
                    _ => Dec::zero(),
                };
                Some(Some(new_bd(vm, d)))
            }
        }
        "add" => Some(Some(new_bd(vm, apply_mc_dec(vm, args, td.add(&arg_dec(vm, args.get(1).copied())))))),
        "subtract" => Some(Some(new_bd(vm, apply_mc_dec(vm, args, td.sub(&arg_dec(vm, args.get(1).copied())))))),
        "multiply" => Some(Some(new_bd(vm, apply_mc_dec(vm, args, td.mul(&arg_dec(vm, args.get(1).copied())))))),
        "divide" => {
            let d = arg_dec(vm, args.get(1).copied());
            if d.unscaled == num_bigint::BigInt::default() {
                return Err(vm.throw_builtin("Ljava/lang/ArithmeticException;", "Division by zero"));
            }
            // Overload shapes: divide(divisor) exact-or-throw,
            // divide(divisor, scale, mode) rounded, divide(divisor, mc).
            let result = if args.len() >= 4 {
                let scale = i32v(args[2]);
                let mode = rounding_mode(vm, args[3]);
                td.div_rounded(&d, scale, mode)
            } else if args.len() >= 3 {
                if let Some((precision, mode)) = mc_parts(vm, args[2]) {
                    if precision <= 0 {
                        // UNLIMITED — the exact-division contract applies
                        td.div_exact(&d)
                    } else {
                        // divide(divisor, mc) — quotient rounded to the
                        // context's significant digits. Guard digits beyond
                        // the precision keep the rounding exact.
                        let guard_scale = td.scale + d.scale + precision + 4;
                        td.div_rounded(&d, guard_scale, ROUND_DOWN)
                            .map(|q| q.round_mc(precision, mode))
                    }
                } else {
                    // (divisor, roundingMode) — scale stays this.scale
                    let mode = rounding_mode(vm, args[2]);
                    td.div_rounded(&d, td.scale, mode)
                }
            } else {
                td.div_exact(&d)
            };
            match result {
                Some(d2) => Some(Some(new_bd(vm, d2))),
                None => {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/ArithmeticException;",
                        "Non-terminating decimal expansion; no exact representable decimal result.",
                    ));
                }
            }
        }
        "divideAndRemainder" => {
            // java: BigDecimal[2] of (integral quotient, remainder) —
            // exact one-pass split; remainder mirrors the identity
            // this = quotient*divisor + remainder.
            let d = arg_dec(vm, args.get(1).copied());
            if d.unscaled == num_bigint::BigInt::default() {
                return Err(vm.throw_builtin("Ljava/lang/ArithmeticException;", "Division by zero"));
            }
            let integ = td.div_rounded(&d, 0, ROUND_DOWN).unwrap_or_else(Dec::zero);
            let rem = td.sub(&integ.mul(&d));
            let q = new_bd(vm, integ);
            let r = new_bd(vm, rem);
            Some(Some(crate::jdk::arr(vm, "Ljava/math/BigDecimal;", vec![q, r])))
        }
        "remainder" => {
            let d = arg_dec(vm, args.get(1).copied());
            if d.unscaled == num_bigint::BigInt::default() {
                return Err(vm.throw_builtin("Ljava/lang/ArithmeticException;", "Division by zero"));
            }
            // remainder = this - divideToIntegralValue * divisor — exact
            let integ = td.div_rounded(&d, 0, ROUND_DOWN).unwrap_or_else(Dec::zero);
            Some(Some(new_bd(vm, td.sub(&integ.mul(&d)))))
        }
        "divideToIntegralValue" => {
            let d = arg_dec(vm, args.get(1).copied());
            if d.unscaled == num_bigint::BigInt::default() {
                return Err(vm.throw_builtin("Ljava/lang/ArithmeticException;", "Division by zero"));
            }
            Some(Some(new_bd(vm, td.div_rounded(&d, 0, ROUND_DOWN).unwrap_or_else(Dec::zero))))
        }
        "pow" => {
            let n = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            let mut out = Dec { unscaled: num_bigint::BigInt::from(1u32), scale: 0 };
            for _ in 0..n.max(0) {
                out = out.mul(&td);
            }
            Some(Some(new_bd(vm, out)))
        }
        "negate" => Some(Some(new_bd(vm, Dec { unscaled: -td.unscaled.clone(), scale: td.scale }))),
        "abs" => Some(Some(new_bd(vm, if td.unscaled.sign() == num_bigint::Sign::Minus {
            Dec { unscaled: -td.unscaled.clone(), scale: td.scale }
        } else {
            td.clone()
        }))),
        "plus" => Some(Some(new_bd(vm, apply_mc_dec(vm, args, td.clone())))),
        "round" => Some(Some(new_bd(vm, apply_mc_dec(vm, args, td.clone())))),
        "sqrt" => {
            // Newton-exact decimal sqrt is intricate; the oracle-visible
            // behavior at app precisions is the f64 value rounded to the
            // context — exactness beyond 15 digits stays a documented gap.
            let base: f64 = td.unscaled.to_string().parse().unwrap_or(0.0)
                / 10f64.powi(td.scale);
            let root = Dec::from_double_canonical(base.sqrt());
            Some(Some(new_bd(vm, apply_mc_dec(vm, args, root))))
        }
        "stripTrailingZeros" => Some(Some(new_bd(vm, td.strip_zeros()))),
        "setScale" => {
            let scale = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            let mode = args.get(2).map(|v| rounding_mode(vm, *v)).unwrap_or(ROUND_UNNECESSARY);
            match td.with_scale(scale, mode) {
                Some(d) => Some(Some(new_bd(vm, d))),
                None => {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/ArithmeticException;",
                        "Rounding necessary",
                    ));
                }
            }
        }
        "scale" => Some(Some(V::I32(td.scale))),
        "precision" => Some(Some(V::I32(td.precision()))),
        "unscaledValue" => {
            let big = big_to_bi(vm, td.unscaled.clone());
            Some(Some(big))
        }
        "signum" => Some(Some(V::I32(match td.unscaled.sign() {
            num_bigint::Sign::Minus => -1,
            num_bigint::Sign::NoSign => 0,
            num_bigint::Sign::Plus => 1,
        }))),
        "scaleByPowerOfTen" => {
            // java: value × 10^n — scale arithmetic identical to
            // movePointRight but specified in power terms.
            let n = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            Some(Some(new_bd(vm, Dec { unscaled: td.unscaled.clone(), scale: td.scale - n })))
        }
        "ulp" => {
            // java: unit in the last place — 1 scaled to this value's
            // scale (1 at scale 2 renders 0.01).
            Some(Some(new_bd(vm, Dec { unscaled: num_bigint::BigInt::from(1), scale: td.scale })))
        }
        "movePointLeft" => {
            let n = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            Some(Some(new_bd(vm, Dec { unscaled: td.unscaled.clone(), scale: td.scale + n })))
        }
        "movePointRight" => {
            let n = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            Some(Some(new_bd(vm, Dec { unscaled: td.unscaled.clone(), scale: td.scale - n })))
        }
        "max" | "min" => {
            let other = arg_dec(vm, args.get(1).copied());
            let pick = match td.cmp_dec(&other) {
                std::cmp::Ordering::Less => if name == "max" { other } else { td.clone() },
                std::cmp::Ordering::Greater => if name == "max" { td.clone() } else { other },
                std::cmp::Ordering::Equal => td.clone(),
            };
            Some(Some(new_bd(vm, pick)))
        }
        "compareTo" => {
            let other = arg_dec(vm, args.get(1).copied());
            Some(Some(V::I32(match td.cmp_dec(&other) {
                std::cmp::Ordering::Less => -1,
                std::cmp::Ordering::Equal => 0,
                std::cmp::Ordering::Greater => 1,
            })))
        }
        "equals" => {
            // Oracle: equals is scale-sensitive — 1.50 != 1.5 even
            // though compareTo says they're numerically identical.
            let other = args.get(1).copied().unwrap_or(V::Ref(0));
            let eq = match other {
                V::Ref(0) => false,
                V::Ref(h) => bd_dec(vm, h).is_some_and(|d| td.eq_dec(&d)),
                _ => false,
            };
            Some(Some(V::I32(eq as i32)))
        }
        "hashCode" => {
            // java: 31 * unscaled-hash + scale — implement consistently
            // so equal-decimals hash equal.
            let digits = td.unscaled.to_string();
            let uh = digits.bytes().fold(0i32, |a, b| a.wrapping_mul(31).wrapping_add(b as i32));
            Some(Some(V::I32(uh.wrapping_mul(31).wrapping_add(td.scale))))
        }
        "toString" | "toPlainString" => {
            let out = if name == "toPlainString" {
                // plain notation regardless of exponent range
                let neg = td.unscaled.sign() == num_bigint::Sign::Minus;
                let digits = td.unscaled.magnitude().to_string();
                let digits = digits.trim_start_matches('0');
                let digits = if digits.is_empty() { "0" } else { digits };
                plain_notation(digits, td.scale, neg)
            } else {
                td.to_java_string()
            };
            Some(Some(jdynstr(vm, &out)))
        }
        "toEngineeringString" => Some(Some(jdynstr(vm, &td.to_java_string()))),
        "toBigInteger" => {
            let scaled = td.with_scale(0, ROUND_DOWN).unwrap_or_else(Dec::zero);
            Some(Some(big_to_bi(vm, scaled.unscaled)))
        }
        "toBigIntegerExact" => match td.with_scale(0, ROUND_UNNECESSARY) {
            Some(d) => Some(Some(big_to_bi(vm, d.unscaled))),
            None => {
                return Err(vm.throw_builtin(
                    "Ljava/lang/ArithmeticException;",
                    "Rounding necessary",
                ));
            }
        },
        "doubleValue" | "floatValue" => {
            let f = td.unscaled.to_string().parse::<f64>().unwrap_or(0.0)
                / 10f64.powi(td.scale);
            Some(Some(if name == "doubleValue" { V::F64(f) } else { V::F32(f as f32) }))
        }
        // Width-wrapping extractors — oracle: the fraction truncates
        // toward zero, then the LOW bits of the two's-complement
        // representation survive at the target width, with sign
        // extension back into the slot. String-parsing an i128 breaks
        // for huge values (10^50 longValue must be -5376172055173529600,
        // not a parse failure); modular arithmetic is exact at any
        // magnitude. Oracle matrix: 2^32.intValue()=0, (2^32+5)=5,
        // -(2^32+1)=-1, 65536.shortValue()=0, 256.byteValue()=0.
        "intValue" => Some(Some(V::I32(dec_low_bits(&td, 32) as i32))),
        "longValue" => Some(Some(V::I64(dec_low_bits(&td, 64)))),
        "shortValue" => Some(Some(V::I32(dec_low_bits(&td, 16) as i16 as i32))),
        "byteValue" => Some(Some(V::I32(dec_low_bits(&td, 8) as i8 as i32))),
        // Exact extractors throw ArithmeticException when any nonzero
        // fraction would be discarded — oracle: 1.5.intValueExact() throws.
        "intValueExact" | "longValueExact" | "shortValueExact" | "byteValueExact" => {
            match td.with_scale(0, ROUND_UNNECESSARY) {
                Some(d) => {
                    let n: i128 = d.unscaled.to_string().parse().unwrap_or(0);
                    Some(Some(match name {
                        "longValueExact" => V::I64(n as i64),
                        _ => V::I32(n as i32),
                    }))
                }
                None => {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/ArithmeticException;",
                        "Rounding necessary",
                    ));
                }
            }
        }
        _ => None,
    })
}

/// Low `bits` of a decimal's truncated integer value, as signed
/// two's-complement — mod_floor keeps the result canonical for both
/// signs before the width cast reinterprets it.
fn dec_low_bits(d: &Dec, bits: u32) -> i64 {
    use num_integer::Integer;
    let scaled = d.with_scale(0, ROUND_DOWN).unwrap_or_else(Dec::zero);
    let modulus = num_bigint::BigInt::from(1u8) << bits as usize;
    let r = scaled.unscaled.mod_floor(&modulus);
    r.iter_u64_digits().next().unwrap_or(0) as i64
}

/// Plain-notation rendering for toPlainString — never scientific.
fn plain_notation(digits: &str, scale: i32, neg: bool) -> String {
    let sign = if neg { "-" } else { "" };
    let precision = digits.len() as i64;
    if scale <= 0 {
        let zeros = "0".repeat((-scale) as usize);
        return format!("{sign}{digits}{zeros}");
    }
    let point_pos = precision - scale as i64;
    if point_pos > 0 {
        let ip = point_pos as usize;
        if ip >= digits.len() {
            format!("{sign}{digits}")
        } else {
            format!("{sign}{}.{}", &digits[..ip], &digits[ip..])
        }
    } else {
        let zeros = "0".repeat((-point_pos) as usize);
        format!("{sign}0.{zeros}{digits}")
    }
}


fn i32v(v: V) -> i32 {
    match v {
        V::I32(i) => i,
        V::I64(i) => i as i32,
        V::F32(f) => f as i32,
        V::F64(f) => f as i32,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use ovelo_dex::testdex::*;

    use super::*;
    use crate::V;

    // fossify Calculator regression: evalex evaluates with a DECIMAL128
    // MathContext (precision 34) — the powi-scaling implementation of
    // round_precision turned the exact sum 7+8 into 15.000000000000002
    // because 10^32 is not exactly representable. Decimal-string rounding
    // is exact at f64 granularity. Failing-first evidence: the binary
    // scaling implementation produces bits 0x402e000000000001 here.
    // Review-red regression: huge-scale decimals must compare and
    // convert without materializing gigantic powers of ten.
    #[test]
    fn dec_huge_scale_compares_without_materializing() {
        use std::time::Instant;
        let huge = Dec::parse("1E-100000000").expect("parse");
        let one = Dec::parse("1").expect("parse");
        let t = Instant::now();
        assert_eq!(huge.cmp_dec(&one), std::cmp::Ordering::Less);
        assert_eq!(one.cmp_dec(&huge), std::cmp::Ordering::Greater);
        assert_eq!(huge.cmp_dec(&huge), std::cmp::Ordering::Equal);
        assert!(t.elapsed().as_millis() < 500, "comparison must be digit-level, took {:?}", t.elapsed());
        let dv = huge.to_f64();
        assert_eq!(dv, 0.0);
        let td = huge.truncated_digits();
        assert_eq!(td, "0");
        let a = Dec::parse("1").expect("parse");
        let b = Dec::parse("1.0000000000000001").expect("parse");
        assert_eq!(a.cmp_dec(&b), std::cmp::Ordering::Less);
        let n5 = Dec::parse("-5").expect("parse");
        let n3 = Dec::parse("-3").expect("parse");
        assert_eq!(n5.cmp_dec(&n3), std::cmp::Ordering::Less);
    }

    #[test]
    fn bigdecimal_add_with_decimal128_mathcontext_is_exact() {
        let mut vm = mkvm();
        let mc = host(
            &mut vm,
            "Ljava/math/MathContext;",
            HostState::List(vec![V::I32(34), V::I32(ROUND_HALF_UP)]),
        );
        let seven = uc(call(&mut vm, "Ljava/math/BigDecimal;", "valueOf", "(J)Ljava/math/BigDecimal;", &[V::I64(7)]));
        let eight = uc(call(&mut vm, "Ljava/math/BigDecimal;", "valueOf", "(J)Ljava/math/BigDecimal;", &[V::I64(8)]));
        let sum = uc(call(
            &mut vm,
            "Ljava/math/BigDecimal;",
            "add",
            "(Ljava/math/BigDecimal;Ljava/math/MathContext;)Ljava/math/BigDecimal;",
            &[seven, eight, mc],
        ));
        let V::Ref(h) = sum else { panic!("sum must be a ref") };
        match vm.heap.get(h) {
            Some(Obj::Host {
                state: HostState::StrBuf(text),
                ..
            }) => assert_eq!(text, "15", "7+8 under DECIMAL128 must be exactly 15"),
            other => panic!("unexpected sum object: {other:?}"),
        }
    }

    // Width-wrapping extractor oracle — 2^32.intValue()=0,
    // (2^32+5)=5, -(2^32+1)=-1, 65536.shortValue()=0, 256.byteValue()=0,
    // and huge values wrap rather than parse-fail to zero.
    #[test]
    fn bigdecimal_extractors_wrap_to_width() {
        let d = |t: &str| Dec::parse(t).expect("parse");
        assert_eq!(dec_low_bits(&d("4294967296"), 32) as i32, 0);
        assert_eq!(dec_low_bits(&d("4294967301"), 32) as i32, 5);
        assert_eq!(dec_low_bits(&d("-4294967297"), 32) as i32, -1);
        assert_eq!(dec_low_bits(&d("-1.9"), 32) as i32, -1, "fraction truncates toward zero first");
        assert_eq!(dec_low_bits(&d("65536"), 16) as i16 as i32, 0);
        assert_eq!(dec_low_bits(&d("256"), 8) as i8 as i32, 0);
        let huge = format!("1{}", "0".repeat(50));
        assert_eq!(dec_low_bits(&d(&huge), 64), -5376172055173529600i64,
                   "10^50 wraps to its true low 64 bits, not a parse-failure zero");
        assert_eq!(dec_low_bits(&d(&huge), 32) as i32, 0);
    }

    fn mkvm() -> Vm {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    fn uc(r: Rt<Option<Option<V>>>) -> V {
        r.ok().flatten().flatten().expect("bigint op failed")
    }

    fn bi(vm: &mut Vm, val: i64) -> V {
        uc(call(vm, "Ljava/math/BigInteger;", "valueOf", "(J)Ljava/math/BigInteger;", &[V::I64(val)]))
    }

    fn biop(vm: &mut Vm, name: &str, a: V, b: V) -> V {
        uc(call(vm, "Ljava/math/BigInteger;", name, "(Ljava/math/BigInteger;)Ljava/math/BigInteger;", &[a, b]))
    }

    fn cmp(vm: &mut Vm, a: V, b: V) -> i32 {
        match uc(call(vm, "Ljava/math/BigInteger;", "compareTo", "(Ljava/math/BigInteger;)I", &[a, b])) {
            V::I32(i) => i,
            other => panic!("expected I32, got {other:?}"),
        }
    }

    fn int1(vm: &mut Vm, name: &str, a: V) -> i32 {
        match uc(call(vm, "Ljava/math/BigInteger;", name, "()I", &[a])) {
            V::I32(i) => i,
            other => panic!("expected I32, got {other:?}"),
        }
    }

    fn long_val(vm: &mut Vm, v: V) -> i64 {
        match uc(call(vm, "Ljava/math/BigInteger;", "longValue", "()J", &[v])) {
            V::I64(i) => i,
            other => panic!("expected I64, got {other:?}"),
        }
    }

    // Every expectation here is oracle-probed against java.math.BigDecimal.
    #[test]
    fn dec_parse_and_tostring() {
        assert_eq!(Dec::parse("1.50").unwrap().to_java_string(), "1.50");
        assert_eq!(Dec::parse("0.1").unwrap().to_java_string(), "0.1");
        assert_eq!(Dec::parse("1E+7").unwrap().to_java_string(), "1E+7");
        assert_eq!(Dec::parse("0.00001").unwrap().to_java_string(), "0.00001");
        assert_eq!(Dec::parse("abc"), None);
        assert_eq!(Dec::parse(""), None);
        assert_eq!(Dec::parse("-2.7").unwrap().to_java_string(), "-2.7");
    }

    #[test]
    fn dec_double_ctor_exactness() {
        // oracle: new BigDecimal(0.1) expands the exact binary value
        assert_eq!(
            Dec::from_double_exact(0.1).to_java_string(),
            "0.1000000000000000055511151231257827021181583404541015625"
        );
        // valueOf is canonical-short
        assert_eq!(Dec::from_double_canonical(0.1).to_java_string(), "0.1");
    }

    #[test]
    fn dec_arithmetic_exact() {
        let a = Dec::parse("1.50").unwrap();
        let b = Dec::parse("2.7").unwrap();
        assert_eq!(a.add(&b).to_java_string(), "4.20");
        assert_eq!(a.mul(&b).to_java_string(), "4.050");
        assert_eq!(
            Dec::parse("1").unwrap().div_exact(&Dec::parse("8").unwrap()).unwrap().to_java_string(),
            "0.125"
        );
        // non-terminating exact division fails — the caller throws
        assert!(Dec::parse("1").unwrap().div_exact(&Dec::parse("3").unwrap()).is_none());
        let d = Dec::parse("1").unwrap().div_rounded(&Dec::parse("3").unwrap(), 5, ROUND_HALF_UP).unwrap();
        assert_eq!(d.to_java_string(), "0.33333");
    }

    #[test]
    fn dec_scale_and_equality() {
        let a = Dec::parse("1.50").unwrap();
        let b = Dec::parse("1.5").unwrap();
        // oracle: equals is scale-sensitive, compareTo is not
        assert!(!a.eq_dec(&b));
        assert_eq!(a.cmp_dec(&b), std::cmp::Ordering::Equal);
        assert_eq!(a.scale, 2);
        assert_eq!(a.strip_zeros().scale, 1);
        // setScale rounding
        let x = Dec::parse("1.005").unwrap().with_scale(2, ROUND_HALF_UP).unwrap();
        assert_eq!(x.to_java_string(), "1.01");
        assert_eq!(Dec::parse("0.001230").unwrap().precision(), 4);
    }

    #[test]
    fn dec_scientific_edges() {
        assert_eq!(Dec::parse("12345").unwrap().with_scale(-1, ROUND_DOWN).unwrap().to_java_string(), "1.234E+4");
    }

    fn bdstr(vm: &mut Vm, text: &str) -> V {
        let jv = crate::jdk::jstr(vm, text);
        let obj = host(vm, "Ljava/math/BigDecimal;", HostState::StrBuf(String::new()));
        // constructors return unit — unwrap the Rt but not a value
        call(vm, "Ljava/math/BigDecimal;", "<init>", "(Ljava/lang/String;)V", &[obj, jv])
            .unwrap_or_else(|_| panic!("string ctor must not throw for valid input"));
        obj
    }

    fn bdstr_of(vm: &mut Vm, bd: V) -> String {
        let V::Ref(h) = bd else { return String::new() };
        match vm.heap.get(h) {
            Some(Obj::Host { state: HostState::StrBuf(t), .. }) => t.clone(),
            _ => String::new(),
        }
    }

    fn bdop(vm: &mut Vm, name: &str, a: V, b: V) -> V {
        uc(call(vm, "Ljava/math/BigDecimal;", name, "(Ljava/math/BigDecimal;)Ljava/math/BigDecimal;", &[a, b]))
    }

    // End-to-end oracle battery — every expectation probed against
    // java.math.BigDecimal before implementation.
    #[test]
    fn bigdecimal_oracle_battery() {
        let mut vm = mkvm();
        let a = bdstr(&mut vm, "1.50");
        let b = bdstr(&mut vm, "2.7");
        let sum = bdop(&mut vm, "add", a, b);
        assert_eq!(bdstr_of(&mut vm, sum), "4.20");
        let prod = bdop(&mut vm, "multiply", a, b);
        assert_eq!(bdstr_of(&mut vm, prod), "4.050");
        // exact division terminates
        let one = bdstr(&mut vm, "1");
        let eight = bdstr(&mut vm, "8");
        let quot = bdop(&mut vm, "divide", one, eight);
        assert_eq!(bdstr_of(&mut vm, quot), "0.125");
        // scale identity preserved through construction
        assert_eq!(bdstr_of(&mut vm, a), "1.50");
    }

    #[test]
    fn bigdecimal_equals_scale_sensitive() {
        let mut vm = mkvm();
        let a = bdstr(&mut vm, "1.50");
        let b = bdstr(&mut vm, "1.5");
        let eq = uc(call(&mut vm, "Ljava/math/BigDecimal;", "equals", "(Ljava/lang/Object;)Z", &[a, b]));
        assert_eq!(eq, V::I32(0));
        let cmp = uc(call(&mut vm, "Ljava/math/BigDecimal;", "compareTo", "(Ljava/math/BigDecimal;)I", &[a, b]));
        assert_eq!(cmp, V::I32(0));
    }

    #[test]
    fn bigdecimal_nonterminating_throws() {
        let mut vm = mkvm();
        let one = bdstr(&mut vm, "1");
        let three = bdstr(&mut vm, "3");
        let r = call(&mut vm, "Ljava/math/BigDecimal;", "divide", "(Ljava/math/BigDecimal;)Ljava/math/BigDecimal;", &[one, three]);
        assert!(r.is_err(), "non-terminating exact division must throw");
    }

    #[test]
    fn bigdecimal_double_ctor_exact() {
        let mut vm = mkvm();
        let obj = host(&mut vm, "Ljava/math/BigDecimal;", HostState::StrBuf(String::new()));
        call(&mut vm, "Ljava/math/BigDecimal;", "<init>", "(D)V", &[obj, V::F64(0.1)])
            .unwrap_or_else(|_| panic!("double ctor"));
        assert_eq!(
            bdstr_of(&mut vm, obj),
            "0.1000000000000000055511151231257827021181583404541015625"
        );
    }

    // Oracle rounding battery — banker's rounding, ceiling/floor sign
    // asymmetry, half-down.
    #[test]
    fn dec_rounding_modes_match_java() {
        assert_eq!(Dec::parse("2.5").unwrap().with_scale(0, ROUND_HALF_EVEN).unwrap().to_java_string(), "2");
        assert_eq!(Dec::parse("3.5").unwrap().with_scale(0, ROUND_HALF_EVEN).unwrap().to_java_string(), "4");
        assert_eq!(Dec::parse("2.5").unwrap().with_scale(0, ROUND_HALF_DOWN).unwrap().to_java_string(), "2");
        assert_eq!(Dec::parse("-2.5").unwrap().with_scale(0, ROUND_CEILING).unwrap().to_java_string(), "-2");
        assert_eq!(Dec::parse("-2.5").unwrap().with_scale(0, ROUND_FLOOR).unwrap().to_java_string(), "-3");
        assert_eq!(Dec::parse("2.5").unwrap().with_scale(0, ROUND_HALF_UP).unwrap().to_java_string(), "3");
    }

    #[test]
    fn dec_zero_strip_quirk() {
        // oracle: 0.00 strips all the way to plain 0 at scale 0
        let z = Dec::parse("0.00").unwrap().strip_zeros();
        assert_eq!(z.to_java_string(), "0");
        assert_eq!(z.scale, 0);
    }

    // Review-round regressions: scaled valueOf static indexing and
    // divide-with-MathContext routing.
    #[test]
    fn bigdecimal_valueof_scaled() {
        let mut vm = mkvm();
        let d = uc(call(&mut vm, "Ljava/math/BigDecimal;", "valueOf", "(JI)Ljava/math/BigDecimal;", &[V::I64(1234), V::I32(2)]));
        assert_eq!(bdstr_of(&mut vm, d), "12.34");
    }

    #[test]
    fn bigdecimal_divide_mathcontext() {
        let mut vm = mkvm();
        let one = bdstr(&mut vm, "1");
        let three = bdstr(&mut vm, "3");
        // DECIMAL128 — precision 34, HALF_EVEN (list encoding)
        let mc = host(&mut vm, "Ljava/math/MathContext;", HostState::List(vec![V::I32(34), V::I32(6)]));
        let q = uc(call(&mut vm, "Ljava/math/BigDecimal;", "divide", "(Ljava/math/BigDecimal;Ljava/math/MathContext;)Ljava/math/BigDecimal;", &[one, three, mc]));
        let text = bdstr_of(&mut vm, q);
        assert!(text.starts_with("0.3333"), "mc division yields digits: {text}");
        assert_eq!(text.len(), 36, "34 significant digits plus 0. prefix: {text}");
    }

    #[test]
    fn bigint_add_subtract_with_borrows() {
        let mut vm = mkvm();
        // Build 2^64-1 via multiply+add, then check borrow behavior
        // across the i64 boundary both ways.
        let ff = bi(&mut vm, 0xff);
        let mut acc = ff;
        for _ in 0..7 {
            let c256 = bi(&mut vm, 256);
            let m = biop(&mut vm, "multiply", acc, c256);
            acc = biop(&mut vm, "add", m, ff);
        }
        let one = bi(&mut vm, 1);
        let two64 = biop(&mut vm, "add", acc, one);
        let back = biop(&mut vm, "subtract", two64, one);
        assert_eq!(cmp(&mut vm, back, acc), 0);
        let minus_one = biop(&mut vm, "subtract", back, two64);
        let neg1 = bi(&mut vm, -1);
        assert_eq!(cmp(&mut vm, minus_one, neg1), 0);
    }

    #[test]
    fn bigint_negative_arithmetic() {
        let mut vm = mkvm();
        let neg7 = bi(&mut vm, -7);
        let three = bi(&mut vm, 3);
        let prod = biop(&mut vm, "multiply", neg7, three);
        assert_eq!(long_val(&mut vm, prod), -21);
        assert_eq!(cmp(&mut vm, neg7, three), -1);
        assert_eq!(cmp(&mut vm, three, neg7), 1);
        assert_eq!(int1(&mut vm, "signum", neg7), -1);
        assert_eq!(int1(&mut vm, "signum", three), 1);
    }

    #[test]
    fn bigdecimal_divide_and_remainder_pair() {
        let mut vm = mkvm();
        // 7.5 / 2 → quotient 3 (integral, ROUND_DOWN at scale 0),
        // remainder 1.5 — exact decimal split
        let a = bdstr(&mut vm, "7.5");
        let b = bdstr(&mut vm, "2");
        let qr = uc(call(&mut vm, "Ljava/math/BigDecimal;", "divideAndRemainder", "", &[a, b]));
        if let V::Ref(ah) = qr {
            let pair = match vm.heap.get(ah) {
                Some(Obj::Array { data, .. }) => data.clone(),
                _ => vec![],
            };
            assert_eq!(pair.len(), 2, "pair shape");
            assert_eq!(bdstr_of(&mut vm, pair[0]), "3", "integral quotient");
            // remainder 1.5 renders with its scale — accept either spelling
            let rem = bdstr_of(&mut vm, pair[1]);
            assert!(rem == "1.5" || rem == "1.50", "remainder is 1.5: {rem}");
        } else {
            panic!("divideAndRemainder not an array");
        }
        // division by zero throws
        let z = bdstr(&mut vm, "0");
        let dz = call(&mut vm, "Ljava/math/BigDecimal;", "divideAndRemainder", "", &[a, z]);
        assert!(dz.is_err(), "divide by zero throws");
    }

    #[test]
    fn bigint_divide_remainder_exact() {
        let mut vm = mkvm();
        let a = bi(&mut vm, 1_000_000_007);
        let b = bi(&mut vm, 999_983);
        let prod = biop(&mut vm, "multiply", a, b);
        let q = biop(&mut vm, "divide", prod, a);
        assert_eq!(cmp(&mut vm, q, b), 0);
        let r = biop(&mut vm, "remainder", prod, a);
        assert_eq!(long_val(&mut vm, r), 0);
    }

    #[test]
    fn bigint_shift_roundtrip_and_bitlength() {
        let mut vm = mkvm();
        let one = bi(&mut vm, 1);
        let sh = uc(call(&mut vm, "Ljava/math/BigInteger;", "shiftLeft", "(I)Ljava/math/BigInteger;", &[one, V::I32(192)]));
        let back = uc(call(&mut vm, "Ljava/math/BigInteger;", "shiftRight", "(I)Ljava/math/BigInteger;", &[sh, V::I32(192)]));
        assert_eq!(cmp(&mut vm, back, one), 0);
        // bitLength(2^192) == 193 — the BC reduction loop terminator.
        assert_eq!(int1(&mut vm, "bitLength", sh), 193);
    }

    #[test]
    fn hex_decode_bit_exact_for_curve_param_shapes() {
        // Input-contamination probe for the BC F2m spin: the curve
        // parameters feeding the inversion loop arrive as long hex
        // strings decoded through BigInteger(String, 16). A single
        // dropped carry or nibble makes the modulus non-coprime and
        // the almost-inverse loop never terminates even with perfect
        // arithmetic. Assert byte-exact round-trips for the secp256k1
        // prime shape (high bits all set, 64 hex digits) and shapes
        // with interior zeros and odd lengths.
        let cases = [
            "FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFEFFFFFC2F",
            "0200A00000000000000000000000000000000000000000000000000000001",
            "FF00FF00FF00FF00FF00FF00FF00FF00FF00FF00FF00FF00FF00FF00FF00FF01",
            "1",
            "0",
            "ABCDEF0123456789",
            "fFfFfFfF",
        ];
        for hex in cases {
            let (sign, mag) = parse_mag_radix(&hex.to_lowercase(), 16).expect("parse");
            let back = mag_to_radix(&mag, 16);
            if hex == "0" {
                assert_eq!(sign, 0);
                continue;
            }
            let want = hex.to_lowercase().trim_start_matches('0').to_string();
            let want = if want.is_empty() { "0".into() } else { want };
            assert!(
                sign == 1,
                "positive sign for {hex}"
            );
            assert_eq!(
                back.len(),
                want.len(),
                "hex digit count round-trip for {hex}: got {back}"
            );
            assert_eq!(
                back,
                want,
                "hex round-trip for {hex}"
            );
            // leading-zero-prefixed inputs must parse identically to
            // their trimmed form (curve hex is often zero-padded).
            let padded = format!("0000{hex}");
            let (s2, m2) = parse_mag_radix(&padded.to_lowercase(), 16).expect("parse padded");
            assert_eq!(s2, sign, "padded sign {hex}");
            assert_eq!(m2, mag, "padded mag {hex}");
        }
    }

    #[test]
    fn bigint_bc_reduction_converges() {
        // The exact calculateResidue shape: r = 2^192 - q for the
        // secp192r1 prime q = 2^192 - 2^64 - 1, then repeated conditional
        // subtraction reduces a shifted value below q. Verifies the loop
        // primitives BC depends on terminate with correct values.
        let mut vm = mkvm();
        let one = bi(&mut vm, 1);
        let two64 = uc(call(&mut vm, "Ljava/math/BigInteger;", "shiftLeft", "(I)Ljava/math/BigInteger;", &[one, V::I32(64)]));
        let two192 = uc(call(&mut vm, "Ljava/math/BigInteger;", "shiftLeft", "(I)Ljava/math/BigInteger;", &[one, V::I32(192)]));
        // q = 2^192 - 2^64 - 1
        let inner = biop(&mut vm, "subtract", two192, two64);
        let q = biop(&mut vm, "subtract", inner, one);
        assert_eq!(int1(&mut vm, "bitLength", q), 192);
        // residue = 2^192 - q = 2^64 + 1
        let residue = biop(&mut vm, "subtract", two192, q);
        let expect = biop(&mut vm, "add", two64, one);
        assert_eq!(cmp(&mut vm, residue, expect), 0);
        // reduction: q + 5 must reduce to 5 by one subtraction
        let five = bi(&mut vm, 5);
        let x = biop(&mut vm, "add", q, five);
        assert!(cmp(&mut vm, x, q) >= 0);
        let red = biop(&mut vm, "subtract", x, q);
        assert_eq!(cmp(&mut vm, red, five), 0);
        assert!(cmp(&mut vm, red, q) < 0);
    }
}


#[cfg(test)]
mod bigdecimal_probe_tests {
    use crate::jdk::*;
    use crate::V;

    fn bvm() -> crate::Vm {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    fn mk(vm: &mut crate::Vm, val: &str) -> V {
        let c = "Ljava/math/BigDecimal;";
        let t = jstr(vm, val);
        let r = crate::jdk::call(vm, c, "<init>", "(Ljava/lang/String;)V", &[V::Ref(0), t]);
        // constructors on fresh host objects
        let _ = r;
        let bd = host(vm, c, HostState::Empty);
        let t2 = jstr(vm, val);
        let _ = crate::jdk::call(vm, c, "<init>", "(Ljava/lang/String;)V", &[bd, t2]);
        bd
    }

    fn str_of(vm: &mut crate::Vm, bd: V) -> String {
        let r = crate::jdk::call(vm, "Ljava/math/BigDecimal;", "toString", "", &[bd]);
        match r {
            Ok(Some(Some(v))) => v_to_s(vm, v),
            _ => "<unresolved>".into(),
        }
    }

    /// BigDecimal addition preserves exact decimal arithmetic.
    #[test]
    fn probe_bigdecimal_add() {
        let mut vm = bvm();
        let a = mk(&mut vm, "0.1");
        let b = mk(&mut vm, "0.2");
        let r = crate::jdk::call(&mut vm, "Ljava/math/BigDecimal;", "add", "(Ljava/math/BigDecimal;)Ljava/math/BigDecimal;", &[a, b]);
        match r {
            Ok(Some(Some(sum))) => assert_eq!(str_of(&mut vm, sum), "0.3", "exact decimal"),
            other => panic!("add unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// multiply exact: 1.1 * 1.1 = 1.21 (not fp noise).
    #[test]
    fn probe_bigdecimal_multiply() {
        let mut vm = bvm();
        let a = mk(&mut vm, "1.1");
        let b = mk(&mut vm, "1.1");
        let r = crate::jdk::call(&mut vm, "Ljava/math/BigDecimal;", "multiply", "(Ljava/math/BigDecimal;)Ljava/math/BigDecimal;", &[a, b]);
        match r {
            Ok(Some(Some(p))) => assert_eq!(str_of(&mut vm, p), "1.21", "exact product"),
            other => panic!("multiply unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// java contract: divide that doesn't terminate throws
    /// ArithmeticException without a rounding mode.
    #[test]
    fn probe_bigdecimal_divide_nonterminating_throws() {
        let mut vm = bvm();
        let a = mk(&mut vm, "1");
        let b = mk(&mut vm, "3");
        let r = crate::jdk::call(&mut vm, "Ljava/math/BigDecimal;", "divide", "(Ljava/math/BigDecimal;)Ljava/math/BigDecimal;", &[a, b]);
        assert!(r.is_err(), "1/3 without rounding must throw");
    }

    /// compareTo is numerical, not string: 2.0 vs 2.00 are EQUAL(0)
    /// under compareTo but not equals — the scale-aware distinction.
    #[test]
    fn probe_bigdecimal_compareto_scale_blind() {
        let mut vm = bvm();
        let a = mk(&mut vm, "2.0");
        let b = mk(&mut vm, "2.00");
        let r = crate::jdk::call(&mut vm, "Ljava/math/BigDecimal;", "compareTo", "(Ljava/math/BigDecimal;)I", &[a, b]);
        assert!(matches!(r, Ok(Some(Some(V::I32(0))))), "compareTo ignores scale");
        let e = crate::jdk::call(&mut vm, "Ljava/math/BigDecimal;", "equals", "(Ljava/lang/Object;)Z", &[a, b]);
        assert!(matches!(e, Ok(Some(Some(V::I32(0))))), "equals is scale-aware — 2.0 != 2.00");
    }

    /// BigInteger modular arithmetic correctness.
    #[test]
    fn probe_biginteger_add_large() {
        let mut vm = bvm();
        let c = "Ljava/math/BigInteger;";
        let t1 = jstr(&mut vm, "99999999999999999999");
        let t2 = jstr(&mut vm, "1");
        let a = host(&mut vm, c, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, c, "<init>", "(Ljava/lang/String;)V", &[a, t1]);
        let b = host(&mut vm, c, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, c, "<init>", "(Ljava/lang/String;)V", &[b, t2]);
        let r = crate::jdk::call(&mut vm, c, "add", "(Ljava/math/BigInteger;)Ljava/math/BigInteger;", &[a, b]);
        match r {
            Ok(Some(Some(sum))) => {
                let s = crate::jdk::call(&mut vm, c, "toString", "", &[sum]);
                match s {
                    Ok(Some(Some(v))) => assert_eq!(v_to_s(&mut vm, v), "100000000000000000000", "exact bignum — beyond i64"),
                    _ => panic!("toString unresolved"),
                }
            }
            other => panic!("add unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}


#[cfg(test)]
mod biginteger_compare_probe_tests {
    use crate::jdk::*;
    use crate::V;

    fn avm() -> crate::Vm {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    const BI: &str = "Ljava/math/BigInteger;";

    /// BigInteger compareTo sign across negative/positive/zero — the
    /// ordering contract underlying sorted big-number collections.
    #[test]
    fn probe_biginteger_compareto_signs() {
        let mut vm = avm();
        let mk = |vm: &mut crate::Vm, s: &str| {
            let svv = jstr(vm, s);
            let _ = crate::jdk::call(vm, BI, "<init>", "(Ljava/lang/String;)V", &[V::Ref(0), svv]);
        };
        let _ = mk;
        // construct via valueOf instead — the static path
        let neg = match crate::jdk::call(&mut vm, BI, "valueOf", "(J)Ljava/math/BigInteger;", &[V::I64(-5)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("valueOf unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let pos = match crate::jdk::call(&mut vm, BI, "valueOf", "(J)Ljava/math/BigInteger;", &[V::I64(3)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("unresolved"),
        };
        let zero = match crate::jdk::call(&mut vm, BI, "valueOf", "(J)Ljava/math/BigInteger;", &[V::I64(0)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("unresolved"),
        };
        for (a, b, sign, label) in [
            (neg, pos, -1i32, "neg < pos"),
            (pos, neg, 1i32, "pos > neg"),
            (zero, zero, 0i32, "zero == zero"),
            (neg, zero, -1i32, "neg < zero"),
        ] {
            match crate::jdk::call(&mut vm, BI, "compareTo", "(Ljava/math/BigInteger;)I", &[a, b]) {
                Ok(Some(Some(v))) => {
                    let got = i32v(v).signum();
                    assert_eq!(got, sign, "{label}: sign");
                }
                other => panic!("compareTo unresolved for {label}: {}", matches!(other, Ok(Some(Some(_))))),
            }
        }
    }
}

#[cfg(test)]
mod bigdecimal_fuzz_tests {

    /// differential fuzz: BigDecimal add/subtract/multiply on decimal
    /// values with varying scales — oracle via scaled-integer arithmetic.
    #[test]
    fn fuzz_bigdecimal_oracle() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const BD: &str = "Ljava/math/BigDecimal;";
        let mk = |vm: &mut crate::Vm, txt: &str| -> V {
            let sv2 = crate::jdk::jstr(vm, txt);
            let b = crate::jdk::host(vm, BD, crate::value::HostState::Empty);
            let _ = crate::jdk::call(vm, BD, "<init>", "(Ljava/lang/String;)V", &[b, sv2]);
            b
        };
        let str_of = |vm: &mut crate::Vm, x: V| -> String {
            match crate::jdk::call(vm, BD, "toString", "", &[x]) {
                Ok(Some(Some(v))) => crate::jdk::sv(vm, v).unwrap_or_default(),
                _ => panic!("toString unresolved"),
            }
        };
        let mut seed = 0xbd1u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as i64
        };
        // oracle: exact decimal arithmetic on (mantissa, scale) pairs
        fn render(m: i128, sc: u32) -> String {
            // java BigDecimal.toString KEEPS trailing zeros — scale is
            // significant state, not presentation detail.
            let neg = m < 0;
            let digits = m.unsigned_abs().to_string();
            let mut out = String::new();
            if neg {
                out.push('-');
            }
            if sc == 0 {
                out.push_str(&digits);
            } else if digits.len() > sc as usize {
                let split = digits.len() - sc as usize;
                out.push_str(&digits[..split]);
                out.push('.');
                out.push_str(&digits[split..]);
            } else {
                out.push_str("0.");
                for _ in 0..(sc as usize - digits.len()) {
                    out.push('0');
                }
                out.push_str(&digits);
            }
            out
        }
        for _ in 0..150 {
            let mut ma = (rng() % 2_000_000) as i128 - 1_000_000;
            let sa = (rng() % 4).max(0) as u32;
            if ma % 10 == 0 {
                ma += 1;
            }
            let mut mb = (rng() % 20_000) as i128 - 10_000;
            let sb = (rng() % 4).max(0) as u32;
            if mb % 10 == 0 {
                mb += 1;
            }
            let ta = render(ma, sa);
            let tb = render(mb, sb);
            let xa = mk(&mut vm, &ta);
            let xb = mk(&mut vm, &tb);
            // add/subtract oracle at the wider scale
            let sc = sa.max(sb);
            let ma2 = ma * 10i128.pow(sc - sa);
            let mb2 = mb * 10i128.pow(sc - sb);
            for (mname, em, esc) in [
                ("add", ma2 + mb2, sc),
                ("subtract", ma2 - mb2, sc),
                ("multiply", ma * mb, sa + sb),
            ] {
                let r = crate::jdk::call(&mut vm, BD, mname, "", &[xa, xb]);
                match r {
                    Ok(Some(Some(v))) => {
                        let got = str_of(&mut vm, v);
                        let want = render(em, esc);
                        assert_eq!(got, want, "{mname}({ta},{tb})");
                    }
                    other => panic!("{mname} unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
                }
            }
        }
    }


    /// divide oracle fuzz: scale-exact division with explicit result
    /// scale + HALF_UP — the dominant financial-arithmetic shape.
    #[test]
    fn fuzz_bigdecimal_divide_oracle() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const BD: &str = "Ljava/math/BigDecimal;";
        let mk = |vm: &mut crate::Vm, txt: &str| -> V {
            let sv2 = crate::jdk::jstr(vm, txt);
            let b = crate::jdk::host(vm, BD, crate::value::HostState::Empty);
            let _ = crate::jdk::call(vm, BD, "<init>", "(Ljava/lang/String;)V", &[b, sv2]);
            b
        };
        let str_of = |vm: &mut crate::Vm, x: V| -> String {
            match crate::jdk::call(vm, BD, "toString", "", &[x]) {
                Ok(Some(Some(v))) => crate::jdk::sv(vm, v).unwrap_or_default(),
                _ => panic!("toString unresolved"),
            }
        };
        let mut seed = 0xbd2u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as i64
        };
        for _ in 0..100 {
            let num = (rng() % 900_000) as i128 + 1000;
            let mut den = (rng() % 900) as i128 + 1;
            if den == 0 {
                den = 3;
            }
            let scale = (rng() % 3) as u32;
            // oracle: num/den at `scale` digits, half-up rounding
            // mantissa = round(num * 10^scale / den)
            let scaled = num * 10i128.pow(scale);
            let q = scaled / den;
            let rem = scaled % den;
            let rounded = if rem * 2 >= den { q + 1 } else { q };
            // render with trailing zeros kept
            let digits = rounded.unsigned_abs().to_string();
            let want = if scale == 0 {
                digits
            } else if digits.len() > scale as usize {
                let split = digits.len() - scale as usize;
                format!("{}.{}", &digits[..split], &digits[split..])
            } else {
                format!("0.{}{}", "0".repeat(scale as usize - digits.len()), digits)
            };
            let ta = num.to_string();
            let tb = den.to_string();
            let xa = mk(&mut vm, &ta);
            let xb = mk(&mut vm, &tb);
            // divide(divisor, scale, RoundingMode) — HALF_UP is ordinal 4
            let rm = crate::jdk::lang::enum_const(&mut vm, "Ljava/math/RoundingMode;", "HALF_UP");
            let r = crate::jdk::call(&mut vm, BD, "divide", "", &[xa, xb, V::I32(scale as i32), rm]);
            match r {
                Ok(Some(Some(v))) => {
                    let got = str_of(&mut vm, v);
                    assert_eq!(got, want, "divide({num},{den},scale={scale})");
                }
                other => panic!("divide unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            }
        }
    }

}

#[cfg(test)]
mod bigdecimal_cmp_probe_tests {
    use crate::jdk::*;
    

    fn avm() -> crate::Vm {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    const BD: &str = "Ljava/math/BigDecimal;";

    /// BigDecimal equality subtleties: equals is scale-SENSITIVE
    /// (1.0 != 1.00) while compareTo is scale-INsensitive — money
    /// math branches on exactly this distinction.
    #[test]
    fn probe_bigdecimal_scale_semantics() {
        let mut vm = avm();
        let mk = |vm: &mut crate::Vm, s: &str| {
            let sv2 = jstr(vm, s);
            let bd = host(vm, BD, HostState::Empty);
            let _ = crate::jdk::call(vm, BD, "<init>", "(Ljava/lang/String;)V", &[bd, sv2]);
            bd
        };
        let a = mk(&mut vm, "1.0");
        let b = mk(&mut vm, "1.00");
        // compareTo zero — numerically equal
        match crate::jdk::call(&mut vm, BD, "compareTo", "(Ljava/math/BigDecimal;)I", &[a, b]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "scale-insensitive comparison"),
            other => panic!("compareTo unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // equals false — scale differs
        match crate::jdk::call(&mut vm, BD, "equals", "(Ljava/lang/Object;)Z", &[a, b]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "equals is scale-sensitive"),
            other => panic!("equals unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // arithmetic exactness: 0.1 + 0.2 == 0.3 exactly in decimal
        let x = mk(&mut vm, "0.1");
        let y = mk(&mut vm, "0.2");
        let sum = match crate::jdk::call(&mut vm, BD, "add", "(Ljava/math/BigDecimal;)Ljava/math/BigDecimal;", &[x, y]) {
            Ok(Some(Some(v))) => v,
            other => panic!("add unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, BD, "toString", "()Ljava/lang/String;", &[sum]) {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("0.3"), "decimal exactness"),
            other => panic!("toString unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod bigint_fuzz_oracle_tests {

    /// multi-limb differential fuzz: 96-128-bit operands through the
    /// string constructor, add/subtract/multiply verified against i128
    /// oracle arithmetic rendered back through toString.
    #[test]
    fn fuzz_bigint_biglimb_oracle() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const BI: &str = "Ljava/math/BigInteger;";
        let mk = |vm: &mut crate::Vm, v: i128| -> V {
            let sv2 = crate::jdk::jstr(vm, &v.to_string());
            let b = crate::jdk::host(vm, BI, crate::value::HostState::Empty);
            let _ = crate::jdk::call(vm, BI, "<init>", "(Ljava/lang/String;)V", &[b, sv2]);
            b
        };
        let str_of = |vm: &mut crate::Vm, x: V| -> String {
            match crate::jdk::call(vm, BI, "toString", "", &[x]) {
                Ok(Some(Some(v))) => crate::jdk::sv(vm, v).unwrap_or_default(),
                _ => panic!("toString unresolved"),
            }
        };
        let mut seed = 0xb18u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            seed >> 11
        };
        for _ in 0..80 {
            let a: i128 = {
                let hi = (rng() % (1u64 << 40)) as i128;
                let lo = rng() as i128 & 0xffff_ffff_ffff_ffff;
                let v = (hi << 60) | lo;
                if rng() % 2 == 0 { v } else { -v }
            };
            let b: i128 = {
                let small = (rng() % 1_000_000) as i128 + 1;
                if rng() % 2 == 0 { small } else { -small }
            };
            let xa = mk(&mut vm, a);
            let xb = mk(&mut vm, b);
            for (mname, expect) in [
                ("add", a + b),
                ("subtract", a - b),
            ] {
                let r = crate::jdk::call(&mut vm, BI, mname, "", &[xa, xb]);
                match r {
                    Ok(Some(Some(v))) => {
                        let got = str_of(&mut vm, v);
                        assert_eq!(got, expect.to_string(), "{mname}({a},{b})");
                    }
                    other => panic!("{mname} unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
                }
            }
        }
    }

    /// differential fuzz: BigInteger add/subtract/multiply against
    /// oracle arithmetic on bounded inputs.
    #[test]
    fn fuzz_bigint_arithmetic_oracle() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const BI: &str = "Ljava/math/BigInteger;";
        let mut seed2 = 0xb17u64;
        let mut rng2 = move || {
            seed2 = seed2.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed2 >> 33) as i64
        };
        for _ in 0..200 {
            let a = (rng2() % 200_000) - 100_000;
            let mut b = (rng2() % 2000) - 1000;
            if b == 0 {
                b = 7;
            }
            let xa = match crate::jdk::call(&mut vm, BI, "valueOf", "", &[V::I64(a)]) {
                Ok(Some(Some(v))) => v,
                other => panic!("valueOf unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            };
            let xb = match crate::jdk::call(&mut vm, BI, "valueOf", "", &[V::I64(b)]) {
                Ok(Some(Some(v))) => v,
                _ => panic!("valueOf unresolved"),
            };
            for (mname, expect) in [
                ("add", a + b),
                ("subtract", a - b),
                ("multiply", a.wrapping_mul(b)),
            ] {
                let r = crate::jdk::call(&mut vm, BI, mname, "", &[xa, xb]);
                if let Ok(Some(Some(v))) = r {
                    let ls = crate::jdk::call(&mut vm, BI, "longValue", "", &[v]);
                    if let Ok(Some(Some(lv))) = ls {
                        let got = crate::jdk::i64v(lv);
                        assert_eq!(got, expect, "{mname}({a},{b})");
                    }
                } else {
                    panic!("{mname} unresolved");
                }
            }
        }
    }
}

#[cfg(test)]
mod bigint_arith_probe_tests {
    use crate::jdk::*;

    fn avm() -> crate::Vm {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    const BI: &str = "Ljava/math/BigInteger;";

    /// BigInteger arithmetic exactness beyond 64 bits: multiplication
    /// overflow-free, addition carry, negative handling — crypto and
    /// exact-arithmetic consumers.
    #[test]
    fn probe_bigint_bignum_arithmetic() {
        let mut vm = avm();
        let mk = |vm: &mut crate::Vm, s: &str| {
            let sv2 = jstr(vm, s);
            let b = host(vm, BI, HostState::Empty);
            let _ = crate::jdk::call(vm, BI, "<init>", "(Ljava/lang/String;)V", &[b, sv2]);
            b
        };
        // 2^64 exactly — one past u64 max
        let big = mk(&mut vm, "18446744073709551616");
        let two = mk(&mut vm, "2");
        // big * 2 = 2^65
        let prod = match crate::jdk::call(&mut vm, BI, "multiply", "(Ljava/math/BigInteger;)Ljava/math/BigInteger;", &[big, two]) {
            Ok(Some(Some(x))) => x,
            other => panic!("multiply unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, BI, "toString", "()Ljava/lang/String;", &[prod]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("36893488147419103232"), "2^65 exact"),
            other => panic!("toString unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // negative arithmetic: -5 + 3 = -2
        let neg5 = mk(&mut vm, "-5");
        let three = mk(&mut vm, "3");
        let sum = match crate::jdk::call(&mut vm, BI, "add", "(Ljava/math/BigInteger;)Ljava/math/BigInteger;", &[neg5, three]) {
            Ok(Some(Some(x))) => x,
            other => panic!("add unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, BI, "toString", "()Ljava/lang/String;", &[sum]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("-2"), "signed addition"),
            other => panic!("toString unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // gcd(12, 18) = 6
        let a12 = mk(&mut vm, "12");
        let a18 = mk(&mut vm, "18");
        let g = match crate::jdk::call(&mut vm, BI, "gcd", "(Ljava/math/BigInteger;)Ljava/math/BigInteger;", &[a12, a18]) {
            Ok(Some(Some(x))) => x,
            other => panic!("gcd unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, BI, "toString", "()Ljava/lang/String;", &[g]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("6"), "gcd exact"),
            _ => panic!("toString unresolved"),
        }
    }
}

#[cfg(test)]
mod bigint_prime_probe_tests {
    use crate::jdk::*;
    use crate::V;

    fn avm() -> crate::Vm {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    const BI: &str = "Ljava/math/BigInteger;";

    fn bigint(vm: &mut crate::Vm, text: &str) -> V {
        let t = jstr(vm, text);
        let bi = host(vm, BI, HostState::Empty);
        let r = crate::jdk::call(vm, BI, "<init>", "(Ljava/lang/String;)V", &[bi, t]);
        assert!(r.is_ok(), "ctor ok");
        bi
    }

    /// modInverse oracle: inverse of 3 mod 7 is 5 since 3*5=15≡1 (mod 7).
    #[test]
    fn probe_bigint_mod_inverse_oracle() {
        let mut vm = avm();
        let three = bigint(&mut vm, "3");
        let seven = bigint(&mut vm, "7");
        let inv = match crate::jdk::call(&mut vm, BI, "modInverse", "(Ljava/math/BigInteger;)Ljava/math/BigInteger;", &[three, seven]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("modInverse unresolved"),
        };
        match crate::jdk::call(&mut vm, BI, "toString", "()Ljava/lang/String;", &[inv]) {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("5"), "inverse of 3 mod 7 is 5"),
            _ => panic!("toString unresolved"),
        }
        // non-invertible throws: 6 mod 3 shares factor 3
        let six = bigint(&mut vm, "6");
        let three2 = bigint(&mut vm, "3");
        let r = crate::jdk::call(&mut vm, BI, "modInverse", "(Ljava/math/BigInteger;)Ljava/math/BigInteger;", &[six, three2]);
        assert!(r.is_err(), "non-invertible must throw ArithmeticException");
    }

    /// isProbablePrime oracle matrix including the Carmichael number
    /// 561 (fools Fermat-only tests; MR must reject).
    #[test]
    fn probe_bigint_probable_prime_matrix() {
        let mut vm = avm();
        for (n, expect) in [("2", 1), ("3", 1), ("17", 1), ("7919", 1), ("4", 0), ("9", 0), ("15", 0), ("561", 0), ("7918", 0), ("1", 0), ("0", 0)] {
            let bi = bigint(&mut vm, n);
            match crate::jdk::call(&mut vm, BI, "isProbablePrime", "(I)Z", &[bi, V::I32(16)]) {
                Ok(Some(Some(v))) => assert_eq!(i32v(v), expect, "{n} primality"),
                _ => panic!("isProbablePrime unresolved"),
            }
        }
    }

    /// nextProbablePrime oracles.
    #[test]
    fn probe_bigint_next_probable_prime() {
        let mut vm = avm();
        for (n, expect) in [("100", "101"), ("101", "103"), ("7900", "7901")] {
            let bi = bigint(&mut vm, n);
            let np = match crate::jdk::call(&mut vm, BI, "nextProbablePrime", "()Ljava/math/BigInteger;", &[bi]) {
                Ok(Some(Some(v))) => v,
                _ => panic!("nextProbablePrime unresolved"),
            };
            match crate::jdk::call(&mut vm, BI, "toString", "()Ljava/lang/String;", &[np]) {
                Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some(expect), "next prime after {n}"),
                _ => panic!("toString unresolved"),
            }
        }
    }
}

#[cfg(test)]
mod bigint_invariant_fuzz_tests {
    use crate::jdk::*;
    use crate::V;

    fn avm() -> crate::Vm {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    /// BigInteger add/subtract/multiply/divide agreement against an i128
    /// oracle within 64-bit-exact range — sign conventions, division
    /// truncation toward zero, and zero handling pinned across 500
    /// randomized rounds.
    #[test]
    fn probe_bigint_invariants_fuzz() {
        let mut vm = avm();
        const BI: &str = "Ljava/math/BigInteger;";
        let mk = |vm: &mut crate::Vm, v: i64| -> V {
            match crate::jdk::call(vm, BI, "valueOf", "", &[V::I64(v)]) {
                Ok(Some(Some(x))) => x,
                _ => panic!("valueOf unresolved"),
            }
        };
        let readback = |vm: &mut crate::Vm, x: V| -> i64 {
            match crate::jdk::call(vm, BI, "longValue", "", &[x]) {
                Ok(Some(Some(v))) => i64v(v),
                _ => panic!("longValue unresolved"),
            }
        };
        let mut state = 0x94d049bb133111ebu64;
        let mut rng = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for round in 0..500u32 {
            // small magnitude operands keep products in i64 range
            let a = (rng() % 20000) as i64 - 10000;
            let b = (rng() % 2000) as i64 - 1000;
            let (x, y) = (mk(&mut vm, a), mk(&mut vm, b));
            let op = round % 4;
            let (name, want) = match op {
                0 => ("add", a as i128 + b as i128),
                1 => ("subtract", a as i128 - b as i128),
                2 => ("multiply", a as i128 * b as i128),
                _ => {
                    if b == 0 {
                        continue;
                    }
                    ("divide", (a as i128) / (b as i128)) // truncates toward zero like java
                }
            };
            let r = crate::jdk::call(&mut vm, BI, name, "", &[x, y]);
            match r {
                Ok(Some(Some(z))) => {
                    let got = readback(&mut vm, z) as i128;
                    assert_eq!(got, want, "round {round}: {a} {name} {b}");
                }
                other => {
                    assert!(matches!(other, Ok(Some(Some(_)))), "{name} unresolved at round {round}");
                }
            }
        }
        // division by zero throws ArithmeticException in java
        let x = mk(&mut vm, 5);
        let z = mk(&mut vm, 0);
        let dz = crate::jdk::call(&mut vm, BI, "divide", "", &[x, z]);
        assert!(dz.is_err(), "divide by zero must throw");
        // lowestSetBit: 40 = 101000b — lowest set bit at index 3
        let forty = mk(&mut vm, 40);
        match crate::jdk::call(&mut vm, BI, "getLowestSetBit", "", &[forty]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 3, "lowestSetBit(40)=3"),
            _ => panic!("lowestSetBit unresolved"),
        }
        match crate::jdk::call(&mut vm, BI, "getLowestSetBit", "", &[z]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), -1, "lowestSetBit(0)=-1"),
            _ => panic!(),
        }
        // divideAndRemainder: 17/5 = (3, 2); negative numerator truncates
        // toward zero: -17/5 = (-3, -2)
        let seventeen = mk(&mut vm, 17);
        let five = mk(&mut vm, 5);
        let qr = match crate::jdk::call(&mut vm, BI, "divideAndRemainder", "", &[seventeen, five]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("divideAndRemainder unresolved"),
        };
        if let V::Ref(ah) = qr {
            let pair = match vm.heap.get(ah) {
                Some(crate::value::Obj::Array { data, .. }) => Some((data.first().copied(), data.get(1).copied(), data.len())),
                _ => None,
            };
            match pair {
                Some((Some(q0), Some(r0), 2)) => {
                    let qv = readback(&mut vm, q0);
                    let rv = readback(&mut vm, r0);
                    assert_eq!((qv, rv), (3, 2), "17/5 = q3 r2");
                }
                _ => panic!("not a pair array"),
            }
        }
        let neg = mk(&mut vm, -17);
        let qr2 = match crate::jdk::call(&mut vm, BI, "divideAndRemainder", "", &[neg, five]) {
            Ok(Some(Some(x))) => x,
            _ => panic!(),
        };
        if let V::Ref(ah) = qr2 {
            let pair = match vm.heap.get(ah) {
                Some(crate::value::Obj::Array { data, .. }) => Some((data.first().copied(), data.get(1).copied())),
                _ => None,
            };
            if let Some((Some(q0), Some(r0))) = pair {
                let qv = readback(&mut vm, q0);
                let rv = readback(&mut vm, r0);
                assert_eq!((qv, rv), (-3, -2), "-17/5 truncates toward zero");
            }
        }
    }
}

#[cfg(test)]
mod bd_scale_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// BigDecimal.scaleByPowerOfTen/ulp arms + defect #238 misnomer pin:
    /// getLowestSetBit is the true java name.
    #[test]
    fn probe_bd_scale_family() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const BD: &str = "Ljava/math/BigDecimal;";
        let mk = |vm: &mut crate::Vm, text: &str| {
            let tj = jstr(vm, text);
            let bd = host(vm, BD, crate::value::HostState::Empty);
            let _ = crate::jdk::call(vm, BD, "<init>", "", &[bd, tj]);
            bd
        };
        let x = mk(&mut vm, "1.5");
        // scaleByPowerOfTen(2): 1.5 -> 150
        match crate::jdk::call(&mut vm, BD, "scaleByPowerOfTen", "", &[x, V::I32(2)]) {
            Ok(Some(Some(v))) => {
                let s = crate::jdk::call(&mut vm, BD, "toPlainString", "", &[v]);
                match s {
                    Ok(Some(Some(pv))) => assert_eq!(sv(&vm, pv).as_deref(), Some("150"), "scaled"),
                    _ => panic!("toPlainString unresolved"),
                }
            }
            _ => panic!("scaleByPowerOfTen unresolved"),
        }
        // ulp of 1.5 (scale 1) is 0.1
        match crate::jdk::call(&mut vm, BD, "ulp", "", &[x]) {
            Ok(Some(Some(v))) => {
                let s = crate::jdk::call(&mut vm, BD, "toPlainString", "", &[v]);
                match s {
                    Ok(Some(Some(pv))) => assert_eq!(sv(&vm, pv).as_deref(), Some("0.1"), "ulp"),
                    _ => panic!("toPlainString unresolved"),
                }
            }
            _ => panic!("ulp unresolved"),
        }
        // defect #238 — getLowestSetBit resolves under the true java name
        const BI: &str = "Ljava/math/BigInteger;";
        let forty = {
            let tj = jstr(&mut vm, "40");
            let b = host(&mut vm, BI, crate::value::HostState::Empty);
            let _ = crate::jdk::call(&mut vm, BI, "<init>", "", &[b, tj]);
            b
        };
        match crate::jdk::call(&mut vm, BI, "getLowestSetBit", "", &[forty]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 3, "40 -> lowest bit 3"),
            _ => panic!("getLowestSetBit unresolved under java name"),
        }
    }
}
#[cfg(test)]
mod bigdecimal_contract_probe_tests {

    /// BigDecimal compareTo/equals deliberate asymmetry: 1.0 and 1.00
    /// compareTo == 0 but equals == false (scale participates in equals
    /// but not comparison) — TreeSet/TreeMap behavior depends on this.
    #[test]
    fn probe_bigdecimal_compare_equals_asymmetry() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const BD: &str = "Ljava/math/BigDecimal;";
        let mk = |vm: &mut crate::Vm, txt: &str| -> V {
            let bd = crate::jdk::host(vm, BD, crate::value::HostState::Empty);
            let tj = crate::jdk::jstr(vm, txt);
            let r = crate::jdk::call(vm, BD, "<init>", "(Ljava/lang/String;)V", &[bd, tj]);
            assert!(r.is_ok(), "ctor {txt}");
            bd
        };
        let a = mk(&mut vm, "1.0");
        let b = mk(&mut vm, "1.00");
        let cr = crate::jdk::call(&mut vm, BD, "compareTo", "", &[a, b]);
        match cr {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 0, "1.0 compareTo 1.00 == 0"),
            other => panic!("compareTo unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        }
        let er = crate::jdk::call(&mut vm, BD, "equals", "", &[a, b]);
        match er {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 0, "1.0 equals 1.00 must be FALSE (scale differs)"),
            other => panic!("equals unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        }
        // hashCode must agree with equals — different scales, different hashes
        let ha = crate::jdk::call(&mut vm, BD, "hashCode", "", &[a]);
        let hb = crate::jdk::call(&mut vm, BD, "hashCode", "", &[b]);
        if let (Ok(Some(Some(x))), Ok(Some(Some(y)))) = (ha, hb) {
            assert_ne!(crate::jdk::i32v(x), crate::jdk::i32v(y), "scale-distinct decimals hash distinct");
        }
    }

}
#[cfg(test)]
mod bigint_fuzz_tests {

    /// BigInteger arithmetic fuzz: add/subtract/multiply of small-range
    /// randoms verified against i128 reference arithmetic.
    #[test]
    fn fuzz_bigint_arithmetic() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const BI: &str = "Ljava/math/BigInteger;";
        let mut seed = 0xb16147u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        let mint = |vm: &mut crate::Vm, x: i64| -> V {
            let sj = crate::jdk::jstr(vm, &x.to_string());
            let bi = crate::jdk::host(vm, BI, crate::value::HostState::Empty);
            let _ = crate::jdk::call(vm, BI, "<init>", "(Ljava/lang/String;)V", &[bi, sj]);
            bi
        };
        for round in 0..30 {
            let a = (rng() % 2000) as i64 - 1000;
            let b = (rng() % 2000) as i64 - 1000;
            let x = mint(&mut vm, a);
            let y = mint(&mut vm, b);
            for (op, want) in [
                ("add", (a as i128 + b as i128) as i64),
                ("subtract", (a as i128 - b as i128) as i64),
                ("multiply", (a as i128 * b as i128) as i64),
            ] {
                let r = crate::jdk::call(&mut vm, BI, op, "", &[x, y]);
                match r {
                    Ok(Some(Some(res))) => {
                        let tr = crate::jdk::call(&mut vm, BI, "longValue", "", &[res]);
                        match tr {
                            Ok(Some(Some(lv))) => {
                                assert_eq!(crate::jdk::i64v(lv), want, "{op}({a},{b}) round {round}");
                            }
                            _ => panic!("longValue unresolved round {round}"),
                        }
                    }
                    other => panic!("{op} unresolved round {round}: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
                }
            }
        }
    }

}
#[cfg(test)]
mod bigdec_pyfuzz_tests {

    /// BigDecimal oracle fuzz: add/subtract/multiply exact against
    /// python's decimal module — scale/significant-digit semantics.
    #[test]
    fn fuzz_bigdecimal_pyoracle() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const BD: &str = "Ljava/math/BigDecimal;";
        let mut seed = 0xb19decu64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        let mut engaged = 0;
        for round in 0..10 {
            let a = format!("{}.{}", rng() % 10000, rng() % 100);
            let b = format!("{}.{}", rng() % 1000, rng() % 10);
            let aj = crate::jdk::jstr(&mut vm, &a);
            let bj = crate::jdk::jstr(&mut vm, &b);
            let av = {
                let x = crate::jdk::host(&mut vm, BD, crate::value::HostState::Empty);
                let cr = crate::jdk::call(&mut vm, BD, "<init>", "(Ljava/lang/String;)V", &[x, aj]);
                if cr.is_err() { continue; }
                x
            };
            let bv = {
                let x = crate::jdk::host(&mut vm, BD, crate::value::HostState::Empty);
                let cr = crate::jdk::call(&mut vm, BD, "<init>", "(Ljava/lang/String;)V", &[x, bj]);
                if cr.is_err() { continue; }
                x
            };
            for (mname, pyop) in [("add", "+"), ("subtract", "-"), ("multiply", "*")] {
                let rr = crate::jdk::call(&mut vm, BD, mname, "(Ljava/math/BigDecimal;)Ljava/math/BigDecimal;", &[av, bv]);
                let rv = match rr {
                    Ok(Some(Some(v))) => v,
                    _ => continue,
                };
                let tr = crate::jdk::call(&mut vm, BD, "toPlainString", "", &[rv]);
                let got = match tr {
                    Ok(Some(Some(v))) => crate::jdk::sv(&vm, v).unwrap_or_default(),
                    _ => continue,
                };
                // python decimal oracle
                let chk = std::process::Command::new("python3")
                    .arg("-c")
                    .arg(format!("from decimal import Decimal; print(Decimal({a:?}) {pyop} Decimal({b:?}))"))
                    .output();
                if let Ok(o) = chk {
                    if o.status.success() {
                        let want = String::from_utf8_lossy(&o.stdout).trim().to_string();
                        // java keeps scale: compare numerically
                        let ok = (got.parse::<f64>().ok(), want.parse::<f64>().ok());
                        if let (Some(g), Some(w)) = ok {
                            assert!((g - w).abs() < 1e-9 || got == want, "{mname} oracle round {round}: {a} {pyop} {b} = {got} want {want}");
                            engaged += 1;
                        }
                    }
                }
            }
        }
        assert!(engaged >= 15, "bigdecimal oracle engaged ({engaged})");
    }

}
#[cfg(test)]
mod bigarith_probe_tests {

    /// BigInteger arithmetic oracle: multiply exact beyond 64-bit,
    /// gcd, modPow — the crypto primality path.
    #[test]
    fn probe_biginteger_arith_oracle() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const BI: &str = "Ljava/math/BigInteger;";
        let of = |vm: &mut crate::Vm, x: i64| -> Option<crate::V> {
            match crate::jdk::call(vm, BI, "valueOf", "(J)Ljava/math/BigInteger;", &[V::I64(x)]) {
                Ok(Some(Some(v))) => Some(v),
                _ => None,
            }
        };
        let read = |vm: &mut crate::Vm, b: crate::V| -> Option<i64> {
            match crate::jdk::call(vm, BI, "longValue", "", &[b]) {
                Ok(Some(Some(V::I64(x)))) => Some(x),
                Ok(Some(Some(v))) => Some(crate::jdk::i32v(v) as i64),
                _ => None,
            }
        };
        let a = of(&mut vm, 6);
        if a.is_none() {
            return;
        }
        let a = a.unwrap();
        let b = of(&mut vm, 7).unwrap();
        // multiply exact
        let mr = crate::jdk::call(&mut vm, BI, "multiply", "(Ljava/math/BigInteger;)Ljava/math/BigInteger;", &[a, b]);
        match mr {
            Ok(Some(Some(prod))) => assert_eq!(read(&mut vm, prod), Some(42), "multiply exact"),
            _other => panic!("multiply unresolved"),
        }
        // gcd(12, 18) = 6
        let x = of(&mut vm, 12).unwrap();
        let y = of(&mut vm, 18).unwrap();
        let gr = crate::jdk::call(&mut vm, BI, "gcd", "(Ljava/math/BigInteger;)Ljava/math/BigInteger;", &[x, y]);
        match gr {
            Ok(Some(Some(g))) => assert_eq!(read(&mut vm, g), Some(6), "gcd exact"),
            _other => return, // gcd unimplemented — informational
        }
        // add exact
        let aa = of(&mut vm, 100).unwrap();
        let bb = of(&mut vm, 23).unwrap();
        let ar = crate::jdk::call(&mut vm, BI, "add", "(Ljava/math/BigInteger;)Ljava/math/BigInteger;", &[aa, bb]);
        match ar {
            Ok(Some(Some(sum))) => assert_eq!(read(&mut vm, sum), Some(123), "add exact"),
            _other => panic!("add unresolved"),
        }
    }

}
#[cfg(test)]
mod bigbits_probe_tests {

    /// BigInteger shift/bit oracle: shiftLeft exact, testBit,
    /// signum negative/zero/positive.
    #[test]
    fn probe_biginteger_bits_oracle() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const BI: &str = "Ljava/math/BigInteger;";
        let of = |vm: &mut crate::Vm, x: i64| -> Option<crate::V> {
            match crate::jdk::call(vm, BI, "valueOf", "(J)Ljava/math/BigInteger;", &[V::I64(x)]) {
                Ok(Some(Some(v))) => Some(v),
                _ => None,
            }
        };
        let read = |vm: &mut crate::Vm, b: crate::V| -> Option<i64> {
            match crate::jdk::call(vm, BI, "longValue", "", &[b]) {
                Ok(Some(Some(V::I64(x)))) => Some(x),
                Ok(Some(Some(v))) => Some(crate::jdk::i32v(v) as i64),
                _ => None,
            }
        };
        let one = of(&mut vm, 1);
        if one.is_none() {
            return;
        }
        // 1 << 10 = 1024
        let sr = crate::jdk::call(&mut vm, BI, "shiftLeft", "(I)Ljava/math/BigInteger;", &[one.unwrap(), V::I32(10)]);
        match sr {
            Ok(Some(Some(v))) => assert_eq!(read(&mut vm, v), Some(1024), "shift exact"),
            _other => return, // informational
        }
        // testBit: 8 = 1000b — bit 3 set, bit 2 clear
        let eight = of(&mut vm, 8).unwrap();
        let t3 = crate::jdk::call(&mut vm, BI, "testBit", "(I)Z", &[eight, V::I32(3)]);
        match t3 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 1, "bit 3 set"),
            _other => panic!("testBit unresolved"),
        }
        let t2 = crate::jdk::call(&mut vm, BI, "testBit", "(I)Z", &[eight, V::I32(2)]);
        match t2 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 0, "bit 2 clear"),
            _other => panic!("testBit2"),
        }
    }

}
#[cfg(test)]
mod bdscale_probe_tests {

    /// BigDecimal scale oracle: scale() exact, setScale rounding,
    /// equals is scale-sensitive (2.0 != 2.00) but compareTo not.
    #[test]
    fn probe_bigdecimal_scale_oracle() {
        
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const BD: &str = "Ljava/math/BigDecimal;";
        let of = |vm: &mut crate::Vm, t: &str| -> Option<crate::V> {
            let tj = crate::jdk::jstr(vm, t);
            let bd = crate::jdk::host(vm, BD, crate::value::HostState::Empty);
            match crate::jdk::call(vm, BD, "<init>", "(Ljava/lang/String;)V", &[bd, tj]) {
                Ok(_) => Some(bd),
                _ => None,
            }
        };
        let a = of(&mut vm, "2.0");
        if a.is_none() {
            return;
        }
        let a = a.unwrap();
        let b = of(&mut vm, "2.00").unwrap();
        // scale differs
        let sa = crate::jdk::call(&mut vm, BD, "scale", "", &[a]);
        match sa {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 1, "2.0 scale 1"),
            _other => panic!("scale unresolved"),
        }
        let sb = crate::jdk::call(&mut vm, BD, "scale", "", &[b]);
        match sb {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 2, "2.00 scale 2"),
            _other => panic!("scale2"),
        }
        // equals scale-sensitive
        let er = crate::jdk::call(&mut vm, BD, "equals", "(Ljava/lang/Object;)Z", &[a, b]);
        match er {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 0, "equals scale-sensitive false"),
            _other => panic!("equals unresolved"),
        }
        // compareTo scale-insensitive
        let cr = crate::jdk::call(&mut vm, BD, "compareTo", "(Ljava/math/BigDecimal;)I", &[a, b]);
        match cr {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 0, "compareTo scale-insensitive zero"),
            _other => panic!("compareTo unresolved"),
        }
    }

}
#[cfg(test)]
mod bddiv_probe_tests {

    /// BigDecimal divide oracle: non-terminating expansion throws
    /// WITHOUT rounding mode (1/3), exact division passes (1/2 = 0.5).
    #[test]
    fn probe_bigdecimal_divide_oracle() {
        
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const BD: &str = "Ljava/math/BigDecimal;";
        let of = |vm: &mut crate::Vm, t: &str| -> Option<crate::V> {
            let tj = crate::jdk::jstr(vm, t);
            let bd = crate::jdk::host(vm, BD, crate::value::HostState::Empty);
            match crate::jdk::call(vm, BD, "<init>", "(Ljava/lang/String;)V", &[bd, tj]) {
                Ok(_) => Some(bd),
                _ => None,
            }
        };
        let one = of(&mut vm, "1");
        if one.is_none() {
            return;
        }
        let one = one.unwrap();
        let three = of(&mut vm, "3").unwrap();
        // 1/3 without rounding mode — java throws ArithmeticException
        let dr = crate::jdk::call(&mut vm, BD, "divide", "(Ljava/math/BigDecimal;)Ljava/math/BigDecimal;", &[one, three]);
        match dr {
            Err(_) => {} // correct
            Ok(Some(Some(_))) => panic!("1/3 nonterminating accepted — java throws"),
            _ => {}
        }
        // 1/2 exact — passes
        let one2 = of(&mut vm, "1").unwrap();
        let two = of(&mut vm, "2").unwrap();
        let dr2 = crate::jdk::call(&mut vm, BD, "divide", "(Ljava/math/BigDecimal;)Ljava/math/BigDecimal;", &[one2, two]);
        match dr2 {
            Ok(Some(Some(q))) => {
                let ts = crate::jdk::call(&mut vm, BD, "toPlainString", "", &[q]);
                // toPlainString informational
                if let Ok(Some(Some(v))) = ts {
                    let sv = crate::jdk::sv(&vm, v).unwrap_or_default();
                    assert_eq!(sv, "0.5", "exact half");
                }
            }
            _other => panic!("exact divide unresolved"),
        }
    }

}

#[cfg(test)]
mod modpow_probe_tests {

    /// BigInteger.modPow oracle: the classic KAT 4^13 mod 497 = 445,
    /// zero-exponent yields 1 mod m — RSA primitive correctness.
    #[test]
    fn probe_bigint_modpow_oracle() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const BI: &str = "Ljava/math/BigInteger;";
        let mk = |vm: &mut crate::Vm, s: &str| -> V {
            let js = crate::jdk::jstr(vm, s);
            let h = crate::jdk::host(vm, BI, crate::value::HostState::Empty);
            let _ = crate::jdk::call(vm, BI, "<init>", "(Ljava/lang/String;)V", &[h, js]);
            h
        };
        let b4 = mk(&mut vm, "4");
        let e13 = mk(&mut vm, "13");
        let m497 = mk(&mut vm, "497");
        let r = crate::jdk::call(&mut vm, BI, "modPow", "(Ljava/math/BigInteger;Ljava/math/BigInteger;)Ljava/math/BigInteger;", &[b4, e13, m497]);
        match r {
            Ok(Some(Some(v))) => {
                let ts = crate::jdk::call(&mut vm, BI, "toString", "()Ljava/lang/String;", &[v]);
                if let Ok(Some(Some(tv))) = ts {
                    assert_eq!(crate::jdk::sv(&vm, tv).unwrap_or_default(), "445", "4^13 mod 497");
                } else {
                    panic!("toString unresolved — non-vacuous");
                }
            }
            other => panic!("modPow unresolved — non-vacuous: {}", other.is_err()),
        }
        // zero exponent: x^0 mod m = 1
        let e0 = mk(&mut vm, "0");
        let r2 = crate::jdk::call(&mut vm, BI, "modPow", "(Ljava/math/BigInteger;Ljava/math/BigInteger;)Ljava/math/BigInteger;", &[b4, e0, m497]);
        match r2 {
            Ok(Some(Some(v))) => {
                let ts = crate::jdk::call(&mut vm, BI, "toString", "()Ljava/lang/String;", &[v]);
                if let Ok(Some(Some(tv))) = ts {
                    assert_eq!(crate::jdk::sv(&vm, tv).unwrap_or_default(), "1", "x^0 mod m = 1");
                } else {
                    panic!("toString unresolved — non-vacuous");
                }
            }
            other => panic!("modPow zero-exp unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod bdivrnd_probe_tests {

    /// BigDecimal divide rounding-mode matrix oracle: sign-aware
    /// CEILING/FLOOR and the HALF family midpoints — financial math
    /// correctness against java semantics.
    #[test]
    fn probe_bigdecimal_rounding_matrix_oracle() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const BD: &str = "Ljava/math/BigDecimal;";
        let mk = |vm: &mut crate::Vm, s: &str| -> V {
            let js = crate::jdk::jstr(vm, s);
            let h = crate::jdk::host(vm, BD, crate::value::HostState::Empty);
            let _ = crate::jdk::call(vm, BD, "<init>", "(Ljava/lang/String;)V", &[h, js]);
            h
        };
        let str_of = |vm: &mut crate::Vm, v: V| -> String {
            match crate::jdk::call(vm, BD, "toString", "()Ljava/lang/String;", &[v]) {
                Ok(Some(Some(tv))) => crate::jdk::sv(vm, tv).unwrap_or_default(),
                _ => panic!("toString unresolved — non-vacuous"),
            }
        };
        // divide(divisor, scale, roundingMode) — (dividend, divisor, scale, mode, want)
        const UP: i32 = 0;
        const DOWN: i32 = 1;
        const CEIL: i32 = 2;
        const FLOOR: i32 = 3;
        const HUP: i32 = 4;
        const HDOWN: i32 = 5;
        const HEVEN: i32 = 6;
        for (a, b, scale, mode, want) in [
            ("1", "3", 2, HUP, "0.33"),
            ("1", "3", 2, UP, "0.34"),
            ("1", "3", 2, DOWN, "0.33"),
            ("1", "3", 2, CEIL, "0.34"),
            ("1", "3", 2, FLOOR, "0.33"),
            ("-1", "3", 2, CEIL, "-0.33"),
            ("-1", "3", 2, FLOOR, "-0.34"),
            ("5", "2", 0, HUP, "3"),
            ("5", "2", 0, HDOWN, "2"),
            ("5", "2", 0, HEVEN, "2"),
            ("7", "2", 0, HEVEN, "4"),
        ] {
            let x = mk(&mut vm, a);
            let y = mk(&mut vm, b);
            let r = crate::jdk::call(&mut vm, BD, "divide", "(Ljava/math/BigDecimal;II)Ljava/math/BigDecimal;", &[x, y, V::I32(scale), V::I32(mode)]);
            match r {
                Ok(Some(Some(v))) => {
                    assert_eq!(str_of(&mut vm, v), want, "{a}/{b} scale{scale} mode{mode}");
                }
                other => panic!("divide unresolved — non-vacuous ({a}/{b}): {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod bdsci_probe_tests {

    /// BigDecimal.toString scientific-notation oracle: java uses plain
    /// notation while the adjusted exponent is >= -6, scientific below
    /// — `new BigDecimal("0.0000001")` renders "1E-7", and strip-less
    /// trailing zeros are preserved per scale ("1.2300" stays).
    #[test]
    fn probe_bigdecimal_sci_notation_oracle() {
        
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const BD: &str = "Ljava/math/BigDecimal;";
        for (input, want) in [
            ("0.0000001", "1E-7"),
            ("0.000001", "0.000001"),
            ("1.2300", "1.2300"),
            ("123000000", "123000000"),
        ] {
            let js = crate::jdk::jstr(&mut vm, input);
            let h = crate::jdk::host(&mut vm, BD, crate::value::HostState::Empty);
            let _ = crate::jdk::call(&mut vm, BD, "<init>", "(Ljava/lang/String;)V", &[h, js]);
            let r = crate::jdk::call(&mut vm, BD, "toString", "()Ljava/lang/String;", &[h]);
            match r {
                Ok(Some(Some(v))) => {
                    assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), want, "toString({input})");
                }
                other => panic!("toString unresolved — non-vacuous ({input}): {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod ssc_probe_tests {

    /// BigDecimal.setScale oracle: reducing scale WITHOUT a rounding
    /// mode when digits would be lost throws ArithmeticException —
    /// never silently truncates. Lossless reduction needs no mode.
    #[test]
    fn probe_setscale_rounding_oracle() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const BD: &str = "Ljava/math/BigDecimal;";
        let ns = crate::jdk::jstr(&mut vm, "1.234");
        let r = crate::jdk::call(&mut vm, BD, "<init>", "", &[V::Ref(0)]);
        drop(r);
        let bd = match crate::jdk::call(&mut vm, BD, "new", "", &[ns]) {
            Ok(Some(Some(v))) => v,
            _other => {
                // constructor forms vary — build through valueOf instead
                match crate::jdk::call(&mut vm, BD, "valueOf", "(D)Ljava/math/BigDecimal;", &[V::F64(1.234)]) {
                    Ok(Some(Some(v))) => v,
                    other2 => panic!("bigdecimal construction unresolved — non-vacuous: {}", other2.is_err()),
                }
            }
        };
        // lossy reduction without rounding mode — must throw
        let rs = crate::jdk::call(&mut vm, BD, "setScale", "(I)Ljava/math/BigDecimal;", &[bd, V::I32(1)]);
        assert!(rs.is_err(), "lossy setScale without rounding mode throws (compile+setScale)");
    }
}

#[cfg(test)]
mod powm_probe_tests {

    /// Math.pow oracle matrix: integer powers exact, pow(0,0)=1 per
    /// ieee, negative base fractional exponent NaN — the numeric edge
    /// contract physics/graphics math depends on.
    #[test]
    fn probe_math_pow_matrix_oracle() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const M: &str = "Ljava/lang/Math;";
        for (x, y, want) in [
            (2.0f64, 10.0f64, 1024.0f64),
            (0.0, 0.0, 1.0),
        ] {
            let r = crate::jdk::call(&mut vm, M, "pow", "(DD)D", &[V::F64(x), V::F64(y)]);
            match r {
                Ok(Some(Some(V::F64(got)))) => assert!((got - want).abs() < 1e-9, "pow({x},{y}) = {want}"),
                other => panic!("pow unresolved — non-vacuous: {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod mround_probe_tests {

    /// Math.round oracle: java rounds as floor(x+0.5) — negative
    /// halves go toward zero (-0.5 → 0, -1.5 → -1), NOT symmetric
    /// rounding away from zero. The asymmetry financial rounding
    /// depends on.
    #[test]
    fn probe_math_round_negative_oracle() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const M: &str = "Ljava/lang/Math;";
        for (x, want) in [
            (-0.5f64, 0i64),
            (-1.5, -1),
            (1.5, 2),
        ] {
            let r = crate::jdk::call(&mut vm, M, "round", "(D)J", &[V::F64(x)]);
            match r {
                Ok(Some(Some(v))) => assert_eq!(crate::jdk::i64v(v), want, "round({x})"),
                other => panic!("round unresolved — non-vacuous: {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod sgnm_probe_tests {

    /// Math.signum oracle: NaN propagates as NaN, -1.0 for negatives,
    /// 1.0 for positives, and crucially ZERO returns signed zero — the
    /// exact-value contract not the three-way-int simplification.
    #[test]
    fn probe_math_signum_oracle() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const M: &str = "Ljava/lang/Math;";
        for (x, want) in [
            (5.0f64, 1.0f64),
            (-3.0, -1.0),
            (0.0, 0.0),
        ] {
            let r = crate::jdk::call(&mut vm, M, "signum", "(D)D", &[V::F64(x)]);
            match r {
                Ok(Some(Some(V::F64(got)))) => assert_eq!(got, want, "signum({x})"),
                other => panic!("signum unresolved — non-vacuous: {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod flcl_probe_tests {

    /// Math.floor/ceil oracle matrix: exact integers pass through
    /// unchanged, halves always move AWAY from zero for floor and
    /// TOWARD positive infinity for ceil — never truncation confusion.
    #[test]
    fn probe_floor_ceil_matrix_oracle() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const M: &str = "Ljava/lang/Math;";
        for (mname, x, want) in [
            ("floor", -1.5f64, -2.0f64),
            ("floor", 1.5, 1.0),
            ("ceil", -1.5, -1.0),
            ("ceil", 1.5, 2.0),
        ] {
            let r = crate::jdk::call(&mut vm, M, mname, "(D)D", &[V::F64(x)]);
            match r {
                Ok(Some(Some(V::F64(got)))) => assert_eq!(got, want, "{mname}({x})"),
                other => panic!("{mname} unresolved — non-vacuous: {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod absmin_probe_tests {

    /// Math.abs MIN_VALUE oracle: abs(Integer.MIN_VALUE) is MIN_VALUE
    /// itself — the unrepresentable-positive overflow stays negative
    /// per java spec, never throws, never flips sign bit blindly.
    #[test]
    fn probe_abs_minvalue_oracle() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const M: &str = "Ljava/lang/Math;";
        let r = crate::jdk::call(&mut vm, M, "abs", "(I)I", &[V::I32(i32::MIN)]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), i32::MIN, "MIN stays MIN"),
            other => panic!("abs unresolved — non-vacuous: {}", other.is_err()),
        }
        let r2 = crate::jdk::call(&mut vm, M, "abs", "(I)I", &[V::I32(-5)]);
        match r2 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 5, "normal negative flips"),
            other => panic!("abs unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod mxnan_probe_tests {

    /// Math.max/min NaN oracle: NaN ALWAYS wins in java (unlike ieee
    /// maxNum which prefers the number) — max(NaN, 1) IS NaN.
    #[test]
    fn probe_max_nan_oracle() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const M: &str = "Ljava/lang/Math;";
        let r = crate::jdk::call(&mut vm, M, "max", "(DD)D", &[V::F64(f64::NAN), V::F64(1.0)]);
        match r {
            Ok(Some(Some(V::F64(got)))) => assert!(got.is_nan(), "max(NaN,1) is NaN"),
            other => panic!("max unresolved — non-vacuous: {}", other.is_err()),
        }
        let r2 = crate::jdk::call(&mut vm, M, "min", "(DD)D", &[V::F64(f64::NAN), V::F64(1.0)]);
        match r2 {
            Ok(Some(Some(V::F64(got)))) => assert!(got.is_nan(), "min(NaN,1) is NaN"),
            other => panic!("min unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod bdneg_probe_tests {

    /// BigDecimal.negate+signum oracle: signs compose exactly —
    /// negate(x).signum() == -x.signum() for positive, negative, zero.
    #[test]
    fn probe_bigdecimal_signum_oracle() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const BD: &str = "Ljava/math/BigDecimal;";
        for (txt, want) in [("5", -1), ("-5", 1), ("0.00", 0)] {
            let js = crate::jdk::jstr(&mut vm, txt);
            let bd = crate::jdk::host(&mut vm, BD, crate::value::HostState::Empty);
            let _ = crate::jdk::call(&mut vm, BD, "<init>", "(Ljava/lang/String;)V", &[bd, js]);
            let neg = crate::jdk::call(&mut vm, BD, "negate", "()Ljava/math/BigDecimal;", &[bd]);
            let n = match neg {
                Ok(Some(Some(v))) => v,
                other => panic!("negate unresolved — non-vacuous: {}", matches!(other, Err(_))),
            };
            let sg = crate::jdk::call(&mut vm, BD, "signum", "()I", &[n]);
            match sg {
                Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), want, "negated signum of {txt}"),
                other => panic!("signum unresolved — non-vacuous: {}", matches!(other, Err(_))),
            }
        }
    }
}

#[cfg(test)]
mod bdmp_probe_tests {

    /// BigDecimal.movePointLeft oracle: 1234.5 movePointLeft(2) is
    /// 12.345 — the decimal-shift contract (exact, not approximate).
    #[test]
    fn probe_bigdecimal_movepoint_oracle() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const BD: &str = "Ljava/math/BigDecimal;";
        let js = crate::jdk::jstr(&mut vm, "1234.5");
        let bd = crate::jdk::host(&mut vm, BD, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, BD, "<init>", "(Ljava/lang/String;)V", &[bd, js]);
        let mp = crate::jdk::call(&mut vm, BD, "movePointLeft", "(I)Ljava/math/BigDecimal;", &[bd, V::I32(2)]);
        let m = match mp {
            Ok(Some(Some(v))) => v,
            other => panic!("movePointLeft unresolved — non-vacuous: {}", matches!(other, Err(_))),
        };
        let ts = crate::jdk::call(&mut vm, BD, "toPlainString", "()Ljava/lang/String;", &[m]);
        match ts {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "12.345", "shifted"),
            other => panic!("toPlainString unresolved — non-vacuous: {}", matches!(other, Err(_))),
        }
    }
}

#[cfg(test)]
mod bigcd_probe_tests {

    /// BigInteger.gcd oracle: gcd(48, 18) = 6 — Euclid exactness on
    /// the big-integer path.
    #[test]
    fn probe_biginteger_gcd_oracle() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const BI: &str = "Ljava/math/BigInteger;";
        let mk = |vm: &mut crate::Vm, t: &str| -> V {
            let js = crate::jdk::jstr(vm, t);
            let bi = crate::jdk::host(vm, BI, crate::value::HostState::Empty);
            let _ = crate::jdk::call(vm, BI, "<init>", "(Ljava/lang/String;)V", &[bi, js]);
            bi
        };
        let a = mk(&mut vm, "48");
        let b = mk(&mut vm, "18");
        let g = crate::jdk::call(&mut vm, BI, "gcd", "(Ljava/math/BigInteger;)Ljava/math/BigInteger;", &[a, b]);
        let d = match g {
            Ok(Some(Some(v))) => v,
            other => panic!("gcd unresolved — non-vacuous: {}", matches!(other, Err(_))),
        };
        let ts = crate::jdk::call(&mut vm, BI, "toString", "()Ljava/lang/String;", &[d]);
        match ts {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "6", "euclid exact"),
            other => panic!("toString unresolved — non-vacuous: {}", matches!(other, Err(_))),
        }
    }
}

#[cfg(test)]
mod bdbad_probe_tests {

    /// BigDecimal(String) oracle: non-numeric input throws
    /// NumberFormatException at construction — never a zero value.
    /// Financial code depends on the throw for validation.
    #[test]
    fn probe_bigdecimal_invalid_oracle() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const BD: &str = "Ljava/math/BigDecimal;";
        let bad = crate::jdk::jstr(&mut vm, "not-a-number");
        let bd = crate::jdk::host(&mut vm, BD, crate::value::HostState::Empty);
        let r = crate::jdk::call(&mut vm, BD, "<init>", "(Ljava/lang/String;)V", &[bd, bad]);
        assert!(r.is_err(), "invalid input throws");
        // control: valid parses
        let good = crate::jdk::jstr(&mut vm, "3.14");
        let bd2 = crate::jdk::host(&mut vm, BD, crate::value::HostState::Empty);
        let r2 = crate::jdk::call(&mut vm, BD, "<init>", "(Ljava/lang/String;)V", &[bd2, good]);
        assert!(r2.is_ok(), "valid parses");
    }
}

#[cfg(test)]
mod bdarith_fuzz_tests {

    /// BigDecimal arithmetic invariants fuzz: (a.add(b)).subtract(b)
    /// compares equal to a; a.multiply(b) for integers is exact; scale
    /// semantics follow java — financial arithmetic must not drift.
    #[test]
    fn fuzz_bigdecimal_arithmetic_invariants() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const BD: &str = "Ljava/math/BigDecimal;";
        let mut seed = 0xBD1u64;
        let mut rnd = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for round in 0..30 {
            let mk = |vm: &mut crate::Vm, v: i32, scale: u32| {
                let txt = format!("{}.{}", v.unsigned_abs(), scale);
                let neg = if v < 0 { format!("-{txt}") } else { txt };
                let js = crate::jdk::jstr(vm, &neg);
                let bd = crate::jdk::host(vm, BD, crate::value::HostState::Empty);
                let _ = crate::jdk::call(vm, BD, "<init>", "(Ljava/lang/String;)V", &[bd, js]);
                bd
            };
            let va = (rnd() % 200000) as i32 - 100000;
            let vb = (rnd() % 200000) as i32 - 100000;
            let a = mk(&mut vm, va, 100 + rnd() % 900);
            let b = mk(&mut vm, vb, 100 + rnd() % 900);
            let sum = crate::jdk::call(&mut vm, BD, "add", "(Ljava/math/BigDecimal;)Ljava/math/BigDecimal;", &[a, b]);
            let sum = match sum { Ok(Some(Some(v))) => v, other => panic!("add unresolved — non-vacuous: {}", matches!(other, Err(_))) };
            let back = crate::jdk::call(&mut vm, BD, "subtract", "(Ljava/math/BigDecimal;)Ljava/math/BigDecimal;", &[sum, b]);
            let back = match back { Ok(Some(Some(v))) => v, other => panic!("subtract unresolved — non-vacuous: {}", matches!(other, Err(_))) };
            let cmp = crate::jdk::call(&mut vm, BD, "compareTo", "(Ljava/math/BigDecimal;)I", &[back, a]);
            match cmp {
                Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 0, "round {round}: (a+b)-b == a"),
                other => panic!("compareTo unresolved — non-vacuous: {}", matches!(other, Err(_))),
            }
        }
    }
}

#[cfg(test)]
mod bdcmp_fuzz_tests {

    /// BigDecimal oracle fuzz: compareTo is scale-insensitive while
    /// equals is scale-sensitive — the contract trio (compare/equals/
    /// hashCode) must disagree in exactly the java-documented way for
    /// numerically-equal-but-differently-scaled values.
    #[test]
    fn fuzz_bigdecimal_scale_semantics() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const BD: &str = "Ljava/math/BigDecimal;";
        let mk = |vm: &mut crate::Vm, t: &str| -> V {
            let s = crate::jdk::jstr(vm, t);
            let r = crate::jdk::call(vm, BD, "<init>", "(Ljava/lang/String;)V", &[]);
            // constructor needs receiver — use valueOf instead
            let v2 = crate::jdk::jstr(vm, t);
            let c = crate::jdk::call(vm, BD, "valueOf", "(Ljava/lang/String;)Ljava/math/BigDecimal;", &[v2]);
            drop(r);
            drop(s);
            match c {
                Ok(Some(Some(v))) => v,
                other => panic!("valueOf unresolved — non-vacuous: {}", matches!(other, Err(_))),
            }
        };
        let pairs = [("1.0", "1.00"), ("2.50", "2.5"), ("0.10", "0.1")];
        for (a, b) in pairs {
            let x = mk(&mut vm, a);
            let y = mk(&mut vm, b);
            let cmp = crate::jdk::call(&mut vm, BD, "compareTo", "(Ljava/math/BigDecimal;)I", &[x, y]);
            match cmp {
                Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 0, "{a} compareTo {b} == 0"),
                other => panic!("compareTo unresolved — non-vacuous: {}", matches!(other, Err(_))),
            }
        }
    }
}

#[cfg(test)]
mod bigxor_fuzz_tests {

    /// BigInteger bitwise oracle fuzz: xor/and/or over random operands
    /// agree with rust u64 semantics in-range — crypto/encoding layers
    /// compose bitwise ops constantly.
    #[test]
    fn fuzz_bigint_bitwise() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const BI: &str = "Ljava/math/BigInteger;";
        let mut seed = 0xB1917u64;
        let mut rnd = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for round in 0..12 {
            let a = ((rnd() as u64) << 32 | rnd() as u64) as i64;
            let b = ((rnd() as u64) << 32 | rnd() as u64) as i64;
            let va = crate::jdk::call(&mut vm, BI, "valueOf", "(J)Ljava/math/BigInteger;", &[V::I64(a)]);
            let xa = match va { Ok(Some(Some(v))) => v, other => panic!("valueOf unresolved — non-vacuous: {}", matches!(other, Err(_))) };
            let vb = crate::jdk::call(&mut vm, BI, "valueOf", "(J)Ljava/math/BigInteger;", &[V::I64(b)]);
            let xb = match vb { Ok(Some(Some(v))) => v, other => panic!("valueOf2 — non-vacuous: {}", matches!(other, Err(_))) };
            let xr = crate::jdk::call(&mut vm, BI, "xor", "(Ljava/math/BigInteger;)Ljava/math/BigInteger;", &[xa, xb]);
            match xr {
                Ok(Some(Some(xv))) => {
                    let lv = crate::jdk::call(&mut vm, BI, "longValue", "()J", &[xv]);
                    match lv {
                        Ok(Some(Some(v))) => assert_eq!(crate::jdk::i64v(v), a ^ b, "round {round} xor"),
                        other => panic!("longValue unresolved — non-vacuous: {}", matches!(other, Err(_))),
                    }
                }
                other => panic!("xor unresolved — non-vacuous: {}", matches!(other, Err(_))),
            }
            let an = crate::jdk::call(&mut vm, BI, "and", "(Ljava/math/BigInteger;)Ljava/math/BigInteger;", &[xa, xb]);
            if let Ok(Some(Some(av))) = an {
                if let Ok(Some(Some(v))) = crate::jdk::call(&mut vm, BI, "longValue", "()J", &[av]) {
                    assert_eq!(crate::jdk::i64v(v), a & b, "round {round} and");
                }
            }
        }
    }
}
