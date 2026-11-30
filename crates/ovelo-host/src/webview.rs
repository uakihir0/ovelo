//! Optional native WebKit overlay used for Android `WebView` content.
//!
//! The software renderer cannot execute HTML/CSS/JavaScript. On macOS the
//! host therefore embeds one real `WKWebView` in the winit window and feeds
//! it navigation/script requests captured by the Android runtime. The first
//! implementation targets full-window HTML5 games; view-geometry clipping is
//! handled by the caller hiding the overlay while native Android overlays are
//! open.

use std::path::PathBuf;

/// A navigation or script request forwarded from the guest WebView.
pub enum WebViewRequest {
    /// Load an extracted `file:///android_asset/...` document. `root` is the
    /// extracted assets directory that relative subresources may read.
    LoadFile {
        /// Stable document key used to avoid reloading every frame.
        key: String,
        /// Extracted HTML entry point.
        index: PathBuf,
        /// Extraction root granted to WebKit.
        root: PathBuf,
    },
    /// Load a remote or ordinary local URL.
    LoadUrl(String),
    /// Evaluate a `javascript:` URL body in the current page.
    Script(String),
}

/// Native browser overlay state. API is present on every platform so the CLI
/// can stay platform-neutral; non-macOS builds are no-ops.
pub struct WebViewOverlay {
    #[cfg(target_os = "macos")]
    imp: macos::Imp,
}

impl WebViewOverlay {
    /// Create an empty overlay.
    pub fn new() -> Self {
        Self {
            #[cfg(target_os = "macos")]
            imp: macos::Imp::new(),
        }
    }

    /// Apply visibility and queued requests for this frame.
    pub fn sync(
        &mut self,
        window: &winit::window::Window,
        visible: bool,
        requests: Vec<WebViewRequest>,
    ) {
        #[cfg(target_os = "macos")]
        self.imp.sync(window, visible, requests);
        #[cfg(not(target_os = "macos"))]
        let _ = (window, visible, requests);
    }
}

impl Default for WebViewOverlay {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(target_os = "macos")]
mod macos {
    #![allow(unsafe_code)]

    use super::WebViewRequest;
    use objc2::rc::Retained;
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSAutoresizingMaskOptions, NSView};
    use objc2_foundation::{NSString, NSURLRequest, NSURL};
    use objc2_web_kit::{WKWebView, WKWebViewConfiguration};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::path::PathBuf;
    use winit::window::Window;

    pub struct Imp {
        webview: Option<Retained<WKWebView>>,
        loaded_key: Option<String>,
        visible: bool,
    }

    impl Imp {
        pub fn new() -> Self {
            Self {
                webview: None,
                loaded_key: None,
                visible: false,
            }
        }

        fn ensure(&mut self, window: &Window) -> Option<Retained<WKWebView>> {
            if let Some(wv) = &self.webview {
                return Some(wv.clone());
            }
            let handle = window.window_handle().ok()?;
            let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
                return None;
            };
            let parent = unsafe { &*appkit.ns_view.as_ptr().cast::<NSView>() };
            let mtm = MainThreadMarker::new()?;
            let config = unsafe { WKWebViewConfiguration::new(mtm) };
            let frame = parent.bounds();
            let wv = unsafe { WKWebView::initWithFrame_configuration(mtm.alloc(), frame, &config) };
            wv.setAutoresizingMask(
                NSAutoresizingMaskOptions::ViewWidthSizable
                    | NSAutoresizingMaskOptions::ViewHeightSizable,
            );
            wv.setHidden(true);
            parent.addSubview(&wv);
            self.webview = Some(wv.clone());
            Some(wv)
        }

        fn load_file(wv: &WKWebView, key: String, index: PathBuf, root: PathBuf) {
            let index_s = NSString::from_str(&index.to_string_lossy());
            let root_s = NSString::from_str(&root.to_string_lossy());
            let index_url = NSURL::fileURLWithPath(&index_s);
            let root_url = NSURL::fileURLWithPath_isDirectory(&root_s, true);
            unsafe {
                let _ = wv.loadFileURL_allowingReadAccessToURL(&index_url, &root_url);
            }
            let _ = key;
        }

        pub fn sync(&mut self, window: &Window, visible: bool, requests: Vec<WebViewRequest>) {
            if self.webview.is_none() && !visible && requests.is_empty() {
                return;
            }
            let Some(wv) = self.ensure(window) else {
                return;
            };
            for req in requests {
                match req {
                    WebViewRequest::LoadFile { key, index, root } => {
                        if self.loaded_key.as_deref() != Some(key.as_str()) {
                            Self::load_file(&wv, key.clone(), index, root);
                            self.loaded_key = Some(key);
                        }
                    }
                    WebViewRequest::LoadUrl(url) => {
                        if self.loaded_key.as_deref() != Some(url.as_str()) {
                            let ns = NSString::from_str(&url);
                            if let Some(url) = NSURL::URLWithString(&ns) {
                                let req = NSURLRequest::requestWithURL(&url);
                                unsafe {
                                    let _ = wv.loadRequest(&req);
                                }
                                self.loaded_key = Some(ns.to_string());
                            }
                        }
                    }
                    WebViewRequest::Script(script) => {
                        let js = NSString::from_str(&script);
                        unsafe {
                            wv.evaluateJavaScript_completionHandler(&js, None);
                        }
                    }
                }
            }
            if visible != self.visible {
                wv.setHidden(!visible);
                self.visible = visible;
            }
        }
    }
}
