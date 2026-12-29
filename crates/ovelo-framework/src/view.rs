//! Minimal `View`/`ViewGroup` measure + layout model.
//!
//! Implements Android's `MeasureSpec` protocol (EXACTLY / AT_MOST /
//! UNSPECIFIED) and linear container propagation — enough for the host to run
//! real layout arithmetic while app `onMeasure` overrides stay in DEX.

use crate::widget::Drawable;
use ovelo_ui::Color;
use std::rc::Rc;

/// A dimension from `LayoutParams`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Length {
    /// `match_parent` (-1).
    MatchParent,
    /// `wrap_content` (-2).
    WrapContent,
    /// An exact pixel size.
    Exact(i32),
}

impl Length {
    /// Map an AOSP `LayoutParams` dim — `-1` match_parent, `-2`
    /// wrap_content, any other value an exact px size.
    pub fn from_aosp(v: i32) -> Self {
        match v {
            -1 => Length::MatchParent,
            -2 => Length::WrapContent,
            other => Length::Exact(other.max(0)),
        }
    }
}

/// `View.MeasureSpec`: a mode plus a size hint from the parent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeasureSpec {
    /// Parent imposes an exact size.
    Exactly(i32),
    /// Child may be at most this size.
    AtMost(i32),
    /// No constraint.
    Unspecified,
}

impl MeasureSpec {
    /// `ViewGroup.getChildMeasureSpec` — resolve a child's spec from the
    /// parent's spec and the child's `LayoutParams` length.
    pub fn for_child(parent: MeasureSpec, lp: Length) -> MeasureSpec {
        match (parent, lp) {
            (_, Length::Exact(d)) => MeasureSpec::Exactly(d.max(0)),
            (MeasureSpec::Exactly(s), Length::MatchParent) => MeasureSpec::Exactly(s),
            (MeasureSpec::Exactly(s), Length::WrapContent) => MeasureSpec::AtMost(s),
            (MeasureSpec::AtMost(s), Length::MatchParent) => MeasureSpec::AtMost(s),
            (MeasureSpec::AtMost(s), Length::WrapContent) => MeasureSpec::AtMost(s),
            (MeasureSpec::Unspecified, _) => MeasureSpec::Unspecified,
        }
    }

    /// `RelativeLayout`'s private spec computation — unlike the shared
    /// `ViewGroup.getChildMeasureSpec`, a match_parent child receives
    /// `EXACTLY(available)` under ANY bounded parent spec, even when the
    /// RelativeLayout itself is wrap_content measured AT_MOST. This is
    /// what fills deck-list style layouts: the match child reports the
    /// full offer, and the wrap parent's content size becomes the offer
    /// instead of collapsing to the children's intrinsic height (the
    /// AnkiDroid deck-picker collapse, cont.6534). Unspecified parents
    /// stay unspecified, matching AOSP's isUnspecified branch.
    pub fn for_child_relative(parent: MeasureSpec, lp: Length) -> MeasureSpec {
        match (parent, lp) {
            (_, Length::Exact(d)) => MeasureSpec::Exactly(d.max(0)),
            (MeasureSpec::Exactly(s), Length::MatchParent) => MeasureSpec::Exactly(s),
            (MeasureSpec::AtMost(s), Length::MatchParent) => MeasureSpec::Exactly(s),
            (MeasureSpec::Exactly(s), Length::WrapContent) => MeasureSpec::AtMost(s),
            (MeasureSpec::AtMost(s), Length::WrapContent) => MeasureSpec::AtMost(s),
            (MeasureSpec::Unspecified, _) => MeasureSpec::Unspecified,
        }
    }
}

/// A measured or laid-out size.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Size {
    /// Width in px.
    pub w: i32,
    /// Height in px.
    pub h: i32,
}

