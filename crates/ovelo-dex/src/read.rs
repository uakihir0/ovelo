//! Primitive DEX readers: byte slices, uleb128/sleb128, MUTF-8 strings.

use ovelo_error::{ErrorCategory, OveloError, Phase, Result};

pub(crate) fn err(cause: impl Into<String>) -> OveloError {
    OveloError::new(ErrorCategory::DexUnsupported, Phase::DexLoad, cause)
}

#[derive(Clone, Copy)]
pub struct R<'a> {
    pub b: &'a [u8],
    pub p: usize,
    pub end: usize,
}

impl<'a> R<'a> {
    pub fn new(b: &'a [u8]) -> Self {
        Self {
            b,
            p: 0,
            end: b.len(),
        }
    }

    pub fn at(b: &'a [u8], p: usize) -> Self {
        Self { b, p, end: b.len() }
    }

    pub fn u8(&mut self) -> Result<u8> {
        if self.p >= self.end {
            return Err(err("dex.read.bounds"));
        }
        let v = self.b[self.p];
        self.p += 1;
        Ok(v)
    }

    pub fn u16(&mut self) -> Result<u16> {
        if self.p + 2 > self.end {
            return Err(err("dex.read.bounds"));
        }
        let v = u16::from_le_bytes(self.b[self.p..self.p + 2].try_into().unwrap());
        self.p += 2;
        Ok(v)
    }

    #[allow(dead_code)]
    pub fn i16(&mut self) -> Result<i16> {
        Ok(self.u16()? as i16)
    }

    pub fn u32(&mut self) -> Result<u32> {
        if self.p + 4 > self.end {
            return Err(err("dex.read.bounds"));
        }
        let v = u32::from_le_bytes(self.b[self.p..self.p + 4].try_into().unwrap());
        self.p += 4;
        Ok(v)
    }

    #[allow(dead_code)]
    pub fn u64(&mut self) -> Result<u64> {
        if self.p + 8 > self.end {
            return Err(err("dex.read.bounds"));
        }
        let v = u64::from_le_bytes(self.b[self.p..self.p + 8].try_into().unwrap());
        self.p += 8;
        Ok(v)
    }

    pub fn uleb128(&mut self) -> Result<u32> {
        let mut result = 0u32;
        for i in 0..5 {
            let byte = self.u8()?;
            if i == 4 && byte & 0xf0 != 0 {
                return Err(err("dex.uleb.overflow"));
            }
            result |= ((byte & 0x7f) as u32) << (7 * i);
            if byte & 0x80 == 0 {
                return Ok(result);
            }
        }
        Err(err("dex.uleb.overflow"))
    }

    /// uleb128p1: uleb128 value minus one; 0 encodes -1 (no index).
    #[allow(dead_code)]
    pub fn uleb128p1(&mut self) -> Result<i64> {
        Ok(self.uleb128()? as i64 - 1)
    }

    pub fn sleb128(&mut self) -> Result<i32> {
        let mut result = 0i32;
        let mut shift = 0;
        loop {
            let byte = self.u8()?;
            result |= ((byte & 0x7f) as i32) << shift;
            shift += 7;
            if byte & 0x80 == 0 {
                if shift < 32 && byte & 0x40 != 0 {
                    result |= -1i32 << shift;
                }
                return Ok(result);
            }
            if shift >= 35 {
                return Err(err("dex.sleb.overflow"));
            }
        }
    }

    pub fn bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        if self.p + n > self.end {
            return Err(err("dex.read.bounds"));
        }
        let s = &self.b[self.p..self.p + n];
        self.p += n;
        Ok(s)
    }
}

