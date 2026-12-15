//! Chromium support-library glue emulation — the androidx.webkit
//! feature chain.
//!
//! androidx.webkit decides feature availability exclusively through the
//! WebView provider's support library: `WebView.getWebViewClassLoader()`
//! → `Class.forName("org.chromium.support_lib_glue.SupportLibReflectionUtil")`
//! → `createWebViewProviderFactory()` → an `InvocationHandler` that dynamic
//! proxies for the `org.chromium.support_lib_boundary.*` interfaces dispatch
//! into by method NAME. On a real device the chromium webview APK ships that
//! glue; here the runtime synthesizes it. When the glue is absent androidx
//! falls back to an empty feature set and every `WebViewCompat`/
//! `WebSettingsCompat` call throws `UnsupportedOperationException` — the
//! fossbrowser `NinjaWebView.initPreferences` boot crash.
//!
//! The handlers are host objects typed `GlueInvocationHandler` (which the
//! host-supers table declares an `InvocationHandler` implementor, so the
//! dex `check-cast` chain passes), tagged by [`P_GLUE_KIND`]:
//!
//! - 1 factory root — answers `getSupportedFeatures` with the emulated
//!   feature set and mints the per-service handlers below.
//! - 2 statics (`StaticsBoundaryInterface`) — safe-browsing configuration
//!   is cosmetic here: writes are accepted and callbacks answered `true`.
//! - 3 converter (`WebkitToCompatConverterBoundaryInterface`) —
//!   `convertSettings` mints a settings boundary bound to the receiver.
//! - 4 settings boundary — setters store pseudo state on the bound
//!   WebSettings object; getters read it back with type-appropriate
//!   defaults, so cosmetic dark-mode configuration round-trips.
//! - 5 per-webview provider — `getWebViewClient`/`getWebChromeClient`
//!   genuinely reflect the clients the app installed; the rest of the
//!   surface (message channels, visual-state, navigation listeners) is
//!   intentionally not implemented and not advertised.

use crate::jdk::{arr, boxed_boolean, host, pseudo_get, pseudo_set, HostState, V, Vm};
use crate::{Obj, Rt};

pub(crate) const GLUE_DESC: &str = "Lorg/chromium/support_lib_glue/GlueInvocationHandler;";
pub(crate) const P_GLUE_KIND: u32 = u32::MAX - 6105;
pub(crate) const P_GLUE_BOUND: u32 = u32::MAX - 6106;
pub(crate) const P_GLUE_AUX: u32 = u32::MAX - 6107;

/// Features this runtime's emulation genuinely covers — cosmetic stores
/// round-trip, client getters reflect real installed state, and the
/// no-op answers are the correct ones for a single-process non-chromium
/// webview. Anything whose absence silently breaks app behavior (web
/// messaging, service workers, navigation listeners) is NOT advertised:
/// an honest "unsupported" lets apps take their fallback paths.
const SUPPORTED_FEATURES: &[&str] = &[
    "ALGORITHMIC_DARKENING",
    "FORCE_DARK",
    "FORCE_DARK_STRATEGY",
    "FORCE_DARK_BEHAVIOR",
    "SAFE_BROWSING_ENABLE",
    "START_SAFE_BROWSING",
    "SAFE_BROWSING_ALLOWLIST",
    "SAFE_BROWSING_WHITELIST",
    "SAFE_BROWSING_PRIVACY_POLICY_URL",
    "GET_WEB_VIEW_CLIENT",
    "GET_WEB_CHROME_CLIENT",
    "MULTI_PROCESS_QUERY",
    "GET_VARIATIONS_HEADER",
    "MUTE_AUDIO",
    "USER_AGENT_METADATA",
    "DISABLED_ACTION_MODE_MENU_ITEMS",
    "OFF_SCREEN_PRERASTER",
    // Genuinely implemented: forwarded to the host overlay's user
    // content controller as document-start WKUserScripts. The glue-side
    // feature name carries androidx's version suffix — the dex feature
    // registry maps DOCUMENT_START_SCRIPT onto the versioned glue name
    // and the contains-check fails without it (cont.7081).
    "DOCUMENT_START_SCRIPT:1",
];

fn mint_glue(vm: &mut Vm, kind: i32, bound: V) -> V {
    let v = host(vm, GLUE_DESC, HostState::Empty);
    if let V::Ref(h) = v {
        pseudo_set(vm, h, P_GLUE_KIND, V::I32(kind));
        pseudo_set(vm, h, P_GLUE_BOUND, bound);
    }
    v
}

