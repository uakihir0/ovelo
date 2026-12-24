//! The real display loop (design doc §08, G1): a winit window presenting
//! guest frames through `softbuffer` (CPU blit — the Metal drawable path
//! replaces the sink later; the BufferQueue→Frame contract is unchanged).
//!
//! One [`HostWindow`] per app instance: on every `about_to_wait` (the
//! vsync beat) it runs [`Presenter::display`], converts the latched frame
//! to softbuffer's `0x00RRGGBB` pixels and presents. Resize propagates
//! through [`Presenter::resize`] so stale frames drop on both sides.

use std::num::NonZeroU32;
use std::rc::Rc;

use std::collections::VecDeque;

use ovelo_error::{ErrorCategory, OveloError, Phase, Result};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowId};

use crate::input::{MotionAction, MotionEvent, PointerState};
use crate::present::Presenter;

fn err(cause: &str) -> OveloError {
    OveloError::new(ErrorCategory::HostCrash, Phase::Host, cause)
}

/// Premultiplied RGBA8 → softbuffer's `u32` pixels (alpha dropped —
/// the window surface is opaque).
fn to_sb(px: &[u8], out: &mut [u32]) {
    for (d, c) in out.iter_mut().zip(px.as_chunks::<4>().0) {
        *d = ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | c[2] as u32;
    }
}

/// Nearest-neighbor upscale: the guest frame is logical-sized (the view
/// tree's coordinate space) while softbuffer presents physical pixels.
/// Each destination pixel samples its nearest source pixel — integer or
/// fractional ratios both resolve through the same division.
fn to_sb_scaled(px: &[u8], sw: usize, sh: usize, out: &mut [u32], dw: usize, dh: usize) {
    for y in 0..dh {
        let sy = (y * sh / dh).min(sh - 1);
        for x in 0..dw {
            let sx = (x * sw / dw).min(sw - 1);
            let off = (sy * sw + sx) * 4;
            let c = &px[off..off + 3];
            out[y * dw + x] = ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | c[2] as u32;
        }
    }
}

/// Per-beat driver hook type ([`run`] installs one): the whole window is
/// passed so the driver can both feed the presenter and drain input.
type VsyncHook = Box<dyn FnMut(&mut HostWindow)>;

#[cfg(target_os = "macos")]
mod escape_monitor {
    #![allow(unsafe_code)]

    use crate::KeyInput;
    use objc2::runtime::AnyObject;
    use std::collections::VecDeque;
    use std::ptr::NonNull;
    use std::sync::{Mutex, OnceLock};

    static QUEUE: OnceLock<Mutex<VecDeque<KeyInput>>> = OnceLock::new();

    fn queue() -> &'static Mutex<VecDeque<KeyInput>> {
        QUEUE.get_or_init(|| Mutex::new(VecDeque::new()))
    }

    pub fn drain() -> Vec<KeyInput> {
        queue()
            .lock()
            .map(|mut q| q.drain(..).collect())
            .unwrap_or_default()
    }

    /// WKWebView becomes first responder when clicked, so winit stops seeing
    /// even navigation keys. Intercept just Escape at the application boundary
    /// and turn it into Android Back; all other keys keep going to the page.
    pub fn install() {
        use objc2_app_kit::{NSEvent, NSEventMask, NSEventType};
        static MONITOR: OnceLock<()> = OnceLock::new();
        MONITOR.get_or_init(|| {
            let block = block2::RcBlock::new(|event: NonNull<NSEvent>| -> *mut NSEvent {
                let ev = unsafe { event.as_ref() };
                if ev.keyCode() == 53 {
                    let down = ev.r#type() == NSEventType::KeyDown;
                    if let Ok(mut q) = queue().lock() {
                        q.push_back(KeyInput {
                            action: if down { 0 } else { 1 },
                            keycode: 4,
                            unicode: 0,
                            text: String::new(),
                            repeat: false,
                            meta_state: 0,
                        });
                    }
                    return std::ptr::null_mut();
                }
                event.as_ptr()
            });
            let mask = NSEventMask::KeyDown | NSEventMask::KeyUp;
            let monitor: Option<objc2::rc::Retained<AnyObject>> =
                unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &block) };
            if let Some(monitor) = monitor {
                std::mem::forget(monitor);
            }
        });
    }
}

