//! Concrete widgets (`TextView`, `Button`) and the `Drawable` contract:
//! measure → layout → draw through a [`Canvas`], with `invalidate`/`isDirty`
//! feeding [`ViewRootImpl`](crate::root::ViewRootImpl) traversals.
//!
//! `TextView` measures through the Minikin-subset layout (wrapping when a
//! max width is imposed) and draws per-line at the computed baseline.

use crate::view::{Length, MeasureSpec, Size, View, ViewGroup};
use ovelo_ui::font::FontSet;
use ovelo_ui::{Canvas, Color, Paint, Rect, TextStyle};
use std::rc::Rc;

/// A node in the view tree (`dispatchDraw` contract).
pub trait Drawable {
    /// `onMeasure` — resolve against the specs.
    fn measure(&mut self, w: MeasureSpec, h: MeasureSpec) -> Size;
    /// `onLayout` — fix the rect.
    fn layout(&mut self, left: i32, top: i32);
    /// `draw`/`dispatchDraw` — paint into the canvas (already translated
    /// to the parent's origin; implementations translate by self.left/top).
    fn draw(&mut self, c: &mut Canvas);
    /// `invalidate` — request redraw.
    fn invalidate(&mut self);
    /// `isDirty` — self or any descendant needs drawing.
    fn is_dirty(&self) -> bool;
    /// Measured size (post-`measure`).
    fn measured(&self) -> Size;
    /// Laid-out origin.
    fn origin(&self) -> (i32, i32);
    /// Requested layout params (for the parent's `for_child` spec).
    fn lp(&self) -> (Length, Length);
    /// Requested LinearLayout weight.
    fn lp_weight(&self) -> f32 {
        0.0
    }
    /// Requested margins `(left, top, right, bottom)` in px.
    fn lp_margins(&self) -> (i32, i32, i32, i32) {
        (0, 0, 0, 0)
    }
    /// Requested `layout_gravity` flags (0 = unset/default).
    fn lp_gravity(&self) -> i32 {
        0
    }
    /// `getVisibility`: 0 visible, 4 invisible, 8 gone.
    fn visibility(&self) -> i32 {
        0
    }
    /// Dex-assigned frame `(l, t, r, b)` relative to the parent, when
    /// the guest already laid this node out — the parent's `layout`
    /// positions the child at `(left + l, top + t)` instead of its
    /// own stacking/overlay heuristic.
    fn dex_frame(&self) -> Option<(i32, i32, i32, i32)> {
        None
    }
    /// `dispatchTouchEvent` (tap): `down` presses the topmost clickable
    /// view under the point, `!down` releases it — a click only fires
    /// when press and release land on the same view (Android's
    /// `performClick` on ACTION_UP inside a pressed view).
    fn dispatch_touch(&mut self, down: bool, x: i32, y: i32) -> bool {
        let _ = (down, x, y);
        false
    }
    /// Downcast hook — the guest bridge needs the concrete wrapper
    /// (`SharedView`/`AbsView`) to match a child box to its dex handle
    /// for positional insert/remove.
    fn as_any(&mut self) -> Option<&mut dyn std::any::Any> {
        None
    }
}

thread_local! {
    /// Per-frame draw-walk census: (groups visited, children count sum, zero-sized groups).
    pub static DRAW_CENSUS: std::cell::RefCell<(u64, u64, u64)> = const { std::cell::RefCell::new((0, 0, 0)) };
}

/// Whether `(x,y)` is inside the view's laid-out rect.
fn inside(view: &View, x: i32, y: i32) -> bool {
    let s = view.measured;
    x >= view.left && x < view.left + s.w && y >= view.top && y < view.top + s.h
}

/// ACTION_DOWN: mark the view pressed when it is clickable and hit.
fn press_hit(view: &mut View, x: i32, y: i32) -> bool {
    if inside(view, x, y) && view.on_click.is_some() {
        view.pressed = true;
        return true;
    }
    false
}

/// ACTION_UP: a pressed view consumes the release; the click fires
/// only when the release lands inside the same view.
fn release_hit(view: &mut View, x: i32, y: i32) -> bool {
    if !view.pressed {
        return false;
    }
    view.pressed = false;
    if inside(view, x, y) {
        if let Some(f) = &mut view.on_click {
            f();
        }
        view.invalidate();
    }
    true
}

/// True when the view's background color was consumed as the
/// background image's tint in `draw_view_background` and the solid
/// fill must be skipped. Mirrors the composite condition exactly:
/// image present, color present, and the image is uniform-colored.
fn tinted_bg_image_skip_fill(view: &View) -> bool {
    let (Some((_iw, _ih, px)), Some(_bg)) = (&view.background_image, view.background) else {
        return false;
    };
    let mut uni: Option<(u8, u8, u8)> = None;
    for ch in px.chunks(4) {
        if ch[3] > 128 {
            let rgb = (ch[0], ch[1], ch[2]);
            match uni {
                None => uni = Some(rgb),
                Some(prev) if prev != rgb => return false,
                _ => {}
            }
        }
    }
    uni.is_some()
}

fn draw_view_background(c: &mut Canvas, view: &View) {
    let s = view.measured;
    let rect = {
        // `<inset>` drawable margins shrink the paint box inside the
        // view bounds (legacy material button shadow margin — the
        // rounded rect must not overpaint the shadow area, cont.10541l).
        let (il, it, ir, ib) = view.bg_insets;
        let full = Rect::new(view.left, view.top, s.w, s.h);
        if il != 0 || it != 0 || ir != 0 || ib != 0 {
            Rect {
                x: full.x + il,
                y: full.y + it,
                x1: full.x1 - ir,
                y1: full.y1 - ib,
            }
        } else {
            full
        }
    };
    if view.elevation > 0.0 && view.background_image.is_some() && view.background.is_none() {
        // Image-backed backgrounds (FAB circle raster, shape rasters):
        // the silhouette is the bg shape geometry — stadium/circle for
        // negative radius, rounded corner otherwise. Views with a color
        // background use the color lane's hook below instead — drawing
        // both would double the shadow.
        let sh_rad = if view.bg_radius < 0 {
            (rect.x1 - rect.x).min(rect.y1 - rect.y) / 2
        } else {
            view.bg_radius
        };
        c.draw_elevation_shadow_round_rect(rect, sh_rad.max(0), view.elevation);
    }
    if let Some((iw, ih, px)) = &view.background_image {
        if *iw > 0 && *ih > 0 && s.w > 0 && s.h > 0 {
            if std::env::var_os("OVELO_FILLDBG").is_some() && s.w > 300 && s.h > 400 {
                let opq = px.chunks(4).filter(|ch| ch[3] > 0).count() * 100 / (px.len() / 4).max(1);
                eprintln!("[filldbg] bgimage at={},{} {}x{} src={}x{} opq={}%", rect.x, rect.y, s.w, s.h, iw, ih, opq);
            }
            // A solid background color must never paint OVER the image:
            // a View has exactly one background drawable in AOSP, so the
            // color lane is always either a duplicate flattening or the
            // tint the app applied to the same drawable. When the image
            // is uniform-colored (white glyph masks, shape rasters),
            // composite the color through the image's alpha — SRC_IN
            // tint semantics — which yields the correct paint for both
            // the glyph case (torch icons tinted by state) and the
            // shape case (white rounded masks tinted by theme). A
            // multi-colored image is authentic art: the color is a
            // flattening artifact and is dropped entirely.
            let tinted: Option<Vec<u8>> = view.background.and_then(|bg| {
                let mut uni: Option<(u8, u8, u8)> = None;
                for ch in px.chunks(4) {
                    if ch[3] > 128 {
                        let rgb = (ch[0], ch[1], ch[2]);
                        match uni {
                            None => uni = Some(rgb),
                            Some(prev) if prev != rgb => return None,
                            _ => {}
                        }
                    }
                }
                uni?;
                let mut out = px.as_ref().clone();
                for ch in out.as_chunks_mut::<4>().0 {
                    if ch[3] > 0 {
                        ch[0] = bg.r;
                        ch[1] = bg.g;
                        ch[2] = bg.b;
                    }
                }
                Some(out)
            });
            if std::env::var_os("OVELO_BGCOMPDBG").is_some() {
                let mut colors = std::collections::BTreeMap::new();
                for ch in px.chunks(4) {
                    if ch[3] > 128 {
                        *colors.entry((ch[0], ch[1], ch[2])).or_insert(0usize) += 1;
                    }
                }
                let top: Vec<String> = colors.iter().take(6).map(|(c, n)| format!("{:02x}{:02x}{:02x}x{}", c.0, c.1, c.2, n)).collect();
                eprintln!("[bgcomp] img {}x{} tinted={} bg={:?} colors={:?}", iw, ih, tinted.is_some(), view.background.map(|c|(c.r,c.g,c.b)), top);
            }
            if let Some(tpx) = &tinted {
                c.draw_image(
                    rect.x,
                    rect.y,
                    (rect.x1 - rect.x) as usize,
                    (rect.y1 - rect.y) as usize,
                    *iw as usize,
                    *ih as usize,
                    tpx,
                );
            } else {
                c.draw_image(
                    rect.x,
                    rect.y,
                    (rect.x1 - rect.x) as usize,
                    (rect.y1 - rect.y) as usize,
                    *iw as usize,
                    *ih as usize,
                    px,
                );
            }
        }
    }
    if tinted_bg_image_skip_fill(view) {
        // consumed as the image tint above — see the composite comment.
    } else if let Some(bg) = view.background {
        if std::env::var_os("OVELO_FILLDBG").is_some() && bg.r == 243 && bg.g == 237 && bg.b == 247 {
            eprintln!("[filldbg] lavenderfill at={},{} {}x{} measured={}x{}", rect.x, rect.y, s.w, s.h, view.measured.w, view.measured.h);
        }
        if std::env::var_os("OVELO_FILLDBG").is_some() && s.w > 300 && s.h > 400 && bg.r < 120 {
            eprintln!("[filldbg] darkfill at={},{} {}x{} rgb={},{},{}", rect.x, rect.y, s.w, s.h, bg.r, bg.g, bg.b);
        }
        if std::env::var_os("OVELO_IMGDRAW").is_some() {
            let c = bg;
            if c.r == 245 && c.g == 245 && c.b == 245 && s.w > 100 && s.h > 100 {
                eprintln!("[imgdraw] COVER inst={:x} at={},{} {}x{}", view as *const View as usize, view.left, view.top, s.w, s.h);
            }
        }
        if view.elevation > 0.0 {
            let sh_rad = if view.bg_radius < 0 {
                (rect.x1 - rect.x).min(rect.y1 - rect.y) / 2
            } else {
                view.bg_radius
            };
            c.draw_elevation_shadow_round_rect(rect, sh_rad.max(0), view.elevation);
        }
        if view.bg_radius < 0 {
            // stadium/circle: radius half the short edge
            let r = (rect.x1 - rect.x).min(rect.y1 - rect.y) / 2;
            c.draw_round_rect(rect, r.max(1), Paint::color(bg));
        } else if view.bg_radius > 0 {
            c.draw_round_rect(rect, view.bg_radius, Paint::color(bg));
        } else {
            c.draw_rect(rect, Paint::color(bg));
        }
    }
    if let Some((border, width, radius)) = view.background_border {
        let paint = Paint::color(border);
        let w = width.max(1);
        if radius == -2 {
            // Bottom-edge-only stroke — the material EditText resting
            // underline (edit_text_material family). Centered-on-edge
            // rounds half the stroke out of the clip; pull it inside.
            let y = rect.y1 - w;
            c.draw_line(rect.x, y, rect.x1, y, w, paint);
            return;
        }
        if radius > 0 {
            // Rounded outline (material text fields, outlined buttons)
            // — the shape's corner radius rides the stroke tuple.
            c.stroke_round_rect(rect, radius, w, paint);
        } else {
            // Stroke centered on the shape edge; drawing inside is the
            // visually important part for 1dp cell separators. The
            // bottom/right edges sit exactly on the clip boundary and
            // round entirely out of the clip at width 1 — pull every
            // edge inside (outlined-button stroke lane, cont.10523).
            c.draw_line(rect.x, rect.y, rect.x1, rect.y, w, paint);
            c.draw_line(rect.x1 - w, rect.y, rect.x1 - w, rect.y1, w, paint);
            c.draw_line(rect.x1, rect.y1 - w, rect.x, rect.y1 - w, w, paint);
            c.draw_line(rect.x, rect.y1, rect.x, rect.y, w, paint);
        }
    }
}

