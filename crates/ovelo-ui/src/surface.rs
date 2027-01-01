//! Deterministic CPU raster surface: premultiplied RGBA buffer with
//! source-over compositing, clip stack and the draw ops standard widgets need
//! (solid/rounded rects, lines, pixel blits). Same ops → same pixels.

use crate::color::Color;
use ovelo_error::{ErrorCategory, OveloError, Phase, Result};

fn err(cause: &str) -> OveloError {
    OveloError::new(ErrorCategory::HostCrash, Phase::Ui, cause)
}

thread_local! {
    /// Draws rejected by bounds/clip checks — PIXDBG reads and clears it.
    pub static CLIP_REJECT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// Draws that landed — PIXDBG reads and clears it.
    pub static BLEND_OK: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// Bounding box of clip-rejected pixels (x0,y0,x1,y1).
    pub static CLIP_REJECT_BOX: std::cell::RefCell<[i32; 4]> =
        const { std::cell::RefCell::new([i32::MAX, i32::MAX, i32::MIN, i32::MIN]) };
    /// Sample of distinct blended colors — PIXDBG reads and clears it.
    pub static BLEND_COLORS: std::cell::RefCell<Vec<u32>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Integer rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    /// Left edge (inclusive).
    pub x: i32,
    /// Top edge (inclusive).
    pub y: i32,
    /// Right edge (exclusive).
    pub x1: i32,
    /// Bottom edge (exclusive).
    pub y1: i32,
}

impl Rect {
    /// New rect; `w`/`h` are extents, not coordinates.
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self {
            x,
            y,
            // Guest-driven surfaces can carry extreme coordinates;
            // screen geometry must never panic on overflow (cont.9250 —
            // phonegolf tee-off navigation crashed the process here).
            x1: x.saturating_add(w),
            y1: y.saturating_add(h),
        }
    }
    /// Intersection; may be empty.
    pub fn intersect(&self, o: &Rect) -> Rect {
        Rect {
            x: self.x.max(o.x),
            y: self.y.max(o.y),
            x1: self.x1.min(o.x1),
            y1: self.y1.min(o.y1),
        }
    }
    /// Non-empty?
    pub fn is_empty(&self) -> bool {
        self.x1 <= self.x || self.y1 <= self.y
    }
    /// Contains point.
    pub fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && px < self.x1 && py >= self.y && py < self.y1
    }
}

/// Premultiplied-RGBA8 raster buffer in sRGB space.
pub struct Surface {
    w: usize,
    h: usize,
    px: Vec<u8>,
    clips: Vec<Rect>,
}

/// `Surface::new`'s size rule, checked without allocating.
pub(crate) fn check_size(w: usize, h: usize) -> Result<()> {
    if w == 0 || h == 0 || w > 16384 || h > 16384 {
        return Err(err("ui.surface.size"));
    }
    Ok(())
}

impl Surface {
    /// New transparent `w`×`h` surface.
    pub fn new(w: usize, h: usize) -> Result<Self> {
        check_size(w, h)?;
        Ok(Self {
            w,
            h,
            px: vec![0; w * h * 4],
            clips: vec![Rect::new(0, 0, w as i32, h as i32)],
        })
    }

    /// Width in px.
    pub fn width(&self) -> usize {
        self.w
    }
    /// Height in px.
    pub fn height(&self) -> usize {
        self.h
    }
    /// Raw premultiplied RGBA bytes (deterministic).
    pub fn pixels(&self) -> &[u8] {
        &self.px
    }

    /// Push an intersected clip; `pop_clip` restores.
    pub fn clip(&mut self, r: Rect) {
        let c = self.clips.last().copied().unwrap().intersect(&r);
        self.clips.push(c);
    }
    /// Pop the last pushed clip.
    pub fn pop_clip(&mut self) {
        if self.clips.len() > 1 {
            self.clips.pop();
        }
    }

    /// Depth of the clip stack (base level = 1).
    pub(crate) fn clip_depth(&self) -> usize {
        self.clips.len()
    }

    /// Back to just the base (whole-surface) clip — a new frame starts
    /// with no leftover clip state.
    pub fn reset_clips(&mut self) {
        self.clips.truncate(1);
    }

    /// Drop clip levels above `depth` (clamped to the base level).
    pub(crate) fn truncate_clips(&mut self, depth: usize) {
        self.clips.truncate(depth.max(1));
    }