#[cfg(not(target_os = "macos"))]
mod escape_monitor {
    pub fn drain() -> Vec<crate::KeyInput> {
        Vec::new()
    }
    pub fn install() {}
}

/// One app window pumping a [`Presenter`] surface to the screen.
pub struct HostWindow {
    title: String,
    surface_id: u64,
    presenter: Presenter,
    window: Option<Rc<Window>>,
    sb_ctx: Option<softbuffer::Context<Rc<Window>>>,
    sb_surf: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
    /// Per-beat driver hook (set by [`run`]).
    vsync_hook: Option<VsyncHook>,
    /// Last cursor position (physical px, top-left origin).
    cursor: (f64, f64),
    /// Translated motion events waiting for the driver.
    input_q: VecDeque<MotionEvent>,
    key_q: VecDeque<crate::KeyInput>,
    modifiers: winit::keyboard::ModifiersState,
    modifier_sides: u8,
    /// Whether the primary pointer is currently down.
    pointer_down: bool,
    /// Native WebKit overlay for HTML5 `WebView` content.
    webview: crate::WebViewOverlay,
    /// Set when the guest's root activity has finished.
    exit_requested: bool,
    /// Launch in a landscape phone-sized logical viewport.
    landscape: bool,
    /// Pending surface-capture paths: the next presented frame is written
    /// to each as a window-chrome-free PNG (oracle-comparison harness).
    shot_q: Vec<std::path::PathBuf>,
    /// Newest presented frame (logical px, premul RGBA8) — the capture
    /// source when a shot request arrives while the guest is idle and no
    /// new frame presents.
    last_frame: Option<(Vec<u8>, u32, u32)>,
}

impl HostWindow {
    /// A window showing `surface_id` of `presenter`.
    pub fn new(title: &str, surface_id: u64, presenter: Presenter, landscape: bool) -> Self {
        Self {
            title: title.to_string(),
            surface_id,
            presenter,
            window: None,
            sb_ctx: None,
            sb_surf: None,
            vsync_hook: None,
            cursor: (0.0, 0.0),
            input_q: VecDeque::new(),
            key_q: VecDeque::new(),
            modifiers: winit::keyboard::ModifiersState::empty(),
            modifier_sides: 0,
            pointer_down: false,
            webview: crate::WebViewOverlay::new(),
            exit_requested: false,
            landscape,
            shot_q: Vec::new(),
            last_frame: None,
        }
    }

    /// The presenter (guest producer access for tests/drivers).
    /// Queue a surface capture: the next presented frame is written to
    /// `path` as a PNG of the bare guest surface (no window chrome), the
    /// ovelo-side counterpart of apksim's control `shot` command.
    pub fn request_shot(&mut self, path: std::path::PathBuf) {
        self.shot_q.push(path);
    }

    /// Mutable presenter access for tests and host drivers.
    pub fn presenter(&mut self) -> &mut Presenter {
        &mut self.presenter
    }

    /// The window scale factor (2.0 on retina, 1.0 otherwise) — needed to
    /// convert physical surface pixels into the logical coordinate space
    /// the dex measure/layout pass shares with input hit-testing.
    pub fn scale_factor(&self) -> f64 {
        self.window.as_ref().map(|w| w.scale_factor()).unwrap_or(1.0)
    }

    /// The window's logical size (points) — the coordinate space input
    /// hit-testing and the host mirror tree share. Falls back to the
    /// portrait phone default before the window exists.
    pub fn logical_size(&self) -> (i32, i32) {
        if let Some(win) = &self.window {
            let scale = win.scale_factor();
            let size = win.inner_size();
            (
                (size.width as f64 / scale).round() as i32,
                (size.height as f64 / scale).round() as i32,
            )
        } else if self.landscape {
            (640, 360)
        } else {
            (360, 640)
        }
    }

    /// Drain queued motion events (surface px, top-left origin).
    pub fn take_input(&mut self) -> Vec<MotionEvent> {
        self.input_q.drain(..).collect()
    }

    /// Drain queued key events.
    pub fn take_keys(&mut self) -> Vec<crate::KeyInput> {
        let mut out = escape_monitor::drain();
        out.extend(self.key_q.drain(..));
        out
    }