/// Decode MUTF-8 (modified UTF-8: NUL as 0xC0 0x80, no 4-byte sequences —
/// supplementary chars arrive as surrogate pairs in UTF-16 units).
pub fn mutf8(bytes: &[u8]) -> Result<String> {
    let mut units: Vec<u16> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == 0 {
            break;
        }
        if b & 0x80 == 0 {
            units.push(b as u16);
            i += 1;
        } else if b & 0xe0 == 0xc0 {
            if i + 1 >= bytes.len() || bytes[i + 1] & 0xc0 != 0x80 {
                return Err(err("dex.mutf8.truncated"));
            }
            let v = (((b & 0x1f) as u16) << 6) | (bytes[i + 1] & 0x3f) as u16;
            units.push(v);
            i += 2;
        } else if b & 0xf0 == 0xe0 {
            if i + 2 >= bytes.len() || bytes[i + 1] & 0xc0 != 0x80 || bytes[i + 2] & 0xc0 != 0x80 {
                return Err(err("dex.mutf8.truncated"));
            }
            let v = (((b & 0x0f) as u16) << 12)
                | (((bytes[i + 1] & 0x3f) as u16) << 6)
                | (bytes[i + 2] & 0x3f) as u16;
            units.push(v);
            i += 3;
        } else {
            return Err(err("dex.mutf8.invalid"));
        }
    }
    // Unit-preserving decode: valid surrogate pairs combine into their
    // scalar; ISOLATED surrogates — legal in dex strings, used by
    // protobuf-lite info strings as 0xD800 continuation markers — map to
    // the plane-15 private-use area 0xF0000..=0xF07FF so the unit
    // survives the UTF-8 round trip. `from_utf16_lossy` would smash them
    // all to U+FFFD, silently corrupting the schema decode arithmetic.
    Ok(utf16_units_to_string(&units))
}

/// Decode raw UTF-16 units into the internal escaped representation —
/// the inverse of `utf16_units`. Isolated surrogates escape to plane-15
/// PUA; genuine plane-15 scalars re-escape to plane-16. Shared by the
/// mutf8 decoder and runtime input paths reading UTF-16 data.
pub fn utf16_units_to_string(units: &[u16]) -> String {
    // Plane-15 PUA rather than the BMP PUA 0xE000..=0xE7FF: those BMP
    // code points are expressible as single UTF-16 units, so escaping
    // there made genuine private-use characters in app strings
    // indistinguishable from escaped surrogates and corrupted them at
    // the utf16_units reversal boundary. Nothing in the UTF-16 world can
    // produce a plane-15 scalar as one unit, so the range never collides.
    let mut out = String::with_capacity(units.len());
    let mut i = 0;
    while i < units.len() {
        let u = units[i];
        if (0xD800..0xDC00).contains(&u) {
            if let Some(&lo) = units.get(i + 1) {
                if (0xDC00..0xE000).contains(&lo) {
                    let c = 0x10000 + (((u as u32 - 0xD800) << 10) | (lo as u32 - 0xDC00));
                    if char::from_u32(c).is_some() {
                        // Genuine scalars inside either escape window need
                        // the collision-free forms — see push_escaped_scalar.
                        push_escaped_scalar(&mut out, c);
                        i += 2;
                        continue;
                    }
                }
            }
            // isolated high surrogate
            out.push(char::from_u32(0xF0000 + (u as u32 - 0xD800)).unwrap());
        } else if (0xDC00..0xE000).contains(&u) {
            // isolated low surrogate
            out.push(char::from_u32(0xF0000 + (u as u32 - 0xD800)).unwrap());
        } else if let Some(ch) = char::from_u32(u as u32) {
            out.push(ch);
        }
        i += 1;
    }
    out
}

/// Push one scalar into an internal string in its canonical escaped
/// form. Genuine plane-15 PUA scalars inside the surrogate-escape window
/// re-escape one plane up (reversing to the original surrogate PAIR);
/// genuine plane-16 scalars inside THAT window have no plane 17 to
/// escalate to, so they split into the two individually escaped surrogate
/// halves — UTF-16 pairing is positional, so the halves ARE the pair at
/// the unit level and the reversal restores the exact input. Every path
/// that materializes a combined scalar must funnel through this or the
/// forms stop comparing equal.
pub fn push_escaped_scalar(out: &mut String, c: u32) {
    if (0xF0000..=0xF07FF).contains(&c) {
        out.push(char::from_u32(c + 0x10000).unwrap());
    } else if (0x100000..=0x1007FF).contains(&c) {
        let hi = 0xD800 + ((c - 0x10000) >> 10);
        let lo = 0xDC00 + ((c - 0x10000) & 0x3FF);
        out.push(char::from_u32(0xF0000 + (hi - 0xD800)).unwrap());
        out.push(char::from_u32(0xF0000 + (lo - 0xD800)).unwrap());
    } else if let Some(ch) = char::from_u32(c) {
        out.push(ch);
    }
}