/// A leaf view: layout params, measured size, laid-out rect, dirty flag.
pub struct View {
    /// Requested width.
    pub lp_w: Length,
    /// Requested height.
    pub lp_h: Length,
    /// Requested LinearLayout weight.
    pub lp_weight: f32,
    /// Requested margins `(left, top, right, bottom)` in px.
    pub lp_margins: (i32, i32, i32, i32),
    /// Requested `layout_gravity` flags (0 = unset/default).
    pub lp_gravity: i32,
    /// Content's natural size (what `onMeasure` would report for
    /// WRAP_CONTENT / inside AT_MOST caps).
    pub desired: Size,
    /// Result of `measure()`.
    pub measured: Size,
    /// The measure-pass result before AbsView pins `measured` to the
    /// dex frame — the only honest host measurement of frame-wrapped
    /// views (cont.1581: publishing the pinned value echoes the frame
    /// back and can never correct a premature narrow publish).
    pub measured_unpinned: Size,
    /// Laid-out rect (left, top).
    pub left: i32,
    /// Laid-out rect (top).
    pub top: i32,
    /// `setAlpha` — inherited by descendants while drawing.
    pub alpha: f32,
    /// `setVisibility` — 0 visible, 4 invisible, 8 gone.
    pub visibility: i32,
    /// `setBackgroundColor` — drawn under `draw` when set.
    pub background: Option<Color>,
    /// The dex view owns its background explicitly (ripple/selector/
    /// themed reference) even when it yields no flat color — suppresses
    /// legacy default chrome in widgets.
    pub bg_specified: bool,
    /// Shape drawable border `(color, width_px)`.
    pub background_border: Option<(Color, i32, i32)>,
    /// Corner radius px for the background fill — oval/rounded shape
    /// drawables (a CTL icon ripple is shape=oval and must paint a
    /// circle, not a box — cont.1053). 0 = square corners.
    pub bg_radius: i32,
    /// `<inset>` drawable margins `(left, top, right, bottom)` px — the
    /// background fill/border draws inside the view bounds shrunk by
    /// these (legacy material button shadow margin, cont.10541l).
    pub bg_insets: (i32, i32, i32, i32),
    /// Resting elevation in px — the shadow pass paints beneath the
    /// background when non-zero (cont.10541n).
    pub elevation: f32,
    /// Bitmap-backed background, stretched to fill the view bounds.
    pub background_image: Option<(u32, u32, std::rc::Rc<Vec<u8>>)>,
    /// scaleX/scaleY — only zero-vs-nonzero is honored today: a
    /// zero-scaled axis paints nothing (collapsed FABs).
    pub scale_x: f32,
    /// Vertical counterpart of `scale_x` with the same zero-collapse behavior.
    pub scale_y: f32,
    /// `setImage*` — decoded pixels (w, h, RGBA8), scaled into the
    /// measured content rect at draw.
    pub image: Option<(u32, u32, std::rc::Rc<Vec<u8>>)>,
    /// Content padding `(left, top, right, bottom)` in px.
    pub padding: (i32, i32, i32, i32),
    /// SeekBar `(progress, max, accent)` when this leaf is a seek widget.
    pub seek: Option<(i32, i32, u32)>,
    /// Spinner dropdown caret tint — AOSP's resting spinner visual is
    /// only the caret (end|center_vertical, 24dp intrinsic); painted by
    /// the host because the framework assets carrying it ship in no apk.
    pub spinner_caret: Option<u32>,
    /// Circular ProgressBar ring spec — re-rendered per frame because
    /// the sweep angle tracks the live progress level.
    pub ring: Option<ovelo_dexrt::RingSpec>,
    /// ImageView scaleType enum (default fitCenter=3).
    pub scale_type: i32,
    /// `setOnClickListener` — fired on tap inside the laid-out rect.
    pub on_click: Option<Box<dyn FnMut()>>,
    /// Guest `onDraw(Canvas)` ops recorded by the dexrt materializer —
    /// replayed view-locally after background/image in `draw`.
    pub custom_ops: Option<Rc<Vec<ovelo_dexrt::CanvasOp>>>,
    /// Unflattened guest ops retained when they contain RenderNode
    /// references; child display lists are re-resolved from these.
    pub raw_custom_ops: Option<Rc<Vec<ovelo_dexrt::CanvasOp>>>,
    /// Guest invalidate sequence at which `raw_custom_ops` was recorded.
    pub raw_custom_ops_seq: i32,
    /// Canvas size used for that recording; layout changes require a
    /// fresh recording even when the view was not explicitly invalidated.
    pub raw_custom_ops_size: (i32, i32),
    /// RenderNode generation at which the cached recording was last
    /// expanded; nested child layers can change without invalidating
    /// the parent view itself.
    pub raw_custom_ops_display_gen: u64,
    /// Pressed while the pointer that went down on this view is still
    /// down; a click only fires when the release also lands inside.
    pub pressed: bool,
    /// Dex handle of the backing guest view — debug correlation only
    /// (TREEDBG/census ↔ blit census); 0 = unbound host widget.
    pub dbgh: u32,
    dirty: bool,
}