/// Paint the spinner dropdown caret — ic_spinner_caret.xml, exact AOSP
/// geometry: viewport 24x24, pathData M7,10l5,5,5-5z (chevron triangle
/// (7,10)-(12,15)-(17,10)), gravity end|center_vertical in the rightmost
/// 24dp box per spinner_background_material.xml. Shared by leaf and
/// group draws — a Spinner is a ViewGroup whose selected-item child
/// paints inside it (hertz lane, cont.10452).
fn draw_spinner_caret(c: &mut Canvas, v: &View) {
    let Some(tint) = v.spinner_caret else { return };
    let s = v.measured;
    let (_pad_l, pad_t, pad_r, pad_b) = v.padding;
    let content_h = (s.h - pad_t - pad_b).max(1);
    let box_w = 24.min(s.w.max(1));
    let scale = box_w as f32 / 24.0;
    let box_x = v.left + s.w - pad_r - box_w;
    let box_y = v.top + pad_t + (content_h - box_w) / 2;
    let px = |vx: f32, vy: f32| -> (i32, i32) {
        (
            box_x + (vx * scale) as i32,
            box_y + (vy * scale) as i32,
        )
    };
    let (x0, y0) = px(7.0, 10.0);
    let (x1, y1) = px(12.0, 15.0);
    let (x2, y2) = px(17.0, 10.0);
    let ar = ((tint >> 16) & 0xff) as u8;
    let ag = ((tint >> 8) & 0xff) as u8;
    let ab = (tint & 0xff) as u8;
    let aa = (tint >> 24) as u8;
    c.fill_poly(
        &[x0, y0, x1, y1, x2, y2],
        Paint::color(Color::from_srgb8(ar, ag, ab, aa.max(0x61))),
    );
}

impl Drawable for View {
    fn dispatch_touch(&mut self, down: bool, x: i32, y: i32) -> bool {
        if down {
            press_hit(self, x, y)
        } else {
            release_hit(self, x, y)
        }
    }
    fn visibility(&self) -> i32 {
        // A zero-scaled axis paints nothing in real Android — collapsed
        // speed-dial FAB chains park at scale 0 and must neither paint
        // nor take touches.
        if self.scale_x == 0.0 || self.scale_y == 0.0 {
            return 4;
        }
        self.visibility
    }
    fn measure(&mut self, w: MeasureSpec, h: MeasureSpec) -> Size {
        if self.seek.is_some() {
            // SeekBar/ProgressBar have a real minimum intrinsic height;
            // bare custom views below still use View.getDefaultSize.
            self.measured = Size {
                w: match w {
                    MeasureSpec::Exactly(s) => s,
                    MeasureSpec::AtMost(s) => self.desired.w.min(s),
                    MeasureSpec::Unspecified => self.desired.w,
                },
                h: match h {
                    MeasureSpec::Exactly(s) => s,
                    MeasureSpec::AtMost(s) => self.desired.h.min(s),
                    MeasureSpec::Unspecified => self.desired.h,
                },
            };
            return self.measured;
        }
        // AOSP's default `onMeasure` is `getDefaultSize` — a plain View
        // FILLS the spec under EXACTLY and AT_MOST (only UNSPECIFIED
        // reports the desired size). Widgets that wrap content
        // (TextView, Button, groups) bypass this via their own measure
        // which computes `desired` first, so this fill only applies to
        // the bare leaf — SurfaceView/custom canvases, which otherwise
        // measured 0x0 and never drew (andstatus 2048's GLSurfaceView).
        self.measured = Size {
            w: match w {
                MeasureSpec::Exactly(s) | MeasureSpec::AtMost(s) => s,
                MeasureSpec::Unspecified => self.desired.w,
            },
            h: match h {
                MeasureSpec::Exactly(s) | MeasureSpec::AtMost(s) => s,
                MeasureSpec::Unspecified => self.desired.h,
            },
        };
        self.measured
    }
    fn layout(&mut self, left: i32, top: i32) {
        self.layout(left, top)
    }
    fn draw(&mut self, c: &mut Canvas) {
        if std::env::var_os("OVELO_IMGDRAW").is_some() {
            static N2: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let fabpos = self.left == 284 && self.measured.w == 56 && self.measured.h == 56;
            if N2.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 60 || fabpos || std::env::var_os("OVELO_IMGDRAW_ALL").is_some() {
                eprintln!("[imgdraw] leaf-draw enter at={},{} measured={}x{} image={} vis={} pad={:?} alpha={} bg={:?} scale={},{}", self.left, self.top, self.measured.w, self.measured.h, self.image.is_some(), self.visibility, self.padding, self.alpha, self.background, self.scale_x, self.scale_y);
            }
        }
        // Zero-scale/invisible leaves paint nothing: the parent's child
        // loop consults visibility(), but direct dispatch lanes (root
        // compositing, dex-framed extraction) reach draw() without it —
        // qtalk's fastscroller decor (XML scale=0) kept painting its
        // red popup strip through exactly such a lane.
        if self.visibility != 0 || self.scale_x == 0.0 || self.scale_y == 0.0 {
            return;
        }
        c.multiply_alpha(self.alpha);
        let s = self.measured;
        draw_view_background(c, self);
        draw_spinner_caret(c, self);
        if let Some((progress, max, accent)) = self.seek {
            let (pad_l, pad_t, pad_r, pad_b) = self.padding;
            let content_w = (s.w - pad_l - pad_r).max(1);
            let content_h = (s.h - pad_t - pad_b).max(1);
            let thumb_w = 14.min(content_w);
            let usable = (content_w - thumb_w).max(1);
            let ratio = if max > 0 {
                (progress.clamp(0, max) as f32) / (max as f32)
            } else {
                0.0
            };
            let center_x = self.left + pad_l + thumb_w / 2 + (usable as f32 * ratio) as i32;
            let center_y = self.top + pad_t + content_h / 2;
            let track_h = 4.min(content_h.max(1));
            let track_y = center_y - track_h / 2;
            let track_x = self.left + pad_l + thumb_w / 2;
            // AOSP's material seekbar tints fill AND thumb with
            // colorControlActivated (the theme accent); the inactive
            // track is the same hue at low alpha. The previous
            // hard-coded blue fill + white thumb inverted every light
            // theme (white thumb invisible on a white sheet — the
            // photoediting brush/opacity sliders).
            let ar = ((accent >> 16) & 0xff) as u8;
            let ag = ((accent >> 8) & 0xff) as u8;
            let ab = (accent & 0xff) as u8;
            c.draw_round_rect(
                Rect::new(track_x, track_y, usable.max(1), track_h),
                track_h / 2,
                Paint::color(Color::from_srgb8(ar, ag, ab, 64)),
            );
            let fill_w = (center_x - track_x).max(0);
            if fill_w > 0 {
                c.draw_round_rect(
                    Rect::new(track_x, track_y, fill_w, track_h),
                    track_h / 2,
                    Paint::color(Color::srgb(ar, ag, ab)),
                );
            }
            c.draw_round_rect(
                Rect::new(
                    center_x - thumb_w / 2,
                    center_y - thumb_w / 2,
                    thumb_w,
                    thumb_w,
                ),
                thumb_w / 2,
                Paint::color(Color::srgb(ar, ag, ab)),
            );
        }
        if let Some(ring) = self.ring {
            // Circular ProgressBar with a `<shape ring>` progress
            // drawable — AOSP sweeps clockwise from 12 o'clock by
            // level/10000·360° when the ring uses its level, full ring
            // otherwise. Band radii follow GradientDrawable: explicit
            // dimension or size/ratio (defaults 3 and 9), the band
            // growing outward from the inner radius, clamped to bounds.
            let (pad_l, pad_t, pad_r, pad_b) = self.padding;
            let cw = (s.w - pad_l - pad_r).max(1) as f32;
            let ch = (s.h - pad_t - pad_b).max(1) as f32;
            let size = cw.min(ch);
            let inner = ring
                .inner_px
                .or_else(|| {
                    ring.inner_ratio
                        .map(|r| if r > 0.0 { size / r } else { size / 3.0 })
                })
                .unwrap_or(size / 3.0);
            let thickness = ring
                .thickness_px
                .or_else(|| {
                    ring.thickness_ratio
                        .map(|r| if r > 0.0 { size / r } else { size / 9.0 })
                })
                .unwrap_or(size / 9.0);
            let outer = (inner + thickness).min(size / 2.0);
            let sweep = if ring.use_level {
                if ring.max > 0 {
                    360.0 * (ring.progress.clamp(0, ring.max) as f32) / (ring.max as f32)
                } else {
                    0.0
                }
            } else {
                360.0
            };
            if sweep > 0.0 && outer > 0.0 {
                let a = (ring.color >> 24) as u8;
                let rc = ((ring.color >> 16) & 0xff) as u8;
                let gc = ((ring.color >> 8) & 0xff) as u8;
                let bc = (ring.color & 0xff) as u8;
                c.ring_arc(
                    Rect::new(self.left + pad_l, self.top + pad_t, cw as i32, ch as i32),
                    inner,
                    outer,
                    sweep,
                    Paint::color(Color::from_srgb8(rc, gc, bc, a)),
                );
            }
        }
        // cont.10541u: when the guest's onDraw capture is non-empty
        // the vector/vector-compat content was already recorded into
        // custom_ops and replays below — the host blit of the same
        // image is a duplicate a few px offset (wadoku's clear-X and
        // contactevents' chevron rendered as overlapping pairs). The
        // host copy is the fallback for views whose dex draw never
        // runs (same contract as the TextView lane's dex_drew).
        let dex_drew_img = self.custom_ops.as_ref().is_some_and(|ops| !ops.is_empty());
        if !dex_drew_img {
        if let Some((iw, ih, px)) = &self.image {
            let (pl, pt, pr, pb) = self.padding;
            let cw = (s.w - pl - pr).max(0);
            let ch = (s.h - pt - pb).max(0);
            if cw > 0 && ch > 0 && *iw > 0 && *ih > 0 {
                let (dw, dh) = if self.scale_type == 1 {
                    (cw, ch)
                } else {
                    // AOSP: fitStart/fitCenter/fitEnd (2/3/4) upscale to
                    // fit the view bounds; centerInside (7) and center (5)
                    // never upscale. Vectors are lossless, and large
                    // illustration ImageViews depend on the upscale path
                    // (NCBSinfo's bus art rendered as a tiny miniature).
                    let raw = (cw as f32 / *iw as f32).min(ch as f32 / *ih as f32);
                    let fit = if matches!(self.scale_type, 2..=4) {
                        raw
                    } else {
                        raw.min(1.0)
                    };
                    (
                        (*iw as f32 * fit).max(1.0) as i32,
                        (*ih as f32 * fit).max(1.0) as i32,
                    )
                };
                if std::env::var_os("OVELO_IMGDRAW").is_some() {
                    static ONCE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
                    if ONCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 4000 {
                        let cx = (*iw as usize / 2) + (*ih as usize / 2) * (*iw as usize);
                        let center = if px.len() >= (cx + 1) * 4 { px[cx * 4..cx * 4 + 4].to_vec() } else { vec![0, 0, 0, 0] };
                        eprintln!("[imgdraw] blit at ({},{}) {}x{} src {}x{} st={} center={:02x?} measured={}x{}", self.left + pl + (cw - dw) / 2, self.top + pt + (ch - dh) / 2, dw, dh, iw, ih, self.scale_type, center, self.measured.w, self.measured.h);
                    }
                }
                c.draw_image(
                    self.left + pl + (cw - dw) / 2,
                    self.top + pt + (ch - dh) / 2,
                    dw as usize,
                    dh as usize,
                    *iw as usize,
                    *ih as usize,
                    px,
                );
            }
        }
        }
        if let Some(ops) = self.custom_ops.clone() {
            // Guest `onDraw` ops are view-local — translate into the
            // view's absolute origin before replaying. Clipping to the
            // view's bounds is the parent's job (clipChildren).
            if std::env::var_os("OVELO_REPLAYFULL").is_some() {
                eprintln!("[replayfull] === view origin ({},{}) vis={} alpha={} measured={}x{}", self.left, self.top, self.visibility, self.alpha, self.measured.w, self.measured.h);
            }
            c.save_barrier();
            c.translate(self.left, self.top);
            replay_guest_ops(c, &ops);
            c.restore_barrier();
        }
    }
    fn invalidate(&mut self) {
        self.invalidate()
    }
    fn is_dirty(&self) -> bool {
        self.is_dirty()
    }
    fn measured(&self) -> Size {
        self.measured
    }
    fn origin(&self) -> (i32, i32) {
        (self.left, self.top)
    }
    fn lp(&self) -> (Length, Length) {
        (self.lp_w, self.lp_h)
    }
    fn lp_weight(&self) -> f32 {
        self.lp_weight
    }
    fn lp_margins(&self) -> (i32, i32, i32, i32) {
        self.lp_margins
    }
    fn lp_gravity(&self) -> i32 {
        self.lp_gravity
    }
}