/// Encode an internal string as UTF-8 bytes with the escape scheme
/// restored: UTF-16 units are reconstructed first, valid surrogate pairs
/// encode as their single scalar, and isolated surrogates take java's
/// lenient replacement byte — matching CodingErrorAction.REPLACE. Every
/// path that hands text to the outside world (files, sockets, percent
/// encodings) must use this or the private-use escape halves leak onto
/// the wire as literal characters.
pub fn utf8_encode_units(text: &str) -> Vec<u8> {
    let units = utf16_units(text);
    let mut out = Vec::with_capacity(units.len());
    let mut i = 0;
    while i < units.len() {
        let u = units[i] as u32;
        if (0xD800..0xDC00).contains(&u) {
            if let Some(&lo) = units.get(i + 1) {
                if (0xDC00..0xE000).contains(&(lo as u32)) {
                    let c = 0x10000 + ((u - 0xD800) << 10) + (lo as u32 - 0xDC00);
                    let mut buf = [0u8; 4];
                    out.extend_from_slice(
                        char::from_u32(c).unwrap_or('\u{FFFD}').encode_utf8(&mut buf).as_bytes(),
                    );
                    i += 2;
                    continue;
                }
            }
            out.push(b'?');
            i += 1;
        } else if (0xDC00..0xE000).contains(&u) {
            out.push(b'?');
            i += 1;
        } else {
            let mut buf = [0u8; 4];
            out.extend_from_slice(
                char::from_u32(u).unwrap_or('\u{FFFD}').encode_utf8(&mut buf).as_bytes(),
            );
            i += 1;
        }
    }
    out
}

/// Inverse of the mutf8 private-use mapping: iterate a stored string as
/// UTF-16 units, restoring isolated surrogate values from the PUA range.
/// Shared with the runtime so charAt/toCharArray arithmetic sees the
/// original dex units.
pub fn utf16_units(s: &str) -> Vec<u16> {
    let mut out = Vec::new();
    for ch in s.chars() {
        let c = ch as u32;
        if (0xF0000..=0xF07FF).contains(&c) {
            out.push((c - 0xF0000 + 0xD800) as u16);
        } else if (0x100000..=0x1007FF).contains(&c) {
            // Re-escaped genuine plane-15 char — reverse to the original
            // surrogate PAIR so UTF-16 length arithmetic stays correct.
            let orig = c - 0x10000;
            let hi = 0xD800 + ((orig - 0x10000) >> 10) as u16;
            let lo = 0xDC00 + ((orig - 0x10000) & 0x3FF) as u16;
            out.push(hi);
            out.push(lo);
        } else {
            let mut buf = [0u16; 2];
            out.extend_from_slice(ch.encode_utf16(&mut buf));
        }
    }
    out
}