impl View {
    /// New view with the given params and content's natural size.
    pub fn new(lp_w: Length, lp_h: Length, desired: Size) -> Self {
        Self {
            lp_w,
            lp_h,
            lp_weight: 0.0,
            lp_margins: (0, 0, 0, 0),
            lp_gravity: 0,
            desired,
            measured: Size::default(),
            measured_unpinned: Size::default(),
            left: 0,
            top: 0,
            alpha: 1.0,
            visibility: 0,
            background: None,
            bg_specified: false,
            background_border: None,
            bg_radius: 0,
            bg_insets: (0, 0, 0, 0),
            elevation: 0.0,
            background_image: None,
            scale_x: 1.0,
            scale_y: 1.0,
            image: None,
            padding: (0, 0, 0, 0),
            seek: None,
            spinner_caret: None,
            ring: None,
            scale_type: 3,
            on_click: None,
            custom_ops: None,
            raw_custom_ops: None,
            raw_custom_ops_seq: -1,
            raw_custom_ops_size: (0, 0),
            raw_custom_ops_display_gen: 0,
            pressed: false,
            dbgh: 0,
            dirty: true,
        }
    }

    /// `View.measure`: resolve `desired` against the specs.
    pub fn measure(&mut self, w: MeasureSpec, h: MeasureSpec) -> Size {
        self.measured = Size {
            w: resolve(self.desired.w, w),
            h: resolve(self.desired.h, h),
        };
        self.measured
    }

    /// `View.layout`: set the rect; marks clean.
    pub fn layout(&mut self, left: i32, top: i32) {
        self.left = left;
        self.top = top;
        self.dirty = false;
    }

    /// `invalidate()` — mark for redraw.
    pub fn invalidate(&mut self) {
        self.dirty = true;
        // OVELO_DIRTYDBG (cont.9871): klondike never settles — census of
        // host-side invalidates per call path to identify the perpetual
        // source. Prints a running total every 2000 hits.
        if std::env::var_os("OVELO_DIRTYDBG").is_some() {
            use std::sync::atomic::{AtomicU64, Ordering};
            static N: AtomicU64 = AtomicU64::new(0);
            let n = N.fetch_add(1, Ordering::Relaxed);
            if n.is_multiple_of(2000) {
                eprintln!("[dirtydbg] view-invalidate total={n} dbgh={}", self.dbgh);
                // Capture the caller chain — the perpetual loop's source
                // is unknown and field-cmp exonerated update_dex_view
                // (cont.9875). Backtrace frames name the invalidating
                // call site directly.
                let bt = std::backtrace::Backtrace::force_capture();
                let s = format!("{bt}");
                let frames: Vec<&str> = s.lines().filter(|l| l.contains("ovelo")).take(6).collect();
                eprintln!("[dirtydbg-bt] {}", frames.join(" | "));
            }
        }
    }

    /// Whether a redraw is pending (`isDirty`).
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }
}

/// `resolveSizeAndState` (no state bits): size under a spec.
fn resolve(desired: i32, spec: MeasureSpec) -> i32 {
    match spec {
        MeasureSpec::Exactly(s) => s,
        MeasureSpec::AtMost(s) => desired.min(s),
        MeasureSpec::Unspecified => desired,
    }
}

fn shrink_spec(spec: MeasureSpec, used: i32) -> MeasureSpec {
    match spec {
        MeasureSpec::Exactly(s) => MeasureSpec::Exactly((s - used).max(0)),
        MeasureSpec::AtMost(s) => MeasureSpec::AtMost((s - used).max(0)),
        MeasureSpec::Unspecified => MeasureSpec::Unspecified,
    }
}