    /// Ask the event loop to close after the current driver beat.
    pub fn request_exit(&mut self) {
        self.exit_requested = true;
    }

    /// Drain completed evaluateJavascript results in request order.
    pub fn drain_webview_script_results(&mut self) -> Vec<Option<String>> {
        self.webview.drain_script_results()
    }

    /// Drain native browser navigation milestones in arrival order.
    pub fn drain_webview_nav_events(&mut self) -> Vec<crate::WebViewNavEvent> {
        self.webview.drain_nav_events()
    }

    /// Synchronize the native browser overlay for Android WebView content.
    pub fn sync_webview(
        &mut self,
        visible: bool,
        requests: Vec<crate::WebViewRequest>,
        frame_surface: Option<(i32, i32, i32, i32)>,
    ) {
        if let Some(window) = &self.window {
            // The dex layout pass runs in logical units, so the frame is
            // ALREADY logical points — dividing by the scale factor again
            // placed the overlay at half position/size on retina. AppKit
            // positions subviews in logical points from bottom-left, so
            // only the y axis flips.
            let scale = window.scale_factor();
            let logical_h = window.inner_size().height as f64 / scale;
            let _ = logical_h;
            let frame = frame_surface.map(|(l, t, r, b)| {
                let x = l as f64;
                let width = (r - l) as f64;
                let height = (b - t) as f64;
                // The winit content view is y-FLIPPED (top-left anchored)
                // in this pipeline: a bottom-edge clip applied through the
                // bottom-up conversion exposed the strip at the window TOP
                // instead (measured on fossbrowser's bottom bar — strip
                // height matched the clip exactly, mirrored position).
                // Pass the dex top-down y through unchanged.
                let y = t as f64;
                (x, y, width, height)
            });
            self.webview.sync(window, visible, requests, frame);
        }
    }

    /// One-pointer motion event at `cursor`.
    fn motion(&self, action: MotionAction) -> MotionEvent {
        // Winit cursor positions are physical pixels; hit-testing runs in
        // the view tree's logical coordinate space.
        let scale = self.scale_factor();
        MotionEvent {
            action,
            pointers: vec![PointerState {
                id: 0,
                x: (self.cursor.0 / scale) as f32,
                y: (self.cursor.1 / scale) as f32,
                pressure: if self.pointer_down { 1.0 } else { 0.0 },
            }],
            action_index: 0,
            scroll: (0.0, 0.0),
        }
    }
}

