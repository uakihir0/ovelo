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
    /// Load HTML text directly, as `loadData`/`loadDataWithBaseURL` does.
    LoadHtml {
        /// HTML source.
        html: String,
        /// Optional extracted local base directory.
        base_file: Option<PathBuf>,
        /// Optional non-file base URL.
        base_url: Option<String>,
    },
    /// Evaluate a `javascript:` URL body in the current page.
    Script {
        /// JavaScript source text.
        source: String,
        /// Whether the completion must be reported to the guest.
        capture_result: bool,
    },
    /// Install a document-start user script (androidx.webkit
    /// `addDocumentStartJavaScript` — applied to future loads only).
    AddUserScript {
        /// Guest-assigned script identity for later removal.
        id: u32,
        /// JavaScript source text.
        source: String,
    },
    /// Remove a previously installed user script.
    RemoveUserScript {
        /// Guest-assigned script identity.
        id: u32,
    },
    /// Apply a WebSettings custom user agent to the native browser.
    SetUserAgent(String),
    /// Store one cookie (raw Set-Cookie line plus the page url) in the
    /// shared WK cookie store.
    SetCookie {
        /// Page url the cookie was set against (domain fallback).
        url: String,
        /// Raw cookie line as the app passed it to CookieManager.
        line: String,
    },
    /// Delete every cookie in the shared store.
    ClearCookies,
    /// Enable or disable JavaScript execution (WebSettings contract).
    SetJavaScriptEnabled(bool),
    /// Android textZoom percentage — approximated by WK page zoom.
    SetTextZoom(f64),
}

/// A main-frame navigation milestone reported by the native browser overlay.
/// Android WebView delivers onPageStarted/onPageFinished/onReceivedError
/// around navigations, and dex apps gate content pipelines on the
/// callbacks (AnkiDroid's reviewer injects the card only after onPageFinished).
#[derive(Debug, Clone)]
pub enum WebViewNavEvent {
    /// didStartProvisionalNavigation.
    Started(String),
    /// didFinishNavigation.
    Finished(String),
    /// didFailProvisionalNavigation / didFailNavigation — url plus the
    /// Cocoa error code/description (WebResourceError contract shape).
    Failed {
        /// Failing page url as reported by the webview.
        url: String,
        /// NSError code (NSURLError domain in practice).
        code: i64,
        /// Localized error description.
        desc: String,
    },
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
    pub fn drain_script_results(&mut self) -> Vec<Option<String>> {
        #[cfg(target_os = "macos")]
        return self.imp.drain_script_results();
        #[cfg(not(target_os = "macos"))]
        Vec::new()
    }

    /// Drain navigation milestones since the last drain.
    pub fn drain_nav_events(&mut self) -> Vec<WebViewNavEvent> {
        #[cfg(target_os = "macos")]
        return self.imp.drain_nav_events();
        #[cfg(not(target_os = "macos"))]
        Vec::new()
    }

    /// Apply visibility and queued requests.
    pub fn sync(
        &mut self,
        window: &winit::window::Window,
        visible: bool,
        requests: Vec<WebViewRequest>,
        frame: Option<(f64, f64, f64, f64)>,
    ) {
        #[cfg(target_os = "macos")]
        self.imp.sync(window, visible, requests, frame);
        #[cfg(not(target_os = "macos"))]
        let _ = (window, visible, requests, frame);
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

    use super::{WebViewNavEvent, WebViewRequest};
    use objc2::rc::Retained;
    use objc2::runtime::NSObject;
    use objc2::{MainThreadMarker, MainThreadOnly};
    use objc2_foundation::NSObjectProtocol;
    use objc2_web_kit::{WKNavigation, WKNavigationDelegate};
    use objc2_app_kit::NSView;
    use objc2_foundation::{NSString, NSURLRequest, NSURL};
    use objc2_web_kit::{
        WKUserContentController, WKUserScript, WKUserScriptInjectionTime, WKWebView,
        WKWebViewConfiguration,
    };
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::path::PathBuf;
    use std::rc::Rc;
    use winit::window::Window;

    static NAV_EVENTS: std::sync::Mutex<VecDeque<WebViewNavEvent>> =
        std::sync::Mutex::new(VecDeque::new());

    // The hide path tears down the composited page by loading about:blank —
    // a host-internal navigation that must not reach dex clients. But
    // loadHTMLString with a nil baseURL ALSO reports about:blank at finish
    // (measured on macOS 26: didStart+didFinish fire with url=about:blank),
    // and those completions are legitimate Android onPageFinished events.
    // Suppress exactly as many blank events as teardown loads issued.
    static BLANK_TEARDOWNS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

    fn push_nav_event(wv: &WKWebView, finished: bool) {
        let url = unsafe { wv.URL() }
            .and_then(|u| u.absoluteString())
            .map(|s| s.to_string())
            .unwrap_or_default();
        if url == "about:blank" {
            let prev = BLANK_TEARDOWNS.load(std::sync::atomic::Ordering::SeqCst);
            if prev > 0
                && BLANK_TEARDOWNS
                    .compare_exchange(
                        prev,
                        prev - 1,
                        std::sync::atomic::Ordering::SeqCst,
                        std::sync::atomic::Ordering::SeqCst,
                    )
                    .is_ok()
            {
                return;
            }
        }
        if let Ok(mut q) = NAV_EVENTS.lock() {
            q.push_back(if finished {
                WebViewNavEvent::Finished(url)
            } else {
                WebViewNavEvent::Started(url)
            });
        }
    }

    fn push_fail_event(wv: &WKWebView, error: &objc2_foundation::NSError) {
        let url = unsafe { wv.URL() }
            .and_then(|u| u.absoluteString())
            .map(|s| s.to_string())
            .unwrap_or_default();
        let code = error.code();
        let desc = error.localizedDescription().to_string();
        if let Ok(mut q) = NAV_EVENTS.lock() {
            q.push_back(WebViewNavEvent::Failed { url, code: code as i64, desc });
        }
    }

    objc2::define_class!(
        // NSObject has no subclassing requirements; the delegate holds no
        // state of its own (events go to the process-global queue — exactly
        // one overlay exists per process).
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "OveloWebViewNavDelegate"]
        struct NavDelegate;

        unsafe impl NSObjectProtocol for NavDelegate {}

        #[allow(non_snake_case)]
        unsafe impl WKNavigationDelegate for NavDelegate {
            #[unsafe(method(webView:didStartProvisionalNavigation:))]
            unsafe fn webView_didStartProvisionalNavigation(
                &self,
                web_view: &WKWebView,
                _navigation: Option<&WKNavigation>,
            ) {
                push_nav_event(web_view, false);
            }

            #[unsafe(method(webView:didFinishNavigation:))]
            unsafe fn webView_didFinishNavigation(
                &self,
                web_view: &WKWebView,
                _navigation: Option<&WKNavigation>,
            ) {
                push_nav_event(web_view, true);
            }

            #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
            unsafe fn webView_didFailProvisionalNavigation_withError(
                &self,
                web_view: &WKWebView,
                _navigation: Option<&WKNavigation>,
                error: &objc2_foundation::NSError,
            ) {
                push_fail_event(web_view, error);
            }

            #[unsafe(method(webView:didFailNavigation:withError:))]
            unsafe fn webView_didFailNavigation_withError(
                &self,
                web_view: &WKWebView,
                _navigation: Option<&WKNavigation>,
                error: &objc2_foundation::NSError,
            ) {
                push_fail_event(web_view, error);
            }
        }
    );

