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

pub(crate) fn bd_of(vm: &Vm, h: u32) -> Option<f64> {
    match vm.heap.get(h) {
        Some(Obj::Host {
            desc,
            state: HostState::Slot(V::F64(f)),
            ..
        }) if desc == "Ljava/math/BigDecimal;" => Some(*f),
        Some(Obj::Host {
            desc,
            state: HostState::Slot(V::I32(i)),
            ..
        }) if desc == "Ljava/math/BigDecimal;" => Some(*i as f64),
        Some(Obj::Host {
            desc,
            state: HostState::Slot(V::I64(i)),
            ..
        }) if desc == "Ljava/math/BigDecimal;" => Some(*i as f64),
        _ => None,
    }
}

fn set_bd(vm: &mut Vm, h: u32, f: f64) {
    if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(h) {
        *state = HostState::Slot(V::F64(f));
    }
}

fn new_bd(vm: &mut Vm, f: f64) -> V {
    host(vm, "Ljava/math/BigDecimal;", HostState::Slot(V::F64(f)))
}

fn value_string(vm: &Vm, v: V) -> Option<String> {
    sv(vm, v)
}

fn num(vm: &Vm, v: V) -> f64 {
    match v {
        V::I32(i) => i as f64,
        V::I64(i) => i as f64,
        V::F32(f) => f as f64,
        V::F64(f) => f,
        V::Ref(h) => bd_of(vm, h)
            .or_else(|| value_string(vm, v).and_then(|s| s.trim().parse().ok()))
            .unwrap_or(0.0),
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

fn round_unit(x: f64, mode: i32) -> f64 {
    match mode {
        ROUND_UP => x.signum() * x.abs().ceil(),
        ROUND_DOWN => x.trunc(),
        ROUND_CEILING => x.ceil(),
        ROUND_FLOOR => x.floor(),
        ROUND_HALF_DOWN => {
            if (x.fract().abs() - 0.5).abs() < 1e-12 {
                x.trunc()
            } else {
                x.round()
            }
        }
        ROUND_HALF_EVEN => {
            let floor = x.floor();
            let diff = x - floor;
            if diff < 0.5 {
                floor
            } else if diff > 0.5 {
                floor + 1.0
            } else if (floor / 2.0).fract() == 0.0 {
                floor
            } else {
                floor + 1.0
            }
        }
        _ => x.round(),
    }
}

fn round_scale_mode(f: f64, scale: i32, mode: i32) -> f64 {
    let scale = scale.clamp(-300, 300);
    round_decimal(f, scale, mode)
}

/// Decimal rounding on the digit string rather than binary scaling:
/// `f * 10^scale / 10^scale` is a noise source whenever 10^scale is not
/// exactly representable — evalex's DECIMAL128 MathContext (precision 34)
/// scaled values by 10^32 and turned the exact sum 7+8 into
/// `15.000000000000002` in the fossify Calculator history. The exact
/// decimal expansion of a finite f64 is finite, so rounding its decimal
/// representation and parsing back is exact at f64 granularity.
fn round_decimal(f: f64, scale: i32, mode: i32) -> f64 {
    if !f.is_finite() || f == 0.0 {
        return f;
    }
    let neg = f.is_sign_negative();
    // 17 significant digits round-trip any f64 exactly.
    let sci = format!("{:.16e}", f.abs());
    let Some((mantissa, exp_s)) = sci.split_once('e') else { return f };
    let exp10: i32 = exp_s.parse().unwrap_or(0);
    let digits: String = mantissa.chars().filter(|c| c.is_ascii_digit()).collect();
    // value = 0.d1d2..d17 × 10^(exp10+1); digit di sits at 10^(exp10+1-i).
    let big_e = exp10 + 1;
    // Keep digits down to 10^(-scale): count = big_e + scale.
    let keep = big_e as i64 + scale as i64;
    if keep >= 17 {
        // Nothing the rounding could change survives the f64 round trip.
        return f;
    }
    let bytes = digits.as_bytes();
    let d = |i: usize| -> u32 { (bytes[i] - b'0') as u32 };
    if keep <= 0 {
        // Everything is discarded — the result is zero, or the smallest
        // unit at this scale when the rounding mode rounds away/up. The
        // value relative to the unit is 0.digits × 10^keep: negative keep
        // is always below half a unit, keep == 0 compares digit-by-digit.
        let any_nonzero = bytes.iter().any(|b| *b != b'0');
        let unit = 10f64.powi(-scale);
        let d0 = d(0);
        let rest_nonzero = bytes[1..].iter().any(|b| *b != b'0');
        let up = match mode {
            ROUND_UP => any_nonzero,
            ROUND_DOWN => false,
            ROUND_CEILING => !neg && any_nonzero,
            ROUND_FLOOR => neg && any_nonzero,
            _ if keep < 0 => false,
            ROUND_HALF_UP => d0 >= 5,
            ROUND_HALF_DOWN => d0 > 5 || (d0 == 5 && rest_nonzero),
            // tie goes to the even candidate — zero is always even.
            ROUND_HALF_EVEN => d0 > 5 || (d0 == 5 && rest_nonzero),
            _ => d0 >= 5,
        };
        let out = if up { unit } else { 0.0 };
        return if neg { -out } else { out };
    }
    let keep = keep as usize;
    let first_discarded = d(keep);
    let rest_nonzero = bytes[keep + 1..].iter().any(|b| *b != b'0');
    let round_up = match mode {
        ROUND_UP => first_discarded > 0 || rest_nonzero,
        ROUND_DOWN => false,
        ROUND_CEILING => !neg && (first_discarded > 0 || rest_nonzero),
        ROUND_FLOOR => neg && (first_discarded > 0 || rest_nonzero),
        ROUND_HALF_UP => first_discarded >= 5,
        ROUND_HALF_DOWN => first_discarded > 5 || (first_discarded == 5 && rest_nonzero),
        ROUND_HALF_EVEN => {
            first_discarded > 5
                || (first_discarded == 5 && rest_nonzero)
                || (first_discarded == 5 && !rest_nonzero && d(keep - 1) % 2 == 1)
        }
        _ => first_discarded >= 5,
    };
    let mut kept: Vec<u8> = bytes[..keep].to_vec();
    let mut big_e = big_e;
    if round_up {
        let mut i = keep;
        loop {
            if i == 0 {
                kept.insert(0, b'1');
                big_e += 1;
                break;
            }
            i -= 1;
            if kept[i] == b'9' {
                kept[i] = b'0';
            } else {
                kept[i] += 1;
                break;
            }
        }
        kept.truncate(keep);
    }
    // Reassemble 0.kept × 10^big_e.
    let mantissa_str: String = kept.iter().map(|b| (*b - b'0' + b'0') as char).collect();
    let assembled: f64 = format!("0.{mantissa_str}e{big_e}").parse().unwrap_or(f.abs());
    if neg {
        -assembled
    } else {
        assembled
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

fn round_precision(f: f64, precision: i32, mode: i32) -> f64 {
    if precision <= 0 || f == 0.0 || !f.is_finite() {
        return f;
    }
    let exponent = f.abs().log10().floor() as i32;
    let scale = precision - 1 - exponent;
    round_scale_mode(f, scale, mode)
}

fn apply_mc(vm: &Vm, args: &[V], f: f64) -> f64 {
    for a in args.iter().skip(1) {
        if let Some((precision, mode)) = mc_parts(vm, *a) {
            return round_precision(f, precision, mode);
        }
    }
    f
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
            | "min" | "max" | "and" | "or" | "xor" | "andNot" | "mod" | "modPow" => {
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
    if crate::dbg_flag("OVELO_MATHDBG") {
        eprintln!("[mathdbg] {name} argc={} args={args:?}", args.len());
    }
    let tf = match this {
        V::Ref(h) => bd_of(vm, h).unwrap_or(0.0),
        _ => 0.0,
    };
    Ok(match name {
        "<init>" => {
            if let V::Ref(h) = this {
                let f = args.get(1).copied().map(|v| num(vm, v)).unwrap_or(0.0);
                set_bd(vm, h, apply_mc(vm, args, f));
            }
            Some(None)
        }
        "valueOf" => {
            let unscaled = num(vm, args.first().copied().unwrap_or(V::I32(0)));
            let scale = args.get(1).map(|v| i32v(*v)).unwrap_or(0);
            Some(Some(new_bd(vm, unscaled / 10f64.powi(scale))))
        }
        "add" => Some(Some(new_bd(vm, apply_mc(vm, args, tf + num(vm, args[1]))))),
        "subtract" => Some(Some(new_bd(vm, apply_mc(vm, args, tf - num(vm, args[1]))))),
        "multiply" => Some(Some(new_bd(vm, apply_mc(vm, args, tf * num(vm, args[1]))))),
        "divide" => {
            let d = num(vm, args[1]);
            if d == 0.0 {
                return Err(vm.throw_builtin("Ljava/lang/ArithmeticException;", "Division by zero"));
            }
            let raw = tf / d;
            let rounded = if args.len() >= 4 {
                round_scale_mode(raw, i32v(args[2]), rounding_mode(vm, args[3]))
            } else {
                apply_mc(vm, args, raw)
            };
            Some(Some(new_bd(vm, rounded)))
        }
        "remainder" => {
            let d = num(vm, args[1]);
            if d == 0.0 {
                return Err(vm.throw_builtin("Ljava/lang/ArithmeticException;", "Division by zero"));
            }
            Some(Some(new_bd(vm, apply_mc(vm, args, tf % d))))
        }
        "divideToIntegralValue" => {
            let d = num(vm, args[1]);
            if d == 0.0 {
                return Err(vm.throw_builtin("Ljava/lang/ArithmeticException;", "Division by zero"));
            }
            Some(Some(new_bd(vm, apply_mc(vm, args, (tf / d).trunc()))))
        }
        "pow" => Some(Some(new_bd(
            vm,
            apply_mc(
                vm,
                args,
                tf.powi(i32v(args.get(1).copied().unwrap_or(V::I32(0)))),
            ),
        ))),
        "sqrt" => Some(Some(new_bd(vm, apply_mc(vm, args, tf.sqrt())))),
        "negate" => Some(Some(new_bd(vm, -tf))),
        "abs" => Some(Some(new_bd(vm, tf.abs()))),
        "plus" => Some(Some(new_bd(vm, apply_mc(vm, args, tf)))),
        "round" => Some(Some(new_bd(vm, apply_mc(vm, args, tf)))),
        "stripTrailingZeros" => Some(Some(new_bd(vm, tf))),
        "setScale" => {
            let scale = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            let mode = args
                .get(2)
                .map(|v| rounding_mode(vm, *v))
                .unwrap_or(ROUND_HALF_UP);
            Some(Some(new_bd(vm, round_scale_mode(tf, scale, mode))))
        }
        "scale" => {
            let s = fmt_bd(tf);
            let n = s.rsplit_once('.').map(|(_, f)| f.len() as i32).unwrap_or(0);
            Some(Some(V::I32(n)))
        }
        "precision" => {
            let s = fmt_bd(tf.abs());
            let n = s.chars().filter(|c| c.is_ascii_digit()).count() as i32;
            Some(Some(V::I32(n.max(1))))
        }
        "signum" => Some(Some(V::I32(if tf > 0.0 {
            1
        } else if tf < 0.0 {
            -1
        } else {
            0
        }))),
        "movePointLeft" => {
            let n = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            Some(Some(new_bd(vm, tf / 10f64.powi(n))))
        }
        "movePointRight" => {
            let n = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            Some(Some(new_bd(vm, tf * 10f64.powi(n))))
        }
        "max" => Some(Some(new_bd(vm, tf.max(num(vm, args[1]))))),
        "min" => Some(Some(new_bd(vm, tf.min(num(vm, args[1]))))),
        "compareTo" => {
            let other = num(vm, args.get(1).copied().unwrap_or(V::I32(0)));
            Some(Some(V::I32(if tf > other {
                1
            } else if tf < other {
                -1
            } else {
                0
            })))
        }
        "equals" => {
            let other = args.get(1).copied().unwrap_or(V::Ref(0));
            let eq = match other {
                V::Ref(0) => false,
                V::Ref(h) => bd_of(vm, h).is_some_and(|f| f == tf),
                _ => false,
            };
            Some(Some(V::I32(eq as i32)))
        }
        "hashCode" => Some(Some(V::I32((tf.to_bits() ^ (tf.to_bits() >> 32)) as i32))),
        "toString" | "toPlainString" | "toEngineeringString" => {
            Some(Some(jdynstr(vm, &fmt_bd(tf))))
        }
        "doubleValue" => Some(Some(V::F64(tf))),
        "floatValue" => Some(Some(V::F32(tf as f32))),
        "longValue" | "longValueExact" => Some(Some(V::I64(tf as i64))),
        "intValue" | "intValueExact" => Some(Some(V::I32(tf as i32))),
        "shortValue" | "shortValueExact" => Some(Some(V::I32(tf as i16 as i32))),
        "byteValue" | "byteValueExact" => Some(Some(V::I32(tf as i8 as i32))),
        _ => None,
    })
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
    #[test]
    fn mathcontext_precision34_preserves_exact_values() {
        // direct: 15.0 at precision 34 (scale 32) must stay bit-exact
        let r = round_precision(15.0, 34, ROUND_HALF_UP);
        assert_eq!(r.to_bits(), 15.0f64.to_bits(), "exact values must survive precision-34 rounding");
        // rounding must still happen when digits exceed the precision
        let noisy = 0.1f64 + 0.2; // 0.30000000000000004
        let r = round_precision(noisy, 16, ROUND_HALF_UP);
        assert_eq!(r, 0.3, "precision 16 rounds the f64 noise tail away");
        // half-up tie behavior at a real scale boundary
        assert_eq!(round_scale_mode(2.5, 0, ROUND_HALF_UP), 3.0);
        assert_eq!(round_scale_mode(2.4, 0, ROUND_HALF_UP), 2.0);
        assert_eq!(round_scale_mode(-2.5, 0, ROUND_HALF_UP), -3.0);
        assert_eq!(round_scale_mode(0.125, 2, ROUND_HALF_UP), 0.13);
        // fraction-digit scaling with inexact powers of ten
        assert_eq!(round_scale_mode(15.0, 32, ROUND_HALF_UP), 15.0);
        // HALF_EVEN tie: round to even last-kept digit
        assert_eq!(round_scale_mode(0.5, 0, ROUND_HALF_EVEN), 0.0);
        assert_eq!(round_scale_mode(1.5, 0, ROUND_HALF_EVEN), 2.0);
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
                state: HostState::Slot(V::F64(f)),
                ..
            }) => assert_eq!(f.to_bits(), 15.0f64.to_bits(), "7+8 under DECIMAL128 must be exactly 15"),
            other => panic!("unexpected sum object: {other:?}"),
        }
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
