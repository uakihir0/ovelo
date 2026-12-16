//! `android.graphics.Canvas`-subset over a [`Surface`]: clip stack,
//! translate, and the draw calls a View tree needs (`drawColor`,
//! `drawRect`, `drawText`). Coordinates are device px; text draws in
//! sRGB with coverage-blended glyph bitmaps (fontdue raster).
//!
//! A `Canvas` borrows the surface and font set; offsets accumulate
//! through [`Canvas::translate`], matching how `ViewGroup.dispatchDraw`
//! shifts each child's origin.

use crate::color::Color;
use crate::font::FontSet;
use crate::surface::{Rect, Surface};

/// One text run rasterized into the window surface during the latest
/// frame, in absolute logical coordinates. Input tooling uses these as
/// an OCR-free semantic index: compose content never enters the android
/// View pseudo-text tree, but every label it renders passes through
/// here — the tap targets of modern UIs become searchable by their
/// visible text.
#[derive(Debug, Clone)]
pub struct FrameText {
    /// The drawn string (one `drawText` call — compose usually emits a
    /// full label per call, but fragmentation into words/glyphs happens).
    pub text: String,
    /// Absolute pen-start x (logical px).
    pub x: i32,
    /// Absolute baseline y (logical px).
    pub baseline: i32,
    /// Sum of glyph advances — the horizontal extent of the run.
    pub width: f32,
    /// Em size in px — approximates the run's vertical extent.
    pub size: f32,
}

/// The latest frame's text runs. Cleared at the start of every surface
/// re-draw; frames that skip drawing (clean tree) leave it untouched,
/// which exactly mirrors what the screen still shows.
static FRAME_TEXTS: std::sync::Mutex<Vec<FrameText>> = std::sync::Mutex::new(Vec::new());

/// Snapshot the current frame-text index.
pub fn frame_texts() -> Vec<FrameText> {
    FRAME_TEXTS.lock().map(|v| v.clone()).unwrap_or_default()
}

/// Draw generation of the current frame-text index — bumped by every
/// clear so OVELO_FTDBG logs can tell which frame a record belongs to.
static FRAME_TEXT_GEN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Reset the frame-text index — called by the frame renderer when a
/// surface re-draw begins.
pub fn clear_frame_texts() {
    let gen = FRAME_TEXT_GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if let Ok(mut v) = FRAME_TEXTS.lock() {
        if std::env::var_os("OVELO_FTDBG").is_some() {
            eprintln!("[ftdbg] clear gen={gen} entries={}", v.len());
        }
        v.clear();
    }
}

#[allow(clippy::too_many_arguments)]
fn record_frame_text_in(text: &str, x: i32, baseline: i32, width: f32, size: f32, sw: usize, sh: usize) {
    if text.trim().is_empty() {
        return;
    }
    if std::env::var_os("OVELO_FTDBG").is_some() {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        // Cap the log — composable redraws otherwise spam unbounded
        // output. 100k records covers the boot chain plus the target
        // screen's settle frames (~8MB of log).
        if n < 100_000 {
            let gen = FRAME_TEXT_GEN.load(std::sync::atomic::Ordering::Relaxed);
            eprintln!("[ftdbg] rec gen={gen} surf={sw}x{sh} x={x} base={baseline} w={width:.0} text={text:?}");
        }
    }
    if let Ok(mut v) = FRAME_TEXTS.lock() {
        v.push(FrameText {
            text: text.to_string(),
            x,
            baseline,
            width,
            size,
        });
    }
}

/// A paint bundle: color only for now (style/AA flags come with the
/// Paint class surface).
#[derive(Debug, Clone, Copy)]
pub struct Paint {
    /// Fill color.
    pub color: Color,
    /// Text em size in px (only for `draw_text`).
    pub text_size: f32,
    /// Porter-Duff CLEAR: erase destination pixels in the drawn shape.
    pub clear: bool,
    /// Porter-Duff DST_OUT for a solid-color shape: multiply destination
    /// alpha by (1 - shape alpha). RGB is preserved (straight-alpha
    /// approximation of the composite).
    pub dst_out: bool,
}

impl Paint {
    /// Opaque-color paint.
    pub fn color(color: Color) -> Self {
        Self {
            color,
            text_size: 16.0,
            clear: false,
            dst_out: false,
        }
    }
}

