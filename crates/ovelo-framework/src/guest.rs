//! Guest view bridge — maps DEX-side framework objects (`new Button`,
//! `setText`, `setOnClickListener`, `setContentView`) onto host view
//! objects so a guest `Activity` drives a real window's view tree.
//!
//! Object model: `new Landroid/widget/Button;` allocates a guest heap
//! instance; its `<init>` is a host stub that binds the heap handle to a
//! concrete [`GuestView`]. Methods resolve per-handle through
//! [`GuestUi::views`]. `setOnClickListener` does NOT call into the VM —
//! that would re-enter the interpreter mid-dispatch; it enqueues
//! `(listener, view)` handles the driver pumps via
//! [`GuestUi::drain_clicks`] after touch dispatch returns.

use crate::root::ViewRootImpl;
use crate::view::{Length, MeasureSpec, Size, View, ViewGroup};
use crate::widget::{Button, Drawable, TextView};
use ovelo_dexrt::{HostCall, Vm, V};
use ovelo_error::Result;
use ovelo_ui::{Color, FontSet};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;

/// Click queue: `(listener handle, view handle)` awaiting
/// `OnClickListener.onClick(view)` dispatch on the VM.
pub type ClickQueue = Rc<RefCell<VecDeque<(u32, u32)>>>;

/// A host view object bound to a guest heap handle.
pub enum GuestView {
    /// `android.view.View`.
    Plain(View),
    /// `android.widget.TextView`.
    Text(TextView),
    /// `android.widget.Button`.
    Btn(Button),
    /// `android.view.ViewGroup` / `android.widget.LinearLayout`
    /// (vertical).
    Group(ViewGroup),
}

impl GuestView {
    /// The `View` part shared by every widget.
    fn view(&self) -> &View {
        match self {
            GuestView::Plain(v) => v,
            GuestView::Text(t) => &t.view,
            GuestView::Btn(b) => &b.tv.view,
            GuestView::Group(g) => &g.view,
        }
    }
    /// The `View` part shared by every widget.
    fn view_mut(&mut self) -> &mut View {
        match self {
            GuestView::Plain(v) => v,
            GuestView::Text(t) => &mut t.view,
            GuestView::Btn(b) => &mut b.tv.view,
            GuestView::Group(g) => &mut g.view,
        }
    }
    /// The `TextView` part, when the widget has text.
    fn text_mut(&mut self) -> Option<&mut TextView> {
        match self {
            GuestView::Text(t) => Some(t),
            GuestView::Btn(b) => Some(&mut b.tv),
            _ => None,
        }
    }
}

impl Drawable for GuestView {
    fn measure(&mut self, w: MeasureSpec, h: MeasureSpec) -> Size {
        match self {
            // `v.measure` would resolve the inherent method (desired.min)
            // — the leaf must fill the spec AOSP-style, so call the
            // trait impl explicitly.
            GuestView::Plain(v) => Drawable::measure(v, w, h),
            GuestView::Text(t) => t.measure(w, h),
            GuestView::Btn(b) => b.measure(w, h),
            GuestView::Group(g) => g.measure(w, h),
        }
    }
    fn layout(&mut self, left: i32, top: i32) {
        match self {
            GuestView::Plain(v) => v.layout(left, top),
            GuestView::Text(t) => t.layout(left, top),
            GuestView::Btn(b) => b.layout(left, top),
            GuestView::Group(g) => g.layout(left, top),
        }
    }
    fn draw(&mut self, c: &mut ovelo_ui::Canvas) {
        match self {
            GuestView::Plain(v) => v.draw(c),
            GuestView::Text(t) => t.draw(c),
            GuestView::Btn(b) => b.draw(c),
            GuestView::Group(g) => g.draw(c),
        }
    }
    fn invalidate(&mut self) {
        match self {
            GuestView::Plain(v) => v.invalidate(),
            GuestView::Text(t) => t.invalidate(),
            GuestView::Btn(b) => b.invalidate(),
            GuestView::Group(g) => g.invalidate(),
        }
    }
    fn is_dirty(&self) -> bool {
        match self {
            GuestView::Plain(v) => v.is_dirty(),
            GuestView::Text(t) => t.is_dirty(),
            GuestView::Btn(b) => b.is_dirty(),
            GuestView::Group(g) => g.is_dirty(),
        }
    }
    fn measured(&self) -> Size {
        match self {
            GuestView::Plain(v) => v.measured,
            GuestView::Text(t) => t.measured(),
            GuestView::Btn(b) => b.measured(),
            GuestView::Group(g) => g.measured(),
        }
    }
    fn origin(&self) -> (i32, i32) {
        match self {
            GuestView::Plain(v) => v.origin(),
            GuestView::Text(t) => t.origin(),
            GuestView::Btn(b) => b.origin(),
            GuestView::Group(g) => g.origin(),
        }
    }
    fn lp(&self) -> (Length, Length) {
        match self {
            GuestView::Plain(v) => v.lp(),
            GuestView::Text(t) => t.lp(),
            GuestView::Btn(b) => b.lp(),
            GuestView::Group(g) => g.lp(),
        }
    }
    fn lp_weight(&self) -> f32 {
        match self {
            GuestView::Plain(v) => v.lp_weight(),
            GuestView::Text(t) => t.lp_weight(),
            GuestView::Btn(b) => b.lp_weight(),
            GuestView::Group(g) => g.lp_weight(),
        }
    }
    fn lp_margins(&self) -> (i32, i32, i32, i32) {
        match self {
            GuestView::Plain(v) => v.lp_margins(),
            GuestView::Text(t) => t.lp_margins(),
            GuestView::Btn(b) => b.lp_margins(),
            GuestView::Group(g) => g.lp_margins(),
        }
    }
    fn lp_gravity(&self) -> i32 {
        match self {
            GuestView::Plain(v) => v.lp_gravity(),
            GuestView::Text(t) => t.lp_gravity(),
            GuestView::Btn(b) => b.lp_gravity(),
            GuestView::Group(g) => g.lp_gravity(),
        }
    }
    fn visibility(&self) -> i32 {
        self.view().visibility
    }
    fn dispatch_touch(&mut self, down: bool, x: i32, y: i32) -> bool {
        match self {
            GuestView::Plain(v) => v.dispatch_touch(down, x, y),
            GuestView::Text(t) => t.dispatch_touch(down, x, y),
            GuestView::Btn(b) => b.dispatch_touch(down, x, y),
            GuestView::Group(g) => g.dispatch_touch(down, x, y),
        }
    }
}

/// Shared handle to a guest view — lets `addView`/`setContentView`
/// attach an object the guest can still mutate through the bridge.
pub struct SharedView(pub Rc<RefCell<GuestView>>);

macro_rules! shared_delegate {
    ($($m:ident($($a:ident : $t:ty),*) -> $r:ty),* $(,)?) => {$(
        fn $m(&mut self, $($a: $t),*) -> $r {
            self.0.borrow_mut().$m($($a),*)
        }
    )*};
}