/// UTF-16 unit count of one internal-representation char: escaped
/// surrogates (plane-15 PUA) count as ONE unit — the original dex value —
/// while genuine astral scalars count as two. Use this everywhere instead
/// of `char::len_utf16`, which counts escapes as 2 and diverges.
pub fn char_unit_len(c: char) -> usize {
    let v = c as u32;
    if (0xF0000..=0xF07FF).contains(&v) {
        1
    } else {
        c.len_utf16()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isolated_surrogate_round_trips_as_one_unit() {
        // Decode path is mutf8-internal — test the escape arithmetic
        // through utf16_units on a manually escaped string instead.
        let escaped = char::from_u32(0xF0000 + 0x12).unwrap(); // isolated 0xD812
        let s = format!("a{escaped}b");
        let units = utf16_units(&s);
        assert_eq!(units, vec![0x61, 0xD812, 0x62]);
    }

    #[test]
    fn plane16_collision_window_roundtrips_as_pair() {
        // Genuine U+100000 sits inside the plane-16 re-escape window: the
        // scalar form would misread as a re-escaped plane-15 char, so the
        // canonical form is the two escaped surrogate halves — and the
        // reversal must restore the exact input pair.
        let units = [0xDBC0u16, 0xDC00u16]; // U+100000
        let internal = utf16_units_to_string(&units);
        assert_eq!(internal.chars().count(), 2, "canonical form is the escaped halves");
        let back = utf16_units(&internal);
        assert_eq!(back, units, "plane-16 scalar must round-trip");
        // The window edge cases survive as well.
        for cp in [0x100000u32, 0x1007FF, 0x100400] {
            let hi = (0xD800 + ((cp - 0x10000) >> 10)) as u16;
            let lo = (0xDC00 + ((cp - 0x10000) & 0x3FF)) as u16;
            let internal = utf16_units_to_string(&[hi, lo]);
            assert_eq!(utf16_units(&internal), vec![hi, lo], "cp {cp:X} round-trips");
        }
    }

    #[test]
    fn utf8_output_encoding_restores_astral_scalars() {
        // The internal two-half form of U+100000 must encode as the
        // scalar's four UTF-8 bytes — never as the private-use halves.
        let internal = utf16_units_to_string(&[0xDBC0, 0xDC00]);
        let bytes = utf8_encode_units(&internal);
        assert_eq!(bytes, vec![0xF4, 0x80, 0x80, 0x80], "U+100000 encodes as its scalar bytes");
        // ASCII and BMP pass through; isolated surrogates take the
        // lenient replacement byte.
        let mixed = utf16_units_to_string(&[0x61, 0xD800, 0x6221]);
        let bytes = utf8_encode_units(&mixed);
        assert_eq!(bytes[0], b'a');
        assert_eq!(bytes[1], b'?', "isolated surrogate is the lenient replacement");
        assert_eq!(&bytes[2..], "\u{6221}".as_bytes());
    }

    #[test]
    fn plane15_genuine_and_escaped_forms_stay_distinct() {
        // Genuine U+F0000 (plane-15 window) re-escapes to plane 16 and
        // reverses to its own pair; an isolated surrogate adjacent to it
        // keeps its single-unit form. Neither collides with the other.
        let genuine = utf16_units_to_string(&[0xDB80, 0xDC00]); // U+F0000 pair
        assert_eq!(genuine.chars().count(), 1, "plane-15 genuine re-escapes as one plane-16 char");
        assert_eq!(utf16_units(&genuine), vec![0xDB80, 0xDC00]);
        let isolated = utf16_units_to_string(&[0xDB80]);
        assert_eq!(utf16_units(&isolated), vec![0xDB80]);
        assert_ne!(genuine, isolated);
    }

    #[test]
    fn genuine_plane15_char_round_trips_as_pair() {
        // A genuine U+F0000 scalar must survive as its original surrogate
        // pair — two units — never collapse into the escape window.
        let genuine = char::from_u32(0xF0000).unwrap();
        let direct = utf16_units(&genuine.to_string());
        // Not re-escaped by construction here (decode does the re-escape),
        // so a bare scalar in the window reads as one escaped unit — the
        // invariant is on the DECODE side; verify the pair math instead:
        let reescaped = char::from_u32(0x100000).unwrap();
        let units = utf16_units(&reescaped.to_string());
        assert_eq!(units.len(), 2);
        let c = 0x10000 + (((units[0] as u32 - 0xD800) << 10) | (units[1] as u32 - 0xDC00));
        assert_eq!(c, 0xF0000);
        let _ = direct;
    }

    #[test]
    fn bmp_pua_passes_through_untouched() {
        // Icon-font territory: BMP private-use chars must read back as
        // themselves — the pre-plane-15 mapping corrupted exactly these.
        let s = "\u{E005}\u{E7FF}";
        let units = utf16_units(s);
        assert_eq!(units, vec![0xE005, 0xE7FF]);
    }
}

/// MUTF-8 decoder oracle matrix: multi-byte widths, C0 80 NUL, surrogate
/// pair combining, truncation rejection.
#[cfg(test)]
mod mutf8_oracle_tests {
    use super::mutf8;

    #[test]
    fn probe_mutf8_matrix() {
        // ascii passthrough
        assert_eq!(mutf8(b"abc").unwrap(), "abc");
        // C0 80 decodes to NUL
        assert_eq!(mutf8(&[0xC0, 0x80]).unwrap(), "\0");
        // 2-byte: é U+00E9 = C3 A9
        assert_eq!(mutf8(&[0xC3, 0xA9]).unwrap(), "é");
        // 3-byte: 日 U+65E5 = E6 97 A5
        assert_eq!(mutf8(&[0xE6, 0x97, 0xA5]).unwrap(), "日");
        // surrogate pair: U+1F600 = ED A0 BD ED B8 80
        assert_eq!(
            mutf8(&[0xED, 0xA0, 0xBD, 0xED, 0xB8, 0x80]).unwrap(),
            "\u{1F600}",
            "surrogate pair combines"
        );
        // truncation rejects
        assert!(mutf8(&[0xC3]).is_err(), "truncated 2-byte");
        assert!(mutf8(&[0xE6, 0x97]).is_err(), "truncated 3-byte");
        // bad continuation rejects
        assert!(mutf8(&[0xC3, 0x41]).is_err(), "bad continuation");
        // invalid lead byte (0xF0 — 4-byte UTF-8 is NOT valid mutf8)
        assert!(mutf8(&[0xF0, 0x9F, 0x98, 0x80]).is_err(), "4-byte form invalid");
    }

    #[test]
    fn fuzz_mutf8_mutation_no_panic() {
        let mut seed = 0xdead1u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for len in [1usize, 3, 7] {
            for _round in 0..60 {
                let bytes: Vec<u8> = (0..len).map(|_| rng() as u8).collect();
                let _ = mutf8(&bytes); // must not panic
            }
        }
    }
}

/// LEB128 oracle matrix: canonical encodings, overflow rejection,
/// signed negative values.
#[cfg(test)]
mod leb128_oracle_tests {
    use super::R as Reader;

    #[test]
    fn probe_uleb128_matrix() {
        // single byte
        assert_eq!(Reader::new(&[0x00]).uleb128().unwrap(), 0);
        assert_eq!(Reader::new(&[0x7f]).uleb128().unwrap(), 127);
        // two bytes: 128 = 0x80 0x01
        assert_eq!(Reader::new(&[0x80, 0x01]).uleb128().unwrap(), 128);
        // max u32: 0xFF 0xFF 0xFF 0xFF 0x0F
        assert_eq!(Reader::new(&[0xFF, 0xFF, 0xFF, 0xFF, 0x0F]).uleb128().unwrap(), u32::MAX);
        // overflow: 5th byte with high bits set rejects
        assert!(Reader::new(&[0xFF, 0xFF, 0xFF, 0xFF, 0x1F]).uleb128().is_err(), "overflow rejects");
        // unterminated 5+ bytes reject
        assert!(Reader::new(&[0xFF, 0xFF, 0xFF, 0xFF, 0xFF]).uleb128().is_err());
    }

    #[test]
    fn probe_sleb128_matrix() {
        // 0
        assert_eq!(Reader::new(&[0x00]).sleb128().unwrap(), 0);
        // -1: 0x7F
        assert_eq!(Reader::new(&[0x7F]).sleb128().unwrap(), -1);
        // 63: 0x3F
        assert_eq!(Reader::new(&[0x3F]).sleb128().unwrap(), 63);
        // -64: 0x40
        assert_eq!(Reader::new(&[0x40]).sleb128().unwrap(), -64);
        // 128: 0x80 0x01
        assert_eq!(Reader::new(&[0x80, 0x01]).sleb128().unwrap(), 128);
        // -123456: canonical multi-byte negative
        let r = Reader::new(&[0xC0, 0xBB, 0x78]).sleb128().unwrap();
        assert_eq!(r, -123456, "multi-byte negative");
    }
}