    /// Premultiplied source-over at (x,y) — the only blend Android widgets use.
    fn src_over(&mut self, x: i32, y: i32, src: Color) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            CLIP_REJECT.with(|c| c.set(c.get() + 1));
            return;
        }
        if !self.clips.last().unwrap().contains(x, y) {
            CLIP_REJECT.with(|c| c.set(c.get() + 1));
            CLIP_REJECT_BOX.with(|b| {
                let mut b = b.borrow_mut();
                b[0] = b[0].min(x);
                b[1] = b[1].min(y);
                b[2] = b[2].max(x);
                b[3] = b[3].max(y);
            });
            return;
        }
        BLEND_OK.with(|c| c.set(c.get() + 1));
        let i = (y as usize * self.w + x as usize) * 4;
        let sa = src.a as u32;
        if sa == 0 {
            return;
        }
        let inv = 255 - sa;
        self.px[i] = (src.r as u32 + (self.px[i] as u32 * inv + 127) / 255) as u8;
        self.px[i + 1] = (src.g as u32 + (self.px[i + 1] as u32 * inv + 127) / 255) as u8;
        self.px[i + 2] = (src.b as u32 + (self.px[i + 2] as u32 * inv + 127) / 255) as u8;
        self.px[i + 3] = (sa + (self.px[i + 3] as u32 * inv + 127) / 255) as u8;
    }

    /// Porter-Duff CLEAR using another same-sized surface's alpha as coverage.
    pub fn erase_with_mask(&mut self, mask: &[u8]) {
        if mask.len() != self.px.len() {
            return;
        }
        let clip = *self.clips.last().unwrap();
        for y in clip.y..clip.y1 {
            for x in clip.x..clip.x1 {
                if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
                    continue;
                }
                let i = (y as usize * self.w + x as usize) * 4;
                let cov = mask[i + 3] as u32;
                if cov == 0 {
                    continue;
                }
                let keep = 255 - cov.min(255);
                for c in 0..4 {
                    self.px[i + c] = ((self.px[i + c] as u32 * keep + 127) / 255) as u8;
                }
            }
        }
    }

    /// Clear to a color.
    pub fn clear(&mut self, c: Color) {
        let clip = *self.clips.last().unwrap();
        for y in clip.y..clip.y1 {
            for x in clip.x..clip.x1 {
                if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
                    continue;
                }
                let i = (y as usize * self.w + x as usize) * 4;
                self.px[i..i + 4].copy_from_slice(&[c.r, c.g, c.b, c.a]);
            }
        }
    }

    /// Solid axis-aligned rect (source-over).
    pub fn fill_rect(&mut self, r: Rect, c: Color) {
        if std::env::var_os("OVELO_SURFDBG").is_some() {
            let w = r.x1 - r.x;
            let h = r.y1 - r.y;
            if w > 300 && h > 400 && c.r < 120 {
                eprintln!("[surfdbg] fill at={},{} {}x{} rgba={},{},{},{}", r.x, r.y, w, h, c.r, c.g, c.b, c.a);
                let bt = std::backtrace::Backtrace::capture();
                eprintln!("{:?}", bt);
            }
        }
        let clip = self.clips.last().unwrap().intersect(&r);
        for y in clip.y..clip.y1 {
            for x in clip.x..clip.x1 {
                self.src_over(x, y, c);
            }
        }
    }

    /// Elevation shadow beneath a rounded-rect silhouette, drawn before
    /// the shape itself. Implements hwui's physical spot-shadow
    /// construction exactly (cont.10541s): AOSP light geometry
    /// (lightZ 600dp, radius 800dp, lightX display-center, lightY 0,
    /// spot alpha 0.19) with the silhouette scaled about the light
    /// axis and coverage given by the circular-segment occlusion
    /// integral of the disk light across the penumbra band. Oracle
    /// byte-profiles verified the penumbra width formula at both
    /// calibration elevations (2dp button: width ~5 render px; 6dp
    /// FAB: ~16 render px).
    pub fn fill_elevation_shadow_rounded(&mut self, r: Rect, rad: i32, elev: f32) {
        if elev <= 0.0 {
            return;
        }
        if std::env::var_os("OVELO_SHDBG").is_some() {
            eprintln!("[shdbg] shadow rect=({},{},{},{}) rad={rad} elev={elev}", r.x, r.y, r.x1, r.y1);
        }
        // Physical hwui model (cont.10541s, AOSP android-12.1.0_r1
        // dimens.xml): the light is a disk of radius 800dp centered
        // 600dp above the display top-center, spot alpha 0.19. The
        // shadow silhouette is the shape scaled about the light axis
        // by t = L/(L-e); the penumbra is the band of width
        // 2*R*e/(L-e) straddling that silhouette edge, and coverage
        // within the band is the exact circular-segment occlusion
        // integral of the disk light — no empirical gaussian fit.
        let rad = rad.max(0).min((r.x1 - r.x) / 2).min((r.y1 - r.y) / 2);
        let light_z = 600.0f32;
        let light_r = 800.0f32;
        let spot_alpha = 0.19f32;
        let e = elev;
        // cont.10549z50: garbage input must never panic the rasterizer.
        // As elevation approaches the light height the projection scale
        // t = L/(L-e) explodes and the blur allocations overflow the
        // host — felicity crashed the whole process through a corrupt
        // elevation. Physically, any shadow whose blur region dwarfs
        // the surface is either invisible or a uniform flood, so bail
        // out past sane bounds instead of allocating for it.
        if !e.is_finite() || e <= 0.0 || e >= light_z * 0.75 {
            return;
        }
        let rw = (r.x1 - r.x).abs();
        let rh = (r.y1 - r.y).abs();
        let surf_cap = (self.w.max(self.h) as i32).saturating_mul(4);
        if rw > surf_cap || rh > surf_cap {
            return;
        }
        let t = light_z / (light_z - e);
        let penumbra = (2.0 * light_r * e / (light_z - e)).max(1.0);
        let half = penumbra / 2.0;
        let light_x = self.w as f32 / 2.0;
        // Scaled silhouette rect and radius.
        let sx0 = light_x + (r.x as f32 - light_x) * t;
        let sx1 = light_x + (r.x1 as f32 - light_x) * t;
        let sy0 = r.y as f32 * t;
        let sy1 = r.y1 as f32 * t;
        let srad = rad as f32 * t;
        let cx = (sx0 + sx1) / 2.0;
        let cy = (sy0 + sy1) / 2.0;
        let hw = (sx1 - sx0) / 2.0;
        let hh = (sy1 - sy0) / 2.0;
        let margin = half.ceil() as i32 + 2;
        let x0 = (sx0.min(sx1) - margin as f32).floor() as i32;
        let x1 = (sx0.max(sx1) + margin as f32).ceil() as i32;
        let y0 = (sy0.min(sy1) - margin as f32).floor() as i32;
        let y1 = (sy0.max(sy1) + margin as f32).ceil() as i32;
        // Ambient component (Skia SkDrawShadowMetrics exact): outset
        // = min(e/2, 150) px, oneOverA = 1 + e/128; drawn as the
        // UNSCALED silhouette stroked+filled at outset and blurred
        // with sigma = 0.57735*blurRadius+0.5 where
        // blurRadius = 0.5*outset*oneOverA, at ambient alpha 0.039.
        // No directional shift — the ambient light is overhead.
        {
            let outset = (e / 2.0).min(150.0);
            let one_over_a = 1.0 + e / 128.0;
            let blur_radius = 0.5 * outset * one_over_a;
            let stroke_half = 0.5 * (outset - blur_radius);
            let sigma = 0.57735 * blur_radius + 0.5;
            let ambient_alpha = 0.039f32;
            if sigma > 0.3 && outset > 0.0 {
                let am = (outset + 3.0 * sigma).ceil() as i32 + 1;
                let abw = (r.x1 - r.x) + am * 2;
                let abh = (r.y1 - r.y) + am * 2;
                if abw > 0 && abh > 0 {
                    let (abwu, abhu) = (abw as usize, abh as usize);
                    // Silhouette expanded by stroke_half+outset/2 — the
                    // stroke+fill union is the shape dilated by
                    // stroke_half + outset/2 ≈ outset/2 + small; use
                    // Skia's geometry directly: fill covers the shape,
                    // stroke extends stroke_width outward centered on
                    // the edge; the stroke is centered on it, so the
                    // outward dilation is half the stroke width.
                    let dilate = stroke_half / 2.0;
                    let mut mask = vec![0f32; abwu * abhu];
                    let rr2 = rad as f32;
                    for by in 0..abh {
                        for bx in 0..abw {
                            let x = (r.x - am + bx) as f32 + 0.5;
                            let y = (r.y - am + by) as f32 + 0.5;
                            let ccx = (r.x + r.x1) as f32 / 2.0;
                            let ccy = (r.y + r.y1) as f32 / 2.0;
                            let hw2 = (r.x1 - r.x) as f32 / 2.0;
                            let hh2 = (r.y1 - r.y) as f32 / 2.0;
                            let qx = (x - ccx).abs() - (hw2 - rr2);
                            let qy = (y - ccy).abs() - (hh2 - rr2);
                            let ax = qx.max(0.0);
                            let ay = qy.max(0.0);
                            let d = (ax * ax + ay * ay).sqrt() + qx.max(qy).min(0.0) - rr2;
                            if d <= dilate {
                                mask[by as usize * abwu + bx as usize] = 1.0;
                            }
                        }
                    }
                    let kr = (2.5 * sigma).ceil() as i32;
                    let mut kernel = Vec::with_capacity((kr * 2 + 1) as usize);
                    let mut ksum = 0f32;
                    for k in -kr..=kr {
                        let w = (-0.5 * (k as f32 / sigma).powi(2)).exp();
                        kernel.push(w);
                        ksum += w;
                    }
                    for w in kernel.iter_mut() {
                        *w /= ksum;
                    }
                    let mut tmp = vec![0f32; abwu * abhu];
                    let mut blurred = vec![0f32; abwu * abhu];
                    for by in 0..abhu {
                        for bx in 0..abwu {
                            let mut acc = 0f32;
                            for (ki, w) in kernel.iter().enumerate() {
                                let sx = bx as i32 + ki as i32 - kr;
                                if sx >= 0 && sx < abw {
                                    acc += mask[by * abwu + sx as usize] * w;
                                }
                            }
                            tmp[by * abwu + bx] = acc;
                        }
                    }
                    for by in 0..abhu {
                        for bx in 0..abwu {
                            let mut acc = 0f32;
                            for (ki, w) in kernel.iter().enumerate() {
                                let sy = by as i32 + ki as i32 - kr;
                                if sy >= 0 && sy < abh {
                                    acc += tmp[sy as usize * abwu + bx] * w;
                                }
                            }
                            blurred[by * abwu + bx] = acc;
                        }
                    }
                    let black2 = Color { r: 0, g: 0, b: 0, a: 255 };
                    for by in 0..abhu {
                        for bx in 0..abwu {
                            let m = blurred[by * abwu + bx];
                            if m <= 0.002 {
                                continue;
                            }
                            let x = r.x - am + bx as i32;
                            let y = r.y - am + by as i32;
                            if x >= r.x && x < r.x1 && y >= r.y && y < r.y1 {
                                continue;
                            }
                            let a = (m * ambient_alpha * 255.0).round() as u32;
                            if a > 0 {
                                self.blend_pixel(x, y, black2, a as u8);
                            }
                        }
                    }
                }
            }
        }
        let black = Color { r: 0, g: 0, b: 0, a: 255 };
        let rr = srad.max(0.0);
        for y in y0..y1 {
            for x in x0..x1 {
                // Signed distance to the scaled rounded rect, positive
                // outside (standard round-box SDF).
                let px = x as f32 + 0.5 - cx;
                let py = y as f32 + 0.5 - cy;
                let qx = px.abs() - (hw - rr);
                let qy = py.abs() - (hh - rr);
                let ax = qx.max(0.0);
                let ay = qy.max(0.0);
                let d = (ax * ax + ay * ay).sqrt() + qx.max(qy).min(0.0) - rr;
                if d >= half {
                    continue;
                }
                // Skia tessellation exact: the penumbra mesh spans
                // inset=outset=half inside to half outside the scaled
                // silhouette, vertex alpha interpolated LINEARLY —
                // full at the inner ring, zero at the outer. The
                // oracle FAB profile's linear decay (cont.10541v)
                // confirms the mesh shape; the occlusion S-curve was
                // the wrong model for hwui's tessellated output.
                let coverage = ((half - d) / (2.0 * half)).clamp(0.0, 1.0);
                if coverage <= 0.002 {
                    continue;
                }
                // Pixels the opaque shape itself will paint are
                // skipped; corner cutouts keep the shadow since the
                // shape does not cover them.
                if x >= r.x && x < r.x1 && y >= r.y && y < r.y1 {
                    let mut inside = true;
                    if rad > 0 {
                        let (mut dx, mut dy) = (0, 0);
                        if x < r.x + rad && y < r.y + rad {
                            dx = r.x + rad - x - 1;
                            dy = r.y + rad - y - 1;
                        } else if x >= r.x1 - rad && y < r.y + rad {
                            dx = x - (r.x1 - rad);
                            dy = r.y + rad - y - 1;
                        } else if x < r.x + rad && y >= r.y1 - rad {
                            dx = r.x + rad - x - 1;
                            dy = y - (r.y1 - rad) + 1;
                        } else if x >= r.x1 - rad && y >= r.y1 - rad {
                            dx = x - (r.x1 - rad);
                            dy = y - (r.y1 - rad) + 1;
                        }
                        inside = dx * dx + dy * dy <= rad * rad;
                    }
                    if inside {
                        continue;
                    }
                }
                let a = (coverage * spot_alpha * 255.0).round() as u32;
                if a == 0 {
                    continue;
                }
                self.blend_pixel(x, y, black, a as u8);
            }
        }
    }

    /// Multiply the alpha of every pixel in `r` by `keep/255` —
    /// the DstOut-with-solid-color composite result for coverage-1
    /// shapes (the BottomFadeFrameLayout nav fade).
    pub fn fade_rect_alpha(&mut self, r: Rect, keep: u32) {
        let clip = self.clips.last().unwrap().intersect(&r);
        for y in clip.y..clip.y1 {
            for x in clip.x..clip.x1 {
                let i = (y as usize * self.w + x as usize) * 4;
                self.px[i + 3] = (self.px[i + 3] as u32 * keep / 255) as u8;
            }
        }
    }

    /// Rounded rect: rect minus quarter-circle corners of radius `rad`.
    /// Corners are coverage-quantized (inside/outside) — deterministic.
    pub fn fill_rounded_rect(&mut self, r: Rect, rad: i32, c: Color) {
        // Android clamps corner radii to half the rect's smaller side —
        // unclamped radii invert the quarter-circle tests and unpaint
        // the interior. Stadium buttons rely on exactly this clamp.
        let rad = rad.max(0).min((r.x1 - r.x) / 2).min((r.y1 - r.y) / 2);
        let clip = self.clips.last().unwrap().intersect(&r);
        // cont.10542f: anti-aliased edges — per-pixel coverage from the
        // rounded-box signed distance field (iq's SDF): pixels whose
        // centers straddle the boundary blend by exact linear coverage.
        // hwui/Skia anti-alias every shape edge; the hard integer test
        // left visibly jagged FAB circles against the oracle. Pixels
        // deeper than 1px inside/outside take the fast path so large
        // fills cost the same as before.
        let cx = (r.x + r.x1) as f32 / 2.0;
        let cy = (r.y + r.y1) as f32 / 2.0;
        let hx = (r.x1 - r.x) as f32 / 2.0;
        let hy = (r.y1 - r.y) as f32 / 2.0;
        let radf = rad as f32;
        // Orthogonal interior fast band: pixels away from every edge
        // and outside all four corner squares are unconditionally
        // inside — no sqrt needed for the bulk of large fills.
        let in_x = (r.x + rad + 1)..(r.x1 - rad - 1);
        let in_y = (r.y + rad + 1)..(r.y1 - rad - 1);
        let deep_x = (r.x + 1)..(r.x1 - 1);
        let deep_y = (r.y + 1)..(r.y1 - 1);
        for y in clip.y..clip.y1 {
            for x in clip.x..clip.x1 {
                if (in_x.contains(&x) && deep_y.contains(&y))
                    || (deep_x.contains(&x) && in_y.contains(&y))
                {
                    self.src_over(x, y, c);
                    continue;
                }
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let qx = (px - cx).abs() - (hx - radf);
                let qy = (py - cy).abs() - (hy - radf);
                let ax = qx.max(0.0);
                let ay = qy.max(0.0);
                let d = (ax * ax + ay * ay).sqrt() + qx.max(qy).min(0.0) - radf;
                if d <= -1.0 {
                    self.src_over(x, y, c);
                } else if d < 1.0 {
                    let cov = (0.5 - d).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        // Premultiplied coverage modulation must scale
                        // EVERY channel, not alpha alone — copying the
                        // rgb channels at full strength under a reduced
                        // alpha breaks the channel<=alpha invariant, and
                        // src_over's overflow-free premise with it: the
                        // wrapping `as u8` add then wrote garbage colors
                        // (the dark blue/magenta speckles at rounded
                        // corners, cont.10544e).
                        let sc = |v: u8| ((v as f32 * cov).round()) as u8;
                        let a = sc(c.a);
                        if a > 0 {
                            self.src_over(
                                x,
                                y,
                                Color {
                                    r: sc(c.r),
                                    g: sc(c.g),
                                    b: sc(c.b),
                                    a,
                                },
                            );
                        }
                    }
                }
            }
        }
    }

    /// Fill a flat-color convex polygon (scanline), clipped. `pts` is
    /// x,y pairs; anything with < 3 points is ignored.
    pub fn fill_poly(&mut self, pts: &[i32], c: Color) {
        self.fill_polys(&[pts.to_vec()], true, false, c);
    }

    /// Scanline-fill floating-point closed contours together. Fractional
    /// vertices matter at icon sizes: rounding them first can collapse the
    /// small opposing loops in morphing vector paths and changes their
    /// winding topology.
    /// Per-pixel shaded variant of `fill_polys_f32`: same scanline
    /// coverage, but the pixel color comes from `shade(x, y)` in device
    /// coordinates — the guest-canvas gradient lane (randomix blob
    /// backgrounds and every custom-view shader fill).
    pub fn fill_polys_f32_shaded(
        &mut self,
        contours: &[Vec<f32>],
        even_odd: bool,
        inverse: bool,
        shade: impl Fn(i32, i32) -> Color,
    ) {
        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for pts in contours {
            if !pts.iter().all(|v| v.is_finite()) {
                continue;
            }
            for y in pts.iter().skip(1).step_by(2) {
                min_y = min_y.min(*y);
                max_y = max_y.max(*y);
            }
        }
        if !min_y.is_finite() {
            return;
        }
        let clip = *self.clips.last().unwrap();
        let min_y = (min_y.floor() as i32).max(clip.y);
        let max_y = (max_y.ceil() as i32).min(clip.y1 - 1);
        for y in min_y..=max_y {
            let yf = y as f32 + 0.5;
            let mut xs: Vec<(f32, i32)> = Vec::new();
            for pts in contours {
                let n = pts.len() / 2;
                if n < 3 || !pts.iter().all(|v| v.is_finite()) {
                    continue;
                }
                for i in 0..n {
                    let (x1, y1) = (pts[2 * i], pts[2 * i + 1]);
                    let j = (i + 1) % n;
                    let (x2, y2) = (pts[2 * j], pts[2 * j + 1]);
                    if y1 <= yf && y2 > yf {
                        xs.push((x1 + (yf - y1) * (x2 - x1) / (y2 - y1), 1));
                    } else if y2 <= yf && y1 > yf {
                        xs.push((x1 + (yf - y1) * (x2 - x1) / (y2 - y1), -1));
                    }
                }
            }
            xs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
            let mut inside = inverse;
            let mut winding = 0i32;
            let mut at = 0usize;
            let mut span_start = inside.then_some(clip.x as f32 - 0.5);
            while at < xs.len() {
                let x = xs[at].0;
                let was_inside = inside;
                let mut delta = 0i32;
                let mut crossings = 0i32;
                while at < xs.len() && xs[at].0 == x {
                    delta += xs[at].1;
                    crossings += 1;
                    at += 1;
                }
                if even_odd {
                    if crossings % 2 != 0 {
                        inside = !inside;
                    }
                } else {
                    winding += delta;
                    inside = (winding != 0) != inverse;
                }
                if !was_inside && inside {
                    span_start = Some(x);
                } else if was_inside && !inside {
                    if let Some(lx) = span_start.take() {
                        let (l, r) = ((lx - 0.5).ceil() as i32, (x - 0.5).floor() as i32);
                        for px in l.max(clip.x)..=r.min(clip.x1 - 1) {
                            let c = shade(px, y);
                            self.src_over(px, y, c);
                        }
                    }
                }
            }
            if inverse && inside {
                if let Some(lx) = span_start {
                    let x = clip.x1 as f32 + 0.5;
                    let (l, r) = ((lx - 0.5).ceil() as i32, (x - 0.5).floor() as i32);
                    for px in l.max(clip.x)..=r.min(clip.x1 - 1) {
                        let c = shade(px, y);
                        self.src_over(px, y, c);
                    }
                }
            }
        }
    }

    pub fn fill_polys_f32(
        &mut self,
        contours: &[Vec<f32>],
        even_odd: bool,
        inverse: bool,
        c: Color,
    ) {
        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for pts in contours {
            if !pts.iter().all(|v| v.is_finite()) {
                continue;
            }
            for y in pts.iter().skip(1).step_by(2) {
                min_y = min_y.min(*y);
                max_y = max_y.max(*y);
            }
        }
        if !min_y.is_finite() {
            return;
        }
        let clip = *self.clips.last().unwrap();
        let min_y = (min_y.floor() as i32).max(clip.y);
        let max_y = (max_y.ceil() as i32).min(clip.y1 - 1);
        for y in min_y..=max_y {
            let yf = y as f32 + 0.5;
            let mut xs: Vec<(f32, i32)> = Vec::new();
            for pts in contours {
                let n = pts.len() / 2;
                if n < 3 || !pts.iter().all(|v| v.is_finite()) {
                    continue;
                }
                for i in 0..n {
                    let (x1, y1) = (pts[2 * i], pts[2 * i + 1]);
                    let j = (i + 1) % n;
                    let (x2, y2) = (pts[2 * j], pts[2 * j + 1]);
                    if y1 <= yf && y2 > yf {
                        xs.push((x1 + (yf - y1) * (x2 - x1) / (y2 - y1), 1));
                    } else if y2 <= yf && y1 > yf {
                        xs.push((x1 + (yf - y1) * (x2 - x1) / (y2 - y1), -1));
                    }
                }
            }
            xs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
            let mut inside = inverse;
            let mut winding = 0i32;
            let mut at = 0usize;
            let mut span_start = inside.then_some(clip.x as f32 - 0.5);
            while at < xs.len() {
                let x = xs[at].0;
                let was_inside = inside;
                let mut delta = 0i32;
                let mut crossings = 0i32;
                while at < xs.len() && xs[at].0 == x {
                    delta += xs[at].1;
                    crossings += 1;
                    at += 1;
                }
                if even_odd {
                    if crossings % 2 != 0 {
                        inside = !inside;
                    }
                } else {
                    winding += delta;
                    inside = (winding != 0) != inverse;
                }
                if !was_inside && inside {
                    span_start = Some(x);
                } else if was_inside && !inside {
                    if let Some(lx) = span_start.take() {
                        let (l, r) = ((lx - 0.5).ceil() as i32, (x - 0.5).floor() as i32);
                        for px in l.max(clip.x)..=r.min(clip.x1 - 1) {
                            self.src_over(px, y, c);
                        }
                    }
                }
            }
            if inverse && inside {
                if let Some(lx) = span_start {
                    let x = clip.x1 as f32 + 0.5;
                    let (l, r) = ((lx - 0.5).ceil() as i32, (x - 0.5).floor() as i32);
                    for px in l.max(clip.x)..=r.min(clip.x1 - 1) {
                        self.src_over(px, y, c);
                    }
                }
            }
        }
    }

    /// Scanline-fill multiple closed contours together. Even-odd mode
    /// toggles at every crossing; winding mode accumulates edge direction,
    /// which lets opposite-oriented inner contours punch holes.
    pub fn fill_polys(&mut self, contours: &[Vec<i32>], even_odd: bool, inverse: bool, c: Color) {
        let mut min_y = i32::MAX;
        let mut max_y = i32::MIN;
        for pts in contours {
            for y in pts.iter().skip(1).step_by(2) {
                min_y = min_y.min(*y);
                max_y = max_y.max(*y);
            }
        }
        if min_y == i32::MAX {
            return;
        }
        let clip = *self.clips.last().unwrap();
        let (min_y, max_y) = (min_y.max(clip.y), max_y.min(clip.y1 - 1));
        for y in min_y..=max_y {
            let yf = y as f64 + 0.5;
            let mut xs: Vec<(f64, i32)> = Vec::new();
            for pts in contours {
                let n = pts.len() / 2;
                if n < 3 {
                    continue;
                }
                for i in 0..n {
                    let (x1, y1) = (pts[2 * i] as f64, pts[2 * i + 1] as f64);
                    let j = (i + 1) % n;
                    let (x2, y2) = (pts[2 * j] as f64, pts[2 * j + 1] as f64);
                    if y1 <= yf && y2 > yf {
                        xs.push((x1 + (yf - y1) * (x2 - x1) / (y2 - y1), 1));
                    } else if y2 <= yf && y1 > yf {
                        xs.push((x1 + (yf - y1) * (x2 - x1) / (y2 - y1), -1));
                    }
                }
            }
            xs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
            let mut inside = inverse;
            let mut winding = 0i32;
            let mut at = 0usize;
            let mut prev_x: Option<f64> = None;
            while at < xs.len() {
                let x = xs[at].0;
                if inside {
                    if let Some(lx) = prev_x {
                        let (l, r) = (lx.ceil() as i32, x.floor() as i32);
                        for px in l.max(clip.x)..=r.min(clip.x1 - 1) {
                            self.src_over(px, y, c);
                        }
                    }
                }
                let mut delta = 0i32;
                let mut crossings = 0i32;
                while at < xs.len() && xs[at].0 == x {
                    delta += xs[at].1;
                    crossings += 1;
                    at += 1;
                }
                if even_odd {
                    if crossings % 2 != 0 {
                        inside = !inside;
                    }
                } else {
                    winding += delta;
                    inside = (winding != 0) != inverse;
                }
                prev_x = Some(x);
            }
        }
    }

    /// Thick line via distance-to-segment, `w` px wide, source-over.
    pub fn draw_line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, w: i32, c: Color) {
        let w = w.max(1) as f32;
        let half = w / 2.0;
        let clip = *self.clips.last().unwrap();
        let (dx, dy) = ((x1 - x0) as f32, (y1 - y0) as f32);
        let len2 = dx * dx + dy * dy;
        let minx = ((x0.min(x1) as f32 - half).floor() as i32).max(clip.x);
        let maxx = ((x0.max(x1) as f32 + half).ceil() as i32).min(clip.x1 - 1);
        let miny = ((y0.min(y1) as f32 - half).floor() as i32).max(clip.y);
        let maxy = ((y0.max(y1) as f32 + half).ceil() as i32).min(clip.y1 - 1);
        for y in miny..=maxy {
            for x in minx..=maxx {
                let t = if len2 == 0.0 {
                    0.0
                } else {
                    (((x - x0) as f32 * dx + (y - y0) as f32 * dy) / len2).clamp(0.0, 1.0)
                };
                let px = x0 as f32 + t * dx;
                let py = y0 as f32 + t * dy;
                let d = ((x as f32 - px).powi(2) + (y as f32 - py).powi(2)).sqrt();
                if d <= half {
                    self.src_over(x, y, c);
                }
            }
        }
    }

    /// Blit straight-alpha RGBA8 pixels (`src_w`×`src_h`) at (dx,dy).
    pub fn blit(&mut self, dx: i32, dy: i32, src_w: usize, src_h: usize, src: &[u8]) -> Result<()> {
        if std::env::var_os("OVELO_SURFDBG").is_some() && src_w > 300 && src_h > 400 {
            let mut r = 0u64;
            let mut g = 0u64;
            let mut b = 0u64;
            let mut n = 0u64;
            for ch in src.chunks(4).step_by(997) {
                r += ch[0] as u64;
                g += ch[1] as u64;
                b += ch[2] as u64;
                n += 1;
            }
            if let (Some(ar), Some(ag), Some(ab)) = (r.checked_div(n), g.checked_div(n), b.checked_div(n)) {
                eprintln!("[surfdbg] blit at={},{} {}x{} avg={},{},{}", dx, dy, src_w, src_h, ar, ag, ab);
            }
        }
        if src.len() != src_w * src_h * 4 {
            return Err(err("ui.blit.size"));
        }
        for sy in 0..src_h {
            for sx in 0..src_w {
                let i = (sy * src_w + sx) * 4;
                self.src_over(dx + sx as i32, dy + sy as i32, premul(&src[i..i + 4]));
            }
        }
        Ok(())
    }

    /// Blit already-premultiplied RGBA8 pixels (`src_w`×`src_h`) at
    /// (dx,dy) — BufferQueue surfaces and other internally-composited
    /// layers carry premultiplied pixels; running them through `blit`
    /// would apply alpha twice.
    pub fn blit_premultiplied(
        &mut self,
        dx: i32,
        dy: i32,
        src_w: usize,
        src_h: usize,
        src: &[u8],
    ) -> Result<()> {
        if src.len() != src_w * src_h * 4 {
            return Err(err("ui.blit.size"));
        }
        for sy in 0..src_h {
            for sx in 0..src_w {
                let i = (sy * src_w + sx) * 4;
                self.src_over(dx + sx as i32, dy + sy as i32, rgba(&src[i..i + 4]));
            }
        }
        Ok(())
    }

    /// Nearest-neighbor scaled blit: `src` (RGBA8, `src_w`×`src_h`) fills
    /// the `dw`×`dh` rect at `(dx,dy)`, clipped to the clip stack.
    #[allow(clippy::too_many_arguments)]
    pub fn blit_scaled(
        &mut self,
        dx: i32,
        dy: i32,
        dw: usize,
        dh: usize,
        src_w: usize,
        src_h: usize,
        src: &[u8],
        cov: u8,
    ) {
        if dw == 0 || dh == 0 || src_w == 0 || src_h == 0 || src.len() != src_w * src_h * 4 {
            if std::env::var_os("OVELO_BMPDBG").is_some() {
                eprintln!("[bmpdbg] REJECT dw={dw} dh={dh} src={src_w}x{src_h} len={} want={}", src.len(), src_w * src_h * 4);
            }
            return;
        }
        if std::env::var_os("OVELO_BMPDUMP").is_some() && src_w <= 64 && src_h <= 64 && dw > src_w * 2 {
            // Small bitmap stretched wide — the actionbar-tear suspect
            // shape. Dump the source raster as a binary PPM for offline
            // inspection: tearing baked into the source means a generator
            // defect; a clean source incriminates this blit.
            static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if n < 12 {
                let path = format!("/tmp/bmpdump-{n}-{src_w}x{src_h}-to-{dw}x{dh}.ppm");
                let mut out = format!("P6\n{src_w} {src_h}\n255\n").into_bytes();
                for c in src.chunks(4) {
                    out.extend_from_slice(&c[..3]);
                }
                let _ = std::fs::write(&path, &out);
                eprintln!("[bmpdump] {path}");
                if std::env::var_os("OVELO_BMPTRACE").is_some() {
                    eprintln!("[bmptrace] src={src_w}x{src_h} dst={dw}x{dh} at {dx},{dy}
{}",
                        std::backtrace::Backtrace::force_capture());
                }
            }
        }
        let clip = *self.clips.last().unwrap();
        let x0 = dx.max(clip.x);
        let y0 = dy.max(clip.y);
        let x1 = (dx + dw as i32).min(clip.x1);
        let y1 = (dy + dh as i32).min(clip.y1);
        // AOSP draws bitmaps with bilinear filtering on by default —
        // nearest-neighbor blockiness here was visible as pixelation on
        // every upscaled drawable (fitCenter icons, launcher artwork).
        // Sample at pixel centers with bilinear weights; when the scale
        // is 1:1 the taps collapse to the exact texel and the cost is
        // the same as before.
        // Exact 1:1 blits (the common case — icons and text bitmaps at
        // natural size) keep the integer nearest path: the taps would
        // collapse onto exact texels anyway, and the float bilinear math
        // below costs several times more per pixel in debug builds.
        if dw == src_w && dh == src_h {
            for y in y0..y1 {
                let sy = (y - dy) as usize;
                for x in x0..x1 {
                    let sx = (x - dx) as usize;
                    let i = (sy * src_w + sx) * 4;
                    self.blend_pixel(x, y, premul(&src[i..i + 4]), cov);
                }
            }
            return;
        }
        let scale_x = src_w as f32 / dw as f32;
        let scale_y = src_h as f32 / dh as f32;
        for y in y0..y1 {
            let fy = (y - dy) as f32 * scale_y + (scale_y - 1.0) * 0.5;
            let cy = fy.clamp(0.0, src_h as f32 - 1.0);
            let iy = cy.floor() as usize;
            let iy1 = (iy + 1).min(src_h - 1);
            let ty = cy - iy as f32;
            for x in x0..x1 {
                let fx = (x - dx) as f32 * scale_x + (scale_x - 1.0) * 0.5;
                let cx = fx.clamp(0.0, src_w as f32 - 1.0);
                let ix = cx.floor() as usize;
                let ix1 = (ix + 1).min(src_w - 1);
                let tx = cx - ix as f32;
                let mut acc = [0f32; 4];
                for (wy, yy) in [(1.0 - ty, iy), (ty, iy1)] {
                    for (wx, xx) in [(1.0 - tx, ix), (tx, ix1)] {
                        let wgt = wy * wx;
                        if wgt == 0.0 {
                            continue;
                        }
                        let i = (yy * src_w + xx) * 4;
                        for k in 0..4 {
                            acc[k] += src[i + k] as f32 * wgt;
                        }
                    }
                }
                let px = [
                    acc[0].round() as u8,
                    acc[1].round() as u8,
                    acc[2].round() as u8,
                    acc[3].round() as u8,
                ];
                self.blend_pixel(x, y, premul(&px), cov);
            }
        }
    }

    /// Blend one coverage-weighted source pixel (`src-over`, premul space).
    /// `cov` scales `c`'s alpha (0..=255).
    pub(crate) fn blend_pixel(&mut self, x: i32, y: i32, c: Color, cov: u8) {
        if !self.clips.last().unwrap().contains(x, y) || cov == 0 {
            CLIP_REJECT.with(|c| c.set(c.get() + 1));
            return;
        }
        BLEND_OK.with(|c| c.set(c.get() + 1));
        BLEND_COLORS.with(|v| {
            let mut v = v.borrow_mut();
            let k = ((c.r as u32) << 24) | ((c.g as u32) << 16) | ((c.b as u32) << 8) | c.a as u32;
            if !v.contains(&k) && v.len() < 24 {
                v.push(k);
            }
        });
        let i = (y as usize * self.w + x as usize) * 4;
        let sc = [c.r, c.g, c.b, c.a];
        let sa = (sc[3] as u32 * cov as u32 + 127) / 255;
        if sa == 0 {
            return;
        }
        let d = &mut self.px[i..i + 4];
        let inv = 255 - sa;
        for (k, sv) in sc.iter().enumerate() {
            let sv = (*sv as u32 * cov as u32 + 127) / 255;
            d[k] = (sv + d[k] as u32 * inv / 255).min(255) as u8;
        }
    }

    /// Read back one pixel (for tests/diagnostics).
    pub fn pixel(&self, x: i32, y: i32) -> Color {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return Color::TRANSPARENT;
        }
        let i = (y as usize * self.w + x as usize) * 4;
        Color {
            r: self.px[i],
            g: self.px[i + 1],
            b: self.px[i + 2],
            a: self.px[i + 3],
        }
    }
}