impl Drawable for ViewGroup {
    fn dispatch_touch(&mut self, down: bool, x: i32, y: i32) -> bool {
        if self.view.visibility != 0 || self.view.scale_x == 0.0 || self.view.scale_y == 0.0 {
            return false;
        }
        if down {
            // Topmost first: later-drawn children get the first shot.
            let (cx, cy) = (x + self.scroll_x, y + self.scroll_y);
            for (i, ch) in self.children.iter_mut().enumerate().rev() {
                if ch.visibility() != 0 {
                    continue;
                }
                if ch.dispatch_touch(true, cx, cy) {
                    self.pressed_child = Some(i);
                    return true;
                }
            }
            press_hit(&mut self.view, x, y)
        } else {
            if let Some(i) = self.pressed_child.take() {
                if let Some(ch) = self.children.get_mut(i) {
                    return ch.dispatch_touch(false, x + self.scroll_x, y + self.scroll_y);
                }
            }
            release_hit(&mut self.view, x, y)
        }
    }
    fn measure(&mut self, w: MeasureSpec, h: MeasureSpec) -> Size {
        self.measure(w, h)
    }
    fn layout(&mut self, left: i32, top: i32) {
        self.layout(left, top)
    }
    fn visibility(&self) -> i32 {
        self.view.visibility
    }
    fn draw(&mut self, c: &mut Canvas) {
        if std::env::var_os("OVELO_DDRAWCENSUS").is_some() {
            DRAW_CENSUS.with(|cc| {
                let mut cc = cc.borrow_mut();
                cc.0 += 1;
                cc.1 += self.children.len() as u64;
                if self.view.measured.w == 0 || self.view.measured.h == 0 {
                    cc.2 += 1;
                }
            });
        }
        if std::env::var_os("OVELO_WALKDBG").is_some() {
            static WN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let n = WN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if n < 400 {
                eprintln!(
                    "[walkdbg] group h{} at={},{} measured={}x{} kids={} vis={} scale={},{} alpha={}",
                    self.view.dbgh, self.view.left, self.view.top,
                    self.view.measured.w, self.view.measured.h,
                    self.children.len(), self.view.visibility,
                    self.view.scale_x, self.view.scale_y, self.view.alpha
                );
            }
        }
        if self.view.visibility != 0 || self.view.scale_x == 0.0 || self.view.scale_y == 0.0 {
            return;
        }
        c.multiply_alpha(self.view.alpha);
        let s = self.view.measured;
        draw_view_background(c, &self.view);
        draw_spinner_caret(c, &self.view);
        // AOSP order: background → onDraw → children. A group whose
        // dex class overrides onDraw still paints itself first —
        // e.g. ViewPager2's page containers carrying recorded ops.
        if let Some(ops) = self.view.custom_ops.clone() {
            if std::env::var_os("OVELO_PAINTDBG").is_some() {
                let detail: Vec<String> = ops
                    .iter()
                    .take(6)
                    .map(|o| match o {
                        ovelo_dexrt::CanvasOp::Bitmap { x, y, w, h, src_w, src_h, .. } => format!(
                            "BMP({x:.0},{y:.0} dst {w:.0}x{h:.0} src {src_w}x{src_h})"
                        ),
                        ovelo_dexrt::CanvasOp::Text { text, x, y, .. } => {
                            format!("TXT({x:.0},{y:.0},{text})")
                        }
                        ovelo_dexrt::CanvasOp::Rect { l, t, r, b, .. } => {
                            format!("RECT({l:.0},{t:.0},{r:.0},{b:.0})")
                        }
                        ovelo_dexrt::CanvasOp::Path { .. } => "PATH".to_string(),
                        ovelo_dexrt::CanvasOp::Line { .. } => "LINE".to_string(),
                        _ => "other".to_string(),
                    })
                    .collect();
                eprintln!(
                    "[paintdbg] group draw ops={} origin={},{} size={}x{} dbgh=h{} {detail:?}",
                    ops.len(),
                    self.view.left,
                    self.view.top,
                    self.view.measured.w,
                    self.view.measured.h,
                    self.view.dbgh
                );
            }
            c.save_barrier();
            c.translate(self.view.left, self.view.top);
            replay_guest_ops(c, &ops);
            c.restore_barrier();
        }
        // Children draw at their own laid-out origins (absolute
        // coords), clipped to their bounds unless the app opted out
        // with clipChildren=false (overflowing menus, FABs, …).
        for ch in &mut self.children {
            if ch.visibility() != 0 {
                if std::env::var_os("OVELO_IMGDRAW").is_some() {
                    static N4: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
                    if N4.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 60 {
                        let m = ch.measured();
                        eprintln!("[imgdraw] group skipping child vis={} measured={}x{}", ch.visibility(), m.w, m.h);
                    }
                }
                continue;
            }
            // AOSP `clipChildren`: every child is clipped to the parent's
            // own bounds and its own. Dex-positioned children are no
            // exception — AbsView.measure pins their host `measured` to
            // the dex frame, so the parent's rect is authoritative even
            // in guest-laid-out subtrees. An earlier revision skipped
            // clipping for dex-framed children wholesale (the KeepassDX
            // collapsed-measure leaf), which let adjacent ViewPager2
            // pages bleed into the capture (foxydroid cont.); the measure
            // fixpoint work since carries the correct extents, making
            // the exemption unnecessary and harmful.
            if std::env::var_os("OVELO_CLIPTRACE").is_some() {
                let (cl, ct) = ch.origin();
                let cs = ch.measured();
                eprintln!(
                    "[cliptrace] parent {},{} {}x{} scroll={},{} child origin={},{} measured={}x{} dexframe={:?} skip={} vis={}",
                    self.view.left, self.view.top, s.w, s.h,
                    self.scroll_x, self.scroll_y,
                    cl, ct, cs.w, cs.h,
                    ch.dex_frame(), ch.dex_frame().is_some() as u8, ch.visibility()
                );
            }
            if self.clip_children && std::env::var_os("OVELO_NO_CLIP").is_none() {
                if dbg_flag("OVELO_CLIPDBG") {
                    eprintln!(
                        "[clipdbg] parent clip {},{} {s:?}",
                        self.view.left, self.view.top
                    );
                }
                c.save();
                c.clip_rect(Rect::new(self.view.left, self.view.top, s.w, s.h));
                c.translate(-self.scroll_x, -self.scroll_y);
                // cont.10542a: no self-bounds clip — AOSP clipChildren
                // constrains a child to the PARENT's bounds only, never
                // the child's own. The self clip killed every elevation
                // shadow in the system: the shadow mesh spills outside
                // the view rect by design (hwui draws it in the parent's
                // space), so intersecting with the child rect left
                // nothing. The ViewPager bleed the self clip papered
                // over is already constrained by the parent clip above.
                ch.draw(c);
                c.restore();
            } else {
                c.save();
                c.translate(-self.scroll_x, -self.scroll_y);
                ch.draw(c);
                c.restore();
            }
        }
    }
    fn invalidate(&mut self) {
        self.view.invalidate();
        for ch in &mut self.children {
            ch.invalidate();
        }
    }
    fn is_dirty(&self) -> bool {
        self.view.is_dirty() || self.children.iter().any(|c| c.is_dirty())
    }
    fn measured(&self) -> Size {
        self.view.measured
    }
    fn origin(&self) -> (i32, i32) {
        (self.view.left, self.view.top)
    }
    fn lp(&self) -> (Length, Length) {
        (self.view.lp_w, self.view.lp_h)
    }
    fn lp_weight(&self) -> f32 {
        self.view.lp_weight
    }
    fn lp_margins(&self) -> (i32, i32, i32, i32) {
        self.view.lp_margins
    }
    fn lp_gravity(&self) -> i32 {
        self.view.lp_gravity
    }
}

/// `TextView` — single-style text with optional background.
pub struct TextView {
    /// Underlying view params/state.
    pub view: View,
    /// Text content.
    pub text: String,
    /// Hint shown while text is empty.
    pub hint: String,
    /// Text color.
    pub color: Color,
    /// Font set shared with the root.
    pub fonts: Rc<FontSet>,
    /// Em size in px.
    pub text_size: f32,
    /// Bold typeface effective on this view (Typeface.BOLD /
    /// textStyle=bold) — rasterizes with bold faces when present.
    pub bold: bool,
    /// Numeric text weight (400/500/700) from sans-serif-medium /
    /// fontWeight resolution; 0 = derive from bold.
    pub text_weight: u16,
    /// Custom-font registry key carried by the view typeface
    /// (Typeface.createFromAsset/File/Resources); 0 = platform chain.
    pub font_key: u32,
    /// AOSP gravity flags (CENTER_HORIZONTAL=1, CENTER_VERTICAL=0x10,
    /// RIGHT/END=5, BOTTOM=0x50). 0 = top|start.
    pub gravity: i32,
    /// `android:maxLines` — draws at most this many wrapped lines.
    pub max_lines: Option<i32>,
    /// `android:ellipsize` mode: 1 start, 2 middle, 3/4 end.
    pub ellipsize: i32,
    /// `android:singleLine` transformation/horizontal-scroll behavior.
    pub single_line: bool,
    /// CompoundButton checked state; `Some` reserves and draws the
    /// button-box affordance even when the label is empty.
    pub checked: Option<bool>,
    /// RadioButton family — the affordance is a circle (ring + dot),
    /// not the square checkbox box.
    pub radio: bool,
    /// Legacy Switch family — track+thumb at the trailing edge instead
    /// of the leading button box.
    pub switch_widget: bool,
}

