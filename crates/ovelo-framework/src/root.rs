//! `ViewRootImpl` — the window-attached root that runs measure → layout →
//! draw into an [`ANativeWindow`] buffer whenever the tree is dirty.
//!
//! Android's version lives on the UI thread between `Choreographer`
//! traversals and the renderer; here the CLI's vsync hook calls
//! [`ViewRootImpl::perform_traversals`] each beat, so an `invalidate()`
//! lands on the next presented frame (design doc §06 "Interaction and
//! Scope").

use crate::view::{Length, MeasureSpec};
use crate::widget::Drawable;
use ovelo_error::Result;
use ovelo_ui::{ANativeWindow, Canvas, Color, FontSet, FrameId, Rect};
use std::rc::Rc;

/// The window's view root.
pub struct ViewRootImpl {
    /// The content view (`Activity.setContentView`), if attached.
    pub content: Option<Box<dyn Drawable>>,
    /// Popup/dialog layers drawn above the content view.
    pub overlays: Vec<Box<dyn Drawable>>,
    /// Window width px.
    pub w: i32,
    /// Window height px.
    pub h: i32,
    /// Fonts shared with text widgets.
    pub fonts: Rc<FontSet>,
    /// Root window background.
    pub bg: Color,
    /// Status-bar chrome color (window `statusBarColor`, resolved with
    /// the theme's `colorPrimaryDark` fallback AOSP applies). Painted
    /// over the top 24px after content, like the decor's
    /// StatusBarBackgroundView.
    pub status_bar: Option<Color>,
    /// Navigation-bar chrome color (`navigationBarColor`; AOSP default
    /// black). Painted over the bottom 24px after content.
    pub nav_bar: Option<Color>,
}

impl ViewRootImpl {
    /// Empty root at the given size.
    pub fn new(w: i32, h: i32, fonts: Rc<FontSet>) -> Self {
        Self {
            content: None,
            overlays: Vec::new(),
            w,
            h,
            fonts,
            bg: Color::srgb(0xFF, 0xFF, 0xFF),
            status_bar: None,
            nav_bar: None,
        }
    }

    /// `setContentView` — attach and invalidate. Re-attaching a
    /// previously drawn (clean) view still marks it dirty, or the next
    /// traversal would be skipped and the old frame kept.
    pub fn set_content_view(&mut self, mut v: Box<dyn Drawable>) {
        v.invalidate();
        self.content = Some(v);
    }

    /// Replace the popup/dialog layers above the content view.
    pub fn set_overlays(&mut self, overlays: Vec<Box<dyn Drawable>>) {
        self.overlays = overlays;
        for overlay in &mut self.overlays {
            overlay.invalidate();
        }
        if let Some(content) = &mut self.content {
            content.invalidate();
        }
    }

    /// Resize (`onWindowAttributesChanged` / config change): forces a full
    /// re-layout next traversal.
    pub fn resize(&mut self, w: i32, h: i32) {
        self.w = w;
        self.h = h;
        if let Some(v) = &mut self.content {
            v.invalidate();
        }
    }

    /// Whether a traversal would draw.
    pub fn is_dirty(&self) -> bool {
        self.content.as_ref().map(|v| v.is_dirty()).unwrap_or(false)
            || self.overlays.iter().any(|v| v.is_dirty())
    }

    /// `dispatchTouchEvent`: a press/release at surface px. The down
    /// presses the clickable view under it and the up releases that same
    /// view, firing `onClick` only when the release lands inside it —
    /// matching Android's pressed-state model (`performClick` on
    /// ACTION_UP), so dragging onto a button never clicks it.
    pub fn dispatch_touch(&mut self, down: bool, x: i32, y: i32) -> bool {
        // Overlays are independent windows composited ABOVE the content:
        // input goes to the topmost window containing the point first —
        // AOSP's per-window dispatch, without which every dialog, bottom
        // sheet and popup menu is untouchable (apk.editor's sort sheet
        // could neither be dismissed nor interacted with, cont.10548p/q).
        // A window containing the point keeps the event even when nothing
        // inside consumes it, matching how modal windows behave; only a
        // point outside every overlay falls through to the content.
        for overlay in self.overlays.iter_mut().rev() {
            if let Some((l, t, r, b)) = overlay.dex_frame() {
                if x >= l && x < r && y >= t && y < b {
                    return overlay.dispatch_touch(down, x, y);
                }
            }
        }
        self.content
            .as_mut()
            .map(|v| v.dispatch_touch(down, x, y))
            .unwrap_or(false)
    }