/// Raw RGBA8 → `Color` with no alpha conversion (input already
/// premultiplied).
fn rgba(px: &[u8]) -> Color {
    Color {
        r: px[0],
        g: px[1],
        b: px[2],
        a: px[3],
    }
}

/// Straight-alpha RGBA8 → premultiplied `Color` (the src-over convention
/// used by `src_over`).
fn premul(px: &[u8]) -> Color {
    let a = px[3] as u32;
    Color {
        r: ((px[0] as u32 * a + 127) / 255) as u8,
        g: ((px[1] as u32 * a + 127) / 255) as u8,
        b: ((px[2] as u32 * a + 127) / 255) as u8,
        a: px[3],
    }
}

/// §07 diagnostic: paint a left→right linear gray gradient, then a 50%-
/// transparent rect over the middle. Returns the center pixel; the expected
/// result is ~226 sRGB (linear 0.5 → 188 gray, over-blended by 0.5 linear gray
/// ≈ 0.75 linear → ~226), isolating a missing/double conversion.
pub fn gray_gradient_diagnostic(s: &mut Surface) -> Color {
    let w = s.w as i32;
    for x in 0..w {
        let lin = x as f32 / (w - 1) as f32;
        let v = crate::color::linear_to_srgb(lin);
        s.fill_rect(Rect::new(x, 0, 1, s.h as i32), Color::srgb(v, v, v));
    }
    s.fill_rect(
        Rect::new(w / 4, 0, w / 2, s.h as i32),
        Color::from_srgb8(128, 128, 128, 128),
    );
    s.pixel(w / 2, s.h as i32 / 2)
}