impl TextView {
    /// Wrap-content text view.
    pub fn new(text: impl Into<String>, text_size: f32, color: Color, fonts: Rc<FontSet>) -> Self {
        let mut v = Self {
            view: View::new(Length::WrapContent, Length::WrapContent, Size::default()),
            text: text.into(),
            hint: String::new(),
            color,
            fonts,
            text_size,
            bold: false,
            text_weight: 0,
            font_key: 0,
            gravity: 0,
            max_lines: None,
            ellipsize: 0,
            single_line: false,
            checked: None,
            radio: false,
            switch_widget: false,
        };
        v.view.desired = v.measure_text(None);
        v
    }

    /// `setText` — re-measure and invalidate.
    pub fn set_text(&mut self, text: impl Into<String>) {
        self.text = text.into();
        self.view.desired = self.measure_text(None);
        self.view.invalidate();
    }

    /// `setHint` — shown only while the editable text is empty.
    pub fn set_hint(&mut self, hint: impl Into<String>) {
        self.hint = hint.into();
        self.view.desired = self.measure_text(None);
        self.view.invalidate();
    }

    fn shown_text(&self) -> &str {
        if self.text.is_empty() {
            &self.hint
        } else {
            &self.text
        }
    }

    fn measure_text(&self, max_w: Option<i32>) -> Size {
        let single_line = self.single_line;
        let transformed = singleline_transformed(self.shown_text(), single_line || self.max_lines == Some(1));
        let shown = transformed.as_ref();
        let box_w = if self.checked.is_some() {
            28 + if shown.is_empty() { 0 } else { 8 }
        } else {
            0
        };
        let text_max_w = if single_line {
            None
        } else {
            max_w.map(|w| (w - box_w).max(0))
        };
        let t = ovelo_ui::layout(
            shown,
            TextStyle {
                size_px: self.text_size,
                bold: self.bold,
                weight: self.text_weight,
                font_key: self.font_key,
            },
            &self.fonts,
            text_max_w,
            false,
        );
        let (pl, pt, pr, pb) = self.view.padding;
        let line_h = t.ascent + t.descent;
        let text_h = match self.max_lines {
            Some(m) if m > 0 => t.height.min(line_h.saturating_mul(m)),
            _ => t.height,
        };
        Size {
            w: t.width + pl + pr + box_w,
            h: (text_h + pt + pb).max(if self.checked.is_some() { 28 } else { 0 }),
        }
    }
}

fn singleline_transformed(text: &str, single_line: bool) -> std::borrow::Cow<'_, str> {
    if single_line && (text.contains('\n') || text.contains('\r')) {
        std::borrow::Cow::Owned(
            text.chars()
                .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
                .collect(),
        )
    } else {
        std::borrow::Cow::Borrowed(text)
    }
}

fn ellipsized_singleline(text: &str, fonts: &FontSet, size: f32, bold: bool, avail: i32, mode: i32) -> String {
    let owned;
    let fonts = if bold {
        owned = fonts.for_bold(true);
        &owned
    } else {
        fonts
    };
    let advances = fonts.char_advances(text, size);
    let total: f32 = advances.iter().sum();
    if total <= avail as f32 {
        return text.to_string();
    }
    let ell_w = fonts.advance('\u{2026}', size);
    let budget = avail as f32 - ell_w;
    if budget <= 0.0 {
        return String::new();
    }
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let prefix_fit = |mut budget: f32| {
        let mut end = 0;
        for (i, (byte, _)) in chars.iter().enumerate() {
            let w = advances[i];
            if w > budget {
                break;
            }
            budget -= w;
            end = byte + chars[i].1.len_utf8();
        }
        end
    };
    let suffix_fit = |mut budget: f32| {
        let mut start = text.len();
        for (i, (byte, _)) in chars.iter().enumerate().rev() {
            let w = advances[i];
            if w > budget {
                break;
            }
            budget -= w;
            start = *byte;
        }
        start
    };
    match mode {
        1 => format!("\u{2026}{}", &text[suffix_fit(budget)..]),
        2 => {
            let end = prefix_fit(budget / 2.0);
            let prefix_w: f32 = fonts.char_advances(&text[..end], size).iter().sum();
            let start = suffix_fit(budget - prefix_w);
            format!("{}\u{2026}{}", &text[..end], &text[start..])
        }
        3 | 4 => format!("{}\u{2026}", &text[..prefix_fit(budget)]),
        _ => text.to_string(),
    }
}

