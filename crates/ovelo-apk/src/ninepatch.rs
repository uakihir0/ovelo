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
    // Res_png9patch serialized layout (aapt2/at runtime):
    //   u8 wasDeserialized, u8 numXDivs, u8 numYDivs, u8 numColors,
    //   then (runtime adds paddingLeft..Bottom as i32s) — aapt2 writes:
    //   xDivs[numXDivs] i32, yDivs[numYDivs] i32, paddingLeft/Right/
    //   Top/Bottom i32, colors[numColors] u32. Both orderings exist in
    //   the wild; aapt2's documented serial form puts the four padding
    //   ints after the divs arrays.
    if d.len() < 4 {
        return None;
    }
    let num_x = d[1] as usize;
    let num_y = d[2] as usize;
    let num_c = d[3] as usize;
    let need = 4 + 4 * num_x + 4 * num_y + 16;
    if d.len() < need {
        return None;
    }
    let base = 4 + 4 * num_x + 4 * num_y;
    let i32at = |o: usize| -> Option<i32> {
        Some(i32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?))
    };
    let pl = i32at(base)?;
    let pr = i32at(base + 4)?;
    let pt = i32at(base + 8)?;
    let pb = i32at(base + 12)?;
    let _ = num_c;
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
        // 1 xDiv, 1 yDiv, 1 color; padding l=12 t=6 r=14 b=8.
        let mut chunk = vec![1u8, 1, 1, 1];
        chunk.extend_from_slice(&4i32.to_le_bytes()); // xDiv
        chunk.extend_from_slice(&4i32.to_le_bytes()); // yDiv
        chunk.extend_from_slice(&12i32.to_le_bytes()); // padL
        chunk.extend_from_slice(&14i32.to_le_bytes()); // padR
        chunk.extend_from_slice(&6i32.to_le_bytes()); // padT
        chunk.extend_from_slice(&8i32.to_le_bytes()); // padB
        let png = png_with_nptc(&chunk);
        assert_eq!(ninepatch_padding(&png), Some((12, 6, 14, 8)));
    }

    #[test]
    fn rejects_non_png_and_missing_chunk() {
        assert_eq!(ninepatch_padding(b"not a png"), None);
        assert_eq!(ninepatch_padding(b"\x89PNG\r\n\x1a\n"), None);
    }
}