#[cfg(test)]
mod tests {
    use super::*;

#[test]
    fn rounded_rect_aa_corners_stay_clean() {
        let mut s = Surface::new(200, 200).unwrap();
        s.clear(Color::srgb(250, 250, 250));
        let rect = Rect::new(60, 60, 80, 80);
        s.fill_elevation_shadow_rounded(rect, 8, 6.0);
        s.fill_rounded_rect(rect, 8, Color::srgb(200, 220, 40));
        let mut bad = 0;
        for y in 40..160 {
            for x in 40..160 {
                let c = s.pixel(x, y);
                if c.b > 120 && c.r < 150 && c.g < 150 {
                    bad += 1;
                    if bad < 8 {
                        eprintln!("garbage at {x},{y} rgba={},{},{},{}", c.r, c.g, c.b, c.a);
                    }
                }
            }
        }
        assert_eq!(bad, 0, "premultiplied-invariant violation wrote garbage pixels");
        // also scan the AA edge of the shape itself for unexpected colors
        let mut edge_bad = 0;
        for y in 55..70 {
            for x in 55..145 {
                let c = s.pixel(x, y);
                if c.b > 100 && c.r > 100 && c.g < 100 {
                    edge_bad += 1;
                    if edge_bad < 8 {
                        eprintln!("edge-magenta at {x},{y} rgba={},{},{},{}", c.r, c.g, c.b, c.a);
                    }
                }
            }
        }
        assert_eq!(edge_bad, 0);
    }