impl Drawable for TextView {
    fn visibility(&self) -> i32 {
        self.view.visibility
    }
    fn dispatch_touch(&mut self, down: bool, x: i32, y: i32) -> bool {
        if down {
            press_hit(&mut self.view, x, y)
        } else {
            release_hit(&mut self.view, x, y)
        }
    }
    fn measure(&mut self, w: MeasureSpec, h: MeasureSpec) -> Size {
        let cap = match w {
            MeasureSpec::Exactly(s) | MeasureSpec::AtMost(s) => {
                Some(s - self.view.padding.0 - self.view.padding.2)
            }
            MeasureSpec::Unspecified => None,
        };
        let mut desired = self.measure_text(cap.map(|c| c.max(0)));
        // AOSP measurecontract for compound drawables: the desired
        // width is icon + drawable-padding + text, the height the
        // larger of the two. Without it the host fallback measure
        // sizes icon-and-label action items for the text alone, so
        // drawing the icon at the left edge either overlaps the first
        // glyph or pushes the text past the measured width (notes'
        // action items — fixing the draw-side offset without this
        // made labels wrap unreadably).
        if let Some((iw, ih, _)) = &self.view.image {
            if *iw > 0 && *ih > 0 {
                let (iw, ih) = (*iw as i32, *ih as i32);
                let icon_w = iw + 8;
                if self.shown_text().is_empty() {
                    desired.w = desired.w.max(iw);
                    desired.h = desired.h.max(ih);
                } else {
                    desired.w += icon_w;
                    desired.h = desired.h.max(ih);
                }
            }
        }
        self.view.desired = desired;
        if std::env::var_os("OVELO_IMGDRAW").is_some() {
            if let Ok(target) = std::env::var("OVELO_HMEAS") {
                if target.parse::<u32>().ok() == Some(self.view.dbgh) {
                    eprintln!("[hmeas] dbgh{} inst={:x} textlen={} ts={} desired={}x{} wspec={:?}", self.view.dbgh, self as *const _ as usize, self.shown_text().len(), self.text_size, desired.w, desired.h, w);
                }
            }
        }
        self.view.measure(w, h)
    }
    fn layout(&mut self, left: i32, top: i32) {
        self.view.layout(left, top)
    }
    fn draw(&mut self, c: &mut Canvas) {
        c.multiply_alpha(self.view.alpha);
        let s = self.view.measured;
        draw_view_background(c, &self.view);
        // Composition rule for the text lane: the host lanes (compound-
        // icon blit + gravity-positioned text) are layout-consistent —
        // they position from the live frame — while a dex capture may
        // have been recorded mid-measure at stale geometry. When the
        // host carries the content (text and/or image), replaying the
        // dex capture as well double-paints it at divergent positions
        // (notes' action items showed two overlapping generations).
        // The dex replay stays canonical only for content the host
        // cannot render: views with neither text nor image (custom
        // onDraw content — progress spinners, canvases).
        let host_has_text = !self.shown_text().is_empty();
        let host_has_content = host_has_text || self.view.image.is_some();
        let dex_ops = self.view.custom_ops.clone();
        // A dex capture with no Text ops cannot duplicate the label:
        // compound widgets (the material switch family) draw ONLY their
        // control through the dex canvas — the label is TextView
        // territory with no dex-side implementation in this runtime
        // (framework TextView is host-modeled; androidx reads mText/
        // mLayout dex fields nothing populates, cont.1587).
        let dex_ops_have_text = dex_ops.as_ref().is_some_and(|ops| {
            ops.iter()
                .any(|o| matches!(o, ovelo_dexrt::CanvasOp::Text { .. }))
        });
        let dex_drew_base = dex_ops.as_ref().is_some_and(|ops| !ops.is_empty()) && !host_has_content;
        // Composition carve-out: when the host's only offering is the
        // label text and the capture carries no text of its own, the
        // control rendering (track/thumb bitmaps) is dex-only content —
        // replay it AND keep the label rather than choosing either/or.
        // Captures that carry text keep the either/or suppression —
        // the notes double-generation regression guard.
        let compound_compose = dex_ops.as_ref().is_some_and(|ops| !ops.is_empty())
            && !dex_ops_have_text
            && host_has_text
            && self.view.image.is_none();
        let dex_drew = dex_drew_base || compound_compose;
        if dex_drew {
            if let Some(ops) = dex_ops {
                c.save_barrier();
                c.translate(self.view.left, self.view.top);
                replay_guest_ops(c, &ops);
                c.restore_barrier();
            }
        }
        let checked = if dex_drew { None } else { self.checked };
        if self.switch_widget {
            if let Some(checked) = checked {
                // Legacy android.widget.Switch affordance: a rounded
                // track at the trailing edge with the thumb sliding to
                // the on/off end — never the leading button box of the
                // checkbox family (gps_locker rendered the box because
                // the skeleton has no dex onDraw).
                let track_w = 40;
                let track_h = 14;
                let tx = self.view.left + s.w - self.view.padding.2 - track_w - 4;
                let ty = self.view.top + (s.h - track_h) / 2;
                let accent = Color::srgb(0x66, 0xbb, 0x6a);
                let grey = Color::srgb(0xaa, 0xaa, 0xaa);
                c.draw_round_rect(
                    Rect::new(tx, ty, track_w, track_h),
                    track_h / 2,
                    Paint::color(if checked { accent } else { grey }),
                );
                let thumb_d = 20;
                let thumb_x = if checked {
                    tx + track_w - thumb_d + 2
                } else {
                    tx - 2
                };
                let thumb_y = self.view.top + (s.h - thumb_d) / 2;
                c.draw_round_rect(
                    Rect::new(thumb_x, thumb_y, thumb_d, thumb_d),
                    thumb_d / 2,
                    Paint::color(if checked {
                        Color::srgb(0x43, 0xa0, 0x47)
                    } else {
                        Color::srgb(0xf5, 0xf5, 0xf5)
                    }),
                );
            }
        } else if let Some(checked) = checked {
            let box_sz = 20;
            let bx = self.view.left + self.view.padding.0 + 4;
            let by = self.view.top + (s.h - box_sz) / 2;
            if self.radio {
                // AOSP radio affordance: ring always; filled dot when checked.
                let ring = Paint::color(if checked {
                    Color::srgb(0x66, 0xbb, 0x6a)
                } else {
                    Color::srgb(0x88, 0x88, 0x88)
                });
                c.stroke_oval(Rect::new(bx, by, box_sz, box_sz), 2, ring);
                if checked {
                    let dot = Paint::color(Color::srgb(0x66, 0xbb, 0x6a));
                    let dsz = box_sz / 2;
                    let dx = bx + (box_sz - dsz) / 2;
                    let dy = by + (box_sz - dsz) / 2;
                    // radius half the size of the rect renders a circle
                    c.draw_round_rect(Rect::new(dx, dy, dsz, dsz), dsz / 2, dot);
                }
            } else if checked {
                let accent = Paint::color(Color::srgb(0x66, 0xbb, 0x6a));
                c.draw_round_rect(Rect::new(bx, by, box_sz, box_sz), 3, accent);
                let white = Paint::color(Color::srgb(0xff, 0xff, 0xff));
                c.draw_line(bx + 4, by + 10, bx + 8, by + 15, 2, white);
                c.draw_line(bx + 8, by + 15, bx + 16, by + 5, 2, white);
            } else {
                let border = Paint::color(Color::srgb(0xaa, 0xaa, 0xaa));
                c.draw_line(bx, by, bx + box_sz - 1, by, 2, border);
                c.draw_line(
                    bx,
                    by + box_sz - 1,
                    bx + box_sz - 1,
                    by + box_sz - 1,
                    2,
                    border,
                );
                c.draw_line(bx, by, bx, by + box_sz - 1, 2, border);
                c.draw_line(
                    bx + box_sz - 1,
                    by,
                    bx + box_sz - 1,
                    by + box_sz - 1,
                    2,
                    border,
                );
            }
        }
        // Compound-icon content (ActionMenuItemView, MaterialButton):
        // the image slot carries the icon extracted from the view's
        // compound drawables. AOSP draws it as a left compound drawable;
        // for icon-only action items the text is never displayed, so a
        // centered blit matches exactly — and when text IS present the
        // icon still belongs at the left edge before it (cont.1341:
        // the TextView draw lane never painted the image slot, so
        // toolbar action icons transferred but never appeared).
        // When the dex recording is non-empty the guest rendered itself —
        // icon, text and all — and the host copies underneath are pure
        // duplicates at divergent positions (notes' action items showed
        // two overlapping icon+text generations; suppressing the replay
        // left exactly the host copies, proving the split). The host
        // lanes are the fallback for views whose dex draw never runs.
        if !dex_drew {
        if let Some((iw, ih, px)) = &self.view.image {
            if *iw > 0 && *ih > 0 && s.w > 0 && s.h > 0 {
                // FIT_XY (1) stretches to the view regardless of aspect —
                // without the dedicated branch it fell into the
                // never-upscale path and rendered at intrinsic size
                // centered (vitoshadm's forest background, match_parent
                // FIT_XY, drew as a 320x480 inset inside its correct
                // 411x835 frame).
                let (dw, dh) = if self.view.scale_type == 1 {
                    (s.w, s.h)
                } else {
                    let raw = (s.w as f32 / *iw as f32).min(s.h as f32 / *ih as f32);
                    let fit = if matches!(self.view.scale_type, 2..=4) { raw } else { raw.min(1.0) };
                    ((*iw as f32 * fit) as i32, (*ih as f32 * fit) as i32)
                };
                let has_text = !self.shown_text().is_empty();
                let x = if has_text {
                    self.view.left + self.view.padding.0
                } else {
                    self.view.left + (s.w - dw) / 2
                };
                let y = self.view.top + (s.h - dh) / 2;
                if std::env::var_os("OVELO_IMGDRAW").is_some() {
                    static N9: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
                    if N9.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 3000 {
                        let cx = (*iw as usize / 2) + (*ih as usize / 2) * (*iw as usize);
                        let cpx = if px.len() >= (cx + 1) * 4 { px[cx * 4..cx * 4 + 4].to_vec() } else { vec![0, 0, 0, 0] };
                        let nzalpha = px.chunks(4).filter(|c| c.len() == 4 && c[3] > 0).count();
                        eprintln!("[imgdraw] tvblit at ({x},{y}) {dw}x{dh} src {iw}x{ih} measured={}x{} h{} text={:?} center={:02x?} nzalpha={} alpha={}", s.w, s.h, self.view.dbgh, self.shown_text(), cpx, nzalpha, self.view.alpha);
                    }
                }
                c.draw_image(x, y, dw.max(0) as usize, dh.max(0) as usize, *iw as usize, *ih as usize, px);
            }
        }
        }
        let single_line = self.single_line;
        let transformed = singleline_transformed(self.shown_text(), single_line || self.max_lines == Some(1));
        let shown = transformed.as_ref();
        // AOSP compound-drawable contract: the text starts after the
        // left compound icon plus the drawable padding. Safe now that
        // the measure side accounts for the icon width too.
        let icon_w = if !dex_drew && !shown.is_empty() {
            match &self.view.image {
                Some((iw, ih, _)) if *iw > 0 && *ih > 0 && s.w > 0 && s.h > 0 => {
                    let fit = ((s.w as f32 / *iw as f32).min(s.h as f32 / *ih as f32)).min(1.0);
                    (*iw as f32 * fit) as i32 + 8
                }
                _ => 0,
            }
        } else {
            0
        };
        // The affordance offset only applies when the host paints the
        // affordance itself — composing with a dex-drawn control the
        // control sits elsewhere (the switch track is end-aligned) and
        // the label starts at the text padding.
        let compound_w = if self.checked.is_some() && !shown.is_empty() && !dex_drew && !self.switch_widget {
            36
        } else {
            0
        } + icon_w;
        let avail = (s.w - self.view.padding.0 - self.view.padding.2 - compound_w).max(0);
        let owned;
        let shown = if single_line && self.ellipsize != 0 {
            owned =
                ellipsized_singleline(shown, &self.fonts, self.text_size, self.bold, avail, self.ellipsize);
            owned.as_str()
        } else {
            shown
        };
        let t = ovelo_ui::layout(
            shown,
            TextStyle {
                size_px: self.text_size,
                bold: self.bold,
                weight: self.text_weight,
                font_key: self.font_key,
            },
            &self.fonts,
            if single_line { None } else { Some(avail) },
            false,
        );
        if std::env::var_os("OVELO_WRAPDBG").is_some() && t.lines.len() > 1 && !shown.contains('\n') {
            eprintln!(
                "[wrapdbg] inst={:x} ts={} sw={} avail={} lines={} tw={} text={:?}",
                self as *const _ as usize,
                self.text_size,
                s.w,
                avail,
                t.lines.len(),
                t.width,
                &shown[..shown.len().min(28)]
            );
        }
        let lh = t.ascent + t.descent;
        // `maxLines` truncates to the first n wrapped lines (AOSP
        // ellipsizes the last one — hiding the overflow reads close
        // enough for labels).
        let lines: &[ovelo_ui::Line] = match self.max_lines {
            Some(m) if m > 0 => &t.lines[..t.lines.len().min(m as usize)],
            _ => &t.lines,
        };
        // Vertical gravity: 0x10 center, 0x50 bottom, else top.
        let text_h = lh * lines.len().max(1) as i32;
        let (pl, pt, pr, pb) = self.view.padding;
        let vy = match self.gravity & 0x70 {
            0x10 => self.view.top + pt + (s.h - pt - pb - text_h) / 2,
            0x50 => self.view.top + s.h - pb - text_h,
            _ => self.view.top + pt,
        };
        let mut baseline = vy + t.ascent;
        for line in if dex_drew && dex_ops_have_text { &[][..] } else { lines } {
            let seg = &shown[line.range.0..line.range.1];
            // Horizontal gravity: 1 center, 5 right/end, else left.
            // Centering happens in the text area after the compound
            // button affordance, not across it.
            let tx = match self.gravity & 0x7 {
                0x1 => {
                    self.view.left + pl + compound_w + (s.w - pl - pr - compound_w - line.width) / 2
                }
                0x5 => self.view.left + s.w - pr - line.width,
                _ => self.view.left + pl + compound_w,
            };
            if dbg_flag("OVELO_POSDBG") && !shown.is_empty() {
                eprintln!(
                    "[posdbg] text {:?} view {},{} {:?} grav={:x} lines={} sl={} ml={:?} draw at {},{} size {} color={:08x} h{} pad={:?} avail={}",
                    shown,
                    self.view.left,
                    self.view.top,
                    s,
                    self.gravity,
                    lines.len(),
                    single_line,
                    self.max_lines,
                    tx,
                    baseline,
                    self.text_size,
                    {
                        let (r, g, b, a) = self.color.straight();
                        ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | b as u32
                    },
                    self.view.dbgh,
                    self.view.padding,
                    avail
                );
            }
            c.draw_text(
                seg,
                tx,
                baseline,
                Paint {
                    color: self.color,
                    text_size: self.text_size,
                    bold: self.bold,
                    weight: self.text_weight,
                    clear: false,
                    dst_out: false,
                    font_key: self.font_key,
                },
            );
            baseline += lh;
        }
    }
    fn invalidate(&mut self) {
        self.view.invalidate()
    }
    fn is_dirty(&self) -> bool {
        self.view.is_dirty()
    }
    fn measured(&self) -> Size {
        self.view.measured
    }
    fn origin(&self) -> (i32, i32) {
        (self.view.left, self.view.top)
    }
    fn lp(&self) -> (Length, Length) {
        (self.view.lp_w, self.view.lp_h)
    }
    fn lp_weight(&self) -> f32 {
        self.view.lp_weight
    }
    fn lp_margins(&self) -> (i32, i32, i32, i32) {
        self.view.lp_margins
    }
    fn lp_gravity(&self) -> i32 {
        self.view.lp_gravity
    }
}

/// `Button` — TextView with a rounded background and padding.
pub struct Button {
    /// The text view it delegates to.
    pub tv: TextView,
    /// Background corner radius px.
    pub radius: i32,
    /// Background fill.
    pub bg: Color,
    /// ImageButton-classed: no-bg fallback is transparent, not the
    /// legacy gray text-button chrome — Android's image-button default
    /// is the selectable-item ripple, invisible at rest.
    pub image_button: bool,
    /// `setOnClickListener` — fired on tap inside the rect.
    pub on_click: Option<Box<dyn FnMut()>>,
}

impl Button {
    /// Wrap-content button.
    pub fn new(text: impl Into<String>, text_size: f32, color: Color, fonts: Rc<FontSet>) -> Self {
        let mut b = Self {
            tv: TextView::new(text, text_size, color, fonts),
            radius: 4,
            bg: Color::srgb(0xDD, 0xDD, 0xDD),
            image_button: false,
            on_click: None,
        };
        b.tv.view.padding = (12, 12, 12, 12);
        b.tv.view.desired = b.tv.measure_text(None);
        b
    }
}