/// Drawing context over a surface region.
pub struct Canvas<'a> {
    surf: &'a mut Surface,
    fonts: &'a FontSet,
    dx: i32,
    dy: i32,
    /// `save()` snapshots: (translate origin, clip depth, replay barrier, alpha).
    saved: Vec<(i32, i32, usize, bool, f32)>,
    /// Multiplicative view-alpha inherited by nested draw operations.
    alpha: f32,
}

impl<'a> Canvas<'a> {
    /// Shift `r` by the current origin.
    fn tr(&self, r: Rect) -> Rect {
        Rect {
            x: r.x.saturating_add(self.dx),
            y: r.y.saturating_add(self.dy),
            x1: r.x1.saturating_add(self.dx),
            y1: r.y1.saturating_add(self.dy),
        }
    }

    /// Canvas covering the whole surface, untranslated.
    pub fn new(surf: &'a mut Surface, fonts: &'a FontSet) -> Self {
        Self {
            surf,
            fonts,
            dx: 0,
            dy: 0,
            saved: Vec::new(),
            alpha: 1.0,
        }
    }

    /// `save()` — snapshot the translate origin and clip depth so a later
    /// [`Canvas::restore`] returns here, however many `clip_rect`/
    /// `translate` calls happened in between (Canvas.save/restoreToCount).
    pub fn save(&mut self) {
        self.saved
            .push((self.dx, self.dy, self.surf.clip_depth(), false, self.alpha));
    }

    /// Save with a barrier that guest replay cannot pop accidentally.
    pub fn save_barrier(&mut self) {
        self.saved
            .push((self.dx, self.dy, self.surf.clip_depth(), true, self.alpha));
    }

    /// Intersect the clip with `r` (translated). Pop with [`Surface::pop_clip`].
    pub fn clip_rect(&mut self, r: Rect) {
        self.surf.clip(self.tr(r));
    }

    /// Undo back to the last `save`: restores the translate origin and
    /// drops every clip pushed since. Without a matching `save`, pops one
    /// clip level (legacy `clip_rect` pairing).
    pub fn restore(&mut self) {
        if self.saved.last().is_some_and(|s| s.3) {
            return;
        }
        match self.saved.pop() {
            Some((dx, dy, depth, _, alpha)) => {
                self.dx = dx;
                self.dy = dy;
                self.alpha = alpha;
                self.surf.truncate_clips(depth);
            }
            None => self.surf.pop_clip(),
        }
    }

    /// Restore a barrier save, including any unbalanced saves left above it.
    pub fn restore_barrier(&mut self) {
        let Some(pos) = self.saved.iter().rposition(|s| s.3) else {
            return;
        };
        let (dx, dy, depth, _, alpha) = self.saved[pos];
        self.dx = dx;
        self.dy = dy;
        self.alpha = alpha;
        self.surf.truncate_clips(depth);
        self.saved.truncate(pos);
    }

    /// Shift the draw origin (`canvas.translate`).
    pub fn translate(&mut self, dx: i32, dy: i32) {
        self.dx += dx;
        self.dy += dy;
    }