    #[test]
    fn elevation_shadow_profile_matches_oracle_shape() {
        // cont.10541n: oracle (apksim density-2 device) button shadow
        // spills ~10 device px below the shape with darkness decaying
        // 41,31,24,19,14,... — halved into render px the spill must
        // reach ~5px with the same alpha profile. This test renders
        // the 2dp-elevation shadow and scans below the bottom edge.
        let mut s = Surface::new(200, 120).unwrap();
        s.clear(Color::srgb(250, 250, 250));
        let rect = Rect::new(40, 40, 120, 36);
        s.fill_elevation_shadow_rounded(rect, 2, 2.0);
        s.fill_rounded_rect(rect, 2, Color::srgb(214, 215, 215));
        let cx = 100;
        let bottom = 76;
        let darkness = |t: i32| -> i32 {
            let (r, _, _, _) = s.pixel(cx, bottom + t).straight();
            250 - r as i32
        };
        let d0 = darkness(0);
        let d1 = darkness(1);
        let d2 = darkness(2);
        let d5 = darkness(5);
        let d7 = darkness(7);
        assert!(d0 > 12, "edge darkness {d0} too faint");
        assert!(d1 > 8 && d1 < d0 + 8, "t1 {d1} vs t0 {d0}");
        assert!(d2 < d1 + 6, "decay monotone-ish t2 {d2} t1 {d1}");
        assert!(d5 <= 8, "spill should mostly end by t5, got {d5}");
        assert!(d7 <= 3, "spill over by t7, got {d7}");
        // no shadow above the top edge beyond a couple px
        let (rt, _, _, _) = s.pixel(cx, 36).straight();
        assert!(250 - rt as i32 <= 8, "top shadow too heavy: {}", 250 - rt as i32);
    }