impl Drawable for Button {
    fn visibility(&self) -> i32 {
        self.tv.view.visibility
    }
    fn dispatch_touch(&mut self, down: bool, x: i32, y: i32) -> bool {
        if down {
            if inside(&self.tv.view, x, y)
                && (self.tv.view.on_click.is_some() || self.on_click.is_some())
            {
                self.tv.view.pressed = true;
                return true;
            }
            false
        } else {
            if !self.tv.view.pressed {
                return false;
            }
            self.tv.view.pressed = false;
            if inside(&self.tv.view, x, y) {
                if let Some(f) = &mut self.tv.view.on_click {
                    f();
                } else if let Some(f) = &mut self.on_click {
                    f();
                }
                self.tv.invalidate();
            }
            true
        }
    }
    fn measure(&mut self, w: MeasureSpec, h: MeasureSpec) -> Size {
        let mut s = self.tv.measure(w, h);
        if matches!(w, MeasureSpec::Unspecified) {
            s.w = s.w.max(88);
        }
        if matches!(h, MeasureSpec::Unspecified) {
            s.h = s.h.max(48);
        }
        self.tv.view.measured = s;
        s
    }
    fn layout(&mut self, left: i32, top: i32) {
        self.tv.layout(left, top)
    }
    fn draw(&mut self, c: &mut Canvas) {
        if std::env::var_os("OVELO_IMGDRAW").is_some() {
            static N3: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            if N3.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 80 {
                eprintln!("[imgdraw] btn-draw enter measured={}x{} image={} vis={}", self.tv.view.measured.w, self.tv.view.measured.h, self.tv.view.image.is_some(), self.tv.view.visibility);
            }
        }
        c.multiply_alpha(self.tv.view.alpha);
        let s = self.tv.view.measured;
        // An image-carrying button (ImageButton/AppCompatImageButton)
        // falls back to a transparent face, not the legacy gray button
        // chrome: Android's image-button default background is the
        // selectable-item ripple, invisible at rest. The gray face is
        // only the legacy text-button default.
        let face = self.tv.view.background.unwrap_or_else(|| {
            // Icon buttons carry no label: a textless button (the
            // overflow menu button, nav icons) is transparent at rest
            // in every Android theme — the gray face is the legacy
            // labeled-button default only.
            if self.image_button || self.tv.view.image.is_some() || self.tv.text.is_empty() {
                Color::from_srgb8(0, 0, 0, 0)
            } else {
                self.bg
            }
        });
        let face = if self.tv.view.bg_specified {
            // The dex side owns this background — a ripple, selector or
            // themed reference — even when it resolves to no host color.
            // Such faces are transparent at rest by contract; painting
            // the legacy gray chrome over them inverts the themed ink
            // contrast (calculator pad, cont.5502).
            Color::from_srgb8(0, 0, 0, 0)
        } else {
            face
        };
        // `<inset>` background margins shrink the face inside the view
        // bounds — the legacy material button's rounded rect must not
        // overpaint the shadow margin (cont.10541l).
        let (il, it, ir, ib) = self.tv.view.bg_insets;
        let face_rect = Rect::new(self.tv.view.left + il, self.tv.view.top + it, s.w - il - ir, s.h - it - ib);
        if self.tv.view.elevation > 0.0 {
            c.draw_elevation_shadow_round_rect(face_rect, self.radius, self.tv.view.elevation);
        }
        c.draw_round_rect(
            face_rect,
            self.radius,
            Paint::color(face),
        );
        // An ImageView-style src (FAB icon, ImageButton) draws centered
        // inside the bounds, fit-center scaled down when larger. Only for
        // icon-only buttons: when a label exists the TextView compound lane
        // owns the icon (left edge, text after it) and a centered copy here
        // double-paints it (the ExtendedFAB "++" artifact, cont.6590).
        if self.tv.text.is_empty() {
        if let Some((iw, ih, px)) = &self.tv.view.image {
            if std::env::var_os("OVELO_BTNDRAW").is_some() {
                eprintln!("[btndraw] img {iw}x{ih} measured={}x{} at {},{} alpha={}", s.w, s.h, self.tv.view.left, self.tv.view.top, self.tv.view.alpha);
            }
            let fit = ((s.w as f32 / *iw as f32).min(s.h as f32 / *ih as f32)).min(1.0);
            let (dw, dh) = ((*iw as f32 * fit) as i32, (*ih as f32 * fit) as i32);
            let x = self.tv.view.left + (s.w - dw) / 2;
            let y = self.tv.view.top + (s.h - dh) / 2;
            c.draw_image(
                x,
                y,
                dw.max(0) as usize,
                dh.max(0) as usize,
                *iw as usize,
                *ih as usize,
                px,
            );
        }
        }
        // The label draws inside the bg; skip tv's own background pass.
        // Button already applied the Android view alpha above: TextView is
        // an implementation detail here, not a child View, so suppress its
        // own multiplication while the canvas multiplier is active.
        let keep = self.tv.view.background.take();
        let keep_alpha = self.tv.view.alpha;
        self.tv.view.alpha = 1.0;
        self.tv.draw(c);
        self.tv.view.alpha = keep_alpha;
        self.tv.view.background = keep;
    }
    fn invalidate(&mut self) {
        self.tv.invalidate()
    }
    fn is_dirty(&self) -> bool {
        self.tv.is_dirty()
    }
    fn measured(&self) -> Size {
        self.tv.measured()
    }
    fn origin(&self) -> (i32, i32) {
        self.tv.origin()
    }
    fn lp(&self) -> (Length, Length) {
        self.tv.lp()
    }
    fn lp_weight(&self) -> f32 {
        self.tv.lp_weight()
    }
    fn lp_margins(&self) -> (i32, i32, i32, i32) {
        self.tv.lp_margins()
    }
    fn lp_gravity(&self) -> i32 {
        self.tv.lp_gravity()
    }
}

/// Flatten absolute path commands into polylines, one per contour.
/// Cubics use enough subdivisions for icon-sized curves; fill mode
/// implicitly closes open contours during scan conversion.
fn flatten_path(cmds: &[ovelo_dexrt::PathCmd]) -> Vec<Vec<f32>> {
    use ovelo_dexrt::PathCmd as P;
    let mut out = Vec::new();
    let mut pts: Vec<f32> = Vec::new();
    let mut cur = (0.0f32, 0.0f32);
    let mut start = cur;
    let mut open = false;
    fn finish(out: &mut Vec<Vec<f32>>, pts: &mut Vec<f32>, open: &mut bool) {
        if pts.len() >= 4 {
            out.push(std::mem::take(pts));
        } else {
            pts.clear();
        }
        *open = false;
    }
    for cmd in cmds {
        match *cmd {
            P::MoveTo { x, y } => {
                finish(&mut out, &mut pts, &mut open);
                cur = (x, y);
                start = cur;
                pts.extend_from_slice(&[x, y]);
                open = true;
            }
            P::LineTo { x, y } => {
                if !open {
                    pts.extend_from_slice(&[cur.0, cur.1]);
                    start = cur;
                    open = true;
                }
                pts.extend_from_slice(&[x, y]);
                cur = (x, y);
            }
            P::QuadTo { cx, cy, x, y } => {
                if !open {
                    pts.extend_from_slice(&[cur.0, cur.1]);
                    start = cur;
                    open = true;
                }
                let (x0, y0) = cur;
                for i in 1..=12 {
                    let t = i as f32 / 12.0;
                    let u = 1.0 - t;
                    pts.extend_from_slice(&[
                        u * u * x0 + 2.0 * u * t * cx + t * t * x,
                        u * u * y0 + 2.0 * u * t * cy + t * t * y,
                    ]);
                }
                cur = (x, y);
            }
            P::CubicTo {
                cx1,
                cy1,
                cx2,
                cy2,
                x,
                y,
            } => {
                if !open {
                    pts.extend_from_slice(&[cur.0, cur.1]);
                    start = cur;
                    open = true;
                }
                let (x0, y0) = cur;
                for i in 1..=16 {
                    let t = i as f32 / 16.0;
                    let u = 1.0 - t;
                    pts.extend_from_slice(&[
                        u * u * u * x0
                            + 3.0 * u * u * t * cx1
                            + 3.0 * u * t * t * cx2
                            + t * t * t * x,
                        u * u * u * y0
                            + 3.0 * u * u * t * cy1
                            + 3.0 * u * t * t * cy2
                            + t * t * t * y,
                    ]);
                }
                cur = (x, y);
            }
            P::Close => {
                if open && cur != start {
                    pts.extend_from_slice(&[start.0, start.1]);
                    cur = start;
                }
                finish(&mut out, &mut pts, &mut open);
            }
        }
    }
    finish(&mut out, &mut pts, &mut open);
    out
}

fn affine_mul(l: [f32; 6], r: [f32; 6]) -> [f32; 6] {
    [
        l[0] * r[0] + l[1] * r[3],
        l[0] * r[1] + l[1] * r[4],
        l[0] * r[2] + l[1] * r[5] + l[2],
        l[3] * r[0] + l[4] * r[3],
        l[3] * r[1] + l[4] * r[4],
        l[3] * r[2] + l[4] * r[5] + l[5],
    ]
}

fn affine_pt(m: [f32; 6], x: f32, y: f32) -> (f32, f32) {
    (m[0] * x + m[1] * y + m[2], m[3] * x + m[4] * y + m[5])
}

/// Inverse of the 2x3 affine — device → user space for shader
/// evaluation. A degenerate (zero-determinant) matrix inverts to the
/// identity: shader fills then evaluate in device space, which is
/// wrong-but-visible rather than nothing.
fn affine_inv(m: [f32; 6]) -> [f32; 6] {
    let det = m[0] * m[4] - m[1] * m[3];
    if det.abs() < 1e-9 {
        return [1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    }
    let ia = m[4] / det;
    let ib = -m[1] / det;
    let ic = -m[3] / det;
    let id = m[0] / det;
    [
        ia,
        ib,
        -(ia * m[2] + ib * m[5]),
        ic,
        id,
        -(ic * m[2] + id * m[5]),
    ]
}

fn affine_scale(m: [f32; 6]) -> f32 {
    (((m[0] * m[0] + m[3] * m[3]).sqrt() + (m[1] * m[1] + m[4] * m[4]).sqrt()) / 2.0).max(0.0001)
}

fn affine_rect(m: [f32; 6], l: f32, t: f32, r: f32, b: f32) -> (f32, f32, f32, f32) {
    let pts = [
        affine_pt(m, l, t),
        affine_pt(m, r, t),
        affine_pt(m, r, b),
        affine_pt(m, l, b),
    ];
    (
        pts.iter().map(|p| p.0).fold(f32::INFINITY, f32::min),
        pts.iter().map(|p| p.1).fold(f32::INFINITY, f32::min),
        pts.iter().map(|p| p.0).fold(f32::NEG_INFINITY, f32::max),
        pts.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max),
    )
}