    /// Multiply inherited alpha for the current view subtree. The active
    /// save/restore frame restores the previous value for later siblings.
    pub fn multiply_alpha(&mut self, alpha: f32) {
        self.alpha = (self.alpha * alpha.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    }

    fn scaled_color(&self, c: Color) -> Color {
        if self.alpha >= 1.0 {
            return c;
        }
        let scale = |v: u8| (v as f32 * self.alpha).round() as u8;
        Color {
            r: scale(c.r),
            g: scale(c.g),
            b: scale(c.b),
            a: scale(c.a),
        }
    }

    fn scaled_cov(&self, cov: u8) -> u8 {
        if self.alpha >= 1.0 {
            cov
        } else {
            (cov as f32 * self.alpha).round() as u8
        }
    }

    /// `drawColor` — source-over fill of the current clip.
    pub fn draw_color(&mut self, c: Color) {
        let r = Rect::new(0, 0, self.surf.width() as i32, self.surf.height() as i32);
        self.surf.fill_rect(r, self.scaled_color(c));
    }

    /// Porter-Duff CLEAR — replace the current clip with transparency.
    pub fn clear_color(&mut self) {
        self.surf.clear(Color::TRANSPARENT);
    }

    /// Porter-Duff SRC — replace the current clip with `c`.
    pub fn replace_color(&mut self, c: Color) {
        self.surf.clear(c);
    }

    /// Shaped advance width of `text` at `size_px` — for callers that
    /// center text (Paint.Align.CENTER) before `draw_text`.
    pub fn measure(&self, text: &str, size_px: f32) -> f32 {
        self.fonts.char_advances(text, size_px).iter().sum()
    }

    /// Render a shape into an alpha mask, then erase that coverage here.
    fn erase_with_mask(&mut self, draw: impl FnOnce(&mut Canvas<'_>)) {
        let Ok(mut mask) = Surface::new(self.surf.width(), self.surf.height()) else {
            return;
        };
        {
            let mut mc = Canvas::new(&mut mask, self.fonts);
            mc.dx = self.dx;
            mc.dy = self.dy;
            mc.alpha = self.alpha;
            draw(&mut mc);
        }
        self.surf.erase_with_mask(mask.pixels());
    }

    /// `drawRect` — fill a rect (translated).
    pub fn draw_rect(&mut self, r: Rect, p: Paint) {
        if std::env::var_os("OVELO_IMGDRAW").is_some() {
            let c = p.color;
            if c.g > 180 && c.r < 60 && c.b > 150 && c.b < 230 {
                let rr = self.tr(r);
                eprintln!("[imgdraw] TEAL rect paint translated=({},{},{},{}) alpha={} dxdy={},{}", rr.x, rr.y, rr.x1, rr.y1, self.alpha, self.dx, self.dy);
            }
            if c.r == 245 && c.g == 245 && c.b == 245 {
                let rr = self.tr(r);
                if rr.x1 - rr.x > 100 && rr.y1 - rr.y > 100 {
                    eprintln!("[imgdraw] COVER245 big rect translated=({},{},{},{})", rr.x, rr.y, rr.x1, rr.y1);
                }
            }
        }
        if p.clear {
            self.erase_with_mask(|mc| mc.draw_rect(r, Paint { clear: false, ..p }));
            return;
        }
        if p.dst_out {
            let keep = 255u32 - ((p.color.a as f32 * self.alpha).round() as u32).min(255);
            self.surf.fade_rect_alpha(self.tr(r), keep);
            return;
        }
        self.surf.fill_rect(self.tr(r), self.scaled_color(p.color));
    }

    /// `drawRoundRect` — fill a rounded rect (translated).
    pub fn draw_round_rect(&mut self, r: Rect, rad: i32, p: Paint) {
        if std::env::var_os("OVELO_IMGDRAW").is_some() {
            let c = p.color;
            if c.g > 180 && c.r < 60 && c.b > 150 && c.b < 230 {
                let rr = self.tr(r);
                eprintln!("[imgdraw] TEAL roundrect paint rect=({},{},{},{}) translated=({},{},{},{}) alpha={} canvasdxdy={},{}", r.x, r.y, r.x1, r.y1, rr.x, rr.y, rr.x1, rr.y1, self.alpha, self.dx, self.dy);
            }
        }
        if p.clear {
            self.erase_with_mask(|mc| mc.draw_round_rect(r, rad, Paint { clear: false, ..p }));
            return;
        }
        self.surf
            .fill_rounded_rect(self.tr(r), rad, self.scaled_color(p.color));
    }

    /// `drawOval`/`drawCircle` with `Paint.Style.STROKE` — the ring
    /// between the outer ellipse and the ellipse shrunk by `w` on each
    /// side. Per-pixel: inside outer AND outside inner is stroke.
    pub fn stroke_oval(&mut self, r: Rect, w: i32, p: Paint) {
        if p.clear {
            self.erase_with_mask(|mc| mc.stroke_oval(r, w, Paint { clear: false, ..p }));
            return;
        }
        let r = self.tr(r);
        let w = w as f32;
        let (rw, rh) = ((r.x1 - r.x) as f32, (r.y1 - r.y) as f32);
        if rw <= 0.0 || rh <= 0.0 {
            return;
        }
        let (cx, cy) = (r.x as f32 + rw / 2.0, r.y as f32 + rh / 2.0);
        let (rx, ry) = (rw / 2.0, rh / 2.0);
        // Inner ellipse shrunk by the stroke width on each axis; when a
        // side collapses the whole interior is ring.
        let (irx, iry) = ((rx - w).max(0.0), (ry - w).max(0.0));
        for y in r.y..r.y1 {
            for x in r.x..r.x1 {
                let dx = (x as f32 + 0.5 - cx) / rx;
                let dy = (y as f32 + 0.5 - cy) / ry;
                if dx * dx + dy * dy > 1.0 {
                    continue;
                }
                let in_inner = irx > 0.0 && iry > 0.0 && {
                    let ix = (x as f32 + 0.5 - cx) / irx;
                    let iy = (y as f32 + 0.5 - cy) / iry;
                    ix * ix + iy * iy <= 1.0
                };
                if !in_inner {
                    self.surf.blend_pixel(x, y, self.scaled_color(p.color), 255);
                }
            }
        }
    }

    /// Rounded-rect stroke — the ring between the outer rounded rect and
    /// the rect shrunk by `w` per side, with the corner radius reduced
    /// accordingly. Per-pixel like [`Canvas::stroke_oval`]: inside outer
    /// AND outside inner is stroke. compose Material's outlined buttons
    /// and text fields are exactly this shape (cont.855: strokes drawn
    /// as sharp corner rectangles dropped every rounded outline in K-9's
    /// onboarding).
    pub fn stroke_round_rect(&mut self, r: Rect, rad: i32, w: i32, p: Paint) {
        if p.clear {
            self.erase_with_mask(|mc| mc.stroke_round_rect(r, rad, w, Paint { clear: false, ..p }));
            return;
        }
        let r = self.tr(r);
        let col = self.scaled_color(p.color);
        // Point-in-rounded-rect: the corner squares test against the
        // corner circle centers; everything else is inside the cross.
        fn inside(px: f32, py: f32, x: f32, y: f32, x1: f32, y1: f32, rad: f32) -> bool {
            if px < x || px >= x1 || py < y || py >= y1 {
                return false;
            }
            if rad <= 0.0 {
                return true;
            }
            let cx = if px < x + rad {
                x + rad
            } else if px >= x1 - rad {
                x1 - rad
            } else {
                return true;
            };
            let cy = if py < y + rad {
                y + rad
            } else if py >= y1 - rad {
                y1 - rad
            } else {
                return true;
            };
            let dx = px - cx;
            let dy = py - cy;
            dx * dx + dy * dy <= rad * rad
        }
        let w = w.max(1) as f32;
        let (ox, oy, ox1, oy1) = (r.x as f32, r.y as f32, r.x1 as f32, r.y1 as f32);
        let rad = rad.max(0) as f32;
        // Inner ring boundary: shrunk by the stroke width, radius reduced
        // but never negative — a collapsed interior is fully stroke.
        let (ix, iy, ix1, iy1) = (ox + w, oy + w, ox1 - w, oy1 - w);
        let irad = (rad - w).max(0.0);
        for py in r.y..r.y1 {
            for px in r.x..r.x1 {
                let fx = px as f32 + 0.5;
                let fy = py as f32 + 0.5;
                if !inside(fx, fy, ox, oy, ox1, oy1, rad) {
                    continue;
                }
                if ix1 > ix && iy1 > iy && inside(fx, fy, ix, iy, ix1, iy1, irad) {
                    continue;
                }
                self.surf.blend_pixel(px, py, col, 255);
            }
        }
    }

    /// `drawLine` — stroked segment (translated endpoints).
    pub fn draw_line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, w: i32, p: Paint) {
        if p.clear {
            self.erase_with_mask(|mc| mc.draw_line(x0, y0, x1, y1, w, Paint { clear: false, ..p }));
            return;
        }
        self.surf.draw_line(
            x0.saturating_add(self.dx),
            y0.saturating_add(self.dy),
            x1.saturating_add(self.dx),
            y1.saturating_add(self.dy),
            w,
            self.scaled_color(p.color),
        );
    }

    /// Fill a flat-color polygon; `pts` is x,y pairs in canvas space
    /// (translated + clipped here).
    pub fn fill_poly(&mut self, pts: &[i32], p: Paint) {
        if p.clear {
            self.erase_with_mask(|mc| mc.fill_poly(pts, Paint { clear: false, ..p }));
            return;
        }
        let pts: Vec<i32> = pts
            .chunks(2)
            .flat_map(|xy| [xy[0] + self.dx, xy[1] + self.dy])
            .collect();
        self.surf.fill_poly(&pts, self.scaled_color(p.color));
    }

    /// Fill multiple floating-point contours together, preserving holes.
    pub fn fill_polys_f32(
        &mut self,
        contours: &[Vec<f32>],
        even_odd: bool,
        inverse: bool,
        p: Paint,
    ) {
        if p.clear {
            self.erase_with_mask(|mc| {
                mc.fill_polys_f32(contours, even_odd, inverse, Paint { clear: false, ..p })
            });
            return;
        }
        let contours: Vec<Vec<f32>> = contours
            .iter()
            .map(|pts| {
                pts.chunks(2)
                    .flat_map(|xy| [xy[0] + self.dx as f32, xy[1] + self.dy as f32])
                    .collect()
            })
            .collect();
        self.surf
            .fill_polys_f32(&contours, even_odd, inverse, self.scaled_color(p.color));
    }

    /// Fill multiple contours together, preserving holes.
    pub fn fill_polys(&mut self, contours: &[Vec<i32>], even_odd: bool, inverse: bool, p: Paint) {
        if p.clear {
            self.erase_with_mask(|mc| {
                mc.fill_polys(contours, even_odd, inverse, Paint { clear: false, ..p })
            });
            return;
        }
        let contours: Vec<Vec<i32>> = contours
            .iter()
            .map(|pts| {
                pts.chunks(2)
                    .flat_map(|xy| [xy[0] + self.dx, xy[1] + self.dy])
                    .collect()
            })
            .collect();
        self.surf
            .fill_polys(&contours, even_odd, inverse, self.scaled_color(p.color));
    }

    /// `drawBitmap`-style blit: `src` (RGBA8, `src_w`×`src_h`) scaled
    /// nearest into the `w`×`h` rect at `(x, y)` — translated + clipped.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_image(
        &mut self,
        x: i32,
        y: i32,
        w: usize,
        h: usize,
        src_w: usize,
        src_h: usize,
        src: &[u8],
    ) {
        let cov = self.scaled_cov(255);
        self.surf
            .blit_scaled(x.saturating_add(self.dx), y.saturating_add(self.dy), w, h, src_w, src_h, src, cov);
    }