    #[test]
    fn fill_rect_and_clip() {
        let mut s = Surface::new(8, 8).unwrap();
        let red = Color::srgb(255, 0, 0);
        s.fill_rect(Rect::new(0, 0, 8, 8), red);
        assert_eq!(s.pixel(4, 4), red);
        s.clip(Rect::new(0, 0, 4, 4));
        let blue = Color::srgb(0, 0, 255);
        s.fill_rect(Rect::new(0, 0, 8, 8), blue);
        assert_eq!(s.pixel(1, 1), blue);
        assert_eq!(s.pixel(5, 5), red);
        s.pop_clip();
        s.fill_rect(Rect::new(6, 6, 2, 2), blue);
        assert_eq!(s.pixel(7, 7), blue);
    }

    #[test]
    fn alpha_over_golden() {
        let mut s = Surface::new(2, 2).unwrap();
        s.clear(Color::srgb(255, 255, 255));
        // 50% black over white => ~128 straight
        s.fill_rect(Rect::new(0, 0, 2, 2), Color::from_srgb8(0, 0, 0, 128));
        let (r, _, _, a) = s.pixel(0, 0).straight();
        assert!((r as i32 - 128).abs() <= 1);
        assert_eq!(a, 255);
    }

    #[test]
    fn rounded_and_line() {
        let mut s = Surface::new(20, 20).unwrap();
        let g = Color::srgb(0, 255, 0);
        s.fill_rounded_rect(Rect::new(0, 0, 20, 20), 8, g);
        assert_eq!(s.pixel(10, 10), g);
        assert_eq!(s.pixel(0, 0), Color::TRANSPARENT); // corner cut
        let mut s2 = Surface::new(20, 20).unwrap();
        s2.draw_line(0, 10, 19, 10, 3, g);
        assert_eq!(s2.pixel(10, 10), g);
        assert_eq!(s2.pixel(10, 19), Color::TRANSPARENT);
    }