    /// One traversal: when dirty, dequeue a buffer, measure → layout →
    /// draw into it, and post it. `Ok(None)` when nothing changed —
    /// callers skip presentation bookkeeping on None.
    pub fn perform_traversals(&mut self, win: &mut ANativeWindow) -> Result<Option<FrameId>> {
        if std::env::var_os("OVELO_TRAVDBG").is_some() {
            use std::sync::atomic::{AtomicU32, Ordering};
            static CALLS: AtomicU32 = AtomicU32::new(0);
            static NODIRTY: AtomicU32 = AtomicU32::new(0);
            static NOCONTENT: AtomicU32 = AtomicU32::new(0);
            let n = CALLS.fetch_add(1, Ordering::Relaxed) + 1;
            match &self.content {
                None => {
                    NOCONTENT.fetch_add(1, Ordering::Relaxed);
                }
                Some(content) if !content.is_dirty() => {
                    NODIRTY.fetch_add(1, Ordering::Relaxed);
                }
                _ => {}
            }
            if n.is_multiple_of(600) {
                eprintln!("[trav] census calls={n} nodirty={} nocontent={}", NODIRTY.load(Ordering::Relaxed), NOCONTENT.load(Ordering::Relaxed));
            }
        }
        let Some(v) = &mut self.content else {
            return Ok(None);
        };
        if !v.is_dirty() && std::env::var_os("OVELO_ALWAYSDIRTY").is_none() {
            return Ok(None);
        }
        let trav = dbg_flag("OVELO_TRAVDBG");
        if trav {
            eprintln!("[trav] lock");
        }
        let trav_t0 = std::time::Instant::now();
        let surf = win.lock()?;
        {
            let mut c = Canvas::new(surf, &self.fonts);
            c.draw_color(self.bg);
            // The surface is being repainted wholesale — the frame-text
            // index rebuilds from this draw. Frames that skip drawing
            // leave it untouched, mirroring what the screen still shows.
            ovelo_ui::clear_frame_texts();
            c.clip_rect(Rect::new(0, 0, self.w, self.h));
            if trav {
                eprintln!("[trav] measure");
            }
            v.measure(
                MeasureSpec::for_child(MeasureSpec::Exactly(self.w), Length::MatchParent),
                MeasureSpec::for_child(MeasureSpec::Exactly(self.h), Length::MatchParent),
            );
            if trav {
                eprintln!("[trav] layout");
            }
            v.layout(0, 0);
            if trav {
                eprintln!("[trav] draw");
            }
            if std::env::var_os("OVELO_IMGDRAW").is_some() {
                eprintln!("[imgdraw] FRAME-START");
            }
            v.draw(&mut c);
            self.draw_bar_chrome(&mut c);
            if std::env::var_os("OVELO_IMGDRAW").is_some() {
                eprintln!("[imgdraw] FRAME-END");
            }
            if trav {
                eprintln!("[trav] drawn ms={}", trav_t0.elapsed().as_millis());
            }
            for overlay in &mut self.overlays {
                // Popup/dialog overlays are independent windows sized by
                // their own content, not full-window surfaces: AT_MOST
                // keeps the dex measure pass from inflating compose popup
                // roots (selection handles, toolbars) to the whole window,
                // which broke hit-testing against the wrap-sized frame.
                overlay.measure(
                    MeasureSpec::for_child(MeasureSpec::Exactly(self.w), Length::WrapContent),
                    MeasureSpec::for_child(MeasureSpec::Exactly(self.h), Length::WrapContent),
                );
                overlay.layout(0, 0);
                overlay.draw(&mut c);
            }
            c.restore();
            if dbg_flag("OVELO_DDRAWCENSUS") {
                crate::widget::DRAW_CENSUS.with(|cc| {
                    let mut cc = cc.borrow_mut();
                    static DCN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                    let n = DCN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if n.is_multiple_of(5) {
                        eprintln!("[ddcensus] frame n{n} groups={} kidssum={} zerosize={}", cc.0, cc.1, cc.2);
                    }
                    *cc = (0, 0, 0);
                });
            }
        }
        if let Some(p) = dbg_flag_os("OVELO_FRAMEDUMP") {
            let px = surf.pixels();
            let mut out = format!("P6\n{} {}\n255\n", surf.width(), surf.height()).into_bytes();
            for c in px.as_chunks::<4>().0 {
                out.extend_from_slice(&c[..3]);
            }
            let _ = std::fs::write(p, out);
        }
        if dbg_flag("OVELO_PIXDBG") {
            let px = surf.pixels();
            let non_white = px
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| !(p[0] == 0xff && p[1] == 0xff && p[2] == 0xff))
                .count();
            eprintln!(
                "[pixdbg] {}x{} nonwhite={} rejects={} rbox={:?} ok={} colors={:08x?} first={:02x?} mid={:02x?}",
                surf.width(),
                surf.height(),
                non_white,
                ovelo_ui::surface::CLIP_REJECT.with(|c| c.replace(0)),
                ovelo_ui::surface::CLIP_REJECT_BOX
                    .with(|b| b.replace([i32::MAX, i32::MAX, i32::MIN, i32::MIN])),
                ovelo_ui::surface::BLEND_OK.with(|c| c.replace(0)),
                ovelo_ui::surface::BLEND_COLORS.with(|v| v.replace(Vec::new())),
                &px[..4],
                &px[px.len() / 2..px.len() / 2 + 4]
            );
        }
        let id = win.unlock_and_post()?;
        Ok(Some(id))
    }

    /// System-bar chrome: the decor's StatusBar/NavigationBar background
    /// views paint over content in the top/bottom inset strips. 24px
    /// matches the insets the layout layer hands to fitsSystemWindows
    /// views (density is 1.0 here, so dp == px).
    fn draw_bar_chrome(&self, c: &mut Canvas) {
        if let Some(col) = self.status_bar {
            c.draw_rect(Rect::new(0, 0, self.w, 24), ovelo_ui::Paint::color(col));
        }
        if let Some(col) = self.nav_bar {
            c.draw_rect(
                Rect::new(0, self.h - 24, self.w, self.h),
                ovelo_ui::Paint::color(col),
            );
        }
    }

    /// No-window variant for tests: render into a freestanding surface.
    pub fn draw_to(&mut self, surf: &mut ovelo_ui::Surface) {
        if let Some(v) = &mut self.content {
            let mut c = Canvas::new(surf, &self.fonts);
            c.draw_color(self.bg);
            // The surface is being repainted wholesale — the frame-text
            // index rebuilds from this draw. Frames that skip drawing
            // leave it untouched, mirroring what the screen still shows.
            ovelo_ui::clear_frame_texts();
            c.clip_rect(Rect::new(0, 0, self.w, self.h));
            v.measure(
                MeasureSpec::for_child(MeasureSpec::Exactly(self.w), Length::MatchParent),
                MeasureSpec::for_child(MeasureSpec::Exactly(self.h), Length::MatchParent),
            );
            v.layout(0, 0);
            v.draw(&mut c);
            self.draw_bar_chrome(&mut c);
            for overlay in &mut self.overlays {
                // Popup/dialog overlays are independent windows sized by
                // their own content, not full-window surfaces: AT_MOST
                // keeps the dex measure pass from inflating compose popup
                // roots (selection handles, toolbars) to the whole window,
                // which broke hit-testing against the wrap-sized frame.
                overlay.measure(
                    MeasureSpec::for_child(MeasureSpec::Exactly(self.w), Length::WrapContent),
                    MeasureSpec::for_child(MeasureSpec::Exactly(self.h), Length::WrapContent),
                );
                overlay.layout(0, 0);
                overlay.draw(&mut c);
            }
            c.restore();
            if dbg_flag("OVELO_PAINTDBG") {
                static PN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                let n = PN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if n.is_multiple_of(120) {
                    drop(c);
                    let px = surf.pixels();
                    let bg = self.bg;
                    let mut nonbg = 0u32;
                    for chunk in px.chunks(4) {
                        let (r, g, b) = (chunk[0], chunk[1], chunk[2]);
                        if (r as i32 - bg.r as i32).abs() > 8
                            || (g as i32 - bg.g as i32).abs() > 8
                            || (b as i32 - bg.b as i32).abs() > 8
                        {
                            nonbg += 1;
                        }
                    }
                    let mut colors = std::collections::HashSet::new();
                    for chunk in px.chunks(4).step_by(7) {
                        colors.insert((chunk[0] >> 4, chunk[1] >> 4, chunk[2] >> 4, chunk[3] >> 4));
                    }
                    eprintln!("[paintdbg] n{n} nonbg={nonbg}/{} qcolors={} bg={:?}", px.len() / 4, colors.len(), bg);
                }
            }
        }
    }
}