impl ApplicationHandler for HostWindow {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title(&self.title)
            // Android applications are overwhelmingly designed around a
            // portrait phone window. Winit otherwise picks a small
            // landscape desktop default, which squeezes vertical
            // RecyclerViews out of existence before apps even run.
            .with_inner_size(if self.landscape {
                LogicalSize::new(640.0, 360.0)
            } else {
                LogicalSize::new(360.0, 780.0)
            })
            // Long-running background probes (multi-minute repository
            // parses, soak tests) die whenever the window they pop up
            // gets closed — CloseRequested exits the whole process.
            // OVELO_HIDDEN keeps the window invisible instead: no focus
            // theft, nothing to close, and the probe survives.
            .with_visible(std::env::var_os("OVELO_HIDDEN").is_none());
        let w = Rc::new(el.create_window(attrs).expect("window"));
        self.sb_ctx = Some(softbuffer::Context::new(w.clone()).expect("sb context"));
        self.sb_surf = Some(
            softbuffer::Surface::new(self.sb_ctx.as_ref().unwrap(), w.clone()).expect("sb surface"),
        );
        self.window = Some(w);
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, ev: WindowEvent) {
        match ev {
            WindowEvent::CloseRequested => {
                eprintln!("[exitdbg] CloseRequested window event — exiting");
                el.exit();
            }
            WindowEvent::Resized(sz) => {
                // Winit reports physical pixels; the guest surface is
                // logical-sized (the view tree's coordinate space).
                let scale = self
                    .window
                    .as_ref()
                    .map(|w| w.scale_factor())
                    .unwrap_or(1.0);
                let (w, h) = (
                    (sz.width as f64 / scale).round().max(1.0) as usize,
                    (sz.height as f64 / scale).round().max(1.0) as usize,
                );
                let _ = self.presenter.resize(self.surface_id, w, h);
                self.window.as_ref().unwrap().request_redraw();
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x, position.y);
                // Drag tracking (cont.7501): without move events a held
                // pointer never scrolls — compose lists, viewport pans and
                // every swipe gesture were dead under real mouse input
                // (scripted swipes synthesize moves themselves, which is
                // why the gates never noticed).
                if self.pointer_down {
                    self.input_q.push_back(self.motion(MotionAction::Move));
                }
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.modifiers = modifiers.state();
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let mut key = crate::map_key_input(&event);
                key.meta_state = crate::android_meta_state(self.modifiers);
                let modifier_bit = match key.keycode {
                    59 | 60 => 1,
                    57 | 58 => 2,
                    113 | 114 => 0x1000,
                    117 | 118 => 0x10000,
                    _ => 0,
                };
                if modifier_bit != 0 {
                    let side_bit = match key.keycode {
                        59 => 1,
                        60 => 2,
                        57 => 4,
                        58 => 8,
                        113 => 16,
                        114 => 32,
                        117 => 64,
                        118 => 128,
                        _ => 0,
                    };
                    if key.action == 0 {
                        self.modifier_sides |= side_bit;
                    } else {
                        self.modifier_sides &= !side_bit;
                    }
                    key.meta_state &= !modifier_bit;
                    let held = match modifier_bit {
                        1 => self.modifier_sides & 3,
                        2 => self.modifier_sides & 12,
                        0x1000 => self.modifier_sides & 48,
                        _ => self.modifier_sides & 192,
                    };
                    if held != 0 {
                        key.meta_state |= modifier_bit;
                    }
                }
                self.key_q.push_back(key);
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                self.pointer_down = true;
                self.input_q.push_back(self.motion(MotionAction::Down));
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => {
                // Clear first: a released pointer reports pressure 0.
                self.pointer_down = false;
                self.input_q.push_back(self.motion(MotionAction::Up));
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let scale = self.scale_factor();
                let (dx, dy) = match delta {
                    winit::event::MouseScrollDelta::LineDelta(x, y) => {
                        (x as f64 * 28.0, y as f64 * 28.0)
                    }
                    // Pixel deltas are physical — convert into the logical
                    // coordinate space like cursor positions.
                    winit::event::MouseScrollDelta::PixelDelta(p) => (p.x / scale, p.y / scale),
                };
                self.input_q.push_back(MotionEvent {
                    action: MotionAction::Scroll,
                    pointers: vec![PointerState {
                        id: 0,
                        x: (self.cursor.0 / scale) as f32,
                        y: (self.cursor.1 / scale) as f32,
                        pressure: 0.0,
                    }],
                    action_index: 0,
                    scroll: (dx as f32, dy as f32),
                });
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        // `WaitUntil` is not a repeating timer: once the original deadline
        // is behind us winit wakes immediately for every iteration. Arm
        // the next beat each time or the event loop busy-spins forever.
        el.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(
            std::time::Instant::now() + std::time::Duration::from_millis(16),
        ));
        if let Some(mut h) = self.vsync_hook.take() {
            h(self);
            self.vsync_hook = Some(h);
        }
        if self.exit_requested {
            eprintln!("[exitdbg] exit_requested flag — exiting event loop");
            el.exit();
            return;
        }
        let presented = self.presenter.display(self.surface_id);
        if std::env::var_os("OVELO_PRESENTDBG").is_some() {
            match &presented {
                Ok(Some(p)) => eprintln!(
                    "[presentdbg] gen={} size={:?} first={:02x?} mid={:02x?}",
                    p.frame.generation,
                    p.frame.size,
                    &p.frame.buffer[..4],
                    &p.frame.buffer[p.frame.buffer.len() / 2..p.frame.buffer.len() / 2 + 4]
                ),
                Ok(None) => eprintln!("[presentdbg] no-frame"),
                Err(_) => eprintln!("[presentdbg] err"),
            }
        }
        let Ok(Some(presented)) = presented else {
            self.flush_shots_idle();
            return;
        };
        let (w, h) = presented.frame.size;
        // The frame is logical-sized (the view tree renders in logical
        // coordinates); softbuffer presents physical pixels. Upscale by
        // the window scale factor or retina windows show the content
        // compressed into the upper-left quadrant (half size at 2x).
        let scale = self.scale_factor();
        let (pw, ph) = (
            ((w as f64) * scale).round().max(1.0) as u32,
            ((h as f64) * scale).round().max(1.0) as u32,
        );
        let surf = self.sb_surf.as_mut().unwrap();
        surf.resize(NonZeroU32::new(pw).unwrap(), NonZeroU32::new(ph).unwrap())
            .expect("resize");
        let mut buf = surf.buffer_mut().expect("buffer");
        if (pw, ph) == (w, h) {
            to_sb(&presented.frame.buffer, &mut buf);
        } else {
            to_sb_scaled(
                &presented.frame.buffer,
                w as usize,
                h as usize,
                &mut buf,
                pw as usize,
                ph as usize,
            );
        }
        buf.present().expect("present");
        self.last_frame = Some((presented.frame.buffer.clone(), w, h));
        if !self.shot_q.is_empty() {
            let paths = std::mem::take(&mut self.shot_q);
            for path in paths {
                write_shot_png(&path, &presented.frame.buffer, w, h);
            }
        }
    }
}