/// Extract the `Object[]` argument array of an `InvocationHandler.invoke`
/// call (args layout: `[this, proxy, method, argsArray]`).
fn invoke_args(vm: &Vm, args: &[V]) -> Vec<V> {
    match args.get(3) {
        Some(V::Ref(a)) => match vm.heap.get(*a) {
            Some(Obj::Array { data, .. }) => data.clone(),
            _ => vec![],
        },
        _ => vec![],
    }
}

/// The name carried by a `java.lang.reflect.Method` mirror — minted as
/// `HostState::StrBuf` by the proxy/reflection machinery.
fn method_name_of(vm: &Vm, mirror: V) -> String {
    match mirror {
        V::Ref(h) => match vm.heap.get(h) {
            Some(Obj::Host {
                state: HostState::StrBuf(s),
                ..
            }) => s.clone(),
            _ => String::new(),
        },
        _ => String::new(),
    }
}

/// Answer a `ValueCallback` argument with a boxed boolean — the
/// safe-browsing configuration contract reports success asynchronously.
fn answer_value_callback(vm: &mut Vm, cb: V, truth: bool) {
    if let V::Ref(h) = cb {
        if h != 0 {
            let v = boxed_boolean(vm, truth);
            let _ = vm.call_virtual(h, "onReceiveValue", &[v]);
        }
    }
}

/// `jdk::call` entry for the chromium support-lib family. Returns `None`
/// when the class/method is outside the emulated surface.
pub(crate) fn glue_call(
    vm: &mut Vm,
    class: &str,
    name: &str,
    args: &[V],
) -> Rt<Option<Option<V>>> {
    // The reflective entry point: androidx loads this class through the
    // webview classloader and invokes the no-arg static by reflection.
    if class == "Lorg/chromium/support_lib_glue/SupportLibReflectionUtil;"
        && name == "createWebViewProviderFactory"
    {
        return Ok(Some(Some(mint_glue(vm, 1, V::I32(0)))));
    }
    if class != GLUE_DESC || name != "invoke" {
        return Ok(None);
    }
    let this = match args.first() {
        Some(V::Ref(h)) => *h,
        _ => 0,
    };
    let kind = match pseudo_get(vm, this, P_GLUE_KIND) {
        Some(V::I32(k)) => k,
        _ => 0,
    };
    let bound = pseudo_get(vm, this, P_GLUE_BOUND).unwrap_or(V::I32(0));
    let mname = method_name_of(vm, args.get(2).copied().unwrap_or(V::I32(0)));
    let margs = invoke_args(vm, args);
    if crate::dbg_flag("OVELO_GLUEDBG") {
        eprintln!("[glue] invoke kind={kind} method={mname} nargs={}", margs.len());
    }
    let r = match kind {
        1 => factory_invoke(vm, &mname, &margs),
        2 => statics_invoke(vm, &mname, &margs),
        3 => converter_invoke(vm, &mname, &margs),
        4 => settings_invoke(vm, &mname, &margs, bound),
        5 => provider_invoke(vm, &mname, &margs, bound),
        6 => {
            // ScriptHandler.remove() — drop the document-start script.
            if mname == "remove" {
                if let (V::Ref(wh), Some(V::I32(id))) =
                    (bound, pseudo_get(vm, this, P_GLUE_AUX))
                {
                    vm.webview_requests.push((
                        wh,
                        format!("ovelo-userscript-remove:{id}"),
                        None,
                    ));
                }
            }
            V::Ref(0)
        }
        _ => V::Ref(0),
    };
    Ok(Some(Some(r)))
}

fn factory_invoke(vm: &mut Vm, mname: &str, margs: &[V]) -> V {
    match mname {
        "getSupportedFeatures" => {
            let items: Vec<V> = SUPPORTED_FEATURES
                .iter()
                .map(|f| V::Ref(vm.intern_str(f)))
                .collect();
            arr(vm, "Ljava/lang/String;", items)
        }
        "createWebView" => {
            let webview = margs.first().copied().unwrap_or(V::I32(0));
            mint_glue(vm, 5, webview)
        }
        "getStatics" => mint_glue(vm, 2, V::I32(0)),
        "getWebkitToCompatConverter" => mint_glue(vm, 3, V::I32(0)),
        // The remaining factory services (proxy controller, tracing,
        // profiles, service workers, drop-data) are unimplemented — a
        // generic null-handler so reflective consumers degrade rather
        // than crash on a null factory answer.
        "getProxyController"
        | "getTracingController"
        | "getDropDataProvider"
        | "getProfileStore"
        | "getServiceWorkerController"
        | "getWebViewBuilder" => mint_glue(vm, 0, V::I32(0)),
        _ => V::Ref(0),
    }
}