fn horizontal_gravity(gravity: i32) -> i32 {
    if gravity & 0x800003 == 0x800003 {
        3
    } else if gravity & 0x800005 == 0x800005 {
        5
    } else {
        gravity & 0x7
    }
}

fn gravity_x(gravity: i32, left: i32, width: i32, child: i32, ml: i32, mr: i32) -> i32 {
    match horizontal_gravity(gravity) {
        1 => left + ml + (width - ml - mr - child) / 2,
        5 => left + width - mr - child,
        _ => left + ml,
    }
}

fn gravity_y(gravity: i32, top: i32, height: i32, child: i32, mt: i32, mb: i32) -> i32 {
    match gravity & 0x70 {
        0x10 => top + mt + (height - mt - mb - child) / 2,
        0x50 => top + height - mb - child,
        _ => top + mt,
    }
}

/// A vertical linear container (`LinearLayout`, vertical orientation):
/// children stacked top-to-bottom, width = widest child.
/// `overlay` flips it to FrameLayout-style: every child at the same
/// origin (RelativeLayout/CoordinatorLayout/DrawerLayout/…).
pub struct ViewGroup {
    /// The group's own params and measured size.
    pub view: View,
    /// Children in z-order (`addView`).
    pub children: Vec<Box<dyn Drawable>>,
    /// Child that consumed the current pointer-down (for routing the
    /// release back to the same pressed view).
    pub pressed_child: Option<usize>,
    /// Overlay (frame) layout instead of vertical stacking.
    pub overlay: bool,
    /// `android:clipChildren` — when true (default) each child draws
    /// clipped to its own bounds; false lets children overflow.
    pub clip_children: bool,
    /// Horizontal scroll offset; child drawing shifts opposite it.
    pub scroll_x: i32,
    /// Vertical scroll offset; child drawing shifts opposite it.
    pub scroll_y: i32,
    /// Linear children flow horizontally instead of vertically.
    pub horizontal: bool,
    /// Container gravity flags controlling child placement.
    pub gravity: i32,
    /// Measure match_parent children with RelativeLayout semantics
    /// (`MeasureSpec::for_child_relative`) instead of the shared
    /// ViewGroup contract.
    pub relative: bool,
}

impl ViewGroup {
    /// New group with layout params and padding-free contents.
    pub fn new(lp_w: Length, lp_h: Length) -> Self {
        Self {
            view: View::new(lp_w, lp_h, Size::default()),
            children: Vec::new(),
            pressed_child: None,
            overlay: false,
            clip_children: true,
            scroll_x: 0,
            scroll_y: 0,
            horizontal: false,
            gravity: 0,
            relative: false,
        }
    }

    /// FrameLayout-style group: children overlay at the same origin.
    pub fn overlay(lp_w: Length, lp_h: Length) -> Self {
        let mut g = Self::new(lp_w, lp_h);
        g.overlay = true;
        g
    }

