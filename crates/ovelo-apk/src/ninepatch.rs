//! Nine-patch optical padding extraction (aapt-compiled `.9.png`).
//!
//! AAPT compiles nine-patch PNGs into a `npTc` chunk holding the
//! serialized `Res_png9patch` structure: numXDivs/numYDivs/numColors
//! bytes + padding ints + the div/color arrays. The optical padding
//! matters beyond scaling: AOSP's `View.resolvePadding` adopts it as
//! the view's padding whenever the view did not declare explicit
//! padding — legacy buttons measure ~30-40px too narrow without it
//! (cont.10486).

/// `(left, top, right, bottom)` optical padding in pixels, when the PNG
/// carries nine-patch chunk data.
pub fn ninepatch_padding(bytes: &[u8]) -> Option<(i32, i32, i32, i32)> {
    if bytes.len() < 8 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let mut p = 8usize;
    while p + 12 <= bytes.len() {
        let len = u32::from_be_bytes(bytes[p..p + 4].try_into().ok()?) as usize;
        let kind = &bytes[p + 4..p + 8];
        if kind == b"npTc" {
            let data = &bytes[p + 8..(p + 8 + len).min(bytes.len())];
            return parse_nptc(data);
        }
        p = p + 12 + len;
    }
    None
}

fn parse_nptc(d: &[u8]) -> Option<(i32, i32, i32, i32)> {
    // Verified against frameworks/base ResourceTypes.cpp
    // Res_png_9patch::serialize/deviceToFile (cont.10491): the 32-byte
    // header is flags(4) + xDivsOffset/yDivsOffset/colorsOffset
    // (native-endian, xDivsOffset always 32) + paddingLeft/Right/Top/
    // Bottom at bytes 12-27 BIG-ENDIAN (deviceToFile htonl's divs,
    // padding and colors but not the offset fields), then the BE div
    // and color arrays.
    if d.len() < 32 {
        return None;
    }
    let be32 = |o: usize| -> Option<i32> {
        Some(i32::from_be_bytes(d.get(o..o + 4)?.try_into().ok()?))
    };
    let pl = be32(12)?;
    let pr = be32(16)?;
    let pt = be32(20)?;
    let pb = be32(24)?;
    Some((pl, pt, pr, pb))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png_with_nptc(nptc: &[u8]) -> Vec<u8> {
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        out.extend_from_slice(&(nptc.len() as u32).to_be_bytes());
        out.extend_from_slice(b"npTc");
        out.extend_from_slice(nptc);
        out.extend_from_slice(&[0u8; 4]); // crc (unchecked)
        out
    }

    #[test]
    fn parses_padding_from_serialized_chunk() {
        // Verified serial layout: flags(4) + offsets(8) + padding
        // big-endian at bytes 12-27 + colorsOffset(4) + BE divs/colors.
        let mut chunk = vec![1u8, 1, 1, 1];
        chunk.extend_from_slice(&[0u8; 8]); // x/yDivsOffset holes
        chunk.extend_from_slice(&12i32.to_be_bytes()); // padL
        chunk.extend_from_slice(&14i32.to_be_bytes()); // padR
        chunk.extend_from_slice(&6i32.to_be_bytes()); // padT
        chunk.extend_from_slice(&8i32.to_be_bytes()); // padB
        chunk.extend_from_slice(&[0u8; 4]); // colorsOffset
        chunk.extend_from_slice(&4i32.to_be_bytes()); // xDiv
        chunk.extend_from_slice(&4i32.to_be_bytes()); // yDiv
        let png = png_with_nptc(&chunk);
        assert_eq!(ninepatch_padding(&png), Some((12, 6, 14, 8)));
    }

    #[test]
    fn rejects_non_png_and_missing_chunk() {
        assert_eq!(ninepatch_padding(b"not a png"), None);
        assert_eq!(ninepatch_padding(b"\x89PNG\r\n\x1a\n"), None);
    }
}


/// Decoded nine-patch geometry: optical padding plus the stretch
/// segments. All values in file pixels, markers included in the
/// coordinate space (aapt measures divs over the un-cropped bitmap).
pub struct NinePatch {
    /// Optical padding left/top/right/bottom in file pixels.
    pub padding: (i32, i32, i32, i32),
    /// Horizontal stretch segments as (start,end) pairs.
    pub x_divs: Vec<(i32, i32)>,
    /// Vertical stretch segments as (start,end) pairs.
    pub y_divs: Vec<(i32, i32)>,
}

/// Full npTc decode: optical padding plus the stretch-region divs,
/// same byte-exact layout as `ninepatch_padding` (cont.10491).
pub fn ninepatch_full(bytes: &[u8]) -> Option<NinePatch> {
    if bytes.len() < 8 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let mut p = 8usize;
    while p + 12 <= bytes.len() {
        let len = u32::from_be_bytes(bytes[p..p + 4].try_into().ok()?) as usize;
        let kind = &bytes[p + 4..p + 8];
        if kind == b"npTc" {
            let data = &bytes[p + 8..(p + 8 + len).min(bytes.len())];
            return parse_nptc_full(data);
        }
        p += 12 + len;
    }
    None
}

fn parse_nptc_full(d: &[u8]) -> Option<NinePatch> {
    if d.len() < 32 {
        return None;
    }
    let be32 = |o: usize| -> Option<i32> {
        Some(i32::from_be_bytes(d.get(o..o + 4)?.try_into().ok()?))
    };
    // struct int8 layout: wasDeserialized/numXDivs/numYDivs/numColors.
    let num_x = *d.get(1)? as usize;
    let num_y = *d.get(2)? as usize;
    let padding = (be32(12)?, be32(20)?, be32(16)?, be32(24)?);
    let mut x_divs = Vec::new();
    for i in 0..num_x / 2 {
        x_divs.push((be32(32 + i * 8)?, be32(32 + i * 8 + 4)?));
    }
    let ybase = 32 + num_x * 4;
    let mut y_divs = Vec::new();
    for i in 0..num_y / 2 {
        y_divs.push((be32(ybase + i * 8)?, be32(ybase + i * 8 + 4)?));
    }
    Some(NinePatch { padding, x_divs, y_divs })
}