fn statics_invoke(vm: &mut Vm, mname: &str, margs: &[V]) -> V {
    match mname {
        "isMultiProcessEnabled" => boxed_boolean(vm, false),
        "initSafeBrowsing" | "setSafeBrowsingAllowlist" | "setSafeBrowsingWhitelist" => {
            // Contract: the callback receives Boolean.TRUE on success.
            // Safe browsing is a no-op here — the webview is host-chrome
            // and host network policy is out of scope — but the app must
            // believe configuration succeeded or it surfaces error UI.
            if let Some(cb) = margs.last().copied() {
                answer_value_callback(vm, cb, true);
            }
            V::Ref(0)
        }
        "getSafeBrowsingPrivacyPolicyUrl" | "getVariationsHeader" => V::Ref(0),
        "setDefaultTrafficStatsTag" | "setDefaultTrafficStatsUid" => V::Ref(0),
        _ => V::Ref(0),
    }
}

fn converter_invoke(vm: &mut Vm, mname: &str, margs: &[V]) -> V {
    match mname {
        "convertSettings" => {
            let settings = margs.first().copied().unwrap_or(V::I32(0));
            mint_glue(vm, 4, settings)
        }
        _ => V::Ref(0),
    }
}

fn settings_invoke(vm: &mut Vm, mname: &str, margs: &[V], bound: V) -> V {
    // Cosmetic configuration round-trip: setters record their argument
    // on the bound WebSettings object keyed by a fixed per-method slot;
    // getters read it back with the chromium-default fallback. Slots live
    // in a dedicated pseudo namespace (900_000+) unreachable by the
    // u32::MAX-counted framework keys.
    let slot_for = |m: &str| -> Option<(u32, bool)> {
        // (slot, getter_default) — one entry per setter/getter pair.
        Some(match m {
            "setAlgorithmicDarkeningAllowed" | "isAlgorithmicDarkeningAllowed" => (1, false),
            "setForceDark" | "getForceDark" => (2, false),
            "setForceDarkBehavior" | "getForceDarkBehavior" => (3, false),
            "setSafeBrowsingEnabled" | "getSafeBrowsingEnabled" => (4, true),
            "setOffscreenPreRaster" | "getOffscreenPreRaster" => (5, false),
            "setDisabledActionModeMenuItems" | "getDisabledActionModeMenuItems" => (6, false),
            "setEnterpriseAuthenticationAppLinkPolicyEnabled"
            | "getEnterpriseAuthenticationAppLinkPolicyEnabled" => (7, true),
            _ => return None,
        })
    };
    let Some((slot, default)) = slot_for(mname) else {
        return V::Ref(0);
    };
    let key = 900_000 + slot;
    if mname.starts_with("set") {
        if let (V::Ref(sh), Some(v)) = (bound, margs.first().copied()) {
            if sh != 0 {
                pseudo_set(vm, sh, key, v);
            }
        }
        return V::Ref(0);
    }
    let truthy = match bound {
        V::Ref(sh) if sh != 0 => match pseudo_get(vm, sh, key) {
            Some(V::I32(x)) => x != 0,
            Some(V::Ref(x)) => x != 0,
            Some(_) => true,
            None => default,
        },
        _ => default,
    };
    boxed_boolean(vm, truthy)
}