    /// Vertical linear measure: width = max child width, height = sum of
    /// child heights plus margins and padding. Overlay measure uses the
    /// largest child in both dimensions.
    pub fn measure(&mut self, w: MeasureSpec, h: MeasureSpec) -> Size {
        let horizontal = self.horizontal && !self.overlay;
        let (pad_l, pad_t, pad_r, pad_b) = self.view.padding;
        let pad_w = pad_l + pad_r;
        let pad_h = pad_t + pad_b;
        let mut mw = 0;
        let mut mh = 0;
        let mut total_weight = 0.0;
        for c in &mut self.children {
            if c.visibility() == 8 {
                continue;
            }
            let (lp_w, lp_h) = c.lp();
            let (ml, mt, mr, mb) = c.lp_margins();
            let spec_fn = if self.relative {
                MeasureSpec::for_child_relative
            } else {
                MeasureSpec::for_child
            };
            let cs = c.measure(
                spec_fn(shrink_spec(w, pad_w + ml + mr), lp_w),
                spec_fn(shrink_spec(h, pad_h + mt + mb), lp_h),
            );
            if c.lp_weight() > 0.0 && !self.overlay {
                total_weight += c.lp_weight();
            }
            if horizontal {
                mw += cs.w + ml + mr;
                mh = mh.max(cs.h + mt + mb);
            } else {
                mw = mw.max(cs.w + ml + mr);
                if self.overlay {
                    mh = mh.max(cs.h + mt + mb);
                } else {
                    mh += cs.h + mt + mb;
                }
            }
        }
        if total_weight > 0.0 {
            let axis_spec = if horizontal { w } else { h };
            let axis_pad = if horizontal { pad_w } else { pad_h };
            let axis_size = match axis_spec {
                MeasureSpec::Exactly(s) | MeasureSpec::AtMost(s) => Some((s - axis_pad).max(0)),
                MeasureSpec::Unspecified => None,
            };
            if let Some(axis_size) = axis_size {
                let mut fixed_total = 0;
                for c in &self.children {
                    if c.visibility() == 8 {
                        continue;
                    }
                    let weight = c.lp_weight();
                    let (lp_w, lp_h) = c.lp();
                    let (ml, mt, mr, mb) = c.lp_margins();
                    let axis_lp = if horizontal { lp_w } else { lp_h };
                    let measured = c.measured();
                    let axis = if horizontal { measured.w } else { measured.h };
                    let axis_margin = if horizontal { ml + mr } else { mt + mb };
                    let zero_weighted =
                        weight > 0.0 && matches!(axis_lp, Length::Exact(0) | Length::MatchParent);
                    if weight <= 0.0 || !zero_weighted {
                        fixed_total += axis + axis_margin;
                    } else {
                        // Margins sit outside a zero-sized weighted child's
                        // share, but still consume part of the distributable
                        // parent extent.
                        fixed_total += axis_margin;
                    }
                }
                let distributable = (axis_size - fixed_total).max(0);
                for c in &mut self.children {
                    if c.visibility() == 8 {
                        continue;
                    }
                    let weight = c.lp_weight();
                    if weight <= 0.0 {
                        continue;
                    }
                    let (lp_w, lp_h) = c.lp();
                    let (ml, mt, mr, mb) = c.lp_margins();
                    let axis_lp = if horizontal { lp_w } else { lp_h };
                    let measured = c.measured();
                    let old_axis = if horizontal { measured.w } else { measured.h };
                    let share = (distributable as f32 * weight / total_weight) as i32;
                    let new_axis = if matches!(axis_lp, Length::Exact(0) | Length::MatchParent) {
                        share
                    } else {
                        old_axis + share
                    };
                    if horizontal {
                        c.measure(
                            MeasureSpec::Exactly(new_axis.max(0)),
                            MeasureSpec::for_child(shrink_spec(h, pad_h + mt + mb), lp_h),
                        );
                    } else {
                        c.measure(
                            MeasureSpec::for_child(shrink_spec(w, pad_w + ml + mr), lp_w),
                            MeasureSpec::Exactly(new_axis.max(0)),
                        );
                    }
                }
                mw = 0;
                mh = 0;
                for c in &self.children {
                    if c.visibility() == 8 {
                        continue;
                    }
                    let cs = c.measured();
                    let (ml, mt, mr, mb) = c.lp_margins();
                    if horizontal {
                        mw += cs.w + ml + mr;
                        mh = mh.max(cs.h + mt + mb);
                    } else {
                        mw = mw.max(cs.w + ml + mr);
                        mh += cs.h + mt + mb;
                    }
                }
            }
        }
        self.view.desired = Size {
            w: mw + pad_w,
            h: mh + pad_h,
        };
        self.view.measure(w, h)
    }