    /// `drawText` — run of text with the pen at `(x, baseline)`.
    ///
    /// When one font covers the whole text the shaper produces the run:
    /// BiDi visual order, ligatures and mark offsets, matching the
    /// shaped advances measure uses. Otherwise glyphs fall back per
    /// char; glyphs missing everywhere skip silently (`.notdef`
    /// rendering is a later layer).
    pub fn draw_text(&mut self, text: &str, x: i32, baseline: i32, p: Paint) {
        if p.clear {
            self.erase_with_mask(|mc| mc.draw_text(text, x, baseline, Paint { clear: false, ..p }));
            return;
        }
        let pen_start = (x.saturating_add(self.dx)) as f32;
        let mut pen = pen_start;
        let base = baseline.saturating_add(self.dy);
        if let Some(run) = self.fonts.shaped_run(text, p.text_size) {
            for g in run {
                let gx = (pen + g.x_off).round() as i32 + g.bmp.xmin;
                let gy = base - g.y_off.round() as i32 - g.bmp.ymin - g.bmp.h as i32;
                self.blit_glyph(&g.bmp, gx, gy, p.color);
                pen += g.x_adv;
            }
            record_frame_text_in(text, x.saturating_add(self.dx), base, pen - pen_start, p.text_size, self.surf.width(), self.surf.height());
            return;
        }
        for c in text.chars() {
            match self.fonts.raster(c, p.text_size) {
                Some(g) => {
                    let adv = self
                        .fonts
                        .font_for(c, p.text_size)
                        .map(|f| f.advance_for(c, p.text_size).unwrap_or(0.0))
                        .unwrap_or(g.w as f32);
                    let gx = pen.round() as i32 + g.xmin;
                    let gy = base - g.ymin - g.h as i32;
                    self.blit_glyph(&g, gx, gy, p.color);
                    pen += adv;
                }
                None => {
                    pen += self.fonts.advance(c, p.text_size);
                }
            }
        }
        record_frame_text_in(text, x.saturating_add(self.dx), base, pen - pen_start, p.text_size, self.surf.width(), self.surf.height());
    }