/// Cached env flag — per-frame checks must not hit getenv.
fn dbg_flag(name: &'static str) -> bool {
    dbg_flag_os(name).is_some()
}

fn dbg_flag_os(name: &'static str) -> Option<std::ffi::OsString> {
    static CACHE: std::sync::OnceLock<
        std::sync::RwLock<std::collections::HashMap<&'static str, Option<std::ffi::OsString>>>,
    > = std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(|| std::sync::RwLock::new(std::collections::HashMap::new()));
    if let Some(v) = cache.read().unwrap().get(name) {
        return v.clone();
    }
    let v = std::env::var_os(name);
    cache.write().unwrap().insert(name, v.clone());
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widget::{Button, TextView};
    use ovelo_ui::Surface;

    fn fonts() -> Rc<FontSet> {
        let mut fs = FontSet::new();
        fs.push(Box::new(
            ovelo_ui::TtfFont::from_bytes(include_bytes!("../tests/geneva.ttf"))
                .expect("font parses"),
        ));
        Rc::new(fs)
    }

    #[test]
    fn dirty_tree_draws_once() {
        let mut root = ViewRootImpl::new(200, 100, fonts());
        assert!(root.content.is_none());
        let mut tv = TextView::new("hi", 16.0, Color::srgb(0, 0, 0), root.fonts.clone());
        tv.view.background = Some(Color::srgb(200, 200, 200));
        root.set_content_view(Box::new(tv));
        assert!(root.is_dirty());
        let mut s = Surface::new(200, 100).unwrap();
        root.draw_to(&mut s);
        assert!(!root.is_dirty());
        // TextView bg is drawn at (0,0) — top-left pixel is the bg gray.
        let (r, g, b, a) = s.pixel(1, 1).straight();
        assert_eq!((r, g, b, a), (200, 200, 200, 255));
    }

    #[test]
    fn button_draws_rounded_bg_then_label() {
        let mut root = ViewRootImpl::new(200, 100, fonts());
        root.set_content_view(Box::new(Button::new(
            "OK",
            16.0,
            Color::srgb(0, 0, 0),
            root.fonts.clone(),
        )));
        let mut s = Surface::new(200, 100).unwrap();
        root.draw_to(&mut s);
        // Button bg covers its measured rect (padding adds ≥24 to a text run).
        let (r, _, _, _) = s.pixel(2, 12).straight();
        assert_eq!(r, 0xDD);
    }

    #[test]
    fn tap_fires_click_listener_and_redraws() {
        use std::cell::Cell;
        let hits = std::rc::Rc::new(Cell::new(0u32));
        let mut root = ViewRootImpl::new(200, 100, fonts());
        let mut ok = Button::new("OK", 16.0, Color::srgb(0, 0, 0), root.fonts.clone());
        let h2 = hits.clone();
        ok.on_click = Some(Box::new(move || h2.set(h2.get() + 1)));
        let mut col = crate::view::ViewGroup::new(
            crate::view::Length::MatchParent,
            crate::view::Length::WrapContent,
        );
        col.children.push(Box::new(ok));
        root.set_content_view(Box::new(col));
        let mut s = Surface::new(200, 100).unwrap();
        root.draw_to(&mut s); // lays out at (0,0), button is ≥24px wide
        assert!(!root.is_dirty());
        // Tap inside the button → click fires, view dirty again.
        assert!(root.dispatch_touch(true, 4, 4));
        assert!(root.dispatch_touch(false, 4, 4));
        assert_eq!(hits.get(), 1);
        assert!(root.is_dirty());
        // Press outside, drag onto the button, release → no click.
        assert!(!root.dispatch_touch(true, 199, 99));
        assert!(!root.dispatch_touch(false, 4, 4));
        assert_eq!(hits.get(), 1);
        // Press inside, release outside → no click, but the press was
        // consumed and cleared (a later up is not double-consumed).
        assert!(root.dispatch_touch(true, 4, 4));
        assert!(root.dispatch_touch(false, 199, 99));
        assert_eq!(hits.get(), 1);
        assert!(!root.dispatch_touch(false, 199, 99));
        assert_eq!(hits.get(), 1);
    }

    #[test]
    fn traversals_skip_clean_tree() {
        let mut root = ViewRootImpl::new(64, 64, fonts());
        root.set_content_view(Box::new(TextView::new(
            "x",
            12.0,
            Color::srgb(0, 0, 0),
            root.fonts.clone(),
        )));
        let mut win = ANativeWindow::new(ovelo_ui::BufferQueue::new(2, 64, 64).expect("queue"));
        assert!(root.perform_traversals(&mut win).unwrap().is_some());
        assert!(root.perform_traversals(&mut win).unwrap().is_none());
    }
}