    /// Layout children stacked in the content area, honoring margins,
    /// padding, container gravity, and per-child layout gravity.
    pub fn layout(&mut self, left: i32, top: i32) {
        self.view.layout(left, top);
        let (pad_l, pad_t, pad_r, pad_b) = self.view.padding;
        let content_left = left + pad_l;
        let content_top = top + pad_t;
        let content_w = (self.view.measured.w - pad_l - pad_r).max(0);
        let content_h = (self.view.measured.h - pad_t - pad_b).max(0);
        let horizontal = self.horizontal && !self.overlay;
        let mut axis_total = 0;
        if !self.overlay {
            for c in &self.children {
                if c.visibility() == 8 {
                    continue;
                }
                let (ml, mt, mr, mb) = c.lp_margins();
                let cs = c.measured();
                axis_total += if horizontal {
                    cs.w + ml + mr
                } else {
                    cs.h + mt + mb
                };
            }
        }
        let mut x = content_left;
        let mut y = content_top;
        if horizontal {
            let extra = (content_w - axis_total).max(0);
            x += match horizontal_gravity(self.gravity) {
                1 => extra / 2,
                5 => extra,
                _ => 0,
            };
        } else if !self.overlay {
            let extra = (content_h - axis_total).max(0);
            y += match self.gravity & 0x70 {
                0x10 => extra / 2,
                0x50 => extra,
                _ => 0,
            };
        }
        for c in &mut self.children {
            if c.visibility() == 8 {
                continue;
            }
            let (ml, mt, mr, mb) = c.lp_margins();
            let cs = c.measured();
            let child_gravity = c.lp_gravity();
            let gravity = if child_gravity != 0 {
                child_gravity
            } else {
                self.gravity
            };
            // A guest-laid-out child carries its own rect relative to
            // this parent — stack offsets would double-position it.
            let (cl, ct) = match c.dex_frame() {
                Some((fl, ft, _, _)) => (left + fl, top + ft),
                None if self.overlay => (
                    gravity_x(gravity, content_left, content_w, cs.w, ml, mr),
                    gravity_y(gravity, content_top, content_h, cs.h, mt, mb),
                ),
                None if horizontal => (
                    x + ml,
                    gravity_y(gravity, content_top, content_h, cs.h, mt, mb),
                ),
                None => (
                    gravity_x(gravity, content_left, content_w, cs.w, ml, mr),
                    y + mt,
                ),
            };
            if std::env::var_os("OVELO_GLAYOUTDBG").is_some() {
                eprintln!(
                    "[glayout] parent@{},{} {} child dexf={:?} measured={}x{} margins={},{},{},{} pos={},{} horizontal={} grav={:#x} childgrav={:#x}",
                    left, top,
                    if self.horizontal { "H" } else { "V" },
                    c.dex_frame(), cs.w, cs.h, ml, mt, mr, mb, cl, ct, horizontal, self.gravity, child_gravity
                );
            }
            c.layout(cl, ct);
            if !self.overlay {
                if horizontal {
                    x += cs.w + ml + mr;
                } else {
                    y += cs.h + mt + mb;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// AOSP RelativeLayout's private spec computation: a match_parent
    /// child receives EXACTLY(available) under ANY bounded parent spec —
    /// even when the RelativeLayout itself is wrap_content measured
    /// AT_MOST. This is the fill mechanism for match-in-wrap list
    /// layouts (the AnkiDroid deck-picker collapse, cont.6535). The
    /// shared ViewGroup contract (`for_child`) must stay AT_MOST.
    #[test]
    fn relative_match_child_gets_exactly_under_at_most_parent() {
        assert_eq!(
            MeasureSpec::for_child_relative(MeasureSpec::AtMost(716), Length::MatchParent),
            MeasureSpec::Exactly(716)
        );
        assert_eq!(
            MeasureSpec::for_child_relative(MeasureSpec::Exactly(716), Length::MatchParent),
            MeasureSpec::Exactly(716)
        );
        // Unspecified parents stay unspecified (AOSP isUnspecified branch).
        assert_eq!(
            MeasureSpec::for_child_relative(MeasureSpec::Unspecified, Length::MatchParent),
            MeasureSpec::Unspecified
        );
        // Wrap and exact children are unaffected.
        assert_eq!(
            MeasureSpec::for_child_relative(MeasureSpec::AtMost(716), Length::WrapContent),
            MeasureSpec::AtMost(716)
        );
        assert_eq!(
            MeasureSpec::for_child_relative(MeasureSpec::AtMost(716), Length::Exact(48)),
            MeasureSpec::Exactly(48)
        );
        // The shared contract must NOT change: match under AT_MOST stays AT_MOST.
        assert_eq!(
            MeasureSpec::for_child(MeasureSpec::AtMost(716), Length::MatchParent),
            MeasureSpec::AtMost(716)
        );
    }
}