    /// Coverage-blend one glyph bitmap with its top-left at `(gx, gy)`.
    fn blit_glyph(&mut self, g: &crate::font::GlyphBmp, gx: i32, gy: i32, c: Color) {
        for row in 0..g.h {
            for col in 0..g.w {
                let cov = g.cov[row * g.w + col];
                self.surf
                    .blend_pixel(gx + col as i32, gy + row as i32, c, self.scaled_cov(cov));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inherited_alpha_scales_draws_and_restores_for_siblings() {
        let mut s = Surface::new(8, 4).unwrap();
        let fonts = FontSet::new();
        let red = Paint::color(Color::srgb(255, 0, 0));
        let mut c = Canvas::new(&mut s, &fonts);
        c.save();
        c.multiply_alpha(0.5);
        c.draw_rect(Rect::new(0, 0, 2, 2), red);
        c.restore();
        c.draw_rect(Rect::new(3, 0, 2, 2), red);
        assert_eq!(c.surf.pixel(0, 0).a, 128);
        assert_eq!(c.surf.pixel(3, 0).a, 255);
    }

    #[test]
    fn clear_paint_erases_only_the_drawn_shape() {
        let mut s = Surface::new(8, 4).unwrap();
        let fonts = FontSet::new();
        let red = Paint::color(Color::srgb(255, 0, 0));
        let mut clear = Paint::color(Color::srgb(255, 255, 255));
        clear.clear = true;
        let mut c = Canvas::new(&mut s, &fonts);
        c.draw_rect(Rect::new(0, 0, 8, 4), red);
        c.draw_rect(Rect::new(2, 1, 3, 2), clear);
        assert_eq!(c.surf.pixel(1, 1), Color::srgb(255, 0, 0));
        assert_eq!(c.surf.pixel(2, 1), Color::TRANSPARENT);
        assert_eq!(c.surf.pixel(4, 2), Color::TRANSPARENT);
        assert_eq!(c.surf.pixel(5, 2), Color::srgb(255, 0, 0));
    }

    #[test]
    fn replay_barrier_survives_unbalanced_guest_restore() {
        let mut s = Surface::new(32, 32).unwrap();
        let fonts = FontSet::new();
        let mut c = Canvas::new(&mut s, &fonts);
        c.save_barrier();
        c.translate(7, 9);
        c.save();
        c.restore();
        c.restore();
        c.restore_barrier();
        assert_eq!((c.dx, c.dy), (0, 0));
    }

    #[test]
    fn save_restore_round_trips_origin_and_clips() {
        let mut s = Surface::new(32, 32).unwrap();
        let fonts = FontSet::new();
        let mut c = Canvas::new(&mut s, &fonts);
        let red = Paint::color(Color::srgb(255, 0, 0));
        let blue = Paint::color(Color::srgb(0, 0, 255));

        c.save();
        c.translate(10, 10);
        c.clip_rect(Rect::new(0, 0, 4, 4));
        c.clip_rect(Rect::new(0, 0, 2, 2));
        c.draw_rect(Rect::new(0, 0, 4, 4), red);
        c.restore();

        // After restore: no residual translate, clip back to full surface.
        c.draw_rect(Rect::new(30, 30, 2, 2), blue);
        assert_eq!(c.surf.pixel(31, 31), Color::srgb(0, 0, 255));
        // Translated+clipped draw only covered (10..12, 10..12).
        assert_eq!(c.surf.pixel(10, 10), Color::srgb(255, 0, 0));
        assert_eq!(c.surf.pixel(13, 13), Color::TRANSPARENT);
        c.save();
        c.restore();
        c.draw_rect(Rect::new(0, 0, 1, 1), blue);
        assert_eq!(c.surf.pixel(0, 0), Color::srgb(0, 0, 255));
    }
}