/// Replay a guest `onDraw` recording: each [`ovelo_dexrt::CanvasOp`]
/// maps onto the `Canvas` subset (already translated to the view's
/// absolute origin by the caller). Stroke-styled shapes approximate
/// as outlines via `draw_line`; `drawText` honors LEFT/CENTER/RIGHT
/// alignment using the shared font metrics.
fn replay_guest_ops(c: &mut Canvas, ops: &[ovelo_dexrt::CanvasOp]) {
    use ovelo_dexrt::CanvasOp as O;
    let paint = |p: &ovelo_dexrt::PaintState| {
        let argb = p.draw_argb();
        Paint {
            color: Color::from_srgb8(
                (argb >> 16) as u8,
                (argb >> 8) as u8,
                argb as u8,
                (argb >> 24) as u8,
            ),
            text_size: p.text_size.max(1.0),
            clear: p.blend_mode == 1,
            dst_out: p.blend_mode == 3,
            // A dex fake-bold request is satisfied by the real bold
            // face when the set carries one (Minikin prefers the
            // matching weight face over synthesized emboldening too).
            bold: p.fake_bold,
            weight: p.weight,
            font_key: p.font_key,
        }
    };
    let stroke_or_fill = |c: &mut Canvas, r: Rect, p: &ovelo_dexrt::PaintState, rad: i32| {
        let col = paint(p);
        if p.style == 1 {
            if rad > 0 {
                // Rounded stroke — the pill/rounded-outline shapes compose
                // Material uses for outlined buttons and text fields.
                c.stroke_round_rect(r, rad, (p.stroke_w.max(1.0)) as i32, col);
            } else {
                // STROKE — outline via edge lines at the stroke width.
                let w = (p.stroke_w.max(1.0)) as i32;
                c.draw_line(r.x, r.y, r.x1, r.y, w, col);
                c.draw_line(r.x1, r.y, r.x1, r.y1, w, col);
                c.draw_line(r.x1, r.y1, r.x, r.y1, w, col);
                c.draw_line(r.x, r.y1, r.x, r.y, w, col);
            }
        } else if rad > 0 {
            c.draw_round_rect(r, rad, col);
        } else {
            c.draw_rect(r, col);
        }
    };
    let mut mat = [1.0f32, 0.0, 0.0, 0.0, 1.0, 0.0];
    let mut mats: Vec<[f32; 6]> = Vec::new();
    let paintdbg = std::env::var_os("OVELO_PAINTDBG").is_some();
    let replayfull = std::env::var_os("OVELO_REPLAYFULL").is_some();
    for (opidx, op) in ops.iter().enumerate() {
        if paintdbg && opidx < 3 {
            eprintln!("[replaydbg] op {:?}", op);
        }
        if replayfull {
            let desc = match op {
                O::Translate { dx, dy } => format!("Translate {dx},{dy}"),
                O::Matrix { m } => format!("Matrix {:?}", m),
                O::Save => "Save".to_string(),
                O::Restore => "Restore".to_string(),
                O::ClipRect { l, t, r, b } | O::ClipPathBBox { l, t, r, b } => {
                    let (al, at, ar, ab) = affine_rect(mat, *l, *t, *r, *b);
                    format!("Clip ({l:.0},{t:.0},{r:.0},{b:.0}) -> dev ({al:.0},{at:.0},{ar:.0},{ab:.0})")
                }
                O::Text { text, x, y, .. } => {
                    let (ax, ay) = affine_pt(mat, *x, *y);
                    format!("Text '{text}' raw({x:.0},{y:.0}) dev({ax:.0},{ay:.0})")
                }
                O::RoundRect { l, t, r, b, rx, paint, .. } => {
                    let (al, at, ar, ab) = affine_rect(mat, *l, *t, *r, *b);
                    format!("RoundRect raw({l:.0},{t:.0},{r:.0},{b:.0}) dev({al:.0},{at:.0},{ar:.0},{ab:.0}) rx{rx:.0} argb{} style{} sw{} bm{}", paint.argb, paint.style, paint.stroke_w, paint.blend_mode)
                }
                O::Rect { l, t, r, b, paint } => {
                    let (al, at, ar, ab) = affine_rect(mat, *l, *t, *r, *b);
                    format!("Rect raw({l:.0},{t:.0},{r:.0},{b:.0}) dev({al:.0},{at:.0},{ar:.0},{ab:.0}) argb{} style{} bm{}", paint.argb, paint.style, paint.blend_mode)
                }
                O::Line { x0, y0, x1, y1, paint } => {
                    let (ax0, ay0) = affine_pt(mat, *x0, *y0);
                    let (ax1, ay1) = affine_pt(mat, *x1, *y1);
                    format!("Line dev({ax0:.0},{ay0:.0})->({ax1:.0},{ay1:.0}) argb{} sw{} bm{}", paint.argb, paint.stroke_w, paint.blend_mode)
                }
                other => format!("{:?}", other).chars().take(150).collect(),
            };
            eprintln!("[replayfull] #{opidx} {desc}");
        }
        match op {
            O::Save => {
                mats.push(mat);
                c.save()
            }
            O::Restore => {
                if let Some(m) = mats.pop() {
                    mat = m;
                }
                c.restore()
            }
            O::Translate { dx, dy } => {
                mat = affine_mul(mat, [1.0, 0.0, *dx, 0.0, 1.0, *dy]);
            }
            O::Matrix { m } => {
                mat = affine_mul(mat, *m);
            }
            O::ClipRect { l, t, r, b } | O::ClipPathBBox { l, t, r, b } => {
                let (l, t, r, b) = affine_rect(mat, *l, *t, *r, *b);
                c.clip_rect(Rect::new(
                    l as i32,
                    t as i32,
                    (r - l).max(0.0) as i32,
                    (b - t).max(0.0) as i32,
                ))
            }
            O::Color {
                argb,
                clear,
                replace,
                // SRC_IN masking is a bitmap-generation idiom — the mask
                // is already applied where the bitmap is composed; on the
                // screen canvas the plain draw is the closest approximation.
                src_in: _,
            } => {
                let color = Color::from_srgb8(
                    (argb >> 16) as u8,
                    (argb >> 8) as u8,
                    *argb as u8,
                    (argb >> 24) as u8,
                );
                if *clear {
                    c.clear_color();
                } else if *replace {
                    c.replace_color(color);
                } else {
                    c.draw_color(color);
                }
            }
            O::Rect {
                l,
                t,
                r,
                b,
                paint: p,
            } => {
                let (l, t, r, b) = affine_rect(mat, *l, *t, *r, *b);
                let r = Rect::new(l as i32, t as i32, (r - l) as i32, (b - t) as i32);
                stroke_or_fill(c, r, p, 0);
            }
            O::RoundRect {
                l,
                t,
                r,
                b,
                rx,
                ry,
                paint: p,
            } => {
                let (l, t, r, b) = affine_rect(mat, *l, *t, *r, *b);
                let sc = affine_scale(mat);
                let r = Rect::new(l as i32, t as i32, (r - l) as i32, (b - t) as i32);
                stroke_or_fill(c, r, p, (rx.max(*ry) * sc) as i32);
            }
            O::Oval {
                l,
                t,
                r,
                b,
                paint: p,
            } => {
                let (l, t, r, b) = affine_rect(mat, *l, *t, *r, *b);
                let r = Rect::new(l as i32, t as i32, (r - l) as i32, (b - t) as i32);
                if p.style == 1 {
                    // STROKE — a real ring, not a rect outline.
                    c.stroke_oval(r, p.stroke_w.max(1.0) as i32, paint(p));
                } else {
                    let rad = (r.x1 - r.x).min(r.y1 - r.y) / 2;
                    stroke_or_fill(c, r, p, rad);
                }
            }
            O::Circle {
                cx,
                cy,
                r,
                paint: p,
            } => {
                let sc = affine_scale(mat);
                let (cx, cy) = affine_pt(mat, *cx, *cy);
                let rr = *r * sc;
                let rect = Rect::new(
                    (cx - rr) as i32,
                    (cy - rr) as i32,
                    (rr * 2.0) as i32,
                    (rr * 2.0) as i32,
                );
                if p.style == 1 {
                    c.stroke_oval(rect, p.stroke_w.max(1.0) as i32, paint(p));
                } else {
                    stroke_or_fill(c, rect, p, *r as i32);
                }
            }
            O::Path {
                cmds,
                fill_type,
                paint: p,
            } => {
                let mut contours = flatten_path(cmds);
                if mat != [1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
                    for pts in &mut contours {
                        for xy in pts.as_chunks_mut::<2>().0 {
                            let (x, y) = affine_pt(mat, xy[0], xy[1]);
                            xy[0] = x;
                            xy[1] = y;
                        }
                    }
                }
                let col = paint(p);
                if p.style != 1 {
                    if let Some(g) = p.gradient {
                        // Shader fill: evaluate the gradient per device
                        // pixel, mapping back into shader user space
                        // through the inverse of the replay affine — the
                        // dexrt scanline lane already does this for
                        // bitmap canvases; the guest surface replay
                        // filled flat black without it (randomix
                        // BlobBackgroundView silhouette, z151).
                        let inv = affine_inv(mat);
                        let paint_a = ((p.draw_argb() as u32) >> 24) as f32 / 255.0;
                        c.fill_polys_f32_shaded(&contours, fill_type % 2 == 1, *fill_type >= 2, move |px, y| {
                            let (ux, uy) = affine_pt(inv, px as f32 + 0.5, y as f32 + 0.5);
                            let t = if g.kind == 2 {
                                let dx = ux - g.geo[0];
                                let dy = uy - g.geo[1];
                                let r = g.geo[2];
                                if r > 0.0 { (dx * dx + dy * dy).sqrt() / r } else { 1.0 }
                            } else {
                                let dx = g.geo[2] - g.geo[0];
                                let dy = g.geo[3] - g.geo[1];
                                let len2 = dx * dx + dy * dy;
                                if len2 > 0.0 {
                                    ((ux - g.geo[0]) * dx + (uy - g.geo[1]) * dy) / len2
                                } else {
                                    1.0
                                }
                            };
                            let base = g.color_at(t) as u32;
                            let a = (((base >> 24) & 0xff) as f32 * paint_a).round() as u8;
                            Color::from_srgb8(
                                ((base >> 16) & 0xff) as u8,
                                ((base >> 8) & 0xff) as u8,
                                (base & 0xff) as u8,
                                a,
                            )
                        });
                    } else {
                        c.fill_polys_f32(&contours, fill_type % 2 == 1, *fill_type >= 2, col);
                    }
                }
                if p.style != 0 {
                    let w = p.stroke_w.max(1.0) as i32;
                    for pts in &contours {
                        for xy in pts.chunks(2).zip(pts.chunks(2).skip(1)) {
                            c.draw_line(
                                xy.0[0] as i32,
                                xy.0[1] as i32,
                                xy.1[0] as i32,
                                xy.1[1] as i32,
                                w,
                                col,
                            );
                        }
                    }
                }
            }
            O::FillPoly { pts, argb } => {
                let ip: Vec<i32> = pts
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .flat_map(|xy| {
                        let (x, y) = affine_pt(mat, xy[0], xy[1]);
                        [x as i32, y as i32]
                    })
                    .collect();
                c.fill_poly(
                    &ip,
                    Paint {
                        color: Color::from_srgb8(
                            (argb >> 16) as u8,
                            (argb >> 8) as u8,
                            *argb as u8,
                            (argb >> 24) as u8,
                        ),
                        text_size: 12.0,
                        clear: false,
                        dst_out: false,
                        bold: false,
                        weight: 0,
                        font_key: 0,
                    },
                );
            }
            O::Line {
                x0,
                y0,
                x1,
                y1,
                paint: p,
            } => {
                let (x0, y0) = affine_pt(mat, *x0, *y0);
                let (x1, y1) = affine_pt(mat, *x1, *y1);
                c.draw_line(
                    x0 as i32,
                    y0 as i32,
                    x1 as i32,
                    y1 as i32,
                    (p.stroke_w.max(1.0) * affine_scale(mat)) as i32,
                    paint(p),
                );
            }
            O::Text {
                text,
                x,
                y,
                paint: p,
            } => {
                let sc = affine_scale(mat);
                // Rotation/mirror/shear detection: an axis-aligned scale
                // has zero off-diagonal terms; anything else needs the
                // affine text path or glyphs render upright (the wrong
                // orientation for rotated canvases — chess-clock style).
                let rotated = mat[1].abs() > 0.001 * sc || mat[3].abs() > 0.001 * sc;
                let mut tp = paint(p);
                if rotated {
                    tp.text_size *= sc;
                    let mut px = *x;
                    if p.align == 1 {
                        px -= c.measure(text, tp.text_size.max(1.0)) / sc / 2.0;
                    } else if p.align == 2 {
                        px -= c.measure(text, tp.text_size.max(1.0)) / sc;
                    }
                    let norm = [
                        mat[0] / sc,
                        mat[1] / sc,
                        mat[2],
                        mat[3] / sc,
                        mat[4] / sc,
                        mat[5],
                    ];
                    c.draw_text_affine(text, px as i32, *y as i32, tp, norm);
                } else {
                    let mut px = *x;
                    if p.align == 1 {
                        px -= c.measure(text, p.text_size.max(1.0)) / 2.0;
                    } else if p.align == 2 {
                        px -= c.measure(text, p.text_size.max(1.0));
                    }
                    let (px, py) = affine_pt(mat, px, *y);
                    tp.text_size *= sc;
                    c.draw_text(text, px as i32, py as i32, tp);
                }
            }
            O::Bitmap {
                x,
                y,
                w,
                h,
                src_w,
                src_h,
                rgba,
                paint: p,
            } => {
                let (dw, dh) = if *w == 0 || *h == 0 {
                    (*src_w as usize, *src_h as usize)
                } else {
                    (*w as usize, *h as usize)
                };
                // Compose vector drawables are cached as alpha-mask
                // bitmaps and recolored by a SRC_IN color filter when
                // the mask is drawn. Model that filter by recoloring
                // the source copy before host blitting.
                let tinted = p.tint_argb.map(|tint| {
                    let tr = ((tint >> 16) & 0xff) as u32;
                    let tg = ((tint >> 8) & 0xff) as u32;
                    let tb = (tint & 0xff) as u32;
                    let ta = ((tint >> 24) & 0xff) as u32;
                    let mut out = rgba.as_ref().clone();
                    for px in out.as_chunks_mut::<4>().0 {
                        let sa = px[3] as u32;
                        px[0] = tr as u8;
                        px[1] = tg as u8;
                        px[2] = tb as u8;
                        px[3] = (ta * sa / 255) as u8;
                    }
                    out
                });
                let pixels: &[u8] = tinted.as_deref().unwrap_or(rgba.as_ref());
                if dw > 0 && dh > 0 && !pixels.is_empty() {
                    let sc0 = affine_scale(mat);
                    let rotated = mat[1].abs() > 0.001 * sc0 || mat[3].abs() > 0.001 * sc0;
                    if rotated {
                        // Rotation/mirror/shear — the inverse-mapped
                        // affine blit carries the full matrix including
                        // scale, so local coordinates pass through
                        // untransformed.
                        c.draw_image_affine(
                            *x,
                            *y,
                            dw as f32,
                            dh as f32,
                            *src_w as usize,
                            *src_h as usize,
                            pixels,
                            mat,
                        );
                    } else {
                    let (x, y) = affine_pt(mat, *x, *y);
                    let sc = affine_scale(mat);
                    if std::env::var_os("OVELO_STRETCHDBG").is_some()
                        && *src_w <= 48
                        && *src_w > 0
                        && ((dw as f32) * sc) as usize > *src_w as usize * 4
                    {
                        eprintln!(
                            "[stretchreplay] op x={x} y={y} w={w} h={h} src={src_w}x{src_h} affine_sc={sc} final={}x{}",
                            ((dw as f32) * sc) as i32,
                            ((dh as f32) * sc) as i32,
                        );
                    }
                    c.draw_image(
                        x as i32,
                        y as i32,
                        ((dw as f32) * sc).max(1.0) as usize,
                        ((dh as f32) * sc).max(1.0) as usize,
                        *src_w as usize,
                        *src_h as usize,
                        pixels,
                    );
                    }
                }
            }
            // References are flattened inside the runtime before ops
            // reach the framework — nothing to replay here.
            O::Nested { .. } => {}
        }
    }
}