impl Drawable for SharedView {
    shared_delegate!(
        measure(w: MeasureSpec, h: MeasureSpec) -> Size,
        layout(left: i32, top: i32) -> (),
        invalidate() -> (),
        dispatch_touch(down: bool, x: i32, y: i32) -> bool,
    );
    fn draw(&mut self, c: &mut ovelo_ui::Canvas) {
        // Draw-recursion depth probe: a healthy tree bottoms out in a few
        // dozen levels; a materialization cycle dives thousands deep.
        // OVELO_DDEPTH gated.
        thread_local! {
            static DD: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
        }
        let dbg = std::env::var_os("OVELO_DDEPTH").is_some();
        let d = DD.with(|d| {
            let n = d.get() + 1;
            d.set(n);
            n
        });
        if dbg && (d == 100 || d == 300 || d == 1000 || d.is_multiple_of(2000)) {
            eprintln!("[ddepth] SharedView draw depth {d}");
        }
        self.0.borrow_mut().draw(c);
        DD.with(|dd| dd.set(dd.get().saturating_sub(1)));
    }
    fn is_dirty(&self) -> bool {
        self.0.borrow().is_dirty()
    }
    fn measured(&self) -> Size {
        self.0.borrow().measured()
    }
    fn origin(&self) -> (i32, i32) {
        self.0.borrow().origin()
    }
    fn lp(&self) -> (Length, Length) {
        self.0.borrow().lp()
    }
    fn lp_weight(&self) -> f32 {
        self.0.borrow().lp_weight()
    }
    fn lp_margins(&self) -> (i32, i32, i32, i32) {
        self.0.borrow().lp_margins()
    }
    fn lp_gravity(&self) -> i32 {
        self.0.borrow().lp_gravity()
    }
    fn visibility(&self) -> i32 {
        self.0.borrow().visibility()
    }
    fn as_any(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

/// Wraps a materialized child whose dex `layout`/`setFrame` assigned a
/// real rect: `dex_frame()` tells the parent where it goes (relative
/// to the parent's own origin), and its reported size is the dex frame.
struct AbsView {
    inner: SharedView,
    /// Dex frame relative to the parent `(l, t, r, b)`.
    rect: (i32, i32, i32, i32),
}

impl AbsView {
    fn frame_size(&self) -> Size {
        Size {
            w: self.rect.2 - self.rect.0,
            h: self.rect.3 - self.rect.1,
        }
    }
}

impl Drawable for AbsView {
    fn measure(&mut self, w: MeasureSpec, h: MeasureSpec) -> Size {
        let s = self.frame_size();
        let r = self.inner.measure(w, h);
        self.inner.0.borrow_mut().view_mut().measured_unpinned = r;
        // The dex rect wins — draw and hit tests read the inner
        // view's measured size, so it must agree with the frame.
        self.inner.0.borrow_mut().view_mut().measured = s;
        s
    }
    fn layout(&mut self, left: i32, top: i32) {
        if dbg_flag("OVELO_POSDBG") {
            eprintln!(
                "[posdbg] AbsView layout left={left} top={top} rect={:?}",
                self.rect
            );
        }
        self.inner.layout(left, top);
    }
    fn draw(&mut self, c: &mut ovelo_ui::Canvas) {
        self.inner.draw(c);
    }
    fn invalidate(&mut self) {
        self.inner.invalidate();
    }
    fn is_dirty(&self) -> bool {
        self.inner.is_dirty()
    }
    fn measured(&self) -> Size {
        self.frame_size()
    }
    fn origin(&self) -> (i32, i32) {
        self.inner.origin()
    }
    fn lp(&self) -> (Length, Length) {
        self.inner.lp()
    }
    fn lp_weight(&self) -> f32 {
        self.inner.lp_weight()
    }
    fn lp_margins(&self) -> (i32, i32, i32, i32) {
        self.inner.lp_margins()
    }
    fn lp_gravity(&self) -> i32 {
        self.inner.lp_gravity()
    }
    fn visibility(&self) -> i32 {
        self.inner.visibility()
    }
    fn dex_frame(&self) -> Option<(i32, i32, i32, i32)> {
        Some(self.rect)
    }
    fn dispatch_touch(&mut self, down: bool, x: i32, y: i32) -> bool {
        self.inner.dispatch_touch(down, x, y)
    }
    fn as_any(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}


/// Full-window translucent black scrim composited beneath a dimmed
/// dialog/bottom-sheet overlay — AOSP FLAG_DIM_BEHIND rendering: the
/// window manager dims everything behind the dialog by dimAmount.
struct DimView {
    alpha: u8,
}

impl Drawable for DimView {
    fn measure(&mut self, w: MeasureSpec, h: MeasureSpec) -> Size {
        let dim = |s: MeasureSpec| match s {
            MeasureSpec::Exactly(v) | MeasureSpec::AtMost(v) => v,
            MeasureSpec::Unspecified => 0,
        };
        Size {
            w: dim(w),
            h: dim(h),
        }
    }
    fn layout(&mut self, _left: i32, _top: i32) {}
    fn draw(&mut self, c: &mut ovelo_ui::Canvas) {
        c.draw_color(Color::from_srgb8(0, 0, 0, self.alpha));
    }
    fn invalidate(&mut self) {}
    fn is_dirty(&self) -> bool {
        true
    }
    fn measured(&self) -> Size {
        Size { w: 0, h: 0 }
    }
    fn origin(&self) -> (i32, i32) {
        (0, 0)
    }
    fn lp(&self) -> (Length, Length) {
        (Length::MatchParent, Length::MatchParent)
    }
    fn lp_weight(&self) -> f32 {
        0.0
    }
    fn lp_margins(&self) -> (i32, i32, i32, i32) {
        (0, 0, 0, 0)
    }
    fn lp_gravity(&self) -> i32 {
        0
    }
    fn visibility(&self) -> i32 {
        0
    }
    fn dex_frame(&self) -> Option<(i32, i32, i32, i32)> {
        None
    }
    fn dispatch_touch(&mut self, _down: bool, _x: i32, _y: i32) -> bool {
        false
    }
}

/// A dex overlay root whose frame is window-relative rather than
/// parent-relative. Unlike [`AbsView`], no parent group consumes the
/// frame, so this wrapper applies the origin itself.
struct WindowAbsView {
    inner: SharedView,
    rect: (i32, i32, i32, i32),
}

impl Drawable for WindowAbsView {
    fn measure(&mut self, w: MeasureSpec, h: MeasureSpec) -> Size {
        let s = Size {
            w: self.rect.2 - self.rect.0,
            h: self.rect.3 - self.rect.1,
        };
        let _ = self.inner.measure(w, h);
        self.inner.0.borrow_mut().view_mut().measured = s;
        s
    }
    fn layout(&mut self, _left: i32, _top: i32) {
        self.inner.layout(self.rect.0, self.rect.1);
    }
    fn draw(&mut self, c: &mut ovelo_ui::Canvas) {
        // Popup windows clip to their window bounds on device — without
        // the clip, undersized frames (the 1x1 measure-scrap family)
        // still paint their full natural-sized content at the origin
        // (z245 remnant).
        c.save();
        c.clip_rect(ovelo_ui::Rect {
            x: self.rect.0,
            y: self.rect.1,
            x1: self.rect.2,
            y1: self.rect.3,
        });
        self.inner.draw(c);
        c.restore();
    }
    fn invalidate(&mut self) {
        self.inner.invalidate();
    }
    fn is_dirty(&self) -> bool {
        self.inner.is_dirty()
    }
    fn measured(&self) -> Size {
        Size {
            w: self.rect.2 - self.rect.0,
            h: self.rect.3 - self.rect.1,
        }
    }
    fn origin(&self) -> (i32, i32) {
        self.inner.origin()
    }
    fn lp(&self) -> (Length, Length) {
        self.inner.lp()
    }
    fn lp_weight(&self) -> f32 {
        self.inner.lp_weight()
    }
    fn lp_margins(&self) -> (i32, i32, i32, i32) {
        self.inner.lp_margins()
    }
    fn lp_gravity(&self) -> i32 {
        self.inner.lp_gravity()
    }
    fn visibility(&self) -> i32 {
        self.inner.visibility()
    }
    fn dex_frame(&self) -> Option<(i32, i32, i32, i32)> {
        Some(self.rect)
    }
    fn dispatch_touch(&mut self, down: bool, x: i32, y: i32) -> bool {
        self.inner.dispatch_touch(down, x, y)
    }
}

/// Same-Rc check for a boxed child vs a dex handle's bound view —
/// matches `SharedView` and `AbsView`-wrapped SharedViews; used by the
/// removeView bridge and addView dedupe.
fn child_matches(b: &mut Box<dyn Drawable>, cv: &Rc<RefCell<GuestView>>) -> bool {
    let Some(a) = b.as_any() else { return false };
    if let Some(sv) = a.downcast_ref::<SharedView>() {
        return Rc::ptr_eq(&sv.0, cv);
    }
    if let Some(av) = a.downcast_ref::<AbsView>() {
        return Rc::ptr_eq(&av.inner.0, cv);
    }
    false
}

/// Host-side state for guest UI: the view-object map plus the
/// [`ViewRootImpl`] the content view hangs off.
pub struct GuestUi {
    /// Window root (`perform_traversals`/`dispatch_touch` driver).
    pub root: ViewRootImpl,
    /// Guest heap handle → bound host view.
    views: HashMap<u32, Rc<RefCell<GuestView>>>,
    /// Fonts for text widgets (and for host-built fallback trees).
    pub fonts: Rc<FontSet>,
    /// Deferred onClick dispatches.
    clicks: ClickQueue,
    /// View handle → registered OnClickListener handle — the closure
    /// captures it opaquely, so GC needs this to keep listeners alive.
    click_listeners: HashMap<u32, u32>,
    /// Dex-view-tree handles → materialized host view. Persistent so
    /// per-view state (pressed, listeners) survives frame rebuilds.
    dex_views: HashMap<u32, Rc<RefCell<GuestView>>>,
    /// Handles materialized solely for popup/dialog overlays. Only this
    /// subset may be pruned when the overlay closes; ordinary dex children
    /// can also be inserted into host-backed trees and must remain
    /// removable through this cache.
    overlay_dex_handles: HashSet<u32>,
    /// Handles that belonged to the last materialized tree — the GL
    /// frame pump must not drive renderers of detached views.
    dex_live: HashSet<u32>,
    /// Last materialized child list per parent — (handle, dex frame)
    /// pairs. A changed set (removal, hide) or a late-arriving frame
    /// must dirty the group or stale pixels / misplaced children
    /// persist.
    dex_kids: HashMap<u32, Vec<KidEntry>>,
    /// The dex view-tree content root last materialized.
    dex_root: u32,
    /// The host view currently mounted as content — remount only when
    /// it differs (a bridge view may replace the materialized one).
    dex_mounted: Option<Rc<RefCell<GuestView>>>,
    /// `vm.view_gen` the mounted tree was materialized against —
    /// re-materialize only when the view store actually changed.
    dex_gen_seen: u64,
    actdbg_last: Option<(u32, u32)>,
    /// `vm.draw_gen` the mounted tree was materialized against —
    /// draw-only invalidation must recapture ops without forcing layout.
    dex_draw_gen_seen: u64,
    /// Dex handles that already received `onAttachedToWindow` — the
    /// callback fires once per attach, like ViewRootImpl's
    /// dispatchAttachedToWindow (fossify views start their data loads
    /// there; without it adapters never populate).
    dex_attached: HashSet<u32>,
    /// Handles awaiting their first `onAttachedToWindow` dispatch —
    /// collected during materialize (the GuestUi borrow is held) and
    /// fired by the frame loop once the borrow is released, since the
    /// callback runs guest code that re-enters bridged host calls.
    attach_pending: Vec<u32>,
    /// True once the guest set a real `GuestView` content view — the
    /// dex-tree renderer must not clobber it.
    guest_content_set: bool,
    /// Per-handle Compose-view probe cache; repeating the class walk for
    /// every non-GL view on every frame dominates media playback CPU.
    compose_cache: HashMap<u32, bool>,
    /// Per-handle GL-renderer probe cache, and the generation at which a
    /// scan found no pumpable GL/Compose view. Idle non-GL apps then skip
    /// this whole per-view scan instead of paying it for every frame.
    gl_cache: HashMap<u32, bool>,
    gl_probe_gen: u64,
    gl_active: bool,
    /// Custom-draw handles captured by the frame pump earlier in this
    /// refresh. Materialize must reuse that recording even when onDraw
    /// self-invalidated, or it replaces the frame before it is shown.
    pump_captured: HashSet<u32>,
    bg_extract_tried: HashSet<u32>,
    /// View constructor bindings deferred because guest code created the
    /// view while this bridge was already borrowed. The queue itself is
    /// outside the GuestUi borrow so the constructor callback can always
    /// enqueue; refresh drains it once host mutations are safe.
    ctor_pending: Rc<RefCell<VecDeque<PendingCtor>>>,
    /// LayoutParams writes re-entered while this bridge is borrowed. The
    /// dex object remains canonical; these are the host mirror updates to
    /// apply once control returns to a `&mut GuestUi` method.
    lp_pending: Rc<RefCell<Vec<PendingLp>>>,
}

type PendingLp = (
    u32,
    Option<Length>,
    Option<Length>,
    f32,
    (i32, i32, i32, i32),
    i32,
);
type CtorMake = Rc<dyn Fn(&GuestUi) -> GuestView>;
type PendingCtor = (u32, CtorMake);

fn ctor_view_for(vm: &Vm, ui: &GuestUi, make: &CtorMake, this: u32) -> GuestView {
    let mut gv = make(ui);
    // Framework constructor references often resolve to an inherited
    // platform owner (`new EditText` reaches `View.<init>`), losing the
    // concrete widget kind. The receiver still knows its real class, so
    // never leave a TextView/ViewGroup subclass bound as a Plain view.
    if matches!(gv, GuestView::Plain(_)) {
        if let Some(desc) = vm.class_descriptor_of(this) {
            if vm.extends_named(&desc, "Button") {
                gv = GuestView::Btn(Button::new(
                    "",
                    16.0,
                    Color::srgb(0x20, 0x20, 0x20),
                    ui.fonts.clone(),
                ));
            } else if vm.extends_named(&desc, "TextView") || vm.extends_named(&desc, "ImageView") {
                gv = GuestView::Text(TextView::new(
                    "",
                    16.0,
                    Color::srgb(0x20, 0x20, 0x20),
                    ui.fonts.clone(),
                ));
            } else if vm.extends_named(&desc, "FrameLayout")
                || vm.extends_named(&desc, "RelativeLayout")
                || vm.extends_named(&desc, "AbsoluteLayout")
                || vm.extends_named(&desc, "ScrollView")
            {
                gv = GuestView::Group(ViewGroup::overlay(Length::MatchParent, Length::MatchParent));
            } else if vm.extends_named(&desc, "ViewGroup") {
                gv = GuestView::Group(ViewGroup::new(Length::MatchParent, Length::WrapContent));
            }
        }
    }
    gv
}

fn argb(c: i32) -> Color {
    Color::from_srgb8((c >> 16) as u8, (c >> 8) as u8, c as u8, (c >> 24) as u8)
}

fn ref_arg(args: &[V], i: usize) -> Result<u32> {
    match args.get(i) {
        Some(V::Ref(h)) if *h != 0 => Ok(*h),
        _ => Err(crate::err("guest.arg.null")),
    }
}

// ---------------------------------------------------------------------
// Dex view-tree materialization — real apps inflate layout xml into the
// VM's view-tree model; these turn each node into a drawable host view.

/// One materialized child: its dex handle plus the `setFrame` rect seen
/// at materialize time (None until dex layout runs — tracking it lets a
/// late frame flip the child into `AbsView` and re-layout).
type KidEntry = (u32, Option<(i32, i32, i32, i32)>);

fn dex_len(l: i32) -> Length {
    match l {
        -1 => Length::MatchParent,
        -2 => Length::WrapContent,
        px => Length::Exact(px),
    }
}

fn make_dex_view(vm: &Vm, info: &ovelo_dexrt::DexViewInfo, fonts: &Rc<FontSet>) -> GuestView {
    let lp = (dex_len(info.lp_w), dex_len(info.lp_h));
    let dark = Color::srgb(0x20, 0x20, 0x20);
    if (info.desc.contains("WebView") || vm.extends_named(&info.desc, "WebView"))
        && info.text.as_deref().is_some_and(|t| !t.is_empty())
    {
        GuestView::Text(TextView::new("", 14.0, dark, fonts.clone()))
    } else if info.desc.contains("NumberPicker") || vm.extends_named(&info.desc, "NumberPicker") {
        // Host-render the wheel as its current center value. Tapping the
        // compact representation advances it in dexrt; the full Android
        // wheel selector is intentionally not reproduced here.
        let mut tv = TextView::new("", 28.0, dark, fonts.clone());
        tv.gravity = 0x11;
        GuestView::Text(tv)
    } else if info.is_group {
        // FrameLayout-style containers (Frame/Relative/Coordinator/
        // DrawerLayout, ConstraintLayout, decor frames…) lay children
        // on top of each other — stacking them vertically pushes every
        // match_parent sibling offscreen and renders a blank window.
        const STACK: &[&str] = &[
            "LinearLayout",
            "LinearLayoutCompat",
            "TabLayout",
            "RecyclerView",
            "ListView",
            "GridView",
            "AdapterView",
            "ScrollView",
            "MenuView",
            "Toolbar",
            "RadioGroup",
            "TableLayout",
        ];
        // Ancestry, not name substring — a custom `MyLayout extends
        // LinearLayout` stacks its children even when its own name
        // doesn't say so.
        let mut g = if STACK.iter().any(|s| vm.extends_named(&info.desc, s)) {
            ViewGroup::new(lp.0, lp.1)
        } else {
            ViewGroup::overlay(lp.0, lp.1)
        };
        g.clip_children = info.clip_children;
        g.scroll_x = info.scroll_x;
        g.scroll_y = info.scroll_y;
        if (info.scroll_x != 0 || info.scroll_y != 0) && std::env::var_os("OVELO_SCROLLDBG").is_some() {
            eprintln!("[scrolldbg] init {} scroll=({},{})", info.desc, info.scroll_x, info.scroll_y);
        }
        g.horizontal = !info.linear_vertical;
        GuestView::Group(g)
    } else if info.desc.contains("CompoundButton")
        || info.desc.contains("CheckBox")
        || info.desc.contains("RadioButton")
        || info.desc.contains("Switch")
        || vm.extends_named(&info.desc, "CompoundButton")
    {
        let mut tv = TextView::new("", 16.0, dark, fonts.clone());
        tv.radio = info.desc.contains("RadioButton")
            || vm.extends_named(&info.desc, "RadioButton");
        GuestView::Text(tv)
    } else if info.desc.contains("Button")
        // R8-minified appcompat renames its widget classes to single
        // letters (`androidx/appcompat/widget/l` IS AppCompatImageButton
        // in kaesekaestchen) — the name substring misses them all, and
        // the buttons fell through to Plain, losing the image lane
        // entirely (invisible person-mode icons). Ancestry resolves
        // through the unminified framework superclass.
        || vm.extends_named(&info.desc, "ImageButton")
        || vm.extends_named(&info.desc, "Button")
    {
        // ImageButton ancestry (incl. appcompat's OverflowMenuButton —
        // a leaf name that doesn't say "ImageButton") falls back to a
        // transparent face instead of the legacy gray chrome.
        let mut btn = Button::new("", 16.0, dark, fonts.clone());
        btn.image_button =
            info.desc.contains("ImageButton") || vm.extends_named(&info.desc, "ImageButton");
        // Seed the image at materialize: the sync update path is the
        // usual transfer lane, but icon buttons whose state never
        // changes after creation (kaesekaestchen's person-mode toggles)
        // can miss it entirely and render empty forever.
        if btn.tv.view.image.is_none() {
            btn.tv.view.image = info.image.clone();
        }
        if std::env::var_os("OVELO_BTNDDBG").is_some() {
            eprintln!("[btndbg] {} image_button={} is_group={} has_img={}", info.desc, btn.image_button, info.is_group, info.image.is_some());
        }
        GuestView::Btn(btn)
    } else if info.text.is_some()
        || info.desc.contains("TextView")
        || info.desc.contains("EditText")
        // Name checks miss TextView descendants whose names don't
        // contain it (`MyTextClock` → TextClock → TextView): a view
        // that gains text later must already be a Text widget.
        || vm.extends_named(&info.desc, "TextView")
    {
        GuestView::Text(TextView::new("", 16.0, dark, fonts.clone()))
    } else {
        if std::env::var_os("OVELO_IMGDRAW").is_some() && info.desc.contains("ImageView") {
            eprintln!("[imgdraw] materialize {} -> Plain image={}", info.desc, info.image.is_some());
        }
        GuestView::Plain({
            let mut v = View::new(
                lp.0,
                lp.1,
                if info.seek.is_some() {
                    Size { w: 120, h: 32 }
                } else {
                    Size::default()
                },
            );
            v.seek = info.seek;
            v.spinner_caret = info.spinner_caret;
            v.ring = info.ring;
            v
        })
    }
}

fn update_dex_view(g: &mut GuestView, info: &ovelo_dexrt::DexViewInfo, dh: u32) {
    // OVELO_FLDCMP (cont.9874): per-field instability census — klondike
    // re-invalidates every view once per traversal; print which field
    // name fired the change, rate-limited per field.
    macro_rules! fldhit {
        ($name:expr) => {
            if std::env::var_os("OVELO_FLDCMP").is_some() {
                use std::sync::atomic::{AtomicU64, Ordering};
                static SEQ: AtomicU64 = AtomicU64::new(0);
                let n = SEQ.fetch_add(1, Ordering::Relaxed);
                if n.is_multiple_of(997) {
                    eprintln!("[fldcmp] h{dh} {} field={}", info.desc, $name);
                }
            }
        };
    }
    let mut changed = false;
    if dh != 0 {
        g.view_mut().dbgh = dh;
    }
    if let GuestView::Btn(b) = g {
        // Stadium encoding: half the measured height at draw time; the
        // renderer clamps larger radii anyway, so a large constant serves.
        let r = if info.corner_radius < 0 { 10_000 } else { info.corner_radius };
        if r > 0 && b.radius != r {
            b.radius = r;
            changed = true;
        }
    }
    // Shape-drawable corner radius applies to every view kind — oval
    // ripple backgrounds on image views paint circles, not boxes.
    if info.corner_radius != 0 {
        let vr = g.view_mut();
        if vr.bg_radius != info.corner_radius {
            vr.bg_radius = info.corner_radius;
            changed = true;
        }
    }
    {
        let vr = g.view_mut();
        if vr.bg_insets != info.bg_insets {
            vr.bg_insets = info.bg_insets;
            changed = true;
        }
        if vr.elevation != info.elevation {
            vr.elevation = info.elevation;
            changed = true;
        }
    }
    {
        let v = g.view_mut();
        let (w, h) = (dex_len(info.lp_w), dex_len(info.lp_h));
        if v.lp_w != w || v.lp_h != h {
            v.lp_w = w;
            v.lp_h = h;
            fldhit!("lp_wh");
            changed = true;
        }
        if v.lp_weight != info.lp_weight {
            v.lp_weight = info.lp_weight;
            fldhit!("lp_weight");
            changed = true;
        }
        if v.lp_margins != info.lp_margins {
            v.lp_margins = info.lp_margins;
            fldhit!("lp_margins");
            changed = true;
        }
        if v.lp_gravity != info.lp_gravity {
            v.lp_gravity = info.lp_gravity;
            fldhit!("lp_gravity");
            changed = true;
        }
        if v.alpha != info.alpha {
            v.alpha = info.alpha;
            fldhit!("alpha");
            changed = true;
        }
        let bg = info.bg_color.map(argb);
        // Positive-only write like the pump lanes (cont.1567): extraction
        // can miss transiently through the mining feedback loop, and
        // writing None here would clobber a background the other lanes
        // already established — dex views that genuinely never have a
        // background keep their default None either way. `bg` itself
        // stays exact for the border/fallback logic below.
        if std::env::var_os("OVELO_BGSYNC").is_some() && info.desc.contains("BottomNavigation") {
            eprintln!("[bgsync] h{dh} {} info.bg_color={:?} host.bg={:?} specified={}", info.desc, info.bg_color, v.background, info.bg_specified);
        }
        if let Some(c) = bg {
            if v.background != Some(c) {
                v.background = Some(c);
                changed = true;
            }
        }
        if v.bg_specified != info.bg_specified {
            v.bg_specified = info.bg_specified;
            changed = true;
        }
        let mut border = info.bg_stroke.map(|(c, w, r)| (argb(c), w, r));
        // A fully transparent captured background paints nothing — treat
        // it as absent so the platform-frame fallback still fires. TIL
        // edit fields carry exactly such a transparent bg: the box is
        // drawn by the TextInputLayout's custom drawable, which the
        // materialize pipeline does not capture (cont.615), leaving the
        // field invisible without the fallback.
        let bg_transparent = matches!(info.bg_color, Some(c) if c as u32 >> 24 == 0);
        let bg_eff = if bg_transparent { None } else { bg };
        if border.is_none() && bg_eff.is_none() && info.desc.contains("EditText") {
            // Platform themes give EditText a visible underline even
            // with no explicit background; without a default the input
            // is invisible when empty. The material-era resting frame
            // (edit_text_material / abc_edit_text_material alike) is a
            // BOTTOM line only — oracle capture comparison (ocelot,
            // ttleditor) shows the full-box outline this fallback used
            // to paint never matches a real device. radius=-2 encodes
            // the bottom-edge-only stroke in the draw lane.
            border = Some((argb(0xFF99_9999u32 as i32), 1, -2));
        }
        if v.background_border != border {
            v.background_border = border;
            changed = true;
        }
        let bg_img_changed = match (&v.background_image, &info.bg_image) {
            (None, None) => false,
            (Some((w, h, px)), Some((w2, h2, px2))) => {
                w != w2 || h != h2 || !std::rc::Rc::ptr_eq(px, px2)
            }
            _ => true,
        };
        if bg_img_changed {
            v.background_image = info.bg_image.clone();
            changed = true;
        }
        let (sx, sy) = info.scale;
        if v.scale_x != sx || v.scale_y != sy {
            v.scale_x = sx;
            v.scale_y = sy;
            changed = true;
        }
        let img_changed = match (&v.image, &info.image) {
            (None, None) => false,
            (Some((w, h, px)), Some((w2, h2, px2))) => {
                w != w2 || h != h2 || !std::rc::Rc::ptr_eq(px, px2)
            }
            _ => true,
        };
        if img_changed {
            if std::env::var_os("OVELO_IMGDRAW").is_some() && info.image.is_some() {
                let dims = info.image.as_ref().map(|(w, h, _)| format!("{w}x{h}")).unwrap_or_default();
                eprintln!("[imgdraw] transfer {} image=Some({dims})", info.desc);
            }
            v.image = info.image.clone();
            changed = true;
        }
        // AOSP ImageView measure: wrap_content resolves through the
        // drawable's intrinsic size — a bare leaf's desired is 0x0 by
        // default, so wrap/wrap icon ImageViews measured to nothing and
        // the CollapsingToolbarLayout's content height collapsed to the
        // toolbar band (the entry-detail compressed-header family,
        // cont.1193). Seed desired from the adopted bitmap dimensions.
        if let Some((iw, ih, _)) = &v.image {
            if *iw > 0 && *ih > 0 {
                let d = crate::view::Size { w: *iw as i32, h: *ih as i32 };
                if v.desired != d {
                    v.desired = d;
                    changed = true;
                }
            }
        }
        if v.padding != info.padding {
            v.padding = info.padding;
            changed = true;
        }
        if v.seek != info.seek {
            v.seek = info.seek;
            changed = true;
        }
        if v.spinner_caret != info.spinner_caret {
            v.spinner_caret = info.spinner_caret;
            changed = true;
        }
        if v.ring != info.ring {
            v.ring = info.ring;
            changed = true;
        }
        if v.scale_type != info.scale_type {
            v.scale_type = info.scale_type;
            changed = true;
        }
    }
    if let GuestView::Group(gr) = g {
        if gr.clip_children != info.clip_children {
            gr.clip_children = info.clip_children;
            gr.invalidate();
        }
        if gr.horizontal != !info.linear_vertical {
            gr.horizontal = !info.linear_vertical;
            gr.invalidate();
        }
        if gr.gravity != info.gravity {
            gr.gravity = info.gravity;
            gr.invalidate();
        }
        if gr.scroll_x != info.scroll_x || gr.scroll_y != info.scroll_y {
            if std::env::var_os("OVELO_SCROLLDBG").is_some() {
                eprintln!("[scrolldbg] sync {} scroll=({},{}) was=({},{})", info.desc, info.scroll_x, info.scroll_y, gr.scroll_x, gr.scroll_y);
            }
            gr.scroll_x = info.scroll_x;
            gr.scroll_y = info.scroll_y;
            gr.invalidate();
        }
    }
    if let Some(tv) = g.text_mut() {
        let hint = info.hint.clone().unwrap_or_default();
        if tv.hint != hint {
            tv.set_hint(hint);
        }
        if let Some(t) = &info.text {
            if tv.text != *t {
                tv.set_text(t.clone());
            }
        }
        if let Some(s) = info.text_size {
            if tv.text_size != s {
                tv.text_size = s;
                tv.set_text(tv.text.clone()); // re-measure at the new size
            }
        }
        if let Some(c) = info.text_color {
            let col = argb(c);
            if tv.color != col {
                tv.color = col;
                tv.invalidate();
            }
        }
        if tv.bold != info.text_bold {
            tv.bold = info.text_bold;
            tv.set_text(tv.text.clone()); // re-measure at the new weight
        }
        if tv.text_weight != info.text_weight {
            tv.text_weight = info.text_weight;
            tv.set_text(tv.text.clone());
        }
        if tv.font_key != info.text_font_key {
            tv.font_key = info.text_font_key;
            tv.set_text(tv.text.clone()); // re-measure in the new face
        }
        if tv.gravity != info.gravity {
            tv.gravity = info.gravity;
            tv.invalidate();
        }
        if tv.max_lines != info.max_lines {
            tv.max_lines = info.max_lines;
            tv.invalidate();
        }
        if tv.ellipsize != info.ellipsize {
            tv.ellipsize = info.ellipsize;
            tv.invalidate();
        }
        if tv.single_line != info.single_line {
            tv.single_line = info.single_line;
            tv.invalidate();
        }
        if tv.checked != info.compound_checked {
            tv.checked = info.compound_checked;
            tv.set_text(tv.text.clone());
        }
        if tv.switch_widget != info.switch_widget {
            tv.switch_widget = info.switch_widget;
            tv.set_text(tv.text.clone());
        }
    }
    if changed {
        g.invalidate();
    }
}

impl GuestUi {
    /// New bridge: empty view map, root at `(w, h)` sharing `fonts`.
    pub fn new(w: i32, h: i32, fonts: Rc<FontSet>) -> Rc<RefCell<Self>> {
        Rc::new(RefCell::new(Self {
            root: ViewRootImpl::new(w, h, fonts.clone()),
            views: HashMap::new(),
            fonts,
            clicks: Rc::new(RefCell::new(VecDeque::new())),
            click_listeners: HashMap::new(),
            dex_views: HashMap::new(),
            overlay_dex_handles: HashSet::new(),
            dex_live: HashSet::new(),
            dex_kids: HashMap::new(),
            dex_root: 0,
            dex_mounted: None,
            dex_gen_seen: u64::MAX,
            actdbg_last: None,
            dex_draw_gen_seen: u64::MAX,
            dex_attached: HashSet::new(),
            attach_pending: Vec::new(),
            guest_content_set: false,
            compose_cache: HashMap::new(),
            gl_cache: HashMap::new(),
            gl_probe_gen: u64::MAX,
            gl_active: false,
            pump_captured: HashSet::new(),
            bg_extract_tried: HashSet::new(),
            ctor_pending: Rc::new(RefCell::new(VecDeque::new())),
            lp_pending: Rc::new(RefCell::new(Vec::new())),
        }))
    }

    /// Apply LayoutParams mirror updates queued by reentrant setters.
    fn drain_pending_layout_params(&mut self) {
        let q = self.lp_pending.clone();
        let pending: Vec<PendingLp> = q.borrow_mut().drain(..).collect();
        for (this, w, h, weight, margins, gravity) in pending {
            let Some(rc) = self.views.get(&this).cloned() else {
                continue;
            };
            let mut g = rc.borrow_mut();
            let v = g.view_mut();
            if let Some(w) = w {
                v.lp_w = w;
            }
            if let Some(h) = h {
                v.lp_h = h;
            }
            v.lp_weight = weight;
            v.lp_margins = margins;
            v.lp_gravity = gravity;
            v.invalidate();
        }
    }

    /// Bind views whose constructors ran while the bridge was borrowed.
    /// Without this, a programmatically created embedded Compose view is
    /// present in the dex tree but has no host view object for the frame
    /// pump, so its composition never records draw operations.
    pub fn drain_pending_ctors(&mut self, vm: &Vm) {
        let q = self.ctor_pending.clone();
        while let Some((this, make)) = q.borrow_mut().pop_front() {
            let upgrade = self
                .views
                .get(&this)
                .map(|rc| matches!(*rc.borrow(), GuestView::Plain(_)))
                .unwrap_or(false);
            if upgrade || !self.views.contains_key(&this) {
                // One handle must own exactly one mirror instance
                // (cont.10548k-m): a materialize-first handle already has a
                // mounted dex_views instance — reusing it keeps the mounted
                // tree and the bridge resolution converged. Creating a
                // second instance here split the RecyclerView mirror into an
                // empty content-tree shell and a populated but disconnected
                // one (apk.editor's rows never painted).
                if let Some(existing) = self.dex_views.get(&this) {
                    if !upgrade {
                        self.views.insert(this, existing.clone());
                        continue;
                    }
                }
                let mut gv = ctor_view_for(vm, self, &make, this);
                gv.view_mut().dbgh = this;
                self.views.insert(this, Rc::new(RefCell::new(gv)));
            }
        }
    }

    /// Mirror a dex-dispatched scroll offset into a programmatic host
    /// view. Dex-materialized trees already resync this state through
    /// `update_dex_view`; host-backed content needs the direct write.
    pub fn apply_scroll_state(&mut self, h: u32, sx: i32, sy: i32) {
        for rc in [self.views.get(&h), self.dex_views.get(&h)]
            .into_iter()
            .flatten()
        {
            if let GuestView::Group(g) = &mut *rc.borrow_mut() {
                if g.scroll_x != sx || g.scroll_y != sy {
                    g.scroll_x = sx;
                    g.scroll_y = sy;
                    g.invalidate();
                }
            }
        }
    }

    /// `(listener, view)` pairs queued by click listeners — pump them
    /// through `Vm::call_virtual(l, "onClick", &[Ref(v)])` after touch
    /// dispatch (not inside it, which would re-enter the VM).
    pub fn drain_clicks(&self) -> Vec<(u32, u32)> {
        self.clicks.borrow_mut().drain(..).collect()
    }

    /// Dex handles awaiting `onAttachedToWindow`, collected during
    /// materialize. The caller dispatches them via
    /// `vm.call_virtual(h, "onAttachedToWindow", &[])` after releasing
    /// the GuestUi borrow — the callback re-enters bridged host calls.
    pub fn take_attach_pending(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.attach_pending)
    }

    /// Every guest heap handle the UI keeps alive — GC roots for
    /// `Vm::collect_garbage`: bound views, materialized dex views and
    /// their child lists, the dex root, and queued click targets.
    pub fn guest_handles(&self) -> Vec<u32> {
        let mut v: Vec<u32> = self.views.keys().copied().collect();
        v.extend(self.dex_views.keys().copied());
        v.extend(self.dex_kids.keys().copied());
        v.extend(
            self.dex_kids
                .values()
                .flat_map(|kids| kids.iter().map(|(h, _)| *h)),
        );
        v.push(self.dex_root);
        v.extend(self.clicks.borrow().iter().flat_map(|(a, b)| [*a, *b]));
        v.extend(self.click_listeners.keys().copied());
        v.extend(self.click_listeners.values().copied());
        v
    }

    /// The host view bound to a guest heap handle.
    pub fn view(&self, h: u32) -> Option<Rc<RefCell<GuestView>>> {
        self.views.get(&h).cloned()
    }

    /// Register every bridged framework method on `vm`. Unreferenced
    /// methods simply don't register (the app never calls them).
    pub fn register(ui: &Rc<RefCell<Self>>, vm: &mut Vm) {
        // Compose's InlineClassHelperKt.throwIllegalArgumentException is
        // the require() inside DrawScope.inset — PainterNode can hand a
        // painter an Unspecified/negative size (degenerate layout while
        // the composition is still settling), and letting it throw
        // aborts the ENTIRE dispatchDraw traversal, leaving a black
        // screen. A silent return lets the frame finish; the offending
        // painter just draws nothing.
        let _ = vm.register_host(
            "Landroidx/compose/ui/graphics/InlineClassHelperKt;",
            "throwIllegalArgumentException",
            "(Ljava/lang/String;)V",
            Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
                if dbg_flag("OVELO_COMPOSEDBG") {
                    let msg = match a.first() {
                        Some(V::Ref(h)) => match vm.heap().get(*h) {
                            Some(ovelo_dexrt::Obj::Str(s)) => s.clone(),
                            _ => format!("{:?}", a.first()),
                        },
                        other => format!("{other:?}"),
                    };
                    eprintln!("[composedbg] suppressed compose error: {msg}");
                }
                Ok(None)
            })) as HostCall,
        );
        // ContextThemeWrapper constructor emulation: the class is host-only,
        // so dex `new ContextThemeWrapper(base, overlayRes)` never runs any
        // interception — the wrapper used to materialize with neither a base
        // context nor its overlay theme, which dropped every
        // materialThemeOverlay wrapping in material3 widget constructors on
        // the floor (the invisible EFAB label lane, cont.6597). Record both
        // pseudo-fields exactly like the dexrt "<init>" arm does for the
        // dex-subclass super-chain path.
        for proto in [
            "(Landroid/content/Context;I)V",
            "(Landroid/content/Context;Landroid/content/res/Resources$Theme;)V",
            "()V",
        ] {
            let _ = vm.register_host(
                "Landroid/view/ContextThemeWrapper;",
                "<init>",
                proto,
                Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
                    if dbg_flag("OVELO_TCDBG") {
                        eprintln!("[tcin] CTW-hostinit this={:?} argc={} arg1={:?} arg2={:?}", a.first(), a.len(), a.get(1), a.get(2));
                    }
                    if let (Some(V::Ref(this)), Some(base)) =
                        (a.first().copied(), a.get(1).copied())
                    {
                        ovelo_dexrt::pseudo_set(vm, this, ovelo_dexrt::P_CONTEXT, base);
                    }
                    if let (Some(V::Ref(this)), Some(V::I32(res_id))) =
                        (a.first().copied(), a.get(2).copied())
                    {
                        if res_id != 0 {
                            if ovelo_dexrt::dbg_flag_pub("OVELO_TCDBG") {
                                eprintln!("[tcin] CTW-record-host this={this} res={res_id:#x}");
                            }
                            ovelo_dexrt::pseudo_set(vm, this, ovelo_dexrt::P_THEME_ID, V::I32(res_id));
                        }
                    }
                    if let (Some(V::Ref(this)), Some(V::Ref(theme_obj))) =
                        (a.first().copied(), a.get(2).copied())
                    {
                        if theme_obj != 0 {
                            ovelo_dexrt::transfer_theme_overlays_to_context(vm, theme_obj, this);
                        }
                    }
                    Ok(None)
                })) as HostCall,
            );
        }
        // JsonReader constructor emulation: android.util.JsonReader is a
        // host-only framework class, so dex `new JsonReader(reader)` never
        // fires the dexrt "<init>" interception — the parse never ran and
        // every reader method answered void (catgenerator's AvatarPartDb
        // asset parse dying in onCreate). The construction logic itself
        // lives in dexrt shared with the dispatch arm.
        let _ = vm.register_host(
            "Landroid/util/JsonReader;",
            "<init>",
            "(Ljava/io/Reader;)V",
            Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
                if let Some(V::Ref(this)) = a.first().copied() {
                    ovelo_dexrt::jsonreader_construct(
                        vm,
                        this,
                        a.get(1).copied().unwrap_or(V::Ref(0)),
                    );
                }
                Ok(None)
            })) as HostCall,
        );
        // Framework widget constructor emulation (cont.6746): dex-material
        // widgets (MaterialButton/EFAB chain) super-call the framework
        // constructor with the WRAPPED context — but host-only framework
        // constructors never fire the dexrt "<init>" interception, so the
        // context/attrs/defStyle triple vanished at the framework boundary:
        // no P_CONTEXT seeding (every context-aware theme lane blind) and
        // no constructor-time style extraction (apply_ctor_style never ran
        // — zero CTORDBG seeds boot-wide). Registering emulation for the
        // framework classes androidx/material widgets directly extend
        // captures the wrapped context exactly like the device — but ONLY
        // for classes the GuestUi `ctor` bridge below does not also
        // register: the bridge registers the same protos later and its
        // `hosts` overwrite wins, leaving the emulation dead for
        // View/TextView/EditText/ImageView/Button/ViewGroup/LinearLayout
        // (cont.6785: this is why zero seeds ever appeared for the
        // MaterialButton/EFAB chain — its Button.<init> invoke reached
        // the bridge, which did none of the construction-time work; the
        // bridge now does it directly).
        let ctor_emu_classes: &[&str] = if std::env::var("OVELO_NO_CTOR_EMU").is_ok() {
            &[]
        } else {
            &[
            "Landroid/widget/ImageButton;",
            "Landroid/widget/CheckBox;",
            "Landroid/widget/RadioButton;",
            "Landroid/widget/CompoundButton;",
            "Landroid/widget/ProgressBar;",
            "Landroid/widget/SeekBar;",
            ]
        };
        for class in ctor_emu_classes {
            for proto in [
                "(Landroid/content/Context;)V",
                "(Landroid/content/Context;Landroid/util/AttributeSet;)V",
                "(Landroid/content/Context;Landroid/util/AttributeSet;I)V",
                "(Landroid/content/Context;Landroid/util/AttributeSet;II)V",
            ] {
                let rc = vm.register_host(
                    class,
                    "<init>",
                    proto,
                    Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
                        if let (Some(V::Ref(this)), Some(V::Ref(c))) =
                            (a.first().copied(), a.get(1).copied())
                        {
                            if this != 0 && c != 0 && ovelo_dexrt::pseudo_get(vm, this, ovelo_dexrt::P_CONTEXT).is_none() {
                                ovelo_dexrt::pseudo_set(vm, this, ovelo_dexrt::P_CONTEXT, V::Ref(c));
                            }
                        }
                        if let (Some(V::Ref(this)), Some(V::Ref(at))) =
                            (a.first().copied(), a.get(2).copied())
                        {
                            if this != 0 && at != 0 && ovelo_dexrt::pseudo_get(vm, this, ovelo_dexrt::P_ATTRS).is_none() {
                                ovelo_dexrt::pseudo_set(vm, this, ovelo_dexrt::P_ATTRS, V::Ref(at));
                            }
                        }
                        if dbg_flag("OVELO_CTORRES") {
                            if let Some(V::Ref(this)) = a.first().copied() {
                                if this != 0 {
                                    eprintln!("[ctorres] CLOSURE-FIRE h{this} len={}", a.len());
                                }
                            }
                        }
                        // Constructor-style extraction is opt-in (cont.6748):
                        // seeding padding/minHeight/textSize from defStyle
                        // extraction measurably regresses sudoku's main menu
                        // (RatingBar measure chain balloons the wrapping
                        // ConstraintLayout by 31px; canonical-sweep pixel
                        // regression), so it stays behind OVELO_CTOR_STYLE
                        // until extraction fidelity is validated against
                        // device behavior. Context/attrs seeding above is
                        // load-bearing and stays default-on.
                        if let Some(V::Ref(this)) = a.first().copied() {
                            if this != 0 {
                                ovelo_dexrt::seed_ctor_style_ids(vm, this, a);
                                ovelo_dexrt::seed_ctor_view_id(vm, this, a);
                            }
                        }
                        if std::env::var("OVELO_CTOR_STYLE").is_ok() {
                            if let Some(V::Ref(this)) = a.first().copied() {
                                if this != 0 {
                                    ovelo_dexrt::apply_ctor_style(vm, this, a);
                                }
                            }
                        }
                        Ok(None)
                    })) as HostCall,
                );
                if dbg_flag("OVELO_CTORDBG") {
                    eprintln!("[ctordbg] reg {class} {proto} rc={rc:?}");
                }
            }
        }
        // Fragment host callbacks are only partially modeled; once a
        // fragment transaction reaches onGetLayoutInflater, returning
        // null makes every fragment onCreateView fault before it can
        // inflate even though the activity's inflater works.
        let fragment_inflater_registered = vm.register_host(
            "Landroidx/fragment/app/Fragment;",
            "onGetLayoutInflater",
            "(Landroid/os/Bundle;)Landroid/view/LayoutInflater;",
            Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
                let fragment = match a.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                if fragment != 0 {
                    let real = vm.call_exact_direct(
                        fragment,
                        "Landroidx/fragment/app/Fragment;",
                        "onGetLayoutInflater",
                        "(Landroid/os/Bundle;)Landroid/view/LayoutInflater;",
                        a.get(1).copied().as_slice(),
                    )?;
                    if !matches!(real, Some(V::Ref(0)) | None) {
                        return Ok(real);
                    }
                }
                let activity = vm.current_activity();
                let ctx = (activity != 0).then_some(V::Ref(activity));
                Ok(Some(vm.layout_inflater(ctx)))
            })) as HostCall,
        );
        if dbg_flag("OVELO_VIEWDBG") {
            eprintln!("[viewdbg] fragment inflater host={fragment_inflater_registered:?}");
        }
        // The cooperative VM can deliver a frame callback while a Compose
        // apply pass is still unwinding host view operations. Modern Compose
        // treats the resulting pending-modification drain as a fatal internal
        // error; on Android's strictly serialized UI thread that ordering does
        // not occur. Keep the drained state and continue instead of tearing
        // down the whole composition for a scheduling artifact.
        let _ = vm.register_host(
            "Landroidx/compose/runtime/ComposerKt;",
            "composeImmediateRuntimeError",
            "(Ljava/lang/String;)V",
            Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
                if dbg_flag("OVELO_COMPOSEDBG") {
                    let msg = match a.first() {
                        Some(V::Ref(h)) => match vm.heap().get(*h) {
                            Some(ovelo_dexrt::Obj::Str(s)) => s.clone(),
                            _ => format!("{:?}", a.first()),
                        },
                        other => format!("{other:?}"),
                    };
                    eprintln!("[composedbg] suppressed compose error: {msg}");
                }
                Ok(None)
            })) as HostCall,
        );
        // ---- constructors -------------------------------------------------
        Self::ctor(ui, vm, "Landroid/view/View;", |_ui| {
            GuestView::Plain(View::new(
                Length::WrapContent,
                Length::WrapContent,
                Size::default(),
            ))
        });
        for cls in [
            "Landroid/widget/TextView;",
            "Landroid/widget/EditText;",
            "Landroid/widget/ImageView;",
        ] {
            Self::ctor(ui, vm, cls, |ui| {
                GuestView::Text(TextView::new(
                    "",
                    16.0,
                    Color::srgb(0x20, 0x20, 0x20),
                    ui.fonts.clone(),
                ))
            });
        }
        Self::ctor(ui, vm, "Landroid/widget/Button;", |ui| {
            GuestView::Btn(Button::new(
                "",
                16.0,
                Color::srgb(0x20, 0x20, 0x20),
                ui.fonts.clone(),
            ))
        });
        Self::ctor(ui, vm, "Landroid/view/ViewGroup;", |_ui| {
            GuestView::Group(ViewGroup::new(Length::MatchParent, Length::WrapContent))
        });
        Self::ctor(ui, vm, "Landroid/widget/LinearLayout;", |_ui| {
            let mut g = ViewGroup::new(Length::MatchParent, Length::WrapContent);
            g.horizontal = true;
            GuestView::Group(g)
        });
        Self::on(
            ui,
            vm,
            "Landroid/widget/LinearLayout;",
            "setOrientation",
            "(I)V",
            |ui, _vm, a| {
                let this = ref_arg(a, 0)?;
                let vertical = matches!(a.get(1), Some(V::I32(v)) if *v != 0);
                _vm.set_linear_orientation(this, vertical as i32);
                if let Some(rc) = ui.views.get(&this).cloned() {
                    if let GuestView::Group(g) = &mut *rc.borrow_mut() {
                        g.horizontal = !vertical;
                        g.invalidate();
                    }
                }
                Ok(None)
            },
        );
        // Stacking groups — children overlap rather than flow.
        for cls in [
            "Landroid/widget/FrameLayout;",
            "Landroid/widget/RelativeLayout;",
            "Landroid/widget/AbsoluteLayout;",
            "Landroid/widget/ScrollView;",
            "Landroid/widget/HorizontalScrollView;",
        ] {
            let relative = cls == "Landroid/widget/RelativeLayout;";
            Self::ctor(ui, vm, cls, move |_ui| {
                let mut g = ViewGroup::overlay(Length::MatchParent, Length::MatchParent);
                g.relative = relative;
                GuestView::Group(g)
            });
        }

        // ---- ViewGroup.addView / removeView -------------------------------
        // `addViewInLayout` shares the bridge: AOSP semantics differ
        // only in skipping measure/layout, which our tree re-runs each
        // pump anyway. Apps inflate children through it directly
        // (fossify documents' ViewPager did) — an unregistered call
        // attached children parent_att=0 and they never drew.
        for cls in [
            "Landroid/view/ViewGroup;",
            "Landroid/widget/LinearLayout;",
            "Landroid/widget/FrameLayout;",
            "Landroid/widget/RelativeLayout;",
            "Landroid/widget/AbsoluteLayout;",
            "Landroid/widget/ScrollView;",
            "Landroid/widget/HorizontalScrollView;",
        ] {
            for (name, sig) in [
                ("addView", "(Landroid/view/View;)V"),
                ("addView", "(Landroid/view/View;I)V"),
                (
                    "addView",
                    "(Landroid/view/View;ILandroid/view/ViewGroup$LayoutParams;)V",
                ),
                (
                    "addView",
                    "(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)V",
                ),
                (
                    "addView",
                    "(Landroid/view/View;ILandroid/view/ViewGroup$LayoutParams;Z)V",
                ),
                ("addViewInLayout", "(Landroid/view/View;)V"),
                ("addViewInLayout", "(Landroid/view/View;I)V"),
                (
                    "addViewInLayout",
                    "(Landroid/view/View;ILandroid/view/ViewGroup$LayoutParams;)V",
                ),
                (
                    "addViewInLayout",
                    "(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)V",
                ),
                (
                    "addViewInLayout",
                    "(Landroid/view/View;ILandroid/view/ViewGroup$LayoutParams;Z)V",
                ),
                // Some androidx/internal helpers declare the boolean
                // overload with a boolean return.
                (
                    "addView",
                    "(Landroid/view/View;ILandroid/view/ViewGroup$LayoutParams;Z)Z",
                ),
                (
                    "addViewInLayout",
                    "(Landroid/view/View;ILandroid/view/ViewGroup$LayoutParams;Z)Z",
                ),
                // RecyclerView attaches every visible row through
                // attachViewToParent — bridge it or bridged groups
                // render empty lists. Transient scrap views that
                // also pass through are re-removed by
                // detachViewFromParent (registered below).
                (
                    "attachViewToParent",
                    "(Landroid/view/View;ILandroid/view/ViewGroup$LayoutParams;)V",
                ),
            ] {
                Self::on_rc(ui, vm, cls, name, sig, move |ui, vm, a| {
                    let this = ref_arg(a, 0)?;
                    let child = ref_arg(a, 1)?;
                    if std::env::var_os("OVELO_OBSDBG").is_some() && name == "attachViewToParent" {
                        eprintln!("[obsdbg] bridge attachViewToParent this=h{this} child=h{child}");
                    }
                    // Boolean-returning overloads must produce a value
                    // — `Ok(None)` is void and aborts the caller with
                    // dexrt.result.void.
                    let z_ret = if sig.ends_with(")Z") {
                        Some(V::I32(1))
                    } else {
                        None
                    };
                    // Overloads differ after the child arg: LayoutParams is
                    // the last Ref; the index is the first non-negative I32
                    // (the dex arm parses them the same way).
                    let lp = a[2.min(a.len())..]
                        .iter()
                        .rev()
                        .find(|x| matches!(x, V::Ref(h) if *h != 0))
                        .copied();
                    // The index is the int right after the child — except
                    // the (View,w,h) dimensions overload, which has two
                    // ints and no LayoutParams. The (V,I,LP,Z) overload's
                    // trailing boolean must not count as a second int.
                    let ints = a[2.min(a.len())..]
                        .iter()
                        .filter(|x| matches!(x, V::I32(_)))
                        .count();
                    let idx = if lp.is_none() && ints >= 2 {
                        None
                    } else {
                        match a.get(2) {
                            Some(V::I32(i)) if *i >= 0 => Some(*i as usize),
                            _ => None,
                        }
                    };
                    // Dex-side bookkeeping first: registered overloads
                    // intercept the invoke, so `attach_at` never runs
                    // unless the bridge does it — parent/attach mark,
                    // LP resolution and onViewAdded all live there.
                    // Runs outside the ui borrow: onViewAdded is guest
                    // code and re-enters bridged methods.
                    // A retried bridge call skips dex bookkeeping the
                    // builtin fallback already did for this invocation:
                    // re-running would re-fire onViewAdded and
                    // re-append an indexless child, moving it past
                    // siblings added meanwhile. Fresh calls (including
                    // legit re-attaches that move the child) always run.
                    if !(vm.host_retrying() && vm.view_parent_of(child) == Some(this)) {
                        vm.view_tree_attach_at(
                            this,
                            child,
                            idx,
                            lp,
                            !matches!(name, "attachViewToParent" | "attachViewToParentInLayout"),
                        );
                    }
                    // Bridged parents adopt dex-view-tree children too —
                    // materialize them so e.g. ViewPager2's empty
                    // FrameLayout still hosts inflated content.
                    // Look up then materialize in two statements — the
                    // `or_else` closure would run `borrow_mut` while the
                    // `borrow` temporary is still live and panic.
                    let mut cv = ui
                        .try_borrow()
                        .ok()
                        .and_then(|ui| ui.views.get(&child).cloned());
                    if cv.is_none() {
                        cv = ui
                            .try_borrow_mut()
                            .ok()
                            .and_then(|mut ui| ui.materialize_dex(vm, child));
                    }
                    let Some(cv) = cv else {
                        return Ok(z_ret);
                    };
                    // Dex-materialized parents live in `dex_views`,
                    // bridged `new` parents in `views` — a parent of
                    // either kind must accept the child or rows added
                    // to a dex group (RecyclerView's attachViewToParent)
                    // orphan the whole subtree.
                    let Some(rc) = ui.try_borrow().ok().and_then(|ui| {
                        ui.views
                            .get(&this)
                            .cloned()
                            .or_else(|| ui.dex_views.get(&this).cloned())
                    }) else {
                        return Ok(z_ret);
                    };
                    let Ok(mut g) = rc.try_borrow_mut() else {
                        return Ok(z_ret);
                    };
                    let GuestView::Group(gr) = &mut *g else {
                        return Ok(z_ret);
                    };
                    let effective_lp = vm.view_layout_params(child).map(V::Ref).or(lp);
                    if let Some(V::Ref(lp)) = effective_lp {
                        let (w, h) = vm.layout_params_dims(lp);
                        let mut c = cv.borrow_mut();
                        let v = c.view_mut();
                        if let Some(w) = w {
                            v.lp_w = Length::from_aosp(w);
                        }
                        if let Some(h) = h {
                            v.lp_h = Length::from_aosp(h);
                        }
                        v.lp_weight = vm.layout_params_weight(lp);
                        v.lp_margins = vm.layout_params_margins(lp);
                        v.lp_gravity = vm.layout_params_gravity(lp);
                        drop(c);
                    }
                    // Dedupe a re-added child (move, not duplicate) — the
                    // dex side does the same in attach_at.
                    if let Some(old) = gr.children.iter_mut().position(|b| child_matches(b, &cv)) {
                        gr.children.remove(old);
                    }
                    // A degenerate dex frame (never laid out — the common
                    // case at attach time, since inflation attaches before
                    // any layout pass) must NOT freeze the child into an
                    // AbsView: its 0x0 rect would win every future measure
                    // and pin the child at the parent origin — the
                    // top-left overlap collapse. Host-measure it instead.
                    let boxed: Box<dyn Drawable> = match vm.dex_view_frame(child) {
                        Some((l, t, r, b)) if r > l && b > t => {
                            Box::new(AbsView {
                                inner: SharedView(cv),
                                rect: (l, t, r, b),
                            })
                        }
                        _ => Box::new(SharedView(cv)),
                    };
                    // Place at the dex child index when dex bookkeeping
                    // already ran (fresh attach_at or a retried call the
                    // builtin fallback handled): siblings added between
                    // the original call and the retry would otherwise
                    // shift this child past its dex position.
                    match vm.view_child_index(this, child).or(idx) {
                        Some(i) if i <= gr.children.len() => gr.children.insert(i, boxed),
                        _ => gr.children.push(boxed),
                    }
                    gr.view.invalidate();
                    Ok(z_ret)
                });
            }
            for (name, notify, sigs) in [
                ("removeView", true, vec!["(Landroid/view/View;)V", "(I)V"]),
                ("removeViewInLayout", true, vec!["(Landroid/view/View;)V"]),
                ("removeViewAt", true, vec!["(I)V"]),
                (
                    "detachViewFromParent",
                    false,
                    vec!["(Landroid/view/View;)V", "(I)V"],
                ),
            ] {
                for sig in sigs {
                    Self::on_rc(ui, vm, cls, name, sig, move |ui, vm, a| {
                        let this = ref_arg(a, 0)?;
                        // Child by ref arg, else by index into the dex
                        // child list (it still reflects the pre-remove
                        // state — the dex bookkeeping runs below).
                        let child = match ref_arg(a, 1) {
                            Ok(c) => Some(c),
                            Err(_) => match a.get(1).copied() {
                                Some(V::I32(i)) if i >= 0 => vm
                                    .dex_view(this)
                                    .and_then(|i0| i0.children.get(i as usize).copied()),
                                _ => None,
                            },
                        };
                        let Some(child) = child else {
                            return Ok(None);
                        };
                        // Dex bookkeeping: registered overloads intercept
                        // the invoke, so the bridge must run detach —
                        // outside the ui borrow since onViewRemoved is
                        // guest code re-entering bridged methods.
                        vm.view_tree_detach(this, child, notify);
                        // Guest detach callbacks can run while the frame pump
                        // already holds the UI bridge. The dex tree has been
                        // updated above, so the next refresh can rebuild the
                        // host side; skipping only this eager physical removal
                        // is preferable to panicking across the reentrant call.
                        let Ok(ui) = ui.try_borrow() else {
                            return Ok(None);
                        };
                        let Some(cv) = ui
                            .views
                            .get(&child)
                            .cloned()
                            .or_else(|| ui.dex_views.get(&child).cloned())
                        else {
                            return Ok(None);
                        };
                        let Some(rc) = ui
                            .views
                            .get(&this)
                            .cloned()
                            .or_else(|| ui.dex_views.get(&this).cloned())
                        else {
                            return Ok(None);
                        };
                        let mut g = rc.borrow_mut();
                        let GuestView::Group(gr) = &mut *g else {
                            return Ok(None);
                        };
                        if let Some(i) = gr.children.iter_mut().position(|b| child_matches(b, &cv))
                        {
                            gr.children.remove(i);
                            gr.view.invalidate();
                        }
                        Ok(None)
                    });
                }
            }
            Self::on_rc(ui, vm, cls, "removeAllViews", "()V", |ui, vm, a| {
                let this = ref_arg(a, 0)?;
                for c in vm
                    .dex_view(this)
                    .map(|i| i.children.clone())
                    .unwrap_or_default()
                {
                    vm.view_tree_detach(this, c, true);
                }
                if let Some(rc) = ui.try_borrow().ok().and_then(|ui| {
                    ui.views
                        .get(&this)
                        .cloned()
                        .or_else(|| ui.dex_views.get(&this).cloned())
                }) {
                    if let Ok(mut g) = rc.try_borrow_mut() {
                        if let GuestView::Group(gr) = &mut *g {
                            gr.children.clear();
                            gr.view.invalidate();
                        }
                    }
                }
                Ok(None)
            });
        }

        // ---- Activity.setContentView -------------------------------------
        Self::on_rc(
            ui,
            vm,
            "Landroid/app/Activity;",
            "setContentView",
            "(Landroid/view/View;)V",
            |ui, vm, a| {
                let v = ref_arg(a, 1)?;
                let activity = ref_arg(a, 0)?;
                // Dex-side bookkeeping (attach, content-frame registration)
                // runs for bridged views too — the GL attach gate and the
                // dex view tree both need it. Outside the ui borrow:
                // inflation and onViewAdded are guest code.
                vm.view_set_content(activity, v);
                let Ok(mut ui) = ui.try_borrow_mut() else {
                    return Ok(None);
                };
                if let Some(cv) = ui.views.get(&v).cloned() {
                    // Ordinary framework containers may be host-bridged
                    // simply because the guest constructed them with
                    // `new`, but their children are still authoritative
                    // in the dex view tree. Treating them as a wholesale
                    // host-backed content replacement hides adapter rows
                    // and inflated descendants; reserve that replacement
                    // path for custom/non-container content views.
                    let cls = vm.dbg_class_of(v);
                    // Group-ness decides, not a class list: ANY ViewGroup
                    // descendant — framework or custom dex — keeps its
                    // children authoritative in the dex view tree. The
                    // hardcoded five-class check misclassified every
                    // custom dex container (and CoordinatorLayout et al)
                    // as a wholesale host replacement, hiding the entire
                    // descendant tree: the windowed-clean-draw lane —
                    // healthy dex trees, blank windows (cont.10543q).
                    let framework_container = vm.extends_named(&cls, "ViewGroup");
                    if !framework_container {
                        ui.guest_content_set = true;
                        if viewdbg() {
                            eprintln!("[viewdbg] guest_content_set via bridged h{v}");
                        }
                        ui.root.set_content_view(Box::new(SharedView(cv)));
                    } else if viewdbg() {
                        eprintln!("[viewdbg] bridged container h{v} uses dex tree");
                    }
                }
                Ok(None)
            },
        );

        // ---- shared View setters ------------------------------------------
        let lp_pending = ui.borrow().lp_pending.clone();
        for cls in [
            "Landroid/view/View;",
            "Landroid/view/ViewGroup;",
            "Landroid/widget/TextView;",
            "Landroid/widget/Button;",
            "Landroid/widget/LinearLayout;",
            "Landroid/widget/FrameLayout;",
            "Landroid/widget/RelativeLayout;",
            "Landroid/widget/AbsoluteLayout;",
            "Landroid/widget/ScrollView;",
            "Landroid/widget/HorizontalScrollView;",
        ] {
            Self::on(ui, vm, cls, "setBackgroundColor", "(I)V", |ui, vm, a| {
                let this = ref_arg(a, 0)?;
                let raw = match a.get(1) {
                    Some(V::I32(c)) => *c,
                    _ => return Err(crate::err("guest.arg.type")),
                };
                // Record regardless of materialization state: the direct
                // host write below is otherwise reverted by the next
                // update_dex_view sync, which rebuilds `background` from
                // dex extraction (P_BGCOLOR) — with the store missing, the
                // manually-painted color silently reverted to none
                // (fossify decorView night background, cont.1543).
                ovelo_dexrt::pseudo_set(vm, this, ovelo_dexrt::P_BGCOLOR, V::I32(raw));
                ovelo_dexrt::pseudo_remove(vm, this, ovelo_dexrt::P_BGRES);
                // AOSP View.setBackgroundColor literally installs a
                // ColorDrawable as the background — getBackground() then
                // returns it and callers mutate it in place (sudoq's
                // gesture overlay dims the board through
                // `getBackground().setAlpha`). Removing the drawable slot
                // regressed that contract to a null return.
                let dh = vm.alloc_host(
                    "Landroid/graphics/drawable/ColorDrawable;",
                    ovelo_dexrt::HostState::Empty,
                );
                ovelo_dexrt::pseudo_set(vm, dh, ovelo_dexrt::P_DRAW_COLOR, V::I32(raw));
                ovelo_dexrt::pseudo_set(vm, this, ovelo_dexrt::P_BACKGROUND_DRAWABLE, V::Ref(dh));
                let Some(rc) = ui.views.get(&this).cloned() else {
                    return Ok(None);
                };
                let color = argb(raw);
                rc.borrow_mut().view_mut().background = Some(color);
                rc.borrow_mut().view_mut().invalidate();
                Ok(None)
            });
            Self::on(ui, vm, cls, "setVisibility", "(I)V", |ui, vm, a| {
                let this = ref_arg(a, 0)?;
                let vis = match a.get(1) {
                    Some(V::I32(v)) => *v,
                    _ => return Err(crate::err("guest.arg.type")),
                };
                // AOSP short-circuit: re-asserting unchanged visibility
                // must not invalidate — dex code defensively re-asserts
                // visibility each measure pass, feeding an
                // invalidate-measure loop (view.rs arm semantics). The
                // skip is only sound when the HOST side already agrees —
                // VM-internal writers (update_adapter_empty_state) set
                // P_VIS directly without reaching ui.views, so comparing
                // P_VIS alone would strand the host view in a stale
                // visibility state forever.
                let rc = ui.views.get(&this).cloned();
                let host_agrees = rc
                    .as_ref()
                    .map(|rc| rc.borrow().view().visibility == vis)
                    .unwrap_or(false);
                let unchanged = ovelo_dexrt::pseudo_get(vm, this, ovelo_dexrt::P_VIS)
                    == Some(V::I32(vis))
                    && host_agrees;
                ovelo_dexrt::pseudo_set(vm, this, ovelo_dexrt::P_VIS, V::I32(vis));
                if std::env::var_os("OVELO_VISDBG").is_some() {
                    let cls = vm.dbg_class_of(this);
                    let hit = rc.is_some();
                    eprintln!("[visdbg] fw-override h{this} {cls} vis={vis} uiviews_hit={hit}");
                }
                if !unchanged {
                    // A visibility flip is a layout-affecting change: the
                    // dexrt View.setVisibility arm this override shadows
                    // propagates requestLayout up the parent chain, and
                    // without it ConstraintLayout chains never re-resolve
                    // members transitioning out of GONE (voicerecorder
                    // cancel/save frozen at chain-collapsed positions,
                    // cont.842/843).
                    ovelo_dexrt::mark_layout_requested(vm, this);
                    if let Some(rc) = rc {
                        let mut g = rc.borrow_mut();
                        g.view_mut().visibility = vis;
                        g.view_mut().invalidate();
                    }
                }
                Ok(None)
            });
            Self::on(
                ui,
                vm,
                cls,
                "setBackground",
                "(Landroid/graphics/drawable/Drawable;)V",
                |ui, vm, a| {
                    let this = ref_arg(a, 0)?;
                    let bg = a.get(1).copied().unwrap_or(V::Ref(0));
                    // This guest override shadows the dexrt setBackground arm
                    // (which mines dex fill colors) — without mining here,
                    // MaterialShapeDrawable fills never reach P_DRAW_COLOR and
                    // nothing paints (white window shows through, cont.955).
                    if let V::Ref(dh) = bg {
                        if dh != 0 {
                            ovelo_dexrt::mine_dex_fill_color(vm, dh);
                        }
                    }
                    if std::env::var("OVELO_BGWRITE").is_ok() {
                        let cd = match bg { V::Ref(dh) if dh != 0 => ovelo_dexrt::dbg_class_of_v(vm, V::Ref(dh)), _ => "null".into() };
                        let mined = match bg { V::Ref(dh) if dh != 0 => ovelo_dexrt::pseudo_get(vm, dh, ovelo_dexrt::P_DRAW_COLOR), _ => None };
                        eprintln!("[bgwrite] guest-setBackground h{this} {} drawable={cd} mined={mined:?}", ovelo_dexrt::dbg_class_of_v(vm, V::Ref(this)));
                    }
                    ovelo_dexrt::pseudo_set(vm, this, ovelo_dexrt::P_BACKGROUND_DRAWABLE, bg);
                    let Some(rc) = ui.views.get(&this).cloned() else {
                        return Ok(None);
                    };
                    let color = match bg {
                        V::Ref(dh) if dh != 0 => {
                            match ovelo_dexrt::pseudo_get(vm, dh, ovelo_dexrt::P_DRAW_COLOR) {
                                Some(V::I32(raw)) => Some(argb(raw)),
                                _ => None,
                            }
                        }
                        _ => None,
                    };
                    rc.borrow_mut().view_mut().background = color;
                    rc.borrow_mut().view_mut().invalidate();
                    Ok(None)
                },
            );
            Self::on_rc(
                ui,
                vm,
                cls,
                "setLayoutParams",
                "(Landroid/view/ViewGroup$LayoutParams;)V",
                {
                    let lp_pending = lp_pending.clone();
                    move |ui, vm, a| {
                        let this = ref_arg(a, 0)?;
                        let lp = a.get(1).copied().unwrap_or(V::Ref(0));
                        // Dex bookkeeping must happen even when this setter is
                        // re-entered from a layout/size callback with the UI
                        // bridge already borrowed.
                        vm.set_view_layout_params_state(this, lp);
                        let V::Ref(lp) = lp else { return Ok(None) };
                        if lp == 0 {
                            return Ok(None);
                        }
                        let (w, h) = vm.layout_params_dims(lp);
                        let update = (
                            this,
                            w.map(Length::from_aosp),
                            h.map(Length::from_aosp),
                            vm.layout_params_weight(lp),
                            vm.layout_params_margins(lp),
                            vm.layout_params_gravity(lp),
                        );
                        let applied = ui
                            .try_borrow()
                            .ok()
                            .and_then(|ui| ui.views.get(&this).cloned())
                            .map(|rc| {
                                let Ok(mut g) = rc.try_borrow_mut() else {
                                    return false;
                                };
                                let v = g.view_mut();
                                if let Some(w) = update.1 {
                                    v.lp_w = w;
                                }
                                if let Some(h) = update.2 {
                                    v.lp_h = h;
                                }
                                v.lp_weight = update.3;
                                v.lp_margins = update.4;
                                v.lp_gravity = update.5;
                                v.invalidate();
                                true
                            })
                            .unwrap_or(false);
                        // A newer direct write supersedes anything still
                        // queued for this view; conversely only the newest
                        // queued write may survive until the next drain.
                        let mut q = lp_pending.borrow_mut();
                        q.retain(|pending| pending.0 != this);
                        if !applied {
                            q.push(update);
                        }
                        Ok(None)
                    }
                },
            );
            Self::on(ui, vm, cls, "setPadding", "(IIII)V", |ui, vm, a| {
                let this = ref_arg(a, 0)?;
                let vals = [
                    match a.get(1) {
                        Some(V::I32(v)) => *v,
                        _ => return Err(crate::err("guest.arg.type")),
                    },
                    match a.get(2) {
                        Some(V::I32(v)) => *v,
                        _ => return Err(crate::err("guest.arg.type")),
                    },
                    match a.get(3) {
                        Some(V::I32(v)) => *v,
                        _ => return Err(crate::err("guest.arg.type")),
                    },
                    match a.get(4) {
                        Some(V::I32(v)) => *v,
                        _ => return Err(crate::err("guest.arg.type")),
                    },
                ];
                vm.set_view_padding_state(this, vals[0], vals[1], vals[2], vals[3]);
                if let Some(rc) = ui.views.get(&this).cloned() {
                    let mut g = rc.borrow_mut();
                    let v = g.view_mut();
                    v.padding = (vals[0], vals[1], vals[2], vals[3]);
                    v.invalidate();
                }
                Ok(None)
            });
            Self::on(ui, vm, cls, "setGravity", "(I)V", |ui, vm, a| {
                let this = ref_arg(a, 0)?;
                let gravity = match a.get(1) {
                    Some(V::I32(v)) => *v,
                    _ => return Err(crate::err("guest.arg.type")),
                };
                let gravity = vm.set_view_gravity_state(this, gravity);
                if let Some(rc) = ui.views.get(&this).cloned() {
                    let mut g = rc.borrow_mut();
                    match &mut *g {
                        GuestView::Group(gr) => {
                            gr.gravity = gravity;
                            gr.invalidate();
                        }
                        GuestView::Text(tv) => {
                            tv.gravity = gravity;
                            tv.invalidate();
                        }
                        GuestView::Btn(b) => {
                            b.tv.gravity = gravity;
                            b.invalidate();
                        }
                        GuestView::Plain(_) => {}
                    }
                }
                Ok(None)
            });
            Self::on(
                ui,
                vm,
                cls,
                "setOnClickListener",
                "(Landroid/view/View$OnClickListener;)V",
                |ui, vm, a| {
                    let this = ref_arg(a, 0)?;
                    // A null listener clears the click handler; a
                    // const/4'd null can arrive as I32(0).
                    let listener = match a.get(1) {
                        Some(V::Ref(h)) => *h,
                        Some(V::I32(0)) => 0,
                        _ => return Err(crate::err("guest.arg.type")),
                    };
                    let q = ui.clicks.clone();
                    // Dex-materialized views read the listener from VM
                    // pseudo state; host widgets additionally queue clicks
                    // through their host on_click closure.
                    vm.set_dex_click_listener(this, V::Ref(listener));
                    let Some(rc) = ui.views.get(&this).cloned() else {
                        return Ok(None);
                    };
                    if listener == 0 {
                        ui.click_listeners.remove(&this);
                    } else {
                        ui.click_listeners.insert(this, listener);
                    }
                    rc.borrow_mut().view_mut().on_click = if listener == 0 {
                        None
                    } else {
                        Some(Box::new(move || {
                            q.borrow_mut().push_back((listener, this));
                        }))
                    };
                    Ok(None)
                },
            );
        }

        // ---- TextView setters ---------------------------------------------
        for cls in [
            "Landroid/widget/TextView;",
            "Landroid/widget/EditText;",
            "Landroid/widget/Button;",
        ] {
            Self::on(
                ui,
                vm,
                cls,
                "setText",
                "(Ljava/lang/CharSequence;)V",
                |ui, vm, a| {
                    let this = ref_arg(a, 0)?;
                    vm.set_view_text(this, a.get(1).copied().unwrap_or(V::Ref(0)));
                    let Some(rc) = ui.views.get(&this).cloned() else {
                        // Dex-inflated (non-GuestView) receiver: set_text_value
                        // already marked layout when the text actually changed —
                        // re-marking here would defeat the same-text guard.
                        return Ok(None);
                    };
                    let text = match a.get(1).copied() {
                        Some(v @ V::Ref(_)) => vm.char_sequence_text(v),
                        Some(V::I32(0)) => String::new(),
                        _ => return Err(crate::err("guest.arg.type")),
                    };
                    let mut g = rc.borrow_mut();
                    let kind = match &*g {
                        GuestView::Plain(_) => "plain",
                        GuestView::Text(_) => "text",
                        GuestView::Btn(_) => "button",
                        GuestView::Group(_) => "group",
                    };
                    if g.text_mut().is_none() {
                        // Constructor resolution can bind a framework widget
                        // through its inherited View.<init> as Plain. Reaching
                        // TextView.setText is itself proof that the receiver is
                        // text-capable, so repair the host object rather than
                        // failing guest code for that binding artifact.
                        *g = GuestView::Text(TextView::new(
                            "",
                            16.0,
                            Color::srgb(0x20, 0x20, 0x20),
                            ui.fonts.clone(),
                        ));
                    }
                    let tv = g.text_mut().ok_or_else(|| {
                        let desc = vm.class_descriptor_of(this).unwrap_or_else(|| "?".into());
                        crate::err("guest.setText.not_text")
                            .with_detail(format!("h{this} {desc} kind={kind}"))
                    })?;
                    if dbg_flag("OVELO_TEXTDBG") {
                        let desc = vm.class_descriptor_of(this).unwrap_or_else(|| "?".into());
                        eprintln!("[textdbg] h{this} {desc} <- {:?}", text.chars().take(40).collect::<String>());
                    }
                    tv.set_text(text);
                    ovelo_dexrt::mark_layout_requested(vm, this);
                    Ok(None)
                },
            );
            Self::on(
                ui,
                vm,
                cls,
                "setHint",
                "(Ljava/lang/CharSequence;)V",
                |ui, vm, a| {
                    let this = ref_arg(a, 0)?;
                    let hint_v = a.get(1).copied().unwrap_or(V::Ref(0));
                    vm.set_hint_text(this, hint_v);
                    let hint = match hint_v {
                        v @ V::Ref(_) => vm.char_sequence_text(v),
                        V::I32(0) => String::new(),
                        _ => return Err(crate::err("guest.arg.type")),
                    };
                    if let Some(rc) = ui.views.get(&this).cloned() {
                        let mut g = rc.borrow_mut();
                        if let Some(tv) = g.text_mut() {
                            tv.set_hint(hint);
                        }
                    }
                    Ok(None)
                },
            );
            Self::on(ui, vm, cls, "setTextSize", "(F)V", |ui, vm, a| {
                let this = ref_arg(a, 0)?;
                // A float literal arrives as V::I32 (const loads the
                // bit pattern); a computed float is V::F32.
                let size = match a.get(1) {
                    Some(V::F32(s)) => *s,
                    Some(V::I32(b)) => f32::from_bits(*b as u32),
                    _ => return Err(crate::err("guest.arg.type")),
                };
                ovelo_dexrt::pseudo_set(vm, this, ovelo_dexrt::P_TSIZE, V::F32(size));
                let Some(rc) = ui.views.get(&this).cloned() else {
                    ovelo_dexrt::mark_layout_requested(vm, this);
                    return Ok(None);
                };
                let mut g = rc.borrow_mut();
                // Not text-capable yet (constructor binding artifact): the
                // P_TSIZE pseudo recorded above is authoritative and applies
                // when the view becomes text, so degrade instead of killing
                // guest code (wagebit onCreate died here).
                let Some(tv) = g.text_mut() else {
                    ovelo_dexrt::mark_layout_requested(vm, this);
                    return Ok(None);
                };
                tv.text_size = size;
                tv.set_text(tv.text.clone());
                ovelo_dexrt::mark_layout_requested(vm, this);
                Ok(None)
            });
            Self::on_rc(ui, vm, cls, "setTextColor", "(I)V", |ui, vm, a| {
                let this = ref_arg(a, 0)?;
                let raw = match a.get(1) {
                    Some(V::I32(c)) => *c,
                    _ => return Err(crate::err("guest.arg.type")),
                };
                // Runtime colors win over XML inflation colors during
                // later sync passes, and remain authoritative even when
                // this setter is re-entered while the UI is borrowed
                // for drawing.
                ovelo_dexrt::pseudo_set(vm, this, ovelo_dexrt::P_TCOLOR, V::I32(raw));
                let Some(rc) = ui
                    .try_borrow()
                    .ok()
                    .and_then(|ui| ui.views.get(&this).cloned())
                else {
                    return Ok(None);
                };
                if let Ok(mut g) = rc.try_borrow_mut() {
                    // Same constructor-binding artifact as setTextSize: the
                    // P_TCOLOR pseudo above wins in later sync passes.
                    if let Some(tv) = g.text_mut() {
                        tv.color = argb(raw);
                        tv.invalidate();
                    }
                }
                Ok(None)
            });
            Self::on_rc(
                ui,
                vm,
                cls,
                "setTextColor",
                "(Landroid/content/res/ColorStateList;)V",
                |ui, vm, a| {
                    let this = ref_arg(a, 0)?;
                    let raw = match a.get(1) {
                        Some(V::Ref(h)) => {
                            // Resolve through the view's own context chain
                            // when bound: flattened slots carrying positive
                            // reference ids re-chase overlay-only attrs
                            // (colorOnContainer family) post-overlay, exactly
                            // like the device's lazy ColorStateList.
                            let resolved = match vm.view_context(this) {
                                Some(cx) => vm.color_state_list_resting_for_context(cx, *h),
                                None => vm.color_state_list_resting(*h),
                            };
                            match resolved {
                                // A resolved zero is a valid transparent color;
                                // only an absent/unresolved list falls back to
                                // the theme's primary text color.
                                Some(V::I32(c)) => Some(c),
                                _ => ovelo_dexrt::theme_color(vm, 0x01010036).map(|c| c as i32),
                            }
                        }
                        Some(V::I32(c)) => Some(*c),
                        _ => return Err(crate::err("guest.arg.type")),
                    };
                    let Some(raw) = raw else { return Ok(None) };
                    ovelo_dexrt::pseudo_set(vm, this, ovelo_dexrt::P_TCOLOR, V::I32(raw));
                    let Some(rc) = ui
                        .try_borrow()
                        .ok()
                        .and_then(|ui| ui.views.get(&this).cloned())
                    else {
                        return Ok(None);
                    };
                    if let Ok(mut g) = rc.try_borrow_mut() {
                        if let Some(tv) = g.text_mut() {
                            tv.color = argb(raw);
                            tv.invalidate();
                        }
                    }
                    Ok(None)
                },
            );
        }
    }

    /// Force the next dex-tree refresh to rematerialize even when the root
    /// handle is unchanged — activity switches replace which tree is current.
    pub fn invalidate_dex_tree(&mut self) {
        self.dex_gen_seen = u64::MAX;
        self.dex_draw_gen_seen = u64::MAX;
    }

    /// Materialize the Activity's dex view tree (from `setContentView(res)`
    /// inflation) into real host views and hang it under the root — the
    /// renderer for apps that build UI from layout xml rather than
    /// bridged `new` calls. Per-view objects persist across calls so
    /// pressed state and listener closures survive rebuilds. Skipped
    /// once the guest bound a real `GuestView` as its content view.
    pub fn refresh_dex_tree(&mut self, vm: &mut Vm, activity: u32) -> bool {
        if std::env::var_os("OVELO_GENCENSUS").is_some() {
            use std::sync::atomic::{AtomicU64, Ordering};
            static LAST: AtomicU64 = AtomicU64::new(0);
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            let last = LAST.load(Ordering::Relaxed);
            if now.saturating_sub(last) >= 2000 {
                LAST.store(now, Ordering::Relaxed);
                eprintln!("[gencensus] view_gen={} draw_gen={}", vm.view_gen, vm.draw_gen);
            }
        }
        // A bound GLSurfaceView.Renderer draws every frame in
        // continuous mode — its output isn't triggered by view-tree
        // changes, so pump it every tick: for materialized dex views
        // AND for bridged `new` views (guest_content_set apps like
        // 2048 whose whole UI is a bridged GLSurfaceView).
        self.drain_pending_ctors(vm);
        ovelo_dexrt::flush_fragment_lifecycle(vm);
        ovelo_dexrt::drive_dynamic_fragments(vm, activity);
        // The z120 orphan-graft/rescan lane previously ran only from
        // run_on_main — once a navigated-to screen settles, main-runnable
        // traffic stops and the lane never evaluates late-materializing
        // fragment views again (mhworlddatabase detail summary stayed
        // orphaned forever). It is internally throttled to 400ms, so
        // riding the frame loop costs nothing while settled.
        ovelo_dexrt::rescan_fragment_state_machines(vm);
        ovelo_dexrt::sweep_attached_view_roots(vm);
        vm.sweep_popup_frames();
        vm.sync_decor_frames();
        // OVELO_NOPUMP — leak-bisect switch (cont.501): skip the per-frame
        // capture/ops/replay pipeline entirely so the counting-allocator
        // census can isolate whether the linear b32/b256 pair leak lives
        // in the draw pipeline or in the surrounding host frame loop.
        if !dbg_flag("OVELO_NOPUMP") {
            self.pump_gl_frames(vm, activity);
        }
        let Some(root) = vm
            .legacy_actionbar_decor(activity)
            .or_else(|| vm.activity_content(activity))
            .or_else(|| vm.popup_view_roots().into_iter().next())
        else {
            if viewdbg() {
                eprintln!("[viewdbg] refresh: no content for activity={activity}");
            }
            // cont.1785: the no-content branch is exactly where the
            // registration-keying evidence lives — print the owner keys
            // the registry DOES carry so a failing transition shows
            // whether content registered under a wrong/foreign key.
            if std::env::var_os("OVELO_ACTDBG").is_some() {
                let keys: Vec<u32> = vm.content_view_keys();
                eprintln!("[actdbg] no-content activity={activity} keys={keys:?}");
            }
            return false;
        };
        let actdbg = std::env::var_os("OVELO_ACTDBG").is_some();
        if actdbg {
            let keys: Vec<u32> = vm.content_view_keys();
            if self.actdbg_last != Some((activity, root)) {
                eprintln!(
                    "[actdbg] content-resolve activity={activity} root=h{root} keys={keys:?}"
                );
                self.actdbg_last = Some((activity, root));
            }
        }
        if std::env::var_os("OVELO_TREEDBG").is_some() {
            let keys: Vec<u32> = vm.content_view_keys();
            eprintln!(
                "[treedbg] content-resolve activity={activity} root=h{root} keys={keys:?}"
            );
        }
        // On-demand one-shot tree dump: touch /tmp/ovelo-dump-now to make the
        // next refresh dump the composed tree once (the file is removed so
        // repeated dumps need repeated touches). Whole-run OVELO_TREEDBG is
        // far too slow for probe use (cont.687) — this is the cheap version.
        // Checked BEFORE the unchanged-tree early return so a steady-state
        // tree can still be dumped.
        let treedump_pending = std::path::Path::new("/tmp/ovelo-dump-now").exists()
            && std::fs::remove_file("/tmp/ovelo-dump-now").is_ok();
        // Tree unchanged since the mounted materialize — skip the
        // per-node info build (the per-frame dominant cost).
        let mounted = self.guest_content_set || self.dex_mounted.is_some();
        if self.dex_root == root
            && mounted
            && self.dex_gen_seen == vm.view_gen
            && self.dex_draw_gen_seen == vm.draw_gen
            && !treedump_pending
        {
            return true;
        }
        if std::env::var_os("OVELO_SYNCDBG").is_some() {
            static SYNCN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let n = SYNCN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if n.is_multiple_of(40) {
                eprintln!(
                    "[syncdbg] n{n} root=h{root} dex_root=h{} mounted={} vgen {} vs {} dgen {} vs {} tdp={}",
                    self.dex_root,
                    mounted as u8,
                    self.dex_gen_seen, vm.view_gen,
                    self.dex_draw_gen_seen, vm.draw_gen,
                    treedump_pending as u8,
                );
            }
        }
        // Window attachment is a property of being the activity content,
        // not of being visible enough to materialize. Even a root that
        // starts GONE/INVISIBLE must receive the callback: its listener
        // can initialize state and then reveal the tree.
        if self.dex_attached.insert(root) && !vm.view_is_attached(root) {
            self.attach_pending.push(root);
        }
        if std::env::var_os("OVELO_TREEDBG").is_some() {
            eprintln!(
                "[treedbg] refresh activity={activity} root=h{root} gcs={} mounted={}",
                self.guest_content_set as u8,
                (self.guest_content_set || self.dex_mounted.is_some()) as u8,
            );
        }
        if treedump_pending
            || (std::env::var_os("OVELO_TREEDBG").is_some()
                && (self.dex_gen_seen != vm.view_gen || self.dex_root != root))
        {
            fn dump(vm: &ovelo_dexrt::Vm, h: u32, depth: usize, n: &mut usize) {
                if *n > 400 || depth > 24 {
                    return;
                }
                *n += 1;
                let Some(info) = vm.dex_view(h) else { return };
                let fr = vm.dex_view_frame(h);
                let raw = ovelo_dexrt::dbg_view_frame_parts(vm, h);
                let bgd = match ovelo_dexrt::pseudo_get(vm, h, ovelo_dexrt::P_BACKGROUND_DRAWABLE) {
                    Some(V::Ref(dh)) if dh != 0 => {
                        let dcls = ovelo_dexrt::dbg_class_of_v(vm, V::Ref(dh));
                        let inner = ovelo_dexrt::dbg_bitmap_pixels(vm, V::Ref(dh));
                        match inner {
                            Some((bw, bh, px)) => {
                                let total = (bw * bh) as usize;
                                let opaque = px.chunks(4).filter(|c| c[3] == 255).count();
                                let white_opaque = px.chunks(4).filter(|c| c[3] == 255 && c[0] == 255 && c[1] == 255 && c[2] == 255).count();
                                format!("{} bmp{bw}x{bh} opaque{opaque}/{total} white{white_opaque}", dcls.rsplit('/').next().unwrap_or(&dcls))
                            }
                            None => format!("{} nobmp", dcls.rsplit('/').next().unwrap_or(&dcls)),
                        }
                    }
                    _ => "-".to_string(),
                };
                // ImageView src state: class + bitmap presence, same shape as bgd.
                let img = match ovelo_dexrt::pseudo_get(vm, h, ovelo_dexrt::P_IMAGE) {
                    Some(V::Ref(dh)) if dh != 0 => {
                        let dcls = ovelo_dexrt::dbg_class_of_v(vm, V::Ref(dh));
                        let resid = ovelo_dexrt::dbg_drawable_resid(vm, dh);
                        let resid_s = if resid != 0 { format!(" rid{resid:#x}") } else { String::new() };
                        let dcls = format!("{dcls}{resid_s}");
                        match ovelo_dexrt::dbg_bitmap_pixels(vm, V::Ref(dh)) {
                            Some((bw, bh, px)) => {
                                let total = (bw * bh) as usize;
                                let opaque = px.chunks(4).filter(|c| c[3] == 255).count();
                                let nonzero_alpha = px.chunks(4).filter(|c| c[3] != 0).count();
                                let white_opaque = px.chunks(4).filter(|c| c[3] == 255 && c[0] == 255 && c[1] == 255 && c[2] == 255).count();
                                let mut histo = std::collections::HashMap::new();
                                for c in px.chunks(4) {
                                    if c[3] == 255 { *histo.entry((c[0], c[1], c[2])).or_insert(0usize) += 1; }
                                }
                                let mut top: Vec<_> = histo.into_iter().collect();
                                top.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
                                let dom = top.first().map(|((r, g, b), n)| format!(" dom#{r:02x}{g:02x}{b:02x}x{n}")).unwrap_or_default();
                                // cont.1250: ASCII-art alpha map for small
                                // bitmaps — identifies WHAT glyph a bitmap
                                // carries (arrow vs pencil vs circle) when
                                // statistics alone can't distinguish them.
                                let art = if bw <= 48 && bh <= 48 && bw > 0 && bh > 0 {
                                    let mut out = String::new();
                                    for y in 0..bh as usize {
                                        out.push_str(" |");
                                        for x in 0..bw as usize {
                                            let a = px[(y * bw as usize + x) * 4 + 3];
                                            out.push(if a > 200 { '#' } else if a > 80 { '+' } else if a > 20 { '.' } else { ' ' });
                                        }
                                    }
                                    out
                                } else {
                                    String::new()
                                };
                                format!(" img={} bmp{bw}x{bh}#{:x} opaque{opaque}/{total} nzalpha{nonzero_alpha} white{white_opaque}{dom}{art}", dcls.rsplit('/').next().unwrap_or(&dcls), std::rc::Rc::as_ptr(&px) as usize)
                            }
                            None => format!(" img={} nobmp", dcls.rsplit('/').next().unwrap_or(&dcls)),
                        }
                    }
                    Some(_) => " img=null".to_string(),
                    None => String::new(),
                };
                let _ = img;
                let alpha = match ovelo_dexrt::pseudo_get(vm, h, ovelo_dexrt::P_ALPHA) {
                    Some(V::F32(a)) => format!(" a={a:.2}"),
                    Some(V::I32(a)) => format!(" a={a}"),
                    _ => String::new(),
                };
                // cont.1256: also dump what the TRANSFER lane yields —
                // the census above reads dbg_bitmap_pixels directly, the
                // screen paints view_content_image output; divergence
                // between the two explains correct-census/wrong-paint.
                let xfer = if img.contains("bmp") || img.contains("nobmp") {
                    ovelo_dexrt::dbg_xfer_probe(vm, h).map(|(bw, bh, px)| {
                        let mut art = String::new();
                        if bw <= 48 && bh <= 48 && bw > 0 {
                            for y in 0..bh as usize {
                                art.push_str(" }");
                                for x in 0..bw as usize {
                                    let a = px[(y * bw as usize + x) * 4 + 3];
                                    art.push(if a > 200 { '#' } else if a > 80 { '+' } else if a > 20 { '.' } else { ' ' });
                                }
                            }
                        }
                        // Census stats for ALL xfer sizes (not just <=48 art):
                        // nzalpha/white/dom let large icons (96x96 expanded
                        // CTL icon) be compared across runs and against the
                        // screen — cont.1270.
                        let mut nz = 0u32; let mut wh = 0u32;
                        let mut hist: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
                        let total = (bw * bh) as usize;
                        for i in 0..total {
                            let (r, g, b, a) = (px[i*4], px[i*4+1], px[i*4+2], px[i*4+3]);
                            if a != 0 {
                                nz += 1;
                                if r > 200 && g > 200 && b > 200 { wh += 1; }
                                *hist.entry(((r as u32) << 16) | ((g as u32) << 8) | b as u32).or_insert(0) += 1;
                            }
                        }
                        let dom = hist.iter().max_by_key(|(_, n)| *n).map(|(c, n)| format!(" dom#{c:06x}x{n}")).unwrap_or_default();
                        format!(" xfer{bw}x{bh} nz{nz} white{wh}{dom}{art}")
                    }).unwrap_or_else(|| " xfer-none".to_string())
                } else {
                    String::new()
                };
                eprintln!(
                    "[treedbg]{}h{h} {} vis={} frame={:?} raw={:?} text={:?} bg={:?} bgd={}{img}{xfer}{alpha}",
                    " ".repeat(depth.min(40)),
                    info.desc,
                    info.visible as u8,
                    fr,
                    raw,
                    info.text.as_ref().map(|t| t.chars().take(16).collect::<String>()),
                    info.bg_color.map(|c| format!("{:#010x}", c as u32)),
                    bgd,
                );
                if info.desc.contains("ImageView") || info.desc.contains("ImageButton") {
                    if let Some(V::I32(src)) = ovelo_dexrt::pseudo_get(vm, h, ovelo_dexrt::P_IMAGE) {
                        if src != 0 {
                            eprintln!("[treedbg]{}  src={:#x}", " ".repeat(depth.min(40)), src as u32);
                        }
                    }
                }
                if std::env::var_os("OVELO_RULEDBG").is_some() {
                    let rules = ovelo_dexrt::dump_rel_rules(vm, h);
                    if !rules.is_empty() {
                        eprintln!("[treedbg]{}  rules={rules}", " ".repeat(depth.min(40)));
                    }
                }
                for c in &info.children {
                    if *c != 0 {
                        dump(vm, *c, depth + 1, n);
                    }
                }
            }
            let mut n = 0;
            eprintln!("[treedbg] === tree root h{root} ===");
            dump(vm, root, 0, &mut n);
            // Overlay-lane roots (dialogs/popups) are independent trees
            // invisible to the activity-root dump — the empty-AlertDialog
            // anatomy only exists here (cont.1931).
            // Dialog roots do not always carry the popup tag/owner the
            // overlay lane filters on (probe65: layout_dialog_root ran
            // for two roots while popup_view_roots_for was EMPTY) — dump
            // every registered view root except the activity content.
            for overlay in vm.view_roots_snapshot() {
                if overlay == root {
                    continue;
                }
                let mut n = 0;
                eprintln!("[treedbg] === view root h{overlay} ===");
                dump(vm, overlay, 0, &mut n);
            }
        }
        if self.guest_content_set {
            // A host-backed custom content view replaces the materialized
            // activity tree, but synthetic dialogs/popups still exist only
            // in dex space. Materialize those independent roots as overlay
            // layers so they remain visible above the host-backed content.
            self.dex_live.clear();
            let mut overlays: Vec<Box<dyn Drawable>> = Vec::new();
            // Owner-filtered: popup roots anchored to dead/defunct
            // activities (generation remnants — kpfn315 censused 1335
            // frameless dead-generation nodes) must never composite;
            // the pruning lane at 2325 already filters the same way.
            let mut overlay_roots = vm.popup_view_roots_for(activity);
            if let Some(decor) = vm.legacy_actionbar_decor(activity) {
                if !overlay_roots.contains(&decor) {
                    overlay_roots.push(decor);
                }
            }
            for overlay_root in overlay_roots {
                // Unlike the normal branch, the host-backed content
                // replacement never materializes the dex root as content
                // — the bridged custom view takes the content slot
                // wholesale. Skipping the decor here because it resolved
                // as `root` therefore means the decor (legacy action bar,
                // toolbar, and the content frame around the custom view)
                // composites NOWHERE: the window stays blank white until
                // an unrelated invalidation composites a transient popup
                // generation (acrylic's invisible-toolbar boot state,
                // cont.10224). The double-draw concern the skip guards
                // against does not apply in this branch — there is no
                // dex-content mount for the overlay to duplicate.
                if overlay_root == root && vm.legacy_actionbar_decor(activity) != Some(overlay_root) {
                    continue;
                }
                if viewdbg() {
                    let d = vm.dex_view(overlay_root).map(|i| i.desc).unwrap_or_default();
                    eprintln!("[viewdbg] overlay-root h{overlay_root} {d}");
                }
                let Some(rc) = self.materialize_dex(vm, overlay_root) else {
                    continue;
                };
                let frame = vm.dex_view_frame(overlay_root);
                let view: Box<dyn Drawable> = match frame {
                    Some((l, t, r, b)) => {
                        let (pl, pt) = abs_origin(vm, &self.views, vm.dex_parent(overlay_root));
                        Box::new(WindowAbsView {
                            inner: SharedView(rc),
                            rect: (l + pl, t + pt, r + pl, b + pt),
                        })
                    }
                    None => Box::new(SharedView(rc)),
                };
                overlays.push(view);
            }
            self.root.set_overlays(overlays);
            let current = self.dex_live.clone();
            for h in self
                .overlay_dex_handles
                .difference(&current)
                .copied()
                .collect::<Vec<_>>()
            {
                self.dex_views.remove(&h);
                self.dex_kids.remove(&h);
            }
            self.overlay_dex_handles = current;
            self.dex_root = root;
            self.dex_gen_seen = vm.view_gen;
            self.dex_draw_gen_seen = vm.draw_gen;
            return true;
        }
        self.dex_live.clear();
        if viewdbg() {
            eprintln!("[viewdbg] sync materialize root h{root}");
        }
        let Some(rc) = self.materialize_dex(vm, root) else {
            // Content root went GONE/INVISIBLE: swap in an empty group
            // so the stale tree stops drawing and answering touches.
            if self.dex_root != 0 {
                self.dex_root = 0;
                self.dex_mounted = None;
                self.dex_gen_seen = u64::MAX;
                self.dex_draw_gen_seen = u64::MAX;
                self.dex_attached.clear();
                self.root.set_content_view(Box::new(ViewGroup::new(
                    Length::MatchParent,
                    Length::MatchParent,
                )));
            }
            return false;
        };
        // Nodes that left the dex tree (not merely invisible ones, which
        // are still visited above) must not keep their materialized host
        // views alive. Synthetic popup rows are recreated on each open;
        // retaining detached generations here makes every toggle grow
        // both the render cache and the GC root set.
        let current = self.dex_live.clone();
        // Pruned handles must also unparent their materialized host
        // views: the add/removeView lanes only cover explicit dex
        // removals, so a node leaving the tree through generation
        // rollover otherwise keeps painting inside its surviving host
        // parent (the dead-generation orphan family, cont.1403/1424).
        let mut pruned: std::collections::HashSet<usize> = std::collections::HashSet::new();
        for h in self
            .dex_views
            .keys()
            .copied()
            .filter(|h| !current.contains(h))
            .collect::<Vec<_>>()
        {
            if let Some(rc) = self.dex_views.remove(&h) {
                pruned.insert(Rc::as_ptr(&rc) as usize);
            }
            self.dex_attached.remove(&h);
        }
        for h in self
            .dex_kids
            .keys()
            .copied()
            .filter(|h| !current.contains(h))
            .collect::<Vec<_>>()
        {
            self.dex_kids.remove(&h);
            self.dex_attached.remove(&h);
        }
        // Orphan culling (cont.1442-1444): bridge-created host widgets
        // whose backing dex view is parentless — and is neither a window
        // root nor a popup root — cannot be visible on Android. Scratch
        // instances (menu item views from regenerated presenter passes)
        // escape every removal lane yet keep painting through surviving
        // host group memberships. Fold them into the same sweep.
        let popup_roots: std::collections::HashSet<u32> =
            vm.popup_view_roots().into_iter().collect();
        for (&h, rc) in self.views.iter() {
            if vm.view_roots.contains(&h) || popup_roots.contains(&h) {
                continue;
            }
            // A node the live materialization walk visits is in the
            // foreground tree even when its P_PARENT back-chain is
            // incomplete — menu rows reach the window through children
            // arrays, not back-links (cont.1445 regression kpfn330).
            if current.contains(&h) {
                continue;
            }
            // Reachability, not mere parentlessness (cont.1445): orphans
            // inside abandoned subtrees keep their parent links, so walk
            // the chain — a view that cannot reach any window or popup
            // root is invisible on Android and must not paint.
            // Bidirectional reachability (cont.1468): walking UP the
            // parent back-links is not enough — dex removals update the
            // parent's children array but leave the child's back-link
            // intact, so dead-generation nodes still "reach" the window
            // root and survive the sweep (binaryeye lightning-bolt logo
            // painting over the title). At each hop the parent must
            // still list the node as a child.
            let mut cur = h;
            let mut reaches = false;
            for _ in 0..64 {
                if vm.view_roots.contains(&cur) || popup_roots.contains(&cur) {
                    reaches = true;
                    break;
                }
                let p = vm.dbg_view_parent(cur);
                if p == 0 || p == cur {
                    break;
                }
                let listed = self
                    .dex_kids
                    .get(&p)
                    .map(|kids| kids.iter().any(|(ch, _)| *ch == cur))
                    .unwrap_or(false);
                if !listed {
                    break;
                }
                cur = p;
            }
            if !reaches {
                pruned.insert(Rc::as_ptr(rc) as usize);
            }
        }
        if !pruned.is_empty() {
            let groups: Vec<Rc<RefCell<GuestView>>> = self
                .dex_views
                .values()
                .chain(self.views.values())
                .cloned()
                .collect();
            for rc in groups {
                let Ok(mut g) = rc.try_borrow_mut() else {
                    continue;
                };
                if let GuestView::Group(gr) = &mut *g {
                    let before = gr.children.len();
                    gr.children.retain_mut(|b| {
                        let keep = match b.as_any() {
                            Some(a) => {
                                if let Some(sv) = a.downcast_ref::<SharedView>() {
                                    !pruned.contains(&(Rc::as_ptr(&sv.0) as usize))
                                } else if let Some(av) = a.downcast_ref::<AbsView>() {
                                    !pruned.contains(&(Rc::as_ptr(&av.inner.0) as usize))
                                } else {
                                    true
                                }
                            }
                            None => true,
                        };
                        keep
                    });
                    if gr.children.len() != before {
                        gr.view.invalidate();
                    }
                }
            }
        }
        // Mount once per root: per-view objects persist across calls,
        // so the same SharedView stays attached and only changes
        // (update_dex_view) mark the tree dirty — a static screen
        // doesn't re-measure/re-draw every frame.
        let mounted = self.dex_root == root
            && self
                .dex_mounted
                .as_ref()
                .is_some_and(|m| Rc::ptr_eq(m, &rc));
        if !mounted {
            self.dex_root = root;
            self.dex_mounted = Some(rc.clone());
            if viewdbg() {
                let kids = match &*rc.borrow() {
                    GuestView::Group(g) => g.children.len(),
                    _ => 0,
                };
                eprintln!(
                    "[viewdbg] mount root h{root} kids={kids} gcs={}",
                    self.guest_content_set
                );
            }
            self.root.set_content_view(Box::new(SharedView(rc)));
        }
        // The window's background comes from the theme's
        // `windowBackground` attribute — app views only paint their own
        // rect, so a dark themed window must show through everywhere a
        // view doesn't cover. Applied on each pass; a theme switch
        // (fossify's color settings) re-tints without a remount.
        // `windowBackground` may point at a platform drawable the APK
        // doesn't carry — fall back through the app's own color attrs.
        // The decor view's own explicitly-set background outranks the
        // theme window background: in Android the decor is the window's
        // root view and paints over it, while here the composited render
        // root is the activity content BELOW the decor — without this the
        // programmatic color never reaches the screen at all (fossify's
        // night-mode `decorView.setBackgroundColor`, cont.1543).
        let decor_bg = vm
            .decor_root(activity)
            .and_then(|d| ovelo_dexrt::pseudo_get(vm, d, ovelo_dexrt::P_BGCOLOR))
            .and_then(|v| match v {
                ovelo_dexrt::V::I32(c) => Some(c as u32),
                _ => None,
            });
        let win_bg = match decor_bg {
            Some(c) => Some(c),
            None => ovelo_dexrt::theme_color_apk(vm, 0x0101_0054)
            .or_else(|| ovelo_dexrt::theme_color_named(vm, "colorSurface"))
            .or_else(|| ovelo_dexrt::theme_color_named(vm, "colorBackground"))
            // No real Android theme paints its window in colorPrimaryDark —
            // that attr is the status-bar color. When the surface attrs
            // miss, the framework default (dark/light) is what AOSP's
            // screen_background actually resolves to (quicktiles cont:
            // purple windows came exactly from this fallback ordering).
            .or_else(|| ovelo_dexrt::theme_color(vm, 0x0101_0054)),
        };
        if std::env::var_os("OVELO_WINBGDBG").is_some() {
            eprintln!(
                "[winbg] decor_bg={decor_bg:?} win_bg={win_bg:?} theme={:#x} layers={:?}",
                vm.theme_id, vm.theme_layers
            );
        }
        if let Some(argb) = win_bg {
            self.root.bg = Color::srgb((argb >> 16) as u8, (argb >> 8) as u8, argb as u8);
        }
        // System-bar chrome: the decor paints `statusBarColor` over the
        // top inset and `navigationBarColor` over the bottom inset above
        // content. `statusBarColor` falls back to `colorPrimaryDark` —
        // the binding Theme.Material carries (vibrato: oracle's purple
        // bar is exactly its colorPrimaryDark 0xff6200ea). The nav bar's
        // framework default is black. A transparent resolved color means
        // edge-to-edge with see-through bars — paint nothing.
        let bar_argb = |argb: u32| {
            (argb >> 24 != 0).then(|| Color::srgb((argb >> 16) as u8, (argb >> 8) as u8, argb as u8))
        };
        // A runtime `setStatusBarColor`/`setNavigationBarColor` call
        // outranks the theme attribute; `None` falls through to the
        // theme chain.
        self.root.status_bar = vm
            .status_bar_color
            .or_else(|| ovelo_dexrt::theme_color_apk(vm, 0x0101_0451))
            .or_else(|| ovelo_dexrt::theme_color_named(vm, "colorPrimaryDark"))
            .or(Some(0xff00_0000))
            .and_then(bar_argb);
        // Edge-to-edge apps (decorFitsSystemWindows=false) get transparent
        // system bars on device — the app draws its own surface behind
        // them; painting the opaque black fallback covers exactly the
        // bottom-navigation surface the oracle shows (calculator's black
        // bottom strip, cont.10542j).
        let bar_fallback = if vm.decor_fits { Some(0xff00_0000) } else { None };
        self.root.nav_bar = vm
            .nav_bar_color
            .or_else(|| ovelo_dexrt::theme_color_apk(vm, 0x0101_0452))
            .or(bar_fallback)
            .and_then(bar_argb);
        // Dialogs/popups are separate windows in Android: composite
        // their independent roots as overlay layers above the
        // materialized content, positioned absolutely.
        let mut overlays: Vec<Box<dyn Drawable>> = Vec::new();
        let proots = vm.popup_view_roots_for(activity);
        if viewdbg() {
            eprintln!("[viewdbg] overlay pass roots={proots:?}");
        }
        for overlay_root in proots {
            if overlay_root == root {
                continue;
            }
            // A popup-tagged root already attached inside the tree being
            // composited renders in place — compositing it again as an
            // absolute overlay double-draws it (kp587: appcompat toolbar
            // title/menu LinearLayouts inside the activity decor carry
            // popup tags, so every activity composited its toolbar twice
            // and backgrounded activities' bars bled into the foreground
            // activity). Genuine WindowManager popups are the exception:
            // the inline materialize walk skips popup-tagged children on
            // the premise that THIS pass composites them — for them
            // in-place rendering never happens, so skipping here means
            // they never draw at all (the selection-handle leaf).
            let mut anc = vm.dex_parent(overlay_root);
            let mut in_tree = false;
            for _ in 0..64 {
                if anc == 0 {
                    break;
                }
                if anc == root {
                    in_tree = true;
                    break;
                }
                let next = vm.dex_parent(anc);
                if next == anc {
                    break;
                }
                anc = next;
            }
            if in_tree && !ovelo_dexrt::wm_added_popup(vm, overlay_root) {
                continue;
            }
            let Some(orc) = self.materialize_dex(vm, overlay_root) else {
                if viewdbg() {
                    eprintln!("[viewdbg] overlay root h{overlay_root} materialize=None");
                }
                continue;
            };
            let frame = vm.dex_view_frame(overlay_root);
            let view: Box<dyn Drawable> = match frame {
                // A zero-area frame has nowhere legitimate to draw either —
                // the presenter measure-scrap menuview carries a real
                // `Some((0,0,0,0))` frame and so slipped past the frameless
                // guard below, compositing its menu-item content at the
                // window origin (z244: usbDeviceEnumerator/lift appbar icon
                // duplication).
                Some((l, t, r, b)) if r > l && b > t => {
                    let (pl, pt) =
                        abs_origin(vm, &self.views, vm.dex_parent(overlay_root));
                    Box::new(WindowAbsView {
                        inner: SharedView(orc),
                        rect: (l + pl, t + pt, r + pl, b + pt),
                    })
                }
                // A frameless overlay root has nowhere legitimate to
                // draw — Android positions every shown popup. Compositing
                // it unpositioned dropped scratch menu hierarchies at the
                // window origin (cont.1362-1363: the (0,20) ghost item —
                // the presenter measure-scrap menuview composites as a
                // frameless overlay after appcompat propagation tags the
                // toolbar internals as popup roots). Zero-area `Some`
                // frames fall through here via the guard on the arm above.
                _ => {
                    if viewdbg() {
                        eprintln!("[viewdbg] overlay root h{overlay_root} frameless — skipped");
                    }
                    continue;
                }
            };
            // FLAG_DIM_BEHIND: the window manager dims everything
            // behind a dialog/bottom-sheet by dimAmount — composited
            // as a full-window scrim beneath the dialog overlay.
            if let Some(V::Ref(dlg)) = ovelo_dexrt::pseudo_get(vm, overlay_root, ovelo_dexrt::P_POPUP_ROOT) {
                if dlg != 0 {
                    if let Some((_, amt)) = ovelo_dexrt::dialog_dim_state(vm, dlg) {
                        let alpha = (amt.clamp(0.0, 1.0) * 255.0) as u8;
                        if alpha > 0 {
                            overlays.push(Box::new(DimView { alpha }));
                        }
                    }
                }
            }
            overlays.push(view);
        }
        self.root.set_overlays(overlays);
        self.dex_gen_seen = vm.view_gen;
        self.dex_draw_gen_seen = vm.draw_gen;
        true
    }

    /// Run `onDrawFrame` for every view that has a bound GL renderer —
    /// continuous renderers produce a new frame independent of
    /// view-tree generation changes. Covers both the materialized dex
    /// tree (`dex_views`) and bridged `new` views (`views`).
    fn pump_gl_frames(&mut self, vm: &mut Vm, activity: u32) {
        self.pump_captured.clear();
        let mut any_active = false;
        let mut captured_now = HashSet::new();
        // Push host-computed bounds back onto the dex view objects:
        // `getWidth()`/`getHeight()` read the dex-side frame, which the
        // host layout engine never ran `layout()` to set (Korge's GL
        // view builds its ortho matrix from these — 0x0 NaNs it).
        // Host layout coords are window-absolute; dex frames are
        // parent-relative (the hit test accumulates ancestors), so
        // subtract the parent's absolute origin.
        let legacy_decor = vm.legacy_actionbar_decor(activity).is_some();
        for (&h, rc) in self.views.iter() {
            let (l, t, s) = {
                let g = rc.borrow();
                let v = g.view();
                // Prefer the pre-pin measure like the dex_views lane —
                // AbsView-wrapped bridged views otherwise echo the frame
                // (cont.1581).
                let m = if v.measured_unpinned.w > 0 && v.measured_unpinned.h > 0 {
                    v.measured_unpinned
                } else {
                    v.measured
                };
                (v.left, v.top, m)
            };
            // A host-backed activity content view is mounted as the host
            // window's full-screen content even when the synthetic legacy
            // action bar owns the top 56px in dex space. Publishing that
            // host rect back through the content frame therefore produces
            // a negative child top (typically -56), which the dex layout
            // driver then preserves as if it were parent-computed. Leave
            // these roots to the dex layout pass; it already measures them
            // against the content frame's real extent.
            let legacy_content_root = vm.activity_content(activity) == Some(h)
                && legacy_decor;
            // cont.9877: the `view_layout_published` clause made host
            // publication PERMANENT once it fired — dex layout writes and
            // host republish then fought forever (h1078 oscillating
            // 44/56px every pass, 30k frame_set bumps, 55% CPU settled).
            // Publication is provisional by design: once the dex layout
            // pass owns the frame it is the sole authority. Escape hatch
            // OVELO_HOSTPUB_REPUBLISH restores the old behavior.
            let republish = std::env::var_os("OVELO_HOSTPUB_REPUBLISH").is_some();
            let owns = !vm.view_dex_layout_done(h) || (republish && vm.view_layout_published(h));
            if s.w > 0 && s.h > 0 && owns && !legacy_content_root
                && std::env::var("OVELO_HOSTPUB").map(|v| v != "0").unwrap_or(true) {
                let (pl, pt) = abs_origin(vm, &self.views, vm.dex_parent(h));
                if std::env::var_os("OVELO_IMGDRAW").is_some()
                    && std::env::var("OVELO_HMEAS").ok().and_then(|v| v.parse::<u32>().ok()) == Some(h)
                {
                    eprintln!("[hmeas] publish-bridged h{h} inst={:x} measured={}x{}", rc.borrow().view() as *const _ as usize, s.w, s.h);
                }
                if std::env::var_os("OVELO_PUBDBG").is_some() {
                    eprintln!("[pubdbg-L1] h{h} -> {},{},{},{} sz={}x{}", l - pl, t - pt, l - pl + s.w, t - pt + s.h, s.w, s.h);
                }
                vm.view_set_frame(h, l - pl, t - pt, l - pl + s.w, t - pt + s.h);
            }
            if let Some(bg) = ovelo_dexrt::pseudo_get(vm, h, ovelo_dexrt::P_BACKGROUND_DRAWABLE) {
                let color = match bg {
                    V::Ref(dh) if dh != 0 => {
                        match ovelo_dexrt::pseudo_get(vm, dh, ovelo_dexrt::P_DRAW_COLOR) {
                            Some(V::I32(raw)) => Some(argb(raw)),
                            _ => None,
                        }
                    }
                    _ => None,
                };
                // Obfuscated material shapes never mine (renamed getters);
                // fall back to the resource-driven extraction chain once
                // per handle — same reasoning as the dex_views sync below
                // (libra FAB, cont.1538-1539: bridge-bound widgets live in
                // this map, not dex_views).
                let color = color.or_else(|| {
                    if self.bg_extract_tried.contains(&h) {
                        return None;
                    }
                    self.bg_extract_tried.insert(h);
                    vm.dex_view(h).and_then(|i| i.bg_color).map(argb)
                });
                if std::env::var_os("OVELO_BGSYNC").is_some() && color.is_some() {
                    let g0 = rc.borrow();
                    let v0 = g0.view();
                    eprintln!("[bgsync] bridged h{h} color={color:?} measured={}x{} lefttop=({},{} ) vis={}", v0.measured.w, v0.measured.h, v0.left, v0.top, v0.visibility);
                }
                let mut g = rc.borrow_mut();
                let v = g.view_mut();
                // A failed extraction is absence of evidence, not of
                // background: the mining lane depends on draw state that
                // itself depends on the painted bg, so it oscillates
                // Some/None across pumps — writing the None back hid the
                // view's fill on alternate frames (libra FAB, cont.1566).
                if let Some(c) = color {
                    if v.background != Some(c) {
                        v.background = Some(c);
                        v.invalidate();
                    }
                }
            }
            // Visibility sync: VM-internal writers
            // (update_adapter_empty_state, inflation-time attrs, the
            // view.rs arm for unregistered classes) set P_VIS without
            // reaching ui.views, and the host compositor skips views by
            // its own visibility field — the two diverge until some
            // later bridged setVisibility happens to repair it. The dex
            // state is authoritative; converge the host side here.
            if let Some(V::I32(vis)) = ovelo_dexrt::pseudo_get(vm, h, ovelo_dexrt::P_VIS) {
                let mut g = rc.borrow_mut();
                let v = g.view_mut();
                if v.visibility != vis {
                    v.visibility = vis;
                    v.invalidate();
                }
            }
            // Scale sync for bridged leaves: `android:scaleX/scaleY` attrs
            // (and animator writes) live dex-side; the leaf visibility()
            // zero-scale cull only engages once the host widget mirrors
            // them. qtalk's fastscroller decor declares scale=0 in XML and
            // painted as permanent red strips without this convergence.
            {
                let (sxv, syv) = ovelo_dexrt::view_effective_scale(vm, h);
                let mut g = rc.borrow_mut();
                let v = g.view_mut();
                if v.scale_x != sxv || v.scale_y != syv {
                    v.scale_x = sxv;
                    v.scale_y = syv;
                    v.invalidate();
                }
            }
            // Geometry rescue for bridged views inside custom dex layouts
            // (CoordinatorLayout family): the host measure pass never
            // sizes them — the dex layout pass positions them instead —
            // leaving the host view at 0x0@(0,0) so backgrounds/borders
            // paint nothing even when extraction resolved them (libra
            // FAB, cont.1539: teal bg synced but invisible). Mirror the
            // positive dex frame into host geometry when the host pass
            // produced nothing. Dex frames are parent-relative; the
            // absolute origin accumulates ancestors.
            {
                let zero = {
                    let g = rc.borrow();
                    let v = g.view();
                    v.measured.w <= 0 || v.measured.h <= 0
                };
                if zero {
                    if let Some((l, t, r, b)) = vm.dex_view_frame(h) {
                        if r - l > 0 && b - t > 0 {
                            let parent = vm.dex_parent(h);
                            let (pl, pt) = abs_origin(vm, &self.views, parent);
                            let mut g = rc.borrow_mut();
                            let v = g.view_mut();
                            v.left = pl + l;
                            v.top = pt + t;
                            v.measured.w = r - l;
                            v.measured.h = b - t;
                            v.invalidate();
                        }
                    }
                }
            }
        }
        // Materialized dex views can be visually rescued by the host
        // layout engine even when the dex measure/layout pass left them
        // at a zero rect (async adapter rows are the common case). Publish
        // those rescued bounds back into dex space so hit-testing and
        // `getWidth`/`getHeight` observe the same rows the user sees.
        // Positive non-zero dex frames still belong to the dex hierarchy
        // and are deliberately left untouched.
        // Background color sync for materialized dex views: mining a
        // ripple/adapter drawable's fill often completes AFTER the view
        // was materialized (the dex constructor runs later than the
        // first host sync), leaving the host-side background stuck at
        // the materialize-time None — the libra FAB paints nothing
        // despite bg_color resolving in the tree (cont.1538). The
        // bridged-view loop above cannot cover these; run the same
        // authoritative sync here.
        for (&h, rc) in self.dex_views.iter() {
            if let Some(bg) = ovelo_dexrt::pseudo_get(vm, h, ovelo_dexrt::P_BACKGROUND_DRAWABLE) {
                let color = match bg {
                    V::Ref(dh) if dh != 0 => {
                        match ovelo_dexrt::pseudo_get(vm, dh, ovelo_dexrt::P_DRAW_COLOR) {
                            Some(V::I32(raw)) => Some(argb(raw)),
                            _ => None,
                        }
                    }
                    _ => None,
                };
                // Mining is structurally blind for obfuscated material
                // shape drawables (renamed fill getters — libra FAB,
                // cont.1538): when P_DRAW_COLOR never lands, fall back to
                // the full extraction chain (attrs/styles/xml), which is
                // obfuscation-proof because it is resource-driven. The
                // attempt is memoized per handle so the per-frame pump
                // stays cheap; a successful mine or later setBackground
                // still wins through the P_DRAW_COLOR lane above.
                let color = color.or_else(|| {
                    if self.bg_extract_tried.contains(&h) {
                        return None;
                    }
                    self.bg_extract_tried.insert(h);
                    vm.dex_view(h).and_then(|i| i.bg_color).map(argb)
                });
                if color.is_some() {
                    let mut g = rc.borrow_mut();
                    let v = g.view_mut();
                    if std::env::var_os("OVELO_BGSYNC").is_some() {
                        eprintln!("[bgsync] dex h{h} color={color:?} measured={}x{}", v.measured.w, v.measured.h);
                    }
                    if v.background != color {
                        v.background = color;
                        v.invalidate();
                    }
                }
            }
        }
        for (&h, rc) in self.dex_views.iter() {
            let (l, t, s) = {
                let g = rc.borrow();
                let v = g.view();
                // AbsView pins measured to the frame, so it can only
                // echo the frame back — the pre-pin measure is the
                // honest host size and the only value that can correct
                // a premature narrow publish (rpn display, cont.1581).
                let m = if v.measured_unpinned.w > 0 && v.measured_unpinned.h > 0 {
                    v.measured_unpinned
                } else {
                    v.measured
                };
                (v.left, v.top, m)
            };
            if s.w <= 0 || s.h <= 0 {
                continue;
            }
            // A nonzero frame is only authoritative when the dex layout
            // pass owns it. Host-published frames are provisional — the
            // first host measure often predates text/content sync (rpn's
            // display measured padding-only 8px before "0.00" arrived,
            // and the dex-zero gate then froze the bad frame forever,
            // cont.1575-1577) — so keep republishing while dex layout
            // has not run; the host measure converges and the frame
            // tracks it.
            // cont.9877: dex layout is the final authority once it has
            // run — even when it leaves a zero frame (GONE/zero-size
            // content is legitimate). Publishing over a dex-owned frame
            // re-opens the dual-authority war. The measurement-aware
            // re-drive corrects measurement-order zeros through the dex
            // pass itself.
            if vm.view_dex_layout_done(h) {
                continue;
            }
            let parent = vm.dex_parent(h);
            let (pl, pt) = if parent != 0 {
                self.dex_views
                    .get(&parent)
                    .or_else(|| self.views.get(&parent))
                    .map(|prc| {
                        let g = prc.borrow();
                        let v = g.view();
                        (v.left, v.top)
                    })
                    .unwrap_or_else(|| abs_origin(vm, &self.views, parent))
            } else {
                (0, 0)
            };
            if std::env::var("OVELO_HOSTPUB").map(|v| v != "0").unwrap_or(true) {
                if std::env::var_os("OVELO_PUBDBG").is_some() {
                    eprintln!("[pubdbg-L2] h{h} -> {},{},{},{} sz={}x{} dexdone={}", l - pl, t - pt, l - pl + s.w, t - pt + s.h, s.w, s.h, vm.view_dex_layout_done(h));
                }
                vm.view_set_frame(h, l - pl, t - pt, l - pl + s.w, t - pt + s.h);
            }
        }
        self.drain_pending_layout_params();
        // GL probing is the expensive optional part below. Frame and
        // background synchronization above must run even when probing is
        // idle — adapter rows depend on it for hit-testable bounds.
        if !self.gl_active && self.gl_probe_gen == vm.view_gen {
            return;
        }
        if dbg_flag("OVELO_DRAWDBG") {
            eprintln!(
                "[gldbg] pump views={:?} dex_views={:?}",
                self.views.keys().collect::<Vec<_>>(),
                self.dex_views.keys().collect::<Vec<_>>()
            );
        }
        for (&h, rc) in self.views.iter().chain(self.dex_views.iter()) {
            // OVELO_HIDECLS=<substring>: never capture views whose class
            // matches — diagnostic for the compose capture-materialization
            // question (cont.1717): if hiding the layer views leaves a
            // correct UI, their content already rides the root expansion.
            static HIDECLS: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
            if let Some(f) = HIDECLS.get_or_init(|| std::env::var("OVELO_HIDECLS").ok()).as_deref() {
                if !f.is_empty() && vm.dbg_class_contains(h, f) {
                    continue;
                }
            }
            if dbg_flag("OVELO_DRAWDBG") {
                eprintln!(
                    "[gldbg] cand h={h} gl={} att={} cls={} parent={:?} measured={:?}",
                    vm.has_gl_renderer(h),
                    vm.view_is_attached(h),
                    vm.dbg_class_of(h),
                    vm.dbg_view_parent(h),
                    rc.borrow_mut().view_mut().measured
                );
            }
            let has_gl = *self
                .gl_cache
                .entry(h)
                .or_insert_with(|| vm.has_gl_renderer(h));
            let compose_view = !has_gl
                && *self
                    .compose_cache
                    .entry(h)
                    .or_insert_with(|| vm.dbg_class_contains(h, "/compose/ui/platform/"));
            let custom_draw = !has_gl && !compose_view && vm.has_custom_draw(h)
                // Material ChipDrawable draws the whole chip (pill fill,
                // icons, text) through dex canvas ops — but its dex-side
                // CSL/visibility state is not faithfully reproduced, so
                // the replay renders a black pill plus a phantom close
                // icon over a chip the host lanes already model correctly
                // (background, tint, text). Suppress dex replay for the
                // chip family: the host render is closer to AOSP (z195c).
                && !vm.dbg_class_contains(h, "material/chip/Chip");
            if !has_gl && !compose_view && !custom_draw {
                continue;
            }
            any_active = true;
            let (w, hh) = if self.dex_views.contains_key(&h) {
                // Materialized node: must still be mounted, and its
                // size comes from the dex-side frame.
                if !self.dex_live.contains(&h) {
                    continue;
                }
                let Some((l, t, r, b)) = vm.dex_view_frame(h) else {
                    continue;
                };
                (r - l, b - t)
            } else {
                // Bridged view: must still be attached to the dex tree —
                // a removed SurfaceView (e.g. after a second
                // setContentView) must stop pumping its renderer, or it
                // keeps drawing over the new content view.
                if !vm.view_is_attached(h) {
                    continue;
                }
                // Laid out by the host tree — use its measured size
                // (0 before the first traversal). Compose popup content
                // (selection handles, toolbars) is the exception: those
                // AndroidComposeViews are bridge-materialized yet never
                // host-measured — their sizing is purely dex-side — so
                // they read 0x0 here forever and the pump skipped their
                // capture every frame. Fall back to the dex frame when
                // the host measurement is empty.
                let s = rc.borrow_mut().view_mut().measured;
                if s.w > 0 && s.h > 0 {
                    (s.w, s.h)
                } else if let Some((l, t, r, b)) = vm.dex_view_frame(h) {
                    (r - l, b - t)
                } else {
                    (s.w, s.h)
                }
            };
            if w <= 0 || hh <= 0 {
                continue;
            }
            let mut captured_raw = None;
            let ops = if compose_view {
                let (existing, existing_seq) = {
                    let g = rc.borrow();
                    (g.view().raw_custom_ops.clone(), g.view().raw_custom_ops_seq)
                };
                let valid = existing.is_some() && existing_seq == vm.view_invalid_seq(h) && !dbg_flag("OVELO_COMPOSE_REDRAW");
                let redraw = dbg_flag("OVELO_REDRAWDBG");
                let forced = dbg_flag("OVELO_COMPOSE_REDRAW");
                let Some(raw) = (if valid { existing.clone() } else { None }).or_else(|| {
                    let captured = vm.guest_draw_ops_raw(h, w, hh);
                    if redraw {
                        eprintln!("[redraw] h{h} {} capture ops={} cache={}", vm.dbg_class_of(h), captured.len(), existing.as_ref().map_or(0, |r| r.len()));
                    }
                    // Cache even an empty capture at the current invalid
                    // seq: a zero-op capture is deterministic while the
                    // view state is unchanged, and without caching it the
                    // pump re-ran the full interpreter draw pass EVERY
                    // frame forever — starving all other guest execution
                    // (measured 70 captures/sec idle on K-9, cont.483).
                    // When compose finishes a measure the invalid seq
                    // bumps and the capture is naturally retried.
                    let empty = captured.is_empty();
                    let raw = Rc::new(captured);
                    let seq = vm.view_invalid_seq(h);
                    captured_raw = Some((raw.clone(), seq, (w, hh)));
                    if !empty {
                        Some(raw)
                    } else if forced {
                        // fall back to the stale cache rather than drawing
                        // nothing at all — an empty capture means compose
                        // was mid-measure, not that the tree vanished.
                        existing.clone().or(Some(raw))
                    } else {
                        Some(raw)
                    }
                }) else {
                    continue;
                };
                vm.expand_display_list_ops(&raw)
            } else if custom_draw {
                let (existing, existing_seq, existing_size) = {
                    let g = rc.borrow();
                    (
                        g.view().raw_custom_ops.clone(),
                        g.view().raw_custom_ops_seq,
                        g.view().raw_custom_ops_size,
                    )
                };
                let valid = existing.is_some()
                    && existing_seq == vm.view_invalid_seq(h)
                    && existing_size == (w, hh);
                let Some(raw) = (if valid { existing } else { None }).or_else(|| {
                    // Invalidation during onDraw is a request for the next
                    // frame, not proof that this capture is current.
                    let seq = vm.view_invalid_seq(h);
                    let captured = vm.guest_draw_ops_raw(h, w, hh);
                    let raw = Rc::new(captured);
                    captured_raw = Some((raw.clone(), seq, (w, hh)));
                    Some(raw)
                }) else {
                    continue;
                };
                vm.expand_display_list_ops(&raw)
            } else {
                vm.guest_draw_ops(h, w, hh)
            };
            if dbg_flag("OVELO_OPSDBG") && !ops.is_empty() {
                use std::collections::BTreeMap;
                let mut hist: BTreeMap<&'static str, usize> = BTreeMap::new();
                let mut texts = 0usize;
                for o in &ops {
                    *hist
                        .entry(match o {
                            ovelo_dexrt::CanvasOp::Text { .. } => {
                                texts += 1;
                                "Text"
                            }
                            ovelo_dexrt::CanvasOp::Bitmap { .. } => "Bitmap",
                            ovelo_dexrt::CanvasOp::Rect { .. } => "Rect",
                            ovelo_dexrt::CanvasOp::Circle { .. } => "Circle",
                            ovelo_dexrt::CanvasOp::Line { .. } => "Line",
                            ovelo_dexrt::CanvasOp::RoundRect { .. } => "RoundRect",
                            ovelo_dexrt::CanvasOp::Oval { .. } => "Oval",
                            _ => "other",
                        })
                        .or_default() += 1;
                }
                let details: Vec<String> = ops
                    .iter()
                    .filter_map(|o| match o {
                        ovelo_dexrt::CanvasOp::Translate { dx, dy } => {
                            Some(format!("X({dx:.0},{dy:.0})"))
                        }
                        ovelo_dexrt::CanvasOp::Text { text, x, y, .. } => {
                            Some(format!("T({x:.0},{y:.0},{text})"))
                        }
                        ovelo_dexrt::CanvasOp::Rect { l, t, r, b, paint, .. } => {
                            Some(format!("R({l:.0},{t:.0},{r:.0},{b:.0},#{:08x})", paint.draw_argb() as u32))
                        }
                        ovelo_dexrt::CanvasOp::Path { paint, .. } => {
                            Some(format!("P(#{:08x})", paint.draw_argb() as u32))
                        }
                        _ => None,
                    })
                    .take(12)
                    .collect();
                let cls = ovelo_dexrt::dbg_class_of_v(vm, V::Ref(h));
                eprintln!(
                    "[opsdbg] h{h} {cls} {w}x{hh} ops={} hist={hist:?} texts={texts} {details:?}",
                    ops.len()
                );
            }
            if captured_raw.is_some() {
                captured_now.insert(h);
            }
            let recaptured = captured_raw.is_some();
            let dl_gen = vm.display_list_gen();
            let display_stale = !recaptured && {
                let g = rc.borrow();
                let v = g.view();
                v.raw_custom_ops.as_ref().is_some_and(|raw| {
                    raw.iter()
                        .any(|op| matches!(op, ovelo_dexrt::CanvasOp::Nested { .. }))
                }) && v.raw_custom_ops_display_gen != dl_gen
            };
            let mut g = rc.borrow_mut();
            let v = g.view_mut();
            if let Some((raw, seq, size)) = captured_raw {
                v.raw_custom_ops = Some(raw);
                v.raw_custom_ops_seq = seq;
                v.raw_custom_ops_size = size;
            }
            v.custom_ops = if ops.is_empty() {
                None
            } else {
                Some(Rc::new(ops))
            };
            v.raw_custom_ops_display_gen = dl_gen;
            // GL renderers produce a fresh frame on every pump. Custom
            // and Compose draws are capture-on-invalidate instead: when
            // their cached sequence is current, dirtying them here would
            // redraw the whole window forever even though nothing changed.
            if has_gl || recaptured || display_stale {
                v.invalidate();
            }
        }
        self.gl_active = any_active;
        self.gl_probe_gen = vm.view_gen;
        self.pump_captured = captured_now;
    }

    fn materialize_dex(&mut self, vm: &mut Vm, h: u32) -> Option<Rc<RefCell<GuestView>>> {
        self.dex_live.insert(h);
        let mut info = vm.dex_view(h)?;
        // Adapter rows are content-sized on the scroll axis even when
        // their XML says match_parent: AbsListView measures each child
        // as an item, not as the whole viewport. Keeping MATCH_PARENT
        // here makes the first row swallow the entire list in host
        // fallback layout.
        if info.adapter_row && info.lp_h == -1 {
            info.lp_h = -2;
        }
        if viewdbg() {
            static PASS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let pass = PASS.load(std::sync::atomic::Ordering::Relaxed);
            if h == self.dex_root {
                PASS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            eprintln!(
                "[viewdbg] node p{pass} {} h{h} vis={} kids={} text={:?} frame={:?} tr={:?} tc={:?} bg={:?} lp={}x{} img={:?} a={:.2}",
                info.desc,
                info.visible as u8,
                info.children.len(),
                info.text,
                info.frame,
                info.translation,
                info.text_color,
                info.bg_color,
                info.lp_w,
                info.lp_h,
                info.image.as_ref().map(|(w,h,_)| (w,h)),
                info.alpha,
            );
            if info.desc.contains("ActionMenuItemView") {
                let cd = ovelo_dexrt::pseudo_get(vm, h, ovelo_dexrt::P_COMPOUND_DRAWABLES);
                eprintln!("[viewdbg]   amiv h{h} parent={} compound={:?}", info.parent, cd.map(|v| format!("{v:?}")));
            }
        }
        // Attachment is dispatched when the materialized root is mounted,
        // not merely when a detached XML row is materialized. ViewRootImpl
        // then marks the whole connected subtree, including GONE/INVISIBLE
        // nodes (visibility is orthogonal to attachment).
        // Visibility propagates down the tree — in Android a child of a
        // GONE/INVISIBLE parent never draws regardless of its own flag
        // (kp626: the invisible ToolbarSpecial's children composited as
        // mid-screen artifacts over every subsequent screen).
        let mut hidden = !info.visible;
        if !hidden {
            let mut anc = vm.dex_parent(h);
            for _ in 0..64 {
                if anc == 0 {
                    break;
                }
                let next = vm.dex_parent(anc);
                if let Some(ainfo) = vm.dex_view(anc) {
                    if !ainfo.visible {
                        hidden = true;
                        if viewdbg() {
                            eprintln!("[viewdbg] skip-culprit ancestor h{anc} {} alpha={}", ainfo.desc, ainfo.alpha);
                        }
                        break;
                    }
                }
                if next == anc {
                    break;
                }
                anc = next;
            }
        }
        if hidden {
            if viewdbg() {
                let why = if !info.visible { "own" } else { "ancestor" };
                eprintln!("[viewdbg] skip-invisible {} h{h} why={why} alpha={}", info.desc, info.alpha);
            }
            return None;
        }
        // Presenter scratch menu items never receive a dex frame in any
        // pass — materializing them inserts a host-measured bare widget
        // that paints its icon at the parent origin (cont.1362-1363: the
        // (0,20) ghost measured 24x56 vs the pinned Nx28 of real items;
        // the child-loop variant of this cull checked the PARENT's desc
        // and never matched). Real action items always end up framed, so
        // an unframed item view is scratch by construction. Frame arrival
        // is per-pass, so the instance materializes normally once framed.
        if info.frame.is_none() && info.desc.contains("ActionMenuItemView") {
            if viewdbg() {
                eprintln!("[viewdbg] skip-scratch-amiv h{h}");
            }
            return None;
        }
        let fonts = self.fonts.clone();
        // Reuse the bridge-bound instance when the inflated widget's
        // ctor already made one — the bridge setters (`setText` etc.)
        // update `views`, and clicks/text must reach the drawn view.
        let rc = match self.views.get(&h) {
            Some(rc) => rc.clone(),
            None => self
                .dex_views
                .entry(h)
                .or_insert_with(|| Rc::new(RefCell::new(make_dex_view(vm, &info, &fonts))))
                .clone(),
        };
        if dbg_flag("OVELO_MTRLDBG") {
            static MN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let n = MN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if n.is_multiple_of(97) || info.desc.contains("AppCompatTextView") {
                eprintln!(
                    "[mtrldbg] mat h{h} {} frame={:?} vis={} text={:?}",
                    info.desc,
                    info.frame,
                    info.visible as u8,
                    info.text.as_deref().map(|t| t.chars().take(16).collect::<String>()),
                );
            }
        }
        // Guest `onDraw`: a dex view class that overrides onDraw paints
        // through Canvas — record its ops for the host draw pass. Done
        // before `rc.borrow_mut` since it runs guest code.
        let (ow, oh) = match info.frame {
            Some((l, t, r, b)) => (r - l, b - t),
            None => (0, 0),
        };
        // Capture the guest's onDraw only at a real size: a 0×0
        // canvas makes size-derived paint degenerate (every text at
        // x=0 — an overlapping pile at the parent origin), so keep
        // the last good ops until a frame lands.
        vm.dump_node_tree(h);
        let valid_size = ow > 0 && oh > 0 && !vm.compose_measure_active(h);
        let cur_seq = vm.view_invalid_seq(h);
        let (cached_raw, cached_seq, cached_size, cached_display_gen) = {
            let g = rc.borrow();
            (
                g.view().raw_custom_ops.clone(),
                g.view().raw_custom_ops_seq,
                g.view().raw_custom_ops_size,
                g.view().raw_custom_ops_display_gen,
            )
        };
        let cached_nested = cached_raw.as_ref().is_some_and(|raw| {
            raw.iter()
                .any(|op| matches!(op, ovelo_dexrt::CanvasOp::Nested { .. }))
        });
        // Display-list generations: recomposition rebuilds the render
        // node tree without ever advancing the view's dex invalid
        // sequence (compose invalidates through the choreographer, not
        // View.invalidate — in real Android the updated display list IS
        // the repaint). A capture taken before that rebuild references
        // dead nodes forever, and re-expansion cannot help because the
        // Nested handles themselves are stale. Treat a gen advance
        // since the capture as a cache miss so the next materialize
        // re-runs dispatchDraw against the live tree (K-9's welcome
        // screen never repainted past its first composition for want
        // of exactly this). The stamp is capture-time only — recording
        // bumps inside the capture itself are already accounted.
        let dl_now = vm.display_list_gen();
        let cache_fresh = cached_raw.is_some()
            && cached_size == (ow, oh)
            && cached_display_gen == dl_now
            && (cached_seq == cur_seq || self.pump_captured.contains(&h));
        let capture = valid_size && !cache_fresh;
        let ops = if capture {
            let raw = Rc::new(vm.guest_draw_ops_raw(h, ow, oh));
            let expanded = vm.expand_display_list_ops(&raw);
            Some((raw, expanded, true))
        } else if valid_size {
            cached_raw.map(|raw| {
                let expanded = vm.expand_display_list_ops(&raw);
                (raw, expanded, false)
            })
        } else {
            None
        };
        // Guest onDraw may itself call setters such as setTextColor.
        // `info` was snapshotted before that guest code ran; refresh it
        // or this materialize writes the pre-draw color back and the
        // runtime setter is effectively lost.
        if capture {
            if let Some(fresh) = vm.dex_view(h) {
                info = fresh;
            }
        }
        let mut g = rc.borrow_mut();
        // The widget kind is chosen once, but `is_group` can arrive
        // late: ViewPager2 builds its page container FrameLayout
        // empty and adds the page inside onMeasure/populate, so a
        // view materialized as Plain before children existed must be
        // rebuilt as a Group or its kids stay dropped forever.
        let web_text = (info.desc.contains("WebView") || vm.extends_named(&info.desc, "WebView"))
            && info.text.as_deref().is_some_and(|t| !t.is_empty());
        // Plain-kind correction: host constructor hooks classify by the
        // framework class that happens to bottom out first (`View.<init>`
        // runs before `TextView.<init>` in the dex super chain), and custom
        // dex widgets can stay Plain when the upgrade path never fires.
        // make_dex_view's classification is authoritative — any widget it
        // would not build as Plain must be rebuilt or compound/text content
        // loses its rendering path (the material switch label, cont.1587).
        let plain_miskind = matches!(&*g, GuestView::Plain(_))
            && (info.desc.contains("CompoundButton")
                || info.desc.contains("CheckBox")
                || info.desc.contains("RadioButton")
                || info.desc.contains("Switch")
                || info.desc.contains("Button")
                || info.desc.contains("TextView")
                || info.desc.contains("EditText")
                || vm.extends_named(&info.desc, "CompoundButton")
                || vm.extends_named(&info.desc, "Button")
                || vm.extends_named(&info.desc, "TextView")
                || info.text.is_some());
        if (web_text && !matches!(&*g, GuestView::Text(_)))
            || (!web_text && info.is_group && !matches!(&*g, GuestView::Group(_)))
            || plain_miskind
        {
            *g = make_dex_view(vm, &info, &fonts);
        }
        // `g` borrows the view object while `self.materialize_dex`
        // recurses into children — different cells, no aliasing.
        update_dex_view(&mut g, &info, h);
        if std::env::var_os("OVELO_MIRRORDBG").is_some() {
            let v = g.view();
            if info.desc.contains("MaterialCardView") || info.desc.contains("RecyclerView") {
                eprintln!(
                    "[mirrordbg] h{h} {} hostvis={} alpha={} scale={},{} measured={}x{} lefttop={},{}",
                    info.desc, v.visibility, v.alpha, v.scale_x, v.scale_y,
                    v.measured.w, v.measured.h, v.left, v.top
                );
            }
        }
        if let Some((raw_ops, ops, recaptured)) = ops {
            let dl_gen = vm.display_list_gen();
            let display_stale = !recaptured && cached_nested && cached_display_gen != dl_gen;
            let v = g.view_mut();
            v.raw_custom_ops = if raw_ops.is_empty() {
                None
            } else {
                Some(raw_ops)
            };
            if !recaptured {
                v.raw_custom_ops_seq = vm.view_invalid_seq(h);
            }
            v.raw_custom_ops_size = (ow, oh);
            if recaptured {
                v.raw_custom_ops_display_gen = dl_gen;
            }
            v.custom_ops = if ops.is_empty() {
                None
            } else {
                Some(Rc::new(ops))
            };
            // Ops captured after the last paint (a dex view's first
            // onDraw runs during materialize, mid-traversal) must mark
            // the view dirty or the frame that carries them never
            // repaints — the window stays at its clear color.
            if recaptured || display_stale {
                v.invalidate();
            }
        }
        if let GuestView::Group(gr) = &mut *g {
            let mut kids: Vec<Box<dyn Drawable>> = Vec::new();
            let mut kid_handles: Vec<KidEntry> = Vec::new();
            for ch in &info.children {
                // Popup/dialog panels attach into the activity tree so
                // dex hit-testing and layout passes see them, but they
                // composite as overlay layers above the content — like
                // the separate windows Android gives them. Walking them
                // inline here would draw them once inside the content
                // and again in the overlay.
                if ovelo_dexrt::is_popup_root(vm, *ch) {
                    continue;
                }
                if let Some(crc) = self.materialize_dex(vm, *ch) {
                    // Dex frames are relative to the parent — position
                    // the child exactly where its `setFrame` put it.
                    let frame = vm.dex_view_frame(*ch);
                    // The frame is part of the key: dex `onLayout`
                    // often runs after the first materialize, and a
                    // late-arriving frame must re-wrap the child into
                    // AbsView AND re-layout — tracking only the handle
                    // leaves the stale pile drawn forever.
                    kid_handles.push((*ch, frame));
                    let view: Box<dyn Drawable> = match frame {
                        Some(rect) if rect.2 > rect.0 && rect.3 > rect.1 => {
                            if viewdbg() {
                                eprintln!("[viewdbg] frame h{ch} = {rect:?}");
                            }
                            Box::new(AbsView {
                                inner: SharedView(crc),
                                rect,
                            })
                        }
                        // Degenerate frame: see the attach-site comment —
                        // host-measure rather than freeze a 0x0 rect.
                        _ => Box::new(SharedView(crc)),
                    };
                    kids.push(view);
                }
            }
            // A removed/hidden child leaves stale pixels without an
            // invalidation — the swap below only re-renders when the
            // child set actually changed.
            if self.dex_kids.get(&h) != Some(&kid_handles) {
                self.dex_kids.insert(h, kid_handles);
                gr.invalidate();
            }
            gr.children = kids;
        } else if !info.children.is_empty() && viewdbg() {
            eprintln!(
                "[viewdbg] KIDS DROPPED h{h} {} kids={} not-a-group",
                info.desc,
                info.children.len()
            );
        }
        if info.listener != 0 {
            let listener = info.listener;
            self.click_listeners.insert(h, listener);
            let q = self.clicks.clone();
            g.view_mut().on_click = Some(Box::new(move || {
                q.borrow_mut().push_back((listener, h));
            }));
        }
        drop(g);
        Some(rc)
    }

    /// `<init>` host stub: bind the receiver handle to a fresh view of
    /// the constructor's widget kind — unless the handle is already
    /// bound (a subclass `super.<init>` must not downgrade it).
    fn ctor(
        ui: &Rc<RefCell<Self>>,
        vm: &mut Vm,
        class: &str,
        make: impl Fn(&GuestUi) -> GuestView + 'static,
    ) {
        let ui2 = ui.clone();
        let pending = ui.borrow().ctor_pending.clone();
        let make: CtorMake = Rc::new(make);
        // All four AOSP constructor shapes must resolve: the one-arg
        // form is what inflation and programmatic `new` hit, but dex
        // super-chains (every appcompat widget constructor) invoke-direct
        // the AttributeSet/defStyleAttr/defStyleRes forms — an
        // unresolved super-call aborts the dex constructor body before
        // any of its own logic runs (cont.1380: zero styleable queries
        // across whole runs — the constructors died at the super-call).
        for proto in [
            "(Landroid/content/Context;)V",
            "(Landroid/content/Context;Landroid/util/AttributeSet;)V",
            "(Landroid/content/Context;Landroid/util/AttributeSet;I)V",
            "(Landroid/content/Context;Landroid/util/AttributeSet;II)V",
        ] {
            let ui2 = ui2.clone();
            let pending = pending.clone();
            let make = make.clone();
            let _ = vm.register_host(
                class,
                "<init>",
                proto,
                Rc::new(RefCell::new(
                    move |_vm: &mut Vm, a: &[V]| -> Result<Option<V>> {
                        let this = ref_arg(a, 0)?;
                        let Ok(mut g) = ui2.try_borrow_mut() else {
                            // Guest draw/measure callbacks can construct views
                            // while the UI bridge is already borrowed. Defer the
                            // binding instead of dropping it: programmatically
                            // created embedded views (notably nested Compose
                            // views) may never pass through dex materialization.
                            pending.borrow_mut().push_back((this, make.clone()));
                            return Ok(None);
                        };
                        // A subclass super-call can fire a LESS specific ctor
                        // first (`View.<init>` binding Plain before
                        // `ViewGroup.<init>` would bind Group) — Plain is the
                        // weakest kind, so a later specific ctor upgrades it.
                        let upgrade = g
                            .views
                            .get(&this)
                            .map(|rc| matches!(*rc.borrow(), GuestView::Plain(_)))
                            .unwrap_or(false);
                        if upgrade || !g.views.contains_key(&this) {
                            let mut gv = ctor_view_for(_vm, &g, &make, this);
                            gv.view_mut().dbgh = this;
                            g.views.insert(this, Rc::new(RefCell::new(gv)));
                        }
                        _vm.ctor_image_src_emulation(this, a);
                        // The dexrt "<init>" arm's construction-time work
                        // must also run for bridge-registered constructors:
                        // these hosts shadow the generic arm for exactly the
                        // classes registered through `ctor` (cont.6785 — the
                        // cont.6746 emulation registers earlier and loses the
                        // `hosts` overwrite, so Button/TextView/View chains
                        // reached this bridge with no attrs or style seed).
                        if let Some(V::Ref(at)) = a.get(2).copied() {
                            if at != 0
                                && ovelo_dexrt::pseudo_get(_vm, this, ovelo_dexrt::P_ATTRS).is_none()
                            {
                                ovelo_dexrt::pseudo_set(
                                    _vm,
                                    this,
                                    ovelo_dexrt::P_ATTRS,
                                    V::Ref(at),
                                );
                            }
                        }
                        // mContext is the constructor-arg context on device:
                        // material widgets chain the MaterialThemeOverlay-
                        // wrapped context up here, and it carries the
                        // overlay theme layer every context-aware color lane
                        // needs. Inflation-time materialization seeds the
                        // ACTIVITY context instead, which is exactly the
                        // pre-wrap context the constructor chain replaced
                        // (the EFAB transparent-label lane, cont.6788).
                        if let Some(V::Ref(cx)) = a.get(1).copied() {
                            if cx != 0 {
                                ovelo_dexrt::pseudo_set(
                                    _vm,
                                    this,
                                    ovelo_dexrt::P_CONTEXT,
                                    V::Ref(cx),
                                );
                            }
                        }
                        ovelo_dexrt::seed_ctor_style_ids(_vm, this, a);
                        ovelo_dexrt::seed_ctor_view_id(_vm, this, a);
                        if std::env::var("OVELO_CTOR_STYLE").is_ok() {
                            ovelo_dexrt::apply_ctor_style(_vm, this, a);
                        }
                        Ok(None)
                    },
                )) as HostCall,
            );
        }
    }

    /// `on` variant for handlers that dispatch guest code (attach and
    /// detach bookkeeping invokes dex listeners like `onViewAdded`,
    /// `setContentView` can inflate): the closure gets the `Rc` and
    /// borrows only around view mutation, so guest code re-entering a
    /// bridged method can't double-borrow the `GuestUi` RefCell.
    fn on_rc(
        ui: &Rc<RefCell<Self>>,
        vm: &mut Vm,
        class: &str,
        name: &str,
        proto: &str,
        mut f: impl FnMut(&Rc<RefCell<Self>>, &mut Vm, &[V]) -> Result<Option<V>> + 'static,
    ) {
        let ui2 = ui.clone();
        let class2 = class.to_string();
        let name2 = name.to_string();
        let _ = vm.register_host(
            class,
            name,
            proto,
            Rc::new(RefCell::new(move |vm2: &mut Vm, a: &[V]| {
                f(&ui2, vm2, a).map_err(|e| e.with_detail(format!("{class2}.{name2}")))
            })) as HostCall,
        );
    }

    /// Register `class.name(proto)` to a `&mut GuestUi`-taking handler.
    fn on(
        ui: &Rc<RefCell<Self>>,
        vm: &mut Vm,
        class: &str,
        name: &str,
        proto: &str,
        f: impl FnMut(&mut GuestUi, &mut Vm, &[V]) -> Result<Option<V>> + 'static,
    ) {
        let ui2 = ui.clone();
        let class2 = class.to_string();
        let name2 = name.to_string();
        // Shared handler cell: the reentrant-drop replay queue re-invokes
        // the same handler after the outer bridge frame releases.
        let f_shared = std::rc::Rc::new(std::cell::RefCell::new(f));
        let f_replay = f_shared.clone();
        let _ = vm.register_host(
            class,
            name,
            proto,
            Rc::new(RefCell::new(move |vm2: &mut Vm, a: &[V]| {
                let Ok(mut g) = ui2.try_borrow_mut() else {
                    // Guest measure/draw code can re-enter bridged setters
                    // while the UI bridge is already borrowed. Android
                    // coalesces those view mutations into the same frame;
                    // DROPPING the nested write lost it permanently when no
                    // outer pass re-applied the same state (RecyclerView
                    // rows re-bound inside a host-driven measure pass:
                    // fossify's filter-dialog checkbox label never landed).
                    // Queue the write for the drain tick instead — the
                    // outer frame has released the bridge by then, so the
                    // write lands with the ordering the guest intended.
                    if dbg_flag("OVELO_UIBORROWDBG") {
                        eprintln!("[uiborrow] DEFER {class2}.{name2} recv={:?}", a.first());
                    }
                    let ui3 = ui2.clone();
                    let f3 = f_replay.clone();
                    let args_copy = a.to_vec();
                    let cls4 = class2.clone();
                    let nm4 = name2.clone();
                    vm2.pending_guest_ops.push(std::rc::Rc::new(move |vm3: &mut ovelo_dexrt::Vm| {
                        if dbg_flag("OVELO_UIBORROWDBG") {
                            eprintln!("[uiborrow] REPLAY-RUN {cls4}.{nm4}");
                        }
                        // The drain can fire while an outer bridged frame
                        // still holds the bridge borrow (nested pump inside
                        // guest dispatch) — report not-done so the write
                        // survives to a tick where the bridge is free
                        // instead of dying with the first attempt.
                        let Ok(mut g2) = ui3.try_borrow_mut() else {
                            return false;
                        };
                        match f3.try_borrow_mut() {
                            Ok(mut ff) => {
                                let _ = ff(&mut g2, vm3, &args_copy);
                                if dbg_flag("OVELO_UIBORROWDBG") {
                                    eprintln!("[uiborrow] REPLAY-LANDED {cls4}.{nm4}");
                                }
                                true
                            }
                            Err(_) => false,
                        }
                    }) as std::rc::Rc<dyn Fn(&mut ovelo_dexrt::Vm) -> bool>);
                    return Ok(None);
                };
                match f_shared.try_borrow_mut() {
                    Ok(mut ff) => ff(&mut g, vm2, a).map_err(|e| e.with_detail(format!("{class2}.{name2}"))),
                    // Same-method reentry is already serialized by the
                    // HostCall borrow one level up — a miss here means the
                    // replay path above is mid-flight; queue similarly.
                    Err(_) => Ok(None),
                }
            })) as HostCall,
        );
    }
}