    #[test]
    fn float_fill_simple_triangle() {
        let mut s = Surface::new(10, 10).unwrap();
        s.fill_polys_f32(
            &[vec![2.0, 1.0, 8.0, 8.0, 1.0, 8.0]],
            false,
            false,
            Color::srgb(255, 255, 255),
        );
        assert_eq!(s.pixel(4, 5).a, 255);
    }

    #[test]
    fn float_fill_ignores_non_finite_edges() {
        let mut s = Surface::new(8, 8).unwrap();
        s.fill_polys_f32(
            &[vec![1.0, 1.0, f32::NAN, 3.0, 1.0, 6.0]],
            false,
            false,
            Color::srgb(255, 0, 0),
        );
        s.fill_polys_f32(
            &[vec![1.0, 1.0, 6.0, 1.0, 1.0, f32::INFINITY]],
            false,
            false,
            Color::srgb(255, 0, 0),
        );
        assert_eq!(s.pixel(3, 3), Color::TRANSPARENT);
    }

    #[test]
    fn float_fill_does_not_recomposite_internal_boundaries() {
        let mut s = Surface::new(20, 10).unwrap();
        let left = vec![0.0, 0.0, 10.5, 0.0, 10.5, 10.0, 0.0, 10.0];
        let right = vec![10.5, 0.0, 20.0, 0.0, 20.0, 10.0, 10.5, 10.0];
        s.fill_polys_f32(
            &[left, right],
            false,
            false,
            Color::from_srgb8(255, 0, 0, 128),
        );
        assert_eq!(s.pixel(9, 5).a, s.pixel(10, 5).a);
    }