/// Cached env flag — per-frame checks must not hit getenv.
fn dbg_flag(name: &'static str) -> bool {
    static CACHE: std::sync::OnceLock<
        std::sync::RwLock<std::collections::HashMap<&'static str, bool>>,
    > = std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(|| std::sync::RwLock::new(std::collections::HashMap::new()));
    if let Some(v) = cache.read().unwrap().get(name) {
        return *v;
    }
    let v = std::env::var_os(name).is_some();
    cache.write().unwrap().insert(name, v);
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use ovelo_dexrt::{CanvasOp, PaintState, PathCmd};
    use ovelo_ui::surface::Surface;

    #[test]
    fn guest_path_replay_applies_translate_then_scale() {
        let mut surf = Surface::new(100, 100).unwrap();
        let fonts = ovelo_ui::font::FontSet::new();
        let paint = PaintState {
            argb: -1,
            tint_argb: None,
            text_size: 10.0,
            text_scale_x: 1.0,
            align: 0,
            style: 0,
            stroke_w: 1.0,
            fake_bold: false,
            blend_mode: 0,
            bitmap_shader: None,
            gradient: None,
            font_key: 0, weight: 0,
        };
        let ops = vec![
            CanvasOp::Save,
            CanvasOp::Translate { dx: 10.0, dy: 50.0 },
            CanvasOp::Matrix {
                m: [0.5, 0.0, 0.0, 0.0, 0.5, 0.0],
            },
            CanvasOp::Path {
                cmds: vec![
                    PathCmd::MoveTo { x: 0.0, y: -40.0 },
                    PathCmd::LineTo { x: 20.0, y: -40.0 },
                    PathCmd::LineTo { x: 20.0, y: 0.0 },
                    PathCmd::LineTo { x: 0.0, y: 0.0 },
                    PathCmd::Close,
                ],
                fill_type: 0,
                paint,
            },
            CanvasOp::Restore,
        ];
        {
            let mut c = Canvas::new(&mut surf, &fonts);
            replay_guest_ops(&mut c, &ops);
        }
        assert_eq!(surf.pixel(15, 40).a, 255);
    }

    #[test]
    fn path_fill_uses_geometry_not_bounds() {
        // cont.1061 regression pin: a triangle path filled through the
        // replay lane must leave the opposite corner transparent — if
        // the fill degenerates to a bounds box (the CTL silhouette-box
        // artifact), the corner pixel is opaque and this test fails.
        let mut surf = Surface::new(64, 64).unwrap();
        let fonts = ovelo_ui::font::FontSet::new();
        let paint = PaintState {
            argb: 0xffff0000u32 as i32,
            tint_argb: None,
            text_size: 16.0,
            text_scale_x: 1.0,
            align: 0,
            style: 0,
            stroke_w: 1.0,
            fake_bold: false,
            blend_mode: 0,
            bitmap_shader: None,
            gradient: None,
            font_key: 0, weight: 0,
        };
        let ops = vec![
            CanvasOp::Path {
                cmds: vec![
                    PathCmd::MoveTo { x: 4.0, y: 4.0 },
                    PathCmd::LineTo { x: 60.0, y: 4.0 },
                    PathCmd::LineTo { x: 4.0, y: 60.0 },
                    PathCmd::Close,
                ],
                fill_type: 0,
                paint,
            },
        ];
        {
            let mut c = Canvas::new(&mut surf, &fonts);
            replay_guest_ops(&mut c, &ops);
        }
        assert_eq!(surf.pixel(10, 10).a, 255, "inside triangle must fill");
        assert_eq!(surf.pixel(56, 56).a, 0,
            "opposite corner must stay transparent — a bounds-fill box fills it");
    }

    #[test]
    fn image_button_falls_back_to_transparent_face_not_gray() {
        // Regression for the KeePassDX gray slabs: an ImageButton whose
        // dex background is a transparent-at-rest ripple captures no
        // background color; the draw must NOT fall back to the legacy
        // gray text-button chrome — Android's image-button default is
        // the selectable-item ripple, invisible at rest.
        let fonts = Rc::new(ovelo_ui::font::FontSet::new());
        let mut b = Button::new("", 16.0, Color::srgb(0x20, 0x20, 0x20), fonts);
        b.tv.view.image = Some((8, 8, Rc::new(vec![0u8; 8 * 8 * 4])));
        b.tv.view.measured = Size { w: 48, h: 48 };
        b.tv.view.layout(0, 0);
        let mut surf = Surface::new(64, 64).unwrap();
        {
            // White surface underneath: any gray face would read as
            // gray; a transparent face leaves the white untouched.
            let fs = ovelo_ui::font::FontSet::new();
            let mut c = Canvas::new(&mut surf, &fs);
            b.draw(&mut c);
        }
        let (r, g, bl, a) = surf.pixel(24, 24).straight();
        assert!(
            !(r == 0xDD && g == 0xDD && bl == 0xDD),
            "image button must not paint the legacy gray face (got {r:02x}{g:02x}{bl:02x} a={a})"
        );
    }

    #[test]
    fn text_button_keeps_legacy_gray_face() {
        let fonts = Rc::new(ovelo_ui::font::FontSet::new());
        let mut b = Button::new("OK", 16.0, Color::srgb(0x20, 0x20, 0x20), fonts);
        b.tv.view.measured = Size { w: 88, h: 48 };
        b.tv.view.layout(0, 0);
        let mut surf = Surface::new(100, 64).unwrap();
        {
            let fs = ovelo_ui::font::FontSet::new();
            let mut c = Canvas::new(&mut surf, &fs);
            b.draw(&mut c);
        }
        let (r, _, _, _) = surf.pixel(2, 2).straight();
        assert_eq!(r, 0xDD, "text button keeps the legacy gray face");
    }
}

#[cfg(test)]
mod stroke_probe_tests {
    use super::*;

    #[test]
    fn stroke_roundrect_thin_ring_pixels() {
        // replicate the K-9 email field outline: RoundRect 296x56 rx 3.5,
        // style STROKE, stroke_w 1.0, opaque — the op replays with correct
        // device coords yet nothing appears on screen.
        let mut surf = ovelo_ui::surface::Surface::new(360, 780).unwrap();
        let fonts = ovelo_ui::font::FontSet::new();
        let ops = vec![
            ovelo_dexrt::CanvasOp::RoundRect {
                l: 0.5,
                t: 0.5,
                r: 295.5,
                b: 55.5,
                rx: 3.5,
                ry: 3.5,
                paint: ovelo_dexrt::PaintState {
                    argb: -9078918,
                    tint_argb: None,
                    text_size: 12.0,
                    text_scale_x: 1.0,
                    align: 0,
                    style: 1,
                    stroke_w: 1.0,
                    fake_bold: false,
                    blend_mode: 0,
                    bitmap_shader: None,
                    gradient: None,
                    font_key: 0, weight: 0,
                },
            },
        ];
        {
            let mut c = ovelo_ui::Canvas::new(&mut surf, &fonts);
            replay_guest_ops(&mut c, &ops);
        }
        // sample the top edge midpoint and the left edge midpoint
        let top = surf.pixel(148, 1);
        let left = surf.pixel(1, 28);
        let mut count = 0;
        for y in 0..56 {
            for x in 0..296 {
                if surf.pixel(x, y).a > 0 {
                    count += 1;
                }
            }
        }
        eprintln!("top-edge alpha={} left-edge alpha={} painted={}", top.a, left.a, count);
        assert!(count > 100, "ring should paint hundreds of pixels, got {count}");
    }
}