/// Drive the dex `onMeasure`/`onLayout` of every guest view group —
/// real Android runs these on the whole tree during layout, and
/// adapter containers (`ViewPager`, `RecyclerView`, …) only create
/// their child pages from inside them (`ViewPager.onMeasure` calls
/// `populate()`). No host caller invokes these methods, so without
/// this pass the containers render empty (the adapter is never asked
/// for its pages). Obfuscation renames the androidx classes, so
/// ancestry checks can't spot them — run it on every group instead.
/// Runs OUTSIDE the `GuestUi` borrow: the guest code it dispatches
/// re-enters bridged view methods that borrow the same RefCell.
///
fn viewdbg() -> bool {
    static V: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *V.get_or_init(|| std::env::var_os("OVELO_VIEWDBG").is_some())
}

/// Cached env flag — per-frame/per-view checks must not hit getenv.
fn dbg_flag(name: &'static str) -> bool {
    // This runs per view per frame; even a locked SipHash map is hot.
    // Static flag names have stable addresses, and there are only a few
    // distinct ones, so a tiny thread-local pointer-indexed vec wins.
    thread_local! {
        static CACHE: std::cell::RefCell<Vec<(usize, bool)>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    let key = name.as_ptr() as usize;
    CACHE.with(|c| {
        if let Some((_, v)) = c.borrow().iter().find(|(k, _)| *k == key) {
            return *v;
        }
        let v = std::env::var_os(name).is_some();
        c.borrow_mut().push((key, v));
        v
    })
}

/// Absolute (window) origin of a view handle: a bridged view answers
/// with its host layout coords; a dex-only ancestor contributes its
/// own parent-relative frame and the walk continues upward.
fn abs_origin(vm: &Vm, views: &HashMap<u32, Rc<RefCell<GuestView>>>, mut cur: u32) -> (i32, i32) {
    let mut acc = (0, 0);
    for _ in 0..64 {
        if cur == 0 {
            return acc;
        }
        if let Some(rc) = views.get(&cur) {
            let g = rc.borrow();
            let v = g.view();
            return (acc.0 + v.left, acc.1 + v.top);
        }
        let Some(info) = vm.dex_view(cur) else {
            return acc;
        };
        if let Some((l, t, _, _)) = info.frame {
            acc.0 += l;
            acc.1 += t;
        }
        cur = vm.dex_parent(cur);
    }
    acc
}

/// Process-launch cached Compose redrive setting. The upstream default is
/// enabled; setting the variable to "0" is the explicit opt-out.
fn compose_redrive_enabled() -> bool {
    static COMPOSE_REDRIVE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *COMPOSE_REDRIVE.get_or_init(|| {
        std::env::var("OVELO_COMPOSE_REDRIVE").map(|v| v != "0").unwrap_or(true)
    })
}

/// `frame` is a render-cycle counter — the pass runs every 30th frame
/// to bound interpreter work. `populate()` is idempotent on existing
/// pages, and adapters filling asynchronously get picked up on later
/// passes.
/// `win_w`/`win_h` — the real window size the unframed root measures
/// against: a hardcoded size lays out the content wider than the
/// buffer and clips the right/bottom columns offscreen.
/// Run one measure/layout pass over the dex view tree for `activity`.
pub fn drive_dex_layout_pass(vm: &mut Vm, activity: u32, frame: u32, win_w: i32, win_h: i32) {
    // OVELO_MEAS_QUIESCENT (experiment, cont.1730): AOSP measure+layout runs
    // synchronously inside the UI-thread frame callback — it never observes
    // a half-bound child because bind and measure are one sequence. ovelo's
    // frame-scheduled sweep has no such ordering, so passes fire mid-bind
    // and adopt small intrinsic measurements (the oscillation the damper
    // compensates). This lane skips the pass while dex work is in flight,
    // approximating the AOSP ordering: measurement only happens at
    // quiescence, when every queued bind continuation has completed.
    if std::env::var_os("OVELO_MEAS_QUIESCENT").is_some()
        && !vm.pending_runnables.is_empty()
    {
        if dbg_flag("OVELO_MEASDBG") {
            eprintln!("[measdbg] pass deferred — dex work in flight (runnables={} coro={})", vm.pending_runnables.len(), 0);
        }
        return;
    }
    // Rate-limit measure passes: the RV/NestedScrollView measure feedback
    // loop never reaches a fixpoint on some content, and every pass
    // re-invalidates the chain — flooding the main queue so coroutine
    // continuations starve (kotlinx onActionRun 1/12 leaf) and burning a
    // core. AOSP vsync caps passes at the display rate; 30/s keeps
    // interactive layouts responsive while leaving most of each second
    // for queued continuation work. OVELO_MEAS_RATE overrides.
    {
        use std::sync::atomic::{AtomicU64, Ordering};
        static WINDOW_START: AtomicU64 = AtomicU64::new(0);
        static PASS_COUNT: AtomicU64 = AtomicU64::new(0);
        let rate: u64 = std::env::var("OVELO_MEAS_RATE")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(30);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let ws = WINDOW_START.load(Ordering::Relaxed);
        if now.saturating_sub(ws) >= 1000 {
            WINDOW_START.store(now, Ordering::Relaxed);
            PASS_COUNT.store(0, Ordering::Relaxed);
        }
        let n = PASS_COUNT.fetch_add(1, Ordering::Relaxed);
        if n >= rate && std::env::var_os("OVELO_MEAS_UNLIMITED").is_none() {
            return;
        }
    }
    if dbg_flag("OVELO_MEASDBG") { eprintln!("[measdbg] layout-pass frame{frame}"); }
    if dbg_flag("OVELO_MEASDBG") {
        let r = vm.activity_content(activity);
        eprintln!("[measdbg] pass-activity={activity} content={r:?} cur={}", vm.current_activity());
    }
    // The caller already gates this pass on view-tree mutations (plus a
    // slow catch-all). Suppressing the first mutated traversal until a
    // later frame can leave a freshly attached content root permanently
    // unlaid-out when the view generation was consumed before attachment.
    let do_layout = true;
    let do_scroll = vm.scroll_animation_active();
    if !do_layout && !do_scroll {
        return;
    }
    let Some(root) = vm.activity_content(activity) else {
        return;
    };
    // MeasureSpec mode EXACTLY (mode << 30) — containers like
    // DrawerLayout throw unless both specs are EXACTLY, so
    // UNSPECIFIED/0 would leave them unmeasured forever.
    const MS_EXACTLY: i32 = 1 << 30;
    #[derive(Clone, Copy)]
    struct Drive {
        layout: bool,
        scroll: bool,
        legacy_chrome: bool,
    }
    #[allow(clippy::too_many_arguments)]
    fn walk(
        vm: &mut Vm,
        h: u32,
        depth: u32,
        win: (i32, i32),
        drove: &mut bool,
        drive: Drive,
        zero_scan: &std::collections::HashMap<u32, bool>,
        zero_counts: &std::collections::HashMap<u32, u32>,
    ) {
        let (win_w, win_h) = win;
        if depth > 64 {
            return;
        }
        let Some(info) = vm.dex_view(h) else {
            if viewdbg() {
                eprintln!("[viewdbg] walk h{h} not a dex view");
            }
            return;
        };
        if viewdbg() {
            eprintln!("[viewdbg] walk h{h} {} group={}", info.desc, info.is_group);
        }
        // Drive the real traversal: `measure`/`layout` (not bare
        // `onMeasure`/`onLayout`) — `View.layout` runs `setFrame`,
        // which is the only place `mLeft`/`mTop`/`mRight`/`mBottom`
        // get stored. Containers that size themselves in layout
        // (RecyclerView's `fill` reads `OrientationHelper` totals)
        // see a 0×0 rect and lay out nothing otherwise.
        // Drive measure/layout only at dex-subtree roots — a dex
        // parent's own traversal already measures and lays out its
        // children through normal invoke dispatch, so driving every
        // node re-ran each subtree's solver once per ancestor
        // (quadratic on real trees: minutes of interpreter time).
        // Keep the view's existing rect when it has one: re-driving
        // `layout` with a full-screen rect would overwrite
        // parent-computed bounds.
        // The walk root always drives: the activity's content view
        // reports a dex parent (the `android.R.id.content` frame the
        // decor wraps it in), so `!parent_is_dex` alone would skip
        // every node and no frame would ever be set.
        let parent_is_dex = depth != 0
            && info.parent != 0
            && vm.is_dex_view(info.parent)
            && !ovelo_dexrt::is_popup_root(vm, h);
        let root_extent = if depth == 0 && drive.legacy_chrome {
            vm.dex_view(info.parent)
                .and_then(|p| p.frame)
                .map(|f| (f.2 - f.0, f.3 - f.1))
                // Real Android NEVER measures content against the
                // chrome-inclusive window height: the decor's content
                // frame sits below the 56px action bar from the very
                // first measure pass. Falling back to the full window
                // size here gave first-pass measurements a phantom
                // extent that the chrome materialization then corrected
                // — apps that allocate size-dependent cache bitmaps at
                // first measure (solitaire_cg's card board) stranded
                // their rendered content in the dead first generation
                // forever (cont.9619/9625). The 56 matches the legacy
                // chrome inset in sync_legacy_action_bar_frames.
                .unwrap_or((win_w, (win_h - 56).max(1)))
        } else {
            (win_w, win_h)
        };
        let root_size_changed = depth == 0
            && info
                .frame
                .is_some_and(|f| (f.2 - f.0, f.3 - f.1) != root_extent);
        // Compose-style toolkits dirty their nodes through their own
        // scheduling, not `View.requestLayout` — once the initial pass
        // completes, every flag above stays false and the subtree is
        // never re-measured even though parts of it are still 0x0
        // (measured before content existed). Re-drive any dex-subtree
        // root whose tree still contains a zero-sized frame: when
        // measurement eventually succeeds the scan turns negative and
        // the re-driving stops on its own.
        // Zero-frame re-drive is capped: legitimately empty subtrees
        // (adapter-less RecyclerView) stay zero-framed forever, and the
        // scan alone cannot distinguish them from incomplete measurement
        // — the uncapped drive spun a full CPU core re-measuring them.
        // Real content arriving later re-triggers through dex-side
        // `requestLayout` dirtying, so the cap costs nothing in the
        // progressing case.
        // A genuine dex-side invalidation (layout_requested) resets the
        // budget implicitly: the cap only throttles re-drives that fire
        // SOLELY because of the zero-frame scan. When dex code requests
        // layout, needs_layout is already true without the scan, so the
        // counter never gates real content changes.
        let zero_scan_enabled = std::env::var("OVELO_ZERO_SCAN").map(|v| v != "0").unwrap_or(true);
        let zero_frame_below = zero_scan_enabled
            && !parent_is_dex
            && !info.layout_requested
            && zero_scan.get(&h).copied().unwrap_or(false)
            && ovelo_dexrt::zero_scan_progress(
                vm,
                h,
                zero_counts.get(&h).copied().unwrap_or(0),
            );
        let needs_layout =
            root_size_changed || info.frame.is_none() || info.layout_requested || zero_frame_below;
        if viewdbg() && !parent_is_dex {
            eprintln!(
                "[viewdbg] layout? h{h} {} need={} frame={:?} req={} rootchg={}",
                info.desc, needs_layout, info.frame, info.layout_requested, root_size_changed
            );
        }
        // Drive subtree roots regardless of group-ness: a leaf custom
        // view at the XML root has no dex parent to measure/layout it,
        // so without this its frame stays unset and `onDraw` ops never
        // capture (blank screen). Once a stable tree reports no layout
        // request, leave its dex-computed frames alone instead of
        // re-running the whole solver twice a second.
        // Compose owners are never driven by the subtree-root logic: their
        // parent is always a dex view (the ComposeView), so `parent_is_dex`
        // stays true and measure is never re-driven. But the dex-side
        // invalidation chain into the owner is broken in early-boot passes
        // (zero-content measure consumes the dirty flags), so force-drive
        // the measure while the owner still has a zero frame.
        // Degenerate-in-both-dimensions frames (0x0 from never-measured
        // or 1x1 from the transient-measure feedback loop — compat.md
        // cont.157) both qualify: a compose owner at <=1px in both
        // dimensions is never a genuine measurement.
        let compose_owner_zero = (info.desc.contains("AndroidComposeView") || info.desc.contains("androidx/compose/ui/platform/"))
            && info.frame.map(|f| {
                let (w, h) = (f.2 - f.0, f.3 - f.1);
                w == 0 || h == 0 || (w <= 1 && h <= 1)
            }).unwrap_or(true);
        // EXPERIMENT (env-gated): late-added interop subtrees (fragment
        // containers embedded in compose) never receive dex-side measure —
        // compose placement runs but nothing bridges frames into the
        // pseudo-view — so force-drive measure/layout for zero-framed
        // dex-parented non-compose views, capped like the root scan.
        // viewinterop containers (ViewFactoryHolder) are classic-view
        // bridges: compose delegates their measurement to the embedded
        // classic hierarchy, so when that delegation never arrives they
        // need the same host re-drive as any other interop view. Only
        // compose/platform owners (AndroidComposeView itself) stay
        // excluded — those are measured by compose's own pass.
        let interop_zero = std::env::var("OVELO_INTEROP_REDRIVE").map(|v| v != "0").unwrap_or(true)
            && interop_redrive_eligible(parent_is_dex, &info.desc, info.frame)
            && ovelo_dexrt::zero_redrives(vm, h) < 24;
        if interop_zero {
            ovelo_dexrt::bump_zero_redrives(vm, h);
        }
        // EXPERIMENT: children of platform (non-dex) containers are
        // measured by the parent's own host measure pass — re-driving
        // them here as roots stomps the correct child measurement with
        // an EXACTLY full-extent spec (fossify vr: TabLayout 48 -> 576).
        let platform_child_skip = std::env::var_os("OVELO_NO_PLATFORM_CHILD_REDRIVE").is_some()
            && !parent_is_dex
            && depth != 0
            && info.parent != 0;
        // EXPERIMENT (z298 diagnostic): drive dex-parented groups too —
        // the cascade-dead zone hypothesis says interior dex chains
        // (fragment-in-fragment containers) never receive measure because
        // no ancestor cascade reaches them. Blunt-force drive every group
        // to test whether the reward lane revives.
        let meas_all = std::env::var_os("OVELO_MEAS_ALL_GROUPS").is_some()
            && parent_is_dex
            && info.is_group
            && (info.desc.contains("RecyclerView") || info.desc.contains("ViewPager"));
        // z298 principled lane: a dex-parented group whose dex measure
        // NEVER completed sits in the cascade-dead zone — its frame may
        // look valid because the host sweep assigns one, which suppresses
        // every frame-based redrive. Drive it once per lifetime; the bit
        // sticks after the first successful dex measure.
        let never_measured = parent_is_dex
            && info.is_group
            && (!ovelo_dexrt::dex_measure_completed(vm, h) && ovelo_dexrt::zero_redrives(vm, h) < 48
                // z298 refinement: a dex-parented adapter container whose
                // own requestLayout fired (insertion notify) relies
                // entirely on the parent cascade for re-layout — dead in
                // the cascade-dead zone, so rows inserted after the first
                // measure never fill. Narrowed to adapter containers:
                // they are the views that create content inside layout,
                // and a stuck dirty flag on a plain container would
                // otherwise self-sustain a re-drive loop.
                || (info.layout_requested
                    && (info.desc.contains("RecyclerView") || info.desc.contains("ViewPager"))));
        if never_measured && !ovelo_dexrt::dex_measure_completed(vm, h) {
            ovelo_dexrt::bump_zero_redrives(vm, h);
        }
        if never_measured && info.desc.contains("RecyclerView") && dbg_flag("OVELO_MEASDBG") {
            static SEEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let n = SEEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if n < 4 || n % 40 == 0 {
                eprintln!("[measdbg] dirty-redrive h{h} {} lr={} dm={} vm={}",
                    info.desc, info.layout_requested,
                    ovelo_dexrt::dex_measure_completed(vm, h),
                    ovelo_dexrt::view_measured(vm, h));
            }
        }
        if drive.layout && (!platform_child_skip && !parent_is_dex && needs_layout || (compose_owner_zero && compose_redrive_enabled()) || interop_zero || meas_all || never_measured) {
            *drove = true;
            // The root tracks the window: after a resize its stored
            // frame is stale, so re-measure at the new extent — the
            // stored frame only wins for deeper subtree roots whose
            // size genuinely came from a prior pass.
            let (w, hgt) = if depth == 0 {
                root_extent
            } else {
                // A content root beneath a host-created parent (the
                // synthetic legacy `android.R.id.content` frame) has
                // no prior frame of its own. Falling back to the
                // whole window would overflow the parent's smaller
                // content area by exactly the chrome height.
                measure_drive_extent(
                    info.frame,
                    vm.dex_view(info.parent).and_then(|p| p.frame),
                    // Chrome-inclusive fallback heights must never reach
                    // a first-pass measurement anywhere in the chain —
                    // same phantom-generation defect as the depth-0
                    // root_extent path (solitaire_cg board bitmap
                    // allocated at 780 when the game view sits below the
                    // content root, cont.9632).
                    if drive.legacy_chrome {
                        (win_w, (win_h - 56).max(1))
                    } else {
                        (win_w, win_h)
                    },
                )
            };
            // Compose no-dirty short-circuit workaround: AndroidComposeView's
            // measure pass no-ops once the first (zero-content) pass consumed
            // the root's dirty flag, so content measured later never bubbles
            // up. Force the root subtree dirty before driving measure while
            // the view still has no frame — once measurement succeeds the
            // zero-frame scan stops re-entering this path.
            if dbg_flag("OVELO_COMPOSE_FORCEDRIVE") && (info.desc.contains("AndroidComposeView") || info.desc.contains("androidx/compose/ui/platform/")) && info.frame.map(|f| f.2 - f.0 == 0 || f.3 - f.1 == 0).unwrap_or(true) {
                if let Some(V::Ref(root)) = vm.get_object_field(
                    h,
                    "Landroidx/compose/ui/platform/AndroidComposeView;",
                    "root",
                ) {
                    if root != 0 {
                        let r = vm.call_virtual(root, "invalidateMeasurementForSubtree", &[]);
                        if viewdbg() {
                            eprintln!("[viewdbg] forceMeasureTheSubtree h{root} -> {:?}", r.is_ok());
                        }
                    }
                }
            }
            // Respect wrap_content semantics: forcing EXACTLY on a wrap
            // axis inflates the view to the drive extent and — through the
            // measure preseed — cements it permanently (KeePassDX entry
            // rows: the empty wrap spacer container measured full row
            // width, pushing every field value off-screen right, cont.705).
            // AOSP only ever hands EXACTLY to match_parent/exact-dim
            // children; wrap children get AT_MOST of the offer.
            const MS_AT_MOST: i32 = 2 << 30;
            let (lpw, lph) = ovelo_dexrt::view_lp_dims(vm, h);
            let spec_w = if lpw == -2 {
                MS_AT_MOST | w
            } else if lpw >= 0 {
                MS_EXACTLY | lpw
            } else {
                MS_EXACTLY | w
            };
            let spec_h = if lph == -2 {
                MS_AT_MOST | hgt
            } else if lph >= 0 {
                MS_EXACTLY | lph
            } else {
                MS_EXACTLY | hgt
            };
            let msr = std::env::var_os("OVELO_MSRDBG").is_some()
                && (info.desc.contains("CoordinatorLayout")
                    || info.desc.contains("TabLayout")
                    || info.desc.contains("AppBarLayout")
                    || info.desc.contains("NestedScrollView")
                    || info.desc.contains("SwipeRefreshLayout")
                    || info.desc.contains("LinearLayout")
                    || info.desc.contains("FrameLayout")
                    || info.desc.contains("RecyclerView")
                    || info.desc.contains("CollapsingToolbarLayout"));
            if msr {
                eprintln!("[msrdbg] drive h{h} {} lp=({lpw},{lph}) spec=({spec_w:#x},{spec_h:#x})", info.desc);
            }
            if let Err(e) = vm.call_virtual(
                h,
                "measure",
                &[V::I32(spec_w), V::I32(spec_h)],
            ) {
                if viewdbg() {
                    eprintln!("[viewdbg] measure {} err {e}", info.desc);
                }
                if msr {
                    eprintln!("[msrdbg] measure ERR h{h} {} {e}", info.desc);
                }
            } else if msr {
                let mf = vm.dex_view_frame(h);
                eprintln!("[msrdbg] measure ok h{h} {} frame_after={mf:?}", info.desc);
            }
            // Circular-measure-ordering convergence pass: dex layout math
            // (LinearLayoutManager et al) reads child dimensions mid-pass
            // before they are final, collapsing rows 156 -> 48/8px; the
            // collapsed intermediate then sticks because rebind completion
            // never re-drives a clean pass. A second measure reads the
            // now-final child dims from pass one. Env-gated: the pass cost
            // roughly doubles measure work, so validate before defaulting.
            if std::env::var_os("OVELO_MEAS_SECOND_PASS").is_some() {
                ovelo_dexrt::mark_layout_requested(vm, h);
                let _ = vm.call_virtual(
                    h,
                    "measure",
                    &[V::I32(spec_w), V::I32(spec_h)],
                );
            }
            // `info.frame` is the visual frame (layout position plus
            // translation). Feeding it back as the layout position while
            // the translation is still active would accumulate the offset
            // on every relayout.
            let (l, t) = info
                .frame
                .map(|f| (f.0 - info.translation.0, f.1 - info.translation.1))
                .unwrap_or((0, 0));
            if let Err(e) = vm.call_virtual(
                h,
                "layout",
                &[V::I32(l), V::I32(t), V::I32(l + w), V::I32(t + hgt)],
            ) {
                if viewdbg() {
                    eprintln!("[viewdbg] layout {} err {e}", info.desc);
                }
            } else {
                ovelo_dexrt::clear_layout_requested_after_dex_layout(vm, h);
            }
            if dbg_flag("OVELO_MEASDBG") && info.desc.contains("RecyclerView") && h >= 10_000_000 {
                static N2: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                if N2.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 6 {
                    let hdv = vm.has_dex_virtual(h, "onLayout", &["Z", "I", "I", "I", "I"]);
                    eprintln!("[measdbg] layout-drive h{h} hdv={hdv} {}", info.desc);
                }
            }
            if viewdbg() && info.desc.contains("ViewPager") {
                let fields: Vec<String> = match vm.heap().get(h) {
                    Some(ovelo_dexrt::Obj::Instance { fields, .. })
                    | Some(ovelo_dexrt::Obj::Host { fields, .. }) => fields
                        .values()
                        .filter_map(|v| match v {
                            V::Ref(x) if *x != 0 => {
                                let mut s = format!("h{x}:{}", vm.dbg_class_of(*x));
                                // One level deeper: the adapter's own
                                // ref fields + host list lengths.
                                if let Some(ovelo_dexrt::Obj::Instance { fields: f2, .. }) =
                                    vm.heap().get(*x)
                                {
                                    let inner: Vec<String> = f2
                                        .values()
                                        .filter_map(|v2| match v2 {
                                            V::Ref(y) if *y != 0 => {
                                                let mut t = format!("h{y}:{}", vm.dbg_class_of(*y));
                                                if let Some(ovelo_dexrt::Obj::Host {
                                                    state: ovelo_dexrt::HostState::List(l),
                                                    ..
                                                }) = vm.heap().get(*y)
                                                {
                                                    t.push_str(&format!("(len={})", l.len()));
                                                }
                                                Some(t)
                                            }
                                            _ => None,
                                        })
                                        .collect();
                                    s.push_str(&format!("->{inner:?}"));
                                }
                                Some(s)
                            }
                            _ => None,
                        })
                        .collect(),
                    _ => Vec::new(),
                };
                eprintln!("[viewdbg] pager {h} ref-fields: {fields:?}");
            }
            if viewdbg() && info.desc.contains("RecyclerView") {
                match vm.call_virtual(h, "getAdapter", &[]) {
                    Ok(Some(V::Ref(ad))) if ad != 0 => {
                        let n = vm
                            .call_virtual(ad, "getItemCount", &[])
                            .ok()
                            .flatten()
                            .map(|v| format!("{v:?}"))
                            .unwrap_or("?".into());
                        eprintln!("[viewdbg] recycler {h} adapter=h{ad} count={n}");
                        let afields: Vec<String> = match vm.heap().get(ad) {
                            Some(ovelo_dexrt::Obj::Instance { fields, .. }) => fields
                                .values()
                                .filter_map(|v| match v {
                                    V::Ref(y) if *y != 0 => {
                                        let mut t = format!("h{y}:{}", vm.dbg_class_of(*y));
                                        if let Some(ovelo_dexrt::Obj::Host {
                                            state: ovelo_dexrt::HostState::List(l),
                                            ..
                                        }) = vm.heap().get(*y)
                                        {
                                            t.push_str(&format!("(len={})", l.len()));
                                        }
                                        Some(t)
                                    }
                                    _ => None,
                                })
                                .collect(),
                            _ => Vec::new(),
                        };
                        eprintln!("[viewdbg] adapter {ad} fields: {afields:?}");
                    }
                    other => eprintln!("[viewdbg] recycler {h} getAdapter -> {other:?}"),
                }
                let fields: Vec<String> = match vm.heap().get(h) {
                    Some(ovelo_dexrt::Obj::Instance { fields, .. })
                    | Some(ovelo_dexrt::Obj::Host { fields, .. }) => fields
                        .iter()
                        .map(|(k, v)| {
                            let vs = match v {
                                V::Ref(x) => format!("h{x}"),
                                V::I32(x) => format!("{x}"),
                                other => format!("{other:?}"),
                            };
                            format!("{}={vs}", vm.dbg_field_name(*k))
                        })
                        .collect(),
                    _ => Vec::new(),
                };
                eprintln!("[viewdbg] recycler {h} fields: {fields:?}");
            }
        }
        // Android's View.draw pipeline calls computeScroll() while a
        // Scroller is active. The host renderer snapshots dex state
        // without executing View.draw, so drive the override at layout
        // boundaries instead; otherwise ViewPager smooth-scrolls start a
        // Scroller whose curr position never advances.
        if drive.scroll {
            ovelo_dexrt::drive_compute_scroll(vm, h);
        }
        // Re-snapshot: the layout pass may have attached children.
        let kids = vm.dex_view(h).map(|i| i.children).unwrap_or_default();
        for ch in kids {
            // Popup/Toast/dialog roots composite as overlay windows — in
            // AOSP they live outside the activity hierarchy entirely.
            // Measuring them in-place inflates their small fixed geometry
            // to content size (the "Database opened" toast ballooning to
            // 248x364 and covering the row list), so the activity pass
            // leaves their frames untouched.
            if ovelo_dexrt::is_popup_root(vm, ch) {
                continue;
            }
            walk(vm, ch, depth + 1, win, drove, drive, zero_scan, zero_counts);
        }
    }
    // Bottom-up zero-frame scan, once per pass: the per-node
    // `subtree_has_zero_frame` recursion re-walked every descendant of
    // every subtree-root candidate (O(n^2) with a dex_view lookup —
    // itself a chain walk plus string clones — per node), and dominated
    // boot-time CPU profiles end to end. One iterative post-order pass
    // computes the same answers in O(n); the map is a heuristic input
    // only, so mild staleness within the pass is acceptable.
    let mut zero_scan: std::collections::HashMap<u32, bool> = std::collections::HashMap::new();
    let mut zero_counts: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
    {
        let mut child_lists: std::collections::HashMap<u32, Vec<u32>> = std::collections::HashMap::new();
        let mut own_zero: std::collections::HashMap<u32, bool> = std::collections::HashMap::new();
        let mut order: Vec<u32> = Vec::new();
        let mut stack = vec![root];
        let mut seen = std::collections::HashSet::new();
        while let Some(h) = stack.pop() {
            if !seen.insert(h) {
                continue;
            }
            if let Some(info) = vm.dex_view(h) {
                order.push(h);
                // Measurement-state-aware scan (cont.9854): a view whose
                // frame was pre-seeded nonzero but which never ran a
                // measure pass is just as unlaid-out as a zero-framed one.
                // klondike's tableau: the content root carried a full-window
                // frame from the start and the fallback layout wrote nonzero
                // strip frames for never-measured cards, so the frame-only
                // scan never re-drove measure — cards stayed meas=0x0 forever.
                // GONE views are never measured or laid out BY DESIGN —
                // they must not count as measurement-pending, or the scan
                // stays permanently true and the re-drive churns dirty
                // frames forever (cont.9865).
                let gone = ovelo_dexrt::view_is_gone_pub(vm, h);
                let zero = !gone
                    && (!matches!(info.frame, Some((l, t, r, b)) if r - l > 0 && b - t > 0)
                        || !ovelo_dexrt::view_measured(vm, h));
                own_zero.insert(h, zero);
                child_lists.insert(h, info.children.clone());
                for c in &info.children {
                    stack.push(*c);
                }
            }
        }
        for h in order.iter().rev() {
            let own = own_zero.get(h).copied().unwrap_or(false);
            let mut count = if own { 1u32 } else { 0 };
            let mut z = own;
            if let Some(kids) = child_lists.get(h) {
                for c in kids {
                    count = count.saturating_add(zero_counts.get(c).copied().unwrap_or(0));
                    if zero_scan.get(c).copied().unwrap_or(false) {
                        z = true;
                    }
                }
            }
            zero_scan.insert(*h, z);
            zero_counts.insert(*h, count);
        }
    }
    let mut drove = false;
    walk(
        vm,
        root,
        0,
        (win_w, win_h),
        &mut drove,
        Drive {
            layout: do_layout,
            scroll: do_scroll,
            legacy_chrome: vm.legacy_actionbar_decor(activity).is_some(),
        },
        &zero_scan,
        &zero_counts,
    );
    // Android fires OnGlobalLayoutListener after an actual layout pass.
    // Firing it for a skipped clean-tree walk just re-enters guest code
    // every frame; adapter fills still get the real pass that lays them out.
    if do_layout {
        if drove {
            ovelo_dexrt::mark_content_frame_layout_done(vm, activity);
            vm.release_view_posts_after_layout();
        }
        ovelo_dexrt::fire_pre_draw(vm, root);
        if drove {
            ovelo_dexrt::fire_global_layout(vm, root);
        }
        vm.layout_gen_done.set(vm.view_gen);
    }
    if dbg_flag("OVELO_RVDBG") {
        fn brief(vm: &Vm, h: u32, depth: usize, out: &mut Vec<String>) {
            if depth > 3 || out.len() >= 18 {
                return;
            }
            let Some(info) = vm.dex_view(h) else { return };
            let text = info
                .text
                .as_deref()
                .map(|t| format!(" text={:?}", t.chars().take(32).collect::<String>()))
                .unwrap_or_default();
            out.push(format!(
                "{}h{} {} frame={:?} vis={} a={:.2} kids={}{}",
                "  ".repeat(depth),
                h,
                info.desc,
                info.frame,
                info.visible,
                info.alpha,
                info.children.len(),
                text
            ));
            for ch in info.children.iter().take(6) {
                brief(vm, *ch, depth + 1, out);
            }
        }
        for h in vm.heap.live_handles() {
            let Some(info) = vm.dex_view(h) else { continue };
            if !info.desc.contains("RecyclerView") {
                continue;
            }
            let mut lines = Vec::new();
            brief(vm, h, 0, &mut lines);
            let count = vm
                .call_virtual(h, "getAdapter", &[])
                .ok()
                .flatten()
                .and_then(|v| match v {
                    V::Ref(ad) if ad != 0 => vm
                        .call_virtual(ad, "getItemCount", &[])
                        .ok()
                        .flatten()
                        .map(|c| format!("{c:?}")),
                    _ => None,
                })
                .unwrap_or_else(|| "?".into());
            eprintln!(
                "[rvdbg] frame={frame} rv h{} count={} kids={} frame={:?} req={} vis={}",
                h,
                count,
                info.children.len(),
                info.frame,
                info.layout_requested,
                info.visible
            );
            for line in lines.into_iter().take(18) {
                eprintln!("[rvdbg]   {line}");
            }
        }
    }
}


/// Extent a measure/layout re-drive uses for a dex subtree root: the view's
/// own prior frame when it has one, else its parent's, else the window.
/// Whether a zero-framed interop view qualifies for the host measure
/// re-drive. viewinterop containers (ViewFactoryHolder) are classic-view
/// bridges: compose delegates their measurement to the embedded classic
/// hierarchy, and when that delegation never arrives the container sits
/// at 0x0 forever — visually erasing its whole subtree even though the
/// content inside measures and hit-tests correctly. compose/platform
/// owners (AndroidComposeView itself) stay excluded: those are measured
/// by compose's own pass and the re-drive would fight it.
fn interop_redrive_eligible(parent_is_dex: bool, desc: &str, frame: Option<(i32, i32, i32, i32)>) -> bool {
    // Scoped to genuine interop bridges: the lane exists for late-added
    // subtrees the dex measure chain never reaches (fragment containers
    // embedded in compose, classic views inside viewinterop holders).
    // Firing for ANY zero-framed classic view re-measures it with an
    // EXACTLY full-extent spec outside the parent's own measure pass —
    // stomping correct parent-computed measurements and destabilizing
    // the whole tree's fixpoint (kpnoredrive vs kpraw: identical probes,
    // menu positions 85/86 correct with the lane scoped vs ~25%
    // correct unscoped — cont.1044).
    let interop_class = desc.contains("viewinterop")
        || desc.contains("FragmentContainer");
    parent_is_dex
        && interop_class
        && !matches!(frame, Some((l, t, r, b)) if r - l > 0 && b - t > 0)
}

/// Bidirectional reachability (cont.1468-1469): walking parent
/// back-links upward is not enough — dex removals update the parent's
/// children array but leave the child back-link intact, so dead
/// generations falsely "reach" the window root. Each hop must verify
/// the parent still lists the child. Pure helper for regression tests.
#[cfg(test)]
fn reachability_bidirectional(
    start: u32,
    parent_of: &dyn Fn(u32) -> u32,
    children_of: &dyn Fn(u32) -> Vec<u32>,
    is_root: &dyn Fn(u32) -> bool,
) -> bool {
    let mut cur = start;
    for _ in 0..64 {
        if is_root(cur) {
            return true;
        }
        let p = parent_of(cur);
        if p == 0 || p == cur {
            return false;
        }
        if !children_of(p).contains(&cur) {
            return false;
        }
        cur = p;
    }
    false
}

fn measure_drive_extent(
    own: Option<(i32, i32, i32, i32)>,
    parent: Option<(i32, i32, i32, i32)>,
    win: (i32, i32),
) -> (i32, i32) {
    // A zero-area frame is never a genuine measurement: feeding it back as
    // the drive spec re-measures the view with EXACTLY 0x0, which produces
    // another zero frame — a self-sustaining loop that permanently blanks
    // late-attached compose owners. Fall through to the parent extent (or
    // the window) instead; legitimately empty views re-measure to zero
    // through their own dex logic regardless of the spec size they receive.
    // The same self-sustaining loop exists at 1x1 (K-9 post-navigation
    // blank screen, compat.md cont.149-156): a transient degenerate pass
    // measures a subtree root at 1x1, the nonzero check accepted it, and
    // every re-drive then re-measured at exactly 1x1 forever. A frame
    // degenerate in BOTH dimensions (<=1px each) is never a genuine
    // measurement for a subtree root — legitimately content-sized views
    // re-measure to their content size through their own dex logic
    // regardless of the spec they are fed. One-dimensional thin frames
    // (1x640 dividers) are NOT treated as degenerate: they can be real.
    fn nonzero(f: (i32, i32, i32, i32)) -> Option<(i32, i32)> {
        let (w, h) = (f.2 - f.0, f.3 - f.1);
        ((w > 0 && h > 0) && !(w <= 1 && h <= 1)).then_some((w, h))
    }
    own.and_then(nonzero)
        .or_else(|| parent.and_then(nonzero))
        .unwrap_or(win)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ovelo_dex::testdex::{build, C, M};

    fn cls(name: &'static str, methods: Vec<M>) -> C {
        C {
            ext: false,
            class: name,
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods,
        }
    }
    /// A framework-stub class: contributes method_ids/types, no class_def.
    fn ext(name: &'static str, methods: Vec<M>) -> C {
        C {
            ext: true,
            ..cls(name, methods)
        }
    }
    fn virt(name: &'static str, params: &'static [&'static str], insns: Vec<u16>) -> M {
        M {
            name,
            ret: "V",
            params,
            is_virtual: true,
            regs: 6,
            ins: 0,
            outs: 2,
            insns,
            tries: vec![],
            lits: &[],
        }
    }
    fn dir(name: &'static str, params: &'static [&'static str], insns: Vec<u16>) -> M {
        M {
            is_virtual: false,
            ..virt(name, params, insns)
        }
    }
    fn fonts() -> Rc<FontSet> {
        let mut fs = FontSet::new();
        fs.push(Box::new(
            ovelo_ui::TtfFont::from_bytes(include_bytes!("../tests/geneva.ttf"))
                .expect("font parses"),
        ));
        Rc::new(fs)
    }

    /// Patch every placeholder u16 `from` with `to` (sentinel-based — no
    /// positional guessing like the dexrt tests).
    fn patch(b: &mut [u8], from: u16, to: u16) {
        for i in (0..b.len() - 1).step_by(2) {
            if u16::from_le_bytes([b[i], b[i + 1]]) == from {
                b[i..i + 2].copy_from_slice(&to.to_le_bytes());
            }
        }
    }

    // invoke-virtual {vC..vG},m: [0x6e|count<<12|G<<8, midx, F|E<<4|D<<8|C]
    // — C is the first arg reg, then D,E,F nibbles.
    // Sentinels: type 0xEExx, method 0xEDxx, string 0xE5xx.
    const T_BTN: u16 = 0xEE01;
    const T_LN: u16 = 0xEE02;
    const M_BINIT: u16 = 0xED01;
    const M_OINIT: u16 = 0xED02;
    const M_BTEXT: u16 = 0xED03;
    const M_BCLICK: u16 = 0xED04;
    const M_ACV: u16 = 0xED05;
    const M_TTEXT: u16 = 0xED06;
    const M_BSIZE: u16 = 0xED07;
    const M_SCV2: u16 = 0xED08;
    const M_DINIT: u16 = 0xED09;
    const M_DCV: u16 = 0xED0A;
    const T_VIEW: u16 = 0xEE03;
    const T_DLG: u16 = 0xEE04;
    const S_HELLO: u16 = 0xE501;
    const S_CLICKED: u16 = 0xE502;

    /// DEX: guest `LAct` Activity builds a Button in onCreate; `LL`
    /// implements OnClickListener and calls `view.setText("Clicked")`.
    fn guest_dex() -> Vec<u8> {
        let stubs = vec![
            ext("Landroid/content/Context;", vec![]),
            ext("Landroid/view/View;", vec![]),
            ext("Landroid/view/View$OnClickListener;", vec![]),
            ext("Ljava/lang/CharSequence;", vec![]),
            ext("Ljava/lang/Object;", vec![dir("<init>", &[], vec![0x000e])]),
            ext(
                "Landroid/app/Activity;",
                vec![virt(
                    "setContentView",
                    &["Landroid/view/View;"],
                    vec![0x000e],
                )],
            ),
            // A subclass descriptor naming the method — the DEX may
            // reference setContentView through it instead of Activity.
            ext(
                "LSubAct;",
                vec![virt(
                    "setContentView",
                    &["Landroid/view/View;"],
                    vec![0x000e],
                )],
            ),
            // An UNRELATED class with the same name+sig — its call must
            // not reach Activity's host stub.
            ext(
                "Landroid/app/Dialog;",
                vec![
                    dir("<init>", &["Landroid/content/Context;"], vec![0x000e]),
                    virt("setContentView", &["Landroid/view/View;"], vec![0x000e]),
                ],
            ),
            ext(
                "Landroid/widget/TextView;",
                vec![
                    dir("<init>", &["Landroid/content/Context;"], vec![0x000e]),
                    virt("setText", &["Ljava/lang/CharSequence;"], vec![0x000e]),
                    virt("setTextSize", &["F"], vec![0x000e]),
                ],
            ),
            ext(
                "Landroid/widget/Button;",
                vec![
                    dir("<init>", &["Landroid/content/Context;"], vec![0x000e]),
                    virt("setText", &["Ljava/lang/CharSequence;"], vec![0x000e]),
                    virt("setTextSize", &["F"], vec![0x000e]),
                    virt(
                        "setOnClickListener",
                        &["Landroid/view/View$OnClickListener;"],
                        vec![0x000e],
                    ),
                ],
            ),
        ];
        // LL.onClick(View): this=v2, view=v3. setText(v3,"Clicked").
        let listener = C {
            ifaces: &["Landroid/view/View$OnClickListener;"],
            ..cls(
                "LL;",
                vec![M {
                    name: "onClick",
                    lits: &["Clicked"],
                    ins: 2,
                    regs: 4,
                    ..virt(
                        "onClick",
                        &["Landroid/view/View;"],
                        vec![
                            0x001a, S_CLICKED, // const-string v0,"Clicked"
                            0x206e, M_TTEXT,
                            0x0003, // invoke-virtual {v3,v0} TextView.setText
                            0x000e,
                        ],
                    )
                }],
            )
        };
        // LSubAct subclasses Activity — so a setContentView reference
        // via it is a legit subclass ref (unlike Dialog's).
        let sub_act = C {
            sup: Some("Landroid/app/Activity;"),
            ..cls("LSubAct;", vec![])
        };
        // LAct.onCreate(Bundle): this=v4, savedState=v5.
        let act = C {
            sup: Some("Landroid/app/Activity;"),
            ..cls(
                "LAct;",
                vec![M {
                    name: "onCreate",
                    lits: &["Hello"],
                    ins: 2,
                    regs: 6,
                    ..virt(
                        "onCreate",
                        &["Landroid/os/Bundle;"],
                        vec![
                            0x0022, T_BTN, // new-instance v0,Button
                            0x2070, M_BINIT, 0x0040, // invoke-direct {v0,v4} Button.<init>
                            0x001f, T_VIEW, // check-cast v0,View (Button IS-A View)
                            0x0314, 0x0000, 0x41A0, // const v3,#0x41A00000 (20f as I32)
                            0x206e, M_BSIZE,
                            0x0030, // invoke-virtual {v0,v3} Button.setTextSize
                            0x0122, T_LN, // new-instance v1,LL
                            0x1070, M_OINIT, 0x0001, // invoke-direct {v1} Object.<init>
                            0x021a, S_HELLO, // const-string v2,"Hello"
                            0x206e, M_BTEXT, 0x0020, // invoke-virtual {v0,v2} Button.setText
                            0x206e, M_BCLICK,
                            0x0010, // invoke-virtual {v0,v1} Button.setOnClickListener
                            0x206e, M_BCLICK,
                            0x0050, // invoke-virtual {v0,v5} — null clears it
                            0x206e, M_BCLICK, 0x0010, // re-set the listener
                            0x0322, T_DLG, // new-instance v3,Dialog
                            0x2070, M_DINIT, 0x0043, // invoke-direct {v3,v4} Dialog.<init>
                            // Dialog.setContentView must NOT reach Activity's stub
                            // (v1 is a listener, not a view — a wrong dispatch errors).
                            0x206e, M_DCV, 0x0013, 0x206e, M_SCV2,
                            0x0004, // invoke-virtual {v4,v0} LSubAct.setContentView
                            0x000e,
                        ],
                    )
                }],
            )
        };
        let mut classes = stubs;
        classes.push(listener);
        classes.push(sub_act);
        classes.push(act);
        let (mut b, ix) = build(&classes);
        patch(&mut b, T_BTN, ix.t("Landroid/widget/Button;") as u16);
        patch(&mut b, T_LN, ix.t("LL;") as u16);
        patch(
            &mut b,
            M_BINIT,
            ix.m("Landroid/widget/Button;", "<init>") as u16,
        );
        patch(&mut b, M_OINIT, ix.m("Ljava/lang/Object;", "<init>") as u16);
        patch(
            &mut b,
            M_BTEXT,
            ix.m("Landroid/widget/Button;", "setText") as u16,
        );
        patch(
            &mut b,
            M_BCLICK,
            ix.m("Landroid/widget/Button;", "setOnClickListener") as u16,
        );
        patch(
            &mut b,
            M_ACV,
            ix.m("Landroid/app/Activity;", "setContentView") as u16,
        );
        patch(
            &mut b,
            M_TTEXT,
            ix.m("Landroid/widget/TextView;", "setText") as u16,
        );
        patch(
            &mut b,
            M_BSIZE,
            ix.m("Landroid/widget/Button;", "setTextSize") as u16,
        );
        patch(&mut b, M_SCV2, ix.m("LSubAct;", "setContentView") as u16);
        patch(
            &mut b,
            M_DINIT,
            ix.m("Landroid/app/Dialog;", "<init>") as u16,
        );
        patch(
            &mut b,
            M_DCV,
            ix.m("Landroid/app/Dialog;", "setContentView") as u16,
        );
        patch(&mut b, T_VIEW, ix.t("Landroid/view/View;") as u16);
        patch(&mut b, T_DLG, ix.t("Landroid/app/Dialog;") as u16);
        patch(&mut b, S_HELLO, ix.s_idx("Hello") as u16);
        patch(&mut b, S_CLICKED, ix.s_idx("Clicked") as u16);
        b
    }

    #[test]
    fn guest_builds_view_and_click_roundtrips() {
        let ui = GuestUi::new(200, 100, fonts());
        let mut vm = Vm::new(ovelo_dex::DexFile::open(guest_dex()).unwrap()).unwrap();
        GuestUi::register(&ui, &mut vm);
        let act = vm.instantiate("LAct;").expect("LAct instantiates");
        vm.call_virtual(act, "onCreate", &[V::Ref(0)])
            .expect("onCreate runs");

        // The guest Button is the content view and renders text.
        {
            let mut s = ovelo_ui::Surface::new(200, 100).unwrap();
            ui.borrow_mut().root.draw_to(&mut s);
            let (r, _, _, _) = s.pixel(2, 12).straight();
            assert_eq!(r, 0xDD, "button bg drawn"); // Button.bg default
        }
        // Tap it: down+up inside → one (listener, view) click queued.
        {
            let mut u = ui.borrow_mut();
            assert!(u.root.dispatch_touch(true, 5, 5));
            assert!(u.root.dispatch_touch(false, 5, 5));
            let pending = u.drain_clicks();
            assert_eq!(pending.len(), 1);
            let (listener, view) = pending[0];
            drop(u);
            // Pump: guest onClick → setText("Clicked") on the Button.
            vm.call_virtual(listener, "onClick", &[V::Ref(view)])
                .expect("onClick runs");
        }
        let u = ui.borrow();
        // Find the bound Button handle via the queue's view arg replay:
        // any bound view that is a Btn must now hold "Clicked".
        let mut found = false;
        for h in 0..16u32 {
            if let Some(rc) = u.view(h) {
                if let GuestView::Btn(b) = &*rc.borrow() {
                    assert_eq!(b.tv.text, "Clicked");
                    found = true;
                }
            }
        }
        assert!(found, "button handle bound");
    }

    /// Regression (cont.1193): a leaf view carrying bitmap imagery must
    /// seed its desired size from the bitmap dims — AOSP ImageView
    /// resolves wrap_content through the drawable intrinsic size. Pre-fix
    /// wrap/wrap icon ImageViews measured to 0x0 and the
    /// CollapsingToolbarLayout collapsed onto the toolbar band.
    #[test]
    fn dex_image_seeds_leaf_desired_size() {
        let mut v = GuestView::Plain(crate::view::View::new(
            Length::WrapContent,
            Length::WrapContent,
            Size { w: 0, h: 0 },
        ));
        let px = std::rc::Rc::new(vec![255u8; 96 * 96 * 4]);
        let info = ovelo_dexrt::DexViewInfo {
            desc: "Landroidx/appcompat/widget/AppCompatImageView;".into(),
            is_group: false,
            text: None,
            hint: None,
            text_size: None,
            text_color: None,
            text_bold: false,
            text_weight: 0,
            text_font_key: 0,
            bg_color: None,
            bg_specified: false,
            bg_insets: (0, 0, 0, 0),
            elevation: 0.0,
            corner_radius: 0,
            bg_stroke: None,
            bg_image: None,
            lp_w: -2,
            lp_h: -2,
            lp_weight: 0.0,
            lp_margins: (0, 0, 0, 0),
            lp_gravity: 0,
            visible: true,
            alpha: 1.0,
            listener: 0,
            frame: None,
            translation: (0, 0),
            scale: (1.0, 1.0),
            layout_requested: false,
            image: Some((96, 96, px)),
            padding: (0, 0, 0, 0),
            scale_type: 0,
            parent: 0,
            children: vec![],
            gravity: 0,
            clip_children: true,
            max_lines: None,
            ellipsize: 0,
            single_line: false,
            seek: None,
            spinner_caret: None,
            ring: None,
            scroll_x: 0,
            scroll_y: 0,
            linear_vertical: true,
            compound_checked: None,
            switch_widget: false,
            adapter_row: false,
        };
        update_dex_view(&mut v, &info, 0);
        let d = v.view().desired;
        assert_eq!((d.w, d.h), (96, 96), "wrap/wrap image leaf desired = bitmap dims");
    }

    #[test]
    fn resetting_a_clean_view_still_draws() {
        let ui = GuestUi::new(64, 64, fonts());
        let rc = Rc::new(RefCell::new(GuestView::Plain(crate::view::View::new(
            Length::WrapContent,
            Length::WrapContent,
            Size { w: 4, h: 4 },
        ))));
        {
            let mut u = ui.borrow_mut();
            u.root.set_content_view(Box::new(SharedView(rc.clone())));
            let mut s = ovelo_ui::Surface::new(64, 64).unwrap();
            u.root.draw_to(&mut s);
            assert!(!u.root.is_dirty());
            // Re-attach the same (clean) view — must redraw.
            u.root.set_content_view(Box::new(SharedView(rc)));
            assert!(u.root.is_dirty());
        }
    }
    /// Regression: a zero-sized prior frame must never feed back into the
    /// measure drive as the spec size — a compose owner whose first pass
    /// landed a zero frame would otherwise be re-measured with EXACTLY 0x0
    /// forever (self-sustaining zero loop; the parent extent is the correct
    /// fallback because zero frames never reflect real measured content).
    #[test]
    fn viewinterop_containers_are_interop_redrive_eligible() {
        // Regression for the edit-screen erasure (compat.md cont.119-120):
        // the navigation-created ViewFactoryHolder sat at 0x0 forever —
        // the compose exclusion in the re-drive filter swallowed it even
        // though its measurement is classic-view business. Pre-fix this
        // test fails: the viewinterop carve-out is absent.
        let zero = Some((0, 0, 0, 0));
        let real = Some((0, 0, 360, 640));
        let vfh = "Landroidx/compose/ui/viewinterop/ViewFactoryHolder;";
        assert!(interop_redrive_eligible(true, vfh, zero));
        assert!(interop_redrive_eligible(true, "Landroidx/fragment/app/FragmentContainerView;", zero));
        // compose platform owners stay excluded — compose measures them
        assert!(!interop_redrive_eligible(true, "Landroidx/compose/ui/platform/AndroidComposeView;", zero));
        assert!(!interop_redrive_eligible(true, "Landroidx/compose/ui/platform/ComposeView;", zero));
        // non-dex parent / already-laid-out / nonzero frame: no redrive
        assert!(!interop_redrive_eligible(false, vfh, zero));
        assert!(!interop_redrive_eligible(true, vfh, real));
        // Classic-app zero-framed containers are NEVER eligible: firing
        // for them re-measures with an EXACTLY full-extent spec outside
        // the parent's own pass, stomping correct guest measurements and
        // destabilizing the tree fixpoint — cont.1044: identical probes
        // placed the entry-screen ActionMenuView correctly in only ~25%
        // of passes with the unscoped lane vs 92/93 scoped.
        assert!(!interop_redrive_eligible(true, "Landroidx/constraintlayout/widget/ConstraintLayout;", zero));
        assert!(!interop_redrive_eligible(true, "Landroid/widget/FrameLayout;", zero));
        assert!(!interop_redrive_eligible(true, "Landroidx/appcompat/widget/ActionMenuView;", zero));
    }

    #[test]
    fn zero_frame_does_not_feed_back_into_measure_drive() {
        let zero = Some((0, 0, 0, 0));
        let parent = Some((0, 0, 360, 576));
        assert_eq!(measure_drive_extent(zero, parent, (360, 640)), (360, 576));
        // No parent either: the window extent is the fallback.
        assert_eq!(measure_drive_extent(zero, None, (360, 640)), (360, 640));
        // Nonzero prior frames still win — a genuinely measured subtree
        // root must keep its own size.
        assert_eq!(
            measure_drive_extent(Some((10, 20, 210, 220)), parent, (360, 640)),
            (200, 200)
        );
        // Degenerate zero-width-only frames are also never fed back.
        assert_eq!(
            measure_drive_extent(Some((0, 0, 0, 280)), parent, (360, 640)),
            (360, 576)
        );
    }

    #[test]
    fn degenerate_one_pixel_frame_does_not_feed_back_into_measure_drive() {
        // A 1x1 frame is never a genuine measurement for a subtree root:
        // feeding it back as the drive spec re-measures the view at exactly
        // 1x1 forever — the self-sustaining degenerate loop behind the K-9
        // post-navigation blank screen (compat.md cont.149-156), where the
        // ComposeView went 360x640 -> 1x1 during the transition and never
        // recovered. A genuinely 1x1 content-measured view re-measures to
        // 1x1 through its own dex logic regardless of the incoming spec.
        let one = Some((0, 0, 1, 1));
        let parent = Some((0, 0, 360, 576));
        assert_eq!(measure_drive_extent(one, parent, (360, 640)), (360, 576));
        assert_eq!(measure_drive_extent(one, None, (360, 640)), (360, 640));
        // Larger non-degenerate frames still win over the parent.
        assert_eq!(
            measure_drive_extent(Some((0, 0, 2, 2)), parent, (360, 640)),
            (2, 2)
        );
    }
    #[test]
    fn bidirectional_reachability_requires_children_listing() {
        // Regression for the white-dots overpaint family (cont.1468-1469):
        // a dead-generation node whose parent back-link survives the dex
        // removal must NOT count as reaching the window root once the
        // parent stops listing it. Pre-fix this fails: upward-only walks
        // treat the stale back-link as reachability.
        let parent_of = |h: u32| match h {
            10 => 20,
            20 => 30,
            _ => 0,
        };
        let is_root = |h: u32| h == 30;
        // Parent 20 no longer lists 10 — removal happened, back-link stale.
        let children_cut = |h: u32| match h {
            20 => vec![99],
            30 => vec![20],
            _ => vec![],
        };
        assert!(!reachability_bidirectional(10, &parent_of, &children_cut, &is_root));
        // Still-listed child reaches the root.
        let children_ok = |h: u32| match h {
            20 => vec![10],
            30 => vec![20],
            _ => vec![],
        };
        assert!(reachability_bidirectional(10, &parent_of, &children_ok, &is_root));
        // Direct root: trivially reaches.
        assert!(reachability_bidirectional(30, &parent_of, &children_cut, &is_root));
    }
}