    #[test]
    fn diagnostic_deterministic() {
        let mut a = Surface::new(64, 8).unwrap();
        let mut b = Surface::new(64, 8).unwrap();
        let pa = gray_gradient_diagnostic(&mut a);
        let pb = gray_gradient_diagnostic(&mut b);
        assert_eq!(pa, pb);
        assert_eq!(a.pixels(), b.pixels()); // same ops → same pixels
        let (r, ..) = pa.straight();
        // 0.5-lin gray under 50% 128-gray: between 128 and 188, not extremes.
        assert!(r > 140 && r < 200, "center {r}");
    }
}

#[cfg(test)]
mod bilinear_tests {
    #[test]
    fn blit_scaled_upscale_interpolates_between_texels() {
        let mut s = crate::surface::Surface::new(8, 8).unwrap();
        // 2x1 source: black then white, upscaled 4x horizontally.
        // The midpoint texels must blend toward gray — nearest would
        // produce only pure black or pure white.
        let src: Vec<u8> = vec![0, 0, 0, 255, 255, 255, 255, 255];
        s.blit_scaled(0, 0, 8, 1, 2, 1, &src, 255);
        let mut saw_mid = false;
        let px = s.pixels();
        for x in 0..8 {
            let v = px[(x as usize) * 4];
            if v > 20 && v < 235 {
                saw_mid = true;
            }
        }
        assert!(saw_mid, "bilinear upscale must produce intermediate texels");
    }
}