    pub struct Imp {
        webview: Option<Retained<WKWebView>>,
        nav_delegate: Option<Retained<NavDelegate>>,
        loaded_key: Option<String>,
        visible: bool,
        script_results: Rc<RefCell<VecDeque<Option<String>>>>,
        user_scripts: Vec<(u32, Retained<WKUserScript>)>,
        touch_shim_script: Option<Retained<WKUserScript>>,
    }

    impl Imp {
        pub fn new() -> Self {
            Self {
                webview: None,
                nav_delegate: None,
                loaded_key: None,
                visible: false,
                user_scripts: Vec::new(),
                touch_shim_script: None,
                script_results: Rc::new(RefCell::new(VecDeque::new())),
            }
        }

        pub fn drain_script_results(&mut self) -> Vec<Option<String>> {
            self.script_results.borrow_mut().drain(..).collect()
        }

        pub fn drain_nav_events(&mut self) -> Vec<WebViewNavEvent> {
            match NAV_EVENTS.lock() {
                Ok(mut q) => q.drain(..).collect(),
                Err(_) => Vec::new(),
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
            // Android WebViews run on touch devices. Desktop WebKit reports
            // pointerType=mouse and maxTouchPoints=0, which makes mobile
            // HTML5 games ignore host clicks even though the events reach the
            // page. Patch the event instances in a document-start capture
            // listener before the page's own handlers run.
            let touch_shim = r#"
(function() {
  if (window.__oveloTouchInput) return;
  window.__oveloTouchInput = true;
  try { Object.defineProperty(navigator, 'maxTouchPoints', {get: function() { return 1; }}); } catch (_) {}
  // Universal console/error capture: every WebView app boot failure so far
  // was invisible without this. Errors land in window.__oveloerr and the
  // CLICKDBG overlay renders them in full.
  window.__oveloerr = [];
  try {
    window.addEventListener('error', function(ev) {
      try { window.__oveloerr.push('ERR ' + (ev.message||'') + ' @' + (ev.filename||'') + ':' + (ev.lineno||0)); } catch (_) {}
    });
    window.addEventListener('unhandledrejection', function(ev) {
      try { window.__oveloerr.push('REJ ' + (ev.reason && (ev.reason.stack || ev.reason.message) || ev.reason)); } catch (_) {}
    });
    var __oce = console.error.bind(console);
    console.error = function() {
      try { window.__oveloerr.push('CE ' + Array.prototype.map.call(arguments, String).join(' ').slice(0, 300)); } catch (_) {}
      __oce.apply(null, arguments);
    };
  } catch (_) {}
  // Cordova bridge bootstrap: with no native side present, two things in
  // cordova-android's bootstrap need standing in for. exec.init() reads
  // the bridge secret through a native 'gap_init:' prompt (WKWebView
  // answers prompts with null — fine, but answer cleanly anyway), and
  // the final deviceready transition — which the native side completes
  // — never happens, leaving the onDeviceReady channel stuck unfired
  // even after every prerequisite channel (NativeReady, PluginsReady,
  // CordovaReady, DOMContentLoaded) has fired. Apps that gate ALL UI
  // wiring on deviceready then render but ignore every input
  // (kreuungching, cont.10549z60). Watch for cordova's own readiness
  // contract and issue exactly the fireDocumentEvent call its join
  // intended — no approximation: same entry point, same event.
  try {
    window._nativeReady = true;
    // cordova-plugin-file native-side contract, implemented in-page against a
    // localStorage-backed virtual filesystem. The real plugin answers exec()
    // through the same length-prefixed message batch; URLs use the plugin's
    // own cdvfile-internal spelling so both ends of the contract are the
    // documented ones. Persistence falls out of WKWebView localStorage for
    // the deterministic loopback origin (habsgleich's backup/restore chain
    // gates the entire UI reveal on exactly this plugin family).
    window.__ovfile = function(action, args) {
      function enc(v) {
        if (v === null || v === undefined) return 'N';
        if (typeof v === 'string') return 's' + v;
        if (typeof v === 'number') return 'n' + v;
        if (typeof v === 'boolean') return v ? 't' : 'f';
        return JSON.stringify(v);
      }
      function load() {
        if (!window.__ovfs) {
          try { window.__ovfs = JSON.parse(window.localStorage.getItem('__ovelo_vfs') || '{}'); } catch (_) { window.__ovfs = {}; }
        }
        return window.__ovfs;
      }
      function save() {
        try { window.localStorage.setItem('__ovelo_vfs', JSON.stringify(load())); } catch (_) {}
      }
      // cordova.file.dataDirectory must survive the plugin's own sanity
      // check in resolveLocalFileSystemURL (uri.split(':').length > 2 fails
      // the resolve before any exec). An http-origin spelling carries two
      // colons (scheme + port); the canonical cdvfile spelling carries one.
      function rootURL() { return 'cdvfile://localhost/persistent/'; }
      function vpath(url) {
        if (!url || typeof url !== 'string') return null;
        var marker = '__cdvfile_persistent__';
        var i = url.indexOf(marker);
        var p = null;
        if (i >= 0) {
          p = url.slice(i + marker.length);
        } else if (url.indexOf('cdvfile://localhost/persistent') === 0) {
          p = url.slice('cdvfile://localhost/persistent'.length);
        } else {
          return null;
        }
        try { p = decodeURIComponent(p); } catch (_) {}
        if (p.charAt(0) !== '/') p = '/' + p;
        while (p.length > 1 && p.charAt(p.length - 1) === '/') p = p.slice(0, -1);
        return p || '/';
      }
      function normjoin(base, rel) {
        if (!rel) return base;
        if (rel.charAt(0) === '/') rel = rel.slice(1);
        var parts = (base + '/' + rel).split('/');
        var out = [];
        for (var k = 0; k < parts.length; k++) {
          var seg = parts[k];
          if (seg === '' || seg === '.') continue;
          if (seg === '..') { out.pop(); continue; }
          out.push(seg);
        }
        return '/' + out.join('/');
      }
      function entryFor(path, isDir) {
        var segs = path.split('/').filter(function (s) { return s.length > 0; });
        var name = (path === '/') ? '' : (segs.length ? segs[segs.length - 1] : '');
        return {
          isDirectory: !!isDir,
          isFile: !isDir,
          name: name,
          fullPath: path,
          filesystemName: 'persistent',
          nativeURL: rootURL().slice(0, -1) + encodeURI(path).replace(/#/g, '%23')
        };
      }
      function isDirPath(p) {
        if (p === '/') return true;
        var fs = load();
        if (fs['@@d'] && fs['@@d'].indexOf(p) >= 0) return true;
        var pre = p + '/';
        for (var k in fs) {
          if (k !== '@@d' && k.indexOf(pre) === 0) return true;
        }
        return false;
      }
      function ok(v) { return { ok: true, p: enc(v) }; }
      function err(code) { return { ok: false, p: enc(code) }; }
      var fs = load();
      var p, f, key;
      if (action === 'requestAllPaths') {
        var r = rootURL();
        return ok({
          applicationDirectory: window.location.origin + '/',
          dataDirectory: r,
          cacheDirectory: r + 'cache/',
          externalApplicationStorageDirectory: r,
          externalDataDirectory: r + 'ext/',
          externalCacheDirectory: r + 'extcache/',
          externalRootDirectory: r + 'extroot/',
          tempDirectory: r + 'tmp/',
          syncedDataDirectory: r,
          documentsDirectory: r + 'docs/',
          sharedDirectory: r + 'shared/'
        });
      }
      if (action === 'requestAllFileSystems') {
        return ok([{ filesystemName: 'persistent', name: '', fullPath: '/', nativeURL: rootURL() }]);
      }
      if (action === 'resolveLocalFileSystemURI') {
        p = vpath(args[0]);
        if (p === null) return err(5);
        if (isDirPath(p)) return ok(entryFor(p, true));
        if (fs[p]) return ok(entryFor(p, false));
        return err(1);
      }
      if (action === 'getFile' || action === 'getDirectory') {
        var base = vpath(args[0]);
        if (base === null) return err(5);
        var wantDir = action === 'getDirectory';
        var full = normjoin(base, args[1]);
        var opts = args[2] || {};
        if (wantDir) {
          if (isDirPath(full)) {
            if (opts.create && opts.exclusive) return err(12);
            return ok(entryFor(full, true));
          }
          if (fs[full]) return err(11);
          if (opts.create) {
            if (!fs['@@d']) fs['@@d'] = [];
            fs['@@d'].push(full);
            save();
            return ok(entryFor(full, true));
          }
          return err(1);
        }
        if (fs[full]) {
          if (opts.create && opts.exclusive) return err(12);
          return ok(entryFor(full, false));
        }
        if (isDirPath(full) && full !== '/') return err(11);
        if (opts.create) {
          fs[full] = { c: '', m: Date.now() };
          save();
          return ok(entryFor(full, false));
        }
        return err(1);
      }
      if (action === 'getFileMetadata') {
        p = vpath(args[0]);
        if (p === null) return err(5);
        f = fs[p];
        if (!f) return err(1);
        var segs2 = p.split('/').filter(function (s) { return s.length > 0; });
        return ok({
          size: (f.c || '').length,
          type: '',
          name: segs2.length ? segs2[segs2.length - 1] : '',
          fullPath: p,
          lastModifiedDate: f.m || 0
        });
      }
      if (action === 'readAsText') {
        p = vpath(args[0]);
        if (p === null) return err(5);
        f = fs[p];
        if (!f) return err(1);
        var start, end;
        if (args.length === 4) { start = args[2]; end = args[3]; }
        else { start = args[1]; end = args[2]; }
        return ok((f.c || '').slice(start, end));
      }
      if (action === 'write') {
        p = vpath(args[0]);
        if (p === null) return err(5);
        var data = args[1];
        if (typeof data !== 'string') data = String(data || '');
        var pos = args[2] || 0;
        f = fs[p];
        if (!f) { f = { c: '', m: 0 }; fs[p] = f; }
        var cur = f.c || '';
        while (cur.length < pos) cur += ' ';
        f.c = cur.slice(0, pos) + data + cur.slice(pos + data.length);
        f.m = Date.now();
        save();
        return ok(data.length);
      }
      if (action === 'truncate') {
        p = vpath(args[0]);
        if (p === null) return err(5);
        f = fs[p];
        if (!f) return err(1);
        var size = args[1] || 0;
        f.c = (f.c || '').slice(0, size);
        f.m = Date.now();
        save();
        return ok(size);
      }
      if (action === 'remove') {
        p = vpath(args[0]);
        if (p === null) return err(5);
        if (!fs[p]) return err(1);
        delete fs[p];
        save();
        return ok(null);
      }
      if (action === 'readEntries') {
        p = vpath(args[0]);
        if (p === null) return err(5);
        if (!isDirPath(p)) return err(1);
        var prefix = (p === '/' ? '/' : p + '/');
        var seen = {};
        var entries = [];
        for (key in fs) {
          if (key === '@@d') continue;
          if (key.indexOf(prefix) !== 0) continue;
          var rest = key.slice(prefix.length);
          var first = rest.split('/')[0];
          if (!first || seen[first]) continue;
          seen[first] = true;
          var childPath = prefix + first;
          var childIsDir = rest.indexOf('/') >= 0 || isDirPath(childPath);
          entries.push(entryFor(childPath, childIsDir));
        }
        if (fs['@@d']) {
          for (var di = 0; di < fs['@@d'].length; di++) {
            var dp = fs['@@d'][di];
            if (dp.indexOf(prefix) !== 0) continue;
            var drest = dp.slice(prefix.length);
            if (drest.indexOf('/') >= 0) continue;
            if (seen[drest]) continue;
            seen[drest] = true;
            entries.push(entryFor(dp, true));
          }
        }
        return ok(entries);
      }
      return null;
    };
    window.prompt = function(m, d) {
      try {
        var sig = (typeof d === 'string') ? d : (typeof m === 'string' ? m : '');
        if (sig.indexOf('gap_init:') === 0) return '1';
        if (sig.indexOf('gap:') === 0) {
          try {
            var parts = JSON.parse(sig.slice(4));
            var service = parts[1], action = parts[2], cid = parts[3];
            if (window.__gaplog !== undefined) {
              window.__gaplog.push(service + '.' + action);
            }
            // cordova-android NativeToJsMessageQueue encoding: synchronous
            // results return in the prompt turnaround as a length-prefixed
            // batch of 'S'/'F' messages. Contracts implemented here are the
            // real plugin contracts for a device with ovelo's capabilities:
            // Device.getDeviceInfo returns the emulated device's actual
            // properties; cosmetic/no-op plugins answer success like the
            // real implementations do on a conforming device.
            var payload = null;
            if (service === 'File') {
              try {
                var fargs = [];
                try { fargs = JSON.parse((typeof m === 'string' && m) ? m : '[]'); } catch (_) {}
                var fr = window.__ovfile(action, fargs);
                if (fr) {
                  var fm = (fr.ok ? 'S01 ' : 'F09 ') + cid + ' ' + fr.p;
                  return String(fm.length) + ' ' + fm;
                }
              } catch (_) {}
              return '';
            }
            if (service === 'CoreAndroid' && action === 'messageChannel') {
              // Persistent plugin-event channel: real contract is
              // NO_RESULT with keepCallback=1 — the callback stays
              // registered and events are pushed as they occur (ovelo
              // has no pause/resume events to push).
              var mc = 'S1' + 0 + ' ' + cid + ' null';
              return String(mc.length) + ' ' + mc;
            }
            if (service === 'Device' && action === 'getDeviceInfo') {
              payload = JSON.stringify({platform: 'Android', model: 'ovelo', version: '13', manufacturer: 'ovelo', uuid: '00000000-0000-0000-0000-000000000000', serial: 'unknown', isVirtual: false});
            } else if (service === 'CoreAndroid' || service === 'StatusBar' || service === 'Badge' || service === 'SplashScreen' || service === 'BackgroundMode') {
              payload = 'null';
            } else if (service === 'LocalNotification' || service === 'Notification') {
              payload = 'null';
            }
            if (payload !== null) {
              var msg = 'S0' + 1 + ' ' + cid + ' ' + payload;
              return String(msg.length) + ' ' + msg;
            }
          } catch (_) {}
          return '';
        }
      } catch (_) {}
      return null;
    };
    // Capacitor native bridge, same philosophy as the cordova shim below:
    // window.androidBridge is the object Android exposes through
    // addJavascriptInterface — its mere presence makes native-bridge.js
    // detect the platform as android and route every plugin call through
    // postMessage. Plugin contracts are the documented @capacitor ones,
    // backed by the same localStorage persistence lane (prayerbook/huallet
    // boot-chain gate: SplashScreen/App/Device/Preferences/Filesystem).
    window.__capPending = [];
    window.androidBridge = {
      postMessage: function(json) {
        try {
          var data = JSON.parse(json);
          var res = window.__capDispatch(data);
          if (!res) return;
          res.callbackId = data.callbackId;
          res.pluginId = data.pluginId;
          res.methodName = data.methodName;
          var deliver = function() {
            if (typeof window.androidBridge.onmessage === 'function') {
              try { window.androidBridge.onmessage({ data: JSON.stringify(res) }); } catch (_) {}
            } else {
              window.__capPending.push(res);
            }
          };
          setTimeout(deliver, 0);
        } catch (_) {}
      },
      onmessage: null
    };
    var __capFlush = setInterval(function() {
      try {
        if (typeof window.androidBridge.onmessage === 'function' && window.__capPending.length) {
          var q = window.__capPending.splice(0);
          q.forEach(function(res) {
            try { window.androidBridge.onmessage({ data: JSON.stringify(res) }); } catch (_) {}
          });
        }
      } catch (_) {}
    }, 50);
    window.__capDispatch = function(data) {
      function ok(v) { return { success: true, data: v === undefined ? {} : v }; }
      function errv(msg) { return { success: false, error: { message: msg || 'unimplemented' } }; }
      var plugin = data.pluginId, method = data.methodName, o = data.options || {};
      function capstore() {
        if (!window.__capstore) {
          try { window.__capstore = JSON.parse(window.localStorage.getItem('__ovelo_capstore') || '{}'); } catch (_) { window.__capstore = {}; }
        }
        return window.__capstore;
      }
      function capsave() {
        try { window.localStorage.setItem('__ovelo_capstore', JSON.stringify(capstore())); } catch (_) {}
      }
      function capfs() {
        if (!window.__capfs) {
          try { window.__capfs = JSON.parse(window.localStorage.getItem('__ovelo_capfs') || '{}'); } catch (_) { window.__capfs = {}; }
        }
        return window.__capfs;
      }
      function capfssave() {
        try { window.localStorage.setItem('__ovelo_capfs', JSON.stringify(capfs())); } catch (_) {}
      }
      function fkey(dir, path) { return (dir || 'DATA') + ':' + (path || ''); }
      try {
        if (plugin === 'Preferences') {
          var st = capstore();
          if (method === 'get') { var v = st[o.key]; return ok({ value: v === undefined ? null : v }); }
          if (method === 'set') { st[o.key] = o.value; capsave(); return ok(); }
          if (method === 'remove') { delete st[o.key]; capsave(); return ok(); }
          if (method === 'clear') { window.__capstore = {}; capsave(); return ok(); }
          if (method === 'keys') { return ok({ keys: Object.keys(st) }); }
          return ok();
        }
        if (plugin === 'Device') {
          if (method === 'getInfo') {
            return ok({ model: 'ovelo', platform: 'android', operatingSystem: 'android', osVersion: '13', manufacturer: 'ovelo', isVirtual: false, webViewVersion: '1.0', memUsed: 0, diskFree: 1000000000, diskTotal: 2000000000, realDiskFree: 1000000000, realDiskTotal: 2000000000 });
          }
          if (method === 'getId') return ok({ identifier: '00000000-0000-0000-0000-000000000000' });
          if (method === 'getBatteryInfo') return ok({ batteryLevel: 1.0, isCharging: true });
          if (method === 'getLanguageCode') return ok({ value: 'en' });
          if (method === 'getLanguageTag') return ok({ value: 'en-US' });
          return ok();
        }
        if (plugin === 'App') {
          if (method === 'getInfo') return ok({ name: 'app', id: 'app', build: '1', version: '1.0' });
          if (method === 'getState') return ok({ isActive: true });
          if (method === 'getLaunchUrl') return ok();
          if (method === 'addListener' || method === 'removeListener' || method === 'removeAllListeners') return ok();
          if (method === 'canOpenUrl' || method === 'openUrl') return ok({ value: true });
          return ok();
        }
        if (plugin === 'SplashScreen' || plugin === 'Haptics' || plugin === 'Share' || plugin === 'StatusBar' || plugin === 'Keyboard' || plugin === 'Network') {
          if (plugin === 'Network' && method === 'getStatus') return ok({ connected: true, connectionType: 'wifi' });
          if (plugin === 'Share' && method === 'canShare') return ok({ value: true });
          return ok();
        }
        if (plugin === 'Filesystem') {
          var fsx = capfs();
          var k = fkey(o.directory, o.path);
          if (method === 'writeFile') {
            fsx[k] = { data: (typeof o.data === 'string' ? o.data : ''), mtime: Date.now(), type: 'file' };
            capfssave();
            return ok({ uri: 'capfs://' + k });
          }
          if (method === 'appendFile') {
            var ex = fsx[k] || { data: '', mtime: 0, type: 'file' };
            ex.data += (typeof o.data === 'string' ? o.data : '');
            ex.mtime = Date.now();
            fsx[k] = ex;
            capfssave();
            return ok({ uri: 'capfs://' + k });
          }
          if (method === 'readFile') {
            if (!fsx[k]) return errv('File does not exist');
            return ok({ data: fsx[k].data });
          }
          if (method === 'deleteFile') {
            if (!fsx[k]) return errv('File does not exist');
            delete fsx[k];
            capfssave();
            return ok();
          }
          if (method === 'mkdir') {
            fsx[k] = { data: '', mtime: Date.now(), type: 'directory' };
            capfssave();
            return ok();
          }
          if (method === 'rmdir') {
            delete fsx[k];
            capfssave();
            return ok();
          }
          if (method === 'stat') {
            if (!fsx[k]) return errv('File does not exist');
            return ok({ size: (fsx[k].data || '').length, type: fsx[k].type, mtime: fsx[k].mtime, ctime: fsx[k].mtime, uri: 'capfs://' + k });
          }
          if (method === 'readdir') {
            var prefix = k === (fkey(o.directory, '')) ? (o.directory || 'DATA') + ':' : k + '/';
            var files = [];
            var seen2 = {};
            for (var fk in fsx) {
              if (fk.indexOf(prefix) !== 0) continue;
              var rest2 = fk.slice(prefix.length);
              var first2 = rest2.split('/')[0];
              if (!first2 || seen2[first2]) continue;
              seen2[first2] = true;
              var childK = prefix + first2;
              var isdir = rest2.indexOf('/') >= 0 || (fsx[childK] && fsx[childK].type === 'directory');
              files.push({ name: first2, type: isdir ? 'directory' : 'file', size: 0, mtime: 0, uri: 'capfs://' + childK });
            }
            return ok({ files: files });
          }
          if (method === 'getUri') return ok({ uri: 'capfs://' + k });
          if (method === 'copy' || method === 'rename') {
            var from = fkey(o.directory, o.from || o.path);
            var to = fkey(o.directory, o.to || o.newName || '');
            if (!fsx[from]) return errv('File does not exist');
            fsx[to] = fsx[from];
            if (method === 'rename' || !o.keepBoth) delete fsx[from];
            capfssave();
            return ok({ uri: 'capfs://' + to });
          }
          return ok();
        }
        if (plugin === 'CapacitorCookies' || plugin === 'CapacitorHttp') {
          return ok();
        }
        return ok();
      } catch (e) {
        return errv(e && e.message ? e.message : 'exception');
      }
    };
    window.__gaplog = [];
    var __cordovaReadyCheck = setInterval(function() {
      try {
        var cd = window.cordova;
        if (!cd || !cd.require) return;
        var ch = cd.require('cordova/channel');
        if (ch.onDeviceReady && ch.onDeviceReady.state === 2) {
          clearInterval(__cordovaReadyCheck);
          return;
        }
        if (ch.onNativeReady && ch.onPluginsReady && ch.onCordovaReady &&
            ch.onDOMContentLoaded &&
            ch.onNativeReady.state === 2 && ch.onPluginsReady.state === 2 &&
            ch.onCordovaReady.state === 2 && ch.onDOMContentLoaded.state === 2) {
          cd.fireDocumentEvent('deviceready');
          clearInterval(__cordovaReadyCheck);
        }
      } catch (_) {}
    }, 100);
    setTimeout(function() {
      try { clearInterval(__cordovaReadyCheck); } catch (_) {}
    }, 30000);
  } catch (_) {}
  try { if (!('ontouchstart' in window)) window.ontouchstart = null; } catch (_) {}
  for (const type of ['pointerdown', 'pointermove', 'pointerup', 'pointercancel']) {
    window.addEventListener(type, function(event) {
      if (event && event.pointerType === 'mouse') {
        try { Object.defineProperty(event, 'pointerType', {configurable: true, value: 'touch'}); } catch (_) {}
      }
    }, true);
  }
  // Mobile web UIs scroll sheets and lists via touch-drag gestures, which
  // desktop scroll-wheel input never produces. Synthesize a touch drag from
  // each wheel burst: touchstart at the cursor, touchmove steps following
  // the delta, touchend when the burst settles. Native overflow scrolling
  // still happens because the wheel event itself is not cancelled.
  var drag = null;
  var settle = null;
  function touchEvent(type, x, y, target) {
    var t;
    try {
      t = new Touch({identifier: 9, target: target, clientX: x, clientY: y});
    } catch (_) {
      t = {identifier: 9, target: target, clientX: x, clientY: y};
    }
    var ev;
    try {
      ev = new TouchEvent(type, {
        touches: type === 'touchend' ? [] : [t],
        targetTouches: type === 'touchend' ? [] : [t],
        changedTouches: [t],
        bubbles: true,
        cancelable: true
      });
    } catch (_) {
      ev = document.createEvent('Event');
      ev.initEvent(type, true, true);
      ev.touches = type === 'touchend' ? [] : [t];
      ev.targetTouches = type === 'touchend' ? [] : [t];
      ev.changedTouches = [t];
    }
    target.dispatchEvent(ev);
  }
  // Mobile-first UIs (games, custom toolkits) frequently bind ONLY
  // touchstart/touchend and ignore the click event entirely — host
  // clicks then visibly do nothing (chogan, vibecheck, plungetracker
  // all resisted aimed clicks while click-listening apps worked).
  // Mirror every real mouse press/release into the touch stream the
  // way a real touchscreen would, ahead of the mouse events.
  window.addEventListener('mousedown', function(e) {
    if (e.button !== 0) return;
    var t = document.elementFromPoint(e.clientX, e.clientY) || e.target || document.body;
    touchEvent('touchstart', e.clientX, e.clientY, t);
  }, true);
  window.addEventListener('mouseup', function(e) {
    if (e.button !== 0) return;
    var t = document.elementFromPoint(e.clientX, e.clientY) || e.target || document.body;
    touchEvent('touchend', e.clientX, e.clientY, t);
  }, true);
  window.addEventListener('wheel', function(e) {
    if (!e.deltaY) return;
    var x = e.clientX, y = e.clientY;
    if (!drag) {
      var start = document.elementFromPoint(x, y) || document.body;
      drag = {x: x, y: y, target: start};
      touchEvent('touchstart', x, y, start);
    }
    var steps = Math.min(4, Math.max(1, Math.round(Math.abs(e.deltaY) / 20)));
    for (var i = 0; i < steps; i++) {
      drag.y -= e.deltaY / steps;
      drag.x -= (e.deltaX || 0) / steps;
      touchEvent('touchmove', drag.x, drag.y, drag.target);
    }
    if (settle) clearTimeout(settle);
    settle = setTimeout(function() {
      if (drag) touchEvent('touchend', drag.x, drag.y, drag.target);
      drag = null;
    }, 120);
  }, true);
})();
"#;
            let user_controller = unsafe { WKUserContentController::new(mtm) };
            let source = NSString::from_str(touch_shim);
            let script = unsafe {
                WKUserScript::initWithSource_injectionTime_forMainFrameOnly(
                    mtm.alloc(),
                    &source,
                    WKUserScriptInjectionTime::AtDocumentStart,
                    false,
                )
            };
            unsafe {
                user_controller.addUserScript(&script);
                if std::env::var_os("OVELO_WEBVIEW_CLICKDBG").is_some() {
                    // Hit-testing diagnostic: paint a fixed marker the moment
                    // ANY click/touch reaches page handlers — distinguishes
                    // "host events never arrive" from "page ignores them".
                    let dbg = NSString::from_str(
                        "window.__ltypes = {}; \
                         window.__ltargets = []; \
                         window.__errs = []; \
                         window.addEventListener('error', function(ev){ \
                           window.__errs.push('ERR:' + (ev.message||'?') + '@' + (ev.filename||'?').split('/').pop() + ':' + ev.lineno); \
                           var q = document.createElement('div'); \
                           q.style.cssText = 'position:fixed;left:0;bottom:0;background:red;color:white;font-size:9px;z-index:999999;max-width:400px'; \
                           q.textContent = window.__errs.join(' || '); \
                           document.documentElement.appendChild(q); \
                         }, true); \
                         window.addEventListener('unhandledrejection', function(ev){ \
                           window.__errs.push('REJ:' + (ev.reason && (ev.reason.message||ev.reason) || '?')); \
                         }); \
                         var __origAEL = EventTarget.prototype.addEventListener; \
                         EventTarget.prototype.addEventListener = function(t, f, o) { \
                           window.__ltypes[t] = (window.__ltypes[t] || 0) + 1; \
                           if (window.__ltargets.length < 40 && (t==='click'||t==='touchstart'||t==='touchend'||t==='pointerdown')) { \
                             var s = this === window ? 'WINDOW' : this === document ? 'DOC' : (this.tagName||'?') + '.' + (this.className && this.className.baseVal !== undefined ? this.className.baseVal : (this.className||'')); \
                             window.__ltargets.push(t + '@' + String(s).slice(0, 28)); \
                           } \
                           return __origAEL.call(this, t, f, o); \
                         }; \
                         setTimeout(function(){ \
                           var z = document.createElement('div'); \
                           z.style.cssText = 'position:fixed;left:0;top:26px;background:cyan;color:black;font-size:14px;z-index:999999'; \
                           z.textContent = 'TIMER-RAN'; \
                           document.documentElement.appendChild(z); \
                         }, 1500); \
                         setTimeout(function(){ \
                           var g = document.createElement('div'); \
                           g.style.cssText = 'position:fixed;left:0;top:200px;background:magenta;color:white;font-size:9px;z-index:999999;max-width:400px'; \
                           var chst = (function(){ try { var c = cordova.require('cordova/channel'); var r=[]; ['onNativeReady','onPluginsReady','onCordovaReady','onDOMContentLoaded','onDeviceReady','onFileSystemPathsReady'].forEach(function(k){ r.push(k.replace('on','')+':'+c[k].state); }); return r.join(' '); } catch(e) { return 'CHERR'; } })(); \
                           var ft = (function(){ try { var r = window.__ovfile('requestAllPaths', []); return 'FT:' + (r ? r.p.slice(0, 60) : 'NULL'); } catch(e) { return 'FTERR:' + (e && e.message || e); } })(); \
                           var dd = (function(){ try { return 'DD:' + String(cordova.file && cordova.file.dataDirectory).slice(0, 50); } catch(e) { return 'DDERR'; } })(); \
                           g.textContent = 'GAP:' + (window.__gaplog||[]).slice(0,30).join(',') + ' | ' + chst + ' | ' + ft + ' | ' + dd; \
                           var errs = (window.__oveloerr||[]).slice(0, 4); \
                           errs.forEach(function(msg, i) { var ed = document.createElement('div'); ed.style.cssText = 'position:fixed;left:0;top:' + (300 + i*60) + 'px;background:black;color:red;font-size:10px;z-index:999999;max-width:400px;white-space:pre-wrap'; ed.textContent = msg; document.documentElement.appendChild(ed); }); \
                           document.documentElement.appendChild(g); \
                         }, 6000); \
                         document.addEventListener('deviceready', function(){ \
                           var r = document.createElement('div'); \
                           r.style.cssText = 'position:fixed;left:0;top:12px;background:lime;color:black;font-size:14px;z-index:999999'; \
                           r.textContent = 'DEVICEREADY'; \
                           document.body.appendChild(r); \
                         }, false); \
                         document.addEventListener('click', function(e){ \
                           var d = document.createElement('div'); \
                           d.style.cssText = 'position:fixed;left:' + (e.clientX-15) + 'px;top:' + (e.clientY-15) + 'px;width:30px;height:30px;background:red;z-index:999999;border-radius:15px;opacity:0.8'; \
                           document.body.appendChild(d); \
                           var l = document.createElement('div'); \
                           l.style.cssText = 'position:fixed;left:0;top:0;background:yellow;color:black;font-size:9px;z-index:999999;max-width:400px'; \
                           l.textContent = 'TGT:' + (e.target.tagName||'?') + '.' + (e.target.className && e.target.className.baseVal !== undefined ? e.target.className.baseVal : e.target.className) + ' cordova=' + (typeof cordova) + ' vs=' + document.visibilityState + ' rs=' + document.readyState + ' ch=' + (function(){ try { var c = cordova.require('cordova/channel'); var r=[]; ['onNativeReady','onPluginsReady','onCordovaReady','onDOMContentLoaded','onDeviceReady'].forEach(function(k){ r.push(k.replace('on','')+':'+c[k].state); }); return r.join(' '); } catch(e) { return 'ERR:'+e; } })() + ' fire=' + (function(){ try { cordova.fireDocumentEvent('deviceready'); return 'OK'; } catch(e) { return 'THREW:'+(e&&e.message||e); } })() + ' | ' + window.__ltargets.join(' ; '); \
                           document.body.appendChild(l); \
                           document.title = 'CLICKDBG-HIT'; \
                         }, true);",
                    );
                    let dbg_script = WKUserScript::initWithSource_injectionTime_forMainFrameOnly(
                        mtm.alloc(),
                        &dbg,
                        WKUserScriptInjectionTime::AtDocumentStart,
                        false,
                    );
                    user_controller.addUserScript(&dbg_script);
                }
                config.setUserContentController(&user_controller);
            }
            self.touch_shim_script = Some(script);
            let frame = parent.bounds();
            let wv = unsafe { WKWebView::initWithFrame_configuration(mtm.alloc(), frame, &config) };
            // Navigation delegate: Android WebViewClient.onPageStarted/
            // onPageFinished are load-bearing in dex apps' content pipelines
            // (AnkiDroid reviewer injects the card after onPageFinished).
            // Retained on self — the webview holds the delegate weakly.
            if self.nav_delegate.is_none() {
                use objc2::msg_send;
                let this = NavDelegate::alloc(mtm).set_ivars(());
                let delegate: Retained<NavDelegate> = unsafe { msg_send![super(this), init] };
                unsafe {
                    wv.setNavigationDelegate(Some(objc2::runtime::ProtocolObject::from_ref(&*delegate)))
                };
                self.nav_delegate = Some(delegate);
            }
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

        pub fn sync(
            &mut self,
            window: &Window,
            visible: bool,
            requests: Vec<WebViewRequest>,
            frame: Option<(f64, f64, f64, f64)>,
        ) {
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
                    WebViewRequest::LoadHtml {
                        html,
                        base_file,
                        base_url,
                    } => {
                        let html = NSString::from_str(&html);
                        let file_url = base_file.map(|p| {
                            let is_dir = p.is_dir();
                            let path = NSString::from_str(&p.to_string_lossy());
                            NSURL::fileURLWithPath_isDirectory(&path, is_dir)
                        });
                        let base_url = if let Some(url) = file_url {
                            Some(url)
                        } else {
                            base_url.and_then(|s| {
                                let ns = NSString::from_str(&s);
                                NSURL::URLWithString(&ns)
                            })
                        };
                        unsafe {
                            let _ = wv.loadHTMLString_baseURL(&html, base_url.as_deref());
                        }
                        // Inline HTML replaces the current document. Keep no
                        // navigation key cached, or loading the previous URL
                        // again is mistaken for a duplicate request.
                        self.loaded_key = None;
                    }
                    WebViewRequest::Script {
                        source,
                        capture_result,
                    } => {
                        let source = if capture_result {
                            let encoded =
                                serde_json::to_string(&source).unwrap_or_else(|_| "\"\"".into());
                            format!("(function(){{try{{var r=(0,eval)({});var j=JSON.stringify(r);return j===undefined?null:j}}catch(e){{return null}}}})()", encoded)
                        } else {
                            source
                        };
                        let js = NSString::from_str(&source);
                        if capture_result {
                            use block2::RcBlock;
                            use objc2::runtime::AnyObject;
                            let results = self.script_results.clone();
                            let block = RcBlock::new(
                                move |obj: *mut AnyObject, err: *mut objc2_foundation::NSError| {
                                    let mut value = None;
                                    if err.is_null() && !obj.is_null() {
                                        use objc2::runtime::Bool;
                                        use objc2::{msg_send, ClassType};
                                        let is_string: Bool = unsafe {
                                            msg_send![obj, isKindOfClass: NSString::class()]
                                        };
                                        if is_string.as_bool() {
                                            let s = unsafe { &*(obj.cast::<NSString>()) };
                                            value = Some(s.to_string());
                                        }
                                    }
                                    results.borrow_mut().push_back(value);
                                },
                            );
                            unsafe {
                                wv.evaluateJavaScript_completionHandler(&js, Some(&block));
                            }
                        } else {
                            if std::env::var_os("OVELO_WVDBG").is_some() {
                                use block2::RcBlock;
                                use objc2::runtime::AnyObject;
                                let src_copy = source.chars().take(80).collect::<String>();
                                let block = RcBlock::new(
                                    move |obj: *mut AnyObject, err: *mut objc2_foundation::NSError| {
                                        if !err.is_null() {
                                            let d = unsafe { &*err };
                                            eprintln!("[wvdbg] eval err for '{src_copy}': {d:?}");
                                        } else {
                                            let ok = !obj.is_null();
                                            eprintln!("[wvdbg] eval ok={ok} for '{src_copy}'");
                                        }
                                    },
                                );
                                unsafe {
                                    wv.evaluateJavaScript_completionHandler(&js, Some(&block));
                                }
                            } else {
                                unsafe {
                                    wv.evaluateJavaScript_completionHandler(&js, None);
                                }
                            }
                        }
                    }
                    WebViewRequest::SetJavaScriptEnabled(enabled) => {
                        let configuration = unsafe { wv.configuration() };
                        let page_prefs = unsafe { configuration.defaultWebpagePreferences() };
                        unsafe {
                            page_prefs.setAllowsContentJavaScript(enabled);
                        }
                        #[allow(deprecated)]
                        unsafe {
                            configuration.preferences().setJavaScriptEnabled(enabled);
                        }
                    }
                    WebViewRequest::SetTextZoom(zoom) => {
                        // Android textZoom is a percent; page zoom is a
                        // factor. Approximation documented dex-side.
                        unsafe {
                            wv.setPageZoom(zoom / 100.0);
                        }
                    }
                    WebViewRequest::SetCookie { url, line } => {
                        apply_cookie_line(&wv, &url, &line);
                    }
                    WebViewRequest::ClearCookies => {
                        clear_all_cookies(&wv);
                    }
                    WebViewRequest::SetUserAgent(ua) => {
                        let ua_ns = NSString::from_str(&ua);
                        unsafe {
                            wv.setCustomUserAgent(Some(&ua_ns));
                        }
                    }
                    WebViewRequest::AddUserScript { id, source } => {
                        if let Some(mtm) = MainThreadMarker::new() {
                            let source_ns = NSString::from_str(&source);
                            let script = unsafe {
                                WKUserScript::initWithSource_injectionTime_forMainFrameOnly(
                                    mtm.alloc(),
                                    &source_ns,
                                    WKUserScriptInjectionTime::AtDocumentStart,
                                    true,
                                )
                            };
                            let ctrl = unsafe { wv.configuration().userContentController() };
                            unsafe {
                                ctrl.addUserScript(&script);
                            }
                            self.user_scripts.push((id, script));
                        }
                    }
                    WebViewRequest::RemoveUserScript { id } => {
                        if self.user_scripts.iter().any(|(i, _)| *i == id) {
                            self.user_scripts.retain(|(i, _)| *i != id);
                            // WKUserContentController offers no selective
                            // removal — rebuild the whole set, restoring the
                            // touch shim plus every surviving guest script.
                            let ctrl = unsafe { wv.configuration().userContentController() };
                            unsafe {
                                ctrl.removeAllUserScripts();
                            }
                            if let Some(shim) = &self.touch_shim_script {
                                unsafe {
                                    ctrl.addUserScript(shim);
                                }
                            }
                            for (_, script) in &self.user_scripts {
                                unsafe {
                                    ctrl.addUserScript(script);
                                }
                            }
                        }
                    }
                }
            }
            if let Some((x, y, width, height)) = frame {
                use objc2_foundation::{NSPoint, NSRect, NSSize};
                wv.setFrame(NSRect::new(
                    NSPoint::new(x, y),
                    NSSize::new(width.max(1.0), height.max(1.0)),
                ));
            }
            if visible != self.visible {
                // WKWebView composites page content through the out-of-
                // process WebContent layer — setHidden(true) alone leaves
                // the last composited frame on screen in practice, so a
                // hidden overlay keeps covering the dex-rendered window
                // (complica4: the splash's full-window WebView stayed
                // visible over GameActivity after the timer navigation).
                // Detach the view when hiding and re-attach when showing.
                if visible {
                    if unsafe { wv.superview() }.is_none() {
                        if let Ok(handle) = window.window_handle() {
                            if let RawWindowHandle::AppKit(appkit) = handle.as_raw() {
                                let parent = unsafe { &*appkit.ns_view.as_ptr().cast::<NSView>() };
                                parent.addSubview(&wv);
                            }
                        }
                    }
                    wv.setHidden(false);
                } else {
                    if std::env::var_os("OVELO_WVDBG").is_some() {
                        eprintln!("[wvdbg] removeFromSuperview fired");
                    }
                    let blank = NSString::from_str("about:blank");
                    if let Some(url) = NSURL::URLWithString(&blank) {
                        let req = NSURLRequest::requestWithURL(&url);
                        BLANK_TEARDOWNS.fetch_add(2, std::sync::atomic::Ordering::SeqCst);
                        unsafe { let _ = wv.loadRequest(&req); }
                    }
                    self.loaded_key = None;
                    wv.removeFromSuperview();
                }
                self.visible = visible;
            }
        }
    }