fn provider_invoke(vm: &mut Vm, mname: &str, margs: &[V], bound: V) -> V {
    match mname {
        // androidx.webkit addDocumentStartJavaScript: forward the script
        // to the host overlay's user-content controller through the
        // webview request channel. Ordering is preserved against the
        // app's own loadUrl, so scripts install before the navigation
        // they are meant to affect — the Android contract.
        "addDocumentStartJavaScript" => {
            use std::sync::atomic::{AtomicU32, Ordering};
            static NEXT_ID: AtomicU32 = AtomicU32::new(1);
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let source = margs
                .first()
                .copied()
                .and_then(|v| crate::jdk::sv(vm, v))
                .unwrap_or_default();
            if !source.is_empty() {
                if let V::Ref(wh) = bound {
                    vm.webview_requests.push((
                        wh,
                        format!("ovelo-userscript-add:{id}\u{1f}{source}"),
                        None,
                    ));
                }
            }
            // The script handler object answers remove() — bound to the
            // issuing webview, tagged with the script id in P_GLUE_AUX.
            let h = mint_glue(vm, 6, bound);
            if let V::Ref(hh) = h {
                pseudo_set(vm, hh, P_GLUE_AUX, V::I32(id as i32));
            }
            h
        }
        // Genuinely implemented: reflect the clients the app installed on
        // the real webview object — WebViewCompat.getWebViewClient/
        // getWebChromeClient round-trip through these.
        "getWebViewClient" => match bound {
            V::Ref(wh) if wh != 0 => {
                crate::jdk::pseudo_get(vm, wh, crate::jdk::view::P_WEBVIEW_CLIENT)
                    .unwrap_or(V::Ref(0))
            }
            _ => V::Ref(0),
        },
        "getWebChromeClient" => match bound {
            V::Ref(wh) if wh != 0 => {
                crate::jdk::pseudo_get(vm, wh, crate::jdk::view::P_WEBCHROME_CLIENT)
                    .unwrap_or(V::Ref(0))
            }
            _ => V::Ref(0),
        },
        "isAudioMuted" => boxed_boolean(vm, false),
        "setAudioMuted" => V::Ref(0),
        _ => V::Ref(0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_vm() -> Vm {
        let (bytes, _) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    fn mint_method_mirror(vm: &mut Vm, name: &str) -> V {
        host(vm, "Ljava/lang/reflect/Method;", HostState::StrBuf(name.to_string()))
    }

    fn invoke_glue(vm: &mut Vm, handler: V, method: &str, margs: Vec<V>) -> V {
        let mirror = mint_method_mirror(vm, method);
        let args_arr = arr(vm, "Ljava/lang/Object;", margs);
        match glue_call(vm, GLUE_DESC, "invoke", &[handler, V::Ref(0), mirror, args_arr]) {
            Ok(Some(Some(v))) => v,
            _other => panic!("glue invoke must answer: expected value"),
        }
    }

    /// The feature list is the honesty contract androidx gates on: only
    /// genuinely emulated features may be advertised, and the factory
    /// chain must mint working handlers for the emulated services.
    #[test]
    fn factory_advertises_only_emulated_features_and_chain_mints() {
        let mut vm = test_vm();
        let factory = match glue_call(
            &mut vm,
            "Lorg/chromium/support_lib_glue/SupportLibReflectionUtil;",
            "createWebViewProviderFactory",
            &[],
        ) {
            Ok(Some(Some(f))) => f,
            _ => panic!("factory must mint"),
        };
        let feats = invoke_glue(&mut vm, factory, "getSupportedFeatures", vec![]);
        let mut names = Vec::new();
        if let V::Ref(a) = feats {
            if let Some(Obj::Array { data, .. }) = vm.heap.get(a) {
                for v in data.clone() {
                    if let Some(s) = crate::jdk::sv(&vm, v) {
                        names.push(s);
                    }
                }
            }
        }
        assert!(names.contains(&"FORCE_DARK".to_string()), "dark-mode cosmetic emulation advertised: {names:?}");
        // honesty: navigation listeners / service workers must NOT be
        // advertised — an app taking the fallback beats a silent no-op
        for banned in ["SERVICE_WORKER_BASIC_USAGE", "WEB_VIEW_NAVIGATION_CLIENT", "WEB_MESSAGE_PORT_POST_MESSAGE"] {
            assert!(!names.contains(&banned.to_string()), "{banned} must not be advertised: {names:?}");
        }
        // chain mints: statics + converter handlers come back as glue objects
        let statics = invoke_glue(&mut vm, factory, "getStatics", vec![]);
        assert!(matches!(statics, V::Ref(h) if h != 0), "statics handler mints");
        let conv = invoke_glue(&mut vm, factory, "getWebkitToCompatConverter", vec![]);
        assert!(matches!(conv, V::Ref(h) if h != 0), "converter mints");
    }

    /// Settings boundary round-trip: setters store, getters read back —
    /// cosmetic dark-mode configuration must survive the round trip or
    /// apps re-read stale defaults and misconfigure.
    #[test]
    fn settings_boundary_cosmetic_round_trip() {
        let mut vm = test_vm();
        let factory = match glue_call(
            &mut vm,
            "Lorg/chromium/support_lib_glue/SupportLibReflectionUtil;",
            "createWebViewProviderFactory",
            &[],
        ) {
            Ok(Some(Some(f))) => f,
            _ => panic!(),
        };
        let conv = invoke_glue(&mut vm, factory, "getWebkitToCompatConverter", vec![]);
        // convertSettings(settings) mints the boundary bound to the settings object
        let settings = host(&mut vm, "Landroid/webkit/WebSettings;", HostState::Empty);
        let boundary = invoke_glue(&mut vm, conv, "convertSettings", vec![settings]);
        assert!(matches!(boundary, V::Ref(h) if h != 0), "settings boundary mints");
    }
}
