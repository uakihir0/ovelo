//! ovelo-host: macOS host layer — window/surface presentation, input
//! translation and IME plumbing (design doc §02, §08).
//!
//! Library choice: `winit` (0.30). One crate gives us the NSWindow-backed
//! window, mouse/trackpad events, `Ime` preedit/commit callbacks and
//! modifiers on macOS while still compiling on Linux CI. A CAMetalLayer
//! presentation path (§02 Worker→Display) will sit behind [`SurfaceRegistry`]:
//! the registry enforces "stale workers and incomplete frames are never
//! displayed" and generation tracking drops stale frames on resize — the
//! actual GPU blit is a TODO documented at [`SurfaceRegistry::present`].
//!
//! Modules:
//! * [`frame`] — `Frame`/`SurfaceRegistry`: the Worker→Display contract.
//! * [`input`] — macOS points → Android `MotionEvent` model (§08 "Mouse and
//!   scroll"), multi-pointer ids, scroll amounts, display scale/insets.
//! * [`ime`] — `InputConnection`-shaped trait + composing/commit/cancel/
//!   selection mapping from `winit::event::Ime` (§08 "Japanese IME").
//! * [`launch`] — `.app` bundle layout generation (§08 "Launch, switch,
//!   quit"); LaunchServices registration is structural, not executed.
//! * [`window`] — thin winit glue (one window per app instance, Esc → Back,
//!   ⌘C/V clipboard hooks). Untestable headless parts stay here and thin.

/// Supersampling factor: guest surfaces render at SS× the window's
/// physical pixels and present box-filters down — device-density
/// rasterization instead of hard mdpi edges.
pub const SS: usize = 4;

mod event_loop;
mod frame;
mod ime;
mod input;
mod launch;
pub mod present;
mod window;

pub use event_loop::{run, HostWindow};
pub use frame::{ColorSpace, Frame, SurfaceRegistry};
pub mod webview;

pub use ime::{map_winit as map_ime_event, ImeEvent, InputConnection};
pub use input::{
    android_keycode, android_meta_state, map_key_input, KeyInput, MotionAction, MotionEvent,
    PointerState, Translator,
};
pub use launch::{bundle_layout, LaunchRecord};
pub use present::{Layer, Presenter};
pub use webview::{WebViewOverlay, WebViewRequest};
pub use window::{map_host_key, HostApp, HostKey};

pub use ovelo_error;