    /// Parse the raw Set-Cookie line a dex app passed to CookieManager and
    /// store it in the webview's shared WK cookie store. Expires/Max-Age
    /// are deliberately not parsed — cookies land as session cookies,
    /// which matches how the runtime models browser lifetime (documented
    /// approximation dex-side).
    fn apply_cookie_line(wv: &WKWebView, url: &str, line: &str) {
        use objc2::rc::Retained;
        use objc2::runtime::AnyObject;
        use objc2_foundation::{
            NSDictionary, NSHTTPCookie, NSHTTPCookieDomain, NSHTTPCookieName,
            NSHTTPCookiePath, NSHTTPCookieSecure, NSHTTPCookieValue,
        };

        let mut parts = line.split(';').map(|s| s.trim());
        let Some(pair) = parts.next() else { return };
        let Some((name, value)) = pair.split_once('=') else { return };
        if name.is_empty() {
            return;
        }
        let host_part = url
            .split("://")
            .nth(1)
            .unwrap_or(url)
            .split('/')
            .next()
            .unwrap_or("")
            .split(':')
            .next()
            .unwrap_or("");
        let mut domain = host_part.to_string();
        let mut path = "/".to_string();
        let mut secure = false;
        for attr in parts {
            let mut kv = attr.splitn(2, '=');
            let key = kv.next().unwrap_or("").trim();
            let val = kv.next().unwrap_or("").trim();
            if key.eq_ignore_ascii_case("domain") && !val.is_empty() {
                domain = val.trim_start_matches('.').to_string();
            } else if key.eq_ignore_ascii_case("path") && !val.is_empty() {
                path = val.to_string();
            } else if key.eq_ignore_ascii_case("secure") {
                secure = true;
            }
        }
        if domain.is_empty() {
            return;
        }

        let name_s = NSString::from_str(name.trim());
        let value_s = NSString::from_str(value.trim());
        let domain_s = NSString::from_str(&domain);
        let path_s = NSString::from_str(&path);
        let secure_s = NSString::from_str("TRUE");

        unsafe {
            let dict = if secure {
                NSDictionary::from_slices(
                    &[NSHTTPCookieName, NSHTTPCookieValue, NSHTTPCookieDomain, NSHTTPCookiePath, NSHTTPCookieSecure],
                    &[&*name_s, &*value_s, &*domain_s, &*path_s, &*secure_s],
                )
            } else {
                NSDictionary::from_slices(
                    &[NSHTTPCookieName, NSHTTPCookieValue, NSHTTPCookieDomain, NSHTTPCookiePath],
                    &[&*name_s, &*value_s, &*domain_s, &*path_s],
                )
            };
            // The homogeneous slice types (NSString values) must reach the
            // heterogeneous dictionary type the cookie constructor expects;
            // NSDictionary contents are immutable, so the cast is sound.
            let typed: Retained<NSDictionary<objc2_foundation::NSHTTPCookiePropertyKey, AnyObject>> =
                Retained::cast_unchecked(dict);
            let cookie = {
                use objc2::AllocAnyThread;
                let alloc = NSHTTPCookie::alloc();
                NSHTTPCookie::initWithProperties(alloc, &typed)
            };
            if let Some(cookie) = cookie {
                let store = wv.configuration().websiteDataStore().httpCookieStore();
                store.setCookie_completionHandler(&cookie, None);
            }
        }
    }

    /// Delete every cookie in the webview's shared store — the WK side of
    /// CookieManager.removeAllCookies.
    fn clear_all_cookies(wv: &WKWebView) {
        use block2::RcBlock;
        use std::ptr::NonNull;

        let store = unsafe { wv.configuration().websiteDataStore().httpCookieStore() };
        let store_for_block = store.clone();
        let block = RcBlock::new(move |cookies: NonNull<objc2_foundation::NSArray<objc2_foundation::NSHTTPCookie>>| {
            let arr = unsafe { cookies.as_ref() };
            for i in 0..arr.count() {
                let cookie = arr.objectAtIndex(i);
                unsafe {
                    store_for_block.deleteCookie_completionHandler(&cookie, None);
                }
            }
        });
        unsafe {
            store.getAllCookies(&block);
        }
    }
}