impl HostWindow {
    /// Drain queued shot requests against the cached newest frame — used
    /// on beats where no new frame presents (idle guest), so a capture
    /// request never hangs waiting for raster work that will never come.
    pub fn flush_shots_idle(&mut self) {
        if self.shot_q.is_empty() {
            return;
        }
        let Some((buf, w, h)) = self.last_frame.clone() else {
            return;
        };
        let paths = std::mem::take(&mut self.shot_q);
        for path in paths {
            write_shot_png(&path, &buf, w, h);
        }
    }
}

/// Surface capture: unpremultiply the RGBA8 frame and write a PNG.
/// Logical resolution (the view tree's coordinate space), so captures
/// compare against oracle ground truth without window-chrome noise.
fn write_shot_png(path: &std::path::Path, premul: &[u8], w: u32, h: u32) {
    let mut rgba = vec![0u8; premul.len()];
    for (d, s) in rgba
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(premul.as_chunks::<4>().0.iter())
    {
        let (a, div) = (s[3] as u32, s[3] as u32);
        if a == 0 || a == 255 {
            d.copy_from_slice(s);
            if a == 0 {
                d[3] = 0;
            }
        } else {
            d[0] = ((s[0] as u32 * 255 + div / 2) / div).min(255) as u8;
            d[1] = ((s[1] as u32 * 255 + div / 2) / div).min(255) as u8;
            d[2] = ((s[2] as u32 * 255 + div / 2) / div).min(255) as u8;
            d[3] = s[3];
        }
    }
    let r = (|| -> std::io::Result<()> {
        let f = std::fs::File::create(path)?;
        let wref = std::io::BufWriter::new(f);
        let mut enc = png::Encoder::new(wref, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut wr = enc.write_header()?;
        wr.write_image_data(&rgba)?;
        Ok(())
    })();
    match r {
        Ok(()) => eprintln!("[shot] wrote {}", path.display()),
        Err(e) => eprintln!("[shot] write {} failed: {e}", path.display()),
    }
}

/// Run the app window to completion (`EventLoop::run_app`).
/// `on_vsync` runs each beat BEFORE display with the whole window — the
/// driver feeds `presenter()` and drains `take_input()` there (guest
/// work is the only frame source once the loop owns the window).
pub fn run(mut app: HostWindow, mut on_vsync: impl FnMut(&mut HostWindow) + 'static) -> Result<()> {
    escape_monitor::install();
    let el = EventLoop::new().map_err(|e| err("host.eventloop").with_detail(e.to_string()))?;
    // Wake at ~60Hz rather than Poll: Poll busy-loops even when the
    // queue is empty; WaitUntil sleeps between beats like a vsync.
    el.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(
        std::time::Instant::now() + std::time::Duration::from_millis(16),
    ));
    app.vsync_hook = Some(Box::new(move |w| on_vsync(w)));
    el.run_app(&mut app)
        .map_err(|e| err("host.eventloop").with_detail(e.to_string()))
}
